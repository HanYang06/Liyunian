//! focus 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

impl FocusModel {
    /// 新建空焦点模型（没有焦点、没有目标、没有作用域）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 窗口默认焦点位置（找不到祖先/打开者/模态首项时的回退目标）；不改变当前焦点。
    pub fn set_window_default(&mut self, target: Option<FocusId>) {
        self.window_default = target;
    }

    /// 当前窗口默认焦点位置。
    #[must_use]
    pub fn window_default(&self) -> Option<&FocusId> {
        self.window_default.as_ref()
    }

    /// 以同 id 注册或更新目标（保留既有逻辑顺序）；焦点目标因此变为不可聚焦时自动回退并返回变化。
    pub fn register_target(&mut self, target: FocusTarget) -> Option<FocusChange> {
        let id = target.id.clone();
        if let Some(pos) = self.target_index(&id) {
            let was_focused = self.focused.as_ref() == Some(&id);
            self.targets[pos] = target;
            let legal = {
                let t = &self.targets[pos];
                t.enabled && t.focusable && self.reachable(t)
            };
            if was_focused && !legal {
                let parent = self.targets[pos].parent.clone();
                let scope = self.targets[pos].scope.clone();
                let enabled = self.targets[pos].enabled;
                let next = self.fallback_after_loss(parent.as_ref(), scope.as_ref());
                let reason = if enabled {
                    FocusReason::Fallback
                } else {
                    FocusReason::TargetDisabled
                };
                return self.transition(Some(id), next, FocusCause::Programmatic, reason);
            }
            None
        } else {
            self.targets.push(target);
            None
        }
    }

    /// 移除目标（卸载/分支卸载）；若它是当前焦点则按回退规则转移并返回变化。
    pub fn remove_target(&mut self, id: &FocusId) -> Option<FocusChange> {
        let Some(pos) = self.target_index(id) else {
            return None;
        };
        let removed = self.targets.remove(pos);
        if self.focused.as_ref() != Some(id) {
            return None;
        }
        let next = self.fallback_after_loss(removed.parent.as_ref(), removed.scope.as_ref());
        let reason = if next.is_some() && next == self.window_default {
            FocusReason::WindowDefault
        } else {
            FocusReason::Fallback
        };
        self.transition(Some(id.clone()), next, FocusCause::Programmatic, reason)
    }

    /// 按给定的逻辑顺序重排已注册目标：列出的目标按其出现顺序排在前，未列出的目标保持原相对顺序排在其后。
    ///
    /// 运行时每帧按 lowering（逻辑阅读）顺序同步目标：目标卸载后重新挂载（虚拟列表回收重建、条件分支）会
    /// 重新注册到末尾；只保留首次注册顺序会让 Tab 顺序随回收漂移。只改顺序，不改焦点、作用域与目标属性。
    pub fn reorder_targets(&mut self, order: &[FocusId]) {
        let mut rank: BTreeMap<&FocusId, usize> = BTreeMap::new();
        for (index, id) in order.iter().enumerate() {
            rank.entry(id).or_insert(index);
        }
        // 稳定排序：列出的目标按给定顺序在前，未列出的按原相对顺序排在最后。
        self.targets
            .sort_by_key(|target| rank.get(&target.id).copied().unwrap_or(usize::MAX));
    }

    /// 启用/禁用目标；禁用当前焦点目标时立即按回退规则转移并返回变化。
    pub fn set_enabled(&mut self, id: &FocusId, enabled: bool) -> Option<FocusChange> {
        let Some(pos) = self.target_index(id) else {
            return None;
        };
        if self.targets[pos].enabled == enabled {
            return None;
        }
        self.targets[pos].enabled = enabled;
        if !enabled && self.focused.as_ref() == Some(id) {
            let parent = self.targets[pos].parent.clone();
            let scope = self.targets[pos].scope.clone();
            let next = self.fallback_after_loss(parent.as_ref(), scope.as_ref());
            return self.transition(
                Some(id.clone()),
                next,
                FocusCause::Programmatic,
                FocusReason::TargetDisabled,
            );
        }
        None
    }

    /// 声明/更新作用域拓扑（roving 组、面板等），不移动焦点；已存在的同 id 作用域被替换。
    pub fn register_scope(&mut self, scope: FocusScope) {
        if let Some(pos) = self.scopes.iter().position(|s| s.id == scope.id) {
            self.scopes[pos] = scope;
        } else {
            self.scopes.push(scope);
        }
    }

