/*
 * HWUI scene test (docs/plan/phase3/hwui.md, part 3).
 *
 * A RenderNode display list drawn by HWUI's render thread with
 * SkiaOpenGLPipeline (debug.hwui.renderer=skiagl) on ANGLE: a filled
 * rectangle, a rounded rectangle, English and Hebrew text shaped by minikin,
 * an image from a heap bitmap and the same image as a hardware bitmap (an
 * AHardwareBuffer of Andruna's gralloc back end, uploaded through an EGL
 * image), and a child RenderNode with a rounded outline and elevation (its
 * shadow).
 *
 *   hwui_scene <out.png> [frames]     offscreen: HWUI renders into a libgui
 *                                     Surface whose BufferItemConsumer reads
 *                                     the buffers back on the CPU, the way
 *                                     HWUI's own offscreen benchmarks run
 *   hwui_scene --window [frames]      into the window the host provides
 *                                     (andruna_window_create: a harness
 *                                     window, or the compositor's surface in
 *                                     an app process)
 *
 * Fonts: /system/fonts/Roboto-Regular.ttf and NotoSansHebrew-Regular.ttf
 * (tests/skia/fonts.py). Prints one line per frame with its time (from
 * syncAndDrawFrame to the render thread's fence) and "hwui_scene: ok" when
 * every check passed; the exit code is the number of failed checks.
 */

#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <memory>
#include <string>
#include <vector>

#include <gui/BufferItem.h>
#include <gui/BufferItemConsumer.h>
#include <gui/Surface.h>
#include <ui/GraphicBuffer.h>
#include <utils/Timers.h>

#include <minikin/FontCollection.h>
#include <minikin/FontFamily.h>

#include "AnimationContext.h"
#include "FrameInfo.h"
#include "IContextFactory.h"
#include "Properties.h"
#include "RenderNode.h"
#include "hwui/Bitmap.h"
#include "hwui/Canvas.h"
#include "hwui/MinikinSkia.h"
#include "hwui/Paint.h"
#include "hwui/Typeface.h"
#include "renderthread/DrawFrameTask.h"
#include "renderthread/RenderProxy.h"
#include "utils/TypefaceUtils.h"

#include "include/core/SkBitmap.h"
#include "include/core/SkCanvas.h"
#include "include/core/SkStream.h"
#include "include/effects/SkGradient.h"
#include "include/encode/SkPngEncoder.h"

using namespace android;
using namespace android::uirenderer;
using namespace android::uirenderer::renderthread;

extern "C" ANativeWindow* andruna_window_create(int width, int height, const char* title);
extern "C" void andruna_window_destroy(ANativeWindow* w);
extern "C" int andruna_window_is_open(ANativeWindow* w);

namespace {

constexpr int kWidth = 480;
constexpr int kHeight = 360;
constexpr uint32_t kBackground = 0xFFF4F1E8;

int gFailed = 0;

void check(bool ok, const char* what) {
    std::printf("%s: %s\n", ok ? "ok" : "FAILED", what);
    if (!ok) gFailed++;
}

class ContextFactory : public IContextFactory {
public:
    AnimationContext* createAnimationContext(TimeLord& clock) override {
        return new AnimationContext(clock);
    }
};

std::shared_ptr<minikin::Font> loadFont(const char* path) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return nullptr;
    struct stat st = {};
    fstat(fd, &st);
    void* data = mmap(nullptr, st.st_size, PROT_READ, MAP_SHARED, fd, 0);
    close(fd);
    if (data == MAP_FAILED) return nullptr;
    std::unique_ptr<SkStreamAsset> stream(new SkMemoryStream(data, st.st_size));
    sk_sp<SkTypeface> face = makeSkTypeface(std::move(stream), SkFontArguments());
    if (!face) return nullptr;
    auto font = std::make_shared<MinikinFontSkia>(std::move(face), 0, data, st.st_size, path, 0,
                                                  minikin::VariationSettings());
    return minikin::Font::Builder(font).build();
}

