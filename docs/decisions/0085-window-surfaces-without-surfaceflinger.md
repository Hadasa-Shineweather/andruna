# 0085 - Window surfaces without SurfaceFlinger: the compositor surface behind SurfaceControl and Surface

**Status:** proposed, 2026-11-29

## Context
An activity's window draws when `ViewRootImpl` has a `Surface`: the window
service's `relayout` returns a `SurfaceControl` (a SurfaceFlinger layer),
`ViewRootImpl` makes a `BLASTBufferQueue` for it, takes its `Surface` and
gives it to `ThreadedRenderer`; HWUI renders into the queue's buffers, which
the queue sends to SurfaceFlinger in transactions. Andruna has no
SurfaceFlinger. sysd's compositor owns each app's task window and hands the
app process a composition surface on the window channel (ADR 0047,
ADR 0055); andruna-gles makes an `ANativeWindow` of it that HWUI already
renders into (HWUI part 3). Buffers cannot cross processes yet (ADR 0072),
so a libgui buffer queue whose consumer is in sysd is not an option.

HWUI's JNI treats the native objects of these Java classes as libgui's:
`SurfaceControl.mNativeObject` as `android::SurfaceControl*`,
`SurfaceControl.Transaction.mNativeObject` as
`SurfaceComposerClient::Transaction*` (it creates and applies
transactions itself), `BLASTBufferQueue.mNativeObject` as
`android::BLASTBufferQueue*`, and finds a Surface's window through
libandroid's `ANativeWindow_fromSurface`, which it requires at registration
(as `AHardwareBuffer_fromHardwareBuffer`).

## Decision
- **The window service names the surface.** sysd tells the system server
  each task window's main surface id and frame (`window` control lines,
  ADR 0051's channel; ADR 0086). `relayout` of a visible window of that
  package returns a `SurfaceControl` whose layer id is the compositor's
  surface id (metadata keys `0x414e0001`/`0x414e0002` carry it to the
  native constructor), sized to the frame.
- **Andruna's view natives** (`aosp/guest/view`, `libandruna_view.so` in
  the hwui stage, registered by libandroid_runtime before the graphics
  natives, whose registration initializes `SurfaceControl.Transaction`) implement `android.view.Surface`, `SurfaceControl` (with the
  transaction natives), `SurfaceSession` and
  `android.graphics.BLASTBufferQueue`:
  - a `SurfaceControl` is a real libgui `SurfaceControl` without a
    `SurfaceComposerClient`, in libgui's parcel layout with a null client;
  - a transaction is a real libgui transaction;
  - a `BLASTBufferQueue` remembers its control; its `Surface`, like
    `Surface(SurfaceControl)`, is andruna-gles' `ANativeWindow` of the
    compositor surface with the control's layer id
    (`andruna_window_surface`, new in `libandruna_window.so`), one window
    per surface per process, so a recreated queue keeps the renderer's EGL
    surface;
  - every other native method of these classes is registered with a
    default that does nothing and returns 0, false or null, logged once
    per method, instead of throwing `UnsatisfiedLinkError`: they set layer
    properties and query displays, which SurfaceFlinger would serve.
- **No SurfaceFlinger to reach.** Under `ANDRUNA`, libgui's
  `Transaction::apply` drops the transaction and returns `NO_ERROR`
  (`patches/frameworks/native/0003`): it would otherwise wait forever for
  the SurfaceFlinger service. HWUI's `nSetBLASTBufferQueue` gives the
  renderer no queue (`patches/frameworks/base/0005`): frame syncs are not
  taken (`syncNextTransaction` answers false, which `ViewRootImpl`
  handles), merged transactions are applied (dropped).
- **libandroid.so** (hwui stage) holds `ANativeWindow_fromSurface`,
  `ANativeWindow_toSurface` and the two `AHardwareBuffer` conversions
  (null: HardwareBuffer's natives are not built).
- Headless stays: a package without a `window` line, or an invisible
  window, gets no surface; a `Surface` whose compositor surface is not
  there is invalid, so the window lays out and does not draw.

## Consequences
- HWUI draws an activity into its task window through EGL on the
  compositor's swap chain, the path HWUI part 3 measured, with no copy and
  no transaction per frame.
- What an app sets on its window's layer (alpha, crop, position, z order,
  frame rate) has no effect, and commit and completion callbacks of
  transactions are not called; the compositor places the one surface per
  window. Child surfaces (`SurfaceView`, `SurfaceControl` an app builds)
  get controls with no surface: their `Surface` is invalid. Each needs the
  compositor's child surfaces when apps use them.
- CPU rendering into a window (`Surface.lockCanvas`) throws
  `IllegalArgumentException`, as on Android when no buffer can be
  dequeued; `lockHardwareCanvas` works.
- A `Surface` written into a parcel carries no window to another process.
- When cross-process buffers exist (ADR 0072), a SurfaceFlinger-like
  service and libgui's own `BLASTBufferQueue` can replace these natives
  class by class; the window service keeps naming surfaces by id.
