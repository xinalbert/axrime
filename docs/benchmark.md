# 输入法评测

## 建设顺序

1. 优先用 `axrime-bench` 通过公开 API 建立可重复的端到端回放。当前全拼基线覆盖逐键输入到首屏候选。扩展到完整交互时，记录方案、上下文、按键序列、选词动作及允许的上屏结果，覆盖翻页、部分选词、退格和提交。
2. 跨引擎评测先对照 librime。以同一份用例和指标口径回放，固定参考提交、输入方案、词典和学习状态。其余引擎的适配随实际对照需求增加。
3. 当回放暴露可重复的性能问题时，用性能分析定位 CPU、内存或 I/O 瓶颈。按需要为受影响的词典、切分、解码或排序路径补充模块基准，再用微基准隔离具体操作。用原回放复测优化对候选质量、输入行为和用户可见延迟的影响。

## 用例与回归判断

- 固定版本的用例和配套词典放在 `benchmarks/fixtures/`。登记数据来源、许可、输入方案和数据集版本。变更影响可比性时另建版本。合成用例用于验证行为与计量口径，候选质量结论使用独立的代表性语料。引入训练模型后，训练集、验证集和评测集分别维护。
- 用确定性的测试断言判定输入行为回归。报告质量变化时，给出整体和分组结果及退化用例，便于检查总分掩盖的局部变化。
- 共享 CI 上的延迟和内存数据用于提示。启用性能合并门禁前，在固定硬件上按同一口径重复测量，记录基线与波动，再确定阈值。

## 运行全拼基线

在仓库根目录运行。第三个参数是计时回放轮数，默认 1000。

```sh
cargo run --release --locked -p axrime-bench -- \
  benchmarks/fixtures/pinyin-smoke-v1.dict.yaml \
  benchmarks/fixtures/pinyin-smoke-v1.tsv 1000
```

`pinyin-smoke-v1` 使用自建词典和 9 条合成用例。两条 `shiji` 用例故意选用不同目标以检验首屏内外的排名。

首轮 AxRime 词频基线的 Top-1 为 4/9，Top-5 为 6/9，MRR@5 为 0.5370。两条组句用例均命中首选，两条纠错用例均未命中。Apple M4、macOS 15.7.7、Rust 1.99.0 的 release 构建回放 1000 轮，共采样 51,000 个按键，P50/P95/P99 分别为 0.458/1.542/2.334 µs。词典大小为 368 字节，这组延迟仅用于记录该合成用例的本机运行结果。

## 对照单音节拼写纠错

用上面的命令将轮数设为 10000，比较 `e1b48a6` 与 `378edd2`。当前未确认编码缺少完整词条或整句候选时，尝试修正单个音节的一次相邻字母换位，或删除一个多打的字母。

| 按键 | 目标 | 纠错前位次 | 纠错后位次 |
| --- | --- | --- | --- |
| `zhong` | 中 | 1 | 1 |
| `zhogn` | 中 | 未命中 | 1 |
| `zhongg` | 中 | 未命中 | 1 |

整体 Top-1 从 4/9 变为 6/9，Top-5 从 6/9 变为 8/9，MRR@5 从 0.5370 变为 0.7593。其余七条用例的位次相同。Apple M4、macOS 15.7.7、Rust 1.99.0 的 release 构建交替回放三次，每次采样 510,000 个按键，P95 从 0.709～1.042 µs 变为 0.750～1.083 µs。真实语料上的误纠率和按键延迟仍待测量。

## 对照多音节拼写纠错

`pinyin-correction-v1` 用项目自建的词典和 11 条合成用例对照 `53e5723` 与 `102a255`。两次使用默认全拼、每页 5 项，无前文或二元词频模型。

```sh
cargo run --release --locked -p axrime-bench -- \
  benchmarks/fixtures/pinyin-smoke-v1.dict.yaml \
  benchmarks/fixtures/pinyin-correction-v1.tsv 10000
```

| 组别 | 用例数 | 原 Top-1 / Top-5 | 新 Top-1 / Top-5 |
| --- | --- | --- | --- |
| 正常词、整句、撇号和歧义切分 | 4 | 4 / 4 | 4 / 4 |
| 词内或句内单处错拼 | 5 | 0 / 0 | 5 / 5 |
| 双错或撇号切开目标音节 | 2 | 0 / 0 | 0 / 0 |

`hsijie`、`shijei`、`shi'jiee` 的首选为「世界」。`nihaoshijei` 和 `ni'haoshijiee` 的首选为「你好世界」。整体 MRR@5 从 0.3636 变为 0.8182。全拼会话测试另行验证了原始按键覆盖、分段选词、翻页和上屏。

Apple M4、macOS 15.7.7、Rust 1.99.0 的 release 构建交替回放三次，每次采样 920,000 个按键。P95 从 1.083～1.792 µs 变为 1.792～2.584 µs。代表性语料上的误纠率和延迟待测。

## 对照二元词频排序

两次运行使用同一份词典和相同的按键。模型使用 UTF-8 TSV，首行为 `previous`、`next`、`count`。词对唯一，计数为正整数。

