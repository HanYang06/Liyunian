# iced 0.14 能力预检记录

- 日期：2026-12-26
- 分支与 worktree：`task/m3-iced-precheck`（`D:/Project/Liyunian-worktrees/m3-iced-precheck`）
- 任务：M3 前置 · iced 0.14 能力预检（共享任务 `task-7`，Timeline `tree-d6410adbbe657be9 / m3-precheck`）
- 实验工作区：[experiments/iced/](../../../experiments/iced/)（自带 `[workspace]`，未加入根 workspace；根 `Cargo.toml`、根 `Cargo.lock`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md` 均未改）
- 性质：一次性能力预检，只记录结论与证据，不写生产代码；实验源码留给 M3 擂台继续使用。

## 1. 问题与范围

M3 要在 GPUI 0.3.0 与 iced 0.14 之间选一个底座。本次预检只回答“iced 0.14 在 Windows 上哪些能力开箱可用、哪些必须由格律适配层自建、哪些需要设计决定”，覆盖：

中文排版与字体回退、IME 组字/选区/剪贴板/撤销重做、AccessKit 与 UI Automation、DPI 与缩放、截图确定性、圆角裁剪下的多层模糊阴影、浮层、滚动虚拟化、Box/布局/测量/文本塑形归属、时钟与减少动态效果来源、邮件正文嵌入可行性。

设计依据：[ui-foundation.md §5–§7](../../design/liyunian-gelv/ui-foundation.md)、[foundation-scope.md §4](../../design/liyunian-gelv/foundation-scope.md)、[elevation.md §5](../../design/liyunian-gelv/elevation.md)、[engineering-foundation.md §3–§4](../../design/liyunian-gelv/engineering-foundation.md)，以及 typography、text-input、accessibility、motion、scrolling、overlays、box-model、layout-responsive、focus-keyboard、theme-metrics 各篇的相关条款。

## 2. 结论摘要

| 能力 | 结论 | 关键证据 |
| --- | --- | --- |
| 版本 | **iced 0.14.0 是 crates.io 当前最新稳定版**（2025-12-07 发布，MIT，rust-version 1.88），与文档写的 0.14 一致；实际解析到 iced_winit 0.14.1、iced_widget 0.14.2 等补丁版本 | `evidence/version/` |
| 中文排版与字体回退 | **能显示混排与回退**：Fira Sans 用中文时由系统 Microsoft YaHei UI 回退，彩色 emoji 可显示；中文换行按 cosmic-text/unicode-linebreak 断行。**但**回退链不可通过 iced 配置（全局 FontSystem 写死 cosmic-text 的 Windows PlatformFallback）；默认 `Shaping::Auto` 对纯 ASCII 走 `Basic`（无 kerning/连字、无回退）；Text 没有省略号、最大行数、字距、基线、tracking API；固定字重只有 Fira Sans Regular | typography 截图、`typography-geometry.json`、fonts 摘要、源码 |
| IME 组字 | **通路完整，但需真机复验**。winit Ime → iced `input_method::Event` → text_input/text_editor；preedit 不写入缓冲区、不产生 on_input；Commit 只发一次完整文本；取消无消息。preedit 由 iced_winit 窗口壳在光标处画一个下划线覆盖层，text_input 自身不画内联 preedit；组字期间方向键/退格/快捷键是否会被 iced 再消费，源码里没有守卫，需要用微软拼音实测 | `ime.json`、源码 `iced_winit/src/window.rs`、`conversion.rs` |
| 选区 / 剪贴板 / 撤销重做 | 选区与删除按 grapheme（ZWJ 家庭 emoji 与组合音标通过）；Shift+方向、Ctrl+A、退格删选区通过；平台剪贴板写读自检 PASS；**内置 text_input/text_editor 没有撤销/重做**（Ctrl+Z/Ctrl+Y/Ctrl+Shift+Z 无效果）→ 编辑内核与历史必须自建 | `grapheme-selection.json`、`undo-redo.json`、`clipboard-selftest.stdout.txt` |
| AccessKit / UI Automation | **iced 0.14 完全没有**：全部 crate 中 0 处 accesskit/accessibility；真实窗口 UIA 树只有根 Window，0 个子节点，Button/Edit/Text 计数均为 0。可以做桥（`window::raw_id` 能拿 HWND，AccessKit Windows 适配器可用），但语义树、角色、名称、状态、动作全要格律自建，成本高 | `accesskit-grep.txt`、`uia-tree.txt` |
| DPI / 缩放 | 系统 DPI 由 winit scale factor 提供，`ScaleFactorChanged` → `window::Event::Rescaled`；1.0/1.25/1.5/2.0 无头渲染物理尺寸精确、字形按缩放重新栅格化。**没有应用级 UiScale 概念**，app zoom 要由格律度量层乘进逻辑长度；跨显示器拖动后的重建未自动验证 | 各页多缩放哈希与物理尺寸、`iced_winit/src/conversion.rs:352` |
| 截图确定性 | `iced_test` 提供无头 Simulator、`screenshot(program, theme, viewport, scale_factor, duration)` 与 wgpu/tiny-skia 两后端。**tiny-skia CPU 后端两次跨进程逐字节一致**（32 个页面×缩放哈希全部相同）；**wgpu 同机两次跨进程也 32/32 一致**；两者跨后端有差异（见 5.5 节）；跨 GPU/驱动未验。多线程并行创建 wgpu 无头实例偶发 `0xc0000005`，无头测试建议 tiny-skia 或单线程 | `determinism-*.txt`、`screenshots-*.json` |
| 圆角裁剪 + 多层模糊阴影 | 单层圆角 SDF 阴影可用；**多层阴影可由多次 `fill_quad` 叠加**（探针通过）；但 `Shadow` 只有 color/offset/blur_radius，**没有 spread**，blur 是 SDF 的 smoothstep 过渡半宽，不是高斯 sigma；`container.clip(true)` 不是渲染层、不做圆角裁剪，祖先 clip 下子项阴影/四边形会漏出（内置 container 阴影也漏）；需要自建 Box 绘制/clip 层或自定义 shader | `shadows-*.png`、`rounded-clip-*.png`、像素探针、`solid.wgsl` |
| 浮层 | overlay 机制存在：`Widget::overlay` 返回的浮层在窗口根层、画在基础内容之后，**能逃逸父容器裁剪**，index 大者在上（探针通过）；但锚定、避让、翻转、模态遮罩、inert、焦点陷阱、层级 token 都没有 → 定位与语义全自建 | `overlay-*.png`、像素探针、`user_interface.rs` |
| 滚动虚拟化 | `scrollable` 不虚拟化：100 行内容高 3200，10,000 行构建+布局 555 ms（debug + tiny-skia，5 次取中位数；100 行 5.10 ms、1,000 行 51.88 ms）；虚拟化原型（10,000 逻辑项只实现 12 项）6.97 ms。`on_scroll(Viewport)`、`scroll_to`、`sensor`、`responsive` 可用来搭自建虚拟列表；稳定 key、可变高度回填、逻辑焦点/选区、无障碍总数都要自建 | `list-bench.json`、`scrollable.json`、`virtual-list-1x-tiny-skia.png` |
| Box / 布局 / 测量 / 塑形归属 | iced 的布局是单阶段 `Widget::layout(limits) → Node`；`Length` 只有 Fill/FillPortion/Shrink/Fixed，没有 min/max、margin、Baseline、SpaceBetween；容器边框不占内容偏移（padding 10 + border 4 → 子项偏移 10，不是 14）；Fixed 子项被父约束夹住（声明 160×160 实际 120×80）；阴影不参与布局；文本塑形/断行归 cosmic-text。**格律的 Box 协议与排版层必须自建**，iced 提供绘制原语（quad/border/shadow/text/image/canvas/shader） | `layout-geometry.json`、`layout-overflow.json`、源码 |
| 时钟 / 减少动态效果 | 没有虚拟时钟：`iced_test` 用真实 `Instant`，`screenshot(duration)` 真 sleep；`thread-pool` 后端下 `iced::time::every` 不存在（需要 tokio/smol 特性）。动效运行时与可注入时钟要自建；减少动态效果在 iced/winit 无 API，Windows `SPI_GETCLIENTAREAANIMATION` 读路径已验证可用（本机 true → reduced_motion=false），宿主读入后注入 | `os-motion.json`、`reduced-motion-grep.txt`、源码 |
| 邮件正文嵌入 | **无 HTML/webview 集成**；RGBA 缓冲嵌入桥验证通过：`image::Handle::from_rgba` 显示四象限纯色，像素与输入完全一致。`iced_wgpu::Renderer` 不公开 device/queue/adapter，不能直接共享外部引擎的 wgpu 设备；`shader` 组件可在 iced 自己的设备内跑自定义管线。现实路线是外部 HTML 引擎离屏渲染成 RGBA 再贴图（静态正文可行；选区/链接/无障碍/缩放自建），或早期降级 | `embed-1x-tiny-skia.png`、像素探针、源码 |

**对 M3 的初步建议**：iced 作为“窗口 + GPU/CPU 渲染 + 事件/IME/剪贴板 + 文本塑形原语”的底座是成立的；格律的 Box、排版、编辑内核、焦点、无障碍、浮层宿主、虚拟列表、动效与减少动态效果都必须建在适配层里，这与设计里“基座承担”的定位一致，但工作量不小。截图回归建议以 tiny-skia 为基准渲染器（逐字节），wgpu 用于交叉验证并给容差；同机确定性成立，跨 GPU/驱动仍需在 M3 定容差或统一参考渲染器。

**需要设计决定或向 lead 报告的事项**：

1. **阴影模型冲突**：elevation.md §3 要求 blur 为“高斯模糊的标准差 sigma”并支持 spread；iced 内置阴影是 SDF smoothstep 近似、无 spread。是改设计文档（接受近似并去掉 spread），还是自建 wgpu shader/绘制层实现真高斯与扩张？（iced 的 `shader` 组件与 `fill_quad` 让后者可行，但成本与风险明显增加。）
2. **圆角裁剪**：iced 没有圆角裁剪，`container.clip` 也不是真正的绘制层裁剪；格律 Box 的“内容裁剪到内圆角”必须自建（自定义 widget/shader/mask）。需要确认 M4 Box 的绘制层如何落地。
3. **AccessKit/UIA 桥**：iced 不提供任何语义；要么在适配层自建语义树并接 AccessKit Windows 适配器（`raw_id` 可取 HWND），要么评估 vendor/修改 iced_winit 把 accesskit_winit 接进事件循环。工作量与风险要计入选型。
4. **固定 CJK 字体**：当前中文回退用系统 Microsoft YaHei UI；跨机器确定性必须随应用打包一款开源 CJK 字体（字体与许可证由主题任务与作者定）。实验里的回退截图不作为跨机器基线。
5. **邮件正文早期降级**：建议 M3 明确接受“静态图片/纯文本降级”而不是期望 iced 原生嵌入 HTML。

## 3. 环境与版本

- 机器：`LAPTOP-SOU5D0PL`，Windows 11 专业版 `10.0.26300`，i7-11800H（8C/16T），GPU：NVIDIA GeForce RTX 3050 Laptop（驱动 32.0.16.1091）+ Intel UHD Graphics。
- 工具链：rustc 1.99.0（b940084d7 2026-09-28），cargo 1.99.0；宿主 `x86_64-pc-windows-msvc`。
- iced：**0.14.0**（crates.io 最新稳定版，2025-12-07 发布，MIT，rust-version 1.88）。文档写 iced 0.14，与 crates.io 一致，无需改选候选。
- 实验锁文件解析到的相关版本：iced 0.14.0、iced_core 0.14.0、iced_runtime 0.14.0、iced_program 0.14.0、iced_graphics 0.14.0、iced_renderer 0.14.0、iced_wgpu 0.14.0、iced_tiny_skia 0.14.1、iced_widget 0.14.2、iced_winit 0.14.1、iced_test 0.14.0、iced_selector 0.14.0、wgpu 27.0.1、winit 0.30.13、cosmic-text 0.15.0、fontdb 0.23.0、harfrust 0.3.2、swash 0.2.11、unicode-linebreak 0.1.5、tiny-skia 0.11.4。
- 证据：[evidence/version/crates-io-query.json](../../../experiments/iced/evidence/version/crates-io-query.json)、[resolved-versions.txt](../../../experiments/iced/evidence/version/resolved-versions.txt)、[environment.txt](../../../experiments/iced/evidence/logs/environment.txt)。

## 4. 实验工作区与复现

工作区结构、每个文件职责见 [experiments/iced/README.md](../../../experiments/iced/README.md)。要点：

- `experiments/iced/Cargo.toml` 自带 `[workspace]`（`members = ["precheck"]`，`resolver = "3"`），不加入根 workspace；根 `Cargo.toml`/`Cargo.lock` 零改动，工作区内的 `Cargo.lock` 独立提交。
- 探针 crate `iced-precheck` 依赖：`iced 0.14.0`（关闭默认特性，开启 `wgpu`、`tiny-skia`、`crisp`、`web-colors`、`thread-pool`、`advanced`、`image`、`svg`、`canvas`）、`iced_test 0.14.0`、`iced_graphics 0.14.0`、`image`/`png`/`sha2`/`serde_json`、Windows 下 `windows-sys 0.61`（读取减少动态效果设置）。
- 页面：`pages.rs` 里有 8 个固定页面（typography、rounded-clip、shadows、overlay、embed、layout、virtual-list、forms）；`widgets.rs` 里有自定义的多层阴影 widget 与浮层宿主；`main.rs` 是真实窗口探针（`--page forms`、`--page virtual-list`、`--clipboard-selftest`）。
- 一键复现（在 `experiments/iced` 下）：

```powershell
cargo build
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/run-precheck.ps1
```

脚本依次跑：tiny-skia 下全部测试（单线程）→ tiny-skia 截图与像素探针跑两遍比跨进程哈希 → wgpu 截图与跨后端对比 → `os-probe` → `bench-list` → 真实窗口剪贴板自检与 UIA 冒烟。日志在 `evidence/logs/`，截图在 `evidence/screenshots/`。单独命令见 README。

预检工具链本身的注意点（细节见各节与 README）：

- **无头测试并行 + wgpu 会偶发崩溃**：不设 `ICED_TEST_BACKEND` 并行跑 `tests/text_input.rs`，3 次里 1 次以 `0xc0000005 STATUS_ACCESS_VIOLATION` 退出；单线程通过，`ICED_TEST_BACKEND=tiny-skia` 并行 0.05 秒通过。因此脚本固定用 tiny-skia + `--test-threads=1`。
- `iced_test::Simulator::snapshot` 固定 2x 缩放；想要任意缩放要自己用 iced_runtime 的 `UserInterface` + `Headless` 渲染器（本工作区的 `harness.rs` 就是这样做的），或用 `iced_test::screenshot(program, theme, viewport, scale_factor, duration)`。
- `iced_test::screenshot` / `Emulator` 用真实时间等 `duration`；`Emulator` 的 `LoadFont` 是 `// TODO`，且创建渲染器时不加载 `settings.fonts`（只有 `Simulator` 会加载并设默认字体）。本实验直接用全局字体系统与已编译进 iced_graphics 的 Fira Sans。
- Fira Sans 在本实验可用，是因为 `iced_test` 打开了 `iced_renderer/fira-sans`（特性在依赖图中统一）；产品 crate 不用 `iced_test` 时需显式开启 `fira-sans` 或随包带字体。

