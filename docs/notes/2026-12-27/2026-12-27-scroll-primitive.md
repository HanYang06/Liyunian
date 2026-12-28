# 2026-12-27 滚动原语（`ScrollArea` / `scroll_wiring`）过程记录

## 任务与范围

- 任务：m4-scroll-primitive（task-47），分支 `task/m4-scroll-primitive`，从 main `e16f4c6`（已含滚动与虚拟化纯模型）切出；写作用域：`gelv/ui/src/scroll.rs`、新增 crate 私有 `gelv/ui/src/scroll_wiring.rs`（`lib.rs` 声明 `mod scroll_wiring;`）、`tests/scroll_area.rs`、`tests/ui/pass_scroll_area_public_api.rs`、`tests/ui/fail_scroll_area_{raw_size,non_clone_message}.rs`、`tests/api_surface.rs`、`tests/compile_fail.rs`、`src/lib.rs`、`README.md`、本记录。
- 交付：公开原语 `ScrollArea<M>`（`component-api.md` §5.3 精确签名与默认值）、crate 私有 `ScrollNode`（`ElementNode<M>`，`kind = "scroll"`）及其 crate 内访问器、crate 私有运行协议（视口/内容测量、`ScrollGeometry` 与 overlay 命中/裁剪、滚轮/键盘/滚动条输入链、`on_scroll` 节流、滚动条淡出 deadline、虚拟化运行钩子）。
- 不做：adapter/paint（滚动条外观/裁剪绘制/光标）、GPUI 滚轮/键盘/指针捕获事件接入、运行时挂载与 `on_scroll` 消息入队、M5 `VirtualList<K, M>` 组件壳。未新增依赖（`Cargo.toml`/`Cargo.lock` 未改）；未改既有 scroll 模型的公开语义与测试。

## 关键决定

