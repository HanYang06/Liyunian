# 格律 UI 基座（gelv-ui）—— M4 原语地基（Box 核心 + 颜色/度量 + 动效运行时 + 抬升阴影）

本 crate 是 M4 所有原语的共同地基：私有 GPUI 0.3.0 适配层 + 平台无关的公开原语层 + 确定性测试环境。它当前交付的是适配层边界/API 封口/截图与几何基线/输入脚本与可控时钟、Box 核心（测量/排布协议、Hug/Fill/Fixed、min/max、margin、裁剪与命中、基线、出流、叶测量扩展点）、sRGB 颜色值与 source-over 合成、度量取整/hairline/圆角与缩放重算 helper、动效运行时 `motion`（`TransitionRuntime` 与 15 项标准过渡目录）、四级抬升与阴影（`Box::elevation` 统一应用配对表面/边界与多层外阴影，GPUI `BoxShadow` 绘制与 16 张抬升截图基线）以及 release 性能测量入口，不是完整的 M4；布局原语、排版与文本/图片绘制、焦点/滚动/浮层/语义等由后续任务补。设计依据：[ui-foundation.md](../../docs/design/liyunian-gelv/ui-foundation.md)、[engineering-foundation.md](../../docs/design/liyunian-gelv/engineering-foundation.md)、[box-model.md](../../docs/design/liyunian-gelv/box-model.md)、[theme-metrics.md](../../docs/design/liyunian-gelv/theme-metrics.md)；M3 选型与交接事实见 [2026-12-26-base-selection.md](../../docs/notes/2026-12-26-base-selection.md)。

## 1. 这一版交付了什么、还没做什么

**已交付：**

- 私有 GPUI 0.3.0 适配层：`gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`（Windows 上由 gpui_platform 选择 `gpui_platform_windows` + `gpui_renderer_d3d11`）；`test-support` 只通过本 crate 的 `test-support` 特性进入测试/示例构建（自引用 dev-dependency），默认依赖不启用测试特性。
- 宿主入口 `Host`：显式 `Theme` + Box 场景 + 应用缩放（`with_app_scale`），`run()` 打开真实窗口直到关闭；开窗前**动态递归扫描** `assets/fonts/` 并注册全部 `.ttf`（当前 7 族 13 个：Inter / JetBrains Mono / Noto Sans SC 各 3 档字重，Noto Emoji、Noto Sans Math、Noto Sans Symbols 2、Twemoji Mozilla 各 1 个；不维护硬编码文件名清单，字体资产切换自动跟随，见 [emoji 资产切换记录](../../docs/notes/2026-12-26-emoji-asset-switch.md)；扫不到字体或读取失败即报错，不落系统字体）；当前固定 1280×800 逻辑视口。
- 主题输入：`Theme` 包装真实 `PreparedTheme`/`ThemeSnapshot`（`Theme::prepare(&ThemeBundle, profile)` / `Theme::from_prepared`）；没有全局主题、没有静态“当前主题”。
- `UiScale`：单一有效缩放 = 系统 DPI × 应用缩放；换算公式与取整/hairline/圆角夹取/物理像素吸附的唯一实现集中在 `metrics.rs`，DPI 或应用缩放变化后用 `UiScale::recompute` 做纯数值重算（§2）。
- 颜色值层（`src/color.rs`，crate 私有）：sRGB 带 alpha 颜色值（分量校验到 `0..=1`，越界报错）、sRGB 编码值上的 source-over 与多层合成、经 `ThemeSnapshot` 的语义角色解析、WCAG 相对亮度/对比度辅助。`RenderContext::color` 返回 `Srgb`，`paint.rs` 把盒子的背景与边框颜色接到 GPUI；页面与公共样式面仍只接收 `Token<Color>`，不导出裸颜色或混合结果。
- 公开绘制原语 `Box` 与 Box 核心协议：背景/边框/圆角/内边距 token、Hug/Fill/Fixed 尺寸规则、min/max 约束、四边 margin、矩形 clip、出流定位（`offset` 兼容 + `out_of_flow`）、`LeafMeasure` 叶测量扩展点、测量/排布值对象（`Constraints`/`MeasureResult`/`IntrinsicSize`/`Overflow`/`BoxGeometry`/`LaidOutBox`）与 `hit_test`（语义见 §5）。
- 语义抬升与阴影（`src/elevation.rs` crate 私有）：从已预热主题快照解析 `elevation.flat/raised/overlay/modal` 的阴影层、配对 surface 与可选 border（经 `color::Srgb`，保留 alpha）；`Box::elevation(Token<Elevation>)` 统一应用配对表面/边界与外阴影，`adapter/paint.rs` 用 GPUI 0.3.0 的 `BoxShadow` 画多层外阴影（`blur_radius` 即高斯 σ，正负 spread、圆角、alpha 与祖先矩形裁剪），不进入布局/命中；新增 16 张抬升截图基线（§5、§6）。
- 四 profile × 四有效 UiScale 的截图 + 几何基线：16 张 Box PNG、16 份几何 JSON、1 份 manifest；每个用例同时断言几何不变量与像素探针（§6）。
- 可控时钟 `Clock` / `SystemClock` / `ManualClock`（§7）。
- 动效运行时 `motion`：`TransitionRuntime`（时间只来自注入的 `Clock`，时长/缓动只来自主题 token；每个 track 同时只有一段过渡；完成事件轮询；`retarget` 从当前值平滑续接；`cancel`/`remove` 清理语义；`ReducedMotion` 注入后立即切换）与 15 项标准过渡目录 `StandardTransition`（§7、§10）。
- 确定性测试环境（`testing`，`test-support` 特性）：`render_cases`（真实窗口 + `render_to_image`）、`run_input_script`（统一输入脚本：键盘/指针/滚轮 + 探针事件日志 + 延迟 + 帧节拍）、`run_hold`（性能驻留）、`load_png`/`save_png`/`diff_images`、`repository_theme`（§6–§8）。
- API 封口守卫：导出清单快照、公共代码底座标识符扫描、公共签名裸值类型扫描、样式面签名白名单、trybuild compile-fail（GPUI 类型 / 私有模块 / 裸颜色 / 裸 padding / 裸圆角 / 裸尺寸 / 裸边框 / 裸抬升等级 / 私有 elevation 模块）与一条 pass 调用形状样例（§4）。
- 模块地图与后续 subsystem 写作用域（§3）、如何新增原语/测试/基线（§4）、首轮 release 性能测量入口与数据（§8）。

**还没做（由后续 subsystem owner 按 §3 的写作用域补）：** 布局原语 HStack/VStack/Grid/Spacer/Adaptive/SplitPane（下一任务，走 §5 的 `ChildLayout` 钩子与 `allocate_fill`）；排版（字体回退、emoji 呈现路由、塑形、测量、基线、省略）与文本/图片节点绘制；焦点/键盘/指针接线与命中调度；文本编辑内核与接线；状态层运行时（将来消费 `color.rs` 的合成/对比度辅助与 `motion` 运行时）；浮层宿主；滚动与虚拟化；语义树与 UIA；M5 的组件/陈列室；`component-api.md` §8 五段调用样例与组件精确签名冻结（依赖组件壳，属于后续任务；本任务只冻结了原语/宿主/工具层 API 与其调用形状）；性能预算冻结（首轮 release 基线已落盘，`budget.status = pending`，M5 前由 lead 按实测冻结）。
## 2. 度量、缩放与换算（实现里唯一的一套公式）