## 5. 逐项记录

### 5.1 中文排版与字体回退

**做了什么**：`Page::Typography` 页面绘制标题/正文/混排、Fira Sans 中文字符、emoji 与组合字符、固定宽度中文长段、长 URL、`Shaping::Basic` 中文、`Shaping::Auto` 与 `Shaping::Advanced` 的 ASCII 行；在 1x/1.25x/1.5x/2x 截图；用 Simulator 读几何高度；枚举 iced 全局字体系统里的族名；对照 `iced_graphics` 与 cosmic-text 源码。

**结论**：

- 中文在 Fira Sans 下正常回退显示（系统 Microsoft YaHei UI/相关 face，共 160 个族名，其中 Microsoft YaHei UI 6 个 face、Microsoft YaHei 3 个、Segoe UI 24 个、Segoe UI Emoji 1 个、SimSun 1 个、Fira Sans 1 个、Iced-Icons 1 个）；彩色 emoji（😀、家庭序列）在 tiny-skia 截图里正常显示。
- Fira Sans 中文字符回退正常；但若用 `Shaping::Basic`，中文显示为缺字方框——与源码注释一致：Basic “No shaping and no font fallback”。
- `Shaping::Auto`（默认，未开 basic/advanced-shaping 特性时）对纯 ASCII 文本走 Basic，对非 ASCII 走 Advanced（`iced_graphics/src/text.rs to_shaping`）。因此默认的纯英文文本不做 kerning/连字与字体回退；要满足 typography.md“默认开启 kerning 与常用连字”，应统一显式设置 `Shaping::Advanced`，或在产品 crate 开启 `advanced-shaping` 特性。
- 回退机制：`iced_graphics::text::font_system()` 是进程级 `OnceLock<RwLock<FontSystem>>`，构造时用 `cosmic_text::FontSystem::new_with_fonts([Iced-Icons, (fira-sans 时) FiraSans])`；cosmic-text 会先 `db.load_system_fonts()` 再加载内置字体，并使用 `PlatformFallback`。Windows 的 PlatformFallback（`cosmic-text-0.15.0/src/font/fallback/windows.rs`）把 Han 脚本按 locale 映射到 Microsoft YaHei UI（简体）、MingLiU_HKSCS、Microsoft JhengHei UI、Yu Gothic 等，common fallback 为 Segoe UI / Segoe UI Emoji / Segoe UI Symbol / Segoe UI Historic。**这不是格律要求的“每个字体族一条有序回退链”**：`Font` 只有一个 `Family`，全局 FontSystem 的构造与回退表不可通过 iced 公共 API 配置。
- cosmic-text 0.15 依赖 fontdb、harfrust、swash、skrifa、unicode-bidi、unicode-linebreak、unicode-segmentation；断行规则来自 unicode-linebreak（UAX #14）与 shaping 的断点计算。中文长段在 300dp 宽、字号 15、行高 22 下测得 88dp（4 行）；长 URL 在 220dp 宽下 `Wrapping::WordOrGlyph` 测得 54.6dp（3 行），没有硬切。
- 缺的 API：Text 的公共方法只有 size/line_height/font/width/height/align/shaping/wrapping/color/style 等；**没有省略号、max_lines、tracking/字距、基线的公共访问**（全 crate 检索 `ellipsis|Ellipsis|max_lines|max_rows|baseline`，仅 `text/rich.rs` 内部有 baseline 变量）。行高支持 `LineHeight::Relative` 与 `Absolute`；对齐只有 Start/Center/End（左右）。排版文档要求的 ellipsis、max_lines、tracking、baseline、首行基线、行盒结果都需要自建。
- 字重：全局字体系统里 Fira Sans 只有 1 个 face（Regular）。请求 Semibold 不报错，由 cosmic-text 在族内选最近字重；没有“缺少指定字重时显式警告”的 iced 接口（typography.md §2.2 需要我们在自己的字体注册层做）。
- 确定性影响：回退依赖系统字体，跨机器无法保证相同字形与度量。工程基座要求随包字体；当前截图只证明机制，不作为可移植基线。

