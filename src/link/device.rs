//! The TLS RPK authenticates the Noise exchange. An independent, persistent
//! ML-DSA-65 key signs this particular connection before any device metadata.
//! Neither the signing seed nor peer public keys are part of UI snapshots.
use super::{PATTERN, PROTOCOL, tls::Channel};
use anyhow::{Result, ensure};
use aws_lc_rs::signature::{
    KeyPair, ML_DSA_65, ML_DSA_65_SIGNING, PqdsaKeyPair, UnparsedPublicKey,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::TcpStream;
use zeroize::Zeroize;

#[derive(Clone, Deserialize, Serialize)]
pub struct Identity {
    pub(super) key: [u8; 32],
    pub(super) signing_seed: [u8; 32],
}

impl Drop for Identity {
    fn drop(&mut self) {
        self.key.zeroize();
        self.signing_seed.zeroize();
    }
}

pub fn identity() -> Result<Identity> {
    let key = snow::Builder::new(PATTERN.parse()?)
        .generate_keypair()?
        .private
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid Noise identity"))?;
    Identity::upgrade(key)
}

impl Identity {
    pub(crate) fn upgrade(key: [u8; 32]) -> Result<Self> {
        // Independent OS entropy. Never reuse the Noise secret as an ML-DSA seed.
        let mut signing_seed = [0; 32];
        getrandom::fill(&mut signing_seed)
            .map_err(|_| anyhow::anyhow!("device signing key generation failed"))?;
        Ok(Self { key, signing_seed })
    }

    fn signer(&self) -> Result<PqdsaKeyPair> {
        PqdsaKeyPair::from_seed(&ML_DSA_65_SIGNING, &self.signing_seed)
            .map_err(|_| anyhow::anyhow!("cannot load ML-DSA-65 identity"))
    }

    pub(super) fn authenticate(
        &self,
        channel: &Channel,
        stream: &TcpStream,
        noise: &[u8; 32],
        host: bool,
    ) -> Result<Proof> {
        let key = self.signer()?;
        let local = key.public_key().as_ref();
        let other = channel.exchange_auth(stream, local)?;
        ensure!(local != other, "same signing identity on both devices");
        let (controller, receiver) = if host {
            (local, other.as_slice())
        } else {
            (other.as_slice(), local)
        };
        let binding = channel.binding()?;
        let transcript = transcript(noise, &binding, controller, receiver);
        let proof = sign(&key, host, &transcript)?;
        let remote = channel.exchange_auth(stream, &proof)?;
        verify(&other, !host, &transcript, &remote)?;
        Ok(Proof {
            fingerprint: hex::encode(Sha256::digest(&other)),
            code: hex::encode_upper(&transcript[..6]),
        })
    }
}

pub(super) struct Proof {
    pub fingerprint: String,
    pub code: String,
}

// Canonical order and fixed widths. Both sides display the same short code
// but must supply distinct, role-specific proofs of the full transcript.
fn transcript(
    noise: &[u8; 32],
    binding: &[u8; 32],
    controller: &[u8],
    receiver: &[u8],
) -> [u8; 32] {
    Sha256::new()
        .chain_update(PROTOCOL)
        .chain_update(noise)
        .chain_update(binding)
        .chain_update(controller)
        .chain_update(receiver)
        .finalize()
        .into()
}

fn message(host: bool, transcript: &[u8; 32]) -> Vec<u8> {
    let role = if host {
        b"host".as_slice()
    } else {
        b"receiver".as_slice()
    };
    [
        b"OmniArrow/LAN/3/device-proof/".as_slice(),
        role,
        b"\0",
        transcript,
    ]
    .concat()
}

fn sign(key: &PqdsaKeyPair, host: bool, transcript: &[u8; 32]) -> Result<Vec<u8>> {
    let mut proof = vec![0; ML_DSA_65_SIGNING.signature_len()];
    let n = key
        .sign(&message(host, transcript), &mut proof)
        .map_err(|_| anyhow::anyhow!("ML-DSA-65 signing failed"))?;
    ensure!(n == proof.len(), "invalid ML-DSA-65 proof length");
    Ok(proof)
}

fn verify(key: &[u8], host: bool, transcript: &[u8; 32], proof: &[u8]) -> Result<()> {
    UnparsedPublicKey::new(&ML_DSA_65, key)
        .verify(&message(host, transcript), proof)
        .map_err(|_| anyhow::anyhow!("ML-DSA-65 device authentication failed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_require_both_keys_the_session_and_the_correct_role() {
        let host = identity().unwrap().signer().unwrap();
        let guest = identity().unwrap().signer().unwrap();
        let a = host.public_key().as_ref();
        let b = guest.public_key().as_ref();
        let t = transcript(&[1; 32], &[2; 32], a, b);
        let sig = sign(&host, true, &t).unwrap();
        verify(a, true, &t, &sig).unwrap();
        assert!(verify(a, false, &t, &sig).is_err());
        assert!(verify(b, true, &t, &sig).is_err());
        assert!(verify(a, true, &t, &sig[..sig.len() - 1]).is_err());
        for other in [
            transcript(&[3; 32], &[2; 32], a, b),
            transcript(&[1; 32], &[3; 32], a, b),
            transcript(&[1; 32], &[2; 32], b, a),
            transcript(&[1; 32], &[2; 32], a, a),
        ] {
            assert!(verify(a, true, &other, &sig).is_err());
        }
    }
}
