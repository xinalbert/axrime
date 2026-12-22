# 候选排序与分页

**触发。** 同一文本可同时出现在精确匹配和更高权重的前缀补全中。重复候选若在分页之后处理，会占用候选槽位并改变数字键映射。

**处理。** 当前码表先区分精确和补全，再按方案的组内排序规则选择优先候选，最后按显示文本去重。菜单对去重后的序列分页，数字键索引当前页。新增编码、退格或清空时重新计算菜单，翻页沿用同一次查询。

金额、计算器和 Unicode 输入会在编写数字期间显示候选。候选窗用当前页的候选索引点选，物理数字键继续编辑原码。用 `u+1F600` 回放可同时验证数字编辑和点选上屏。见[全拼会话测试](../../crates/axrime-core/tests/pinyin_session.rs)和 [macOS 原生回放](../../crates/axrime-macos/native/smoke.m)。

**验证。** [`mini_table.dict.yaml`](../../crates/axrime-core/tests/fixtures/mini_table.dict.yaml) 中 `甲` 同时对应 `a` 和 `ac`，`ac` 的权重更高。每页两项时，`a <PageDown> 1` 依然提交 `丙`，并清空预编辑。细节由 [`ranks_and_deduplicates_before_paging_then_commits_a_page_candidate`](../../crates/axrime-core/tests/table_session.rs) 固定。本条描述 AxRime 的码表契约。
