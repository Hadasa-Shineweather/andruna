// SysMemInfo::ReadMemInfo(ntags, tags, out, path) for the android.os.Process
// JNI (getFreeMemory, getAvailableMemory), without the rest of libmeminfo's
// sysmeminfo.cpp, which needs the BPF and dmabuf readers. It parses the
// "<Tag>: <value> kB" lines of the meminfo file as sysmeminfo.cpp does and
// reports failure when the file cannot be read or a tag is missing, so the
// JNI throws its "SysMemInfo read failed" exception instead of returning a
// made-up value.

#include <meminfo/sysmeminfo.h>

#include <android-base/file.h>
#include <android-base/parseint.h>
#include <android-base/strings.h>

#include <string>
#include <string_view>

namespace android {
namespace meminfo {

bool SysMemInfo::ReadMemInfo(size_t ntags, const std::string_view* tags, uint64_t* out,
                             const char* path) {
    std::string content;
    if (!android::base::ReadFileToString(path, &content)) {
        return false;
    }
    size_t found = 0;
    for (size_t i = 0; i < ntags; i++) {
        out[i] = 0;
    }
    for (const std::string& line : android::base::Split(content, "\n")) {
        size_t colon = line.find(':');
        if (colon == std::string::npos) {
            continue;
        }
        std::string_view name(line.data(), colon + 1);
        for (size_t i = 0; i < ntags; i++) {
            if (tags[i] != name) {
                continue;
            }
            std::string value = android::base::Trim(line.substr(colon + 1));
            if (android::base::EndsWith(value, "kB")) {
                value = android::base::Trim(value.substr(0, value.size() - 2));
            }
            uint64_t kb;
            if (!android::base::ParseUint(value, &kb)) {
                return false;
            }
            out[i] = kb;
            found++;
        }
    }
    return found == ntags;
}

}  // namespace meminfo
}  // namespace android
