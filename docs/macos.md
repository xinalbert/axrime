# macOS 前端

`axrime-egui` 渲染候选页，并通过 Fluent 选择简体中文或英文分页文案。它按系统首选语言顺序选择第一种受支持的语言，没有匹配时使用英文。macOS 用 InputMethodKit 收发输入事件和标记文本，在不获取键盘焦点的 AppKit 面板中用 Metal 渲染 egui。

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

系统识别输入源后，从输入菜单选择 AxRime。在 TextEdit 的新文档键入 `nihao`，确认输入位置显示预编辑、候选窗显示「你好」，按空格提交。再键入 `hao`，用鼠标点选「好」。切换到浏览器的空白输入框，确认预编辑从空状态开始，Command-A 等快捷键仍由当前应用处理。对未完成的拼音，本原型在离开输入焦点或收到系统结束组字请求时取消。

AxRime 激活时，从菜单栏的输入菜单选 **AxRime 设置…**，在默认浏览器修改设置。点击网页的 **完成** 或 **保存并完成** 后，设置服务退出。

在本机 macOS 15.7.7 上，应用包构建、签名检查与原生冒烟测试通过。复制到当前用户目录后，`TISRegisterInputSource` 返回成功，但系统未枚举出 `im.axrime.inputmethod.Pinyin`，因此 TextEdit 和浏览器回放尚未通过。原型内置测试用小词典，词条范围见 [mini_pinyin.dict.yaml](../crates/axrime-core/tests/fixtures/mini_pinyin.dict.yaml)。
