# 2026-12-27 滚动接线（A：滚动条绘制辅助与运行时协议；B：新运行时架构下的 ScrollArea 挂载/布局/绘制/输入/on_scroll/帧调度）过程记录

## 任务与范围

- 任务：m4-scroll-wiring（task-55），分支 `task/m4-scroll-wiring`，worktree `D:/Project/Liyunian-worktrees/m4-scroll-wiring`。A 提交（适配层绘制辅助 + `runtime_scroll` 运行时协议）最初在 `1a17dd6` 上完成；main 先后合入 runtime 布局/测试扩展/交互闭环（`3757d1c` 的 `task/m4-runtime-interaction`：`RuntimeHook` 带 `box_path`/`access` 与 `layout_node` 通知、`evaluate_live`/`layout_frame`、`FrameScene`、`pointer_hit_at`、`KeyCommand`/`PointerOutcome` 消费、状态层/焦点环、SplitPane 运行时交互、语义记录；`ViewRoot::render` 改为挂载循环、`schedule_deadline` 定时帧）。按 lead 新分配，B 部分改为 rebase 到最新 main 后**把滚动接线移植到新运行时架构**。
- 交付：**A** `src/adapter/scroll.rs`（滚动条外观/矩形吸附/层绘制辅助）、`src/runtime_scroll.rs`（crate 私有运行时协议：滚动链、滚轮/键盘/滚动条/焦点滚入路由、`on_scroll` 节流、deadline、动画推进、按句柄身份跨重建）+ `scroll.rs`/`scroll_wiring.rs` 小改；**B** 新架构下的 `ScrollArea` 运行时接线：占位盒自定义 `ChildLayout`（`ScrollViewportLayout`）、`RuntimeHook` 的 ScrollArea lowering、`layout_frame` 取滚动帧/滚动条数据、滚动区域焦点目标、`KeyCommand::Scroll` 消费、`next_deadline` 汇总、适配层事件与滚动条 overlay 绘制、`tests/scroll_wiring*.rs` 真实窗口测试。
- 写作用域：新增 `src/adapter/scroll.rs`、`src/runtime_scroll.rs`、`tests/scroll_wiring*.rs`、`docs/notes/2026-12-27/2026-12-27-scroll-wiring.md`；`adapter/mod.rs`、`lib.rs` 声明；README；改 `scroll.rs`（crate 内查询、淡出截止含结束当刻）、`scroll_wiring.rs`（overlay 规格取 token、`geometry_for_state`）、`runtime.rs`（滚动字段/最小调用块/lowering 分支/帧解析/焦点目标/命令分支/check_mountable）、`adapter/view.rs`（事件路由/滚动条层/on_scroll 帧末入队/定时帧守卫）、`adapter/scroll.rs`（按 `ScrollBarLayer` 的滚动条层）。未改 `layout.rs`（直接使用 main 的 `LowerHook`/`lower_element_at` 扩展点）、`interaction.rs`、`state.rs`、根清单、`Cargo.lock`。

## A 部分交付（已在分支，保留）