- `UiScale` 是**有效缩放**：`有效 UiScale = 系统 DPI × 应用缩放`；`物理像素 = token dp × UiScale.effective`。
- GPUI 的逻辑坐标系已经扣除了系统 DPI：`窗口逻辑像素 = dp × 应用缩放 = dp × (UiScale / 系统 DPI)`；`物理像素 = 窗口逻辑像素 × 系统 DPI`。
- 测试与基线固定**有效** UiScale ∈ {1.0, 1.25, 1.5, 2.0}；在 125% 显示的 runner 上（`system_scale = 1.25`）应用缩放分别是 {0.8, 1.0, 1.2, 1.6}（例如 `UiScale::from_app_scale(1.25, 0.8) = 1.0`），所以四档 UiScale 的基线不依赖 runner 的显示缩放（窗口逻辑视口固定 1280×800，读回图像 1600×1000）。
- 布局的有效 dp 视口 = `窗口逻辑宽度 / 应用缩放`；根 Box 未指定尺寸时铺满它。§6 场景里的盒子位于固定 dp 坐标，因此物理尺寸随 UiScale 线性放大（例如 96dp 的盒子在 UiScale 2.0 下是 192 物理像素）。
- 取整只发生在绘制边界，唯一实现集中在 `metrics::UiScale`，`contract::RenderContext` 全部委托给它：`snap_len` 把长度 `round(dp × effective)` 到物理像素；`snap_rect` 把 x、y、右、下边分别取整后求宽高（避免逐边累加误差）；`border_px` 给出配置边框时的线宽，取整后至少 1 物理像素；`hairline_px` 恒为 1 物理像素（`border.hairline` 的保留语义，不是固定 dp）；`radius_px` 先取整再夹到 `min(宽, 高) / 2`（物理像素，完全圆不溢出盒尺寸）；`to_logical` 把物理像素除以 `system_scale` 换回 GPUI 窗口逻辑像素。布局几何全程 f64 dp，不逐步取整（theme-metrics §4.1）。
- DPI 或应用缩放变化后，宿主用 `UiScale::recompute(previous_system_dpi, new_system_dpi, app_scale_override)` 重算有效缩放：`app_scale_override = None` 保留原应用缩放（由 `effective / previous_system_dpi` 反推），`Some(scale)` 改用新的应用缩放；它只做数值，不监听窗口事件，宿主拿到新值后整窗重建布局约束。
- 颜色值是带 alpha 的 sRGB，分量归一化到 `0..=1`；合成在 **sRGB 编码值** 上做 source-over：不透明底色是 `out = src * a + dst * (1 - a)`，带 alpha 的底色按一般 Porter–Duff source-over 求未预乘结果；多层合成按从下到上依次叠加。`RenderContext::color` 经 `ThemeSnapshot` 取出 `Srgb`，`paint.rs` 只做 `Srgb → GPUI Hsla` 的类型转换，不在 CPU 做混合或线性化。GPUI 0.3.0 的 D3D11 渲染目标为 `B8G8R8A8_UNORM`、混合状态 `SRC_ALPHA` / `INV_SRC_ALPHA` / `ADD`，着色器输出 sRGB 编码值，因而屏幕上就是 sRGB 编码值上的 source-over；真实窗口像素探针（§4）证实这一点，路径出处见 [2026-12-26-metrics-color.md](../../docs/notes/2026-12-26-metrics-color.md)。
- 主题取值全部经 `RenderContext` / `LayoutContext` 读已预热快照；渲染期间不读文件、不做字符串查找。

## 3. 模块地图、所有权边界与后续 subsystem 写作用域

| 模块 / 文件 | 可见性 | 现状 | 职责与后续 owner |
| --- | --- | --- | --- |
| `src/adapter/`（`mod.rs`、`app.rs`、`fonts.rs`、`paint.rs`、`test_support.rs`） | 私有 | 已实现 | 整个 crate 唯一允许出现 `gpui` / `gpui_platform` 的地方：宿主窗口入口与 `UiRoot`、字体注册（`fonts.rs` 动态扫描 `assets/fonts/` 下全部 `.ttf`，无硬编码文件名）、Box 绘制、测试会话驱动与帧等待。后续节点绘制由 `adapter/paint.rs` 增加分支（与 `contract` 同步改）；其他 subsystem 不要把 GPUI 类型带进来，绘制/平台能力找适配层 owner 协调 |
| `src/contract/mod.rs` | 私有 | 最小契约已实现 | `RenderContext`（主题、有效 UiScale、系统 DPI、视口、物理取整/边框线宽/圆角/物理↔逻辑换算、`color` 经 `color::resolve` 返回 `Srgb`）、`LayoutContext`（主题 + 有效 dp 视口）、`Node`（元素树：当前只有 `Box`）、`Response`（交互响应占位）。度量换算只委托 `metrics.rs` 的单一实现。后续子系统在这里加节点变体与上下文方法（共享编辑点） |
| `src/color.rs` | 私有 | 已实现 | sRGB 颜色值 `Srgb`（带 alpha，分量校验不夹取）、sRGB 编码值 source-over 与多层合成、经 `ThemeSnapshot` 的语义角色解析、WCAG 相对亮度/对比度辅助。只服务 crate 内绘制、状态层与测试；不导出裸颜色/混合结果，页面只传 `Token<Color>` |
| `src/elevation.rs` | 私有 | 已实现 | 把快照里的 `elevation.*` 复合 token 解析成 `ResolvedElevation`（阴影层偏移/σ/spread 的 dp 值、`Srgb` 颜色、配对 surface 与可选 border）；防御性清洗（非有限归 0、σ 夹到 >= 0）；`shadow_logical_px` 统一 dp→GPUI 逻辑像素换算。不导出裸阴影/模糊/偏移，页面只能经 `Box::elevation(Token<Elevation>)` 选等级；由 `api_surface` 的 `elevation_layer_stays_crate_private` 守卫 |
| `src/theme.rs` | 公开 | 已实现 | `Theme` 包装 `PreparedTheme`/`ThemeSnapshot`；`Theme::prepare` / `from_prepared`；无全局主题 |
| `src/metrics.rs` | 公开 | 已实现 | `UiScale` 公开 API（`new`、`from_app_scale`、`recompute`、`effective`、`app_scale`、`Default`）与 crate 内唯一的度量换算实现：取整、物理像素网格吸附、边框线宽至少 1px、hairline=1px、圆角夹取、物理/逻辑换算、有效 dp 视口 |
| `src/geometry.rs` | 公开 | 已实现 | 平台无关 dp 几何值 `Point` / `Size` / `Rect`（`right`、`bottom`、`inset`、`intersect`、`contains`） |
| `src/time.rs` | 公开 | 已实现 | `Clock` trait、`SystemClock`（生产）、`ManualClock`（可控测试时钟）；动效运行时（`src/motion.rs`）消费 |
| `src/motion.rs` | 公开 | 已实现 | 平台无关动效运行时：`TransitionRuntime`、`TransitionTokens`、`EasingCurve`、`DurationRole`/`EasingRole`、`TransitionTiming`、`TransitionStatus`、`TransitionView`、`CompletedTransition`、`Track`、`Interpolate`、`ReducedMotion`、`StandardTransition`；只描述时间、曲线与动效性质，不消费颜色/状态（状态层、浮层、滚动、进度组件接入） |
| `src/tokens.rs` | 公开 | 已实现 106 个句柄 | 与 `gelv-theme` 的 `RoleInventory::standard()` 一一对应（单元测试核对数量/key）；新增角色顺序：设计文档 → `gelv/theme` 清单 → 此文件 |
| `src/box_model.rs` | 公开 | Box 核心已实现 | 公开 `Box` / `SizeRule` / `FillWeight` / `Margin` / `LeafMeasure` 与协议值对象（`Constraints`、`MeasureResult`、`IntrinsicSize`、`Overflow`、`BoxGeometry`、`LaidOutBox`）；内部测量/排布（`measure_box`、`arrange_box`、`layout`）、`ChildLayout` 排列钩子与 `allocate_fill`（下一任务布局原语复用）、`.elevation(Token<Elevation>)` 的配对绘制数据（`BoxPaint.elevation`）。后续只增方法与枚举变体，不改既有几何语义 |
| `src/host.rs` | 公开（`Host` 根重导出） | 已实现 | 宿主入口；窗口大小、运行时切换、事件回调由后续任务追加 |
| `src/testing.rs` | 公开（仅 `test-support`） | 已实现 | 测试环境公开 API：`render_cases`、`run_input_script`、`run_hold`、PNG/差分、几何报告、输入脚本类型、`repository_theme` |
| `src/lib.rs`、`src/error.rs` | 公开/私有 | 已实现 | 公开模块与重导出清单（守卫快照对象）、`UiError` |