**对 M4 的含义**：排版层必须自建“字体注册 + 显式回退链 + 省略/截断/基线/测量/行盒”。可行路线有二：一是继续用 iced 的全局 FontSystem（只能吃 PlatformFallback，回退链不可控）；二是引入 `cosmic-text 0.15` 作直接依赖，用 `FontSystem::new_with_locale_and_db_and_fallback(locale, db, 自建 Fallback)` 构造自己的字体系统（`Fallback` trait 是公开的，`new_with_locale_and_db_and_fallback` 也是公开的），自行塑形/断行/测量，再用 iced 的文本/quad 原语或自定义 widget 绘制。后者更符合 typography.md 的字体角色与回退链要求，但要自己接绘制与缓存。

**证据**：[typography-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/typography-1x-tiny-skia.png)、[typography-2x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/typography-2x-tiny-skia.png)、[typography-geometry.json](../../../experiments/iced/evidence/logs/typography-geometry.json)、[screenshots-tiny-skia.json](../../../experiments/iced/evidence/logs/screenshots-tiny-skia.json) 的 `fonts` 与 `pages.typography`。

### 5.2 IME 组字、选区、剪贴板与撤销重做

**做了什么**：在 Simulator 里给 text_input 发送 IME Opened/Preedit/Commit/Closed 与键盘事件（End、Backspace、Shift+方向、Ctrl+A、Ctrl+Z/Y/Shift+Z），收集 `on_input` 消息；真实窗口里用 `iced::clipboard::write/read` 做平台剪贴板自检。源码对照 `iced_winit/src/conversion.rs`、`iced_winit/src/window.rs`、`iced_widget/src/text_input.rs` 及 `text_input/{editor,cursor,value}.rs`。

**结论**：

- **事件通路完整**：`iced_winit` 把 winit 的 `Ime::Enabled/Preedit/Commit/Disabled` 映射为 `input_method::Event::{Opened, Preedit(String, Option<Range>), Commit, Closed}`（conversion.rs 约 320–327 行）；文本输入类 widget 在 `update` 里处理 `Event::InputMethod`，并把光标矩形与 preedit 通过 `Shell::request_input_method(InputMethod::Enabled { cursor, purpose, preedit })` 报告给运行时；`iced_winit::window` 用 `set_ime_allowed`、`set_ime_cursor_area(x,y,w,h)`、`set_ime_purpose` 告诉 winit 候选框锚点与用途（窗口需聚焦）。
- **preedit 的显示位置**：text_input 自己**不**画 preedit（`text_input::draw` 只把 preedit 用于决定空值时显示 placeholder 还是 value；`input_method()` 把 preedit 交给平台）。preedit 由 `iced_winit/src/window.rs` 的 `Preedit` 覆盖层画在输入法光标矩形附近（以 `cursor.position() + (0, cursor.height)` 为锚、上沿按 preedit 高度回退，夹在视口内），白底、文本色、2px 下划线、选区用背景色反转；`request_input_method` 在每次更新时重算它。也就是说它是窗口壳的 over-the-spot 覆盖层，不在控件文本流里；候选窗口锚定由 `set_ime_cursor_area` 负责。无头 `iced_test` 不经过 `iced_winit`，所以 Simulator 快照看不到这个覆盖层。
- **缓冲区语义**：Preedit 只更新 `state.preedit`，不发 `on_input`；Commit 调 `editor.paste` 后发一次完整文本（测试收到恰好 `Input("你好")`）；Closed 清空 preedit，不发消息（测试消息为空）。winit 通常在 Commit 前发一次空 preedit，测试按这个序列通过。
- **风险**：`text_input::update` 处理键盘事件时**不检查 preedit 是否处于组字中**，`iced_winit` 也不抑制组合期间的 KeyboardInput。若真实 Windows IME 在组字时仍把方向键/退格/Enter/字母键作为普通键盘事件送达，这些键可能被 text_input 或应用快捷键先消费。需要用微软拼音在真实窗口里验证组字期间按 Enter/Esc/数字/方向键/退格的行为；如果确有抢键，需要在我们的输入接线里拦截，或改 iced_winit（workspace patch），不能只靠 widget 配置。
- **选区与 grapheme**：`text_input::Value` 用 `unicode_segmentation::graphemes(true)` 存 grapheme 序列，光标/选区以 grapheme 下标计。测试确认：初始 `"👨‍👩‍👧"` 按 End 再 Backspace → `Input("")`（整个 ZWJ 家庭 emoji 作为一个 grapheme 删除）；初始 `"e\u{0301}x"` 按 End 再 Backspace → `Input("e\u{0301}")`（只删 x）；`"abcdef"` 上 Shift+Left 两次再 Backspace → `Input("abcd")`；Ctrl+A 后键入 `z` → `Input("z")`。注意 Simulator 的按键修饰键要通过 `ModifiersChanged` 事件先更新内部状态，`KeyPressed` 上的 modifiers 字段不参与 text_input 的快捷键判断。
- 指针选区：源码支持按下定位光标（最近 grapheme 边界）、拖动扩展选区（拖出控件仍追踪）、双击选词、三击选整行；点击空白定位到最近位置。没有多选/多光标。
- **撤销/重做缺失**：`text_input` 与 `text_editor` 中都没有 undo/redo/history 相关代码；测试里 `"abc"` 键入 `d` 后按 Ctrl+Z、Ctrl+Y、Ctrl+Shift+Z 都不产生新消息，只有 `Input("abcd")`。`text_input::Editor` 只有 insert/paste/backspace/delete；没有历史分组、事务、重做清空规则。**编辑内核与撤销栈必须自建**（text-input.md §5.3 的全部规则都要自己实现）。
- **剪贴板**：`iced_winit` 用 `window_clipboard` 连接平台剪贴板，`iced_core::clipboard::Clipboard` trait 提供 `read/write`；text_input 处理 Ctrl+C/X/V（读回文本会过滤控制字符，单行场景未做“换行/制表符转空格”，与 text-input.md §5.1 的规则有出入，需要自己接线或包装）。测试中 Simulator 用的是 `clipboard::Null`，text_input 的 Ctrl+C/V 路径未自动验证；真实窗口里 `iced::clipboard::write` + `read` 自检输出 `CLIPBOARD_SELFTEST: PASS`。真实 Ctrl+C/Ctrl+V 交互建议人工补测。
- 其他与设计文档的差异：text_input 通过 `on_input(String)` 受控更新，没有文本 offset（字节/UTF-16）供外部编辑内核使用，也没有选区/光标状态的外露 API（State 的 cursor 是内部类型）；TextArea 用 `text_editor`（cosmic-text 的 Editor），有 IME 处理与 Action/Motion，但同样没有撤销/重做，选区模型也不是格律的 anchor/focus。因此不应直接把内置 text_input/text_editor 当格律的编辑内核；应自建编辑内核，再自己画光标/选区/preedit（可复用 iced 的事件、剪贴板、文本绘制与 IME 覆盖层经验）。