- `src/adapter/scroll.rs`：`ScrollBarStyle::from_theme`（轨道 `color.border.subtle` × `opacity.4`、thumb `color.border.strong`、圆角 `radius.full`）、`bar_rect_px`（物理像素吸附与圆角夹取）、`content_offset_px`、`weighted`、`clip_wrapper`、`bar_element`；B 阶段改为 `paint_scroll_bar_layers(render, &[ScrollBarLayer], style)`（见下）。测试 4 项：吸附/圆角（100/125/200%）、`−offset` 平移、token 与透明度权重、层数与显隐/不可滚动轴/顺序。
- `src/runtime_scroll.rs`：`ScrollAreaFrame { state, geometry, visibility, visible_rect }`（`new`/`with_visible_rect`/`presence`/`scrollbar_hit`）；`scroll_chain_for_point`（`visible_rect` 包含指针、预序倒序最内层优先）/`scroll_chain_for_area`（自身 + 祖先）；`ScrollRuntime`（按 `ScrollState::handle_id` 保存 notifiers/observed/pointer_near）：`note_programmatic`、`sync_areas`（`prune` 过期句柄）、`advance_animations(states, now)`、`wheel_at`、`key_scroll_in_chain`、`press_at` → `ScrollPointerPress`、`drag_pointer`、`release_pointer`、`hover_pointer`/`clear_hover`、`reveal_rect`（焦点最小必要滚入，供后续交互目标焦点变化路径调用）、`flush_frame`、`next_deadline`。
- `src/scroll.rs` 小改：`handle_id()`（`Arc` 身份）、`animation_end()`；`scrollbar_next_deadline` 淡出截止**含结束当刻**（`now <= fade_end → Some(fade_end)`），使淡出结束帧重绘隐藏态。`src/scroll_wiring.rs` 小改：`ScrollBarOverlaySpec::from_theme` 厚度/内缩取 `space.3`/`space.1`；新增 `geometry_for_state`（`scroll_geometry` 的句柄版本，运行时用）。`scroll_wiring`/`runtime_scroll`/`scroll::tests` 单测同步淡出边界（结束当刻 `Some(fade_end)`、`+1ms → None`）。

## B 部分交付（新运行时架构下的滚动接线）