**计划中、尚未创建的模块文件（后续 owner 各自独占新文件，互不冲突）：** `src/typography.rs`（字体回退、emoji 呈现路由、塑形、断行、测量、基线、省略）、`src/layout.rs`（HStack / VStack / Grid / Spacer / Adaptive / SplitPane）、`src/focus.rs`（焦点模型、键盘分发、指针捕获与命中测试）、`src/text_input.rs`（编辑内核 + 接线）、`src/state.rs`（交互状态层）、`src/elevation.rs`（四级抬升与阴影）、`src/overlays.rs`（浮层宿主、锚定/避让、模态、焦点陷阱与归还）、`src/scroll.rs`（滚动状态、滚动条、虚拟化契约）、`src/semantics.rs`（格律语义树与 AccessKit/UIA 映射）。对应测试放 `tests/<subsystem>*.rs`，基线放 `tests/baselines/<subsystem>/`，性能场景在 `examples/perf_baseline.rs` 里加 mode。

**共享编辑点（会被多个 subsystem 改动；动它们需要在任务里声明）：**

- `src/lib.rs` + `tests/api_surface.rs` 的导出快照 + 本 README 的公开 API 清单：新增公开模块/名字三处同步并评审；
- `tests/api_surface.rs` 的 `PUBLIC_FILES` 与 `STYLE_SURFACE_FILES`：新增公开源文件、原语/组件构造器文件必须登记，否则守卫漏检；
- `src/contract/mod.rs` + `src/adapter/paint.rs`：新增节点类型及绘制分支；
- `src/box_model.rs`：Box 公开方法与几何语义的扩展（只增方法/枚举变体，不改既有语义）；
- `src/tokens.rs`：只有新增语义角色才改；
- `gelv/ui/Cargo.toml` 与 `Cargo.lock`：依赖变更；GPUI 版本保持精确 pin；
- `tests/baselines/**`：基准更新需评审（§6）。

其余文件按子系统独占：不跨文件挪动别人的模块，不把底座类型带出 `adapter`，不绕过公开 API 给测试开暗门。

## 4. 如何新增原语、测试与基线

**新增原语：** (1) 先在设计文档对应条款落定；(2) 在 `src/contract/mod.rs` 给 `Node` 加节点变体（例如 `Text(..)`），并在 `src/adapter/paint.rs` 加绘制分支（GPUI 类型只留在 adapter）；(3) 公开构造器放独立子系统文件（如 `src/typography.rs`），参数只用 `Token<...>`、闭集枚举、结构布尔、子节点与纯文本内容；需要新文件就加进 `PUBLIC_FILES` 与 `STYLE_SURFACE_FILES`，同步 `src/lib.rs` 导出与本 README；(4) 加纯值/几何/截图测试；(5) 给 compile-fail 守卫加对应“裸样式必须不能编译”的样例；(6) 需要时在 `examples/perf_baseline.rs` 加性能场景。

**新增测试：** 不弹窗的纯值与几何测试放 `tests/<name>.rs` 或单元测试；真实窗口测试用 `testing::render_cases` / `run_input_script` / `run_hold`；每个截图用例是一个 `RenderCase { name, theme, ui_scale, scene }`，建议沿用 `tests/screenshots.rs` 的流程：先收集所有失败 → 写诊断产物 → 测试最后一次性断言汇总。一个测试二进制只能启动一次 GPUI 应用（`application().run` 不重入），需要多个独立会话就拆成多个测试文件。

**颜色与度量验证：** `src/color.rs` 的单元测试覆盖 token 分量转换与非法值拒绝、不透明/半透明底色的 source-over、多层叠加顺序、WCAG 参考亮度/对比度与真实主题角色解析；`src/metrics.rs` 的单元测试覆盖 100/125/150/200% 取整、边界分别取整、边框至少 1 物理像素、hairline 恒 1 物理像素、圆角夹取与 `UiScale::recompute`。`tests/color_blending.rs` 用真实窗口与半透明 `color.state.*` 状态层做像素探针（取 48dp 实心方块中心，避开圆角/抗锯齿），把实测与测试内独立计算的 sRGB source-over 期望以及“线性空间混合”对照比较；`tests/metrics_scale.rs` 只走公开 `UiScale` API。

**截图与几何基线：** 比较 `cargo test -p gelv-ui --test screenshots`；更新 `GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test screenshots`，更新后必须复查 PNG 与几何 JSON 的变更原因（基准变更单独审阅，不能全量更新掩盖错误）。

**API 封口守卫：** `cargo test -p gelv-ui --test api_surface --test compile_fail`。有意修改公开 API 后重新生成 trybuild 预期：`TRYBUILD=overwrite cargo test -p gelv-ui --test compile_fail`，逐条审阅 `tests/ui/*.stderr`。

**性能：** `pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1`（构建 release 示例、跑 startup/switch/input/hold、外部采样内存、写 `perf/baseline.json`）；单跑 `target/release/examples/perf_baseline.exe --mode startup|switch|input|hold ...`。

**标准检查（worktree 根目录）：** `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`。

## 5. 公开绘制原语 `Box` 与测量/排布协议

**公开 API（样式面只收 token / 闭集 / 协议值对象）：** `Box::new()`、`width(SizeRule)`、`height(SizeRule)`、`min_width(Token<Length>)`、`max_width(Token<Length>)`、`min_height(Token<Length>)`、`max_height(Token<Length>)`、`padding(Token<Length>)`（四边等宽）、`margin(Margin)`（`Margin::all/xy/new`，四边来自 token，缺省 0，不允许负值）、`background(Token<Color>)`、`border(Token<Color>, Token<Length>)`（颜色与线宽必须一起给）、`radius(Token<Length>)`、`clip(bool)`、`offset(Token<Length>, Token<Length>)`、`out_of_flow(Token<Length>, Token<Length>)`、`elevation(Token<Elevation>)`、`content(Arc<dyn LeafMeasure>)`、`child(Box)`、`children(impl IntoIterator<Item = Box>)`；`SizeRule::{fixed(Token<Length>), hug(), fill(FillWeight), Fixed(Token<Length>), Hug, Fill(FillWeight)}` 与 `FillWeight::{ONE, TWO, THREE, new(u32), value()}`（0 归一为 1）。纯几何入口：`Box::measure(&Theme, Constraints) -> MeasureResult`、`Box::layout(&Theme, Size) -> LaidOutBox`、`LaidOutBox::hit_test(Point) -> Option<&LaidOutBox>`。原生数字、字符串与裸 `Color`/`Length` 等进入样式面仍不可编译（`tests/ui/` 的 compile-fail 增加裸 min/max、裸 margin、裸 Fill 权重、裸抬升等级与私有 `elevation` 模块样例）。

**协议值对象（从 `gelv_ui::box_model::*` 取；根重导出仍只有 `Box` 与 `SizeRule`）：** `Constraints`（`min_width`/`min_height` 有限非负下界、`max_*` 上界可无限、`available_*` 父布局当前可提供尺寸）、`MeasureResult`（border box `size`、相对 border box 顶边的 `baseline` 与 `has_baseline`、`intrinsic`、`overflow`）、`IntrinsicSize`（min/max 内容宽度）、`Overflow`（宽/高溢出量与 `unbounded_fill` 诊断）、`BoxGeometry`（`border_box`/`padding_box`/`content_box`/`clip_rect`/`effective_clip`/`hit_rect`/绝对 `baseline`/`has_baseline`/`overflow`）、`LaidOutBox`（`geometry`、`children` 与 `hit_test`）。`LeafMeasure` 是公开的叶内容测量扩展点：输入内容区约束（已扣 border+padding），返回内容尺寸、首行基线（相对内容区顶边）、固有宽度与溢出；要求 `Send + Sync + 'static` 的纯函数（不读坐标/兄弟、无副作用、同输入同结果），不得暴露 GPUI 类型或裸样式；非有限/负返回值由 Box 清洗为 0。文本的 `LeafMeasure` 实现随排版层接入。

