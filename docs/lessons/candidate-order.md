# 候选排序与分页

**触发。** 同一文本可同时出现在精确匹配和更高权重的前缀补全中。重复候选若在分页之后处理，会占用候选槽位并改变数字键映射。

**处理。** 当前码表先区分精确和补全，再按方案的组内排序规则选择优先候选，最后按显示文本去重。菜单对去重后的序列分页，数字键索引当前页。新增编码、退格或清空时重新计算菜单，翻页沿用同一次查询。

金额、计算器和 Unicode 输入会在编写数字期间显示候选。候选窗用当前页的候选索引点选，物理数字键继续编辑原码。用 `u+1F600` 回放可同时验证数字编辑和点选上屏。见[全拼会话测试](../../crates/axrime-core/tests/pinyin_session.rs)和 [macOS 原生回放](../../crates/axrime-macos/native/smoke.m)。

**验证。** [`mini_table.dict.yaml`](../../crates/axrime-core/tests/fixtures/mini_table.dict.yaml) 中 `甲` 同时对应 `a` 和 `ac`，`ac` 的权重更高。每页两项时，`a <PageDown> 1` 依然提交 `丙`，并清空预编辑。细节由 [`ranks_and_deduplicates_before_paging_then_commits_a_page_candidate`](../../crates/axrime-core/tests/table_session.rs) 固定。本条描述 AxRime 的码表契约。

## 按候选文本扩展符号

在 Squirrel 随附的 librime 1.16.0 中，用白霜全拼的已部署方案回放 `alph` 和 `alpha`，每页八项。关闭 `emoji` 时，两条输入都先显示 `alpha`、`AlphaGo`、`alphabet`。开启后，两条输入都紧跟在 `alpha` 后插入 `α` 和 `Α`。`beta` 的英文候选位于第三项，开启后 `β` 和 `Β` 排在第四、五项。白霜用 `table_translator@melt_eng` 生成英文及其补全，`simplifier@emoji` 通过 OpenCC 按候选文本扩展符号。参考提交和源码入口为 `6ad1df9ba881d73a145a8ceeec89858d927febc5` 的 `Simplifier::Convert`。

AxRime `dbf9cc7` 工作区用内置小词典与中英混输回放，`alpha` 给出 `α` 和 `Α`，`alph` 不出这两个符号。[符号快捷码](../../crates/axrime-core/src/translator/shortcut.rs)按完整输入查表。用少打一个字母和关闭白霜的 `emoji` 做对照，可以区分按键快捷码、英文补全和候选过滤。

拼音候选已出现关键词但缺少 emoji 时，先查 [关键词映射](../../crates/axrime-core/src/translator/emoji.rs)。用自建词典和白霜基础词库回放 `shijian`，补上映射后都是「时间、🕒、事件」。macOS 原生回放验证空格上屏「时间」，数字 2 和点击候选均上屏「🕒」。[共享候选窗](../../crates/axrime-egui/src/emoji.rs)会在没有系统字形时尝试使用内置图片。

## 默认词库的 Emoji 与简拼

用 macOS build 30 随包的 `pinyin.axdict` 和 release CLI 回放。每条输入从空会话开始，默认全拼、每页 5 项，未加载个人词库或学习记录。

| 按键 | 当前首屏 |
| --- | --- |
| `kaixin` | 「开心」第 1，😄、😊 紧随其后 |
| `kx` | 「开心」第 3，无 Emoji |
| `kaix`、`kai'x` | 「开心」第 1，无 Emoji |
| `shengrikuaile` | 「生日快乐」第 1，🎂、🎉 紧随其后 |
| `srkl` | 「生日快乐」第 1，无 Emoji |
| `huli` | 「护理」第 1、「狐狸」第 2，无 Emoji |

`kaixin 2` 上屏 😄。改为每页 2 项，`daxiao <PageDown> 2` 上屏 😂。`Session::refresh` 先运行 Emoji 扩展，再生成默认全拼的简拼回退。扩展仅查首屏中覆盖全部当前未确认输入的 `Exact` 或 `Sentence` 候选，直接命中的尾音节补全词条（`Fuzzy`）和方案简拼词条（`Abbreviation`）均不在这一范围内。`kx` 的首选是「科学」，说明直接按首字母查表会碰到中文重码。

对照 [雾凇拼音 `1b6b7d8` 的方案](https://github.com/iDvel/rime-ice/blob/1b6b7d8f02889df9a7fb17e6597bcb4b3835c8f9/rime_ice.schema.yaml)，`speller.algebra` 用 `abbrev` 派生简拼，`simplifier@emoji` 通过 [OpenCC 配置](https://github.com/iDvel/rime-ice/blob/1b6b7d8f02889df9a7fb17e6597bcb4b3835c8f9/opencc/emoji.json)对候选文本做扩展。配置的 `emoji.txt` 有「狐狸 → 🦊」「火锅 → 🥘、🍲」，并另读 `others.txt` 的扩展映射。此处为上游源码对照。
