# M3 底座选型报告：GPUI 0.3.0

> 过程记录，2026-12-26。属于 M3 底座选型决定（任务板 `task-20`；Timeline `tree-d6410adbbe657be9 / m3-report`）。分支 `task/m3-report`，worktree `D:/Project/Liyunian-worktrees/m3-report`，从 main `77138e3` 切出；该 main 已合入 GPUI 与 iced 两侧擂台。
> 关联设计：[ui-foundation.md §5–§7](../../design/liyunian-gelv/ui-foundation.md)、[foundation-scope.md §4](../../design/liyunian-gelv/foundation-scope.md)、[engineering-foundation.md §3–§5](../../design/liyunian-gelv/engineering-foundation.md)。
> 证据来源：[GPUI 预检](2026-12-26-gpui-precheck.md)、[iced 预检](2026-12-26-iced-precheck.md)、[GPUI 擂台](2026-12-26-gpui-arena.md)、[iced 擂台](2026-12-26-iced-arena.md)、[字体选型](2026-12-26-font-selection.md)；原始证据分别在 `experiments/gpui/evidence/` 与 `experiments/iced/evidence/`。

## 1. 决定

**UI 底座定为 GPUI 0.3.0**（Apache-2.0），Windows 平台后端由 `gpui_platform = "=0.3.0"` 选择 `gpui_platform_windows 0.3.0` 与 `gpui_renderer_d3d11 0.3.0`（D3D11 渲染器）；不选 iced 0.14（0.14.0，MIT）。GPUI 0.3.0 的宏要求 Rust 1.101.0，仓库根 `rust-toolchain.toml` 需由 1.99.0 抬到 1.101.0（共享文件由 lead 修改）。

决定由 lead 作出，本报告用两份预检、两份擂台记录与原始证据复核。复核结论是证据支持 GPUI 0.3.0，未发现强烈反对该决定的证据。GPUI 的已知硬伤都是真实的，必须按 §5 的应对落地：工具链抬版、子内容不随父级圆角裁剪、打包字体不能进入系统回退集合、emoji 无呈现路由且 CBDT 彩色字形不出墨、UIA 不暴露静态文本且 Dialog 映射为顶层 Window、无撤销/重做、无系统 reduced-motion 与 UiScale 来源、邮件正文原生嵌入不可用。iced 的真实优势——Rust 1.99 工具链、tiny-skia 无头截图的逐字节确定性、CBDT 彩色 emoji 可绘制、RGBA 缓冲嵌入可行——在 §4.2 如实记录；它们不足以抵消 iced 在无障碍、阴影配方、虚拟化与 Box/排版/浮层自建上的缺口。

## 2. 证据与口径

本报告引用的原始证据都来自两侧实验工作区：

- GPUI：[experiments/gpui/README.md](../../../experiments/gpui/README.md)、[evidence/arena/summary.txt](../../../experiments/gpui/evidence/arena/summary.txt)（74 条断言全部 PASS）、[evidence/analysis/summary.txt](../../../experiments/gpui/evidence/analysis/summary.txt)（预检 59 PASS / 1 项已知缺口 FAIL）。
- iced：[experiments/iced/README.md](../../../experiments/iced/README.md)、[evidence/arena/README.md](../../../experiments/iced/evidence/arena/README.md)、[evidence/arena/logs/determinism.txt](../../../experiments/iced/evidence/arena/logs/determinism.txt)、预检与 arena 的两份记录。

读下面的数字前需要知道口径差异，不能把两侧数字逐项相减当作性能对比：

- **构建与环境**：两侧性能数字全部是 **debug 构建、合成事件、同一台机器**（Windows 11 专业版 10.0.26300、i7-11800H、RTX 3050 Laptop + UHD Graphics、显示 125%）。GPUI 擂台页面是 1280×800 逻辑窗口（125% 下截图 1600×1000 物理像素）；iced 擂台是无头 1200×800 物理视口，真实窗口也是 1200×800。两侧的页面结构、初始状态与实现方式不同。
- **启动**：GPUI 的 `startup` 是进程入口到首次 `on_next_frame` 回调（3 次，未清 OS 文件缓存，不是严格冷启动）；iced 的 `boot_ms` 是主题准备完成，`first view` 是进程内到首次 view（含 winit 窗口与 wgpu 设备初始化）。两者定义不同。
- **输入与帧**：GPUI 有合成按键 dispatch → 下一帧回调（avg 6.86ms）和连续刷新帧节拍（avg 16.68ms）；iced 没有同口径的真实窗口输入延迟或帧回调测量（不暴露 `on_next_frame`，合成输入注入不稳定），其无头 wgpu 帧 27–31ms 含截图读回，不能当作输入延迟。GPUI 的输入数字是合成事件下界，不是硬件输入延迟。
- **内存**：GPUI 内存含约 42MB 打包字体字节与 D3D11 设备/字体缓存；iced 内存含 13 个 TTF 注册、wgpu 设备与四个 profile 预载快照。采样时点、粒度与进程内容不同，只用于各自 idle 与 heavy 的对照，不做跨底座绝对值结论。
- **确定性**：GPUI 是真实窗口 D3D11 的 `render_to_image` 在同机两次独立进程间的对比；iced 是无头渲染器（tiny-skia/wgpu）在同一台机器、同一驱动下的跨进程对比。两者都没有做跨机器、跨 GPU/驱动的验证。
- **未自动验证项**：真实微软拼音 IME、真实 Win32 剪贴板、Narrator/读屏、真实硬件输入延迟、跨机截图容差、跨显示器 DPI 拖动与可变高度虚拟列表，两侧都未自动覆盖；这些在 §5 与 §8 列出。

## 3. 对照清单：GPUI 0.3.0 与 iced 0.14

下表覆盖 [ui-foundation.md](../../design/liyunian-gelv/ui-foundation.md) §6 要求记录的七组事项，以及 [foundation-scope.md](../../design/liyunian-gelv/foundation-scope.md) §4 要求底座擂台先验证的 Box/布局、中文输入与文本编辑、圆角裁剪下的阴影、浮层、滚动虚拟化与 DPI。数字与结论都取自 §2 的记录与原始证据，未做外推。

