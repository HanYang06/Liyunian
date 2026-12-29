//! 滚动原语的 crate 内运行协议：`ScrollArea<M>` 的布局/几何/命中、滚动输入、`on_scroll` 节流与虚拟化运行钩子。
//!
//! 本模块是 `scroll` 模块的**crate 私有**接线层（不进公开 API），供运行时（m4-host-runtime，gpui-scout）
//! 与后续 M5 `VirtualList<K, M>` 组件壳消费。它不依赖 GPUI、不做绘制、不调用 OS 剪贴板、不调度帧；
//! 所有时间都是调用方传入的注入时钟时刻（`Duration`），所有尺寸都是逻辑单位 dp。
//!
//! # ScrollArea 的运行步骤（运行时协议）
//!
//! 1. **测量**（父布局对 `ScrollNode` 调用）：[`measure_scroll_area`] 把 `width`/`height` 规则按 Box
//!    核心协议求值得到视口盒尺寸（`Fill` 在父轴无确定可用空间时 `Overflow.unbounded_fill = true`，
//!    不静默猜尺寸；`Hug` 按零内容 Hug 规则为 0），再用 [`content_constraints`] 测量内容（滚动轴
//!    无界、非滚动轴固定为视口尺寸），并把视口/内容尺寸与轴**经唯一路径**写回共享 `ScrollState`
//!    （`set_axis` + `set_metrics`；偏移由模型夹取，内容缩短/视口变化时收敛到新最大偏移）。
//!    运行时通过回调提供任意 `Element<M>` 的测量；[`measure_scroll_content`] 是 `Box` 与嵌套
//!    `ScrollArea` 的内置辅助（其它节点由运行时元素布局层测量）。
//! 2. **排布**：父布局把视口盒放在最终位置 `viewport_rect`（`Rect`，dp）；内容元素在内容坐标系
//!    `(0, 0)` 起按 [`content_constraints`] 排布（`Box` 内容可用 [`layout_box_content`] 得到
//!    `LaidOutBox`）。滚动条是 overlay：不占内容布局、显隐与拖动都不改变视口/内容/内容宽度。
//! 3. **几何**：每帧（以及每次偏移变化后）用 [`scroll_geometry`] 从共享 `ScrollState` 与
//!    `viewport_rect` 计算 [`ScrollGeometry`]：视口/裁剪矩形、内容尺寸、最大/当前偏移、可滚动轴与
//!    overlay 滚动条的轨道/thumb（[`ScrollBarOverlaySpec`]）。
//! 4. **命中**：滚动条命中优先于内容——[`ScrollGeometry::scrollbar_hit`] /
//!    [`ScrollGeometry::press_scrollbar`] 命中滚动条时消费指针（不触发内容选择/点击）；
//!    [`ScrollGeometry::content_point`] 把视口坐标映射为内容坐标（滚动条上/视口外为 `None`）；
//!    [`ScrollGeometry::hit_test_content_box`] 把内容坐标交给 `LaidOutBox::hit_test` 并与视口裁剪
//!    合并。`Hidden` 滚动条不命中（指针落到内容），`Auto` 仅在 `scrollbar_presence` 可见时命中，
//!    不可滚动轴没有滚动条几何。
//! 5. **输入**：滚轮/触控板 → [`apply_wheel`]（逻辑像素→dp、嵌套滚动链、轴独立、不反弹、被消费的
//!    容器记一次滚动条活动）；键盘（焦点子系统交出**未被焦点控件消费**的 `focus::ScrollCommand`）→
//!    [`apply_key_scroll`]（只让第一个能改变偏移的容器消费；行步长 [`scroll_line_step_dp`] 取
//!    `type.body` 行高；Page 用该容器自身视口高度）；焦点滚入由运行时在焦点变化时调用
//!    `ScrollState::scroll_rect_into_view`（最小必要滚动，不做动画）；滚动条按下/拖动/松开 →
//!    [`ScrollGeometry::press_scrollbar`] / [`drag_scrollbar`] / [`release_scrollbar`]（指针捕获
//!    状态由运行时/指针模型持有；拖动可离开轨道/窗口继续追踪；锁定不移动；`consumes_pointer` 语义
//!    见 `ScrollBarPressOutcome`）；程序化滚动（`scroll_to`/`scroll_to_top`/`scroll_to_bottom`/
//!    `scroll_to_animated` + 每帧 `advance(now)`）与用户输入共用同一偏移。
//! 6. **滚动条显隐**：每次滚动输入/滚动条交互/偏移观察后调用 `ScrollState::note_scrollbar_activity(now)`
//!    （[`apply_wheel`]/[`apply_key_scroll`]/[`drag_scrollbar`]/[`release_scrollbar`] 与
//!    [`ScrollGeometry::press_scrollbar`] 已代记）；指针进入/离开用 `set_scrollbar_pointer_near`；
//!    淡出与透明度用 `ScrollState::scrollbar_presence(now, &tokens, reduced_motion)`；帧调度用
//!    `ScrollState::scrollbar_next_deadline(now, &tokens, reduced_motion)`（无任务时 `None`，不空转）。
//!    拖动期间恒显示；松开时 [`release_scrollbar`] 记活动，空闲后按 `ScrollbarFade` 淡出。
//! 7. **on_scroll**：运行时持有每个 `ScrollArea` 一个 [`ScrollNotifier`]。滚动输入/程序化滚动/动画
//!    步进后调用 [`ScrollNotifier::note_change`]；布局后若 `has_pending` 调 [`ScrollNotifier::sync`]；
//!    每帧末调用一次 [`ScrollNotifier::flush`]（帧节流，一帧至多一条；`window = Some(时长)` 时叠加
//!    时间节流）。返回 `Some(notification)` 且 `ScrollNode::on_scroll()` 为 `Some(message)` 时运行时
//!    克隆消息并入队；通知的 `offset` 始终等于发出时的 `state.offset()`，因此最后一次触发后
//!    `state.offset()` 等于最终偏移；`final_offset` 为真表示发出时没有进行中的程序化动画。
//!    纯布局导致的偏移收敛（未调用 `note_change`）不发 `on_scroll`。模型不发送消息/不执行回调。
//!
//! # 虚拟化运行协议（供运行时与 M5 `VirtualList<K, M>` 复用）
//!
//! - 数据与模型：`VirtualListState<K>`（`scroll` 模块）持有逻辑 key、固定/估计/实测高度、锚定、活动/
//!   选中/展开/固定项与**同一份** `ScrollState`；`scroll_state()` 返回同一句柄（与 `ScrollArea` 共用，
//!   不另建滚动实例）。`VirtualList` 的 `ScrollArea` 用 `ScrollArea::new(list.scroll_state())` 并保持
//!   纵向轴（模型只做纵向锚定/定位，内容宽 = 视口宽）。
//! - 每帧：运行时先 `list.set_viewport(viewport_rect.size)`（把视口/总高度写回共享 ScrollState），
//!   再用 [`virtual_list_geometry`] 取本帧几何（与 `ScrollArea` 同一套 `ScrollGeometry`：裁剪、滚动条
//!   overlay、命中与输入协议）；按 key/index 定位（`scroll_to_key`/`scroll_to_index`）后模型按
//!   `PendingCorrection` 先落估计位置，运行时对实现项测量并 `report_item_height`/`report_item_height_at`
//!   回填，目标实测后模型修正一次并 `Completed`（不反复抖动）；目标被删除/越界由模型明确取消。
//! - 实现与回收：运行时保存上一帧实现索引，调用 [`realization_delta`] 得到 `newly_realized`（只对这些
//!   索引调用 `item` 构建闭包，`key_at` 只对被实现索引调用）、`realized`（本帧保留/新建）与
//!   `recycled`（回收钩子清单：释放项元素、回调、短暂状态）。被实现集合 = 可见项 ± overscan + 固定项
//!   （活动项 `set_active_key`、焦点 `pin_key(Focus)`、IME 组字 `pin_key(Ime)`、浮层锚点
//!   `pin_key(OverlayAnchor)`）；选中/活动/展开按 key 保留，回收后重新实现时恢复。
//! - 语义：`list.semantics()` 给出 `VirtualListSemantics { total, active_index, selected_index, realized }`，
//!   `container()/item()/active()/selected()` 直接给 `semantics::Collection`（未实现项仍计入总数）；
//!   运行时把它挂到 List/ListItem 节点（`active_key`/`selected_key` 的索引跟随数据）。
//! - 尺寸失效：宽度/字体/样式/缩放变化后调用 `invalidate_measured_heights()`（回到估计并保持锚点），
//!   再对实现项重测回填；`report_item_height` 在 Fixed 模式下被忽略。
//!
//! # 与其它子系统的边界
//!
//! 本模块不实现：GPUI 绘制（滚动条外观/裁剪/光标）、GPUI 滚轮/键盘/指针捕获事件归一化、运行时挂载、
//! `on_scroll` 消息入队、`VirtualList<K, M>` 组件壳（M5 批 3）、语义树节点生成与 UIA 桥。滚动条颜色/
//! 颜色/圆角与绘制由适配层 `adapter/scroll.rs` 负责；[`ScrollBarOverlaySpec`] 的厚度/内缩取主题
//! `space.3`/`space.1`（基础主题 8dp/2dp），最小 thumb 长度取 `size.hit.min` token。

mod geometry;
mod input;
mod measure;
mod notify;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

#[allow(clippy::wildcard_imports)]
pub(crate) use self::geometry::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use self::input::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use self::measure::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use self::notify::*;
