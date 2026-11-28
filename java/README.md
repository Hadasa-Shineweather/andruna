# java

Andruna's own Java code: clients for framework services and the glue between
the Android framework and Andruna's system services. Built with a pinned JDK
(`javac`) and D8 ([build docs](../docs/spec/08-build-test-ci.md)).

- `services/`: the system server (ADR 0051, ADR 0052): the framework's
  services an app process needs to launch an activity, and their build
  (`python java/services/build.py`).