| 检查项 | GPUI 0.3.0 | iced 0.14 | 证据 |
| --- | --- | --- | --- |
| 版本、来源、许可与工具链 | `gpui 0.3.0`（Apache-2.0，2026-12-09）；必须显式加 `gpui_platform = "=0.3.0"`，Windows 拉入 `gpui_platform_windows 0.3.0` 与 `gpui_renderer_d3d11 0.3.0`；锁定 accesskit 0.24.1、accesskit_windows 0.34.0、taffy 0.16.1、icu_segmenter 2.4.0、windows 0.62.2。`gpui-macros 0.3.0` 需要 Rust 1.101.0，1.99.0 编译报 E0658。 | `iced 0.14.0`（MIT，rust-version 1.88，2025-12-07）；解析到 iced_winit 0.14.1、iced_widget 0.14.2、iced_tiny_skia 0.14.1、wgpu 27.0.1、winit 0.30.13、cosmic-text 0.15.0、fontdb 0.23.0、tiny-skia 0.11.4；Rust 1.99.0 直接构建。 | [GPUI 预检 §1–§2](2026-12-26-gpui-precheck.md)、[iced 预检 §2–§3](2026-12-26-iced-precheck.md) |
| 视觉控制力、自定义控件成本、调用处样式量 | 4 个 profile 与 100–200% 应用缩放跑通；页面硬编码颜色 0、裸字号/间距 0；`page.rs` 1,809 行、`input.rs` 783 行手写按钮、输入框、列表行、命令面板、模态、Toast、焦点与归还。GPUI 没有现成控件库，原语到组件几乎从零建。 | 4 个 profile 与 100–200% 跑通；页面 0 裸设计值，结构字面量带注释；自写多层阴影、焦点环、浮层、虚拟列表、输入框与字体选族。页面+状态+主题约 2,900 行，另有约 2,000 行探针/测量。两侧成本都高，iced 同样不是薄封装。 | [GPUI 擂台 §4.1](2026-12-26-gpui-arena.md)、[iced 擂台 §3、§7.1](2026-12-26-iced-arena.md) |
| 启动、内存、输入延迟与帧节拍 | debug：启动到首帧 avg 961.4ms（948.6–981.1）；合成按键→下一帧 avg 6.86ms、p95 9.98；连续帧间隔 avg 16.68ms、p95 17.47；滚动 dispatch→帧 avg 7.72ms、p95 14.01；idle WorkingSet 174.0MB / Private 202.5MB，heavy 172.4MB / 202.2MB，内存不随重负载增长。 | debug：13 TTF 注册 62.0ms，四 profile prepare 21.3ms，真实窗口 boot_ms 27.5–41.8ms，进程内首帧 view 1300.9–1976.2ms；真实窗口没有帧/输入延迟回调，无头 wgpu 帧 p50 26.9–30.6ms（含截图读回）、tiny-skia 232–323ms；idle WorkingSet 274.3MB / Private 316.9MB，heavy 274.5MB / 316.5MB。口径见 §2。 | [bench.json](../../../experiments/gpui/evidence/arena/analysis/bench.json)、[startup-summary.json](../../../experiments/gpui/evidence/arena/analysis/startup-summary.json)、[memory-idle.json](../../../experiments/gpui/evidence/arena/analysis/memory-idle.json)、[memory-heavy.json](../../../experiments/gpui/evidence/arena/analysis/memory-heavy.json)；[iced bench.json](../../../experiments/iced/evidence/arena/analysis/bench.json)、[iced memory.json](../../../experiments/iced/evidence/arena/analysis/memory.json) |
| 中文排版、字体回退、emoji | DirectWrite 塑形；CJK 混排缺字 0、断行与避头标点通过；Inter/Noto Sans SC/JetBrains Mono 的 400/500/600 静态字重真实匹配。打包字体只能作主字体，`font.ui` 的回退只查系统集合（打包 Noto 回退实际未被使用）；emoji 无呈现路由，`❤️`/`⚠️`/`☀️` 被 Inter/Noto 的单色字形抢先，keycap/旗帜/肤色/ZWJ 被拆成单色；`font.emoji` 主字体 Noto Color Emoji（CBDT/CBLC）有字形但页面墨迹 0，只有 `🧑‍💻`（COLR）有 62px 彩色墨迹。长不可断词会被 GPUI 中途断开（类 `overflow-wrap: anywhere`）。 | cosmic-text 塑形，unicode-linebreak 断行；长中文、URL、混排正常。默认 `Shaping::Auto` 对纯 ASCII 走 `Basic`（无 kerning/连字/回退）；全局 `FontSystem` 写死 Windows PlatformFallback，`FontStack` 无法逐字形消费，arena 用“整段是否含 CJK”选族；没有省略号、max_lines、tracking、baseline API；字重缺失警告需自建。Noto Color Emoji 的 CBDT 在 tiny-skia 下正常彩色（5,357 墨迹像素 / 3,973 彩色像素）。 | [fonts.json](../../../experiments/gpui/evidence/arena/analysis/fonts.json)、[emoji-pixels.json](../../../experiments/gpui/evidence/arena/analysis/emoji-pixels.json)、[iced 预检 §5.1](2026-12-26-iced-precheck.md)、[iced 擂台 §5](2026-12-26-iced-arena.md)、[typography.json](../../../experiments/iced/evidence/arena/analysis/typography.json) |
| IME、选区、剪贴板、撤销重做 | Win32 IME 事件接线与 `EntityInputHandler` 合约存在；模拟组字（`replace_and_mark_text_in_range`）更新/提交/取消通过；官方 input 示例在模拟剪贴板下打字、退格、全选、复制粘贴剪切通过。真实微软拼音与真实 Win32 剪贴板待人工；官方示例与 arena 输入框都没有撤销/重做，须自建历史。 | winit IME → `input_method::Event` → `text_input`；preedit 不写入缓冲区，提交只发一次文本，取消无消息；preedit 由 iced_winit 窗口壳在光标处画覆盖层。grapheme 选区/删除通过（ZWJ 家庭 emoji、组合音标）；剪贴板 API 写读自检 PASS；无撤销/重做。组字期间按键没有守卫，真实微软拼音待人工。 | [GPUI 预检 §4.2](2026-12-26-gpui-precheck.md)、[GPUI 擂台 §4.4](2026-12-26-gpui-arena.md)、[iced 预检 §5.2](2026-12-26-iced-precheck.md)、[iced 擂台 §7.3](2026-12-26-iced-arena.md) |
| AccessKit / UI Automation 与语义树 | 内置 GPUI AccessKit/UIA；真实窗口 UIA 树可读，`InvokePattern` 触发 `on_click` 并回写名称，`TogglePattern` 同步开关；arena 的 UIA 21/21 项通过（列表、ListItem selected、Button、Edit、Group、Pane、命令面板与模态的事件回写）。限制：静态文本不暴露（树里没有 `ControlType.Text`），`Role::Dialog` 在 UIA 树中是顶层 `Window`；`TestWindow` 不暴露 `TreeUpdate`，语义树快照需由格律自己的语义层导出；Narrator 真实朗读待人工。 | 全部 iced crate 中 0 处 accesskit/accessibility；真实窗口 UIA 树只有根 `Window`，`descendant_count=0`，Button/Edit/Text 计数全为 0。可以自建桥（`window::raw_id` 取 HWND 后接 AccessKit Windows/UIA 或改 iced_winit），但语义树、角色、名称、状态、动作、焦点与模态全部自建。 | [GPUI 预检 §4.3](2026-12-26-gpui-precheck.md)、[uia-summary.txt](../../../experiments/gpui/evidence/arena/uia-summary.txt)、[iced 预检 §5.3](2026-12-26-iced-precheck.md)、[iced uia-tree.txt](../../../experiments/iced/evidence/arena/logs/uia-tree.txt) |
| DPI 与 100–200% 缩放 | PerMonitorV2；真实窗口 96/120/144/180/192 DPI 下逻辑视口×缩放=物理图像，阴影、文字、圆角按逻辑单位重算；没有内置应用级 UiScale，arena 用 token 长度 × `ui_scale` 与“有效 dp”断点实现 100/125/150/200%，四档截图成立；跨显示器拖动未实测。 | winit `ScaleFactorChanged` → `window::Event::Rescaled`；1.0/1.25/1.5/2.0 无头渲染物理尺寸精确、字形按缩放栅格化；没有应用级 UiScale，app zoom 需由度量层自建；跨显示器重建与真实窗口 200% 未自动验证。 | [GPUI 预检 §4.4](2026-12-26-gpui-precheck.md)、[GPUI 擂台 §4.5](2026-12-26-gpui-arena.md)、[iced 预检 §5.4](2026-12-26-iced-precheck.md)、[iced 擂台 §7.5](2026-12-26-iced-arena.md) |
| 截图确定性 | Windows 没有 `VisualTestAppContext` 与无头渲染器；截图用真实窗口 `Window::render_to_image`（`test-support`）+ D3D11。同机同配置两次独立进程 `light-100.png` 逐像素 diff 0（1,600,000 px）；预检的 text/shadow 两次独立进程哈希相同。需要交互桌面；跨机器/GPU/驱动未验证；固定打包字体、固定逻辑视口与 UiScale 是前提。 | iced_test 提供无头 `Simulator` 与 wgpu/tiny-skia 两后端；tiny-skia 两次跨进程 36 张 matrix 的 SHA-256 相同，预检的整套 tiny-skia 截图 JSON 哈希也一致；wgpu 同机跨进程 32 个“页面×缩放”哈希 32/32 相同，但两后端之间有差（阴影 19,280 像素不同、最大通道差 15；overlay 最大差 28）；并行创建 wgpu 无头实例偶发 `0xc0000005`。随机性/跨机未验证。 | [GPUI 预检 §4.5](2026-12-26-gpui-precheck.md)、[diff-determinism.json](../../../experiments/gpui/evidence/arena/analysis/diff-determinism.json)、[iced 预检 §5.5](2026-12-26-iced-precheck.md)、[iced determinism.txt](../../../experiments/iced/evidence/arena/logs/determinism.txt) |
| 圆角裁剪与多层模糊阴影 | 多层外阴影（偏移、高斯 σ、正/负 spread、alpha）像素验证通过；`BoxShadow::blur_radius` 直接对应 σ，`spread_radius` 正负可用；阴影尊重自身圆角。父级 `overflow_hidden` 只做矩形裁剪：24px 圆角父容器 + 琥珀色子块的圆角外像素仍是子块颜色（C2 失败）；子内容自绘相同半径圆角（C3）实测有效。 | 内置 `Shadow` 只有 color/offset/blur_radius：SDF `smoothstep` 近似、无 spread、不是高斯；多层可用多次 `fill_quad` 叠（arena 的 `ElevationBackdrop` 验证）；`container.clip` 不是渲染层，圆角裁剪不成立，祖先 clip 下阴影与子内容会漏出；圆角裁剪只能自建自定义绘制/shader/mask。 | [GPUI 预检 §4.6](2026-12-26-gpui-precheck.md)、[GPUI 擂台 §4.1、§5](2026-12-26-gpui-arena.md)、[iced 预检 §5.6](2026-12-26-iced-precheck.md)、[iced 擂台 §7.7、§8](2026-12-26-iced-arena.md) |
| 浮层、模态、焦点与层级 | `deferred` + `anchored` 不被 `overflow_hidden` 父容器裁剪，支持窗口边缘吸附与定位；浮层仍在同一 OS 窗口内。焦点陷阱与归还、Esc、点击外部关闭与防误触、模态 scrim/inert、关闭原因、层级 token 与多浮层语义、命令面板/模态/Toast 的键盘路径需自建（arena 已用 `FocusHandle` 与 action 手写并跑通基本模态与归还）。 | `Widget::overlay` 通道可逃逸父容器裁剪，`index` 大者在上；无锚定/避让/翻转引擎、无窗口级宿主、无模态 scrim/inert/焦点陷阱/关闭原因/层级 token；arena 的模态是手工 `Stack`，浮层位置是手工公式，焦点与键盘路径大部分未接入。 | [GPUI 预检 §4.7](2026-12-26-gpui-precheck.md)、[GPUI 擂台 §3、§4.6](2026-12-26-gpui-arena.md)、[iced 预检 §5.7](2026-12-26-iced-precheck.md)、[iced 擂台 §7.7](2026-12-26-iced-arena.md) |
| 滚动与虚拟化 | 内置 `uniform_list`：10,000 项顶部只构造 `[0,10)`，跳到第 9000 项构造 `[9000,9010)`（13 行、延迟 1.15ms）；48 步滚动平均 13.81 行/帧；`list`/`ListDelegate` 可变高度 API 存在但未实测；稳定 key、可变高度回填、焦点保持、滚动锚定与集合语义需在格律层补。 | `scrollable` 不虚拟化：10,000 行构建+布局 684.8ms（debug、tiny-skia、5 次中位数）；自建虚拟原型在 10,000 逻辑项下每帧实现 14 行，跳转 9000 后为 9000..9014；稳定 key、可变高度回填、焦点/选区保持、锚定、无障碍总数与滚动链全部自建。 | [GPUI 预检 §4.8](2026-12-26-gpui-precheck.md)、[GPUI 擂台 §4.2](2026-12-26-gpui-arena.md)、[iced 预检 §5.8](2026-12-26-iced-precheck.md)、[iced 擂台 §6.3、§7.8](2026-12-26-iced-arena.md) |
| Box、布局、测量、文本塑形与断行归属 | taffy 0.16.1 提供 flex/grid/block 布局，padding+border 参与内容盒；flex、hug、min/max、grid、文本参与布局均通过探针；文本塑形归 DirectWrite，断行归 GPUI（ICU `LineSegmenter` + 换行边界）；注意：flex-col 默认 stretch、grid 等分 0.5px 级分配差、超长不可断词会被硬断。格律的两阶段 Box 协议、基线、溢出报告与排版层要在适配层实现。 | `Widget::layout(limits) → Node` 单阶段；`Length` 只有 Fill/FillPortion/Shrink/Fixed，没有 min/max、margin、Baseline、SpaceBetween；border 不占内容偏移（padding 10 + border 4 子项偏移 10）；Fixed 子项被父约束夹住；无省略号/max_lines/tracking/基线 API；塑形/断行归 cosmic-text。格律 Box、布局与排版层必须自建。 | [GPUI 预检 §4.10](2026-12-26-gpui-precheck.md)、[GPUI 擂台 §4.3](2026-12-26-gpui-arena.md)、[iced 预检 §5.9](2026-12-26-iced-precheck.md)、[iced 擂台 §7.2](2026-12-26-iced-arena.md) |
| 时钟与减少动态效果 | `TestDispatcher::advance_clock` 驱动定时器与动画中间态；`set_reduce_motion` 下 oneshot 直接到末态、不再调度帧；生产没有独立 Clock trait；Windows 后端不读取系统减少动态效果设置，需格律读取并注入。 | 没有虚拟/可注入时钟（`Instant::now()` 真实时间、`screenshot` 真 sleep）；`thread-pool` 后端下 `iced::time::every` 不存在；没有 reduced-motion API；Windows `SPI_GETCLIENTAREAANIMATION` 读路径可用（本机 true），需宿主注入。 | [GPUI 预检 §4.9](2026-12-26-gpui-precheck.md)、[iced 预检 §5.10](2026-12-26-iced-precheck.md) |
| Token 系统冒烟与 token 传播 | 真实 64 条声明主题 + 四 profile prepare、字体/type/elevation 引用通过；CSS/JSON/TOML 标量等价、覆盖、缺失/类型错误被拒绝；override 只改 4 个 token，快照精确变化；像素传播 251,435/1,600,000 px（15.71%）；light/dark 39 个颜色 token 全部不同、几何不变。arena summary 共 74 条断言全 PASS。 | 四 profile 经 `ThemeBundle` 全过（每个 profile 106 个 token、对比度矩阵 265 项 0 失败）；CSS/JSON/TOML 标量与复合值等价、prepare 拒绝缺失/类型错误/缺引用/复合字段缺失；override 只改 4 个 token，像素传播 33,873/960,000 px（3.53%）；light/dark 42/42 颜色角色不同；13/13 项通过。 | [GPUI tokens.json](../../../experiments/gpui/evidence/arena/analysis/tokens.json)、[GPUI summary.txt](../../../experiments/gpui/evidence/arena/summary.txt)、[iced tokens.json](../../../experiments/iced/evidence/arena/analysis/tokens.json)、[iced propagation.json](../../../experiments/iced/evidence/arena/analysis/propagation.json) |
| 邮件正文嵌入 | Windows 的 D3D11 渲染器忽略 `NativeViews`，`gpui_platform_windows` 没有 `attach_native_view`，GPUI 不带 HTML 引擎；arena 将正文降级为 GPUI 原生文本（段落、引用、code、长 URL、emoji），未做 WebView2 叠加/离屏。 | 无 HTML/webview 组件；`image::Handle::from_rgba` 显示外部 RGBA 缓冲验证通过（四象限像素精确）；离屏 HTML → 图片是现实路线，但未接 Blink/Blitz 等引擎，选区、链接、无障碍、缩放重排仍需自建。 | [GPUI 预检 §4.11](2026-12-26-gpui-precheck.md)、[GPUI 擂台 §4.8](2026-12-26-gpui-arena.md)、[iced 预检 §5.11](2026-12-26-iced-precheck.md)、[iced 擂台 §7.9](2026-12-26-iced-arena.md) |

