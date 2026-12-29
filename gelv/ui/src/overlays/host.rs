//! 窗口级浮层宿主 [`OverlayHost`]：注册/关闭策略/排序/可见性与输入资格/作用域映射。

use crate::error::UiError;
use crate::focus::{FocusModel, FocusScope, ScopeId};
use crate::geometry::{Point, Rect};

#[allow(clippy::wildcard_imports)]
use super::*;

/// 窗口级浮层宿主：注册、更新、移除、重排与关闭策略的纯状态机（不绘制、不读时钟、不直接调回调）。
///
/// 条目按到达顺序存放在内部表中，查找/排序都按 [`OverlayKey`] 进行；[`OverlayHost::effective_order`]
/// 是绘制与命中的权威顺序（自下而上）。
#[derive(Clone, Debug)]
pub struct OverlayHost {
    /// 四层解析值。
    layers: LayerValues,
    /// 当前条目（Opening/Open/Closing；Closed 的条目已移除）。
    entries: Vec<OverlayEntry>,
    /// 下一个打开顺序号。
    next_order: u64,
}

/// 宿主内部条目：键、选项、生命周期状态、锚点/定位与打开来源。
#[derive(Clone, Debug)]
struct OverlayEntry {
    /// 稳定键。
    key: OverlayKey,
    /// 选项。
    options: OverlayOptions,
    /// 生命周期状态（不会存 Closed）。
    state: OverlayState,
    /// 打开顺序（宿主单调递增，同层后开在上）。
    order: u64,
    /// 锚点矩形。
    anchor: Option<Rect>,
    /// 定位结果。
    position: PositionResult,
    /// 打开来源。
    open_trigger: OpenTrigger,
    /// 关闭原因（进入 Closing 时写入；重开时清空）。
    dismiss_reason: Option<DismissReason>,
}

impl OverlayHost {
    /// 新建空宿主（只登记层值；条目由 [`OverlayHost::open`] 加入）。
    #[must_use]
    pub fn new(layers: LayerValues) -> Self {
        Self {
            layers,
            entries: Vec::new(),
            next_order: 0,
        }
    }

    /// 宿主当前的层级值。
    #[must_use]
    pub fn layers(&self) -> LayerValues {
        self.layers
    }

    /// 条目下标（按到达顺序）；不存在为 None。
    fn index_of(&self, key: &OverlayKey) -> Option<usize> {
        self.entries.iter().position(|entry| &entry.key == key)
    }

    /// 只读条目。
    fn entry(&self, key: &OverlayKey) -> Option<&OverlayEntry> {
        self.index_of(key).map(|index| &self.entries[index])
    }

    /// 父链祖先（自键本身起：键、父、祖父…，带环保护）。
    fn raw_chain(&self, key: &OverlayKey) -> Vec<OverlayKey> {
        let mut chain = Vec::new();
        let mut cursor = Some(key.clone());
        let mut guard = 0usize;
        while let Some(current) = cursor {
            chain.push(current.clone());
            if guard > self.entries.len() {
                break;
            }
            cursor = self
                .entry(&current)
                .and_then(|entry| entry.options.parent.clone());
            guard += 1;
        }
        chain
    }

    /// 浮层自身层值与祖先层值的最大值（递归定义：effective(child) = max(layer(child), effective(parent))）。
    fn effective_layer_value(&self, key: &OverlayKey) -> f64 {
        let mut value = self
            .entry(key)
            .map_or(0.0, |entry| self.layers.value(entry.options.layer));
        // 用指向条目表的只读父链引用遍历（含环保护），不克隆父键。
        let mut current: Option<&OverlayKey> = self
            .entry(key)
            .and_then(|entry| entry.options.parent.as_ref());
        let mut guard = 0usize;
        while let Some(parent) = current {
            if guard > self.entries.len() {
                break;
            }
            let Some(entry) = self.entry(parent) else {
                break;
            };
            value = value.max(self.layers.value(entry.options.layer));
            current = entry.options.parent.as_ref();
            guard += 1;
        }
        value
    }

