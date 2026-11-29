# 0061 - Generated graphics headers: AIDL with the host compiler, HIDL enums from a script

**Status:** accepted, 2026-11-29

## Context
`<ui/GraphicTypes.h>` (frameworks/native libui) is included, directly or
through `<gui/SurfaceComposerClient.h>`, by most of HWUI, libui and libgui.
It needs two kinds of generated headers from hardware/interfaces:

- the AIDL package `android.hardware.graphics.common` (NDK backend,
  `aidl/android/hardware/graphics/common/*.h`): `BlendMode`, `Dataspace`,
  `Hdr`, `PixelFormat`, `BufferUsage`, `Rect`, `StandardMetadataType` and
  others, as Soong's `android.hardware.graphics.common-V*-ndk` produces;
- the HIDL packages `android.hardware.graphics.common@1.0`, `@1.1` and
  `@1.2` (`android/hardware/graphics/common/1.x/types.h`), whose enums are
  `ui::ColorMode`, `ui::Dataspace`, `ui::PixelFormat` and
  `ui::RenderIntent`. These aliases are part of libui's and libgui's API,
  so dropping them would mean patching hundreds of uses.

libgui adds its own AIDL interfaces (`android.gui`, cpp backend) for
SurfaceFlinger, transactions and listeners. hidl-gen is a separate
compiler with its own runtime (libhidlbase, libhwbinder); Andruna builds
neither, and the HIDL interfaces of these packages (structs, unions,
`vec`, `handle`) are not used by the code Andruna builds.

## Decision
- **AIDL**: hardware/interfaces is fetched at the pinned tag. The guest
  build generates the NDK backend of `android.hardware.graphics.common`
  (the frozen version Soong's `-ndk_shared` default selects, from its
  `aidl_api` snapshot) and the cpp backend of libgui's `android.gui`
  interfaces with the host `aidl` (ADR 0026), with Soong's flags. The
  packages they import come along at the versions Soong picks:
  `android.hardware.common` 2, and for libtonemap's header
  `android.hardware.graphics.composer3` 5 with `android.hardware.drm.common`
  1. Nothing generated is committed.
- **HIDL**: the `types.h` of graphics.common 1.0 to 1.2 are written by
  `aosp/tools/hidl_types_h.py` from the `types.hal` files: only the
  enums, in hidl-gen's form (`enum class Name : underlying`, inherited
  members first, values evaluated, the bitwise operators and `toString`
  hidl-gen emits). Structs, unions and typedefs of HIDL containers are
  not generated; each header lists them in a comment, so a use fails to
  compile instead of meeting a different type. No hidl-gen, libhidlbase
  or libhwbinder.
- libgui's `IGraphicBufferProducer` and `IProducerListener` are hybrid
  binder/HIDL interfaces; a patch gated on `ANDRUNA`
  (`patches/frameworks/native`) makes them plain binder interfaces and
  leaves out `Surface::fromHidl` and the HIDL bufferqueue bridges
  (`bufferqueue/1.0`, `bufferqueue/2.0`), which only media codecs use.
- The host aidl needs one small patch (`patches/system/tools/aidl`,
  gated on `ANDRUNA`): 64-bit constant expressions counted leading zeros
  with `__builtin_clzl`, 32 bits on LLP64 Windows, and rejected
  `BufferUsage`'s `1L << 48` constants.
- aconfig flag headers also get the function-like macro
  (`PACKAGE(FLAG)`) aconfig's C++ backend defines, which libgui uses.

## Consequences
- HWUI, libui and libgui compile against the same enum values and names
  as on a device; a new tag regenerates them.
- Anything in Andruna that needs a HIDL struct or interface from these
  packages fails at compile time and needs a new decision (hidl-gen and
  its runtime, or a patch).
- The script follows hidl-gen's output for enums only; it is checked by
  compiling HWUI, libui and libgui against it (libui's `StaticAsserts.cpp`
  compares a pixel format of libui with the AIDL enum).
