# AxRime 架构

## Cargo workspace 布局

```text
axrime/
├── Cargo.toml                         # workspace
└── crates/
    ├── axrime-core/
    │   ├── Cargo.toml
    │   ├── src/
    │   │   ├── lib.rs                 # Rust API
    │   │   ├── engine.rs              # 词典资源、会话创建
    │   │   ├── session.rs             # 每个输入会话的状态和按键处理
    │   │   ├── key_event.rs           # 与平台无关的按键和处理结果
    │   │   ├── candidate.rs          # 候选及其覆盖的输入范围
    │   │   ├── menu.rs               # 分页、选中位置、候选缓存
    │   │   ├── dict/                  # 词典源文件、内存索引、查询
    │   │   └── translator/table.rs   # 按编码查词和补全
    │   └── tests/
    │       ├── table_session.rs      # 按键到上屏的集成测试
    │       └── fixtures/
    │           └── mini_table.dict.yaml
    └── axrime-cli/
        ├── Cargo.toml
        └── src/main.rs
```

首版只需要 `axrime-core` 和 `axrime-cli` 两个 crate。CLI 负责把文本命令转换为按键事件、显示候选和打印上屏文本。等有可用的客户端接入用例，再增加依赖核心的 `axrime-capi` 和 `axrime-python`。组件、词典和拼写算法先放在核心 crate 内，按实际用到的功能加入文件。

## Rust API 和数据流

`Engine` 持有可共享的只读词典索引，`Session` 持有当前编码和候选菜单。多个会话通过 `Arc` 共享词典，独立处理按键。先调用 `TableDictionary::parse` 读取词典，然后用 `Engine::new(dictionary, page_size)` 建立引擎。

```text
Engine::new_session(&self) -> Session
Session::process_key(&mut self, key: KeyEvent) -> KeyOutcome
Session::view(&self) -> SessionView<'_>
```

`KeyOutcome` 表示按键是否被消费，以及本次按键产生的上屏文本。`SessionView` 供前端读取预编辑文本、光标和候选页。输入区间先约定为原始编码的 UTF-8 字节范围，预编辑文本的光标另行计算。候选保留覆盖范围，便于拼音阶段处理选中前半段词语后继续转换剩余编码。

改变编码时，翻译器在按编码排序的索引中二分定位前缀，在命中范围内排序和去重。菜单缓存本次查询的候选并回到第一页，翻页沿用缓存。当前每次查询会生成该前缀的全部候选，逐步取词留待大词典接入时实现。当实际方案要组合多个翻译器时，再从现有调用中提取组件接口。
