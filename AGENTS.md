# AxRime 项目约束

- `crates/axrime-core` 负责词典、候选和输入会话。`crates/axrime-cli` 通过公开 API 调用核心，负责输入输出适配。
- 按当前任务推进一个可验收的输入流程。以已有测试约定为准，兼容行为改动要在公开入口验证。
- 修复回归时先复现，明确输入与预期输出，优先用最小自建词典固定行为。声称与 librime 一致前，记录参考提交、方案、输入和比较结果。
- 代码改动完成后运行 `sh scripts/check.sh`。涉及 Rust 版本或依赖时，用 Rust 1.88 再跑一遍工作区测试。
- 只把已验证且能复用的经验写入 [经验索引](docs/lessons/README.md) 对应条目。应用范围广的约束留在本文件，具体行为由测试固定，排查记录留在对应条目。

## 按任务查阅

| 任务 | 入口 |
| --- | --- |
| 实现功能、定位回归、记录可复用经验 | [axrime-implementation](.agents/skills/axrime-implementation/SKILL.md) |
| 对照 librime、移植方案或词典、比较行为 | [axrime-librime-compat](.agents/skills/axrime-librime-compat/SKILL.md) |
| 判断模块边界、检查下一阶段 | [架构](docs/architecture.md) · [路线图](docs/roadmap.md) |

按任务打开相关段落。经验条目通过索引或 `rg -n '<关键词>' docs/lessons` 查找。
