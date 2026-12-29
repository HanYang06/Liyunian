//! focus 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 键盘事件阶段（按下/释放）；Space 的激活依赖按下挂起、释放触发。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyPhase {
    /// 按下（首次按下 repeat=false，按住重复 repeat=true）。
    Press,
    /// 释放。
    Release,
}

/// 平台无关的按键事件（由适配层归一化后进入分发；主修饰键已按平台归一化到 [`Modifiers::PRIMARY`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    /// 逻辑键。
    pub key: Key,
    /// 修饰键。
    pub modifiers: Modifiers,
    /// 按下或释放。
    pub phase: KeyPhase,
    /// 是否为按住产生的重复事件。
    pub repeat: bool,
}

impl KeyEvent {
    /// 无修饰键的按下事件。
    #[must_use]
    pub const fn press(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::NONE,
            phase: KeyPhase::Press,
            repeat: false,
        }
    }

    /// 无修饰键的释放事件。
    #[must_use]
    pub const fn release(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::NONE,
            phase: KeyPhase::Release,
            repeat: false,
        }
    }

    /// 替换修饰键。
    #[must_use]
    pub const fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }

    /// 设置是否重复。
    #[must_use]
    pub const fn with_repeat(mut self, repeat: bool) -> Self {
        self.repeat = repeat;
        self
    }

    /// 该事件对应的键组合（忽略阶段与重复标志）。
    #[must_use]
    pub const fn chord(&self) -> KeyChord {
        KeyChord {
            key: self.key,
            modifiers: self.modifiers,
        }
    }
}

/// 键组合：逻辑键 + 修饰键的精确匹配（快捷键注册与匹配的单位）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyChord {
    pub(super) key: Key,
    pub(super) modifiers: Modifiers,
}

impl KeyChord {
    /// 用逻辑键与修饰键构造。
    #[must_use]
    pub const fn new(key: Key, modifiers: Modifiers) -> Self {
        Self { key, modifiers }
    }

    /// 无修饰键的组合。
    #[must_use]
    pub const fn plain(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::NONE,
        }
    }

    /// 主修饰键 + 键（例如 Ctrl/Cmd+S）。
    #[must_use]
    pub const fn with_primary(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::PRIMARY,
        }
    }

    /// Shift + 键。
    #[must_use]
    pub const fn with_shift(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::SHIFT,
        }
    }

    /// 主修饰键 + Shift + 键。
    #[must_use]
    pub const fn with_primary_shift(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::PRIMARY.union(Modifiers::SHIFT),
        }
    }

    /// 逻辑键。
    #[must_use]
    pub const fn key(self) -> Key {
        self.key
    }

    /// 修饰键。
    #[must_use]
    pub const fn modifiers(self) -> Modifiers {
        self.modifiers
    }
}

/// 快捷键作用域：全局/窗口快捷键，或某个上下文/焦点作用域。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShortcutScope {
    /// 窗口/应用全局快捷键（最低优先级；模态打开时失效）。
    Global,
    /// 具名作用域（祖先键盘上下文栈或顶层模态作用域链中的快捷键）。
    Scope(ScopeId),
}

/// 同作用域快捷键冲突（注册时返回并记录，调试期应报告给开发者）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutConflict {
    /// 冲突所在作用域。
    pub scope: ShortcutScope,
    /// 冲突的键组合。
    pub chord: KeyChord,
    /// 先前已注册的动作。
    pub existing: ActionId,
    /// 本次试图注册的动作。
    pub requested: ActionId,
}

impl fmt::Display for ShortcutConflict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.scope {
            ShortcutScope::Global => write!(formatter, "全局快捷键冲突: {:?}", self.chord)?,
            ShortcutScope::Scope(scope) => {
                write!(formatter, "作用域 `{scope}` 快捷键冲突: {:?}", self.chord)?
            }
        }
        write!(
            formatter,
            " 已有 `{}`，又注册 `{}`",
            self.existing, self.requested
        )
    }
}

