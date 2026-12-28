# GPUI 0.3.0 能力预检（Windows）

> 过程记录，2026-12-26。属于 M3 底座选型的前置预检（任务板 `task-6`，Timeline `tree-d6410adbbe657be9` / `m3-precheck`）。范围是“只记结论、不写生产代码”：实验源码与证据一次性放在 `experiments/gpui/`，供 M3 擂台继续使用，不变成产品架构。
> 关联设计条款：[ui-foundation.md §5–§7](../../design/liyunian-gelv/ui-foundation.md)、[foundation-scope.md §4](../../design/liyunian-gelv/foundation-scope.md)、[elevation.md §5](../../design/liyunian-gelv/elevation.md)、[engineering-foundation.md §3–§4](../../design/liyunian-gelv/engineering-foundation.md)。

## 1. 结论摘要

**总体判断：GPUI 0.3.0 可以作为 M3 擂台的候选底座继续比较，但有三处必须在选型报告里计入成本或列为阻塞：工具链要抬到 1.101.0；圆角裁剪子内容不成立；Windows 上无法通过原生视图嵌入邮件正文。**

| 能力 | 结论 | 置信度 | 关键证据 |
| --- | --- | --- | --- |
| 版本与来源 | crates.io 上 `gpui 0.3.0` 存在（Apache-2.0，2026-12-09 发布）；但 `gpui` 只是框架本体，Windows 真实运行必须加 `gpui_platform = "=0.3.0"`（拉入 `gpui_platform_windows` 0.3.0 与 `gpui_renderer_d3d11` 0.3.0） | 高 | `experiments/gpui/evidence/version/`、`Cargo.lock` |
| 中文排版 / 字体回退 | 通过。DirectWrite 塑形，字体/系统回退、CJK 断行、标点避头尾、emoji、组合字符均成立 | 高（程序化） | `evidence/analysis/text-probe.json`、`evidence/screenshots/text.png` |
| IME 组字 | 平台接线与 `EntityInputHandler` 合约验证通过；**真实微软拼音端到端未自动验证**（人工项） | 中（合约级） | `events.rs` 源码引证、`evidence/analysis/input-probe.json` |
| 选区 / 剪贴板 | 官方 input 参考实现下：打字、退格、全选、复制/粘贴/剪切通过（模拟剪贴板）；真实 Win32 剪贴板未端到端验证（人工项） | 中–高 | `input-probe.json`、`input_example.rs` |
| 撤销 / 重做 | **GPUI 0.3.0 不提供**，官方示例也没有；必须由格律文本内核自建历史栈 | 高（源码+示例） | `source-audit.md` §3 |
| AccessKit / UI Automation | 通过。真实窗口 UIA 树可读；InvokePattern 触发 `on_click` 并回写名称；TogglePattern 同步开关状态；Heading/List/ListItem 角色可见 | 高（真实 UIA 冒烟）；Narrator 真读屏未做 | `evidence/logs/16-uia-inspect.log`、`uia-tree-before.txt` / `uia-tree-after.txt` |
| DPI / 缩放 | 通过。PerMonitorV2 manifest；实测 `WM_DPICHANGED` 切换 100/125/150/187.5/200% 后逻辑布局与图像尺寸正确；测试平台模拟 1.0/1.25/1.5/2.0 逻辑尺寸不变 | 高 | `evidence/analysis/dpi.json`、`layout-probe.json`、`dpi-*.png` |
| 截图确定性 | 同机同 DPI 下两次独立进程的 `text.png`/`shadow.png` 字节一致，文本探针 JSON 字节一致；跨 GPU/驱动/机器未验证；固定字体取本机 Noto Sans SC 文件（SHA-256 记录） | 中（同机高，跨机未知） | `evidence/analysis/determinism.txt` |
| 圆角裁剪下多层模糊阴影 | **部分通过**：多层阴影（偏移、σ 模糊、正/负 spread、alpha）、阴影在盒外、矩形裁剪通过；**子内容不被父级圆角裁剪**（漏色），有“子内容自绘同半径圆角”的规避。`BoxShadow::blur_radius` 即高斯 σ | 高 | `evidence/screenshots/shadow.png`、`shadow-c2-crop.png`、`shadow.json` |
| 浮层 | 通过。`deferred` + `anchored` 不被父级 `overflow_hidden` 裁剪、窗口边缘吸附；同一 OS 窗口内分层。焦点陷阱/归还、Esc、点击外部关闭、模态 scrim 需自建 | 高（几何+截图） | `overlay-probe.json`、`evidence/screenshots/overlay.png` |
| 滚动虚拟化 | 通过（`uniform_list`）：10,000 项顶部只构造可见范围，滚到第 9000 项渲染 `[9000,9010)`；`list`（可变高度）API 存在但本轮未实测 | 高（`uniform_list`） | `list-probe.json`、`list.json`、`list-top.png` / `list-scrolled.png` |
| 可注入时钟 / 减少动态效果 | 通过。`TestDispatcher::advance_clock` 驱动定时器与动画中间态；`reduce_motion` 下 oneshot 直接末态、repeat 起始态、不再调度帧。Windows 后端不读取系统“减少动态效果”设置，需格律注入 | 高（测试时钟）；系统设置来源需自建 | `evidence/analysis/anim-probe.json` |
| Box / 布局 / 测量 / 文本塑形归属 | 通过。taffy 0.16.1（flex/grid/block）；塑形归平台（Windows=DirectWrite），断行归 GPUI（ICU LineSegmenter + `compute_wrap_boundaries`），文本测量参与布局；超宽不可断词会被中途断开 | 高 | `layout-probe.json`、`source-audit.md` §2/§8 |
| 邮件正文嵌入 | **未验证，且有直接阻断**：D3D11 渲染器忽略 `NativeViews`，Windows 后端没有原生视图挂载；GPUI 不带 HTML 渲染。需在 M3 擂台另做 WebView2 叠加或接受降级 | 高（阻断事实）/ 方案未验证 | `source-audit.md` §6 |

### 1.1 必须让 lead 知道的三件事

1. **工具链不兼容（需 lead 决策，共享文件）**：仓库根 `rust-toolchain.toml` 固定 Rust 1.99.0，而 GPUI 0.3.0 的 `gpui-macros` 使用 `str::trim_prefix_suffix`（1.99.0 上未稳定，E0658，见 `experiments/gpui/evidence/logs/03-build-smoke.log`）。本预检在实验目录内单独 pin 1.101.0（2026-12-22）并安装该工具链（`logs/04-toolchain-install.log`），构建与全部探针通过。若 M3 选定 GPUI，需要把根 `rust-toolchain.toml` 抬到 1.101.0（lead 拥有的共享文件），或长期维护 `gpui-macros` 的兼容补丁；本预检没有改根文件。
2. **圆角裁剪子内容不成立**：`elevation.md §5` 要求“内容裁剪到圆角时，背景、边框、子内容与阴影在同一几何上计算，不能出现圆角错位”。GPUI 0.3.0 的 `ContentMask` 只有矩形 `bounds`，`overflow_hidden` 只做矩形裁剪；`rounded()` 只作用于元素自身背景/边框/阴影。实测琥珀色子块方形四角会从圆角父容器漏出（`shadow.png` 右下、`shadow-c2-crop.png`）。规避方案“子内容自绘相同半径的圆角”实测有效（C3）。这是否需要改设计条款（规定子内容自担圆角）还是 M4 自建 mask，应进 M3 选型报告。
3. **邮件正文不能在 Windows 上用 GPUI 原生视图嵌入**：`gpui_renderer_d3d11` 明确 `PrimitiveBatch::NativeViews(_) => Ok(())`，Windows 后端没有 `attach_native_view` 实现，GPUI 也不渲染 HTML。可选路线：WebView2 子 HWND 叠加（自管几何/命中/DPI/层级/焦点）、HTML 离屏渲染成位图再显示（只读降级）、或早期接受部分邮件纯文本降级。本机 WebView2 Runtime 159.0.4402.78 已安装，但本轮没有做端到端原型。