**读表结论**：GPUI 在无障碍（内置 AccessKit/UIA）、阴影模型（高斯 σ + 正负 spread）、虚拟化（`uniform_list`）、平台文本/IME（DirectWrite）与合成输入延迟上具备开箱或接近开箱的能力；iced 在工具链（1.99）、无头 tiny-skia 逐字节确定性、CBDT 彩色 emoji 与 RGBA 外部缓冲上更强。两侧都缺少完整的 Box/排版/编辑内核/焦点/浮层/动效语义，都需要自建；iced 需要自建的更多、更底层（含整棵无障碍语义树与 UIA 桥、圆角裁剪与阴影绘制层）。GPUI 的短板集中且可在适配层、字体/排版层与设计条款中处理；iced 的短板正落在验收门禁最硬的无障碍、阴影与虚拟化上。

## 4. 决定与理由

### 4.1 选择 GPUI 0.3.0 的根据

- **无障碍是门禁，GPUI 已有可验收的桥。** GPUI 原生把角色、名称、状态、动作经 AccessKit 暴露到 Windows UIA，真实窗口的 `InvokePattern`/`TogglePattern` 已把动作传回并刷新名称/状态；arena 的 21 项 UIA 断言通过。iced 的 UIA 树是空的，要自建整棵语义树、AccessKit Windows 桥或修改 iced_winit，成本与验收风险最高。
- **elevation 的阴影模型直接对齐。** `elevation.md` 需要高斯标准差 sigma 与正负 spread 的多层外阴影；GPUI 的 `BoxShadow::blur_radius` 就是 sigma，`spread_radius` 正负可用，圆角与多层阴影已在预检和 arena 中像素验证。iced 的阴影是 SDF 近似、无 spread、且不是高斯，要么改设计，要么自建绘制层。
- **一万行虚拟化与平台输入路径。** GPUI 的 `uniform_list` 已在 arena 中验证 10,000 项只实现可见约 13 行，跳转 9000 只建 13 行；iced 的 `scrollable` 不虚拟化，虚拟列表、稳定 key 与锚定都要自建。Windows 优先的目标上，GPUI 直接接 DirectWrite、Win32 IME、PerMonitorV2 DPI 与 D3D11；iced 的 cosmic-text/winit 路径也可用，但文本排版缺口更多（省略号、max_lines、tracking、baseline 均无 API），FontStack 也需自建 FontSystem。
- **实测的合成输入延迟与布局能力健康。** GPUI 合成按键到下一帧 avg 6.86ms、p95 9.98ms，帧节拍 ≈60Hz；taffy 的 padding/border、flex、min/max、grid 与文本参与布局探针均通过。iced 没有同口径输入延迟，布局协议与格律 Box 的差距更大。
- **代价可接受且已拆解。** GPUI 需要自建 Box 协议、排版层、文本编辑内核（含撤销/重做）、焦点、浮层宿主、滚动与虚拟化、动效运行时与全部组件——这与格律“基座拥有原语、组件、陈列室”的定位一致；其平台缺口（圆角子内容、字体回退/emoji、静态文本语义、邮件正文）都有明确的适配层或设计应对（§5）。