impl std::error::Error for ShortcutConflict {}

/// 快捷键注册表：按 `(作用域, 键组合)` 登记动作；冲突记录为 [`ShortcutConflict`]，冲突组合不分发任何动作。
#[derive(Clone, Debug, Default)]
pub struct ShortcutRegistry {
    pub(super) entries: BTreeMap<(ShortcutScope, KeyChord), Vec<ActionId>>,
    pub(super) conflicts: Vec<ShortcutConflict>,
}

impl ShortcutRegistry {
    /// 新建空注册表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册快捷键：同作用域同组合已有不同动作时记录冲突并返回 `Err`（该组合此后不分发任何动作）。
    ///
    /// 同一动作重复注册是幂等的；同组合在不同作用域注册不冲突（按分发优先级解析）。
    pub fn register(
        &mut self,
        scope: ShortcutScope,
        chord: KeyChord,
        action: ActionId,
    ) -> Result<(), ShortcutConflict> {
        let entry = self.entries.entry((scope.clone(), chord)).or_default();
        if entry.iter().any(|registered| registered == &action) {
            return Ok(());
        }
        if let Some(existing) = entry.first().cloned() {
            let conflict = ShortcutConflict {
                scope,
                chord,
                existing,
                requested: action.clone(),
            };
            entry.push(action);
            self.conflicts.push(conflict.clone());
            return Err(conflict);
        }
        entry.push(action);
        Ok(())
    }

    /// 某作用域某组合当前登记的动作列表（多于一个表示冲突，分发时不执行任何动作）。
    #[must_use]
    pub fn actions(&self, scope: &ShortcutScope, chord: KeyChord) -> Option<&[ActionId]> {
        self.entries.get(&(scope.clone(), chord)).map(Vec::as_slice)
    }

    /// 至今登记的冲突（按发生顺序）。
    #[must_use]
    pub fn conflicts(&self) -> &[ShortcutConflict] {
        &self.conflicts
    }
}

/// 输入法对当前键的处理结果（适配层先让输入法消费；应用快捷键永远不能抢在输入法之前）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImeDisposition {
    /// 没有组字会话。
    #[default]
    Inactive,
    /// 正在组字，但输入法未消费该键：正常进入编辑命令与快捷键分发。
    Composing,
    /// 输入法消费了该键：分发立即结束（不冒泡、不触发快捷键）。
    Consumed,
}

/// 一次按键分发的环境（由运行时/适配层给出；纯值，不读真实时间）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyEnvironment {
    /// 输入法状态。
    pub ime: ImeDisposition,
    /// 注入时钟的当前时刻（typeahead 缓冲 1 秒窗口与重复判定用）。
    pub now: Duration,
}

impl KeyEnvironment {
    /// 显式构造环境。
    #[must_use]
    pub const fn new(ime: ImeDisposition, now: Duration) -> Self {
        Self { ime, now }
    }
}

/// typeahead 缓冲窗口（约 1 秒无字符输入后清空，[listbox.md](../../../docs/design/liyunian-gelv/listbox.md) §5）。
pub const TYPEAHEAD_WINDOW: Duration = Duration::from_secs(1);

/// 方向键/Home/End/PageUp/PageDown 在滚动上下文里产生的滚动命令（供滚动子系统消费；不是滚动状态 API）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollCommand {
    /// 向上一行。
    LineUp,
    /// 向下一行。
    LineDown,
    /// 向左一行。
    LineLeft,
    /// 向右一行。
    LineRight,
    /// 上一页。
    PageUp,
    /// 下一页。
    PageDown,
    /// 回到开头。
    Home,
    /// 到末尾。
    End,
}

/// 激活键类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationKey {
    /// Enter。
    Enter,
    /// Space。
    Space,
}

