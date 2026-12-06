// libandroid.so's sensor functions (ADR 0113, ADR 0167) on the sensor
// service client (sensor_client.cpp, in libandroid_runtime): the PC's
// sensors as the system server lists them, an event queue per
// ASensorEventQueue on the caller's ALooper, as
// frameworks/base/native/android/sensor.cpp does on libsensor. A device
// without a sensor lists none and ASensorManager_getDefaultSensor answers
// null (compatibility policy rule 3: no sensor is invented). Direct
// channels and additional info events are not offered.

#include <android/looper.h>
#include <android/sensor.h>
#include <errno.h>
#include <stdlib.h>

#include <mutex>
#include <vector>

#include "andruna_sensors.h"

namespace sensors = andruna::sensors;

struct ASensorManager {
    int unused;
};

struct ASensorEventQueue {
    sensors::Queue* queue;
    ALooper* looper;
};

namespace {

ASensorManager g_manager;
std::mutex g_lock;
std::vector<ASensorRef>* g_refs = nullptr;

// ASensor is the client's Sensor.
const sensors::Sensor* S(ASensor const* s) {
    return reinterpret_cast<const sensors::Sensor*>(s);
}

ASensorList refs(const char* pkg) {
    std::lock_guard<std::mutex> g(g_lock);
    if (g_refs == nullptr) {
        const auto& list = sensors::list(pkg);
        auto* v = new std::vector<ASensorRef>();
        for (const auto& s : list) v->push_back(reinterpret_cast<ASensorRef>(&s));
        v->push_back(nullptr);
        g_refs = v;
    }
    return g_refs->data();
}

int count(ASensorList l) {
    int n = 0;
    while (l[n] != nullptr) n++;
    return n;
}

// Reporting modes and the wake-up flag (Sensor::getReportingMode).
constexpr uint32_t kModeMask = 0xE;
constexpr uint32_t kModeShift = 1;
constexpr uint32_t kWakeUp = 1;

}  // namespace

