# 候选窗字体

在 **AxRime 设置 → 候选窗外观 → 候选字体** 中填写本机安装的字体家族名，或留空使用系统默认。AxRime 会先尝试指定字体，再按本机语言选择系统文字与符号字体。界面仍使用原来的候选内容和快捷键映射。

| 平台 | 简体中文优先使用 | 彩色 emoji 优先使用 |
| --- | --- | --- |
| macOS | 系统的 `Hiragino Sans GB.ttc`，回退到苹方等字体 | Apple Color Emoji |
| Windows | 微软雅黑，回退到等线、宋体等字体 | Segoe UI Emoji |
| Linux X11 | 本机的 Noto Sans CJK SC、思源黑体等字体 | Noto Color Emoji 等已安装的彩色字体 |

第一个中文语言偏好决定优先使用简体、台湾繁体或香港繁体字形。数学记号和生僻字可以由本机的 STIX Two Math、Apple Symbols、Segoe UI Symbol、BabelStone Han 和 GNU Unifont 等字体补齐。彩色 emoji 无法由本机字体绘制时，会查找内置的 Twemoji 图标，再尝试普通文本绘制。

字体文件从本机读取。安装新字体后重启 AxRime 即可重新扫描。GNOME Shell 或 Fcitx 5 Wayland 负责绘制候选窗时，字体和 emoji 由其界面配置决定。
