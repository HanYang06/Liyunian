//! 滚动子系统的运行时协议（crate 私有，不依赖 GPUI）：挂载树每帧的滚动区域快照、滚轮/键盘/滚动条
//! 指针路由、焦点滚入、`on_scroll` 节流与帧截止时间。
//!
//! 供 `runtime.rs` 与 `adapter/view.rs` 在挂载 `ScrollArea` 节点后调用：本模块只做纯逻辑（不绘制、
//! 不调度 GPUI 帧、不执行回调、不入队消息）。每个 `ScrollArea` 的共享 `ScrollState` 由父层持有；
//! 运行时按 `ScrollState::handle_id` 把 `on_scroll` 节流状态与观察到的偏移跨重建绑定到该句柄。
//!
//! # 一帧的调用顺序（运行时）
//!
//! 1. 重建后布局前：`ScrollRuntime::note_programmatic(&states, now)` 观察 `update`/父层对偏移的
//!    直接修改（偏移变化 → 记滚动条活动与 `on_scroll` 变化）；`advance_animations(areas, now)` 推进
//!    程序化动画（偏移变化同样记活动与变化）。
//! 2. 布局：`ScrollArea` 降成带 [`ScrollViewportLayout`] 的占位 Box，其 `arrange` 在 Box 布局里按滚动
//!    内容约束排布内容偏移/裁剪（视口/内容写回共享 `ScrollState`）；布局完成后运行时按挂载路径取占位盒
//!    矩形与有效可见区域，用 `scroll_wiring::geometry_for_state` 得到本帧 `ScrollGeometry`，填成
//!    [`ScrollAreaFrame`]（预序：外层在前、内层在后）；布局夹取后 `sync_areas(&areas)` 刷新 pending/基线
//!    （纯布局收敛不产生 `on_scroll`）。
//! 3. 输入：滚轮 [`ScrollRuntime::wheel_at`]、键盘 [`ScrollRuntime::key_scroll_in_chain`]、滚动条
//!    按下 [`ScrollRuntime::press_at`] → 拖动 [`ScrollRuntime::drag_pointer`] / 释放
//!    [`ScrollRuntime::release_pointer`]、焦点滚入 [`ScrollRuntime::reveal_rect`]；偏移实际变化的
//!    句柄自动记 `on_scroll` 变化。
//! 4. 帧末：`flush_frame(&areas, now, window)` 返回 `(区域下标, ScrollNotification)`；运行时对下标
//!    对应节点的 `on_scroll()` 克隆消息入队（[`scroll_message`]）。
//! 5. 帧调度：`next_deadline(&areas, now, &tokens, reduced_motion, window)` 取滚动条淡出、程序化
//!    动画结束与 `on_scroll` 时间窗口到期时刻的较早者，并入运行时下一帧截止时间；空闲为 `None`。

mod frame;
mod layout;
mod runtime;

#[cfg(test)]
mod tests;

#[allow(clippy::wildcard_imports)]
pub(crate) use self::frame::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use self::layout::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use self::runtime::*;