**证据**：[ime.json](../../../experiments/iced/evidence/logs/ime.json)、[grapheme-selection.json](../../../experiments/iced/evidence/logs/grapheme-selection.json)、[undo-redo.json](../../../experiments/iced/evidence/logs/undo-redo.json)、[clipboard-selftest.stdout.txt](../../../experiments/iced/evidence/logs/clipboard-selftest.stdout.txt)。

### 5.3 AccessKit 与 UI Automation

**做了什么**：在 iced 0.14 系列全部 crate 源码里检索 accesskit/accessibility；用真实窗口（`--page forms`，含 text_input 与 button）配合 `scripts/uia-probe.ps1` 用 `System.Windows.Automation` 枚举 UIA 树（用 EnumWindows 找可见窗口，避开 winit 的隐藏事件窗口）。

**结论**：

- **iced 0.14 没有任何无障碍语义或 AccessKit 集成**：10 个 iced crate 的源码检索 0 命中，依赖里也没有 accesskit；grep 记录见 [accesskit-grep.txt](../../../experiments/iced/evidence/logs/accesskit-grep.txt)。
- 真实窗口 UIA 树：根节点 `ControlType.Window`，name `iced precheck`，class `Window Class`；`descendant_count=0`，`ControlType.Button/Edit/Text count=0`，`ControlViewWalker.GetFirstChild` 为空。也就是窗口里的 button、text_input、文本对 UI Automation 完全不可见，Narrator 读不到控件、点不到输入框。
- 可以做桥接，但成本在格律这边：
  - iced 提供 `window::raw_id(window::Id) -> Task<u64>`（`iced_runtime/src/window.rs:449`），Windows 上可取到 HWND；这给 AccessKit Windows 适配器或自写 UIA Provider 提供了挂载点。
  - iced 不提供语义节点、角色、名称、值、状态、动作、焦点/模态/inert 的树，也没有全局焦点管理器（只有 `focusable` 操作与 `focus_next/focus_previous/focus/unfocus` 这类“操作”；Tab 分发、焦点环、模态焦点陷阱、归还都是应用的事）。`iced_winit` 独占 winit 事件循环，没有给外部预置 `accesskit_winit` 的回调钩子；要接 `accesskit_winit` 需要 vendor/修改 iced_winit；接 `accesskit_windows` 则可在拿到 HWND 后自行驱动适配器，但节点树与动作回传（Invoke/SetValue 等）仍要接到格律的命令/状态逻辑。
  - crates.io 上 `accesskit_windows 0.24.0`（MIT OR Apache-2.0）及 `accesskit 0.24.x` 生态可用（本机 cargo 缓存里也有 accesskit 0.24.1）。结论是“能做，但要按 accessibility.md §8 自建语义树并写平台桥”，没有开箱即用的底座语义。
- 对 M3 的含义：AccessKit/UIA 的桥接工作量应计入 iced 的选型成本；Narrator 冒烟在 iced 上只有先做了自建桥才有意义。GPUI 若自带 AccessKit 支持，这会是 GPUI 的一个相对优势。

**证据**：[accesskit-grep.txt](../../../experiments/iced/evidence/logs/accesskit-grep.txt)、[uia-tree.txt](../../../experiments/iced/evidence/logs/uia-tree.txt)、[uia-probe.log](../../../experiments/iced/evidence/logs/uia-probe.log)。

### 5.4 DPI 与缩放

**做了什么**：用 `harness::render` 在以 1.0、1.25、1.5、2.0 的 scale_factor 下渲染全部页面（逻辑视口固定），记录物理尺寸与哈希；查 `iced_winit` 的 `ScaleFactorChanged` 转换与 `Application::scale_factor`/`Program::scale_factor` 的用途。

**结论**：

- 逻辑视口 760×620 的 typography 页在 1.25/1.5/2.0 下得到 950×775、1140×930、1520×1240 的物理截图；各页都按 `round(logical × scale)` 精确放大（见 `screenshots-tiny-skia.json` 各页 `width/height`）。各缩放哈希不同，字形/圆角/阴影按缩放重新栅格化，不是位图拉伸。
- 系统 DPI 来源：winit `WindowEvent::ScaleFactorChanged` → `iced_winit` 转成 `window::Event::Rescaled(f32)`（conversion.rs:352）。渲染器以窗口 scale factor 作为物理/逻辑换算，几何与字体尺寸都按逻辑单位乘该因子。
- **没有应用级 UI 缩放/UiScale 概念**：`Application::scale_factor(f)` 只是创建窗口时传给 winit 的初始 `scale_factor`（`Program::scale_factor` 在 `iced_winit/src/lib.rs:1392` 的 `CreateWindow { scale_factor: program.scale_factor(id) }` 里被使用），不是运行时“系统 DPI × 应用缩放”的合成。因此格律的 `UiScale` 必须由度量层计算：把 app zoom 乘进逻辑长度（间距、字号、圆角、阴影参数等）后再交给 iced；系统 DPI 的窗口缩放由 iced 负责。这也意味着“跨显示器整窗重建”需要监听 `window::Event::Rescaled` 并用格律自己的重排/重建逻辑来响应，不能只靠 iced 自动完成。
- crisp 特性（本次开启）：`container::Style::snap` 默认 `cfg!(feature = "crisp")`，四边形/文字有像素对齐选项；我们的阴影/探针页面多设 `snap: false` 以观察原始几何。布局全程逻辑浮点（几何证据中可见 586.5 这样的高度）；按物理像素取整与 hairline 语义要由格律的绘制适配层自己定义，iced 没有 hairline token。
- 未自动验证：跨显示器拖动窗口触发 `Rescaled` 后整窗重建、200% 系统 DPI 下真实窗口位图与 1dp/hairline 取整。无头测试只覆盖了给定 scale_factor 的渲染与物理尺寸。

