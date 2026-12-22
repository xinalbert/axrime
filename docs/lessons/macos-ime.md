# macOS 输入源与原生回放

在 macOS 15.7.7 的本地回放中，`IMKInputController` 的初始化器拒绝直接传入测试用的文本客户端，报 `unexpected client proxy of class TestClient`。让真实的控制器代理 InputMethodKit，把本地会话和候选窗口逻辑放进 `AxrimeClientSession`，即可通过模拟客户端验证同一条按键路径和真实 Metal 面板。复跑用 `sh scripts/check-macos.sh`。

在 macOS 15.7.7 上，用同一个 AxRime 二进制和单一拼音模式做对照。应用标识以 `.inputmethod` 结尾时，`TISRegisterInputSource` 返回成功但枚举为空。在 `.inputmethod` 后加上应用名，使用 `im.axrime.inputmethod.AxRime` 后，系统枚举到应用和可选择的简体中文拼音模式。修改应用标识时，一起更新模式 ID 和 `InfoPlist.strings` 的菜单名称键。

从用户输入法目录运行 `AxRime.app/Contents/MacOS/AxRime --register`，以实际查询到目标输入源且 `TISEnableInputSource` 成功作为注册验收。原生冒烟测试覆盖预编辑、候选窗与上屏，在 TextEdit 和浏览器中还要验证系统转发按键的路径。
