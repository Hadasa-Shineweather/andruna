# Phase 4: Android Keystore and app data at rest

Decisions: [ADR 0091](../../decisions/0091-android-keystore-backed-by-the-tpm.md)
(keystore), [ADR 0092](../../decisions/0092-app-data-at-rest-no-directory-encryption.md)
(app data). This track implements the Windows side, sysd's service, the
protocol the system server uses, the system server's keystore service and
Diagnostics; app files are not encrypted (ADR 0092).

## What runs where

```
app (AppContainer)                   system server (Java)                 sysd
AndroidKeyStore provider --Binder--> keystore service     --broker--> andruna-keystore
  (framework.jar, unchanged)         IKeystoreService       Call::Keystore   TPM (PCP) / software KSP
                                     IKeystoreSecurityLevel                  encrypted files in
                                     IKeystoreOperation                      system\keystore\
```

## Done

| Part | Where | Verified by |
| --- | --- | --- |
| Keys, operations, authorizations, KeyMint error codes | `crates/andruna-keystore` | `tests/keystore.rs` (13 tests, software provider), unit tests |
| Private keys in the TPM, placement rules, timings | `andruna-keystore::cng`, `keystore::rsa_fits_tpm` | `tests/tpm.rs` on Intel PTT (skipped with a message without a TPM) |
| Encrypted, authenticated store; wrapping key in the TPM | `backend.rs`, `store.rs` | persistence and tamper tests |
| Request encoding | `andruna-keystore::wire` | round-trip tests |
| Broker call `Keystore` (0x0320) and reply (0x0388) | `andruna-ipc::broker` | `round_trips` |
| sysd service: opened at start, unreadable keystores moved aside, keys removed at uninstall (kept with kept data), lock check for `UNLOCKED_DEVICE_REQUIRED` | `andruna-sysd::keystore`, `pkg.rs` | `crates/andruna-sysd/tests/keystore.rs` (through a real broker pipe) |
| Uninstalling Andruna with "remove data": every key of the user named `Andruna.ks.*` (app keys) or `Andruna Keystore *` (wrapping keys) deleted from the TPM provider (skipped when absent) and the software provider, by `andruna-sysd --remove-keystore-keys` after sysd is stopped and before the install folder goes; kept data keeps the keys | `backend::remove_all_keys`, `cng::Provider::key_names`, `installer/andruna.nsi` | `tests/remove.rs` (real software provider and TPM, narrowed to the test's own keys, unrelated keys stay) |
| App data stays unencrypted; what the user's processes can read; the ACL cannot exclude the user | `andruna-sysd::appcontainer` (unchanged) | `tests/appcontainer.rs` `data_at_rest_and_what_the_user_can_still_read` |
| Diagnostics: keystore backend, app data encryption | `andruna-sysd::protection`, manager Diagnostics page | `protection` unit test, `DiagnosticsViewModelTests.ShowsWhatProtectsAppKeysAndData` |
| I/O cost of the encryption options that were not adopted | `bench/data-at-rest` | numbers in ADR 0092 |
| The system server's `android.system.keystore2` service (below) | `java/services` `KeystoreService`, `KeystoreWire` | `crates/andruna-sysd/tests/keystore_app.rs` (two real apps, software provider); `KeystoreWireTest` against `crates/andruna-keystore/tests/golden/v1-wire.txt` (written by `tests/golden_wire.rs`); `call.keystore` / `reply.keystore` in the broker golden |
| The AndroidKeyStore provider in every framework process, as the zygote's preload installs it (`ZygoteInit.warmUpJcaProviders`) | `aosp/guest/andruna_app_process.cpp` | `keystore_app.rs` (`KeyStore.getInstance("AndroidKeyStore")` in the app) |

### End to end

`tests/keystore-app` is built as two packages. In
`org.andruna.keystore.a` the framework's AndroidKeyStore provider, unchanged,
generates an AES-256-GCM key, encrypts with AAD and decrypts (the IV the key
chose, 12 bytes; a changed ciphertext fails with `AEADBadTagException`),
generates an EC P-256 key and signs with SHA-256 (the signature verifies with
the certificate's public key; a wrong message does not), lists `[aes, ec]`
and deletes `aes`. `org.andruna.keystore.b` then lists its own aliases (`[]`)
and cannot load `ec`. A third start of `a` deletes its keys. The test runs
sysd with `ANDRUNA_KEYSTORE=software` so it leaves nothing in the machine's
TPM; the TPM path below the broker is the one `tests/tpm.rs` covers.

`javax.crypto` cannot start without libcore's http URL handler
(`JceSecurity` builds an http URL), which comes from okhttp.jar on the
boot class path (ADR 0111, branch `p3-app-sweep-windows`, not on main
yet). Until it is there the app skips the AES half and deletes a second
EC key instead, and the test asserts that variant; with okhttp it asserts
the AES lines. The AES half was run once on this branch with a stand-in
http handler installed by the app (not committed): all AES lines passed
(`aes ok iv 12`, `aes tamper rejected`).

## The system server's service

The service registers `android.system.keystore2.IKeystoreService/default`
in servicemanager (the framework's `KeyStore2` looks it up there) and
implements the AIDL stubs already compiled into `framework.jar` (keystore2
V6 and KeyMint V5, `aosp/framework/sources.toml`). For every call it
sends `Call::Keystore` with `Binder.getCallingUid()` and the package
manager's package for that uid, and turns the answer back:

| AIDL call | Request | Answer |
| --- | --- | --- |
| `getSecurityLevel(TRUSTED_ENVIRONMENT or SOFTWARE)` | none (local) | the service's one `IKeystoreSecurityLevel` object |
| `getSecurityLevel(STRONGBOX)` | none | `ServiceSpecificException(HARDWARE_TYPE_UNAVAILABLE = -68)` |
| `getKeyEntry(desc)` | GetKeyEntry: `Domain.APP` alias or `Domain.KEY_ID` id; other domains: `PERMISSION_DENIED` (6) without a request | `KeyEntryResponse`: the security level object, metadata (key descriptor with `Domain.KEY_ID` and the id, alias; level; authorizations; certificate; chain; modification time) |
| `updateSubcomponent(desc, cert, chain)` | UpdateSubcomponent | void |
| `listEntries` / `listEntriesBatched(domain, nspace, startPast)` | List | `KeyDescriptor[]` (`Domain.APP`, the caller's uid as `nspace`, alias) |
| `getNumberOfEntries` | Count | int |
| `deleteKey(desc)` (both interfaces) | Delete | void |
| `grant`, `ungrant` | none | `PERMISSION_DENIED` (no grants between apps yet) |
| `getSupplementaryAttestationInfo` | none | `INFO_NOT_AVAILABLE` (28) |
| `generateKey(desc, attestKey, params, flags, entropy)` | Generate (attestation key present: `attestation_key = true`) | `KeyMetadata` |
| `importKey(desc, attestKey, params, flags, data)` | Import (raw bytes for AES and HMAC, PKCS #8 for RSA and EC) | `KeyMetadata` |
| `importWrappedKey`, `convertStorageKeyToEphemeral` | none | `UNIMPLEMENTED` (-100) |
| `createOperation(desc, params, forced)` | Begin | `CreateOperationResponse`: an `IKeystoreOperation` holding the op id, `parameters` = the returned parameters (the nonce) |
| `IKeystoreOperation.updateAad / update / finish / abort` | UpdateAad / Update / Finish / Abort | data or null |

Errors come back as `Response::Error { code }` and are thrown as
`ServiceSpecificException(code, message)`, as keystore2 does; the
framework maps negative codes (KeyMint) and positive ones (keystore2) to
`KeyStoreException`. `KeyParameterValue` maps by tag type: ENUM, ENUM_REP,
UINT, UINT_REP to the `int`-valued union fields (`algorithm`, `blockMode`,
`paddingMode`, `digest`, `ecCurve`, `origin`, `keyPurpose`,
`hardwareAuthenticatorType`, `securityLevel` or `integer`); ULONG,
ULONG_REP to `longInteger`; DATE to `dateTime`; BOOL to `boolValue`;
BYTES and BIGNUM to `blob`; going back, an `int` is put in the union field
of its tag (`ALGORITHM` in `algorithm`, `PURPOSE` in `keyPurpose`, and so
on) and other tags in `integer`. A BOOL parameter whose value is false is
left out (KeyMint has no false booleans).

An operation object answers only the uid that created it and sends its
later calls as that app. It sends Abort when the system server collects it
unfinished, which happens after the app drops its proxy or its process
dies (Binder then releases the reference); an error from UpdateAad or
Update ends it, as in KeyMint. sysd limits each package to 32 open
operations.

Also needed, outside the service: `PackageManager.FEATURE_HARDWARE_KEYSTORE`
only when the backend is the TPM (the system features cache; ADR 0075
leaves every feature off today), and the uninstall broadcast path already
in sysd (`pkg::uninstall` clears the namespace).

## Not done

- The AES half of the end-to-end test waits for okhttp on the boot class
  path (ADR 0111).
- `PackageManager.FEATURE_HARDWARE_KEYSTORE` (above).
- An app process's open operations are aborted when the system server's
  garbage collector runs, not as soon as the process dies.
- ECDH (`AGREE_KEY`), wrapped-key import, grants, 3DES, P-224 and
  Curve25519.
- User authentication bound keys (Windows Hello, phase 6).
