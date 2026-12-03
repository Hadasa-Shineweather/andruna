# 0141 - DSA APK signatures

**Status:** proposed, 2026-12-03 (merge after the alpha)

## Context
andruna-pkg verified RSA and EC signers only and refused DSA keys. Android
accepts them in every scheme: v2 and v3 with algorithm 0x0301 (DSA with
SHA-256) and its verity variant 0x0425, and JAR signing (v1) with DSA
signer infos. Apps signed with old DSA release keys still exist; Waze
4.107 is one: sysd refused it at inspection with "no supported signature
algorithm among [0301, 0425]", so it could not be installed at all.

## Decision
andruna-pkg verifies DSA with the RustCrypto `dsa` crate (0.6, Apache-2.0
OR MIT), the family its RSA and ECDSA verification already comes from.
The crate is the only new package: its dependencies (num-bigint-dig,
pkcs8, rfc6979, signature, sha2) are already in the tree through `rsa`.

- v2 and v3: 0x0301 is verified like the other algorithms. The verity
  variants (0x0421, 0x0423 and now 0x0425) are still not verified
  themselves; apksig always pairs each with its non-verity algorithm, and
  that one is verified, as before for RSA and EC.
- v1: the signer info OIDs dsa (1.2.840.10040.4.1, hash from the digest
  algorithm), dsa-with-sha1 and dsa-with-sha256.
- The digest is truncated to the size of q (FIPS 186-4), so 1024-bit keys
  with a 160-bit q and SHA-256 verify, as on Android.
- Key sizes are bounded as Android's verifier (BoringSSL) bounds them: q
  of 160, 224 or 256 bits and p of at most 10000 bits. Other keys are
  refused as unsupported, which also bounds the work a hostile key can ask
  for.

## Consequences
- APKs signed only with DSA install; the signer is recorded and updates
  are checked against it like any other certificate.
- Tests: the testkit signs with a DSA 2048/256 key (fixed public domain
  parameters, a random private key per run), so every scheme, tampering
  and apksigner cross-check test covers DSA; apksigner-made fixtures
  (`fixture-dsa.apk` with v1, v2, v3 and verity, `fixture-dsa-v1.apk`)
  are committed and checked untouched and tampered.
- THIRD_PARTY_NOTICES lists `dsa`.