## 2. 环境与版本

| 项 | 值 | 证据 |
| --- | --- | --- |
| 系统 | Windows 11 专业版 10.0.26300 build 26300 x64 | `evidence/version/environment.txt` |
| 机器 | Intel i7-11800H（16 逻辑核）/ 31.6 GiB / RTX 3050 Laptop + UHD Graphics | 同上 |
| 显示 | 1920×1080，125%（注册表 AppliedDPI=120）；测试脚本未改系统显示设置 | 同上 |
| 实验工具链 | rustc/cargo **1.101.0**（2026-12-22），实验目录 `rust-toolchain.toml` 固定 | 同上、`logs/04-toolchain-install.log` |
| 仓库工具链 | 1.99.0（根 `rust-toolchain.toml`，本分支未改） | 根文件 |
| 固定字体 | `C:/Windows/Fonts/NotoSansSC-VF.ttf`（17,773,244 bytes，SHA-256 `763146584cf0710223441356b4395e279021b0806c196614377a7a0174ae074a`） | `evidence/analysis/font-sha256.txt` |
| WebView2 Runtime | 159.0.4402.78（仅环境记录，未使用） | `evidence/version/environment.txt` |

**版本与来源核实**（2026-12-26）：

- crates.io API：`gpui` 最新版本 `0.3.0`，发布于 2026-12-09，Apache-2.0，下载量约 116 万；历史版本 0.2.2 / 0.2.1 / 0.2.0 可用。元数据快照在 `evidence/version/crates-io-gpui.json`、`crates-io-gpui-0.3.0.json` 等。
- 关键发现：`gpui 0.3.0` 的 Cargo 依赖里没有任何平台后端；必须由应用额外依赖 `gpui_platform 0.3.0`（“Selects the GPUI platform backend for the current target”）。它在 Windows 上按 cfg 选择 `gpui_platform_windows 0.3.0`（默认 features 含 `d3d11` → `gpui_renderer_d3d11 0.3.0`）。三者同为 Apache-2.0、同日发布。`gpui_platform` 依赖列表与版本元数据：`evidence/version/crates-io-gpui_platform-0.3.0.json`、`crates-io-gpui_platform_windows-0.3.0.json`、`crates-io-gpui_renderer_d3d11-0.3.0.json`。
- 精确锁定版本（`experiments/gpui/Cargo.lock`，`evidence/version/lock-packages.txt`）：`gpui 0.3.0`、`gpui-macros 0.3.0`、`gpui_platform 0.3.0`、`gpui_platform_windows 0.3.0`、`gpui_renderer_d3d11 0.3.0`、`gpui_scheduler 0.3.0`、`accesskit 0.24.1`、`accesskit_windows 0.34.0`、`taffy 0.16.1`、`icu_segmenter 2.4.0`、`windows 0.62.2`。工作区 421 个包（含 GPUI 的 test/dev 依赖集合；预检只编译其中一部分）。
- 隔离 Cargo 主目录：预检拉取依赖时，共享用户 Cargo 包缓存被另一条 lane 的 `cargo fetch` 长时间占用（日志 `01-cargo-fetch.log`/`02-cargo-fetch-platform.log` 出现 “Blocking waiting for file lock on package cache”）；为不阻塞，改用 `experiments/gpui/.cargo-home`（629 个 `.crate` 缓存）并加 `--offline`。该目录在实验 `.gitignore` 中，不入库。

## 3. 实验工作区与复现

- 位置：`experiments/gpui/`，自带 `[workspace]`（`members = ["precheck"]`），不加入根 workspace；根 `Cargo.toml`、`Cargo.lock` 一字未动（本分支 `git status` 只出现 `experiments/` 与 `docs/notes/`）。
- 关键文件：`precheck/src/bin/{probe,visual,input_probe,input_live,live_app,smoke}.rs`、`precheck/src/input_example.rs`（GPUI 示例 `examples/input.rs` 复制件，Apache-2.0，用于输入探针与人工微软拼音测试）、`scripts/{run-all,uia-inspect,collect-version}.ps1`、`README.md`。
- 一键重跑（约 60–90 秒，会短暂弹出真实窗口）：

```powershell
cd D:/Project/Liyunian-worktrees/m3-gpui-precheck/experiments/gpui
$env:CARGO_HOME = (Join-Path $PWD '.cargo-home')
pwsh -NoProfile -File scripts/run-all.ps1 -SkipBuild
```

  完整结果：**59 项 PASS，1 项预期 FAIL**（`visual-shadow.rounded_clip_cuts_child_corners`，即已知 GPUI 缺口），脚本退出码 0；见 `evidence/analysis/summary.txt` 与 `evidence/logs/run-all-console.log`。
- 分项命令：`cargo run -q --bin probe --offline -- text|anim|layout|overlay|list`；`cargo run -q --bin visual --offline -- text|shadow|overlay|list|dpi`；`cargo run -q --bin input_probe --offline`；`cargo run -q --bin input_live`（人工）。
- 重建前提：Rust 1.101.0 工具链（`rustup toolchain install 1.101.0 --profile minimal --component rustfmt --component clippy`）；Windows SDK `fxc.exe`（D3D11 着色器编译）；`C:/Windows/Fonts/NotoSansSC-VF.ttf`。首次联网取下依赖可去掉 `--offline`，或让 `CARGO_HOME` 使用默认位置。

## 4. 逐项结论与证据

### 4.1 中文排版与字体回退（通过，置信度高）

**做了什么**：用真实 Windows 平台（DirectWrite 文本系统）+ TestDispatcher 的 `TestAppContext`，调用 `WindowTextSystem::shape_line` / `shape_text`；窗口用真实平台构造（`probe text`，`evidence/analysis/text-probe.json`、日志 `10-probe-text.log`）；再用真实窗口 `render_to_image` 出图（`visual text`，`text.png`，1000×750 = 800×600 逻辑 @1.25）。

