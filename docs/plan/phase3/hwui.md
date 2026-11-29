# Phase 3: Skia and HWUI as guest libraries

**Status:** 2026-11-29: `libhwui.so` links and HWUI draws through
SkiaOpenGLPipeline (part 3, branch `p3-hwui-3`). First round 2026-11-28
(branch `p3-hwui`).
Decisions: [ADR 0045](../../decisions/0045-skia-and-hwui-guest-build.md)
(the build) and [ADR 0046](../../decisions/0046-guest-fonts.md) (fonts),
both proposed. Code: `aosp/modules/skia*.cmake`, `aosp/modules/hwui*.cmake`,
`aosp/guest/hwui.cmake` (stage `hwui` of `aosp/tools/build_guest.py`),
`aosp/overlay/skia`, `tests/skia`, CI `.github/workflows/hwui.yml`.

## What is built

Everything below is Android ELF for the guest (ADR 0013), from AOSP at
`android-17.0.0_r1`, x64 built and run here, arm64 cross-built in CI.

| Library | From | Notes |
| --- | --- | --- |
| `libskia` (static) | external/skia, `Android.bp` `libskia` through `blueprint.py` | 862 of Android's 912 x86_64 sources: Vulkan (44), AVIF, RAW, Fontations (3) and Perfetto (1) left out (ADR 0045); Ganesh GL, CPU raster, PDF, SkSL, all other codecs |
| `libskia_shaper` (static, tests) | external/skia `modules/skshaper`, `modules/skunicode`, `SkFontMgr_android` | HarfBuzz shaper, ICU bidi and line breaking, the fonts.xml font manager; HWUI shapes with minikin instead |
| `libft2`, `libharfbuzz_ng`, `libharfbuzz_subset`, `libpng`, `libjpeg`, `libwebp_decode`, `libwebp_encode`, `libwuffs` (static) | their `Android.bp` | x64 libjpeg without the NASM SIMD routines (portable C) |
| `libicuuc` (static, with the stub data) | external/icu (`aosp/modules/icu.cmake`, shared with ART's stage) | data from `icudt78l.dat` at run time, mapped by libandroidicuinit as on Android |
| `libutils_full`, `libvndksupport` (static) | system/core | RefBase, String8/16, Vector, Looper, Threads, Trace |
| `libminikin` (static) | frameworks/minikin | Rust hyphenator replaced by the C++ one (patch, ADR 0045) |
| HWUI | frameworks/base/libs/hwui | see [HWUI](#hwui) |

The Skia configuration (`aosp/overlay/skia/include/config/SkUserConfig.h`)
is Android's generated one minus `SK_VULKAN`, AVIF, RAW, Fontations and
Perfetto. EGL and OpenGL ES come from andruna-gles' guest `libEGL.so` and
`libGLESv2.so` (on main since `ba0bfc0`), linked by soname.

## Skia scene test

`tests/skia/skia_scene.cpp` (built by the stage, run by
`tests/skia/run.py`) draws, on one 640x480 surface:

- a linear gradient, a filled star, a dashed circle, a rounded rectangle
  with a blurred shadow, a stroked cubic;
- images that went through Skia's PNG, WebP (lossless) and JPEG encoders and
  decoders, scaled with nearest and linear sampling, and one rotated under
  an anti-aliased rounded clip;
- English, a right-to-left Hebrew paragraph with an English phrase and
  digits inside, and an English paragraph with a Hebrew word, shaped with
  HarfBuzz, bidi and line breaking from ICU, fonts from the Android font
  manager reading `/system/etc/fonts.xml` (Roboto, and Noto Sans Hebrew
  reached through fonts.xml fallback).

Checks in the program: codec round trips (PNG and WebP exact, JPEG within
24), every character has a glyph, Hebrew runs are right to left at an odd
bidi level and use the fallback font, Latin runs inside the RTL paragraph
are at level 2, runs come out in visual order, the surface reads back.
`run.py` then compares the PNG with `tests/skia/reference/scene_<backend>.png`
(a pixel is different when a channel differs by more than 8; at most 0.2%
may differ).

The guest root `run.py` builds is the device layout: fonts in
`/system/fonts`, `fonts.xml` in `/system/etc`, ICU's data in
`/apex/com.android.i18n/etc/icu`, `ANDROID_I18N_ROOT` set.

Results on the reference laptop (x64, `andruna-gles-run`, three runs each):

| Back end | Checks | Image vs reference | First frame | Second frame |
| --- | --- | --- | --- | --- |
| CPU raster | all pass | identical (0 pixels) | 16 to 17 ms | 4.2 to 5.0 ms |
| Ganesh GL, ANGLE on WARP | all pass | identical to the WARP reference | 176 to 202 ms | 11 to 16 ms |
| Ganesh GL, ANGLE on the GPU | all pass | 824 pixels (0.27%) differ from the WARP reference, up to 89 | 126 to 141 ms | 4.9 to 5.0 ms |

In CI (`.github/workflows/hwui.yml`, hosted `windows-latest` runner, run
46092997126): the whole stage (Skia, dependencies, minikin, `libhwui_core`)
builds from scratch in about 12 minutes with 4 jobs; the raster image and
the GL image on WARP are identical to the references (0 pixels differ,
largest difference 0), with frame times of 14.5/3.9 ms (raster) and
220.6/15.9 ms (GL on WARP). arm64 is cross-built on the x64 runner and
runs natively on the `windows-11-arm` runner (run 46186375821): all checks
pass and the image matches the x64 raster reference (0 pixels over the
tolerance, largest channel difference 1), frames 13.6/4.0 ms.

GL against raster: 1378 pixels (0.45%) differ, at edges of anti-aliased
paths and glyphs, as between Skia's GPU and CPU back ends on a device.
The first GL frame includes shader compilation (no shader cache yet).

Sizes (x64, release, `-O2 -g`): `libskia.a` 252 MB with debug
information; the stripped `skia_scene` executable, which links the parts
of Skia, HarfBuzz, FreeType, the codecs and ICU it uses, is 8.0 MB
(7.9 MB of text).

The images are the CI artifacts `skia-scene-x64` and `skia-scene-arm64`.

## HWUI

Android's `libhwui_defaults` (android target) has 105 C++ sources plus the
generated `HWUIProperties.sysprop` accessors. **65 compile** and form
`libhwui_core` (static, 17 MB with debug information), built by the stage
and in CI; **40 do not compile yet**, and `libhwui.so` is not linked.

What compiles: the canvas API (`hwui/Canvas`, `SkiaCanvas`, `PaintImpl`),
text through minikin (`Typeface`, `MinikinSkia`, `MinikinUtils`,
`TypefaceUtils`), animators and interpolators, `RenderProperties`,
`DamageAccumulator`, `FrameInfo`, `JankTracker`, `Properties` (with the
generated sysprop accessors and aconfig flags), `PathParser`, `Mesh`,
`ImageDecoder`, `AnimatedImageDrawable`, the stretch effect, the canvas
front end and op buffer, `ReliableSurface`, `PipelineCache`,
`PersistentGraphicsCache`, `SkiaMemoryTracer`, `GLUtils`, `NdkUtils`.

What blocks the rest, by the first header each source misses:

| Missing | Why | Sources |
| --- | --- | --- |
| `aidl/android/hardware/graphics/common/*.h` and `android/hardware/graphics/common/1.x/types.h`, through `<ui/GraphicTypes.h>` | Generated by the AIDL (NDK backend) and HIDL compilers from hardware/interfaces; reached mostly through `renderthread/RenderProxy.h` -> `<gui/SurfaceComposerClient.h>` | 32: `RenderNode`, `RecordingCanvas`, `VectorDrawable`, `TreeInfo`, the Skia display list and recording canvas, all pipelines including `SkiaOpenGLPipeline`, `RenderThread`, `CanvasContext`, `EglManager`, `CacheManager`, `RenderProxy`, `DrawFrameTask`, `GainmapRenderer`, `Readback`, `HardwareBitmapUploader`, ... |
| `android/gui/*.h` | libgui's own AIDL (cpp backend) | `SkiaIpcPipeline` |
| `hardware/hardware.h` | hardware/libhardware headers (not fetched) | `hwui/Bitmap` |
| `android/ipcrenderbuffer/*` | frameworks/native ipcrenderbuffer (not built) | `OutOfProcessRendering` |
| `statslog_hwui.h`, `stats_pull_atom_callback.h` | Generated by stats-log-api-gen; statsd client libraries | `StatsUtils`, `DeferredLayerUpdater`, `GraphicsStatsService` |
| `tonemap/tonemap.h` | frameworks/native libtonemap (not built) | `LayerDrawable` |
| `openssl/sha.h` | BoringSSL | `ShaderCache` |

A link of a test program against `libhwui_core` (SkiaCanvas and minikin
text on a bitmap) was tried: besides the blocked sources (`Bitmap`,
`VectorDrawable`, `GainmapRenderer`) it needs `android::ColorSpace` (libui's
`libui-types`) and `SkTypeface_Make_Fontations` (referenced by
`TypefaceUtils.cpp` for the Fontations back end, which Andruna's Skia
leaves out; it needs a small `ANDRUNA` patch or Fontations). That test is
therefore not part of this round.

Flags: the aconfig flag headers of hwui, libgui, surfaceflinger, text and
view accessibility are generated with every flag at its declared default
(disabled), as for ART. On a device some of them are enabled by the
release configuration; behavior gated on them is the older behavior here.

## Part 2: generated graphics headers, libui and libgui

**Status:** 2026-11-29, branch `p3-hwui-2`. Decisions:
[ADR 0061](../../decisions/0061-generated-graphics-headers.md) (generated
headers, no HIDL) and
[ADR 0062](../../decisions/0062-graphic-buffers-and-fences.md) (graphic
buffers on Direct3D 11 textures, fences without sync files), both
proposed. Code: `aosp/modules/hwui_gen.cmake`, `aosp/modules/libgui.cmake`,
`aosp/tools/hidl_types_h.py`, `aosp/tools/hwui_probe.py`,
`patches/frameworks/native/0001`, `patches/frameworks/base/0001`,
`patches/system/tools/aidl/0001`; the farm's `hwui` stage
(`xtask/src/farm.rs`, recipe 2) now depends on the `host` stage (aidl).

### Generated headers

| Headers | From | How |
| --- | --- | --- |
| `aidl/android/hardware/graphics/common/*.h` (81 types) | hardware/interfaces, frozen version 7 | host aidl, `--lang=ndk --structured --stability=vintf --version=7 --hash=...` |
| `aidl/android/hardware/common/*.h` (`NativeHandle`, ...) | hardware/interfaces, version 2 (imported by graphics.common 7) | same |
| `aidl/android/hardware/graphics/composer3/*.h`, `aidl/android/hardware/drm/*.h` | hardware/interfaces, composer3 version 5, drm.common version 1 | same (libtonemap's header uses composer3's `RenderIntent`) |
| `android/gui/*.h` (80 files), `android/os/*.h` (input constants), `android/view/LayerMetadataKey.h` | frameworks/native `libs/gui/aidl`, `libs/gui/android`, `libs/input`, `aidl/gui` | host aidl, `--lang=cpp` |
| `android/hardware/graphics/common/1.{0,1,2}/types.h` | hardware/interfaces `types.hal` | `hidl_types_h.py`: the enums only, in hidl-gen's form (ADR 0061) |

All of them are generated at build time into the stage's build directory;
the probe targets and `libhwui_headers` depend on the generation.

Patches: libgui's `IGraphicBufferProducer` and `IProducerListener` are plain
binder interfaces under `ANDRUNA` (no HIDL hybrid, no `Surface::fromHidl`);
the host aidl counts leading zeros of 64-bit constants with
`__builtin_clzll` (LLP64); `TypefaceUtils.cpp` uses FreeType only (no
Fontations in Andruna's Skia).

### What compiles

`aosp/tools/hwui_probe.py` compiles the probe targets (every source of the
module, `ninja -k 0`) and reports per source; the farm's `hwui` stage runs
it after the stage and uploads `out/hwui-probe/<arch>.txt`.

Results (CI, farm `hwui` stage, x64, run 46202786920):

| Module | Sources | Compile | Do not compile |
| --- | --- | --- | --- |
| HWUI (`libhwui_defaults`, android target, with the sysprop accessors) | 106 | **103** (part 1: 65) | `StatsUtils.cpp`, `DeferredLayerUpdater.cpp`, `service/GraphicsStatsService.cpp`: statsd headers (see below) |
| libui with libui-types (without `Gralloc2.cpp` to `Gralloc5.cpp`) | 19 | **17** | `GraphicBufferAllocator.cpp`, `GraphicBufferMapper.cpp`: they include the HIDL gralloc clients (`<ui/Gralloc2.h>`); replaced by ADR 0062's back end |
| libgui (`libgui-sources`, `libgui_bufferqueue_sources`, `libgui_window_info_static`, without `bufferqueue/`) | 57 | **57** | none |

Every HWUI source on the path of the RenderNode test now compiles:
`RenderNode`, `RecordingCanvas`, the Skia display list and recording
canvas, `RenderThread`, `CanvasContext`, `DrawFrameTask`, `RenderProxy`,
`EglManager`, `SkiaOpenGLPipeline`, `CacheManager`, `Readback`,
`HardwareBitmapUploader`, `ShaderCache`, `hwui/Bitmap`. The first round
of the probe (before the include and `<cmath>` fixes and composer3) had
94, 9 and 21.

Header set the HWUI side needed besides the generated ones: hardware/libhardware,
libsync, libtonemap (with composer3's `RenderIntent`), ipcrenderbuffer,
graphicsenv, BoringSSL (`openssl/sha.h` for the shader cache keys) and,
for libgui, libhwbinder's headers (`BufferQueueThreadState` asks
`binderthreadstate` which IPC thread state is current) and libgrallocusage.
`<ui/Rect.h>` uses `std::round` without `<cmath>`, which the newer libc++
no longer includes transitively; the targets force-include it.

The same run (46202786920) builds the stage for x64 and arm64 with the
new headers and patches and runs the Skia scene test on the farm output:
raster and GL on WARP identical to the references (0 pixels over the
tolerance) on x64, raster on the arm64 runner passes. Raster frames
4.2/2.7 ms; the first GL frame took 8.3 s there (ANGLE built in the same
job, cold shader compilation on WARP), the second 8.1 ms.

### What is not done

- **`libhwui.so` is not linked and nothing is drawn through HWUI yet.**
  The RenderNode test (rect, rounded rect, Hebrew and English text, image,
  offscreen against a WARP reference, and into a compositor window) needs
  the link. Linking needs, besides the sources above, the shared libraries
  of `hwui_static_deps`: libgui and libui as `.so` (with libbinder and
  libbinder_ndk from the `binder` stage), libnativewindow (the
  `ANativeWindow_*` and `AHardwareBuffer_*` functions over andruna-gles'
  windows and the buffers of ADR 0062), libnativedisplay (Choreographer),
  libandroidfw, libprotobuf-cpp-lite, the statsd client libraries,
  libEGL_blobCache, libshaders, libtonemap, libgraphicsenv, libsync and the
  aconfig storage reader. Each is a module of its own.
- **statsd**: `StatsUtils.cpp`, `DeferredLayerUpdater.cpp` and
  `service/GraphicsStatsService.cpp` need `statslog_hwui.h` (generated by
  stats-log-api-gen from frameworks/proto_logging) and libstatssocket's
  headers. Andruna has no statsd; the choice is between that generator
  plus the client library (writes fail with no statsd, as on a device
  where it is down) and an Andruna client that reports the same failure.
- **Gralloc**: libui's `Gralloc2.cpp` to `Gralloc5.cpp` (the HIDL and AIDL
  allocator HAL clients) are left out of the probe on purpose; ADR 0062's
  allocator back end replaces them, and `GraphicBufferAllocator` and
  `GraphicBufferMapper` need a small `ANDRUNA` patch to select it.
- **Fences**: the decision is made (ADR 0062: `Fence::NO_FENCE` in-process,
  `EGL_KHR_fence_sync` from ANGLE, no `EGL_ANDROID_native_fence_sync`);
  HWUI's `EglManager` already takes that path when the extension is
  missing. Nothing to implement until buffers are shared across processes.
- Frame times through HWUI: none yet (no link). The Skia scene numbers
  above stay the current reference.

### Next steps

1. libui and libgui as shared libraries in the `hwui` stage (or a stage of
   their own built from the `binder` stage's libbinder), with the Andruna
   allocator back end and the libui patch.
2. libnativewindow over andruna-gles' `ANativeWindow` (its `perform`
   operations) and the ADR 0062 buffers.
3. statsd: the decision above, then the three sources.
4. Link `libhwui.so` and the RenderNode test (offscreen first: a
   `CanvasContext` on a pbuffer with `debug.hwui.renderer=skiagl`, read
   back and compared with a WARP reference in CI), then into a compositor
   window locally.

## Part 3: libhwui.so links and draws

**Status:** 2026-11-29, branch `p3-hwui-3`. Decisions:
[ADR 0071](../../decisions/0071-libhwui-link-statsd-and-vulkan.md) (no
statsd, no Vulkan pipeline, shared core libraries) and
[ADR 0072](../../decisions/0072-gralloc-back-end-and-egl-on-buffer-queues.md)
(the gralloc back end on andruna-gles, EGL on buffer queues, native buffer
images, fence syncs), both proposed. Code: `aosp/guest/hwui.cmake`,
`aosp/guest/graphics` (gralloc back end, statsd atoms, gralloc host API
header), `aosp/modules/libgui.cmake`, `aosp/modules/hwui.cmake`,
`crates/andruna-gles/src/{buffer,queue,sync}.rs`, `tests/hwui`,
`patches/frameworks/native/0002`, `patches/frameworks/base/0002`.

### What links

The hwui stage now includes the binder stage's build files and links, with
`-z defs` (every symbol resolved at link time):

| Library | From | Notes |
| --- | --- | --- |
| `libui.so` | libui with libui-types | Andruna's gralloc back end (`AndrunaGrallocMapper`, `AndrunaGrallocAllocator`) in place of Gralloc2 to Gralloc5 (patch 0002) |
| `libnativewindow.so` | `AHardwareBuffer.cpp`, `ANativeWindow.cpp` | version script `libnativewindow.map.txt` |
| `libgui.so` | libgui, the bufferqueue sources, window info | no hwbinder (patch 0002) |
| `libnativedisplay.so` | AChoreographer, ADisplay, ASurfaceTexture | version script `libnativedisplay.map.txt` |
| `libhwui.so` | `libhwui_defaults` (all 106 sources but `service/GraphicsStatsService.cpp` and the five Vulkan sources), Skia whole-archived | version script `libhwui.map.txt`; 18.0 MB without DWARF (203.6 MB with) |
| `liblog.so`, `libbase.so`, `libcutils.so`, `libutils.so`, `libvndksupport.so`, `libapexsupport.so`, `libbinder.so`, `libbinder_ndk.so` | the binder stage's build files | one copy of `RefBase`, `Looper` and logging for all of them |

Static in libhwui, as on Android or because Andruna has no shared one yet:
minikin, HarfBuzz, FreeType, ICU's common library (with the stub data
symbol; the data comes from the file), libpng, libjpeg, libwebp,
BoringSSL's libcrypto (shader cache keys), libtonemap, libshaders,
libEGL_blobCache, libsync, ipcrenderbuffer and the generated AIDL code.
`libhwui.so` needs libnativedisplay, libgui, libnativewindow, libui,
libbinder_ndk, libbinder, libutils, libcutils, libbase, liblog, libEGL,
libGLESv2 and bionic; it exports 125 symbols (the parts of its version
script that libhwui_defaults defines: Skia's codec API, `ImageDecoder`,
the WebView functor and color space helpers). The `android.graphics` JNI
and the APEX C API are not part of it yet (ADR 0071).

statsd: `StatsUtils` skips its atoms (`statssocket::lazy::IsAvailable()`
is false, no `libstatssocket.so`), `DeferredLayerUpdater`'s
`TEXTURE_VIEW_EVENT` writes fail with `-ENOENT` as without statsd's
socket. Vulkan: `skiagl` is the only renderer (patch 0002 of
frameworks/base).

### What draws

`tests/hwui/hwui_scene.cpp` records a RenderNode display list with HWUI's
recording canvas (`Canvas::create_recording_canvas`): a background, a
filled rectangle, an anti-aliased rounded rectangle, "Hello from HWUI" and
a right-to-left Hebrew paragraph with an English word and digits (shaped
by minikin with Roboto and the Noto Sans Hebrew fallback), a 96x96 image
from a heap bitmap and the same image as a hardware bitmap
(`Bitmap::allocateHardwareBitmap`: an AHardwareBuffer on a Direct3D 11
texture, uploaded by HWUI's `EGLUploader` through an
`EGL_NATIVE_BUFFER_ANDROID` image and an EGL fence), and a child node (a
card with a clipping rounded outline and elevation 12) drawn with Z
enabled, so HWUI casts its shadow. `RenderProxy` draws it with
`CanvasContext`, `RenderThread`, `EglManager` and `SkiaOpenGLPipeline`
(`debug.hwui.renderer=skiagl`) on ANGLE. The card moves by a pixel and back
every frame (HWUI skips frames without damage); the last frame has it in
place.

- **Offscreen** (`hwui_scene <png> [frames]`, CI): HWUI renders into a
  libgui `Surface` whose `BufferItemConsumer` (CPU read usage) acquires
  each frame, locks it (Andruna's mapper copies it out of the texture) and
  applies the buffer's `FLIP_V` transform, as HWUI's own offscreen
  benchmarks run. EGL drives the Surface as Android's EGL does (ADR 0072).
  `tests/hwui/run.py` compares the last frame with
  `tests/hwui/reference/scene_gl.png` (WARP; a pixel differs when a channel
  differs by more than 8; at most 0.5% may differ) and checks: every frame
  queued and acquired, buffer size, transform, CPU lock, background,
  rectangle, rounded corner, both texts, both images, card content and
  bar, shadow below the card.
- **In a compositor window** (`hwui_scene --window [frames]`): in an app
  process (`andruna-app --compositor ... --exec hwui_scene --window`,
  started by `andruna-compositor-host --app`), HWUI renders into the
  window the compositor offers (andruna-gles' composition swap chain on
  the compositor's surface, ADR 0047). andruna-gles' windows accept what
  HWUI's `ReliableSurface` and `CanvasContext` ask of a window.
- `tests/hwui/hwui_load.cpp`: `dlopen("libhwui.so")` binds every library
  and relocation; an exported symbol is called; internal ones are local.

The render thread runs as in an isolated process
(`Properties::isolatedProcess`, as HWUI's unit tests do): its vsync source
paces itself, since Andruna's Choreographer has no display event source
yet.

### Verification

Machine: Intel Core Ultra 7 258V, Intel Arc 140V, 120 Hz panel at 150%,
Windows 11 build 26300, x64, release `andruna-gles-run`.

| Test | Result |
| --- | --- |
| `hwui_load` | libhwui.so loads, `logBitmapDecode` called, `RenderProxy::syncAndDrawFrame` not exported |
| `hwui_scene` offscreen on WARP | every check passes; identical to the reference (0 pixels over the tolerance, largest difference 0), 4 runs |
| `hwui_scene` offscreen on the GPU | every check passes; 0 pixels over the tolerance against the WARP reference (largest difference 1), 3 runs |
| `hwui_scene --window` in an app process, compositor window 480x378 | every check passes; the screenshot (`PrintWindow` with full content, `scratch/hwui-window.png` of the worktree) shows the scene upright under the caption, text and shadow as offscreen |
| `crates/andruna-gles/tests/buffers.rs` (WARP) | CPU writes reach the texture, an `EGL_NATIVE_BUFFER_ANDROID` image samples them and GPU writes through it reach the CPU, references count; an EGL window surface on a buffer-queue window connects as EGL, renders into dequeued buffers, queues them with `FLIP_V` and keeps the guest's handle current |
| andruna-gles unit tests | formats, strides, handle parsing |
| CI | run 46237004872, below |

### Numbers

Frame time is from `syncAndDrawFrame` to `RenderProxy::fence()` (the render
thread's sync, draw and `eglSwapBuffers`, which queues the buffer);
readback is acquiring the frame and locking it for the CPU (waits for the
GPU, copies 480x360 to system memory). 60 frames, 3 runs each:

| Device | First frame | Later frames (median) | Readback (median) |
| --- | --- | --- | --- |
| WARP | 30 to 43 ms | 0.38 to 0.45 ms | 0.39 to 0.75 ms |
| GPU (Arc 140V) | 38 to 49 ms | 0.24 to 0.61 ms | 0.28 to 0.42 ms |

The first frame includes EGL and Skia set-up, shader compilation (no
shader cache) and the hardware bitmap's first use. Creating the
`RenderProxy` takes 0.4 to 3.5 ms.

CI (`.github/workflows/hwui.yml`, run 46237004872, WARP, 30 frames):

| Runner | Tests | First frame | Later frames (median) | Readback (median) |
| --- | --- | --- | --- | --- |
| windows-latest, x64 | `hwui_load` ok; `hwui_scene` all checks, identical to the reference (largest difference 0); Skia raster and GL identical | 38.4 ms | 0.56 ms | 0.66 ms |
| windows-11-arm, arm64 (cross-built) | `hwui_load` ok; `hwui_scene` all checks, identical to the x64 WARP reference (largest difference 0); Skia raster within 1 | 57.1 ms | 0.58 ms | 0.76 ms |

The farm's hwui stage (Skia, libui, libgui, libnativewindow,
libnativedisplay, libhwui, the binder libraries, the test programs) built
from scratch in 18m35s (x64 leg) and 14m00s (arm64 leg) with 4 jobs.

In the compositor window (GPU, 120 Hz, an unlocked session): first frame
47.9 ms after the render proxy, then 8.33 ms per frame (median, mean 8.32,
max 11.1 over 119 frames): HWUI's `eglSwapBuffers` waits on the swap
chain's frame latency, so frames follow the display; andruna-gles reports
242 frames with an interval of 8.33 ms (p99 8.41 ms), 2 frames in flight.

### Fixed or added on the way

- ANGLE's Direct3D 11 back end has no `EGL_KHR_fence_sync`; HWUI's hardware
  bitmap uploader needs one. andruna-gles implements fence syncs on Direct3D
  11 event queries (ADR 0072).
- HWUI requires `EGL_KHR_swap_buffers_with_damage`, which ANGLE does not
  list; andruna-gles implements its function for every surface and now
  lists it. `eglBeginFrame` (Android's platform-only libEGL function, C++
  linkage) is exported.
- An `AHardwareBuffer*` is a `GraphicBuffer*`, whose `ANativeWindowBuffer`
  follows the polymorphic `RefBase`: `eglGetNativeClientBufferANDROID`
  finds it.
- libgui asked libbinder for the calling process outside binder calls,
  which opened the binder driver (fatal without one); patch 0002 answers
  from the process.
- The generated libgui AIDL sources compile with libgui's headers; libEGL's
  `BlobCache.cpp` needs `<algorithm>` with the newer libc++.

### What is not done

- **JNI and APEX API.** `android_graphics_jni` (GraphicsJNI, the Bitmap,
  Canvas, RenderNode and HardwareRenderer natives) and
  `android_graphics_apex` come with the framework (libandroid_runtime); they
  need libandroidfw, libimage_io and libultrahdr, libgif, pdfium and
  libmediandk.
- **Choreographer.** `libnativedisplay`'s AChoreographer links but its
  display events come from SurfaceFlinger; HWUI runs as an isolated
  process. A display event source on the compositor's vsync is next.
- **Cross-process buffers.** Buffers are in-process (ADR 0072); sharing
  their textures' NT handles through the window channel is not built.
- **Hint sessions.** `HintSessionWrapper` loads `libandroid.so` when hint
  sessions are on (`debug.hwui.use_hint_manager`, off by default); there is
  none.
- libhwui links its own copy of liblog's writer through ICU's initialization
  library (`libandroidicuinit`), next to `liblog.so`; both write to the
  same place.
- arm64: cross-built and tested in CI only.

## Fonts

ADR 0046 (proposed): Roboto from AOSP ships (Apache-2.0); AOSP's Noto
fonts (OFL-1.1) need an amendment to ADR 0006 for font files; until then
`aosp/fonts/windows_fonts.py` writes a `fonts.xml` for the installed
Windows fonts (Roboto as `sans-serif`, one fallback family per script) for
the Windows font directory mounted at `/system/fonts`. `run.py
--windows-fonts` runs the scene that way (locally only: the image depends
on the Windows build, so it is not compared).

| Script | Windows font (regular, bold) |
| --- | --- |
| Arabic, Hebrew, Armenian, Georgian | Segoe UI (`segoeui.ttf`, `segoeuib.ttf`); Hebrew also Arial |
| Thai, Khmer, Lao | Leelawadee UI |
| Indic scripts, Sinhala | Nirmala UI (`nirmala.ttc`) |
| Myanmar | Myanmar Text |
| Ethiopic | Ebrima |
| Cherokee | Gadugi |
| Tibetan, Mongolian, Yi, Thaana | Microsoft Himalaya, Mongolian Baiti, Microsoft Yi Baiti, MV Boli |
| Chinese (Simplified, Traditional), Japanese, Korean | Microsoft YaHei, Microsoft JhengHei, Yu Gothic, Malgun Gothic |
| Emoji, symbols, historic scripts | Segoe UI Emoji, Segoe UI Symbol, Segoe UI Historic |

Not done: mounting the Windows font directory as `/system/fonts` in the
app's guest file system (andruna-lx mount table, read-only, plus Roboto),
and generating `fonts.xml` at install or first start.

## Next steps

1. **Generated graphics headers.** Done in part 2 (ADR 0061, no HIDL
   compiler). Items 2 and 3 below are done in part 3 except the compositor
   surface's vsync and HWUI's own test suites (`hwui_unit_tests`).
2. **libbinder** (now on main: the `binder` guest stage builds
   `libbinder.so` and `libutils.so`) and then **libgui** and **libui**: HWUI
   uses `Surface`/`ANativeWindow`, `SurfaceControl`, transactions and
   `BLASTBufferQueue` through libgui. In Andruna the buffer queue is not
   SurfaceFlinger's: the window surface is andruna-gles' composition swap
   chain on the compositor's DirectComposition surface (ADR 0030, ADR 0032).
   The plan is to keep libgui's API and back `Surface` and
   `BLASTBufferQueue` with that surface (an Andruna implementation of the
   producer side, documented per method), so that `RenderThread`,
   `EglManager` and `SkiaOpenGLPipeline` run unchanged.
3. **RenderThread and `SkiaOpenGLPipeline`.** With 1 and 2, link
   `libhwui.so` (version script `libhwui.map.txt`, Skia whole-archived as
   on Android), then run HWUI's own `hwui_unit_tests` (gtest) on the guest
   and a frame from `RenderProxy` into a compositor surface on WARP.
4. **Surface from the compositor.** `ANativeWindow` from
   andruna-compositor's surface handle in the app process (ADR 0032),
   with vsync from its `VsyncSource` driving `DrawFrameTask` through
   Choreographer.
5. Small items (the Fontations patch, libui-types, hardware/libhardware,
   libtonemap and BoringSSL headers are done in part 2): libtonemap and
   libshaders as libraries, BoringSSL linked for the shader cache keys,
   statsd (part 2), x64 libjpeg SIMD (needs an assembler; NASM is
   not used), Vulkan (`libvulkan`, Skia's Vulkan sources) if ever wanted.
6. **Fonts**: the Windows font mount and generated `fonts.xml` (see above),
   and the decision on ADR 0046.
7. **Performance**: a shader cache (ANGLE's blob cache through
   `eglSetBlobCacheFuncsANDROID`, which HWUI's `ShaderCache` uses) for the
   first-frame cost measured above.