    /// 打开浮层/模态作用域：登记并替换同 id 作用域，焦点进入声明初始项/首个启用成员（模态无成员时清空到 None）。
    ///
    /// 成员按作用域子树计算：浮层内容常把可聚焦项包在自身的 `FocusScope`（如 Menu/ListBox 的 roving 组）里，
    /// 这些目标是打开作用域的后代作用域成员，同样算作可进入的成员（成员自身的 roving 仍按它所属的子作用域工作）。
    /// 非模态浮层没有可聚焦成员时保持当前焦点不变（对应不抢焦点的 Popover）。
    pub fn open_scope(&mut self, scope: FocusScope) -> Option<FocusChange> {
        let scope_id = scope.id.clone();
        let trap = scope.trap;
        let initial = scope.initial.clone();
        if let Some(pos) = self.scopes.iter().position(|s| s.id == scope_id) {
            self.scopes.remove(pos);
        }
        self.scopes.push(scope);
        let mut next: Option<FocusId> = None;
        if let Some(init) = initial {
            if let Some(t) = self.target(&init) {
                // 初始焦点可以是作用域自身的直接成员，也可以位于其内的嵌套非模态作用域（如浮层内容里的
                // Menu/FocusScope roving 面板）：按祖先链判断归属，不再要求目标直接挂在打开的作用域上。
                if self.target_legal(t)
                    && t.scope.as_ref().is_some_and(|target_scope| {
                        self.scope_descends_from(Some(target_scope), &scope_id)
                    })
                {
                    next = Some(init);
                }
            }
        }
        if next.is_none() && self.scope(&scope_id).is_some_and(|s| s.roving.is_some()) {
            next = self.roving_entry(&scope_id, false);
        }
        if next.is_none() {
            next = self
                .targets
                .iter()
                .find(|t| {
                    t.scope.as_ref().is_some_and(|s| {
                        s == &scope_id || self.scope_descends_from(Some(s), &scope_id)
                    }) && self.target_legal(t)
                })
                .map(|t| t.id.clone());
        }
        if next.is_none() && trap {
            next = self.tab_stops().into_iter().next();
        }
        if next.is_none() && !trap {
            return None;
        }
        let previous = self.focused.clone();
        self.transition(previous, next, FocusCause::Keyboard, FocusReason::OpenScope)
    }

    /// 关闭作用域（连同其后代作用域）；若焦点在其内，归还打开者/回退并返回变化。
    pub fn close_scope(&mut self, id: &ScopeId) -> Option<FocusChange> {
        let Some(root) = self.scope(id).cloned() else {
            return None;
        };
        let closing: Vec<ScopeId> = self
            .scopes
            .iter()
            .filter(|s| &s.id == id || self.scope_descends_from(Some(&s.id), id))
            .map(|s| s.id.clone())
            .collect();
        let old_focused = self.focused.clone();
        let focus_inside = old_focused.as_ref().is_some_and(|f| {
            self.target(f)
                .is_some_and(|t| t.scope.as_ref().is_some_and(|s| closing.contains(s)))
        });
        self.scopes.retain(|s| !closing.contains(&s.id));
        if !focus_inside {
            return None;
        }
        let next = self.restore_target(root.opener.as_ref(), old_focused.as_ref());
        let reason = if root.opener.is_some() && next.as_ref() == root.opener.as_ref() {
            FocusReason::OpenerRestore
        } else if next.is_some() && next == self.window_default {
            FocusReason::WindowDefault
        } else {
            FocusReason::Fallback
        };
        self.transition(old_focused, next, FocusCause::Programmatic, reason)
    }

    /// 显式聚焦：目标必须已注册、启用、可聚焦且不在 inert 子树；失败返回 [`FocusError`]。
    ///
    /// 已聚焦同一目标且来源相同时不产生变化；来源改变只更新 focus-visible（可能返回变化）。
    pub fn focus(
        &mut self,
        id: &FocusId,
        cause: FocusCause,
    ) -> Result<Option<FocusChange>, FocusError> {
        let Some(t) = self.target(id) else {
            return Err(FocusError::UnknownTarget(id.clone()));
        };
        if !(t.enabled && t.focusable && self.reachable(t)) {
            return Err(FocusError::Unavailable(id.clone()));
        }
        let previous = self.focused.clone();
        Ok(self.transition(previous, Some(id.clone()), cause, FocusReason::FocusRequest))
    }

