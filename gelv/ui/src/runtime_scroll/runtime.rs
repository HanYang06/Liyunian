//! `ScrollRuntime`：每帧同步、滚轮/键盘/指针路由、焦点滚入、通知刷新与帧截止时间，以及指针按下路由结果 `ScrollPointerPress`。

use std::collections::BTreeMap;
use std::time::Duration;

use crate::focus;
use crate::geometry::{Point, Rect};
use crate::motion::{ReducedMotion, TransitionTokens};
use crate::scroll::{ScrollBarPressOutcome, ScrollBarVisibility, ScrollState};
use crate::scroll_wiring::{
    ScrollNotification, ScrollNotifier, apply_key_scroll, apply_wheel, drag_scrollbar,
    release_scrollbar,
};

use super::frame::{ScrollAreaFrame, scroll_chain_for_point};

/// 滚动子系统的持久运行时状态（每个 `RuntimeCore` 一份）：按共享 `ScrollState` 句柄身份保存
/// `on_scroll` 节流状态机与上次观察到的偏移，跨重建保持（父层句柄不变则节流基线/待通知偏移不丢）。
#[derive(Debug, Default)]
pub(crate) struct ScrollRuntime {
    // 句柄 → `on_scroll` 节流状态机（emit 基线、pending、上次发出时刻）。
    notifiers: BTreeMap<usize, ScrollNotifier>,
    // 句柄 → 上次观察到的偏移（程序化/外部写入检测用；第一次挂载以当时偏移为基线）。
    observed: BTreeMap<usize, Point>,
    // 句柄 → 指针是否靠近该区域滚动条（进入/离开时调用 set_scrollbar_pointer_near 驱动显隐）。
    pointer_near: BTreeMap<usize, bool>,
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
        self.pointer_near.retain(|id, _| live.contains(id));
    }

    /// 推进所有区域的程序化滚动动画（`advance(now)`）：偏移变化的句柄记滚动条活动与 `on_scroll`
    /// 变化；返回是否有偏移变化（有则请求下一帧）。动画期间每帧调用，下一帧截止时间见
    /// [`next_deadline`](Self::next_deadline)。
    pub(crate) fn advance_animations(&mut self, states: &[ScrollState], now: Duration) -> bool {
        let mut changed_any = false;
        for state in states {
            self.ensure(state);
            if state.advance(now) {
                state.note_scrollbar_activity(now);
                self.note_change(state);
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

    /// 指针悬停：把指针所在的**滚动条**（最内层优先，按几何轨道/thumb 判定；即使 `Auto` 滚动条尚未
    /// 显示也算靠近）置为“靠近”（恒显示并重置空闲计时），其余区域取消靠近；返回是否有区域状态
    /// 变化（需要重绘）。指针在内容上时所有区域都离开滚动条（`Auto` 滚动条进入空闲淡出计时）。
    pub(crate) fn hover_pointer(
        &mut self,
        areas: &[ScrollAreaFrame],
        point: Point,
        now: Duration,
    ) -> bool {
        let mut newly_near: Option<usize> = None;
        for index in scroll_chain_for_point(areas, point) {
            if areas[index]
                .geometry
                .scrollbar_hit(ScrollBarVisibility::Always, true, point)
                .is_some()
            {
                newly_near = Some(index);
                break;
            }
        }
        let mut changed = false;
        for (index, area) in areas.iter().enumerate() {
            let id = area.state.handle_id();
            let near = newly_near == Some(index);
            let previous = self.pointer_near.get(&id).copied().unwrap_or(false);
            if near != previous {
                area.state.set_scrollbar_pointer_near(near, now);
                self.pointer_near.insert(id, near);
                changed = true;
            }
        }
        changed
    }

    /// 指针离开窗口/窗口失焦：清除所有区域的“指针靠近滚动条”状态并返回是否有变化。
    pub(crate) fn clear_hover(&mut self, areas: &[ScrollAreaFrame], now: Duration) -> bool {
        let mut changed = false;
        for area in areas {
            let id = area.state.handle_id();
            if self.pointer_near.get(&id).copied().unwrap_or(false) {
                area.state.set_scrollbar_pointer_near(false, now);
                self.pointer_near.insert(id, false);
                changed = true;
            }
        }
        changed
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
