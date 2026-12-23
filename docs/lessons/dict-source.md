# 词典源文件的解析边界

**触发。** 读取 `.dict.yaml` 时，YAML 头之后紧跟使用制表符分列的词条。自定义 `columns` 可以改变列顺序，首行可能有 BOM，换行符也可能是 CRLF。

**处理。** 以独占一行的 `...` 确定头部边界，把头交给 YAML 解析器，再逐行解析正文。保留原始文件行号。缺少显式编码、非有限权重或使用了超出当前范围的构建配置时报告错误，避免悄悄加载出不完整词典。

**验证。** [`table_session.rs`](../../crates/axrime-core/tests/table_session.rs) 中 `reads_reordered_columns_and_breaks_weight_ties_by_source_order` 覆盖 BOM、CRLF、列顺序和权重，`rejects_unsupported_headers_and_reports_bad_row_lines` 覆盖不支持的字段和错误行号。CLI 读取上游 `data/test/compact_dictionary_test.dict.yaml` 后，输入 `a 2` 提交 `two`。读取上游 `data/test/ambiguous_code_test.dict.yaml` 时，含数字和分号的编码在第 13 行被拒绝。参考提交见[上游对照](../librime-reference.md)。

词条的源序号使用原文件行号。空行和注释会留下间隔，二进制索引应保留源序号和同码排序。[索引回放](../../crates/axrime-core/src/dict/pinyin/index.rs)覆盖截断、旧版索引、越界字符串，以及同字节长度的 YAML 更新。

**批量导入。** Rime 的子表引用采用相对文件名，子表自身的 `name` 可能不同。librime `6ad1df9ba881d73a145a8ceeec89858d927febc5` 的 `DictSettings::GetTables` 和 `get_dict_files_from_settings` 按主表和引用文件依次读取。AxRime 设置用同批次的唯一文件名解析引用，按每份表的 `columns` 读取行，再按词文和编码去重。导出的独立表用合并后的行序生成索引，重导入时保留候选顺序。[多表回放](../../crates/axrime-settings/src/tests.rs)

`.axdict` 把版本化索引和原始 YAML 存在同一个文件中，每段独立校验。启动仅读取索引段，导出才读取 YAML。索引损坏而 YAML 完整时，可以用原始 YAML 恢复词条。索引回放分别破坏两个段，并验证截断文件后已加载的会话仍可查询。

设置导入通过原子替换发布词库。外部程序仍可原地修改或截断文件，影响已校验的映射。因此受管加载只直接映射操作系统可验证为不可变的文件，否则把索引读入匿名映射并设为只读。通用加载使用独占临时文件。测试覆盖原地截断以及替换、删除文件后两代会话的上屏行为。[加载与回放](../../crates/axrime-core/src/dict/pinyin/index.rs)
