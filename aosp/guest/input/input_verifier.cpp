/*
 * android::InputVerifier for Andruna's libinput build (aosp/guest/input).
 *
 * On Android the verifier is a Rust library behind a cxx bridge that
 * checks the event stream an InputPublisher sends when event verification
 * is enabled (the input_flags flag or debug.input.verify_events, both off
 * by default). Andruna does not build the Rust part; this verifier accepts
 * every event, as the disabled one does. App windows' events are
 * published by andruna-compositor, whose state machines are tested on
 * their own.
 */

#include <input/InputVerifier.h>

namespace android {
namespace input {
namespace verifier {
struct InputVerifier {};
} // namespace verifier
} // namespace input
} // namespace android

namespace rust {
template <>
void box_drop<android::input::verifier::InputVerifier>(
        android::input::verifier::InputVerifier* p) {
    delete p;
}
} // namespace rust

namespace android {

InputVerifier::InputVerifier(const std::string& /*name*/)
      : mVerifier(new android::input::verifier::InputVerifier()) {}

android::base::Result<bool> InputVerifier::processMovement(
        DeviceId /*deviceId*/, nsecs_t /*eventTime*/, int32_t /*source*/, int32_t /*action*/,
        int32_t /*actionButton*/, uint32_t /*pointerCount*/,
        const PointerProperties* /*pointerProperties*/, const PointerCoords* /*pointerCoords*/,
        int32_t /*flags*/, int32_t /*buttonState*/, nsecs_t /*downTime*/) {
    return true;
}

bool InputVerifier::isEmpty() const {
    return true;
}

std::string InputVerifier::dump() const {
    return "InputVerifier: not built (accepts every event)\n";
}

void InputVerifier::resetDevice(DeviceId /*deviceId*/) {}

} // namespace android
