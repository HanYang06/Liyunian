# GPUI 0.3.0 M3 擂台（arena）记录

> 过程记录，2026-12-26。属于 M3 底座选型中 GPUI 一侧的模拟页面擂台（任务板 `task-15`，Timeline `tree-d6410adbbe657be9`，分支 `task/m3-gpui-arena`）。范围是一次性选型原型：真实 token 核 + 真实主题 + 模拟页面，不进入产品架构。分支已合并 main 的 `ea79351`（含 iced 预检与字体角色 `25b2a2f`：`themes/base.css` 64 条声明、`font.ui` / `font.mono` / `font.emoji` 真实 FontStack 与 `assets/fonts/` 字体资产）。
> 关联设计条款：[ui-foundation.md §6–§7](../../design/liyunian-gelv/ui-foundation.md)、[2026-12-26-gpui-precheck.md](2026-12-26-gpui-precheck.md)、[2026-12-26-font-selection.md](2026-12-26-font-selection.md)。

## 1. 结论摘要

**总体判断：GPUI 0.3.0 能撑起格律的模拟页面——真实 `gelv-token` + 真实 `themes/` 加载与 `type.*` 引用解析全部通过，四套 profile、100–200% 应用级缩放、一万行列表、命令面板/模态/Toast、键盘与 UIA 冒烟都跑通；但字体有硬伤：打包字体只能作主字体、不能作回退；`font.emoji` 的 Noto Color Emoji（CBDT/CBLC）在 GPUI 0.3.0 的 DirectWrite 路径下一个字形也画不出来；emoji 没有呈现路由，`❤️` 等被 Inter 单色吃掉。若选 GPUI，M4 必须把“换 COLR 彩色字体或适配 CBDT + 显式 emoji 路由 + 字体回退适配”记入成本。**

| 项目 | 结果 | 关键证据 |
| --- | --- | --- |
| Token 系统冒烟 | PASS（`tokens.json` 9 项 + 2 项像素/几何检查）。CSS / JSON / TOML 标量等价；四 profile 用真实 `font.*` 完整 prepare；覆盖顺序、缺失 token、缺失引用目标、类型不符、JSON 类型错均被拒绝；override 恰好改 4 个 token；light / dark 39 个颜色 token 全部不同 | `evidence/arena/analysis/tokens.json` |
| 模拟页面 | 四 profile、100/125/150/200% 应用级缩放、三档响应式布局（1024 / 640dp 断点）、14 张截图；真实主题切换、override 传播、命令面板、删除确认模态、Toast 全部可用 | `evidence/arena/screenshots/`、`summary.txt` |
| 启动到首帧 | 3 次独立进程 `[981.14, 948.58, 954.48]` ms，平均 **961.4 ms**（进程入口 → 首次 `on_next_frame`；debug 构建、未清文件缓存，非严格冷启动） | `analysis/startup-summary.json` |
| 输入延迟 / 帧节拍 | 40 次合成按键 dispatch → 下一帧回调平均 **6.86 ms**（p50 7.34 / p95 9.98 / max 10.29），并已确认按键进入 TextInput（输入框长度 0→1→0）；连续刷新帧节拍平均 **16.68 ms**（p95 17.47，≈60Hz vsync） | `analysis/bench.json` |
| 滚动与虚拟列表 | 48 步滚动（每步 −90px）dispatch → 帧回调平均 **7.72 ms**（p95 14.01）；48 步共重建 663 行、**13.81 行/帧**；跳到第 9000 项只新建 **13 行**、延迟 1.15 ms、选中态 9000 | `analysis/bench.json`、`shot.*.json` |
| 内存（debug 构建） | idle：WorkingSet 176.3→**174.0 MB**，Private 205.5→**202.5 MB**，CPU 0.64 s/8 s；heavy（第 9000 项持续滚动重绘）：WS 177.6→**172.4 MB**，Private 208.3→**202.2 MB**，CPU **4.44 s/8 s**（约 0.55 核）。内存不随重负载增长 | `analysis/memory-{idle,heavy}.json` |
| 截图确定性 | 两次独立进程的 `light-100.png` 逐像素 **diff 0**（1,600,000 px） | `analysis/diff-determinism.json` |
| 主题切换 / override 传播 | light vs dark 1,599,856 px 不同（ratio 0.99991）；override 改 `color.accent.default` / `color.accent.hover` / `space.5` / `radius.4` 后 **251,435 px** 变化（15.71%），快照里恰为这 4 个 token 变化，`text.onaccent` 不跟随（引用的是固定 `accent.onaccent`） | `analysis/diff-*.json`、`tokens.json` |
| 字体注册表与字重 | ID 16 分组成立：`Inter Medium` 等旧式家族名不存在；Inter / Noto Sans SC 400/500/600 的 advance 宽度与 `H` 轮廓不同；JetBrains Mono 等宽 advance 恒为 182.4，但 `H` 轮廓包围盒 6.624/6.752/6.880 不同 → 静态字重真实匹配 | `analysis/fonts.json` |
| 中文排版 | `font.ui` 链（Inter 主字体 + Noto 回退列表）塑形中文：中文与全角标点命中 **Noto Sans SC**、ASCII 命中 Inter，缺字 0；回退字重跟随请求（400/500/600 的「理」轮廓高 16.82/17.04/17.16）。回退命中的是**系统字体集合**里的 Noto Sans SC，不是打包的静态 Noto Sans SC | `fonts.json` 的 `cjk_checks` / `cjk_weight_probe` |
| Emoji 回退与 `font.emoji` | `font.ui` 链里打包的 Noto 回退一个也没被用上（DirectWrite fallback 只查系统集合），实际落到系统 `Segoe UI Symbol` / `Segoe UI Emoji`；`❤️` 等被 Inter 单色字形吃掉、只有 🧑‍💻 是彩色（COLR）。`font.emoji` 链（主字体 Noto Color Emoji，CBDT）塑形正常、无缺字，但页面上**标签右侧墨迹为 0**——一个字形都没画出来；`font.ui` 行墨迹 3343 px、彩色实心块 1 个（62 px，🧑‍💻） | `fonts.json`、`emoji-pixels.json`、`screenshots/emoji-band-zoom.png` |
| UIA 语义树冒烟 | 21 项全 PASS。列表、列表项（含 selected=True）、按钮、Edit、Group、Pane 可见；命令面板与删除确认模态在 UIA 树里是顶层 `Window`；事件日志确认 `palette_opened/closed`、`command_executed:切换主题：暗色`、`profile_changed:dark scale:1`、`modal_opened/closed`。**静态文本节点不暴露**（收件箱标题、邮件正文等读不到） | `evidence/arena/uia-tree*.txt`、`uia-summary.txt`、`events.log` |
| 邮件正文嵌入 | 原生嵌入不可用（预检结论：Windows D3D11 渲染器忽略 `NativeViews`）；模拟页面降级为 GPUI 原生文本渲染（段落、引用块、code 块、长 URL 折行、emoji 行），未做 WebView2 叠加原型 | 见 §4.8 |
| 撤销 / 重做 | GPUI 不提供，arena 输入框（官方 input 示例改写）没有历史栈；需格律文本内核自建 | `arena/input.rs`、预检记录 §4.2 |