- 可用字体 135 个家族；相关 CJK 家族：Microsoft YaHei UI、Noto Sans SC、Noto Serif SC、SimSun-ExtB/ExtG、Microsoft JhengHei (UI)、Yu Gothic (UI)、Malgun Gothic。`NotoSansSC-VF.ttf` 经 `TextSystem::add_fonts` 注册后家族名解析为 `Noto Sans SC`。
- **显式回退**：`font("Segoe UI") + fallbacks ["Noto Sans SC", "Microsoft YaHei"]` 塑形 `Hello 你好，世界！` → 2 个 `ShapedRun` 区段：Latin 6 个字形归 `Segoe UI`，CJK 字形分 4 个 run 归 `Noto Sans SC`（宽度 171.543px）。证明 GPUI/DirectWrite 会按字形做字体回退，且 `Font.fallbacks` 可点名系统字体集合里的家族。
- **单字体覆盖**：`Noto Sans SC` 作为主字体时整句只归一个家族（宽度 173.600px），Latin+CJK 混排可只打包一个 CJK 字体。
- **默认字体**与**未给 fallbacks 的 Segoe UI**：系统回退仍能把中文塑形出来（分 run、字形数 6+6 等），但回退 run 的家族名在 GPUI API 里解析为 `.SystemUIFont` 或未知（`TextSystem::get_font_for_id` 只覆盖 GPUI 侧 `CachedFont::Direct`，平台回退生成的 FontId 查不到）；**不要把 `.SystemUIFont` 当作回退字族的可靠标识**。
- **主字体缺失**：`font("Definitely Missing Font XYZ")` 回退到默认栈的 `Segoe UI`，中文再走系统回退，不 panic。
- **标点/全角**：`个，格。律、理；念：测试（全角）「引号」` 共 20 个字形全部由 `Noto Sans SC` 塑形（宽度 360px，18px 字号下全角字符每个约 18px）；没有出现缺字（notdef）。
- **Emoji**：`😀🚀✅` → 3 个字形、全部归 `Segoe UI Emoji`，`is_emoji=true`，渲染为彩色（`text.png` 第 5 行）。
- **组合字符**：`e\u{301} é` → 3 个字形（e+组合音标合成一个字形；空格与 é 各一个），宽度 23.976px。
- **断行**（断行归 GPUI，见 4.10）：
  - 260px 宽的中英混排段落（16px/24px）：8 个换行边界、9 行，每行实测宽度 ≤ 260px；`URL https://…` 在 ICU 允许的断点（`/` 等）处断，不溢出；`wrapped_size = 260×216`。
  - 96px 中文标点段：5 个边界、6 行，每行 ≤ 96px；行首没有出现 `，。、；：！？）」』】` 等避头标点（行首依次为 测/标/避/号/号/叹）。
  - 140px 长英文/URL：单段超宽时被中途断开（`pneumonoultrami` / `croscopicsilicovol` / `canoconiosis`），这是 GPUI `compute_wrap_boundaries` 在无候选断点时的回退行为（类 `overflow-wrap: anywhere`），**与 CSS 默认保留长词溢出不同**；格律若要“长 URL 强制断行/省略”需在适配层显式选择，不要假设 GPUI 的默认等于某个 CSS 值。
  - `line_clamp(2)`：仅产生 1 个边界（2 行、高 48px）；第二行仍是完整剩余文本（宽 1770px）。省略/截断由 `TextElement` 的 `TextOverflow`/`line_clamp` 绘制层完成（示例 `text_wrapper.rs`），布局层不会自动裁。
- **确定性**：同一进程重复塑形结果相等；两次独立进程的整个 `text-probe.json` SHA-256 相同（`a5217d2d…`）；两次独立进程的 `text.png` SHA-256 相同（`e73df279…`）。
- **源码结论**：`generate_font_fallbacks` 只从 `system_font_collection` 取 `Font.fallbacks` 列表（`direct_write.rs:338-394`），用 `add_fonts` 注册到 `custom_font_collection` 的字体**不能**放进 `Font.fallbacks`（但可作为主字体，custom 集合先于 system 查找）。若 M2 的字体选型要自带“打包的回退字体”，GPUI 0.3.0 原生不支持，需要把回退字体安装进系统或改用单个覆盖 Latin+CJK 的打包主字体（如 Noto Sans SC）并在适配层处理缺字。

### 4.2 IME 组字 / 选区 / 剪贴板 / 撤销重做

**源码接线（确认存在）**：Windows 后端在 `events.rs:154-155` 处理 `WM_IME_STARTCOMPOSITION` / `WM_IME_COMPOSITION`；`handle_ime_composition_inner`（`events.rs:733-777`）把 `GCS_RESULTSTR` 映射成 `replace_text_in_range(None, result)`，把 `GCS_COMPSTR` 映射成 `replace_and_mark_text_in_range(None, comp, caret_pos)`；光标位置由 `EntityInputHandler::selected_text_range/bounds_for_range` 计算并用于 `ImmSetCompositionWindow`/`ImmSetCandidateWindow`（`events.rs:649-696`）；不可输入时 `ImmAssociateContextEx` 禁用 IME 并 `ImmNotifyIME(CPS_COMPLETE)`（`events.rs:698-726`）。GPUI 侧合约是 `EntityInputHandler`（`input.rs:26-80`）+ `Window::handle_input`（`window.rs:6380-6394`）+ `notify_text_input_changed/selection_changed`（`window.rs:6400-6416`），由 `ElementInputHandler` 适配（`input.rs:169-240`）。

**没有可程序化注入 IME 的测试入口**：`PlatformInput`（`interactive.rs:792-824`）不含 Ime 变体，`TestWindow::simulate_input` 不能喂组字事件。因此 `input_probe` 直接调用 `EntityInputHandler` 的组字合约（与 Windows 后端调用的是同一组合约方法）并逐步记录状态（`evidence/analysis/input-probe.json`，日志 `14-input-probe.log`）：

| 步骤 | 结果 |
| --- | --- |
| `simulate_input("abc")`（经 keystroke → 焦点输入处理器） | 内容 `abc`，选区 3..3 |
| `left left backspace` | 内容 `bc`，光标在 0 |
| `ctrl-a` / `ctrl-c` | 选区 0..2；剪贴板得到 `bc` |
| 模拟剪贴板写入 `【剪贴板中文】` 后 `ctrl-v` | 内容 `bc【剪贴板中文】`，光标 23 |
| `ctrl-a ctrl-x` | 内容空；剪贴板 `bc【剪贴板中文】` |
| `replace_and_mark_text_in_range(None, "ni", Some(2..2))`（先输入 `A`） | 内容 `Ani`，marked 范围 1..3，选区 3..3 |
| 组字更新为 `你` | 内容 `A你`，marked 1..4 |
| `replace_text_in_range(None, "你好")`（提交） | 内容 `A你好`，marked 为 None |
| 平台查询 `text_length_utf16` / `text_for_range(0..3)` | 3（UTF-16 单位）；返回 `A你好` |
| 直接 `replace_text_in_range(Some(0..0), "汉字")` | 内容 `汉字A你好`，验证中文插入与 UTF-8 控件偏移 |