/// 组合框关闭态方向键展开时的前进方向（`KeyCommand::Expand` 用）：Up 为上一项、Down 为下一项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpandStep {
    /// 上一项（ArrowUp）。
    Previous,
    /// 下一项（ArrowDown）。
    Next,
}

/// 被消费的键产生的命令（运行时把它映射为组件回调/消息；同一用户动作至多一条命令）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyCommand {
    /// 激活焦点控件（按钮/复选框/开关/单选/列表行/菜单项/选项的 Enter/Space 规则见 [`FocusRole`]）。
    Activate {
        /// 被激活的目标。
        target: FocusId,
        /// 触发激活的键。
        key: ActivationKey,
    },
    /// FollowFocus roving 组移动后产生的选中请求（方向键/Home/End，或 Space 选中当前项）。
    RovingSelect {
        /// roving 作用域。
        scope: ScopeId,
        /// 新的活动/焦点项。
        target: FocusId,
    },
    /// OnConfirm roving 组对活动项的确认请求（Enter/Space；列表/菜单随后关闭并归还焦点）。
    RovingConfirm {
        /// roving 作用域。
        scope: ScopeId,
        /// 被确认的活动项。
        target: FocusId,
    },
    /// 文本输入的编辑/导航键（交给 TextInput 接线映射为编辑命令）。
    TextInput(KeyEvent),
    /// 焦点控件在滚动上下文消费的滚动命令。
    Scroll(ScrollCommand),
    /// 组合框关闭态方向键展开意图：打开列表并从初始活动项前进一步（`Up`/`Down`）。
    Expand {
        /// 被激活的触发控件。
        target: FocusId,
        /// 打开后相对初始活动项的前进方向。
        step: ExpandStep,
    },
    /// 请求关闭最顶层浮层/模态（Esc 或 Tab 离开非模态浮层）。
    DismissOverlay {
        /// 要关闭的作用域。
        scope: ScopeId,
    },
    /// 快捷键动作（由运行时映射为应用动作/消息；本模块不内置业务动作）。
    Shortcut {
        /// 命中的作用域。
        scope: ShortcutScope,
        /// 动作标识。
        action: ActionId,
    },
}

/// 按键被哪一层消费（供运行时/测试判断优先级；`Conflict` 表示该快捷键处于冲突态、未执行动作）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySource {
    /// 输入法消费。
    Ime,
    /// 最顶层浮层/模态局部键（Esc 关闭、Tab 离开非模态浮层）。
    Overlay,
    /// Tab/Shift+Tab 焦点导航。
    Focus,
    /// 焦点控件本地键（roving 移动、激活键）。
    Control,
    /// 文本输入编辑键。
    TextInput,
    /// 滚动上下文命令。
    Scroll,
    /// 祖先作用域快捷键。
    Scope,
    /// 全局快捷键。
    Global,
    /// 冲突的快捷键组合（消费但不执行）。
    Conflict,
}

/// 一次按键分发的完整结果（纯值）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyOutcome {
    /// 原始按键事件。
    pub event: KeyEvent,
    /// 是否被某一层消费（未消费的键不再冒泡，可由运行时作为默认动作处理）。
    pub consumed: bool,
    /// 消费它的层（未消费为 None）。
    pub source: Option<KeySource>,
    /// 消费产生的命令（可能没有，例如只移动焦点或重复键被抑制）。
    pub command: Option<KeyCommand>,
    /// 分发过程中发生的焦点变化。
    pub focus_change: Option<FocusChange>,
}

impl KeyOutcome {
    /// 未被任何层消费（可作为默认动作/命令返回给调用方）。
    #[must_use]
    pub fn unhandled(event: KeyEvent) -> Self {
        Self {
            event,
            consumed: false,
            source: None,
            command: None,
            focus_change: None,
        }
    }

    /// 被某一层消费的结果。
    #[must_use]
    pub fn consumed(
        event: KeyEvent,
        source: KeySource,
        command: Option<KeyCommand>,
        focus_change: Option<FocusChange>,
    ) -> Self {
        Self {
            event,
            consumed: true,
            source: Some(source),
            command,
            focus_change,
        }
    }

