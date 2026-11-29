/*
 * HWUI's statsd atoms in Andruna (ADR 0071): Andruna has no statsd, so a
 * write fails as libstatssocket's does when statsd's socket
 * (/dev/socket/statsdw) does not exist, and the atom is dropped. HWUI
 * ignores the result, as it does on a device.
 */

#include "statslog_hwui.h"

#include <errno.h>

namespace android {
namespace uirenderer {
namespace stats {

int stats_write(int32_t, int32_t, int64_t, int32_t) {
    return -ENOENT;
}

int stats_write(int32_t, int32_t, int32_t, bool, int32_t) {
    return -ENOENT;
}

} // namespace stats
} // namespace uirenderer
} // namespace android