- **选区/剪贴板**：官方 `examples/input.rs` 的逻辑（已复制为 `precheck/src/input_example.rs`）在真实文本系统下工作；但它使用的是 TestPlatform 的**模拟剪贴板**。Windows 真实剪贴板实现位于 `gpui_platform_windows/src/clipboard.rs`（`OpenClipboard`/`GetClipboardData`/`SetClipboardData`），本轮没有做真实剪贴板的端到端自动化（可用 `input_live` 人工验证）。鼠标拖选（`on_mouse_down/move/up`）代码在，但未程序化验证。
- **撤销/重做：不存在**。GPUI 核心没有文本编辑历史；`undo/redo` 只作为菜单枚举（`app_menu.rs:324-328`）与文档示例（`key_dispatch.rs:9-40`）出现；官方 input 示例也没有历史栈。格律文本内核必须自建：历史快照/合并规则、与 IME 组字提交的边界、与粘贴的交互都要自己定。高置信。
- **待人工项（置信度中）**：真实微软拼音组字/上屏/取消、候选窗跟随光标、组字期间 Backspace/Esc/回车行为、真实 Win32 剪贴板复制粘贴剪切、鼠标拖选。运行 `cargo run --bin input_live`（窗口标题“GPUI Input Example - 微软拼音手工预检”，自动聚焦输入框；已补 Windows `ctrl-a/c/v/x` 绑定，因为 GPUI 的 `cmd` 修饰符在 Windows 上是 Win 键）。

### 4.3 AccessKit / UI Automation（通过，置信度高；真实读屏未做）

**做法**：`live_app` 打开一个真实可见窗口（标题 `GPUI UIA Probe`），用 GPUI 的 `.role()/.aria_label()/.aria_toggled()/.aria_level()/.on_click()` 构建语义；`scripts/uia-inspect.ps1` 通过 Windows `UIAutomationClient` 找到窗口、遍历控件视图树、调用 `InvokePattern.Invoke()` 与 `TogglePattern.Toggle()`，再重读树。证据：`evidence/logs/16-uia-inspect.log`、`uia-tree-before.txt`、`uia-tree-after.txt`、`live-app-events.log`。

- UIA 树（`uia-tree-before.txt`）：`ControlType.Window` (GPUI UIA Probe) → 系统标题栏元素 + `ControlType.Pane` name=`格律 GPUI 预检活体窗口`（`Role::Application`）→ `ControlType.Text` name=`格律 GPUI 预检`（`Role::Heading`）→ `ControlType.Button` name=`Counter: 0`（`Role::Button`，支持 **InvokePattern**）→ `ControlType.Button` name=`Reset counter` → `ControlType.Button` name=`Decrement counter` → `ControlType.Button` name=`Enable feature`（`Role::Switch`，带 **ToggleState=Off**）→ `ControlType.List` name=`Tasks` → 三个 `ControlType.ListItem`（name 为 aria_label）。
- `InvokePattern.Invoke()` 后：重新查找的按钮 name 变为 `Counter: 1`（`uia-tree-after.txt`），`live-app-events.log` 追加 `click counter -> 1` → UIA 动作确实进入 GPUI 的 `on_click` 并刷新语义名称。
- `TogglePattern.Toggle()` 后：`ToggleState` 从 `Off` 变 `On`，日志 `toggle enabled -> true`。
- 源码：Windows 端用 `accesskit_windows::Adapter` 绑定 HWND（`gpui_platform_windows/src/window.rs:1109-1143`）；GPUI 处理 `ActionRequest`，未注册 `on_a11y_action` 时内置 `Click` 会在节点中心合成 MouseDown/Up，`Focus/Blur` 走焦点（`gpui-0.3.0/src/window.rs:8069-8129`）。带 `on_click` 的元素自动注册 AccessKit `Action::Click`（`div.rs:3718-3726`）。
- **限制/缺口**：
  - `TestWindow::a11y_init` 只保存回调、不暴露 `TreeUpdate`（`platform/test/window.rs:103-110, 403-405`），所以 **`TestAppContext` 下做不了语义树快照**；`engineering-foundation.md §4.4` 的“语义树快照”需要格律在 GPUI 语义构造层（自己的 API）另建，或依赖真实窗口 UIA 测试（更慢、需桌面）。
  - `Role::Heading` 在 UIA 中是 `ControlType.Text`，不是 `Header`；`Role::Application` 映射为 Pane。若验收要求严格 UIA 控件类型，需要在适配层核对 AccessKit 映射或改角色。
  - 显式 `on_a11y_action`（如 `Decrement`）没有在本次 UIA 冒烟中验证到对应 UIA pattern（普通 Button 只暴露 Invoke）；未打印 `HelpText`（`aria_description`）与 `AutomationId`；未测键盘 Tab 顺序、焦点环、Narrator 实际朗读。Narrator/读屏冒烟仍是里程碑门禁，需人工在里程碑前执行。

### 4.4 DPI / 缩放（通过，置信度高）

- 源码：GPUI 自带清单声明 `PerMonitorV2`（`gpui-0.3.0/resources/windows/gpui.manifest.xml:17-18`，`build.rs:31-45` 嵌入）；Windows 创建窗口用 `GetDpiForWindow(hwnd)/96` 得到 `scale_factor`（`gpui_platform_windows/src/window.rs:129-131`），`WM_DPICHANGED` 更新缩放并按系统建议 `RECT` `SetWindowPos`（`events.rs:877-948`）。
- **测试平台模拟**（`probe layout`，`layout-probe.json`）：`simulate_scale_factor_change(1.0/1.25/1.5/2.0)` 后 `window.scale_factor()` 等于请求值，视口逻辑尺寸保持 800×600，`#box` 逻辑尺寸保持 200×80 → GPUI 的布局与几何在逻辑像素下工作，缩放由绘制端换算。
- **真实窗口 DPI 切换**（`visual dpi`，`evidence/analysis/dpi.json`，`dpi-96.png`…`dpi-192.png`）：对真实窗口发送 `WM_DPICHANGED`（96/120/144/180/192 DPI），由 GPUI 自己的 handler 处理，然后 `render_to_image`：

| 目标 DPI | scale_factor | 逻辑视口（实测） | 图像尺寸（px） | 图像=视口×scale | 卡面内部/阴影/圆角块着色 |
| --- | --- | --- | --- | --- | --- |
| 96 | 1.0 | 782×591 | 782×591 | 是 | 通过 |
| 120 | 1.25 | 785.6×592.8 | 982×741 | 是 | 通过 |
| 144 | 1.5 | 788×594 | 1182×891 | 是 | 通过 |
| 180 | 1.875 | 790.4×582.93 | 1482×1093 | 是 | 通过 |
| 192 | 2.0 | 791×546.5 | 1582×1093 | 是 | 通过 |

  说明：本机只有 1920×1080@125% 的屏幕，DPI 提高时系统把窗口限制在屏幕内，所以逻辑视口不再是 800×600（`dpi-*.png` 里表现为可见区域变窄/变矮），但“逻辑视口×缩放=物理图像”与阴影/文字渲染在每个档位都成立；`WM_DPICHANGED` 后 GPUI 重新布局、重画，阴影与文字不是位图拉伸（源码：阴影在 shader 按 `scale_factor` 用逻辑 σ 重算，字形按 `scale_factor` 光栅化）。
