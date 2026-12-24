# Windows TSF 输入法

`axrime-windows` 构建原生 TSF 文本服务 DLL，通过编辑会话处理预编辑和上屏。候选窗使用 `axrime-egui` 软件渲染、Fluent 分页文案和[系统字体回退](fonts.md)。后台线程绘制候选页，窗口收到消息后显示画面。翻页时，旧页面的点击立即失效。

## 构建与安装

在 Windows 上安装 Rust 1.88 或以上、带 Windows SDK 的 MSVC C++ 构建工具和 Node.js 22.12 或以上。使用与系统架构一致的 Rust MSVC 工具链。用 PowerShell 在项目根目录构建。

```powershell
npm --prefix apps/settings ci
npm --prefix apps/settings run build
cargo build --release --locked -p axrime-windows -p axrime-settings
```

把 `target\release\axrime_windows.dll`、`target\release\axrime-settings.exe` 和 `assets\icons\axrime.ico` 复制到同一个固定目录。把 `apps\settings\dist` 复制为这个目录下的 `settings`，确保其中有 `settings\index.html` 和 `settings\assets`。发布 DLL 时附上 [Twemoji 署名](../crates/axrime-egui/twemoji/NOTICE.txt)和[图像授权](../crates/axrime-egui/twemoji/LICENSE-GRAPHICS)。用管理员 PowerShell 注册该位置的 DLL。

`dictionaries` 与 DLL 同目录时，TSF 从中加载默认中英文词库。下列命令以 `C:\AxRime` 为安装目录。词表来源见 [`assets/dictionaries/README.md`](../assets/dictionaries/README.md)。

```powershell
$dictionaries = 'C:\AxRime\dictionaries'
New-Item -ItemType Directory -Force $dictionaries
cargo run --release --locked -p axrime-cli -- dictionary compile assets/dictionaries/pinyin.dict.yaml "$dictionaries\pinyin.axdict"
Copy-Item assets/dictionaries/english.dict.yaml, assets/dictionaries/emoji.tsv, assets/dictionaries/README.md, assets/dictionaries/sources.tsv, assets/dictionaries/Rime-Ice-Credits.md, assets/dictionaries/LICENSE-*.txt $dictionaries
Copy-Item -Recurse -Force assets/dictionaries/en_dicts $dictionaries
```

```powershell
regsvr32.exe 'C:\AxRime\axrime_windows.dll'
```

在 Windows「设置 → 时间和语言 → 语言和区域」中添加「中文（简体，中国）」并启用 **AxRime Pinyin** 键盘。必要时退出并重新登录。用 Win+Space 切换到该输入法。

从 TSF 语言栏菜单选择 **AxRime 设置…**，在默认浏览器修改。AxRime 也提供 TSF 的属性配置接口，供支持该接口的系统界面调用。

先注销再删除 DLL。若文件仍由应用加载，退出这些应用或注销 Windows 会话。

```powershell
regsvr32.exe /u 'C:\AxRime\axrime_windows.dll'
```

## 回放

在支持 TSF 的编辑器中输入 `nihao`，应显示预编辑和候选。按 `2`，预编辑显示「你hao」。再按 `1`，应上屏「你好」并清空预编辑。重复使用鼠标选择同一候选，检查浮窗没有抢走文本焦点。输入 `ni` 后按 Esc 或切到另一文本控件，检查预编辑取消。到密码框检查 `ni2` 直接交给应用。

Windows 上可运行 `cargo test -p axrime-windows --locked`，验证候选窗的异步显示、快速翻页后再次点击及隐藏行为。

在 Apple M4 上用 Wine x86-64 和 Xvfb 回放 `nihao PageDown PageUp Space`，使用内置小词典、两候选每页和 30 ms 键间隔。前后交替各测三轮，每轮 12 次组字。首次出现候选的 `i` 耗时中位数由 27.962 ms 降到 0.599 ms，后续候选按键每轮 P95 的中位数由 9.082 ms 降到 0.270 ms。计时覆盖 Rust 会话处理和候选窗提交入口。原生 Windows 的 TSF 写锁耗时与候选首帧仍待测量。

缺少安装数据时，DLL 仍可使用内置的小型全拼词典。需要应用托管候选 UI 的 TSF 模式和安全桌面留待后续接入。

## 个人词库和学习

从浏览器设置管理个人词条与本机词频，包括导入和导出。候选窗中用 `Ctrl+Delete` 删除高亮词条对应的个人词条和学习次数，预编辑保留。学习默认开启，从后台首次读到有效配置后的下一段拼音开始应用。Windows 报告密码、PIN 或私密输入范围时，AxRime 取消预编辑并将按键交还应用。读取输入范围发生异常时，仍可用内置词库转换，本次输入暂停学习和候选删词。

用空白档案、内置词库和每页两个候选回放以下步骤。

1. 输入 `ni` 后按 `2` 上屏「妮」。再次输入 `ni` 并按空格，预期仍为「妮」。
2. 输入 `nihao`，翻到第二页后按 `1`，预编辑应为「妮hao」。按空格上屏「妮好」。重新启动编辑器后输入 `nihao` 并按空格，预期上屏「妮好」。
3. 再输入 `nihao`，在「妮好」高亮时按 `Ctrl+Delete`。预编辑仍为 `nihao`，按空格上屏「你好」。重新启动编辑器后再次上屏「你好」。
4. 输入 `ni` 后取消、切换焦点或改到密码框，检查设置中的词频保持原来的计数。在设置里关闭学习后输入 `ni`，预期首选恢复为「你」。

Wine x86-64 下的受控 TSF 客户端已通过上述键序和跨进程检查。受控回放也覆盖了密码、PIN、私密输入、拒绝写锁和应用写入失败。Windows 原生应用中的切换、设置入口和控件交互仍待验收。
