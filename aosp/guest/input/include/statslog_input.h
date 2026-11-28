/*
 * The statsd atoms libinput reports, for Andruna's libinput build
 * (aosp/guest/input). Android generates this header from the atoms
 * definition (cc_atomslog_library_static libstatslog_input); Andruna has
 * no statsd, so stats_write accepts the atom and reports nothing.
 */

#pragma once

#include <stdint.h>

namespace android {
namespace input {

// The atom InputConsumer reports when it cannot finish a cancelled batch.
constexpr int32_t INPUT_UNFINISHED_MOTION_EVENT_REPORTED = 1014;

template <typename... Args>
inline int stats_write(int32_t /*atom*/, Args... /*fields*/) {
    return 0;
}

} // namespace input
} // namespace android