- **限制**：没有做跨显示器拖动（把窗口从 100% 拖到 150% 显示器）的端到端操作（需要多显示器或改系统缩放；本机单屏）；没有测应用内“用户字号/UI 缩放”（GPUI 只有系统 DPI 的 `scale_factor` 与 rem 机制，没有全局 UiScale 钩子——应用自己乘逻辑尺寸或改 rem 大小）。

### 4.5 截图确定性（同机通过；跨机未验证）

- **Windows 出图方法**：GPUI 0.3.0 在 Windows 上没有 `VisualTestAppContext`（`app.rs:45-46` 仅 macOS），`gpui_platform::current_headless_renderer()` 在 Windows 返回 `Ok(None)`（`gpui_platform.rs:107-128`）。但 Windows 真实窗口实现了 `PlatformWindow::render_to_image`（`gpui_platform_windows/src/window.rs:1072-1078`，`test-support` feature 门控），D3D11 渲染器把 scene 画进交换链 render target 后复制到 staging 纹理读回（`directx_renderer.rs:512-588`）。`Window::render_to_image()` 是公开方法（`gpui-0.3.0/src/window.rs:3554-3556`）。因此本预检用**真实窗口 + 隐藏式离屏出图**：`visual` 打开 800×600（或 640×420 等）真实窗口、通过 `render_to_image` 读回图像，约 1 秒后退出；不需要屏幕截图，不受窗口遮挡影响。
- **固定条件**：固定字体（NotoSansSC-VF.ttf，SHA-256 记录）、固定字号/行高、固定窗口逻辑尺寸、固定测试缩放 125%（本机显示设置，未改）、不依赖真实网络/用户配置。
- **结果**（`evidence/analysis/determinism.txt`）：
  - `text-probe.json`：两次独立进程 SHA-256 均为 `a5217d2d17c2f3eaaac2db71941c69a37333c585c30b5f89291ca2fa268a03bf`（相等）。
  - `text.png`（1000×750）：两次均为 `e73df27990be25aa1d9ce634e9f4726680568c31e78c7b25e37ddbcb6df98704`。
  - `shadow.png`（1000×750）：两次均为 `d4a5de18bc8dba8584bbaa01db50d1e987d1d816f275edcca287deee46cb37ae`。
  - 说明：第一次跑全套时 `text-probe.json` 两次不一致，定位为 `resolved_names` 用 `HashMap` 序列化导致键序随机；改成 `BTreeMap` 后一致（这也是一个可复用的确定性教训：测试 JSON 里不要直接序列化 HashMap）。
- **限制与风险**：① 只验证了同一台机器、同一 DPI(125%)、同一 GPU/驱动下的确定性；Windows 上 DirectWrite 的子像素/灰度渲染模式取决于系统设置（`recommended_rendering_mode` 读取系统 subpixel 开关），跨机器/ClearType 设置可能产生像素差，`engineering-foundation.md §3` 要求的“固定测试镜像/容差或统一参考渲染器”仍未定，M3/M4 需定容差。② 固定字体目前是**系统字体文件**（未入仓）；M2 字体线选定字体后要放进仓库并作为主字体加载，才能让别的机器复现。③ `render_to_image` 依赖 `test-support` feature 编译 gpui/平台 crate；生产构建是否允许带该 feature（会有调试记录与额外依赖）或截图用单独测试构建，需要 M3/M4 决策。④ `visual` 会真实开窗（约 1 秒），CI 需要有交互桌面；`windows-manifest` 默认带上，Windows CI 环境要允许窗口创建。

### 4.6 圆角裁剪下多层模糊阴影（部分通过；圆角裁剪子内容是缺口）

**做法**：`visual shadow` 真实窗口渲染 800×600 画布（`evidence/screenshots/shadow.png`、`shadow.json`、`shadow-c1-crop.png`、`shadow-c2-crop.png`），按逻辑坐标采样像素并断言：

| 检查 | 实测（物理像素 RGBA） | 结果 |
| --- | --- | --- |
| A（两层阴影：接触 0/1/σ1.5/α.12 + 环境 0/6/σ10/spread −1/α.10）内部 | (255,255,255) | 白面正确 |
| A 下方 4px（距边框） | (226,228,231) | 阴影可见且在画布 (240,242,245) 上变暗 |
| A 下方 8px vs A2（仅接触层）下方 8px | (234,236,239) vs (240,242,245) | 多层阴影在 8px 处仍明显、单层已回到底色 |
| A 下方 72px | (240,242,245) | 阴影渐隐回画布 |
| B 左侧 6px（正 spread 8、σ8、α.25） | (201,203,206) | spread 阴影外向扩张 |
| A 圆角外 (58,42) / 圆角内 (70,54) | (231,233,236) vs (255,255,255) | 自身盒圆角正确，阴影尊重圆角 |
| C1 内：子块（蓝）右侧 10px、仍在父容器内 | (234,234,234) | 子块阴影在父容器内可见 |
| C1 外：父容器右边缘外 8px | (240,242,245) | 子块阴影被 `overflow_hidden` 父容器**裁剪**，不泄露 |
| **C2：24px 圆角 `overflow_hidden` 父容器 + 填满的琥珀色子块，圆角外 (343,283)** | **(245,158,11) 琥珀色** | **失败：子内容没有被圆角裁剪，方形角漏出** |
| C2 中心 | (245,158,11) | 子块可见 |
| C3（规避：子块自己也 `.rounded(px(24.))`）圆角外 / 中心 | (240,242,245) / (245,158,11) | 规避有效，无漏色 |

- **原因（源码）**：`ContentMask` 只有 `bounds`（`window.rs:2839-2855`），`Style::overflow_mask` 只做矩形（且有 border 时内缩 border 宽度，`style.rs:638-685`），D3D11 的 `clip_to_mask` 是矩形裁剪；`rounded()` 只影响元素自身背景/边框/阴影的绘制。所以 GPUI 0.3.0 不能把“圆角”带进裁剪遮罩（`elevation.md §5` 的“内容裁剪到圆角时……不能圆角错位”不成立）。
- **阴影参数映射**：D3D11 shader 的 `prepare_blurred_rounded_rect(..., float sigma)` 直接用 `shadow.blur_radius` 作为 `sigma`（`shaders.hlsl:913-916, 977`）→ `BoxShadow::blur_radius(px(s))` 对应 `elevation.md` 的 `blur`（高斯标准差 σ），**不需要** CSS `box-shadow` 的“blur radius = 2σ”换算。`BoxShadow` 支持 `spread_radius`（正/负都可用；本轮只对正 spread 做了像素验证）与 `inset()`（v0 不需要内阴影，但 GPUI 有）。阴影作为绘制原语不影响 taffy 布局：`shadow` 不改变 `div` 的布局尺寸（阴影绘制在 border box 外，本轮的像素证据与盒边界断言一致）；命中测试仍以元素 bounds 为准（源码上 hitbox 来自 bounds，未单独做阴影区命中测试）。
- **给 M4 的建议**：elevation 的阴影本身可以按 `ShadowLayer{offset_x, offset_y, blur=σ, spread, color}` 直接映射 `BoxShadow`；但“圆角裁剪子内容”需要二选一：① 设计条款改为“内容自担圆角”（子内容自己 `rounded()` 相同半径，C3 实测可行；需要组件约定/适配层帮助）；② M4 在适配层自建圆角遮罩（GPUI 0.3.0 没有公开的 mask 原语，成本高或需 fork/补丁）。这应进 M3 选型报告的已知短板。