**尺寸规则与分配：** `Fixed` 取 token 值再夹进 min/max；`Hug` 按内容固有尺寸收缩，有限宽度下由叶内容（文本换行）或子布局自行收窄，再夹进 min/max；`Fill(weight)` 沿父布局对应轴按正整数权重参与剩余空间分配，限制到 min/max 后把被夹掉的余量重新分给仍需空间的项直至稳定（`allocate_fill` crate 内协议辅助，下一任务 HStack/VStack/Grid 直接复用）。最小优先：请求上界小于下界或可用空间放不下最小时，保留最小尺寸并把差值记入 `Overflow`（可检测溢出，不静默压扁）。默认显式定位模式下 Fixed 子项不被父可用尺寸夹取，超出父盒时由自身与父盒报告溢出（保留既有溢出绘制语义）。无确定可用空间的轴上请求 Fill 时记 `unbounded_fill` 诊断并按内容 Hug 回退，不猜尺寸。根盒在 `Box::layout` 里未指定宽高时铺满有效 dp 视口；非根未指定宽高为 0；根盒的 `margin` 不参与定位。

**几何、margin 与出流：** `border box = content box + 2 × (border + padding)`；`padding_box` 内缩边框；`content_box` 再内缩 padding；`padding` 与 `border` 四边等宽，`margin` 四边可不同且不参与背景、裁剪或命中，只占父布局空间并按左上 margin 定位子项；同层 margin 不合并（每项各自完整计入）。出流子项不参与兄弟测量/排布，不进入父盒 Hug 尺寸、固有宽度与基线，绘制顺序仍按加入顺序：
- `.offset(x, y)`（保留首段语义）：相对父项 **content box 原点** 定位；
- `.out_of_flow(x, y)`（box-model §6 的出流入口）：相对包含盒 **padding box 原点** 定位，Fill 填 padding box；
两者都叠加自身左上 margin，同时设置时 `out_of_flow` 优先；下一任务的布局原语把二者都当出流子项处理。

**基线：** 在测量阶段给出：优先取叶内容的首行基线（相对内容区顶边，加 border+padding 得到相对 border box 顶边）；没有叶内容基线时取第一个有基线的流内子项首行基线；都没有则退到 border box 底边（`has_baseline = false`）。`LaidOutBox.geometry.baseline` 是窗口绝对 y 坐标。

**裁剪、圆角与命中：** `clip(true)` 时子项绘制与命中都裁到 padding box 的**矩形**边界（`effective_clip` 是祖先与本盒 clip 的交集）；圆角只作用在本盒背景/边框，不切裁剪也不缩小命中。`BoxGeometry.hit_rect` 是本盒自身的命中矩形（border box ∩ 祖先有效裁剪，不含本盒自己的 clip）；`LaidOutBox::hit_test(point)` 按绘制逆序返回最上层、最深的命中盒：未被裁剪的溢出子项在父 border box 外仍可命中，被 clip 裁掉的部分不可命中；margin 不属于命中区域。几何与绘制共用同一份 `LaidOutBox`。

**绘制接线与基线：** 先父项背景/边框/圆角/阴影，再子项；`adapter/paint.rs` 直接消费 `LaidOutBox.geometry` 与 `BoxPaint.elevation`。Box 核心加入后 16 张既有截图与 16 份几何 JSON 基线保持不变；抬升任务另加 `tests/baselines/elevation/**` 的 16 张新基线，不改旧基线（§6）。

**子项排列协议挂点（crate 私有）：** `Box` 内部可以挂一个 `ChildLayout`（`measure`/`arrange` 子项），默认是显式定位模式；下一任务 HStack/VStack/Grid 通过 `measure_box`/`arrange_box`/`arrange_positioned_child`/`allocate_fill` 与公开协议值对象实现并挂上排列策略，不改 Box 核心。`LeafMeasure` 的文本实现、`Node`/文本与图片绘制由排版适配层接。

**语义抬升与阴影（`elevation.*`，elevation.md §2–§5）：** `Box::elevation(Token<Elevation>)` 是唯一公开入口，只收 `tokens::ELEVATION_FLAT/RAISED/OVERLAY/MODAL` 四个等级 token；裸阴影、裸模糊、裸偏移和自定义贝塞尔不公开，`elevation` 解析层保持 crate 私有。应用规则：
- **统一配对：** 设置 elevation 后，背景色与边框色只来自等级 token 的配对角色（`surface` 与可选 `border`），同时设置的 `.background(...)` / `.border(...)` **颜色**被忽略，避免把 modal 阴影与别的表面乱配；边框线宽按 Box 的 border token 规则取：等级带边框时优先用 `.border(_, width)` 的线宽 token，未配置时用 `border.1`（1dp）；`flat` 没有边界，不画边框、线宽为 0（即使写了 `.border`）。配对表面与边界是否属于 `color.bg.*` / `color.border.*` 及正确等级配对由 `gelv_theme` 的主题检查在 prepare 阶段保证。
- **几何与命中：** `elevation` 不改变 border box 的尺寸/位置、命中矩形、滚动范围、Tab/绘制顺序；阴影画在 border box 之外，不进入 `LaidOutBox.geometry`。配对边框与 `.border` 一样参与 Box 盒模型（`padding_box`/`content_box` 按边框内缩，Hug 尺寸按 Box 规则包含边框）：例如 `raised` 默认带 1dp 边框，`flat` 不带边框；这与 box-model §2 的 border 字段一致，不是阴影造成的布局变化。
- **阴影绘制：** `src/elevation.rs` 解析快照里的阴影层（`offset_x/offset_y`、`blur` 高斯标准差 σ、`spread`、带 alpha 的 `Srgb` 颜色），`adapter/paint.rs` 直接映射 GPUI 0.3.0 的 `BoxShadow`：`blur_radius` 就是 σ（GPUI/D3D11 不做 CSS 的 `blur = 2σ` 换算）、`spread_radius` 正负可用；偏移/σ/spread 用同一份逻辑单位换算（`dp × 应用缩放`，GPUI 再按系统 DPI 还原为物理像素），每次按逻辑单位重算，不拉伸位图。层列表顺序与 token 的 `shadow` 列表一致（列表顺序即绘制顺序，后列出的层叠在上面）。
- **圆角与裁剪：** 阴影与背景/边框使用同一个夹取后的圆角（`radius_px`），遵守本盒圆角；本盒的 `clip(true)` 只裁子项，不裁自己的阴影；祖先的 `clip(true)` 通过矩形容器裁掉子盒阴影越出父 padding box 的部分（GPUI `overflow_hidden` 的内容遮罩对阴影生效；圆角不进入裁剪形状）。阴影不影响命中与布局。
- **颜色：** 阴影颜色经 `crate::color::Srgb` → GPUI `Hsla` 转换，与背景/边框走同一 D3D11 sRGB 编码值 source-over 混合路径，不预乘、不线性化。
- **验证：** `tests/elevation.rs` 在真实窗口上对四 profile × 四 UiScale 做截图基线（`tests/baselines/elevation/**`）与像素探针：flat 无阴影/配对 canvas；raised/overlay/modal 中心为配对表面、顶边为 `BORDER_SUBTLE`、盒下有可见阴影、圆角外角不被表面填满；显式 `.background`/`.border` 颜色被等级覆盖且显式线宽 token 生效；祖先 clip 内阴影可见、clip 外回到 canvas；`light` 12dp 处阴影深度跨 100/125/150/200% 恒定（实测 18 个 RGB 单位和，`light-high` 15），证明按逻辑单位重算。

**明确未包含：** 布局原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane）、焦点环绘制、指针/焦点/无障碍接线、文本/图片节点与绘制、滚动裁剪容器；v0 抬升只做外阴影，不做内阴影、文字阴影或自定义阴影 API；阴影几何缓存尚未做。

## 6. 确定性测试环境与基线结果

**环境：** 真实 GPUI 窗口 + `Window::render_to_image()`（gpui 的 `test-support` 特性只由本 crate 的 `test-support` 特性开启，经自引用 dev-dependency 只作用于测试与示例；`cargo build -p gelv-ui` 默认不启用）。窗口固定 1280×800 逻辑像素、居中、标题「格律 — 测试窗口」；开窗前动态扫描 `assets/fonts/` 并注册全部 `.ttf`（当前 7 族 13 个，含 Twemoji Mozilla 与 Noto Emoji 回退），扫不到字体、读取失败或任一文件缺失即失败，不落系统字体；测试不读网络、不读用户配置、不读系统当前字体作为主字体。帧推进用 1ms 执行器轮询让出平台事件循环（真实窗口需要事件循环才能出帧），不是用固定 sleep 推进格律时间——状态/动效时间走可注入的 `Clock`。