### 4.2 iced 0.14 的对照与未选原因

iced 是真实可用的候选，且有三项是 GPUI 没有或更弱的优势，必须如实记下：

1. **工具链与稳定性**：iced 0.14.0 用 Rust 1.99.0 即可构建，API 更稳定；GPUI 0.3.0 较年轻并要求 Rust 1.101.0。
2. **无头截图确定性**：tiny-skia CPU 后端两次跨进程的 36 张 matrix 逐字节一致（预检里 tiny-skia 的整套截图 JSON 哈希也一致），不需要交互桌面或 GPU 读回；wgpu 同机跨进程的 32 个“页面×缩放”哈希也 32/32 一致。工程基座的截图回归在 iced 上更容易搭。
3. **CBDT 彩色 emoji 与 RGBA 嵌入**：iced 的 tiny-skia 路径能把 Noto Color Emoji 的 CBDT/CBLC 彩色字形画出来（5,357 墨迹/3,973 彩色像素）；`image::Handle::from_rgba` 验证了外部像素缓冲到界面的精确显示。GPUI 下 CBDT 是空白，RGBA 嵌入虽可行但 GPUI 的 `font.emoji` 仍有硬伤，需换字体或回退单色。

未选 iced 的原因不是这些优势不真实，而是它们的收益小于在本项目验收标准下需要补齐的缺口：iced 无任何内置无障碍（UIA 树 0 子节点），无圆角裁剪，阴影无 spread/非高斯，无虚拟化，布局是单阶段 `Widget::layout` 且缺少 min/max、基线、SpaceBetween 等，字体/排版/浮层/焦点/时钟全要自建。即使接受改阴影与圆角条款，仍需自建整棵无障碍语义树与 UIA 桥、Box 协议、虚拟列表与排版层；在“Windows 优先 + GELV-A11Y 里程碑门禁 + 10k 列表 + 阴影规范”的组合下，这些成本与风险高于 GPUI 的已知短板。iced 的真实窗口内存占用更高（debug 真实窗口 WorkingSet 274MB vs GPUI 174MB），但两侧口径不同，不作为主要理由。

