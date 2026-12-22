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

- **自建小码表**用来明确验收行为。举例设 `a → 甲、乙`，`ab → 丙`，每页两项。输入 `a` 时第一页显示甲和乙，下一页显示丙。选中后提交丙并清空预编辑。用不同权重验证组内排序，用两个会话验证输入隔离。
- **`data/minimal/cangjie5.*`** 可对照上游真实码表。词典声明了 `text/code/stem`、`use_preset_vocabulary` 和组词编码规则。该词典文件头标注 GPL，留在本地参考仓库，首版验收使用自建数据。
- **`data/minimal/luna_pinyin.*`** 可用来选取真实拼音词条与规则，并核对 `speller.algebra`、带命名空间的组件和方案依赖。上游精确行为的差分测试可固定参考提交与输入文件，回放同一组按键并比较预编辑、候选页和上屏文本。

## 中文标点对照

源码对照读取参考提交的 `src/rime/gear/punctuator.cc` 和本机 Squirrel 自带的 `punctuation.yaml`。运行对照用 Squirrel 所带 librime 1.16.0 的 C API，直接装载其内置 `luna_pinyin_simp`，以临时用户目录和新会话回放每条输入。设置 `ascii_mode=false`、`ascii_punct=false` 和 `full_shape=false`。AxRime 通过 CLI 用仓库的 `mini_pinyin.dict.yaml` 回放，两个词典各自提供词条。

两边的 `nihao,`、`nihao?`、`"nihao"`、`?`、`!`、`:`、`;`、`^`、`_` 上屏文本一致。对照方案回放 `nihao.` 时保留拼音预编辑，AxRime 上屏「你好。」。AxRime 的翻页键为 `-`、`=` 或 PageUp、PageDown。

## 用户词典文本导出

参考提交的 `src/rime/lever/user_dict_manager.cc` 中，`UserDictManager::Export` 使用 `src/rime/dict/table_db.cc` 的格式化器写出词文、编码、提交次数三列，用 Tab 分隔。格式化器省略已删除词条。AxRime 在输入文件首行校验导出标记，识别注释及元数据行，按词文和规范化后的编码去重。

用 Squirrel 随附的 librime 1.16.0 和最小 `names_smoke` 方案学出「章易诺」，运行 `rime_dict_manager --export names_smoke names.tsv` 得到 `章易诺 / zhang yi nuo / 1`。用该文件验证 AxRime 设置导入词条。

词频对照使用同一 librime 版本和最小 `migration_smoke` 方案，词典为「你 / ni / 80」和「妮 / ni / 10」，每页两项。依次回放一次 `ni → 2` 和三次 `ni → 1`，四次均上屏「妮」。运行 `rime_dict_manager --export migration_smoke learned.tsv` 得到 `妮 / ni / 4`。在 AxRime 设置页导入时原有「你 / ni / 2」保留，保存后两条计数分别为 2 和 4，再导入同一个文件时草稿保持一致。macOS 原生桥使用包含同样两个词条的内置小词典回放 `ni → 1`，迁移前上屏「你」，迁移后上屏「妮」，安全输入中仍上屏「你」。
