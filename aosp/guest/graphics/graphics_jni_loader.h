// Andruna: libandroid_runtime's entry for the android.graphics natives
// (aosp/guest/graphics/graphics_jni_loader.cpp). Force-included into
// AndroidRuntime.cpp, whose registration table (andruna_reg_jni.inc) names it.

#pragma once

#include <jni.h>

int register_android_graphics_from_hwui(JNIEnv* env);