**证据**：各页多缩放哈希见 [screenshots-tiny-skia.json](../../../experiments/iced/evidence/logs/screenshots-tiny-skia.json) 的 `pages.*.*`；源码位置 `iced_winit/src/conversion.rs:352`、`iced_winit/src/lib.rs:1392`、`iced-0.14.0/src/application.rs` 的 `scale_factor`。

### 5.5 截图确定性

**做了什么**：本工作区 `harness.rs` 直接调用 iced_runtime 的 `UserInterface::build/update/draw` 与 iced_renderer 的 `Headless` 渲染器，允许指定 `wgpu` 或 `tiny-skia` 后端、逻辑视口与 scale factor；`bin/screenshots.rs` 对全部 8 个页面、4 个缩放分别渲染并计算 RGBA SHA-256，同进程对 4 个页面连续渲染 3 次比较哈希；再把整个截图 JSON 跨进程跑两遍比较；另外用另一后端渲染同一组页面并逐像素比较。

**结论**：

- 同进程重复：tiny-skia 与 wgpu 各自对 typography/rounded-clip/shadows/overlay 连续 3 次哈希完全一致（`determinism.consistent = true`）。
- 跨进程：tiny-skia 两次运行的整套截图 JSON 文件 SHA-256 相同（`C71E1FA0…FCA`）；wgpu 两次运行的 32 个“页面×缩放”哈希 32/32 相同（`determinism-wgpu-across-process.txt`）。即在本机（固定字体/固定尺寸/固定缩放）两后端各自可重复。
- **跨后端不逐像素一致**（1x，tiny-skia vs wgpu；同尺寸）：typography 13,903 个像素不同，最大通道差 2；embed 814 个像素，最大差 2；rounded-clip 92 个像素，最大差 2；shadows 19,280 个像素，最大差 15；overlay 7,976 个像素，最大差 28。差异集中在抗锯齿边缘与阴影/圆角混合处；纯色几何（embed 四象限中心、overlay 内部纯色）一致。数据见 `screenshots-tiny-skia-run1.json` 的 `backend_compare`。
- 因此“截图回归”可行，但需选基准渲染器并定容差：建议 tiny-skia（CPU、跨进程逐字节稳定、无需 GPU、测试快）作为 PR 门禁基准；wgpu 做交叉检查或按像素差/最大通道差（当前观察到最大 28）给容差。跨 GPU/驱动以及不同机器系统字体下的一致性本次未验证；固定 DPI、固定窗口、随包字体的要求见 engineering-foundation §3。
- 无头测试的环境变量：`Simulator` 读 `ICED_TEST_BACKEND` 选后端；`Emulator`/`iced_test::screenshot` 创建渲染器时传 `None`（先 wgpu，失败回退 tiny-skia），且 `Simulator::snapshot` 固定 2x。要自定义缩放或强制后端，请用本工作区的 `harness` 模式（或仿照它直接调 `Headless::new(.., backend)` 与 `renderer.screenshot`）。
- 多线程并行创建 wgpu 无头实例在本机偶发 `0xc0000005`（见第 4 节）；测试环境应强制 tiny-skia 或串行化。

**证据**：[determinism-across-process.txt](../../../experiments/iced/evidence/logs/determinism-across-process.txt)、[determinism-wgpu-across-process.txt](../../../experiments/iced/evidence/logs/determinism-wgpu-across-process.txt)、[screenshots-tiny-skia-run1.json](../../../experiments/iced/evidence/logs/screenshots-tiny-skia-run1.json)、[screenshots-wgpu-run1.json](../../../experiments/iced/evidence/logs/screenshots-wgpu-run1.json)、各页 1x/2x PNG 与 `*-compare-*.png`。

### 5.6 圆角裁剪与多层模糊阴影

**做了什么**：`Page::RoundedClip`、`Page::Shadows`、`widgets::LayeredShadow`；在 1x/2x 截图并用探针读取关键逻辑坐标的像素；对照 iced 的 `Shadow`/`Border`/`Quad`、`container::draw/draw_background`、`iced_tiny_skia` 与 `iced_wgpu` 的 quad/阴影着色器。

**结论**：

- **阴影数据模型**：`iced_core::Shadow { color: Color, offset: Vector, blur_radius: f32 }`；没有 `spread`，`container::Style`（以及自定义 widget 调用的 `renderer::Quad`）每个 quad 只有一个 shadow。所以要“接触阴影 + 环境阴影”多层，必须自己对同一个圆角矩形多次 `fill_quad`（每次只画阴影、透明背景），最后画表面；`widgets::LayeredShadow` 这样做成功：两层阴影叠加后的像素比单层更沉（380,102 处 = [194,197,200]，130 处回到画布 [236,239,244]），表面与阴影在 1x/2x 下都正确。
- **模糊语义**：wgpu 的 `solid.wgsl` 用圆角矩形 SDF：`shadow_alpha = 1 - smoothstep(-blur_radius, blur_radius, max(shadow_dist, 0))`，在阴影偏移后的形状内部是常数 0.5、外部按 2×blur 带宽衰减；`blur_radius` 不是高斯 sigma，也没有 spread。tiny-skia 的 quad 阴影也是自己的 SDF 近似（`iced_tiny_skia/src/lib.rs` 约 67–120 行）。也就是说 elevation.md §3 的“blur 为高斯模糊标准差 sigma + spread”不能由 iced 内置阴影原样表达。单层阴影可作近似，但阴影看起来略“方/硬”（单一 0.5 平台 + 边缘过渡）；截图 [shadows-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/shadows-1x-tiny-skia.png) 可直观看到。
- **阴影不参与布局**：Simulator 几何显示带阴影的 `shadow-single` 仍是 200×80、`shadow-clip` 仍是 200×80，与无阴影时一致。
- **祖先裁剪**：`container.clip(true)` 的实现（`iced_widget/src/container.rs:338-372`）只是把 `bounds ∩ viewport` 作为新的 `viewport` 传给子 widget，不建立渲染层。`container::draw_background` 不接受 viewport，直接按完整 bounds 画背景和阴影。探针 `shadow-clip`（200×80，clip=true，内含 120×48 带 offset 24/blur 20 阴影的卡片）下方 y=208 处（clip 盒底在 y=204）像素 = [226,229,233]，比画布 [236,239,244] 暗，阴影漏出了裁剪盒——内置 container 的阴影在祖先 `clip(true)` 下不会被裁掉。真正用 `renderer.with_layer` 建立矩形裁剪层的是 `scrollable`（`scrollable.rs:1187` 等）、`stack`（`stack.rs:352`）、`float` 覆盖层（`float.rs:322`）、`pane_grid`、`viewer`、`text_input` 选区；这些层裁剪也是轴对齐矩形，不是圆角。
- **圆角裁剪**：`container.clip(true)` 不论 `border.radius` 多大，都只给子项一个矩形 viewport。探针 `clip-rounded`（240×140、圆角 24、clip=true）里，位于左上角的 80×80 红色子块在 (22,22) 的像素仍是红色 [217,58,58]（按圆角几何那里应在圆外）——没有任何圆角裁剪。要有圆角裁剪，只能自建：自定义 widget/shader 绘制带圆角的 mask/片段、或在渲染器层用 SDF clip（iced 的 `fill_quad` 自带圆角 SDF 只作用于自己这个 quad，不能裁子项）。这是 Box 绘制层（box-model §5、elevation §5）必须在 M4 自建的部分。
- **Fixed 子项不会溢出而是被夹住**：`clip-overflow` 卡片 120×80，里面声明 Fixed(160×160) 的橙色子项，Simulator 读到子项实际矩形 120×80（`layout-overflow.json`），截图 (150,370) 是画布色而不是橙色。iced 的 `Length::Fixed` 在父约束内被夹到 max；这与 box-model §2.2 “保留最小尺寸并产生可检测的溢出”的语义不同，overflow 检测/报告要自己做。
- DPI：着色器把 shadow offset/blur 乘 `globals.scale`，tiny-skia 按 scale 变换；1x/2x 截图里阴影随缩放重算，不是位图放大。跨后端阴影差异最大（19,280 像素、最大通道差 15），与实现算法不同有关。

