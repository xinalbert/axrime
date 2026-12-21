# 候选窗字体

`axrime-egui` 保留 egui 的默认字体，再用本机已安装的字体补齐字形。第一个中文语言偏好决定优先使用的汉字字形，支持简体、台湾繁体和香港繁体。无中文语言偏好时从简体字形开始查找。字体回退用于绘制候选和标签，候选文本照常上屏。

| 用途 | 优先选用 | 补充 |
| --- | --- | --- |
| 汉字和常见单位 | Noto Sans CJK SC／TC／HK、思源黑体 | Hiragino Sans GB、苹方、黑体、微软雅黑、微软正黑体等本机字体 |
| 数学记号 | Noto Sans Math | STIX Two Math、Cambria Math |
| 箭头和其他符号 | Noto Sans Symbols、Noto Sans Symbols 2 | Apple Symbols、Segoe UI Symbol |
| 生僻汉字 | BabelStone Han | GNU Unifont 及 Unifont Upper |

安装所需字体后重启 AxRime，候选窗便会重新查找字体。当前应用包使用本机字体，缺字覆盖取决于所安装的字体和版本。

前端创建 egui 上下文后调用 `axrime_egui::set_system_fonts`，传入有序的系统语言标签。当前 macOS 前端已接入，字体选择 crate 也通过了 Linux 和 Windows 目标的编译检查。