    /// 清除焦点（指针点击空白处等）；模态打开时拒绝清除（返回 None），避免把模态内必要焦点清掉。
    pub fn clear_focus(&mut self, cause: FocusCause) -> Option<FocusChange> {
        if self.top_modal_scope().is_some() {
            return None;
        }
        let previous = self.focused.clone();
        self.transition(previous, None, cause, FocusReason::Cleared)
    }

    /// Tab/Shift+Tab 按逻辑顺序移动停靠点；模态陷阱内首尾环绕，非模态到边界不移动（返回 None）。
    ///
    /// 当前焦点不在停靠点（例如非停靠点可聚焦区域）时，从它的逻辑位置之后/之前的第一个停靠点开始。
    pub fn move_focus(
        &mut self,
        direction: TabDirection,
        cause: FocusCause,
    ) -> Option<FocusChange> {
        let stops = self.tab_stops();
        if stops.is_empty() {
            return None;
        }
        let trap = self.top_modal_scope().is_some();
        let current = self.focused.clone();
        let stop_index = current
            .as_ref()
            .and_then(|c| stops.iter().position(|s| s == c));
        let current_order = current.as_ref().and_then(|c| self.target_index(c));
        let next = match (direction, stop_index) {
            (TabDirection::Forward, Some(i)) => {
                if i + 1 < stops.len() {
                    Some(stops[i + 1].clone())
                } else if trap {
                    Some(stops[0].clone())
                } else {
                    None
                }
            }
            (TabDirection::Backward, Some(i)) => {
                if i > 0 {
                    Some(stops[i - 1].clone())
                } else if trap {
                    Some(stops[stops.len() - 1].clone())
                } else {
                    None
                }
            }
            (TabDirection::Forward, None) => stops
                .iter()
                .find(|s| {
                    current_order.is_none_or(|pos| self.target_index(s).is_some_and(|i| i > pos))
                })
                .cloned()
                .or_else(|| if trap { stops.first().cloned() } else { None }),
            (TabDirection::Backward, None) => stops
                .iter()
                .rev()
                .find(|s| {
                    current_order.is_none_or(|pos| self.target_index(s).is_some_and(|i| i < pos))
                })
                .cloned()
                .or_else(|| if trap { stops.last().cloned() } else { None }),
        };
        let next = next?;
        if current.as_ref() == Some(&next) {
            return None;
        }
        self.transition(current, Some(next), cause, FocusReason::Tab { direction })
    }

    /// 当前 Tab 停靠点列表（逻辑顺序；roving 组只贡献一个停靠点，模态打开时只含可达目标）。
    #[must_use]
    pub fn tab_stops(&self) -> Vec<FocusId> {
        let mut stops = Vec::new();
        let mut seen_groups: Vec<&ScopeId> = Vec::new();
        for t in &self.targets {
            if let Some(scope_id) = &t.scope {
                // 作用域已关闭/未注册，或位于非模态浮层中的目标不进窗口 Tab 序列：
                // 非模态浮层的 Tab 由分发器关闭浮层并从打开者继续（listbox.md §4）。
                let Some(scope) = self.scope(scope_id) else {
                    continue;
                };
                if self.in_non_modal_overlay(scope_id) {
                    continue;
                }
                if scope.roving.is_some() {
                    if seen_groups.iter().any(|g| *g == scope_id) {
                        continue;
                    }
                    seen_groups.push(scope_id);
                    if let Some(entry) = self.roving_entry(scope_id, true) {
                        stops.push(entry);
                    }
                    continue;
                }
            }
            if t.tab_stop && self.target_legal(t) {
                stops.push(t.id.clone());
            }
        }
        stops
    }

    /// 焦点目标所属作用域的全部成员（含禁用项，按逻辑顺序）；用于运行时/测试读取组结构。
    #[must_use]
    pub fn scope_members(&self, scope: &ScopeId) -> Vec<&FocusTarget> {
        self.targets
            .iter()
            .filter(|t| t.scope.as_ref() == Some(scope))
            .collect()
    }

