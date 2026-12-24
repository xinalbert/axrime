# macOS 前端

[English](macos.en.md) · 简体中文

## 安装与验收

AxRime 需要 macOS 13 或更新版本。双击与 Mac 架构匹配的 `.pkg`，按安装器提示完成安装。升级时直接运行新版 `.pkg` 即可，现有设置、导入的词库、个人词条和词频会保留。安装包将 `AxRime.app` 放入 `/Library/Input Methods`，并分别尝试在系统和当前登录用户的桌面会话中注册输入源。覆盖安装时，安装包会重启该用户正在运行的 AxRime。

从源码构建安装包时，在仓库根目录运行 `sh scripts/package-macos.sh`，生成的 `.pkg` 位于 `target/`。

系统识别输入源后，在「系统设置 → 键盘 → 文字输入 → 编辑 → ＋ → 简体中文」添加 **AxRime 拼音**（**AxRime - Pinyin**），点击 **完成** 保存，然后从输入菜单选择 AxRime。在「文本编辑」的新文档键入 `nihao`，确认输入位置显示预编辑、候选窗显示「你好」，按空格提交。再键入 `hao`，用鼠标点选「好」。切换到浏览器的空白输入框，确认预编辑从空状态开始，Command-A 等快捷键仍由当前应用处理。对未完成的拼音，AxRime 在离开输入焦点或收到系统结束组字请求时取消。

覆盖安装系统目录里的版本后，如果菜单可以选中 AxRime，但键入拼音没有预编辑或候选，注销 macOS 账号并重新登录后再试。在 macOS 15.7.7 上已验证，重新登录后系统启动了 AxRime，键入 `nihao` 显示首选「你好」。

如果刚安装后列表里没有 AxRime，可重新打开键盘设置。若仍未出现，注销 macOS 后重新登录再添加。

## 卸载与保留用户数据

1. 先切换到其他输入法。在「系统设置 → 键盘 → 文字输入 → 编辑」下，选中已添加的各个 AxRime 输入源，点 `−` 移除，最后点 **完成**。
2. 在 Finder 按 `⌘⇧G` 打开 `/Library/Input Methods`，将 `AxRime.app` 移到废纸篓。系统可能要求管理员授权。如果还手动安装过开发副本，也在 `~/Library/Input Methods` 移除该副本。
3. 如果输入菜单仍显示 AxRime，注销 macOS 后重新登录。

个人数据默认在 `~/Library/Application Support/AxRime`，包括配置、导入的词库、个人词条和已学习的词频。保留该目录可供重装后使用。若要同时清除个人数据，先备份，再将该目录移到废纸篓。如果设置了 `AXRIME_CONFIG_FILE`，请核对自定义配置路径和所在目录中的 AxRime 数据。

移除应用后，可按需清除安装收据。`pkgutil --forget` 只清理收据。先运行 `pkgutil --pkgs | grep -i axrime`，然后对列出的 AxRime 收据执行相应命令。

```sh
sudo pkgutil --forget im.axrime.inputmethod.AxRime.pkg
sudo pkgutil --forget im.axrime.inputmethod.pkg  # 仅当旧版收据存在
```

## 拼音与设置