```sh
cargo run --release --locked -p axrime-bench -- \
  benchmarks/fixtures/pinyin-smoke-v1.dict.yaml \
  benchmarks/fixtures/pinyin-context-v1.tsv 10000

cargo run --release --locked -p axrime-bench -- \
  --bigram benchmarks/fixtures/pinyin-context-v1.bigram.tsv \
  benchmarks/fixtures/pinyin-smoke-v1.dict.yaml \
  benchmarks/fixtures/pinyin-context-v1.tsv 10000
```

| 前词 | `shiji` 的预期候选 | 词典位次 | 二元词频位次 |
| --- | --- | --- | --- |
| 空 | 实际 | 1 | 1 |
| 实验 | 试剂 | 4 | 1 |
| 历史 | 世纪 | 2 | 1 |
| 无关 | 实际 | 1 | 1 |

Top-1 从 2/4 变为 4/4，Top-5 均为 4/4，MRR@5 从 0.6875 变为 1.0000。Apple M4、macOS 15.7.7、Rust 1.99.0 的 release 构建交替进行三次开关对照，每次采样 200,000 个按键。关闭时 P95 为 0.542 µs，开启时为 0.666～0.667 µs。这四条合成用例检验排序逻辑，泛化效果需在独立语料上评估。

## 对照二元词频组句

在同一构建上切换 `--bigram`，两次均使用 `pinyin-sentence-v1` 的词典和用例。四条用例使用相同的 `shijibianhua`。前两个用例单独验证句内词间转移，后两个验证固定前词对首选的影响。

```sh
cargo run --release --locked -p axrime-bench -- \
  benchmarks/fixtures/pinyin-sentence-v1.dict.yaml \
  benchmarks/fixtures/pinyin-sentence-v1.tsv 10000

cargo run --release --locked -p axrime-bench -- \
  --bigram benchmarks/fixtures/pinyin-sentence-v1.bigram.tsv \
  benchmarks/fixtures/pinyin-sentence-v1.dict.yaml \
  benchmarks/fixtures/pinyin-sentence-v1.tsv 10000
```

| 前词 | 预期整句 | 关闭模型的首选 | 开启模型的首选 |
| --- | --- | --- | --- |
| 空 | 试剂变化 | 实际变化 | 试剂变化 |
| 无关 | 试剂变化 | 实际变化 | 试剂变化 |
| 实验 | 试剂变化 | 实际变化 | 试剂变化 |
| 历史 | 世纪变花 | 实际变化 | 世纪变花 |

Top-1 和 Top-5 均从 0/4 变为 4/4，MRR@5 从 0.0000 变为 1.0000。当时的解码器最多生成一条整句候选，这组用例的 Top-1 与 Top-5 相同。Apple M4、macOS 15.7.7、Rust 1.99.0 的 release 构建交替进行三次开关对照，每次采样 480,000 个按键。P95 从 0.792～0.833 µs 变为 1.042～1.083 µs。这次测量覆盖四条合成用例和一份五词条词典。

## 指标与计时

| 输出 | 口径 |
| --- | --- |
| `case` | 每条用例从新会话逐键输入。最后一个按键处理完毕后，在第一页的 5 个槽位中找与目标相同、且覆盖全部原始按键的候选。输出原候选位次或 `miss`。部分候选仍占用原槽位。 |
| `quality` | 按组及整体报告用例数、Top-1 和 Top-5 命中数、MRR@5。未命中的倒数排名为 0，命中率可用对应命中数除以用例数。重复计时轮次与准确率样本数无关。 |
| `key_latency_us` | 质量回放同时预热一次。计时测核心的 `process_key` 和 `view`，每个按键记一次。P50、P95、P99 使用最近秩法。会话创建、报告输出和 CLI 渲染位于计时区间外。 |
| `dictionary_bytes` 和 `dictionary_load_ms` | 源文件字节数以及读取、解析和构建索引的合计时间。完整进程冷启动和峰值内存后续单独测量。 |

自定义用例使用 UTF-8 TSV，首行为 `id`、`group`、`keys`、`expected`，或在 `expected` 前插入 `previous_word` 列。`previous_word` 留空表示无前词。`id` 唯一，`keys` 当前只接受小写字母和拼音撇号。报告记录用例 ID、组和排名，运行时从本地读取用例与词典。

## 如何做可比的对照

- 记录引擎提交或构建快照、Rust 或 C++ 工具链、硬件和系统、构建模式、方案参数、样本与词典版本、模型和学习状态、预热与回放轮数。词典相同的算法对照和采用各自词典的体验评测要各自给出适用范围。
- 本地 librime 参考提交 `6ad1df9b` 的 `tools/rime_bench.cc` 可回放按键语料。质量对照需要取候选页及其覆盖范围。上游默认计时包含 C API 的 `RimeGetContext`，AxRime 当前读的是 Rust 借用视图。跨引擎公布延迟前对齐测量边界与分位数算法。
- 用相同键序列配不同前文测试排序。加入纠错后，分别报告含错样本命中与干净样本误纠。CER 与 KSPC 需要明确翻页、部分选词、退格和提交策略，再用完整交互回放计算。
- 真实词典下的按键 P95 ≤ 5 ms、进程冷启动 ≤ 200 ms、基础引擎峰值内存 ≤ 50 MB、本地重排 ≤ 50 ms 用作暂定研发目标。这些目标仍需在真实词库和可复现的输入分布下验证，报告须给出字词数量、输入长度分布和候选范围。
