# 保留完整音节路径

**触发。** 自建词典同时包含 `xian` 和 `xi an` 时，`xian` 有两条有效路径。只取最长音节会漏掉 `西安`。输入 `xi'an` 时，撇号要求 `xi` 和 `an` 在指定字节位置分开。

**处理。** 图上的边连接原始输入的字节位置，扫描时保留所有可从开头到达的音节边。匹配音节后的撇号计入该边的消耗范围。部分选词需要保留无法到达末尾的路径。例如 `xi'z` 仍可选择 `西`，随后编辑 `z`。整句候选要求有一条到输入末尾的词条路径。

**验证。** [`keeps_ambiguous_paths_and_honors_an_explicit_separator`](../../crates/axrime-core/tests/pinyin_session.rs) 验证 `xi'an` 的完整候选覆盖 `0..5`，部分候选覆盖 `0..3`。同文件也验证 `xi'z` 的未识别后缀。源码对照核实上游 `test/syllabifier_test.cc` 的 `CaseChangan` 要求 `chan + gan` 和 `chang + an` 两条路径。AxRime 测试保留这两个分支以及可供部分选词的 `cha`。参考提交见[上游对照](../librime-reference.md)。

## 纠错候选覆盖原始编码

输入 `zhongg` 时，纠错候选「中」的词典编码为 `zhong`，覆盖范围为 `0..6`。同页的部分候选「中」覆盖 `0..5`。两者消耗的按键长度不同，因此都可选择。会话测试也用 `ni'zhongg` 验证先确认「你」后，纠错候选的覆盖范围平移到 `3..9`，翻页后选词一次上屏。见[全拼会话测试](../../crates/axrime-core/tests/pinyin_session.rs)。

多音节输入在每个原始字节位置分别保留尚未纠错和已纠错的路径。词条查找和组句沿同一张图处理整段未确认编码，一条路径最多消耗一次纠错机会。`shi'jiee` 的纠错候选覆盖 `0..8`，其中撇号仍由前一音节消耗。输入末尾的单独撇号表示下一音节还未输入，此时 `chan'` 仍保留部分候选「差」。相关行为由[全拼会话测试](../../crates/axrime-core/tests/pinyin_session.rs)固定。