- **占位盒与自定义 `ChildLayout`（`runtime_scroll::ScrollViewportLayout`）**：`ScrollArea` 降为 `Box::new().width(node.width()).height(node.height()).clip(true)` 的占位 Box，`layout = Some(Arc<ScrollViewportLayout>)`，唯一子项 = 内容 lowering 结果（`scroll_placeholder(node, content)` 构造，运行时 lowering 与挂载检查 hook 共用）。`measure` 报空：占位盒尺寸只由自身宽高规则决定（与 `measure_scroll_area` 的视口盒同一套规则），内容不参与外层 Box 自动尺寸。`arrange(children, content_box, inherited_clip, ctx)` 是滚动布局唯一入口：`set_axis` + `set_scrollbar_visibility`；对内容 `layout_box_content(content, ctx.theme(), axis, viewport)`（滚动轴无界、非滚动轴视口；Box 与嵌套 `ScrollArea` 递归）；内容尺寸 = 滚动轴自然尺寸 × 非滚动轴视口（与 `measure_scroll_area` 一致）→ `set_metrics(viewport, content)`（偏移由模型夹取）；`delta = content_box.origin − state.offset()`；`translate_and_clip_laid(&mut lay, delta, inherited_clip)`：所有几何矩形平移、`baseline` 平移、`effective_clip ∩= inherited_clip`、`hit_rect ∩= 新有效裁剪`（被视口/祖先裁掉的滚动内容不命中），子项递归沿用同一 `clip`；返回 `vec![content_laid]` 作为占位盒子项。
- **为什么这样接**：内容（含 `Pressable`/`FocusScope`/`Text`/嵌套 `ScrollArea`）的 lowered Box 子树留在主布局树里，路径 `box_path + [0]` 与元素身份 `access + Child(0)` 与 `ScrollNode::children() = [内容]` 一致；交互目标的 `box_path`、`Adaptive` 方案位翻译（`translate_path`）、`hit_path`/`pointer_hit_at`、`build_scene` 的 `content_paths`/`live_texts` 对齐、文本项 `origin`/`clip`、状态层/焦点环几何全部沿用 main 的既有管线，无需另开内容树或重复坐标系；同时滚动条仍是 overlay（不占内容布局、不随内容滚动）。
- **`RuntimeHook::lower` 的 ScrollArea 分支（`runtime.rs`）**：先 `self.mount.scroll_mounts.push(ScrollMount::new(node, box_path))`（**预序**：外层先于内层登记，嵌套滚动的链/通知下标依赖此序），再把内容以 `layout::lower_element_at(content, text_leaf, &box_path+[0], &access+Child(0), self)` 用同一 hook 递归降低，最后返回 `scroll_placeholder(node, Some(content))`；缺失内容（静态校验先拦截）降成无子项占位盒。`MountState` 新增 `scroll_mounts: Vec<ScrollMount<M>>`（`begin_pass` 清空）。`eval_walk` 无需改动：`ScrollNode::children()` 返回内容，通用子项遍历按 `Child(0)` 收集 `live_texts`，与 lowering 顺序一致。
- **`layout_frame`**：lowering 后取 `scroll_mounts`，布局前 `note_programmatic(&states, now)` + `advance_animations(&states, now)`（`update`/父层直接改偏移 → 记滚动条活动与 `on_scroll`；程序化动画按注入时钟推进，arrange 使用最新偏移）；布局后（Adaptive 解析后、`sync_focus` 前）`resolve_scroll_frames(mounts, &laid, &adaptives, &theme, &scroll_tokens, reduced_motion, now)`：对每个挂载点 `translate_path(box_path, adaptives)`（未选方案里的挂载点跳过）→ `laid_node_at` 取占位盒 → 视口 = `sanitize_viewport(border_box)`、有效可见区域 = `sanitize_viewport(effective_clip.unwrap_or(viewport))`（占位盒 `clip(true)`：祖先裁剪 ∩ 视口）→ `geometry_for_state` → `ScrollAreaFrame::new(...).with_visible_rect(clip)` + `ScrollBarLayer { clip_rect, geometry, presence }`（presence 按 `now`/`scroll_tokens`/`reduced_motion`）；`scroll.sync_areas(&scroll_frames)`；`FrameScene::scroll_bars` 保存滚动条绘制数据。`RuntimeCore` 新字段：`scroll: ScrollRuntime`、`scroll_mounts`、`scroll_frames`、`scroll_bars`、`scroll_targets`、`scroll_tokens: TransitionTokens`（`new` 取 `from_theme`）、`scroll_drag: Option<usize>`。
- **焦点目标与键盘**：`sync_focus` 为每个活跃滚动区域注册 `FocusTarget::new(FocusId::new(format!("scroll:{handle}"))).label("滚动区域").scrollable(true)`（默认 `focusable`/`tab_stop` true；注册顺序在 `Pressable` 目标之后、外层在内层之前），并按 `scroll_targets` 回收陈旧目标（`remove_target`）。`handle_key` 新增 `KeyCommand::Scroll(command)` 分支：焦点在滚动目标上 → `scroll_key_command`（`scroll_targets` 位置 → `scroll_chain_for_area` → `key_scroll_in_chain`，行步长 `scroll_line_step_dp(&theme)`；只让第一个能改变偏移的容器消费；到边界/轴不活动不请求帧）；焦点不在滚动目标上仍 `record_deferred_command`。
- **`next_deadline` 与定时帧**：`RuntimeCore::next_deadline(now)` = 状态层过渡 deadline 与 `scroll.next_deadline(&scroll_frames, now, &scroll_tokens, reduced_motion, None)` 的较早者；空闲 `None`。`ViewRoot::render` 只对 `deadline > now` 调 `schedule_deadline`（悬停/淡出/动画等未来截止时间由定时任务在注入时钟到达时 `refresh_windows`）；`deadline == now` 的「淡出结束当刻」由推进时钟的一侧（`ViewSession::advance_clock` 的 `needs_frame || next_deadline(now).is_some()` 刷新路径）或刚发出的帧负责，避免定时任务立即刷新 → 帧内 next_deadline 仍为 `Some(now)` → 无限自重绘循环。
- **适配层事件（`adapter/view.rs`）**：`on_mouse_down` 先 `core.scroll_pointer_down(position, now)`（命中滚动条即消费并返回：thumb → 开始拖动、轨道 → 按页、锁定 → `Ignored`、未命中才 `pointer_hit_at` + `handle_pointer(Down)`）；`on_mouse_up` 拖动中 → `scroll_pointer_up`，否则 `pointer_hit_at` + `handle_pointer(Up)`；`on_mouse_move` 拖动中 → `scroll_pointer_move`（窗口内离开轨道/视口继续按几何映射并夹取），否则 `scroll_hover`（`Auto` 靠近显示/离开恢复空闲）再 `pointer_hit_at` + `handle_pointer(Move)`；`on_scroll`：`Pixels` 直接取逻辑像素、`Lines` × `scroll_line_step_dp(&theme)` × `app_scale` → `core.scroll_wheel(position, logical, app_scale as f32, now)`（指针下滚动链，+y 向下）→ 有变化 `cx.notify()`；窗口失焦 → `handle_window_blur` 内 `scroll_blur(now)`（清悬停 + 结束拖动释放捕获）；`handle_pointer_leave` 同样 `scroll_blur`。
- **绘制与 `on_scroll`**：内容随主 laid 树由 `paint_scene` 绘制（占位盒 `clip(true)` 的裁剪容器 + 已平移/裁剪的内容子树）；`ViewRoot::render` 在文本项之后追加 `paint_scroll_bar_layers(&render, &scene.scroll_bars, ScrollBarStyle::from_theme(&theme))`（逆序层：内层在前、外层最后；裁到有效可见区域；窗口坐标物理像素吸附；`Hidden`/不可见/透明度 ≤ 0/无几何不生成层）。`render` 在 `end_frame()` **之后**对 `take_scroll_messages(now)` 返回的消息逐条 `sender.send`（`take_scroll_messages` 调 `flush_frame(&scroll_frames, now, None)` 并按挂载点 `on_scroll` 模板克隆；帧末至多一条/区域）。原因：渲染绘制期间 `window.refresh()` 是 no-op（`Invalidator::not_drawing` 为 false），帧激活期 `send` 不唤醒（`frame_active`）；帧结束后发送才触发唤醒泵 → 下一帧批处理消费（否则首个 `on_scroll` 后 settle 超时）。
- **`check_mountable` / `MountCheckHook`**：`MountCheckHook::lower` 增 `element.as_scroll()` 分支（先登记? 检查不需要——递归降低内容并返回 `scroll_placeholder`，探针叶零尺寸、不排布）；可挂载类别文字更新为「Box、Text、布局原语、交互原语与 ScrollArea；文本输入/浮层随后续批次」。未知类别错误仍含节点 `kind` 与「尚未接入」。
- **挂载检查不做的**：探针不排布内容（`ScrollViewportLayout::arrange` 不在 check 时运行），视口尺寸仍由占位盒宽高规则在真实布局时求值。

