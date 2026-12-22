# macOS 输入源与原生回放

在 macOS 15.7.7 的本地回放中，`IMKInputController` 的初始化器拒绝直接传入测试用的文本客户端，报 `unexpected client proxy of class TestClient`。让真实的控制器代理 InputMethodKit，把本地会话和候选窗口逻辑放进 `AxrimeClientSession`，即可通过模拟客户端验证同一条按键路径和真实 Metal 面板。复跑用 `sh scripts/check-macos.sh`。

在 macOS 15.7.7 上，用同一个 AxRime 二进制和单一拼音模式做对照。应用标识以 `.inputmethod` 结尾时，`TISRegisterInputSource` 返回成功但枚举为空。在 `.inputmethod` 后加上应用名，使用 `im.axrime.inputmethod.AxRime` 后，系统枚举到应用和简体中文拼音模式。修改应用标识时，一起更新模式 ID 和 `InfoPlist.strings` 的菜单名称键。

在登录的桌面会话中，`TISEnableInputSource` 可以返回 `0`，同时父输入源仍为禁用，选择拼音模式返回 `-50`。`--register` 会重新查询父输入源和拼音模式的启用状态。桌面验收需核对当前输入源 ID 并在 TextEdit 输入 `nihao` 后按空格确认上屏。原生冒烟测试使用模拟客户端覆盖预编辑、候选窗和上屏。

输入源菜单和键盘设置用 PDF 的原始尺寸布局。一次将应用图标直接导出为菜单 PDF 后，AppKit 读到 768 × 768 点，整个输入源列表被单行撑高。菜单、调色板和输入法图标键使用单独的 16 × 16 点 PDF，`scripts/check-macos.sh` 用 AppKit 检查成品中的图标尺寸。

用 `ditto` 将已签名的应用复制到已有的 `target/AxRime.app` 时，旧版资源会留在目标目录，导致最终成品的签名校验失败。构建脚本在签名后整体替换应用包，`scripts/check-macos.sh` 校验最终成品。向已有包里加入额外资源后重建，可以验证该资源被清除且签名恢复有效。

macOS 候选窗曾在透明的 `NSPanel` 中显示不透明的矩形底色。只给 `CAMetalLayer` 设置圆角时，窗口截图中四角的 alpha 仍为 255。让 egui 绘制圆角填充，Metal 以透明色清屏，并用 `PostMultiplied` 配置启用合成后，无阴影窗口截图中四角的 alpha 为 0，窗内底色仍为 255。原生冒烟测试检查 `NSPanel` 和 Metal 层均允许透明。