### 4.3 复核结论

两份预检与两份 arena 记录的数字相互独立、方向一致：GPUI 的 UIA、阴影、虚拟化与输入路径通过真实证据；其字体/emoji、圆角裁剪与邮件嵌入的缺口也在两边实验中被重复确认；iced 的优势（工具链、无头确定性、CBDT、RGBA）同样有原始证据。没有发现强烈反对选 GPUI 的证据。需要持续关注的是 GPUI 0.3.0 较年轻、版本必须精确锁定，以及其平台缺口必须按 §5 落实而不能等到 M5。

## 5. 已知短板、设计应对与遗留风险

### 5.1 工具链：Rust 1.101.0

GPUI 0.3.0 的 `gpui-macros` 使用 Rust 1.101 才稳定的 `str::trim_prefix_suffix`，根工具链 1.99.0 编译失败（E0658）；实验在 `experiments/gpui/rust-toolchain.toml` 固定 1.101.0，全部探针与 arena 通过。属于共享文件的根 `rust-toolchain.toml` 从 1.99.0 抬到 1.101.0，由 lead 修改；这是选择 GPUI 的工具链代价，必须在进入 M4 前完成，否则根 workspace 不能编译新的底座 crate。

### 5.2 子内容不随父级圆角裁剪

GPUI 0.3.0 的 `ContentMask` 只有矩形 `bounds`，`overflow_hidden` 只做矩形裁剪，`rounded()` 只作用于元素自身的背景、边框与阴影；圆角父容器里的填充子内容会在四角漏出（预检 C2 失败）。规避“子内容自绘相同内圆角”实测有效（C3）。

设计应对（已写入 [box-model.md §5](../../design/liyunian-gelv/box-model.md) 与 [elevation.md §5](../../design/liyunian-gelv/elevation.md)）：Box 的 clip 只沿 padding box 的矩形边界；圆角只属于背景、边框、阴影与自担圆角的内容。需要圆角的内层内容由内容自己按减去 border/padding 的内圆角绘制或裁剪，圆角滚动容器由内容匹配圆角或由上层遮罩覆盖四角；不依赖父级圆角裁剪。残余风险：所有填充子内容的圆角容器都要遵守这一规则，M4/M5 验收与陈列室必须包含“圆角容器内填充子项不绕过自担圆角/遮罩”的检查；若需要统一遮罩，成本在格律层，不寄望于 GPUI 补丁。

### 5.3 打包字体不能进入系统回退集合

DirectWrite 的 `generate_font_fallbacks` 只从 `system_font_collection` 取 `Font.fallbacks`；`add_fonts` 注册的打包字体只参与主字体选择，不能作为回退成员。arena 的 `font.ui` 链因此实际落到系统 Noto Sans SC，打包的 Noto 回退一个都没被用上，换机器不可控。

应对：排版层按脚本与字形覆盖在 `FontStack` 中定位打包字体，把它作为该文本段的主字体分段塑形，再把各段结果组成行；系统字体只作为最终缺字兜底。字体栈的顺序仍是主题定义的语义顺序，不把打包字体交给系统回退集合。已写入 [typography.md §2.2](../../design/liyunian-gelv/typography.md)；M4 的排版与字体任务按此实现并以打包字体覆盖全部确定性夹具，系统回退用例显式标注测试环境。

### 5.4 Emoji 呈现路由与 CBDT 空白

两个问题叠加，必须一起解决：

1. **呈现路由缺失**：Inter 自带 `U+2764`（❤）、`U+2713`（✓），Noto Sans SC 自带 `U+2600`（☀）、`U+26A0`（⚠）；GPUI 没有按呈现序列分流，`❤️`、`⚠️`、`☀️` 被 UI 字体单色吃掉，`1️⃣` 拆成 `1` + 键帽，`🇨🇳` 拆成两个区域指示符，`👍🏽` 丢肤色修饰，`👨‍👩‍👧‍👦` 拆成 7 个单色字形。排版层必须把 `Emoji_Presentation=Yes` 的码点、带 `U+FE0F` 的序列、keycap（`U+20E3`）、区域指示符对、肤色修饰符与含 `U+200D` 的 ZWJ 序列作为一个用户感知字符整体优先路由到 `font.emoji`；不带 VS16 的 `❤`/`✓` 仍走文字字体。
2. **彩色格式不可用**：当前打包的 Noto Color Emoji 是 CBDT/CBLC 位图彩色字体，GPUI 的 DirectWrite 路径只请求 COLR 层，`color_layers` 取不到，回退空 `glyf` 轮廓 → `raster_bounds` 为空 → `rasterize_glyph` 报“glyph bounds are empty”，页面 `font.emoji` 行标签右侧墨迹为 0。设计规则：彩色 emoji 必须使用底座能实际绘制的彩色字形格式（如 COLRv1）；排版层选取 `font.emoji` 字体时跳过无法光栅化的彩色字体，按栈回退到单色 emoji（当前为 Noto Emoji），任何 emoji 都不允许空白或缺字方框。字体/排版任务需实测 COLRv1 彩色字体在 GPUI 下的绘制（字形覆盖与 OFL 许可一并核对；字体选型记录中曾因 Windows 10 的 DirectWrite 兼容性未选 COLRv1，现在需按 GPUI 的实测重评），在彩色字体到位前用单色回退保证可见。

