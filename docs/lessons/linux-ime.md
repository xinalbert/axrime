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
