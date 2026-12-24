# AxRime 日语词库

| 文件 | 来源 | 许可 |
| --- | --- | --- |
| `japanese.dict.yaml` | [SKK-JISYO.M](https://github.com/skk-dev/dict/blob/0a164e6b990c5eb5b59eb7d8789f08865dc2f644/SKK-JISYO.M)，仓库提交 `0a164e6b990c5eb5b59eb7d8789f08865dc2f644`，源文件 Git blob `cb99d3ddb9eaac006685dea6ffc18d6a99d64380` | [GPL-2.0-or-later](LICENSE-SKK-GPL-2.0.txt)，词表头部保留上游版权声明 |
| 核心的 `data/japanese/romaji-hiragana.tsv` | [Mozc romanji-hiragana.tsv](https://github.com/google/mozc/blob/3ad5dc3e78f4104d9ce24ab573eb0767ce87052d/src/data/preedit/romanji-hiragana.tsv)，仓库提交 `3ad5dc3e78f4104d9ce24ab573eb0767ce87052d`，源文件 Git blob `afa34e8c01d3702d8f7ba8efda4d734be61daaa1` | BSD-3-Clause，随罗马字表和安装包提供 `LICENSE-MOZC.txt` |

将 SKK 词表从 EUC-JP 转为 UTF-8。只取 `okuri-nasi` 区段的平假名读音，允许长音符和叠字符。按斜杠拆开候选，移除分号后的注释，跳过空候选、表达式、数字占位词头和包含中括号的特殊候选。同文同读音保留首次出现的条目。输出 10,332 个词形和读音组合，共 6,474 种读音。同一读音下沿用源文件顺序。

罗马字表逐字节保留上游内容，构建时编入核心。日语词表和许可随 macOS 安装包分发。两套数据均来自公开仓库。