    /// 父链等价判断：candidate 是否位于 ancestor 的子树中（含自身）。
    fn in_subtree(&self, candidate: &OverlayKey, ancestor: &OverlayKey) -> bool {
        if candidate == ancestor {
            return true;
        }
        let mut cursor = self
            .entry(candidate)
            .and_then(|entry| entry.options.parent.clone());
        let mut guard = 0usize;
        while let Some(parent) = cursor {
            if &parent == ancestor {
                return true;
            }
            if guard > self.entries.len() {
                break;
            }
            cursor = self
                .entry(&parent)
                .and_then(|entry| entry.options.parent.clone());
            guard += 1;
        }
        false
    }

    /// 校验打开参数：键非空、模态性与层/陷阱一致、父浮层存在且不成环。
    fn validate_open(&self, key: &OverlayKey, options: &OverlayOptions) -> Result<(), UiError> {
        if key.as_str().trim().is_empty() {
            return Err(UiError::new("浮层 key 不能为空"));
        }
        if options.modal != (options.layer == OverlayLayer::Modal) {
            return Err(UiError::new(format!(
                "浮层「{key}」的模态选项与层级不一致：模态浮层必须使用 layer.modal 层"
            )));
        }
        if options.modal != options.focus.is_trap() {
            return Err(UiError::new(format!(
                "浮层「{key}」的模态性必须与焦点陷阱一致：模态浮层启用 trap，非模态浮层不启用 trap"
            )));
        }
        if let Some(parent) = &options.parent {
            if parent == key {
                return Err(UiError::new(format!("浮层「{key}」不能把自己设为父浮层")));
            }
            if self.entry(parent).is_none() {
                return Err(UiError::new(format!(
                    "浮层「{key}」的父浮层「{parent}」不存在"
                )));
            }
            if self.in_subtree(parent, key) {
                return Err(UiError::new(format!(
                    "浮层「{key}」的父链成环：父浮层「{parent}」位于它的子树中"
                )));
            }
        }
        Ok(())
    }

    /// 打开或重开浮层（overlays.md `6.1）：登记为 Opening 并等待首帧展示。
    ///
    /// 返回 `Ok(true)` 表示开始了一个新的打开周期（新插入，或 Closing 中中断退场重新打开：取新的打开顺序、
    /// 清空关闭原因、替换触发来源）；返回 `Ok(false)` 表示该键已处于 Opening/Open：幂等，不重复实例、不重置
    /// 打开顺序，只更新锚点与定位结果（便于运行时把最新的测量结果写回）。
    ///
    /// # Errors
    ///
    /// 键为空/纯空白；模态选项与层级或焦点陷阱不一致；父浮层不存在、等于自己或父链成环时返回可读
    /// [`UiError`]（中文消息，不改动宿主状态）。
    pub fn open(
        &mut self,
        key: impl Into<OverlayKey>,
        options: OverlayOptions,
        anchor: Option<Rect>,
        position: PositionResult,
        trigger: OpenTrigger,
    ) -> Result<bool, UiError> {
        let key = key.into();
        self.validate_open(&key, &options)?;
        if let Some(index) = self.index_of(&key) {
            if self.entries[index].state == OverlayState::Closing {
                let order = self.next_order;
                self.next_order += 1;
                let entry = &mut self.entries[index];
                entry.options = options;
                entry.state = OverlayState::Opening;
                entry.order = order;
                entry.anchor = anchor;
                entry.position = position;
                entry.open_trigger = trigger;
                entry.dismiss_reason = None;
                return Ok(true);
            }
            let entry = &mut self.entries[index];
            entry.anchor = anchor;
            entry.position = position;
            return Ok(false);
        }
        let order = self.next_order;
        self.next_order += 1;
        self.entries.push(OverlayEntry {
            key,
            options,
            state: OverlayState::Opening,
            order,
            anchor,
            position,
            open_trigger: trigger,
            dismiss_reason: None,
        });
        Ok(true)
    }