    /// 是否允许把原事件当作默认动作处理。
    #[must_use]
    pub fn allows_default(&self) -> bool {
        !self.consumed
    }
}

/// 按键分发器：持有快捷键注册表、键盘上下文作用域栈、typeahead 缓冲与 Space 挂起激活；纯逻辑、无 GPUI。
#[derive(Clone, Debug, Default)]
pub struct KeyDispatcher {
    pub(super) shortcuts: ShortcutRegistry,
    pub(super) contexts: Vec<ScopeId>,
    pub(super) typeahead: TypeaheadBuffer,
    pub(super) space_pending: Option<FocusId>,
}

/// typeahead 缓冲（连续字符在 [`TYPEAHEAD_WINDOW`] 内合并；由分发器在非字符键/焦点变化/指针按下时清空）。
#[derive(Clone, Debug, Default)]
pub(crate) struct TypeaheadBuffer {
    pub(super) buffer: String,
    pub(super) last: Option<Duration>,
}

impl TypeaheadBuffer {
    /// 清空缓冲（非字符键、焦点变化、指针按下、列表关闭/重开）。
    pub(crate) fn clear(&mut self) {
        self.buffer.clear();
        self.last = None;
    }

    /// 追加一个字符；距离上次超过窗口时先清空。
    pub(crate) fn push(&mut self, ch: char, now: Duration, window: Duration) {
        if let Some(last) = self.last {
            if now.saturating_sub(last) > window {
                self.buffer.clear();
            }
        }
        self.buffer.push(ch);
        self.last = Some(now);
    }

    /// 当前缓冲文本。
    pub(crate) fn text(&self) -> &str {
        &self.buffer
    }
}

impl KeyDispatcher {
    /// 新建空分发器（无快捷键、无上下文、无挂起激活）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 快捷键注册表（只读）。
    #[must_use]
    pub fn shortcuts(&self) -> &ShortcutRegistry {
        &self.shortcuts
    }

    /// 注册快捷键（同作用域冲突返回 [`ShortcutConflict`] 并记录）。
    pub fn register_shortcut(
        &mut self,
        scope: ShortcutScope,
        chord: KeyChord,
        action: impl Into<ActionId>,
    ) -> Result<(), ShortcutConflict> {
        self.shortcuts.register(scope, chord, action.into())
    }

    /// 压入一个祖先键盘上下文作用域（栈顶最内层，离焦点最近）。
    pub fn push_context(&mut self, scope: ScopeId) {
        self.contexts.push(scope);
    }

    /// 弹出最近压入的指定作用域（从栈顶向下找）；返回是否弹出了。
    pub fn pop_context(&mut self, scope: &ScopeId) -> bool {
        if let Some(index) = self.contexts.iter().rposition(|s| s == scope) {
            self.contexts.remove(index);
            true
        } else {
            false
        }
    }

    /// 当前上下文作用域栈（从最外层到最内层）。
    #[must_use]
    pub fn context_stack(&self) -> &[ScopeId] {
        &self.contexts
    }

    /// 清空 typeahead 缓冲（运行时在指针按下/点击、浮层关闭与重开时调用）。
    pub fn reset_typeahead(&mut self) {
        self.typeahead.clear();
    }

