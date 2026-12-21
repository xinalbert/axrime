# macOS 输入源与原生回放

在 macOS 15.7.7 的本地回放中，`IMKInputController` 的初始化器拒绝直接传入测试用的文本客户端，报 `unexpected client proxy of class TestClient`。让真实的控制器代理 InputMethodKit，把本地会话和候选窗口逻辑放进 `AxrimeClientSession`，即可通过模拟客户端验证同一条按键路径和真实 Metal 面板。复跑用 `sh scripts/check-macos.sh`。

安装验收应在 `TISRegisterInputSource` 返回后继续查询目标 ID 并确认启用。本机曾收到注册成功状态，但后续查询没有返回目标输入源。原生回放验证的是客户端与候选窗逻辑，系统输入源是否可选由实际安装回放确认。
