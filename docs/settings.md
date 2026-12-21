# AxRime 设置中心

`apps/settings` 是 Vue 3、TypeScript 和 Fluent 页面。它通过 Tauri IPC 调用独立的 `axrime-settings` 桌面 crate。CLI、桌面设置和原生输入法共同使用 `crates/axrime-config`。关闭设置中心后，输入法继续在自己的进程中读取配置。

## 启动

安装 Node.js 22.12 或相应的更新版本、Rust 和本机的 Tauri 系统依赖。以下命令从仓库根目录运行。

```sh
cd apps/settings
npm ci
npm run tauri dev
```

运行 `npm run tauri build -- --debug --no-bundle` 可构建调试可执行文件。前端和 Rust 桌面入口分别锁定依赖。根目录的 Cargo workspace 可以独立构建和测试。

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
```

```sh
cargo run -q -p axrime-cli -- config get
cargo run -q -p axrime-cli -- config set input.candidate_count 2
cargo run -q -p axrime-cli -- config validate
cargo run -q -p axrime-cli -- config schema
```

候选页大小支持 1 至 9。设置页从 Rust 生成的 JSON Schema 读取边界和默认值。保存时 Rust 重新校验，锁定配置写入并通过同目录临时文件替换 YAML。保存单个字段时保留无关配置和注释。如果文件的候选数在设置页打开后被改动，先重新读取，接着再编辑并保存。

输入适配器在下一段预编辑的第一个字母到来时读取配置。正在显示的候选页保留原来的数字键映射。配置格式有误时，会话继续使用最后一次有效的页大小。CLI 输入回放传入 `--page-size` 时，以该参数为准。

## 回放验收

在设置页将每页候选数改为 **2** 并保存，再从仓库根目录运行以下命令。

```sh
printf 'a <PageDown> 1\n' | cargo run -q -p axrime-cli -- \
  crates/axrime-core/tests/fixtures/mini_table.dict.yaml
```

第一页是「甲」「乙」，翻至第二页显示「丙」，按 1 上屏并清空预编辑。