// Roboto as the default family and Noto Sans Hebrew as its fallback, as
// fonts.xml declares them on a device.
bool setDefaultTypeface() {
    auto roboto = loadFont("/system/fonts/Roboto-Regular.ttf");
    auto hebrew = loadFont("/system/fonts/NotoSansHebrew-Regular.ttf");
    if (!roboto || !hebrew) return false;
    std::vector<std::shared_ptr<minikin::FontFamily>> families;
    families.push_back(minikin::FontFamily::create({roboto}));
    families.push_back(minikin::FontFamily::create({hebrew}));
    auto collection = minikin::FontCollection::create(std::move(families));
    Typeface::setDefault(new Typeface(collection, minikin::FontStyle(), Typeface::kNormal,
                                      SkFontStyle::kNormal_Weight, false));
    return true;
}

// A 96x96 image: a diagonal gradient with a dark ring, drawn by Skia into
// the pixels of a heap bitmap.
sk_sp<Bitmap> makeImage() {
    SkImageInfo info = SkImageInfo::MakeN32Premul(96, 96);
    sk_sp<Bitmap> bitmap = Bitmap::allocateHeapBitmap(info);
    if (!bitmap) return nullptr;
    SkBitmap sk;
    bitmap->getSkBitmap(&sk);
    SkCanvas c(sk);
    SkPoint pts[2] = {{0, 0}, {96, 96}};
    const SkColor4f colors[2] = {SkColor4f::FromColor(0xFF20A060),
                                 SkColor4f::FromColor(0xFFF0C020)};
    SkPaint p;
    p.setShader(SkShaders::LinearGradient(
            pts, SkGradient(SkGradient::Colors(colors, SkTileMode::kClamp), {})));
    c.drawRect(SkRect::MakeWH(96, 96), p);
    SkPaint ring;
    ring.setAntiAlias(true);
    ring.setStyle(SkPaint::kStroke_Style);
    ring.setStrokeWidth(8);
    ring.setColor(0xFF202040);
    c.drawCircle(48, 48, 30, ring);
    return bitmap;
}

void drawText(Canvas& canvas, const std::u16string& text, float x, float y, float size,
              uint32_t color, minikin::Bidi bidi) {
    Paint paint;
    paint.setAntiAlias(true);
    paint.setColor(color);
    paint.getSkFont().setSize(size);
    const auto* t = reinterpret_cast<const uint16_t*>(text.data());
    const int n = static_cast<int>(text.size());
    canvas.drawText(t, n, 0, n, 0, n, x, y, bidi, paint, nullptr, nullptr);
}

struct Scene {
    sp<RenderNode> root;
    sp<RenderNode> card;
    sk_sp<Bitmap> image;
    sk_sp<Bitmap> hardwareImage;
};

