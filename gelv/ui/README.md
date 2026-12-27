# 格律 UI 基座（gelv-ui）—— M4 原语地基（Box 核心 + 颜色/度量 + 动效运行时 + 抬升阴影）

本 crate 是 M4 所有原语的共同地基：私有 GPUI 0.3.0 适配层 + 平台无关的公开原语层 + 确定性测试环境。它当前交付的是适配层边界/API 封口/截图与几何基线/输入脚本与可控时钟、Box 核心（测量/排布协议、Hug/Fill/Fixed、min/max、margin、裁剪与命中、基线、出流、叶测量扩展点）、sRGB 颜色值与 source-over 合成、交互状态层（状态模型、状态层着色与过渡权重）、度量取整/hairline/圆角与缩放重算 helper、动效运行时 `motion`（`TransitionRuntime` 与 15 项标准过渡目录）、四级抬升与阴影（`Box::elevation` 统一应用配对表面/边界与多层外阴影，GPUI `BoxShadow` 绘制与 16 张抬升截图基线）、文本适配层（显式 run 塑形/测量/绘制与 `Node::Text`，§6）、文本输入编辑内核（`TextInputModel`，纯逻辑，接线未做）、图像资源核心 `image`（不透明 `ImageSource` 句柄、后台光栅解码、请求合并与取消、每窗口内存缓存、失败记录与 `fit_image` 拟合几何，§14）以及 release 性能测量入口，不是完整的 M4；布局原语、排版与文本/图片绘制（含 Image 组件与适配层纹理绘制）、焦点/滚动/浮层/语义等由后续任务补。设计依据：[ui-foundation.md](../../docs/design/liyunian-gelv/ui-foundation.md)、[engineering-foundation.md](../../docs/design/liyunian-gelv/engineering-foundation.md)、[box-model.md](../../docs/design/liyunian-gelv/box-model.md)、[theme-metrics.md](../../docs/design/liyunian-gelv/theme-metrics.md)；M3 选型与交接事实见 [2026-12-26-base-selection.md](../../docs/notes/2026-12-26-base-selection.md)。

## 1. 这一版交付了什么、还没做什么

**已交付：**

- 私有 GPUI 0.3.0 适配层：`gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`（Windows 上由 gpui_platform 选择 `gpui_platform_windows` + `gpui_renderer_d3d11`）；`test-support` 只通过本 crate 的 `test-support` 特性进入测试/示例构建（自引用 dev-dependency），默认依赖不启用测试特性。
- 宿主入口 `Host`：显式 `Theme` + Box 场景 + 应用缩放（`with_app_scale`），`run()` 打开真实窗口直到关闭；开窗前**动态递归扫描** `assets/fonts/` 并注册全部 `.ttf`（当前 7 族 13 个：Inter / JetBrains Mono / Noto Sans SC 各 3 档字重，Noto Emoji、Noto Sans Math、Noto Sans Symbols 2、Twemoji Mozilla 各 1 个；不维护硬编码文件名清单，字体资产切换自动跟随，见 [emoji 资产切换记录](../../docs/notes/2026-12-26-emoji-asset-switch.md)；扫不到字体或读取失败即报错，不落系统字体）；当前固定 1280×800 逻辑视口。
- 主题输入：`Theme` 包装真实 `PreparedTheme`/`ThemeSnapshot`（`Theme::prepare(&ThemeBundle, profile)` / `Theme::from_prepared`）；没有全局主题、没有静态“当前主题”。
- `UiScale`：单一有效缩放 = 系统 DPI × 应用缩放；换算公式与取整/hairline/圆角夹取/物理像素吸附的唯一实现集中在 `metrics.rs`，DPI 或应用缩放变化后用 `UiScale::recompute` 做纯数值重算（§2）。
- 颜色值层（`src/color.rs`，crate 私有）：sRGB 带 alpha 颜色值（分量校验到 `0..=1`，越界报错）、sRGB 编码值上的 source-over 与多层合成、经 `ThemeSnapshot` 的语义角色解析、WCAG 相对亮度/对比度辅助。`RenderContext::color` 返回 `Srgb`，`paint.rs` 把盒子的背景与边框颜色接到 GPUI；页面与公共样式面仍只接收 `Token<Color>`，不导出裸颜色或混合结果。
- 公开绘制原语 `Box` 与 Box 核心协议：背景/边框/圆角/内边距 token、Hug/Fill/Fixed 尺寸规则、min/max 约束、四边 margin、矩形 clip、出流定位（`offset` 兼容 + `out_of_flow`）、`LeafMeasure` 叶测量扩展点、测量/排布值对象（`Constraints`/`MeasureResult`/`IntrinsicSize`/`Overflow`/`BoxGeometry`/`LaidOutBox`）与 `hit_test`（语义见 §5）。
- 页面元素树 `Element<M>` 基础（`element` 模块 + 根重导出）：不透明、拥有型、无生命周期参数、不要求 `Clone`；`Element::diagnostic`/`validate` 静态诊断（前序深度优先返回第一条可读 `UiError`）、`From<Box>`（无消息子树）与 `From<Text>`（原样保留 `Text` 的语义角色/tone/对齐/换行/行数/溢出信息，供排版/运行时消费）；crate 内私有可扩展节点协议 `ElementNode`（`BoxNode`/`TextNode`/`DiagnosticNode`，后续布局/交互/文本输入/滚动/浮层/运行时在同协议上追加节点，不改 `Element` 公开形状）；`UiError::new` 公开构造（§3、§10、§11）。
- 语义抬升与阴影（`src/elevation.rs` crate 私有）：从已预热主题快照解析 `elevation.flat/raised/overlay/modal` 的阴影层、配对 surface 与可选 border（经 `color::Srgb`，保留 alpha）；`Box::elevation(Token<Elevation>)` 统一应用配对表面/边界与外阴影，`adapter/paint.rs` 用 GPUI 0.3.0 的 `BoxShadow` 画多层外阴影（`blur_radius` 即高斯 σ，正负 spread、圆角、alpha 与祖先矩形裁剪），不进入布局/命中；新增 16 张抬升截图基线（§5、§7）。
- 文本输入编辑内核（`text_input`，纯逻辑、不依赖 GPUI）：UTF-8 文本缓冲与 grapheme 边界、选区与移动、编辑命令与纯数据剪贴板、撤销/重做与显式事务、输入法组字会话、修改结果与版本号（见 §3、§10、§11）。OS 剪贴板、GPUI 键盘/指针/IME 事件、排版层行盒、候选框定位、绘制与无障碍语义等接线尚未实现。
- 私有文本适配层（`src/adapter/text.rs`）：按显式 font family / weight / 字号对 run 塑形、测量（宽/高/首行基线）并生成可绘制字形运行；`contract::Node::Text` + `adapter/paint.rs::paint_text` 绘制分支（按 run 语义色、物理像素吸附、矩形裁剪）；emoji run 固定 400 字重；打包字体作为主字体、`TextShaper` 提供字体族/覆盖查询；测试入口 `testing::render_text_cases`；文本截图基线 `tests/baselines/text/`（§6）。
- 平台无关的排版核心（`typography`，§13）：字体目录/覆盖（直接解析 assets/fonts 的 13 个 TTF）、字体选择与 emoji 呈现整簇路由（Twemoji Mozilla 彩色 + Noto Emoji 单色回退、固定 400 字重）、断行/测量/省略算法（UAX #14、CJK 禁则、mock shaper 测试）与 `Text` 语义构建器；与适配层的集成（`Shaper` 实现、`Text`→`Node::Text`/Box 叶测量）为后续任务。
- 四 profile × 四有效 UiScale 的截图 + 几何基线：16 张 Box PNG、16 份几何 JSON、1 份 manifest；每个用例同时断言几何不变量与像素探针（§7）。
- 可控时钟 `Clock` / `SystemClock` / `ManualClock`（§8）。
- 动效运行时 `motion`：`TransitionRuntime`（时间只来自注入的 `Clock`，时长/缓动只来自主题 token；每个 track 同时只有一段过渡；完成事件轮询；`retarget` 从当前值平滑续接；`cancel`/`remove` 清理语义；`ReducedMotion` 注入后立即切换）与 15 项标准过渡目录 `StandardTransition`（§8、§11）。
- 交互状态层（`src/state.rs`，crate 私有）：`InteractionState`（hover / pressed / selected / focus-visible / disabled / loading / invalid 的事件 → 状态转移；pressed 不等于 hover，disabled 清短暂状态并拒绝交互，loading 阻止按下/激活但保留焦点，focus-visible 区分指针/键盘来源，selected/invalid 是父层属性，窗口失焦与卸载有明确规则）；`StateLayer` 用 `motion` 的 `StandardTransition`（Hover / Pressed / Selected / Disabled 为 fast+standard，FocusRing 立即）把五个权重过渡到绘制值，减少动态效果立即切换；`paint_state` 用 `color::Srgb` 把权重合成为背景、前景与焦点环颜色（§8）。
- 平台无关的无障碍语义树模型 `semantics`：稳定节点 ID、28 个闭集角色、状态/动作、label/description/error/controls 关系、模态与显式 inert 的可访问范围、唯一焦点、语义动作分发（`ActionRequest`/`ActionHandler`）与确定性快照（结构体、JSON 值、固定字段顺序 JSON 文本），覆盖虚拟列表完整计数与 0 起索引；平台桥（GPUI AccessKit/UIA）由后续任务接入（§10）。
- 图像资源核心 `image`（平台无关，公开 `pub mod image`，§14）：不透明 `ImageSource` 句柄（稳定 id+version、单/多密度变体、可选声明逻辑尺寸、可选预解码位图、FNV-1a 内容哈希）；按内容识别 PNG/JPEG/WebP/GIF（GIF、APNG 与动画 WebP 只取首帧）；每窗口 `ImageRuntime` 的有界后台解码工作池、请求键（来源 id/version + 变体内容哈希 + 密度 + 最大目标像素）、同键合并共享与引用计数、取消与陈旧结果丢弃、每请求至多一次 `ImageEvent::{Load, Error}`；按已解码字节预算的 LRU 内存缓存（显示中的条目固定、命中直接 loaded、不写磁盘、不跨窗口）、按来源 id/version 的失败记录与清空接口；`ImageState` 四态、`ImageMetadata`/`ImageBitmap`、按内容解码的尺寸/像素/字节限制与拒绝，以及 Cover/Contain/Original 的 `fit_image` 等比拟合几何。受限 SVG 子集、`Image` 组件与适配层纹理绘制留给后续任务。
- 确定性测试环境（`testing`，`test-support` 特性）：`render_cases`（真实窗口 + `render_to_image`）、`run_input_script`（统一输入脚本：键盘/指针/滚轮 + 探针事件日志 + 延迟 + 帧节拍）、`run_hold`（性能驻留）、`render_text_cases`（文本渲染 + 塑形测量报告）、`load_png`/`save_png`/`diff_images`、`repository_theme`（§7–§9）。
- API 封口守卫：导出清单快照、公共代码底座标识符扫描、公共签名裸值类型扫描、样式面签名白名单、trybuild compile-fail（GPUI 类型 / 私有模块 / 裸颜色 / 裸 padding / 裸圆角 / 裸尺寸 / 裸边框 / 裸抬升等级 / 私有 elevation 模块 / 文本裸样式）与 pass 调用形状样例（§4）。
- 模块地图与后续 subsystem 写作用域（§3）、如何新增原语/测试/基线（§4）、首轮 release 性能测量入口与数据（§9）。

**还没做（由后续 subsystem owner 按 §3 的写作用域补）：** 元素树的布局/交互/文本输入/滚动/浮层节点、语义附着与 `ViewHost` 运行时（`Element<M>` 基础与 `Box`/`Text`/诊断节点已交付）；布局原语 HStack/VStack/Grid/Spacer/Adaptive/SplitPane（下一任务，走 §5 的 `ChildLayout` 钩子与 `allocate_fill`）；排版核心与适配层的集成（`typography::Shaper` 实现、`Text`→`Node::Text`/Box 叶测量；平台无关核心见 §13，适配层的 GPUI 塑形/测量/绘制与 `Node::Text` 见 §6）；受限 SVG 子集栅格化与 `Image` 组件/适配层纹理绘制（图像资源核心本身已由 §14 交付）；焦点/键盘/指针接线与命中调度；文本编辑内核的接线（内核本身已由 `src/text_input.rs` 实现）；状态层与焦点/指针/Box 的接线（`src/state.rs` 已实现状态模型、着色与过渡权重）；浮层宿主；滚动与虚拟化；语义树的平台桥（GPUI AccessKit/UIA 映射与真实窗口冒烟；语义模型本身已交付）；M5 的组件/陈列室；`component-api.md` §8 五段调用样例与组件精确签名冻结（依赖组件壳，属于后续任务；本任务只冻结了原语/宿主/工具层 API 与其调用形状）；性能预算冻结（首轮 release 基线已落盘，`budget.status = pending`，M5 前由 lead 按实测冻结）。
## 2. 度量、缩放与换算（实现里唯一的一套公式）

