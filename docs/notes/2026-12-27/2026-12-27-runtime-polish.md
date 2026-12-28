# 运行时收尾记录（m4-runtime-polish，2026-12-27）

任务：task-86（m4-runtime-polish，Timeline tree=tree-d6410adbbe657be9），分支 `task/m4-runtime-polish`，worktree `D:/Project/Liyunian-worktrees/m4-runtime-polish`，从 `integrate` `62ae425` 切出。写作用域：`gelv/ui/src/adapter/view.rs`、`adapter/view_session.rs`、`adapter/scroll.rs`（测试字面量）、`src/runtime.rs`、`src/runtime_scroll.rs`、`src/testing.rs`、`src/typography.rs`、`src/element.rs`、`tests/typography.rs`、新增 `tests/runtime_polish.rs`、`gelv/ui/README.md`、本记录。未触碰 `docs/roadmap.md`/`docs/todo.md`/`AGENTS.md`。

## 1. PointerStyle → 系统光标

- `adapter/view.rs` 新增 `ViewRoot::cursor_style(&self) -> CursorStyle`：读取 `RuntimeCore::pointer_model().pointer_style()`（滚动条拖动中 `scroll_drag_active()` 强制 `Drag`）并映射。
- `cursor_style_for(PointerStyle) -> CursorStyle`：`Clickable → PointingHand`、`TextInput → IBeam`、`Drag → ClosedHand`、`Default | Disabled → Arrow`。禁用目标不接收指针并回默认箭头；`PointerStyle` 的五个角色不扩为系统级“禁止”光标（契约只区分默认/可点击/文本/拖动/禁用）。
- 应用方式（第一次实现踩坑后修正）：GPUI 0.3.0 的 `Window::set_window_cursor_style` 带 `debug_assert_paint()`，**只能在绘制期调用**；最初在事件回调与窗口激活回调里直接调用，真实窗口测试在 `window.rs:4949` panic「this method can only be called during paint」。改为：`render` 计算 `cursor_style`，由 `render` 末尾整窗 `canvas` 的绘制回调调用 `window.set_window_cursor_style(cursor_style)`（整窗生效并优先于元素级 `set_cursor_style`）；鼠标按下/释放/移动/离窗和 `observe_window_activation` 只更新指针模型并按需 `cx.notify()`，下一帧渲染重算光标（失焦清指针后自然回 `Arrow`）。
- 单测：`adapter/view.rs` `#[cfg(test)] mod cursor_tests::pointer_style_maps_to_system_cursor` 断言五种映射；真实窗口 `tests/runtime_polish.rs` 覆盖渲染与绘制路径（悬停/按下/释放/光标样式重算不 panic）。
- 限制：GPUI 0.3.0 无光标样式 getter，真实窗口系统光标样式无法在测试里读回；真实光标样式只由代码路径、映射单测与真实窗口渲染路径保证（记录为 GPUI 限制）。

## 2. ReducedMotion::Full 定时帧

- 既有机制：`RuntimeCore::next_deadline(now)` 取活动状态层过渡、滚动区域、浮层接线截止时间的较早者；`ViewRoot::render` 仅当 `deadline > now` 才 `schedule_deadline(deadline, timer_generation, cx)`（避免等于/早于当前注入时刻的截止时间与滚动条淡出形成自重绘循环）；`schedule_deadline` 按注入时钟以 ≤8ms 步长轮询，到点 `refresh_windows`，任务随渲染代次失效。
- 新增真实窗口测试 `tests/runtime_polish.rs::runtime_polish_full_motion_timed_frames_geometry_kinds_and_focus_ring_clip`（`ReducedMotion::Full`，`ManualClock`）：
  - 悬停当刻像素 = `bg.surface`（状态层权重 0，过渡等注入时钟推进）；`advance_clock(30ms)` 后捕获得到介于 `bg.surface` 与 `state.hover` 叠画之间的中间帧（不等于两端；逐通道位于两端之间）；`advance_clock(1000ms)` 后到达 `state.hover` 叠画终值（容差 3，与 `runtime_interaction` 同一 `blend` 公式）；
  - 过渡静止后再 `advance_clock(400ms)` 像素不变（空闲不请求新帧、无自重绘循环）；
  - 按下 30ms 中间帧离开悬停终值；按下终值 = `state.pressed` 叠画（覆盖 hover）；释放激活 `Msg::Inc` 一次→`update`→重建→回到悬停终值。