void record(Scene& s) {
    // The card: a child node with a rounded outline that clips, elevation
    // (HWUI draws its shadow) and its own content.
    s.card = new RenderNode();
    {
        RenderProperties& p = s.card->mutateStagingProperties();
        p.setLeftTopRightBottom(300, 200, 450, 330);
        p.mutableOutline().setRoundRect(0, 0, 150, 130, 18, 1.0f);
        p.mutableOutline().setShouldClip(true);
        p.setElevation(12);
        std::unique_ptr<Canvas> c(Canvas::create_recording_canvas(150, 130, s.card.get()));
        c->drawColor(0xFFFFFFFF, SkBlendMode::kSrcOver);
        Paint bar;
        bar.setColor(0xFF8040C0);
        c->drawRect(0, 0, 150, 40, bar);
        drawText(*c, u"Card", 16, 90, 28, 0xFF202020, minikin::Bidi::DEFAULT_LTR);
        c->finishRecording(s.card.get());
        s.card->setPropertyFieldsDirty(0xFFFFFFFF);
    }

    s.root = new RenderNode();
    RenderProperties& p = s.root->mutateStagingProperties();
    p.setLeftTopRightBottom(0, 0, kWidth, kHeight);
    p.setClipToBounds(false);
    std::unique_ptr<Canvas> c(Canvas::create_recording_canvas(kWidth, kHeight, s.root.get()));
    c->drawColor(kBackground, SkBlendMode::kSrc);
    Paint red;
    red.setColor(0xFFD03030);
    c->drawRect(20, 20, 180, 120, red);
    Paint blue;
    blue.setAntiAlias(true);
    blue.setColor(0xFF3060D0);
    c->drawRoundRect(200, 20, 460, 120, 24, 24, blue);
    drawText(*c, u"Hello from HWUI", 20, 170, 32, 0xFF101010, minikin::Bidi::DEFAULT_LTR);
    // Hebrew with an English word and digits inside: a right-to-left
    // paragraph with a left-to-right run.
    drawText(*c, u"\u05e9\u05dc\u05d5\u05dd \u05de-HWUI 2026", 20, 215, 32, 0xFF104010,
             minikin::Bidi::DEFAULT_RTL);
    c->drawBitmap(*s.image, 20, 240, nullptr);
    if (s.hardwareImage) c->drawBitmap(*s.hardwareImage, 140, 240, nullptr);
    // Children drawn with Z enabled are reordered by elevation and cast
    // shadows, as a ViewGroup draws them.
    c->enableZ(true);
    c->drawRenderNode(s.card.get());
    c->enableZ(false);
    c->finishRecording(s.root.get());
    s.root->setPropertyFieldsDirty(0xFFFFFFFF);
}

bool near(uint32_t rgba, uint32_t argb, int tol = 16) {
    const int r = rgba & 0xff, g = (rgba >> 8) & 0xff, b = (rgba >> 16) & 0xff;
    const int er = (argb >> 16) & 0xff, eg = (argb >> 8) & 0xff, eb = argb & 0xff;
    return std::abs(r - er) <= tol && std::abs(g - eg) <= tol && std::abs(b - eb) <= tol;
}

// Pixels of the frame, top row first (RGBA, kWidth x kHeight).
struct Frame {
    std::vector<uint32_t> px;
    uint32_t at(int x, int y) const { return px[y * kWidth + x]; }
};

int differentFrom(const Frame& f, uint32_t argb, int x0, int y0, int x1, int y1) {
    int n = 0;
    for (int y = y0; y < y1; y++)
        for (int x = x0; x < x1; x++)
            if (!near(f.at(x, y), argb, 24)) n++;
    return n;
}

void checkFrame(const Frame& f) {
    check(near(f.at(2, 2), kBackground), "background");
    check(near(f.at(100, 70), 0xFFD03030), "filled rectangle");
    check(near(f.at(330, 70), 0xFF3060D0), "rounded rectangle");
    check(near(f.at(201, 21), kBackground, 40), "rounded rectangle corner is round");
    check(differentFrom(f, kBackground, 20, 140, 300, 180) > 400, "English text");
    check(differentFrom(f, kBackground, 20, 185, 460, 225) > 400, "Hebrew text");
    // The image's corners are the gradient's ends (premultiplied, opaque).
    check(near(f.at(22, 242), 0xFF20A060, 32), "heap image");
    check(near(f.at(142, 242), 0xFF20A060, 32), "hardware image");
    check(near(f.at(375, 280), 0xFFFFFFFF, 8), "card content");
    check(near(f.at(375, 210), 0xFF8040C0, 8), "card bar");
    check(!near(f.at(375, 334), kBackground, 2), "card shadow below the card");
}

bool writePng(const Frame& f, const char* path) {
    SkImageInfo info = SkImageInfo::Make(kWidth, kHeight, kRGBA_8888_SkColorType,
                                         kPremul_SkAlphaType);
    SkPixmap pm(info, f.px.data(), kWidth * 4);
    SkFILEWStream out(path);
    if (!out.isValid()) return false;
    SkPngEncoder::Options o;
    o.fZLibLevel = 9;
    return SkPngEncoder::Encode(&out, pm, o);
}

