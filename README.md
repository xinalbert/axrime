# AxRime

<img src="assets/icons/axrime.png" alt="AxRime 图标" width="112" height="112">

AxRime 是用 Rust 实现的 Rime 风格输入法引擎。当前 CLI 支持码表输入、全拼分段选词和基础整句组合，设计以 `librime` 提交 `6ad1df9b` 为参考。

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

## 系统输入法原型

- [macOS](docs/macos.md) 使用 InputMethodKit，运行 `sh scripts/check-macos.sh` 验证。
- [Linux](docs/linux.md) 支持 GNOME 的 IBus 和 KDE Plasma 的 Fcitx 5 Wayland / Qt 接入。
- [Windows](docs/windows.md) 使用 TSF，在桌面应用中接收按键、预编辑和上屏。

AxRime 绘制的候选窗使用独立的 `axrime-egui` crate、Fluent 分页文案和[本机字体回退](docs/fonts.md)。

## 设置中心

网页设置使用 Vue、TypeScript 和 Fluent。从输入法的配置菜单打开默认浏览器，点 **完成** 后关闭服务，闲置约 10 分钟也会自动退出。候选页大小也可通过 CLI 或 YAML 修改，原生输入法在下一次开始输入时读取已保存的值。各平台菜单入口、构建和回放命令见[设置中心](docs/settings.md)。

- [架构和 workspace 布局](docs/architecture.md)
- [后续阶段与验收](docs/roadmap.md)
- [输入法评测与运行命令](docs/benchmark.md)
- [librime 源码与样例索引](docs/librime-reference.md)
- [项目约束与 skills 入口](AGENTS.md)
- [实现经验索引](docs/lessons/README.md)

## 许可证

AxRime 采用 [MIT + NO CLAUDE License（MITNC-1.0）](LICENSE)。第三方依赖和材料适用各自的许可证。
