# macOS 输入源与原生回放

在 macOS 15.7.7 的本地回放中，`IMKInputController` 的初始化器拒绝直接传入测试用的文本客户端，报 `unexpected client proxy of class TestClient`。让真实的控制器代理 InputMethodKit，把本地会话和候选窗口逻辑放进 `AxrimeClientSession`，即可通过模拟客户端验证同一条按键路径和真实 AppKit 候选窗。复跑用 `sh scripts/check-macos.sh`。

在 macOS 15.7.7 上，用同一个 AxRime 二进制和单一拼音模式做对照。应用标识以 `.inputmethod` 结尾时，`TISRegisterInputSource` 返回成功但枚举为空。在 `.inputmethod` 后加上应用名，使用 `im.axrime.inputmethod.AxRime` 后，系统枚举到应用和简体中文拼音模式。修改应用标识时，一起更新模式 ID 和 `InfoPlist.strings` 的菜单名称键。

在登录的桌面会话中，`TISEnableInputSource` 可以返回 `0`，同时父输入源仍为禁用，选择拼音模式返回 `-50`。`--register` 会重新查询父输入源和拼音模式的启用状态。桌面验收需核对当前输入源 ID 并在 TextEdit 输入 `nihao` 后按空格确认上屏。原生冒烟测试使用模拟客户端覆盖预编辑、候选窗和上屏。

输入源菜单和键盘设置用 PDF 的原始尺寸布局。一次将应用图标直接导出为菜单 PDF 后，AppKit 读到 768 × 768 点，整个输入源列表被单行撑高。菜单、调色板和输入法图标键使用单独的 16 × 16 点 PDF，`scripts/check-macos.sh` 用 AppKit 检查成品中的图标尺寸。

用 `ditto` 将已签名的应用复制到已有的 `target/AxRime.app` 时，旧版资源会留在目标目录，导致最终成品的签名校验失败。构建脚本在签名后整体替换应用包，`scripts/check-macos.sh` 校验最终成品。向已有包里加入额外资源后重建，可以验证该资源被清除且签名恢复有效。

macOS 候选窗曾在透明的 `NSPanel` 中显示不透明的矩形底色。候选内容需要绘制到透明缓冲区，四角由 egui 留空，并由 AppKit 合成。原生冒烟测试检查候选图像的四角像素 alpha 为 0、内部像素 alpha 为 255。

候选窗原先在按键回调中初始化渲染器，并在连续输入时同步等待 Metal 缓冲区。后台绘制只接收不可变的候选页快照，主线程只展示仍属于当前输入会话的最新画面。同一会话等待绘制期间保留上一张候选图像，点击仅在图像与当前候选页匹配时生效。翻页沿用当前预编辑，省去对客户端重复调用 `setMarkedText`。原生冒烟测试检查快速翻页时图像连续可见、等待期间的点击无法提交，以及失焦和切换客户端之后的上屏。

普通回车 `\r` 和数字键盘 Enter `\x03` 都映射到 `KeyEvent::Enter`。原生冒烟测试用 `nihao` 和 `python` 确认回车提交原输入，避免与空格共用映射时上屏高亮候选。无预编辑时，两种回车继续传给应用。

主键区句点和小键盘小数点可以生成相同的 `NSEvent.characters`。原生桥用键码区分小键盘小数点，保留应用处理小数的路径。冒烟测试同时回放标点与高亮候选一次上屏、Shift 加标点和应用快捷键。

原生冒烟测试回放 `nihao → Shift 按下 → o 松开 → Shift 松开`。字母按在 Shift 之前时，松开字母曾清掉待处理的 Shift 切换。现在 Shift 仍按下时保留这次切换，松开 Shift 后原样上屏 `nihao` 并进入英文直通。测试同时检查 Shift+A、双 Shift 和失焦会取消切换。

Apple M4、macOS 15.7.7、Rust 1.99.0 release，使用内置小词典与模拟客户端，以每页两项回放 `nihao → = → - → Space`。按 65 ms 间隔从新进程交替运行三组，每组八轮，首次候选按键回调耗时中位数从 32.8 ms 降至 0.30 ms，后续有候选的按键 P95 三次中位数从 1.26 ms 降至 0.18 ms。后台绘制和 AppKit 发布单独计时，首次画面在 10–53 ms 内交给窗口。无间隔回放 20 轮时，同样口径的回调 P95 从 9.94 ms 降至 0.08 ms。计时截止于回调返回或 AppKit 发布，不含显示器扫描输出。