**用例：** 4 profile（light、dark、light-high、dark-high）× 4 有效 UiScale（1.0 / 1.25 / 1.5 / 2.0）= 16 个 `RenderCase`；同一会话复用同一个真实窗口：改根视图状态 → 等下一帧回调 → `render_to_image` 读回 → 附带几何报告与 `switch_ms`。

**结果（本机 Windows 11、显示 125%、`system_scale = 1.25`、2026-12-26）：** 16/16 通过；每张图像 1600×1000；16 张基线 PNG 约 37–44 KB，16 份几何 JSON + `manifest.json` 位于 `tests/baselines/`；整份截图测试（会话 + 比较 + 两个纯值测试）约 3–6 秒；会话首帧约 185–195 ms（debug 测试进程，不是性能数字；release 性能见 §8）。

**每个用例断言：**

1. **基准比较：** 与已提交 PNG 逐像素比较（同机零容差：`diff_pixels = 0` 且尺寸一致）并且几何 JSON 语义相等（`serde_json::Value` 相等）。
2. **几何：** 根、wrapper、A、芯片、B、B 子项、C、C 子项、D、D 子项的 dp 矩形逐项核对（期望值由真实 token 的 dp 值推导，不写死像素数）；所有节点满足 `border box = content + padding + border`、`clip_rect == padding box`（开启裁剪时）或为 `None`、`physical.border_box` / `physical.padding_box` = `round(dp × UiScale)` 规则、`physical.border_width_px`、`physical.radius_px`（含半边长夹取）、`physical.effective_clip` 与 dp 有效裁剪一致；B 与 D 的裁剪矩形等于各自 padding box；B 子项/D 子项的有效裁剪等于父 padding box 或父的有效裁剪（交集）。
3. **像素探针（坐标由几何推导的物理像素）：** 画布背景（dp 600,400）；A 内容区背景、A padding 区背景、A 芯片中心；A 圆角外左上角像素是画布色；A 顶边直边边框环是 `BORDER_DEFAULT`；B 右边框环（子项被裁在 padding box 内、不盖边框）是 `BORDER_SUBTLE`；B padding 内子项颜色是 `INFO_DEFAULT`；B 盒外（dp +6）被裁到画布色；C 盒外（dp +6）溢出子项仍可见（`INFO_DEFAULT`）；C 盒内子项颜色；D 圆角外左上角像素是子方块 `DANGER_DEFAULT`（矩形裁剪不切圆角）；D 圆内顶部父背景 `BG_RAISED`；D 子方块内部 `DANGER_DEFAULT`。全部颜色取自真实主题快照的 token 值。

**场景与基线：** 见 `tests/screenshots.rs::scene()` 的注释与 `tests/baselines/geometry/*.json`：A 表面卡片（`BG_SURFACE`、`BORDER_DEFAULT×BORDER_2`、`RADIUS_5`、`padding SPACE_4`，内含 `ACCENT_DEFAULT` 芯片）；B 裁剪溢出卡（`clip=true`，子项 96×32dp 被裁在 padding box 右边 239dp）；D 圆角父盒（`RADIUS_FULL` → 48dp 圆、`clip=true`）+ 左上角 32×32dp `DANGER_DEFAULT` 子方块（圆外仍可见）；C 相同样式但 `clip=false`（子项溢出到父盒外可见）。四 profile 只在颜色上不同、几何相同；四 UiScale 的几何（dp）相同、物理像素按 `UiScale` 线性放大。

**Box 核心后的基线：** 2026-12-27 加入 Box 核心后，16 张截图与 16 份几何 JSON 基线均未变化（既有场景的 `.offset` 相对 content box 原点、根铺满视口、Fixed 尺寸与 clip 语义全部保留）。

**抬升截图基线（2026-12-27 新增）：** `tests/elevation.rs` 用真实窗口渲染一个抬升场景（`BG_SURFACE` 父面内的 flat 子盒；64×64dp、圆角 16dp、`clip(true)` 的 raised / overlay / modal 卡片；祖先 `clip(true)` 容器内的 overlay 子盒；显式背景/边框色与 elevation 同写的配对覆盖卡），覆盖 4 profile × 4 UiScale = 16 张 PNG，放在 `tests/baselines/elevation/screenshots/`（另附 `manifest.json` 与 `tests/baselines/elevation/README.md`）。每个用例断言：配对表面/边框色、阴影在盒下方可见、圆角外角不被表面填满、祖先 clip 外回到 canvas、clip 内阴影可见、flat 无阴影无边框、缩放一致性（`GELV_ELEVATION_DEBUG=1` 可打印 12dp 处阴影深度）。实测（本机 Windows 11、显示 125%、2026-12-27）：16/16 通过，每张 1600×1000；12dp 处阴影深度 `light` 四档均为 18、`light-high` 均为 15、`dark` 均为 3（`dark-high` 的 12dp 环境阴影在 8 位量化下为 0，但近边缘阴影探针仍可见）；整份测试约 3–9 秒。旧 `tests/baselines/**` 16 张 Box 基线仍零差异。

**抬升基线更新/审查流程：** 普通比较 `cargo test -p gelv-ui --test elevation`；仅在审阅并接受视觉变化后更新：`$env:GELV_UPDATE_ELEVATION_BASELINES = '1'; cargo test -p gelv-ui --test elevation`。更新后逐张打开 `tests/baselines/elevation/screenshots/*.png` 核对阴影可见性、圆角、前后层级与配色；不要把 `GELV_UPDATE_BASELINES` 与 `GELV_UPDATE_ELEVATION_BASELINES` 混用（两者基线独立、互不覆盖）。失败诊断产物在 `target/gelv-ui-failures/elevation/<case>/`（`actual.png`、`diff.png`、`report.txt`）。

**失败产物与流程：** 任一断言失败时在 `target/gelv-ui-failures/<case>/` 写 `actual.png`、`diff.png`（差异像素亮红、相同像素黑）、`geometry.json`、`report.txt`（全部失败消息），测试汇总全部用例失败后再断言，不静默通过；`repository_themes_prepare_for_all_profiles` 另检查四个真实主题都能 prepare。

**基准口径与跨机：** 同机同配置逐字节零容差；换机器/GPU/驱动/DPI 时，在固定 Windows runner 重建基准后用测试配置写明的像素容差比较（容差不在测试里临时放宽）；`manifest.json` 记录 runner（窗口 `scale_factor`）、逻辑视口、profile、缩放与字体。跨机器容差矩阵与 runner 切换流程尚未建立（遗留，见 §9）。截图里没有文字，D3D11 抗锯齿只影响圆角与边框边缘；探针只采样实心区域与远离圆角的直边，不依赖抗锯齿细节。

**测试快捷键：** 普通比较 `cargo test -p gelv-ui --test screenshots`；更新基准 `GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test screenshots`（会重写 `tests/baselines/screenshots/*.png`、`geometry/*.json` 与 `manifest.json`，需逐项审阅）。抬升基线用 `cargo test -p gelv-ui --test elevation` 比较、`GELV_UPDATE_ELEVATION_BASELINES=1 cargo test -p gelv-ui --test elevation` 更新（`tests/baselines/elevation/**`，需逐张审阅）。

## 7. 统一输入脚本与可控时钟

**输入脚本 `InputScript`：** `.key(&'static str)`（`Keystroke::parse` 语法；探针窗口把 `a` 绑定到探针动作 `ProbeKey`）、`.click(x_dp, y_dp)`（按顺序派发 MouseMove → MouseDown → MouseUp）、`.scroll(x_dp, y_dp, dy_dp)`（先 MouseMove 再滚轮，`dy` 为 dp、负值向上）。`InputStep` 标 `non_exhaustive`，IME 合成步骤由文本输入子系统追加。坐标 dp → 窗口逻辑像素按应用缩放换算。

**`testing::run_input_script(theme, ui_scale, &script)`：** 打开真实探针窗口（根视图持有焦点，`key_context("GelvUiProbe")`，鼠标按下/释放与滚轮监听器——探针注册只在 `test-support` 构建里编译），逐步派发并等待下一帧回调，返回 `InputReport { first_frame_ms, system_scale, viewport_logical, events, steps, frame_intervals_ms }`：`events` 是探针日志（`key:probe`、`mouse_down@x,y`、`mouse_up@x,y`、`scroll@x,y:dy`，坐标换算回 dp 保留 1 位小数）；每一步 `latency_ms` 是派发到下一帧回调的毫秒数，`handled` 表示按键被绑定消费或探针记录了事件，`events_added` 是该步新增事件数；最后连续刷新 48 帧采集 `frame_intervals_ms`（47 个相邻间隔）。