double ms(nsecs_t d) {
    return d / 1e6;
}

// Draws `frames` frames; returns each frame's time.
std::vector<double> drawFrames(RenderProxy& proxy, RenderNode& card, int frames,
                               const std::function<void(int)>& afterFrame, bool print = true) {
    std::vector<double> times;
    for (int i = 0; i < frames; i++) {
        // The card moves by a pixel and back, as in an animation, so every
        // frame has damage (HWUI skips frames without); the last frame has
        // it in place.
        card.mutateStagingProperties().setTranslationX((frames - 1 - i) % 2);
        card.setPropertyFieldsDirty(RenderNode::TRANSLATION_X);
        nsecs_t vsync = systemTime(SYSTEM_TIME_MONOTONIC);
        UiFrameInfoBuilder(proxy.frameInfo())
                .setVsync(vsync, UiFrameInfoBuilder::INVALID_VSYNC_ID,
                          UiFrameInfoBuilder::UNKNOWN_DEADLINE,
                          UiFrameInfoBuilder::UNKNOWN_FRAME_INTERVAL);
        // Every frame is drawn in full, as HWUI's benchmarks do.
        proxy.forceDrawNextFrame();
        int result = proxy.syncAndDrawFrame();
        if (result & SyncResult::FrameDropped) std::printf("frame %d dropped\n", i);
        proxy.fence();
        nsecs_t done = systemTime(SYSTEM_TIME_MONOTONIC);
        times.push_back(ms(done - vsync));
        if (print) std::printf("frame %d: %.2f ms\n", i, times.back());
        if (afterFrame) afterFrame(i);
    }
    return times;
}

void summarize(const std::vector<double>& t, const char* what = "frames") {
    if (t.size() < 2) return;
    std::vector<double> rest(t.begin() + 1, t.end());
    std::sort(rest.begin(), rest.end());
    double sum = 0;
    for (double v : rest) sum += v;
    std::printf("%s: first %.2f ms, then median %.2f ms, mean %.2f ms, max %.2f ms (%zu)\n",
                what, t[0], rest[rest.size() / 2], sum / rest.size(), rest.back(), rest.size());
}

int runOffscreen(RenderProxy& proxy, Scene& s, const char* png, int frames) {
    auto [consumer, surface] = BufferItemConsumer::create(GRALLOC_USAGE_SW_READ_OFTEN, 3);
    consumer->setDefaultBufferSize(kWidth, kHeight);
    consumer->setDefaultBufferFormat(PIXEL_FORMAT_RGBA_8888);
    proxy.setSurface(surface.get());

    Frame last;
    int acquired = 0;
    bool flipped = true, sized = true, locked = true;
    std::vector<double> readback;
    auto times = drawFrames(proxy, *s.card, frames, [&](int) {
        nsecs_t t0 = systemTime(SYSTEM_TIME_MONOTONIC);
        BufferItem item;
        if (consumer->acquireBuffer(&item, 0, false) != OK) return;
        acquired++;
        const sp<GraphicBuffer>& gb = item.mGraphicBuffer;
        sized &= gb && gb->getWidth() == kWidth && gb->getHeight() == kHeight;
        flipped &= (item.mTransform & NATIVE_WINDOW_TRANSFORM_FLIP_V) != 0;
        void* data = nullptr;
        if (gb && gb->lock(GRALLOC_USAGE_SW_READ_OFTEN, &data) == OK && data) {
            const auto* rows = static_cast<const uint32_t*>(data);
            last.px.assign(kWidth * kHeight, 0);
            // The consumer applies the buffer's transform: rows bottom-up
            // when FLIP_V is set (GL row order, see andruna-gles queue.rs).
            const bool v = item.mTransform & NATIVE_WINDOW_TRANSFORM_FLIP_V;
            for (int y = 0; y < kHeight; y++) {
                const int src = v ? kHeight - 1 - y : y;
                std::memcpy(&last.px[y * kWidth], rows + src * gb->getStride(), kWidth * 4);
            }
            gb->unlock();
            readback.push_back(ms(systemTime(SYSTEM_TIME_MONOTONIC) - t0));
        } else {
            locked = false;
        }
        consumer->releaseBuffer(item);
    });
    check(acquired == frames, "every frame reached the consumer");
    check(sized, "buffers have the surface's size");
    check(flipped, "buffers carry the vertical flip of GL row order");
    check(locked, "buffers lock for CPU reading");
    if (!last.px.empty()) {
        checkFrame(last);
        check(writePng(last, png), "write the PNG");
    }
    summarize(times);
    // Acquiring the frame and locking it for the CPU waits for the GPU to
    // finish it and copies it to system memory.
    summarize(readback, "readback");
    proxy.setSurface(nullptr);
    return 0;
}

