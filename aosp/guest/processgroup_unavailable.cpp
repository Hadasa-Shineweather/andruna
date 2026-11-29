// libprocessgroup's API without cgroups, for the android.os.Process JNI
// (android_util_Process.cpp). Andruna's guest has no cgroup hierarchy and
// no task profiles (Windows job objects and priorities are sysd's and
// andruna-lx's business), so every operation that would change or read a
// cgroup reports failure, as libprocessgroup does on a kernel whose cgroups
// are not mounted: functions returning bool return false with errno
// ENOSYS, functions returning int return -1 with errno ENOSYS (or -ENOSYS
// where libprocessgroup returns a negative errno). The scheduling policy
// names are the fixed tables libprocessgroup reports.
//
// Thread priorities (setpriority, sched_setscheduler) are not affected: the
// JNI calls the system calls for those directly.

#include <errno.h>
#include <processgroup/processgroup.h>
#include <processgroup/processgroup_platform.h>
#include <processgroup/sched_policy.h>

#include <string>
#include <string_view>
#include <vector>

namespace {

bool Unavailable() {
    errno = ENOSYS;
    return false;
}

int UnavailableInt() {
    errno = ENOSYS;
    return -1;
}

}  // namespace

bool CgroupsAvailable() { return false; }
bool CgroupGetControllerPath(const std::string&, std::string*) { return Unavailable(); }
bool CgroupGetControllerFromPath(const std::string&, std::string*) { return Unavailable(); }
bool CgroupGetAttributePath(const std::string&, std::string*) { return Unavailable(); }
bool CgroupGetAttributePathForTask(const std::string&, pid_t, std::string*) {
    return Unavailable();
}
bool CgroupGetAttributePathForProcess(std::string_view, uid_t, pid_t, std::string&) {
    return Unavailable();
}

bool SetTaskProfiles(pid_t, const std::vector<std::string>&, bool) { return Unavailable(); }
bool SetProcessProfiles(uid_t, pid_t, const std::vector<std::string>&) { return Unavailable(); }
bool SetUserProfiles(uid_t, const std::vector<std::string>&) { return Unavailable(); }
bool SetTaskProfiles(pid_t, std::initializer_list<std::string_view>, bool) {
    return Unavailable();
}
bool SetProcessProfiles(uid_t, pid_t, std::initializer_list<std::string_view>) {
    return Unavailable();
}
bool SetTaskProfiles(pid_t, std::span<const std::string_view>, bool) { return Unavailable(); }
bool SetProcessProfiles(uid_t, pid_t, std::span<const std::string_view>) {
    return Unavailable();
}
bool SetProcessProfilesCached(uid_t, pid_t, const std::vector<std::string>&) {
    return Unavailable();
}
bool UsePerAppMemcg() { return false; }
void DropTaskProfilesResourceCaching() {}

int killProcessGroup(uid_t, pid_t, int) { return UnavailableInt(); }
int killProcessGroupOnce(uid_t, pid_t, int) { return UnavailableInt(); }
bool sendSignalToProcessGroup(uid_t, pid_t, int) { return Unavailable(); }
int createProcessGroup(uid_t, pid_t, bool) { return -ENOSYS; }
int createCGroupForCloneInto(uid_t, pid_t, uint64_t) { return -ENOSYS; }
bool setProcessGroupSwappiness(uid_t, pid_t, int) { return Unavailable(); }
bool setProcessGroupSoftLimit(uid_t, pid_t, int64_t) { return Unavailable(); }
bool setProcessGroupLimit(uid_t, pid_t, int64_t) { return Unavailable(); }
void removeAllEmptyProcessGroups() {}
bool isProfileValidForProcess(const std::string&, uid_t, pid_t) { return false; }

namespace libprocessgroup_platform {
bool killProcessGroup(uid_t, pid_t) { return Unavailable(); }
}  // namespace libprocessgroup_platform

extern "C" {

bool cpusets_enabled() { return false; }
int set_cpuset_policy(int, SchedPolicy) { return UnavailableInt(); }
int set_sched_policy(int, SchedPolicy) { return UnavailableInt(); }
int get_sched_policy(int, SchedPolicy*) { return UnavailableInt(); }

// The same names libprocessgroup's sched_policy.cpp reports.
const char* get_sched_policy_name(SchedPolicy policy) {
    if (policy == SP_DEFAULT) policy = SP_SYSTEM_DEFAULT;
    static const char* const kNames[SP_CNT] = {
            "bg", "fg", "  ", "aa", "as", "ta", "rt", "rs", "wi",
    };
    if (policy < SP_BACKGROUND || policy >= SP_CNT) return nullptr;
    return kNames[policy];
}

// Indexed by policy + 1 (SP_DEFAULT is -1).
const char* get_cpuset_policy_profile_name(SchedPolicy policy) {
    static const char* const kProfiles[SP_CNT + 1] = {
            "CPUSET_SP_DEFAULT",    "CPUSET_SP_BACKGROUND", "CPUSET_SP_FOREGROUND",
            "CPUSET_SP_SYSTEM",     "CPUSET_SP_FOREGROUND", "CPUSET_SP_FOREGROUND",
            "CPUSET_SP_TOP_APP",    "CPUSET_SP_DEFAULT",    "CPUSET_SP_RESTRICTED",
            "CPUSET_SP_FOREGROUND_WINDOW",
    };
    if (policy < SP_DEFAULT || policy >= SP_CNT) return nullptr;
    return kProfiles[policy + 1];
}

const char* get_sched_policy_profile_name(SchedPolicy policy) {
    static const char* const kProfiles[SP_CNT + 1] = {
            "SCHED_SP_DEFAULT",    "SCHED_SP_BACKGROUND", "SCHED_SP_FOREGROUND",
            "SCHED_SP_SYSTEM",     "SCHED_SP_FOREGROUND", "SCHED_SP_FOREGROUND",
            "SCHED_SP_TOP_APP",    "SCHED_SP_RT_APP",     "SCHED_SP_DEFAULT",
            "SCHED_SP_FOREGROUND_WINDOW",
    };
    if (policy < SP_DEFAULT || policy >= SP_CNT) return nullptr;
    return kProfiles[policy + 1];
}

}  // extern "C"