## 关键决定

1. **句柄身份**：`ScrollState::handle_id`（`Arc` 数据指针）绑定 `on_scroll` 节流状态/观察偏移/悬停状态，跨重建保持；卸载后 `prune`；不引入公开身份。
2. **首次遇到句柄的基线**：输入/动画动作在改变偏移前 `ensure`（以变化前偏移为基线）；`note_programmatic` 首次只建立基线（不把新挂载当变化），之后比较观察偏移。
3. **布局夹取不触发 `on_scroll`**：`note_programmatic` 在布局前调用；布局后 `sync_areas` 把 pending 刷新为夹取后的最终值或基线对齐；已有 pending 时 `flush_frame` 发出夹取后的偏移。
4. **滚动条外观 token 化**：`color.border.subtle`（轨道 × `opacity.4`）、`color.border.strong`（thumb）、`radius.full` 胶囊；显隐/淡出由 `presence.opacity` 乘到 alpha；物理像素吸附。
5. **焦点滚入**：`reveal_rect` 按链（最内层→外层）换算到内容坐标调用 `scroll_rect_into_view`，内层滚动后按增量调整矩形再交外层；当前未在交互目标焦点变化路径调用（遗留）。
6. **滚动条命中/指针路由**：`press_at` 按滚动链最内层优先找第一个命中的滚动条（presence 显隐检查）；`Outside` 不消费（内容点击照常）；`Hidden`/`Auto` 不可见不命中不拦截内容。适配层在内容命中前先调 `scroll_pointer_down`。
7. **帧截止时间**：`next_deadline` 取状态层与滚动（滚动条淡出、动画结束、`on_scroll` 时间窗口）较早者；只预约未来的截止时间；`next_deadline` 含淡出结束当刻（结束帧重绘隐藏态）。
8. **B 的挂载方式（新架构）**：`ScrollArea` 用 `RuntimeHook` + 自定义 `ChildLayout` 降为占位盒，内容作为其子项在 `arrange` 中布局/平移/裁剪（见上）；不新增公开 API、不改 `box_model`/`layout.rs` 的公开语义，交互目标/文本/命中路径自然落到同一 laid 树。
9. **挂载顺序 = lowering 预序**：`ScrollMount` 在外层 `ScrollArea` 进入 hook 时先登记再 lowering 内容，嵌套滚动排在外层之后（滚轮/键盘链 `scroll_chain_for_point` 依赖预序倒序；`on_scroll` 通知下标与 frames/mounts 数组对齐）。
10. **帧末消息时机**：`on_scroll` 在 `end_frame()` 之后发送；`ViewRoot` 不改 main 的 `more → window.refresh()` 分支。
11. **`ScrollViewportLayout::measure` 报空**：滚动内容不参与外层 Box 的 Hug/Fill/溢出诊断（与旧 `measure_scroll_area` 的视口盒规则一致），占位盒尺寸完全由 `ScrollArea` 的 `width`/`height` 规则决定。

