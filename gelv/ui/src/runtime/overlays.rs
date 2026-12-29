//! 浮层同步、Toast 图层与焦点、可见性及浮层指针事件。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 浮层打开/关闭转变时清空键盘与虚拟列表的 typeahead 缓冲（listbox.md §5：列表关闭与再次打开都清空）。
    /// 以宿主里处于 Opening/Open 的浮层键集合为转变依据（页面写回 `open` 或接线 dismiss 都会在宿主状态体现）。
    pub(crate) fn sync_overlay_transitions(&mut self) {
        let host = self.overlays.host();
        let current: BTreeSet<OverlayKey> = host
            .effective_order()
            .into_iter()
            .filter(|key| matches!(host.state(key), OverlayState::Opening | OverlayState::Open))
            .collect();
        if current != self.open_overlays_snapshot {
            self.open_overlays_snapshot = current;
            self.keys.reset_typeahead();
            self.virtual_typeahead.clear();
        }
    }

    /// 浮层打开时的焦点提示（适配层在 complete_open 前写入接线）：opener = 触发者子树内首个焦点目标
    /// （Popup/Tooltip 触发者；Modal 无触发者时取当前焦点目标——即刚激活打开它的控件）；initial = 内容里
    /// 首个可启用可聚焦目标（按挂载顺序；没有则 None，由 FocusModel 决定首个成员）。内容含虚拟列表时优先取
    /// 该列表当前活动项（Select 列表：选中且启用项优先，否则首个启用项；无启用项时退回首焦点目标/焦点槽）。
    pub(crate) fn overlay_focus_hint(
        &self,
        key: &OverlayKey,
    ) -> crate::overlays_wiring::OverlayFocusHint {
        let prefix = format!("overlay:{}/", key.as_str());
        // 虚拟列表活动项：内核按「选中优先否则首个启用项」解析并作为固定项实现；取它的行根目标作初始焦点。
        let virtual_active = self
            .mount
            .virtual_lists
            .iter()
            .filter_map(|(origin, kernel)| {
                let id = kernel.active_id()?;
                let entry = self.mount.targets.get(&format!("{origin}/@{id}"))?;
                (entry.active
                    && entry.tree.as_ref() == Some(key)
                    && entry.kind == TargetKind::Pressable
                    && entry.focusable
                    && !entry.parent.disabled
                    && !entry.parent.loading)
                    .then(|| (entry.order, entry.focus_id.clone()))
            })
            .min_by_key(|(order, _)| *order);
        // 初始焦点 = 内容里 lowering 顺序最靠前的可聚焦项（Pressable 目标与文本输入共用顺序号；
        // 注册/Tab 顺序仍是 Pressable 先、文本输入后，与基础树同一约定）。
        let first_target = self
            .mount
            .seen_targets
            .iter()
            .filter(|target| target.starts_with(&prefix))
            .filter_map(|target| {
                let entry = self.mount.targets.get(target)?;
                (entry.active
                    && entry.kind == TargetKind::Pressable
                    && entry.focusable
                    && !entry.parent.disabled
                    && !entry.parent.loading)
                    .then(|| (entry.order, entry.focus_id.clone()))
            })
            .min_by_key(|(order, _)| *order);
        let first_input = self
            .mount
            .text_input_places
            .iter()
            .filter(|place| place.key.starts_with(&prefix) && !place.disabled)
            .min_by_key(|place| place.order)
            .map(|place| (place.order, place.focus_id.clone()));
        let initial = match (virtual_active, first_target, first_input) {
            (Some(active), _, _) => Some(active.1),
            (None, Some(a), Some(b)) => Some(if a.0 <= b.0 { a.1 } else { b.1 }),
            (None, Some(a), None) => Some(a.1),
            (None, None, Some(b)) => Some(b.1),
            (None, None, None) => None,
        };
        let opener = self
            .overlay_trigger_focus
            .get(key)
            .cloned()
            .or_else(|| self.focus.focused().cloned());
        crate::overlays_wiring::OverlayFocusHint { opener, initial }
    }

    /// 配置了容器焦点环的 FocusScope（`focus_ring`）：焦点在其作用域内且焦点可见时返回（作用域身份键, 圆角 token）；
    /// 优先取最近的匹配 laid 树的作用域。返回 Some 时焦点目标的自身焦点环不再重复绘制。
    pub(super) fn focused_scope_ring(
        &self,
        tree: Option<&OverlayKey>,
    ) -> Option<(String, Token<Length>)> {
        if !self.focus.focus_visible() {
            return None;
        }
        let focused = self.focus.focused()?;
        let target = self.focus.target(focused)?;
        let scope_id = target.scope_id()?;
        for id in self.focus.scope_chain(scope_id) {
            let Some(scope) = self
                .mount
                .scopes
                .values()
                .find(|scope| scope.id == id && scope.active && scope.tree.as_ref() == tree)
            else {
                continue;
            };
            if let Some(radius) = scope.focus_ring {
                return Some((scope.key.clone(), radius));
            }
        }
        None
    }

    /// Toast 动作/关闭按钮的绘制状态（hover/pressed 来自运行时指针跟踪；focused/focus_visible 来自焦点模型）。
    /// 供适配层绘制按钮状态层与窗口级焦点环（焦点暂停计时仍由 sync_toast_focus_targets/set_toast_focused 管）。
    pub(crate) fn toast_paint_state(&self, info: &ToastInfo) -> ToastPaintState {
        let hovered = self.toast_hover;
        let pressed = self.toast_pressed;
        let focused = self.focus.focused();
        let focus_visible = self.focus.focus_visible();
        let state = |hit: ToastHit, focus_id: FocusId| {
            let weights = self
                .toast_layers
                .get(&focus_id)
                .map_or_else(state_layer::StateWeights::default, StateLayer::weights);
            ToastButtonState {
                hovered: hovered == Some(hit),
                pressed: pressed == Some(hit) || self.key_pressed.as_ref() == Some(&focus_id),
                focused: focused == Some(&focus_id),
                focus_visible: focus_visible && focused == Some(&focus_id),
                weights,
            }
        };
        ToastPaintState {
            action: info
                .action_label
                .as_ref()
                .map(|_| state(ToastHit::Action(info.id), toast_action_focus_id(info.id))),
            close: info
                .dismissible
                .then(|| state(ToastHit::Close(info.id), toast_close_focus_id(info.id))),
        }
    }

    /// 同步/推进 Toast 动作与关闭按钮的状态层（按焦点目标 id）：确保每个可见可交互 Toast 的按钮都有状态层，
    /// 移除已消失按钮的层，并按当前指针悬停/按下（含键盘 Space 挂起）、焦点与窗口激活状态下发事件；`now` 用于
    /// 推进 hover/pressed 权重过渡。Toast 按钮没有 disabled/loading 状态入口（模型未提供），始终按启用处理。
    pub(crate) fn sync_toast_layers(&mut self, now: Duration) {
        // 可见条目参与交互；Closing 条目仍绘制 pressed/hover 的淡出，直到宿主移除后才丢弃状态层。
        let visible = match self.overlays.toast_model() {
            Some(model) => {
                let mut ids = model.visible_ids();
                ids.extend(model.closing_ids());
                ids
            }
            None => Vec::new(),
        };
        let mut desired: Vec<(FocusId, ToastHit)> = Vec::new();
        for id in &visible {
            let Some(info) = self.overlays.toast_info(*id) else {
                continue;
            };
            if !info.interactive {
                continue;
            }
            if info.action_label.is_some() {
                desired.push((toast_action_focus_id(*id), ToastHit::Action(*id)));
            }
            if info.dismissible {
                desired.push((toast_close_focus_id(*id), ToastHit::Close(*id)));
            }
        }
        // 移除已消失按钮的状态层（丢弃未拉取的完成事件；按钮重新出现时从静止状态开始）。
        self.toast_layers
            .retain(|id, _| desired.iter().any(|(want, _)| want == id));
        for (focus_id, _) in &desired {
            if !self.toast_layers.contains_key(focus_id) {
                self.toast_layers.insert(
                    focus_id.clone(),
                    StateLayer::new(&self.theme, Arc::clone(&self.clock), self.reduced_motion),
                );
            }
        }
        let focused = self.focus.focused().cloned();
        let focus_visible = self.focus.focus_visible();
        let blurred = self.window_blurred;
        let hover = self.toast_hover;
        let pressed_pointer = self.toast_pressed;
        let key_pressed = self.key_pressed.clone();
        for (focus_id, hit) in desired {
            let Some(layer) = self.toast_layers.get_mut(&focus_id) else {
                continue;
            };
            layer.tick(now);
            if blurred {
                // 窗口失焦：清悬停/按下/可见焦点（逻辑焦点保留），与挂载目标状态层同一规则。
                let _ = layer.apply(InteractionEvent::WindowBlur);
                continue;
            }
            let hovered = hover == Some(hit);
            let pressed = pressed_pointer == Some(hit) || key_pressed.as_ref() == Some(&focus_id);
            let focused_now = focused.as_ref() == Some(&focus_id);
            let _ = layer.apply(if hovered {
                InteractionEvent::PointerEnter
            } else {
                InteractionEvent::PointerLeave
            });
            let _ = layer.apply(if pressed {
                InteractionEvent::PointerPress
            } else {
                InteractionEvent::PointerRelease
            });
            if focused_now {
                let _ = layer.apply(InteractionEvent::FocusGained(if focus_visible {
                    FocusSource::Keyboard
                } else {
                    FocusSource::Pointer
                }));
            } else {
                let _ = layer.apply(InteractionEvent::FocusLost);
            }
        }
    }

    /// 同步 Toast 可交互按钮为焦点目标：每条可见且可交互 Toast 依次登记动作（有动作时）与关闭（可关闭时）
    /// 两个 FocusTarget（role Button、tab_stop；追加在窗口焦点顺序末尾——基础树/浮层内容目标之后）；移除已
    /// 消失/不可交互的 Toast 目标；焦点在这些按钮上时设置模型聚焦（暂停计时）。每帧在 Toast 条目镜像同步后调用。
    pub(crate) fn sync_toast_focus_targets(&mut self) {
        let visible = match self.overlays.toast_model() {
            Some(model) => model.visible_ids(),
            None => Vec::new(),
        };
        let mut desired: Vec<(FocusId, String)> = Vec::new();
        for id in &visible {
            let Some(info) = self.overlays.toast_info(*id) else {
                continue;
            };
            if !info.interactive {
                continue;
            }
            if let Some(label) = info.action_label.as_ref() {
                desired.push((toast_action_focus_id(*id), label.clone()));
            }
            if info.dismissible {
                desired.push((toast_close_focus_id(*id), "关闭通知".to_owned()));
            }
        }
        for (focus_id, label) in &desired {
            let _ = self.focus.register_target(
                FocusTarget::new(focus_id.clone())
                    .role(FocusRole::Button)
                    .label(label.clone())
                    .focusable(true)
                    .tab_stop(true),
            );
        }
        let desired_ids: Vec<FocusId> = desired.into_iter().map(|(id, _)| id).collect();
        let stale: Vec<FocusId> = self
            .toast_focus_targets
            .iter()
            .filter(|id| !desired_ids.contains(id))
            .cloned()
            .collect();
        for id in stale {
            let _ = self.focus.remove_target(&id);
        }
        self.toast_focus_targets = desired_ids;
        let focused = self.focus.focused().cloned();
        for id in &visible {
            let focused_on = focused.as_ref().is_some_and(|focus| {
                *focus == toast_action_focus_id(*id) || *focus == toast_close_focus_id(*id)
            });
            self.overlays.set_toast_focused(*id, focused_on);
        }
    }

    /// 指针按下先经浮层接线路由：外部点击/锚点切换/遮罩（返回唯一关闭消息并消费）、Toast 按钮（动作/关闭）、
    /// 浮层内容（交还运行时按内容子树路由，不走基础树命中）、模态遮挡（后台不接收），否则交回基础树。
    ///
    /// Toast 按钮按下只记录 pressed 视觉与命中候选（不激活）；激活发生在按钮命中区内的释放
    /// （[`handle_overlay_pointer_up`](Self::handle_overlay_pointer_up)），按钮外释放或拖出即取消。
    pub(crate) fn handle_overlay_pointer_down(
        &mut self,
        point: Point,
        press_sequence: u64,
        now: Duration,
    ) -> OverlayPointerDown {
        // Toast 按钮的按下视觉：按下命中按钮时记录 pressed（松开/离开/失焦清除）；命中的按钮同时作为悬停。
        let hit = self.overlays.toast_hit(point);
        self.toast_hover = match hit {
            Some(button @ (ToastHit::Action(_) | ToastHit::Close(_))) => Some(button),
            _ => None,
        };
        self.toast_pressed = match hit {
            Some(button @ (ToastHit::Action(_) | ToastHit::Close(_))) => Some(button),
            _ => None,
        };
        let route = {
            let (wiring, focus) = (&mut self.overlays, &mut self.focus);
            wiring.outside_press(point, press_sequence, focus, now)
        };
        let control = if route.consumed {
            for message in route.messages {
                self.sender.send(message);
            }
            OverlayPointerDown::Consumed
        } else if self.overlays.host().pointer_target(point).is_some() {
            // Toast 按钮/表面按下：不激活（释放时按命中区判定），只把控制权留作浮层消费。
            OverlayPointerDown::Overlay
        } else if self.overlays.host().background_inert() {
            OverlayPointerDown::Background
        } else {
            OverlayPointerDown::Free
        };
        if control != OverlayPointerDown::Free {
            // 外部点击/关闭意图可能让 close_scope 归还焦点：立即把焦点变化对账进状态层，使焦点环
            // 过渡从本事件时钟开始计时（冻结时钟的测试推进后即可见，不依赖下一帧先启动过渡）。
            let _ = self.reconcile_layers();
        }
        control
    }

    /// 指针移动/离开：先在旧悬停状态下把浮层计时结清到 `now`，再更新 Tooltip 悬停与 Toast 悬停（暂停计时）；
    /// 返回是否需要重绘/帧。
    pub(crate) fn handle_overlay_pointer_move(
        &mut self,
        point: Option<Point>,
        now: Duration,
    ) -> bool {
        // 指针移动先把 Toast 按钮悬停状态结清到事件时刻，再交接线（表面悬停计时/锚点切换）。
        let hover = point.and_then(|point| self.overlays.toast_hit(point));
        let button_hover = match hover {
            Some(button @ (ToastHit::Action(_) | ToastHit::Close(_))) => Some(button),
            _ => None,
        };
        let hover_changed = self.toast_hover != button_hover;
        self.toast_hover = button_hover;
        // 拖出取消：按下候选离开自己的按钮命中区（移到表面/其它按钮/窗口外）即清 pressed，回到按钮也不恢复
        // （需要重新按下），与 Checkbox/RadioGroup 指针按下-命中区内释放-拖出取消的语义一致。
        if self
            .toast_pressed
            .is_some_and(|pressed| Some(pressed) != hover)
        {
            self.toast_pressed = None;
        }
        let (changed, messages) = {
            let (wiring, focus) = (&mut self.overlays, &mut self.focus);
            wiring.pointer_hover_at(now, point, focus)
        };
        for message in messages {
            self.sender.send(message);
        }
        changed || hover_changed
    }

    /// 指针释放：Toast 按钮在命中区内释放才激活一次（动作消息 / Dismissed），按钮外释放或拖出取消不激活；
    /// 无论是否激活都清除 pressed 视觉。返回是否重绘。`position` 为释放点窗口坐标（离开窗口时为 None）。
    pub(crate) fn handle_overlay_pointer_up(
        &mut self,
        position: Option<Point>,
        now: Duration,
    ) -> bool {
        let Some(pressed) = self.toast_pressed.take() else {
            return false;
        };
        let inside = position.is_some_and(|point| self.overlays.toast_hit(point) == Some(pressed));
        if !inside {
            return true;
        }
        let messages = match pressed {
            ToastHit::Action(id) => self.overlays.activate_toast_action(id, now),
            ToastHit::Close(id) => self.overlays.dismiss_toast(id, now),
            ToastHit::Surface(_) => Vec::new(),
        };
        for message in messages {
            self.sender.send(message);
        }
        true
    }
}
