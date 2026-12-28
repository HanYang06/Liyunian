# 浮层内容收尾二记录（m4-overlay-followup：内容内 TextInput / Image / IconGlyph / ScrollArea、Toast 视觉、内容几何读回）

- 日期：2026-12-27；任务板 task-73（tree-d6410adbbe657be9 / m4-overlay-followup）；owner iced-scout。
- 分支 / worktree：`task/m4-overlay-followup`（`D:/Project/Liyunian-worktrees/m4-overlay-followup`），从 integrate `ebf5493` 切出。
- 写作用域：`gelv/ui/src/runtime.rs`、`runtime_scroll.rs`、`adapter/view.rs`、`adapter/overlays.rs`、`adapter/image.rs`、`adapter/view_session.rs`、`testing.rs`（文档注释）、新增 tests/overlays_wiring_content_{text,media,toast_visual}.rs、README §17/§22、本记录。未改公开 API 签名/结构字段（`ViewOverlayGeometry` / `ViewGeometry` 形状不变，仅填充已有 `overlays` 列表并更新注释）；未改 components、root manifest、AGENTS/roadmap/todo。
- 与并行任务边界：runtime-uia（m4-uia-overlay）负责语义树/UIA 侧浮层内容映射与消费；text-followup 负责 TextInput 语义消费/SetValue/组件壳。本任务只做运行时 lowering/布局/绘制/输入/消息与 Toast 视觉以及语义记录产出，不改 `runtime_semantics`/`semantics_runtime` 结构与算法。

## 1. 交付

### 1.1 内容内 IconGlyph
- `layout_overlay_contents` 在内容 lowering 后按 `icon_start` 取出本轮图标记录，用 `translate_path_overlay` 在内容 laid 树内解析 laid 路径 → 最终 border box / 有效裁剪 ∩ 内容内矩形（`inner_bounds = (0,0,inner_size)`）/ tone 颜色（`color.text.*`，随内容闭包重求值后的 tone）。
- `IconPaintItem` 增加 `key`（基础树元素路径或 `overlay:<key>/...` 前缀键）；`OverlayContentScene.icons` 随内容场景在适配层 `paint_overlay_content_scene` 的状态层之后、文本之前矢量重画（内容局部坐标，在内容内边距平移后的内层 div 内，裁剪为内容局部矩形）。
- 信息性图标语义记录（`RuntimeCore::icon_semantic_records()`）：键带 `overlay:<key>/...` 前缀、`box_path`/`laid_path` 相对内容 laid 树、`rect` 为内容局部 border box、`Role::Image` + 名称 + 附着属性；装饰性不进记录。语义树/几何映射由 runtime-uia 消费（见 §2 约定）。

### 1.2 内容内 Image / ImageView
- 内容 lowering 收集的 `ImageLeafRecord` 按 `image_start` 取出，内容 laid 树翻译 laid 路径 → 内容局部 border box 与裁剪（有效裁剪 ∩ 内容内矩形），存入 `OverlayContentBuild.images` / `OverlayContentScene.image_keys`。
- 布局帧在宿主已定位（Opening/Open/Closing）时把局部图像叶按「宿主窗口矩形 + 表面内边距」换算为窗口坐标，追加进 `RuntimeCore.image_items`（`FrameImageItem` 键 = `overlay:<key>/...`）；适配层 `sync_layout_images` 用同一 `ImageStage` 按身份键对账/解码/轮询，`on_load`/`on_error` 消息经 `MessageQueue` 入队，重建/空闲不重复回调。
- 绘制：基础层 `ImageStage::paint_filtered(|key| !key.starts_with("overlay:"))` 不画内容图像；`paint_overlay_layer` 在对应内容条目里用该内容的精确 `image_keys` 集合调用 `paint_filtered`，按浮层层序绘制（窗口坐标；裁剪已与内容内矩形相交），并在其后绘制该内容图像项的 Error 占位 chrome（`ImageErrorItem` 新增 `key`，基础层过滤掉 overlay 前缀项，内容层按内容键集合过滤；短文案复用 `render_text_scene`）。
- 限制：宿主尚未定位的首帧不挂载内容图像（下一帧宿主定位后挂上；浮层打开已预约下一帧）；图像裁剪到内容内区（不越出表面内边距）；内容图像叶不参与命中/焦点（与基础树同一语义）。

