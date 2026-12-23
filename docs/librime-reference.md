# librime 上游对照

参考提交为 `6ad1df9ba881d73a145a8ceeec89858d927febc5`。在本机通过 `/Volumes/albert_xin/2026/soft/github/librime` 读取。其他机器可将 `LIBRIME_SOURCE` 指向自己的 librime checkout。构建和测试 AxRime 只使用仓库内的自建 fixture。

## 源码入口

下表路径以 librime 仓库为根目录。

| librime 入口 | AxRime 中的职责 |
| --- | --- |
| `src/rime/engine.cc`、`src/rime/context.h`、`src/rime/service.h` | 整理按键分发、输入状态、会话与提交之间的边界。Rust 用一次 `process_key` 调用显式更新状态。 |
| `src/rime/segmentation.h`、`src/rime/gear/abc_segmentor.cc` | 识别输入区间并给区间打标签。首版只有一个正在编辑的码表区间，之后扩展混合输入。 |
| `src/rime/dict/dict_settings.cc`、`src/rime/dict/entry_collector.cc`、`src/rime/dict/dict_compiler.cc` | 读取词典头和词条，构建可查询的索引。源码解析和运行时查询使用独立模块。 |
| `src/rime/gear/table_translator.cc`、`src/rime/dict/dictionary.cc` 中的 `LookupWords` | 码表的精确查询、前缀补全。五笔和仓颉共用查询入口，具体编码和参数由方案提供。 |
| `src/rime/gear/script_translator.cc`、`src/rime/algo/syllabifier.cc`、`src/rime/gear/poet.cc` | 对一个拼音区间构建音节图，用音节路径产生词条边，再在词图上找整句。 |
| `src/rime/translation.h`、`src/rime/menu.cc` | 候选供给与候选菜单各自管理。上游菜单通过 `Prepare` 按需消费候选。 |
| `src/rime/config/config_compiler.cc`、`src/rime/gear/memory.cc`、`src/rime_api.h` | 分别作为方案补丁、提交后词频学习和客户端 ABI 的实现参考。 |

## 对照数据

鼠须管随附的 librime 1.16.0 使用本机已部署的白霜全拼方案回放。该方案同时运行 `script_translator`、`table_translator@melt_eng` 和 `table_translator@cn_en`。`melt_eng.dict.yaml` 引用 `en_dicts/en_ext` 和 `en_dicts/en`。英文词表版本为 `2024-05-31`，`Mac mini` 的编码为 `Macmini`。回放中 `macmini` 和 `macmin` 的首选均为 `Mac mini`，`postgresql` 的首选为 `PostgreSQL`，`nihao` 的首选为「你好」。`woyongmacmini` 的首选为「我用马刺迷你」。AxRime 支持独立英文词表和同菜单精确查询、前缀补全，整句可用 `woyong'macmini'` 指定英文段。

- **自建小码表**用来明确验收行为。举例设 `a → 甲、乙`，`ab → 丙`，每页两项。输入 `a` 时第一页显示甲和乙，下一页显示丙。选中后提交丙并清空预编辑。用不同权重验证组内排序，用两个会话验证输入隔离。
- **`data/minimal/cangjie5.*`** 可对照上游真实码表。词典声明了 `text/code/stem`、`use_preset_vocabulary` 和组词编码规则。该词典文件头标注 GPL，留在本地参考仓库，首版验收使用自建数据。
- **`data/minimal/luna_pinyin.*`** 可用来选取真实拼音词条与规则，并核对 `speller.algebra`、带命名空间的组件和方案依赖。上游精确行为的差分测试可固定参考提交与输入文件，回放同一组按键并比较预编辑、候选页和上屏文本。

## 中文标点对照

源码对照读取参考提交的 `src/rime/gear/punctuator.cc` 和本机 Squirrel 自带的 `punctuation.yaml`。运行对照用 Squirrel 所带 librime 1.16.0 的 C API，直接装载其内置 `luna_pinyin_simp`，以临时用户目录和新会话回放每条输入。设置 `ascii_mode=false`、`ascii_punct=false` 和 `full_shape=false`。AxRime 通过 CLI 用仓库的 `mini_pinyin.dict.yaml` 回放，两个词典各自提供词条。

两边的 `nihao,`、`nihao?`、`"nihao"`、`?`、`!`、`:`、`;`、`^`、`_` 上屏文本一致。对照方案回放 `nihao.` 时保留拼音预编辑，AxRime 上屏「你好。」。AxRime 的翻页键为 `-`、`=` 或 PageUp、PageDown。

## 小鹤双拼键位

键位对照 `rime/rime-double-pinyin` 提交 `6fe1fc507ff3301972c28c4f23ec89679815a743` 的 `double_pinyin_flypy.schema.yaml`，方案版本 0.18。用 Squirrel 随附的 librime 1.16.0 部署该方案，将词典换成自编的 `pinyin-smoke-v1` 并加入「国、绿、略、居、昂、恩、哦、爱」，关闭用户词典和简化，候选每页 5 项。

`vs`、`lv`、`lt`、`ju/jv`、`ah`、`aj/an`、`ef/en`、`oo`、`ai/ad` 和 `xi'an/xiaj` 的首选文本一致。`uiji` 前五项同为「实际、世纪、时机、试剂、事迹」。`nihc` 和 `nihc → 退格 → c` 接空格均上屏「你好」。另从白霜拼音基础档提取 412 个规范音节，按参考方案推导出 422 个允许的键位与音节组合，逐条检查 AxRime 均能返回覆盖全部原始按键的精确候选。