- `UiScale` 是**有效缩放**：`有效 UiScale = 系统 DPI × 应用缩放`；`物理像素 = token dp × UiScale.effective`。
- GPUI 的逻辑坐标系已经扣除了系统 DPI：`窗口逻辑像素 = dp × 应用缩放 = dp × (UiScale / 系统 DPI)`；`物理像素 = 窗口逻辑像素 × 系统 DPI`。
- 测试与基线固定**有效** UiScale ∈ {1.0, 1.25, 1.5, 2.0}；在 125% 显示的 runner 上（`system_scale = 1.25`）应用缩放分别是 {0.8, 1.0, 1.2, 1.6}（例如 `UiScale::from_app_scale(1.25, 0.8) = 1.0`），所以四档 UiScale 的基线不依赖 runner 的显示缩放（窗口逻辑视口固定 1280×800，读回图像 1600×1000）。
- 布局的有效 dp 视口 = `窗口逻辑宽度 / 应用缩放`；根 Box 未指定尺寸时铺满它。§7 场景里的盒子位于固定 dp 坐标，因此物理尺寸随 UiScale 线性放大（例如 96dp 的盒子在 UiScale 2.0 下是 192 物理像素）。
- 取整只发生在绘制边界，唯一实现集中在 `metrics::UiScale`，`contract::RenderContext` 全部委托给它：`snap_len` 把长度 `round(dp × effective)` 到物理像素；`snap_rect` 把 x、y、右、下边分别取整后求宽高（避免逐边累加误差）；`border_px` 给出配置边框时的线宽，取整后至少 1 物理像素；`hairline_px` 恒为 1 物理像素（`border.hairline` 的保留语义，不是固定 dp）；`radius_px` 先取整再夹到 `min(宽, 高) / 2`（物理像素，完全圆不溢出盒尺寸）；`to_logical` 把物理像素除以 `system_scale` 换回 GPUI 窗口逻辑像素。布局几何全程 f64 dp，不逐步取整（theme-metrics §4.1）。
- DPI 或应用缩放变化后，宿主用 `UiScale::recompute(previous_system_dpi, new_system_dpi, app_scale_override)` 重算有效缩放：`app_scale_override = None` 保留原应用缩放（由 `effective / previous_system_dpi` 反推），`Some(scale)` 改用新的应用缩放；它只做数值，不监听窗口事件，宿主拿到新值后整窗重建布局约束。
- 颜色值是带 alpha 的 sRGB，分量归一化到 `0..=1`；合成在 **sRGB 编码值** 上做 source-over：不透明底色是 `out = src * a + dst * (1 - a)`，带 alpha 的底色按一般 Porter–Duff source-over 求未预乘结果；多层合成按从下到上依次叠加。`RenderContext::color` 经 `ThemeSnapshot` 取出 `Srgb`，`paint.rs` 只做 `Srgb → GPUI Hsla` 的类型转换，不在 CPU 做混合或线性化。GPUI 0.3.0 的 D3D11 渲染目标为 `B8G8R8A8_UNORM`、混合状态 `SRC_ALPHA` / `INV_SRC_ALPHA` / `ADD`，着色器输出 sRGB 编码值，因而屏幕上就是 sRGB 编码值上的 source-over；真实窗口像素探针（§4）证实这一点，路径出处见 [2026-12-26-metrics-color.md](../../docs/notes/2026-12-26-metrics-color.md)。
- 主题取值全部经 `RenderContext` / `LayoutContext` 读已预热快照；渲染期间不读文件、不做字符串查找。

## 3. 模块地图、所有权边界与后续 subsystem 写作用域

| 模块 / 文件 | 可见性 | 现状 | 职责与后续 owner |
| --- | --- | --- | --- |
| `src/adapter/`（`mod.rs`、`app.rs`、`fonts.rs`、`paint.rs`、`text.rs`、`test_support.rs`） | 私有 | 已实现 | 整个 crate 唯一允许出现 `gpui` / `gpui_platform` 的地方：宿主窗口入口与 `UiRoot`、字体注册（`fonts.rs` 动态扫描 `assets/fonts/` 下全部 `.ttf`，无硬编码文件名）、Box 绘制（背景/边框/圆角/阴影）、文本塑形/测量/字体查询（`text.rs`，§6）与文本绘制分支、测试会话驱动与帧等待。后续节点绘制由 `adapter/paint.rs` 增加分支（与 `contract` 同步改）；其他 subsystem 不要把 GPUI 类型带进来，绘制/平台能力找适配层 owner 协调 |
| `src/contract/mod.rs` | 私有 | 最小契约已实现 | `RenderContext`（主题、有效 UiScale、系统 DPI、视口、物理取整/边框线宽/圆角/物理↔逻辑换算、`color` 经 `color::resolve` 返回 `Srgb`）、`LayoutContext`（主题 + 有效 dp 视口）、`Node`（元素树：`Box`、`Text(TextNode)`）、文本契约（`ShapeRequest` / `TextLineSpec` / `TextRunSpec` / `TextNode`：显式 run 计划 + 位置 + 可选裁剪，§6）、`Response`（交互响应占位）。度量换算只委托 `metrics.rs` 的单一实现。后续子系统在这里加节点变体与上下文方法（共享编辑点） |
| `src/color.rs` | 私有 | 已实现 | sRGB 颜色值 `Srgb`（带 alpha，分量校验不夹取）、sRGB 编码值 source-over 与多层合成、经 `ThemeSnapshot` 的语义角色解析、WCAG 相对亮度/对比度辅助。只服务 crate 内绘制、状态层与测试；不导出裸颜色/混合结果，页面只传 `Token<Color>` |
| `src/elevation.rs` | 私有 | 已实现 | 把快照里的 `elevation.*` 复合 token 解析成 `ResolvedElevation`（阴影层偏移/σ/spread 的 dp 值、`Srgb` 颜色、配对 surface 与可选 border）；防御性清洗（非有限归 0、σ 夹到 >= 0）；`shadow_logical_px` 统一 dp→GPUI 逻辑像素换算。不导出裸阴影/模糊/偏移，页面只能经 `Box::elevation(Token<Elevation>)` 选等级；由 `api_surface` 的 `elevation_layer_stays_crate_private` 守卫 |
| `src/image.rs` | 公开 | 资源核心已实现（Image 组件与适配绘制未接） | 不透明 `ImageSource`（id/version、密度变体、可选声明逻辑尺寸、预解码位图、内容哈希）、按内容识别的 PNG/JPEG/WebP/GIF 首帧解码与尺寸/像素/字节限制、每窗口 `ImageRuntime`（有界解码工作池、请求键合并/引用计数/取消、LRU 内存缓存与显示固定、失败记录、事件至多一次、`poll`/`poll_wait`）、`ImageState`/`ImageEvent`/`ImageMetadata`/`ImageBitmap`/`ImageRequestOptions` 与 `fit_image`。不接 GPUI、不做网络/文件 IO/磁盘缓存；受限 SVG 子集与组件/绘制接线属后续任务 |
| `src/theme.rs` | 公开 | 已实现 | `Theme` 包装 `PreparedTheme`/`ThemeSnapshot`；`Theme::prepare` / `from_prepared`；无全局主题 |
| `src/metrics.rs` | 公开 | 已实现 | `UiScale` 公开 API（`new`、`from_app_scale`、`recompute`、`effective`、`app_scale`、`Default`）与 crate 内唯一的度量换算实现：取整、物理像素网格吸附、边框线宽至少 1px、hairline=1px、圆角夹取、物理/逻辑换算、有效 dp 视口 |
| `src/geometry.rs` | 公开 | 已实现 | 平台无关 dp 几何值 `Point` / `Size` / `Rect`（`right`、`bottom`、`inset`、`intersect`、`contains`） |
| `src/time.rs` | 公开 | 已实现 | `Clock` trait、`SystemClock`（生产）、`ManualClock`（可控测试时钟）；动效运行时（`src/motion.rs`）消费 |
| `src/motion.rs` | 公开 | 已实现 | 平台无关动效运行时：`TransitionRuntime`、`TransitionTokens`、`EasingCurve`、`DurationRole`/`EasingRole`、`TransitionTiming`、`TransitionStatus`、`TransitionView`、`CompletedTransition`、`Track`、`Interpolate`、`ReducedMotion`、`StandardTransition`；只描述时间、曲线与动效性质，不消费颜色/状态（状态层已消费，浮层、滚动、进度组件待接入） |
| `src/state.rs` | 私有 | 已实现 | 交互状态机 `InteractionState`（事件 → 状态与 `EventOutcome`）、`StateLayer`（`TransitionRuntime<f64>` 的五个权重 track，用 `StandardTransition::{Hover, Pressed, Selected, Disabled, FocusRing}`）、`paint_state`（`color::Srgb` source-over 合成 `StatePaint`：背景 / 前景 / 焦点环）；不做命中测试、焦点遍历或 GPUI 绘制（焦点/指针事件来源与 Box/组件消费待接线） |
| `src/tokens.rs` | 公开 | 已实现 106 个句柄 | 与 `gelv-theme` 的 `RoleInventory::standard()` 一一对应（单元测试核对数量/key）；新增角色顺序：设计文档 → `gelv/theme` 清单 → 此文件 |
| `src/box_model.rs` | 公开 | Box 核心已实现 | 公开 `Box` / `SizeRule` / `FillWeight` / `Margin` / `LeafMeasure` 与协议值对象（`Constraints`、`MeasureResult`、`IntrinsicSize`、`Overflow`、`BoxGeometry`、`LaidOutBox`）；内部测量/排布（`measure_box`、`arrange_box`、`layout`）、`ChildLayout` 排列钩子与 `allocate_fill`（下一任务布局原语复用）、`.elevation(Token<Elevation>)` 的配对绘制数据（`BoxPaint.elevation`）。后续只增方法与枚举变体，不改既有几何语义 |
| `src/element.rs` | 公开（`Element` 根重导出） | 元素树基础已实现（Box/Text/诊断节点） | 不透明、拥有型、无生命周期参数的 `Element<M: Clone + 'static>`（`validate`/`diagnostic`；不实现 `Clone`、页面不能 `match`/构造）；`From<Box>` 无消息子树、`From<Text>` 保留 `Text` 原语全部语义信息（不在此塑形/绘制）；crate 内私有节点协议 `ElementNode<M>`（`diagnostic`/`children`/`as_any`/`kind`）与 `BoxNode`/`TextNode`/`DiagnosticNode`、`from_node`/`as_box`/`as_text`/`node`；后续布局/交互/文本输入/滚动/浮层/语义节点在自己的文件实现协议追加（不改公开 API）；`api_surface` 按 lead 裁定豁免裸 `Element` 但保留 `ElementId`/`IntoElement`/`AnyElement`/`Styled`/`Stateful` 禁令 |
| `src/typography.rs` | 公开 | 平台无关核心已实现（§13） | 字体目录与覆盖、字体选择与 emoji 呈现路由、断行/测量/省略算法、`Text` 语义构建器与 `Shaper` trait；GPUI 塑形/绘制/`Node::Text` 由适配层文本切片任务接入 |
| `src/semantics.rs` | 公开 | 已实现（模型层；平台桥未接） | 平台无关语义树：`NodeId` 稳定 ID、`Role` 28 个闭集角色、`States`/`Action`、`Relation` 关联、`PixelBounds`（物理像素）、`Collection`、`RangeValue`、`TreeBuilder`→`SemanticTree`、`ActionHandler` 分发、`Snapshot`（结构体 / JSON 值 / 固定字段 JSON 文本）。UIA/AccessKit 平台桥由适配层后续接入 |
| `src/text_input.rs` | 公开 | 编辑内核已实现（纯逻辑，接线未做） | `TextInputModel`（文本缓冲、grapheme 边界、选区、移动、编辑命令、纯数据剪贴板、撤销/重做、显式事务、IME 组字会话、版本号与结果标志）、`Selection`、`Composition`、`Motion`、`EditCommand`、`EditOutcome`。不依赖 GPUI、不调用 OS 剪贴板；键盘/指针/IME 事件到命令的映射、视觉行上下移动、指针坐标映射、候选框与自动滚动由后续接线/排版任务完成 |
| `src/host.rs` | 公开（`Host` 根重导出） | 已实现 | 宿主入口；窗口大小、运行时切换、事件回调由后续任务追加 |
| `src/testing.rs` | 公开（仅 `test-support`） | 已实现 | 测试环境公开 API：`render_cases`、`render_text_cases`（文本渲染 + 文本测量报告）、`run_input_script`、`run_hold`、PNG/差分、几何报告、输入脚本类型、`repository_theme` |
| `src/lib.rs`、`src/error.rs` | 公开/私有 | 已实现 | 公开模块与重导出清单（守卫快照对象）、`UiError` |

**计划中、尚未创建的模块文件（后续 owner 各自独占新文件，互不冲突）：** `src/layout.rs`（HStack / VStack / Grid / Spacer / Adaptive / SplitPane）、`src/focus.rs`（焦点模型、键盘分发、指针捕获与命中测试）、`src/overlays.rs`（浮层宿主、锚定/避让、模态、焦点陷阱与归还）、`src/scroll.rs`（滚动状态、滚动条、虚拟化契约）。`src/color.rs`（颜色值层）、`src/state.rs`（交互状态层）、`src/elevation.rs`（四级抬升与阴影）、`src/motion.rs`（动效运行时）、`src/typography.rs`（平台无关排版核心 + 适配层文本切片）、`src/semantics.rs`（语义模型）、`src/element.rs`（`Element<M>` 元素树基础；布局/交互/运行时节点待后续）、`src/image.rs`（图像资源核心；受限 SVG 与 Image 组件/适配绘制待后续）与 `src/text_input.rs`（编辑内核 `TextInputModel`，接线未做）已交付；语义树 AccessKit/UIA 平台映射仍待接入 adapter（不新建公开模块）；元素树的布局/交互/文本输入/滚动/浮层节点、语义附着与 `ViewHost` 运行时由后续任务在 `element::ElementNode` 协议上追加。对应测试放 `tests/<subsystem>*.rs`，基线放 `tests/baselines/<subsystem>/`，性能场景在 `examples/perf_baseline.rs` 里加 mode。

**共享编辑点（会被多个 subsystem 改动；动它们需要在任务里声明）：**

- `src/lib.rs` + `tests/api_surface.rs` 的导出快照 + 本 README 的公开 API 清单：新增公开模块/名字三处同步并评审；
- `tests/api_surface.rs` 的 `PUBLIC_FILES` 与 `STYLE_SURFACE_FILES`：新增公开源文件、原语/组件构造器文件必须登记，否则守卫漏检；
- `src/contract/mod.rs` + `src/adapter/paint.rs` + `src/adapter/text.rs`：新增节点类型及绘制分支（文本路径见 §6）；
- `src/box_model.rs`：Box 公开方法与几何语义的扩展（只增方法/枚举变体，不改既有语义）；
- `src/tokens.rs`：只有新增语义角色才改；
- `gelv/ui/Cargo.toml` 与 `Cargo.lock`：依赖变更；GPUI 版本保持精确 pin；
- `tests/baselines/**`：基准更新需评审（§7）。