    /// 在焦点所在的 roving 组内按步进移动焦点（调用方保证该组存在；Home/End 未绑定时返回 None）。
    pub fn move_roving(&mut self, step: RovingStep, cause: FocusCause) -> Option<FocusChange> {
        let current = self.focused.clone()?;
        let target = self.target(&current)?.clone();
        let scope_id = target.scope.clone()?;
        let roving = self.scope(&scope_id)?.roving?;
        if matches!(step, RovingStep::First | RovingStep::Last) && !roving.home_end {
            return None;
        }
        let members: Vec<FocusId> = self
            .targets
            .iter()
            .filter(|t| t.scope.as_ref() == Some(&scope_id) && self.target_legal(t))
            .map(|t| t.id.clone())
            .collect();
        let index = members.iter().position(|m| m == &current)?;
        let len = members.len();
        let next_index = match step {
            RovingStep::Next => {
                if index + 1 < len {
                    index + 1
                } else if roving.wrap {
                    0
                } else {
                    return None;
                }
            }
            RovingStep::Previous => {
                if index > 0 {
                    index - 1
                } else if roving.wrap {
                    len - 1
                } else {
                    return None;
                }
            }
            RovingStep::First => 0,
            RovingStep::Last => len - 1,
        };
        let next = members[next_index].clone();
        if next == current {
            return None;
        }
        self.transition(
            Some(current),
            Some(next),
            cause,
            FocusReason::Roving { step },
        )
    }

    /// 把焦点移到当前 roving 组内的指定启用成员（typeahead 用）；target 必须与当前焦点同组。
    pub fn move_roving_to(
        &mut self,
        id: &FocusId,
        cause: FocusCause,
    ) -> Result<Option<FocusChange>, FocusError> {
        let Some(current) = self.focused.clone() else {
            return Err(FocusError::Unavailable(id.clone()));
        };
        let Some(target) = self.target(id) else {
            return Err(FocusError::UnknownTarget(id.clone()));
        };
        if !(target.enabled && target.focusable && self.reachable(target)) {
            return Err(FocusError::Unavailable(id.clone()));
        }
        let Some(scope_id) = target.scope.clone() else {
            return Err(FocusError::Unavailable(id.clone()));
        };
        let is_roving = self.scope(&scope_id).is_some_and(|s| s.roving.is_some());
        let current_in_scope = self
            .target(&current)
            .is_some_and(|t| t.scope.as_ref() == Some(&scope_id));
        if !is_roving || !current_in_scope {
            return Err(FocusError::Unavailable(id.clone()));
        }
        let previous = self.focused.clone();
        Ok(self.transition(previous, Some(id.clone()), cause, FocusReason::Typeahead))
    }

    /// 聚焦控件收到键盘输入时把 focus-visible 提升为 true（[state.rs](../state.rs) 的 `KeyInput` 语义）；返回是否改变。
    pub fn note_key_input(&mut self) -> bool {
        if self.focused.is_some() && !self.focus_visible {
            self.focus_visible = true;
            true
        } else {
            false
        }
    }

    /// 当前焦点目标。
    #[must_use]
    pub fn focused(&self) -> Option<&FocusId> {
        self.focused.as_ref()
    }

    /// 当前是否显示焦点环。
    #[must_use]
    pub fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    /// 当前焦点的来源（没有焦点时为 None）。
    #[must_use]
    pub fn focused_cause(&self) -> Option<FocusCause> {
        self.focused_cause
    }

    /// 文本输入光标是否应可见：焦点目标是文本输入时恒为 true（指针聚焦不显示环时仍保留光标）。
    #[must_use]
    pub fn caret_visible(&self) -> bool {
        self.focused
            .as_ref()
            .and_then(|id| self.target(id))
            .is_some_and(|t| t.role.is_text_input() && t.enabled)
    }

    /// 当前焦点目标（完整属性）。
    #[must_use]
    pub fn focused_target(&self) -> Option<&FocusTarget> {
        self.focused.as_ref().and_then(|id| self.target(id))
    }

    /// 按 id 取目标。
    #[must_use]
    pub fn target(&self, id: &FocusId) -> Option<&FocusTarget> {
        self.targets.iter().find(|t| &t.id == id)
    }

    /// 全部已注册目标（逻辑顺序）。
    #[must_use]
    pub fn targets(&self) -> &[FocusTarget] {
        &self.targets
    }

    /// 按 id 取作用域。
    #[must_use]
    pub fn scope(&self, id: &ScopeId) -> Option<&FocusScope> {
        self.scopes.iter().find(|s| &s.id == id)
    }

