# 查找上游测试数据

**触发。** 在参考 checkout 中执行 `rg --files data` 可能漏掉上游测试数据。

**原因。** 参考提交的 `.gitignore` 包含 `data/*`。`data/test/compact_dictionary_test.dict.yaml` 等文件同时被 Git 追踪，普通文件搜索仍会过滤它们。

**处理。** 需要确认版本库随附的样例时，运行 `git -C "$LIBRIME_SOURCE" ls-files data/test data/minimal`。要搜索这些文件内容，可以用 `rg --no-ignore PATTERN "$LIBRIME_SOURCE/data/test"` 限定范围。

**验证。** 在[上游对照](../librime-reference.md) 的本地参考 checkout 上，`ls-files` 能列出 `data/test/compact_dictionary_test.dict.yaml`，`check-ignore -v --no-index` 显示命中 `.gitignore:6:data/*`。