    /// 分发一次按键；`focus` 是窗口焦点模型（分发可能移动焦点或清挂起激活）。
    pub fn dispatch(
        &mut self,
        focus: &mut FocusModel,
        event: KeyEvent,
        env: &KeyEnvironment,
    ) -> KeyOutcome {
        if event.phase == KeyPhase::Press && !matches!(event.key, Key::Character(_)) {
            self.typeahead.clear();
        }
        if env.ime == ImeDisposition::Consumed {
            return KeyOutcome::consumed(event, KeySource::Ime, None, None);
        }
        if self.space_pending.as_ref() != focus.focused() {
            self.space_pending = None;
        }
        if event.phase == KeyPhase::Release {
            return self.dispatch_release(focus, event);
        }
        if focus.focused().is_some() {
            focus.note_key_input();
        }
        if let Some(outcome) = self.dispatch_overlay_keys(focus, event) {
            return outcome;
        }
        if event.key == Key::Tab && !event.modifiers.primary() && !event.modifiers.alt() {
            let direction = if event.modifiers.shift() {
                TabDirection::Backward
            } else {
                TabDirection::Forward
            };
            let change = focus.move_focus(direction, FocusCause::Keyboard);
            self.space_pending = None;
            self.typeahead.clear();
            return KeyOutcome {
                event,
                consumed: true,
                source: Some(KeySource::Focus),
                command: None,
                focus_change: change,
            };
        }
        if let Some(outcome) = self.dispatch_control_keys(focus, event, env) {
            return outcome;
        }
        if let Some(outcome) = self.dispatch_shortcuts(focus, event) {
            return outcome;
        }
        KeyOutcome::unhandled(event)
    }

    /// 最顶层浮层/模态局部键：Esc 关闭请求；非模态浮层内 Tab 关闭浮层并按正常顺序继续。
    pub(super) fn dispatch_overlay_keys(
        &mut self,
        focus: &mut FocusModel,
        event: KeyEvent,
    ) -> Option<KeyOutcome> {
        let plain = !event.modifiers.primary() && !event.modifiers.alt();
        if event.key == Key::Escape && plain {
            let scope_id = focus.overlay_scope_for_focus()?;
            let (allow, trap) = focus
                .scope(&scope_id)
                .map(|s| (s.allows_escape_dismiss(), s.is_trap()))
                .unwrap_or((false, false));
            if allow {
                return Some(KeyOutcome {
                    event,
                    consumed: true,
                    source: Some(KeySource::Overlay),
                    command: Some(KeyCommand::DismissOverlay { scope: scope_id }),
                    focus_change: None,
                });
            }
            if trap {
                return Some(KeyOutcome::consumed(event, KeySource::Overlay, None, None));
            }
            return None;
        }
        if event.key == Key::Tab && plain {
            let scope_id = focus.non_modal_overlay_for_focus()?;
            let close_change = focus.close_scope(&scope_id);
            self.space_pending = None;
            self.typeahead.clear();
            let direction = if event.modifiers.shift() {
                TabDirection::Backward
            } else {
                TabDirection::Forward
            };
            let move_change = focus.move_focus(direction, FocusCause::Keyboard);
            return Some(KeyOutcome {
                event,
                consumed: true,
                source: Some(KeySource::Overlay),
                command: Some(KeyCommand::DismissOverlay { scope: scope_id }),
                focus_change: move_change.or(close_change),
            });
        }
        None
    }

