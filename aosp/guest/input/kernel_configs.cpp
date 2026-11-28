/*
 * LoadKernelConfigs for Andruna (see include/vintf/KernelConfigs.h): no
 * kernel configuration options are set.
 */

#include <vintf/KernelConfigs.h>

namespace android {
namespace kernelconfigs {

status_t LoadKernelConfigs(std::map<std::string, std::string>* configs) {
    configs->clear();
    return OK;
}

} // namespace kernelconfigs
} // namespace android
