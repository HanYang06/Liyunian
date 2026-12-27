# 2026-12-27 滚动接线（A 部分：滚动条绘制辅助 + 运行时协议）过程记录

## 任务与范围

- 任务：m4-scroll-wiring（task-55），分支 `task/m4-scroll-wiring`，worktree `D:/Project/Liyunian-worktrees/m4-scroll-wiring`，从 main `1a17dd6` 切出（含 ScrollArea/ScrollNode/scroll_wiring、overlays-model、runtime 最小闭环 + 布局接入）。
- 交付分两部分：**A（本记录）** 新文件 `src/adapter/scroll.rs`（滚动条 overlay 与视口裁剪绘制辅助）与 `src/runtime_scroll.rs`（crate 私有运行时协议）+ `scroll.rs`/`scroll_wiring.rs` 小改 + 单元测试；**B（待 gpui-scout 的 m4-runtime-interaction 批次 2 合入 main 后）** 在 `runtime.rs`/`adapter/view.rs` 挂接 Scroll 节点（挂载分派、布局/绘制/命中/输入/帧调度、`on_scroll` 入队、`PointerHit` 对滚动条/内容、焦点滚入、`#![allow(dead_code)]` 清理）与 `tests/scroll_wiring*.rs` 真实窗口测试。
- 写作用域：新增 `src/adapter/scroll.rs`、`src/runtime_scroll.rs`、`tests/scroll_wiring*.rs`、`docs/notes/2026-12-27-scroll-wiring.md`；`adapter/mod.rs`、`lib.rs` 声明；README；小改 `scroll.rs`（crate 内查询）、`scroll_wiring.rs`（overlay 规格取 token）。未改 `testing.rs`/`adapter/test_support.rs`/`image.rs`/`overlays.rs`/`layout.rs`/`interaction.rs` 与根清单。

## A 部分交付

- `src/adapter/scroll.rs`（GPUI 只在适配层）：
  - `ScrollBarStyle::from_theme(theme)`：轨道 `color.border.subtle`、thumb `color.border.strong`、圆角 `radius.full`、轨道透明度系数取 `opacity.4`（基础主题 0.5）；全部语义 token，不硬编码颜色。
  - `bar_rect_px(render, rect, radius_dp)`：滚动条矩形物理像素吸附（四边分别取整，与 Box 绘制同口径）+ 圆角夹到 `min(宽, 高)/2`（胶囊）；`content_offset_px(render, offset)`：`−offset` 的物理像素吸附平移。
  - `scrollbar_elements(render, geometry, presence, style)`：按 `ScrollBarPresence`（visible/opacity）生成轨道/thumb 绝对定位层；颜色 alpha 乘 `opacity.4`（轨道）与 `presence.opacity`（两者）；`Hidden`/不可见/透明度 0 返回空；不可滚动轴无几何→不绘制。
  - `paint_scroll_area(render, viewport_rect, content, geometry, presence, style)`：视口裁剪层（`overflow_hidden` 到视口物理矩形，内容场景 `paint_scene` 放在 `viewport.origin − offset` 处）+ 滚动条 overlay 层（窗口坐标、内容之上、不裁剪、不随内容滚动、不占内容布局）。返回追加到窗口根容器的层（与 `paint_scene` 同坐标系）。
  - 单元测试 5 项：100%/125%/200% 物理像素吸附与圆角、子像素吸附、`−offset` 平移与非有限清洗、token 选色/透明度权重夹取、presence 显隐/淡出/双轴/不可滚动轴的元素数量、`paint_scroll_area` 层数（裁剪层 + 可见滚动条）与偏移不改变层数。
