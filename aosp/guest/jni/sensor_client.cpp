// Andruna: the sensor service's client (ADR 0167); see andruna_sensors.h.
// The parcels are ISensorServer's and ISensorEventConnection's
// (frameworks/native/libs/sensor), written by hand: the methods
// SensorManager and SensorEventQueue use.

#include "andruna_sensors.h"

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#include <mutex>

#include <android/log.h>
#include <binder/IBinder.h>
#include <binder/IServiceManager.h>
#include <binder/Parcel.h>
#include <utils/String16.h>
#include <utils/String8.h>

namespace andruna::sensors {

namespace {

constexpr const char* kTag = "AndrunaSensors";
// ISensorServer.
constexpr uint32_t kGetSensorList = android::IBinder::FIRST_CALL_TRANSACTION;
constexpr uint32_t kCreateConnection = android::IBinder::FIRST_CALL_TRANSACTION + 1;
// ISensorEventConnection.
constexpr uint32_t kGetChannel = android::IBinder::FIRST_CALL_TRANSACTION;
constexpr uint32_t kEnableDisable = android::IBinder::FIRST_CALL_TRANSACTION + 1;
constexpr uint32_t kSetEventRate = android::IBinder::FIRST_CALL_TRANSACTION + 2;
constexpr uint32_t kFlush = android::IBinder::FIRST_CALL_TRANSACTION + 3;
constexpr uint32_t kDestroy = android::IBinder::FIRST_CALL_TRANSACTION + 5;

// sensors_event_t of a 64-bit process, as sysd writes it.
static_assert(sizeof(ASensorEvent) == 104, "ASensorEvent is 104 bytes");

const android::String16& serverDescriptor() {
    static const android::String16 d("android.gui.SensorServer");
    return d;
}

const android::String16& connectionDescriptor() {
    static const android::String16 d("android.gui.SensorEventConnection");
    return d;
}

android::sp<android::IBinder> server() {
    return android::defaultServiceManager()->checkService(android::String16("sensorservice"));
}

// Reads Sensor::flatten's fields from `p`, `size` bytes.
class Flat {
  public:
    Flat(const uint8_t* p, size_t size) : mP(p), mLeft(size) {}

    bool ok() const { return mOk; }

    template <typename T>
    T get() {
        T v{};
        if (mLeft < sizeof(T)) {
            mOk = false;
            return v;
        }
        memcpy(&v, mP, sizeof(T));
        mP += sizeof(T);
        mLeft -= sizeof(T);
        return v;
    }

    std::string str() {
        uint32_t n = get<uint32_t>();
        size_t padded = (static_cast<size_t>(n) + 3) & ~size_t{3};
        if (!mOk || mLeft < padded) {
            mOk = false;
            return {};
        }
        std::string s(reinterpret_cast<const char*>(mP), n);
        mP += padded;
        mLeft -= padded;
        return s;
    }

