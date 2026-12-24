# AxRime 候选窗字体

AxRime 将下列原版字体随输入法分发，通过字体回退合并覆盖范围。候选窗优先使用外观设置选定的字体，再按语言和系统字体匹配普通文字。Nerd Fonts 私用区图标优先使用其随包字形，避免同一码点取到其他字体的图标。彩色 Emoji 优先使用系统渲染，缺少字形时使用 Noto Color Emoji。

| 文件 | 来源 | 授权 |
| --- | --- | --- |
| `SymbolsNerdFontMono-Regular.ttf` | [Nerd Fonts v3.5.1](https://github.com/ryanoasis/nerd-fonts/releases/tag/v3.5.1) 的 `NerdFontsSymbolsOnly.tar.xz` | [发行许可、图标来源与许可](licenses/Nerd-Fonts/UPSTREAM-README.md) |
| `JuliaMono-Regular.ttf` | [JuliaMono v0.63.2](https://github.com/cormullion/juliamono/blob/v0.63.2/JuliaMono-Regular.ttf) | [SIL OFL 1.1](licenses/JuliaMono-OFL.txt) |
| `PlangothicP1-Regular.ttf`、`PlangothicP2-Regular.ttf` | [遍黑体 V2.9.5795](https://github.com/Fitzgerald-Porthmouth-Koenigsegg/Plangothic_Project/releases/tag/V2.9.5795) | [SIL OFL 1.1](licenses/Plangothic-OFL.txt) |
| `unifont.otf`、`unifont_upper.otf` | [GNU Unifont 17.0.05](https://unifoundry.com/pub/unifont/unifont-17.0.05/font-builds/) | [SIL OFL 1.1 或 GPL 2+（附字体嵌入例外）](licenses/GNU-Unifont-LICENSE.txt)，本项目按 OFL 分发 |
| `NotoColorEmoji.ttf` | [Noto Emoji v2.051](https://github.com/googlefonts/noto-emoji/blob/v2.051/fonts/NotoColorEmoji.ttf) | [SIL OFL 1.1](licenses/Noto-Color-Emoji-OFL.txt)，字体内版权声明为 Copyright 2022 Google Inc. |

Nerd Fonts 的 `licenses/Nerd-Fonts/` 另收录 [Nerd Fonts 的 MIT 文本](licenses/Nerd-Fonts/LICENSE.txt)、各图标集的许可与归属声明，以及 [Weather Icons 的 OFL 文本](licenses/Nerd-Fonts/Weather-Icons-OFL.txt)。macOS 安装包将本说明和 `licenses/` 放到 `AxRime.app/Contents/Resources/fonts/`。字体文件内嵌于输入法可执行文件。

## 覆盖复测

2026-12-24 在 macOS 上用 AxRime 实际候选窗字体链检查单码点，区块分母依据 [Unicode 17.0](https://www.unicode.org/Public/17.0.0/ucd/UnicodeData.txt) 的已分配字符。图标以 [Nerd Fonts v3.5.1 官方映射](https://github.com/ryanoasis/nerd-fonts/blob/v3.5.1/glyphnames.json) 去重计数，Powerline 为其中 `pl-` 和 `ple-` 开头的映射。Emoji 通过实际整串塑形和非透明彩色像素复测。

| 范围 | 原版候选窗 | 加入回退后 |
| --- | ---: | ---: |
| Box Drawing / Block Elements / Braille | 128 / 32 / 256 | 128 / 32 / 256 |
| Legacy Computing / Supplement | 0 / 0 | 250 / 695 |
| Powerline / Nerd Fonts | 38 / 268 | 40 / 10,617 |
| 数学运算符、补充运算符、数学字母数字及两组杂项数学符号 | 1,682 | 1,684 |
| CJK 统一表意文字及扩展区 | 27,500 | 101,984 |
| 默认拼音词库的不同字符 | 26,121 | 40,517 |
| 现代韩文音节 | 0 | 11,172 |
| 默认词库的彩色 Emoji 序列 | 1,767 | 1,778 |

随包的 Noto Color Emoji 单独成功绘制 [Emoji 17.0 测试集](https://www.unicode.org/Public/17.0.0/emoji/emoji-test.txt)中全部 3,944 条 `fully-qualified` 序列。候选窗的文本覆盖按单码点计，汉字异体字序列需单独验证。应用内的行内预编辑和上屏文字由接收应用排版。

## 文件校验

```text
40a07da0d1601215eb6b89312eb44128a3e2f36675d3e1f518264bd391fc7023  JuliaMono-Regular.ttf
72a635cb3d2f3524c51620cdde406b217204e8a6a06c6a096ff8ed4b5fd6e27b  NotoColorEmoji.ttf
550b5d0775b15405946b18f4843df439a51e69508d7e6778d94c1f7a53dc5ad6  PlangothicP1-Regular.ttf
681933370adfe0fc7253f77735275a82fea09fe4f8adba907bdeb46c110daf8f  PlangothicP2-Regular.ttf
fe471e538392f51910faab985fa8e192a39dd3426125edd15b71b3680df0e749  SymbolsNerdFontMono-Regular.ttf
85701ab9b1e251ee16f4df00b13f22eac311d72b7dab427a7d975fe7f5064702  unifont.otf
f4fd6d5d752726d384feef175bb780c9f29382cd4941c9e1e6990d7c3822a090  unifont_upper.otf
```
