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
//! 2. 布局：运行时用 `scroll_wiring::measure_scroll_area` 量视口/内容、把视口/内容写回共享
//!    `ScrollState`，再对每个已挂载的 `ScrollArea` 调 `scroll_geometry` 得到本帧 `ScrollGeometry`，
//!    填成 [`ScrollAreaFrame`]（预序：外层在前、内层在后）；布局夹取后 `sync_areas(&areas)` 刷新
//!    pending/基线（纯布局收敛不产生 `on_scroll`）。
//! 3. 输入：滚轮 [`ScrollRuntime::wheel_at`]、键盘 [`ScrollRuntime::key_scroll_in_chain`]、滚动条
//!    按下 [`ScrollRuntime::press_at`] → 拖动 [`ScrollRuntime::drag_pointer`] / 释放
//!    [`ScrollRuntime::release_pointer`]、焦点滚入 [`ScrollRuntime::reveal_rect`]；偏移实际变化的
//!    句柄自动记 `on_scroll` 变化。
//! 4. 帧末：`flush_frame(&areas, now, window)` 返回 `(区域下标, ScrollNotification)`；运行时对下标
//!    对应节点的 `on_scroll()` 克隆消息入队（[`scroll_message`]）。
//! 5. 帧调度：`next_deadline(&areas, now, &tokens, reduced_motion, window)` 取滚动条淡出、程序化
//!    动画结束与 `on_scroll` 时间窗口到期时刻的较早者，并入运行时下一帧截止时间；空闲为 `None`。

// 运行时挂接（runtime.rs/adapter/view.rs）随 gpui-scout 的运行时批次合入；当前切片由本模块单元
// 测试与 adapter 独立测试消费。接入后移除本 allow。
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::time::Duration;

use crate::focus;
use crate::geometry::{Point, Rect};
use crate::motion::{ReducedMotion, TransitionTokens};
use crate::scroll::{
    ScrollBarOrientation, ScrollBarPart, ScrollBarPresence, ScrollBarPressOutcome,
    ScrollBarVisibility, ScrollNode, ScrollState,
};
use crate::scroll_wiring::{
    ScrollGeometry, ScrollNotification, ScrollNotifier, apply_key_scroll, apply_wheel,
    drag_scrollbar, release_scrollbar,
};

/// 一个已挂载滚动区域在一帧内的只读快照：共享句柄、本帧最终几何（视口/裁剪、内容、偏移、滚动条
/// 轨道/thumb）与滚动条显示策略。`areas` 按挂载树预序排列（外层在前、内层在后）。
#[derive(Clone, Debug)]
pub(crate) struct ScrollAreaFrame {
    /// 父层持有的共享滚动句柄（与 `ScrollArea::new` 传入的是同一份）。
    pub(crate) state: ScrollState,
    /// 本帧几何（`scroll_wiring::scroll_geometry` 从共享 `ScrollState` 与父布局给的视口矩形算出）。
    pub(crate) geometry: ScrollGeometry,
    /// 滚动条显示策略（`ScrollNode::scrollbar()`；只影响绘制/命中，不改变滚动能力）。
    pub(crate) visibility: ScrollBarVisibility,
}

impl ScrollAreaFrame {
    /// 由状态、几何与显示策略构造帧快照。
    #[must_use]
    pub(crate) fn new(
        state: ScrollState,
        geometry: ScrollGeometry,
        visibility: ScrollBarVisibility,
    ) -> Self {
        Self {
            state,
            geometry,
            visibility,
        }
    }

    /// 该区域的滚动条当前显隐/透明度（`Auto` 按注入时钟、主题 token 与减少动态效果计算）。
    #[must_use]
    pub(crate) fn presence(
        &self,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> ScrollBarPresence {
        self.state.scrollbar_presence(now, tokens, reduced_motion)
    }

    /// 该区域的滚动条命中（先 thumb 后轨道；`Hidden` 不命中、`Auto` 仅 `presence_visible` 时命中；
    /// 不可滚动轴没有几何，自然不命中）。
    #[must_use]
    pub(crate) fn scrollbar_hit(
        &self,
        point: Point,
        presence_visible: bool,
    ) -> Option<(ScrollBarOrientation, ScrollBarPart)> {
        self.geometry
            .scrollbar_hit(self.visibility, presence_visible, point)
    }
}

/// 指针下的滚动链（最内层在前、依次到外层）：所有 `viewport` 包含 `point` 的区域按预序倒序。
///
/// 预序（外层在前）下，倒序即最深/最内层最先消费；没有任何区域包含指针时为空（滚轮不滚动任何容器）。
#[must_use]
pub(crate) fn scroll_chain_for_point(areas: &[ScrollAreaFrame], point: Point) -> Vec<usize> {
    let mut chain: Vec<usize> = areas
        .iter()
        .enumerate()
        .filter(|(_, area)| area.geometry.viewport.contains(point))
        .map(|(index, _)| index)
        .collect();
    chain.reverse();
    chain
}

/// 某个区域的滚动链（该区域自身在前，然后是最近的祖先、更外层）：预序中排在它前面且 `viewport`
/// 包含该区域视口原点的区域视为祖先（嵌套滚动区域的视口位于祖先视口内；并排兄弟互不包含）。
/// 下标越界时返回空链。
#[must_use]
pub(crate) fn scroll_chain_for_area(areas: &[ScrollAreaFrame], index: usize) -> Vec<usize> {
    let Some(area) = areas.get(index) else {
        return Vec::new();
    };
    let origin = area.geometry.viewport.origin;
    let mut chain = vec![index];
    chain.extend(
        (0..index)
            .rev()
            .filter(|&outer| areas[outer].geometry.viewport.contains(origin)),
    );
    chain
}

/// 滚动子系统的持久运行时状态（每个 `RuntimeCore` 一份）：按共享 `ScrollState` 句柄身份保存
/// `on_scroll` 节流状态机与上次观察到的偏移，跨重建保持（父层句柄不变则节流基线/待通知偏移不丢）。
#[derive(Debug, Default)]
pub(crate) struct ScrollRuntime {
    // 句柄 → `on_scroll` 节流状态机（emit 基线、pending、上次发出时刻）。
    notifiers: BTreeMap<usize, ScrollNotifier>,
    // 句柄 → 上次观察到的偏移（程序化/外部写入检测用；第一次挂载以当时偏移为基线）。
    observed: BTreeMap<usize, Point>,
}

impl ScrollRuntime {
    /// 新建空的运行时滚动状态（尚未挂载任何滚动区域）。
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 节点挂载/重建后确保该句柄有 `on_scroll` 节流记录：首次以当前偏移为基线（不触发通知）。
    /// 每个输入/动画动作在改变偏移**之前**调用它，使首次遇到的句柄以变化前的偏移为基线。
    fn ensure(&mut self, state: &ScrollState) -> &mut ScrollNotifier {
        let id = state.handle_id();
        let offset = state.offset();
        self.notifiers
            .entry(id)
            .or_insert_with(|| ScrollNotifier::new(offset))
    }