其余文件按子系统独占：不跨文件挪动别人的模块，不把底座类型带出 `adapter`，不绕过公开 API 给测试开暗门。

## 4. 如何新增原语、测试与基线

**新增原语：** (1) 先在设计文档对应条款落定；(2) 在 `src/contract/mod.rs` 给 `Node` 加节点变体（例如 `Text(..)`），并在 `src/adapter/paint.rs` 加绘制分支（GPUI 类型只留在 adapter）；(3) 公开构造器放独立子系统文件（如 `src/typography.rs`），参数只用 `Token<...>`、闭集枚举、结构布尔、子节点与纯文本内容；需要新文件就加进 `PUBLIC_FILES` 与 `STYLE_SURFACE_FILES`，同步 `src/lib.rs` 导出与本 README；(4) 加纯值/几何/截图测试；(5) 给 compile-fail 守卫加对应“裸样式必须不能编译”的样例；(6) 需要时在 `examples/perf_baseline.rs` 加性能场景。

**新增元素节点：** 元素树原语（布局/交互/文本输入/滚动/浮层等）在自己的子系统文件里定义节点类型并实现 crate 内 `element::ElementNode<M>`（`diagnostic`/`children`/`as_any`/`kind`），用 `Element::from_node` 构造并在 `children` 中返回逻辑子元素；`Element<M>` 的公开面（`validate`/`diagnostic`/`From`）保持不变。节点协议与具体节点类型保持 `pub(crate)`（`api_surface` 的 `element_module_exports_only_element_and_keeps_node_protocol_crate_private` 守卫）；对应测试放 `tests/element*.rs` 或节点所在模块的单元测试，纯 CPU。

**新增测试：** 不弹窗的纯值与几何测试放 `tests/<name>.rs` 或单元测试；真实窗口测试用 `testing::render_cases` / `render_text_cases` / `run_input_script` / `run_hold`；每个截图用例是一个 `RenderCase { name, theme, ui_scale, scene }`，建议沿用 `tests/screenshots.rs` 的流程：先收集所有失败 → 写诊断产物 → 测试最后一次性断言汇总。一个测试二进制只能启动一次 GPUI 应用（`application().run` 不重入），需要多个独立会话就拆成多个测试文件。

**颜色与度量验证：** `src/color.rs` 的单元测试覆盖 token 分量转换与非法值拒绝、不透明/半透明底色的 source-over、多层叠加顺序、WCAG 参考亮度/对比度与真实主题角色解析；`src/metrics.rs` 的单元测试覆盖 100/125/150/200% 取整、边界分别取整、边框至少 1 物理像素、hairline 恒 1 物理像素、圆角夹取与 `UiScale::recompute`。`tests/color_blending.rs` 用真实窗口与半透明 `color.state.*` 状态层做像素探针（取 48dp 实心方块中心，避开圆角/抗锯齿），把实测与测试内独立计算的 sRGB source-over 期望以及“线性空间混合”对照比较；`tests/metrics_scale.rs` 只走公开 `UiScale` API。`src/state.rs` 的单元测试覆盖状态转移表（悬停/按下/焦点/禁用/加载/选中/无效/窗口失焦/卸载与激活结果）、禁用与加载对短暂状态的清理与事件拒绝、指针/键盘焦点来源与焦点环即时性、四 profile 真实 token 的状态层合成与 pressed 覆盖 hover、`color.state.*` / `color.bg.disabled` / `color.text.disabled` 的禁用语义、部分权重混合、对比度断言（文本 / 焦点环 / 禁用阈值）以及 `StateLayer` 的 ManualClock 过渡、retarget、减少动态效果与卸载清理；状态层保持 crate 私有，不另建 tests/state*.rs 集成文件（单测直接走内部类型与真实主题）。

**截图与几何基线：** 比较 `cargo test -p gelv-ui --test screenshots`；更新 `GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test screenshots`，更新后必须复查 PNG 与几何 JSON 的变更原因（基准变更单独审阅，不能全量更新掩盖错误）。文本基线同理：`cargo test -p gelv-ui --test text_draw` / `GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test text_draw`（基线在 `tests/baselines/text/`，与 Box 基线分开）。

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

**绘制接线与基线：** 先父项背景/边框/圆角/阴影，再子项；`adapter/paint.rs` 直接消费 `LaidOutBox.geometry` 与 `BoxPaint.elevation`，文本绘制分支见 §6。Box 核心加入后 16 张既有截图与 16 份几何 JSON 基线保持不变；抬升任务另加 `tests/baselines/elevation/**` 的 16 张新基线，不改旧基线（§7）。

**子项排列协议挂点（crate 私有）：** `Box` 内部可以挂一个 `ChildLayout`（`measure`/`arrange` 子项），默认是显式定位模式；下一任务 HStack/VStack/Grid 通过 `measure_box`/`arrange_box`/`arrange_positioned_child`/`allocate_fill` 与公开协议值对象实现并挂上排列策略，不改 Box 核心。`LeafMeasure` 的文本实现、`Node`/文本与图片绘制由排版适配层接。

**语义抬升与阴影（`elevation.*`，elevation.md §2–§5）：** `Box::elevation(Token<Elevation>)` 是唯一公开入口，只收 `tokens::ELEVATION_FLAT/RAISED/OVERLAY/MODAL` 四个等级 token；裸阴影、裸模糊、裸偏移和自定义贝塞尔不公开，`elevation` 解析层保持 crate 私有。应用规则：
- **统一配对：** 设置 elevation 后，背景色与边框色只来自等级 token 的配对角色（`surface` 与可选 `border`），同时设置的 `.background(...)` / `.border(...)` **颜色**被忽略，避免把 modal 阴影与别的表面乱配；边框线宽按 Box 的 border token 规则取：等级带边框时优先用 `.border(_, width)` 的线宽 token，未配置时用 `border.1`（1dp）；`flat` 没有边界，不画边框、线宽为 0（即使写了 `.border`）。配对表面与边界是否属于 `color.bg.*` / `color.border.*` 及正确等级配对由 `gelv_theme` 的主题检查在 prepare 阶段保证。
- **几何与命中：** `elevation` 不改变 border box 的尺寸/位置、命中矩形、滚动范围、Tab/绘制顺序；阴影画在 border box 之外，不进入 `LaidOutBox.geometry`。配对边框与 `.border` 一样参与 Box 盒模型（`padding_box`/`content_box` 按边框内缩，Hug 尺寸按 Box 规则包含边框）：例如 `raised` 默认带 1dp 边框，`flat` 不带边框；这与 box-model §2 的 border 字段一致，不是阴影造成的布局变化。
- **阴影绘制：** `src/elevation.rs` 解析快照里的阴影层（`offset_x/offset_y`、`blur` 高斯标准差 σ、`spread`、带 alpha 的 `Srgb` 颜色），`adapter/paint.rs` 直接映射 GPUI 0.3.0 的 `BoxShadow`：`blur_radius` 就是 σ（GPUI/D3D11 不做 CSS 的 `blur = 2σ` 换算）、`spread_radius` 正负可用；偏移/σ/spread 用同一份逻辑单位换算（`dp × 应用缩放`，GPUI 再按系统 DPI 还原为物理像素），每次按逻辑单位重算，不拉伸位图。层列表顺序与 token 的 `shadow` 列表一致（列表顺序即绘制顺序，后列出的层叠在上面）。
- **圆角与裁剪：** 阴影与背景/边框使用同一个夹取后的圆角（`radius_px`），遵守本盒圆角；本盒的 `clip(true)` 只裁子项，不裁自己的阴影；祖先的 `clip(true)` 通过矩形容器裁掉子盒阴影越出父 padding box 的部分（GPUI `overflow_hidden` 的内容遮罩对阴影生效；圆角不进入裁剪形状）。阴影不影响命中与布局。
- **颜色：** 阴影颜色经 `crate::color::Srgb` → GPUI `Hsla` 转换，与背景/边框走同一 D3D11 sRGB 编码值 source-over 混合路径，不预乘、不线性化。
- **验证：** `tests/elevation.rs` 在真实窗口上对四 profile × 四 UiScale 做截图基线（`tests/baselines/elevation/**`）与像素探针：flat 无阴影/配对 canvas；raised/overlay/modal 中心为配对表面、顶边为 `BORDER_SUBTLE`、盒下有可见阴影、圆角外角不被表面填满；显式 `.background`/`.border` 颜色被等级覆盖且显式线宽 token 生效；祖先 clip 内阴影可见、clip 外回到 canvas；`light` 12dp 处阴影深度跨 100/125/150/200% 恒定（实测 18 个 RGB 单位和，`light-high` 15），证明按逻辑单位重算。

**明确未包含：** 布局原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane）、焦点环绘制、指针/焦点/无障碍接线、文本/图片节点与绘制、滚动裁剪容器；v0 抬升只做外阴影，不做内阴影、文字阴影或自定义阴影 API；阴影几何缓存尚未做。

## 6. 文本适配层（GPUI 塑形/测量/绘制、`Node::Text` 与字体查询）

本切片给其他 subsystem 提供 GPUI 文本的私有适配能力；字体策略、断行、emoji 呈现序列路由与排版算法由 `src/typography.rs`（theme-font 任务）负责，适配层不伪造这些决策。

**私有接口（`src/adapter/text.rs`，crate 私有；公共 API 不出现 GPUI 类型/裸样式）：**

- `TextShaper<'a>`（不透明句柄，名字里没有 GPUI 类型，公共模块可把它写进 crate 私有签名）：
  - `TextShaper::from_window(&Window) -> TextShaper<'a>` / `new(&WindowTextSystem)`（适配器构造后传给排版层）；
  - `shape(&ShapeRequest, &RenderContext<'_>) -> Result<ShapedText, UiError>`：按显式 run 计划塑形并测量；
  - `font_names() -> Vec<String>`：文本系统里所有字体族名（系统 + 已注册打包字体）；
  - `family_available(&str) -> bool`：族是否已注册（不 panic）；
  - `covers(&str, weight: u16, ch: char) -> bool`：某族/字重下字符是否有字形（排版层选择主字体/判断缺字用；适配层自身不做自动路由）。
- `ShapedText { lines: Vec<ShapedLine>, info: ShapedTextInfo }`：`lines` 是可绘制字形运行（仅适配层/contract 内部流转）；`info` 是 dp 口径测量：`font_size_dp`、`line_height_dp`、`width_dp`（各行宽最大值）、`height_dp`（行数 × 行高）、`first_baseline_dp`、每行 `ShapedLineInfo { width_dp, height_dp, ascent_dp, descent_dp, glyph_count, missing_glyph_count, emoji_glyph_count, runs }`，每个 `ShapedRunInfo { family, weight, glyph_count, missing_glyph_count, emoji_glyph_count }`（按实际解析出的字体运行分组）。
- 输入类型在 `contract`：`ShapeRequest { lines: Vec<TextLineSpec>, font_size, line_height }`、`TextLineSpec { runs: Vec<TextRunSpec> }`、`TextRunSpec { text, family, weight, color: Token<Color>, emoji }`；`TextNode { request: ShapeRequest, origin: Point, clip: Option<Rect> }` 是 `Node::Text` 的负载。
- 绘制分支 `adapter::paint::paint_text(&TextNode, &ShapedText, &RenderContext<'_>) -> AnyElement`：文本原点与每行行盒顶部吸附到物理像素网格后换算回窗口逻辑像素；每行调 GPUI `ShapedLine::paint`（行盒左上角为原点，基线公式 `(行高 - ascent - descent)/2 + ascent`，与 `paint_line` 一致）；`clip: Some(Rect)` 用与 Box 裁剪相同的“物理像素吸附矩形 + `overflow_hidden`”容器包住文本（只沿矩形、不切圆角），`None` 不裁剪；字形在 paint 阶段按当前窗口缩放直接栅格化，不先排成位图。
- 取色与缩放：塑形时每个 run 的颜色来自 `RenderContext::color(run.color)`（当前主题解析为 `Srgb`，经 `paint::to_hsla` 转成 GPUI 颜色写入 `TextRun`），字号/行高按 `RenderContext::app_scale()` 把 dp 换成窗口逻辑像素；返回测量再除回 dp。

**GPUI 0.3.0 文本 API 事实（实现依据，细节与行号见 `docs/notes/2026-12-26-text-adapter.md`）：**

- `WindowTextSystem::shape_line(text, font_size_px, &[TextRun], force_width)` 一次塑形一行（text 不得含 `\n`）；`TextRun { len(字节数), font: Font, color: Hsla, .. }`；`ShapedLine::width()/ascent/descent` 读取测量，`ShapedLine::paint(行盒左上角, 行高 px, TextAlign::Left, None, window, cx)` 在 paint 阶段画字形，`window.paint_layer` 自动应用祖先内容遮罩（`overflow_hidden` 裁剪生效）。
- 字体解析：`Font { family, weight: FontWeight(f32), style, fallbacks: None, .. }`；打包字体经 `App::text_system().add_fonts(...)` 进入自定义集合，DirectWrite 先查自定义集合再查系统集合，因此**打包字体作为主字体以显式 `family` 即可生效**；`Font.fallbacks` 只查系统集合，不能承载打包字体，适配层不设它。缺字由 GPUI/DirectWrite 系统回退兜底。
- `font_id → Font` 查询（`get_font_for_id`）用于测量报告的 `family`/`weight`；`is_emoji` 只在 DirectWrite 判定为彩色字形（COLRv0，如 Twemoji）时为真，因此可用 `emoji_glyph_count > 0` 验证彩色 emoji 确实由 Twemoji 塑形。
- `glyph.id.0 == 0` 视为缺字（`.notdef`），报告为 `missing_glyph_count`；测试断言为 0（无缺字方框）。
- emoji run 固定 400 字重由适配层强制：`TextRunSpec.emoji == true` 时无论请求什么 `weight` 都按 400 构造 `FontWeight`（M3 实测 DirectWrite 会对单字面字体模拟加粗）。
- 空行不做字形塑形：宽 0、0 字形、0 缺字；ascent/descent 取该行首 run 主字体在相同字号下塑形一个空格得到的行度量（DirectWrite 的字体度量 `descent` 符号与行布局相反，故不用字体度量 API）；没有 run 的行 ascent/descent 为 0，首行基线的退化值为行高一半。空请求（0 行）宽/高/基线均为 0。