    /// 全部作用域（声明/打开顺序，最后一个是最近打开的）。
    #[must_use]
    pub fn scopes(&self) -> &[FocusScope] {
        &self.scopes
    }

    /// 顶层模态作用域（最后一个 `trap` 作用域）；没有模态时为 None。
    #[must_use]
    pub fn top_modal(&self) -> Option<&ScopeId> {
        self.scopes.iter().rev().find(|s| s.trap).map(|s| &s.id)
    }

    /// 从给定作用域到最外层祖先的作用域链（含自身）；用于模态快捷键范围与祖先查找。
    #[must_use]
    pub fn scope_chain(&self, start: &ScopeId) -> Vec<ScopeId> {
        let mut chain = Vec::new();
        let mut cursor = Some(start.clone());
        let mut guard = 0usize;
        while let Some(id) = cursor {
            chain.push(id.clone());
            cursor = self.scope(&id).and_then(|s| s.parent.clone());
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        chain
    }

    /// 目标是否可达（存在且不在模态 inert 子树中）。
    #[must_use]
    pub fn is_reachable(&self, id: &FocusId) -> bool {
        self.target(id).is_some_and(|t| self.reachable(t))
    }

    /// 目标是否因顶层模态而 inert（目标存在但不可达）。
    #[must_use]
    pub fn is_inert(&self, id: &FocusId) -> bool {
        self.target(id).is_some_and(|t| !self.reachable(t))
    }

    /// 当前因顶层模态而 inert 的全部目标（逻辑顺序）。
    #[must_use]
    pub fn inert_targets(&self) -> Vec<FocusId> {
        self.targets
            .iter()
            .filter(|t| !self.reachable(t))
            .map(|t| t.id.clone())
            .collect()
    }

    /// 只读快照（语义树/状态层/测试同步用）。
    #[must_use]
    pub fn snapshot(&self) -> FocusSnapshot {
        FocusSnapshot {
            focused: self.focused.clone(),
            focus_visible: self.focus_visible,
            caret_visible: self.caret_visible(),
            modal: self.top_modal().cloned(),
            inert: self.inert_targets(),
        }
    }

    /// 目标在 `targets` 中的逻辑位置。
    pub(super) fn target_index(&self, id: &FocusId) -> Option<usize> {
        self.targets.iter().position(|t| &t.id == id)
    }

    /// 目标是否启用、可聚焦且可达。
    pub(super) fn target_legal(&self, target: &FocusTarget) -> bool {
        target.enabled && target.focusable && self.reachable(target)
    }

    /// 目标可达性：没有模态时全部可达；有模态时只有其作用域链包含顶层模态的目标可达。
    pub(super) fn reachable(&self, target: &FocusTarget) -> bool {
        match self.top_modal_scope() {
            None => true,
            Some(trap) => self.scope_descends_from(target.scope.as_ref(), trap),
        }
    }

    /// 顶层模态作用域的内部引用。
    pub(super) fn top_modal_scope(&self) -> Option<&ScopeId> {
        self.scopes.iter().rev().find(|s| s.trap).map(|s| &s.id)
    }

    /// 该作用域是否位于某个非模态浮层（有 opener 且非 trap）之下；这些成员不进窗口 Tab 序列，
    /// 由分发器在 Tab 时关闭浮层并从打开者继续（listbox.md §4：Tab 离开浮层即关闭）。
    pub(super) fn in_non_modal_overlay(&self, scope: &ScopeId) -> bool {
        let mut cursor = Some(scope.clone());
        let mut guard = 0usize;
        while let Some(id) = cursor {
            let Some(current) = self.scope(&id) else {
                break;
            };
            if current.opener.is_some() && !current.trap {
                return true;
            }
            if current.trap {
                return false;
            }
            cursor = current.parent.clone();
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        false
    }

    /// 某个作用域（或其自身）是否位于 `ancestor` 之下。
    pub(super) fn scope_descends_from(&self, scope: Option<&ScopeId>, ancestor: &ScopeId) -> bool {
        let mut cursor = scope.cloned();
        let mut guard = 0usize;
        while let Some(id) = cursor {
            if &id == ancestor {
                return true;
            }
            cursor = self.scope(&id).and_then(|s| s.parent.clone());
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        false
    }

    /// roving 组的单停靠点：当前焦点仍在本组合法成员上且 `prefer_current` 时用它，否则选中项优先、再首个启用项。
    pub(super) fn roving_entry(&self, scope_id: &ScopeId, prefer_current: bool) -> Option<FocusId> {
        let members: Vec<&FocusTarget> = self
            .targets
            .iter()
            .filter(|t| t.scope.as_ref() == Some(scope_id) && self.target_legal(t))
            .collect();
        if members.is_empty() {
            return None;
        }
        if prefer_current {
            if let Some(current) = &self.focused {
                if members.iter().any(|t| &t.id == current) {
                    return Some(current.clone());
                }
            }
        }
        members
            .iter()
            .find(|t| t.selected)
            .or_else(|| members.first())
            .map(|t| t.id.clone())
    }

    /// 焦点目标所属的 roving 组作用域（若有）。
    pub(super) fn roving_scope_of(&self, id: &FocusId) -> Option<&FocusScope> {
        let target = self.target(id)?;
        let scope_id = target.scope.as_ref()?;
        let scope = self.scope(scope_id)?;
        scope.roving.as_ref().map(|_| scope)
    }

    /// 焦点所在的最近浮层作用域（有 opener 的作用域链成员；含模态）；没有则退回顶层模态。
    pub(super) fn overlay_scope_for_focus(&self) -> Option<ScopeId> {
        if let Some(current) = &self.focused {
            let mut cursor = self.target(current).and_then(|t| t.scope.clone());
            let mut guard = 0usize;
            while let Some(id) = cursor {
                let Some(scope) = self.scope(&id) else {
                    break;
                };
                if scope.opener.is_some() && (scope.trap || self.top_modal_scope().is_none()) {
                    return Some(id);
                }
                if scope.trap {
                    return Some(id);
                }
                cursor = scope.parent.clone();
                guard += 1;
                if guard > self.scopes.len() + 1 {
                    break;
                }
            }
        }
        self.top_modal_scope().cloned()
    }

    /// 焦点所在的最近非模态浮层作用域（Tab 离开时关闭）；模态内返回 None。
    pub(super) fn non_modal_overlay_for_focus(&self) -> Option<ScopeId> {
        let current = self.focused.as_ref()?;
        let mut cursor = self.target(current).and_then(|t| t.scope.clone());
        let mut guard = 0usize;
        while let Some(id) = cursor {
            let Some(scope) = self.scope(&id) else {
                break;
            };
            if scope.trap {
                return None;
            }
            if scope.opener.is_some() {
                return Some(id);
            }
            cursor = scope.parent.clone();
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        None
    }

    /// 沿最近祖先链找第一个合法目标。
    pub(super) fn ancestor_legal(&self, start: Option<&FocusId>) -> Option<FocusId> {
        let mut cursor = start.cloned();
        let mut guard = 0usize;
        while let Some(id) = cursor {
            let Some(t) = self.target(&id) else {
                break;
            };
            if self.target_legal(t) {
                return Some(id);
            }
            cursor = t.parent.clone();
            guard += 1;
            if guard > self.targets.len() + 1 {
                break;
            }
        }
        None
    }

    /// 窗口默认 → 首个停靠点。
    pub(super) fn default_fallback(&self) -> Option<FocusId> {
        if let Some(default) = &self.window_default {
            if let Some(t) = self.target(default) {
                if self.target_legal(t) {
                    return Some(default.clone());
                }
            }
        }
        self.tab_stops().into_iter().next()
    }

    /// 关闭浮层/从丢失处回退：打开者 → 旧焦点（若仍合法）→ 默认。
    pub(super) fn restore_target(
        &self,
        opener: Option<&FocusId>,
        old_focused: Option<&FocusId>,
    ) -> Option<FocusId> {
        if let Some(opener) = opener {
            if let Some(t) = self.target(opener) {
                if self.target_legal(t) {
                    return Some(opener.clone());
                }
                if let Some(found) = self.ancestor_legal(t.parent.as_ref()) {
                    return Some(found);
                }
            }
        }
        if let Some(old) = old_focused {
            if let Some(t) = self.target(old) {
                if let Some(found) = self.ancestor_legal(t.parent.as_ref()) {
                    return Some(found);
                }
            }
        }
        self.default_fallback()
    }

    /// 焦点目标被移除/禁用/不可聚焦后的回退链：roving 组入口 → 最近合法祖先 → 浮层打开者 → 顶层模态首项 → 默认。
    pub(super) fn fallback_after_loss(
        &self,
        parent: Option<&FocusId>,
        scope: Option<&ScopeId>,
    ) -> Option<FocusId> {
        if let Some(scope_id) = scope {
            if self.scope(scope_id).is_some_and(|s| s.roving.is_some()) {
                if let Some(entry) = self.roving_entry(scope_id, false) {
                    return Some(entry);
                }
            }
        }
        if let Some(found) = self.ancestor_legal(parent) {
            return Some(found);
        }
        let mut cursor = scope.cloned();
        let mut guard = 0usize;
        while let Some(scope_id) = cursor {
            let Some(scope) = self.scope(&scope_id) else {
                break;
            };
            if let Some(opener) = &scope.opener {
                if let Some(t) = self.target(opener) {
                    if self.target_legal(t) {
                        return Some(opener.clone());
                    }
                    if let Some(found) = self.ancestor_legal(t.parent.as_ref()) {
                        return Some(found);
                    }
                }
            }
            cursor = scope.parent.clone();
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        if self.top_modal_scope().is_some() {
            if let Some(first) = self.tab_stops().into_iter().next() {
                return Some(first);
            }
        }
        self.default_fallback()
    }

    /// 应用一次焦点转移并返回变化；状态完全相同（同目标、同可见性、同来源）时不产生事件。
    pub(super) fn transition(
        &mut self,
        previous: Option<FocusId>,
        next: Option<FocusId>,
        cause: FocusCause,
        reason: FocusReason,
    ) -> Option<FocusChange> {
        let visible = cause.shows_focus_ring() && next.is_some();
        let next_cause = next.as_ref().map(|_| cause);
        if self.focused == next && self.focus_visible == visible && self.focused_cause == next_cause
        {
            return None;
        }
        self.focused = next.clone();
        self.focus_visible = visible;
        self.focused_cause = next_cause;
        Some(FocusChange {
            previous,
            current: next,
            focus_visible: visible,
            cause,
            reason,
        })
    }
}

/// 平台无关的修饰键集合：`primary` 是适配层归一化后的主修饰键（Windows/Linux Ctrl，macOS Cmd）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers(pub(super) u8);

impl Modifiers {
    /// 没有修饰键。
    pub const NONE: Self = Self(0);
    /// 仅 Shift。
    pub const SHIFT: Self = Self(1);
    /// 仅主修饰键（Ctrl/Cmd）。
    pub const PRIMARY: Self = Self(2);
    /// 仅 Alt。
    pub const ALT: Self = Self(4);

    /// 是否按住主修饰键。
    #[must_use]
    pub const fn primary(self) -> bool {
        self.0 & 2 != 0
    }

    /// 是否按住 Shift。
    #[must_use]
    pub const fn shift(self) -> bool {
        self.0 & 1 != 0
    }

    /// 是否按住 Alt。
    #[must_use]
    pub const fn alt(self) -> bool {
        self.0 & 4 != 0
    }

    /// 是否没有任何修饰键。
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// 叠加主修饰键。
    #[must_use]
    pub const fn with_primary(self) -> Self {
        Self(self.0 | 2)
    }

    /// 叠加 Shift。
    #[must_use]
    pub const fn with_shift(self) -> Self {
        Self(self.0 | 1)
    }

    /// 叠加 Alt。
    #[must_use]
    pub const fn with_alt(self) -> Self {
        Self(self.0 | 4)
    }

    /// 并集（两组合并）。
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// 平台无关的逻辑键（适配层把物理键归一化到这里；不绑定 GPUI）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    /// 字符键（已按当前布局与 Shift 得到字符；中文等输入法文本不走这里而走 IME 事件）。
    Character(char),
    /// Tab。
    Tab,
    /// Enter。
    Enter,
    /// 空格（独立于字符键，用于 Space 激活与 typeahead 清空规则）。
    Space,
    /// Escape。
    Escape,
    /// Backspace。
    Backspace,
    /// Delete。
    Delete,
    /// 上方向键。
    ArrowUp,
    /// 下方向键。
    ArrowDown,
    /// 左方向键。
    ArrowLeft,
    /// 右方向键。
    ArrowRight,
    /// Home。
    Home,
    /// End。
    End,
    /// PageUp。
    PageUp,
    /// PageDown。
    PageDown,
}
