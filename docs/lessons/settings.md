# 设置保存与候选页刷新

## 配置刷新与候选菜单

适配器只在空预编辑收到第一个字母时读取新页大小。回放用例先以每页 2 个候选打开菜单，翻至第二页后仍可用数字 1 上屏「丙」，再启动下一段输入时才使用新页大小。回归库覆盖了配置读取失败时沿用当前页大小的路径。见[输入会话测试](../../crates/axrime-core/tests/table_session.rs)。

## 原生配置菜单与网页会话

GNOME 键盘设置通过 `ibus-setup-<引擎名>.desktop` 打开首选项，IBus 自己的设置工具读取组件 XML 的 `setup`。Fcitx 5 设置工具通过 `fcitx://config/inputmethod/axrime` 取得 `External` 配置项，再启动该项的命令。已用 `gio launch` 检查桌面条目，并在 Fcitx 5 的 Qt 配置窗口点选该项，确认两条路径都启动独立的网页服务。安装入口见 [Linux 系统输入法](../linux.md)。

页面只有收到实际操作才发送活动通知，避免打开未使用的标签页延长会话。模拟时钟测试检查活动延长超时，以及同源鉴权后的完成请求关闭会话。见[设置服务测试](../../crates/axrime-settings/src/tests.rs)。