  private:
    const uint8_t* mP;
    size_t mLeft;
    bool mOk = true;
};

bool readSensor(const android::Parcel& r, Sensor* s) {
    int32_t len = r.readInt32();
    int32_t fds = r.readInt32();
    if (len < 0 || fds != 0) return false;
    const void* buf = r.readInplace((static_cast<size_t>(len) + 3) & ~size_t{3});
    if (buf == nullptr) return false;
    Flat f(static_cast<const uint8_t*>(buf), static_cast<size_t>(len));
    s->name = f.str();
    s->vendor = f.str();
    s->version = f.get<int32_t>();
    s->handle = f.get<int32_t>();
    s->type = f.get<int32_t>();
    s->minValue = f.get<float>();
    s->maxValue = f.get<float>();
    s->resolution = f.get<float>();
    s->power = f.get<float>();
    s->minDelay = f.get<int32_t>();
    s->fifoReservedEventCount = f.get<int32_t>();
    s->fifoMaxEventCount = f.get<int32_t>();
    s->stringType = f.str();
    s->requiredPermission = f.str();
    f.get<uint8_t>();  // requiredPermissionRuntime
    f.get<int32_t>();  // requiredAppOp
    s->maxDelay = f.get<int32_t>();
    s->flags = f.get<uint32_t>();
    f.get<uint64_t>();  // uuid
    f.get<uint64_t>();
    s->id = f.get<int32_t>();
    return f.ok();
}

std::mutex gListLock;
std::vector<Sensor>* gList = nullptr;

}  // namespace

class Queue {
  public:
    android::sp<android::IBinder> conn;
    int fd = -1;
};

const std::vector<Sensor>& list(const char* opPackage) {
    std::lock_guard<std::mutex> g(gListLock);
    if (gList != nullptr) return *gList;
    auto* v = new std::vector<Sensor>();
    android::sp<android::IBinder> s = server();
    if (s != nullptr) {
        android::Parcel d, r;
        d.writeInterfaceToken(serverDescriptor());
        d.writeString16(android::String16(opPackage != nullptr ? opPackage : ""));
        if (s->transact(kGetSensorList, d, &r) == android::NO_ERROR) {
            uint32_t n = r.readUint32();
            if (n <= r.dataAvail()) {
                for (uint32_t i = 0; i < n; i++) {
                    Sensor x;
                    if (!readSensor(r, &x)) {
                        __android_log_print(ANDROID_LOG_ERROR, kTag, "bad sensor list");
                        v->clear();
                        break;
                    }
                    v->push_back(std::move(x));
                }
            }
        }
    } else {
        __android_log_print(ANDROID_LOG_WARN, kTag, "no sensor service");
    }
    gList = v;
    return *gList;
}

const Sensor* find(int32_t handle) {
    for (const Sensor& s : list(nullptr)) {
        if (s.handle == handle) return &s;
    }
    return nullptr;
}

Queue* createQueue(const char* clientName) {
    android::sp<android::IBinder> s = server();
    if (s == nullptr) return nullptr;
    android::Parcel d, r;
    d.writeInterfaceToken(serverDescriptor());
    d.writeString8(android::String8(clientName != nullptr ? clientName : ""));
    d.writeInt32(0);  // SensorManager::NORMAL
    d.writeString16(android::String16(clientName != nullptr ? clientName : ""));
    d.writeString16(android::String16(""));  // attribution tag
    if (s->transact(kCreateConnection, d, &r) != android::NO_ERROR) return nullptr;
    android::sp<android::IBinder> conn = r.readStrongBinder();
    if (conn == nullptr) return nullptr;
    android::Parcel cd, cr;
    cd.writeInterfaceToken(connectionDescriptor());
    if (conn->transact(kGetChannel, cd, &cr) != android::NO_ERROR) return nullptr;
    int got = cr.readFileDescriptor();
    if (got < 0) {
        __android_log_print(ANDROID_LOG_WARN, kTag, "no event channel");
        return nullptr;
    }
    int fd = fcntl(got, F_DUPFD_CLOEXEC, 0);
    if (fd < 0) return nullptr;
    fcntl(fd, F_SETFL, O_NONBLOCK);
    Queue* q = new Queue();
    q->conn = conn;
    q->fd = fd;
    return q;
}

int queueFd(Queue* q) {
    return q != nullptr ? q->fd : -1;
}

static int call(Queue* q, uint32_t code, android::Parcel& d) {
    if (q == nullptr) return -EINVAL;
    android::Parcel r;
    android::status_t st = q->conn->transact(code, d, &r);
    if (st != android::NO_ERROR) return st;
    return r.readInt32();
}

int enable(Queue* q, int32_t handle, int64_t periodUs, int64_t latencyUs) {
    android::Parcel d;
    d.writeInterfaceToken(connectionDescriptor());
    d.writeInt32(handle);
    d.writeInt32(1);
    d.writeInt64(periodUs * 1000);
    d.writeInt64(latencyUs * 1000);
    d.writeInt32(0);
    return call(q, kEnableDisable, d);
}

int disable(Queue* q, int32_t handle) {
    android::Parcel d;
    d.writeInterfaceToken(connectionDescriptor());
    d.writeInt32(handle);
    d.writeInt32(0);
    d.writeInt64(0);
    d.writeInt64(0);
    d.writeInt32(0);
    return call(q, kEnableDisable, d);
}

int setRate(Queue* q, int32_t handle, int64_t periodUs) {
    android::Parcel d;
    d.writeInterfaceToken(connectionDescriptor());
    d.writeInt32(handle);
    d.writeInt64(periodUs * 1000);
    return call(q, kSetEventRate, d);
}

int flush(Queue* q) {
    android::Parcel d;
    d.writeInterfaceToken(connectionDescriptor());
    return call(q, kFlush, d);
}

ssize_t read(Queue* q, ASensorEvent* events, size_t count) {
    if (q == nullptr) return -EINVAL;
    size_t n = 0;
    while (n < count) {
        // One event per message.
        ssize_t got = recv(q->fd, &events[n], sizeof(ASensorEvent), MSG_DONTWAIT);
        if (got == static_cast<ssize_t>(sizeof(ASensorEvent))) {
            n++;
            continue;
        }
        if (got < 0 && errno == EINTR) continue;
        if (got < 0 && n == 0) return errno == EAGAIN || errno == EWOULDBLOCK ? -EAGAIN : -errno;
        break;
    }
    return n > 0 ? static_cast<ssize_t>(n) : -EAGAIN;
}

bool hasEvents(Queue* q) {
    if (q == nullptr) return false;
    pollfd p{q->fd, POLLIN, 0};
    return poll(&p, 1, 0) > 0 && (p.revents & POLLIN) != 0;
}

void destroyQueue(Queue* q) {
    if (q == nullptr) return;
    android::Parcel d, r;
    // BpSensorEventConnection::destroy sends no interface token.
    q->conn->transact(kDestroy, d, &r);
    close(q->fd);
    delete q;
}

}  // namespace andruna::sensors