已写入 [typography.md §2.2、§7、§8](../../design/liyunian-gelv/typography.md)。风险：当前主题的 emoji 夹具在 GPUI 下会先表现成单色（`font.ui` 里无呈现路由的文本也仍会被单色吃掉，直到适配层完成路由）；M4 必须把这两项作为字体/排版的入口验收，不接受“emoji 先空着”。

### 5.5 无障碍：静态文本、Dialog 映射与语义树快照

GPUI 只暴露带 `role`/`aria_label` 的节点，arena 的 UIA 树里没有任何 `ControlType.Text`，收件箱标题、邮件正文等静态文本读不到；`Role::Dialog` 在 UIA 树里表现为顶层 `Window`，不是窗内 Dialog 子节点；`TestWindow::a11y_init` 只保存回调、不暴露 `TreeUpdate`，测试平台下做不了语义树快照。

应对：M4 无障碍层用 GPUI AccessKit/UIA 作为平台桥，同时由格律语义层为标题、正文、说明、状态消息等静态内容显式建立语义节点；用受支持的 UIA 角色、名称、描述与动作补齐平台映射差异（Dialog 以带名称的顶层窗口语义暴露，读屏可据名称与模态关系识别）；语义树快照从格律自己的语义构造层导出，真实窗口的 UIA 冒烟验证名称/状态与 Invoke/Toggle 动作，Narrator 人工冒烟保留为里程碑门禁。已对 [accessibility.md §8、§10](../../design/liyunian-gelv/accessibility.md) 与 [engineering-foundation.md §4.4](../../design/liyunian-gelv/engineering-foundation.md) 做最小一致化。风险：完整读屏体验（尤其模态/浮层/虚拟列表的朗读顺序）不能只靠自动 UIA 断言，Narrator 门禁必须实际执行。

### 5.6 撤销/重做与文本编辑内核自建

GPUI 没有文本编辑历史，官方 `examples/input.rs`（约 900 行参考实现）也没有撤销/重做；iced 的 `text_input`/`text_editor` 同样没有。两边都只能自建历史栈与事务。格律按 [text-input.md](../../design/liyunian-gelv/text-input.md) 自建编辑内核：grapheme 边界、事务、历史分组（连续键入合并、光标移动/换行/失焦/IME 切换断开）、IME 提交边界、粘贴规则、重做清空与容量上限。GPUI 的 `EntityInputHandler`/`ElementInputHandler`/`Window::handle_input`/`notify_*` 是接线合约；M4 在适配层内实现并测试，不把官方示例当内核。

### 5.7 无系统 reduced-motion 与 UiScale 来源

GPUI 不读取 Windows 的“减少动态效果”，也没有应用级 UI 缩放钩子。应对：系统 DPI 由 GPUI 的 `Window::scale_factor()` 与 `WM_DPICHANGED` 承担；应用级缩放由宿主提供，转换为**单一有效 UiScale = 系统 DPI × 应用缩放**，在 token 长度/字号/圆角/阴影换算处统一乘入（布局断点用有效 dp 比较，不能只看窗口逻辑宽）。宿主读取 Windows 的 `UISettings.AnimationsEnabled` 或 `SPI_GETCLIENTAREAANIMATION` 与应用偏好，合成后注入 GPUI 的 `App::set_reduce_motion`，测试与截图固定注入值。相关条款在 [theme-metrics.md](../../design/liyunian-gelv/theme-metrics.md)、[motion.md](../../design/liyunian-gelv/motion.md) 与 [engineering-foundation.md §3](../../design/liyunian-gelv/engineering-foundation.md)。

### 5.8 邮件正文

Windows 上 GPUI 的 D3D11 渲染器忽略原生视图，`gpui_platform_windows` 没有 `attach_native_view`，GPUI 没有 HTML 引擎；原生嵌入不成立。iced 同样没有 HTML/webview，只用 RGBA 贴图验证了外部缓冲桥。v0 明确接受早期降级：阅读器用格律自己的文本排版呈现纯文本/受限内容（段落、引用块、代码块、长 URL 折行与图片按 image-assets 的上层策略），不承诺任意 HTML/CSS。富 HTML 的交互式渲染作为上层独立高风险子系统放到业务期，两条候选路线是 WebView2 子 HWND 叠加（自管几何、DPI、层级、焦点与滚动，处理它盖在 GPU 内容之上的浮层关系）或离屏 HTML 渲染成位图/受限内容再显示（选区、链接、无障碍与缩放重排都需另建）。该决定写入 [ui-foundation.md §7](../../design/liyunian-gelv/ui-foundation.md)；不把它延后到第一次打开邮件阅读器才验证，也不作为 M5 的前置阻塞项。

### 5.9 性能数据口径与未验证项

M3 只有 debug 构建、合成事件、单机 125% 显示的数字，不能据此定工程预算；iced 与 GPUI 的启动/内存口径也不同（§2）。真实微软拼音端到端、真实 Win32 剪贴板、鼠标拖选、Narrator 真读屏、真实硬件输入延迟、跨机/跨 GPU/驱动截图容差、跨显示器 DPI 拖动、GPUI 可变高度 `list`、iced 组字期间按键守卫都仍未自动验证。它们是 M4/M5 的测试与人工门禁输入（§8），不是可在实现中默认成立的假设。

## 6. M4 交接事实

以下事实直接供 M4 原语实现使用；精确 API 签名在 M4 的适配层边界任务中冻结并写入契约。

### 6.1 适配层与 crate 划分

- 适配层放在新 crate `gelv/ui`（gelv-ui）的私有模块里；公共 API 不导出任何 GPUI 类型（`Window`、`App`、`Entity`、`Element`、`Styled`、`WindowTextSystem` 等只在适配层内部出现）。底座边界是 `gpui` + `gpui_platform`（Windows 后端 `gpui_platform_windows` + `gpui_renderer_d3d11`），版本锁定在 workspace 依赖里。
- M4 的所有原语先在 `gelv-ui` 内按子系统模块实现（Box/布局、排版、文本输入、焦点键盘、状态层与动效、elevation、浮层、滚动虚拟化、无障碍语义）；不按子系统拆很多 crate。M5 的 `gelv/components` 与 `gelv/gallery` 分 crate；后续确有需要再拆。
- `gelv-ui` 只依赖 token/theme 的已预热快照与自身的平台适配；页面拿不到 GPUI 类型、原始样式或绘制接口。GPUI 的 `Application` 启动、窗口创建、字体注册、平台后端选择由适配层的宿主入口统一完成；字体需在开窗前注册（arena 的 `--mode shot/fonts` 已证实这一前提）。
- 实现注意（预检/arena 证据）：`Window::dispatch_keystroke` 在窗口脏时会同步 `draw()`，不要在持有 `Entity` 更新租约的闭包里派发按键（arena bench 曾因此 panic，改用 `AnyWindowHandle::update` 解决）；GPUI 的 `Styled` flex-col 默认 `align-items: stretch`，测 hug 要显式 `items_start()`；grid 等分列有 0.5px 级分配差，几何断言需容差或可整数分；超宽不可断词会被 GPUI 中途断开，格律的换行策略需在适配层显式选择并回归。