**测试 `tests/input_script.rs`：** `key("a") + click(24, 32) + scroll(48, 56, -40)` → 事件恰好是 `key:probe; mouse_down@24.0,32.0; mouse_up@24.0,32.0; scroll@48.0,56.0:-40.0`，三步全部 handled，每步延迟在 (0, 2000) ms，帧节拍平均在 (5, 105) ms（本机实测约 16.7 ms，即 60Hz vsync 量级）。这证明脚本走的是 GPUI 的真实分发路径（动作、命中盒悬停、滚轮），不是直接调用私有方法跳到终态。

**时钟：** `time::Clock { fn now(&self) -> Duration }`；`SystemClock`（生产用真实单调时钟）与 `ManualClock`（可控测试时钟：`advance`/`set`，从不读真实时间，`Send + Sync`）。`tests/public_api.rs` 与 `time.rs` 单元测试验证 `ManualClock` 推进不需要真实等待、可作为 trait 对象使用、`SystemClock` 单调。**动效运行时（`motion`）：** `TransitionRuntime<V: Interpolate = f64>` 用 `TransitionRuntime::new(&theme, clock, ReducedMotion)` 创建，内部只保存 `Arc<dyn Clock + Send + Sync>` 与从主题九个动效 token 解析出的 `TransitionTokens`；没有全局时钟、全局主题或单例，两个运行器互不影响。`track(track, from, to, timing)` 在注入时钟的当前时间开始一段过渡（同一 track 的新 `track` 替换旧过渡，旧过渡被静默取消）；`retarget(track, to, timing)` 先把旧过渡推进到当前时钟并读取当前值，再从该值平滑续接到新目标（不跳回起点，旧的在途过渡不产生完成事件；若旧过渡其实已到点则先正常完成）；`tick(now)` 推进全部运行中的过渡，到点精确落到目标；`cancel(track)` 冻结当前值且不产生完成事件；`remove(track)` 用于组件卸载，返回最后值并丢弃该 track 尚未拉取的完成事件。状态为 `running` / `completed` / `cancelled`，`transition(track)` 给出 `from`/`to`/`value`/`start`/`duration`/`progress`/`eased`/`timing`/`status` 的只读快照。完成事件由 `poll_completed()` 拉取（每段至多一次）；`is_idle()` 为真表示没有活动过渡，`next_deadline()` 给出运行中过渡最早结束的绝对时间，静止时为 `None`——宿主只在这些情况请求帧。

**时长与缓动：** `DurationRole`（instant / fast / normal / slow / deliberate）与 `EasingRole`（standard / enter / exit / linear）是 `motion.duration.*`、`motion.easing.*` token 的闭集角色；公开入口只接受角色、`TransitionTiming` 或目录条目，没有裸毫秒或自定义贝塞尔。`EasingCurve::sample` 对 cubic-bezier 做二分求值（端点精确、越界夹取、NaN 落在起点、允许 y 过冲不夹取），`linear` 恒等曲线直接返回进度；曲线由 `TransitionTokens::from_theme` 从主题 `Easing` token 复制四个控制参数。

**减少动态效果：** `ReducedMotion::{Full, Reduced}` 由宿主/系统显式注入，运行器不读取系统。选择 `Reduced` 时所有过渡立即到达目标（等价 `instant` 的零时长，不产生活动帧）；运行中途切到 `Reduced` 会让所有运行中的过渡立即落到各自目标并入队一次完成事件；切回 `Full` 只影响之后新建的过渡。motion.md §6 允许的“极短透明度变化或立即切换”里，本实现统一选择立即切换（不发明没有 token 的“最短过渡”）；不定进度等必要的忙碌反馈由组件以静态表达保留。

**标准过渡目录：** `StandardTransition` 定义 15 项：hover / pressed / selected / disabled（fast + standard）、focus-ring（instant + linear，立即显示不延迟）、overlay-enter（normal + enter）、overlay-exit（fast + exit）、tooltip-enter（normal + enter）、tooltip-hide（fast + exit）、toast-enter（normal + enter）、toast-exit（fast + exit）、scrollbar-fade（fast + exit）、scroll-to（deliberate + standard，受距离限制的上界，滚动子系统按距离用同一组角色缩短）、progress-loop（slow + linear，`loops()` 为真）、layout-resize（deliberate + standard，默认不用、可中断）。`spatial()` / `loops()` 标出涉及空间几何或连续循环的条目，供组件在减少动态效果下提供静态替代线索；目录不消费颜色或状态层。

`testing::run_hold` 里的真实秒级等待只用于性能驻留测量，不用于确定性测试的时间推进。过程记录见 [2026-12-26-motion-runtime.md](../../docs/notes/2026-12-26-motion-runtime.md)。

## 8. 性能测量入口与首轮 release 基线

**入口：** `gelv/ui/examples/perf_baseline.rs`（必须用 release 构建；debug 数字不是性能数字）与 `gelv/ui/scripts/perf-baseline.ps1`（一键构建、跑各 mode、用 PowerShell 在进程外每 2 秒采样 WorkingSet64/PrivateMemorySize64、写 `gelv/ui/perf/baseline.json`；`-SkipBuild` 复用已有 release 产物）。

**模式：** `--mode startup`（进程 main 入口在解析参数前记时 → 首次 `on_next_frame` 回调；脚本跑 3 次独立进程）；`--mode switch`（同一会话：light → dark → light-high → dark-high 切主题，再 light 100% → 125% → 150% → 200% 切有效 UiScale；每个用例记 `switch_ms` = 改根视图状态到下一帧回调，不含截图读回）；`--mode input`（20 步脚本：10 个 `a` 键 + 5 次点击 + 5 次滚轮；记延迟 avg/p50/p95/max 与 48 帧节拍）；`--mode hold --scenario idle|heavy --seconds 8`（idle = 一张卡片静止、不注册刷新循环；heavy = 512 个 Box 叠加并持续每帧重绘 8 秒；外部采样内存）。

**首轮 release 数据（本机，2026-12-26；原始 JSON 含机器/构建/提交信息，见 `perf/baseline.json`）：**

| 场景 | 首轮 release 实测（本机，2026-12-26，合并 main 的 Twemoji Mozilla + Noto Emoji 资产之后） | 说明 |
| --- | --- | --- |
| 启动到首帧（3 次独立进程） | 165.1 / 181.7 / 176.3 ms，avg **174.4 ms**（min 165.1 / max 181.7） | 进程 main 入口（解析参数前）→ 首次 `on_next_frame`；未清系统文件缓存；非严格冷启动 |
| 主题切换 switch_ms | light→dark 3.06 / light-high 5.30 / dark-high 7.04 ms（首 case 9.48 ms 含初始状态同步） | 同一窗口改根视图状态 → 下一帧回调；不含截图读回；含帧调度，多次运行有毫秒级波动（首轮旧资产时曾测到 0.07–0.10 ms，属于同一次事件循环里立即出帧的乐观值） |
| 缩放切换 switch_ms | 100%→125% 7.67 / →150% 6.68 / →200% 8.87 ms | 同上；有效 UiScale 四档 |
| 输入延迟（20 步：10 键 + 5 点击 + 5 滚轮） | avg **8.56 ms**，p50 8.47 / p95 15.51 / max 15.67 ms；20/20 handled | 合成事件派发 → 下一帧回调；含 GPUI 调度与呈现等待 |
| 帧节拍（连续刷新 48 帧） | avg **16.61 ms**，p50 17.15 / p95 18.38 / max 18.98 ms | 真实窗口 D3D11 绘制节拍（约 60 Hz vsync） |
| 空闲内存（idle，8 秒采样） | WorkingSet **120.4 MB**（2/4/6/8 s 恒定），Private **101.6 MB**，CPU 0.20 s/8 s，帧数 0 | 一张卡片静止，不注册刷新循环；PowerShell 外部采样；比旧资产（含 10.7 MB Noto Color Emoji）的首轮 128.9 MB 低约 8.5 MB |
| 重负载内存（heavy，512 个 Box 持续重绘 8 秒） | WorkingSet **129.2 MB**，Private **113.0 MB**，CPU **1.42 s/8 s**，帧数 **481** | 512 个叠加 Box 每帧重绘（≈60 fps）；内存不随持续重绘增长 |