### 1.1 需要 lead 知道的四件事

1. **`font.emoji` 在 GPUI 0.3.0 下是“塑形有字形、光栅化没墨迹”**：Noto Color Emoji（CBDT/CBLC + 空 `glyf` 轮廓）被 GPUI 标成 `is_emoji=true`，但 `color_layers` 只请求 `DWRITE_GLYPH_IMAGE_FORMATS_COLR`，取不到彩色层就回退单色轮廓（空）→ `raster_bounds` 为空 → `rasterize_glyph` 以 “glyph bounds are empty” 退出。`light-100.png` 上该行标签右侧 0 个非背景像素。这不是主题或代码写错，是底座限制。
2. **打包字体作为回退链无效，emoji 呈现跨机器不可控**：DirectWrite 的 `generate_font_fallbacks` 只查 `system_font_collection`，`add_fonts` 进的 `custom_font_collection` 只能命中 primary。`font.ui` 链的 emoji 实际用系统 `Segoe UI Symbol` / `Segoe UI Emoji`，且没有 `Emoji_Presentation` / VS16 / ZWJ 优先路由（`❤️`/`⚠️`/`☀️` 被 Inter 单色字形吃掉，1️⃣ 拆成 `1` + 键帽，👨‍👩‍👧‍👦 用 7 个单色字形，只有 🧑‍💻 命中彩色）。换一台没装 Segoe UI Emoji 的机器、或想用打包的 Noto 回退，都不会按主题的 FontStack 走。
3. **可用的部分数字健康，但都是 debug 构建 + 合成事件 + 本机 125% 显示**：输入到下一帧 6.9 ms 量级、60Hz 帧节拍、虚拟列表 13 行/帧、跳转只建 13 行、内存 ~174 MB WS（含约 42 MB 打包字体与 D3D11 设备）。没有 release 对比、没有真实键盘/鼠标硬件输入、没有跨机截图容差。
4. **页面侧自建成本要按“组件库为零”算**：按钮（4 变体）、列表行、邮件卡、输入框、命令面板、模态、Toast、焦点陷阱与归还、主题切换标签全部手写；`page.rs` 1809 行（64 KB）+ `input.rs` 783 行（25 KB），但没有任何原始颜色/字号/间距被写进页面——样式全部经 token 句柄，数值只来自真实主题。UIA 只暴露带 role/aria_label 的节点，静态文本不可读，读屏需要逐个显式标注或适配层。

## 2. 环境、版本与主题来源