- `src/runtime_scroll.rs`（crate 私有、不依赖 GPUI）：
  - `ScrollAreaFrame { state, geometry, visibility }`：每帧滚动区域快照（预序：外层在前、内层在后）；`presence()` 与 `scrollbar_hit()` 复用 `ScrollGeometry`/模型。
  - `scroll_chain_for_point(areas, point)`：指针下滚动链 = 所有 `viewport` 包含指针的区域按预序倒序（最内层优先）；`scroll_chain_for_area(areas, index)`：区域自身 + 祖先（预序中排在前且视口包含其视口原点的区域）。
  - `ScrollRuntime`（每个 `RuntimeCore` 一份；按 `ScrollState::handle_id` 跨重建保存 `on_scroll` 节流状态机与观察偏移）：`note_programmatic(states, now)`（布局前观察 update/父层直接改偏移 → 记滚动条活动与 `on_scroll` 变化；未变化不记）、`sync_areas(areas)`（布局后同步/清理已卸载句柄；纯布局夹取不触发）、`prune`、`advance_animations(areas, now)`（推进动画、记活动与变化）、`wheel_at`、`key_scroll_in_chain`、`press_at` → `ScrollPointerPress { area, outcome }`、`drag_pointer`、`release_pointer`（关联函数）、`reveal_rect`（焦点最小必要滚入，内层滚动后按增量调整目标窗口矩形再交外层，外层只滚必需量）、`flush_frame(areas, now, window)` → `Vec<(usize, ScrollNotification)>`、`next_deadline(areas, now, tokens, reduced_motion, window)`（滚动条淡出 deadline、动画结束时刻、notifier 时间窗口的较早者；空闲 `None`）。
  - `apply_scrollbar_visibility(node)`：挂载/布局时把节点 builder 的 `.scrollbar(...)` 写回共享句柄（`set_scrollbar_visibility`）；`scroll_message(node)`：克隆 `on_scroll` 模板（消息入队由运行时做）。
  - 单元测试 8 项：滚轮最内层优先/边界传外层/仅外层/之外剩余量/1.25 倍换算/锁定与不参与链跳过/轴独立；键盘单容器消费（行步长/Page 各视口/Home/End/轴不匹配/仅外层链/锁定跳过/通知）；滚动条按下（轨道按页/thumb 拖动/离开轨道与窗口继续追踪并夹两端/松开/越界安全/锁定 `Ignored`/`Hidden` 与 `Auto` 未显示不命中且不消费指针/`Auto` 活动后命中）；焦点最小必要滚入（可见不滚/向下底边对齐不居中/向上顶部对齐/嵌套内层滚完后外层只补最小量——验证按增量调整矩形，外层 20 而非 220/通知两处且 offset 等于最终值）；`on_scroll` 时间窗口（窗口内保留 pending、到期发最新值、deadline 取 notifier 与滚动条较早者、淡出 2080→2170）、动画（中间帧 `final_offset=false`、结束帧 `true` 且偏移为最终值、deadline=动画结束、结束后 `None`）；纯布局夹取不触发且 pending 夹取后发出最终偏移；跨重建句柄身份保持节流基线/不重复通知、卸载 prune、重新挂载对齐基线、不同句柄独立；`on_scroll` 模板克隆与 `.scrollbar(...)` 写回。
- `src/scroll.rs` 小改（crate 内查询，不改公开语义）：`ScrollState::handle_id()`（`Arc::as_ptr` 句柄身份）、`ScrollState::animation_end()`（动画结束注入时刻）。
- `src/scroll_wiring.rs` 小改：`ScrollBarOverlaySpec::from_theme` 的厚度/内缩改为取主题 `space.3`/`space.1`（基础主题 8dp/2dp，与旧占位常量数值一致，几何/命中/既有测试不变）；`SCROLLBAR_OVERLAY_THICKNESS_DP`/`SCROLLBAR_OVERLAY_INSET_DP` 保留为文档/测试参考值；单测补 token 对照。
- `lib.rs`：`mod runtime_scroll;`；`adapter/mod.rs`：`pub(crate) mod scroll;`。
- README §10/§19 更新（token 驱动的 overlay 规格、A 部分适配层/协议段落与边界交接）；`scroll_wiring`/`scroll.rs` 文档同步。

## 关键决定