    /// 记录该句柄偏移发生变化（用户滚动/程序化滚动/动画步进之后调用）：与上次已通知值相同则撤销
    /// pending；同时更新观察到的偏移。滚动条活动（`note_scrollbar_activity`）由输入路径或
    /// [`note_programmatic`](Self::note_programmatic) 记录。
    pub(crate) fn note_change(&mut self, state: &ScrollState) {
        self.ensure(state).note_change(state);
        self.observed.insert(state.handle_id(), state.offset());
    }

    /// 布局前观察 `update`/父层对共享句柄的直接修改（程序化 `scroll_to*` 等）：偏移相对上次观察
    /// 变化时记滚动条活动（`now`）并记 `on_scroll` 变化；返回是否有偏移变化。纯布局夹取由布局后
    /// 的 [`sync_areas`](Self::sync_areas) 处理，不经过这里，因此不触发 `on_scroll`。
    pub(crate) fn note_programmatic(&mut self, states: &[ScrollState], now: Duration) -> bool {
        let mut changed_any = false;
        for state in states {
            let id = state.handle_id();
            let offset = state.offset();
            let previous = self.observed.insert(id, offset);
            self.ensure(state);
            if previous.is_some_and(|previous| previous != offset) {
                state.note_scrollbar_activity(now);
                self.note_change(state);
                changed_any = true;
            }
        }
        changed_any
    }

    /// 布局夹取后的同步：已有 pending 刷新为布局后的最终偏移，没有 pending 时把基线对齐到当前
    /// 偏移（纯布局收敛不产生通知）；同时清掉已不在挂载树上的句柄记录。
    pub(crate) fn sync_areas(&mut self, areas: &[ScrollAreaFrame]) {
        self.prune(areas);
        for area in areas {
            self.ensure(&area.state);
            self.observed
                .insert(area.state.handle_id(), area.state.offset());
            self.ensure(&area.state).sync(&area.state);
        }
    }

    /// 移除已不在挂载树上的句柄记录（重建/滚动区域卸载后调用）。
    pub(crate) fn prune(&mut self, areas: &[ScrollAreaFrame]) {
        let live: std::collections::BTreeSet<usize> =
            areas.iter().map(|area| area.state.handle_id()).collect();
        self.notifiers.retain(|id, _| live.contains(id));
        self.observed.retain(|id, _| live.contains(id));
    }

    /// 推进所有区域的程序化滚动动画（`advance(now)`）：偏移变化的句柄记滚动条活动与 `on_scroll`
    /// 变化；返回是否有偏移变化（有则请求下一帧）。动画期间每帧调用，下一帧截止时间见
    /// [`next_deadline`](Self::next_deadline)。
    pub(crate) fn advance_animations(&mut self, areas: &[ScrollAreaFrame], now: Duration) -> bool {
        let mut changed_any = false;
        for area in areas {
            self.ensure(&area.state);
            if area.state.advance(now) {
                area.state.note_scrollbar_activity(now);
                self.note_change(&area.state);
                changed_any = true;
            }
        }
        changed_any
    }

    /// 滚轮/触控板输入（运行时在指针位置调用）：按指针下的滚动链（[`scroll_chain_for_point`]）
    /// 逐层消费（最内层先、边界传外层、轴独立、不反弹；锁定/不参与链的容器跳过）；偏移实际变化的
    /// 容器记滚动条活动（由 `apply_wheel` 代记）与 `on_scroll` 变化。返回未消费的剩余量（dp）。
    pub(crate) fn wheel_at(
        &mut self,
        areas: &[ScrollAreaFrame],
        point: Point,
        logical_pixels: Point,
        app_scale: f32,
        now: Duration,
    ) -> Point {
        let chain = scroll_chain_for_point(areas, point);
        let states: Vec<ScrollState> = chain
            .iter()
            .map(|&index| areas[index].state.clone())
            .collect();
        let before: Vec<Point> = states.iter().map(ScrollState::offset).collect();
        // 首次遇到的句柄以滚动前的偏移为节流基线（否则首个滚轮会被当成“已在最终值”而不发通知）。
        for state in &states {
            self.ensure(state);
        }
        let leftover = apply_wheel(&states, logical_pixels, app_scale, now);
        for (state, before) in states.iter().zip(before) {
            if state.offset() != before {
                self.note_change(state);
            }
        }
        leftover
    }

    /// 键盘滚动（运行时在焦点目标处调用）：`chain` 是目标所在滚动区域的链（最内层在前，见
    /// [`scroll_chain_for_area`]）；`command` 是焦点子系统交出、未被焦点控件/文本输入消费的
    /// `focus::ScrollCommand`。只让第一个能改变偏移的容器消费（`scroll_by_key` 规则：到边界/轴不
    /// 活动/锁定/不参与链的容器跳过；Page 用各容器自身视口高度；`line_step` 取
    /// `scroll_wiring::scroll_line_step_dp(theme)`）。偏移变化的容器记滚动条活动（`apply_key_scroll`
    /// 代记）与 `on_scroll` 变化。返回消费的 `areas` 下标（从链上第一个可消费者）。
    pub(crate) fn key_scroll_in_chain(
        &mut self,
        areas: &[ScrollAreaFrame],
        chain: &[usize],
        command: focus::ScrollCommand,
        line_step: f64,
        now: Duration,
    ) -> Option<usize> {
        let mut indices = Vec::with_capacity(chain.len());
        let mut states = Vec::with_capacity(chain.len());
        for &index in chain {
            if let Some(area) = areas.get(index) {
                indices.push(index);
                states.push(area.state.clone());
            }
        }
        for state in &states {
            self.ensure(state);
        }
        let consumed = apply_key_scroll(&states, command, line_step, now)?;
        let area_index = *indices.get(consumed)?;
        self.note_change(&areas[area_index].state);
        Some(area_index)
    }