1. **原语与协议分层**：`ScrollArea<M>` 与 `ScrollNode<M>` 放在 `scroll.rs`（公开面只有 `ScrollArea`；节点与访问器 `pub(crate)`），运行协议放在 crate 私有 `scroll_wiring.rs` 并 `#![allow(dead_code)]`（消费方是运行时任务与单元测试；接入后移除）。`lib.rs` 只加 `pub use scroll::ScrollArea;` 与 `mod scroll_wiring;`。
2. **视口布局复用 Box 规则**：`measure_scroll_area` 用 `Box::new().width(rule).height(rule).clip(true).measure(theme, constraints)` 求视口尺寸与 `Overflow`；`Fill` 在父轴无确定可用空间时照 Box 协议报 `Overflow.unbounded_fill` 并按零内容 Hug 回退为 0（不静默猜尺寸）；`scroll_wiring` 不复制 Box 布局算法。
3. **内容约束**：`content_constraints(axis, viewport)` 在滚动轴给 `(min 0, max/available = f64::INFINITY)`，非滚动轴固定为 `(viewport, viewport, viewport)`；内容请求无界 `Fill` 的 `unbounded_fill` 被合并进 `ScrollMeasure.overflow`。内容尺寸 = 滚动轴自然尺寸 × 非滚动轴视口尺寸；`Both` 两轴都取自然尺寸。
4. **状态写回唯一路径**：每次测量只调用 `state.set_axis(axis)` + `state.set_metrics(viewport, content)`；偏移夹取、内容缩短/视口变大时的收敛、动画目标重夹都交给既有模型的 `reconcile_bounds`。节点不缓存布局，几何每帧由 `scroll_geometry`/`virtual_list_geometry` 从共享 `ScrollState` 与父布局给出的 `viewport_rect` 计算。
5. **overlay 与外观占位**：`ScrollBarOverlaySpec { thickness, inset, min_thumb_length }`；厚度 8dp、内缩 2dp 为占位常量（`SCROLLBAR_OVERLAY_THICKNESS_DP`/`SCROLLBAR_OVERLAY_INSET_DP`，非 token，待外观任务裁定），最小 thumb 取 `size.hit.min` token（真实主题 24dp）。轨道贴视口右/下缘内侧；滚动条是 overlay：显隐/拖动不改视口、内容或最大范围（测试断言拖动前后尺寸不变）。
6. **命中顺序**：`scrollbar_hit` 先 thumb（纵向优先于横向）后轨道；`Hidden` 不命中、`Auto` 只在调用方传入的 `presence_visible` 为真时命中、不可滚动轴没有几何；`content_point` 先排除滚动条再叠加视口裁剪并按 `点 − 视口原点 + 偏移` 映射内容坐标；`hit_test_content_box` 直接复用 `LaidOutBox::hit_test`。`press_scrollbar` 对 `ThumbDragStarted`/`TrackPage` 记活动；`Ignored`/`Outside` 不记。
7. **输入统一路径**：滚轮逻辑像素 ÷ `app_scale` 得 dp（`UiScale` 的 app_scale；非法缩放按 1、非有限分量 0；+y 向下、+x 向右，平台方向由适配层归一化）后交 `scroll_chain`；键盘 `focus::ScrollCommand` 一一映射到 `ScrollKey`/`ScrollCommand`，行步长取 `resolve_text_style(theme, Body, Primary).line_height`，Page 用各容器自身视口高度，`scroll_by_key` 只让第一个能改变偏移的容器消费；焦点滚入仍由运行时调用 `scroll_rect_into_view`；程序化滚动沿用模型接口。
8. **`on_scroll` 纯判定**：`ScrollNotifier { emitted, pending, last_emit_at }` 不接触消息类型 `M`。触发条件为偏移相对上次已通知值实际变化；回到已通知值撤销 pending；纯布局夹取（未调用 `note_change`）不触发，已有 pending 时 `sync`/`flush` 刷新为布局后的最终偏移。帧节流：每帧末 `flush` 至多一条；`window = Some(时长)` 时距上次发出不足窗口返回 `None` 并保留 pending，`next_deadline` 给出窗口结束时刻（或 `now`）。发出的 `offset` 始终等于发出时 `state.offset()`，故最后一次触发后 `state.offset()` 等于最终偏移；`final_offset = !state.is_animating()`（动画中间帧为 false，到达终点的一帧为 true）。消息克隆与入队由运行时按 `ScrollNode::on_scroll()` 完成。
9. **滚动条帧调度**：`ScrollState::scrollbar_next_deadline` 为纯查询（`Auto` 且非拖动/非指针靠近/有活动时：空闲期返回空闲结束时刻，淡出期返回淡出结束时刻，已隐藏或减少动态/零时长返回 `None`；`Always`/`Hidden` 返回 `None`），运行时并入下一帧截止，空闲不空转。
10. **虚拟化协议**：不新增公开组件、不改 `VirtualListState` 语义。`virtual_list_geometry` 先 `set_viewport(viewport_rect.size)` 再复用同一 `geometry_from_state`（内容 = 视口宽 × `total_height`）；`realization_delta(previous, current)` 给出 `realized`/`newly_realized`（只对这些索引调用项构建闭包与 `key_at`）/`recycled`（释放钩子清单），输出升序去重、`previous` 可无序；`VirtualListState::scroll_state()` 与 `ScrollArea::new(list.scroll_state())` 共用同一份 `ScrollState`（同一偏移、输入与滚动条协议），已在测试中验证。
11. **测试位置**：协议是 crate 私有，主要覆盖放在 `scroll_wiring.rs` 的 `#![cfg(test)] mod tests`（17 项，含真实仓库主题，按 `state.rs` 单测同一路径构造，不依赖 `test-support`）；公开形状放 `tests/scroll_area.rs`（5 项）；守卫放 `tests/api_surface.rs`（构造器签名白名单、`ScrollNode`/`scroll_wiring` 私有、根导出快照加 `pub use scroll::ScrollArea;`）；trybuild 加 pass 样例与两个 fail 样例（裸尺寸、非 Clone 消息）。

## 接口与运行时接点（m4-host-runtime / gpui-scout）

