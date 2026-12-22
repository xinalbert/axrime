# AxRime 设置中心

`apps/settings` 是 Vue、TypeScript 和 Fluent 网页。`crates/axrime-settings` 提供本地 HTTP 服务。网页、CLI 和原生输入法共同使用 `crates/axrime-config`。设置服务随菜单操作启动，原生输入法独立运行。

## 启动

安装 AxRime 后，从输入法配置菜单打开页面。各平台的安装文档列出了入口。

| 平台 | 菜单 |
| --- | --- |
| [macOS](macos.md) | 切换到 AxRime 后，从菜单栏的输入菜单选择 **AxRime 设置…** |
| [Windows](windows.md) | 切换到 AxRime 后，从 TSF 语言栏菜单选择 **AxRime 设置…** |
| [GNOME / IBus](linux.md#gnome--ibus) | 从 GNOME 键盘设置的 AxRime 输入源菜单打开 **首选项**，也可使用当前输入法的 **AxRime Settings…** |
| [KDE Plasma / Fcitx 5](linux.md#kde-plasma--fcitx-5) | 在 Fcitx 5 的输入法列表选择 **AxRime Pinyin**，点击配置，在里面打开 **Open AxRime Settings in browser** |

点击网页里的 **完成** 会结束服务。有待保存的有效更改时，按钮显示 **保存并完成**。如果关闭标签页或停止操作，服务在最后一次交互后约 10 分钟退出。每个会话仅绑定 `127.0.0.1` 上的临时端口，配置 API 使用会话令牌，写入和结束操作还需要来自页面的同源地址。

在 **候选窗外观** 中选择主题、横排或竖排，也可以单独指定背景色和选中项颜色。浏览器里的实时预览会随每页候选数和外观选项更新。新设置在开始下一段预编辑时应用。macOS 支持跟随系统外观，Windows 和 Linux X11 的 AxRime 候选窗可以手动选择浅色或深色。由 GNOME Shell 或 Fcitx 5 Wayland 绘制的候选窗使用各自的外观设置。

开发时可从仓库根目录构建页面。构建依赖 Node.js 22.12 或更高版本，已有 `dist` 时可跳过构建。

```sh
npm --prefix apps/settings ci
npm --prefix apps/settings run build
```

用 CLI 直接启动，或让服务打印地址后自行打开。

```sh
cargo run --locked -q -p axrime-cli -- settings open
cargo run --locked -q -p axrime-cli -- settings serve
```

使用 `serve` 时，在浏览器打开终端输出的完整地址，也可按 Ctrl+C 停止服务。从其他目录运行时，用 `--assets /path/to/dist` 指定已构建的网页目录。Rust workspace 的构建和测试可独立运行。

## 配置文件和 CLI

用 `cargo run -q -p axrime-cli -- config path` 查看当前平台的配置文件路径。

| 平台 | 路径 |
| --- | --- |
| macOS | `~/Library/Application Support/AxRime/config.yaml` |
| Linux | `${XDG_CONFIG_HOME:-$HOME/.config}/AxRime/config.yaml` |
| Windows | `%APPDATA%\AxRime\config.yaml` |

用环境变量 `AXRIME_CONFIG_FILE` 指向自定义文件时，给需要共享该文件的进程设置同一绝对路径。配置文件首次保存时创建，默认内容如下。

```yaml
version: 1
input:
  candidate_count: 5
appearance:
  theme: system
  layout: vertical
  background: null
  highlight: null
```

```sh
cargo run -q -p axrime-cli -- config get
cargo run -q -p axrime-cli -- config set input.candidate_count 2
cargo run -q -p axrime-cli -- config validate
cargo run -q -p axrime-cli -- config schema
```

候选页大小支持 1 至 9。设置页从 Rust 生成的 JSON Schema 读取候选数的边界和默认值。自定义颜色使用 `"#RRGGBB"`，`null` 使用当前主题的颜色。保存时 Rust 重新校验，锁定配置写入并通过同目录临时文件替换 YAML。未编辑的配置项和注释保留。如果文件中的候选设置在设置页打开后被改动，先重新读取，接着再编辑并保存。

Windows 和 Linux 在后台每 250 毫秒检查一次配置文件，内容变化时重新解析。读到新配置后，从下一段预编辑开始使用。如果首次输入早于配置加载，先使用默认值。macOS 在预编辑的第一个字母到来时读取配置。正在显示的候选页保留原来的数字键映射。配置格式有误时，会话继续使用最近有效的候选设置。CLI 输入回放传入 `--page-size` 时，以该参数为准。

## 回放验收

在设置页将每页候选数改为 **2** 并保存，再从仓库根目录运行以下命令。

```sh
printf 'a <PageDown> 1\n' | cargo run -q -p axrime-cli -- \
  crates/axrime-core/tests/fixtures/mini_table.dict.yaml
```

第一页是「甲」「乙」，翻至第二页显示「丙」，按 1 上屏并清空预编辑。
