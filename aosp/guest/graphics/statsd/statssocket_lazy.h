/*
 * libstatssocket_lazy's availability check in Andruna (ADR 0071).
 *
 * On Android, libstatssocket_lazy loads libstatssocket.so (the statsd
 * module) on first use, and IsAvailable() tells whether it could. Andruna
 * has neither statsd nor libstatssocket.so, so it is never available;
 * HWUI's StatsUtils then skips its atoms, as it does on a device without
 * the module.
 */

#pragma once

namespace android {
namespace statssocket {
namespace lazy {

inline bool IsAvailable() {
    return false;
}

} // namespace lazy
} // namespace statssocket
} // namespace android
