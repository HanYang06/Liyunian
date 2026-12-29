//! 键盘事件分发与文本组合会话判定。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 同 [`Self::handle_key`]，带文本输入环境（真实窗口的塑形快照/剪贴板等；无环境用空宿主）。
    ///
    /// `KeyCommand::TextInput(event)` 分发给当前聚焦的文本输入（`apply_key`）：单行 Enter 提交 on_submit、
    /// 多行换行、字符/删除/移动/选区/复制粘贴按接线层规则；组字中方向键/Enter 先按模型规则确认组字。
    /// 焦点变化（Tab 进入/离开文本输入）后对账 on_focus/on_blur 与失焦 preedit 提交。
    #[allow(clippy::too_many_lines)] // 命令消费（含滚动/浮层/文本输入/键盘与语义 dirty）顺序展开。
    pub(crate) fn handle_key_with(
        &mut self,
        event: KeyEvent,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        self.window_blurred = false;
        if event.phase == KeyPhase::Press {
            // 任何按键都作废上一次尚未消费的待展开步进（新的 Up/Down 会在命令处理里重新登记）；
            // 非字符键清空虚拟列表 typeahead 缓冲（listbox.md §5：方向键/Home/End/Enter/Space/Esc/Tab 清空）。
            self.pending_expand = None;
            if !matches!(event.key, Key::Character(_)) {
                self.virtual_typeahead.clear();
            }
        }
        // 虚拟列表 typeahead（带惰性标签来源的列表项聚焦时）：字符键先于焦点模型分派被拦截，只移动活动项。
        if event.phase == KeyPhase::Press
            && !event.modifiers.primary()
            && !event.modifiers.alt()
            && let Key::Character(ch) = event.key
            && let Some(changed) = self.handle_virtual_list_typeahead(ch, now)
        {
            if changed {
                self.mark_semantics_dirty();
            }
            return changed;
        }
        // 虚拟列表：方向键/Home/End/PageUp/PageDown 先于焦点模型分派被拦截——只移动列表内部的活动项（稳定 key
        // 记录在 `VirtualListState`、clamp 首尾、Page 按可见行数、跳过实现窗口内禁用行、最小滚入视野、不发消息），
        // 可跨越只实现的窗口；Enter/Space 仍交 `FocusModel` 的 `RovingConfirm` 调焦点行自己的 `on_press`。
        if event.phase == KeyPhase::Press
            && !event.modifiers.primary()
            && !event.modifiers.alt()
            && matches!(
                event.key,
                Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown
            )
            && let Some(changed) = self.handle_virtual_list_key(event.key)
        {
            if changed {
                self.mark_semantics_dirty();
            }
            return changed;
        }
        let space_press = event.phase == KeyPhase::Press
            && event.key == Key::Space
            && !event.modifiers.primary()
            && !event.modifiers.alt();
        let space_release = event.phase == KeyPhase::Release && event.key == Key::Space;
        if event.phase == KeyPhase::Press && event.key != Key::Space {
            self.key_pressed = None;
        }
        let escape_press = event.phase == KeyPhase::Press && event.key == Key::Escape;
        // 组字中：输入法未消费的键继续正常分发（`Composing`，不抢快捷键）；由接线层按组字规则确认/取消。
        let ime = if self.focused_text_input_composing() {
            ImeDisposition::Composing
        } else {
            ImeDisposition::Inactive
        };
        let key_env = KeyEnvironment::new(ime, now);
        let outcome = self.keys.dispatch(&mut self.focus, event, &key_env);
        let had_command = outcome.command.is_some();
        let mut changed = outcome.focus_change.is_some() || outcome.command.is_some();
        if space_press
            && outcome.consumed
            && outcome.command.is_none()
            && outcome.focus_change.is_none()
        {
            // Space 按下挂起：给焦点目标显示 pressed 视觉（释放时由激活命令清除）。
            self.key_pressed = self.focus.focused().cloned();
        }
        if space_release {
            self.key_pressed = None;
        }
        if let Some(command) = outcome.command.clone() {
            match command {
                KeyCommand::Activate { target, .. }
                | KeyCommand::RovingSelect { target, .. }
                | KeyCommand::RovingConfirm { target, .. } => {
                    if self.activate_focus_target(&target, now) {
                        changed = true;
                    }
                }
                KeyCommand::Scroll(command) => {
                    // 滚动接线：焦点在可滚动目标上时沿该目标所在滚动链只让第一个能改变偏移的容器消费；
                    // 偏移没有变化（到边界/轴不活动）时不请求帧；焦点不在滚动目标上时记录到未消费命令表。
                    if let Some(scrolled) = self.scroll_key_command(command, now) {
                        changed = scrolled || outcome.focus_change.is_some();
                    } else {
                        self.record_deferred_command(KeyCommand::Scroll(command));
                        changed = true;
                    }
                }
                KeyCommand::DismissOverlay { scope } => {
                    // Esc 关闭当前焦点所在浮层/顶层模态；非模态 Tab 离开也走 DismissOverlay（Programmatic）。
                    let reason = if escape_press {
                        DismissReason::Escape
                    } else {
                        DismissReason::Programmatic
                    };
                    let messages =
                        self.overlays
                            .dismiss_scope(&scope, reason, &mut self.focus, now);
                    for message in messages {
                        self.sender.send(message);
                    }
                    changed = true;
                }
                KeyCommand::Expand { target, step } => {
                    // 组合框关闭态 Up/Down：激活触发控件（发打开请求消息），并登记打开后前进一步的待办。
                    if self.activate_focus_target(&target, now) {
                        self.pending_expand = Some((target, step));
                    }
                    changed = true;
                }
                KeyCommand::TextInput(key_event) => {
                    if let Some(owner) = self.focused_text_input_owner() {
                        let outcome = self.run_text_input(
                            owner,
                            now,
                            reborrow_env(&mut env),
                            |runtime, host| runtime.handle_key(owner, key_event, host),
                        );
                        if self.dispatch_text_input_outcome(outcome) {
                            changed = true;
                        }
                    }
                }
                other @ KeyCommand::Shortcut { .. } => {
                    self.record_deferred_command(other);
                    changed = true;
                }
            }
        }
        // 多行文本输入的显式提交：主修饰键（Windows Ctrl）+Enter → on_submit 一次、不插入换行；
        // 单行 Enter 的提交在接线层 apply_key（KeyCommand::TextInput），普通 Enter 在多行插入换行。
        if event.phase == KeyPhase::Press
            && event.key == Key::Enter
            && event.modifiers.primary()
            && !event.modifiers.alt()
            && !self.focused_text_input_composing()
            && let Some(owner) = self.focused_text_input_owner()
            && let Some(slot) = self.mount.text_inputs.slot(owner)
            && slot.state.is_multiline()
            && let Some(message) = slot.on_submit.clone()
        {
            self.sender.send(message);
            changed = true;
        }
        if event.phase == KeyPhase::Press && self.handle_split_key(event) {
            changed = true;
        }
        if escape_press && !had_command {
            // 兜底 1：焦点在 Toast 动作/关闭按钮上 → Esc 按 Dismissed 关闭该条（toast.md：焦点在 Toast 内按 Esc）。
            // 兜底 2：焦点不在浮层作用域内时，Esc 关闭最上层模态（仅当其策略允许 Esc 关闭；不允许时陷阱吞掉）。
            // 兜底 3：没有模态时，Esc 隐藏当前悬停/聚焦的 Tooltip（立即隐藏，不产生消息）。
            let toast_focus = self
                .focus
                .focused()
                .cloned()
                .and_then(|id| parse_toast_focus_id(&id));
            let mut handled = false;
            if let Some((id, _is_action)) = toast_focus {
                handled = true;
                let messages = self.overlays.dismiss_toast(id, now);
                for message in messages {
                    self.sender.send(message);
                }
                changed = true;
            }
            if !handled {
                let modal_scope = self.overlays.host().topmost_modal().map(|key| {
                    let allow = self
                        .overlays
                        .host()
                        .info(&key)
                        .is_some_and(|info| info.dismiss_on_escape);
                    (self.overlays.host().scope_for(&key), allow)
                });
                if let Some((Some(scope), allow)) = modal_scope {
                    handled = true;
                    if allow {
                        let messages = self.overlays.dismiss_scope(
                            &scope,
                            DismissReason::Escape,
                            &mut self.focus,
                            now,
                        );
                        for message in messages {
                            self.sender.send(message);
                        }
                        changed = true;
                    }
                }
            }
            if !handled && self.overlays.escape_tooltip(&mut self.focus) {
                changed = true;
            }
        }
        if self.key_pressed.is_some() && self.focus.focused() != self.key_pressed.as_ref() {
            self.key_pressed = None;
        }
        // 焦点 → 虚拟列表活动项：Tab 进入列表或 roving 焦点变化后把活动项同步到焦点所在项。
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

    /// 当前聚焦的文本输入是否处于活动组字会话（决定键盘分发的 `ImeDisposition`）。
    fn focused_text_input_composing(&self) -> bool {
        self.focused_text_input_owner()
            .and_then(|owner| self.mount.text_inputs.slot(owner))
            .is_some_and(|slot| slot.state.display().is_composing())
    }
}
