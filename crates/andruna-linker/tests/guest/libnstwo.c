// LINK: -lnsdep
// Copied as libnsdup.so into namespace_test's second library directory.

int ns_dep_value(void);

int ns_id(void) { return 2; }

int ns_dep(void) { return ns_dep_value() + 1; }