- 基线：`main` = `ea79351`（合并 `task/m3-iced-precheck`）；本分支 `task/m3-gpui-arena` 已 `git merge main`（不 rebase / squash）。
- 实验工作区：`experiments/gpui/`，自带 `[workspace]`；`experiments/gpui/rust-toolchain.toml` 固定 Rust **1.101.0**（仓库根 1.99.0 编不了 `gpui-macros 0.3.0`）；`precheck/Cargo.toml` 只新增 `gelv-token = { path = "../../../gelv/token" }`。
- 底座版本：`gpui 0.3.0`、`gpui_platform = "=0.3.0"`（拉入 `gpui_platform_windows 0.3.0`、`gpui_renderer_d3d11 0.3.0`），均 crates.io、`experiments/gpui/Cargo.lock` 固定。
- 本机：Windows 11、显示缩放 125%（1280×800 逻辑窗口的离屏截图是 **1600×1000** 物理像素，`scale_factor=1.25`）、单机同一 GPU 驱动。
- 主题来源：仓库真实 `themes/base.css`（64 条声明，含 `--font-ui` / `--font-mono` / `--font-emoji` 三个真实 FontStack）+ `themes/{light,dark,light-high,dark-high}.css`，通过 `SourceToken::css_file` 挂载，再按需叠一份 arena 的 override 源；**没有 inline 字体夹具**。字体从 `assets/fonts/` 的 13 个静态 TTF 用 `cx.text_system().add_fonts` 注册（Inter / Noto Sans SC / JetBrains Mono 各 3 档字重，Noto Sans Math、Noto Sans Symbols 2、Noto Color Emoji、Noto Emoji 各 1 个），注册结果写 `events.log` 的 `fonts_registered: 13`。
- 隔离：`experiments/gpui/.cargo-home/`（`.gitignore`）用于避开共享 Cargo 包缓存锁；根 `Cargo.toml` / `Cargo.lock`、`gelv/`、`themes/`、`assets/`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md` 均未改。
- 构建：`cargo build --bin arena --offline`（debug，`target/debug/arena.exe`），0 warning；`cargo fmt --all` 已应用。

## 3. 页面、场景与复现

模拟页面（`precheck/src/arena/`）由 `ArenaView` 渲染，全部样式经 `ArenaTheme`（`gelv-token` 快照）换算：

- **统一收件箱**（侧栏）：标题 + 四档主题标签 + `uniform_list` 10,000 行虚拟列表（头像、发件人、时间、主题省略、预览省略、选中态、未读点、`aria` ListItem/selected、上下键选择、激活）；底部状态行显示选中第几封。
- **阅读器**：工具栏（回复/转发/删除…/命令面板；窄布局只留删除与命令面板）、邮件卡（`elevation.raised`、真实中文长正文、引用块、code 块与长 URL、emoji 夹具两行、状态行）。emoji 夹具第一行走 `type.body`（`font.ui` 链），第二行显式用 `font.emoji` 角色（`TextAttrs { font: theme.font(FONT_EMOJI), ..attrs_body }`），用于对照与留证。
- **快速捕获**（右栏；Two/One 布局变成顶部紧凑捕获条）：主题化单行输入框（`EntityInputHandler` 合约、选区、鼠标拖选、剪贴板、IME 预览）、记下念头/清空、最近念头列表、四档 elevation 小卡（flat/raised/overlay/modal）。
- **命令面板**（Ctrl+K，11 条命令：4 主题、4 缩放、打开删除确认、聚焦捕获、聚焦收件箱、关闭）、**删除确认模态**（scrim、取消/确认删除、Tab 在两者间循环、Esc 取消、关闭后焦点归还到打开前控件）、**Toast**（`layer.toast` 优先级，2 秒自动消失）。
- 键盘 actions：`TogglePalette(ctrl-k)`、`CloseOverlay(escape)`、`SelectPrev(up)`、`SelectNext(down)`、`Activate(enter)`、`SaveThought(ctrl-enter)`、`NextFocus(tab)`、`PrevFocus(shift-tab)`、`Quit(ctrl-q)`；输入框 actions 在 `arena_input` 命名空间（与 precheck 的 `input_example` 的 `text_input::*` 隔离，避免同一 crate 重复注册）。
- 布局：`content_dp = 视口逻辑宽 / ui_scale`，`>= layout.breakpoint.expanded`（1024dp）三栏；`>= compact`（640dp）两栏；否则单栏。1280×800 窗口下：1.0 → 1280dp 三栏；1.25 → 1024dp 三栏；1.5 → 853dp 两栏；2.0 → 640dp 两栏；600×800 窗口 → 600dp 单栏（只显示阅读器 + 顶部紧凑捕获条 + 左下主题浮条，滚动内容底部留 `space.10` 给浮条让位）。

`arena` 的运行模式（`precheck/src/bin/arena.rs`，全部参数在 `app.rs::parse_args`）：

| mode | 作用 |
| --- | --- |
| `page` | 交互页面，直到关闭窗口（`--profile`、`--scale`、`--window`、`--override`、`--overlay`） |
| `shot` | 出 `evidence/arena/screenshots/<out>.png` 与 `analysis/<out>.json`；`--wheel N` 可先向下滚 N 次（每次 −50px）再截 |
| `startup` | 记录进程入口到首次 `on_next_frame` 的毫秒数 |
| `bench` | 打字 40 次、连续刷新 48 帧、滚动 48 步、跳转第 9000 项 |
| `stay` | 保持运行 `--seconds` 秒供外部采样；`--scenario idle` 静止，`heavy` 在第 9000 项每 ~8ms 派发 ±90px 滚动并刷新 |
| `uia` | 保持运行供 `scripts/arena-uia.ps1` 检查；启动时清空 `events.log` |
| `diff` | 比较两张 PNG 的不同像素数（`--a`、`--b`） |
| `tokens` | 不需要窗口的 token 系统冒烟 |
| `fonts` | 字体注册表 / 字重 / 中文回退 / emoji 回退实测（需要窗口，以拿到 TextSystem） |
| `pixels` | 对 `--a <png>` 做 emoji 行像素分析（`--out emoji-pixels`） |

复现（在 `experiments/gpui/` 下，Rust 1.101.0 自动选中）：

```powershell
$env:CARGO_HOME = (Join-Path $PWD '.cargo-home')
cargo build --bin arena --offline
pwsh -NoProfile -File scripts/run-arena.ps1            # 全量：build + tokens + fonts + 14 张截图 + pixels + diff + startup×3 + bench + memory×2 + UIA（约 3 分钟，会弹窗）
pwsh -NoProfile -File scripts/run-arena.ps1 -SkipBuild # 同上，不重编
cargo run -q --bin arena --offline -- --mode page --profile light --scale 1.0
cargo run -q --bin arena --offline -- --mode shot --profile light --scale 1.0 --window 600x800 --wheel 80 --out light-compact-bottom
cargo run -q --bin arena --offline -- --mode pixels --a evidence/arena/screenshots/light-100.png --out emoji-pixels
```

页面能渲染的前提是 `--mode shot/fonts` 等在 `application()` 回调里注册完 13 个字体再开窗；`--no-fonts` 可跳过注册做排查。

## 4. 逐项记录（对照 ui-foundation §6）

### 4.1 视觉控制力、自定义控件成本与调用处样式量

**视觉控制力：强。** 颜色、字号/行高/字重、间距、圆角、线宽、阴影（`elevation.*` 多阴影层，`BoxShadow::blur_radius` 按 σ 映射）、透明度、层级、字体角色全部从 `ArenaTheme` 读取；四套 profile 只换颜色数据，几何不变；override 同时改颜色（accent）与几何（space/radius）时，按钮、头像、未读点、主题标签、卡片圆角与内距一起变（`light-override.png`）。已知的视觉缺口来自预检：圆角容器不裁剪子内容，页面用“子内容自担圆角/不溢出”规避；模糊背景、SVG/图像等未在擂台使用。

**调用处样式量：** `page.rs` 里 `theme.color(...)` 89 处、`theme.dp(...)` 97 处（另 `input_style_for` 15 处）、`theme.text(...)` 13 处、`theme.elevation(...)` 6 处、`theme.number(...)` 5 处；**原始颜色字面量 0 处**（`hsla(...)` 0、十六进制 0；只有 `Ghost` 按钮底用 `transparent()`）、原始字号/间距字面量 0 处。`input.rs` 本身不读 token（它持有 `InputStyle` 结构：背景、边框、焦点环、文字、占位、选区、光标与光标宽、下划线、高、内距、圆角、字体、字号、行高、字重，全部由 `page.rs::input_style_for` 从 token 填充；只有 1 处 `px`，即把 `InputStyle::padding_x` 传给元素）。写死的只有结构性常量：窗口 1280×800、栏宽系数（`space.10` × 3.0/2.5、×3.5）、行高合成 `control.lg + space.5`、Toast 2 秒驻留、最近念头最多 5 条、样例文本与浮层定位用 `vw/vh`、`min_w(px(0.0))`。

**自定义控件成本：高（GPUI 没有现成控件库）。** 按钮、输入框、列表行、命令面板、模态、Toast、焦点陷阱/归还、主题标签全部是页面侧代码；`page.rs` 1809 行（64 KB）、`input.rs` 783 行（25 KB，官方 input 示例的主题化改写，含 `EntityInputHandler` 合约）。这些是一次性原型，不是可交付 API；但说明如果选 GPUI，M4 的“原语 → 组件 → 陈列室”必须几乎从零建，且每个组件都要自己补焦点/键盘/无障碍语义。反过来，没有现成控件也意味着没有要绕开的外部样式系统——所有值都落在格律 token 上。

### 4.2 启动、输入延迟、帧节拍与内存

全部来自 `run-arena.ps1` 的 `bench`、`startup-1..3`、`memory-*` 与 `analysis/*.json`。**重要口径：debug 构建（未 release 优化）；合成事件（`Window::dispatch_keystroke` / `dispatch_event(Scroll)`），非真实硬件输入；单机 125% 显示；启动是进程入口到首次 `on_next_frame` 回调（未清 OS 文件缓存，不叫“冷启动”）。**

| 指标 | 结果 | 说明 |
| --- | --- | --- |
| 启动到首帧 | 981.14 / 948.58 / 954.48 ms，avg **961.4 ms**，min 948.6 / max 981.1 | 3 次独立进程；首个 `on_next_frame` 是 `Window::draw` 回调时的首帧可用近似；未做 release 对比 |
| 打字延迟 | 40 次：avg **6.86 ms**，p50 7.34，p95 9.98，max 10.29，min 1.63 | `a`/`backspace` 交替，经 `dispatch_keystroke`（带 `with_simulated_ime`）进入 TextInput 的替换路径；每次等一帧回调再下一步；`capture_len 0→1→0` 证明真的进了输入框 |
| 连续刷新帧节拍 | 48 帧：avg **16.68 ms**，p50 16.73，p95 17.47，max 19.20，min 13.96 | 每帧 `on_next_frame` 回调里再挂一帧并 `refresh()`，测的是 GPUI 在本机 125% D3D11 绘制的节拍（≈60Hz） |
| 滚动延迟 | 48 步（每步 −90px）：avg **7.72 ms**，p50 8.28，p95 14.01，max 15.98 | 列表滚动 dispatch → 下一帧回调；每步之间有 4ms 等待 + 1ms 轮询，所以 `frame_interval_ms`（avg 31.9 ms）含脚本唤醒开销，不是纯帧时间；纯帧节拍看上一行 |
| 列表行重建 | 48 步共 663 行，平均 **13.81 行/帧** | `uniform_list` 只构造可见范围；`light-100.json` 的 `rows_built=130` 是等待 8 帧的累计构造次数（≈13 行/帧 × 10 帧），不是一万行全建 |
| 跳转到第 9000 项 | 延迟 **1.15 ms**，新建 **13 行**，`selected_after_jump=9000` | 清零行计数后跳转；与“启动只建可见行”一致 |
| 内存 idle | t=2/4/6/8s：WS 176.3 / 174.0 / 174.0 / **174.0 MB**；Private 205.5 / 202.9 / 202.6 / **202.5 MB**；CPU 0.64 s | 页面静止，外部 PowerShell `Get-Process` 采样 |
| 内存 heavy | t=2/4/6/8s：WS 177.6 / 175.1 / 175.1 / **172.4 MB**；Private 208.3 / 205.2 / 204.8 / **202.2 MB**；CPU **4.44 s** | 第 9000 项每 ~8ms 派发滚动（±90px/步，24 步换向）并刷新，驱动每帧重建可见行；CPU 增长约 0.55 核，内存不增长 |

数字的注意事项：内存包含约 42 MB 打包字体原始字节（13 个 TTF 总计约 43 MB）与 D3D11 设备/字体缓存，debug 构建未优化；启动数字含字体读盘与 DirectWrite 初始化；`bench` 的结果是合成事件下界/参考值，不代表真实键盘鼠标延迟；`memory.heavy` 说明“持续重绘不泄漏/不膨胀”，不说明峰值。

### 4.3 中文排版、字体注册表、回退与 emoji（含 CBDT 实测）

这一节是本轮最实质的发现。数据来自 `--mode fonts`（`analysis/fonts.json`）与 `--mode pixels`（`analysis/emoji-pixels.json`），源码依据见 `evidence/arena/analysis/source-audit.md`。

**注册表：** `all_font_names()` 里与主题相关的家族为 `Inter`、`JetBrains Mono`、`Noto Color Emoji`、`Noto Emoji`、`Noto Sans Math`、`Noto Sans SC`、`Noto Sans Symbols 2`，以及系统的 `Consolas`、`Microsoft YaHei UI`、`Noto Serif SC`、`Segoe UI Symbol`、`Segoe UI Emoji`、`SimSun-ExtB`。旧式家族名 `Inter Medium` / `Inter SemiBold` / `Noto Sans SC Medium` / `Noto Sans SC SemiBold` **均不存在**——DirectWrite/GPUI 按排版家族名（name ID 16）把三档字重归到同一家族。

**静态字重匹配：** 同一家族 400/500/600：

| 家族 | 400/500/600 塑形宽度（px） | `H` 的 `typographic_bounds` 宽（px） | 判据 |
| --- | --- | --- | --- |
| Inter | 213.98 / 215.94 / 217.87 | 9.078 / 9.336 / 9.586 | advance 与轮廓都不同 |
| Noto Sans SC | 211.89 / 216.24 / 219.02 | 8.432 / 8.752 / 8.976 | advance 与轮廓都不同 |
| JetBrains Mono | 182.4 / 182.4 / 182.4 | 6.624 / 6.752 / 6.880 | 等宽 advance 必然相同；用 `H` 轮廓（读的是选中字面的实际轮廓）证明字重真实匹配 |

cap_height / x_height / ascent / descent 同家族三档相同（都是 14/16/… 或 11.64/8.73/…），不能作等宽字体的字重判据；`font_id` 随字重不同（如 Inter 0/2/4、JetBrains Mono 9/20/21）。

**中文排版：** `type.body` / `type.title` / `type.heading` 的字体链（`font.ui`：Inter 主字体 + Noto 回退列表）塑形 `理与念 · 格律：中文排版与标点，。！？`：汉字与全角标点命中 **Noto Sans SC**，ASCII 的 `·` 命中 Inter；各角色缺字 0。中文回退的 400/500/600 的 `理` 轮廓包围盒高 16.82 / 17.04 / 17.16 px、宽 18.64 / 18.80 / 18.90 px（advance 恒为 180 px，CJK 是等宽方块字）→ **回退字重跟随请求**；但 font_id（1/3/5）与本地静态 Noto Sans SC 的 font_id（1/3/19）不同：回退命中的是**系统字体集合**里的 Noto Sans SC（本机 `C:WindowsFontsNotoSansSC-VF.ttf` 同族），不是 `assets/fonts/` 里打包的静态 Noto Sans SC。

**回退链只认系统集合：** `gpui_platform_windows-0.3.0/src/direct_write.rs:338-394 generate_font_fallbacks` 用 `system_font_collection.GetFontSet()`（349 行）找回退家族；`add_fonts`（300-335 行）进的 `custom_font_collection` 只参与主字体选择（`select_and_cache_font` 254-270 行）。实测 `font.ui` 链塑形 emoji 时用到的家族只有 `Inter`、`Segoe UI Symbol`、`Segoe UI Emoji`——打包的 Noto Sans Math / Noto Sans Symbols 2 / Noto Color Emoji / Noto Emoji 一个都没进入回退。

**Emoji 无优先路由：** 同一批 emoji 夹具走 `type.body`（`font.ui` 链）时：

| 夹具 | 命中的字形 | 备注 |
| --- | --- | --- |
| ❤ / ❤️ / ⚠ / ⚠️ / ☀️ | Inter（各 1 字形） | 单色；VS16 没有把 ❤️ 推到彩色 emoji 字体 |
| 1️⃣ | Inter `1` + Segoe UI Symbol 键帽 | 拆成两个 run |
| 🇨🇳 | Segoe UI Symbol ×2 | 区域指示符逐个回退，不是旗帜连字 |
| 👍🏽 | Segoe UI Symbol ×1 | 肤色修饰被吞 |
| 👨‍👩‍👧‍👦 | Segoe UI Symbol ×7 | ZWJ 家族拆成 7 个单色字形 |
| 🧑‍💻 | Segoe UI Emoji ×1（`is_emoji=true`） | 唯一命中彩色字体（COLR）的夹具 |
| ⭐ / ✅ / ❌ | Segoe UI Symbol ×1 | 单色 |
| ✓ | Inter ×1 | 纯文字字符不走 emoji |

**`font.emoji` 角色（主字体 Noto Color Emoji）：** 塑形层面全部 emoji 命中 `Noto Color Emoji`（`is_emoji=true`，无缺字），✓ 命中 `Noto Sans SC`。但页面上**没有画出任何字形**：`--mode pixels` 在 `light-100.png` 的阅读器列（x 414-1140）里按行切出两行（`[280,300]` 与 `[324,343]`）：“Emoji 角色（font.emoji 链）：”标签末尾在 x=689，标签右侧（x≥697）的墨迹为 **0** 像素；对照的 `font.ui` 行墨迹 3343 像素，其中唯一实心彩色块是 🧑‍💻（62 px，bbox 733,282-740,290，平均 RGB 242,182,66）。

**源码根因（`gpui_platform_windows-0.3.0/src/direct_write.rs`）：**

- `is_color_glyph`（1875-1911 行）的 `TranslateColorGlyphRun` 请求位为 `COLR | SVG | PNG | JPEG | PREMULTIPLIED_B8G8R8A8`，不含 CBDT/CBLC；但 Noto Color Emoji 的 `IsColorFont()` 为真、`is_color_glyph` 也返回真 → 字形被标 `is_emoji=true`（`1511-1512` 行）。
- `color_layers`（797-853 行）**只请求 `DWRITE_GLYPH_IMAGE_FORMATS_COLR`**（810 行），只保留 COLR run（825 行），`DWRITE_E_NOCOLOR` 返回空（817 行）→ CBDT 字体没有彩色层。
- `raster_bounds`（855-894 行）在彩色层为空时回退单色 `glyph_analysis`（868-869 行）；而 `NotoColorEmoji_WindowsCompatible.ttf` 的 `glyf` 轮廓长度为 0（直接解析：U+2764→gid 168、U+1F44D→gid 569、U+2B50→gid 182、U+2705→gid 143 的轮廓都是 0 字节）→ 边界为空。
- `rasterize_glyph`（909-934 行）对空 bounds 直接 `bail!("glyph bounds are empty")`；非空时 `is_emoji` 先 `rasterize_color`（`ensure!(!layers.is_empty())`，1008 行）失败再单色 → 没有可画的路径。

**给 M4 的交接：**

1. 若选定 GPUI，`font.emoji` 不能直接用现在打包的 CBDT 字体：要么改用 COLR 彩色字体（需重新评估许可与字形覆盖，字体选择记录里当时排除了 Twemoji Mozilla / OpenMoji，理由需要重看），要么在适配层/补丁里支持 CBDT/CBLC 位图（`DWRITE_GLYPH_IMAGE_FORMATS_PNG`/`PREMULTIPLIED_B8G8R8A8` 或 `CreateGlyphRunAnalysis` 的位图路径）——这是底座改动量，不是主题层能解决的。
2. 打包字体回退无效：要让 `font.ui` / `font.mono` 的 Noto 回退真正生效，必须绕开 GPUI 的 `generate_font_fallbacks`（例如补丁让 fallback 查 custom 集合，或把打包字体注册进系统集合——后者不现实/不干净），否则 FontStack 里的回退成员只是纸面顺序，实际落到系统字体，跨机器不可控。可以在 M4 把“主题 FontStack 中非系统字体全部作为 primary 候选逐个尝试”的适配层做出来。
3. Emoji 呈现路由需要在格律侧显式实现（按 `Emoji_Presentation`、VS16、ZWJ 序列、键帽、区域指示符切分 run，再选 `font.emoji` 或回退字体）；GPUI 0.3.0 不做这件事。arena 的“Emoji 夹具”行与 `--mode fonts/pixels` 可直接作为回归样例。
4. 静态字重（ID 16 家族分组）本身是好消息：`Inter` / `Noto Sans SC` 的 400/500/600 与 `JetBrains Mono` 的 400/500/600 都被真实匹配，等宽字体需用轮廓/度量而非 advance 验证字重。

### 4.4 IME、选区、剪贴板与撤销重做

- `arena/input.rs` 是 gpui 0.3.0 `examples/input.rs` 的主题化改写：实现 `EntityInputHandler`（`text_for_range` / `selected_text_range` / `marked_text_range` / `unmark_text` / `replace_text_in_range` / `replace_and_mark_text_in_range` / `bounds_for_range` / `character_index_for_point`），`EntityInputHandler` 的 IME 合约与平台接线沿用官方示例；主题化只换绘制（bg / 边框 / 焦点环 / 占位 / 选区底色与文字色 / 光标 / 下划线 / 字体与行高，全部来自 `InputStyle`）。
- 本地键盘：方向键 / Home / End / Ctrl+A 选择、Shift+方向扩展选区、鼠标点选与拖选、Ctrl+C/X/V 走 GPUI `ClipboardItem` 接口；Ctrl+Enter 保存念头、Esc 关闭浮层由 `ArenaView` 的 actions 处理。
- 自动化证据只覆盖：**合成按键进入 TextInput 的替换路径与延迟**（`bench`，capture 长度 0→1→0），以及 UIA 能读到 `ControlType.Edit | name=快速捕获输入`。选区、剪贴板、IME 组字在 arena 输入框上**没有重新自动化**（预检阶段的 `input_probe` 覆盖的是 `input_example` 的同源实现；`input_live` 留给人工）。真实微软拼音端到端、真实 Win32 剪贴板仍是人工项，不在本轮证据内。
- **撤销 / 重做：GPUI 0.3.0 不提供，官方 input 示例也没有，arena 输入框没有历史栈。** 格律文本内核需要自建历史（分组、粘贴规则、可注入时钟），这与预检结论一致。
- 输入相关的一个实现坑（已修）：`Window::dispatch_keystroke` 在窗口脏时会同步 `draw()`（`window.rs:7032-7035`），若在 `WindowHandle::update`（租约持有 `ArenaView`）的闭包里派发，就会重入 `Entity<ArenaView>::update` 触发 `cannot update ... while it is already being updated` panic（`app/entity_map.rs:192`）。`bench` 改用 `AnyWindowHandle::update`（只借窗口、不借根视图）派发按键与滚动事件；backtrace 留在 `evidence/logs/arena-bench-debug.log`。任何在事件里同步重绘的底座适配都要注意这个租约边界。

### 4.5 DPI 与缩放

- **系统 DPI** 由 GPUI 处理：125% 显示下 1280×800 逻辑窗口的 `render_to_image` 是 1600×1000（`light-100.json`：`scale_factor=1.25`、`viewport_logical 1280×800`、`image 1600×1000`）；预检已验证 `WM_DPICHANGED` 的 100/125/150/187.5/200% 行为（PerMonitorV2）。
- **应用级 UI 缩放** 是擂台自己做的：`ui_scale` 乘所有 token 换算出的长度/字号/阴影/圆角（`ArenaTheme::dp/text/elevation`），布局断点用 `视口逻辑宽 / ui_scale` 的 dp 比较（`length_dp` 不乘缩放）。截图：

| 截图 | 窗口逻辑 | ui_scale | 有效 dp | 布局 | 观察 |
| --- | --- | --- | --- | --- | --- |
| `light-100.png` | 1280×800 | 1.0 | 1280 | 三栏 | 基准 |
| `light-125.png` | 1280×800 | 1.25 | 1024 | 三栏 | 仍在三栏；阅读器工具栏标题被按钮挤成「阅读 第 1…」（省略号，按钮优先）；emoji 夹具行折成两行 |
| `light-150.png` | 1280×800 | 1.5 | 853 | 两栏 | 捕获栏变顶部紧凑条；列表每屏约 5 行 |
| `light-200.png` | 1280×800 | 2.0 | 640 | 两栏 | 顶部捕获条 + 列表每屏约 3 行；阅读器工具栏标题截断为「阅读 第 1…」 |
| `light-compact.png` | 600×800 | 1.0 | 600 | 单栏 | 只有阅读器 + 顶部紧凑捕获条 + 左下主题浮条；浮条盖住了首屏底部一行正文（见下） |
| `light-compact-bottom.png` | 600×800 | 1.0 | 600 | 单栏 | `--wheel 80` 滚到底：末端留白（`space.10`）让浮条不再压住正文最后一行；也可见长 URL 折行、code 块、引用块、底部 emoji 夹具 |

- 结论：token 的长度单位是 dp（设备无关），GPUI 只认逻辑像素，所以“把 token 值 × ui_scale”这个适配层是擂台自建的近似；系统 DPI 与应用的 100–200% 缩放是两件事。真到 M4，需要明确：系统 DPI 交给底座，应用级缩放乘在 token 换算处（或换成底座自身的缩放机制），断点比较必须用“缩放后的有效 dp”，否则 150/200% 会挤爆三栏。
- 小质量问题（已在 arena 修）：单栏时主题浮条（左下 `deferred`）会盖住正文；修法是阅读器滚动内容底部多留 `space.10`（96dp）内距。`light-compact.png` 是修复前首屏（首屏位置本来就一样），`light-compact-bottom.png` 是修复后的滚动到底证据。150/200% 的工具栏标题截断属于“按钮优先、标题省略”的降级，不影响操作，但说明窄有效宽度下工具栏需要响应式重排。

### 4.6 焦点、键盘与 UIA 语义树

- 焦点：初始焦点在收件箱列表；`聚焦快速捕获输入` / `聚焦收件箱列表` 命令、Tab/Shift+Tab 焦点遍历、模态内 Tab 在取消/确认删除之间循环、Esc 取消并把焦点归还到打开前的控件（删除… 按钮）、命令面板 Esc 关闭并归还焦点，均由 `ArenaView` 的 `FocusHandle` 与 `on_action` 实现（`page.rs` 的 `on_next_focus/on_prev_focus/on_close_overlay` 等）。
- 键盘 actions 见 §3；`bench` 自动验证了 `a`/`backspace` 的键盘→输入框路径；Ctrl+K、方向键、Enter、Tab、Esc 这些动作处理器已绑定并在交互运行时可用，但**本轮自动化没有向窗口发送这些键**（UIA 脚本用 `InvokePattern` 点按钮；手测或后续可用 `dispatch_keystroke` 补）。
- UIA（`scripts/arena-uia.ps1` 对 `--mode uia` 活体窗口；21 项全 PASS，日志 `evidence/logs/arena-uia-inspect.log`）：
  - 初始树：`Window(Gelv Arena - GPUI)` → `Pane(格律 M3 擂台：GPUI 模拟页面)` → 4 个主题 `Button`、`List(收件箱邮件列表，共 10000 封)`（11 个可见 `ListItem`，首个 `selected=True`；虚拟列表只把可见行暴露给 UIA）、回复/转发/删除…/命令面板 `Button`、`Group(邮件正文)`、`Edit(快速捕获输入, value=)`、记下念头/清空 `Button`。
  - 点「命令面板」：事件 `palette_opened`；树里多出顶层 `Window(命令面板)`，含 11 个命令 `Button`（切换主题 ×4、界面缩放 ×4、打开删除确认对话框、聚焦快速捕获输入、聚焦收件箱列表、关闭命令面板）；点「切换主题：暗色」后事件 `command_executed:切换主题：暗色`、`profile_changed:dark scale:1`，树里命令面板消失。
  - 点「删除…」：事件 `modal_opened`；树里多出顶层 `Window(删除确认对话框)`，含 `Button(取消)` 与 `Button(确认删除)`；点「取消」后 `modal_closed`，节点消失。
  - 观察项：**没有任何 `ControlType.Text` 节点**——GPUI 0.3.0 只暴露带 role / aria_label 的节点，静态文本（收件箱标题、正文、“最近记下的念头”等）读不到；`Role::Dialog` 在 UIA 树里表现为顶层 `Window` 而不是窗内 Dialog 子节点；Edit 的 `ValuePattern` 可读（初始为空）。对读屏意味着正文必须显式给 role/aria_label 或额外适配，否则不可读。

### 4.7 改一个 token 的传播与确定性

- `tokens.json`：override 源只改 `color.accent.default`、`color.accent.hover`、`space.5`、`radius.4` 四个 key，prepare 后快照里**恰好**这 4 个 token 变化（`changed_color_tokens` 2 个、`changed_length_tokens` 2 个）；`derived_text_onaccent_followed=false` 是语义正确的结果：`text.onaccent → accent.onaccent` 是固定 `#ffffff`，不引用 `accent.default`，所以主按钮文字色不跟随；如果要换更亮的强调色，`accent.onaccent` 要一起改（主题数据的事，不是组件漏跟）。
- 像素级传播：`light-100.png` vs `light-override.png` 251,435 / 1,600,000 px 不同（15.71%）。跟随后可见：主按钮（记下念头、命令面板中的选中项/主题选中标签的强调底）、头像（按 `x % 3` 取 accent/info/success）、未读点、输入光标、选中行高亮、四档 elevation 小卡的半径与内距；没有发现“用了这 4 个 token 却不更新”的组件。未跟随的（按设计）：主按钮文字（onaccent 固定）、danger 按钮、焦点环、`state.selected` 底色、其他颜色 token。页面里 0 处硬编码颜色，意味着所有用这 4 个 token 的组件都被 token 绑定；`page.rs::input_style_for` 里按 `opacity.3` 叠选区底色、按 `accent.default` 取光标色也一起变了。
- 确定性：同机、同 125% 显示、同进程参数下两次独立进程的 `light-100.png` 逐像素 0 差异（1,600,000 px 全等）；light vs dark 1,599,856 px 不同（ratio 0.99991）——主题切换确实换到了另一套颜色；几何尺寸相同（1600×1000）。跨机器/跨 GPU 驱动/跨 DPI 的容差未验证。

### 4.8 邮件正文嵌入

预检已经确认：Windows 上 `gpui_renderer_d3d11` 忽略 `NativeViews`，GPUI 0.3.0 没有可用的原生视图叠加（`evidence/analysis/source-audit.md`、预检记录 §4.11），所以 arena 不尝试嵌 WebView2/HWND；邮件正文降级为 GPUI 原生文本渲染：段落、引用块（左侧强调边）、code 块（surface + 圆角 + 内距，长 URL 在单词内折行）、emoji 夹具行、状态行。它证明了“纯文本/简单排版的邮件正文可以很干净地呈现”，但没有解决真实 HTML/CSS 邮件的渲染；按 ui-foundation §7，M4 要尽早做 WebView2 叠加（独立 HWND 的层级、DPI、主题同步、输入与无障碍）或离屏渲染成图片的原型，否则只能接受早期部分邮件降级为纯文本。这个决定不该拖到业务页面开工后。

### 4.9 Token 系统冒烟

`--mode tokens`（不弹窗）写 `analysis/tokens.json`，9 项断言全 PASS：

1. `css_json_toml_same_scalars`：同一个 key 集合用 CSS 规范方言、JSON、TOML 三种内联源读出同样的标量（颜色 `#f2f0eb`、space 8dp、radius 8dp、duration 90ms、opacity 0.5、FontStack）。
2. `four_profiles_prepare_with_real_font_roles`：四 profile 用真实 `themes/base.css`（64 声明）完整 prepare，并且：`font.ui` 是 11 个家族、首 `Inter`、末 `sans-serif`；`font.mono` 首 `JetBrains Mono`、末 `monospace`；`font.emoji` 首 `Noto Color Emoji`；`type.heading/title/body/bodystrong/label/caption/code` 的 `font_family` 引用解析到 `font.ui` / `font.mono`；`type.body` 14/22dp；`elevation.raised` 3 个字段（surface=bg.raised、border=border.subtle、contact 阴影色=shadow.contact）；`motion.easing.standard` 解析为 cubic-bezier(0.2, 0, 0, 1)；`references_resolve`（onaccent→accent.onaccent、inverse→bg.surface、ringoffset→bg.surface）全真。`demands()` 共登记 100 个句柄（39 颜色 + 30 长度 + 5 时长 + 11 透明度/层级 + 3 字体栈 + 7 排版角色 + 4 抬升 + 1 缓动）。
3. `mount_order_later_overrides_earlier`：后挂载的源覆盖先挂载的源。
4. `prepare_rejects_missing_token`：缺一个被需求的 token 时 prepare 失败，报错带 key。
5. `prepare_rejects_missing_reference_target`：引用不存在的 key（如 `var(--font-missing)`）时失败，报错带 key 与引用目标。
6. `prepare_rejects_wrong_type`：CSS 源里类型不符（如给 space 传非长度值）时失败，带期望类型与字段。
7. `json_source_rejects_wrong_type`：JSON 源类型错同样被拒绝（不是只对 CSS 生效）。
8. `override_changes_exactly_expected_tokens`：见 §4.7。
9. `light_and_dark_differ_in_all_color_tokens`：light 与 dark 的 39 个颜色 token 全部不同（说明四 profile 不是只换一两个角色）。

arena 的冒烟是“使用方冒烟”：复合值字段缺失/未知字段/循环引用等更细的读取错误由 `gelv-token` / `gelv-theme` 自己的测试（M1.5 / M2 已验收）覆盖，arena 没有重复造；它验证的是“真实主题文件能被真实页面用起来、错误路径在 arena 关注的形态上确实拒绝”。

## 5. 与设计文档的偏差、遗留项与人工项

- **字体**：打包字体不能作回退（系统集合才被 DirectWrite fallback 采用）；`font.emoji`（Noto Color Emoji/CBDT）在页面上不绘制；emoji 无优先路由（无 Emoji_Presentation/VS16/ZWJ 判定）。这三条是 GPUI 0.3.0 的底座限制，不是主题或页面代码错误；M4 若选 GPUI 必须处理（见 §4.3 交接）。
- **邮件正文**：原生嵌入不成立，降级为 GPUI 原生文本渲染；WebView2 叠加/离屏渲染原型未做（M4 前置）。
- **撤销/重做**：GPUI 无；输入框没有历史栈；需格律文本内核自建。真实微软拼音、真实 Win32 剪贴板、Narrator 读屏未自动验证；`input_live` 留给人工。
- **UIA**：静态文本节点不暴露（正文、标题不可读）；`Role::Dialog` 是顶层 Window；焦点陷阱/归还/命令面板/Toast 全部自建。本轮 UIA 用 InvokePattern 点按钮，没有自动发送 Ctrl+K / Tab / Esc 等键盘事件。
- **圆角裁剪**：预检的“子内容不被父圆角裁剪”仍在；arena 页面用不自溢出的子内容与自担圆角规避，没有在擂台里新增遮罩/裁剪方案。
- **列表**：只用 `uniform_list`（固定行高 10,000 行）；可变高度列表、分组/粘性头、表格未做。
- **启动/内存/延迟**：全部是 debug 构建与合成事件；未做 release、未做跨机/跨 GPU 容差；`startup` 不是严格冷启动；`memory` 是 WorkingSet/Private 的 2 秒粒度外部采样。
- **动效**：页面没有用 `duration.*` / `easing.*` 做过渡（Toast 2s 驻留是结构常量）；可注入时钟与减少动态效果未在擂台接入（预检已给结论）。
- **缩放**：应用级 ui_scale 是“token 长度 × 系数”的近似；125% 与 200% 的阅读器工具栏标题省略、单栏浮条遮挡已处理/记录，但窄有效宽度下的工具栏重排没有做响应式换行。
- **模拟数据**：收件箱/正文/念头都是固定夹具文本；一万行虚拟列表内容按索引循环生成；不代表真实邮件内容安全（HTML/CSS）。

## 6. 证据索引

| 路径（相对 `experiments/gpui/`） | 内容 |
| --- | --- |
| `evidence/arena/summary.txt` | 本次 `run-arena.ps1` 的 74 条断言（tokens 12、fonts 14、shot 14、pixels 4、determinism 1、themes 1、startup 1、bench 3、memory 2、uia 22），全部 PASS |
| `evidence/arena/run-arena-console.log` | 本次全量运行的终端输出（含构建与各模式日志） |
| `evidence/arena/screenshots/` | 14 张擂台截图（light/dark/light-high/dark-high @100%，light 125/150/200%，600×800 单栏顶部与滚到底，override，命令面板，模态，Toast，确定性复跑）+ `emoji-band-zoom.png`、`emoji-role-line.png` |
| `evidence/arena/analysis/light-100.json` 等 | 每张截图的 profile / ui_scale / scale_factor / 逻辑视口 / 图像尺寸 / 选中项 / 行构造数 / wheel_steps |
| `evidence/arena/analysis/tokens.json` | token 系统冒烟 9 项 + 四 profile 详情（font stacks、type 引用、easing、elevation、override 变化） |
| `evidence/arena/analysis/fonts.json` | 字体家族清单、旧式字重家族名、三家族 400/500/600 宽度/度量/`H` 轮廓、CJK 塑形与字重跟随、emoji 夹具经 `font.ui` 与 `font.emoji` 的逐例 run/字形/is_emoji/缺字 |
| `evidence/arena/analysis/emoji-pixels.json` | `light-100.png` 两行 emoji 的行带、墨迹、彩色实心块（🧑‍💻 62 px，242,182,66）；`font.emoji` 行标签右侧墨迹 0 |
| `evidence/arena/analysis/source-audit.md` | 上述结论的源码行号（DirectWrite 字体选择/回退/COLR/CBDT、window dispatch/refresh/on_next_frame/AnyWindowHandle） |
| `evidence/arena/analysis/bench.json` | 打字/滚动延迟、帧节拍、行重建、跳转第 9000 项 |
| `evidence/arena/analysis/startup-summary.json`、`memory-{idle,heavy}.json` | 启动 3 次与内存采样原始值 |
| `evidence/arena/analysis/diff-*.json` | 确定性、light vs dark、light vs override 的像素差 |
| `evidence/arena/uia-tree*.txt`、`uia-summary.txt`、`events.log` | UIA 语义树快照、21 项 UIA 断言、事件日志 |
| `evidence/logs/arena-*.log`、`arena-bench-debug.log` | 各模式日志与 bench 重入 panic 的 backtrace（修复记录） |

## 7. 本次变更

- 新增 `experiments/gpui/precheck/src/arena/{mod,tokens,theme,page,input,tokens_smoke,fonts_probe,bench,app}.rs` 与 `precheck/src/bin/arena.rs`；`precheck/src/lib.rs` 加 `pub mod arena;`；`precheck/Cargo.toml` 加 `gelv-token` 路径依赖（`Cargo.lock` 随之更新，只影响 `experiments/gpui` 自己的 workspace）。
- 新增 `experiments/gpui/scripts/run-arena.ps1`、`arena-uia.ps1`；新增 `experiments/gpui/evidence/arena/`（见 §6）与相应 `evidence/logs/arena-*.log`；更新 `experiments/gpui/README.md`（arena 用法、目录、证据、字体/回退/CBDT 限制）；本记录 `docs/notes/2026-12-26/2026-12-26-gpui-arena.md`。
- 未改：根 `Cargo.toml` / `Cargo.lock`、`gelv/`、`themes/`、`assets/`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、设计文档；未 push、未合并。
