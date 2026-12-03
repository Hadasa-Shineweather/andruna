// Andruna: the image queues behind android.media.ImageReader (ADR 0156).
//
// On Android an ImageReader is the consumer end of a BufferQueue of
// gralloc buffers. Andruna's gralloc has no YCbCr or BLOB buffers (ADR
// 0072), so an ImageReader's Surface is an ANativeWindow of this file whose
// images are in CPU memory. Producers:
//
// - the camera (camera2_device.cpp) posts its frames with postNv12 (YUV,
//   PRIVATE) and its JPEG pictures with postBytes (BLOB);
// - code that draws with the CPU (Surface.lockCanvas, ANativeWindow_lock)
//   locks and posts RGBA_8888, RGBX_8888, BGRA_8888 and RGB_565 images.
//
// Producers that need graphic buffers (EGL, a video decoder's output, a
// virtual display) are refused: dequeueBuffer fails with -ENOSYS.

#pragma once

#include <stddef.h>
#include <stdint.h>
#include <system/window.h>

namespace andruna_image {

struct Queue;

// The queue behind `w`, or null when `w` is another kind of window.
Queue* queueOf(ANativeWindow* w);

int width(const Queue* q);
int height(const Queue* q);
int halFormat(const Queue* q);  // HAL_PIXEL_FORMAT_*
int dataspace(const Queue* q);

// Posts an NV12 frame of the queue's size (YCbCr_420_888 and PRIVATE
// queues). 0; -ENOBUFS when the consumer holds every image (the frame is
// dropped); -ENODEV when the reader was closed; -EINVAL for another format
// or size.
int postNv12(Queue* q, const uint8_t* nv12, int w, int h, int64_t timestampNs);
// Posts encoded bytes (a BLOB queue: JPEG). Same results.
int postBytes(Queue* q, const uint8_t* bytes, size_t size, int64_t timestampNs);

}  // namespace andruna_image
