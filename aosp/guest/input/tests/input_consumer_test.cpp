/*
 * The app side of an InputChannel, as the framework's InputEventReceiver
 * runs it: libinput's InputConsumer on the descriptor the host gave this
 * process (an lx socket bridged to the compositor's channel, ADR 0053).
 *
 * Usage: input_consumer_test <fd> [<base.kcm> <overlay.kcm>]
 *
 * Consumes events until the channel closes and prints one line per event
 * (the Rust test, crates/andruna-compositor/tests/input_framework.rs,
 * compares them with what it published):
 *
 *   KEY <action> <keyCode> <scanCode> <metaState> <repeat> <deviceId> <source> <char>
 *   MOTION <action> <source> <deviceId> <pointers> <history> <x0> <y0> <id0> <tool0>
 *          <buttons> <resampled> <rawX0> <rawY0> [<x1> <y1>]
 *   FOCUS <hasFocus>
 *   TOUCHMODE <inTouchMode>
 *   CLOSED
 *
 * <char> is KeyCharacterMap::getCharacter(keyCode, metaState) of the base
 * map combined with the overlay (the compositor's generated layout), as
 * KeyEvent.getUnicodeChar computes it. Every event is finished as
 * handled; the first one also gets a timeline (GPU completed and present
 * times), as ViewRootImpl reports for the first frame after an event.
 * Moves are consumed as the Choreographer does: batched, and the batch
 * taken at a frame time with resampling.
 */

#include <inttypes.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#include <binder/Binder.h>
#include <input/Input.h>
#include <input/InputConsumer.h>
#include <input/InputTransport.h>
#include <input/KeyCharacterMap.h>

using namespace android;

static nsecs_t now() {
    return systemTime(SYSTEM_TIME_MONOTONIC);
}

static void print(const InputEvent* e, const KeyCharacterMap* kcm) {
    switch (e->getType()) {
        case InputEventType::KEY: {
            const KeyEvent* k = static_cast<const KeyEvent*>(e);
            int ch = kcm ? kcm->getCharacter(k->getKeyCode(), k->getMetaState()) : 0;
            printf("KEY %d %d %d %d %d %d %d %d\n", k->getAction(), k->getKeyCode(),
                   k->getScanCode(), k->getMetaState(), k->getRepeatCount(), k->getDeviceId(),
                   k->getSource(), ch);
            break;
        }
        case InputEventType::MOTION: {
            const MotionEvent* m = static_cast<const MotionEvent*>(e);
            printf("MOTION %d %d %d %zu %zu %.2f %.2f %d %d %d %d", m->getAction(),
                   m->getSource(), m->getDeviceId(), m->getPointerCount(), m->getHistorySize(),
                   m->getX(0), m->getY(0), m->getPointerId(0),
                   static_cast<int>(m->getToolType(0)), m->getButtonState(),
                   m->isResampled(0, m->getHistorySize()) ? 1 : 0);
            printf(" %.2f %.2f", m->getRawX(0), m->getRawY(0));
            if (m->getPointerCount() > 1) printf(" %.2f %.2f", m->getX(1), m->getY(1));
            printf("\n");
            break;
        }
        case InputEventType::FOCUS:
            printf("FOCUS %d\n", static_cast<const FocusEvent*>(e)->getHasFocus() ? 1 : 0);
            break;
        case InputEventType::TOUCH_MODE:
            printf("TOUCHMODE %d\n",
                   static_cast<const TouchModeEvent*>(e)->isInTouchMode() ? 1 : 0);
            break;
        default:
            printf("OTHER %d\n", static_cast<int>(e->getType()));
    }
    fflush(stdout);
}

int main(int argc, char** argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: %s <fd> [<base.kcm> <overlay.kcm>]\n", argv[0]);
        return 2;
    }
    int fd = atoi(argv[1]);

    std::unique_ptr<KeyCharacterMap> kcm;
    if (argc >= 4) {
        auto base = KeyCharacterMap::load(argv[2], KeyCharacterMap::Format::BASE);
        if (!base.ok()) {
            fprintf(stderr, "base kcm: %s\n", base.error().message().c_str());
            return 2;
        }
        kcm = std::move(*base);
        FILE* f = fopen(argv[3], "rb");
        if (f == nullptr) {
            perror("overlay kcm");
            return 2;
        }
        std::string text;
        char buf[4096];
        size_t n;
        while ((n = fread(buf, 1, sizeof buf, f)) > 0) text.append(buf, n);
        fclose(f);
        auto overlay = KeyCharacterMap::loadContents(argv[3], text.c_str(),
                                                     KeyCharacterMap::Format::OVERLAY);
        if (!overlay.ok()) {
            fprintf(stderr, "overlay kcm: %s\n", overlay.error().message().c_str());
            return 2;
        }
        kcm->combine(**overlay);
    }

    android::os::InputChannelCore core;
    core.name = "input_consumer_test";
    core.fd = android::os::ParcelFileDescriptor(android::base::unique_fd(fd));
    core.token = sp<BBinder>::make();
    std::shared_ptr<InputChannel> channel = InputChannel::create(std::move(core));
    if (!channel) {
        fprintf(stderr, "InputChannel::create failed\n");
        return 2;
    }
    InputConsumer consumer(channel, /*enableTouchResampling=*/true);
    PreallocatedInputEventFactory factory;
    bool timelineSent = false;
    printf("READY\n");
    fflush(stdout);

    for (;;) {
        // The Looper's wait: input, or the next frame while a batch waits.
        struct pollfd p = {.fd = fd, .events = POLLIN, .revents = 0};
        int timeout = consumer.hasPendingBatch() ? 8 : 10000;
        int r = poll(&p, 1, timeout);
        if (r < 0) {
            perror("poll");
            return 1;
        }
        if (r == 0 && !consumer.hasPendingBatch()) {
            fprintf(stderr, "no input for 10 s\n");
            return 3;
        }
        // A frame: take pending batches at the frame time (resampling).
        bool frame = r == 0;
        for (;;) {
            uint32_t seq = 0;
            InputEvent* event = nullptr;
            InputConsumer::ConsumeResult cr =
                    consumer.consume(&factory, frame, frame ? now() : -1, &seq, &event);
            for (const InputMessage& m : cr.unfinishedInputMessages) {
                consumer.sendFinishedSignal(m.header.seq, false);
            }
            if (!cr.result.ok()) {
                status_t s = cr.result.error().code();
                if (s == WOULD_BLOCK) break;
                if (s == DEAD_OBJECT) {
                    printf("CLOSED\n");
                    fflush(stdout);
                    return 0;
                }
                fprintf(stderr, "consume: %d\n", s);
                return 1;
            }
            print(event, kcm.get());
            if (consumer.sendFinishedSignal(seq, true) != OK) {
                fprintf(stderr, "sendFinishedSignal failed\n");
                return 1;
            }
            if (!timelineSent) {
                timelineSent = true;
                nsecs_t t = now();
                std::array<nsecs_t, GraphicsTimeline::SIZE> tl;
                tl[GraphicsTimeline::GPU_COMPLETED_TIME] = t;
                tl[GraphicsTimeline::PRESENT_TIME] = t + 1000;
                consumer.sendTimeline(event->getId(), tl);
            }
        }
        if (p.revents & (POLLHUP | POLLERR)) {
            // The dispatcher closed the channel and everything it sent has
            // been consumed: what the framework's NativeInputEventReceiver
            // does on ALOOPER_EVENT_HANGUP (dispose the receiver).
            printf("CLOSED\n");
            fflush(stdout);
            return 0;
        }
    }
}
