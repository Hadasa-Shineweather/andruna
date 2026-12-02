# 0118 - arm64 native code on x64: the translator's architecture

**Status:** proposed, 2026-12-02

## Context
Many apps ship native libraries only for arm64-v8a. On an x64 PC they must
run without an arm64 build of Android's system libraries: the process is
an x64 process running x64 ART and x64 bionic (ADR 0013), and the spec
(03-components, "andruna-xlate") asks that system libraries are never
translated, that a JIT (dynarmic, 0BSD) covers code not translated ahead
of time, and that translations are cached and shared.

## Decision
- **One address space, one process.** An arm64 ELF object is loaded by
  andruna-linker like any other (relocations, symbol lookup, TLS,
  `dlopen`/`dlsym`) and marked as translated. Its segments are mapped
  without execute permission. Guest addresses are host addresses: the JIT
  (dynarmic A64 frontend, x64 backend, crate `andruna-xlate`) accesses
  memory directly (fastmem at base 0); one JIT per thread, with its own
  guest stack (the host thread's stack size, at least 1 MiB).
- **Host calls.** Any jump from guest code to an address outside guest code
  is a call to a host (x64, System V) function. This covers imports bound
  to x64 libraries, the JNI function tables, function pointers obtained
  from the host and `dlsym`. The arguments are mapped generically: x0-x5
  to rdi..r9; x6, x7 and the guest's stack words to the stack; v0-v7 to
  xmm0-xmm7 (al = 8 for variadic callees); results from rax, rdx, xmm0,
  xmm1. This is exact for integers, pointers and floating point up to six
  integer and eight vector register arguments, and for further stack
  arguments when they are 8-byte words that follow the register ones.
  No signatures are needed for nearly all of bionic, liblog, libandroid,
  EGL/GLES, JNI and libjnigraphics.
- **Overrides** for interfaces that differ between the architectures, by
  host function address (so function pointers are covered too):
  `setjmp` family (guest registers), `getauxval` (guest HWCAP), `struct
  stat` (layout), open flags (`O_DIRECTORY`, `O_NOFOLLOW`, `O_DIRECT`,
  `O_LARGEFILE`), `struct epoll_event` (packed on x86_64), `sigaction` and
  `signal` (guest handlers), `syscall` and `svc #0` (arm64 numbers), and
  the `printf` family: variadic calls are read as an AAPCS64 `va_list` and
  passed to the host's `v` function with an x86_64 `va_list` built from
  the format string; `va_list` functions are converted the same way.
  JNI's `NewObjectV`, `Call<Type>MethodV` and the nonvirtual and static
  variants (which every C++ `env->Call...Method(...)` reaches) are
  recognized by their place in the `JNIEnv` table and called as their `A`
  variants with a `jvalue` array, typed by reflection once per method ID.
  `dlsym` from guest code passes the guest caller.
- **Entries from x64.** x64 code calling guest code (initializers,
  `JNI_OnLoad`, native methods, callbacks such as `qsort` comparators,
  thread start routines, IFUNC resolvers) faults on the non-executable
  page. The loader's first vectored exception handler asks the translator
  first, which redirects the thread to an entry stub with the System V
  arguments untouched; the guest function runs in the JIT and returns
  through a reserved address. Calls nest in both directions. Callers that
  get a guest function from `dlsym` (from x64 code) or from
  `RegisterNatives` (from guest code) get an entry stub instead, which
  enters the same way without the fault.
- **Signals.** A fault in a guest load or store stops the JIT. With a guest
  handler, a kernel-style frame (arm64 `siginfo`, `ucontext` with the
  general and FP/SIMD registers) is built on the guest stack and the
  handler runs; returning resumes from the `ucontext`, `siglongjmp`
  abandons the frame. Without one the guest location is reported and the
  fault is repeated in host code, so the process ends as for any fault.
  `brk` and unsupported instructions become SIGTRAP and SIGILL. Signals
  from the host reach guest handlers through an x64 relay. Registers in
  the `ucontext` are exact at the faulting instruction with
  `ANDRUNA_XLATE_PRECISE=1` (no measurable cost in the benchmark; may
  become the default), otherwise those of the start of the block.
- **TLS.** The guest's TPIDR_EL0 is the x64 thread pointer, so arm64 code
  uses the x64 TLS layout: the translator provides the TLSDESC resolvers
  (static, dynamic through `__tls_get_addr`, undefined weak).
- **Cache.** Per library build id, under `%LOCALAPPDATA%\Andruna\cache\
  xlate\<build-id>` (shared by every app of the user), the entry points
  x64 code called are kept. dynarmic's translations cannot be saved (its
  code refers to the live JIT), so the cache today holds the input of the
  next step: **ahead-of-time translation in the background** (functions
  from symbols, `.eh_frame` and these entries, translated to optimized
  code and saved under the same key), which this ADR does not implement.
