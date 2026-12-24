# AxRime 默认中英文词库

这些词表由桌面输入法在没有相应的用户词库时加载。英文词表与全拼候选共用候选窗，支持完整匹配和前缀补全。

| 文件 | 来源与整理方式 |
| --- | --- |
| `pinyin.dict.yaml` | [白霜拼音（gaboolic/rime-frost）](https://github.com/gaboolic/rime-frost)的字表、基础表、扩展表、杂项表及 22 份专业词表，加上[雾凇拼音（iDvel/rime-ice）`1b6b7d8`](https://github.com/iDvel/rime-ice/tree/1b6b7d8f02889df9a7fb17e6597bcb4b3835c8f9)的补充词。 |
| `english.dict.yaml` | 雾凇拼音同一提交的 `melt_eng.dict.yaml`。先读 `en_dicts/en_ext`，再读 `en_dicts/en`。 |
| `en_dicts/en.dict.yaml`、`en_dicts/en_ext.dict.yaml` | 雾凇拼音的主表（2026-10-01）和补充表（2026-10-29），各表末尾保留白霜 2024-05-31 版中同表独有的英文条目。 |

## 中文词表

以白霜公开的 `rime_frost.dict.yaml` 和启用的子表为基础，保留 1,279,172 条的文本、拼音和权重。白霜基础表和扩展表的表头版本为 2024-05-21。按原始导入顺序展平显式编码条目，同文同码采用先读到的权重。

雾凇采用 2026-12-23 的提交。仅补入白霜尚未收录的四字及以上汉语词组，要求逐字有音节，且连写拼音在原词表中未被占用。新增词的权重最高为 100。共补入 174,338 条，合计 1,453,510 条。取材自两项目的 `8105`、`41448`、`base`、`ext` 和 `others` 表及白霜的公开专业表。个人词库、学习记录和个人自定义短码由用户配置保存。

[sources.tsv](sources.tsv) 记录每个源文件的仓库、已核实的提交和 Git blob 标识。提交一栏的 `-` 表示直接从白霜公开仓库核对了该文件的 blob 内容。更早的上游贡献见 [Rime-Ice-Credits.md](Rime-Ice-Credits.md)。

## 构建和许可

`pinyin.dict.yaml` 是可编辑的全拼词表。构建生成的 `pinyin.axdict` 包含完整 YAML，可从安装目录导出。英文入口依赖相对路径，请让 `en_dicts/` 保持在同一目录下。

```sh
axrime dictionary export pinyin.axdict > pinyin.dict.yaml
```

本目录的词表沿用白霜和雾凇上游的 [GPL-3.0](LICENSE-GPL-3.0.txt)。保留上游所列部分词汇来源的许可，包括 [Unicode](LICENSE-UNICODE.txt)、[简化字八股文](LICENSE-LGPL-3.0.txt)、[THUOCL](LICENSE-THUOCL-MIT.txt) 和 [rime-melt](LICENSE-RIME-MELT-APACHE-2.0.txt)。
