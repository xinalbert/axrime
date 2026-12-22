# AxRime 架构

## Cargo workspace 布局

```text
axrime/
├── Cargo.toml                         # workspace
├── apps/settings/                     # Vue、TypeScript 和 Fluent 网页设置
├── benchmarks/fixtures/               # 固定版本的评测词典与用例
└── crates/
    ├── axrime-core/
    │   ├── Cargo.toml
    │   ├── src/
    │   │   ├── lib.rs                 # Rust API
    │   │   ├── engine.rs              # 词典资源、会话创建
    │   │   ├── session.rs             # 每个输入会话的状态和按键处理
    │   │   ├── key_event.rs           # 与平台无关的按键和处理结果
    │   │   ├── candidate.rs          # 候选及其覆盖的输入范围
    │   │   ├── bigram.rs             # 只读二元词频表
    │   │   ├── menu.rs               # 分页、选中位置、候选缓存
    │   │   ├── dict/                  # 词典源文件、内存索引、查询
    │   │   ├── spelling/             # 拼音音节索引与切分图
    │   │   └── translator/           # 码表补全、全拼查词和组句、候选排序
    │   └── tests/
    │       ├── table_session.rs      # 码表会话测试
    │       ├── pinyin_session.rs     # 全拼会话测试
    │       └── fixtures/            # 自建小词典
    ├── axrime-cli/
    │   ├── Cargo.toml
    │   ├── src/main.rs
    │   └── tests/input.rs            # CLI 按键回放
    ├── axrime-config/                # YAML 配置、JSON Schema、校验与保存
    ├── axrime-bench/                  # 通过公开 Rust API 回放与评测
    ├── axrime-egui/                   # 候选页、点击区域、Fluent 文案和字体回退
    ├── axrime-linux/                  # IBus、Fcitx 5 接入以及 X11 候选窗
    ├── axrime-macos/                  # InputMethodKit 会话、AppKit 候选窗和后台绘制
    ├── axrime-settings/               # 按需启动的本地 HTTP 设置服务
    └── axrime-windows/                # TSF 编辑会话、Win32 候选窗
```

CLI 负责把文本命令转换为按键事件、显示候选和打印上屏文本。`axrime-bench` 通过与 CLI 相同的公开 Rust API 回放固定用例。`axrime-egui` 接收只读候选页，计算可点击区域。macOS 适配层把点击转换为同一套选词或翻页事件，并用私有 C ABI 在 AppKit 和 Rust 之间传递会话数据。组件、词典和拼写算法先放在核心 crate 内，按实际用到的功能加入文件。

Linux 的 IBus 引擎与 Fcitx 5 插件共用 Rust 会话。GNOME Shell 和 Fcitx 5 Wayland 从各自框架接收候选。Windows 在 TSF 写锁内更新应用文本，Windows 和 Linux X11 共用 egui 软件渲染。macOS 在后台绘制候选页快照，由 AppKit 显示最新画面并处理点击。

原生配置菜单按需启动独立的 `axrime-settings` 程序。它在回环地址提供网页及同源 HTTP API，用系统默认浏览器打开页面，完成或闲置超时后退出。网页通过 API 调用 `axrime-config`。原生输入法和 CLI 在新的预编辑开始时从同一配置取得页大小。`axrime-core` 接受适配器提供的值，因此评测回放可以使用固定的页大小。配置文件位置、保存规则和验证命令见[设置中心](settings.md)。

## Rust API 和数据流

`Engine` 持有可共享的只读词典索引，`Session` 持有当前编码、已确认的词和候选菜单。多个会话通过 `Arc` 共享词典，独立处理按键。码表使用 `TableDictionary::parse` 和 `Engine::new`。全拼使用 `PinyinDictionary::parse` 和 `Engine::new_pinyin`。

```text
Engine::new_session(&self) -> Session
Session::process_key(&mut self, key: KeyEvent) -> KeyOutcome
Session::view(&self) -> SessionView<'_>
```

`KeyOutcome` 表示按键是否被消费，以及本次按键产生的上屏文本。`SessionView` 供前端读取预编辑文本、光标和候选页。候选区间是整个会话原始编码的字节范围，光标是显示文本中的 UTF-8 字节偏移。选中部分候选后，会话保留原始编码并继续查询剩余编码，预编辑显示已确认的词和原始后缀。最后一段确定时一次性上屏。

改变编码时，码表翻译器在按编码排序的索引中二分定位前缀。全拼翻译器构建音节图，再沿词条索引查找开头的完整及部分匹配。缺少完整词条时，从词条能到达的字节位置继续查词，用动态规划找出最多五条覆盖整个后缀的不同整句。最佳整句排在第一位，其余整句排在至多两个部分候选之后。组句时，每个词的权重先对绝对值取 `ln(1 + |weight|)`，恢复符号，再减去词库总平滑权重的对数。同分优先选用较少词条的路径，仍相同则沿用搜索中的词条顺序。

`Engine::new_pinyin_with_bigram` 允许多个会话共享同一份二元词频表。前端用 `Session::set_previous_word` 提供或清除已切分的外部前词，会话内已经确认的最后一个词优先为剩余编码提供前词。完整词条在分页前按该前词下的转移计数重排，计数相同时沿用词典顺序。外部前词的更新在下一次查词时生效，已展示的菜单和数字键映射保持稳定。

组句得分是词条分数与相邻词转移分数的和。有前词时也计入它到首词的转移。每条命中的转移加 `ln(1 + count)`，缺失项加零。动态规划在每个原始输入字节位置和末词状态最多保留五条不同的前缀。同一位置上所有在模型中没有出边的末词共享一个状态，因为它们对后继词的得分贡献相同。

两种翻译器共用排序、按文本与覆盖范围去重的逻辑，以及分菜单页的逻辑。菜单缓存本次查询的候选并回到第一页，翻页沿用缓存。逐步取词留待大词典接入时实现。当实际方案要组合多个翻译器时，再从现有调用中提取组件接口。
