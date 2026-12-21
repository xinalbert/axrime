# 设置中心的构建与配置刷新

## Tauri 的 Rust 和 npm 版本

保留 Rust 1.88 时，Cargo 锁定了 Tauri 2.11，而 npm 按 `^2.0.0` 安装了 `@tauri-apps/api` 2.13。`tauri build` 在启动 Rust 编译前报告主次版本不匹配。将 npm 的 Tauri CLI 和 JS API 都固定在 `~2.11.0`，同时保留 npm 和 Rust 的锁文件。升级时用 `npm run tauri build -- --debug --no-bundle -- --locked` 检查两个依赖解析结果。

## 配置刷新与候选菜单

适配器只在空预编辑收到第一个字母时读取新页大小。回放用例先以每页 2 个候选打开菜单，翻至第二页后仍可用数字 1 上屏「丙」，再启动下一段输入时才使用新页大小。回归库覆盖了配置读取失败时沿用当前页大小的路径。见[输入会话测试](../../crates/axrime-core/tests/table_session.rs)。