## 验证（worktree 根，B 部分，新架构）

- `cargo fmt --all -- --check`：通过。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过。
- `cargo test -p gelv-ui --lib --locked`：314 passed（含 `runtime` 17、`runtime_scroll` 9、`adapter::scroll` 4、`scroll_wiring` 17、`scroll::tests` 20 等）。
- 真实窗口滚动：`--test scroll_wiring` 1 passed（9.6s）、`--test scroll_wiring_pointer` 1 passed（11.4s）、`--test scroll_wiring_nested` 1 passed（10.3s）、`--test scroll_wiring_interaction` 1 passed（10.8s）。
- 回归：`--test runtime_layout` 1、`runtime_window_text` 1、`runtime_core` 4、`api_surface` 19、`overlays_host` 18、`scroll` 10、`scroll_area` 5、`scroll_bar` 10、`scroll_chain` 7、`scroll_list` 14、`scroll_stress` 2 全通过。
- **已知既有抖动（非本任务引入）**：`tests/runtime_window.rs`（Box 根消息/帧计数断言，行 125/135/152/160 等）与 `tests/runtime_interaction.rs`（像素/焦点环断言，行 498/590/623 等）在真实窗口下有间歇失败：失败断言每次不同、模式中没有任何 `ScrollArea`；`runtime_window` 在 rebase 前（旧架构、仅 A 已合时）已复现同一类失败，调试输出显示失败帧期间 `more=false`、`pending=0`、无 `on_scroll`，即帧来自 GPUI 自身（窗口激活/按键分发/捕获时序在 30ms 稳定窗口后到达）。重跑常通过（`runtime_window` 2/3 通过、`runtime_interaction` 2/3 通过）。建议在 harness 侧把 `settle_view` 的稳定窗口/等待条件做稳（或把帧计数断言改为围绕稳定基线），不在本任务范围。
- 未跑：`compile_fail`（trybuild，耗时；无公开 API 改动由 lead 成批跑）、其它真实窗口测试。

## 遗留（不在本任务范围）

- 滚动条拖出窗口外的指针捕获（窗口内离开轨道/视口继续追踪并夹取、窗口失焦/指针离开释放已支持；窗口外鼠标捕获需平台层）。
- 内容内可聚焦目标的焦点滚入：`Pressable`/`FocusScope` 现已能挂在 `ScrollArea` 内容里并被命中/激活/聚焦，但焦点变化时尚未调用 `runtime_scroll::reveal_rect`（`#[allow(dead_code)]` 保留；协议与嵌套增量算法已单测）。
- M5 `VirtualList<K, M>` 组件壳（`VirtualListState`、`virtual_list_geometry`、`realization_delta` 已就绪）。
- 滚动条高对比/缩放外观像素级基线、UIA/AccessKit 滚动语义、真实输入法/长列表交互验收。
- 滚动条层绘制只在 `ViewRoot::render`（真实窗口）消费；`ViewSession::capture` 只读 laid 几何/语义快照，不含滚动条层几何（滚动条像素由 `scroll_wiring.rs` 截图断言覆盖）。
- 既有 harness 抖动（见上）建议单独处理。
