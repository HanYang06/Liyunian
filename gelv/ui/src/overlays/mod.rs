//! 浮层、锚定与层级：平台无关模型与公开原语。
//!
//! 设计依据：[overlays.md](../../../docs/design/liyunian-gelv/overlays.md)（`3 层级、`4 定位、`5 模态、
//! `6 生命周期与关闭、`7 焦点与键盘约定）、[toast.md](../../../docs/design/liyunian-gelv/toast.md)（队列、
//! 堆叠、模态暂缓、计时、live 播报）、[component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md)
//! `3.4/`6.4/`6.7、[2026-12-26-component-api-contract.md](../../../docs/notes/2026-12-26/2026-12-26-component-api-contract.md)
//! `4 共享类型与 `5.5 组件调用形状。本模块只做平台无关的模型与公开原语：不做 GPUI 绘制/事件、不做运行时
//! 挂载/宿主提升/输入路由（由浮层接线任务与运行时任务消费本模块的纯状态机）。
//!
//! # 交付范围
//!
//! - **共享闭集类型**：[`DismissReason`]、[`OverlaySide`]、[`OverlayAlign`]、[`OverlayPlacement`]（非模态/模态
//!   浮层的首选位置）、[`ToastEndReason`]、[`ToastId`]（宿主分配身份），全部可跨 crate 重导出。
//! - **定位数学**（[`place_overlay`]）：输入锚点最终矩形、浮层测量尺寸、可用视口与安全边距（token 解析值或
//!   调用方传入 dp）、首选位置；输出最终矩形、有效 side/align、是否翻转/平移、最大宽高（内容内部滚动，不挤压
//!   变形）。纯函数，不读时钟、不改浮层内部状态；锚点/视口/DPI 变化时由运行时重新调用（[`OverlayHost::reposition`]）。
//! - **层级与浮层宿主**（[`OverlayHost`]）：窗口级浮层条目（key、层、父链、打开顺序、状态、锚点、定位结果、
//!   dismiss 策略、焦点策略）；有效排序按 layer token 值小在下大在上、同层后开在上、子浮层排在父链之上；
//!   计算语义可见性、inert 集合、可接收输入的链与指针命中；模态打开时其下所有层对指针/键盘/辅助技术不可达。
//! - **生命周期与关闭**：`Closed -> Opening -> Open -> Closing -> Closed`；打开先测尺寸定位再显示（模型里
//!   [`OverlayHost::open`] 只登记 Opening，运行时在首帧展示后调 [`OverlayHost::show`] 建立焦点/语义）；
//!   Closing 不接受激活、退场结束由 [`OverlayHost::finish_close`] 移除；中断退场再打开不叠加实例；
//!   防误触（打开那次 press 的 release 不算外部点击、点锚点切换关闭、遮罩刚出现不把打开点击转成关闭）；
//!   每次关闭请求只返回一个 [`DismissIntent`]，覆盖全部 DismissReason。
//! - **焦点与键盘联动**：模态用 [`FocusModel::open_scope`] + `trap(true)` 建立焦点陷阱与初始焦点；非模态
//!   按 [`OverlayFocusPolicy`] 的 `move_focus` 决定是否移动焦点、不建陷阱；Esc/Tab 离开由 `focus` 模块的
//!   [`KeyDispatcher`] 产生 `KeyCommand::DismissOverlay { scope }`，运行时交给
//!   [`OverlayHost::request_dismiss_for_scope`]（Esc -> [`DismissReason::Escape`]；非模态 Tab 离开 ->
//!   [`DismissReason::Programmatic`]，因为 DismissReason 无 TabOut 变体）；关闭时 [`FocusModel::close_scope`]
//!   归还 opener 或按回退链落点；Tooltip 不抢焦点（非交互、`move_focus(false)`）。
//! - **Tooltip 显示模型**（[`TooltipState`]）：hover 延迟（[`TOOLTIP_SHOW_DELAY`] = 400ms，设计未规定数值，
//!   由本任务冻结）、键盘焦点可立即显示、离开/失焦/Esc/锚点丢失立即隐藏；"同一时间最多显示一个 Tooltip"
//!   由运行时协调。
//! - **Toast 宿主模型**（[`ToastHostState`] 投递句柄 + [`ToastHostModel`] 队列/堆叠/计时/模态暂缓/live 播报）：
//!   可见 ≤3、等待 FIFO ≤16（满丢最早等待项，按 HostCleared 结束且不播报、不触发动作）、模态期间只有
//!   无动作且无关闭按钮的信息型可显示、可见可交互 Toast 模态打开时以冻结剩余时长进入 ≤3 的暂缓区并在
//!   模态全关后优先于等待队列恢复且不重播；默认时长 4s / 带动作 8s；悬停/焦点/窗口失活暂停，全部解除后
//!   从剩余继续；减少动态效果不改计时、退场立即结束；结束立即 Closing、退场结束才移除；动作事件只发一次
//!   并按 ActionTriggered 结束；live 等级由 tone 唯一决定（info/success/warning -> polite，danger -> assertive）。
//! - **公开原语**（冻结的 builder 名与调用形状，见 overlays.md 的「公开原语 API（冻结）」章节）：
//!   [`Popup`]（非模态浮层：trigger + open + content + placement + dismiss_on_outside_press + focus_content +
//!   on_open_change/on_dismiss）、[`Modal`]（模态：title + content + description + show_close_button +
//!   dismiss_on_escape + dismiss_on_outside_press + on_open_change/on_dismiss）、[`Tooltip`]（trigger + text）、
//!   [`ToastHost`]（new(state).on_remove(map)）。原语产出 [`Element<M>`]，crate 内节点类型实现
//!   `ElementNode<M>` 且保持 `pub(crate)`；运行时用 `element.node().as_any().downcast_ref::<...>()` 取节点。
//! - **与 M5 组件的映射**：Popover/Menu/Select 落到 `Popup`（Menu/Select 的 `focus_content(true)` 与 roving
//!   语义由 M5 附着）；Dialog 落到 `Modal`（title 为可见标题兼可访问名称，body/actions 合成 content）；Tooltip
//!   落到 `Tooltip` + [`TooltipState`]（可见性瞬态）；Toast 落到 [`ToastSpec`]（M5 `Toast<M>` 转成 spec 后
//!   投递）与 `ToastHost`/`ToastHostState`；每条 Toast 的 `on_remove` 由 `ToastHost::on_remove` 映射成消息。
//!
//! # 回调组合规则（契约 `3.3）
//!
//! 组件原语只携带映射闭包；**打开请求**只走 `on_open_change(true)`（[`PopupNode::open_message`] /
//! [`ModalNode::open_message`]）；**关闭请求**由运行时凭 [`DismissIntent`] 调节点上的 `dismiss_message(reason)`：
//! 设了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`——同一次关闭请求只发一个
//! 关闭事件。原语自身不改业务 `open` 状态；父层拥有 `open` 并在下一次渲染把它传回组件。
//!
//! # 与运行时接线任务的交接
//!
//! - 运行时遍历元素树：`element.node().kind()` 为 `"popup"`/`"modal"`/`"tooltip"`/`"toast-host"`，用
//!   `as_any().downcast_ref::<PopupNode<M>>()` 等取节点；节点上有 `children()`（Popup: [trigger, content]；
//!   Modal: [content]；Tooltip: [trigger]；ToastHost: 无）与 `open/placement/...` 只读字段（`pub(crate)`）。
//! - 运行时持有一个窗口级 [`OverlayHost`]、一个 [`ToastHostModel`]（由 `ToastHostState` 句柄构造）与
//!   [`FocusModel`]；渲染时按 [`OverlayHost::effective_order`] 自下而上绘制，把 [`OverlayHost::info`] 的定位
//!   矩形交给布局；按 `semantic_visible`/`inert_overlays` 同步语义树。
//! - 指针：先 [`OverlayHost::outside_press`]（同一次 press 的 sequence 由适配层传入、release 沿用），返回 Some
//!   意图则消费本次 press；否则按 [`OverlayHost::pointer_target`] 路由；背景 [`OverlayHost::background_inert`] 时
//!   不把点击送给页面。键盘：`KeyDispatcher::dispatch` 的 `KeyCommand::DismissOverlay { scope }` ->
//!   [`OverlayHost::request_dismiss_for_scope`]；关闭父浮层时再 [`OverlayHost::close_descendants`] 取全部子浮层
//!   意图（每个浮层只收到一次关闭事件）。
//! - 生命周期：`open` 后布局测量得到 [`PositionRequest`] -> [`place_overlay`] -> `show`（首帧后）-> 退场结束
//!   `finish_close`；锚点卸载调 `anchor_lost`；滚动/resize/DPI 变化调 `reposition`（不改状态、焦点与顺序）。
//! - Toast：`ToastHostModel::tick(now)` 返回 [`ToastHostEvent`]（Announce -> 语义 live region 子节点；Action ->
//!   动作消息；Removed -> `on_remove` 的 `map(id, reason)` 消息）；`next_deadline` 参与运行时计时器调度；
//!   悬停/焦点/窗口失活/模态分别调 `set_hovered`/`set_focused`/`set_window_active`/`set_modal_open`；
//!   可交互 Toast 的控件追加在窗口焦点顺序末尾（`visible_ids` 为视觉顺序最早到最新，每条内先动作后关闭）；
//!   模态打开时把 Toast 区域的 `OverlayOptions::interactive` 设为 `false`（信息型在模态下仍语义可见），
//!   模态全关且存在可交互 Toast 时设回 `true`。
//! - `AccessibleName`（m4-layout 的 `src/accessible_name.rs`）尚未合入 main 时，本模块的标题/提示文本参数用
//!   `impl Into<String>`；合入后由 M5 组件负责转换，或在接线任务里按需替换为 `impl Into<AccessibleName>`。

mod builders;
mod host;
mod layers;
mod placement;
mod toast;
mod tooltip;

#[cfg(test)]
mod tests;

#[allow(clippy::wildcard_imports)]
pub use builders::*;
pub(crate) use builders::{ModalNode, PopupNode, ToastHostNode, TooltipNode};
#[allow(clippy::wildcard_imports)]
pub use host::*;
#[allow(clippy::wildcard_imports)]
pub use layers::*;
#[allow(clippy::wildcard_imports)]
pub use placement::*;
#[allow(clippy::wildcard_imports)]
pub use toast::*;
#[allow(clippy::wildcard_imports)]
pub use tooltip::*;