int runWindow(RenderProxy& proxy, Scene& s, int frames) {
    ANativeWindow* w = andruna_window_create(kWidth, kHeight, "HWUI scene");
    check(w != nullptr, "window");
    if (!w) return 0;
    proxy.setSurface(w);
    auto times = drawFrames(proxy, *s.card, frames, nullptr);
    // Keep presenting until the host closes the window (an app process) or
    // for about two seconds (a harness window).
    for (int i = 0; i < 2000 && andruna_window_is_open(w); i++) {
        drawFrames(proxy, *s.card, 1, nullptr, false);
        if (i > 120 && !getenv("HWUI_SCENE_KEEP_OPEN")) break;
    }
    summarize(times);
    proxy.setSurface(nullptr);
    andruna_window_destroy(w);
    return 0;
}

} // namespace

int main(int argc, char** argv) {
    const bool window = argc > 1 && std::strcmp(argv[1], "--window") == 0;
    if (argc < 2) {
        std::fprintf(stderr, "usage: hwui_scene <out.png> | --window [frames]\n");
        return 100;
    }
    const int frames = argc > 2 ? std::atoi(argv[2]) : 10;

    // A process without SurfaceFlinger's vsync: HWUI's render thread paces
    // frames itself, as in an isolated process (HWUI's unit tests do the
    // same). Andruna's Choreographer on the compositor's vsync is not
    // built yet.
    Properties::isolatedProcess = true;
    check(Properties::getRenderPipelineType() == RenderPipelineType::SkiaGL,
          "debug.hwui.renderer selects SkiaOpenGLPipeline");
    check(setDefaultTypeface(), "fonts");

    Scene s;
    s.image = makeImage();
    check(s.image != nullptr, "heap bitmap");
    SkBitmap sk;
    s.image->getSkBitmap(&sk);
    s.hardwareImage = Bitmap::allocateHardwareBitmap(sk);
    check(s.hardwareImage && s.hardwareImage->isHardware(),
          "hardware bitmap (AHardwareBuffer on a Direct3D 11 texture)");
    record(s);

    ContextFactory factory;
    auto t0 = std::chrono::steady_clock::now();
    std::unique_ptr<RenderProxy> proxy(new RenderProxy(false, s.root.get(), &factory));
    proxy->loadSystemProperties();
    proxy->setLightAlpha(255 * 0.075, 255 * 0.15);
    proxy->setLightGeometry((Vector3){kWidth / 2.0f, -200.0f, 800.0f}, 800.0f);
    std::printf("render proxy: %.2f ms\n",
                std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0)
                        .count());

    if (window) {
        runWindow(*proxy, s, frames);
    } else {
        runOffscreen(*proxy, s, argv[1], frames);
    }
    proxy->destroy();
    proxy.reset();
    if (gFailed == 0) std::printf("hwui_scene: ok\n");
    return gFailed;
}
