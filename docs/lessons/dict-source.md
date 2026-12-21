# 词典源文件的解析边界

**触发。** 读取 `.dict.yaml` 时，YAML 头之后紧跟使用制表符分列的词条。自定义 `columns` 可以改变列顺序，首行可能有 BOM，换行符也可能是 CRLF。

**处理。** 以独占一行的 `...` 确定头部边界，把头交给 YAML 解析器，再逐行解析正文。保留原始文件行号。缺少显式编码、非有限权重或使用了超出当前范围的构建配置时报告错误，避免悄悄加载出不完整词典。

**验证。** [`table_session.rs`](../../crates/axrime-core/tests/table_session.rs) 中 `reads_reordered_columns_and_breaks_weight_ties_by_source_order` 覆盖 BOM、CRLF、列顺序和权重，`rejects_unsupported_headers_and_reports_bad_row_lines` 覆盖不支持的字段和错误行号。CLI 读取上游 `data/test/compact_dictionary_test.dict.yaml` 后，输入 `a 2` 提交 `two`。读取上游 `data/test/ambiguous_code_test.dict.yaml` 时，含数字和分号的编码在第 13 行被拒绝。参考提交见[上游对照](../librime-reference.md)。
