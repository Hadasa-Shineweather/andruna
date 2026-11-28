/*
 * libkernelconfigs' interface, for Andruna's libinput build
 * (aosp/guest/input). On Android it reads /proc/config.gz; Andruna's
 * kernel is andruna-lx, which has no kernel configuration, so the list is
 * empty (kernel_configs.cpp) and a key layout line that requires a kernel
 * config is not used.
 */

#pragma once

#include <map>
#include <string>

#include <utils/Errors.h>

namespace android {
namespace kernelconfigs {

status_t LoadKernelConfigs(std::map<std::string, std::string>* configs);

} // namespace kernelconfigs
} // namespace android
