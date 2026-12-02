// libandroid.so's sensor functions (ADR 0113) until Andruna reads the PC's
// sensors (phase 6): the sensor manager reports no sensors, as on a device
// that has none (compatibility policy rule 3: no sensor is invented).
// ASensorManager_getDefaultSensor answers null, the sensor lists are
// empty, an event queue can be created and has no events, and enabling a
// sensor fails with -EINVAL because there is no valid sensor to enable.

#include <android/looper.h>
#include <android/sensor.h>
#include <errno.h>
#include <stdlib.h>

struct ASensorManager {
    int unused;
};

struct ASensorEventQueue {
    ALooper* looper;
};

namespace {
ASensorManager g_manager;
}  // namespace

extern "C" {

ASensorManager* ASensorManager_getInstance() {
    return &g_manager;
}

ASensorManager* ASensorManager_getInstanceForPackage(const char*) {
    return &g_manager;
}

int ASensorManager_getSensorList(ASensorManager*, ASensorList* list) {
    static ASensorRef const kNone[1] = {nullptr};
    if (list != nullptr) *list = kNone;
    return 0;
}

ssize_t ASensorManager_getDynamicSensorList(ASensorManager*, ASensorList* list) {
    static ASensorRef const kNone[1] = {nullptr};
    if (list != nullptr) *list = kNone;
    return 0;
}

ASensor const* ASensorManager_getDefaultSensor(ASensorManager*, int) {
    return nullptr;
}

ASensor const* ASensorManager_getDefaultSensorEx(ASensorManager*, int, bool) {
    return nullptr;
}

ASensorEventQueue* ASensorManager_createEventQueue(ASensorManager*, ALooper* looper, int,
                                                   ALooper_callbackFunc, void*) {
    ASensorEventQueue* q = static_cast<ASensorEventQueue*>(calloc(1, sizeof(ASensorEventQueue)));
    if (q != nullptr) q->looper = looper;
    return q;
}

int ASensorManager_destroyEventQueue(ASensorManager*, ASensorEventQueue* queue) {
    free(queue);
    return 0;
}

int ASensorManager_createSharedMemoryDirectChannel(ASensorManager*, int, size_t) {
    return -EINVAL;
}

int ASensorManager_createHardwareBufferDirectChannel(ASensorManager*, AHardwareBuffer const*,
                                                      size_t) {
    return -EINVAL;
}

void ASensorManager_destroyDirectChannel(ASensorManager*, int) {}

int ASensorManager_configureDirectReport(ASensorManager*, ASensor const*, int, int) {
    return -EINVAL;
}

int ASensorEventQueue_registerSensor(ASensorEventQueue*, ASensor const*, int32_t, int64_t) {
    return -EINVAL;
}

int ASensorEventQueue_enableSensor(ASensorEventQueue*, ASensor const*) {
    return -EINVAL;
}

int ASensorEventQueue_disableSensor(ASensorEventQueue*, ASensor const*) {
    return -EINVAL;
}

int ASensorEventQueue_setEventRate(ASensorEventQueue*, ASensor const*, int32_t) {
    return -EINVAL;
}

int ASensorEventQueue_hasEvents(ASensorEventQueue*) {
    return 0;
}

ssize_t ASensorEventQueue_getEvents(ASensorEventQueue*, ASensorEvent*, size_t) {
    return 0;
}

int ASensorEventQueue_requestAdditionalInfoEvents(ASensorEventQueue*, bool) {
    return -EINVAL;
}

// No sensor exists, so no valid ASensor reaches these.
const char* ASensor_getName(ASensor const*) {
    return nullptr;
}

const char* ASensor_getVendor(ASensor const*) {
    return nullptr;
}

int ASensor_getType(ASensor const*) {
    return ASENSOR_TYPE_INVALID;
}

float ASensor_getResolution(ASensor const*) {
    return ASENSOR_RESOLUTION_INVALID;
}

int ASensor_getMinDelay(ASensor const*) {
    return ASENSOR_DELAY_INVALID;
}

int ASensor_getFifoMaxEventCount(ASensor const*) {
    return ASENSOR_FIFO_COUNT_INVALID;
}

int ASensor_getFifoReservedEventCount(ASensor const*) {
    return ASENSOR_FIFO_COUNT_INVALID;
}

const char* ASensor_getStringType(ASensor const*) {
    return nullptr;
}

int ASensor_getReportingMode(ASensor const*) {
    return AREPORTING_MODE_INVALID;
}

bool ASensor_isWakeUpSensor(ASensor const*) {
    return false;
}

bool ASensor_isDirectChannelTypeSupported(ASensor const*, int) {
    return false;
}

int ASensor_getHighestDirectReportRateLevel(ASensor const*) {
    return ASENSOR_DIRECT_RATE_STOP;
}

int ASensor_getHandle(ASensor const*) {
    return ASENSOR_INVALID;
}

}  // extern "C"