librime 的 `preedit_format` 将 `nihc` 显示为 `ni hao`，AxRime 的 CLI 保留 `nihc`。在还差一个韵母键的 `nih` 上，librime 首选「你好」，AxRime 保留「你」首选并补全「你好」。上游方案默认关闭连续简拼，两边目前均只把末尾单键当作待补全音节。

用同一份小鹤 YAML 的 `speller.algebra` 复跑。源码对照 `src/rime/algo/algebra.cc` 的 `Projection::Apply(Script*)` 和 `src/rime/algo/calculus.cc` 的四种运算。`derive` 保留原拼写和派生拼写，后续规则作用于两者。`erase` 要求整个拼写匹配。`xlit` 按字符同时替换，`xform` 替换所有匹配。AxRime 跑通 422 个键位和规范音节的组合。`nihc`、`vs`、`jv`、`xiaj` 和 `xi'an` 的首选与上述 librime 回放一致，`uiji` 首屏五项顺序一致。预编辑和末尾补全仍有上一段的差异。

## 方案简拼与模糊音

用 Squirrel 随附的 librime 1.16.0 部署自编的 [spelling_quality 方案](../crates/axrime-core/tests/fixtures/spelling_quality.schema.yaml)和[词典](../crates/axrime-core/tests/fixtures/spelling_quality.dict.yaml)。每页两项，关闭用户词典，两边都从空会话回放。源码参考 `src/rime/algo/spelling.cc` 的 `Compose`、`Update`，`src/rime/algo/syllabifier.cc` 的 `BuildSyllableGraph`，以及 `src/rime/dict/dictionary.cc` 的 `compare_head_entries`。

- `nihao` 第一页为「丽好、你好」，第二页为「李好、丽」。模糊音「丽好」的原权重 240 打五折后仍高于精确词「你好」的 70，「李好」的 15 打折后排在下一页。翻页按 `1` 均上屏「李好」。
- `n` 两边均只给「恩」。输入 `n'h` 时首选「恩横」，简拼路径让位给覆盖整段的完整拼写。`z'h` 首屏为「忠好、忠」，`1` 上屏「忠好」。`z'nihao` 首选组句「忠丽好」。

AxRime 继续保留可供分段选词的原始编码覆盖范围。上游会清除未通向最远位置的部分音节路径。当前用例核对了指定页和上屏，完整方案的 `strict_spelling` 留待兼容。

## 方案纠错

参考提交的 `src/rime/algo/calculus.cc` 中，`Correction::Apply` 在派生时标记纠错并乘以 0.01 的权重系数。用上节的方案与词典，在 `algebra` 末尾追加 `derive/([aeiou])ng$/$1gn/correction`、`derive/ong$/on/correction` 和 `derive/^zhong$/n/correction`。词典追加「中 / zhong / 24000」「中好 / zhong hao / 24000」和「恩好 / n hao / 5」。设置与上节一致，追加的规则与词条见 [`schema_corrections_rank_and_commit_words_and_sentences`](../crates/axrime-core/tests/flypy_session.rs)。

两边回放 `zhong`、`zhogn`、`zhon` 的前两项同为「中、忠」，`zhogn'hao` 同为「中好、忠好」，`ni'zhogn` 同为「丽中、丽」。`zhogn`、`zhogn'hao` 和 `ni'zhogn` 加空格分别上屏「中」「中好」和「丽中」。在共用输入 `n` 和 `nhao` 上，打折后的「中」「中好」仍排在精确词「恩」「恩好」前。AxRime 还验证了纠错候选覆盖原始输入、回车上屏原码及上屏后跳过选词学习。

将参考提交的 `data/minimal/luna_pinyin.schema.yaml` 与白霜拼音基础档 `2024-05-21` 的显式编码词条一起传给 AxRime CLI。`zhong` 和 `zhogn` 前五项同为「中、种、重、众、钟」，`zhogn'hao` 加空格上屏「中号」。上游随附词典要求加载预设词频，该词典部署仍待兼容。

## 用户词典文本导出

参考提交的 `src/rime/lever/user_dict_manager.cc` 中，`UserDictManager::Export` 使用 `src/rime/dict/table_db.cc` 的格式化器写出词文、编码、提交次数三列，用 Tab 分隔。格式化器省略已删除词条。AxRime 在输入文件首行校验导出标记，识别注释及元数据行，按词文和规范化后的编码去重。

用 Squirrel 随附的 librime 1.16.0 和最小 `names_smoke` 方案学出「章易诺」，运行 `rime_dict_manager --export names_smoke names.tsv` 得到 `章易诺 / zhang yi nuo / 1`。用该文件验证 AxRime 设置导入词条。

词频对照使用同一 librime 版本和最小 `migration_smoke` 方案，词典为「你 / ni / 80」和「妮 / ni / 10」，每页两项。依次回放一次 `ni → 2` 和三次 `ni → 1`，四次均上屏「妮」。运行 `rime_dict_manager --export migration_smoke learned.tsv` 得到 `妮 / ni / 4`。在 AxRime 设置页导入时原有「你 / ni / 2」保留，保存后两条计数分别为 2 和 4，再导入同一个文件时草稿保持一致。macOS 原生桥使用包含同样两个词条的内置小词典回放 `ni → 1`，迁移前上屏「你」，迁移后上屏「妮」，安全输入中仍上屏「你」。