- `Reduced` 下即时：`StateLayer` 运行器在 `Reduced` 时权重直接落到目标；既有 `tests/runtime_interaction.rs`（`ReducedMotion::Reduced`：悬停/按下当帧即终值、状态层叠画颜色）与 `tests/overlays_wiring_reduced.rs`（浮层进退场/延迟即时）覆盖。

## 3. Text::max_lines(0)

- 契约：`docs/notes/2026-12-26/2026-12-26-component-api-contract.md` 错误表 `Text::max_lines(0) → 静态校验 → 「Text 的 max_lines 必须 ≥ 1」`；typography.md §6。
- `src/typography.rs`：`Text::max_lines` 不再夹取（`self.max_lines = Some(lines)`，doc 写明 0 非法）；新增 `pub(crate) fn raw_max_lines(&self) -> Option<usize>`；`Text::request` 使用 `self.max_lines.map(|lines| lines.max(1))`（直接 `request`/`layout` 对 0 按 1 行处理，非法值不进入行截断算法）。`TextLayoutRequest::max_lines` setter 保持夹 1（防非法值直接进入排版）。
- `src/element.rs`：`impl ElementNode for TextNode` 增加 `diagnostic()`：`raw_max_lines() == Some(0)` 时返回 `Text 的 max_lines 必须 ≥ 1`。`Element::validate()` 逐节点收集诊断（与既有诊断同路径）。
- 测试：`tests/typography.rs::text_max_lines_zero_is_static_diagnostic_but_request_clamps`（`Element::validate()` 返回 Err 且 `message() == "Text 的 max_lines 必须 ≥ 1"`；`request(None).max_lines == Some(1)`；`max_lines(1)` 校验通过）。
- 既有 `tests/typography.rs` 中 `max_lines(0)` 经 `request` 夹到 1 的断言仍成立。README §10 API 细节已改述；历史过程记录（typography-integration、fixtures 等）保持历史措辞不改。

## 4. ViewGeometry 覆盖补全

- 现状：`ViewGeometry { nodes, overlays }`，节点类别 `Box/Text/Divider`；浮层内容元素几何已由 `overlays()` 报告（`overlays_wiring_content_media::content_icons_images_scroll_and_geometry_readback` 已断言内容内图像 `/3/0/1`、坏图 `/3/0/2`、图标/Pressable 内容 `/3/0/0/2/c`、滚动区域 `/3/0/3` 等路径）；Text 叶已为 `Text` 类别（`view_geometry_layout`/`view_geometry_interaction`/`fixtures_app_layout`）。
- 本次：
  - `runtime.rs` `GeometryNodeKind` 增 `Image`/`Icon`/`Scroll`；`geometry_element` 新增 `image`（`ImageView` 叶）、`icon-glyph`（`IconGlyph`）、`scroll`（`ScrollArea` 占位盒，按 laid 子项 0 递归内容子树，与 `ScrollMount`/`box_path + [0]` 同一约定）分支。
  - `testing.rs` `ViewNodeKind` 增 `Image`/`Icon`/`Scroll`（`#[non_exhaustive]`，与文档「后续节点类别追加」一致）；`ViewNodeGeometry::to_json` kind 字面量同步（`image`/`icon`/`scroll`）。
  - 滚动条几何（新增能力）：`runtime_scroll.rs::ScrollBarLayer` 增 `key: String`（所属滚动区域身份键，`resolve_scroll_frames` 取 `ScrollMount.key`，`content_scroll_bars` 平移时复制，`adapter/scroll.rs` 测试字面量补 `String::new()`）；`testing.rs` 新增公开 `ViewScrollbarGeometry { path, area, orientation, track, thumb, clip_rect, visible, opacity }`；`ViewGeometry` 增 `scrollbars: Vec<ViewScrollbarGeometry>` 与 `scrollbars()`/`scrollbar(path)`；`to_json` 增 `scrollbars` 数组；`adapter/view_session.rs` 捕获时从 `FrameScene.scroll_bars` 按 `layer.bars()`（纵向在前、横向在后）生成条目，路径 `<area>#scrollbar-v|h`；浮层内容内滚动条（键以 `overlay:` 开头）不进入该列表。