    /// 当前焦点控件的本地键：roving 组 → 激活键 → 文本输入编辑键 → 滚动上下文导航键。
    pub(super) fn dispatch_control_keys(
        &mut self,
        focus: &mut FocusModel,
        event: KeyEvent,
        env: &KeyEnvironment,
    ) -> Option<KeyOutcome> {
        let current = focus.focused().cloned()?;
        let target = focus.target(&current)?.clone();
        if !target.is_enabled() {
            return None;
        }
        let plain = !event.modifiers.primary() && !event.modifiers.alt();
        let roving: Option<(ScopeId, RovingFocus)> =
            focus.roving_scope_of(&current).and_then(|scope| {
                scope
                    .roving_config()
                    .map(|config| (scope.id().clone(), *config))
            });
        let in_roving = roving.is_some();
        if let Some((scope_id, config)) = roving {
            if plain {
                if let Some(step) = roving_step_for_key(config.axis_value(), event.key) {
                    let change = focus.move_roving(step, FocusCause::Keyboard);
                    let command = if change.is_some()
                        && config.activation_value() == RovingActivation::FollowFocus
                    {
                        focus.focused().map(|f| KeyCommand::RovingSelect {
                            scope: scope_id.clone(),
                            target: f.clone(),
                        })
                    } else {
                        None
                    };
                    self.typeahead.clear();
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: change,
                    });
                }
                if matches!(event.key, Key::Home | Key::End) && config.has_home_end() {
                    let step = if event.key == Key::Home {
                        RovingStep::First
                    } else {
                        RovingStep::Last
                    };
                    let change = focus.move_roving(step, FocusCause::Keyboard);
                    let command = if change.is_some()
                        && config.activation_value() == RovingActivation::FollowFocus
                    {
                        focus.focused().map(|f| KeyCommand::RovingSelect {
                            scope: scope_id.clone(),
                            target: f.clone(),
                        })
                    } else {
                        None
                    };
                    self.typeahead.clear();
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: change,
                    });
                }
            }
            if let Key::Character(ch) = event.key {
                if config.has_typeahead() && plain {
                    self.typeahead.push(ch, env.now, TYPEAHEAD_WINDOW);
                    let next_id: Option<FocusId> = {
                        let members: Vec<FocusTarget> = focus
                            .scope_members(&scope_id)
                            .into_iter()
                            .filter(|t| t.is_enabled() && t.is_focusable())
                            .cloned()
                            .collect();
                        let labels: Vec<(&FocusId, &str)> =
                            members.iter().map(|t| (t.id(), t.label_text())).collect();
                        let current_index = members.iter().position(|t| t.id() == &current);
                        typeahead_match(&labels, current_index, self.typeahead.text())
                            .map(|index| members[index].id().clone())
                    };
                    let change = next_id.and_then(|id| {
                        focus
                            .move_roving_to(&id, FocusCause::Keyboard)
                            .ok()
                            .flatten()
                    });
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command: None,
                        focus_change: change,
                    });
                }
            }
            if event.key == Key::Space && plain {
                if !event.repeat {
                    self.space_pending = Some(current.clone());
                }
                self.typeahead.clear();
                return Some(KeyOutcome::consumed(event, KeySource::Control, None, None));
            }
            if event.key == Key::Enter
                && plain
                && config.activation_value() == RovingActivation::OnConfirm
            {
                self.typeahead.clear();
                let command = if event.repeat {
                    None
                } else {
                    Some(KeyCommand::RovingConfirm {
                        scope: scope_id.clone(),
                        target: current.clone(),
                    })
                };
                return Some(KeyOutcome {
                    event,
                    consumed: true,
                    source: Some(KeySource::Control),
                    command,
                    focus_change: None,
                });
            }
        }
        if plain && !in_roving {
            match event.key {
                // 组合框（Select 触发控件）关闭态 Up/Down：打开请求 + 打开后从初始活动项前进一步；
                // Enter/Space 仍走下面的激活键（打开且不移动）。重复按下不重复产生展开命令。
                Key::ArrowUp | Key::ArrowDown if target.role_value() == FocusRole::ComboBox => {
                    self.typeahead.clear();
                    let command = if event.repeat {
                        None
                    } else {
                        Some(KeyCommand::Expand {
                            target: current.clone(),
                            step: if event.key == Key::ArrowUp {
                                ExpandStep::Previous
                            } else {
                                ExpandStep::Next
                            },
                        })
                    };
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: None,
                    });
                }
                Key::Enter if target.role_value().enter_activates() => {
                    let command = if event.repeat {
                        None
                    } else {
                        Some(KeyCommand::Activate {
                            target: current.clone(),
                            key: ActivationKey::Enter,
                        })
                    };
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: None,
                    });
                }
                Key::Space if target.role_value().space_activates() => {
                    if !event.repeat {
                        self.space_pending = Some(current.clone());
                    }
                    self.typeahead.clear();
                    return Some(KeyOutcome::consumed(event, KeySource::Control, None, None));
                }
                _ => {}
            }
        }
        if target.role_value().is_text_input() && is_text_editing_key(event) {
            self.typeahead.clear();
            return Some(KeyOutcome {
                event,
                consumed: true,
                source: Some(KeySource::TextInput),
                command: Some(KeyCommand::TextInput(event)),
                focus_change: None,
            });
        }
        if target.is_scrollable() && plain {
            if let Some(command) = scroll_command_for(event.key) {
                self.typeahead.clear();
                return Some(KeyOutcome {
                    event,
                    consumed: true,
                    source: Some(KeySource::Scroll),
                    command: Some(KeyCommand::Scroll(command)),
                    focus_change: None,
                });
            }
        }
        None
    }

    /// 释放事件：只有 Space 的释放参与激活（按下挂起、释放触发；重复按下不重新挂起）。
    pub(super) fn dispatch_release(
        &mut self,
        focus: &mut FocusModel,
        event: KeyEvent,
    ) -> KeyOutcome {
        if event.key != Key::Space {
            return KeyOutcome::unhandled(event);
        }
        let Some(pending) = self.space_pending.take() else {
            return KeyOutcome::unhandled(event);
        };
        if focus.focused() != Some(&pending) {
            return KeyOutcome::unhandled(event);
        }
        let Some(target) = focus.target(&pending).cloned() else {
            return KeyOutcome::consumed(event, KeySource::Control, None, None);
        };
        if !target.is_enabled() {
            return KeyOutcome::consumed(event, KeySource::Control, None, None);
        }
        let command = if let Some(scope) = focus.roving_scope_of(&pending) {
            let scope_id = scope.id().clone();
            let activation = scope
                .roving_config()
                .map_or(RovingActivation::OnConfirm, |config| {
                    config.activation_value()
                });
            match activation {
                RovingActivation::FollowFocus => Some(KeyCommand::RovingSelect {
                    scope: scope_id,
                    target: pending.clone(),
                }),
                RovingActivation::OnConfirm => Some(KeyCommand::RovingConfirm {
                    scope: scope_id,
                    target: pending.clone(),
                }),
            }
        } else if target.role_value().space_activates() {
            Some(KeyCommand::Activate {
                target: pending.clone(),
                key: ActivationKey::Space,
            })
        } else {
            None
        };
        KeyOutcome {
            event,
            consumed: true,
            source: Some(KeySource::Control),
            command,
            focus_change: None,
        }
    }

    /// 祖先上下文作用域（内层在前）→ 全局快捷键；模态打开时只允许顶层模态作用域链内的作用域。
    pub(super) fn dispatch_shortcuts(
        &self,
        focus: &FocusModel,
        event: KeyEvent,
    ) -> Option<KeyOutcome> {
        let chord = event.chord();
        let modal = focus.top_modal().cloned();
        let modal_chain: Vec<ScopeId> = modal
            .as_ref()
            .map(|scope| focus.scope_chain(scope))
            .unwrap_or_default();
        let mut candidates: Vec<ScopeId> = Vec::new();
        for context in self.contexts.iter().rev() {
            if modal.is_some() && !modal_chain.contains(context) {
                continue;
            }
            if !candidates.contains(context) {
                candidates.push(context.clone());
            }
        }
        if modal.is_some() {
            for scope in &modal_chain {
                if !candidates.contains(scope) {
                    candidates.push(scope.clone());
                }
            }
        }
        for scope in candidates {
            if let Some(outcome) =
                resolve_shortcut(&self.shortcuts, &ShortcutScope::Scope(scope), event, chord)
            {
                return Some(outcome);
            }
        }
        if modal.is_none() {
            if let Some(outcome) =
                resolve_shortcut(&self.shortcuts, &ShortcutScope::Global, event, chord)
            {
                return Some(outcome);
            }
        }
        None
    }
}