### 1.3 内容内 TextInput / TextInputState
- `lower_text_input` 身份键随 `target_prefix` 前缀（`overlay:<key>/...`）；sighting 增 `order`（交互 lowering 顺序号，Pressable 目标共用 `MountState::lower_order`）。
- `resolve_text_inputs(laid, overlay_builds)` 合并基础树与内容文本输入进行一次 `TextInputRuntime::sync`（owner 按缓冲区身份跨重建稳定；基础树在前、内容在后）；内容输入仅在浮层内容 live（声明 open 或宿主 Opening/Open）时解析；`ActiveTextInput` 增 `tree: Option<OverlayKey>` 与 `order`，内容输入的 `origin/clip` 为内容 laid 树局部坐标。
- 窗口几何：`text_input_window_origin` 按宿主窗口矩形 + 表面内边距 + 内容局部原点换算；`focused_text_input()` 返回窗口坐标 origin（IME 候选框/bounds_for_range/光标几何沿用同一快照）；指针按下/拖动经 `text_input_point`（窗口坐标 → 内容坐标）走同一 `pointer_down/pointer_move` 路径。
- 命中：内容 `hit_targets` 加入 `text_input_pointer_id(overlay:<key>/...)`；`pointer_hit_at` 在内容 laid 树前缀命中里先识别文本输入（禁用返回 `PointerHit::disabled`，否则 `PointerStyle::TextInput`）；适配层 `on_mouse_down` 的 Overlay 分支改走 `with_text_input` + `handle_pointer_with`（与基础树同路径），点击聚焦/定位光标/Shift 扩展/只读/禁用均复用既有文本输入运行时。
- 场景/绘制：`OverlayContentScene.text_inputs` 为内容局部 `TextInputPlacement`；`paint_overlay_content_scene` 把内容静态文本项与输入场景项合并 `render_text_scene`，选区色带在文本之下、光标/组字下划线在文本之上（`paint_bands`，裁剪为每项 `clip` 的物理像素矩形）；占位/禁用色/多行/镜像/组字显示复用 `text_input_scene_item`/`text_input_bands`。
- 焦点：内容文本输入作为真实焦点目标注册（`FocusRole::TextInput`，随 `place.scope` 归属 `overlay:<key>` 或其内容 FocusScope）；`overlay_focus_hint.initial` 取内容里 lowering 顺序最靠前的可聚焦项（Pressable 与文本输入比较 `order`）；Tab 顺序仍是 Pressable 目标先、文本输入后（与基础树同一注册约定，Modal trap 内循环包含内容文本输入）。`on_change`/`on_submit`/`on_focus`/`on_blur` 经既有文本输入消息分发；重建保持句柄/文本/焦点。
- 语义记录：`semantic_records()` 中内容文本输入键带 `overlay:<key>/...`、`box_path`/`laid_path` 相对内容树、`rect: None`（不按基础 laid 树误配几何）；映射进语义树由 runtime-uia 完成。

