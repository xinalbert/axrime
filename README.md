# AxRime

AxRime 是用 Rust 实现的 Rime 风格输入法引擎。当前版本提供码表输入核心和 CLI，设计以 `librime` 提交 `6ad1df9b` 为参考。全拼、双拼、用户词频学习和常用 Rime 方案支持属于后续阶段。

## 运行码表示例

```sh
printf 'a <PageDown> 1\n' | cargo run -q -p axrime-cli -- --page-size 2 \
  crates/axrime-core/tests/fixtures/mini_table.dict.yaml
```

输入 `a` 后，第一页显示 `甲` 和 `乙`。`<PageDown>` 显示补全候选 `丙`，按 `1` 输出 `commit=丙` 并清空预编辑。直接运行 `cargo run -p axrime-cli -- DICTIONARY` 可交互输入，按回车发送一行。`<Up>` 和 `<Down>` 移动高亮，`<Space>` 提交高亮候选，无候选时提交原编码。`<Backspace>` 删除末尾字母，`<Esc>` 清空编码。默认每页 5 项，可设为 1～9 项。

词典采用 UTF-8，YAML 头包含 `name` 和 `version`，由独占一行的 `...` 结尾。后续每行按 Tab 分隔，默认列为 `text`、`code`、`weight`，也可通过 `columns` 调整顺序。编码为 `a–z`，缺省权重为零。数字权重按降序排列，同权按词条顺序排列。设置 `sort: original` 可改为按词条顺序排列。两种模式都把精确匹配排在补全之前。导入表、预置词汇和自动编词属于后续兼容范围，遇到这些配置时加载会报错。

## 开发

项目支持 Rust 1.88 及以上。安装工具链的 `rustfmt` 和 `clippy` 组件后，在仓库根目录运行：

```sh
sh scripts/check.sh
```

- [架构和 workspace 布局](docs/architecture.md)
- [后续阶段与验收](docs/roadmap.md)
- [librime 源码与样例索引](docs/librime-reference.md)
- [项目约束与 skills 入口](AGENTS.md)
- [实现经验索引](docs/lessons/README.md)
