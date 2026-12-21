#pragma once
#include "bridge.h"
#include <fcitx-utils/event.h>
#include <fcitx-utils/rect.h>
#include <functional>
#include <memory>
#include <string>

class X11Panel {
public:
    using Click = std::function<void(float, float)>;
    X11Panel(fcitx::EventLoop &loop, const std::string &display, Click click);
    ~X11Panel();
    bool show(const Input &input, const fcitx::Rect &anchor);
    void move(const fcitx::Rect &anchor);
    void hide();
    bool visible() const;
    bool click(Input &input, float x, float y);

private:
    struct Native;
    std::unique_ptr<Native> native_;
};