### 6.2 截图与确定性测试环境

- GPUI 在 Windows 上没有无头渲染器与 `VisualTestAppContext`（只有 macOS）；截图用 **真实窗口 + `Window::render_to_image()`**（测试构建启用 GPUI 的 `test-support` feature，D3D11 渲染器把场景画进交换链后读回）。测试需要可用的交互桌面，约 1 秒开窗；不靠系统屏幕捕获，不受窗口遮挡影响。
- 固定条件：固定的 Windows 机器、GPU/驱动、显示缩放与 ClearType 设置；随仓库打包的字体（从 `assets/fonts/` 注册，不用系统当前字体作主字体）、固定逻辑视口、固定 UiScale 与固定窗口尺寸；主题 token 固定；不读网络/用户配置。
- 同机、同配置的逐字节基准：GPUI arena 两次独立进程的 `light-100.png` 在 1,600,000 像素上 diff 0（预检的 text/shadow 也同哈希）；跨机器、跨 GPU/驱动时用固定 Windows runner 复现，或在固定 runner 上重建基准后以明确的像素容差比较。基线更新必须评审，测试失败保留实际图、差异图、布局树、事件日志与导出语义树。已写入 [engineering-foundation.md §3](../../design/liyunian-gelv/engineering-foundation.md)。
- 语义树快照来自格律语义层而非 GPUI `TestPlatform`（§5.5）；真实窗口 UIA 冒烟与 Narrator 人工门禁保留。动效测试用 GPUI 的 `TestDispatcher::advance_clock`/`simulate_next_frame` 或格律自己的可注入 Clock，不 sleep 真实时间。

### 6.3 字体、排版与 emoji

- 文本塑形归 DirectWrite，断行归 GPUI（ICU `LineSegmenter` + `compute_wrap_boundaries`）；格律的排版层负责：字体注册与家族/字重索引（按 name ID 16/17 分组，缺指定字重时最近字重 + 调试警告）、`FontStack` 解析（打包字体作主字体分段选择，系统字体只作缺字兜底）、emoji 呈现序列优先路由、省略号与最大行数、字距 tracking、测量、首行基线、行盒与命中映射。GPUI 只提供字体/字形基础与文本元素，不提供上述完整排版 API。
- Emoji：呈现序列整体走 `font.emoji`（§5.4）；彩色来源只接受 GPUI 可实际绘制的彩色字形格式（COLRv1 待实测），CBDT/CBLC 空白必须被识别并跳过，回退到单色 Noto Emoji；不允许空白或缺字方框。M4 字体/排版任务的第一批用例包含 `❤️`、`⚠️`、`☀️`、`1️⃣`、`🇨🇳`、`👍🏽`、`👨‍👩‍👧‍👦`、`🧑‍💻`、`⭐`、`✅`、`❌` 与纯文字 `✓`、`❤`，并覆盖打包字体主路径与系统回退的显式环境。
- 字体资产：`assets/fonts/` 当前 13 个 TTF（Inter/JetBrains Mono/Noto Sans SC 各三档、Noto Emoji、Noto Color Emoji、Noto Sans Math、Noto Sans Symbols 2），均 OFL-1.1；Noto Color Emoji 的 CBDT 在 GPUI 下不可用，若改用 COLRv1 或其它格式需重新核对许可、字形覆盖与体积并按字体资产规则更新记录。

### 6.4 无障碍

- 平台桥＝GPUI 的 AccessKit/UIA + 格律语义树：适配层把格律受控语义节点（角色、名称、描述、值、状态、动作、bounds、子节点）映射到 GPUI 的 `role`/`aria_*`/`on_click` 与焦点系统；语义树是验收与测试的单一来源。
- 静态文本必须由格律显式建立语义节点（标题、正文、说明、状态消息等）——GPUI 不会自动把静态文本放进 UIA；Dialog 以带名称的顶层窗口语义暴露，并按受支持角色/名称补齐；虚拟列表总数、索引与选中状态由格律语义层提供，不只依赖可见行。
- 语义树快照从格律语义构造层导出（GPUI `TestWindow` 不暴露 `TreeUpdate`）；真实窗口 UIA 冒烟检查名称、状态与 Invoke/Toggle 动作；Narrator 人工冒烟是里程碑门禁。无障碍焦点与键盘焦点、可操作动作必须来自同一命令逻辑。

### 6.5 UiScale 与缩放

- 单一有效 UiScale ＝ 系统 DPI（GPUI `Window::scale_factor()`，随 `WM_DPICHANGED` 更新）× 应用缩放。系统 DPI 由 GPUI 做物理/逻辑换算与重排；应用缩放由宿主/适配层在 token 长度、字号、圆角、阴影、线宽换算处统一乘入，布局断点比较用有效 dp（`视口逻辑宽 / ui_scale`）。不把应用缩放偷偷乘在单个组件或单个字号上。
- 测试与截图固定 UiScale 与逻辑视口；100%、125%、150%、200% 四档都在陈列室与测试矩阵中；GPUI 的 `WM_DPICHANGED` 会重建布局，跨显示器行为在 M4 以适配器事件与测试覆盖。独立“仅字号缩放”仍不在 v0。

### 6.6 时钟与减少动态效果

- 时钟：格律动效运行时持有可注入的 Clock（显式传值或适配层持有，不使用全局可变时钟）；测试用 GPUI 的 `TestDispatcher::advance_clock`/`simulate_next_frame` 或格律的测试时钟推进，生产用真实时间包装。动画完成/取消/重定向与资源清理按 motion.md；不依赖 GPUI 的动画完成回调做状态生效。
- 减少动态效果：由宿主读取 Windows `UISettings.AnimationsEnabled` 或 `SPI_GETCLIENTAREAANIMATION` 以及应用偏好，合并后通过 GPUI 的 `App::set_reduce_motion` 注入，测试/截图显式注入布尔值；组件不直接读系统设置。减少动态效果不改变状态语义、焦点可见性、命中区与超时逻辑。

### 6.7 组件 API 与句柄归属