`perf/baseline.json` 的 `commit` 字段是测量时的 HEAD（`0f6ef54`，已合入 main 的字体资产切换、本任务改动尚未提交时的 merge 提交）；基线数字由本次提交的 release 构建产生，机器为 i7-11800H / 16 逻辑核 / Windows 11 10.0.26300 / 125% 显示。与 M3 debug 数字（启动 ~961 ms、内存 ~174 MB）相比，release 启动与内存明显更低——M3 数字只用于能力对照，不进入预算。`switch_ms` 是“改状态到下一帧回调”的调度级读数，样本少、波动大，只作量级参考；预算冻结前由 lead 决定是否改用更严格的帧时间口径。

## 9. 已知限制与遗留

- **字体与 emoji（本任务只动态注册字体、未做排版层）：** 字体资产已由 main 的 task-24 切换为 **Twemoji Mozilla（COLRv0，COLR 可在 GPUI 0.3.0 绘制）作为 `font.emoji` 首族 + Noto Emoji 单色回退**；原 Noto Color Emoji（CBDT/CBLC）因 GPUI 0.3.0 只处理 COLR、光栅为空而移除（历史依据见 `docs/notes/2026-12-26-emoji-asset-switch.md`、`docs/notes/2026-12-26-emoji-colr-probe.md`、`docs/notes/2026-12-26-gpui-arena.md`）。适配层 `fonts.rs` 不写死文件名，资产与主题族名切换自动跟随。仍未做的是排版层：打包字体只能作主字体（DirectWrite 回退只查系统集合）、emoji 呈现序列需显式路由到 `font.emoji`（`❤️` 等无路由会被 Inter 单色吃掉）、emoji run 固定 400 字重、Twemoji 缺键帽 `1️⃣` 等已知缺口与单色回退策略——这些由 `src/typography.rs` 按 typography.md §2.2 与 emoji 切换记录实现。
- **Box 核心已落地，布局原语与交互接线未做：** 测量/排布协议、Hug/Fill/Fixed、min/max、margin、矩形 clip、基线、溢出诊断、`LeafMeasure` 叶测量钩子与 `hit_test` 已实现；`ChildLayout` 钩子与 `allocate_fill` 留给下一任务。未做：HStack/VStack/Grid/Spacer/Adaptive/SplitPane、文本/图片节点接入与绘制、焦点/指针命中调度、焦点环绘制、滚动裁剪容器。`padding` 仍仅四边等宽；`.offset`（相对 content box）与 `.out_of_flow`（相对 padding box）的差异见 §5，两者都按出流处理。既有 16 张截图/几何基线未变。`border.hairline` 的 1 物理像素语义已有 `metrics`/`RenderContext::hairline_px` 实现与单测，但 Box 公开 API 还没有 hairline 入口（由 Box 核心/后续原语按设计文档接入）。
- **裁剪只沿 padding box 矩形：** 圆角不裁剪子内容；填充到圆角外沿的内容需自担内圆角或上层遮罩（设计如此，不是缺陷）；Box 核心的 `hit_rect` 与 `hit_test` 已与绘制共用同一份矩形裁剪（被 clip 裁掉的部分不可命中、未裁剪的溢出子项可命中）；阴影的绘制裁剪已按同一份矩形生效（本盒 clip 不裁自己的阴影，祖先 clip 裁掉越界部分）；焦点环的绘制规则随焦点子系统补，指针事件调度与无障碍语义接线未做。
- **动效运行时：** 平台无关部分已实现（§7）。宿主尚未检测系统“减少动态效果”并注入 `ReducedMotion`，适配层也尚未按 `is_idle` / `next_deadline` 调度动画帧；状态层、浮层、滚动条与进度组件还没有消费运行器；`Interpolate` 只内置 `f32` / `f64`，颜色与点位由对应值类型实现；`ScrollTo` 的距离限时由滚动子系统按角色构造 `TransitionTiming`，`ProgressLoop` 的循环节奏由进度组件驱动；缓动曲线只有主题四个角色，不开放自定义曲线；主题切换是整快照替换，切换后需要新建运行器（不在两套 token 间插值）。
- **抬升与阴影（v0 范围）：** 已支持四级 `elevation.*` 的解析/配对、`Box::elevation(Token<Elevation>)` 入口与 GPUI `BoxShadow` 多层外阴影（偏移、高斯 σ、正负 spread、alpha、圆角、祖先矩形裁剪、100–200% 逻辑单位重算）。未做/限制：只做外阴影，不做内阴影、文字阴影或自定义阴影 API；页面不能传裸阴影/模糊/偏移；配对边框按 Box 盒模型参与内缩与 Hug 尺寸（阴影本身不进入布局/命中）；GPUI `overflow_hidden` 只做矩形裁剪，祖先圆角不裁剪阴影或子内容（设计如此，需要圆角遮罩时由内容/上层处理）；阴影列表顺序即绘制顺序；未实现静态阴影几何缓存，也未接跨显示器 DPI 事件（`WM_DPICHANGED` 随宿主任务补）；跨 GPU/驱动/基线的像素容差矩阵同 §6 尚未建立。
- **宿主 `Host`：** 固定 1280×800 逻辑视口；只运行到窗口关闭；没有运行时切换主题/缩放、窗口大小改变、事件回调与多窗口；系统 DPI 只在开窗时读取。`UiScale::recompute` 提供 DPI 或应用缩放变化后的纯数值重算（保留或替换应用缩放），但 `WM_DPICHANGED`/宿主缩放切换与整窗重建的事件接线尚未接入；Windows-first：真实窗口截图与像素探针依赖可用交互桌面（GPUI 在 Windows 上没有无头渲染器）。
- **测试环境：** `test-support` 通过自引用 dev-dependency 打开（`cargo test` 与示例启用；`cargo build -p gelv-ui` 默认不启用）；一个测试二进制只能 `application().run` 一次（多个窗口测试拆多个测试文件）；截图同机零容差，跨机/跨 GPU 容差矩阵未建立；基线在 125% 显示 runner 上生成，换 runner 需重建并评审。
- **API 守卫是源码扫描 + 导出快照 + trybuild 的组合（不是 rustdoc JSON 解析）：** 宏生成的公开项不扫描（当前没有公开宏）；trait 方法靠通用 `fn` 扫描覆盖；新增公开模块/样式面文件必须登记进 `tests/api_surface.rs` 与 README。`color.rs` 保持 crate 私有，由 `color_value_layer_stays_crate_private` 守卫；`Srgb` 与混合结果不出现在公开 API。`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 在根检查通过。
- **尚未交付的 M4 能力：** component-api §8 五段调用样例与组件精确签名冻结（依赖 M5 组件壳）；排版（字体回退、emoji 呈现路由、塑形、测量、基线、省略）；布局原语；焦点/键盘/指针与命中；文本编辑内核与接线；状态层运行时（将来消费 `color.rs` 的合成/对比度辅助与 `motion` 运行时）；浮层宿主；滚动与虚拟化；语义树与 UIA；性能预算配置冻结与完整场景性能（列表/长中文/浮层/可变高度）；跨显示器 DPI 事件接线与跨机容差矩阵。`color.rs` 的合成/WCAG 辅助目前只有单元测试与像素探针调用，状态层运行时接入后才会在生产路径消费（模块暂时整体放行 `dead_code`）。
- **混合空间的验证范围：** sRGB 编码值 source-over 的结论来自 GPUI 0.3.0 在 Windows 上的 D3D11 渲染路径（`B8G8R8A8_UNORM` + `SRC_ALPHA`/`INV_SRC_ALPHA`）与本机真实窗口像素探针（`tests/color_blending.rs`，四 profile × 九种表面/状态层组合，实测与独立计算的 sRGB 期望最大偏差 1 个 8 位单位）；跨 GPU、跨驱动、跨底座或 GPUI 之后改变混合路径的情况尚未验证，按 color-surfaces §2 需要截图回归后才能修改约定。
- **依赖与共享文件：** 没有新增依赖：`gelv/ui/Cargo.toml` 依赖 `gelv-token`、`gelv-theme`（路径）、`gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`、`serde_json`、`anyhow`、可选 `image`（仅 `test-support`）；dev：`gelv-ui`（自引用，开 `test-support`）、`trybuild`；`Cargo.lock` 未变。根 `Cargo.toml`、`gelv/token`、`gelv/theme`、`themes/`、`assets/`、`docs/design`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md` 都不在本 crate 的改动范围内。字体不列文件名，运行时扫描 `assets/fonts/`（当前 7 族 13 个 TTF），资产切换自动跟随。根 workspace 的 `gelv/*` glob 自动包含 `gelv/ui`；把版本锁进 workspace 依赖需要改根 `Cargo.toml`。

