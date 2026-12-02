// A dependency of libnsone.so and libnstwo.so (namespace_test): it also
// defines ltdep_pick, which libltdep.so (needed by the executable) defines
// too, so a binding shows whose global group a namespace sees.

int ns_dep_value(void) { return 77; }

int ltdep_pick(void) { return 99; }
