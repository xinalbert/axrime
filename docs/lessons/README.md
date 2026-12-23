# 实现经验索引

按遇到的问题打开对应条目。每篇聚焦一个问题，记录触发条件、原因、处理方式和验证证据。回归测试或最小复现留在对应模块，重复发现更新原条目。

| 线索 | 条目 |
| --- | --- |
| `.dict.yaml`、`...`、Tab、`columns`、行号、预置词汇 | [词典源文件的解析边界](dict-source.md) |
| 精确匹配、补全、同权、去重、翻页、数字选词 | [候选排序与分页](candidate-order.md) |
| 二元词频、前词、数字键稳定性、`shiji` | [上下文排序与菜单更新](contextual-ranking.md) |
| 全拼、歧义、撇号、音节图、`xian`、`changan` | [保留完整音节路径](pinyin-segmentation.md) |
| 部分选词、覆盖范围、预编辑光标、同字异码 | [部分选词的字节位置](partial-selection.md) |
| macOS、InputMethodKit、候选窗绘制、输入源注册 | [macOS 输入源与原生回放](macos-ime.md) |
| Linux、Fcitx 5、KWin、Qt、动态插件、失焦上屏 | [Linux 输入法加载与预编辑提交](linux-ime.md) |
| Windows、TSF、`S_FALSE`、`phrSession`、输入范围、上屏反馈 | [Windows TSF 的输入范围与学习](windows-ime.md) |
| 网页设置、YAML、候选页刷新、原生配置菜单、闲置超时 | [设置保存与候选页刷新](settings.md) |
| egui、字体、TTC、缺字、生僻字、符号 | [候选窗的字体集合和缺字回退](font-fallback.md) |
| `rg --files`、`git ls-files`、`data/minimal`、`data/test` | [查找上游测试数据](librime-fixtures.md) |

新增条目前先搜索 `rg -n '<关键词>' docs/lessons`。保留有测试、源码或命令结果可复查的结论，临时进度和逐步尝试留在当次任务记录。
