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
    std::unique_ptr<fcitx::EventSourceIO> event;
    std::unique_ptr<SoftwarePanel, decltype(&axrime_linux_panel_free)> panel;
    Frame frame{};

    explicit Native(Display *d)
        : display(d), window(0), gc(nullptr), panel(nullptr, axrime_linux_panel_free) {}

    ~Native() {
        event.reset();
        if (gc) XFreeGC(display, gc);
        if (window) XDestroyWindow(display, window);
        XCloseDisplay(display);
    }

    void paint() {
        if (!frame.width) return;
        const int screen = DefaultScreen(display);
        XImage *image = XCreateImage(display, DefaultVisual(display, screen),
                                    DefaultDepth(display, screen), ZPixmap, 0,
                                    reinterpret_cast<char *>(const_cast<uint8_t *>(frame.pixels)),
                                    frame.width, frame.height, 32, static_cast<int>(frame.width * 4));
        if (!image) return;
        XPutImage(display, window, gc, image, 0, 0, 0, 0, frame.width, frame.height);
        image->data = nullptr;
        XDestroyImage(image);
        XFlush(display);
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
    native->event = loop.addIOEvent(ConnectionNumber(connection), fcitx::IOEventFlag::In,
        [this, click = std::move(click)](fcitx::EventSourceIO *, int, fcitx::IOEventFlags) {
            while (XPending(native_->display)) {
                XEvent event{};
                XNextEvent(native_->display, &event);
                if (event.type == Expose && event.xexpose.count == 0) native_->paint();
                if (event.type == ButtonPress && event.xbutton.button == Button1 && native_->frame.width)
                    click(event.xbutton.x, event.xbutton.y);
            }
            return true;
        });
    native_ = std::move(native);
}

X11Panel::~X11Panel() = default;

bool X11Panel::show(const Input &input, const fcitx::Rect &anchor) {
    if (!native_) return false;
    auto &n = *native_;
    if (!n.panel) n.panel.reset(axrime_linux_panel_new(preferredLanguage().c_str()));
    n.frame = axrime_linux_panel_draw(n.panel.get(), &input);
    move(anchor);
    XMapRaised(n.display, n.window);
    n.paint();
    return true;
}

void X11Panel::move(const fcitx::Rect &anchor) {
    if (!visible()) return;
    auto &n = *native_;
    const int screen = DefaultScreen(n.display);
    const int width = static_cast<int>(n.frame.width);
    const int height = static_cast<int>(n.frame.height);
    int x = std::clamp(anchor.left(), 0, std::max(0, DisplayWidth(n.display, screen) - width));
    int y = anchor.bottom();
    if (y + height > DisplayHeight(n.display, screen)) y = anchor.top() - height;
    XMoveResizeWindow(n.display, n.window, x, std::max(0, y), width, height);
    XFlush(n.display);
}

bool X11Panel::visible() const {
    return native_ && native_->frame.width;
}

void X11Panel::hide() {
    if (!native_ || !native_->frame.width) return;
    native_->frame = {};
    XUnmapWindow(native_->display, native_->window);
    XFlush(native_->display);
}

bool X11Panel::click(Input &input, float x, float y) {
    return native_ && native_->frame.width && axrime_linux_panel_click(native_->panel.get(), &input, x, y);
}