- 测试（`tests/runtime_polish.rs`，Geometry 场景）：`Text` 叶（带基线）、`Icon`（`/1/0`）、`Image`（`/2`）、`Scroll` 占位盒（`/3`）、滚动内容 VStack（`/3/0`）高度超过视口、四行内容各带被滚动视口约束的 `effective_clip`、纵向滚动条 `/3#scrollbar-v`（`area=/3`、`Vertical`、`visible`、`opacity=1`、轨道在视口内、thumb 在轨道内）、无横向条目（`/3#scrollbar-h` 为 `None`）、Pressable（`/4`）与内容（`/4/c`）、JSON 中 `image`/`icon`/`scroll` 类别与 `scrollbars` 条目；Popup 打开后 `overlays()` 含宿主 `root/5` 与内容元素几何（`/5/...`）。

## 5. 审计项

- **hover 离开窗口**（修复）：`adapter/view.rs` 根 `div` 新增 `.on_mouse_exit(cx.listener(Self::on_mouse_exit))`；`on_mouse_exit` 调 `RuntimeCore::handle_pointer_leave()`（此前为 `#[allow(dead_code)]` 未接线）：清 hover（`PointerEvent::Leave`）、浮层悬停、滚动条/Toast 悬停与拖动（`scroll_blur`），有变化才 `cx.notify()`（光标随下一帧渲染重算）。`PointerModel::Leave` 只清 hover，按下/捕获保持；`WindowBlur` 才取消事务。
- **WindowBlur 指针清理**：`observe_window_activation` → `handle_window_activation(false)` 已调 `handle_window_blur`（清 hover/pressed/capture、toast 悬停/按下、滚动条拖动、文本输入拖动、split 拖拽；`reconcile_layers`/标记脏；不产生消息），再回 `Arrow` 光标。CPU 单测 `pointer_model_hover_change_requests_frame_and_blur_is_harmless`。
- **焦点环裁剪**：焦点环由窗口级层（根 `div` 直接 `children(paint_focus_ring)`）绘制，不被内容 `clip(true)` 裁剪。新增 Ring 场景：96×48 按钮包进同尺寸 `clip(true)` Frame（`/1/1/0` 的 `effective_clip` 贴合按钮盒），Tab 聚焦后容器外 (93,120)dp 像素为 `focus.ring` 色、按钮内部保持 `bg.surface`。
- **按需重绘/schedule_deadline 边界**：只预约未来截止（既有实现，`runtime_polish` 用空闲推进像素不变断言佐证）；`next_deadline` 统一取较早者。
- **出窗指针捕获**：`PointerModel` 在 `Leave` 下保留按下/捕获；滚动条拖动出窗追踪归滚动收尾（theme-font 滚动 (b)），本批次保持 `handle_pointer_leave` 调用 `scroll_blur` 的接口不变。
- **Tab 顺序/阅读顺序**：写入 README §24 审计项（Tab 停靠点按挂载登记顺序/元素先序；SplitPane 分隔条在窗格后；Adaptive 只选方案；FocusScope roving/trap；disabled/loading 不进入 Tab；屏幕阅读器阅读顺序 = 语义树先序）。

## 6. 测试与检查结果

（见提交/合并回报与下方「检查结果」；以实际输出为准，不以包装器退出码为唯一依据。）

- `cargo fmt --all -- --check`；
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`（-j 4）；
- `cargo test -p gelv-ui --test runtime_polish`（新增真实窗口测试）；
- `cargo test -p gelv-ui --test typography`（max_lines 诊断）；
- 既有相关测试：`runtime_interaction`、`runtime_layout`、`view_geometry_layout`、`view_geometry_interaction`、`overlays_wiring_content_media`、`scroll_wiring` 等（合并前按基本检查要求只跑便宜定向测试，全量由 lead 闸门统一验证）。

## 7. 未完成 / 限制

- 真实窗口系统光标样式无法读回（GPUI 0.3.0 无 getter）：映射由单测覆盖，真实窗口仅保证调用路径。
- 浮层内容内滚动条几何未进入 `ViewGeometry::scrollbars()`（内容内滚动条按 `overlay:` 键区分；仍由 `overlays()` 报告滚动区域元素几何与绘制层负责）；如需读回可后续在 `ViewOverlayGeometry` 或独立列表扩展。
- 真实窗口鼠标离窗事件无法由 `InputScript` 派发（InputStep 无 MouseExit）：`on_mouse_exit` 的适配层接线由代码审查 + CPU 层 `handle_pointer_leave` 单测覆盖。
- 滚动条拖动出窗追踪属于滚动收尾（theme-font 滚动 (b)），本批次未改 `scroll_blur`/`handle_pointer_leave` 的滚动语义。