    /// 指针按下路由结果：`area` 是命中的滚动区域（`None` = 未命中任何滚动条，指针留给内容）；
    /// `outcome` 是滚动条模型结果（`Outside` = 未命中滚动条）。
    pub(crate) fn press_at(
        &mut self,
        areas: &[ScrollAreaFrame],
        point: Point,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> ScrollPointerPress {
        for index in scroll_chain_for_point(areas, point) {
            let area = &areas[index];
            let presence = area.presence(now, tokens, reduced_motion);
            if area.scrollbar_hit(point, presence.visible).is_none() {
                continue;
            }
            let before = area.state.offset();
            self.ensure(&area.state);
            let outcome = area.geometry.press_scrollbar(
                &area.state,
                area.visibility,
                presence.visible,
                point,
                now,
            );
            if area.state.offset() != before {
                self.note_change(&area.state);
            }
            return ScrollPointerPress {
                area: Some(index),
                outcome,
            };
        }
        ScrollPointerPress {
            area: None,
            outcome: ScrollBarPressOutcome::Outside,
        }
    }

    /// 拖动滚动条（指针已捕获在 `area`）：离开轨道/窗口仍按指针位置映射并夹到两端；拖动中恒显示
    /// 并记活动。返回偏移是否改变；改变时记 `on_scroll` 变化。
    pub(crate) fn drag_pointer(
        &mut self,
        areas: &[ScrollAreaFrame],
        area: usize,
        point: Point,
        now: Duration,
    ) -> bool {
        let Some(frame) = areas.get(area) else {
            return false;
        };
        self.ensure(&frame.state);
        let changed = drag_scrollbar(&frame.state, point, now);
        if changed {
            self.note_change(&frame.state);
        }
        changed
    }

    /// 释放滚动条拖动（松开指针捕获）；松开后记一次滚动条活动（空闲后按 `ScrollbarFade` 淡出）。
    /// 返回之前是否在拖动（未在拖动时不记活动）。
    #[must_use]
    pub(crate) fn release_pointer(areas: &[ScrollAreaFrame], area: usize, now: Duration) -> bool {
        areas
            .get(area)
            .is_some_and(|frame| release_scrollbar(&frame.state, now))
    }

    /// 焦点滚入（运行时在焦点变化/焦点目标几何变化时调用）：`rect` 是目标矩形（窗口坐标，dp）；
    /// `chain` 是目标所在滚动区域的链（最内层在前，见 [`scroll_chain_for_area`]）。对链上每个区域：
    /// 把矩形换算到内容坐标（`点 − 视口原点 + 当前偏移`）后调用 `scroll_rect_into_view`（最小必要
    /// 滚入、不居中、已完全可见不滚）；内层滚动后目标在屏幕上的位置随偏移反向移动，换算给外层前
    /// 先调整矩形，因此外层只滚让目标可见所需的最小量。返回是否有区域改变了偏移（改变的容器记
    /// 滚动条活动与 `on_scroll` 变化；焦点滚入是程序化滚动，`on_scroll` 触发）。
    pub(crate) fn reveal_rect(
        &mut self,
        areas: &[ScrollAreaFrame],
        chain: &[usize],
        rect: Rect,
        now: Duration,
    ) -> bool {
        let mut target = rect;
        let mut changed_any = false;
        for &index in chain {
            let Some(frame) = areas.get(index) else {
                continue;
            };
            let viewport = frame.geometry.viewport;
            let before = frame.state.offset();
            let content_rect = Rect::new(
                target.origin.x - viewport.origin.x + before.x,
                target.origin.y - viewport.origin.y + before.y,
                target.size.width,
                target.size.height,
            );
            self.ensure(&frame.state);
            if frame.state.scroll_rect_into_view(content_rect) {
                let after = frame.state.offset();
                target.origin = Point::new(
                    target.origin.x - (after.x - before.x),
                    target.origin.y - (after.y - before.y),
                );
                frame.state.note_scrollbar_activity(now);
                self.note_change(&frame.state);
                changed_any = true;
            }
        }
        changed_any
    }

    /// 帧末决定是否发 `on_scroll`：对每个区域先 `flush`（先同步到当前偏移；时间窗口 `window` 内
    /// 距上次发出不足时返回 `None` 并保留 pending，待 [`next_deadline`](Self::next_deadline) 到期）。
    /// 返回 `(区域下标, ScrollNotification)`；`offset` 始终等于发出时 `state.offset()`，因此最后
    /// 一次触发后 `state.offset()` 等于最终偏移；`final_offset` 为真表示发出时没有进行中的动画。
    #[must_use]
    pub(crate) fn flush_frame(
        &mut self,
        areas: &[ScrollAreaFrame],
        now: Duration,
        window: Option<Duration>,
    ) -> Vec<(usize, ScrollNotification)> {
        let mut out = Vec::new();
        for (index, area) in areas.iter().enumerate() {
            let notifier = self.ensure(&area.state);
            if let Some(notification) = notifier.flush(&area.state, now, window) {
                out.push((index, notification));
            }
        }
        out
    }

    /// 下一帧截止时间：所有区域滚动条淡出 deadline、程序化动画结束时刻与 `on_scroll` 时间窗口
    /// 到期时刻的较早者；没有任何待办（无动画、无淡出、无 pending）时为 `None`，空闲不请求帧。
    #[must_use]
    pub(crate) fn next_deadline(
        &self,
        areas: &[ScrollAreaFrame],
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
        window: Option<Duration>,
    ) -> Option<Duration> {
        let mut best: Option<Duration> = None;
        let mut consider = |deadline: Option<Duration>| {
            if let Some(deadline) = deadline {
                best = Some(best.map_or(deadline, |current| current.min(deadline)));
            }
        };
        for area in areas {
            consider(
                area.state
                    .scrollbar_next_deadline(now, tokens, reduced_motion),
            );
            consider(area.state.animation_end());
            if let Some(notifier) = self.notifiers.get(&area.state.handle_id()) {
                consider(notifier.next_deadline(now, window));
            }
        }
        best
    }
}

/// 指针按下路由结果（见 [`ScrollRuntime::press_at`]）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollPointerPress {
    /// 命中的滚动区域下标（`areas` 下标）；`None` 表示未命中任何滚动条（`outcome == Outside`）。
    pub(crate) area: Option<usize>,
    /// 滚动条模型结果：`ThumbDragStarted`（用 `area` 捕获后续拖动）、`TrackPage`（已按页滚动）、
    /// `Ignored`（锁定：消费指针、不滚动）、`Outside`（未命中滚动条，指针留给内容）。
    pub(crate) outcome: ScrollBarPressOutcome,
}

/// 挂载/重建时把 `ScrollArea` 节点的滚动条显示策略写回共享句柄（`set_scrollbar_visibility`）：
/// `scrollbar_presence`/`scrollbar_next_deadline`/`scrollbar_hit` 读的是共享 `ScrollState` 的显隐
/// 策略，节点 builder 的 `.scrollbar(...)` 只存在节点上；运行时在挂载/布局时同步这一次（幂等，
/// 不改变滚动能力；`Hidden` 仍可滚轮/键盘/程序化滚动）。
///
/// 与 `measure_scroll_area` 把轴/视口/内容写回 `ScrollState` 是配套的唯一路径：每次布局调用即可。
pub(crate) fn apply_scrollbar_visibility<M: Clone + 'static>(node: &ScrollNode<M>) {
    node.state().set_scrollbar_visibility(node.scrollbar());
}

