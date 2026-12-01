# andruna-keystore

The Android Keystore for Andruna ([ADR 0091](../../docs/decisions/0091-android-keystore-backed-by-the-tpm.md)):
KeyMint semantics (parameters, authorizations, error codes) on Windows
CNG. Private keys are created non-exportable in the TPM (Microsoft
Platform Crypto Provider) when the TPM can serve every use the key
allows, otherwise in the Microsoft Software Key Storage Provider (DPAPI).
AES and HMAC keys live in per-package files encrypted under a store key
that only the TPM (or DPAPI) unwraps. sysd serves it to the system
server's keystore service over the broker channel (`wire`).

| Module | What |
| --- | --- |
| `cng` | NCrypt and BCrypt wrappers; all `unsafe` code |
| `backend` | provider choice, wrapping key, store key |
| `store` | encrypted, authenticated namespace files |
| `keystore` | generate, import, entries, operations, namespaces |
| `ops` | operation checks and work (AES, HMAC, RSA, ECDSA) |
| `pad` | RSA paddings (PKCS #1 v2.2) |
| `der`, `cert` | DER, self-signed certificates (no attestation) |
| `params` | KeyMint tags, enums, error codes |
| `wire` | requests and responses on the broker channel |

```
cargo test -p andruna-keystore --target x86_64-pc-windows-gnullvm
```

`tests/tpm.rs` uses the machine's TPM and prints timings; without a
TPM 2.0 it reports that and passes, unless `ANDRUNA_REQUIRE_TPM=1`. Tests
create provider keys under their own names and delete them when done.