- 挂载：`Element::as_scroll()` 取 `&ScrollNode<M>` → 读 `state()/axis()/scrollbar()/width()/height()/on_scroll()/content()`；共享 `ScrollState` 由父层持有并传入 `ScrollArea::new`。
- 每帧：父布局用 `measure_scroll_area(node, theme, constraints, &mut measure_content)`（回调可先试 `measure_scroll_content`，其余节点交运行时元素布局层）→ 排布得到 `viewport_rect` → `scroll_geometry(node, viewport_rect, &ScrollBarOverlaySpec::from_theme(theme))` → 绘制裁剪用 `clip_rect()`，命中用 `scrollbar_hit`/`content_point`/`hit_test_content_box`，内容 `Box` 可用 `layout_box_content`。
- 输入：滚轮 `apply_wheel(&[最内层, …外层], 逻辑像素, app_scale, now)`（剩余量再交外层/窗口）；键盘 `apply_key_scroll(&states, focus_command, scroll_line_step_dp(theme), now)`；滚动条 `press_scrollbar` → 指针模型捕获 → `drag_scrollbar`/`release_scrollbar`；程序化 `ScrollState` 接口 + 每帧 `advance(now)`；每次观察偏移变化（含外部/程序化）按需 `note_scrollbar_activity(now)`。
- 帧调度：滚动条 `scrollbar_next_deadline(now, &tokens, reduced_motion)` 与 `ScrollNotifier::next_deadline(now, window)` 取较早者并入下一帧；`scrollbar_presence` 决定绘制与 `presence_visible` 传入命中。
- `on_scroll`：输入/程序化/动画步进后 `notifier.note_change(&state)`；布局后 `has_pending` 则 `notifier.sync(&state)`；帧末 `notifier.flush(&state, now, window)` 返回 `Some(notification)` 且节点 `on_scroll()` 为 `Some(message)` 时克隆入队。
- 虚拟化：`virtual_list_geometry` + `realization_delta` 管理项元素构建/回收；项测量后 `report_item_height(_at)`；`PendingCorrection` 期间待目标实测后模型自行修正一次；`semantics()` 供语义层；活动/焦点/IME/浮层锚点经 `set_active_key`/`pin_key` 保持实现。

## 验证（worktree 根）

- `cargo fmt --all -- --check`：通过。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过（exit 0）。
- `cargo test -p gelv-ui --lib scroll_wiring --locked`：17 passed（布局/Vertical/Horizontal/Both/无界诊断/收敛/嵌套链、几何与命中、滚轮、键盘、滚动条按下/拖动/按页/释放/锁定、淡出 deadline、`on_scroll` 帧与时间节流/动画最终值、虚拟化实现/回收/定位/语义/共享状态）。
- `cargo test -p gelv-ui --test scroll_area --locked`：5 passed。
- `cargo test -p gelv-ui --test api_surface --locked`：13 passed（含新增 ScrollArea 构造器白名单与私有节点/协议守卫）。
- `cargo test -p gelv-ui --test compile_fail --locked`（`TRYBUILD=overwrite` 生成并审阅两个新 `.stderr`）：1 passed（pass 样例 `pass_scroll_area_public_api.rs` 运行通过；`fail_scroll_area_raw_size.rs` 报期望 `SizeRule` 得到浮点；`fail_scroll_area_non_clone_message.rs` 报 `NotClone: Clone` 不满足）。
- 既有滚动模型回归：`cargo test -p gelv-ui --test scroll --test scroll_chain --test scroll_bar --test scroll_list --test scroll_stress --locked`（10+7+10+14+2）与 `scroll::tests` 单元测试未改、通过。
- `cargo test -p gelv-ui --lib --locked`：全量 lib 单元测试（含既有 scroll/focus/typography 等与新增 17 项）通过。

## 遗留

- 滚动条外观/绘制/裁剪/光标、滚动条颜色/粗细/圆角 token 与高对比/缩放：adapter/paint 后续任务；当前厚度 8dp/内缩 2dp 为占位常量。
- GPUI 滚轮/键盘/指针捕获事件归一化与指针捕获宿主、运行时挂载与 `on_scroll` 入队、`ScrollArea` 节点在元素布局层的分派：m4-host-runtime。
- M5 `VirtualList<K, M>` 组件壳（批 3）：消费 `virtual_list_geometry`、`realization_delta`、`semantics()` 与既有 `VirtualListState` 定位接口。
- 语义树挂载（List/ListItem 节点与 `VirtualListSemantics`）、UIA/AccessKit 暴露与真实窗口冒烟：后续语义/启用任务。
- `scroll_wiring` 的 `#![allow(dead_code)]` 待运行时接入后移除。
