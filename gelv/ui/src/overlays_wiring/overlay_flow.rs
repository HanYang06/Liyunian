//! OverlayWiring 的定位/打开完成/关闭/外部按键/逐帧推进与过渡进度。

use std::time::Duration;

use crate::focus::{FocusModel, ScopeId};
use crate::geometry::{Point, Size};
use crate::motion::{StandardTransition, TransitionStatus};
use crate::overlays::{
    DismissReason, OpenTrigger, OverlayAlign, OverlayFocusPolicy, OverlayKey, OverlayOptions,
    OverlayPlacement, OverlaySide, OverlayState, PositionResult, ToastHostEvent, ToastId,
    TooltipPhase, TooltipState, place_overlay,
};

#[allow(clippy::wildcard_imports)]
use super::*;
impl<M: Clone + 'static> OverlayWiring<M> {
    /// 对已测得自然尺寸的内容求最终定位：Popup 按首选位置避让/翻转/平移；Modal 居中于安全区；
    /// Tooltip 按底部居中对齐避让。缺锚点的 Popup/Tooltip 返回 None（等布局完成）。
    #[must_use]
    pub(crate) fn position_for(
        &self,
        key: &OverlayKey,
        content: Size,
        viewport: Size,
    ) -> Option<PositionResult> {
        let slot = self.slots.get(key)?;
        match &slot.kind {
            OverlayKind::Popup { placement, .. } => {
                let anchor = slot.anchor?;
                Some(place_overlay(
                    &crate::overlays::PositionRequest::new(anchor, content, viewport)
                        .insets(self.insets)
                        .gap(self.gap)
                        .placement(*placement),
                ))
            }
            OverlayKind::Modal { .. } => Some(center_in_safe_area(content, viewport, self.insets)),
            OverlayKind::Tooltip { .. } => {
                let anchor = slot.anchor?;
                Some(place_overlay(
                    &crate::overlays::PositionRequest::new(anchor, content, viewport)
                        .insets(self.insets)
                        .gap(self.gap)
                        .placement(OverlayPlacement::new(
                            OverlaySide::Bottom,
                            OverlayAlign::Center,
                        )),
                ))
            }
            OverlayKind::ToastHost { .. } => None,
        }
    }

    /// 完成打开：按声明构造选项与焦点策略，登记条目并进入 Open（首帧展示前已测量定位），开始进场过渡。
    ///
    /// 返回是否打开了条目。Popup 的 `focus_content` 决定是否移动焦点；Modal 恒为焦点陷阱；Tooltip 不抢焦点。
    pub(crate) fn complete_open(
        &mut self,
        key: &OverlayKey,
        position: PositionResult,
        trigger: OpenTrigger,
        focus: &mut FocusModel,
        now: Duration,
    ) -> bool {
        let Some(slot) = self.slots.get(key) else {
            return false;
        };
        let anchor = slot.anchor;
        let parent = slot.parent.clone();
        let options = match &slot.kind {
            OverlayKind::Popup {
                dismiss_on_outside_press,
                focus_content,
                ..
            } => {
                let mut policy = OverlayFocusPolicy::new().move_focus(*focus_content);
                if let Some(opener) = &slot.hint.opener {
                    policy = policy.opener(opener.clone());
                }
                if let Some(initial) = &slot.hint.initial {
                    policy = policy.initial(initial.clone());
                }
                let mut options = OverlayOptions::popover()
                    .dismiss_on_outside_press(*dismiss_on_outside_press)
                    .close_on_anchor_lost(true)
                    .interactive(true)
                    .focus(policy);
                if let Some(parent) = &parent {
                    options = options.parent(parent.clone());
                }
                options
            }
            OverlayKind::Modal {
                dismiss_on_escape,
                dismiss_on_outside_press,
                ..
            } => {
                let mut policy = OverlayFocusPolicy::new().trap(true);
                if let Some(opener) = &slot.hint.opener {
                    policy = policy.opener(opener.clone());
                }
                if let Some(initial) = &slot.hint.initial {
                    policy = policy.initial(initial.clone());
                }
                let mut options = OverlayOptions::modal()
                    .dismiss_on_escape(*dismiss_on_escape)
                    .dismiss_on_outside_press(*dismiss_on_outside_press)
                    .close_on_anchor_lost(false)
                    .focus(policy);
                if let Some(parent) = &parent {
                    options = options.parent(parent.clone());
                }
                options
            }
            OverlayKind::Tooltip { .. } => OverlayOptions::tooltip(),
            OverlayKind::ToastHost { .. } => return false,
        };
        let opened = self
            .host
            .open(key.clone(), options, anchor, position, trigger)
            .unwrap_or(false);
        if !opened {
            return false;
        }
        let shown = self.host.show(key, focus);
        if shown {
            self.begin_enter(key);
            self.advance_transitions(now);
        }
        shown
    }

    /// 按焦点作用域请求关闭（运行时把 `KeyCommand::DismissOverlay { scope }` 映射到这里；Esc → Escape，
    /// 非模态 Tab 离开 → Programmatic）：关闭该浮层及其子浮层并返回要发送的唯一关闭消息。
    pub(crate) fn dismiss_scope(
        &mut self,
        scope: &ScopeId,
        reason: DismissReason,
        focus: &mut FocusModel,
        now: Duration,
    ) -> Vec<M> {
        let Some(intent) = self.host.request_dismiss_for_scope(scope, reason, focus) else {
            return Vec::new();
        };
        let mut messages = Vec::new();
        let key = intent.overlay.clone();
        let children = self.host.close_descendants(&key, focus);
        for child in children {
            messages.extend(self.dismiss_message(&child.overlay, child.reason));
            self.after_dismiss(&child.overlay);
        }
        messages.extend(self.dismiss_message(&key, intent.reason));
        self.after_dismiss(&key);
        self.advance_transitions(now);
        messages
    }

    /// 指针按下：先走外部点击/锚点切换（`OverlayHost::outside_press`）；返回 Some 意图时消费本次 press 并
    /// 返回唯一关闭消息（子浮层先以 Programmatic 关闭），否则不消费（运行时继续按 `pointer_target` /
    /// 基础树路由）。同一次 press 的序列由 `press_sequence` 识别（打开那次 press 不误关）。
    pub(crate) fn outside_press(
        &mut self,
        point: Point,
        press_sequence: u64,
        focus: &mut FocusModel,
        now: Duration,
    ) -> PointerRoute<M> {
        let Some(intent) = self.host.outside_press(point, press_sequence, focus) else {
            return PointerRoute {
                consumed: false,
                messages: Vec::new(),
            };
        };
        let mut messages = Vec::new();
        let key = intent.overlay.clone();
        let children = self.host.close_descendants(&key, focus);
        for child in children {
            messages.extend(self.dismiss_message(&child.overlay, child.reason));
            self.after_dismiss(&child.overlay);
        }
        messages.extend(self.dismiss_message(&key, intent.reason));
        self.after_dismiss(&key);
        self.advance_transitions(now);
        PointerRoute {
            consumed: true,
            messages,
        }
    }

    /// Esc 隐藏当前悬停/焦点所在的 Tooltip（不产生消息、立即从宿主移除）；返回是否消费了这次 Esc。
    ///
    /// 只在没有浮层关闭意图时由运行时调用；抑制保持到指针/焦点离开该触发者，避免同一焦点立刻重弹。
    pub(crate) fn escape_tooltip(&mut self, focus: &mut FocusModel) -> bool {
        let candidate = self
            .tooltip_focus
            .clone()
            .or_else(|| self.tooltip_hover.clone());
        let Some(key) = candidate else {
            return false;
        };
        let was_active = self
            .tooltips
            .get(&key)
            .is_some_and(|state| state.phase() != TooltipPhase::Hidden)
            || self.host.state(&key) != OverlayState::Closed;
        if !was_active {
            return false;
        }
        if let Some(state) = self.tooltips.get_mut(&key) {
            state.escape();
        }
        self.tooltip_suppressed = Some(key.clone());
        let _ = self
            .host
            .request_dismiss(&key, DismissReason::Programmatic, focus);
        self.host.finish_close(&key);
        self.release_overlay_slot(&key);
        true
    }

    /// 推进一帧：过渡进度、Closing 条目退场完成移除、Tooltip 显示/隐藏、Toast 计时与事件；返回要发送的消息。
    pub(crate) fn tick(&mut self, now: Duration, focus: &mut FocusModel) -> Vec<M> {
        let mut messages = Vec::new();
        self.advance_transitions(now);
        // 1) 退场过渡完成的 Closing 条目：从宿主移除并释放槽位（无过渡轨道的条目立即移除）。
        let closing: Vec<OverlayKey> = self
            .host
            .effective_order()
            .into_iter()
            .filter(|key| self.host.state(key) == OverlayState::Closing)
            .collect();
        for key in closing {
            let done = match self.slots.get(&key).and_then(|slot| slot.transition) {
                Some(index) => matches!(
                    self.transitions.status(OVERLAY_TRACKS[index]),
                    Some(TransitionStatus::Completed | TransitionStatus::Cancelled) | None
                ),
                None => true,
            };
            if done {
                self.host.finish_close(&key);
                self.release_overlay_slot(&key);
            }
        }
        // 2) Tooltip 显示模型：hover 延迟/键盘焦点立即/离开失焦立即隐藏。
        self.tooltips_step(now, focus);
        // 3) Toast：模态状态、计时/投递、事件 → 消息/公告，及 Toast 过渡轨道。
        self.toast_step(now, &mut messages);
        messages
    }

    /// 推进 Tooltip 状态并同步宿主条目（可见才显示；不可见立即移除，不等退场）。
    fn tooltips_step(&mut self, now: Duration, focus: &mut FocusModel) {
        let keys: Vec<OverlayKey> = self.tooltips.keys().cloned().collect();
        let hovered = self.tooltip_hover.clone();
        let focused = self.tooltip_focus.clone();
        let prev_hover = self.tooltip_hover_prev.clone();
        let prev_focus = self.tooltip_focus_prev.clone();
        for key in &keys {
            let hover = hovered.as_ref() == Some(key);
            let focus_on = focused.as_ref() == Some(key);
            let was_hover = prev_hover.as_ref() == Some(key);
            let was_focus = prev_focus.as_ref() == Some(key);
            if self.tooltip_suppressed.as_ref() == Some(key) {
                if !hover && !focus_on {
                    self.tooltip_suppressed = None;
                }
            } else if let Some(state) = self.tooltips.get_mut(key) {
                if focus_on {
                    state.focus_enter();
                } else if was_focus {
                    state.focus_leave();
                    if hover {
                        state.hover_enter(now);
                    }
                } else if hover {
                    if !was_hover {
                        state.hover_enter(now);
                    }
                } else if was_hover {
                    state.hover_leave();
                }
                if state.is_pending() {
                    state.tick(now);
                }
            }
            let visible = self.tooltips.get(key).is_some_and(TooltipState::is_visible);
            if !visible && self.host.state(key) != OverlayState::Closed {
                let _ = self
                    .host
                    .request_dismiss(key, DismissReason::Programmatic, focus);
                self.host.finish_close(key);
                self.release_overlay_slot(key);
            }
        }
        self.tooltip_hover_prev = hovered;
        self.tooltip_focus_prev = focused;
    }

    /// 推进 Toast 模型并处理事件：Announce → 公告；Action → 动作消息；Removed → on_remove 消息。
    fn toast_step(&mut self, now: Duration, messages: &mut Vec<M>) {
        let modal_open = self.host.background_inert();
        let mut events: Vec<ToastHostEvent<M>> = Vec::new();
        if let Some(binding) = self.toast.as_mut() {
            events.extend(binding.model.set_modal_open(modal_open));
            events.extend(binding.model.tick(now));
        } else {
            return;
        }
        self.process_toast_events(events, messages);
    }

    /// 把 Toast 模型事件映射为消息/公告，并更新进场/退场过渡轨道（tick、动作、关闭共用）。
    fn process_toast_events(&mut self, events: Vec<ToastHostEvent<M>>, messages: &mut Vec<M>) {
        for event in events {
            match event {
                ToastHostEvent::Announce {
                    id,
                    tone,
                    live,
                    message,
                } => {
                    self.announcements.push(ToastAnnouncement {
                        id,
                        tone,
                        live,
                        message,
                    });
                }
                ToastHostEvent::Action { message, .. } => messages.push(message),
                ToastHostEvent::Removed { id, reason } => {
                    if let Some(map) = self
                        .toast
                        .as_ref()
                        .and_then(|binding| binding.on_remove.as_ref())
                    {
                        messages.push(map(id, reason));
                    }
                    self.release_toast_slot(id);
                    self.toast_exiting.remove(&id);
                }
            }
        }
        let visible = match self.toast.as_ref() {
            Some(binding) => binding.model.visible_ids(),
            None => return,
        };
        let closing = match self.toast.as_ref() {
            Some(binding) => binding.model.closing_ids(),
            None => return,
        };
        for id in &visible {
            if self.toast_track_index(*id).is_none()
                && let Some(index) = self.free_toast_slot()
            {
                self.toast_tracks[index] = Some(*id);
                self.transitions.track(
                    TOAST_TRACKS[index],
                    0.0,
                    1.0,
                    StandardTransition::ToastEnter.timing(),
                );
            }
        }
        for id in closing {
            if self.toast_exiting.contains(&id) {
                continue;
            }
            self.toast_exiting.insert(id);
            if let Some(index) = self.toast_track_index(id) {
                self.transitions.retarget(
                    TOAST_TRACKS[index],
                    0.0,
                    StandardTransition::ToastExit.timing(),
                );
            }
        }
    }

    /// 激活某条可见 Toast 的动作（适配层按钮点击/键盘 Enter/Space）：返回动作消息一次，并按 ActionTriggered 结束。
    pub(crate) fn activate_toast_action(&mut self, id: ToastId, now: Duration) -> Vec<M> {
        let events = match self.toast.as_mut() {
            Some(binding) => binding.model.activate_action(id),
            None => return Vec::new(),
        };
        let mut messages = Vec::new();
        self.process_toast_events(events, &mut messages);
        self.advance_transitions(now);
        messages
    }

    /// 用户关闭某条可见 Toast（关闭按钮，或焦点在 Toast 内时按 Esc）：按 Dismissed 结束，不触发动作。
    pub(crate) fn dismiss_toast(&mut self, id: ToastId, now: Duration) -> Vec<M> {
        let events = match self.toast.as_mut() {
            Some(binding) => binding.model.dismiss(id),
            None => return Vec::new(),
        };
        let mut messages = Vec::new();
        self.process_toast_events(events, &mut messages);
        self.advance_transitions(now);
        messages
    }

    /// 推进过渡运行器到时刻 now（并丢弃完成事件；状态由各轨道值/状态查询）。
    fn advance_transitions(&mut self, now: Duration) {
        self.transitions.tick(now);
        let _ = self.transitions.poll_completed();
    }

    /// 某浮层当前过渡进度（0..=1；无轨道/已完成/减少动态效果为 1）。
    #[must_use]
    pub(crate) fn overlay_progress(&self, key: &OverlayKey) -> f32 {
        match self.slots.get(key).and_then(|slot| slot.transition) {
            Some(index) => self
                .transitions
                .value(OVERLAY_TRACKS[index])
                .map_or(1.0, |value| value.clamp(0.0, 1.0) as f32),
            None => 1.0,
        }
    }

    /// 浮层进/退场位移（dp）：进度 1 为 0；未完成时向下偏移（最多 `OVERLAY_OFFSET_DP`）。
    #[must_use]
    pub(crate) fn overlay_offset(&self, key: &OverlayKey) -> Point {
        let progress = f64::from(self.overlay_progress(key));
        Point::new(0.0, (1.0 - progress) * OVERLAY_OFFSET_DP)
    }

    /// 某 Toast 当前过渡进度（0..=1；无轨道为 1，退场无轨道为 0）。
    #[must_use]
    pub(crate) fn toast_progress(&self, id: ToastId) -> f32 {
        match self.toast_track_index(id) {
            Some(index) => self
                .transitions
                .value(TOAST_TRACKS[index])
                .map_or(1.0, |value| value.clamp(0.0, 1.0) as f32),
            None => {
                if self.toast_exiting.contains(&id) {
                    0.0
                } else {
                    1.0
                }
            }
        }
    }

    /// Toast 进/退场位移（dp）：进度 1 为 0；进场从锚角方向滑入（向下偏移最多 `TOAST_OFFSET_DP`）。
    #[must_use]
    pub(crate) fn toast_offset(&self, id: ToastId) -> Point {
        let progress = f64::from(self.toast_progress(id));
        Point::new(0.0, (1.0 - progress) * TOAST_OFFSET_DP)
    }

    /// 下一次需要 tick 的最早时刻（过渡结束、Tooltip 显示截止、Toast 超时/退场/待处理投递的最小值）。
    #[must_use]
    pub(crate) fn next_deadline(&self) -> Option<Duration> {
        let mut deadline = self.transitions.next_deadline();
        for state in self.tooltips.values() {
            if let Some(deadline_at) = state.next_deadline() {
                deadline = Some(match deadline {
                    Some(current) => current.min(deadline_at),
                    None => deadline_at,
                });
            }
        }
        if let Some(binding) = &self.toast
            && let Some(toast_at) = binding.model.next_deadline()
        {
            deadline = Some(match deadline {
                Some(current) => current.min(toast_at),
                None => toast_at,
            });
        }
        deadline
    }

    /// 是否有运行中的浮层/Tooltip/Toast 过渡（进度逐帧插值）：供运行时在过渡期间按帧节奏请求下一帧；
    /// 纯等待类截止时间（Tooltip 延迟、Toast 超时）不算连续动画，不请求中间帧。
    #[must_use]
    pub(crate) fn has_running_transitions(&self) -> bool {
        !self.transitions.is_idle()
    }
}
