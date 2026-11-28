/*
 * An app's view of the system input services (andruna_inputd, ADR 0054),
 * through Binder with the parcels the framework's Java proxies write and
 * read:
 *
 *   input:        getInputDeviceIds, getInputDevice (the Java InputDevice
 *                 parcel, its KeyCharacterMap read with libinput's
 *                 KeyCharacterMap::readFromParcel as the framework's JNI
 *                 does), getKeyCharacterMap
 *   input_method: addClient and startInputOrWindowGainedFocus with an
 *                 editor's IRemoteInputConnection (a local binder here);
 *                 then the IME text the compositor sends arrives on it as
 *                 setComposingText / commitText / finishComposingText
 *
 * Output (stdout): IDS ..., DEVICE ..., RANGE ..., KCM ..., IME_READY,
 * then one IC line per input connection call, and DONE after the expected
 * number of calls (argv[1], default 3).
 */

#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#include <atomic>
#include <string>

#include <binder/Binder.h>
#include <binder/IPCThreadState.h>
#include <binder/IServiceManager.h>
#include <binder/Parcel.h>
#include <binder/ProcessState.h>
#include <input/KeyCharacterMap.h>
#include <utils/String16.h>
#include <utils/String8.h>

#include "IInputManager_codes.h"
#include "IInputMethodManager_codes.h"
#include "IRemoteInputConnection_codes.h"

using namespace android;

static const char16_t* kInputManager = u"android.hardware.input.IInputManager";
static const char16_t* kImm = u"com.android.internal.view.IInputMethodManager";
static const char16_t* kRic = u"com.android.internal.inputmethod.IRemoteInputConnection";

static std::atomic<int> gCalls{0};

static std::string str8(const char16_t* s, size_t n) {
    return std::string(String8(s, n).c_str());
}

// The editor's input connection, as RemoteInputConnectionImpl's stub reads
// the calls.
class FakeConnection : public BBinder {
protected:
    status_t onTransact(uint32_t code, const Parcel& data, Parcel* reply,
                        uint32_t flags) override {
        if (code < FIRST_CALL_TRANSACTION || code > LAST_CALL_TRANSACTION) {
            return BBinder::onTransact(code, data, reply, flags);
        }
        if (!data.enforceInterface(String16(kRic))) return PERMISSION_DENIED;
        int32_t nonNull = data.readInt32();
        int32_t session = nonNull ? data.readInt32() : -1;
        using namespace remote_input_connection;
        std::string name, text;
        int32_t cursor = 0;
        if (code == TRANSACTION_setComposingText || code == TRANSACTION_commitText) {
            name = code == TRANSACTION_commitText ? "commitText" : "setComposingText";
            if (data.readInt32() != 0) {
                int32_t kind = data.readInt32();
                size_t n = 0;
                const char* s = data.readString8Inplace(&n);
                text = s ? std::string(s, n) : "";
                if (kind != 1) name += "(spanned)";
            }
            cursor = data.readInt32();
        } else if (code == TRANSACTION_finishComposingText) {
            name = "finishComposingText";
        } else {
            name = "code" + std::to_string(code);
        }
        printf("IC %s session=%d flags=%s cursor=%d text=%s\n", name.c_str(), session,
               (flags & FLAG_ONEWAY) ? "oneway" : "sync", cursor, text.c_str());
        fflush(stdout);
        ++gCalls;
        return OK;
    }
};

static sp<IBinder> service(const char* name) {
    sp<IBinder> b = defaultServiceManager()->waitForService(String16(name));
    if (b == nullptr) {
        fprintf(stderr, "no %s service\n", name);
        exit(1);
    }
    return b;
}

static bool call(const sp<IBinder>& b, uint32_t code, const Parcel& data, Parcel* reply) {
    status_t s = b->transact(code, data, reply);
    if (s != OK) {
        fprintf(stderr, "transact %u: %d\n", code, s);
        return false;
    }
    int32_t ex = reply->readExceptionCode();
    if (ex != 0) {
        fprintf(stderr, "transact %u: exception %d\n", code, ex);
        return false;
    }
    return true;
}

