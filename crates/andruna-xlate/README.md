# andruna-xlate

Runs arm64-only Android native code in an x64 process (ADR 0118): a
dynarmic JIT per thread over the process's own memory, host calls into the
x64 system libraries with the AAPCS64 arguments mapped to System V,
entries from x64 through the execute fault on guest pages, guest signals,
and per-library entry lists for ahead-of-time translation. andruna-linker
loads arm64 objects and hands them to this crate.

## Layout

- `cpp/xlate_jit.cpp`: the C interface of dynarmic (one JIT, its callbacks).
- `build.rs`, `dynarmic/*.patch`: fetch, patch and build dynarmic (ADR 0119).
- `src/cpu.rs`: the per-thread CPU and its run loop; `src/asm.rs`: the host
  call trampoline, the entry stub and the memory probes.
- `src/entry.rs`: the exception hook; `src/signal.rs`: guest signals.
- `src/overrides.rs`, `src/vararg.rs`, `src/jni.rs`, `src/syscall.rs`: host
  functions whose arm64 and x86_64 interfaces differ.
- `src/cache.rs`: the on-disk entry lists, per build id.

## Environment

| Variable | Effect |
| --- | --- |
| `ANDRUNA_XLATE=0` | arm64 objects are rejected, as without the translator |
| `ANDRUNA_XLATE_PRECISE=1` | exact registers at a faulting instruction |
| `ANDRUNA_XLATE_INEXACT_NANS=1` | faster floating point, NaNs not bit-exact |
| `ANDRUNA_XLATE_STACK_KB` | guest stack size per thread |
| `ANDRUNA_XLATE_CODE_CACHE_MB` | JIT code cache per thread (default 64) |
| `ANDRUNA_XLATE_CACHE_DIR` | entry and block list directory, or `off` |
| `ANDRUNA_XLATE_WARM=0` | no translation ahead from the block lists |
| `ANDRUNA_XLATE_WARM_POOL` | spare JITs translated ahead (default 1) |
| `ANDRUNA_XLATE_TRACE=1` | translation ahead and translated blocks on stderr |
| `ANDRUNA_XLATE_PROFILE=1` | where translated threads spend their time, on stderr at exit |
| `ANDRUNA_XLATE_PROFILE_DUMP=1` | with the profile: the translated blocks' x64 code on stdout |

Build: `ANDRUNA_XLATE_CACHE` (where the built JIT library is kept),
`ANDRUNA_XLATE_JOBS` (default 2), `ANDRUNA_XLATE_SKIP` (build without it).

## Tests

```
cargo test -p andruna-xlate --target x86_64-pc-windows-gnullvm
cargo test -p andruna-linker --target x86_64-pc-windows-gnullvm --test xlate
cargo test -p andruna-app --release --target x86_64-pc-windows-gnullvm --test xlate_art
```

`tests/jit.rs` runs hand-encoded arm64 code. The linker test builds
`tests/xlate/libxlt.c` for arm64 and x86_64 and compares their output in
`andruna-elf`; its ignored `benchmark_translated_against_native` prints the
speed relative to native code. The app test runs a Java program on ART
whose JNI library is arm64 only.
