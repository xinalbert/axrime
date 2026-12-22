# Linux 输入法加载与预编辑提交

## Fcitx 5 动态插件文件名

Debian 12 的 Fcitx 5 5.0.21 能列出 AxRime，但切换后按键直接进入应用。日志报告找不到 `axrime.so`。CMake 生成的模块名是 `libaxrime.so`，Fcitx 5 直接按 addon 配置的 `Library` 值查找库。

`addon.conf` 使用 `Library=libaxrime` 与模块名对齐。验收时切换到 AxRime 后输入 `nihao`，检查应用收到预编辑。菜单枚举在 on-demand 插件加载之前完成，所以只检查输入法列表不足以判断插件是否工作。

## 失焦时的自动提交

在 Qt 5.15 和 KWin 5.27 的 Wayland 文本输入 v2 中，普通控件预编辑为 `ni` 时按 Tab 切到密码框。加标记前，应用把 `ni` 追加到普通控件。Wayland 跟踪显示 `preedit_string("ni", "ni")`，第二个参数供应用在失焦时提交。Fcitx 5 的 Qt 输入上下文模块也会使用客户端预编辑的提交文本。

AxRime 给客户端预编辑设置 `TextFormatFlag::DontCommit`，只在 Rust 会话返回上屏文本时调用 `commitString`。修正后 Wayland 发送 `preedit_string("ni", "")`。Qt 原生 Wayland、Qt 的 Fcitx 5 模块和 GTK 加 Fcitx 5 的回放均验证了这三步。

1. 输入 `nihao`、`2`、`1`，普通控件最后只收到「你好」。
2. 再输入 `ni` 并按 Tab，普通控件保留「你好」。
3. 密码框直接收到 `ni2`。

核对入口见 [Fcitx 5 适配器](../../crates/axrime-linux/native/addon.cpp)和 [Linux 安装与回放](../linux.md)。

## Shift 组合产生的标点

IBus 和 Fcitx 5 的入口原先整体跳过 Shift 组合键，导致 `?`、`<`、`>` 无法到达 Rust 会话。现在按键产生 ASCII 标点时由会话决定是否消费，应用快捷键仍按修饰键过滤。在 Debian 12 arm64 容器中，用 Xvfb 和同一个 GTK 输入框对两种适配器分别回放 `nihao`、逗号、Shift 加斜杠、Shift 加逗号和 Shift 加句点，均收到「你好，？《》」并清空预编辑。

## X11 候选窗和按键延迟

首次出现候选时，Fcitx 5 在按键回调内连接 X server 并加载字体。后续按键在同一回调内栅格化候选页，再调用 Xlib 提交像素。现在 Fcitx 事件循环在回调结束后创建窗口并提交像素，后台线程负责字体与栅格化。请求最多保留正在绘制的一页和最新待绘制的一页。换页或取消会立即清除旧点击区域，X11 事件序列号用于识别画面更新前已经排队的点击。

在 Apple M4 的 Debian 12 arm64 容器中，用 Fcitx 5.0.21、Xvfb 和 GTK 测试窗口，以两候选每页和 30 ms 键间隔回放 `nihao = - Space`。前后交替各测三轮，每轮 12 次组字。首次出现候选的 `i` 按键回调中位数由 9.256 ms 降到 0.068 ms，原路径三轮为 4.394–64.594 ms。后续有候选的按键，每轮 P95 的中位数由 0.822 ms 降到 0.109 ms。回放还验证了鼠标选词、Esc、失焦和密码框。计时覆盖 Fcitx 插件的按键回调，真实桌面的候选首帧延迟仍待测量。X11 的连接与提交仍在 Fcitx 的事件循环内，X server 响应慢时可能延迟其他事件。