/// `on_scroll` 消息模板：节点绑定了回调消息时克隆一份供运行时入队（消息发送/入队不在本模块；
/// 运行时只在 `flush_frame` 给出该区域的 `ScrollNotification` 时调用）。
#[must_use]
pub(crate) fn scroll_message<M: Clone + 'static>(node: &ScrollNode<M>) -> Option<M> {
    node.on_scroll().cloned()
}

#[cfg(test)]
mod tests {
    //! 运行时滚动协议单元测试（纯 CPU，不打开窗口）：链路由（指针最内层优先/键盘单容器）、滚动条
    //! 按下/拖动/释放/锁定/显隐、焦点最小必要滚入（含嵌套时的外层调整）、`on_scroll` 节流与时间
    //! 窗口、动画推进与帧截止时间、跨重建句柄身份、`on_scroll` 消息模板。

    #![allow(clippy::float_cmp, clippy::too_many_lines)]

    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::box_model::Box as LayoutBox;
    use crate::element::Element;
    use crate::geometry::Size;
    use crate::motion::StandardTransition;
    use crate::scroll::{ScrollArea, ScrollAxis};
    use crate::scroll_wiring::{ScrollBarOverlaySpec, scroll_geometry, scroll_line_step_dp};
    use crate::theme::Theme;

    /// 真实仓库主题（与其它单元测试同一路径，不依赖 test-support 特性）。
    fn theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    /// 浮点近似断言。
    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    /// 毫秒时间点。
    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// 设定轴与视口/内容的滚动状态（max 由模型计算、偏移夹取）。
    fn state_for(axis: ScrollAxis, viewport: Size, content: Size) -> ScrollState {
        let state = ScrollState::new();
        state.set_axis(axis);
        state.set_metrics(viewport, content);
        state
    }

    /// 构造一个区域帧快照：几何按 `viewport_rect` 经 `scroll_geometry` 算出（与运行时同一路径）。
    fn frame_for(
        theme: &Theme,
        state: &ScrollState,
        axis: ScrollAxis,
        visibility: ScrollBarVisibility,
        viewport_rect: Rect,
    ) -> ScrollAreaFrame {
        let element: Element<()> = ScrollArea::new(state.clone())
            .axis(axis)
            .scrollbar(visibility)
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("ScrollArea 产出 ScrollNode");
        // 与运行时同一路径：挂载/布局时把节点 builder 的显隐策略写回共享句柄。
        apply_scrollbar_visibility(node);
        let geometry = scroll_geometry(
            node,
            viewport_rect,
            &ScrollBarOverlaySpec::from_theme(theme),
        );
        ScrollAreaFrame::new(state.clone(), geometry, visibility)
    }

