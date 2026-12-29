//! OverlayWiring 的构造、声明同步、焦点提示与关闭消息映射。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::focus::FocusModel;
use crate::geometry::Rect;
use crate::motion::{DurationRole, ReducedMotion, TransitionRuntime, TransitionTokens};
use crate::overlays::{
    DismissReason, LayerValues, OverlayHost, OverlayInsets, OverlayKey, OverlayState,
    ToastHostConfig, ToastHostModel, TooltipPhase, TooltipState,
};
use crate::theme::Theme;
use crate::time::Clock;
use crate::tokens;

#[allow(clippy::wildcard_imports)]
use super::*;
impl<M: Clone + 'static> OverlayWiring<M> {
    /// 以主题、注入时钟与减少动态效果创建接线（每窗口一个；Toast 退场时长取主题 `motion.duration.fast`）。
    #[must_use]
    pub(crate) fn new(
        theme: &Theme,
        clock: Arc<dyn Clock + Send + Sync>,
        reduced_motion: ReducedMotion,
    ) -> Self {
        let layers = LayerValues::from_theme(theme);
        let insets = OverlayInsets::from_theme(theme);
        let gap = theme.snapshot().get(tokens::SPACE_2).dp();
        let exit = TransitionTokens::from_theme(theme).duration(DurationRole::Fast);
        let toast_config = ToastHostConfig::default()
            .with_exit_duration(exit)
            .with_reduced_motion(reduced_motion.is_reduced());
        Self {
            insets,
            gap,
            host: OverlayHost::new(layers),
            slots: BTreeMap::new(),
            tooltips: BTreeMap::new(),
            tooltip_hover_prev: None,
            tooltip_focus_prev: None,
            tooltip_hover: None,
            tooltip_focus: None,
            tooltip_suppressed: None,
            toast: None,
            toast_config,
            transitions: TransitionRuntime::new(theme, clock, reduced_motion),
            overlay_tracks: [const { None }; OVERLAY_TRANSITION_SLOTS],
            toast_tracks: [const { None }; TOAST_TRANSITION_SLOTS],
            toast_exiting: BTreeSet::new(),
            announcements: Vec::new(),
            window_active: true,
            toast_rects: BTreeMap::new(),
            toast_hovered: BTreeSet::new(),
        }
    }

    /// 窗口级浮层宿主（绘制顺序/定位/命中/语义可见性查询）。
    #[must_use]
    pub(crate) fn host(&self) -> &OverlayHost {
        &self.host
    }

    /// Toast 宿主模型（尚未出现 ToastHost 节点时为 None）。
    #[must_use]
    pub(crate) fn toast_model(&self) -> Option<&ToastHostModel<M>> {
        self.toast.as_ref().map(|binding| &binding.model)
    }

    /// 取走全部未消费的 Toast 公告。
    pub(crate) fn take_announcements(&mut self) -> Vec<ToastAnnouncement> {
        std::mem::take(&mut self.announcements)
    }

    /// 窗口失焦/恢复由运行时调用；失活与恢复都影响 Toast 计时（同 [`Self::set_window_active_at`]）。
    #[must_use]
    pub(crate) fn window_active(&self) -> bool {
        self.window_active
    }

    /// 设置触发者/初始焦点提示（运行时在重建后按交互目标身份映射调用）。
    pub(crate) fn set_focus_hint(&mut self, key: &OverlayKey, hint: OverlayFocusHint) {
        if let Some(slot) = self.slots.get_mut(key) {
            slot.hint = hint;
        }
    }

    /// 设置当前帧悬停/焦点所在的 Tooltip 声明键（运行时按指针命中触发者与焦点目标计算）。
    #[allow(dead_code)] // 仅由 overlays_wiring 单元测试驱动 Tooltip 输入；保留设置接口供语义/焦点接线复用。
    pub(crate) fn set_tooltip_inputs(
        &mut self,
        hovered: Option<OverlayKey>,
        focused: Option<OverlayKey>,
    ) {
        self.tooltip_hover = hovered;
        self.tooltip_focus = focused;
    }

    /// 同步当前元素树的声明与锚点：登记/更新槽位、处理声明移除与父层 `open=false`。
    ///
    /// 返回需要发送的消息（声明移除时若按 AnchorLost 关闭且节点有回调）；父层主动 `open=false` 不发消息。
    /// 本方法不改 Toast 计时；调用方接着应调用 [`OverlayWiring::tick`]。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn sync_declarations(
        &mut self,
        declarations: Vec<OverlayDeclaration<M>>,
        anchors: &BTreeMap<OverlayKey, Rect>,
        focus: &mut FocusModel,
    ) -> Vec<M> {
        let mut messages = Vec::new();
        let mut present: BTreeSet<OverlayKey> = BTreeSet::new();
        let all_keys: BTreeSet<OverlayKey> = declarations.iter().map(|d| d.key.clone()).collect();
        let mut toast_host: Option<ToastHostDecl<M>> = None;
        for declaration in declarations {
            let key = declaration.key;
            let parent = nearest_ancestor_key(&key, &all_keys);
            present.insert(key.clone());
            match declaration.kind {
                OverlayKind::ToastHost { state, on_remove } => {
                    if toast_host.is_none() {
                        toast_host = Some((key, state, on_remove));
                    }
                }
                kind @ OverlayKind::Tooltip { .. } => {
                    let anchor = anchors.get(&key).copied();
                    match self.slots.get_mut(&key) {
                        Some(slot) => {
                            slot.kind = kind;
                            slot.parent.clone_from(&parent);
                            slot.declared_open = false;
                            if let Some(anchor) = anchor {
                                slot.anchor = Some(anchor);
                            }
                        }
                        None => {
                            self.slots.insert(
                                key.clone(),
                                Slot {
                                    kind,
                                    declared_open: false,
                                    awaiting_reopen: false,
                                    anchor,
                                    transition: None,
                                    hint: OverlayFocusHint::default(),
                                    parent: None,
                                },
                            );
                        }
                    }
                    self.tooltips.entry(key).or_default();
                }
                kind @ (OverlayKind::Popup { .. } | OverlayKind::Modal { .. }) => {
                    let open = match &kind {
                        OverlayKind::Popup { open, .. } | OverlayKind::Modal { open, .. } => *open,
                        _ => false,
                    };
                    let anchor = anchors.get(&key).copied();
                    let was_open = self.slots.get(&key).is_some_and(|slot| slot.declared_open);
                    match self.slots.get_mut(&key) {
                        Some(slot) => {
                            slot.kind = kind;
                            slot.parent.clone_from(&parent);
                            slot.declared_open = open;
                            if !open {
                                slot.awaiting_reopen = false;
                            }
                            if let Some(anchor) = anchor {
                                slot.anchor = Some(anchor);
                            }
                        }
                        None => {
                            self.slots.insert(
                                key.clone(),
                                Slot {
                                    kind,
                                    declared_open: open,
                                    awaiting_reopen: false,
                                    anchor,
                                    transition: None,
                                    hint: OverlayFocusHint::default(),
                                    parent: None,
                                },
                            );
                        }
                    }
                    if was_open && !open {
                        // 父层把 open 置为 false：进入 Closing（不代发消息）。
                        self.close_from_parent(&key, focus, &mut messages);
                    }
                }
            }
        }
        // 声明移除：节点已卸载 → 内容不可再绘制；按 AnchorLost（默认）产生消息并立即移除条目。
        let removed: Vec<OverlayKey> = self
            .slots
            .keys()
            .filter(|key| !present.contains(*key))
            .cloned()
            .collect();
        for key in removed {
            let is_tooltip = self
                .slots
                .get(&key)
                .is_some_and(|slot| matches!(slot.kind, OverlayKind::Tooltip { .. }));
            let state = self.host.state(&key);
            if matches!(state, OverlayState::Opening | OverlayState::Open) {
                let intent = if is_tooltip {
                    None
                } else {
                    self.host.anchor_lost(&key, focus)
                };
                let intent = match intent {
                    Some(intent) => Some(intent),
                    None => self
                        .host
                        .request_dismiss(&key, DismissReason::Programmatic, focus),
                };
                if let Some(intent) = intent
                    && !is_tooltip
                {
                    messages.extend(self.dismiss_message(&key, intent.reason));
                }
            }
            self.host.finish_close(&key);
            self.release_overlay_slot(&key);
            self.slots.remove(&key);
            self.tooltips.remove(&key);
            if self.tooltip_hover_prev.as_ref() == Some(&key)
                || self.tooltip_hover.as_ref() == Some(&key)
            {
                self.tooltip_hover = None;
                self.tooltip_hover_prev = None;
            }
            if self.tooltip_focus_prev.as_ref() == Some(&key)
                || self.tooltip_focus.as_ref() == Some(&key)
            {
                self.tooltip_focus = None;
                self.tooltip_focus_prev = None;
            }
            if self.tooltip_suppressed.as_ref() == Some(&key) {
                self.tooltip_suppressed = None;
            }
        }
        // Toast 宿主绑定：首次出现时以主题解析的退场时长建立模型；消失时丢弃（区域/项在下一帧移除）。
        match toast_host {
            Some((key, state, on_remove)) => {
                let exists_same = self
                    .toast
                    .as_ref()
                    .is_some_and(|binding| binding.key == key);
                if !exists_same {
                    let model = ToastHostModel::new(state.clone(), self.toast_config);
                    self.toast = Some(ToastBinding {
                        key,
                        on_remove,
                        model,
                    });
                    self.toast_tracks = [const { None }; TOAST_TRANSITION_SLOTS];
                    self.toast_exiting.clear();
                } else if let Some(binding) = self.toast.as_mut() {
                    binding.on_remove = on_remove;
                }
            }
            None => {
                if self.toast.take().is_some() {
                    self.toast_tracks = [const { None }; TOAST_TRANSITION_SLOTS];
                    self.toast_exiting.clear();
                }
            }
        }
        messages
    }

    /// 关闭由父层 `open=false` 触发的浮层：先关子浮层（各自发 Programmatic 消息），父浮层本身不发消息。
    fn close_from_parent(
        &mut self,
        key: &OverlayKey,
        focus: &mut FocusModel,
        messages: &mut Vec<M>,
    ) {
        let state = self.host.state(key);
        if !matches!(state, OverlayState::Opening | OverlayState::Open) {
            return;
        }
        let children = self.host.close_descendants(key, focus);
        for intent in children {
            messages.extend(self.dismiss_message(&intent.overlay, intent.reason));
            self.after_dismiss(&intent.overlay);
        }
        let intent = self
            .host
            .request_dismiss(key, DismissReason::Programmatic, focus);
        if intent.is_some() {
            self.after_dismiss(key);
        }
    }

    /// 节点回调的唯一关闭消息：`on_dismiss(reason)` 优先，否则 `on_open_change(false)`；都没有则 None。
    pub(super) fn dismiss_message(&self, key: &OverlayKey, reason: DismissReason) -> Option<M> {
        let slot = self.slots.get(key)?;
        match &slot.kind {
            OverlayKind::Popup {
                on_open_change,
                on_dismiss,
                ..
            }
            | OverlayKind::Modal {
                on_open_change,
                on_dismiss,
                ..
            } => {
                if let Some(map) = on_dismiss {
                    Some(map(reason))
                } else {
                    on_open_change.as_ref().map(|map| map(false))
                }
            }
            OverlayKind::Tooltip { .. } | OverlayKind::ToastHost { .. } => None,
        }
    }

    /// 某浮层刚被关闭（Closing）：标记防重开并开始退场过渡。
    pub(super) fn after_dismiss(&mut self, key: &OverlayKey) {
        if let Some(slot) = self.slots.get_mut(key)
            && slot.declared_open
        {
            slot.awaiting_reopen = true;
        }
        self.begin_exit(key);
    }

    /// 当前需要测量→定位→打开的声明键（Popup/Modal 的 open=true 且条目未开/关闭中；Visible 的 Tooltip）。
    #[must_use]
    pub(crate) fn open_requests(&self) -> Vec<OverlayKey> {
        let mut out = Vec::new();
        for (key, slot) in &self.slots {
            match &slot.kind {
                OverlayKind::Popup { .. } | OverlayKind::Modal { .. } => {
                    if slot.declared_open
                        && !slot.awaiting_reopen
                        && matches!(
                            self.host.state(key),
                            OverlayState::Closed | OverlayState::Closing
                        )
                    {
                        out.push(key.clone());
                    }
                }
                OverlayKind::Tooltip { .. } => {
                    if self.tooltips.get(key).is_some_and(TooltipState::is_visible)
                        && matches!(
                            self.host.state(key),
                            OverlayState::Closed | OverlayState::Closing
                        )
                    {
                        out.push(key.clone());
                    }
                }
                OverlayKind::ToastHost { .. } => {}
            }
        }
        out
    }

    /// 某声明的 Tooltip 文本（非 Tooltip 返回 None；运行时用于排版测量）。
    #[must_use]
    pub(crate) fn tooltip_text(&self, key: &OverlayKey) -> Option<&str> {
        match &self.slots.get(key)?.kind {
            OverlayKind::Tooltip { text } => Some(text),
            _ => None,
        }
    }
    /// 某声明的当前 Tooltip 阶段（非 Tooltip 返回 None）。
    #[must_use]
    #[allow(dead_code)] // 仅由 overlays_wiring 单元测试读取 Tooltip 阶段；保留查询接口。
    pub(crate) fn tooltip_phase(&self, key: &OverlayKey) -> Option<TooltipPhase> {
        self.tooltips.get(key).map(TooltipState::phase)
    }
}