**集成状态与排版层接入步骤（typography 尚未合入 main；`src/typography.rs` 不由本切片新建）：**

1. typography 产出每行每段 run 计划：按脚本/覆盖从主题 `FontStack` 选出**具体**主字体族名（不能用 `sans-serif` 这类通用别名；可用 `TextShaper::family_available` / `covers` 查询），emoji 呈现序列（Emoji_Presentation、VS16、keycap、区域指示符对、肤色修饰、ZWJ）整体路由到 `font.emoji` 链并标 `emoji: true`；断行、对齐、截断也在 typography 里完成，适配层只收显式行。
2. 渲染阶段（有窗口时）由适配层构造 `TextShaper::from_window(window)`，把排版层算好的 `ShapeRequest` 交给 `shape(&request, &render)`；结果 `ShapedText.info` 作为测量（Box 测量阶段使用），`ShapedText.lines` 留在渲染期供绘制。
3. 节点接入：`contract::Node::Text(TextNode)`；当前 `UiRoot` 用独立的 `text: Option<TextNode>` 通道渲染（设置入口 `UiRoot::set_text_state`，测试入口 `testing::render_text_cases`），文本不参与 Box 子项排布。Box 核心已提供 `LeafMeasure` 叶测量扩展点与 `ChildLayout`/`allocate_fill` 排布钩子；把 `Node::Text` 放进 Box 的裁剪容器/叶测量实现即可接入 Box（文本的 `LeafMeasure` 实现由排版层接入）；本切片的 `TextNode.clip` 已按 Box 相同的物理像素吸附 + `overflow_hidden` 实现节点自身矩形裁剪。
4. 公开 `Text` 原语（`Token<TextStyle>` 入口、测量/绘制/截断、对齐）由 typography 任务加 `src/typography.rs`，并同步 `tests/api_surface.rs` 的 `PUBLIC_FILES`/`STYLE_SURFACE_FILES`、`lib.rs` 导出与 API 清单、compile-fail 样例。
5. 本切片没有实现：字距（`tracking`；GPUI 0.3.0 `TextRun` 无 tracking 字段，typography 接入时另行处理）、字重缺失时的最近字重告警、断行/省略、Box 测量协议、文本命中测试、选中态/下划线/背景色 run、bidi 显式控制（GPUI/DirectWrite 自带基础 bidi）。

**测试与基线（新增，不改 16 张 Box 基线）：**

- `tests/text_shape.rs`：真实窗口一次会话 6 个用例（混排 light-100 / dark-200、emoji 强制 400、空行/空 run、零行、带 clip 对照）；断言主字体解析（Inter 400/500、Noto Sans SC 400/500、JetBrains Mono 400、Twemoji Mozilla 400）、缺字数 0、彩色 emoji 字形数、测量公式、dp 口径在 100%/200% 下一致；另有一个不打开窗口的不变量错误测试。
- `tests/text_errors.rs`：不可用主字体族返回 `UiError`（含行/run 位置），不 panic、不静默换系统字体（独立文件因为要开一次窗口）。
- `tests/text_draw.rs`：5 个绘制用例（light/dark × 100%/200% 混排 + `light-100-clip`），检查每行有墨迹、200% 墨迹明显多于 100%、无缺字、`TEXT_PRIMARY`/`TEXT_SECONDARY` 行取色正确、emoji 区域出现高饱和彩色像素、裁剪矩形外无墨迹且矩形内像素与未裁剪一致；新基线在 `tests/baselines/text/`（5 张 PNG + `manifest.json`，`GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test text_draw` 更新，需评审），失败产物写 `target/gelv-ui-failures/text-<case>/`。
## 7. 确定性测试环境与基线结果

**环境：** 真实 GPUI 窗口 + `Window::render_to_image()`（gpui 的 `test-support` 特性只由本 crate 的 `test-support` 特性开启，经自引用 dev-dependency 只作用于测试与示例；`cargo build -p gelv-ui` 默认不启用）。窗口固定 1280×800 逻辑像素、居中、标题「格律 — 测试窗口」；开窗前动态扫描 `assets/fonts/` 并注册全部 `.ttf`（当前 7 族 13 个，含 Twemoji Mozilla 与 Noto Emoji 回退），扫不到字体、读取失败或任一文件缺失即失败，不落系统字体；测试不读网络、不读用户配置、不读系统当前字体作为主字体。帧推进用 1ms 执行器轮询让出平台事件循环（真实窗口需要事件循环才能出帧），不是用固定 sleep 推进格律时间——状态/动效时间走可注入的 `Clock`。

**用例：** 4 profile（light、dark、light-high、dark-high）× 4 有效 UiScale（1.0 / 1.25 / 1.5 / 2.0）= 16 个 `RenderCase`；同一会话复用同一个真实窗口：改根视图状态 → 等下一帧回调 → `render_to_image` 读回 → 附带几何报告与 `switch_ms`。

**结果（本机 Windows 11、显示 125%、`system_scale = 1.25`、2026-12-26）：** 16/16 通过；每张图像 1600×1000；16 张基线 PNG 约 37–44 KB，16 份几何 JSON + `manifest.json` 位于 `tests/baselines/`；整份截图测试（会话 + 比较 + 两个纯值测试）约 3–6 秒；会话首帧约 185–195 ms（debug 测试进程，不是性能数字；release 性能见 §9）。

**每个用例断言：**

1. **基准比较：** 与已提交 PNG 逐像素比较（同机零容差：`diff_pixels = 0` 且尺寸一致）并且几何 JSON 语义相等（`serde_json::Value` 相等）。
2. **几何：** 根、wrapper、A、芯片、B、B 子项、C、C 子项、D、D 子项的 dp 矩形逐项核对（期望值由真实 token 的 dp 值推导，不写死像素数）；所有节点满足 `border box = content + padding + border`、`clip_rect == padding box`（开启裁剪时）或为 `None`、`physical.border_box` / `physical.padding_box` = `round(dp × UiScale)` 规则、`physical.border_width_px`、`physical.radius_px`（含半边长夹取）、`physical.effective_clip` 与 dp 有效裁剪一致；B 与 D 的裁剪矩形等于各自 padding box；B 子项/D 子项的有效裁剪等于父 padding box 或父的有效裁剪（交集）。
3. **像素探针（坐标由几何推导的物理像素）：** 画布背景（dp 600,400）；A 内容区背景、A padding 区背景、A 芯片中心；A 圆角外左上角像素是画布色；A 顶边直边边框环是 `BORDER_DEFAULT`；B 右边框环（子项被裁在 padding box 内、不盖边框）是 `BORDER_SUBTLE`；B padding 内子项颜色是 `INFO_DEFAULT`；B 盒外（dp +6）被裁到画布色；C 盒外（dp +6）溢出子项仍可见（`INFO_DEFAULT`）；C 盒内子项颜色；D 圆角外左上角像素是子方块 `DANGER_DEFAULT`（矩形裁剪不切圆角）；D 圆内顶部父背景 `BG_RAISED`；D 子方块内部 `DANGER_DEFAULT`。全部颜色取自真实主题快照的 token 值。

**场景与基线：** 见 `tests/screenshots.rs::scene()` 的注释与 `tests/baselines/geometry/*.json`：A 表面卡片（`BG_SURFACE`、`BORDER_DEFAULT×BORDER_2`、`RADIUS_5`、`padding SPACE_4`，内含 `ACCENT_DEFAULT` 芯片）；B 裁剪溢出卡（`clip=true`，子项 96×32dp 被裁在 padding box 右边 239dp）；D 圆角父盒（`RADIUS_FULL` → 48dp 圆、`clip=true`）+ 左上角 32×32dp `DANGER_DEFAULT` 子方块（圆外仍可见）；C 相同样式但 `clip=false`（子项溢出到父盒外可见）。四 profile 只在颜色上不同、几何相同；四 UiScale 的几何（dp）相同、物理像素按 `UiScale` 线性放大。

**Box 核心后的基线：** 2026-12-27 加入 Box 核心后，16 张截图与 16 份几何 JSON 基线均未变化（既有场景的 `.offset` 相对 content box 原点、根铺满视口、Fixed 尺寸与 clip 语义全部保留）。

**抬升截图基线（2026-12-27 新增）：** `tests/elevation.rs` 用真实窗口渲染一个抬升场景（`BG_SURFACE` 父面内的 flat 子盒；64×64dp、圆角 16dp、`clip(true)` 的 raised / overlay / modal 卡片；祖先 `clip(true)` 容器内的 overlay 子盒；显式背景/边框色与 elevation 同写的配对覆盖卡），覆盖 4 profile × 4 UiScale = 16 张 PNG，放在 `tests/baselines/elevation/screenshots/`（另附 `manifest.json` 与 `tests/baselines/elevation/README.md`）。每个用例断言：配对表面/边框色、阴影在盒下方可见、圆角外角不被表面填满、祖先 clip 外回到 canvas、clip 内阴影可见、flat 无阴影无边框、缩放一致性（`GELV_ELEVATION_DEBUG=1` 可打印 12dp 处阴影深度）。实测（本机 Windows 11、显示 125%、2026-12-27）：16/16 通过，每张 1600×1000；12dp 处阴影深度 `light` 四档均为 18、`light-high` 均为 15、`dark` 均为 3（`dark-high` 的 12dp 环境阴影在 8 位量化下为 0，但近边缘阴影探针仍可见）；整份测试约 3–9 秒。旧 `tests/baselines/**` 16 张 Box 基线仍零差异。

**抬升基线更新/审查流程：** 普通比较 `cargo test -p gelv-ui --test elevation`；仅在审阅并接受视觉变化后更新：`$env:GELV_UPDATE_ELEVATION_BASELINES = '1'; cargo test -p gelv-ui --test elevation`。更新后逐张打开 `tests/baselines/elevation/screenshots/*.png` 核对阴影可见性、圆角、前后层级与配色；不要把 `GELV_UPDATE_BASELINES` 与 `GELV_UPDATE_ELEVATION_BASELINES` 混用（两者基线独立、互不覆盖）。失败诊断产物在 `target/gelv-ui-failures/elevation/<case>/`（`actual.png`、`diff.png`、`report.txt`）。

**失败产物与流程：** 任一断言失败时在 `target/gelv-ui-failures/<case>/` 写 `actual.png`、`diff.png`（差异像素亮红、相同像素黑）、`geometry.json`、`report.txt`（全部失败消息），测试汇总全部用例失败后再断言，不静默通过；`repository_themes_prepare_for_all_profiles` 另检查四个真实主题都能 prepare。

**基准口径与跨机：** 同机同配置逐字节零容差；换机器/GPU/驱动/DPI 时，在固定 Windows runner 重建基准后用测试配置写明的像素容差比较（容差不在测试里临时放宽）；`manifest.json` 记录 runner（窗口 `scale_factor`）、逻辑视口、profile、缩放与字体。跨机器容差矩阵与 runner 切换流程尚未建立（遗留，见 §10）。截图里没有文字，D3D11 抗锯齿只影响圆角与边框边缘；探针只采样实心区域与远离圆角的直边，不依赖抗锯齿细节。

**测试快捷键：** 普通比较 `cargo test -p gelv-ui --test screenshots`；更新基准 `GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test screenshots`（会重写 `tests/baselines/screenshots/*.png`、`geometry/*.json` 与 `manifest.json`，需逐项审阅）。抬升基线用 `cargo test -p gelv-ui --test elevation` 比较、`GELV_UPDATE_ELEVATION_BASELINES=1 cargo test -p gelv-ui --test elevation` 更新（`tests/baselines/elevation/**`，需逐张审阅）。

## 8. 统一输入脚本与可控时钟

**输入脚本 `InputScript`：** `.key(&'static str)`（`Keystroke::parse` 语法；探针窗口把 `a` 绑定到探针动作 `ProbeKey`）、`.click(x_dp, y_dp)`（按顺序派发 MouseMove → MouseDown → MouseUp）、`.scroll(x_dp, y_dp, dy_dp)`（先 MouseMove 再滚轮，`dy` 为 dp、负值向上）。`InputStep` 标 `non_exhaustive`，IME 合成步骤由文本输入子系统追加。坐标 dp → 窗口逻辑像素按应用缩放换算。

**`testing::run_input_script(theme, ui_scale, &script)`：** 打开真实探针窗口（根视图持有焦点，`key_context("GelvUiProbe")`，鼠标按下/释放与滚轮监听器——探针注册只在 `test-support` 构建里编译），逐步派发并等待下一帧回调，返回 `InputReport { first_frame_ms, system_scale, viewport_logical, events, steps, frame_intervals_ms }`：`events` 是探针日志（`key:probe`、`mouse_down@x,y`、`mouse_up@x,y`、`scroll@x,y:dy`，坐标换算回 dp 保留 1 位小数）；每一步 `latency_ms` 是派发到下一帧回调的毫秒数，`handled` 表示按键被绑定消费或探针记录了事件，`events_added` 是该步新增事件数；最后连续刷新 48 帧采集 `frame_intervals_ms`（47 个相邻间隔）。

**测试 `tests/input_script.rs`：** `key("a") + click(24, 32) + scroll(48, 56, -40)` → 事件恰好是 `key:probe; mouse_down@24.0,32.0; mouse_up@24.0,32.0; scroll@48.0,56.0:-40.0`，三步全部 handled，每步延迟在 (0, 2000) ms，帧节拍平均在 (5, 105) ms（本机实测约 16.7 ms，即 60Hz vsync 量级）。这证明脚本走的是 GPUI 的真实分发路径（动作、命中盒悬停、滚轮），不是直接调用私有方法跳到终态。