// android.view.InputDevice(Parcel), as the framework reads it.
static bool readDevice(Parcel& r) {
    int32_t kcmDevice = r.readInt32();
    std::unique_ptr<KeyCharacterMap> kcm;
    if (r.readBool()) kcm = KeyCharacterMap::readFromParcel(&r);
    int32_t id = r.readInt32();
    r.readInt32();  // generation
    r.readInt32();  // controller
    size_t n = 0;
    const char16_t* name = r.readString16Inplace(&n);
    std::string nm = name ? str8(name, n) : "";
    r.readInt32();
    r.readInt32();
    r.readInt32();
    const char16_t* desc = r.readString16Inplace(&n);
    std::string ds = desc ? str8(desc, n) : "";
    r.readInt32();  // external
    int32_t isVirtual = r.readInt32();
    int32_t sources = r.readInt32();
    int32_t kbType = r.readInt32();
    r.readString8Inplace(&n);  // language tag
    r.readString8Inplace(&n);  // layout type
    for (int i = 0; i < 4; i++) r.readInt32();
    r.readInt32();  // usi major
    r.readInt32();  // usi minor
    int32_t display = r.readInt32();
    int32_t enabled = r.readInt32();
    int32_t ranges = r.readInt32();
    printf("DEVICE id=%d kcmDevice=%d name=%s descriptor=%s virtual=%d sources=%d keyboard=%d "
           "display=%d enabled=%d ranges=%d kcm=%s\n",
           id, kcmDevice, nm.c_str(), ds.c_str(), isVirtual, sources, kbType, display, enabled,
           ranges, kcm ? "yes" : "no");
    for (int i = 0; i < ranges; i++) {
        int32_t axis = r.readInt32();
        int32_t src = r.readInt32();
        float mn = r.readFloat(), mx = r.readFloat();
        r.readFloat();
        r.readFloat();
        r.readFloat();
        printf("RANGE device=%d axis=%d source=%d min=%.2f max=%.2f\n", id, axis, src, mn, mx);
    }
    bool smooth = r.readBool();
    int32_t primaryAxis = r.readInt32();
    if (kcm) {
        printf("KCM device=%d A=%d shiftA=%d T=%d type=%d\n", id,
               kcm->getCharacter(AKEYCODE_A, 0),
               kcm->getCharacter(AKEYCODE_A, AMETA_SHIFT_ON | AMETA_SHIFT_LEFT_ON),
               kcm->getCharacter(AKEYCODE_T, 0), static_cast<int>(kcm->getKeyboardType()));
    }
    fflush(stdout);
    (void)smooth;
    (void)primaryAxis;
    return r.dataAvail() == 0;
}

int main(int argc, char** argv) {
    int expected = argc > 1 ? atoi(argv[1]) : 3;
    sp<ProcessState> ps = ProcessState::self();
    ps->startThreadPool();

    sp<IBinder> input = service("input");
    {
        Parcel d, r;
        d.writeInterfaceToken(String16(kInputManager));
        if (!call(input, input_manager::TRANSACTION_getInputDeviceIds, d, &r)) return 1;
        std::vector<int32_t> ids;
        r.readInt32Vector(&ids);
        printf("IDS");
        for (int32_t i : ids) printf(" %d", i);
        printf("\n");
        for (int32_t i : ids) {
            Parcel d2, r2;
            d2.writeInterfaceToken(String16(kInputManager));
            d2.writeInt32(i);
            if (!call(input, input_manager::TRANSACTION_getInputDevice, d2, &r2)) return 1;
            if (r2.readInt32() != 1) {
                fprintf(stderr, "device %d: null\n", i);
                return 1;
            }
            if (!readDevice(r2)) {
                fprintf(stderr, "device %d: parcel longer than InputDevice reads\n", i);
                return 1;
            }
        }
        Parcel d3, r3;
        d3.writeInterfaceToken(String16(kInputManager));
        d3.writeInt32(99);
        if (!call(input, input_manager::TRANSACTION_getInputDevice, d3, &r3)) return 1;
        printf("MISSING_DEVICE null=%d\n", r3.readInt32() == 0 ? 1 : 0);
        // An unimplemented method: Android's unsupported-operation reply.
        Parcel d4, r4;
        d4.writeInterfaceToken(String16(kInputManager));
        input->transact(input_manager::TRANSACTION_getMousePointerSpeed, d4, &r4);
        printf("UNSUPPORTED exception=%d\n", r4.readExceptionCode());
    }

    sp<IBinder> imm = service("input_method");
    sp<IBinder> client = sp<BBinder>::make();
    sp<IBinder> editor = sp<FakeConnection>::make();
    {
        Parcel d, r;
        d.writeInterfaceToken(String16(kImm));
        d.writeStrongBinder(client);
        d.writeStrongBinder(sp<FakeConnection>::make());  // fallback connection
        d.writeInt32(0);
        if (!call(imm, input_method_manager::TRANSACTION_addClient, d, &r)) return 1;
    }
    {
        // startInputOrWindowGainedFocus, as InputMethodManager calls it for
        // a focused editor (EditorInfo left null here).
        Parcel d, r;
        d.writeInterfaceToken(String16(kImm));
        d.writeInt32(1);                    // startInputReason
        d.writeStrongBinder(client);        // client
        d.writeStrongBinder(sp<BBinder>::make());  // windowToken
        d.writeInt32(0);                    // startInputFlags
        d.writeInt32(0);                    // softInputMode
        d.writeInt32(0);                    // windowFlags
        d.writeInt32(0);                    // editorInfo: null
        d.writeStrongBinder(editor);        // inputConnection
        d.writeStrongBinder(nullptr);       // accessibility connection
        d.writeStrongBinder(nullptr);       // computer control connection
        d.writeInt32(36);                   // targetSdkVersion
        d.writeInt32(0);                    // userId
        d.writeInt32(1);                    // ResultReceiver, non-null
        d.writeStrongBinder(sp<BBinder>::make());
        d.writeInt32(0);                    // imeRequestedVisible
        d.writeInt32(1);                    // startInputSeq
        if (!call(imm, input_method_manager::TRANSACTION_startInputOrWindowGainedFocus, d, &r)) {
            return 1;
        }
    }
    printf("IME_READY\n");
    fflush(stdout);
    for (int i = 0; i < 1500 && gCalls.load() < expected; i++) usleep(10000);
    printf(gCalls.load() >= expected ? "DONE\n" : "TIMEOUT\n");
    fflush(stdout);
    return gCalls.load() >= expected ? 0 : 3;
}