### 4.7 浮层（通过，几何+截图；焦点/关闭语义需自建）

- **几何探针**（`probe overlay`，`evidence/analysis/overlay-probe.json`）：800×600 窗口，父容器 `#clip` (40,40,500,120) `overflow_hidden`；触发块 `#trigger` (71,111,160,36)；`deferred(anchored().anchor(TopLeft).position(30,120).snap_to_window_with_margin(8).child(260×180 popover)).with_priority(1)`；下方 `#under` (40,180,500,60) 覆盖层。测得 `popover` = (30,120,260,180)，底边 300 > `clip` 底边 160 → **布局上超出被裁剪父容器**；`popover-snap` 位于 (532,412,260,180) = (800−8−260, 600−8−180) → **自动吸附到窗口 8px 边距**。
- **截图**（`visual overlay`，`overlay.png`）：浮层完整浮在 `overflow_hidden` 父容器之外并盖在下方黄/蓝条纹之上（采样：浮层压住条纹处为白色 255,255,255；浮层旁边条纹仍可见 (191,219,254)；父容器背景 (238,242,247)）。
- **机制**：`deferred` 把绘制推迟到所有祖先之后（`deferred.rs:6-29`，priority 越大越靠上），绘制时不受父级 `with_content_mask` 约束；`anchored` 提供 `position`（窗口坐标）、`attach(target, corner)`（贴到目标，越界翻转，适合菜单在按钮下方/上方切换）、`snap_to_window(_with_margin)`（`anchored.rs:37-104`）。
- **需要格律自建的部分**：焦点陷阱与归还、Esc 关闭、点击外部关闭（GPUI 只有 `on_mouse_down_out` 等事件钩子，示例 popover.rs 用它手动实现；没有声明式 dismiss/焦点恢复）、模态 scrim/inert、多浮层 z 序的语义 token（GPUI 只有 deferred priority 数值；可映射 layer token）、跨多个 deferred 的焦点循环。浮层仍在同一个 OS 窗口内（不是独立原生窗口），所以“浮层不能被普通容器裁剪”成立，但“浮层超出主窗口边界”不成立（会被窗口边界约束/吸附）。

### 4.8 滚动与虚拟化（`uniform_list` 通过；可变高度未实测）

- `probe list`（`evidence/analysis/list-probe.json`）：`uniform_list("rows", 10_000, …)` 高 260px、行高 28px。顶部处理器调用 3 次，渲染范围 `[0,1)`、`[0,1)`、`[0,10)`（共 12 项次；稳定帧只构造 `[0,10)` 共 10 项），**远小于 10,000**；`handle.scroll_to_item(9000, ScrollStrategy::Top)` 后新范围 `[9000,9010)`，包含目标 9000。
- `visual list`（`list.json`、`list-top.png`、`list-scrolled.png`）：顶部显示“第 1 条…”；滚到第 9000 项后显示“第 9001 条…”（0 基下标 9000）。
- **可变高度**：`list(ListState, render_item)` + `ListDelegate` 存在于 `gpui-0.3.0/src/elements/list.rs`（`ListState::new(item_count, alignment, overdraw)` 第 310 行；`elements/list.rs:23` 的 `list` 函数）；本轮没有做可变高度 delegate 的实测，M3 若需要可变高度虚拟列表应先补测。
- **Gelv 契约相关**：GPUI 只虚拟化元素构造；滚出屏幕再回来时“焦点、选区、状态不丢”不是自动的——状态必须放在 Entity/ViewModel 里，列表项只读状态（与 GPUI 一般的调用侧纪律一致）；焦点滚入视野、稳定 item key、可变高度滚动定位需在适配层/`ListDelegate` 上补。截图/探针对焦点恢复没有覆盖。

### 4.9 可注入时钟与减少动态效果（通过；系统来源需自建）

- **时钟**（`probe anim`，`evidence/analysis/anim-probe.json`）：`TestDispatcher::advance_clock` 驱动：500ms 定时器在 0ms/300ms 未触发、500ms 触发；1s oneshot 动画在模拟 250ms/750ms/1150ms 时 animator 收到的 delta 依次为 0.0、0.25、0.75、1.0；不需要 sleep 真实时间。实现依据：`TestAppContext`/`VisualTestContext` 的 `advance_clock`、`executor()`、`window.simulate_next_frame(cx)`（`window.rs:3404`）、`Animation::with_animation`（`elements/animation.rs:15-131`）。
- **减少动态效果**：`cx.set_reduce_motion(true)` 后，oneshot 动画初次渲染直接 delta=1.0（末态）且 `simulate_next_frame` 返回 0（不再调度帧）；repeat 动画初次 delta=0.0（起始态）且无帧调度。实现：`App::reduce_motion/set_reduce_motion`（`app.rs:1518-1529`）、`animation.rs:89-95, 326, 433`（img/svg 动画也尊重）。
- **Windows 系统设置来源不在 GPUI 里**：Windows 后端 grep 不到 `reduce_motion`/`AnimationsEnabled`/`set_reduce_motion`；`UISettings` 只用于 `AutoHideScrollBars()`（`platform.rs:1758-1762`）与系统色。格律要在 M4 自己查询系统“显示动画”设置（`UISettings.AnimationsEnabled` 或 `SystemParametersInfo(SPI_GETCLIENTAREAANIMATION)`）并调用 `cx.set_reduce_motion(...)`，测试时用注入的 `TestDispatcher` 时钟 + `set_reduce_motion`。
- 生产时钟没有独立“Clock trait”：真实应用用 `BackgroundExecutor::timer`/系统时间；测试注入点是 `TestAppContext`/`TestDispatcher`，或格律自己把时长/时钟包装成可注入接口（在适配层做过渡运行器时建立）。

### 4.10 Box / 布局 / 测量 / 文本塑形与断行归属（通过）

