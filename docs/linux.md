# Linux 系统输入法

| 桌面或应用 | 接入路径 | 候选窗 |
| --- | --- | --- |
| GNOME | IBus 原生引擎 `axrime` | IBus / GNOME Shell |
| KDE Plasma Wayland | Fcitx 5 注册为 KWin 虚拟键盘，由 Wayland 输入法协议交付按键、预编辑和上屏 | Fcitx 5 的 Wayland 界面 |
| KDE Qt 应用 | Fcitx 5 的 Qt 输入上下文模块 | Wayland 下由 Fcitx 5 显示，X11 下可用 AxRime egui 浮窗 |

IBus 和 Fcitx 5 共用 `axrime-linux` 的 Rust 会话桥接。系统协议接入使用两个窄 C++ 入口。Fcitx 5 在 Wayland 上接管候选窗的定位。X11 上符合条件的 Fcitx 5 输入上下文使用 `axrime-egui`，分页文案由 Fluent 提供，候选字形使用[系统字体回退](fonts.md)。IBus 使用系统候选窗。

构建脚本需要 Node.js 22.12 或以上，用于编译安装包里的网页设置。

## GNOME / IBus

在 Linux 上安装 Rust 1.88 或以上、C++ 编译器、CMake、pkg-config、IBus 和 IBus 开发包。Debian / Ubuntu 的 IBus 开发包为 `libibus-1.0-dev`。

```sh
sh scripts/build-linux.sh ibus
sudo cmake --install target/linux-ON-OFF
```

重新登录，让 IBus 重新读取组件清单。运行 `ibus list-engine`，确认列表包含 `axrime`。在 GNOME「设置 → 键盘 → 输入源」添加「中文」下的 **AxRime Pinyin**，切换至该输入源后在普通文本框中回放。

点击 AxRime 输入源菜单里的 **首选项**，或在切换到 AxRime 后从输入法状态菜单打开 **AxRime Settings…**。IBus Preferences 也可通过 AxRime 的设置入口打开同一网页。

## KDE Plasma / Fcitx 5

在 Linux 上安装 Rust 1.88 或以上、C++ 编译器、CMake、Fcitx 5 Core 的开发包和 Xlib 开发包。Debian / Ubuntu 的开发包为 `libfcitx5core-dev` 和 `libx11-dev`。系统还需要 Fcitx 5 的 Wayland 模块和设置工具，两者依发行版拆分。交由 Qt 输入上下文模块接入的应用需安装对应 Qt 主版本的 Fcitx 5 插件。

```sh
sh scripts/build-linux.sh fcitx5
sudo cmake --install target/linux-OFF-ON
```

在 Plasma Wayland「系统设置 → 虚拟键盘」选择 **Fcitx 5**，让 KWin 启动输入法。打开 Fcitx 5 设置，添加 **AxRime Pinyin**，然后切换输入法。允许 Qt 应用优先走 Wayland 文本输入接口。需要 Qt 模块接入时，可对单个应用设置 `QT_IM_MODULE=fcitx`，例如 XWayland 应用或缺少可用 Wayland 文本输入协议的 Qt 应用。X11 会话可按发行版说明启动 Fcitx 5，Qt 应用使用 `QT_IM_MODULE=fcitx`。

在 Fcitx 5 输入法列表选中 **AxRime Pinyin**，点配置，再点 **Open AxRime Settings in browser** 旁边的配置按钮。

同时构建两种适配器可以运行 `sh scripts/build-linux.sh all`，对应安装目录为 `target/linux-ON-ON`。脚本默认安装前缀是 `/usr`。发行版使用特定 Fcitx 5 插件目录时，可以用 `-DCMAKE_INSTALL_LIBDIR=...` 指定，配置文件安装到前缀内的 `share`。打包时可以设置 `DESTDIR` 暂存，组件会按配置时的最终安装前缀查找可执行文件。

两种适配器使用 [`assets/dictionaries/`](../assets/dictionaries/README.md) 中的默认中英文词表。构建会生成全拼索引，安装时将索引、英文子表及许可说明放入前缀内的 `share/axrime/dictionaries/`。

## 回放

1. 输入 `nihao`，预编辑显示原编码，候选首项显示「你好」。
2. 按 `2`，预编辑显示「你hao」。按 `1`，文本框中应出现「你好」，预编辑和候选清空。
3. 再输入 `ni`，按 Esc 或切换焦点，预编辑取消。
4. 在密码框输入 `ni2`，检查字符直接交给应用。

GNOME 与 KDE 接入使用自建的小型全拼词典，每页最多 5 项。

## 个人词库和学习

IBus 和 Fcitx 5 默认学习已上屏的选词。常选词在同组全拼候选中优先出现，一次预编辑里分段选出的新词会加入个人词库。高亮候选后按 `Ctrl+Delete` 可删除该词同一编码的个人词条和词频记录。打开 [AxRime 设置](settings.md) 可以关闭学习、编辑个人词库和导入导出备份。

使用内置词库、空白用户数据和每页两个候选回放以下按键。

1. 输入 `ni → 2` 上屏「妮」。再次输入 `ni → Space`，首选应为「妮」。
2. 输入 `nihao → = → 1 → Space`，分段上屏「妮好」。重启输入法进程后，`nihao` 的首选应为「妮好」。
3. 高亮「妮好」后按 `Ctrl+Delete`，预编辑应保留，按空格上屏「你好」。再重启一次，首选仍为「你好」。
4. 普通输入框的预编辑按 Esc 或失焦后应取消。密码框应直接收到 `ni2`，取消的预编辑和密码框输入均不计入词频。