- 父层/页面持有需要句柄的交互状态：`TextInputState`、`ScrollState`、浮层打开状态（以及组件/页面自己的打开意图）；组件是 builder，构造说“是什么”，链式方法说“怎样/发生什么”，语义事件向上（`on_change`、`on_open_change`、`on_dismiss`、`on_submit` 等），不执行异步、不读文件或网络。
- 适配层内部的焦点句柄、`Entity` 与视图重建留在 `gelv-ui` 内部，不泄漏给页面；组件 UI 结构由布局原语与公开组件组合，不用 GPUI 的元素 builder 作为页面 API。精确 Rust 签名、回调泛型/消息类型、`Element` 与 `Entity` 的包装方式在 M4 适配层边界任务中冻结并写入契约（本报告只定上述约束与句柄归属方向）。按 M3 验收时 lead 的裁决，`component-api.md` §8 的五段调用样例与精确 Rust 签名验证移入 M4 适配层边界任务，以 GPUI 0.3.0 实际底座冻结并验证，M3 不再要求用两侧裸底座原型验证统一调用语法。

### 6.8 性能基线、预算口径与冻结时点

- M3 的数字全部是 debug 构建、合成事件、单机 125% 显示下的单次/少量样本，且两侧口径不同；它们只用于能力对照与风险识别，**不构成工程性能预算，不把本报告任何毫秒或 MB 写进预算配置**。
- M4 的第一个任务先测 release 基线：固定参考机器与构建配置，覆盖冷启动到首个可交互帧、热启动、空闲与 10,000 项/长中文重负载内存、输入延迟与帧时间、窗口 resize 与可变高度列表重排、主题切换/应用缩放切换/浮层打开关闭耗时。基线出来后把“基准机器上的明确毫秒/内存数字”写入预算配置，并在 M5 开始前冻结；此后超过预算或比基线退化超过约定阈值即失败。
- 目标硬约束继续有效：空闲时不持续渲染；只有活动动画/过渡才请求帧；虚拟列表每帧工作量由可见+overscan 决定，不随总项数线性增长。基准结果保留历史；失败时保留火焰图/分配/帧日志。

### 6.9 邮件正文

v0 采用 §5.8 的降级策略：纯文本/受限内容由格律排版与文本原语呈现；富 HTML 的交互式渲染（WebView2 子窗口叠加或离屏 HTML→位图/受限内容）留到业务期作为独立高风险子系统按时间盒验证，不进入 M4 原语范围，不作为 M5 的进入前置条件；不得把它记成底座已具备的能力。

## 7. 设计文档同步

本任务对结果文档做了以下必要同步（结果文档保持当前成立的设计，不含过程记录）：

- [ui-foundation.md](../../design/liyunian-gelv/ui-foundation.md) §5：底座由候选清单改为 GPUI 0.3.0 的决定、平台后端、工具链要求、iced 对照结论与 GPUI 仍需格律自建的职责；§7：邮件正文的早期降级与业务期富 HTML 路线。
- [box-model.md](../../design/liyunian-gelv/box-model.md) §2、§5、§8、§9：clip 只沿 padding box 的矩形边界；圆角只属于背景/边框/阴影与自担内圆角的内容；圆角子内容由内容自己或上层遮罩承担，命中仍按矩形边界；验收增加“不出现方形角从圆角容器漏出”。
- [elevation.md](../../design/liyunian-gelv/elevation.md) §5、§8：表面自身的圆角几何统一；子内容不随父级圆角裁剪；底座门槛改为多层高斯外阴影（含 spread、alpha）、矩形裁剪与 100–200% 缩放重算，圆角子内容不是底座门槛。
- [typography.md](../../design/liyunian-gelv/typography.md) §2.2、§7、§8：打包字体不能进入系统回退集合，改为主字体分段选择；emoji 呈现序列优先路由；彩色 emoji 只接受可绘制格式并允许回退到单色，禁止空白。
- [engineering-foundation.md](../../design/liyunian-gelv/engineering-foundation.md) §3、§4.4、§5：真实窗口 `render_to_image` 截图环境、同机逐字节与跨机 runner/容差口径；语义树快照来源与 Narrator 门禁；选型阶段 debug 数据不作为预算。
- [accessibility.md](../../design/liyunian-gelv/accessibility.md) §8、§10：GPUI AccessKit/UIA 桥、静态文本显式语义、Dialog 的 UIA 映射及验收。
- 未改：根 `rust-toolchain.toml`、根 `Cargo.toml`/`Cargo.lock`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、`themes/`、`gelv/`（工具链等共享文件由 lead 处理；本任务只改 `docs/notes/` 与 `docs/design/liyunian-gelv/`）。

## 8. 遗留与门禁

**lead 侧**：把根 `rust-toolchain.toml` 抬到 1.101.0；按 M3 验收通过后的计划推进 M4 派发。工具链未抬版前，根 workspace 不能编译 GPUI 适配层。

**M4 首批必须闭环的事项**：

1. 适配层边界：`gelv-ui` 私有模块、公共 API 无 GPUI 类型、`test-support` 只进测试构建、组件 API 精确签名冻结并写进契约。
2. 截图测试环境：真实窗口 `render_to_image` + 固定 Windows 配置 + 打包字体 + 固定逻辑视口/UiScale；落盘同机逐字节基线、差异图与语义树导出；跨机 runner/容差策略写成配置。
3. 字体/排版：打包字体主字体分段、`FontStack` 解析、emoji 呈现路由、COLRv1 或单色回退验证、emoji 夹具不空白；省略号/最大行/tracking/基线/行盒；超长词换行策略。
4. 文本编辑内核：事务、grapheme、IME 安全、撤销/重做与历史分组，不直接复用官方示例。
5. 无障碍：格律语义层 → GPUI AccessKit/UIA 的映射、静态文本显式节点、Dialog 顶层窗口语义、虚拟列表计数/索引、语义树快照导出；真实窗口 UIA 冒烟。
6. Box/布局/排版/焦点/状态层/动效/elevation/浮层/滚动虚拟化：按对应设计文档逐项实现；浮层宿主与锚定/避让/模态/焦点归还、`uniform_list` 之上的可变高度与稳定 key 契约都要补；圆角容器内填充内容按自担圆角或遮罩处理。
7. 性能：release 基线测量 → 预算配置 → M5 前冻结；不引用本报告的 debug 数字作为预算。

**M4/M5 人工门禁与未验证项**：真实微软拼音组字/上屏/取消/候选窗与组字中按键、真实 Win32 剪贴板、鼠标拖选、Narrator 朗读与焦点顺序、真实硬件输入延迟、跨机器/GPU/驱动截图复现、跨显示器 DPI 拖动、可变高度虚拟列表（`list`/`ListDelegate` 首次实测）、GPUI 0.3.0 版本漂移评估。每项都在陈列室或验收记录中留证据，不以“M3 已预检”代替。
