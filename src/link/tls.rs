//! TLS 1.3 with mandatory mutual raw public keys (RFC 7250) and the
//! X25519MLKEM768 group (RFC 10024). Neither endpoint needs a public CA.
//! Each side pins the exact SPKI received in the Noise XX transcript and
//! rustls verifies possession of the corresponding ephemeral signing key.
use super::{IDLE, MAX};
use ::aws_lc_rs::{rand::SystemRandom, signature::Ed25519KeyPair};
use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use rustls::{
    CertificateError, ClientConfig, ClientConnection, Connection, DigitallySignedStruct,
    DistinguishedName, Error, HandshakeKind, NamedGroup, ProtocolVersion, ServerConfig,
    ServerConnection, SignatureScheme,
    client::{
        AlwaysResolvesClientRawPublicKeys, Resumption,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    },
    crypto::{aws_lc_rs, verify_tls13_signature_with_raw_key},
    pki_types::{
        CertificateDer, PrivatePkcs8KeyDer, ServerName, SubjectPublicKeyInfoDer, UnixTime,
    },
    server::{
        AlwaysResolvesServerRawPublicKeys, NoServerSessionStorage,
        danger::{ClientCertVerified, ClientCertVerifier},
    },
    sign::CertifiedKey,
    version::TLS13,
};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::TcpStream,
    sync::Arc,
    time::Instant,
};

const ALPN: &[u8] = b"omniarrow/3";

pub(super) fn ephemeral() -> Result<Arc<CertifiedKey>> {
    let der = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
        .map_err(|_| anyhow::anyhow!("TLS key generation failed"))?;
    let key = aws_lc_rs::sign::any_eddsa_type(&PrivatePkcs8KeyDer::from(der.as_ref()))?;
    let public = key
        .public_key()
        .context("missing TLS public key")?
        .as_ref()
        .to_vec();
    Ok(Arc::new(CertifiedKey::new(vec![public.into()], key)))
}

#[derive(Debug)]
struct Pin(Vec<u8>);

impl Pin {
    fn check(&self, spki: &CertificateDer<'_>, rest: &[CertificateDer<'_>]) -> Result<(), Error> {
        if !rest.is_empty() || spki.as_ref() != self.0.as_slice() {
            return Err(Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ));
        }
        Ok(())
    }
}

// The client and server verifier traits have identical proof-of-possession
// requirements. The signature must be checked even when the pin matches.
macro_rules! raw_key_proof {
    () => {
        fn requires_raw_public_keys(&self) -> bool {
            true
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            vec![SignatureScheme::ED25519]
        }
        fn verify_tls12_signature(
            &self,
            _: &[u8],
            _: &CertificateDer<'_>,
            _: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            Err(Error::General("TLS 1.3 required".into()))
        }
        fn verify_tls13_signature(
            &self,
            msg: &[u8],
            spki: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            self.check(spki, &[])?;
            verify_tls13_signature_with_raw_key(
                msg,
                &SubjectPublicKeyInfoDer::from(spki.as_ref()),
                dss,
                &aws_lc_rs::default_provider().signature_verification_algorithms,
            )
        }
    };
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        spki: &CertificateDer<'_>,
        rest: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.check(spki, rest)?;
        Ok(ServerCertVerified::assertion())
    }
    raw_key_proof!();
}

impl ClientCertVerifier for Pin {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn client_auth_mandatory(&self) -> bool {
        true
    }
    fn verify_client_cert(
        &self,
        spki: &CertificateDer<'_>,
        rest: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        self.check(spki, rest)?;
        Ok(ClientCertVerified::assertion())
    }
    raw_key_proof!();
}

// Enforce one deadline for the entire TLS handshake or application frame,
// including all underlying reads. A partial read does not renew it.
struct Deadline<'a> {
    stream: &'a TcpStream,
    until: Instant,
    alarm: Option<Alarm<'a>>,
}

// An application alarm may fire during a partial socket read. Preserve the
// TLS reader, any consumed prefix and the original absolute frame deadline.
pub(super) struct Alarm<'a> {
    pub at: Instant,
    pub wake: &'a mut dyn FnMut() -> Result<()>,
}