- Translation is used only where the JIT is built (x64 gnullvm builds);
  `ANDRUNA_XLATE=0` turns it off. On WoA arm64 code runs natively.

## Consequences
- An arm64-only library loads and runs in an x64 app process with no
  change to ART or bionic; the boundary needs no generated thunks.
- A JNI call from Java into translated code costs about 300 ns through an
  entry stub (2.7 us through the execute fault, which other function
  pointers, such as callbacks passed to libc, still take); measured on ART
  in `crates/andruna-app/tests/xlate_art.rs`.
- Not covered yet: struct-by-value and
  HFA-returning host functions, functions with more than six integer and
  eight vector arguments mixed on the stack, guest JITs (code written at
  run time is translated only after `__clear_cache`), C++ exceptions
  across x64 frames, `longjmp` across host frames.
- Measured (compute benchmark of `crates/andruna-linker/tests/xlate.rs`,
  20000 rounds, release, the maintainer's shared laptop): native x86_64
  0.44 s, translated 2.5 s (5.7x); per part: hash 2.0x, insertion sort
  4.9x, Mandelbrot (scalar double) 9.9x. Precise faults and inexact NaNs
  are within the noise of these runs.

## Amendment (2026-12-02): translation ahead, callbacks, variadic JNI
- **Translation ahead from the cache.** Persistent machine code is not
  possible with dynarmic (its code refers to the live JIT), so the cache
  also keeps the blocks each run translated (`<build-id>/blocks`). On the
  next run a low-priority worker translates them into spare JITs
  (dynarmic patched with `Jit::Precompile` and a block-translated
  callback); a thread's CPU takes a warm JIT at its start and swaps in a
  warmer one between guest calls. Records are written by a background
  thread (at most a second late) and at exit. `ANDRUNA_XLATE_WARM=0`
  turns it off, `ANDRUNA_XLATE_WARM_POOL` sets the spare JITs (default 1).
  Measured (`second_run_translates_ahead`, 128 functions run once, 747
  blocks): first call 13.0 ms on the first run, 0.14 ms on the second,
  16.2 ms on the second with translation ahead off. Saving translated
  code (true ahead-of-time compilation, the spec's worker process) stays
  the later step; it would remove the worker's CPU time, not the wait.
- **Callbacks through entry stubs.** The loader registers each translated
  library's function entry points (defined `STT_FUNC` symbols and the
  `.eh_frame_hdr` table, present in stripped libraries); an argument of a
  host call equal to one becomes its entry stub, so host code calls guest
  callbacks without the execute fault.
- **Variadic JNI calls** (`NewObject`, `Call<Type>Method` and the
  nonvirtual and static variants) are converted like the `V` ones: the
  arguments are read from the guest's registers and stack as an AAPCS64
  `va_list` and passed as a `jvalue` array to the `A` function. Arguments
  beyond the registers, in any mix, are exact (ART test: 16 arguments).
- **Struct-by-value and HFA host calls**: no Android system interface an
  app calls needs them (NDK C APIs pass structures by pointer; `div`-like
  results fit in registers alike on both sides), so no signature table is
  added; the generic mapping stays.
