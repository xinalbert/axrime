# AxRime 设置中心

`apps/settings` 是 Vue、TypeScript 和 Fluent 网页。`crates/axrime-settings` 提供本地 HTTP 服务。网页、CLI 和原生输入法共同使用 `crates/axrime-config`。设置服务随菜单操作启动，原生输入法独立运行。

## 启动

安装 AxRime 后，从输入法配置菜单打开页面。各平台的安装文档列出了入口。

| 平台 | 菜单 |
| --- | --- |
| [macOS](macos.md) | 切换到 AxRime 后，从菜单栏的输入菜单选择 **打开 AxRime 设置…** |
| [Windows](windows.md) | 切换到 AxRime 后，从 TSF 语言栏菜单选择 **AxRime 设置…** |
| [GNOME / IBus](linux.md#gnome--ibus) | 从 GNOME 键盘设置的 AxRime 输入源菜单打开 **首选项**，也可使用当前输入法的 **AxRime Settings…** |
| [KDE Plasma / Fcitx 5](linux.md#kde-plasma--fcitx-5) | 在 Fcitx 5 的输入法列表选择 **AxRime Pinyin**，点击配置，在里面打开 **Open AxRime Settings in browser** |

点击网页里的 **完成** 会结束服务。有待保存的有效更改时，按钮显示 **保存并完成**。如果关闭标签页或停止操作，服务在最后一次交互后约 10 分钟退出。每个会话仅绑定 `127.0.0.1` 上的临时端口，配置 API 使用会话令牌，写入和结束操作还需要来自页面的同源地址。

在 **候选窗外观** 中选择主题、横排或竖排，也可以指定候选字体、背景色和选中项颜色。**候选字体** 填写本机安装的字体家族名，例如 `Hiragino Sans GB`，留空时跟随系统。指定字体找不到或缺少字形时，AxRime 自动回退。浏览器里的实时预览会随每页候选数和外观选项更新。新设置在开始下一段预编辑时应用。macOS 支持跟随系统外观，Windows 和 Linux X11 的 AxRime 候选窗可以手动选择浅色或深色。由 GNOME Shell 或 Fcitx 5 Wayland 绘制的候选窗使用各自的外观设置。

在 **配置文件** 中，**导出已保存设置** 会下载 `AxRime-settings.yaml`，包含当前已保存的输入和外观设置。**导入设置** 接受最大 64 KiB 的 UTF-8 YAML。备份须包含 `version: 1` 和 `input` 或 `appearance`，省略的已知字段取默认值。导入先校验并更新草稿和预览，点击 **保存更改** 才写回。目标文件中其他配置和注释会保留。

在 **配置文件 → 合并另一台设备的设置** 选择另一台设备导出的同一格式文件。页面逐项列出文件与本机草稿的差异，默认保留本机值，文件省略的字段不参与合并。可以只采用排版或配色，保留本机候选数和学习开关。点击 **应用到草稿** 后，可在实时预览中检查效果，再点击 **保存更改**。如果配置在预览期间被其他窗口改过，保存会提示冲突，重新读取后可再次预览。

macOS 的 **全拼词库** 支持导入一份最大 32 MiB 的独立 UTF-8 `.dict.yaml`。词条需提供显式全拼编码，以空格分隔小写音节。导入时编译并选中 `.axdict`，保留原始 YAML 供 **导出已导入词库** 下载。已有的自定义 YAML 词库在新版本首次启动输入法时自动转换，旧文件保留供旧版使用。转换失败时仍尝试加载旧词库。**恢复内置词库** 会移除已编译词库以及旧版管理的 YAML 和索引缓存。

日常加载 `.axdict` 时校验已编译索引。索引损坏或版本不兼容时可以从内嵌 YAML 构建，整份词库无法加载时使用内置词库。导入或恢复后，AxRime 会在后台加载词库。加载完成后，从下一段输入开始使用，正在编辑的候选和数字键保持原有对应关系。也可以从输入菜单选择 **重新部署**，让 AxRime 重新读取词库。`import_tables`、自动编码和多词库合并仍在计划中。

macOS、Linux 和 Windows 的 **个人词库** 可以手动添加和删除词条，词条数、词条长度和备份文件大小没有固定上限。添加时输入词或短语及空格分开的全拼音节，例如「星河」和 `xing he`。开启学习时，在同一段拼音里分段选出并完整上屏的新词会自动加入个人词库。例如，输入 `zhangyinuo` 后依次选「章」「易」「诺」，再输全拼即可看到「章易诺」。在设置页重新加载列表即可管理自动造出的新词。关闭学习后，已存入个人词库的词条仍可输入，并可手动删除。

**导入个人词库备份** 会把词条合并到编辑草稿，按文本和编码去重。设置页每页显示 50 条。**保存个人词库** 独立写入，**导出已保存的个人词库** 下载 `AxRime-personal.yaml`。下次开始输入拼音时应用词库更新，完全匹配的个人词条优先显示。个人词库备份为 `version: 1`，每条 `entries` 包含 `text` 和 `code`。

从 Rime 迁移时，在 Rime 的用户数据目录运行 `rime_dict_manager --export 词典名称 export.txt`。在 **个人词库 → 导入 Rime 拼音导出文件** 选择该文件，查看草稿和跳过的行，再点击 **保存个人词库**。同步目录里的 `.userdb.txt` 快照需先在 Rime 中还原，再导出为 TSV。

要合并两台设备的个人词库，先保存正在编辑的词库草稿，再在 **个人词库 → 跨设备合并** 导出 `AxRime-personal-sync.yaml`。在另一台设备选择 **预览同步包**，核对新增与删除条数后点击 **确认合并**。双向更新时，从第二台设备再导出一份同步包交回第一台。个人词库和已学习词频各有自己的同步包。预览后本机词库发生改动时，需要重新预览。

首次导出同步包或合并其他设备的变更时，本机已有的个人词条会加入同步历史。两台设备离线编辑同一词条时，删除优先。收到删除后重新添加同一文本和编码，可以恢复该词条。重复导入旧同步包不会覆盖已合并的变更。换机时，在空白档案导入最新同步包即可恢复词库和删除记录。旧版 AxRime 可通过普通个人词库备份迁移词条。

macOS、Linux 和 Windows 默认开启 **从上屏选词学习**，包括缺少该字段的旧配置。可在 **候选菜单** 中关闭。完成选词后，AxRime 在本机记录词条、全拼编码和次数。下一次输入时，常选词在同组完整匹配中优先显示。macOS 报告开启安全输入时，AxRime 取消当前预编辑，随后暂停造词、词频学习和上下文。IBus、Fcitx 5 和 Windows TSF 收到敏感输入标记时，取消预编辑并将按键直接交给应用。取消、原码上屏、自动组句和纠错候选均不计入学习。

在 **已学习词频** 中逐条删除、清空或导入备份，点击 **保存词频** 后在下一次输入生效。AxRime 备份导入会替换词频草稿，可在保存前检查。**导出词频** 下载已保存的 `AxRime-learning.yaml`。格式仍为 `version: 1`，每条 `entries` 包含 `text`、`code` 和正整数 `count`。本机词频保存在 SQLite 中，首次使用时自动迁移已有的词频文件并保留原文件。如果在编辑期间又选了词，请先重新读取词频。

在 **已学习词频 → 导入 Rime 拼音词频** 选择同一份 TSV，可以只迁移选词次数。AxRime 按词文和规范化后的拼音合并到当前草稿，同一个词和拼音取较大的次数。无效记录与次数为零的记录会跳过。列表每页显示 50 条，确认预览后点击 **保存词频**。

在 **已学习词频 → 跨设备合并** 导出 `AxRime-learning-sync.yaml`。在另一台设备预览各词条合并前后的次数，再确认合并。同步包按设备保存次数，同一设备在多个包里的累计次数只计一次。候选窗删词、设置中删除或清空，以及导入备份后降低次数，都会为受影响的本机词条记录重置。合并时，重置前的选词次数会被丢弃，其中包括其他设备在收到重置前对这些词条的离线选词。收到重置后继续选词，会重新积累次数。两台设备并发降低同一词条次数时，清零优先。同类更改按固定顺序取一方结果。

首次导出或确认合并时，SQLite 会保留原有次数并开始记录同步历史。换机时，在新的档案中直接导入最新的词频同步包。普通 `AxRime-learning.yaml` 可用于旧版迁移或恢复单机词频，只保存汇总次数。若已用同一份普通备份还原两台设备，两边的导入次数会被视为来自不同设备。旧版应用要读取词频，可用普通备份迁移到空白档案。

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
  learn_from_selection: true
  pinyin_layout: full
appearance:
  theme: system
  layout: vertical
  font_family: null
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

## 拼写方案

从 AxRime 菜单打开浏览器设置，在 **候选菜单 → 拼写方案** 选择 **全拼** 或 **小鹤双拼**，点击 **保存更改**。保存后从下一段输入开始生效。全拼输入 `nihao`，小鹤双拼输入 `nihc`，按空格可上屏「你好」。两种方案共用全拼词库、个人词库和已学习词频。旧配置和导入的旧备份默认使用全拼。使用跨设备合并时，省略拼写方案的备份保留本机值。

## 回放验收

在设置页将每页候选数改为 **2** 并保存，再从仓库根目录运行以下命令。

```sh
printf 'a <PageDown> 1\n' | cargo run -q -p axrime-cli -- \
  crates/axrime-core/tests/fixtures/mini_table.dict.yaml
```

第一页是「甲」「乙」，翻至第二页显示「丙」，按 1 上屏并清空预编辑。