    /// 纵向嵌套夹具：外层视口 300×300、内容 300×900（max 600）；内层视口 (20, 20, 200, 100)、
    /// 内容 200×400（max 300）。`areas` 预序 [外层, 内层]；两区域滚动条 Always 显示。
    fn nested_fixture(theme: &Theme) -> (ScrollState, ScrollState, Vec<ScrollAreaFrame>) {
        let outer = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let inner = state_for(
            ScrollAxis::Vertical,
            Size::new(200.0, 100.0),
            Size::new(200.0, 400.0),
        );
        let areas = vec![
            frame_for(
                theme,
                &outer,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                theme,
                &inner,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 100.0),
            ),
        ];
        (outer, inner, areas)
    }

    #[test]
    fn wheel_routes_innermost_first_and_chains_outward() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let (outer, inner, areas) = nested_fixture(&theme);
        // 指针在内层视口内：链 = [内层, 外层]；只在外层：链 = [外层]；之外：空链。
        assert_eq!(
            scroll_chain_for_point(&areas, Point::new(60.0, 60.0)),
            vec![1, 0]
        );
        assert_eq!(
            scroll_chain_for_point(&areas, Point::new(5.0, 5.0)),
            vec![0]
        );
        assert_eq!(
            scroll_chain_for_point(&areas, Point::new(600.0, 600.0)),
            Vec::<usize>::new()
        );
        assert_eq!(scroll_chain_for_area(&areas, 1), vec![1, 0]);
        assert_eq!(scroll_chain_for_area(&areas, 0), vec![0]);
        assert_eq!(scroll_chain_for_area(&areas, 9), Vec::<usize>::new());

        let mut runtime = ScrollRuntime::new();
        // 内层能全部消费：外层不动；内层偏移变化 → 帧末一条通知（offset 等于发出时偏移）。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 80.0),
            1.0,
            ms(10),
        );
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(inner.offset(), Point::new(0.0, 80.0));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        let flushed = runtime.flush_frame(&areas, ms(10), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].0, 1);
        assert_eq!(flushed[0].1.offset, inner.offset());
        assert!(flushed[0].1.final_offset);
        assert!(
            runtime.flush_frame(&areas, ms(10), None).is_empty(),
            "同一帧再 flush 不重复发"
        );
        assert!(
            inner
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible,
            "滚轮滚动记滚动条活动"
        );

        // 内层到底（max 300）后再滚：剩余量传给外层；外层只消费自己范围内的部分。
        inner.scroll_to(Point::new(0.0, 300.0));
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 100.0),
            1.0,
            ms(20),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 300.0));
        assert_eq!(outer.offset(), Point::new(0.0, 100.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        // 指针只在外层：内层不动，外层滚动。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(5.0, 5.0),
            Point::new(0.0, 25.0),
            1.0,
            ms(30),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 300.0));
        assert_eq!(outer.offset(), Point::new(0.0, 125.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        // 指针在两者之外：不滚动任何容器，剩余量原样返回。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(600.0, 600.0),
            Point::new(0.0, 50.0),
            1.0,
            ms(40),
        );
        assert_eq!(leftover, Point::new(0.0, 50.0));
        assert_eq!(outer.offset(), Point::new(0.0, 125.0));
        // 1.25 倍应用缩放：100 逻辑像素 = 80dp。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(5.0, 5.0),
            Point::new(0.0, 100.0),
            1.25,
            ms(50),
        );
        assert_eq!(outer.offset(), Point::new(0.0, 205.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));

        // 锁定的内层不消费：同一指针由外层消费；不参与链的容器同样跳过。
        inner.scroll_to(Point::new(0.0, 0.0));
        inner.set_scroll_locked(true);
        outer.scroll_to(Point::new(0.0, 0.0));
        let _ = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 60.0),
            1.0,
            ms(60),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 0.0), "锁定容器不被滚轮滚动");
        assert_eq!(outer.offset(), Point::new(0.0, 60.0));
        inner.set_scroll_locked(false);
        inner.set_chain_enabled(false);
        let _ = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 20.0),
            1.0,
            ms(70),
        );
        assert_eq!(
            inner.offset(),
            Point::new(0.0, 0.0),
            "chain_enabled=false 的容器不参与滚动链"
        );
        assert_eq!(outer.offset(), Point::new(0.0, 80.0));

        // 轴独立：横向内层消费 x 分量、纵向外层消费 y 分量，剩余横向量不转给纵向外层。
        let h_inner = state_for(
            ScrollAxis::Horizontal,
            Size::new(200.0, 100.0),
            Size::new(260.0, 100.0),
        );
        let v_outer = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let mixed = vec![
            frame_for(
                &theme,
                &v_outer,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                &theme,
                &h_inner,
                ScrollAxis::Horizontal,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 100.0),
            ),
        ];
        let mut mixed_runtime = ScrollRuntime::new();
        let leftover = mixed_runtime.wheel_at(
            &mixed,
            Point::new(60.0, 60.0),
            Point::new(100.0, 40.0),
            1.0,
            ms(80),
        );
        assert_eq!(h_inner.offset(), Point::new(60.0, 0.0));
        assert_eq!(v_outer.offset(), Point::new(0.0, 40.0));
        assert_eq!(leftover, Point::new(40.0, 0.0), "外层纵向，不消费横向剩余");
    }

    #[test]
    fn keyboard_scroll_consumes_one_container_in_chain() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let (outer, inner, areas) = nested_fixture(&theme);
        let mut runtime = ScrollRuntime::new();
        let chain = scroll_chain_for_area(&areas, 1);
        assert_eq!(chain, vec![1, 0]);
        let step = scroll_line_step_dp(&theme);
        assert!(step > 0.0);
        // 内层有空间：内层消费（只滚一个容器），并记滚动条活动。
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(10)
            ),
            Some(1)
        );
        assert_eq!(inner.offset(), Point::new(0.0, step));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        assert!(
            inner
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );
        // 内层到底（max 300）后，同一命令由外层消费。
        inner.scroll_to(Point::new(0.0, 300.0));
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(20)
            ),
            Some(0)
        );
        assert_eq!(inner.offset(), Point::new(0.0, 300.0));
        assert_eq!(outer.offset(), Point::new(0.0, step));
        // PageDown 用各容器自己的视口高度：内层在底部边界，外层从 0 翻一页 = 300。
        outer.scroll_to(Point::new(0.0, 0.0));
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::PageDown,
                step,
                ms(30)
            ),
            Some(0)
        );
        assert_eq!(outer.offset(), Point::new(0.0, 300.0));
        // PageUp：内层有空间时先由内层消费（用内层视口高 100）。
        inner.scroll_to(Point::new(0.0, 150.0));
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::PageUp, step, ms(40)),
            Some(1)
        );
        assert_eq!(
            inner.offset(),
            Point::new(0.0, 50.0),
            "PageUp 按内层视口高 100 翻页"
        );
        // Home/End 只作用于纵向首尾；内层在首/尾时由外层消费。
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(50)),
            Some(1)
        );
        assert_eq!(inner.offset().y, 300.0);
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(60)),
            Some(0)
        );
        assert_eq!(outer.offset().y, 600.0, "外层 End 到 max 600");
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(70)),
            None,
            "都到底后无人消费"
        );
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::Home, step, ms(80)),
            Some(1)
        );
        assert_eq!(inner.offset().y, 0.0);
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::Home, step, ms(90)),
            Some(0)
        );
        assert_eq!(outer.offset().y, 0.0);
        // 轴不匹配：横向键在纵向链上无人消费。
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineLeft,
                step,
                ms(100)
            ),
            None
        );
        // 只有外层的链（焦点目标只属于外层内容）。
        let outer_chain = scroll_chain_for_point(&areas, Point::new(5.0, 5.0));
        assert_eq!(outer_chain, vec![0]);
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &outer_chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(110)
            ),
            Some(0)
        );
        assert_eq!(outer.offset().y, step);
        // 锁定的内层被跳过：外层消费。
        inner.set_scroll_locked(true);
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(120)
            ),
            Some(0)
        );
        assert_eq!(outer.offset().y, 2.0 * step);
        // 键盘滚动导致的偏移变化在帧末发出（offset 等于最终值）。
        let flushed = runtime.flush_frame(&areas, ms(120), None);
        assert!(
            flushed
                .iter()
                .any(|(index, notification)| *index == 0 && notification.offset == outer.offset()),
            "外层键盘滚动应产生 on_scroll 通知"
        );
    }

    #[test]
    fn pointer_press_routes_thumb_track_lock_and_visibility() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let mut runtime = ScrollRuntime::new();
        // 单区域：视口 (0,0,300,100)、内容 300×400（max 300）；Always 显示。
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let thumb_point = Point::new(294.0, 10.0); // 轨道 x 290..298、y 2..98；thumb y 2..26
        let track_point = Point::new(294.0, 80.0); // 轨道空白（thumb 下方）
        // 轨道外：不命中任何滚动条（指针属于内容）。
        let press = runtime.press_at(
            &areas,
            Point::new(100.0, 50.0),
            ms(0),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, None);
        assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
        assert!(!press.outcome.consumes_pointer());
        // 轨道按下：按一页（视口高 100）滚动、消费指针；偏移变化记 on_scroll。
        let press = runtime.press_at(&areas, track_point, ms(10), &tokens, ReducedMotion::Full);
        assert_eq!(press.area, Some(0));
        assert_eq!(
            press.outcome,
            ScrollBarPressOutcome::TrackPage { changed: true }
        );
        assert!(press.outcome.consumes_pointer());
        assert_eq!(state.offset(), Point::new(0.0, 100.0));
        assert!(
            state
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );
        let flushed = runtime.flush_frame(&areas, ms(10), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].0, 0);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 100.0));
        // 回到顶部后按 thumb：开始拖动（本次不滚动），消费指针。
        state.scroll_to(Point::new(0.0, 0.0));
        let press = runtime.press_at(&areas, thumb_point, ms(20), &tokens, ReducedMotion::Full);
        assert_eq!(press.area, Some(0));
        assert_eq!(press.outcome, ScrollBarPressOutcome::ThumbDragStarted);
        assert!(press.outcome.consumes_pointer());
        assert!(state.is_dragging_scrollbar());
        assert_eq!(state.offset(), Point::new(0.0, 0.0));
        // 拖动：抓取点 8、余量 72；y=46 → 0.5 → 150dp；离开轨道/窗口仍继续追踪并夹到两端。
        assert!(runtime.drag_pointer(&areas, 0, Point::new(294.0, 46.0), ms(30)));
        approx(state.offset().y, 150.0);
        assert!(runtime.drag_pointer(&areas, 0, Point::new(-200.0, 82.0), ms(40)));
        approx(state.offset().y, 300.0);
        assert!(runtime.drag_pointer(&areas, 0, Point::new(900.0, -50.0), ms(50)));
        approx(state.offset().y, 0.0);
        // 拖动不改变视口/内容/最大范围（overlay 不占内容布局、不引起重排）。
        assert_eq!(state.viewport(), Size::new(300.0, 100.0));
        assert_eq!(state.content_size(), Size::new(300.0, 400.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 300.0));
        // 越界区域下标：拖动/释放安全返回 false。
        assert!(!runtime.drag_pointer(&areas, 9, Point::new(294.0, 46.0), ms(55)));
        assert!(!ScrollRuntime::release_pointer(&areas, 9, ms(55)));
        // 松开：释放拖动并记活动；再松开不记；之后的移动不再改变偏移。
        assert!(ScrollRuntime::release_pointer(&areas, 0, ms(60)));
        assert!(!state.is_dragging_scrollbar());
        assert!(!runtime.drag_pointer(&areas, 0, Point::new(294.0, 46.0), ms(61)));
        assert!(!ScrollRuntime::release_pointer(&areas, 0, ms(62)));
        // 拖动与松开的最终偏移在帧末发出（offset 等于发出时偏移）。
        let flushed = runtime.flush_frame(&areas, ms(62), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, state.offset());
        // 锁定：按 thumb/轨道 → Ignored（消费指针、不滚动、不开始拖动、不记滚动条活动）。
        let locked = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        locked.set_scroll_locked(true);
        let locked_areas = vec![frame_for(
            &theme,
            &locked,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        for point in [thumb_point, track_point] {
            let press =
                runtime.press_at(&locked_areas, point, ms(70), &tokens, ReducedMotion::Full);
            assert_eq!(press.area, Some(0));
            assert_eq!(press.outcome, ScrollBarPressOutcome::Ignored);
            assert!(press.outcome.consumes_pointer());
        }
        assert!(!locked.is_dragging_scrollbar());
        assert_eq!(locked.offset(), Point::new(0.0, 0.0));
        // Hidden 不命中、不拦截内容点击；Auto 未显示（无活动）时也不命中，活动后命中。
        let hidden_state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let hidden_areas = vec![frame_for(
            &theme,
            &hidden_state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let press = runtime.press_at(
            &hidden_areas,
            thumb_point,
            ms(80),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, None);
        assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
        assert!(!press.outcome.consumes_pointer());
        let auto_state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let auto_areas = vec![frame_for(
            &theme,
            &auto_state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Auto,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let press = runtime.press_at(
            &auto_areas,
            thumb_point,
            ms(90),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, None, "Auto 不可见时不命中滚动条");
        assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
        auto_state.note_scrollbar_activity(ms(90));
        let press = runtime.press_at(
            &auto_areas,
            thumb_point,
            ms(90),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, Some(0));
        assert_eq!(press.outcome, ScrollBarPressOutcome::ThumbDragStarted);
        assert!(press.outcome.consumes_pointer());
    }

    #[test]
    fn focus_reveal_is_minimal_and_adjusts_outer_after_inner() {
        let theme = theme();
        let mut runtime = ScrollRuntime::new();
        // 外层视口 (0,0,300,300)、内容 300×900（max 600）；内层视口 (20,20,200,100)、内容 200×400（max 300）。
        let outer = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let inner = state_for(
            ScrollAxis::Vertical,
            Size::new(200.0, 100.0),
            Size::new(200.0, 400.0),
        );
        let areas = vec![
            frame_for(
                &theme,
                &outer,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                &theme,
                &inner,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 100.0),
            ),
        ];
        let chain = scroll_chain_for_area(&areas, 1);
        // 已完全可见：不滚动、不产生通知。
        assert!(!runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 30.0, 80.0, 20.0), ms(10)));
        assert_eq!(inner.offset(), Point::new(0.0, 0.0));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        assert_eq!(runtime.flush_frame(&areas, ms(10), None), Vec::new());
        // 目标在内层视口下方（窗口 y 260..280）：内层最小必要滚入（底边 260 → 视口底 100 → 偏移 160，
        // 不居中）；滚完后目标位于内层视口内（窗口 100..120），外层无需再滚。
        assert!(runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 260.0, 80.0, 20.0), ms(20)));
        approx(inner.offset().y, 160.0);
        assert_eq!(
            outer.offset(),
            Point::new(0.0, 0.0),
            "目标已在内层视口内，外层不滚"
        );
        // 目标在内层视口上方（窗口 y 0..10）：向上最小滚入（顶部对齐视口顶边 → 偏移 140）。
        assert!(runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 0.0, 80.0, 10.0), ms(30)));
        approx(inner.offset().y, 140.0);
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));

        // 内层视口部分超出外层视口底边（内层窗口 20..320、外层视口 0..300）：
        // 目标窗口 y 500..520 → 内层滚 200（底边 500 → 视口底 300），目标窗口变为 300..320；
        // 外层按内层滚动后的窗口位置只需再滚 20（若用旧矩形会误滚 220）。
        let outer2 = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let inner2 = state_for(
            ScrollAxis::Vertical,
            Size::new(200.0, 300.0),
            Size::new(200.0, 1000.0),
        );
        let areas2 = vec![
            frame_for(
                &theme,
                &outer2,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                &theme,
                &inner2,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 300.0),
            ),
        ];
        let chain2 = scroll_chain_for_area(&areas2, 1);
        assert!(runtime.reveal_rect(&areas2, &chain2, Rect::new(30.0, 500.0, 80.0, 20.0), ms(40)));
        approx(inner2.offset().y, 200.0);
        approx(outer2.offset().y, 20.0);
        // 焦点滚入是程序化滚动：两处偏移变化都发 on_scroll，offset 等于最终值、final_offset=true。
        let flushed = runtime.flush_frame(&areas2, ms(40), None);
        assert_eq!(flushed.len(), 2);
        for (index, notification) in &flushed {
            let state = if *index == 0 { &outer2 } else { &inner2 };
            assert_eq!(notification.offset, state.offset());
            assert!(notification.final_offset);
        }
        // 再次滚入同一目标：已可见，不重复滚动、不发通知。
        assert!(!runtime.reveal_rect(&areas2, &chain2, Rect::new(30.0, 280.0, 80.0, 20.0), ms(50)));
        assert_eq!(runtime.flush_frame(&areas2, ms(50), None), Vec::new());
    }

    #[test]
    fn notifier_window_deadlines_and_animation() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Auto,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut runtime = ScrollRuntime::new();
        // 挂载/首帧布局建立基线（当前偏移 0）；之后 update 的程序化滚动才被观察为“变化”。
        runtime.sync_areas(&areas);
        // 空闲：无动画、无滚动条活动、无 pending → 无截止时间（不请求帧）。
        assert_eq!(
            runtime.next_deadline(&areas, ms(0), &tokens, ReducedMotion::Full, None),
            None
        );

        // 程序化修改（update 里 scroll_to）：布局前观察 → 记滚动条活动与 on_scroll 变化。
        state.scroll_to(Point::new(0.0, 50.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1000)));
        assert!(
            state
                .scrollbar_presence(ms(1000), &tokens, ReducedMotion::Full)
                .visible,
            "程序化滚动被观察后滚动条显示"
        );
        let window = Some(ms(100));
        let flushed = runtime.flush_frame(&areas, ms(1000), window);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 50.0));
        state.scroll_to(Point::new(0.0, 80.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1050)));
        assert!(
            !runtime.note_programmatic(std::slice::from_ref(&state), ms(1060)),
            "偏移未变不重复观察"
        );
        assert!(
            runtime.flush_frame(&areas, ms(1050), window).is_empty(),
            "时间窗口内不发，保留 pending"
        );
        // 下一帧截止时间：notifier 窗口到期 1100（滚动条空闲 2050 更晚）→ 取较早者 1100。
        assert_eq!(
            runtime.next_deadline(&areas, ms(1050), &tokens, ReducedMotion::Full, window),
            Some(ms(1100))
        );
        state.scroll_to(Point::new(0.0, 90.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1080)));
        let flushed = runtime.flush_frame(&areas, ms(1100), window);
        assert_eq!(flushed.len(), 1);
        assert_eq!(
            flushed[0].1.offset,
            Point::new(0.0, 90.0),
            "到期发出最新偏移"
        );
        assert!(!runtime.note_programmatic(std::slice::from_ref(&state), ms(1101)));
        assert_eq!(runtime.flush_frame(&areas, ms(1101), window), Vec::new());
        // 滚动条淡出：最后活动在 1080 → 空闲结束 2080，之后按 ScrollbarFade（fast=90ms）淡出到 2170。
        assert_eq!(
            runtime.next_deadline(&areas, ms(1101), &tokens, ReducedMotion::Full, None),
            Some(ms(2080))
        );
        let fade_end =
            ms(2080) + tokens.duration(StandardTransition::ScrollbarFade.timing().duration());
        assert_eq!(fade_end, ms(2170));
        assert_eq!(
            runtime.next_deadline(&areas, ms(2080), &tokens, ReducedMotion::Full, None),
            Some(fade_end)
        );
        assert!(
            !state
                .scrollbar_presence(fade_end, &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            runtime.next_deadline(&areas, fade_end, &tokens, ReducedMotion::Full, None),
            None,
            "淡出结束且无 pending → 空闲"
        );

        // 程序化动画（用 Hidden 滚动条避免淡出截止时间干扰）：推进、通知 final_offset、动画结束截止时间。
        let anim = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let anim_areas = vec![frame_for(
            &theme,
            &anim,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut anim_runtime = ScrollRuntime::new();
        assert_eq!(
            anim_runtime.next_deadline(&anim_areas, ms(2000), &tokens, ReducedMotion::Full, None),
            None
        );
        let started = anim.scroll_to_animated(
            Point::new(0.0, 200.0),
            &tokens,
            ReducedMotion::Full,
            ms(2000),
        );
        assert!(started, "Full 模式下应启动 ScrollTo 动画");
        let end = anim.animation_end().expect("动画有结束时刻");
        assert!(end > ms(2000));
        assert_eq!(
            anim_runtime.next_deadline(&anim_areas, ms(2000), &tokens, ReducedMotion::Full, None),
            Some(end),
            "动画期间截止时间为动画结束时刻"
        );
        assert!(anim_runtime.advance_animations(&anim_areas, ms(2040)));
        let mid = anim.offset();
        assert!(mid.y > 0.0 && mid.y < 200.0);
        let flushed = anim_runtime.flush_frame(&anim_areas, ms(2040), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, mid);
        assert!(!flushed[0].1.final_offset, "动画中间帧 final_offset=false");
        assert_eq!(
            anim_runtime.next_deadline(&anim_areas, ms(2040), &tokens, ReducedMotion::Full, None),
            Some(end)
        );
        // 到达终点：advance 落到目标并结束动画 → 最终通知 final_offset=true、偏移为最终值。
        assert!(anim_runtime.advance_animations(&anim_areas, end + ms(1)));
        assert_eq!(anim.offset(), Point::new(0.0, 200.0));
        assert!(!anim.is_animating());
        let flushed = anim_runtime.flush_frame(&anim_areas, end + ms(1), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 200.0));
        assert!(flushed[0].1.final_offset);
        assert_eq!(
            anim_runtime.next_deadline(
                &anim_areas,
                end + ms(1),
                &tokens,
                ReducedMotion::Full,
                None
            ),
            None,
            "动画结束且无滚动条淡出/无 pending → 空闲"
        );
        // 无动画时 advance 不改变偏移、不请求帧。
        assert!(!anim_runtime.advance_animations(&anim_areas, end + ms(50)));
    }

    #[test]
    fn layout_clamp_does_not_trigger_on_scroll_and_flush_reports_clamped_offset() {
        let theme = theme();
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut runtime = ScrollRuntime::new();
        // 首帧布局建立基线（偏移 0）；程序化滚到 120 并发出（基线 = 120）。
        runtime.sync_areas(&areas);
        state.scroll_to(Point::new(0.0, 120.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3000)));
        assert_eq!(runtime.flush_frame(&areas, ms(3000), None).len(), 1);
        // 布局把内容缩短（max 5）：偏移夹取到 5（未调用 note_programmatic）→ 纯布局收敛不触发。
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0));
        assert_eq!(state.offset(), Point::new(0.0, 5.0));
        runtime.sync_areas(&areas);
        assert!(
            runtime.flush_frame(&areas, ms(3010), None).is_empty(),
            "纯布局夹取不触发 on_scroll"
        );
        // 内容恢复后程序化滚到 120 并发出；再改到 200（pending），布局夹取到 5：
        // flush 先同步到夹取后的最终偏移，发出的是 5（不是旧 pending 的 200）。
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        state.scroll_to(Point::new(0.0, 120.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3020)));
        assert_eq!(runtime.flush_frame(&areas, ms(3020), None).len(), 1);
        state.scroll_to(Point::new(0.0, 200.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3030)));
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0)); // 偏移夹到 5
        assert_eq!(state.offset(), Point::new(0.0, 5.0));
        runtime.sync_areas(&areas);
        let flushed = runtime.flush_frame(&areas, ms(3040), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(
            flushed[0].1.offset,
            Point::new(0.0, 5.0),
            "布局夹取后发出的是最终偏移"
        );
    }

    #[test]
    fn rebuild_keeps_notifier_by_handle_identity_and_prune_drops_unmounted() {
        let theme = theme();
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut runtime = ScrollRuntime::new();
        runtime.sync_areas(&areas);
        state.scroll_to(Point::new(0.0, 40.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(10)));
        assert_eq!(runtime.flush_frame(&areas, ms(10), None).len(), 1);
        // 重建：同一句柄的新帧快照（父层持有同一 ScrollState）；节流基线不丢、不重复通知。
        let rebuilt = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        runtime.sync_areas(&rebuilt);
        assert!(
            runtime.flush_frame(&rebuilt, ms(20), None).is_empty(),
            "重建后基线保留，不重复通知"
        );
        assert_eq!(
            state.offset(),
            Point::new(0.0, 40.0),
            "父层句柄跨重建保持偏移"
        );
        // 卸载后 prune 清掉记录；同一句柄重新挂载时以当前偏移为基线（不补发离线期间的修改）。
        runtime.sync_areas(&[]);
        state.scroll_to(Point::new(0.0, 80.0));
        runtime.sync_areas(&rebuilt);
        assert!(
            runtime.flush_frame(&rebuilt, ms(30), None).is_empty(),
            "重新挂载只对齐基线，不补发"
        );
        // 新句柄（不同 ScrollState 实例）不与旧句柄共享记录。
        let other = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        assert_ne!(other.handle_id(), state.handle_id());
        let other_areas = vec![frame_for(
            &theme,
            &other,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        runtime.sync_areas(&other_areas);
        other.scroll_to(Point::new(0.0, 60.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&other), ms(40)));
        let flushed = runtime.flush_frame(&other_areas, ms(40), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 60.0));
    }

    #[test]
    fn scroll_message_clones_node_template() {
        #[derive(Clone, Debug, PartialEq)]
        enum Msg {
            Scrolled,
        }
        let with: Element<Msg> = ScrollArea::new(ScrollState::new())
            .on_scroll(Msg::Scrolled)
            .child(LayoutBox::new())
            .into();
        let node = with.as_scroll().expect("ScrollArea 产出 ScrollNode");
        assert_eq!(scroll_message(node), Some(Msg::Scrolled));
        let without: Element<Msg> = ScrollArea::new(ScrollState::new())
            .child(LayoutBox::new())
            .into();
        let node = without.as_scroll().expect("ScrollArea 产出 ScrollNode");
        assert_eq!(scroll_message(node), None);

        // 节点 builder 的 `.scrollbar(...)` 只存在节点上：挂载时写回共享句柄后 presence/deadline 一致。
        let state = ScrollState::new();
        let hidden: Element<()> = ScrollArea::new(state.clone())
            .scrollbar(ScrollBarVisibility::Hidden)
            .child(LayoutBox::new())
            .into();
        let node = hidden.as_scroll().expect("ScrollArea 产出 ScrollNode");
        assert_eq!(
            state.scrollbar_visibility(),
            ScrollBarVisibility::Auto,
            "同步前是句柄默认值"
        );
        apply_scrollbar_visibility(node);
        assert_eq!(state.scrollbar_visibility(), ScrollBarVisibility::Hidden);
        let always: Element<()> = ScrollArea::new(state.clone())
            .scrollbar(ScrollBarVisibility::Always)
            .child(LayoutBox::new())
            .into();
        let node = always.as_scroll().expect("ScrollArea 产出 ScrollNode");
        apply_scrollbar_visibility(node);
        assert_eq!(state.scrollbar_visibility(), ScrollBarVisibility::Always);
    }
}