extern "C" {

ASensorManager* ASensorManager_getInstance() {
    return &g_manager;
}

ASensorManager* ASensorManager_getInstanceForPackage(const char* pkg) {
    refs(pkg);
    return &g_manager;
}

int ASensorManager_getSensorList(ASensorManager*, ASensorList* list) {
    ASensorList l = refs(nullptr);
    if (list != nullptr) *list = l;
    return count(l);
}

ssize_t ASensorManager_getDynamicSensorList(ASensorManager*, ASensorList* list) {
    static ASensorRef const kNone[1] = {nullptr};
    if (list != nullptr) *list = kNone;
    return 0;
}

ASensor const* ASensorManager_getDefaultSensorEx(ASensorManager*, int type, bool wakeUp) {
    ASensorList l = refs(nullptr);
    for (int i = 0; l[i] != nullptr; i++) {
        const sensors::Sensor* s = S(l[i]);
        if (s->type == type && ((s->flags & kWakeUp) != 0) == wakeUp) return l[i];
    }
    return nullptr;
}

ASensor const* ASensorManager_getDefaultSensor(ASensorManager* m, int type) {
    // As on Android: the proximity sensor's default is its wake-up one.
    return ASensorManager_getDefaultSensorEx(m, type, type == ASENSOR_TYPE_PROXIMITY);
}

ASensorEventQueue* ASensorManager_createEventQueue(ASensorManager*, ALooper* looper, int ident,
                                                   ALooper_callbackFunc callback, void* data) {
    if (looper == nullptr) return nullptr;
    sensors::Queue* sq = sensors::createQueue("libandroid");
    if (sq == nullptr) return nullptr;
    auto* q = static_cast<ASensorEventQueue*>(calloc(1, sizeof(ASensorEventQueue)));
    if (q == nullptr) {
        sensors::destroyQueue(sq);
        return nullptr;
    }
    q->queue = sq;
    q->looper = looper;
    // As libandroid: the caller's identifier and callback, on the channel.
    ALooper_addFd(looper, sensors::queueFd(sq), ident, ALOOPER_EVENT_INPUT, callback, data);
    return q;
}

int ASensorManager_destroyEventQueue(ASensorManager*, ASensorEventQueue* q) {
    if (q == nullptr) return -EINVAL;
    ALooper_removeFd(q->looper, sensors::queueFd(q->queue));
    sensors::destroyQueue(q->queue);
    free(q);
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

int ASensorEventQueue_registerSensor(ASensorEventQueue* q, ASensor const* s,
                                     int32_t samplingPeriodUs, int64_t maxBatchReportLatencyUs) {
    if (q == nullptr || s == nullptr || samplingPeriodUs < 0 || maxBatchReportLatencyUs < 0) {
        return -EINVAL;
    }
    return sensors::enable(q->queue, S(s)->handle, samplingPeriodUs, maxBatchReportLatencyUs);
}

int ASensorEventQueue_enableSensor(ASensorEventQueue* q, ASensor const* s) {
    if (q == nullptr || s == nullptr) return -EINVAL;
    // libsensor's default: the sensor's minimum delay, no batching.
    return sensors::enable(q->queue, S(s)->handle, S(s)->minDelay, 0);
}

int ASensorEventQueue_disableSensor(ASensorEventQueue* q, ASensor const* s) {
    if (q == nullptr || s == nullptr) return -EINVAL;
    return sensors::disable(q->queue, S(s)->handle);
}

int ASensorEventQueue_setEventRate(ASensorEventQueue* q, ASensor const* s, int32_t usec) {
    if (q == nullptr || s == nullptr || usec < 0) return -EINVAL;
    return sensors::setRate(q->queue, S(s)->handle, usec);
}

int ASensorEventQueue_hasEvents(ASensorEventQueue* q) {
    if (q == nullptr) return -EINVAL;
    return sensors::hasEvents(q->queue) ? 1 : 0;
}

ssize_t ASensorEventQueue_getEvents(ASensorEventQueue* q, ASensorEvent* events, size_t count) {
    if (q == nullptr || events == nullptr) return -EINVAL;
    ssize_t n = sensors::read(q->queue, events, count);
    // No event waiting: 0, as libsensor answers.
    return n == -EAGAIN ? 0 : n;
}

int ASensorEventQueue_requestAdditionalInfoEvents(ASensorEventQueue* q, bool) {
    // No sensor here reports additional info.
    return q == nullptr ? -EINVAL : 0;
}

const char* ASensor_getName(ASensor const* s) {
    return s != nullptr ? S(s)->name.c_str() : nullptr;
}

const char* ASensor_getVendor(ASensor const* s) {
    return s != nullptr ? S(s)->vendor.c_str() : nullptr;
}

int ASensor_getType(ASensor const* s) {
    return s != nullptr ? S(s)->type : ASENSOR_TYPE_INVALID;
}

float ASensor_getResolution(ASensor const* s) {
    return s != nullptr ? S(s)->resolution : ASENSOR_RESOLUTION_INVALID;
}

int ASensor_getMinDelay(ASensor const* s) {
    return s != nullptr ? S(s)->minDelay : ASENSOR_DELAY_INVALID;
}

int ASensor_getFifoMaxEventCount(ASensor const* s) {
    return s != nullptr ? S(s)->fifoMaxEventCount : ASENSOR_FIFO_COUNT_INVALID;
}

int ASensor_getFifoReservedEventCount(ASensor const* s) {
    return s != nullptr ? S(s)->fifoReservedEventCount : ASENSOR_FIFO_COUNT_INVALID;
}

const char* ASensor_getStringType(ASensor const* s) {
    return s != nullptr ? S(s)->stringType.c_str() : nullptr;
}

int ASensor_getReportingMode(ASensor const* s) {
    if (s == nullptr) return AREPORTING_MODE_INVALID;
    return static_cast<int>((S(s)->flags & kModeMask) >> kModeShift);
}

bool ASensor_isWakeUpSensor(ASensor const* s) {
    return s != nullptr && (S(s)->flags & kWakeUp) != 0;
}

bool ASensor_isDirectChannelTypeSupported(ASensor const*, int) {
    return false;
}

int ASensor_getHighestDirectReportRateLevel(ASensor const*) {
    return ASENSOR_DIRECT_RATE_STOP;
}

int ASensor_getHandle(ASensor const* s) {
    return s != nullptr ? S(s)->handle : ASENSOR_INVALID;
}

}  // extern "C"
