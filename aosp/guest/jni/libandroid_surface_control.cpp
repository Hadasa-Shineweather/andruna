// libandroid.so's ASurfaceControl and ASurfaceTransaction (docs/decisions/0121).
// They work on the layer tree of Andruna's view natives (child surfaces of
// the window's compositor surface, ADR 0120), which live in the hwui stage's
// libandruna_view.so; these forward to it.

#include <android/surface_control.h>
#include <android/surface_control_jni.h>

#include "view_forward.h"

using SC = ASurfaceControl;
using ST = ASurfaceTransaction;
using Stats = ASurfaceTransactionStats;

ANDRUNA_VIEW_FORWARD(SC*, ASurfaceControl_createFromWindow,
                     (ANativeWindow * parent, const char* name), (parent, name), nullptr)
ANDRUNA_VIEW_FORWARD(SC*, ASurfaceControl_create, (SC * parent, const char* name),
                     (parent, name), nullptr)
ANDRUNA_VIEW_FORWARD(void, ASurfaceControl_acquire, (SC * sc), (sc), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceControl_release, (SC * sc), (sc), void())
ANDRUNA_VIEW_FORWARD(SC*, ASurfaceControl_fromJava, (JNIEnv * env, jobject object),
                     (env, object), nullptr)

ANDRUNA_VIEW_FORWARD(ST*, ASurfaceTransaction_create, (), (), nullptr)
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_delete, (ST * t), (t), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_apply, (ST * t), (t), void())
ANDRUNA_VIEW_FORWARD(ST*, ASurfaceTransaction_fromJava, (JNIEnv * env, jobject object),
                     (env, object), nullptr)

ANDRUNA_VIEW_FORWARD(int64_t, ASurfaceTransactionStats_getLatchTime, (Stats * s), (s), -1)
ANDRUNA_VIEW_FORWARD(int, ASurfaceTransactionStats_getPresentFenceFd, (Stats * s), (s), -1)
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransactionStats_getASurfaceControls,
                     (Stats * s, SC*** out, size_t* size), (s, out, size), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransactionStats_releaseASurfaceControls, (SC * *controls),
                     (controls), void())
ANDRUNA_VIEW_FORWARD(int64_t, ASurfaceTransactionStats_getAcquireTime, (Stats * s, SC* sc),
                     (s, sc), -1)
ANDRUNA_VIEW_FORWARD(int, ASurfaceTransactionStats_getPreviousReleaseFenceFd,
                     (Stats * s, SC* sc), (s, sc), -1)

ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setOnComplete,
                     (ST * t, void* context, ASurfaceTransaction_OnComplete func),
                     (t, context, func), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setOnCommit,
                     (ST * t, void* context, ASurfaceTransaction_OnCommit func),
                     (t, context, func), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_reparent, (ST * t, SC* sc, SC* parent),
                     (t, sc, parent), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setVisibility,
                     (ST * t, SC* sc, enum ASurfaceTransactionVisibility v), (t, sc, v), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setZOrder, (ST * t, SC* sc, int32_t z),
                     (t, sc, z), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setBuffer,
                     (ST * t, SC* sc, AHardwareBuffer* buffer, int fence),
                     (t, sc, buffer, fence), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setBufferWithRelease,
                     (ST * t, SC* sc, AHardwareBuffer* buffer, int fence, void* context,
                      ASurfaceTransaction_OnBufferRelease func),
                     (t, sc, buffer, fence, context, func), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setColor,
                     (ST * t, SC* sc, float r, float g, float b, float a, enum ADataSpace ds),
                     (t, sc, r, g, b, a, ds), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setGeometry,
                     (ST * t, SC* sc, const ARect& source, const ARect& destination,
                      int32_t transform),
                     (t, sc, source, destination, transform), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setCrop, (ST * t, SC* sc, const ARect& crop),
                     (t, sc, crop), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setPosition, (ST * t, SC* sc, int32_t x, int32_t y),
                     (t, sc, x, y), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setBufferTransform,
                     (ST * t, SC* sc, int32_t transform), (t, sc, transform), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setScale, (ST * t, SC* sc, float x, float y),
                     (t, sc, x, y), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setBufferTransparency,
                     (ST * t, SC* sc, enum ASurfaceTransactionTransparency v), (t, sc, v), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setDamageRegion,
                     (ST * t, SC* sc, const ARect* rects, uint32_t count), (t, sc, rects, count),
                     void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setDesiredPresentTime, (ST * t, int64_t time),
                     (t, time), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setBufferAlpha, (ST * t, SC* sc, float alpha),
                     (t, sc, alpha), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setBufferDataSpace,
                     (ST * t, SC* sc, enum ADataSpace ds), (t, sc, ds), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setHdrMetadata_smpte2086,
                     (ST * t, SC* sc, struct AHdrMetadata_smpte2086* m), (t, sc, m), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setHdrMetadata_cta861_3,
                     (ST * t, SC* sc, struct AHdrMetadata_cta861_3* m), (t, sc, m), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setExtendedRangeBrightness,
                     (ST * t, SC* sc, float current, float desired), (t, sc, current, desired),
                     void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setDesiredHdrHeadroom,
                     (ST * t, SC* sc, float headroom), (t, sc, headroom), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setFrameRate,
                     (ST * t, SC* sc, float rate, int8_t compatibility),
                     (t, sc, rate, compatibility), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setFrameRateWithChangeStrategy,
                     (ST * t, SC* sc, float rate, int8_t compatibility, int8_t strategy),
                     (t, sc, rate, compatibility, strategy), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_clearFrameRate, (ST * t, SC* sc), (t, sc), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setEnableBackPressure,
                     (ST * t, SC* sc, bool enable), (t, sc, enable), void())
ANDRUNA_VIEW_FORWARD(void, ASurfaceTransaction_setFrameTimeline, (ST * t, AVsyncId id), (t, id),
                     void())