1. **句柄身份**：运行时按 `ScrollState::handle_id`（`Arc` 数据指针）把 `on_scroll` 节流状态与观察偏移绑定到父层持有的句柄，跨重建保持（同一句柄不丢基线/不重复通知），句柄卸载后 `prune` 清理；不引入公开身份或语义 id。
2. **首次遇到句柄的基线**：所有输入/动画动作在改变偏移**之前**调用 `ensure`（以变化前偏移为基线），因此首个滚轮/键盘/拖动/动画帧都能被记为变化；`note_programmatic` 首次遇到句柄只建立基线（不把新挂载当作变化），之后比较观察偏移。
3. **布局夹取不触发 `on_scroll`**：`note_programmatic` 在布局前调用；布局后的 `sync_areas` 只把 pending 刷新为夹取后的最终值或把基线对齐到夹取值。已有 pending 时 `flush_frame` 发出夹取后的偏移。
4. **滚动条显隐策略同步**：`scrollbar_presence`/`scrollbar_next_deadline`/`scrollbar_hit` 读共享 `ScrollState` 的显隐策略，而 `ScrollArea::scrollbar(...)` builder 只存在节点上；运行时挂载/布局时调用 `apply_scrollbar_visibility(node)`（`set_scrollbar_visibility`，幂等）同步，`ScrollAreaFrame.visibility` 用于命中查询。
5. **滚动条外观 token 化**：厚度/内缩改由主题 `space.3`/`space.1` 解析（不再硬编码占位）；颜色用 `color.border.subtle`（轨道，乘 `opacity.4`）与 `color.border.strong`（thumb，四 profile 下对比可辨），圆角 `radius.full` 胶囊；显隐/淡出由 `ScrollBarPresence.opacity` 乘到 alpha；全部按物理像素吸附。
6. **焦点滚入**：`reveal_rect` 按链（最内层→外层）依次换算到内容坐标调用 `scroll_rect_into_view`；内层滚动后目标窗口矩形反向平移增量，再交外层，保证外层只补最小必要量；焦点滚入视作程序化滚动 → 记滚动条活动与 `on_scroll`。
7. **滚动条命中/指针路由**：`press_at` 按滚动链最内层优先找第一个命中的滚动条（含 presence 显隐检查），返回 `area` 供运行时用 `PointerModel` 捕获并在后续移动调用 `drag_pointer(area, point, now)`（离开轨道/窗口仍按状态几何映射）；`Outside` 不消费指针（内容点击照常）；`Hidden`/`Auto` 不可见不命中不拦截内容。
8. **帧截止时间**：`next_deadline` 取各区域滚动条淡出 deadline（`scrollbar_next_deadline`）、程序化动画结束（`animation_end`）与 `on_scroll` 时间窗口（`ScrollNotifier::next_deadline`）的较早者；无待办 `None`（空闲不请求帧）。

## 验证（worktree 根，A 部分）

- `cargo fmt --all -- --check`：通过。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过（exit 0）。
- `cargo test -p gelv-ui --lib runtime_scroll --locked`：8 passed；`--lib adapter::scroll`：5 passed；`--lib scroll_wiring`：17 passed（含 token 规格新断言）。
- `cargo test -p gelv-ui --test api_surface --test scroll_area --locked`：16 + 5 passed（未新增公开 API；`runtime_scroll` 为私有模块、`adapter::scroll` 为私有适配模块）。

## 待办（B 部分，依赖 m4-runtime-interaction 批次 2 合入 main）

- `runtime.rs`：`RuntimeCore` 持有 `runtime_scroll::ScrollRuntime`；`check_mountable` 接入 `ScrollNode`（内容可为 Box/布局/嵌套 ScrollArea）；重建/布局前 `note_programmatic`、每帧 `advance_animations`、布局（`measure_scroll_area` + 内容 lowering/`layout_box_content` 或运行时元素布局）+ `scroll_geometry` + `apply_scrollbar_visibility` + `sync_areas`；`next_deadline` 汇总；`on_scroll` 经 `sender` 入队；`ScrollArea` 焦点目标/scrollable 与 `KeyCommand::Scroll` 映射；焦点变化调用 `reveal_rect`。
- `adapter/view.rs`：挂载/绘制 Scroll 节点（`paint_scroll_area` + 内容场景/文本项）、滚轮事件（`ScrollWheelEvent` 逻辑像素 ÷ app_scale → `wheel_at`，按指针位置）、按键（`KeyCommand::Scroll` → `key_scroll_in_chain`）、指针（`press_at`→捕获→`drag_pointer`/`release_pointer`，滚动条优先于内容；`content_point` 偏移坐标映射给内容命中）、悬停/拖动 `note_scrollbar_activity`、`on_scroll` 消息入库；状态变化 `cx.notify()`。
- 移除 `scroll_wiring.rs`/`runtime_scroll.rs`/`adapter/scroll.rs` 的 `#![allow(dead_code)]`（按接入实际消费保留必要项）。
- `tests/scroll_wiring*.rs` 真实窗口测试（裁剪/偏移/滚轮/嵌套/键盘/拖动/轨道按页/焦点滚入/`on_scroll` 帧节流与最终值/淡出 vs ManualClock/100%-200%/浅深高对比可辨/锁定的像素/几何/状态探针）。
- 注意：main 已前进（`c7f2c23` testing-extension、`00e7ed4` UIA 等），B 部分开工前先 `git rebase main` 并处理 README 章节重编号（UIA 已用 §20，需按合并时 README 实际章节顺延）与 `api_surface`/`compile_fail` 冲突。
