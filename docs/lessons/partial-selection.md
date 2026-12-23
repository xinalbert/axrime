# 部分选词的字节位置

**触发。** `nihao` 选择 `你` 后，`hao` 在原始输入中从第 2 个字节开始，在显示文本 `你hao` 中从第 3 个字节开始。相同的候选文本也可能消费不同长度的编码。

**处理。** 会话保留原始编码，根据最后确认的候选范围确定后缀起点。翻译器返回后缀内的相对范围，会话将它们平移到原始编码坐标。用实际预编辑文本计算光标，用文本和覆盖范围一起去重。

**验证。** [核心会话测试](../../crates/axrime-core/tests/pinyin_session.rs) 覆盖多次确认、撇号的消耗、退格重新选词和相同文本的不同覆盖范围。[CLI 回放](../../crates/axrime-cli/tests/input.rs) 验证 `你hao` 的光标是 6，并且 `nihao → 2 → 1` 只产生一次上屏。

[小鹤会话回放](../../crates/axrime-core/tests/flypy_session.rs)中，`ni'hc` 先选「你」消费原始编码 `0..3`，剩余候选「好」覆盖 `3..5`，显示为 `你hc`。连续退格得到 `你h`、`你`、`ni'`。确认整段后的个人词条是「你好 / ni hao」。拼写图只改变原始编码上的音节边，选词反馈继续使用规范拼音。

## 分段选字与新词学习

用自建词典回放 `zhangyinuo → 3 → 3 → 空格`。词典包含「张、章、一、易、诺、张一诺」，其中「章」「易」各为 50，其余各为 100。修复前，「章易诺」上屏后只记录三个组成部分的词频，重启进程后 `zhangyinuo` 首选仍是「张一诺」。

用 Squirrel 随附的 librime 1.16.0 加载相同词条和开启用户词典的最小 `script_translator` 方案。按同样的候选位次选出「章易诺」后，再输 `zhangyinuo` 即出现「章易诺」首选，重启进程后结果一致。参考提交为 `6ad1df9ba881d73a145a8ceeec89858d927febc5`，源码入口是 `Memory::OnCommit`、`ScriptTranslator::ConcatenatePhrases` 和 `ScriptTranslator::Memorize`。

AxRime 在确认整段预编辑时拼接用户逐段选中的文字和规范拼音，通过 macOS 上屏回调写入个人词库。候选页保持原来的数字键映射，下一段预编辑重新检查词库文件。新进程在上面的回放中读到 `章易诺 / zhang yi nuo` 并给出首选，清空个人词库后首选回到「张一诺」。[macOS 原生测试](../../crates/axrime-macos/native/smoke.m)另验证了同一会话中的即时生效、删除和安全输入，[配置测试](../../crates/axrime-config/tests/settings.rs)验证同时写入、备份回读和防止旧草稿覆盖新词。

## 用户词的简拼与部分确认

用 Squirrel 随附的 librime 1.16.0 回放 `script_translator`、`enable_user_dict: true` 和拼写规则 `abbrev/^([a-z]).+$/$1/`。系统词典包含 `章 / zhang`、`易 / yi`、`若 / ruo`、`欧 / ou`、`煮羊肉 / zhu yang rou`、`走油肉 / zou you rou`，用户词典只导入 `章易若 / zhang yi ruo`。`zyr`、`zhangyr`、`zyiruo`、`zhangyiruo` 均可选首项上屏「章易若」。`zyrou` 前两项覆盖整段编码，第三项「章易若」覆盖 `0..3`。选第三项后预编辑为 `章易若ou`，该次选词没有提交事件。移除词典中的 `欧 / ou` 后，最小方案的 `zyrou` 未显示该部分候选。源码对照入口为 `ScriptTranslation::Evaluate` 和 `ScriptTranslation::PrepareCandidate`，使用上文同一参考提交。

在 AxRime `dbf9cc7` 的工作区上用相同词条、个人词条及按键进行回放。`zhangyiruo` 命中个人词，`zyr`、`zyiruo`、`zyrou` 的首屏没有「章易若」。`zhangyr` 在移除个人词条前后都从系统词条组出相同的第二候选，因此验证简拼是否查到用户词时，需要加一个移除个人词条的对照。[个人词查找](../../crates/axrime-core/src/translator/script.rs)目前要求普通拼写图中的匹配覆盖整个输入。

## 候选窗删词

用上面的自建词典学会「章易诺」。在 librime 1.16.0 的 `names_smoke` 方案中输入 `zhangyinuo`，首选「章易诺」时按 Ctrl+Delete，当场变为「张一诺」，新进程的首选一致。参考提交的 `Editor::DeleteCandidate` 通知 `Memory::OnDeleteEntry`，后者在用户词典中标记删除并刷新未确认区段。

AxRime 将当前字典候选的词文和规范编码交给设置存储层，清除该键对应的用户数据并更新候选。macOS 原生桥回放同一人名，删除时预编辑仍是 `zhangyinuo`，随后在同一进程和新进程均能用空格选中「张一诺」。原生界面测试另回放 Ctrl+Delete 事件，核心与配置测试覆盖已确认部分、同文异码和重复删除。