**时钟：** `time::Clock { fn now(&self) -> Duration }`；`SystemClock`（生产用真实单调时钟）与 `ManualClock`（可控测试时钟：`advance`/`set`，从不读真实时间，`Send + Sync`）。`tests/public_api.rs` 与 `time.rs` 单元测试验证 `ManualClock` 推进不需要真实等待、可作为 trait 对象使用、`SystemClock` 单调。**动效运行时（`motion`）：** `TransitionRuntime<V: Interpolate = f64>` 用 `TransitionRuntime::new(&theme, clock, ReducedMotion)` 创建，内部只保存 `Arc<dyn Clock + Send + Sync>` 与从主题九个动效 token 解析出的 `TransitionTokens`；没有全局时钟、全局主题或单例，两个运行器互不影响。`track(track, from, to, timing)` 在注入时钟的当前时间开始一段过渡（同一 track 的新 `track` 替换旧过渡，旧过渡被静默取消）；`retarget(track, to, timing)` 先把旧过渡推进到当前时钟并读取当前值，再从该值平滑续接到新目标（不跳回起点，旧的在途过渡不产生完成事件；若旧过渡其实已到点则先正常完成）；`tick(now)` 推进全部运行中的过渡，到点精确落到目标；`cancel(track)` 冻结当前值且不产生完成事件；`remove(track)` 用于组件卸载，返回最后值并丢弃该 track 尚未拉取的完成事件。状态为 `running` / `completed` / `cancelled`，`transition(track)` 给出 `from`/`to`/`value`/`start`/`duration`/`progress`/`eased`/`timing`/`status` 的只读快照。完成事件由 `poll_completed()` 拉取（每段至多一次）；`is_idle()` 为真表示没有活动过渡，`next_deadline()` 给出运行中过渡最早结束的绝对时间，静止时为 `None`——宿主只在这些情况请求帧。

**时长与缓动：** `DurationRole`（instant / fast / normal / slow / deliberate）与 `EasingRole`（standard / enter / exit / linear）是 `motion.duration.*`、`motion.easing.*` token 的闭集角色；公开入口只接受角色、`TransitionTiming` 或目录条目，没有裸毫秒或自定义贝塞尔。`EasingCurve::sample` 对 cubic-bezier 做二分求值（端点精确、越界夹取、NaN 落在起点、允许 y 过冲不夹取），`linear` 恒等曲线直接返回进度；曲线由 `TransitionTokens::from_theme` 从主题 `Easing` token 复制四个控制参数。

**减少动态效果：** `ReducedMotion::{Full, Reduced}` 由宿主/系统显式注入，运行器不读取系统。选择 `Reduced` 时所有过渡立即到达目标（等价 `instant` 的零时长，不产生活动帧）；运行中途切到 `Reduced` 会让所有运行中的过渡立即落到各自目标并入队一次完成事件；切回 `Full` 只影响之后新建的过渡。motion.md §6 允许的“极短透明度变化或立即切换”里，本实现统一选择立即切换（不发明没有 token 的“最短过渡”）；不定进度等必要的忙碌反馈由组件以静态表达保留。

**标准过渡目录：** `StandardTransition` 定义 15 项：hover / pressed / selected / disabled（fast + standard）、focus-ring（instant + linear，立即显示不延迟）、overlay-enter（normal + enter）、overlay-exit（fast + exit）、tooltip-enter（normal + enter）、tooltip-hide（fast + exit）、toast-enter（normal + enter）、toast-exit（fast + exit）、scrollbar-fade（fast + exit）、scroll-to（deliberate + standard，受距离限制的上界，滚动子系统按距离用同一组角色缩短）、progress-loop（slow + linear，`loops()` 为真）、layout-resize（deliberate + standard，默认不用、可中断）。`spatial()` / `loops()` 标出涉及空间几何或连续循环的条目，供组件在减少动态效果下提供静态替代线索；目录不消费颜色或状态层。

**交互状态层（`state`，crate 私有）：** `InteractionState` 是纯状态机：`apply(InteractionEvent) -> EventOutcome { accepted, changed, activated, blocked }`。事件有 `PointerEnter` / `PointerLeave` / `PointerPress` / `PointerRelease` / `PointerCancel` / `FocusGained(FocusSource)`（`Pointer` / `Keyboard`）/ `FocusLost` / `KeyInput` / `Activate` / `SetSelected` / `SetDisabled` / `SetLoading` / `SetInvalid` / `WindowBlur` / `Unmount`。规则：`pressed` 不等于 hover（按下不隐含悬停；离开/取消/松开清 pressed）；指针离开、禁用与卸载清 hover（卸载清全部标志）；禁用（`SetDisabled(true)`）清 hover/pressed/focused/focus_visible，`PointerEnter`/`PointerPress`/`FocusGained`/`Activate` 被拒（`EventBlocked::Disabled`），selected/loading/invalid 保持，解除禁用不恢复旧状态；加载中（`SetLoading(true)`）清 pressed、保留焦点/焦点环/悬停，拒绝按下与激活（`EventBlocked::Loading`）；`focus_visible` 只对键盘/辅助技术焦点或聚焦后的 `KeyInput` 为真（指针焦点为假）；`selected` 与 `invalid` 是父层属性，选中在悬停/按下/禁用/加载/失焦期间保持；`WindowBlur` 清 hover/pressed/focus_visible 但保留逻辑焦点 `focused`（回到窗口后键盘输入恢复焦点环）；`Unmount` 后所有事件被拒（`EventBlocked::Unmounted`）。`changed` 只在标志确实变化时为真，重复设置属性不报告变化；`Activate` 通过检查时 `activated = true` 且 `changed = false`（激活是动作）。状态语义立即成立，动画只影响绘制值。

**状态层着色与权重（`state`）：** `StateWeights { hover, pressed, selected, disabled, focus_visible }`（0..=1）。`paint_state(weights, surface, foreground, &snapshot) -> StatePaint { background, foreground, focus_ring }` 用 `color` 的 `Srgb` 做 sRGB 编码值 source-over：中性表面（`StateSurface::Neutral(Token<Color>)`，如 `BG_SURFACE`）从下到上叠 `color.state.selected` → `color.state.hover` → `color.state.pressed` → `color.state.disabled`；强调 / 危险表面（`Accent` / `Danger`）的 hover/pressed 用各自语义组的实色角色（`accent.hover` / `accent.pressed`、`danger.hover` / `danger.pressed`），selected 仍用共享 `color.state.selected`，disabled 交叉淡出到 `color.bg.disabled`；pressed 覆盖 hover：悬停层在合成时的有效权重是 `hover × (1 - pressed)`，不叠加两层；disabled 不做整控件乘 opacity——前景按 disabled 权重从正常前景交叉淡出到 `color.text.disabled`（权重 1 时精确等于该不透明角色）；焦点环独立输出（`Some(color.focus.ring × focus_visible)` 或 `None`），不并入背景、不被 hover 覆盖；`invalid` 与 `loading` 没有共享状态层 token，不进入颜色合成（组件用危险语义色/图标/文字与确定的进度/静态忙碌表达，并保留尺寸）；权重先夹到 0..=1（NaN 记 0），层色按 `alpha × 权重` 缩放。输出只有颜色，没有长度、字体或布局输入，因此状态层不改变布局、字体形状或选中内容位置。

**带过渡的状态层（`StateLayer`）：** 持有状态机与 `TransitionRuntime<f64>`（注入 `Arc<dyn Clock + Send + Sync>`，无全局状态）。`apply(event)` 立即更新状态并同步五个权重目标（只对目标变化的 track 建立/重定向过渡，先把在途过渡推进到时钟当前时间）；`tick(now)` 推进；`weights()` 读取最近一次推进后的权重（不读时钟）；`paint(surface, foreground, snapshot)` 合成；`is_idle()` / `next_deadline()` 供宿主决定是否请求帧；`set_reduced_motion` 切换减少动态效果。hover / pressed / selected / disabled 用 `StandardTransition::{Hover, Pressed, Selected, Disabled}`（fast + standard），focus-visible 用 `FocusRing`（instant，立即显示/消失）；在途再变化时从当前权重 `retarget`（同刻不跳变），当前值已等于新目标时取消为静止而不启动零变化过渡；`ReducedMotion::Reduced` 下权重立即等于目标（中途切换立即落到目标，切回 Full 只影响之后的变化）；完成事件在内部拉取丢弃（消费者不需要逐段回调，避免事件队列增长）；卸载立即移除全部 track、权重归零。两个 `StateLayer` 的状态、注入时钟与过渡历史互不影响。`tests/color_blending.rs` 的 `surface + state.*` 像素探针验证了 `color.state.*` 层在真实窗口上的 sRGB source-over 结果。
`testing::run_hold` 里的真实秒级等待只用于性能驻留测量，不用于确定性测试的时间推进。过程记录见 [2026-12-26-motion-runtime.md](../../docs/notes/2026-12-26-motion-runtime.md)，状态层的取舍见 [2026-12-27-state-layer.md](../../docs/notes/2026-12-27-state-layer.md)。

## 9. 性能测量入口与首轮 release 基线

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

## 10. 已知限制与遗留