impl<'a> Deadline<'a> {
    fn new(stream: &'a TcpStream) -> Self {
        Self {
            stream,
            until: Instant::now() + IDLE,
            alarm: None,
        }
    }
    fn check_alarm(&mut self) -> io::Result<()> {
        if self.alarm.as_ref().is_some_and(|a| Instant::now() >= a.at) {
            let alarm = self.alarm.take().unwrap();
            (alarm.wake)().map_err(io::Error::other)?;
        }
        Ok(())
    }
}

impl Read for Deadline<'_> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        loop {
            self.check_alarm()?;
            let now = Instant::now();
            if now >= self.until {
                return Err(ErrorKind::TimedOut.into());
            }
            let wake = self
                .alarm
                .as_ref()
                .map_or(self.until, |a| a.at.min(self.until));
            let left = wake.saturating_duration_since(now);
            if left.is_zero() {
                continue;
            }
            self.stream.set_read_timeout(Some(left))?;
            let result = self.stream.read(to);
            if self.alarm.is_some()
                && matches!(&result, Err(e) if matches!(e.kind(),ErrorKind::TimedOut|ErrorKind::WouldBlock))
            {
                continue;
            }
            self.check_alarm()?;
            if Instant::now() > self.until {
                return Err(ErrorKind::TimedOut.into());
            }
            return result;
        }
    }
}

impl Write for Deadline<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.stream.write(data)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

pub(super) struct Channel(Mutex<Connection>);

impl Channel {
    /// Query the finished rustls connection for diagnostics. Never infer
    /// negotiation from the list of groups offered in the configuration.
    pub(super) fn negotiated(&self) -> Option<(&'static str, &'static str)> {
        let tls = self.0.lock();
        Some((
            tls.negotiated_key_exchange_group()?.name().as_str()?,
            tls.negotiated_cipher_suite()?.suite().as_str()?,
        ))
    }

