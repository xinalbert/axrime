# 候选窗的字体集合和缺字回退

旧面板只加载 Hiragino Sans GB 的一个字面。在 macOS 15.7.7 上，egui 的 `has_glyph` 检查确认 `∇ ℝ ⇌ ⚥` 缺字。选用系统的 STIX Two Math 和 Apple Symbols 后，相同探针检出了这些字形。验收缺字时应调用 egui 的字形检查，单纯验证候选面板已弹出无法发现替代字形。

按字体家族查询 TTC 时，应把选中字面的索引传给 egui 的 `FontData.index`。egui 0.33.3 会复制 `FontData::from_owned` 的字节以构建字形解析器。共享字体模块缓存已选字面的文件字节，再按 `FontData::from_static` 借用，避免每个面板上下文复制整个字体集合。
