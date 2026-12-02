// libjnigraphics.so's AImageDecoder functions (docs/decisions/0121): AOSP's
// imagedecoder.cpp needs HWUI's headers, so it is built into the hwui
// stage's libandruna_view.so (aosp/guest/view/view.cmake); these forward to
// it. The AndroidBitmap_* functions are bitmap.cpp's, built here.

#include <android/imagedecoder.h>

#include "view_forward.h"

namespace {
constexpr int kFail = ANDROID_IMAGE_DECODER_INTERNAL_ERROR;
}

ANDRUNA_VIEW_FORWARD(const char*, AImageDecoder_resultToString, (int result), (result), nullptr)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_createFromAAsset,
                     (AAsset * asset, AImageDecoder** out), (asset, out), kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_createFromFd, (int fd, AImageDecoder** out), (fd, out),
                     kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_createFromBuffer,
                     (const void* buffer, size_t length, AImageDecoder** out),
                     (buffer, length, out), kFail)
ANDRUNA_VIEW_FORWARD(void, AImageDecoder_delete, (AImageDecoder * d), (d), void())
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_setAndroidBitmapFormat, (AImageDecoder * d, int32_t f),
                     (d, f), kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_setUnpremultipliedRequired,
                     (AImageDecoder * d, bool required), (d, required), kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_setDataSpace, (AImageDecoder * d, int32_t dataspace),
                     (d, dataspace), kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_setTargetSize, (AImageDecoder * d, int32_t w, int32_t h),
                     (d, w, h), kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_computeSampledSize,
                     (const AImageDecoder* d, int sampleSize, int32_t* w, int32_t* h),
                     (d, sampleSize, w, h), kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_setCrop, (AImageDecoder * d, ARect crop), (d, crop),
                     kFail)
ANDRUNA_VIEW_FORWARD(const AImageDecoderHeaderInfo*, AImageDecoder_getHeaderInfo,
                     (const AImageDecoder* d), (d), nullptr)
ANDRUNA_VIEW_FORWARD(int32_t, AImageDecoderHeaderInfo_getWidth,
                     (const AImageDecoderHeaderInfo* i), (i), 0)
ANDRUNA_VIEW_FORWARD(int32_t, AImageDecoderHeaderInfo_getHeight,
                     (const AImageDecoderHeaderInfo* i), (i), 0)
ANDRUNA_VIEW_FORWARD(const char*, AImageDecoderHeaderInfo_getMimeType,
                     (const AImageDecoderHeaderInfo* i), (i), nullptr)
ANDRUNA_VIEW_FORWARD(int32_t, AImageDecoderHeaderInfo_getAndroidBitmapFormat,
                     (const AImageDecoderHeaderInfo* i), (i), 0)
ANDRUNA_VIEW_FORWARD(int, AImageDecoderHeaderInfo_getAlphaFlags,
                     (const AImageDecoderHeaderInfo* i), (i), kFail)
ANDRUNA_VIEW_FORWARD(int32_t, AImageDecoderHeaderInfo_getDataSpace,
                     (const AImageDecoderHeaderInfo* i), (i), 0)
ANDRUNA_VIEW_FORWARD(size_t, AImageDecoder_getMinimumStride, (AImageDecoder * d), (d), 0)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_decodeImage,
                     (AImageDecoder * d, void* pixels, size_t stride, size_t size),
                     (d, pixels, stride, size), kFail)
ANDRUNA_VIEW_FORWARD(bool, AImageDecoder_isAnimated, (AImageDecoder * d), (d), false)
ANDRUNA_VIEW_FORWARD(int32_t, AImageDecoder_getRepeatCount, (AImageDecoder * d), (d), 0)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_advanceFrame, (AImageDecoder * d), (d), kFail)
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_rewind, (AImageDecoder * d), (d), kFail)
ANDRUNA_VIEW_FORWARD(AImageDecoderFrameInfo*, AImageDecoderFrameInfo_create, (), (), nullptr)
ANDRUNA_VIEW_FORWARD(void, AImageDecoderFrameInfo_delete, (AImageDecoderFrameInfo * i), (i),
                     void())
ANDRUNA_VIEW_FORWARD(int, AImageDecoder_getFrameInfo,
                     (AImageDecoder * d, AImageDecoderFrameInfo* i), (d, i), kFail)
ANDRUNA_VIEW_FORWARD(int64_t, AImageDecoderFrameInfo_getDuration,
                     (const AImageDecoderFrameInfo* i), (i), 0)
ANDRUNA_VIEW_FORWARD(ARect, AImageDecoderFrameInfo_getFrameRect,
                     (const AImageDecoderFrameInfo* i), (i), ARect{})
ANDRUNA_VIEW_FORWARD(bool, AImageDecoderFrameInfo_hasAlphaWithinBounds,
                     (const AImageDecoderFrameInfo* i), (i), false)
ANDRUNA_VIEW_FORWARD(int32_t, AImageDecoderFrameInfo_getDisposeOp,
                     (const AImageDecoderFrameInfo* i), (i), 0)
ANDRUNA_VIEW_FORWARD(int32_t, AImageDecoderFrameInfo_getBlendOp,
                     (const AImageDecoderFrameInfo* i), (i), 0)
ANDRUNA_VIEW_FORWARD(void, AImageDecoder_setInternallyHandleDisposePrevious,
                     (AImageDecoder * d, bool handle), (d, handle), void())