**归属结论（给 M4）**：
- **盒布局**：taffy 0.16.1（`gpui-0.3.0/Cargo.toml.orig` 启用 flexbox/grid/block_layout/taffy_tree；`src/taffy.rs` 做 Style→taffy 映射）。GPUI 的 `Styled` 是类似 Tailwind 的 builder，映射成 taffy flex/grid。
- **文本塑形**：归平台文本系统 `PlatformTextSystem::layout_line`；Windows 是 DirectWrite（`IDWriteTextLayout`，`direct_write.rs:464-686`）。GPUI 不做 glyph shaping，只做 FontId/FontRun 分组、字宽缓存、缓存换行布局。
- **断行**：归 GPUI：`icu_segmenter::LineSegmenter::new_for_non_complex_scripts`（`line_wrapper.rs:516`）给断点机会，`LineLayout::compute_wrap_boundaries`（`line_layout.rs:373-468`）按测量宽度决定边界；`shape_text` 按 `\n` 切段后调用它；`TextElement` 负责把边界画成多行、加省略/截断。
- **测量**：`WindowTextSystem` 的 `shape_line/width/ascent/descent` 与 `LineLayout` 供布局使用；文本元素把塑形后的尺寸报给 taffy（例：200px 宽段落高 168px = 7 行 × 24px，与 `shape_text` 的 `wrap_boundaries+1` 完全一致；hug 文本宽 98.0px vs `shape_line` 97.968px，容差 0.5 内）。

**布局探针结果**（`probe layout`，`evidence/analysis/layout-probe.json`，全部 9 项断言 PASS；1.0/1.25/1.5/2.0 缩放模拟均 `scale_applied=true` & `logical_box_unchanged=true`）：

| 断言 | 实测 |
| --- | --- |
| `#box` 200×80 | (0,0,200,80) |
| padding 12 + border 1 的内容盒内缩 | `#box-content` (13,13,174,54) = 200−2×13 × 80−2×13 |
| row 300 宽、gap 10、a=60、c=80、b=`flex_1` | a (0,80,60,40)，b (70,80,140,40)，c (220,80,80,40) |
| hug 内容（`flex` + `p_8` + 子 100×30 + 子 20×20） | 136×46 |
| `w(200).min_w(240)` / `w(200).max_w(120)` | 240 / 120 |
| grid 3 列 320 宽 gap 8 | 列宽 101.5 / 101 / 101.5，x=0/109.5/218.5，行 y 间隔 28 |
| 文本参与布局 | `txt-wrap` 200×168（7 行×24），`txt-hug` 98×24 |

- 与工程测试相关的观察：① flex-col 父级默认 `align-items: stretch`，要测 hug 必须 `items_start()`（否则子项被拉满，踩坑一次）；② grid 等分列会出现 0.5px 级的分配差（101.5/101/101.5），几何断言用容差或整数可分量；③ `debug_selector`/`debug_bounds` 只在 debug + `test-support` 生效（`div.rs:901-924`），并且 `VisualTestContext::debug_bounds`（TestPlatform）可用，但真实平台出的 `VisualTestAppContext` 在 Windows 不存在——本预检用 `TestAppContext::build_with_text_system` 注入真实 DirectWrite 文本系统 + TestPlatform 做几何探针，用真实窗口出图做视觉探针，两条路径互补。

### 4.11 邮件正文嵌入（未验证；有直接阻断，需 M3 擂台单列）

- **事实**：GPUI 0.3.0 有 `NativeView`/`PaintNativeView` 概念（`platform.rs` 的 `attach_native_view` 等在 `Platform` trait 上），但 D3D11 渲染器明确忽略原生视图批次（`directx_renderer.rs:490-491`：“Native views are only composited on macOS.”），且 `gpui_platform_windows` 没有实现 `attach_native_view`（grep 0 命中）。GPUI 自身不包含 HTML/CSS 引擎或 WebView。→ 在 Windows 上不能指望 GPUI 把 WebView2 作为原生视图嵌进场景。
- **可选计划（供 M3/M4 决策，均未在本轮验证）**：
  1. **WebView2 子 HWND 叠加**：本机有 WebView2 Runtime 159.0.4402.78；自建一个与 GPUI 窗口同级的子窗口/分层窗口贴到邮件正文的矩形上，负责位置/大小/DPI 同步、命中测试、浮层 z 序、焦点与滚动协调。成本高，且需要处理 GPUI 浮层在 WebView2 之上/之下（原生子窗口通常盖在 GPU 内容之上，浮层需要额外处理，例如把 WebView2 放进独立窗口或使用 VisualHosting 的受限合成）。
  2. **HTML 离屏渲染成位图**：用外部 HTML 引擎（如 WebView2 截图/Blitz 等）渲染成 `RgbaImage`，在 GPUI 里当图片/多段图片显示。只读邮件正文可行（分块、按页），但选择、链接、动态高度、无障碍和缩放重排变差；工程化风险转到“外部 HTML 引擎 + 截图服务”。
  3. **早期降级**：先接受部分/全部邮件以纯文本或受限富文本显示，明确写入产品限制，等业务期再解决。
  建议：M3 选型报告把这条列为“GPUI 在 Windows 上的已知短板”，若选 GPUI 则把 WebView2 方案 1/2 作为一个带时间盒的原型项或明确降级策略；不要等到邮件阅读器开发时再第一次验证。

## 5. 给 M3 / M4 的交接事实

- **依赖注入与适配层**：`gpui` + `gpui_platform`（+ 平台后端 crate）是底座边界；`Platform` trait 是平台注入点（输入/剪贴板/文本/显示/无障碍），但 `gpui` 的 API 大量直接暴露在 `Window`/`App`/元素 builder 上，M4 必须用自己的类型封口（不得在公共 API 导出 GPUI 类型）。`gpui_platform` 的 `application()`/`headless()` 是入口。
- **文本输入内核归属**：GPUI 不提供可复用 TextField；官方 `examples/input.rs` 是 ~900 行的参考实现（本实验复制到 `input_example.rs`），覆盖光标、UTF-16 选区、grapheme 边界、鼠标选区、IME 合约、剪贴板 action，但**没有撤销/重做、没有多行/段落布局、没有拼写/输入法偏好之外的编辑命令**。格律需要在它之上自建共享输入内核；`EntityInputHandler` + `Element` + `ElementInputHandler` + `Window::handle_input/notify_*` 是必须实现的底座合约。
- **无障碍桥**：Windows 由 `accesskit_windows` 原生桥接，GPUI 的 `.role/.aria_*` 可用；但语义树快照测试不能在 `TestPlatform` 下做（无 TreeUpdate 回调），要么在格律自己的语义层做导出，要么用真实窗口的 UIA 测试。Heading 映射、AutomationId、HelpText、键盘焦点顺序、Narrator 冒烟需要 M5 门禁补。
- **UiScale 来源**：系统按显示器 DPI 通过 `Window::scale_factor()` 暴露，GPUI 在 `WM_DPICHANGED` 时重布局重绘；没有内置应用级 UI 缩放（100–200% 用户缩放）或 `set_scale_factor` 钩子——格律的 UiScale 层要自己把逻辑尺寸/token 度量乘以用户缩放（或改 rem/根字号）并重建布局；测试平台可用 `simulate_scale_factor_change`。
- **时钟与减少动态效果**：测试用 `TestDispatcher`/`advance_clock`/`simulate_next_frame`；生产没有可注入的 Clock trait（`BackgroundExecutor::timer` 走真实时间），格律的动效运行器需要在适配层自建时钟接口，或不依赖 GPUI 动画而用自己的过渡运行器；减少动态效果由格律从系统设置读取并注入 `App::set_reduce_motion`。
- **截图环境**：Windows 上只能走真实窗口 + `Window::render_to_image()`（需 `test-support` feature）或系统屏幕捕获；`VisualTestAppContext` 仅 macOS、headless renderer 工厂 Windows 返回 None。要固定镜像/GPU/驱动/ClearType 并定义容差（本预检只证明同机确定性）。
- **性能**：本轮未测（不在预检任务里）；M3 擂台按 `ui-foundation.md §6` 测冷/热启动、内存、输入延迟、10,000 项列表与长中文/邮件正文场景。

