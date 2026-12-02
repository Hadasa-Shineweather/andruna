// libOpenSLES.so until Andruna plays audio through WASAPI (phase 6, ADR
// 0113): the OpenSL ES entry points and every interface ID of the NDK's
// libOpenSLES, with no audio engine behind them. slCreateEngine fails with
// SL_RESULT_RESOURCE_ERROR, as on a device whose audio output cannot be
// opened, so an app takes its own no-audio path; no sound is reported as
// played (compatibility policy, rule 2). The interface IDs are AOSP's
// standard table (frameworks/wilhelm/src/OpenSLES_IID.cpp, built with this
// file), at the indexes of its MPH.h.

#include <SLES/OpenSLES.h>
#include <SLES/OpenSLES_Android.h>

#include "MPH.h"

extern "C" {

extern const struct SLInterfaceID_ SL_IID_array[MPH_MAX];

#define ANDRUNA_IID(name) \
    __attribute__((visibility("default"))) const SLInterfaceID SL_IID_##name = &SL_IID_array[MPH_##name];

ANDRUNA_IID(3DCOMMIT)
ANDRUNA_IID(3DDOPPLER)
ANDRUNA_IID(3DGROUPING)
ANDRUNA_IID(3DLOCATION)
ANDRUNA_IID(3DMACROSCOPIC)
ANDRUNA_IID(3DSOURCE)
ANDRUNA_IID(AUDIODECODERCAPABILITIES)
ANDRUNA_IID(AUDIOENCODER)
ANDRUNA_IID(AUDIOENCODERCAPABILITIES)
ANDRUNA_IID(AUDIOIODEVICECAPABILITIES)
ANDRUNA_IID(BASSBOOST)
ANDRUNA_IID(BUFFERQUEUE)
ANDRUNA_IID(DEVICEVOLUME)
ANDRUNA_IID(DYNAMICINTERFACEMANAGEMENT)
ANDRUNA_IID(DYNAMICSOURCE)
ANDRUNA_IID(EFFECTSEND)
ANDRUNA_IID(ENGINE)
ANDRUNA_IID(ENGINECAPABILITIES)
ANDRUNA_IID(ENVIRONMENTALREVERB)
ANDRUNA_IID(EQUALIZER)
ANDRUNA_IID(LED)
ANDRUNA_IID(METADATAEXTRACTION)
ANDRUNA_IID(METADATATRAVERSAL)
ANDRUNA_IID(MIDIMESSAGE)
ANDRUNA_IID(MIDIMUTESOLO)
ANDRUNA_IID(MIDITEMPO)
ANDRUNA_IID(MIDITIME)
ANDRUNA_IID(MUTESOLO)
ANDRUNA_IID(NULL)
ANDRUNA_IID(OBJECT)
ANDRUNA_IID(OUTPUTMIX)
ANDRUNA_IID(PITCH)
ANDRUNA_IID(PLAY)
ANDRUNA_IID(PLAYBACKRATE)
ANDRUNA_IID(PREFETCHSTATUS)
ANDRUNA_IID(PRESETREVERB)
ANDRUNA_IID(RATEPITCH)
ANDRUNA_IID(RECORD)
ANDRUNA_IID(SEEK)
ANDRUNA_IID(THREADSYNC)
ANDRUNA_IID(VIBRA)
ANDRUNA_IID(VIRTUALIZER)
ANDRUNA_IID(VISUALIZATION)
ANDRUNA_IID(VOLUME)
ANDRUNA_IID(ANDROIDEFFECT)
ANDRUNA_IID(ANDROIDEFFECTSEND)
ANDRUNA_IID(ANDROIDEFFECTCAPABILITIES)
ANDRUNA_IID(ANDROIDCONFIGURATION)
ANDRUNA_IID(ANDROIDSIMPLEBUFFERQUEUE)
ANDRUNA_IID(ANDROIDBUFFERQUEUESOURCE)
ANDRUNA_IID(ANDROIDACOUSTICECHOCANCELLATION)
ANDRUNA_IID(ANDROIDAUTOMATICGAINCONTROL)
ANDRUNA_IID(ANDROIDNOISESUPPRESSION)

__attribute__((visibility("default"))) SLresult slCreateEngine(
        SLObjectItf* pEngine, SLuint32 numOptions, const SLEngineOption* pEngineOptions,
        SLuint32 numInterfaces, const SLInterfaceID* pInterfaceIds,
        const SLboolean* pInterfaceRequired) {
    (void)numOptions;
    (void)pEngineOptions;
    (void)numInterfaces;
    (void)pInterfaceIds;
    (void)pInterfaceRequired;
    if (pEngine == nullptr) return SL_RESULT_PARAMETER_INVALID;
    *pEngine = nullptr;
    return SL_RESULT_RESOURCE_ERROR;
}

__attribute__((visibility("default"))) SLresult slQueryNumSupportedEngineInterfaces(
        SLuint32* pNumSupportedInterfaces) {
    if (pNumSupportedInterfaces == nullptr) return SL_RESULT_PARAMETER_INVALID;
    *pNumSupportedInterfaces = 0;
    return SL_RESULT_SUCCESS;
}

__attribute__((visibility("default"))) SLresult slQuerySupportedEngineInterfaces(
        SLuint32 index, SLInterfaceID* pInterfaceId) {
    (void)index;
    if (pInterfaceId != nullptr) *pInterfaceId = nullptr;
    return SL_RESULT_PARAMETER_INVALID;
}

}  // extern "C"
