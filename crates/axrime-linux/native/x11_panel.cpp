#include "x11_panel.h"
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <algorithm>
#include <cstdlib>
#include <string>

static std::string preferredLanguage() {
    for (const char *name : {"LC_ALL", "LC_MESSAGES", "LANG"}) {
        const char *value = std::getenv(name);
        if (value && *value) {
            std::string tag(value);
            tag.resize(tag.find_first_of(".@") == tag.npos ? tag.size() : tag.find_first_of(".@"));
            std::replace(tag.begin(), tag.end(), '_', '-');
            return tag;
        }
    }
    return {};
}

struct X11Panel::Native {
    Display *display;
    Window window;
    GC gc;
    std::unique_ptr<fcitx::EventSourceIO> xEvent, renderEvent;
    std::unique_ptr<fcitx::EventSource> refreshEvent;
    std::unique_ptr<Renderer, decltype(&axrime_linux_panel_free)> panel;
    std::unique_ptr<PanelFrame, decltype(&axrime_linux_frame_free)> frame;
    fcitx::Rect anchor;
    unsigned long paintedSerial = 0;
    bool mapped = false;

    explicit Native(Display *d)
        : display(d), window(0), gc(nullptr), panel(nullptr, axrime_linux_panel_free),
          frame(nullptr, axrime_linux_frame_free) {}

    ~Native() {
        refreshEvent.reset();
        renderEvent.reset();
        xEvent.reset();
        if (gc) XFreeGC(display, gc);
        if (window) XDestroyWindow(display, window);
        XCloseDisplay(display);
    }

    bool paint() {
        if (!frame) return false;
        const auto pixels = axrime_linux_frame_pixels(frame.get());
        const int screen = DefaultScreen(display);
        XImage *image = XCreateImage(display, DefaultVisual(display, screen),
                                    DefaultDepth(display, screen), ZPixmap, 0,
                                    reinterpret_cast<char *>(const_cast<uint8_t *>(pixels.pixels)),
                                    pixels.width, pixels.height, 32, static_cast<int>(pixels.width * 4));
        if (!image) return false;
        XPutImage(display, window, gc, image, 0, 0, 0, 0, pixels.width, pixels.height);
        image->data = nullptr;
        XDestroyImage(image);
        XFlush(display);
        return true;
    }

    void refresh() {
        auto *ready = axrime_linux_panel_take_frame(panel.get());
        if (ready) frame.reset(ready);
        if (!frame) {
            if (mapped) {
                XUnmapWindow(display, window);
                XFlush(display);
                mapped = false;
            }
            return;
        }

        const auto pixels = axrime_linux_frame_pixels(frame.get());
        const int screen = DefaultScreen(display);
        const int width = static_cast<int>(pixels.width);
        const int height = static_cast<int>(pixels.height);
        int x = std::clamp(anchor.left(), 0, std::max(0, DisplayWidth(display, screen) - width));
        int y = anchor.bottom();
        if (y + height > DisplayHeight(display, screen)) y = anchor.top() - height;
        XMoveResizeWindow(display, window, x, std::max(0, y), width, height);
        if (!mapped) {
            XMapRaised(display, window);
            mapped = true;
        }
        if (ready) {
            if (paint()) paintedSerial = NextRequest(display) - 1;
        } else {
            XFlush(display);
        }
    }
};

X11Panel::X11Panel(fcitx::EventLoop &loop, const std::string &display, Click click) {
    Display *connection = XOpenDisplay(display.empty() ? nullptr : display.c_str());
    if (!connection) return;
    auto native = std::make_unique<Native>(connection);
    const int screen = DefaultScreen(connection);
    const Visual *visual = DefaultVisual(connection, screen);
    const int depth = DefaultDepth(connection, screen);
    if ((depth != 24 && depth != 32) || ImageByteOrder(connection) != LSBFirst ||
        visual->red_mask != 0xff0000 || visual->green_mask != 0x00ff00 ||
        visual->blue_mask != 0x0000ff) return;
    XSetWindowAttributes attributes{};
    attributes.override_redirect = True;
    attributes.event_mask = ExposureMask | ButtonPressMask;
    native->window = XCreateWindow(connection, RootWindow(connection, screen), 0, 0, 1, 1, 0,
                                   CopyFromParent, InputOutput, CopyFromParent,
                                   CWOverrideRedirect | CWEventMask, &attributes);
    XStoreName(connection, native->window, "AxRime Candidates");
    native->gc = XCreateGC(connection, native->window, 0, nullptr);
    native->panel.reset(axrime_linux_panel_new(preferredLanguage().c_str()));
    if (!native->panel) return;
    native->xEvent = loop.addIOEvent(ConnectionNumber(connection), fcitx::IOEventFlag::In,
        [this, click = std::move(click)](fcitx::EventSourceIO *, int, fcitx::IOEventFlags) {
            while (XPending(native_->display)) {
                XEvent event{};
                XNextEvent(native_->display, &event);
                if (event.type == Expose && event.xexpose.count == 0) native_->paint();
                // X11 stamps input with the last request the server processed.
                // A queued click from before this image belongs to an older page.
                if (event.type == ButtonPress && event.xbutton.button == Button1 &&
                    native_->paintedSerial && event.xbutton.serial >= native_->paintedSerial)
                    click(event.xbutton.x, event.xbutton.y);
            }
            return true;
        });
    native->renderEvent = loop.addIOEvent(axrime_linux_panel_fd(native->panel.get()),
        fcitx::IOEventFlag::In, [this](fcitx::EventSourceIO *, int, fcitx::IOEventFlags) {
            native_->refresh();
            return true;
        });
    native->refreshEvent = loop.addDeferEvent([this](fcitx::EventSource *source) {
        source->setEnabled(false);
        native_->refresh();
        return true;
    });
    native->refreshEvent->setEnabled(false);
    native_ = std::move(native);
}

X11Panel::~X11Panel() = default;

bool X11Panel::show(const Input &input, const fcitx::Rect &anchor) {
    if (!native_) return false;
    auto &n = *native_;
    if (axrime_linux_panel_submit(n.panel.get(), &input)) {
        n.frame.reset();
        n.paintedSerial = 0;
        if (n.mapped) n.refreshEvent->setEnabled(true);
    }
    move(anchor);
    return true;
}

void X11Panel::move(const fcitx::Rect &anchor) {
    if (!native_) return;
    auto &n = *native_;
    if (n.anchor == anchor) return;
    n.anchor = anchor;
    if (n.frame) n.refreshEvent->setEnabled(true);
}

void X11Panel::hide() {
    if (!native_) return;
    auto &n = *native_;
    axrime_linux_panel_clear(n.panel.get());
    n.frame.reset();
    n.paintedSerial = 0;
    if (n.mapped) n.refreshEvent->setEnabled(true);
}

bool X11Panel::click(Input &input, float x, float y) {
    return native_ && native_->paintedSerial && native_->frame &&
        axrime_linux_frame_click(native_->frame.get(), &input, x, y);
}