## 10. 公开 API 清单（与导出快照一致）

- **根重导出：** `Box`、`SizeRule`、`UiError`、`Host`、`UiScale`、`Theme`、`Clock`、`ManualClock`、`SystemClock`、`TransitionRuntime`、`TransitionTokens`、`TransitionTiming`、`TransitionStatus`、`TransitionView`、`CompletedTransition`、`EasingCurve`、`DurationRole`、`EasingRole`、`ReducedMotion`、`StandardTransition`、`Track`、`Interpolate`。
- **`pub mod tokens`：** 106 个类型化 token 句柄——颜色 42、space 11、size 7、radius 7、border 3、opacity 7、duration 5、easing 4、layer 4、breakpoint 2、font 3、type 7、elevation 4。命名沿用 M3 擂台：`BG_CANVAS`、`BG_SURFACE`、`TEXT_PRIMARY`、`BORDER_DEFAULT`、`BORDER_SUBTLE`、`ACCENT_DEFAULT`、`DANGER_DEFAULT`、`INFO_DEFAULT`、`SPACE_3`、`SPACE_10`、`CONTROL_LG`、`RADIUS_5`、`RADIUS_FULL`、`BORDER_1`、`OPACITY_3`、`DURATION_FAST`、`EASING_STANDARD`、`LAYER_TOAST`、`BREAKPOINT_COMPACT`、`FONT_UI`、`TYPE_BODY`、`ELEVATION_RAISED` 等；`Token::key()` 给出角色 key。
- **`pub mod theme`：** `Theme::from_prepared(PreparedTheme)`、`Theme::prepare(&ThemeBundle, ThemeProfile) -> Result<Theme, ThemeError>`、`profile()`、`snapshot()`（返回 `&ThemeSnapshot`，可用句柄取值）。
- **`pub mod metrics`：** `UiScale::{ONE, new(effective), from_app_scale(system_dpi, app_scale), recompute(previous_system_dpi, new_system_dpi, app_scale_override: Option<f32>), effective(), app_scale(system_dpi)}`、`Default`。取整、物理像素吸附、`border_px`、`hairline_px`、`radius_px` 与物理↔逻辑换算是 crate 私有实现，由 `contract::RenderContext` 委托调用。
- **`pub mod geometry`：** `Point { x, y }`、`Size { width, height }`、`Rect { origin, size }`（dp/f64；`new`、`right`、`bottom`、`inset`、`intersect`、`contains`）。
- **`pub mod time`：** `Clock` trait、`SystemClock`、`ManualClock`。
- **`pub mod motion`：** `TransitionRuntime`（`new`、`tokens`、`track`、`retarget`、`cancel`、`remove`、`clear`、`tick`、`poll_completed`、`status`、`value`、`transition`、`active_count`、`track_count`、`pending_completion_count`、`is_idle`、`next_deadline`、`set_reduced_motion`、`reduced_motion`）、`TransitionTokens`（`from_theme`、`duration`、`easing`、`sample`）、`EasingCurve`（`sample`、`control_points`）、`DurationRole`（`ALL`、`name`、`token`）、`EasingRole`（`ALL`、`name`、`token`）、`TransitionTiming`（`new`、`duration`、`easing`）、`ReducedMotion`（`from_flag`、`is_reduced`、`name`）、`StandardTransition`（`ALL`、`name`、`timing`、`spatial`、`loops`）、`Track`（`new`、`name`）、`TransitionStatus`（`name`、`is_running`、`is_finished`）、`CompletedTransition { track, value }`、`TransitionView { from, to, value, start, duration, progress, eased, timing, status }`、`Interpolate`。
- **`pub mod box_model`：** `Box`（`new`、`width`、`height`、`min_width`、`max_width`、`min_height`、`max_height`、`margin`、`padding`、`background`、`border`、`radius`、`clip`、`offset`、`out_of_flow`、`elevation`、`content`、`child`、`children`、`measure`、`layout`）、`SizeRule::{fixed, hug, fill, Fixed(Token<Length>), Hug, Fill(FillWeight)}`、`FillWeight::{ONE, TWO, THREE, new, value}`、`Margin::{all, xy, new}`、`Constraints`、`MeasureResult`、`IntrinsicSize`、`Overflow`、`LeafMeasure`、`BoxGeometry`、`LaidOutBox`（`geometry`、`children`、`hit_test`）。- **`pub mod testing`（仅 `#[cfg(feature = "test-support")]`）：** `repository_theme`、`repository_themes_dir`、`RenderCase`、`render_cases`、`RenderSession`、`RenderedCase`、`CapturedImage`、`GeometryReport`、`NodeGeometry`、`PhysicalGeometry`、`PixelRect`、`ImageDiff`、`diff_images`、`load_png`、`save_png`、`InputScript`、`InputStep`、`StepOutcome`、`InputReport`、`run_input_script`、`HoldReport`、`run_hold`。
- **`Host`：** `Host::new(theme, scene)`、`with_app_scale(app_scale)`、`run() -> Result<(), UiError>`。
- **`UiError`：** `message()`、`Display`、`Error`（适配层失败的可读描述；结构性主题错误用 `gelv_theme::ThemeError`，token 错误用 `gelv_token::TokenError`）。
- **私有：** `adapter::*`（app / fonts / paint / test_support）、`color`（`Srgb`、`resolve`、source-over/多层合成、WCAG 相对亮度/对比度、8 位量化；仅 crate 内使用，不导出）、`elevation`（`ResolvedElevation`、`ShadowLayerSpec`、`resolve`、`shadow_logical_px`；把 `elevation.*` 解析成绘制值，仅 crate 内使用，不开放裸阴影/模糊/偏移）、`contract::*`（RenderContext / LayoutContext / Node / Response）、`error`（UiError 定义）、`host`（Host 定义）。

## 11. 命令速查（worktree 根目录）

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check

# 单跑 gelv-ui
cargo test -p gelv-ui --lib                          # 含颜色/度量/缓动求值/目录/零时长等单元测试
cargo test -p gelv-ui --test screenshots            # 16 个基线用例 + 主题 prepare
GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test screenshots   # 更新基线（需评审）
cargo test -p gelv-ui --test box_core             # Box 核心纯几何（10 个用例）
cargo test -p gelv-ui --test elevation            # 抬升 16 个截图基线用例 + 纯几何用例
GELV_UPDATE_ELEVATION_BASELINES=1 cargo test -p gelv-ui --test elevation   # 更新抬升基线（需逐张审阅）
cargo test -p gelv-ui --test input_script           # 输入脚本探针
cargo test -p gelv-ui --test api_surface            # 导出/签名守卫（含 color 私有守卫）
cargo test -p gelv-ui --test compile_fail           # trybuild compile-fail + pass 样例
cargo test -p gelv-ui --test public_api             # 公开值类型与时钟
cargo test -p gelv-ui --test color_blending         # 半透明状态层 sRGB source-over 像素探针（真实窗口）
cargo test -p gelv-ui --test metrics_scale          # 公开 UiScale 合成与 DPI/缩放重算 helper
cargo test -p gelv-ui --test motion                 # 动效运行时集成测试

# release 性能基线（会短暂弹窗）
pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1
```

PowerShell 里 `GELV_UPDATE_BASELINES` 用 `$env:GELV_UPDATE_BASELINES = 1` 设置。
