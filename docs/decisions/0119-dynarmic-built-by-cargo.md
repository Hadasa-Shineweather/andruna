# 0119 - dynarmic: fetched, patched and built by cargo

**Status:** proposed, 2026-12-02

## Context
andruna-xlate (ADR 0118) links dynarmic, a C++ library with bundled
dependencies (fmt, mcl, robin-map, xbyak, Zydis, Zycore) and a dependency
on Boost headers. Boost is under BSL-1.0, which is not on the allowed
license list (ADR 0006). The repository vendors no third-party sources;
AOSP is fetched at pinned tags. The upstream repository is archived (its
last commit, 2024-03-03, still builds the A64 frontend and x64 backend).

## Decision
- `crates/andruna-xlate/build.rs` fetches dynarmic at a pinned commit
  (`git fetch --depth 1` of the commit, at most 5 minutes; the commit and
  its tree hash are checked after the checkout; `ANDRUNA_XLATE_SRC` names a
  local clone for offline builds; a failed fetch stops the build with what
  to do, including `ANDRUNA_XLATE_SKIP=1`), applies
  `crates/andruna-xlate/dynarmic/*.patch` and builds the A64 frontend with
  the x64 backend and the C interface `cpp/xlate_jit.cpp`, with CMake,
  Ninja and llvm-mingw's clang (`-j2` by default, `ANDRUNA_XLATE_JOBS`).
  The C++ runtime is llvm-mingw's libc++, linked statically.
- The patch removes Boost: `boost::variant` becomes `std::variant` with a
  boxed recursive alternative, the interval containers become a sorted map
  of block ranges; it also fixes the build with current clang and libc++
  (fmt's consteval checks, a libc++ internal header, an integer sequence
  specialization in mcl, missing includes) and adds
  `Jit::GetCodeRange` (the exception hook needs the JIT's code region).
  Catch2, oaknut and biscuit are not built. `0002-perf-vector-element-
  in-xmm.patch` keeps vector element 0 in a vector register (ADR 0118,
  amendment on performance); further patches are numbered after it.
- The build is cached outside the target directory, in `out/xlate/<key>`
  of the main checkout (shared by its worktrees, like ADR 0103), keyed by
  the commit, the patches, `cpp/CMakeLists.txt` and the compiler version
  (the C interface, `cpp/xlate_jit.cpp`, is compiled by build.rs on every
  build against the cached headers, so changing it rebuilds no dynarmic); a
  lock file serializes builds of one key. `ANDRUNA_XLATE_CACHE` moves it.
  CI keeps that directory in the Actions cache, keyed on build.rs (the
  pin), the patches, the C interface and the toolchain, and builds with
  every CPU of the runner.
- Only x86_64 gnullvm targets build it. Other targets (MSVC, arm64) get
  the crate's API with translation unavailable; `ANDRUNA_XLATE_SKIP`
  forces that.
- Licenses: dynarmic 0BSD; fmt MIT; mcl MIT; robin-map MIT; xbyak
  BSD-3-Clause; Zydis and Zycore MIT; recorded in THIRD_PARTY_NOTICES.

## Consequences
- The first build of a key takes several minutes (about 3 to 10 at -j2)
  and needs network access, CMake and Ninja; later builds reuse it.
- Updating dynarmic means changing the pinned commit and refreshing the
  patch. A maintained fork can replace the source URL without changing
  the design.