## 6. 阻塞项、共享文件与待人工项

### 6.1 需要 lead 决策 / 共享文件

1. **工具链**：根 `rust-toolchain.toml` 1.99.0 无法编译 GPUI 0.3.0（E0658）；本预检在 `experiments/gpui/rust-toolchain.toml` 固定 1.101.0 并在机器上安装了 1.101.0 工具链（`logs/04-toolchain-install.log`）。若 M3 选 GPUI，lead 需决定把根固定工具链抬到 1.101.0（会改变仓库所有 crate 的编译器版本）或要求 GPUI 适配补丁；本分支未改根文件。
2. **M2 字体打包**：本预检固定字体用系统自带 `NotoSansSC-VF.ttf`（SHA-256 已记录），未入仓；`assets/fonts` 由字体线（M2）选定后，M4 的确定性截图环境应使用仓库内打包字体，并确认字体许可证允许随仓库分发（Noto Sans SC 为 OFL）。
3. **圆角裁剪设计条款**：GPUI 0.3.0 不按圆角裁剪子内容；`elevation.md §5` 的对应条目不成立（除非适配层/组件约定子内容自绘圆角或自建 mask）。需产品/设计侧确认是改设计表述（子内容自担圆角）还是接受适配层成本；M3 选型报告要记。
4. **邮件正文嵌入**：Windows 原生视图不可用；M3 需排时间盒验证 WebView2 叠加/离屏渲染或明确降级，不要延后到邮件阅读器开发。

### 6.2 待人工验证（不在自动化证据内）

| 项 | 命令/方式 | 当前置信度 |
| --- | --- | --- |
| 真实微软拼音组字/上屏/取消、候选窗跟随、组字中按键 | `cargo run --bin input_live`，聚焦输入框，切到微软拼音输入 `nihao` 等；观察组字下划线、候选窗位置、上屏结果 | 中（源码接线 + 合约测试通过；无真实 IME 端到端） |
| 真实 Win32 剪贴板复制/粘贴/剪切 | `input_live` 里选中文本后 Ctrl+C/V/X，再粘到别的程序验证 | 中（官方示例逻辑 + 模拟剪贴板通过；真实剪贴板实现未端到端） |
| 鼠标拖选 / 点击移动光标 | `input_live` 手工操作 | 低–中（代码在，未自动化） |
| Narrator/读屏真实朗读与键盘到达 | `cargo run --bin live_app -- 120`，开 Narrator 用 Tab/Enter/Space 操作按钮、开关、列表 | 中（UIA 树与 Invoke/Toggle 通过；无读屏人工） |
| 跨显示器/跨 DPI 拖动（100%↔150%） | 有多显示器或改系统缩放后拖窗口；或接受本轮 `WM_DPICHANGED` 模拟 | 中（单屏实时 DPI 切换 + 测试平台模拟通过） |
| 跨机器/GPU 截图差异 | 在另一台 Windows 机器重复 `scripts/run-all.ps1`，比较 `text.png`/`shadow.png` 哈希与像素容差 | 低–中（仅同机验证） |
| WebView2 叠加/邮件正文原型 | 需 M3 另开实验（本轮未做） | 未验证 |

## 7. 证据索引

- **版本/环境**：`experiments/gpui/evidence/version/`（`environment.txt`、`lock-packages.txt`、`cargo-lock.sha256`、`cargo-tree-depth1.txt`、`crates-io-*.json`）；`experiments/gpui/evidence/analysis/font-sha256.txt`。
- **运行摘要**：`experiments/gpui/evidence/analysis/summary.txt`（PASS 59 / 预期 FAIL 1）、`determinism.txt`、`logs/run-all-console.log`。
- **文字**：`text-probe.json`、`logs/10-probe-text.log`、`screenshots/text.png`、`text.run1.png`。
- **输入**：`input-probe.json`、`logs/14-input-probe.log`、`precheck/src/input_example.rs`、`precheck/src/bin/input_live.rs`、`input_probe.rs`。
- **无障碍**：`logs/16-uia-inspect.log`、`logs/uia-tree-before.txt`、`logs/uia-tree-after.txt`、`logs/live-app-events.log`、`precheck/src/bin/live_app.rs`、`scripts/uia-inspect.ps1`。
- **DPI**：`analysis/dpi.json`、`screenshots/dpi-96.png`…`dpi-192.png`、`logs/13-visual-dpi.log`。
- **阴影**：`analysis/shadow.json`（样本与断言）、`screenshots/shadow.png`、`shadow.run1.png`、`shadow-c1-crop.png`、`shadow-c2-crop.png`。
- **浮层**：`analysis/overlay-probe.json`、`analysis/overlay.json`、`screenshots/overlay.png`。
- **虚拟列表**：`analysis/list-probe.json`、`analysis/list.json`、`screenshots/list-top.png`、`list-scrolled.png`。
- **时钟/动效**：`analysis/anim-probe.json`、`logs/11-probe-anim.log`。
- **布局/测量**：`analysis/layout-probe.json`、`logs/12-probe-layout.log`。
- **源码核查**：`analysis/source-audit.md`（关键文件与行号，均来自发布包源码）。
- **构建/工具链日志**：`logs/01-cargo-fetch.log`、`02-cargo-fetch-platform.log`、`03-build-smoke.log`（1.99.0 失败）、`04-toolchain-install.log`、`05-build-smoke-1.101.log`、`07-build-probe.log`、`08-build-visual.log`、`09-build-input.log`、`15-build-live-app.log`。

## 8. 遗留项与风险

- 失败项只有 `visual-shadow.rounded_clip_cuts_child_corners`（GPUI 缺口，已在 4.6/1.1 记录），其余 59 项预期检查全部通过；脚本在已知缺口存在时仍以 0 退出（只有出现**未预期**失败才非零退出）。
- 真实 IME、真实剪贴板、Narrator、鼠标选区、跨显示器拖动、跨机器截图是人工/后续项；M3 擂台应把其中的关键项（至少微软拼音、Narrator、WebView2 原型、跨机器容差）纳入决策证据。
- 本轮不测性能（启动、内存、输入延迟、10,000 项列表与长文本的帧时间）；M3 按设计文档测。
- 如果 M3 不选 GPUI，本实验工作区作为选型证据保留在 `experiments/gpui/`，不并入产品代码；工具链 1.101.0 与 `.cargo-home`（未入库）不影响 main。

