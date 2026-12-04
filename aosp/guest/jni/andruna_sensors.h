// Andruna: the client side of the sensor service (ADR 0167), shared by
// SystemSensorManager's natives (libandroid_runtime, sensor_jni.cpp) and
// the NDK's ASensorManager (libandroid, sensor_ndk.cpp).
//
// The service is the system server's `sensorservice`, which speaks the
// native ISensorServer and ISensorEventConnection interfaces of
// frameworks/native/libs/sensor (the same transaction codes and parcels).
// Each event queue is one connection; its channel (Android's BitTube) is a
// sequenced-packet socket on which sysd writes one ASensorEvent per
// message.

#pragma once

#include <android/sensor.h>
#include <stdint.h>
#include <sys/types.h>

#include <string>
#include <vector>

#define ANDRUNA_SENSORS_API __attribute__((visibility("default")))

namespace andruna::sensors {

// A sensor as the service describes it (Sensor::flatten's fields).
struct Sensor {
    std::string name;
    std::string vendor;
    int32_t version = 0;
    int32_t handle = 0;
    int32_t type = 0;
    float minValue = 0;
    float maxValue = 0;
    float resolution = 0;
    float power = 0;
    int32_t minDelay = 0;
    int32_t fifoReservedEventCount = 0;
    int32_t fifoMaxEventCount = 0;
    std::string stringType;
    std::string requiredPermission;
    int32_t maxDelay = 0;
    uint32_t flags = 0;
    int32_t id = 0;
};

// The sensors of this device for `opPackage`, asked once per process
// (none when the service is not there). The objects live as long as the
// process.
ANDRUNA_SENSORS_API const std::vector<Sensor>& list(const char* opPackage);

// The sensor with `handle`, or nullptr.
ANDRUNA_SENSORS_API const Sensor* find(int32_t handle);

class Queue;

// A new event queue (a connection of the service), or nullptr.
ANDRUNA_SENSORS_API Queue* createQueue(const char* clientName);
// The descriptor to wait on for events.
ANDRUNA_SENSORS_API int queueFd(Queue* q);
// status_t values: 0, or a negative errno.
ANDRUNA_SENSORS_API int enable(Queue* q, int32_t handle, int64_t periodUs, int64_t latencyUs);
ANDRUNA_SENSORS_API int disable(Queue* q, int32_t handle);
ANDRUNA_SENSORS_API int setRate(Queue* q, int32_t handle, int64_t periodUs);
ANDRUNA_SENSORS_API int flush(Queue* q);
// Up to `count` events without waiting; -EAGAIN when there are none.
ANDRUNA_SENSORS_API ssize_t read(Queue* q, ASensorEvent* events, size_t count);
// Whether events are waiting.
ANDRUNA_SENSORS_API bool hasEvents(Queue* q);
// Ends the connection and closes the channel.
ANDRUNA_SENSORS_API void destroyQueue(Queue* q);

}  // namespace andruna::sensors