**对 M4 / 选型的含义**：渲染原语够用（`fill_quad` 带 border+radius+shadow、`with_layer` 矩形层、`with_transformation`、`shader` 组件可写自定义管线），但“圆角矩形上的多层模糊外阴影 + 圆角裁剪 + 内圆角”在 iced 内置能力下不完整：多层可叠加、无 spread、模糊非高斯、clip 非圆角。要么自建 Box 绘制层/自定义 shader（工作量与风险要进 M4 估算），要么按 AGENTS 规则先改 elevation.md (§3/§5) 与 box-model.md (§5) 接受近似，再改代码与测试；这属于设计决定，已列入向 lead 报告事项。

**证据**：[shadows-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/shadows-1x-tiny-skia.png)、[shadows-2x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/shadows-2x-tiny-skia.png)、[rounded-clip-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/rounded-clip-1x-tiny-skia.png)、[rounded-clip-2x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/rounded-clip-2x-tiny-skia.png)、[screenshots-tiny-skia.json](../../../experiments/iced/evidence/logs/screenshots-tiny-skia.json) 的 `pixel_probes`、[layout-overflow.json](../../../experiments/iced/evidence/logs/layout-overflow.json)。

### 5.7 浮层

**做了什么**：`widgets::OverlayHost` 实现 `Widget::overlay`，返回 `overlay::Element`；两个宿主嵌在一个 `clip(true)`、圆角 16 的容器里，浮层分别放在窗口坐标 (180,70,180×80)（index 2.0，蓝/橙）与 (240,40,140×70)（index 1.0，绿/白），与基础红色块和裁剪盒重叠；截图并读取像素。源码对照 `iced_core/src/overlay.rs`、`user_interface.rs` 的 `draw/update`、内置 tooltip/pick_list/combo_box 的 overlay 用法、`float.rs`。

**结论**：

- `UserInterface::draw` 先画基础树，再把 `Widget::overlay` 返回的浮层按 index 在窗口层画一次（`overlay::Nested`/`Group`）；浮层不受父容器裁剪。探针像素：蓝浮层外侧带 (186,100) = [47,111,214]；绿浮层 (300,48) = [46,158,91]；两浮层重叠处 (300,75) 是蓝色（index 2.0 的 A 在上）、(300,105) 是橙色（A 的内嵌色块在上）——**index 大的画在上面得到验证**；裁剪盒外的 (400,130) 是画布色（那里没有浮层）；基础红色块 (100,50) 仍为红。浮层上的阴影也正常画出（截图可见）。
- 浮层仍受窗口根层范围限制（根 viewport 是全窗口）；它不是独立 HWND，也不离屏；这与 overlays.md 的“窗口级浮层宿主”在绘制层面对齐。
- 内置机制：`overlay::Element/Group/Nested` 提供了在 widget 树之外绘制和接收事件的通道；`tooltip`、`pick_list`、`combo_box`（下拉）、`menu`、`stack`、`float` 都基于它（`float` 用 index = scale×0.5，并把内容按 viewport translate/scale）。`opaque` 辅助可用于 Stack 层阻断鼠标穿透。
- 缺的：**没有锚定引擎**（按视口测量、上/下/左/右候选、翻转、平移、最大宽高、重新定位、AnchorLost），**没有窗口级 overlay host 组件**（浮层由各 widget 的 `overlay()` 返回；宿主与生命周期要自建），**没有模态遮罩/焦点陷阱/inert/关闭原因/防误触/退场生命周期**，**没有 layer token 或 z 顺序管理**（只有 f32 的 overlay `index` 与打开顺序），**没有“浮层不参与普通布局、不导致底层重排”的自动保证**（需要自建宿主）。Tooltip/Menu/Select/Dialog 的键盘约定（焦点进入/归还、typeahead、Esc、focus trap）都要自己实现。
- 结论：iced 提供了“可逃逸裁剪的窗口层绘制 + 事件分发”这块基础，但 overlays.md 的绝大多数契约（锚定、避让、层级、模态、焦点、生命周期）要自建。

**证据**：[overlay-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/overlay-1x-tiny-skia.png)、[overlay-2x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/overlay-2x-tiny-skia.png)、[screenshots-tiny-skia.json](../../../experiments/iced/evidence/logs/screenshots-tiny-skia.json) 的 `pixel_probes.overlay`。

### 5.8 滚动与虚拟化

**做了什么**：`tests/scrollable.rs` 用 Simulator 给内置 scrollable（100 行×32dp，视口 200dp）投递滚轮事件，读 translation、content_bounds 与 on_scroll 消息；`bin/bench-list.rs` 在热身之后测 100/1,000/10,000 行“构建 + 一次 RedrawRequested”的耗时，再测 `Page::VirtualList` 原型（逻辑 10,000 项、只实现 12 项）的耗时；真实窗口用 `--page virtual-list` + `scripts/scroll-probe.ps1` 尝试用 `PostMessageW` 投递 `WM_MOUSEWHEEL`。源码对照 `scrollable.rs`、`sensor.rs`、`responsive.rs`、`lazy` 特性。

**结论**：

- **内置 scrollable 不虚拟化**：100 行时 `content_bounds.height = 3200`（全部行参与布局）；滚轮 `Lines { y: -3.0 }` 后 `translation.y = 180`，`on_scroll` 收到 `Scrolled(180.0)`，即滚轮 → ScrollState → Viewport 回调 → 应用消息这条链路工作正常。
- 基准（debug 构建 + tiny-skia 无头，热身后每规模测 5 次取中位数，样本见 `list-bench.json`；样本有约 ±20% 的调度噪声；只用于说明线性趋势，不是预算）：非虚拟化 100 项 5.10 ms、1,000 项 51.88 ms、10,000 项 555.35 ms；虚拟化原型（10,000 逻辑项只实现 12 项）6.97 ms。也就是说若直接构建整列，每帧成本随 N 线性增长，10k 列表不可接受；必须自建虚拟化。
- 可用的积木：`scrollable::on_scroll(Viewport)`（`Viewport` 提供 `absolute_offset/relative_offset/bounds/content_bounds`）、`scrollable::scroll_to`/`scroll_by` 操作、`anchor_top/bottom`、`auto_scroll`；`widget::sensor`（`on_show(Size)/on_resize(Size)/on_hide/anticipate/delay`，可按稳定 key 重建）可用来在项进入视口时上报实现尺寸/可见性；`widget::responsive` 在 layout 阶段把可用 `Size` 交给闭包（可用于按容器宽度换布局/驱动虚拟化分页）；`lazy` 特性（本实验未启用）是缓存与依赖追踪，不是列表虚拟化。
- 缺的：稳定 key、固定/估计高度与可变高度回填、overscan 控制、总高度合成、插入/删除/重排后的锚定保持、逻辑焦点与选区保持（滚出视口后焦点不能被丢到根）、总数/当前索引的语义、每帧只处理可见+overscan 的契约，全都要在格律的 VirtualList/ScrollArea 层自建。scrollable 自身只负责偏移、裁剪与滚动条绘制；键盘滚动（方向键/PageUp/PageDown/Home/End）、焦点滚入视野、滚动链（内层到边界才传外层）、滚动锚定都不内置（combo_box 等个别 widget 自己处理方向键）。滚动条是 overlay 绘制并可拖动（`Scrollbar` 样式可配），但自动淡出与焦点可见性等规则要自己接。
- 真实窗口 `PostMessageW(WM_MOUSEWHEEL)` 的合成投递没有让 scrollable 移动（stdout 只有初始 `SCROLL: 0`）；这是自动化投递的限制，不代表真实滚轮不可用（无头滚轮测试已通过）。真实滚轮/触控板/键盘滚动与滚动条拖拽请按 README 的 `--page virtual-list` 人工验证。

