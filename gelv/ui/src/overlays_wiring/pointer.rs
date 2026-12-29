//! 指针悬停/窗口激活与过渡槽位辅助。

use std::collections::BTreeSet;
use std::time::Duration;

use crate::focus::FocusModel;
use crate::geometry::Point;
use crate::motion::StandardTransition;
use crate::overlays::{OverlayKey, OverlayState, ToastId, ToastStatus, TooltipPhase};

#[allow(clippy::wildcard_imports)]
use super::*;
impl<M: Clone + 'static> OverlayWiring<M> {
    /// 指针点处悬停的 Tooltip 声明键：触发者锚点包含该点、且当前没有模态遮挡（有模态时只允许落在可交互
    /// 浮层内容/Toast 表面上的点，即模态内容里的触发者）。
    #[must_use]
    pub(crate) fn hovered_tooltip_at(&self, point: Point) -> Option<OverlayKey> {
        let modal_open = self.host.background_inert();
        if modal_open && self.host.pointer_target(point).is_none() {
            return None;
        }
        let mut found: Option<OverlayKey> = None;
        for (key, slot) in &self.slots {
            if !matches!(slot.kind, OverlayKind::Tooltip { .. }) {
                continue;
            }
            if self
                .tooltips
                .get(key)
                .is_some_and(|state| state.phase() != TooltipPhase::Hidden)
                || self.host.state(key) != OverlayState::Closed
            {
                if slot.anchor.is_some_and(|anchor| anchor.contains(point)) {
                    found = Some(key.clone());
                }
            } else if slot.anchor.is_some_and(|anchor| anchor.contains(point)) {
                found = Some(key.clone());
            }
        }
        found
    }

    /// 指针位置变化（带时钟）：先在旧悬停状态下把计时推进到 `now`（结清到此刻的经过时长），再切换悬停输入；
    /// 返回要发送的消息（可能没有）。否则冻结时钟下长时间悬停后离开会把整段停驻时间算进倒计时。
    pub(crate) fn pointer_hover_at(
        &mut self,
        now: Duration,
        point: Option<Point>,
        focus: &mut FocusModel,
    ) -> (bool, Vec<M>) {
        let messages = self.tick(now, focus);
        let changed = self.pointer_hover(point);
        (changed, messages)
    }

    /// 窗口激活状态变化（带时钟）：先在旧状态下把计时推进到 `now`，再切换窗口激活（失活暂停/恢复继续）；
    /// 返回要发送的消息（可能没有）。
    pub(crate) fn set_window_active_at(
        &mut self,
        active: bool,
        now: Duration,
        focus: &mut FocusModel,
    ) -> Vec<M> {
        let messages = self.tick(now, focus);
        self.window_active = active;
        messages
    }

    /// 指针位置变化（移动/离开）：更新 Tooltip 悬停输入与 Toast 悬停（暂停计时）；返回是否需要重绘/帧。
    pub(crate) fn pointer_hover(&mut self, point: Option<Point>) -> bool {
        let mut changed = false;
        let hovered_tip = point.and_then(|point| self.hovered_tooltip_at(point));
        if hovered_tip != self.tooltip_hover {
            self.tooltip_hover = hovered_tip;
            changed = true;
        }
        let hovered: BTreeSet<ToastId> = match point {
            Some(point) => self
                .toast_rects
                .iter()
                .filter(|(id, rect)| {
                    rect.contains(point)
                        && self
                            .toast_info(**id)
                            .is_some_and(|info| info.status == ToastStatus::Visible)
                })
                .map(|(id, _)| *id)
                .collect(),
            None => BTreeSet::new(),
        };
        if hovered != self.toast_hovered {
            let exiting: Vec<ToastId> = self.toast_hovered.difference(&hovered).copied().collect();
            let entering: Vec<ToastId> = hovered.difference(&self.toast_hovered).copied().collect();
            for id in exiting {
                if let Some(binding) = self.toast.as_mut() {
                    binding.model.set_hovered(id, false);
                }
            }
            for id in entering {
                if let Some(binding) = self.toast.as_mut() {
                    binding.model.set_hovered(id, true);
                }
            }
            self.toast_hovered = hovered;
            changed = true;
        }
        changed
    }

    /// 分配浮层过渡槽位（空槽；没有则 None）。
    fn free_overlay_slot(&self) -> Option<usize> {
        self.overlay_tracks.iter().position(Option::is_none)
    }

    /// 开始/重启进场过渡（0 → 1）。
    pub(super) fn begin_enter(&mut self, key: &OverlayKey) {
        let existing = self.slots.get(key).and_then(|slot| slot.transition);
        let timing = StandardTransition::OverlayEnter.timing();
        if let Some(index) = existing {
            self.transitions
                .track(OVERLAY_TRACKS[index], 0.0, 1.0, timing);
            return;
        }
        if let Some(index) = self.free_overlay_slot() {
            if let Some(slot) = self.slots.get_mut(key) {
                slot.transition = Some(index);
            }
            self.overlay_tracks[index] = Some(key.clone());
            self.transitions
                .track(OVERLAY_TRACKS[index], 0.0, 1.0, timing);
        }
    }

    /// 开始退场过渡（重定向到 0；无槽位时退化：由 tick 在无过渡时立即移除）。
    pub(super) fn begin_exit(&mut self, key: &OverlayKey) {
        let timing = StandardTransition::OverlayExit.timing();
        let existing = self.slots.get(key).and_then(|slot| slot.transition);
        if let Some(index) = existing {
            self.transitions
                .retarget(OVERLAY_TRACKS[index], 0.0, timing);
            return;
        }
        if let Some(index) = self.free_overlay_slot() {
            if let Some(slot) = self.slots.get_mut(key) {
                slot.transition = Some(index);
            }
            self.overlay_tracks[index] = Some(key.clone());
            self.transitions
                .track(OVERLAY_TRACKS[index], 0.0, 0.0, timing);
        }
    }

    /// 释放浮层过渡槽位（取消轨道并清空占用）。
    pub(super) fn release_overlay_slot(&mut self, key: &OverlayKey) {
        let index = self
            .slots
            .get_mut(key)
            .and_then(|slot| slot.transition.take());
        if let Some(index) = index {
            let _ = self.transitions.cancel(OVERLAY_TRACKS[index]);
            self.overlay_tracks[index] = None;
        }
    }

    /// Toast 过渡槽位下标（无则 None）。
    pub(super) fn toast_track_index(&self, id: ToastId) -> Option<usize> {
        self.toast_tracks
            .iter()
            .position(|candidate| *candidate == Some(id))
    }

    /// 分配 Toast 过渡槽位。
    pub(super) fn free_toast_slot(&self) -> Option<usize> {
        self.toast_tracks.iter().position(Option::is_none)
    }

    /// 释放某 Toast 的过渡槽位。
    pub(super) fn release_toast_slot(&mut self, id: ToastId) {
        if let Some(index) = self.toast_track_index(id) {
            let _ = self.transitions.cancel(TOAST_TRACKS[index]);
            self.toast_tracks[index] = None;
        }
    }
}
