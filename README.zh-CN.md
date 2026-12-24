# AxRime

[English](README.md) · 简体中文

<img src="assets/icons/axrime.png" alt="AxRime 图标" width="112" height="112">

AxRime 是用 Rust 实现的 Rime 风格输入法引擎。它支持码表、全拼、双拼和注音。拼音支持分段选词与整句组合，设计以 `librime` 提交 `6ad1df9b` 为参考。

## 安装与帮助

- **macOS** 使用 `.pkg` 安装或升级，提供拼音、德语、韩语和日语输入源。参见[安装与验收](docs/macos.md#安装与验收)和[卸载与保留用户数据](docs/macos.md#卸载与保留用户数据)。
- [Linux](docs/linux.md) 支持 GNOME 的 IBus 和 KDE Plasma 的 Fcitx 5 Wayland / Qt 接入。
- [Windows](docs/windows.md) 使用 TSF，在桌面应用中接收按键、预编辑和上屏。
- 从输入法菜单打开[设置中心](docs/settings.md)，可切换拼写方案、导入词库、管理个人词条和已学习的词频。

## 命令行工具

macOS `.pkg` 提供输入法和设置页。终端里的 `axrime` 是单独的 CLI。以下示例均可从仓库根目录用 `cargo run` 运行。若要直接使用 `axrime` 命令，可将 CLI 安装到 Cargo 的 `bin` 目录（默认是 `~/.cargo/bin`），并将该目录加入 `PATH`。

```sh
cargo install --path crates/axrime-cli --locked
axrime --help
```

通过 Cargo 安装的 CLI 可用 `cargo uninstall axrime-cli` 移除。

## 运行码表示例

```sh
printf 'a <PageDown> 1\n' | cargo run -q -p axrime-cli -- --page-size 2 \
  crates/axrime-core/tests/fixtures/mini_table.dict.yaml
```

输入 `a` 后，第一页显示 `甲` 和 `乙`。`<PageDown>` 显示补全候选 `丙`，按 `1` 输出 `commit=丙` 并清空预编辑。直接运行 `cargo run -p axrime-cli -- DICTIONARY` 可交互输入，按回车发送一行。`<Up>` 和 `<Down>` 移动高亮，`<Space>` 提交高亮候选，无候选时提交原编码。`<Enter>` 提交当前预编辑中的已确认文字和剩余原编码。`<Backspace>` 删除末尾字母，`<Esc>` 清空编码。默认每页 5 项，可设为 1～9 项。

词典采用 UTF-8，YAML 头包含 `name` 和 `version`，由独占一行的 `...` 结尾。后续每行按 Tab 分隔，默认列为 `text`、`code`、`weight`，也可通过 `columns` 调整顺序。编码为 `a–z`，缺省权重为零。数字权重按降序排列，同权按词条顺序排列。设置 `sort: original` 可改为按词条顺序排列。两种模式都把精确匹配排在补全之前。导入表、预置词汇和自动编词属于后续兼容范围，遇到这些配置时加载会报错。

## 运行全拼示例

```sh
printf '%s\n' 'xian 2' "xi'an 1" 'nihao 2 1' | cargo run -q -p axrime-cli -- --pinyin \
  crates/axrime-core/tests/fixtures/mini_pinyin.dict.yaml
```

- `xian` 的完整候选包括 `先 [xian]` 和 `西安 [xi an]`。`xi'an` 的完整候选是 `西安 [xi an]`。两种输入都可以单独选中前半段的 `西`。
- `nihao` 的首选是由词典中的 `你` 和 `好` 组合出来的 `你好`。按 `2` 先确认 `你`，预编辑变成 `你hao`。再按 `1` 选择 `好`，输出 `commit=你好` 并清空预编辑。

拼音词典的 `code` 列以单个空格分隔小写音节。完整词条排在部分候选前。缺少完整词条时，引擎根据词条权重尝试生成一条覆盖全部编码的整句候选。部分候选按覆盖长度和词典的排序设置排列。选中部分候选后，`<Backspace>` 先编辑剩余编码，删完后再按一次可以重新选择最后确认的词。

常规全拼和纠错找不到完整候选时，会尝试简拼、全拼与简拼混用和末尾音节补全。已有的首选前缀仍可用空格选中。词库给不出完整或常规前缀候选时，候选窗会提供原始输入，后面也可选择能匹配的简拼前缀。回车可直接上屏原码。

### 编译全拼词库

macOS 设置页导入拼音 `.dict.yaml` 时会自动生成 `.axdict`。在仓库根目录可通过 CLI 编译样例词库、加载编译结果，再导回原始 YAML。

```sh
cargo run --locked -q -p axrime-cli -- dictionary compile \
  crates/axrime-core/tests/fixtures/mini_pinyin.dict.yaml pinyin.axdict
printf 'nihao 1\n' | cargo run --locked -q -p axrime-cli -- pinyin.axdict
cargo run --locked -q -p axrime-cli -- dictionary export pinyin.axdict > pinyin-export.dict.yaml
```

桌面输入法随安装文件提供默认中英文词库。可编辑词表、上游版本和许可见 [`assets/dictionaries/`](assets/dictionaries/README.md)。全拼模式可直接输入 `nihao`、`playwright` 或 `macmin`。

### 中文标点

全拼模式下直接输入 `nihao,` 可以上屏「你好，」。按键对应关系、引号行为和参考规范见[中文标点键位表](docs/punctuation.md)。

### 日期、时间和符号

| 编码 | 候选示例 |
| --- | --- |
| `rq` | 2026-12-22、2026/12/22、2026.12.22、20261222、2026年12月22日、2026年12月22日 星期二 |
| `sj` | 09:05:08、09:05、9时5分8秒 |
| `rqsj`、`dt` | 2026-12-22 09:05:08、2026年12月22日 9时5分8秒 |
| `xq` | 星期二、周二 |
| `nl` | 按本机日期显示农历，例如农历丙午年正月初一 |
| `ts` | Unix 时间戳，单位为秒 |
| `alpha`、`beta`、`gamma`、`pi`、`omega` | α/Α、β/Β、γ/Γ、π/Π、ω/Ω，支持 24 个希腊字母的大小写 |
| `sheshidu`、`celsius` | ℃、°C |
| `huashidu`、`fahrenheit` | ℉、°F |
| `degree` | ° |
| `chenghao`、`chuhao`、`zhengfu`、`budengyu`、`xiaoyudengyu`、`dayudengyu` | ×、÷、±、≠、≤、≥ |
| `pingfanggen`、`wuxian`、`baifenbi`、`qianfenbi` | √、∞、%、‰ |

快捷码匹配一段全新的完整预编辑。日期时间使用本机时区，生成后可用数字键选取，空格提交高亮项，回车提交原码。符号与完整词条同码时，保留原首选，符号紧随其后。

输入 `vhelp` 并选中一个分类即可打开它的候选页，也可以直接输入分类编码。多页候选用 `-`、`=` 或翻页键切换。

| 编码 | 分类和示例 |
| --- | --- |
| `vsx` | 数学符号 ±、≈、∑、∫ |
| `vdw` | 单位 ℃、°C、㎡、μm |
| `vjt` | 箭头 ←、→、↔、⇒ |
| `vhb` | 货币 ￥、$、€、£ |
| `vxl`、`vxld` | 希腊小写 α、β、γ 和大写 Α、Β、Γ |
| `vszq` | 带圈数字 ①、②、③ |
| `vfh` | 常用符号 ✓、★、©、™ |

### 金额、计算和 Unicode

| 输入 | 候选 |
| --- | --- |
| `v123.45` | 壹佰贰拾叁元肆角伍分 |
| `v=0.1+0.2` | 0.3 |
| `v=(2+3)*4` | 20 |
| `u+03B2`、`u+1F600` | β、😀 |

从一段空白的全拼预编辑开始输入。金额支持负数和两位小数，计算器支持 `+`、`-`、`*`、`/`、`%`（余数）和括号。Unicode 编码接受 1 到 6 位十六进制数字，`A–F` 大小写均可。

数字键继续编辑原码。按空格或点击候选上屏，按回车提交原码，按 Esc 取消。若表达式无效而没有候选，空格提交原码。

### Emoji 关键词

全拼首屏的完整候选命中关键词时，Emoji 跟在该词后面。输入 `kaixin` 或首字母简拼 `kx`，😄、😊 跟在「开心」后；`huli` 的「狐狸」后是 🦊，`huoguo` 的「火锅」后是 🥘、🍲。每次最多插入两项，按候选数字或点击上屏。来源和整理方式见 [Emoji 词表](assets/dictionaries/README.md#emoji-词表)。

## 运行小鹤双拼示例

```sh
printf '%s\n' 'nihc 2 1' "xi'an 1" 'uiji <PageDown> 1' 'nihc <Enter>' |
  cargo run -q -p axrime-cli -- --flypy --page-size 2 \
    benchmarks/fixtures/pinyin-smoke-v1.dict.yaml
```

这四组按键依次上屏「你好」「西安」「时机」和原码 `nihc`。用 `--flypy` 选择小鹤双拼，继续使用现有的全拼 `.dict.yaml`。预编辑显示实按键序列，候选显示规范拼音。支持末尾单键补全、撇号分隔和退格重选。日期时间、符号快捷码及中英混输目前在全拼模式下使用。桌面端在[设置页](docs/settings.md#拼写方案)选择全拼或小鹤双拼。

## 从 Rime 方案读取拼写规则

给 CLI 传入已有的 `double_pinyin_flypy.schema.yaml` 和一份带全拼编码的词典。以下示例将 `nihc` 上屏为「你好」。

```sh
printf 'nihc <Space>\n' | cargo run -q --locked -p axrime-cli -- \
  --speller-algebra /path/to/double_pinyin_flypy.schema.yaml \
  benchmarks/fixtures/pinyin-smoke-v1.dict.yaml
```

当前读取 `.schema.yaml` 里的 `speller.algebra` 列表，按顺序执行 `erase`、`derive`、`xform`、`xlit`、`abbrev` 和 `fuzz`。`derive` 支持 `abbrev`、`fuzz` 和 `correction` 标签。候选显示词典中的规范拼音，预编辑显示原始按键。规则使用 Rust 正则语法，替换文本支持数字捕获，例如 `$1`。方案引用与补丁、桌面导入留到后续阶段。该入口与 `--pinyin`、`--flypy` 互斥。

## 运行上下文选词示例

```sh
printf 'shiji 1\n' | cargo run -q -p axrime-cli -- --pinyin \
  --bigram benchmarks/fixtures/pinyin-context-v1.bigram.tsv \
  --previous-word 实验 benchmarks/fixtures/pinyin-smoke-v1.dict.yaml
```

前词为 `实验` 时输出 `commit=试剂`，改为 `历史` 时输出 `commit=世纪`。省略 `--previous-word` 后，直接输入 `shiji` 的首选是 `实际`。`--previous-word` 接受已经切分的一个前词，由调用方提供。[评测文档](docs/benchmark.md)记录了对照命令和结果。

```sh
printf 'shijibianhua 1\n' | cargo run -q -p axrime-cli -- --pinyin \
  --bigram benchmarks/fixtures/pinyin-sentence-v1.bigram.tsv \
  --previous-word 历史 benchmarks/fixtures/pinyin-sentence-v1.dict.yaml
```

整句回放输出 `commit=世纪变花`。省略 `--previous-word` 时，词间转移仍会参与整句搜索，首选变为 `试剂变化`。

## 开发

项目支持 Rust 1.88 及以上。安装工具链的 `rustfmt` 和 `clippy` 组件后，在仓库根目录运行：

```sh
sh scripts/check.sh
```

macOS 的原生冒烟测试见[构建与原生冒烟测试](docs/macos.md#构建与原生冒烟测试)。AxRime 绘制的候选窗使用独立的 `axrime-egui` crate、Fluent 分页文案和[本机字体回退](docs/fonts.md)。

## 设置中心

网页设置使用 Vue、TypeScript 和 Fluent。从输入法的配置菜单打开默认浏览器，点 **完成** 后关闭服务，闲置约 10 分钟也会自动退出。候选页大小也可通过 CLI 或 YAML 修改，原生输入法在下一次开始输入时读取已保存的值。各平台菜单入口、构建和回放命令见[设置中心](docs/settings.md)。

- [架构和 workspace 布局](docs/architecture.md)
- [后续阶段与验收](docs/roadmap.md)
- [输入法评测与运行命令](docs/benchmark.md)
- [librime 源码与样例索引](docs/librime-reference.md)
- [项目约束与 skills 入口](AGENTS.md)
- [实现经验索引](docs/lessons/README.md)

## 许可证

AxRime 采用 [MIT + NO CLAUDE License（MITNC-1.0）](LICENSE)。第三方依赖和材料适用各自的许可证。随项目分发的[中英文词库](assets/dictionaries/README.md)遵循该目录中的上游许可。
