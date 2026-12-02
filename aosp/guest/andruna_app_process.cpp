// andruna_app_process: starts ART with the framework, as app_process does
// (frameworks/base/cmds/app_process), and runs one class's main().
//
//   andruna_app_process [--application] [--runtime-init] [-X<vm option>...]
//                       [-D<property>=<value>...] <class> [args...]
//
// --runtime-init: start as app_process does outside the zygote: the VM
// runs com.android.internal.os.RuntimeInit.main, whose commonInit()
// installs the default uncaught exception handlers, the time zone
// supplier, java.util.logging's Android handler, the HTTP user agent and
// the socket tagger; its nativeFinishInit() calls back into onStarted(),
// which runs <class>.main (AppRuntime::onStarted). Without it <class>.main
// runs directly after the natives are registered.
//
// --application: a framework process (an app's ActivityThread, or the
// system server): the Binder thread pool is started once the VM exists,
// before <class>.main runs, as app_process does for a zygote child
// (AppRuntime::onZygoteInit / onStarted). Needs libbinder
// (ANDRUNA_APP_PROCESS_BINDER, set when the binder stage is built);
// without it --application is refused. With --runtime-init, a framework
// process also gets the JCA providers the zygote's preload installs
// (ZygoteInit.warmUpJcaProviders: the AndroidKeyStore provider) before
// <class>.main runs.
//
// It uses the framework's own start-up, android::AndroidRuntime::start():
// the VM is created with the runtime's options (properties, BOOTCLASSPATH,
// CLASSPATH), the framework's JNI natives are registered (startReg), then
// <class>.main(args) runs, or RuntimeInit first (--runtime-init)
// (docs/plan/phase2/framework-build.md).

#include <android_runtime/AndroidRuntime.h>
#include <utils/String8.h>
#include <utils/Vector.h>

#ifdef ANDRUNA_APP_PROCESS_BINDER
#include <binder/ProcessState.h>
#endif

#include <algorithm>
#include <string>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

namespace {

class AndrunaRuntime : public android::AndroidRuntime {
public:
    AndrunaRuntime(char* argBlockStart, size_t argBlockLength)
        : AndroidRuntime(argBlockStart, argBlockLength) {}

    bool application = false;
    bool runtimeInit = false;
    // The class whose main runs after RuntimeInit (--runtime-init).
    const char* className = nullptr;
    android::Vector<android::String8> args;

    // After the VM is created, before main: the Binder thread pool of a
    // framework process; with --runtime-init, the main class, looked up
    // now as app_process does (the system class loader, CLASSPATH).
    void onVmCreated(JNIEnv* env) override {
        AndroidRuntime::onVmCreated(env);
        if (runtimeInit) {
            std::string slashed(className);
            std::replace(slashed.begin(), slashed.end(), '.', '/');
            jclass c = env->FindClass(slashed.c_str());
            if (c == nullptr) {
                fprintf(stderr, "andruna_app_process: class %s not found\n", className);
                env->ExceptionDescribe();
                env->ExceptionClear();
            } else {
                mClass = reinterpret_cast<jclass>(env->NewGlobalRef(c));
            }
            return;
        }
        startThreadPool();
    }

    // RuntimeInit.nativeFinishInit: the Binder thread pool, then main, as
    // AppRuntime::onStarted does.
    void onStarted() override {
        startThreadPool();
        if (application) {
            installKeystoreProvider();
        }
        if (mClass != nullptr) {
            callMain(android::String8(className), mClass, args);
        }
    }

private:
    jclass mClass = nullptr;

    // ZygoteInit.warmUpJcaProviders: every process forked from the zygote
    // has the AndroidKeyStore provider (and its Bouncy Castle workaround
    // provider) installed, so KeyStore.getInstance("AndroidKeyStore")
    // works in apps. A failure is reported and the process goes on, as
    // the provider is then simply missing.
    void installKeystoreProvider() {
        JNIEnv* env = getJNIEnv();
        if (env == nullptr) {
            return;
        }
        jclass c = env->FindClass("android/security/keystore2/AndroidKeyStoreProvider");
        jmethodID install =
                c != nullptr ? env->GetStaticMethodID(c, "install", "()V") : nullptr;
        if (install != nullptr) {
            env->CallStaticVoidMethod(c, install);
        }
        if (env->ExceptionCheck()) {
            fprintf(stderr, "andruna_app_process: AndroidKeyStoreProvider.install failed\n");
            env->ExceptionDescribe();
            env->ExceptionClear();
        }
        if (c != nullptr) {
            env->DeleteLocalRef(c);
        }
    }

    void startThreadPool() {
#ifdef ANDRUNA_APP_PROCESS_BINDER
        if (application) {
            android::sp<android::ProcessState> proc = android::ProcessState::self();
            proc->startThreadPool();
        }
#endif
    }

    void onExit(int code) override {
        fflush(stdout);
        fflush(stderr);
        AndroidRuntime::onExit(code);
    }
};

}  // namespace

int main(int argc, char* argv[]) {
    // The argument block (for setArgv0) spans argv's strings.
    char* block = argv[0];
    size_t blockLength = 0;
    for (int i = 0; i < argc; i++) {
        blockLength += strlen(argv[i]) + 1;
    }
    AndrunaRuntime runtime(block, blockLength);

    int i = 1;
    for (; i < argc; i++) {
        if (strcmp(argv[i], "--application") == 0) {
#ifndef ANDRUNA_APP_PROCESS_BINDER
            fprintf(stderr, "andruna_app_process: --application needs Binder (libbinder), "
                            "which this build does not have\n");
            return 2;
#endif
            runtime.application = true;
        } else if (strcmp(argv[i], "--runtime-init") == 0) {
            runtime.runtimeInit = true;
        } else {
            break;
        }
    }
    for (; i < argc && argv[i][0] == '-'; i++) {
        runtime.addOption(strdup(argv[i]));
    }
    if (i >= argc) {
        fprintf(stderr, "usage: andruna_app_process [vm options] <class> [args...]\n");
        return 2;
    }
    // A copy: setArgv0 rewrites the argument block, and with it argv's
    // strings.
    const char* className = strdup(argv[i++]);
    android::Vector<android::String8> args;
    for (; i < argc; i++) {
        args.add(android::String8(argv[i]));
    }
    runtime.className = className;
    runtime.setArgv0(className, false);
    if (runtime.runtimeInit) {
        // RuntimeInit.main's arguments, as app_process passes them: the
        // word "application" for an application, nothing for a tool.
        runtime.args = args;
        android::Vector<android::String8> initArgs;
        if (runtime.application) {
            initArgs.add(android::String8("application"));
        }
        runtime.start("com.android.internal.os.RuntimeInit", initArgs, false);
        return 1;
    }
    // Returns only when the VM could not start or main() threw; the
    // process otherwise ends with System.exit() or when main() returns
    // (AndroidRuntime::start destroys the VM and returns).
    runtime.start(className, args, false);
    return 1;
}
