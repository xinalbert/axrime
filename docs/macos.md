# macOS 前端

`axrime-egui` 渲染候选页，并通过 Fluent 选择简体中文或英文分页文案。它按系统首选语言顺序选择第一种受支持的语言，没有匹配时使用英文。macOS 用 InputMethodKit 收发输入事件和标记文本。后台串行绘制候选页，AppKit 在主线程将最新画面显示在不获取键盘焦点的面板中。

## 构建与原生冒烟测试

在 macOS 上使用安装了 SDK 的 Xcode 或 Command Line Tools，以及 Node.js 22.12 或以上。构建产物是 `target/AxRime.app`，包含网页设置程序及资源，脚本默认用 ad hoc 签名。若已有可用的代码签名身份，构建时可以传入 `AXRIME_CODESIGN_IDENTITY`。

```sh
sh scripts/build-macos.sh
sh scripts/check-macos.sh
```

冒烟测试用独立的模拟文本客户端和真实的 AppKit 候选面板，逐键回放 `nihao`。它检查标记文本、空格上屏「你好」、鼠标点选、Command-A 透传及切换客户端时取消旧预编辑。系统输入源的安装和端到端验收需在登录的桌面会话中进行。

## 安装与验收

```sh
mkdir -p "$HOME/Library/Input Methods"
ditto target/AxRime.app "$HOME/Library/Input Methods/AxRime.app"
"$HOME/Library/Input Methods/AxRime.app/Contents/MacOS/AxRime" --register
```

系统识别输入源后，在「系统设置 → 键盘 → 输入源 → 编辑 → ＋ → 简体中文」添加 **AxRime - Pinyin**（**AxRime 拼音**），点击 **完成** 保存，然后从输入菜单选择 AxRime。在 TextEdit 的新文档键入 `nihao`，确认输入位置显示预编辑、候选窗显示「你好」，按空格提交。再键入 `hao`，用鼠标点选「好」。切换到浏览器的空白输入框，确认预编辑从空状态开始，Command-A 等快捷键仍由当前应用处理。对未完成的拼音，本原型在离开输入焦点或收到系统结束组字请求时取消。

覆盖安装系统目录里的版本后，如果菜单可以选中 AxRime，但键入拼音没有预编辑或候选，注销 macOS 账号并重新登录后再试。在 macOS 15.7.7 上已验证，重新登录后系统启动了 AxRime，键入 `nihao` 显示首选「你好」。

候选超过一页时，用 `-` 翻上一页、`=` 翻下一页。也可以用 Page Up、Page Down 或点候选窗下方的翻页按钮。

单按左 Shift 或右 Shift，松开时切换中英文。光标附近会短暂显示「中」或「A」。切到英文会按原样上屏当前预编辑，之后由应用直接接收英文字母和标点。再单按一次 Shift 回到拼音。Shift+A 等组合键保留原有行为。

AxRime 激活时，从菜单栏的输入菜单选 **打开 AxRime 设置…**，在默认浏览器修改设置。点击网页的 **完成** 或 **保存并完成** 后，设置服务退出。

在本机 macOS 15.7.7 上，从当前用户目录安装时，系统能枚举 `im.axrime.inputmethod.AxRime.Pinyin`。一次桌面会话验证中，即使拼音模式报告已启用且可选，父输入源仍处于禁用状态，实际切换返回 `-50`。从系统目录安装并在键盘设置里添加、保存后，已确认可以切换。用 `--register-only` 可单独检查系统是否枚举到输入源，`--register` 还会重新查询应用和拼音模式的启用状态。

默认构建内置测试用小词典，词条范围见 [mini_pinyin.dict.yaml](../crates/axrime-core/tests/fixtures/mini_pinyin.dict.yaml)。
