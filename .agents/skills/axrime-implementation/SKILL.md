---
name: axrime-implementation
description: Implement or debug AxRime Rust features, including session state, dictionary parsing, candidate ordering and paging, the CLI, and regression lessons.
---

# 实现和验证 AxRime

1. 从公开入口定位行为。输入会话查 `Session::process_key` 和 `Session::view`，词典查 `TableDictionary::parse`，CLI 查按键映射和输出。涉及模块边界时阅读[架构](../../../docs/architecture.md)。需要确定阶段范围时阅读[路线图](../../../docs/roadmap.md)。
2. 处理错误或改动候选行为前，通过[经验索引](../../../docs/lessons/README.md) 或 `rg -n` 定位相关条目。用最小输入重放，记下预编辑、候选次序和上屏文本中受影响的部分。
3. 通过现有公开入口修复。安排最小回归测试覆盖失败路径。小词典优先用项目自己的 fixture。碰到上游规则疑问时转查 `axrime-librime-compat`。
4. 运行 `sh scripts/check.sh`。涉及端到端输入时，按 [README](../../../README.md) 回放 CLI 例子或本次用例。验证依赖改动时额外运行 `cargo +1.88.0 test --workspace --locked`。
5. 遇到可复用且已复现的错误或行为差异，更新对应经验条目。记下触发条件、原因、处理方式和可复查的测试或源码。已有条目直接更新，只有新增主题才改索引。
