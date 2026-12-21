use super::*;
use aws_lc_rs::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use serde_json::{Value, json};

pub(super) fn fixture(v: &str) -> Value {
    json!({"schema":"org.omniarrow.desktop/update/1","version":v,
        "assets":TARGETS.map(|t|json!({"name":t.name(v),"size":4,"sha256":hex::encode(Sha256::digest(b"test"))}))})
}
pub(super) fn sign(manifest: Value) -> (Vec<u8>, String) {
    // Ephemeral test identity only. No release key is present on CI.
    let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
    let payload = manifest.to_string();
    let signature = key.sign(&SystemRandom::new(), payload.as_bytes()).unwrap();
    let envelope = json!({"payload":payload,"signature":hex::encode(signature.as_ref())});
    (
        envelope.to_string().into_bytes(),
        hex::encode(key.public_key().as_ref()),
    )
}
#[test]
fn verify_stable_platform_set_and_monotonic_versions() {
    let (bytes, key) = sign(fixture("1.12.0"));
    assert_eq!(hex::decode(PIN.trim()).unwrap().len(), 65);
    assert!(verify_manifest(&bytes, PIN, "0.7.0", Target::Windows).is_err());
    for target in TARGETS {
        let r = verify_manifest(&bytes, &key, "1.9.1", target)
            .unwrap()
            .unwrap();
        assert!(
            r.url()
                .ends_with(&format!("/v1.12.0/{}", target.name("1.12.0")))
        );
        for installed in ["1.12.0", "1.12.1", "2.0.0"] {
            assert!(
                verify_manifest(&bytes, &key, installed, target)
                    .unwrap()
                    .is_none()
            );
        }
    }
    let modified = String::from_utf8(bytes).unwrap().replace("1.12.0", "3.0.0");
    assert!(verify_manifest(modified.as_bytes(), &key, "1.0.0", Target::Mac).is_err());
}
#[test]
fn reject_unsigned_or_ambiguous_metadata_and_non_stable_channels() {
    for bad in ["1.0.1-beta.2", "1.0.1+build", "1.0", "v1.0.1", ""] {
        let (b, k) = sign(fixture(bad));
        assert!(verify_manifest(&b, &k, "0.7.0", Target::Mac).is_err());
    }
    for i in 0..6 {
        let mut m = fixture("1.0.0");
        match i {
            0 => m["assets"][1] = m["assets"][0].clone(),
            1 => m["assets"][1]["name"] = json!("other.zip"),
            2 => m["assets"][0]["size"] = json!(MAX_PACKAGE + 1),
            3 => m["schema"] = json!("another-project"),
            4 => m["assets"][0]["sha256"] = json!("bad"),
            _ => m["url"] = json!("unexpected"),
        }
        let (b, k) = sign(m);
        assert!(verify_manifest(&b, &k, "0.7.0", Target::Windows).is_err());
    }
}

#[test]
fn invalid_partial_and_cancelled_downloads_cannot_be_activated() {
    let (bytes, key) = sign(fixture("2.0.0"));
    let r = verify_manifest(&bytes, &key, "1.0.0", Target::Windows)
        .unwrap()
        .unwrap();
    let p = Progress::default();
    assert_eq!(receive(&b"test"[..], &r, &p).unwrap(), b"test");
    for bad in [b"tes".as_slice(), b"test0", b"xxxx"] {
        assert_eq!(receive(bad, &r, &p), Err(Problem::Unverified));
    }
    p.cancel.store(true, Ordering::Release);
    assert_eq!(receive(&b"test"[..], &r, &p), Err(Problem::Cancelled));
    let mut up = Updater::default();
    up.install(PathBuf::new());
    assert!(!up.busy());
    up.state = State::Ready(r);
    up.package = Some(b"test".to_vec());
    up.cancel();
    assert!(up.package.is_none() && matches!(up.state, State::Available(_)));
}

#[test]
fn automatic_checks_respect_opt_out_and_the_daily_interval() {
    assert!(!due(false, 0, 999999));
    assert!(due(true, 0, 999999));
    assert!(!due(true, 100, 86499));
    assert!(due(true, 100, 86500));
}

#[test]
fn checking_stops_at_the_offer_and_downloading_stops_before_installation() {
    fn deliver(updater: &mut Updater, reply: Reply) {
        let (tx, rx) = mpsc::channel();
        updater.job = Some(rx);
        tx.send(Ok(reply)).unwrap();
        assert!(!updater.poll());
    }

    let (bytes, key) = sign(fixture("1.12.0"));
    let release = verify_manifest(&bytes, &key, "1.0.0", Target::Mac)
        .unwrap()
        .unwrap();
    let mut updater = Updater::default();
    deliver(&mut updater, Reply::Checked(Some(release.clone())));
    assert!(matches!(updater.state, State::Available(_)));
    assert!(updater.package.is_none() && !updater.busy());
    deliver(&mut updater, Reply::Downloaded(release, b"test".to_vec()));
    assert!(matches!(updater.state, State::Ready(_)));
    assert!(updater.package.is_some() && !updater.busy());
    assert!(!updater.poll());
    updater.cancel();
    assert!(matches!(updater.state, State::Available(_)));
    assert!(updater.package.is_none());
}

// Explicit acceptance tool. No network calls in the default test suite.
#[test]
#[ignore]
fn published_manifest_and_all_local_assets() {
    let dir = PathBuf::from(std::env::var_os("OMNIARROW_VERIFY_RELEASE").unwrap());
    let bytes = std::fs::read(dir.join(METADATA)).unwrap();
    for target in TARGETS {
        let r = verify_manifest(&bytes, PIN, "0.0.0", target)
            .unwrap()
            .unwrap();
        assert_eq!(r.version, CURRENT);
        r.verify(&std::fs::read(dir.join(&r.asset.name)).unwrap())
            .unwrap();
        assert!(
            verify_manifest(&bytes, PIN, CURRENT, target)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
#[ignore]
fn published_update_round_trip() {
    let mut body = Vec::new();
    request(&format!("{ROOT}/latest/download/{METADATA}"), 30)
        .unwrap()
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut body)
        .unwrap();
    let target = Target::current().unwrap();
    let r = verify_manifest(&body, PIN, "0.0.0", target)
        .unwrap()
        .unwrap();
    assert_eq!(r.version, CURRENT);
    let binary = receive(request(&r.url(), 180).unwrap(), &r, &Progress::default()).unwrap();
    r.verify(&binary).unwrap();
    assert!(latest().unwrap().is_none());
}
