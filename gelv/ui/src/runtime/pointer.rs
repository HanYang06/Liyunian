//! 指针命中、指针事件分发、滚动交互与指针离开/失焦处理。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 指针位置的真实命中：先查活动分隔条的 `divider_hit`（命中区优先于窗格内容），再按最终布局
    /// `hit_rect`/裁剪切出命中路径，并沿路径向上找最近的交互目标。禁用/加载中的目标返回
    /// `PointerHit::disabled`（模型按未命中处理，不悬停/按下/激活）。
    #[allow(clippy::too_many_lines)] // 浮层内容命中 + 分隔条 + 基础树命中三段按输入优先级完整展开。
    pub(crate) fn pointer_hit_at(&self, point: Point) -> Option<PointerHit> {
        let scene = self.scene.as_ref()?;
        // 浮层内容命中：按宿主有效顺序自上而下，在浮层内容 laid 树内做与基础树同一 hit_path 判定；命中
        // 浮层内容里的活动 Pressable 目标即返回（先于后台基础树与模态 inert 守卫）。
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        for key in self.overlays.host().effective_order().into_iter().rev() {
            if self.overlays.host().pointer_target(point).as_ref() != Some(&key) {
                continue;
            }
            let Some(content) = scene.overlay_contents.get(&key) else {
                continue;
            };
            let Some(info) = self.overlays.host().info(&key) else {
                continue;
            };
            let inner_origin = Point::new(
                info.position.rect.origin.x + padding,
                info.position.rect.origin.y + padding,
            );
            let local = Point::new(point.x - inner_origin.x, point.y - inner_origin.y);
            // 内容内 SplitPane 分隔条命中优先于窗格内容（divider_hit 已换算为窗口坐标；只命中活动可拖拽项）。
            for split in scene.splits.iter().rev() {
                if split.tree.as_ref() != Some(&key)
                    || !split.draggable
                    || !split.divider_hit.contains(point)
                {
                    continue;
                }
                let Some(entry) = self.mount.targets.get(&split.target_key) else {
                    continue;
                };
                if !entry.active {
                    continue;
                }
                return Some(PointerHit {
                    target: entry.pointer_id.clone(),
                    accepts_pointer: true,
                    focusable: entry.focusable,
                    style: PointerStyle::Clickable,
                    draggable: true,
                    activation: false,
                });
            }
            let Some(path) = hit_path(&content.laid, local) else {
                continue;
            };
            for len in (0..=path.len()).rev() {
                let Some(pointer_id) = content.hit_targets.get(&path[..len]) else {
                    continue;
                };
                // 浮层内容里的文本输入：按下聚焦并定位光标（只读允许选择/复制；禁用按未命中处理）。
                if let Some(place) = self.text_input_place_by_pointer(pointer_id) {
                    let target = pointer_id.clone();
                    if place.disabled {
                        return Some(PointerHit::disabled(target));
                    }
                    return Some(PointerHit {
                        target,
                        accepts_pointer: true,
                        focusable: true,
                        style: PointerStyle::TextInput,
                        draggable: false,
                        activation: false,
                    });
                }
                let Some(entry) = self
                    .mount
                    .targets
                    .values()
                    .find(|entry| entry.active && &entry.pointer_id == pointer_id)
                else {
                    continue;
                };
                if entry.kind != TargetKind::Pressable {
                    continue;
                }
                if entry.parent.disabled || entry.parent.loading {
                    return Some(PointerHit::disabled(entry.pointer_id.clone()));
                }
                return Some(PointerHit {
                    target: entry.pointer_id.clone(),
                    accepts_pointer: true,
                    focusable: entry.focusable && !entry.parent.disabled,
                    style: PointerStyle::Clickable,
                    draggable: false,
                    activation: true,
                });
            }
        }
        // 模态打开时后台 inert（不接受基础树命中）；指针落在可接收输入的浮层（弹层内容/Toast 表面）内
        // 也不穿透到其下的基础目标。
        if self.overlays.host().background_inert()
            || self.overlays.host().pointer_target(point).is_some()
        {
            return None;
        }
        for split in scene.splits.iter().rev() {
            if split.tree.is_some() || !split.draggable || !split.divider_hit.contains(point) {
                continue;
            }
            let Some(entry) = self.mount.targets.get(&split.target_key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
            return Some(PointerHit {
                target: entry.pointer_id.clone(),
                accepts_pointer: true,
                focusable: entry.focusable,
                style: PointerStyle::Clickable,
                draggable: true,
                activation: false,
            });
        }
        let path = hit_path(&scene.laid, point)?;
        for len in (0..=path.len()).rev() {
            let prefix = &path[..len];
            let Some(pointer_id) = scene.hit_targets.get(prefix) else {
                continue;
            };
            // 文本输入：按下聚焦并定位光标（只读允许选择/复制；禁用按未命中处理）。
            if let Some(place) = self.text_input_place_by_pointer(pointer_id) {
                let target = pointer_id.clone();
                if place.disabled {
                    return Some(PointerHit::disabled(target));
                }
                return Some(PointerHit {
                    target,
                    accepts_pointer: true,
                    focusable: true,
                    style: PointerStyle::TextInput,
                    draggable: false,
                    activation: false,
                });
            }
            let Some(entry) = self
                .mount
                .targets
                .values()
                .find(|entry| entry.active && &entry.pointer_id == pointer_id)
            else {
                continue;
            };
            if entry.kind != TargetKind::Pressable {
                continue;
            }
            if entry.parent.disabled || entry.parent.loading {
                return Some(PointerHit::disabled(entry.pointer_id.clone()));
            }
            return Some(PointerHit {
                target: entry.pointer_id.clone(),
                accepts_pointer: true,
                focusable: entry.focusable && !entry.parent.disabled,
                style: PointerStyle::Clickable,
                draggable: false,
                activation: true,
            });
        }
        None
    }

    /// 记录未被当前焦点/路由消费的键盘命令（诊断读回；不重试）。
    pub(super) fn record_deferred_command(&mut self, command: KeyCommand) {
        if self.deferred_commands.len() >= 16 {
            self.deferred_commands.remove(0);
        }
        self.deferred_commands.push(command);
    }

    /// 指针事件入口（命中已由适配层按最终布局与有效裁剪求成 `PointerHit`）：交给 `PointerModel`，
    /// 再消费输出事件：`FocusRequest` → `FocusModel::focus(Pointer)`；`Activate` → 激活入口；
    /// 分隔条按下/拖拽/释放 → `SplitNode::apply_drag`（实际变化才入队 `on_resize`，每帧至多一条）；
    /// 双击分隔条 → `apply_reset` + `on_reset`。
    #[allow(dead_code)] // 平台无关的指针入口（无环境）；真实窗口走 handle_pointer_with，测试走本包装。
    pub(crate) fn handle_pointer(&mut self, event: PointerEvent, now: Duration) -> bool {
        self.handle_pointer_with(event, now, None)
    }

    /// 同 [`Self::handle_pointer`]，带文本输入环境（真实窗口的塑形快照/剪贴板等；无环境用空宿主）。
    ///
    /// 文本输入目标：按下 → 聚焦 + 光标定位/Shift 扩展（`pointer_down`），按下后指针移动 → 拖动扩展选区
    /// （`pointer_move`；不要求超过拖拽阈值，拖出控件仍按内容坐标夹取），释放/取消 → 结束拖动
    /// （`pointer_up`）。只读允许定位/选择；禁用目标不可命中（`PointerHit::disabled`）。
    #[allow(clippy::too_many_lines)] // 指针输出事件与文本输入（按下/拖动/释放/聚焦）顺序展开，便于对照模型事件。
    pub(crate) fn handle_pointer_with(
        &mut self,
        event: PointerEvent,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        self.window_blurred = false;
        if matches!(event, PointerEvent::Down { .. }) {
            self.key_pressed = None;
            self.virtual_typeahead.clear();
            self.pending_expand = None;
        }
        let position = match &event {
            PointerEvent::Move { position, .. }
            | PointerEvent::Down { position, .. }
            | PointerEvent::Up { position, .. } => Some(*position),
            _ => None,
        };
        let is_move = matches!(event, PointerEvent::Move { .. });
        let is_up = matches!(event, PointerEvent::Up { .. });
        let outcome = self.pointer.handle(event);
        let mut changed = !outcome.events.is_empty();
        for output in outcome.events {
            match output {
                PointerEventOut::Press { target, .. } => {
                    if let Some(position) = position {
                        if self.press_split_divider(&target, position, now) {
                            changed = true;
                        }
                        // 文本输入按下：定位光标/Shift 扩展/确认组字，并记录拖动选区。
                        if let Some(place) = self.text_input_place_by_pointer(&target).cloned() {
                            let point = self.text_input_point(&place, position);
                            let shift = self.pointer_shift;
                            let owner = place.owner;
                            let outcome = self.run_text_input(
                                owner,
                                now,
                                reborrow_env(&mut env),
                                |runtime, host| runtime.pointer_down(owner, point, shift, host),
                            );
                            let _ = self.dispatch_text_input_outcome(outcome);
                            self.mount.text_input_drag = Some(owner);
                            changed = true;
                        }
                    }
                }
                PointerEventOut::Activate { target, .. } => {
                    if self.activate_pointer_target(&target) {
                        changed = true;
                    }
                }
                PointerEventOut::FocusRequest { target } => {
                    let focus_id = self
                        .mount
                        .targets
                        .values()
                        .find(|entry| entry.active && entry.pointer_id == target)
                        .map(|entry| entry.focus_id.clone())
                        .or_else(|| {
                            self.text_input_place_by_pointer(&target)
                                .map(|place| place.focus_id.clone())
                        });
                    let cause = focus_id
                        .as_ref()
                        .map(|focus_id| pointer_focus_cause(&self.mount, focus_id));
                    if let Some(focus_id) = focus_id
                        && let Some(cause) = cause
                        && self.focus.focus(&focus_id, cause).ok().flatten().is_some()
                    {
                        changed = true;
                    }
                }
                PointerEventOut::DragStart {
                    target,
                    origin,
                    position: start,
                } => {
                    if self.begin_split_drag(&target, origin) {
                        let _ = self.apply_split_drag(&target, start);
                        changed = true;
                    }
                }
                PointerEventOut::DragMove {
                    target,
                    position: moved,
                    ..
                } => {
                    if self.is_split_drag(&target) {
                        self.apply_split_drag(&target, moved);
                        changed = true;
                    }
                }
                PointerEventOut::DragEnd {
                    target,
                    position: end,
                    cancelled,
                    ..
                } => {
                    if self.is_split_drag(&target) {
                        if !cancelled {
                            self.apply_split_drag(&target, end);
                        }
                        self.clear_split_drag(&target);
                        changed = true;
                    }
                }
                PointerEventOut::Release { target, .. }
                | PointerEventOut::CancelInteraction { target, .. }
                | PointerEventOut::CaptureReleased { target, .. } => {
                    self.clear_split_drag(&target);
                    if let Some(owner) = self.mount.text_input_drag.take() {
                        let _ = self.mount.text_inputs.pointer_up(owner);
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        // 文本输入拖动选区：按下后的每次指针移动（不论是否超过拖拽阈值）按内容坐标扩展选区。
        if is_move
            && let Some(position) = position
            && let Some(owner) = self.mount.text_input_drag
            && let Some(place) = self.text_input_place(owner).cloned()
        {
            let point = self.text_input_point(&place, position);
            let outcome =
                self.run_text_input(owner, now, reborrow_env(&mut env), |runtime, host| {
                    runtime.pointer_move(owner, point, host)
                });
            let _ = self.dispatch_text_input_outcome(outcome);
            changed = true;
        }
        if is_up && let Some(owner) = self.mount.text_input_drag.take() {
            let _ = self.mount.text_inputs.pointer_up(owner);
        }
        if self.sync_listbox_hover_active() {
            changed = true;
        }
        // 指针点击列表行（或行内可交互子元素）后，把活动项同步到焦点所在行的逻辑索引。
        if self.sync_virtual_active_from_focus() {
            changed = true;
        }
        if self.reconcile_text_input_focus(now, reborrow_env(&mut env)) {
            changed = true;
        }
        if self.reconcile_layers() {
            changed = true;
        }
        self.sync_overlay_transitions();
        if changed {
            self.mark_semantics_dirty();
        }
        changed
    }

    /// 窗口激活/失活：先按旧状态把浮层计时结清到 `now`，再切换窗口激活（失活暂停 Toast 计时，恢复继续）；
    /// 失活同时清指针 hover/pressed/capture 并标记窗口失焦。返回是否需要重绘/帧。
    pub(crate) fn handle_window_activation(&mut self, active: bool, now: Duration) -> bool {
        let was_active = self.overlays.window_active();
        let messages = {
            let (wiring, focus) = (&mut self.overlays, &mut self.focus);
            wiring.set_window_active_at(active, now, focus)
        };
        for message in messages {
            self.sender.send(message);
        }
        let mut changed = was_active != active;
        if !active {
            changed |= self.handle_window_blur();
        }
        changed
    }

    /// 窗口失焦：清指针 hover/pressed/capture（`PointerModel::WindowBlur`）并返回是否请求帧。
    pub(crate) fn handle_window_blur(&mut self) -> bool {
        self.window_blurred = true;
        self.key_pressed = None;
        let toast_changed =
            self.toast_hover.take().is_some() || self.toast_pressed.take().is_some();
        self.mount.split_drag = None;
        self.mount.last_divider_press = None;
        // 滚动接线：清悬停状态并结束滚动条拖动（窗口内离开轨道/窗口失焦都释放捕获）。
        let now = self.clock.now();
        let scroll_changed = self.scroll_blur(now);
        if let Some(owner) = self.mount.text_input_drag.take() {
            let _ = self.mount.text_inputs.pointer_up(owner);
        }
        let outcome = self.pointer.handle(PointerEvent::WindowBlur);
        let layer_changed = self.reconcile_layers();
        let changed =
            !outcome.events.is_empty() || layer_changed || scroll_changed || toast_changed;
        if changed {
            self.mark_semantics_dirty();
        }
        changed
    }

    /// 指针离开窗口：清 hover（`PointerEvent::Leave`）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn handle_pointer_leave(&mut self) -> bool {
        let now = self.clock.now();
        let scroll_changed = self.scroll_blur(now);
        let toast_changed =
            self.toast_hover.take().is_some() || self.toast_pressed.take().is_some();
        let outcome = self.pointer.handle(PointerEvent::Leave);
        let layer_changed = self.reconcile_layers();
        let changed =
            !outcome.events.is_empty() || layer_changed || scroll_changed || toast_changed;
        if changed {
            self.mark_semantics_dirty();
        }
        changed
    }

    /// 滚轮/触控板输入（逻辑像素，平台无关）：按指针下滚动链逐层消费；返回是否有偏移改变（请求帧）。
    pub(crate) fn scroll_wheel(
        &mut self,
        point: Point,
        logical_pixels: Point,
        app_scale: f32,
        now: Duration,
    ) -> bool {
        let mut changed = false;
        let mut remaining = logical_pixels;
        // 多行文本输入内部滚动优先于外层滚动区域：指针命中文本输入且它持有内部 `ScrollState` 时先滚内部，
        // 到边界/不溢出时的剩余量沿原逻辑像素继续交给外层滚动链（与嵌套 ScrollArea 同一「边界传外层」）。
        let text_input = self.pointer_hit_at(point).and_then(|hit| {
            self.text_input_place_by_pointer(&hit.target)
                .filter(|place| !place.disabled)
                .map(|place| place.owner)
        });
        if let Some(owner) = text_input
            && let Some(state) = self.mount.text_input_scroll.get(&owner).cloned()
        {
            let before = state.offset();
            let leftover_dp =
                state.scroll_by(crate::scroll_wiring::wheel_delta_dp(remaining, app_scale));
            if state.offset() != before {
                changed = true;
            }
            let scale = if app_scale.is_finite() && app_scale > 0.0 {
                f64::from(app_scale)
            } else {
                1.0
            };
            remaining = Point::new(leftover_dp.x * scale, leftover_dp.y * scale);
        }
        let before: Vec<Point> = self
            .scroll_frames
            .iter()
            .map(|frame| frame.state.offset())
            .collect();
        let _ = self
            .scroll
            .wheel_at(&self.scroll_frames, point, remaining, app_scale, now);
        changed
            || self
                .scroll_frames
                .iter()
                .zip(before)
                .any(|(frame, before)| frame.state.offset() != before)
    }

    /// 滚动条指针按下（适配层在左键按下时先调用）：命中滚动条时消费指针并返回 `true`（内容不接收此
    /// 次按下）；thumb → 开始拖动（后续由 `scroll_pointer_move`/`scroll_pointer_up` 继续/释放），
    /// 轨道 → 按页滚动；锁定 → `Ignored`（消费指针、不滚动）；未命中任何滚动条返回 `false`。
    pub(crate) fn scroll_pointer_down(&mut self, point: Point, now: Duration) -> bool {
        let tokens = self.scroll_tokens.clone();
        let press = self.scroll.press_at(
            &self.scroll_frames,
            point,
            now,
            &tokens,
            self.reduced_motion,
        );
        match press.outcome {
            ScrollBarPressOutcome::ThumbDragStarted => {
                self.scroll_drag = press.area;
                true
            }
            ScrollBarPressOutcome::TrackPage { .. } | ScrollBarPressOutcome::Ignored => true,
            ScrollBarPressOutcome::Outside => false,
        }
    }

    /// 拖动中移动指针（指针已捕获在按下时命中的滚动区域；离开轨道/窗口仍追踪并夹到两端）；
    /// 返回偏移是否改变。没有拖动时返回 `false`。
    pub(crate) fn scroll_pointer_move(&mut self, point: Point, now: Duration) -> bool {
        let Some(area) = self.scroll_drag else {
            return false;
        };
        self.scroll
            .drag_pointer(&self.scroll_frames, area, point, now)
    }

    /// 松开指针：结束滚动条拖动（未在拖动时返回 `false`）。
    pub(crate) fn scroll_pointer_up(&mut self, now: Duration) -> bool {
        let Some(area) = self.scroll_drag.take() else {
            return false;
        };
        let _ = ScrollRuntime::release_pointer(&self.scroll_frames, area, now);
        true
    }

    /// 是否正在拖动滚动条 thumb（指针捕获中）。
    #[must_use]
    pub(crate) fn scroll_drag_active(&self) -> bool {
        self.scroll_drag.is_some()
    }

    /// 指针在非拖动状态下移动：悬停滚动条（靠近时 `Auto` 滚动条显示）；返回是否有变化。
    pub(crate) fn scroll_hover(&mut self, point: Point, now: Duration) -> bool {
        self.scroll.hover_pointer(&self.scroll_frames, point, now)
    }

    /// 窗口失焦/指针离开窗口：清除悬停状态、结束拖动；返回是否有变化。
    pub(crate) fn scroll_blur(&mut self, now: Duration) -> bool {
        let mut changed = self.scroll.clear_hover(&self.scroll_frames, now);
        if let Some(area) = self.scroll_drag.take() {
            let _ = ScrollRuntime::release_pointer(&self.scroll_frames, area, now);
            changed = true;
        }
        changed
    }

    /// 帧末：对每个滚动区域 `flush` 一帧至多一条 `on_scroll` 通知，按挂载点的 `on_scroll` 模板克隆消息
    /// 返回（适配层在 `end_frame()` 之后经 `MessageSender` 入队，触发唤醒/下一帧批处理）。
    #[must_use]
    pub(crate) fn take_scroll_messages(&mut self, now: Duration) -> Vec<M> {
        let notifications = self.scroll.flush_frame(&self.scroll_frames, now, None);
        let mut out = Vec::new();
        for (index, _notification) in notifications {
            if let Some(message) = self
                .scroll_mounts
                .get(index)
                .and_then(|mount| mount.on_scroll.as_ref())
            {
                out.push(message.clone());
            }
        }
        out
    }

    /// 焦点在滚动区域目标上时把 `KeyCommand::Scroll` 交给该目标的滚动链；返回 `None` 表示焦点不在
    /// 滚动目标上（不是滚动命令的消费者，按原逻辑处理）；`Some(bool)` 为是否消费（偏移有改变）。
    pub(super) fn scroll_key_command(
        &mut self,
        command: crate::focus::ScrollCommand,
        now: Duration,
    ) -> Option<bool> {
        let focused = self.focus.focused()?.clone();
        let index = self.scroll_targets.iter().position(|id| *id == focused)?;
        let chain = scroll_chain_for_area(&self.scroll_frames, index);
        let line_step = scroll_line_step_dp(&self.theme);
        let consumed =
            self.scroll
                .key_scroll_in_chain(&self.scroll_frames, &chain, command, line_step, now);
        Some(consumed.is_some())
    }
}