### 1.4 内容内 ScrollArea（真正支持）与 SplitPane
- 取消内容内 ScrollArea 报错：滚动 lowering 分支允许 `overlay_key.is_some()`，`ScrollMount` 增 `key`（元素身份键，`with_key`）供几何读回；内容 lowering 记录挂载点，`layout_overlay_contents` 按 `scroll_start` 取出并按内容 laid 树调用泛化的 `resolve_scroll_frames(..., tree: Option<&OverlayKey>, ...)`（`translate_path_in`）得到内容局部滚动帧/滚动条层。
- 布局帧在宿主已定位时把局部滚动帧按「宿主矩形 + 内边距」平移为窗口坐标（`shift_scroll_frame`/`shift_scroll_geometry`，视口/边框/滚动条 track+thumb 平移，内容尺寸/偏移不变；`visible_rect` 同步平移），追加到 `self.scroll_frames`（排在基础树之后 → 滚轮/指针链最内层优先）并追加对齐的 `self.scroll_mounts`（`on_scroll` 消息模板对应）；`scroll.sync_areas` 重新同步。内容 scroll `on_scroll` 消息经既有 `take_scroll_messages` 入队。
- 适配层：内容场景带窗口坐标 `OverlayContentScene.scroll_bars`，`paint_overlay_layer` 在内容/图像之后、焦点环之前用 `adapter::scroll::paint_scroll_bar_layers` 绘制；`on_mouse_down` Overlay 分支先尝试 `scroll_pointer_down`（内容滚动条 thumb 拖动/轨道按页），`on_mouse_move`/`on_mouse_up` 的滚动拖动与 hover 分支与基础树共用（`scroll_hover` 已在 else 分支统一调用）；滚轮经 `on_scroll → scroll_wheel` 按指针下滚动链消费。
- 限制：`SplitPane` 内容内仍返回可读 `UiError`（「浮层内容内暂不支持 SplitPane（身份路径 …）；分栏先放在基础树，后续再接内容内交互」）。ScrollArea 内容里的滚动区域焦点目标（`scroll:<handle>`）沿用全局注册（无 scope/parent），不进 Modal trap 的 Tab 循环；滚轮/滚动条拖动仍可用。内容 `ScrollArea` 内的 Pressable/Text/Image/Icon 经同一 lowering 管线可用；嵌套滚动链按预序（基础树滚动帧在前、内容帧在后）。程序化滚动偏移变更在下一帧 `sync_areas` 观察；内容滚动区在宿主未定位的首帧不注册帧。

### 1.5 Toast 动作/关闭按钮视觉
- 运行时跟踪 `toast_hover`/`toast_pressed: Option<ToastHit>`：`handle_overlay_pointer_move` 按 `toast_hit(point)` 记录按钮悬停（Surface/离开清除 pressed），`handle_overlay_pointer_down` 记录按下按钮与悬停，`handle_overlay_pointer_up`（适配层 on_mouse_up 调用）清除 pressed，`handle_window_blur`/`handle_pointer_leave` 清除；`toast_paint_state(info) -> ToastPaintState { action/close: Option<ToastButtonState { hovered, pressed, focused, focus_visible }> }`（focus 取 `FocusModel::focused`，`focus_visible` 取 `FocusModel::focus_visible`）。
- 适配层：`OverlayPaintKind::Toast { info, state }`；`paint_toast` 在表面之上、文本之下绘制按钮 hover/pressed 状态层背景（`state_layer::paint_state(StateWeights{hover,pressed}, StateSurface::Neutral(tokens::BG_OVERLAY), TEXT_PRIMARY)`，圆角 `radius.2`）；`paint_overlay_layer` 在 Toast 元素之后用 `toast_focus_ring` 生成窗口级 `FocusRingPaint`（`BORDER_2` 宽、`SPACE_1` 间隔、`radius.2`，窗口坐标 = Toast 矩形 + 按钮局部矩形）并 `paint_focus_ring` 追加。焦点暂停计时仍由既有 `sync_toast_focus_targets`/`set_toast_focused` 管（未改动）。
- 说明：按钮状态层为二值（hover/pressed 0/1，无过渡动画）；按下即激活（动作/关闭在按下时生效，退场中仍有 pressed 状态可绘制）；Enter/Space/Esc 键盘路径不变。