- **字体与 emoji：** 字体资产是 Twemoji Mozilla（COLRv0，COLR 可在 GPUI 0.3.0 绘制，作为 `font.emoji` 首族）+ Noto Emoji 单色回退（原 Noto Color Emoji CBDT/CBLC 已移除，依据见 `docs/notes/2026-12-26-emoji-asset-switch.md`、`docs/notes/2026-12-26-emoji-colr-probe.md`、`docs/notes/2026-12-26-gpui-arena.md`）。适配层 `fonts.rs` 动态扫描 assets/fonts、不写死文件名。**排版核心（平台无关）已实现**：字体目录直接解析打包 TTF、按脚本/覆盖选主字体、emoji 呈现序列整簇走 `font.emoji` 并在 Twemoji 缺键帽/较新 emoji 时回退 Noto Emoji、emoji run 固定 400 字重、系统族只在无打包覆盖时兜底、UAX #14 + CJK 禁则断行、省略号与 `Text` 语义构建器（§13）。与适配层的集成尚未做：`typography::Shaper` 还没有真实底座实现、`Text` 尚未接到 `Node::Text`/Box 叶测量；适配层已提供独立的 GPUI 塑形/测量/绘制与 `Node::Text`（§6），真实原语文本场景与截图/几何回归待集成任务完成（接口见 §13 与 `docs/notes/2026-12-26-typography-core.md`）。
- **文本适配层（本切片）与排版层的边界：** 适配层已提供显式 run 的塑形/测量/绘制、`Node::Text` 与 `TextShaper` 查询（§6），但**没有**字体选择/回退链遍历/emoji 呈现序列路由/断行/对齐/截断（这些已由 `src/typography.rs` 按 typography.md 实现，见 §13；接入适配层为后续任务）；没有字距 tracking（GPUI 0.3.0 `TextRun` 无 tracking 字段）、缺少指定字重时的最近字重告警、下划线/删除线/背景色 run；`TextNode` 本轮不进 Box 子项（没有接 `LeafMeasure` 实现，Box 核心的 `LeafMeasure`/`ChildLayout` 钩子已就绪），以独立节点渲染并用 `clip: Option<Rect>` 实现节点自身矩形裁剪；文本不参与 Box 测量/排布与命中测试。`emoji: true` 的 run 固定 400 字重是适配层的强制规则；`font.emoji` 路由与 Twemoji 缺键帽回退策略已由排版核心实现（§13）。文本基线是适配层切片的显式 run 夹具，排版核心接入公共 `Text` 原语后会由真实原语场景重建（集成任务）。
- **Box 核心已落地，布局原语与交互接线未做：** 测量/排布协议、Hug/Fill/Fixed、min/max、margin、矩形 clip、基线、溢出诊断、`LeafMeasure` 叶测量钩子与 `hit_test` 已实现；`ChildLayout` 钩子与 `allocate_fill` 留给下一任务。未做：HStack/VStack/Grid/Spacer/Adaptive/SplitPane、文本/图片节点接入与绘制、焦点/指针命中调度、焦点环绘制、滚动裁剪容器。`padding` 仍仅四边等宽；`.offset`（相对 content box）与 `.out_of_flow`（相对 padding box）的差异见 §5，两者都按出流处理。既有 16 张截图/几何基线未变。`border.hairline` 的 1 物理像素语义已有 `metrics`/`RenderContext::hairline_px` 实现与单测，但 Box 公开 API 还没有 hairline 入口（由 Box 核心/后续原语按设计文档接入）。
- **裁剪只沿 padding box 矩形：** 圆角不裁剪子内容；填充到圆角外沿的内容需自担内圆角或上层遮罩（设计如此，不是缺陷）；Box 核心的 `hit_rect` 与 `hit_test` 已与绘制共用同一份矩形裁剪（被 clip 裁掉的部分不可命中、未裁剪的溢出子项可命中）；阴影的绘制裁剪已按同一份矩形生效（本盒 clip 不裁自己的阴影，祖先 clip 裁掉越界部分）；焦点环的绘制规则随焦点子系统补，指针事件调度与无障碍语义接线未做。
- **抬升与阴影（v0 范围）：** 已支持四级 `elevation.*` 的解析/配对、`Box::elevation(Token<Elevation>)` 入口与 GPUI `BoxShadow` 多层外阴影（偏移、高斯 σ、正负 spread、alpha、圆角、祖先矩形裁剪、100–200% 逻辑单位重算）。未做/限制：只做外阴影，不做内阴影、文字阴影或自定义阴影 API；页面不能传裸阴影/模糊/偏移；配对边框按 Box 盒模型参与内缩与 Hug 尺寸（阴影本身不进入布局/命中）；GPUI `overflow_hidden` 只做矩形裁剪，祖先圆角不裁剪阴影或子内容（设计如此，需要圆角遮罩时由内容/上层处理）；阴影列表顺序即绘制顺序；未实现静态阴影几何缓存，也未接跨显示器 DPI 事件（`WM_DPICHANGED` 随宿主任务补）；跨 GPU/驱动/基线的像素容差矩阵同 §7 尚未建立。
- **动效运行时：** 平台无关部分已实现（§8）。宿主尚未检测系统“减少动态效果”并注入 `ReducedMotion`，适配层也尚未按 `is_idle` / `next_deadline` 调度动画帧；状态层已消费运行器；浮层、滚动条与进度组件还没有消费运行器；`Interpolate` 只内置 `f32` / `f64`，颜色与点位由对应值类型实现；`ScrollTo` 的距离限时由滚动子系统按角色构造 `TransitionTiming`，`ProgressLoop` 的循环节奏由进度组件驱动；缓动曲线只有主题四个角色，不开放自定义曲线；主题切换是整快照替换，切换后需要新建运行器（不在两套 token 间插值）。
- **宿主 `Host`：** 固定 1280×800 逻辑视口；只运行到窗口关闭；没有运行时切换主题/缩放、窗口大小改变、事件回调与多窗口；系统 DPI 只在开窗时读取。`UiScale::recompute` 提供 DPI 或应用缩放变化后的纯数值重算（保留或替换应用缩放），但 `WM_DPICHANGED`/宿主缩放切换与整窗重建的事件接线尚未接入；Windows-first：真实窗口截图与像素探针依赖可用交互桌面（GPUI 在 Windows 上没有无头渲染器）。
- **测试环境：** `test-support` 通过自引用 dev-dependency 打开（`cargo test` 与示例启用；`cargo build -p gelv-ui` 默认不启用）；一个测试二进制只能 `application().run` 一次（多个窗口测试拆多个测试文件）；截图同机零容差，跨机/跨 GPU 容差矩阵未建立；基线在 125% 显示 runner 上生成，换 runner 需重建并评审。
- **API 守卫是源码扫描 + 导出快照 + trybuild 的组合（不是 rustdoc JSON 解析）：** 宏生成的公开项不扫描（当前没有公开宏）；trait 方法靠通用 `fn` 扫描覆盖；新增公开模块/样式面文件必须登记进 `tests/api_surface.rs` 与 README。`color.rs` 保持 crate 私有，由 `color_value_layer_stays_crate_private` 守卫；`elevation.rs` 保持 crate 私有，由 `elevation_layer_stays_crate_private` 守卫；`state.rs` 保持 crate 私有，由 `state_layer_stays_crate_private` 守卫（同时扫描它不引用 GPUI 标识符）；`Srgb`、混合结果与裸阴影/模糊/偏移不出现在公开 API。`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 在根检查通过。
- **文本输入内核（纯逻辑已实现，接线未做）：** `src/text_input.rs` 提供 `TextInputModel`、`Selection`、`Composition`、`Motion`、`EditCommand`、`EditOutcome`，覆盖 UTF-8 字节偏移 + extended grapheme cluster 边界、选区归一化与方向、grapheme/word/逻辑行移动与扩展、插入/替换/删除/换行/粘贴、纯数据复制/剪切、撤销/重做合并与上限、显式事务和 IME 组字会话（preedit、组合区间、提交/取消、失焦提交或取消）。尚未接线：GPUI 键盘/指针/IME 事件映射、系统剪贴板、排版层行盒（软换行上下移动与目标列）、指针坐标到偏移的映射、候选框定位与自动滚动、绘制与无障碍语义；真实中文输入法的组字/候选/失焦验收也随接线任务完成。内核纯值类型命名为 `TextInputModel`（`&mut self` 值语义）；设计 [text-input.md](../../docs/design/liyunian-gelv/text-input.md) §2.3 的 `TextInputState` 是父层持有的编辑会话句柄（共享句柄形态），由后续接线任务作为包装 `TextInputModel` 的接线层落地。设计依据见 [text-input.md](../../docs/design/liyunian-gelv/text-input.md)，决定与接口记录见 [2026-12-26-text-input-kernel.md](../../docs/notes/2026-12-26-text-input-kernel.md)。
- **语义树（本切片只交付模型层，未接平台桥）：** `semantics` 提供稳定 ID、闭集角色/状态/动作、关系、模态/inert 可访问范围、唯一焦点、动作分发与确定性快照；28 个角色按 accessibility.md §2 与 GPUI 0.3.0→AccessKit 0.24→UIA 可用角色取交集（对照表见 [2026-12-26-semantics-model.md](../../docs/notes/2026-12-26-semantics-model.md)）。尚未完成：adapter 把快照映射成 GPUI AccessKit 节点并把平台动作接回 `ActionHandler`；真实窗口 UIA/Narrator 冒烟。已知平台差异：GPUI 0.3.0 的 `aria_*` 没有 disabled/required/invalid/read-only/busy/modal/live/multiselectable 与关系 setter，桥接层需扩展适配层或记录缺口；`Dialog` 在 UIA 中是顶层 `Window`；静态文本必须显式建 `Text`/`Heading` 节点（GPUI 不会自动暴露）；`Collection::index` 是 0 起，UIA/ARIA 用 1 起；模型层校验通过不等于真实 UIA 已验证。
- **元素树（本切片只交付 `Element<M>` 基础）：** 公开面只有 `Element<M>`（不透明、拥有型、无生命周期参数、不要求 `Clone`）的 `validate`/`diagnostic` 与 `From<Box>`/`From<Text>`；`Box` 子树无消息、`Text` 原样保留语义信息（尚未塑形/绘制）；内部只有 `BoxNode`/`TextNode`/`DiagnosticNode` 三类节点与 crate 内 `ElementNode` 协议，布局/交互/文本输入/滚动/浮层/语义附着/运行时由后续任务在协议上追加（不改公开 API）。`validate` 是纯函数、按前序返回第一条诊断，空/纯空白诊断消息用可读兜底「元素校验失败：诊断消息为空」；`M: Clone + 'static`（非 Clone 消息编译失败，见 `fail_element_non_clone_message.rs`），`Element<M>` 不要求 `M: Send/Sync`，`Element` 不实现 `Clone`，页面不能 `match`/访问/构造私有节点（`fail_element_private_node.rs`/`fail_element_private_protocol.rs`）。`api_surface` 按 lead 裁定把裸 `Element` 移出底座禁词、加入 `ElementId`，保留 `gpui`/`gpui_platform`/`IntoElement`/`AnyElement`/`Styled`/`Stateful` 等禁令；`ElementNode` 与节点类型保持 `pub(crate)` 并由 `element_module_exports_only_element_and_keeps_node_protocol_crate_private` 守卫。与运行时契约的 `TextWrap`/`impl Into<String>` 命名差异见过程记录（`From<Text>` 不依赖枚举名）。
- **尚未交付的 M4 能力：** component-api §8 五段调用样例与组件精确签名冻结（依赖 M5 组件壳）；元素树的布局/交互/文本输入/滚动/浮层节点、语义附着与 `ViewHost` 运行时（`Element<M>` 基础已交付）；排版核心与适配层的集成（`typography::Shaper` 实现、`Text`→`Node::Text`/Box 叶测量；平台无关核心见 §13、适配层塑形/测量/绘制见 §6）；布局原语；焦点/键盘/指针与命中；文本编辑内核的接线（内核本身已由 `src/text_input.rs` 实现）；`Image` 组件与适配层纹理绘制、受限 SVG 子集栅格化（图像资源核心本身已由 §14 交付）；状态层运行时（将来消费 `color.rs` 的合成/对比度辅助与 `motion` 运行时）；浮层宿主；滚动与虚拟化；语义树的平台桥/UIA（语义模型已交付）；性能预算配置冻结与完整场景性能（列表/长中文/浮层/可变高度）；跨显示器 DPI 事件接线与跨机容差矩阵。`color.rs` 与 `state.rs` 目前只有单元测试与像素探针调用，Box/组件与焦点/指针接线后才会进入生产路径（两个模块暂时整体放行 `dead_code`）。
- **交互状态层（`src/state.rs`，crate 私有）：** 状态机、状态层着色与过渡权重已实现并经单元测试覆盖；但**尚无生产调用点**：焦点/指针子系统尚未存在，`PointerEnter`/`PointerLeave`/`PointerPress`/`PointerRelease`/`PointerCancel`/`FocusGained`/`FocusLost`/`KeyInput`/`WindowBlur` 事件与焦点来源（指针/键盘）由后续接线发出；命中测试、焦点遍历、指针捕获与窗口失焦事件源不在本模块。`Box`/组件尚未消费 `StatePaint`：`Box` 公开 API 没有状态/状态层入口，`contract::Node` 与 `adapter/paint.rs` 也没有状态层绘制分支（本任务未碰 adapter/contract/paint）。模块保持 crate 私有（页面不直接持有状态机或裸颜色）；M5 的 `gelv/components` 是独立 crate，状态机/状态层如何经 Box/组件原语或公开门面对组件作者可见，留待组件层任务决定（可能需要在 `gelv-ui` 增加公开封装或由原语接收状态属性）。共享状态层 token 只有 `color.state.*` 四个（hover/pressed/selected/disabled）：`loading` 与 `invalid` 不进入颜色合成，分别由组件的确定进度/静态忙碌表达与危险语义色/图标/文字/消息表达（并保留尺寸、不靠红色单独传达）；强调/危险语义组没有 selected/disabled 角色，selected 用共享 `color.state.selected` 叠在组色底上，disabled 交叉淡出到 `color.bg.disabled` 与 `color.text.disabled`；`focus_ring` 只给颜色与权重（焦点环几何、`focus.ringoffset` 偏移与裁剪由焦点/绘制子系统负责）。权重是 f64 标量（不是颜色插值）：状态语义立即成立，动画只过渡层权重；主题切换需要重建 `StateLayer`（运行器不在两套 token 间插值）。宿主尚未检测系统“减少动态效果”并调用 `set_reduced_motion`；`StateLayer` 需要调用方每帧 `tick(now)` 并按 `is_idle()`/`next_deadline()` 调度帧。
- **混合空间的验证范围：** sRGB 编码值 source-over 的结论来自 GPUI 0.3.0 在 Windows 上的 D3D11 渲染路径（`B8G8R8A8_UNORM` + `SRC_ALPHA`/`INV_SRC_ALPHA`）与本机真实窗口像素探针（`tests/color_blending.rs`，四 profile × 九种表面/状态层组合，实测与独立计算的 sRGB 期望最大偏差 1 个 8 位单位）；跨 GPU、跨驱动、跨底座或 GPUI 之后改变混合路径的情况尚未验证，按 color-surfaces §2 需要截图回归后才能修改约定。
- **图像资源（`src/image.rs`，公开 `pub mod image`；`Image` 组件与适配绘制未接）：** 资源层已实现 `ImageSource`（`from_bytes` / `from_decoded`、`with_variant`、`with_logical_size`、`id`/`version`/`content_hash`/`logical_size`/`density_variants`）、按内容魔数识别 PNG/JPEG/WebP/GIF 并只取首帧（APNG、动画 WebP、动画 GIF 均为首帧；SVG 与其它格式进入 error，受限 SVG 子集是下一步单列任务）、`ImageRuntime` 的每窗口后台解码（默认 2 个工作线程、解码/栅格化在 UI 线程之外）、请求键（来源 id/version + 所选变体内容哈希 + 密度 + 最大目标像素）、同键合并与引用计数、取消/卸载/隐藏/来源切换/选项变化后的陈旧结果与回调丢弃、每请求至多一次 `ImageEvent::{Load, Error}`、`poll`（非阻塞）与 `poll_wait`（测试/无事件循环宿主）；缓存按已解码字节预算做 LRU（默认 32 MiB，显示中的句柄固定条目，命中直接 `Loaded`，失败按来源 id/version 记录且不自动重试，`clear_cache`/`clear_failures`/`clear` 可清空，不写磁盘、不跨窗口）；`ImageState::{Empty, Loading, Loaded, Error}` 与 `fit_image` 的 Cover/Contain/Original 几何（盒子由调用方在像素前确定，状态不改变盒子）。默认解码限制：单个来源编码字节 64 MiB、单边 8192 像素、16,777,216 像素（可经 `ImageRuntimeConfig` 调整）；解码结果为直通 alpha 的 sRGB RGBA8，按 color-surfaces §2 的 sRGB source-over 交给绘制层。**未做：** 受限 SVG 子集栅格化；`Image` 组件（M5 批 1）与适配层的纹理/节点绘制；alt、可访问名称、占位图标/“无法加载图片”文案、错误语义与 live region 规则由 `Image` 组件和语义层负责；主题切换不重新解码、不重取内容（由组件直接用同一缓存结果保证）。`ImageDecodeGate` 与 `ImageRuntime::with_test_gate` 只在 `test-support` 特性下存在，用于阻塞解码线程、验证 UI 不阻塞、合并与取消。
- **依赖与共享文件：** 未改根 `Cargo.toml`、`gelv/token`、`gelv/theme`、`themes/`、`assets/`、`docs/design`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`。`gelv/ui/Cargo.toml` 依赖：`gelv-token`、`gelv-theme`（路径）、`gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`、`serde_json`、`anyhow`、`ttf-parser = "0.25.1"`、`unicode-linebreak = "0.1.5"`、`unicode-segmentation = "1.14.0"`、`image = "0.25"`（默认特性关闭，只启用 `png`/`jpeg`/`webp`/`gif`，同时供 `test-support` 的 PNG 基准读写）；dev：`gelv-ui`（自引用，开 `test-support`）、`trybuild`。后三者版本与 Cargo.lock 中已有传递依赖对齐，`Cargo.lock` 随之更新（本任务写作用域）。字体不列文件名，运行时扫描 `assets/fonts/`（当前 7 族 13 个 TTF），资产切换自动跟随。根 workspace 的 `gelv/*` glob 自动包含 `gelv/ui`；把版本锁进 workspace 依赖需要改根 `Cargo.toml`。

## 11. 公开 API 清单（与导出快照一致）

- **根重导出：** `Box`、`SizeRule`、`Element`、`UiError`、`Host`、`UiScale`、`Theme`、`Clock`、`ManualClock`、`SystemClock`、`TransitionRuntime`、`TransitionTokens`、`TransitionTiming`、`TransitionStatus`、`TransitionView`、`CompletedTransition`、`EasingCurve`、`DurationRole`、`EasingRole`、`ReducedMotion`、`StandardTransition`、`Track`、`Interpolate`、`Text`、`TextAlign`、`TextOverflow`、`TextRole`、`TextTone`、`WrapStrategy`。
- **`pub mod element`：** `Element<M>`（`validate() -> Result<(), UiError>`、`diagnostic(impl Into<String>) -> Self`）；`From<Box>` 与 `From<Text>` 对任意 `M: Clone + 'static` 实现；私有节点协议 `ElementNode` 与 `BoxNode`/`TextNode`/`DiagnosticNode` 不在公开 API（仅 `pub(crate)`，页面看不到）。
- **`pub mod tokens`：** 106 个类型化 token 句柄——颜色 42、space 11、size 7、radius 7、border 3、opacity 7、duration 5、easing 4、layer 4、breakpoint 2、font 3、type 7、elevation 4。命名沿用 M3 擂台：`BG_CANVAS`、`BG_SURFACE`、`TEXT_PRIMARY`、`BORDER_DEFAULT`、`BORDER_SUBTLE`、`ACCENT_DEFAULT`、`DANGER_DEFAULT`、`INFO_DEFAULT`、`SPACE_3`、`SPACE_10`、`CONTROL_LG`、`RADIUS_5`、`RADIUS_FULL`、`BORDER_1`、`OPACITY_3`、`DURATION_FAST`、`EASING_STANDARD`、`LAYER_TOAST`、`BREAKPOINT_COMPACT`、`FONT_UI`、`TYPE_BODY`、`ELEVATION_RAISED` 等；`Token::key()` 给出角色 key。
- **`pub mod semantics`：** `SNAPSHOT_SCHEMA`、`NodeId`（`new`/`as_str`/`child`）、`Role`（28 个角色、`ALL`、`as_str`、`allows`）、`Action`（10 个动作、`ALL`、`as_str`）、`ToggleState`（`Off`/`On`/`Mixed`、`as_str`、`From<bool>`）、`Live`（`Off`/`Polite`/`Assertive`、`as_str`）、`States`（focused/disabled/selected/checked/pressed/expanded/required/invalid/modal/read_only/busy/multiselectable/live）、`Relation`（`Label`/`Description`/`Error`/`Controls`、`as_str`）、`PixelBounds`（`new`/`from_dp`）、`Collection`（`container`/`item`）、`RangeValue`（`new`/`indeterminate`/`step`）、`Node` 构建器（parent/name/description/help/value/states/action/bounds/collection/range/level/labelled_by/described_by/error_message/controls 与状态修饰方法）、`TreeBuilder`（`new`/`add`/`focus`/`inert`/`build`）、`SemanticTree`（`snapshot`/`dispatch`）、`Snapshot`（`root`/`focus`/`modal`/`nodes`/`node`/`accessible_nodes`/`to_json_value`/`to_json_string`）、`NodeSnapshot`（公开字段）、`ActionValue`/`ActionRequest`/`ActionOutcome`/`ActionHandler`、`SemanticError`/`SemanticErrorKind`。
- **`pub mod theme`：** `Theme::from_prepared(PreparedTheme)`、`Theme::prepare(&ThemeBundle, ThemeProfile) -> Result<Theme, ThemeError>`、`profile()`、`snapshot()`（返回 `&ThemeSnapshot`，可用句柄取值）。
- **`pub mod metrics`：** `UiScale::{ONE, new(effective), from_app_scale(system_dpi, app_scale), recompute(previous_system_dpi, new_system_dpi, app_scale_override: Option<f32>), effective(), app_scale(system_dpi)}`、`Default`。取整、物理像素吸附、`border_px`、`hairline_px`、`radius_px` 与物理↔逻辑换算是 crate 私有实现，由 `contract::RenderContext` 委托调用。
- **`pub mod geometry`：** `Point { x, y }`、`Size { width, height }`、`Rect { origin, size }`（dp/f64；`new`、`right`、`bottom`、`inset`、`intersect`、`contains`）。
- **`pub mod time`：** `Clock` trait、`SystemClock`、`ManualClock`。
- **`pub mod motion`：** `TransitionRuntime`（`new`、`tokens`、`track`、`retarget`、`cancel`、`remove`、`clear`、`tick`、`poll_completed`、`status`、`value`、`transition`、`active_count`、`track_count`、`pending_completion_count`、`is_idle`、`next_deadline`、`set_reduced_motion`、`reduced_motion`）、`TransitionTokens`（`from_theme`、`duration`、`easing`、`sample`）、`EasingCurve`（`sample`、`control_points`）、`DurationRole`（`ALL`、`name`、`token`）、`EasingRole`（`ALL`、`name`、`token`）、`TransitionTiming`（`new`、`duration`、`easing`）、`ReducedMotion`（`from_flag`、`is_reduced`、`name`）、`StandardTransition`（`ALL`、`name`、`timing`、`spatial`、`loops`）、`Track`（`new`、`name`）、`TransitionStatus`（`name`、`is_running`、`is_finished`）、`CompletedTransition { track, value }`、`TransitionView { from, to, value, start, duration, progress, eased, timing, status }`、`Interpolate`。
- **`pub mod image`：** `ImageSource`（`from_bytes`、`from_decoded`、`with_variant`、`with_logical_size`、`id`、`version`、`content_hash`、`logical_size`、`density_variants`）、`ImageFormat::{Png, Jpeg, WebP, Gif}`（`detect`）、`PixelSize`、`ImageMetadata`（`pixel_size`/`logical_size`/`density`/`format`）、`ImageBitmap`（`from_rgba8`/`pixel_size`/`width`/`height`/`rgba8`/`byte_len`）、`ImageFit::{Cover, Contain, Original}`、`fit_image`、`ImageState::{Empty, Loading, Loaded, Error}`、`ImageEvent::{Load, Error}`、`ImageRequestOptions`（`new`/`with_density`/`with_max_pixels`/`density`/`max_pixels`）、`ImageRuntimeConfig`（常量与 `new`/`with_cache_byte_limit`/`with_max_concurrent_decodes`/`with_max_source_bytes`/`with_decode_limits` 及 getters）、`ImageRuntime`（`new`/`with_config`、`mount`/`unmount`/`set_source`/`set_request_options`/`set_visible`、`state`/`bitmap`/`metadata`/`take_event`、`poll`/`poll_wait`、`cache_bytes`/`cache_entry_count`/`is_cached`/`cached_metadata`、`clear_cache`/`clear_failures`/`clear`、`config`）、`ImageHandle`、`ImagePoll`；仅 `test-support`：`ImageDecodeGate`（`new`/`close`/`release`/`reached`/`wait_reached`/`wait_idle`）与 `ImageRuntime::with_test_gate`。`ImageSource` 暂不经根重导出，M5 `gelv_components` 可按契约重导出/包装。
- **`pub mod box_model`：** `Box`（`new`、`width`、`height`、`min_width`、`max_width`、`min_height`、`max_height`、`margin`、`padding`、`background`、`border`、`radius`、`clip`、`offset`、`out_of_flow`、`elevation`、`content`、`child`、`children`、`measure`、`layout`）、`SizeRule::{fixed, hug, fill, Fixed(Token<Length>), Hug, Fill(FillWeight)}`、`FillWeight::{ONE, TWO, THREE, new, value}`、`Margin::{all, xy, new}`、`Constraints`、`MeasureResult`、`IntrinsicSize`、`Overflow`、`LeafMeasure`、`BoxGeometry`、`LaidOutBox`（`geometry`、`children`、`hit_test`）。
- **`pub mod typography`：** `FontCatalog`（`from_bundled_dir`、`builder`、`faces`、`len`、`is_empty`、`family_names`、`contains_family`、`weights`、`face`、`face_for_weight`）、`FontCatalogBuilder`（`add_bundled`、`add_external`、`build`）、`FontFace`、`FontCoverage`、`FontSource`、`TypographyError`；`TextRole`（`Heading`/`Title`/`Body`/`BodyStrong`/`Label`/`Caption`/`Code`，`token`、`all`）、`TextTone`（`Primary`/`Secondary`/`Muted`/`Disabled`/`Inverse`/`OnAccent`/`Danger`，`color_token`）、`TextAlign`、`WrapStrategy`、`TextOverflow`、`RunKind`、`TextCluster`、`segment_text`、`is_emoji_presentation_cluster`、`resolve_text_style`、`ResolvedTextStyle`、`TypographyDiagnostic`、`plan_text_runs`、`TextRunPlan`、`PlannedRun`、`Shaper`、`ShapeRequest`、`ShapeResult`、`LaidOutRun`、`LineBox`、`TextLayout`、`TextLayoutRequest`（`new` 与可调项 setter）、`Text`（`heading`/`title`/`body`/`bodystrong`/`label`/`caption`/`code`、`tone`/`align`/`wrap`/`max_lines`/`overflow`、`content`/`role`/`request`/`plan`/`layout`）。
- **`pub mod testing`（仅 `#[cfg(feature = "test-support")]`）：** `repository_theme`、`repository_themes_dir`、`RenderCase`、`render_cases`、`RenderSession`、`RenderedCase`、`CapturedImage`、`GeometryReport`、`NodeGeometry`、`PhysicalGeometry`、`PixelRect`、`ImageDiff`、`diff_images`、`load_png`、`save_png`、`InputScript`、`InputStep`、`StepOutcome`、`InputReport`、`run_input_script`、`HoldReport`、`run_hold`；文本：`TextRunFixture`、`TextLineFixture`、`TextRenderCase`、`TextRunReport`、`TextLineReport`、`TextReport`、`RenderedTextCase`、`TextRenderSession`、`render_text_cases`。
- **`Host`：** `Host::new(theme, scene)`、`with_app_scale(app_scale)`、`run() -> Result<(), UiError>`。
- **`UiError`：** `new(impl Into<String>)`（公开构造，供元素树/运行时诊断与组件作者错误校验使用）、`message()`、`Display`、`Error`、`Clone`/`PartialEq`/`Eq`（统一错误类型：适配层失败、元素树静态诊断与运行时挂载诊断、组件校验共用；结构性主题错误用 `gelv_theme::ThemeError`，token 错误用 `gelv_token::TokenError`）。
- **私有：** `adapter::*`（app / fonts / paint / text / test_support）、`color`（`Srgb`、`resolve`、source-over/多层合成、WCAG 相对亮度/对比度、8 位量化；仅 crate 内使用，不导出）、`elevation`（`ResolvedElevation`、`ShadowLayerSpec`、`resolve`、`shadow_logical_px`；把 `elevation.*` 解析成绘制值，仅 crate 内使用，不开放裸阴影/模糊/偏移）、`state`（`FocusSource`、`InteractionEvent`、`EventBlocked`、`EventOutcome`、`InteractionState`、`StateWeights`、`StateSurface`、`StatePaint`、`StateLayer`、`paint_state`；仅 crate 内使用，不导出）、`contract::*`（RenderContext / LayoutContext / Node / Response / 文本契约 ShapeRequest / TextLineSpec / TextRunSpec / TextNode）、`error`（UiError 定义）、`host`（Host 定义）。

## 12. 命令速查（worktree 根目录）

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check

# 单跑 gelv-ui
cargo test -p gelv-ui --lib                          # 含颜色/度量/文本校验/缓动求值/目录/状态层（状态转移、合成、过渡）等单元测试
cargo test -p gelv-ui --test screenshots            # 16 个 Box 基线用例 + 主题 prepare
GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test screenshots   # 更新 Box 基线（需评审）
cargo test -p gelv-ui --test text_shape             # 文本塑形/测量（真实窗口）
cargo test -p gelv-ui --test text_errors            # 不可用字体族错误路径（真实窗口）
cargo test -p gelv-ui --test text_draw              # 文本绘制像素检查 + tests/baselines/text 基线
GELV_UPDATE_BASELINES=1 cargo test -p gelv-ui --test text_draw    # 更新文本基线（需评审）
cargo test -p gelv-ui --test box_core             # Box 核心纯几何（10 个用例）
cargo test -p gelv-ui --test element              # 元素树基础：Element<M>/diagnostic/validate/From<Box>/From<Text>（纯 CPU，6 个用例）
cargo test -p gelv-ui --test elevation            # 抬升 16 个截图基线用例 + 纯几何用例
GELV_UPDATE_ELEVATION_BASELINES=1 cargo test -p gelv-ui --test elevation   # 更新抬升基线（需逐张审阅）
cargo test -p gelv-ui --test input_script           # 输入脚本探针
cargo test -p gelv-ui --test api_surface            # 导出/签名守卫（含 color / state 私有守卫）
cargo test -p gelv-ui --test compile_fail           # trybuild compile-fail + pass 样例
cargo test -p gelv-ui --test public_api             # 公开值类型与时钟
cargo test -p gelv-ui --test semantics --test semantics_snapshot   # 语义树模型与快照（纯 CPU）
cargo test -p gelv-ui --test text_input --test text_input_history --test text_input_ime --test text_input_properties   # 文本输入内核（纯逻辑）
cargo test -p gelv-ui --test color_blending         # 半透明状态层 sRGB source-over 像素探针（真实窗口）
cargo test -p gelv-ui --test metrics_scale          # 公开 UiScale 合成与 DPI/缩放重算 helper
cargo test -p gelv-ui --test motion                 # 动效运行时集成测试
cargo test -p gelv-ui --test image_source           # ImageSource/格式/首帧/密度/限制/预解码（后台解码）
cargo test -p gelv-ui --test image_runtime          # 内存缓存/LRU/固定/失败记录/合并/取消/事件（test-support 闸门）
cargo test -p gelv-ui --test image_geometry         # ImageState 与 Cover/Contain/Original 拟合几何
cargo test -p gelv-ui --test typography             # 字体目录/覆盖、emoji 路由与 Text 构建器（真实资产）
cargo test -p gelv-ui --test typography_layout      # mock shaper 断行/省略/对齐/基线/测量

# release 性能基线（会短暂弹窗）
pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1
```

PowerShell 里 `GELV_UPDATE_BASELINES` 用 `$env:GELV_UPDATE_BASELINES = 1` 设置。

## 13. 排版核心（`typography`，平台无关）

[typography.md](../../docs/design/liyunian-gelv/typography.md) §2–§6 的平台无关实现位于 `src/typography.rs`，公开为 `pub mod typography` 并根重导出 `Text` / `TextAlign` / `TextOverflow` / `TextRole` / `TextTone` / `WrapStrategy`（§10）。它不接触 GPUI 塑形/绘制，也不含任何底座类型；真实窗口里的排版渲染由适配层文本切片任务把 GPUI 接在下面的 `Shaper` 接口上。过程记录与决策见 [2026-12-26-typography-core.md](../../docs/notes/2026-12-26-typography-core.md)。

**字体目录与覆盖。** `FontCatalog::from_bundled_dir(assets/fonts)` 在启动阶段递归解析全部 `.ttf`（当前 13 个 / 7 族），用 ttf-parser 读取排版家族名（name ID 16 优先，回退 ID 1）、OS/2 字重、cmap 覆盖；不硬编码也不加入任何系统字体。每个 `FontFace` 记录来源（`FontSource::Bundled { file }` 相对路径或 `External`）、`FontCoverage`（合并码位区间）、是否带 COLR 彩色层、是否具备汉字覆盖、是否具备 keycap 所需的 GSUB 连字（无 VS16 中间项的 `base + U+20E3` 连字：Twemoji Mozilla 没有、Noto Emoji 有，对应 DirectWrite 下的实测行为）。`FontCatalogBuilder` 可从字节构建自定义目录（测试/启动阶段），重复族+字重、非法 sfnt、空目录/不可读目录都报 `TypographyError`。排版与测量只读目录，渲染期不读文件。

**选择与 emoji 呈现路由。** `segment_text` 用 unicode-segmentation 的扩展 grapheme cluster 切分，并以 Unicode 17.0 的 Emoji_Presentation 码位表（由官方 emoji-data.txt 生成，常量在源文件顶部）加规则判断 emoji 呈现：keycap、含 `U+FE0F`、含 `U+200D` 的 emoji 序列、肤色修饰符与默认 Emoji_Presentation 码点整体走 `font.emoji` 栈；`✓`、不带 VS16 的 `❤`、`⚠`、`☀` 等默认文字呈现仍走角色的 UI/Mono 栈。每个簇按 `FontStack` 顺序在打包族里找第一个覆盖它的族：中文簇只接受具备汉字覆盖的族（不把中文塞进 Inter/JetBrains Mono 碰运气），其余按逐簇 cmap 覆盖；emoji 簇要求该字体面覆盖整个簇（keycap 还要求 keycap 连字）。没有任何打包族覆盖时才落到 FontStack 里第一个不在目录中的族（Windows 系统族或末尾通用族），并写 `MissingGlyph` 诊断。字重按同族最近可用值匹配（请求 ≤500 并列取轻、>500 并列取重），替代写 `WeightSubstituted` 诊断；不启用合成粗体；emoji 运行的请求字重与实际字重都固定 400。`plan_text_runs` 返回可测试的 run plan（字节范围、文本、族名、实际/请求字重、字号/行高/字距、语义颜色 token、`RunKind::{Text,Emoji}`、是否打包/兜底）；`resolve_text_style` 按 `TextRole` 读真实 `type.*` 并只通过 `TextTone::color_token` 映射 `color.text.*`，页面没有任何裸颜色/裸字体入口。

**断行、测量、省略与对齐。** `layout_text(shaper, catalog, theme, &TextLayoutRequest)` 是纯逻辑算法：逐簇通过 `Shaper::shape` 取宽度/高度/基线，字距（`tracking`，可为负）由排版核心按每个簇加到推进宽度；换行用 unicode-linebreak 的 UAX #14 断点（CJK 收尾标点不落行首、起始标点不留行尾），`Word` 只在合法断点断行、不硬切长 URL/长数字，`Anywhere` 在每个 grapheme cluster 边界断行且绝不拆簇，`NoWrap` 只按保留的换行符分行；`preserve_newlines` 为 true 时换行是硬换行（空段成空行），false 时换行被丢弃并仅作为可选断点。`max_lines` 截断超出部分；`Clip` 不改显示文本（行可超预算，由调用方裁剪），`Ellipsis` 用真正的 U+2026 从行尾按簇退让、省略号计入行宽并在预算内放下（预算连省略号都放不下时该行清空并仍标记截断），超预算的行都会被省略号收尾；`max_lines` 丢行时末行追加省略号。行高取 `type.*` 的 `line_height`，行盒基线 = 半行距 + 最大基线（空行/短行用角色字体栈首个打包族的空串 strut 度量，避免基线跳动）；空文本是 0 行、0×0、首行基线 None。对齐偏移相对排版参考宽度：有 `max_width` 时等于它（`size.width` 也是它），没有时取最宽行宽；`size.height = 行数 × line_height`，`content_width` 是最宽行的实际宽度。

**`Text` 原语（typography.md §6）。** `Text::heading / title / body / bodystrong / label / caption / code(text)` 七个语义构造器，可调项只限 `tone(TextTone)`、`align(TextAlign)`、`wrap(WrapStrategy)`、`max_lines(usize)`、`overflow(TextOverflow)`；另提供只读 `content`/`role`、`request(max_width)`、`plan`、`layout`。没有字体族、字号、字重、行高、字距或裸颜色入口（`fail_text_raw_style.rs` 守住）。`Text::request` 从 wrap 推导 `preserve_newlines`：NoWrap 视为单行标签、不保留换行，Word/Anywhere 视为段落、保留硬换行。`Text::layout` 目前返回平台无关的 `TextLayout`；`Node::Text` 与真实绘制由适配层集成任务接入。

**与 gpui-scout 适配层的接口（集成余项）。** 适配层需要：1) 启动时用 `FontCatalog::from_bundled_dir` 或 `FontCatalogBuilder` 建目录（与 `adapter/fonts.rs` 的注册共用同一批 assets/fonts 文件）；2) 实现 `Shaper::shape(&mut self, &ShapeRequest) -> ShapeResult`：`ShapeRequest { text, family, weight, size_dp }` 是单个 grapheme cluster、空串（取 strut 度量）或省略号，`ShapeResult { width, height, baseline }` 里 `width` 是该 run 的字形推进宽度（不含字距；字距由排版核心按簇添加），`baseline` 是 run 顶到基线的距离，结果必须有限且 `width/height ≥ 0`，否则返回 `TypographyError::InvalidShape`；GPUI 侧按 `family/weight` 找到已注册字体并用真实塑形得到宽度与行盒，建议对同一 `(text, family, weight, size)` 缓存；3) 把 `TextLayout.lines[*].runs` 的 `family/weight/size/tracking/ellipsis` 映射成 GPUI `TextRun`/`Font` 并绘制，行偏移用 `offset_x/top/baseline`；`TypographyDiagnostic` 的 `WeightSubstituted` / `MissingGlyph` 在 debug 构建输出一次（发布构建静默）；4) 在 `contract`/`paint` 里补 `Node::Text` 分支与截图/几何基线，验证真实主题四 profile × 四缩放下长中文、长 URL、混排与 13 个 emoji 夹具（含 `1️⃣` 回退 Noto Emoji 单色与 `❤️` 走 Twemoji 彩色）。在真实 Shaper 接入前，`tests/typography_layout.rs` 用确定性 `MockShaper` 覆盖断行/省略/对齐/基线/测量；`tests/typography.rs` 用真实 assets/fonts 与真实 themes 覆盖字体目录、覆盖事实、emoji 路由与 Text 构建器。当前状态：算法与值层完成，GPUI 真实塑形与绘制未做。

## 14. 图像资源核心（`image`，平台无关）

[image-assets.md](../../docs/design/liyunian-gelv/image-assets.md) 的资源层实现位于 `src/image.rs`，公开为 `pub mod image`（`ImageSource` 暂不经根重导出，M5 `gelv_components` 可按契约重导出/包装）。它只处理来源、解码、缓存、状态与拟合几何，不接触 GPUI、不打开文件、不发网络请求、不写磁盘；`Image` 组件（M5 批 1）和适配层的纹理/节点绘制是后续接线。过程与决策记录见 [2026-12-27-image-core.md](../../docs/notes/2026-12-27-image-core.md)。

**来源与解码。** `ImageSource` 是不可变不透明句柄：稳定 id + version、按密度升序的变体（`from_bytes` 建 1x 编码变体，`with_variant` 追加密度变体，`from_decoded` 直接给已解码位图）、可选的声明逻辑尺寸（`with_logical_size`；未声明时逻辑尺寸 = 像素尺寸 / 变体密度）与 FNV-1a 64 位内容哈希（覆盖密度与字节或像素内容，用于清单/资源层去重）。格式只按内容魔数识别 PNG、JPEG、WebP 与 GIF，不看扩展名；解码在后台工作线程里用 `image` 0.25（仅启用 `png`/`jpeg`/`webp`/`gif` 特性）完成，GIF、APNG 与动画 WebP 的读取器只返回首帧，不播放动图。解码前检查编码字节上限并用 `image::Limits` 限制单边像素与内存分配，解码后再核对单边/总像素上限；不支持的格式（含 SVG）、损坏数据、超限与解码器 panic 都转成 error，不传播 panic、不长时间占住线程。结果是直通 alpha 的 sRGB RGBA8 位图（不预乘、不线性化、不随主题着色），`ImageRequestOptions::with_max_pixels` 只做等比缩小、不放大。默认限制：编码字节 64 MiB、单边 8192 像素、16,777,216 像素（0.25 版本 `ImageRuntimeConfig` 的常量与 builder 可调）。

**运行时、请求与缓存。** `ImageRuntime` 是每窗口私有的资源运行时：默认 2 个工作线程从共享队列取任务，完成结果经通道回到 UI 线程的 `poll`（非阻塞）或 `poll_wait(timeout)`；`mount` / `unmount` / `set_source` / `set_request_options` / `set_visible` 在 UI 线程调用。请求键是来源 id/version + 所选变体的内容哈希 + 密度（`to_bits`）+ 最大目标像素；同键并发请求共用一次解码并按句柄引用计数，取消其中一个只解除它的订阅，最后一个取消时置取消标记（排队任务跳过、进行中任务的结果被丢弃）。每个句柄每个请求最多交付一次 `ImageEvent::{Load, Error}`：缓存命中时挂载即 `Loaded` 并排入一次 `Load`（不出现 `Loading` 占位帧），`Loaded` 的普通重渲染不再发事件，来源/选项切换是新的请求；来源切换、隐藏、卸载都会取消旧请求，陈旧的成功或失败既不应用也不写入失败记录。缓存以请求键为条目、按已解码字节上限（默认 32 MiB）做 LRU，显示中的 `Loaded` 句柄持有的条目 `pins > 0` 不参与淘汰（暂时超预算也不淘汰，释放固定后立即回收）；失败按来源 id/version 记录在独立集合里，同一身份再次请求直接 `Error` 不再解码，新 id 或新 version 会重新尝试，`clear_failures` 清空记录，`clear_cache` 只清未固定条目，`clear` 同时清两者；缓存不写磁盘、不跨窗口共享（两个 `ImageRuntime` 互不可见）。运行时在 `Drop` 时通知工作线程退出并 join；没有全局可变状态。

**状态与几何。** `ImageState` 为 `Empty` / `Loading` / `Loaded` / `Error`（`set_source(None)` 回到 `Empty`；`Image` 不可聚焦、没有交互状态，由组件层保证）。`fit_image(fit, box_size, intrinsic)` 返回内容矩形（dp，相对 Image 盒子左上角）：Cover 填满盒子、保持比例、可能超出盒子（由绘制层裁剪到盒子与圆角）；Contain 完整放入并居中、保持比例；Original 在 Contain 基础上不放大超过固有尺寸。盒子由调用方在像素就绪前确定（布局规则、清单/缓存元数据或回退纵横比），`fit_image` 不读取解码状态，Loading → Loaded → Error → Empty 的切换不改变盒子与拟合输入。加载占位表面、失败图标/“无法加载图片”文案、alt 与无障碍语义、圆角裁剪与纹理绘制由后续 `Image` 组件/语义层/适配层实现；本模块只给状态、元数据、位图与几何。

**测试。** `tests/image_source.rs` 覆盖按内容解码 PNG/JPEG/WebP/GIF、透明 sRGB 直通保留、首帧（GIF/APNG/动画 WebP，含 Pillow 生成的首帧红/次帧蓝夹具）、声明逻辑尺寸与密度变体选择、最大目标像素等比缩小、坏/超限/未知格式拒绝、预解码来源与事件一次；`tests/image_runtime.rs` 在 `test-support` 的 `ImageDecodeGate` 上覆盖缓存命中不闪 Loading、LRU 淘汰未固定条目、显示固定、失败记录按 id/version、同键合并与独立取消、陈旧结果不落地、隐藏/卸载取消与 UI 不阻塞、窗口隔离、清空接口与事件至多一次；`tests/image_geometry.rs` 覆盖三种适合模式的约束变化与状态不改变盒子；`src/image.rs` 的单元测试覆盖格式魔数、来源校验/哈希、密度排序与重复拒绝、请求选项/位图校验与拟合几何。

**余项。** 受限静态 SVG 子集（安全解析/栅格化、拒绝脚本/外链/事件/动画/foreignObject/滤镜/外部字体）是下一步单列任务，本模块当前把 SVG 作为不支持格式进入 error；`Image` 组件（M5 批 1）、适配层 `Node::Image`/纹理绘制、alt/错误占位与语义规则也留给对应任务；混合与颜色约定沿用 color-surfaces §2 的 sRGB source-over。
