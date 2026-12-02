// LINK: -lnsdep -ldl
// Copied as libnsdup.so into namespace_test's first library directory and
// into its archive.
#include <dlfcn.h>

int ns_dep_value(void);

// dlopen from a library loads in the library's namespace (not a tail
// call: bionic's dlopen takes its return address as the caller).
void* ns_open(const char* name) {
  void* h = dlopen(name, RTLD_NOW);
  __asm__ volatile("" ::: "memory");
  return h;
}
int ltdep_pick(void);

int ns_id(void) { return 1; }

int ns_dep(void) { return ns_dep_value(); }

// libnsdep.so's ltdep_pick when the namespace's global group holds only
// the executable (bionic), libltdep.so's when it holds the executable's
// dependencies too.
int ns_pick(void) { return ltdep_pick(); }