    /// 首帧展示完成：Opening -> Open，并按焦点策略建立焦点作用域（模态/`move_focus` 进入内部，其余只登记）。
    ///
    /// 返回 true 表示本次从 Opening 进入 Open（建立了焦点/语义同步点）；非 Opening 状态返回 false（幂等）。
    /// `trap(true)` 或 `move_focus(true)` 用 [`FocusModel::open_scope`]：陷阱作用域使背景目标 inert、焦点进入
    /// 声明初始项或第一个启用可聚焦成员；`move_focus(false)` 用 [`FocusModel::register_scope`] 不移动焦点。
    pub fn show(&mut self, key: &OverlayKey, focus: &mut FocusModel) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        if self.entries[index].state != OverlayState::Opening {
            return false;
        }
        let policy = self.entries[index].options.focus.clone();
        let dismiss_on_escape = self.entries[index].options.dismiss_on_escape;
        let scope_id = policy.scope_for(key);
        let parent_scope = policy.parent_scope_id().cloned().or_else(|| {
            self.entries[index]
                .options
                .parent
                .as_ref()
                .and_then(|parent| self.entry(parent))
                .map(|parent| parent.options.focus.scope_for(&parent.key))
        });
        let mut scope = FocusScope::new(scope_id)
            .trap(policy.is_trap())
            .dismiss_on_escape(dismiss_on_escape);
        if let Some(parent) = parent_scope {
            scope = scope.parent(parent);
        }
        if let Some(opener) = policy.opener_id() {
            scope = scope.opener(opener.clone());
        }
        if let Some(initial) = policy.initial_id() {
            scope = scope.initial(initial.clone());
        }
        if policy.is_trap() || policy.moves_focus() {
            let _ = focus.open_scope(scope);
        } else {
            focus.register_scope(scope);
        }
        self.entries[index].state = OverlayState::Open;
        true
    }

    /// 请求关闭一个浮层（唯一意图）：仅 Opening/Open 可关闭，进入 Closing、记录原因并关闭/归还焦点作用域。
    ///
    /// 策略校验：`Escape` 需 `dismiss_on_escape`、`OutsidePress` 需 `dismiss_on_outside_press`、`AnchorLost`
    /// 需 `close_on_anchor_lost`；`TriggerActivated`/`CloseButton`/`Programmatic` 总是允许。同一打开周期内
    /// 重复请求、Closing 或不存在返回 None（不会重复发关闭事件）。关闭时调用 [`FocusModel::close_scope`]：
    /// 焦点在该作用域内则归还 opener 或按回退链落点，不在则只移除作用域。
    pub fn request_dismiss(
        &mut self,
        key: &OverlayKey,
        reason: DismissReason,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let index = self.index_of(key)?;
        if !matches!(
            self.entries[index].state,
            OverlayState::Opening | OverlayState::Open
        ) {
            return None;
        }
        let options = &self.entries[index].options;
        let allowed = match reason {
            DismissReason::Escape => options.dismiss_on_escape,
            DismissReason::OutsidePress => options.dismiss_on_outside_press,
            DismissReason::AnchorLost => options.close_on_anchor_lost,
            DismissReason::TriggerActivated
            | DismissReason::CloseButton
            | DismissReason::Programmatic => true,
        };
        if !allowed {
            return None;
        }
        self.entries[index].state = OverlayState::Closing;
        self.entries[index].dismiss_reason = Some(reason);
        let scope = self.entries[index].options.focus.scope_for(key);
        let _ = focus.close_scope(&scope);
        Some(DismissIntent {
            overlay: key.clone(),
            reason,
        })
    }

    /// 按焦点作用域请求关闭（运行时把 `KeyCommand::DismissOverlay { scope }` 映射到这里）。
    ///
    /// Esc 用 [`DismissReason::Escape`]；非模态浮层 Tab 离开用 [`DismissReason::Programmatic`]（DismissReason
    /// 无 TabOut 变体）。作用域不属于任何条目或不可关闭时返回 None；幂等由 [`OverlayHost::request_dismiss`] 保证。
    ///
    /// 与 [`focus`] 模块的接点：`KeyDispatcher` 对模态内焦点返回顶层模态作用域（`overlay_scope_for_focus`），
    /// 对非模态浮层内焦点返回该浮层作用域。为满足 overlays.md `5.2「Esc 关闭当前焦点所在的浮层（或顶层模态）」，
    /// 本方法再按当前焦点所在的**最近浮层作用域**解析：焦点位于该作用域内嵌的更深浮层（例如 Dialog 里打开的
    /// Select 菜单）时，先关闭那个更深的浮层（焦点归还它的 opener），下一次 Esc 再关闭该作用域本身。
    /// 焦点不在任何内嵌浮层作用域时按传入作用域对应条目关闭。
    pub fn request_dismiss_for_scope(
        &mut self,
        scope: &ScopeId,
        reason: DismissReason,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let target_scope = self
            .nearest_overlay_scope_for_focus(scope, focus)
            .unwrap_or_else(|| scope.clone());
        let key = self.key_for_scope(&target_scope)?;
        self.request_dismiss(&key, reason, focus)
    }

    /// 焦点所在且位于 base 作用域子树内的最近浮层作用域（含 base 自身）；没有则 None。
    fn nearest_overlay_scope_for_focus(
        &self,
        base: &ScopeId,
        focus: &FocusModel,
    ) -> Option<ScopeId> {
        let base_key = self.key_for_scope(base)?;
        let focused = focus.focused()?;
        let target = focus.target(focused)?;
        let start = target.scope_id()?.clone();
        for scope_id in focus.scope_chain(&start) {
            if let Some(key) = self.key_for_scope(&scope_id)
                && (key == base_key || self.in_subtree(&key, &base_key))
            {
                return Some(scope_id);
            }
        }
        None
    }

    /// 关闭某浮层的全部子浮层（Opening/Open 的子条目）：按有效顺序自上而下，以 [`DismissReason::Programmatic`]
    /// 逐个进入 Closing，返回全部意图（每个子浮层至多一个）。
    ///
    /// 运行时在关闭父浮层前调用它，先分发子浮层意图再调 [`OverlayHost::request_dismiss`] 关闭父浮层，保证
    /// 每个浮层只收到一次关闭事件且不残留孤立子浮层。已处于 Closing 的子条目不会再产生意图。
    pub fn close_descendants(
        &mut self,
        key: &OverlayKey,
        focus: &mut FocusModel,
    ) -> Vec<DismissIntent> {
        let mut children = self.descendants(key);
        let mut intents = Vec::new();
        while let Some(child) = children.pop() {
            if let Some(intent) = self.request_dismiss(&child, DismissReason::Programmatic, focus) {
                intents.push(intent);
            }
        }
        intents
    }

    /// 退场结束：把 Closing 条目从宿主移除（返回 true）；非 Closing 或不存在返回 false。
    ///
    /// 调用后该键回到 [`OverlayState::Closed`]，不再绘制、不占焦点/语义；需要重新显示时由父层再次
    /// [`OverlayHost::open`] 开始新的打开周期（不叠加实例、不泄漏计时器/监听）。
    pub fn finish_close(&mut self, key: &OverlayKey) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        if self.entries[index].state != OverlayState::Closing {
            return false;
        }
        self.entries.remove(index);
        true
    }

    /// 定位/锚点更新（窗口 resize、滚动、布局变化、DPI 改变时由运行时调用）：不改变状态、顺序、焦点与
    /// 关闭策略，只更新锚点与定位结果；条目存在即返回 true。
    pub fn reposition(
        &mut self,
        key: &OverlayKey,
        anchor: Option<Rect>,
        position: PositionResult,
    ) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        self.entries[index].anchor = anchor;
        self.entries[index].position = position;
        true
    }

    /// 切换条目的可交互性（Toast 区域在模态开关/是否存在可交互 Toast 时由运行时切换）；条目存在返回 true。
    pub fn set_interactive(&mut self, key: &OverlayKey, interactive: bool) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        self.entries[index].options.interactive = interactive;
        true
    }

    /// 锚点被卸载/隐藏：默认（`close_on_anchor_lost`）请求以 [`DismissReason::AnchorLost`] 关闭。
    ///
    /// 条目没有记录锚点（程序化定位/模态）、不在 Opening/Open、策略关闭了锚点丢失关闭时返回 None。
    pub fn anchor_lost(
        &mut self,
        key: &OverlayKey,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let index = self.index_of(key)?;
        let entry = &self.entries[index];
        if entry.anchor.is_none()
            || !matches!(entry.state, OverlayState::Opening | OverlayState::Open)
            || !entry.options.close_on_anchor_lost
        {
            return None;
        }
        self.request_dismiss(key, DismissReason::AnchorLost, focus)
    }

    /// 外部指针按下（point 为窗口坐标 dp，press_sequence 为本次 press 的序列号，同一 press 的 release 沿用）：
    /// 命中策略时返回唯一关闭意图，否则 None（调用方继续把 press 路由给 [`OverlayHost::pointer_target`]）。
    ///
    /// 规则（overlays.md `6.3 防误触）：当前最上层可接收输入的非 Toast 浮层（及其父链）是相关链；
    /// 1) 链上任何条目的 Pointer 打开序列等于本次 press 序列——这是"打开那次 press"的按下/释放，返回 None；
    /// 2) 点在相关链最上层浮层的内容矩形内、或点在某个可接收输入的浮层（含 Toast 表面）矩形内 → 不属于外部；
    /// 3) 点在某条非模态浮层的锚点矩形内 → 该浮层以 [`DismissReason::TriggerActivated`] 关闭（再次点击锚点
    ///    切换关闭，模态下背景锚点不可达，按第 4 条处理）；
    /// 4) 否则若最上层浮层允许外部点击关闭 → [`DismissReason::OutsidePress`]（模态即遮罩点击），否则 None。
    ///
    /// 运行时应先调用本方法：返回 Some 意图时消费本次 press（不把点击同时送给父浮层内容），否则按
    /// [`OverlayHost::pointer_target`] 路由。
    pub fn outside_press(
        &mut self,
        point: Point,
        press_sequence: u64,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let top = self.top_input_key()?;
        let chain = self.raw_chain(&top);
        for key in &chain {
            if let Some(entry) = self.entry(key)
                && let OpenTrigger::Pointer {
                    press_sequence: open_seq,
                } = entry.open_trigger
                && open_seq == press_sequence
            {
                return None;
            }
        }
        if self
            .entry(&top)
            .is_some_and(|entry| entry.position.rect.contains(point))
        {
            return None;
        }
        if self.pointer_target(point).is_some() {
            return None;
        }
        for key in &chain {
            let Some(entry) = self.entry(key) else {
                continue;
            };
            if entry.options.modal {
                continue;
            }
            if entry.anchor.is_some_and(|anchor| anchor.contains(point)) {
                let key = key.clone();
                return self.request_dismiss(&key, DismissReason::TriggerActivated, focus);
            }
        }
        let entry = self.entry(&top)?;
        if entry.options.dismiss_on_outside_press {
            self.request_dismiss(&top, DismissReason::OutsidePress, focus)
        } else {
            None
        }
    }

    /// 键对应的条目状态；不存在的键返回 [`OverlayState::Closed`]。
    #[must_use]
    pub fn state(&self, key: &OverlayKey) -> OverlayState {
        match self.entry(key) {
            Some(entry) => entry.state,
            None => OverlayState::Closed,
        }
    }

    /// 条目只读快照；不存在返回 None。
    #[must_use]
    pub fn info(&self, key: &OverlayKey) -> Option<OverlayInfo> {
        let entry = self.entry(key)?;
        Some(OverlayInfo {
            key: entry.key.clone(),
            layer: entry.options.layer,
            parent: entry.options.parent.clone(),
            state: entry.state,
            order: entry.order,
            effective_layer: self.effective_layer_value(key),
            anchor: entry.anchor,
            position: entry.position,
            open_trigger: entry.open_trigger,
            dismiss_reason: entry.dismiss_reason,
            modal: entry.options.modal,
            interactive: entry.options.interactive,
            focus_scope: entry.options.focus.scope_for(key),
            dismiss_on_escape: entry.options.dismiss_on_escape,
            dismiss_on_outside_press: entry.options.dismiss_on_outside_press,
            close_on_anchor_lost: entry.options.close_on_anchor_lost,
            semantic_visible: self.semantic_visible(key),
            can_receive_input: self.can_receive_input(key),
        })
    }

    /// 有效绘制/命中顺序（自下而上）：层级值小在下、大在上；有效层级相同则打开顺序早的在下、晚的在上；
    /// 子浮层的有效层级取自身与父链层值的最大者，因此总排在父链之上（即使自身层 token 更小）。
    /// 包含 Opening/Closing 条目（退场动画期间仍在绘制，直到 [`OverlayHost::finish_close`] 移除）。
    #[must_use]
    pub fn effective_order(&self) -> Vec<OverlayKey> {
        let mut items: Vec<(&OverlayEntry, f64)> = self
            .entries
            .iter()
            .map(|entry| (entry, self.effective_layer_value(&entry.key)))
            .collect();
        items.sort_by(|left, right| {
            left.1
                .total_cmp(&right.1)
                .then_with(|| left.0.order.cmp(&right.0.order))
        });
        items
            .into_iter()
            .map(|(entry, _)| entry.key.clone())
            .collect()
    }

    /// 最上层条目（[`OverlayHost::effective_order`] 的最后一项）；空宿主为 None。
    #[must_use]
    pub fn topmost(&self) -> Option<OverlayKey> {
        self.effective_order().pop()
    }

    /// 最上层模态条目：Open 且模态、按有效顺序最高者（模态可嵌套，只有它的子树可访问）。没有打开模态时为 None。
    #[must_use]
    pub fn topmost_modal(&self) -> Option<OverlayKey> {
        let order = self.effective_order();
        order.into_iter().rev().find(|key| {
            self.entry(key)
                .is_some_and(|entry| entry.options.modal && entry.state == OverlayState::Open)
        })
    }

    /// 是否存在打开的模态（存在时背景对指针/键盘/辅助技术不可达）。
    #[must_use]
    pub fn background_inert(&self) -> bool {
        self.topmost_modal().is_some()
    }

    /// 浮层键的父链（自身、父、祖父…，自下而上到根）；键不存在时只返回自身。
    #[must_use]
    pub fn chain(&self, key: &OverlayKey) -> Vec<OverlayKey> {
        self.raw_chain(key)
    }

    /// 全部后代（任意深度，按有效顺序自下而上）；不含自身。
    #[must_use]
    pub fn descendants(&self, key: &OverlayKey) -> Vec<OverlayKey> {
        let descendants: std::collections::BTreeSet<OverlayKey> = self
            .entries
            .iter()
            .filter(|entry| &entry.key != key && self.in_subtree(&entry.key, key))
            .map(|entry| entry.key.clone())
            .collect();
        self.effective_order()
            .into_iter()
            .filter(|candidate| descendants.contains(candidate))
            .collect()
    }

    /// 语义/无障碍可见：条目处于 Open 且在可访问范围内——没有打开模态时全部可见；有模态时只有最上层
    /// 模态的子树（含模态自身与其子浮层）可见；Toast 层的**非交互**信息型 Toast 在模态下仍语义可见
    /// （仍播报、不进入模态焦点范围、不改变后台 inert；可交互 Toast 在模态期间由 Toast 宿主暂缓，不可见）。
    #[must_use]
    pub fn semantic_visible(&self, key: &OverlayKey) -> bool {
        let Some(entry) = self.entry(key) else {
            return false;
        };
        if entry.state != OverlayState::Open {
            return false;
        }
        match self.topmost_modal() {
            None => true,
            Some(modal) => {
                self.in_subtree(key, &modal)
                    || (entry.options.layer == OverlayLayer::Toast && !entry.options.interactive)
            }
        }
    }

    /// [`OverlayHost::semantic_visible`] 的别名（辅助技术可达）。
    #[must_use]
    pub fn accessible(&self, key: &OverlayKey) -> bool {
        self.semantic_visible(key)
    }

    /// 对指针/键盘/辅助技术不可达的条目的 inert 集合（按有效顺序）：未 Open 的（Opening/Closing）、
    /// 模态之外的非模态浮层、模态下的可交互 Toast（以及所有 Open 但不在可访问范围的条目）。
    #[must_use]
    pub fn inert_overlays(&self) -> Vec<OverlayKey> {
        self.effective_order()
            .into_iter()
            .filter(|key| !self.semantic_visible(key))
            .collect()
    }

    /// 当前最上层可接收输入的非 Toast 浮层（可交互、Open、语义可见、层不是 Toast）；没有则 None。
    fn top_input_key(&self) -> Option<OverlayKey> {
        let order = self.effective_order();
        order.into_iter().rev().find(|key| {
            self.entry(key).is_some_and(|entry| {
                entry.state == OverlayState::Open
                    && entry.options.interactive
                    && entry.options.layer != OverlayLayer::Toast
                    && self.semantic_visible(key)
            })
        })
    }

    /// 条目当前是否可接收输入（指针/键盘激活）：Open、`interactive`、语义可见，并且
    /// - 非 Toast：位于最上层相关输入链（最上层可接收输入的非 Toast 浮层及其祖先链）；
    /// - Toast：独立于模态链，Open 且可交互且语义可见（有模态时只能是非交互信息型，因此可交互 Toast
    ///   在模态期间不可接收输入）。
    #[must_use]
    pub fn can_receive_input(&self, key: &OverlayKey) -> bool {
        let Some(entry) = self.entry(key) else {
            return false;
        };
        if entry.state != OverlayState::Open
            || !entry.options.interactive
            || !self.semantic_visible(key)
        {
            return false;
        }
        if entry.options.layer == OverlayLayer::Toast {
            return true;
        }
        let Some(top) = self.top_input_key() else {
            return false;
        };
        self.raw_chain(&top)
            .iter()
            .any(|candidate| candidate == key)
    }

    /// 可接收输入的浮层（按有效顺序自下而上）。
    #[must_use]
    pub fn interactive_overlays(&self) -> Vec<OverlayKey> {
        self.effective_order()
            .into_iter()
            .filter(|key| self.can_receive_input(key))
            .collect()
    }

    /// 窗口坐标 point 的指针命中目标：按有效顺序自上而下，第一个可接收输入且内容矩形包含该点的浮层
    /// （包含 Toast 表面；非交互 Tooltip 与 Closing/Opening 条目不命中；模态背景不可达）。
    #[must_use]
    pub fn pointer_target(&self, point: Point) -> Option<OverlayKey> {
        let order = self.effective_order();
        order.into_iter().rev().find(|key| {
            self.can_receive_input(key)
                && self
                    .entry(key)
                    .is_some_and(|entry| entry.position.rect.contains(point))
        })
    }

    /// 浮层键对应的焦点作用域 id（条目存在时；自定作用域优先，否则 `overlay:<key>`）。
    #[must_use]
    pub fn scope_for(&self, key: &OverlayKey) -> Option<ScopeId> {
        self.entry(key)
            .map(|entry| entry.options.focus.scope_for(key))
    }

    /// 焦点作用域 id 对应的浮层键（第一个匹配的条目）。
    #[must_use]
    pub fn key_for_scope(&self, scope: &ScopeId) -> Option<OverlayKey> {
        self.entries
            .iter()
            .find(|entry| &entry.options.focus.scope_for(&entry.key) == scope)
            .map(|entry| entry.key.clone())
    }
}

impl Default for OverlayHost {
    fn default() -> Self {
        Self::new(LayerValues::DEFAULT)
    }
}
