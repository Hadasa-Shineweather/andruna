// The two libhwbinder functions libandroid_runtime's Binder JNI reaches
// (through binderthreadstate/CallerUtils.h): Andruna has no hwbinder (HIDL
// transport), so no thread is ever serving a hwbinder call.
//
// AOSP's libhwbinder (system/libhwbinder) is the HIDL kernel transport;
// building it would bring /dev/hwbinder, which Andruna does not provide.

#include <hwbinder/IPCThreadState.h>

namespace android {
namespace hardware {

IPCThreadState* IPCThreadState::selfOrNull() {
    return nullptr;
}

const void* IPCThreadState::getServingStackPointer() const {
    return nullptr;
}

}  // namespace hardware
}  // namespace android