在终端使用 `axrime` 需要[单独安装 CLI](../README.zh-CN.md#命令行工具)。从输入菜单打开设置后，可直接导入和导出拼音词库。

候选超过一页时，用 `-` 或 Page Up 翻上一页，用 `=` 或 Page Down 翻下一页。候选文字超出可用宽度时会换行。

候选窗打开时，用上下方向键高亮词条，再按 Ctrl+Delete 清除该词文和编码对应的个人词条与本机词频。当前拼音和已确认的分段保留，候选即时更新。系统词条仍可选。

有预编辑时，按回车直接上屏已确认文字和剩余原始字母，按空格确认高亮候选。没有预编辑时，回车交给当前应用。

全拼模式可以同时查中文词库和[独立英文词库](settings.md#英文词库)。加载词库后直接输入 `macmini` 或 `macmin` 选择「Mac mini」。输入 `woyong'macmini'` 可以整句上屏「我用 Mac mini」。两个撇号也可包住没有完整拼音读法的自定义英文片段，例如 `woyong'foobar'fenxishuju`。

拼音模式下单按左 Shift 或右 Shift，松开时切换中英文。光标附近会短暂显示「中」或「A」。切到英文会按原样上屏当前预编辑，之后由应用直接接收英文字母和标点。再单按一次 Shift 回到拼音。Shift+A 等组合键保留原有行为。

AxRime 候选窗优先用 Apple Color Emoji，缺字时用随包的 Noto Color Emoji。词语联想来自[随包的 Emoji 词表](../assets/dictionaries/README.md#emoji-词表)。在应用的「编辑 → 表情与符号」可打开 macOS 的[字符检视器](https://support.apple.com/guide/mac-help/use-emoji-and-symbols-on-mac-mchlp1560/mac)。

全拼模式可用 `u+` 加十六进制码点插入字符，例如 `u+30ede` 得到「𰻞」、`u+28ff` 得到「⣿」、`u+e0b0` 得到 Powerline 分隔符。候选窗的[内置字体、覆盖范围与许可](../assets/fonts/README.md)随安装包提供。

AxRime 激活时，从菜单栏的输入菜单选 **打开 AxRime 设置…**，在默认浏览器修改设置。点击网页的 **完成** 或 **保存并完成** 后，设置服务退出。

从同一菜单选 **重新部署** 可以让 AxRime 重新读取全拼和英文词库。在设置页的 **全拼词库** 中，点 **添加词库文件…**，选取 `.dict.yaml` 及其引用的子表，再点 **导入并启用**。AxRime 会编译 `.axdict`，加载完成后的下一段输入使用新词库。可从同一处导出 YAML 或恢复内置词库。[词库导入与备份](settings.md#启动)

在候选窗外观中可以调整编号与候选文字的垂直对齐，默认居中。候选换行时，编号与第一行对齐。保存后的设置在下一次开始输入时生效。

## 德语和韩语

从「系统设置 → 键盘 → 文字输入 → 编辑 → ＋」添加 **AxRime 德语**（**AxRime - German**）。切换后使用 macOS 德语键位。输入 `straße` 或 `strasse`，按候选数字键或点击词条上屏。空格提交原有拼写并插入一个空格。使用 Page Up 和 Page Down 翻页。在配置文件旁放置 `german.dict.yaml` 可以替换默认词库，格式为 `词形<Tab>编码<Tab>权重`，编码可含 `ä ö ü ß`，也可以为同一词形添加 ASCII 编码。词库更新在下一段输入时生效。

在同一位置的「韩语」中可添加 **AxRime 韩语（两套式）**（**AxRime - Korean (2-Set)**）。使用标准两套式键位输入 `gksrmf`，依次组字为 `한글`。后续按键可以提交前一音节并在行内继续组后一音节。退格按键位撤回当前字母，空格提交并插入空格，回车提交当前音节。

## 日语输入

从「系统设置 → 键盘 → 文字输入 → 编辑 → ＋ → 日语」添加 **AxRime 日语**（**AxRime - Japanese**）。用罗马字输入，行内会显示平假名。

| 按键 | 输出 |
| --- | --- |
| `konnichiha` → 回车 | こんにちは |
| `nihongo` → 空格 → 回车 | 日本語 |
| `ko-hi-` → 空格 → 空格 → 回车 | コーヒー |

空格打开候选窗，再按空格或上下方向键切换候选。候选超过一页时用 Page Up / Page Down 翻页，回车、数字键或点击可上屏。按 Esc 返回假名编辑。当前版本按完整读音查词，覆盖单词和词典收录的词组。整句切分、送假名活用和日语词频学习待后续实现。

在配置文件旁放置 `japanese.dict.yaml` 可以替换默认词库。每条记录按 Tab 分隔，格式为「词形、平假名读音、可选权重」。词库在下一段输入时生效。来源和许可见[日语词库](../assets/dictionaries/japanese/README.md)。

## 构建与原生冒烟测试

`axrime-egui` 渲染候选页。macOS 用 InputMethodKit 收发输入事件和标记文本。后台串行绘制候选页，AppKit 在主线程将最新画面显示在不获取键盘焦点的面板中。

在 macOS 上使用安装了 SDK 的 Xcode 或 Command Line Tools，以及 Node.js 22.12 或以上。构建产物是 `target/AxRime.app`，包含网页设置程序及资源，脚本默认用 ad hoc 签名。若已有可用的代码签名身份，构建时可以传入 `AXRIME_CODESIGN_IDENTITY`。

```sh
sh scripts/build-macos.sh
sh scripts/check-macos.sh
```

冒烟测试用独立的模拟文本客户端和真实的 AppKit 候选面板，逐键回放 `nihao`。它检查标记文本、空格上屏「你好」、鼠标点选、Command-A 透传及切换客户端时取消旧预编辑。测试程序自行控制安全输入状态，避免其他桌面应用干扰回放。系统输入源的安装和端到端验收需在登录的桌面会话中进行。

构建会编译 [`assets/dictionaries/`](../assets/dictionaries/README.md) 中的全拼词库，并将英文主表和子表一起放入安装包。通过设置导入的全拼词库或配置目录中的英文、德语词库优先加载。打包时可将 `AXRIME_BUNDLED_DICTIONARIES` 指向另一套词库，目录须包含 `pinyin.dict.yaml`、`english.dict.yaml`、其引用的 `en_dicts/` 和 `Dictionary-NOTICES.txt`。也可在该目录提供 `german.dict.yaml` 并记录来源和许可。[德语基础词库](../crates/axrime-macos/data/german.dict.yaml)

## 开发调试时手动注册输入源

调试输入源注册时，可以将构建产物复制到当前用户的输入法目录。

```sh
mkdir -p "$HOME/Library/Input Methods"
ditto target/AxRime.app "$HOME/Library/Input Methods/AxRime.app"
"$HOME/Library/Input Methods/AxRime.app/Contents/MacOS/AxRime" --register
```

在本机 macOS 15.7.7 上，从当前用户目录安装时，系统能枚举 `im.axrime.inputmethod.AxRime.Pinyin`。一次桌面会话验证中，即使拼音模式报告已启用且可选，父输入源仍处于禁用状态，实际切换返回 `-50`。从系统目录安装并在键盘设置里添加、保存后，已确认可以切换。用 `--register-only` 可单独检查系统是否枚举到输入源，`--register` 还会重新查询应用和拼音模式的启用状态。