    pub(super) fn connect(
        stream: &TcpStream,
        host: bool,
        key: Arc<CertifiedKey>,
        expected: Vec<u8>,
    ) -> Result<Self> {
        let pin = Arc::new(Pin(expected));
        let mut provider = aws_lc_rs::default_provider();
        provider.kx_groups = vec![aws_lc_rs::kx_group::X25519MLKEM768];
        let provider = Arc::new(provider);
        let mut tls = if host {
            let mut config = ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&TLS13])?
                .with_client_cert_verifier(pin)
                .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(key)));
            config.alpn_protocols = vec![ALPN.to_vec()];
            config.send_tls13_tickets = 0;
            config.session_storage = Arc::new(NoServerSessionStorage {});
            Connection::Server(ServerConnection::new(Arc::new(config))?)
        } else {
            // The rustls custom verifier API is required for RFC 7250.
            // Device identity comes from the Noise pin, never DNS or a CA.
            let mut config = ClientConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&TLS13])?
                .dangerous()
                .with_custom_certificate_verifier(pin)
                .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(key)));
            config.alpn_protocols = vec![ALPN.to_vec()];
            config.enable_sni = false;
            config.resumption = Resumption::disabled();
            let name = ServerName::IpAddress(stream.peer_addr()?.ip().into());
            Connection::Client(ClientConnection::new(Arc::new(config), name)?)
        };
        let mut io = Deadline::new(stream);
        while tls.is_handshaking() {
            let (read, written) = tls.complete_io(&mut io)?;
            ensure!(read + written > 0, "incomplete TLS handshake");
        }
        ensure!(
            tls.protocol_version() == Some(ProtocolVersion::TLSv1_3)
                && tls.handshake_kind() == Some(HandshakeKind::Full)
                && tls.negotiated_key_exchange_group().map(|k| k.name())
                    == Some(NamedGroup::X25519MLKEM768)
                && tls.alpn_protocol() == Some(ALPN)
                && tls.peer_certificates().is_some_and(|keys| keys.len() == 1),
            "mandatory hybrid TLS session was not established"
        );
        Ok(Self(Mutex::new(tls)))
    }

    // RFC 9266 tls-exporter. One device proof exchange per full TLS session.
    pub(super) fn binding(&self) -> Result<[u8; 32]> {
        Ok(self.0.lock().export_keying_material(
            [0u8; 32],
            b"EXPORTER-Channel-Binding",
            Some(b""),
        )?)
    }

    // Exactly two fixed-width exchanges before any application frames. The
    // receiver size comes from our signing algorithm, never from the peer.
    pub(super) fn exchange_auth(&self, stream: &TcpStream, ours: &[u8]) -> Result<Vec<u8>> {
        self.write_records(stream, ours)?;
        let mut theirs = vec![0; ours.len()];
        self.read_exact(&mut Deadline::new(stream), &mut theirs)?;
        Ok(theirs)
    }

    // One socket writer and one reader. Never hold the shared rustls state
    // while waiting for the network. This also keeps input independent of
    // the rate at which the peer sends images and heartbeats.
    pub(super) fn send(&self, stream: &TcpStream, data: &[u8]) -> Result<()> {
        ensure!((1..=MAX).contains(&data.len()), "invalid frame size");
        let mut packet = [0; MAX + 2];
        packet[..2].copy_from_slice(&(data.len() as u16).to_be_bytes());
        packet[2..2 + data.len()].copy_from_slice(data);
        self.write_records(stream, &packet[..data.len() + 2])
    }

    fn write_records(&self, mut stream: &TcpStream, data: &[u8]) -> Result<()> {
        let mut records = Vec::with_capacity(data.len() + 32);
        {
            let mut tls = self.0.lock();
            tls.writer().write_all(data)?;
            while tls.wants_write() {
                ensure!(tls.write_tls(&mut records)? > 0, "TLS output stalled");
            }
        }
        stream.write_all(&records)?;
        Ok(())
    }

    pub(super) fn buffered(&self) -> Result<bool> {
        match self.0.lock().reader().into_first_chunk() {
            Ok([]) => anyhow::bail!("TLS closed"),
            Ok(_) => Ok(true),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub(super) fn receive(&self, stream: &TcpStream, dst: &mut [u8; MAX]) -> Result<usize> {
        self.receive_until(stream, dst, None)
    }

    pub(super) fn receive_until<'a>(
        &self,
        stream: &'a TcpStream,
        dst: &mut [u8; MAX],
        alarm: Option<Alarm<'a>>,
    ) -> Result<usize> {
        let mut io = Deadline::new(stream);
        io.alarm = alarm;
        let mut size = [0; 2];
        self.read_exact(&mut io, &mut size)?;
        let size = usize::from(u16::from_be_bytes(size));
        ensure!((1..=MAX).contains(&size), "invalid frame size");
        self.read_exact(&mut io, &mut dst[..size])?;
        // Buffered plaintext can satisfy both reads without touching TCP.
        io.check_alarm()?;
        Ok(size)
    }

    fn read_exact(&self, io: &mut Deadline<'_>, mut dst: &mut [u8]) -> Result<()> {
        let mut wire = [0; 8192];
        while !dst.is_empty() {
            let result = self.0.lock().reader().read(dst);
            match result {
                Ok(0) => return Err(std::io::Error::from(ErrorKind::UnexpectedEof).into()),
                Ok(n) => dst = &mut dst[n..],
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    let n = io.read(&mut wire)?;
                    if n == 0 {
                        return Err(std::io::Error::from(ErrorKind::UnexpectedEof).into());
                    }
                    let mut bytes = &wire[..n];
                    let mut tls = self.0.lock();
                    while !bytes.is_empty() {
                        ensure!(tls.read_tls(&mut bytes)? > 0, "TLS input stalled");
                        tls.process_new_packets()?;
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
}

#[test]
fn a_wakeup_during_a_partial_read_keeps_the_prefix_and_the_frame_deadline() {
    use std::{thread, time::Duration};
    let (writer, reader) = super::tests::sockets();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::scope(|scope| {
        let read = scope.spawn(|| {
            let mut io = Deadline::new(&reader);
            let deadline = io.until;
            let mut bytes = [0; 4];
            io.read_exact(&mut bytes[..2]).unwrap();
            let mut wake = || {
                tx.send(())?;
                Ok(())
            };
            io.alarm = Some(Alarm {
                at: Instant::now() + Duration::from_millis(50),
                wake: &mut wake,
            });
            io.read_exact(&mut bytes[2..]).unwrap();
            assert_eq!(deadline, io.until);
            assert_eq!(bytes, [1, 2, 3, 4]);
        });
        let mut stream = &*writer;
        stream.write_all(&[1, 2]).unwrap();
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        stream.write_all(&[3, 4]).unwrap();
        read.join().unwrap();
        assert!(rx.try_recv().is_err());
    });
}
