//! The keystore on the TPM (Microsoft Platform Crypto Provider). Skipped
//! with a message when the machine has no usable TPM 2.0, unless
//! `ANDRUNA_REQUIRE_TPM=1`. Prints the time of each TPM step (ADR 0091).

mod common;

use std::time::Instant;

use andruna_keystore::cert::Public;
use andruna_keystore::cng::{self, Hash};
use andruna_keystore::params::{
    algorithm, digest, ec_curve, padding, purpose, security_level, tag,
};
use andruna_keystore::{BackendInfo, Choice, KeyParam, KeyRef, OpenError, der, pad};
use common::*;

const NS: &str = "org.example.tpm";

fn tpm_store(name: &str) -> Option<TestStore> {
    match open(name, Choice::Tpm) {
        Ok(t) => Some(t),
        Err(OpenError::NoTpm(m)) => {
            if std::env::var("ANDRUNA_REQUIRE_TPM").as_deref() == Ok("1") {
                panic!("no TPM: {m}");
            }
            eprintln!("skipped: no usable TPM 2.0 on this machine ({m})");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn ms(t: Instant) -> String {
    format!("{:.0} ms", t.elapsed().as_secs_f64() * 1000.0)
}

#[test]
fn keys_in_the_tpm() {
    let t0 = Instant::now();
    let Some(mut t) = tpm_store("tpm") else {
        return;
    };
    eprintln!("open (wrapping key created in the TPM): {}", ms(t0));
    match t.ks().info() {
        BackendInfo::Tpm { platform } => {
            assert!(platform.contains("TPM-Version:2.0"));
            eprintln!("platform: {platform}");
        }
        other => panic!("{other:?}"),
    }

    // RSA-2048 signing key: in the TPM.
    let ks = t.ks();
    let t1 = Instant::now();
    let m = ks
        .generate(
            NS,
            "rsa-sign",
            &[
                int(tag::ALGORITHM, algorithm::RSA),
                int(tag::KEY_SIZE, 2048),
                int(tag::PURPOSE, purpose::SIGN),
                int(tag::PURPOSE, purpose::VERIFY),
                int(tag::DIGEST, digest::SHA_2_256),
                int(tag::DIGEST, digest::SHA_2_384),
                int(tag::DIGEST, digest::SHA1),
                int(tag::PADDING, padding::RSA_PKCS1_1_5_SIGN),
                int(tag::PADDING, padding::RSA_PSS),
                KeyParam::flag(tag::NO_AUTH_REQUIRED),
            ],
            false,
        )
        .unwrap();
    eprintln!("RSA-2048 generate with certificate: {}", ms(t1));
    assert_eq!(m.level, security_level::TRUSTED_ENVIRONMENT);
    assert_eq!(origin_level(&m), security_level::TRUSTED_ENVIRONMENT);
    // Authorizations other than the key material are enforced by sysd.
    assert!(
        m.authorizations
            .iter()
            .filter(|(_, p)| p.tag == tag::PURPOSE)
            .all(|(l, _)| *l == security_level::KEYSTORE)
    );
    assert!(cert_is_self_signed(&m));
    let public = public_of(&m);
    for (pad_mode, d, h) in [
        (padding::RSA_PKCS1_1_5_SIGN, digest::SHA_2_256, Hash::Sha256),
        (padding::RSA_PSS, digest::SHA_2_256, Hash::Sha256),
        (padding::RSA_PKCS1_1_5_SIGN, digest::SHA_2_384, Hash::Sha384),
        (padding::RSA_PSS, digest::SHA_2_384, Hash::Sha384),
        (padding::RSA_PSS, digest::SHA1, Hash::Sha1),
    ] {
        let p = [
            int(tag::PURPOSE, purpose::SIGN),
            int(tag::DIGEST, d),
            int(tag::PADDING, pad_mode),
        ];
        let t2 = Instant::now();
        let (sig, _) = run(ks, NS, &KeyRef::Id(m.id), &p, b"signed in the TPM", None).unwrap();
        eprintln!("RSA-2048 sign padding {pad_mode} digest {d}: {}", ms(t2));
        assert!(verify(&public, pad_mode, h, b"signed in the TPM", &sig));
    }

    // RSA decryption with SHA-1 OAEP and PKCS#1: in the TPM.
    let m = ks
        .generate(
            NS,
            "rsa-decrypt",
            &[
                int(tag::ALGORITHM, algorithm::RSA),
                int(tag::KEY_SIZE, 2048),
                int(tag::PURPOSE, purpose::DECRYPT),
                int(tag::PURPOSE, purpose::ENCRYPT),
                int(tag::DIGEST, digest::SHA1),
                int(tag::PADDING, padding::RSA_OAEP),
                int(tag::PADDING, padding::RSA_PKCS1_1_5_ENCRYPT),
            ],
            false,
        )
        .unwrap();
    assert_eq!(m.level, security_level::TRUSTED_ENVIRONMENT);
    // No SIGN purpose: an unsigned certificate.
    assert!(!cert_is_self_signed(&m));
    let Public::Rsa { modulus, exponent } = public_of(&m) else {
        panic!()
    };
    let em = pad::oaep_encode(Hash::Sha1, Hash::Sha1, b"secret", 256).unwrap();
    let ct = cng::rsa_public_raw(&modulus, &exponent, &em).unwrap();
    let p = [
        int(tag::PURPOSE, purpose::DECRYPT),
        int(tag::DIGEST, digest::SHA1),
        int(tag::PADDING, padding::RSA_OAEP),
    ];
    let t3 = Instant::now();
    assert_eq!(
        run(ks, NS, &KeyRef::Id(m.id), &p, &ct, None).unwrap().0,
        b"secret"
    );
    eprintln!("RSA-2048 OAEP decrypt: {}", ms(t3));
    let em = pad::pkcs1_encrypt_encode(b"legacy", 256).unwrap();
    let ct = cng::rsa_public_raw(&modulus, &exponent, &em).unwrap();
    let p = [
        int(tag::PURPOSE, purpose::DECRYPT),
        int(tag::PADDING, padding::RSA_PKCS1_1_5_ENCRYPT),
    ];
    assert_eq!(
        run(ks, NS, &KeyRef::Id(m.id), &p, &ct, None).unwrap().0,
        b"legacy"
    );

    // OAEP with SHA-256 (MGF1 SHA-1 by default) cannot run in a TPM: the
    // key is kept by the software provider and says so.
    let m = ks
        .generate(
            NS,
            "rsa-oaep256",
            &[
                int(tag::ALGORITHM, algorithm::RSA),
                int(tag::KEY_SIZE, 2048),
                int(tag::PURPOSE, purpose::DECRYPT),
                int(tag::DIGEST, digest::SHA_2_256),
                int(tag::PADDING, padding::RSA_OAEP),
            ],
            false,
        )
        .unwrap();
    assert_eq!(m.level, security_level::SOFTWARE);
    assert_eq!(origin_level(&m), security_level::SOFTWARE);

    // PSS with SHA-512 is not offered by PC TPMs: software.
    let m = ks
        .generate(
            NS,
            "rsa-pss512",
            &[
                int(tag::ALGORITHM, algorithm::RSA),
                int(tag::KEY_SIZE, 2048),
                int(tag::PURPOSE, purpose::SIGN),
                int(tag::DIGEST, digest::SHA_2_512),
                int(tag::PADDING, padding::RSA_PSS),
            ],
            false,
        )
        .unwrap();
    assert_eq!(m.level, security_level::SOFTWARE);
    let p = [
        int(tag::PURPOSE, purpose::SIGN),
        int(tag::DIGEST, digest::SHA_2_512),
        int(tag::PADDING, padding::RSA_PSS),
    ];
    let (sig, _) = run(ks, NS, &KeyRef::Id(m.id), &p, b"pss512", None).unwrap();
    assert!(verify(
        &public_of(&m),
        padding::RSA_PSS,
        Hash::Sha512,
        b"pss512",
        &sig
    ));

    // RSA-4096: this TPM size is not offered by PC TPMs; software.
    let m = ks
        .generate(
            NS,
            "rsa-4096",
            &[
                int(tag::ALGORITHM, algorithm::RSA),
                int(tag::KEY_SIZE, 4096),
                int(tag::PURPOSE, purpose::SIGN),
                int(tag::DIGEST, digest::SHA_2_256),
                int(tag::PADDING, padding::RSA_PSS),
            ],
            false,
        )
        .unwrap();
    assert_eq!(m.level, security_level::SOFTWARE);

    // EC P-256 and P-384 in the TPM; P-521 in software.
    for (curve, size, h, expected) in [
        (
            ec_curve::P_256,
            256,
            Hash::Sha256,
            security_level::TRUSTED_ENVIRONMENT,
        ),
        (
            ec_curve::P_384,
            384,
            Hash::Sha384,
            security_level::TRUSTED_ENVIRONMENT,
        ),
        (ec_curve::P_521, 521, Hash::Sha512, security_level::SOFTWARE),
    ] {
        let name = format!("ec{size}");
        let t4 = Instant::now();
        let m = ks
            .generate(
                NS,
                &name,
                &[
                    int(tag::ALGORITHM, algorithm::EC),
                    int(tag::EC_CURVE, curve),
                    int(tag::PURPOSE, purpose::SIGN),
                    int(tag::DIGEST, digest::SHA_2_256),
                    int(tag::DIGEST, digest::SHA_2_384),
                    int(tag::DIGEST, digest::SHA_2_512),
                    int(tag::DIGEST, digest::NONE),
                ],
                false,
            )
            .unwrap();
        eprintln!("EC P-{size} generate with certificate: {}", ms(t4));
        assert_eq!(m.level, expected, "{name}");
        assert!(cert_is_self_signed(&m), "{name}");
        let d = match h {
            Hash::Sha256 => digest::SHA_2_256,
            Hash::Sha384 => digest::SHA_2_384,
            _ => digest::SHA_2_512,
        };
        let p = [int(tag::PURPOSE, purpose::SIGN), int(tag::DIGEST, d)];
        let t5 = Instant::now();
        let (sig, _) = run(ks, NS, &KeyRef::Alias(name.clone()), &p, b"ec data", None).unwrap();
        eprintln!("EC P-{size} sign: {}", ms(t5));
        assert!(verify(&public_of(&m), 0, h, b"ec data", &sig), "{name}");
        // Digest NONE: the input is the hash.
        let p = [
            int(tag::PURPOSE, purpose::SIGN),
            int(tag::DIGEST, digest::NONE),
        ];
        let prehashed = cng::digest(Hash::Sha256, b"x").unwrap();
        let (sig, _) = run(ks, NS, &KeyRef::Alias(name.clone()), &p, &prehashed, None).unwrap();
        let Public::Ec { curve, x, y } = public_of(&m) else {
            panic!()
        };
        let mut input = prehashed.clone();
        if curve.coord_len() > 32 {
            input = der::left_pad(&prehashed, curve.coord_len()).unwrap();
        }
        let rs = der::ecdsa_sig_from_der(&sig, curve.coord_len()).unwrap();
        assert!(
            cng::ecdsa_verify(curve, &x, &y, &prehashed, &rs).unwrap()
                || cng::ecdsa_verify(curve, &x, &y, &input, &rs).unwrap(),
            "{name} digest NONE"
        );
    }

    // After a restart the keys are still in the TPM and usable.
    let t6 = Instant::now();
    t.reopen(Choice::Auto);
    eprintln!("reopen (store key unwrapped by the TPM): {}", ms(t6));
    assert!(t.ks().info().is_tpm());
    let ks = t.ks();
    let m = ks.get(NS, &KeyRef::Alias("ec256".into())).unwrap();
    let p = [
        int(tag::PURPOSE, purpose::SIGN),
        int(tag::DIGEST, digest::SHA_2_256),
    ];
    let (sig, _) = run(ks, NS, &KeyRef::Id(m.id), &p, b"after restart", None).unwrap();
    assert!(verify(
        &public_of(&m),
        0,
        Hash::Sha256,
        b"after restart",
        &sig
    ));

    // The software provider cannot unwrap the store key.
    let wrapped = std::fs::read(t.dir.join("store.key")).unwrap();
    assert_eq!(wrapped.len(), 256);
}
