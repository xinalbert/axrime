# Windows TSF 输入法

`axrime-windows` 构建原生 TSF 文本服务 DLL，通过编辑会话处理预编辑和上屏。候选窗使用 `axrime-egui` 软件渲染、Fluent 分页文案和[系统字体回退](fonts.md)。

## 构建与安装

在 Windows 上安装 Rust 1.88 或以上、带 Windows SDK 的 MSVC C++ 构建工具和 Node.js 22.12 或以上。使用与系统架构一致的 Rust MSVC 工具链。用 PowerShell 在项目根目录构建。

```powershell
npm --prefix apps/settings ci
npm --prefix apps/settings run build
cargo build --release --locked -p axrime-windows -p axrime-settings
```

把 `target\release\axrime_windows.dll`、`target\release\axrime-settings.exe` 和 `assets\icons\axrime.ico` 复制到同一个固定目录。把 `apps\settings\dist` 复制为这个目录下的 `settings`，确保其中有 `settings\index.html` 和 `settings\assets`。用管理员 PowerShell 注册该位置的 DLL。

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

目前随 DLL 提供小型全拼词典，支持标准桌面 TSF 场景。需要应用托管候选 UI 的 TSF 模式和安全桌面留待后续接入。