### 1.6 ViewGeometry.overlays 内容元素几何读回
- `OverlayContentScene.geometry: Vec<(String /* 元素树身份路径 */, Rect /* 内容局部 border box */)>`：内容根（如 `/3/1` 或 Modal 的 `/3/0`）、活动 Pressable 目标、活动作用域、活动文本输入、内容图标（`IconPaintItem.key`）、内容图像（`OverlayContentImage.key`）、内容文本（`live_text_keys`）、内容 ScrollArea（`ScrollMount.key` + 视口矩形）；路径规则与 `runtime_semantics` 的 origin 一致：浮层元素路径 = `root` 前缀去掉后的元素树路径（`root/3` → `/3`），内容子项下标 Popup=1、Modal=0，再拼内容内访问路径（`/0`、`/c` 等）。
- 捕获 `ViewCapture.geometry.overlays()` 在现有宿主条目（`root/3` 等）与 Toast 条目之后追加内容元素几何（仅宿主 Opening/Open/Closing 时；窗口 dp = 宿主窗口矩形 + 表面内边距 + 内容局部矩形）。`ViewOverlayGeometry`/`ViewGeometry` 公开形状不变，仅更新公开文档注释（testing.rs）；`to_json` 自动包含这些条目。关闭/退场后不残留。

## 2. 与 runtime-uia（m4-uia-overlay）的接口约定

- 结构不改：`SemanticRecord` / `IconSemanticRecord` / `OverlayVisibility` / `ToastAnnouncement` 字段与语义树构建算法均未改；本任务只新增记录内容与几何读回。
- 键约定：语义记录键带 `overlay:<key>/` 前缀（`<key>` 是浮层声明键，如 `root/3`；内容内元素为 `overlay:root/3/<内容内访问路径>`，根为 `overlay:root/3/`）；`box_path`/`laid_path` 相对该浮层内容 laid 树；元素树 origin 映射为：`<浮层元素路径>/<内容子项下标：Popup=1、Modal=0>/<内容内访问路径>`（例：Modal 键 `root/3` 内容内路径 `/0/0` → `/3/0/0/0`；内容根 `/3/0`）。嵌套浮层键已按元素树子项下标构造，同一规则递归成立。
- 几何约定：`IconSemanticRecord.rect` 与 `OverlayContentScene.geometry` 的矩形是内容局部坐标（窗口坐标 = 宿主 `host().info(key).position.rect` + surface padding `space.4` + 局部矩形）；`semantic_records()` 的 overlay 文本/文本输入/图像/目标/作用域记录 `rect` 为 `None`（避免误配基础树），需要窗口几何时用 `ViewGeometry::overlays()` 的内容元素矩形或 `OverlayContentScene.geometry`（+宿主矩形）换算。runtime-uia 可自行按上述 origin 约定映射并填语义树 bounds/focus/state；本任务未改语义树消费端，相关端到端断言留给 m4-uia-overlay。
- 内容图像语义记录：`semantic_records()` 含 `overlay:<key>/...` 的 `Image` 记录（alt/装饰性、attrs），`rect: None`、`box_path` 空、`laid_path: None`（待语义侧按前缀映射）；信息性图标记录见 §1.1。
- 浮层/Toast 语义可见性、公告、Tooltip description 仍由 runtime-uia 消费 `overlay_visibility()`/`overlay_announcements()`；本任务未改这些接口。

## 3. 测试与验收（本轮实际执行）

