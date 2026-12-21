---
name: axrime-librime-compat
description: Investigate or implement AxRime compatibility with librime dictionaries, schemas, spelling algebra, input behavior, upstream fixtures, and the C API.
---

# 对照 librime

1. 从[上游对照](../../../docs/librime-reference.md) 找到源码入口，确认 `LIBRIME_SOURCE` 指向可读的上游 checkout，用 `git -C "$LIBRIME_SOURCE" rev-parse HEAD` 确认参考提交。找测试数据时用 `git -C "$LIBRIME_SOURCE" ls-files data/`。
2. 先读当前任务相关的入口和测试。词典、方案配置、候选顺序是可以独立验收的行为。记录输入文件、组件设置和直达函数或测试名的定位。
3. 用自建小 fixture 验证 AxRime 行为。外部词典按使用者提供的路径读取。需要引入外部素材时先检查该文件自己的许可证和归属。
4. 上游可运行时，用相同方案和按键序列回放，按需比较预编辑、光标、候选覆盖范围、顺序、分页和提交。只完成源码对照时，把结论标为源码对照。
5. 将已验证的差异更新到相关 [经验条目](../../../docs/lessons/README.md)。维护参考提交时，在[上游对照](../../../docs/librime-reference.md) 记录可重复的条件。