**证据**：[scrollable.json](../../../experiments/iced/evidence/logs/scrollable.json)、[list-bench.json](../../../experiments/iced/evidence/logs/list-bench.json)、[list-bench.log](../../../experiments/iced/evidence/logs/list-bench.log)、[virtual-list-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/virtual-list-1x-tiny-skia.png)、[scroll-probe.txt](../../../experiments/iced/evidence/logs/scroll-probe.txt)。

### 5.9 Box、布局、测量与文本塑形归属

**做了什么**：`Page::Layout` 用 Simulator 读取控件最终矩形（`tests/layout.rs` → `layout-geometry.json`）：一行 520dp 内 100 Fixed + FillPortion(2) + FillPortion(3) + 120 Fixed、间距 10；一个 padding 10 + border 4 的容器内放 40×40 子项；一个 Fill + max_width(300) 的容器；一个固定 160dp 宽、中文字号 15 的换行文本容器；另有阴影/圆角裁剪页的几何。

**结论**：

- 实测几何：fixed100=(20,20,100×40)，fill2=(130,20,108×40)，fill3=(248,20,162×40)，fixed120=(420,20,120×40)——剩余空间按 2:3 分配；padding 10 + border 4 的容器内子项相对父偏移 **10**（不是 14），说明 **border 只绘制、不参与布局**；max_width(300) 生效（宽 300）；换行中文容器 160 宽下高度 58.5；阴影卡片仍是 200×80（阴影不改布局）。
- iced 的布局协议是 `Widget::layout(&mut self, tree, renderer, limits) -> layout::Node`：每个 widget 一次拿到 `Limits`（min/max）并返回含有位置/尺寸/子节点的 `Node`；`containers/Row/Column` 立即做“测量+摆放”，没有 box-model §3 那种显式的 measure/arrange 两阶段，也没有“测量阶段不读坐标、不读兄弟位置”的分离；没有首行基线字段（`Text` 公共 API 不暴露基线；`rich.rs` 内部有 baseline 变量但不是通用协议）。
- `Length` 只有 `Fill / FillPortion(u16) / Shrink / Fixed`；没有通用的 min_width/max_width/margin；容器只有 `max_width/max_height`（`container.rs` API 可见）且没有 min；对齐是 `alignment::{Horizontal::{Left,Center,Right}, Vertical::{Top,Center,Bottom}}`（Row/Column 的交叉轴对齐走 `Alignment::{Start,Center,End}`），没有 SpaceBetween、没有 Baseline 对齐、没有 flex 的 grow/shrink 语义（只有 FillPortion）。Fixed 会被父约束夹住（见 5.6）。这些与 box-model/layout-responsive 的协议有明显差异。
- 存在的布局相关 widget：Row/Column、Grid（0.14 新增的 `grid.rs`）、PaneGrid、Stack、Float、Responsive、Keyed、Space；没有 SplitPane（可基于 PaneGrid 或自建拖拽与命中）、没有 Spacer 专用 widget（`Space` 可表达 Fill 占位）、没有 Adaptive（Responsive 可按可用尺寸换成一套子树，配合自建断点）。
- 文本塑形与断行归属：`iced_graphics::text` 封装 cosmic_text 的 `Buffer/Paragraph`，`Text` 布局时创建/更新 Paragraph 得到 `min_bounds` 作为测量结果；塑形库（cosmic-text 0.15，依赖 harfrust/swash/skrifa）、断行（unicode-linebreak）、双向（unicode-bidi）都在 cosmic-text 内。iced 提供 `Shaping::{Auto,Basic,Advanced}`、`Wrapping::{None,Word,Glyph,WordOrGlyph}`、`LineHeight::{Relative,Absolute}`；省略号/截断/最大行/字距/基线要自己基于 cosmic-text 的 `Buffer`/`layout_runs` 或自建排版层实现。
- 命中测试：iced 的事件分发用最终 `Layout` 的 `bounds` 与 `cursor.position_over`，与绘制同源；但“视觉上圆角外的角点是否可命中”是矩形命中，圆角命中要自己做；阴影/焦点环不参与命中（几何上本来就不进布局）。
- 结论：**格律的 Box 模型、约束传递、Hug/Fill/Fixed 与 min/max、基线、测量/排布协议不能直接拿 iced 的布局来满足**；可行路线是格律自己在适配层实现 Box 协议并决定是否把 Box 树映射成自定义 iced Widget（只复用 iced 的渲染、文本原语与事件路由），或者更彻底地在自己的 wgpu/winit 壳内排版。M4 的 Box/布局/排版工作量应在选型报告里按这一事实估算。iced 的 `layout::Limits/Node/Layout/Flex` 可作参考，但不是契约。

**证据**：[layout-geometry.json](../../../experiments/iced/evidence/logs/layout-geometry.json)、[layout-overflow.json](../../../experiments/iced/evidence/logs/layout-overflow.json)、[typography-geometry.json](../../../experiments/iced/evidence/logs/typography-geometry.json)、[layout-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/layout-1x-tiny-skia.png)。

### 5.10 时钟与减少动态效果

**做了什么**：查 iced/winit 的时钟、动画与重绘 API；查 `iced_futures` 后端的时间模块；编译验证 `iced::time::every` 在 `thread-pool` 特性下的可用性；用 `os-probe` 读取 Windows 的 `SPI_GETCLIENTAREAANIMATION` 和 `SPI_GETUIEFFECTS`。

**结论**：

- 时钟：`iced::time` 重导出 `web_time::{Duration, Instant, SystemTime}`（原生即 std 时间）与 `iced_futures::backend::default::time`。`iced_core::time::Instant::now()` 是真实时钟；`iced_test::Simulator` 用真实 `Instant::now()` 作为 `RedrawRequested` 时间，`iced_test::screenshot(program, …, duration)` 用真实 `std::thread::sleep(1ms)` 循环等 `duration`，`Emulator` 运行真实异步运行时。**没有虚拟/可注入时钟**；动效测试不能依赖 iced 的时间源，必须由格律自己的动效运行时掌握“当前时间”（测试时注入假时钟，再把过渡结果交给绘制）。
- `iced_core::animation::Animation` 是基于 `lilt` 的插值辅助（duration/easing，内部用 `Instant`），不是完整的过渡运行器；没有中断/重定向/全局时钟/完成回调等 motion.md 要求的机制。这些要在格律自建。
- `thread-pool` 后端下 `iced_futures::backend::native::thread_pool::time` 是空模块，`iced::time::every` 不存在（编译报错）；只有 `iced::time::now()`。要用 `every`/`sleep` 定时器，需要开启 `tokio` 或 `smol` 特性（引入对应运行时）。空闲不重绘是 iced 的默认行为（窗口按 `RedrawRequest::Wait/NextFrame/At` 请求帧；widget 通过 `Shell::request_redraw/request_redraw_at` 请求，`CURSOR_BLINK` 等用 `request_redraw_at` 定时）。这满足“空闲不持续渲染”和“活动动画才请求帧”的基础，但节奏要自己管。
- 减少动态效果：iced 与 winit 0.30 都没有该设置 API（grep 0 命中；winit 只有 `Window::theme()` 的明暗主题，没有动画偏好）。本机上 `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)` 读出 `true`、`SPI_GETUIEFFECTS` 读出 `true`，所以 `reduced_motion = false`；读取路径本身可用（`os-probe` 输出见 `os-motion.json`）。宿主可以在启动时读这两个值并在设置变化时重读（iced 没有暴露 Windows `WM_SETTINGCHANGE` 钩子，最省事是宿主自己轮询或监听主题事件；测试中必须注入 `MotionPreference`，不能读系统）。基座应把 `reduced_motion` 作为显式偏好输入传给动效运行时，组件不自己读系统——与 motion.md §6 一致，但要自建这个来源。
- 应用层“减少动态效果”开关：由宿主与系统设置合成后注入；iced 不参与。