- CPU：`cargo test -p gelv-ui --lib -j 4` → 333 passed，其中新增 `runtime::tests::overlay_content_cpu_resolves_media_input_scroll_geometry_and_semantics`：Modal 内容内 TextInput/IconGlyph/ImageView/ScrollArea 打开（手动按适配层顺序 sync/position/complete_open）后验证：内容场景（文本输入/图标/图像键/滚动条层）、内容内图标 tone 与语义记录（overlay 前缀 + 相对 laid 路径）、内容几何（`/0/0` 内容根、`/0/0/1` 图标路径）、命中映射含文本输入指针目标、初始焦点 = lowering 顺序首个可聚焦项（文本输入）、窗口坐标（宿主 + 内边距 + 局部）与聚焦快照一致、点击内容输入命中 TextInput 并键入产生 on_change → update 记录、内容图像 Stage 项窗口坐标、内容滚动帧并入全局且滚轮更新共享 `ScrollState`、语义记录 overlay 前缀与几何不误配。
- 真实窗口（每个一次，`-j 4 --test-threads=1`，单测通过）：
  - `tests/overlays_wiring_content_text.rs`：Modal 内容文本输入初始聚焦/on_focus；键入 a/b → 文本与两次 on_change；Enter 单行 on_submit；Tab 离开 on_blur 并激活内容确认按钮（重建后文本保留）；Shift+Tab 回输入并继续键入；指针点击内容输入聚焦后键入；Tab 到按钮后 Esc 唯一关闭/退场后无浮层残留/文本保留；`ViewGeometry::overlays` 内容元素几何路径 `/3/0/0/0`、`/3/0/1` 落在 Modal 矩形内。
  - `tests/overlays_wiring_content_media.rs`：内容图标像素（Info=primary、Check=danger）；Pressable 闭包 tone 随 hover 变 danger（真实 hover 重试循环）；ImageView 加载纯色像素与 on_load、坏图 Error 占位与 on_error、各一次且空闲重建不重复；内容 ScrollArea 滚轮 24dp 偏移与几何读回；所有内容元素几何在 Modal 矩形内；Esc 关闭后 overlay 列表清空。
  - `tests/overlays_wiring_content_toast_visual.rs`：Toast 静止按钮背景 = overlay 表面；悬停动作按钮/关闭按钮出现 `color.bg.overlay + color.state.hover` 叠层（非悬停按钮恢复表面色）；移出清除；Tab 到动作按钮/关闭按钮焦点环像素（窗口级 FOCUS_RING）、焦点移动时旧环消失、焦点环不改变静止背景；Tab 不激活、Enter 关闭仍 Removed(Dismissed)。
- 既有浮层测试未在本轮重跑（资源治理：不跑真实窗口全量）；原有 `overlays_wiring_content*` / `overlays_wiring*` 由 lead 统一验证复跑。
- 基本检查：`cargo fmt --all -- --check`、`cargo clippy -p gelv-ui --all-targets --all-features --locked -j 4 -- -D warnings` 通过（本轮）。

## 4. 已知限制与遗留

1. 内容内 `SplitPane` 仍返回可读 `UiError`（见 §1.4）；内容内 ScrollArea 的 `scroll:<handle>` 焦点目标无 scope/parent，不进 Modal trap 的 Tab 循环（滚轮/滚动条拖动/on_scroll 可用）；内容 ScrollArea 的程序化偏移/动画在下一帧观察。
2. 内容内文本输入/图像/图标/滚动条只在其浮层内容 live（声明 open 或宿主 Opening/Open）时激活/解析；Closing 不再交互（内容图像在 Closing 仍随宿主矩形绘制，随宿主移除卸载）；宿主未定位的首帧内容图像/滚动帧不挂载（下一帧挂上）。
3. 内容图像/图标/文本裁剪与内容内矩形相交（不越出表面内边距）；内容内 `Adaptive` 文本对齐/隐藏仍沿用既有内容限制（语义侧 hidden_origins 不含内容）。
4. 语义树/UIA 侧的 overlay 记录映射（文本/图像/图标/文本输入/目标/作用域/公告）不在本任务范围（runtime-uia m4-uia-overlay）；本任务已按 §2 产出键/相对路径/局部几何与 ViewGeometry 内容窗口几何。
5. Toast 按钮状态层为二值 hover/pressed（无状态过渡动画）；pressed 在按下即激活后仅退场期间可见；Toast 按钮无 disabled/loading 态。
6. `ViewGeometry::overlays` 的内容几何仅在浮层 Opening/Open/Closing 且宿主已定位时出现；内容几何只覆盖 §1.6 所列元素（非全部 Box/布局节点）；内容根/布局节点的通用 ViewNode 读回未扩展进 `ViewGeometry.nodes`。
7. `ImageStage` 对内容图像的 Error chrome 只绘制图标/可选短文案（沿用既有 error 几何）；内容内 TextInput 的可访问语义由 `semantic_records` 产出，语义树侧消费待 runtime-uia。