**证据**：[os-motion.json](../../../experiments/iced/evidence/logs/os-motion.json)、[os-probe.log](../../../experiments/iced/evidence/logs/os-probe.log)、[reduced-motion-grep.txt](../../../experiments/iced/evidence/logs/reduced-motion-grep.txt)、编译日志与源码 `iced_futures/src/backend/native/thread_pool.rs`。

### 5.11 邮件正文嵌入可行性

**做了什么**：`Page::Embed` 生成 64×48 的四象限 RGBA 缓冲（红/绿/蓝/白），通过 `iced::widget::image::Handle::from_rgba` 交给 `image` 组件，固定 256×192、`ContentFit::Fill` 渲染并读四象限中心与画布像素；源码检查 `iced_wgpu::Renderer` 是否公开设备/队列/适配器，`shader` 组件的接入方式。

**结论**：

- **RGBA 外部缓冲显示可行且像素精确**：tiny-skia 下四个象限中心分别为 [255,0,0,255]、[0,255,0,255]、[0,0,255,255]、[255,255,255,255]，画布外 (286,70)=[236,239,244]；没有颜色空间/预乘偏移。`image` 组件支持 `width/height/content_fit/filter_method/scale/crop/border_radius` 等，适合作为“外部渲染器 → 像素缓冲 → 贴图”的桥。
- iced 0.14 **没有 HTML/webview/富文本渲染组件**，也没有公开 `iced_wgpu::Renderer` 的 `device()/queue()/adapter()`（只有 `new` 与 `screenshot` 等）；`iced_widget::shader` 提供自定义 wgpu 管线（`Program/Pipeline/Primitive/Storage`，依赖 wgpu 后端），可以在 iced 的设备/队列里做自定义 shader，但要把一个自己持有 wgpu 设备的第三方 HTML 引擎（如 Blitz）直接接进来，需要它能在 iced 的设备上渲染或共享纹理，iced 没有这样的集成接口/示例；跨设备共享纹理也不可行。
- 因此实际路线：外部 HTML 引擎把正文渲染到离屏纹理/像素缓冲 → 回读成 RGBA → `Handle::from_rgba` 显示。对静态邮件阅读可行（滚动由 iced 滚动容器负责，内容尺寸随图片固定）；但邮件正文的选区/复制、链接点击、查找、图片加载、缩放后的清晰度（图片放大是位图缩放）、无障碍都需要在格律层做命中映射/交互，复杂度高。另一条路是把 HTML 引擎的渲染接到 iced 的自定义 shader/自建 wgpu 壳里，成本更高。
- 结论：**M3 不应假设 iced 能原生嵌入邮件正文**。建议在 M3 报告中明确早期降级策略（静态图片或纯文本显示；或 HTML→图片离线渲染缓存），并把“交互式邮件正文渲染”作为上层独立子系统的后续验证项。本次只验证了 RGBA 桥，未验证任何 HTML 引擎的嵌入（Blitz 等未纳入实验）。

**证据**：[embed-1x-tiny-skia.png](../../../experiments/iced/evidence/screenshots/embed-1x-tiny-skia.png)、[screenshots-tiny-skia.json](../../../experiments/iced/evidence/logs/screenshots-tiny-skia.json) 的 `pixel_probes.embed`。

## 6. 未验证项与阻塞项

未自动验证 / 需人工或后续验证的事项：

1. **真实微软拼音 IME 交互**：组字显示（窗口壳覆盖层是否与控件风格一致）、候选框位置、组字中按 Enter/Esc/数字/方向键/退格是否被 iced 或应用快捷键抢走、组合期间失焦/切回的提交或取消、选区被 preedit 替换。当前只有事件层模拟与源码判断；需要在 `--page forms` 的真实窗口里用微软拼音人工确认（组字期间按键守卫是重点风险）。
2. **text_input 的 Ctrl+C/V/X 真实剪贴板路径**：只验证了 iced 剪贴板 API 的写读（PASS）与源码路径；没有自动化键盘组合到真实剪贴板。人工在 `--page forms` 里验证即可。
3. **多显示器 DPI 切换与 200% 系统 DPI 真实窗口**：无头渲染只覆盖 scale_factor 1.0–2.0 的给定值；跨显示器拖动窗口、`Rescaled` 后重建与 hairline/亚像素取整未验证。
4. **跨机器/跨 GPU 的截图确定性**：只在本机同一驱动下测了两种后端与跨进程；不同 GPU/驱动/系统字体的差异未验。建议 M3 在固定 Windows 镜像上确定基准与容差，并使用随包字体。
5. **Narrator / 真实读屏**：UIA 树为空已经说明未做桥时不可用；做了 AccessKit 桥之后的 Narrator 冒烟属于 M4/M5 的验收，不在本次预检。
6. **HTML 引擎嵌入**：只验证 RGBA 桥；未验证 Blitz 或其他引擎的离屏渲染到 iced 的集成、性能与交互成本。
7. **真实窗口滚轮/触控板/滚动条拖拽/键盘滚动**：无头滚轮测试通过；`PostMessageW` 合成 `WM_MOUSEWHEEL` 未生效（自动化限制），真实窗口需人工按 README 验证。
8. **固定字体资产**：未选定/打包开源 CJK 字体；当前证据依赖系统 Microsoft YaHei UI，不能作为跨机器基线。字体选型与许可证待主题任务/作者决定。

阻塞项（需要设计决定或 lead 决策）：

- **阴影契约 vs iced 内置阴影**：Gaussian sigma + spread 无法开箱满足（见 5.6）。需要决定改 elevation.md/接受近似，还是投入自建 shader/绘制层。
- **圆角裁剪**：iced 没有；需要决定 M4 Box 绘制层自建方案与成本。（同理，焦点环“不被圆角/滚动吞掉”的绘制层）。
- **AccessKit/UIA 桥**：需要决定自建 AccessKit Windows 适配器（通过 `raw_id`）还是 vendor iced_winit；工作量与风险进选型报告。
- **邮件正文早期降级**：建议明确接受降级，避免在 M3 之后才发现。
- **字体资产**：需要作者/主题任务定 CJK 字体与许可证，才能建立可移植的截图基线。

## 7. 证据索引

- 版本/环境：`evidence/version/crates-io-query.json`、`resolved-versions.txt`、`evidence/logs/environment.txt`
- 截图（tiny-skia 1x/2x，8 个页面）：`evidence/screenshots/*-tiny-skia.png`；wgpu 对比图 `*-compare-wgpu.png` / wgpu 主图 `*-wgpu.png`
- 截图数据：`evidence/logs/screenshots-tiny-skia-run{1,2}.json`、`screenshots-wgpu-run{1,2}.json`、`determinism-across-process.txt`、`determinism-wgpu-across-process.txt`
- 几何与溢出：`layout-geometry.json`、`layout-overflow.json`、`typography-geometry.json`
- IME/编辑：`ime.json`、`grapheme-selection.json`、`undo-redo.json`
- 滚动/基准：`scrollable.json`、`list-bench.json`、`scroll-probe.txt`
- 系统设置：`os-motion.json`
- 真实窗口：`clipboard-selftest.stdout.txt`、`uia-tree.txt`、`uia-probe.log`
- 源码检索：`accesskit-grep.txt`、`reduced-motion-grep.txt`、`ellipsis-grep.txt`
- 测试日志：`cargo-test.log`；构建日志 `01-cargo-fetch.log`、`02-cargo-build-lib.log`

证据均为本实验在工作树上运行生成的原始输出，除 4 处人工整理的说明（`scroll-probe.txt`、`README`、本记录、`determinism-*.txt` 的脚本汇总）外未加工。

## 8. 本次变更

- 新增实验工作区：`experiments/iced/`（`Cargo.toml`、`Cargo.lock`、`precheck/`、`scripts/`、`evidence/`、`README.md`）。
- 新增本记录：`docs/notes/2026-12-26/2026-12-26-iced-precheck.md`。
- 未改：根 `Cargo.toml`、根 `Cargo.lock`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、任何设计文档、`gelv/` 下的生产代码。
