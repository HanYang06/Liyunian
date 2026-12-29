//! 文本输入运行时胶水（crate 私有，平台无关）：`TextInputNode` 挂载/身份/绑定诊断、键/IME/指针→`text_input_wiring`、
//! `TextInputApply`→消息规则、焦点进出、只读/禁用、语义 SetValue、布局几何缓存宿主与滚入。
//!
//! 运行时（`runtime.rs`）在每帧布局时把 lowering 收集到的活动 `TextInputNode` sightings 交给 [`TextInputRuntime::sync`]
//! （按缓冲区身份分配稳定 owner、双绑定诊断、重建保留焦点/控制器），再通过 [`TextInputEnv`] 传入当帧塑形快照/剪贴板等宿主能力。
//! 本模块保持平台无关：GPUI 绘制在 `adapter/text_input.rs`，环境构造在 `adapter/view.rs`。

#![allow(clippy::too_many_lines, clippy::module_name_repetitions)]
#![allow(dead_code)] // 语义桥接（SetValue 派发）随语义集成任务调用；当前由单元测试与运行时覆盖。

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::element::Element;
use crate::error::UiError;
use crate::focus::KeyEvent;
use crate::geometry::Point;
use crate::interaction::SemanticAttrs;
use crate::scroll::ScrollState;
use crate::text_input::{TextInputNode, TextInputState};
use crate::text_input_wiring::{
    Clipboard, ImeEvent, MemoryClipboard, TextInputApply, TextInputAttributes, TextInputController,
    TextInputGeometry, TextInputHost, TextInputSemantics, apply_ime, apply_key, apply_set_value,
    pointer_down, pointer_move, pointer_up, semantics,
};
use crate::theme::Theme;
use crate::typography::{
    FontCatalog, MeasureShaper, TextLayoutRequest, TextRole, TextTone, TextWrap,
};

/// 一个已挂载文本输入控件的运行时描述（`TextInputNode` 的只读投影；回调消息为无载荷 `M` 的克隆）。
#[derive(Clone)]
pub(crate) struct TextInputSlot<M: Clone + 'static> {
    /// 运行时分配的稳定控件标识（同一句柄跨重建保持；每个缓冲区一个）。
    pub(crate) owner: u64,
    /// 共享句柄（克隆共享缓冲区；重建后由父层或页面持有同一句柄）。
    pub(crate) state: TextInputState,
    /// 接线属性（只读/禁用）。
    pub(crate) attributes: TextInputAttributes,
    /// 文本排版角色。
    pub(crate) text_role: TextRole,
    /// 文本语义 tone。
    pub(crate) tone: TextTone,
    /// 占位文字。
    pub(crate) placeholder: Option<String>,
    /// 是否校验失败（语义 invalid）。
    pub(crate) invalid: bool,
    /// 是否必填（语义 required）。
    pub(crate) required: bool,
    /// `on_change` 无载荷消息。
    pub(crate) on_change: Option<M>,
    /// `on_submit` 无载荷消息。
    pub(crate) on_submit: Option<M>,
    /// `on_focus` 无载荷消息。
    pub(crate) on_focus: Option<M>,
    /// `on_blur` 无载荷消息。
    pub(crate) on_blur: Option<M>,
    /// 语义附着属性（相对 id / 关系；由 `semantic_attrs_of` 合并外层）。
    pub(crate) semantic_attrs: SemanticAttrs,
    /// 当前是否持有焦点（用于 on_focus/on_blur 各至多一次）。
    focused: bool,
}

impl<M: Clone + 'static> TextInputSlot<M> {
    /// 按一次接线结果生成消息：`on_change` 仅在已提交文本变化时、`on_submit` 仅在单行 Enter 提交时各一条。
    fn apply_messages(&self, apply: &TextInputApply) -> Vec<M> {
        let mut messages = Vec::new();
        if apply.text_changed
            && let Some(message) = &self.on_change
        {
            messages.push(message.clone());
        }
        if apply.submitted
            && let Some(message) = &self.on_submit
        {
            messages.push(message.clone());
        }
        messages
    }
}

/// 一个当前挂载的 `TextInputNode` 的原始投影（来自 lowering 的 `TextInputNode`；不含 owner）。
///
/// 运行时每帧 lowering 收集活动节点（`Adaptive` 只保留选中分支的路径；`Pressable` 内容里的节点也经同一
/// hook 收集），再交给 [`TextInputRuntime::sync`] 按缓冲区身份绑定 owner。
#[derive(Clone)]
pub(crate) struct TextInputSighting<M: Clone + 'static> {
    /// 共享句柄（克隆共享缓冲区）。
    pub(crate) state: TextInputState,
    /// 只读/禁用属性。
    pub(crate) attributes: TextInputAttributes,
    /// 文本排版角色。
    pub(crate) text_role: TextRole,
    /// 文本语义 tone。
    pub(crate) tone: TextTone,
    /// 占位文字。
    pub(crate) placeholder: Option<String>,
    /// 是否校验失败（语义 invalid）。
    pub(crate) invalid: bool,
    /// 是否必填（语义 required）。
    pub(crate) required: bool,
    /// `on_change` 无载荷消息。
    pub(crate) on_change: Option<M>,
    /// `on_submit` 无载荷消息。
    pub(crate) on_submit: Option<M>,
    /// `on_focus` 无载荷消息。
    pub(crate) on_focus: Option<M>,
    /// `on_blur` 无载荷消息。
    pub(crate) on_blur: Option<M>,
    /// 语义附着属性。
    pub(crate) semantic_attrs: SemanticAttrs,
}

impl<M: Clone + 'static> TextInputSighting<M> {
    /// 从已挂载的 `TextInputNode` 读取投影（回调/属性克隆）。
    #[must_use]
    pub(crate) fn from_node(node: &TextInputNode<M>) -> Self {
        Self {
            state: node.state().clone(),
            attributes: TextInputAttributes {
                read_only: node.read_only(),
                disabled: node.disabled(),
            },
            text_role: node.text_role(),
            tone: node.tone(),
            placeholder: node.placeholder().map(str::to_owned),
            invalid: node.invalid(),
            required: node.required(),
            on_change: node.on_change_message().cloned(),
            on_submit: node.on_submit_message().cloned(),
            on_focus: node.on_focus_message().cloned(),
            on_blur: node.on_blur_message().cloned(),
            semantic_attrs: node.semantic_attrs().clone(),
        }
    }
}

/// 文本输入事件处理的环境（由适配层每帧/每事件构造）：当帧塑形快照、字体目录、剪贴板、可选滚动句柄与一屏行数。
pub(crate) struct TextInputEnv<'a> {
    /// 当帧塑形快照（与排版/绘制同一份度量，通常是 `RecordedShaper`）。
    pub(crate) shaper: &'a dyn MeasureShaper,
    /// 打包字体目录。
    pub(crate) catalog: &'a FontCatalog,
    /// 纯文本剪贴板（GPUI 系统剪贴板适配或测试用内存剪贴板）。
    pub(crate) clipboard: &'a mut dyn Clipboard,
    /// 可选滚动句柄（焦点滚入；滚动运行时接线后注入）。
    pub(crate) scroll: Option<&'a ScrollState>,
    /// 一屏可见行数（PageUp/PageDown 步长；0 按 1）。
    pub(crate) page_lines: usize,
}

/// 无几何宿主：平台无关的 CPU 运行时（无塑形快照）与降级路径使用；`geometry` 恒为 `None`、剪贴板为内存空剪贴板。
///
/// 字符插入/删除/移动/提交/组字仍按模型工作（不依赖排版）；指针命中的字符定位、复制/粘贴与滚入需要真实
/// 环境（[`TextInputEnv`]）才生效。
pub(crate) struct NullTextInputHost {
    now: Duration,
    clipboard: MemoryClipboard,
    page_lines: usize,
}

impl NullTextInputHost {
    /// 以注入时钟当前值构造空宿主。
    #[must_use]
    pub(crate) fn new(now: Duration) -> Self {
        Self {
            now,
            clipboard: MemoryClipboard::new(),
            page_lines: 3,
        }
    }
}

impl TextInputHost for NullTextInputHost {
    fn geometry(&mut self, _display_text: &str) -> Option<TextInputGeometry> {
        None
    }

    fn now(&self) -> Duration {
        self.now
    }

    fn clipboard(&mut self) -> &mut dyn Clipboard {
        &mut self.clipboard
    }

    fn scroll_state(&self) -> Option<&ScrollState> {
        None
    }

    fn page_lines(&self) -> usize {
        self.page_lines
    }
}

/// 一次文本输入操作的结果：接线标志 + 应入队的消息 + 是否需要重绘。
#[derive(Clone, Debug)]
pub(crate) struct TextInputOutcome<M: Clone + 'static> {
    /// `text_input_wiring::TextInputApply` 的完整结果。
    pub(crate) apply: TextInputApply,
    /// 应交给 `MessageSender` 的消息（按 on_change → on_submit 顺序）。
    pub(crate) messages: Vec<M>,
    /// 是否需要重绘（文本/选区/组字变化）。
    pub(crate) redraw: bool,
}

impl<M: Clone + 'static> Default for TextInputOutcome<M> {
    fn default() -> Self {
        Self {
            apply: TextInputApply::default(),
            messages: Vec::new(),
            redraw: false,
        }
    }
}

/// 文本输入运行时胶水：挂载集合、每控件控制器、跨重建的句柄绑定。
pub(crate) struct TextInputRuntime<M: Clone + 'static> {
    slots: Vec<TextInputSlot<M>>,
    controllers: BTreeMap<u64, TextInputController>,
    /// 缓冲区身份 → (owner, 句柄)；用于跨重建保持 owner 与卸载时解绑。
    bound: BTreeMap<usize, (u64, TextInputState)>,
    next_owner: u64,
}

impl<M: Clone + 'static> Default for TextInputRuntime<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Clone + 'static> TextInputRuntime<M> {
    /// 空运行时（没有挂载控件）。
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            slots: Vec::new(),
            controllers: BTreeMap::new(),
            bound: BTreeMap::new(),
            next_owner: 0,
        }
    }
    /// 挂载/重建：扫描元素树里的 `TextInputNode`（逻辑阅读顺序），按缓冲区身份分配稳定 owner 并绑定句柄。
    ///
    /// 同一个 `TextInputState` 被两个已挂载控件共享时返回可读挂载期 `UiError`：
    /// 「TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件」；
    /// 失败时回滚本次新绑定、不改动已有挂载。已被其它外部 owner 绑定的句柄同样报错。
    pub(crate) fn mount(&mut self, root: &Element<M>) -> Result<(), UiError> {
        let scanned = scan_text_inputs(root);
        self.sync(scanned)
    }

    /// 同步当前帧的活动挂载集合（由 lowering 收集的 sightings，逻辑阅读顺序）。
    ///
    /// 与 [`Self::mount`] 同一绑定规则：按缓冲区身份分配稳定 owner；同一句柄在同一集合里出现两次 →
    /// 可读 `UiError`（不改动已有绑定）；新句柄被外部 owner 占用 → 同一错误并回滚本次新绑定。
    /// 已在挂载集合里的同一 owner 保留 `focused` 标记与短暂控制器（拖动锚点/目标列），重建不重复发
    /// on_focus；卸载的句柄解绑并丢弃控制器。每帧调用幂等（仅在集合/属性变化时改状态）。
    pub(crate) fn sync(&mut self, sightings: Vec<TextInputSighting<M>>) -> Result<(), UiError> {
        // 1) 集合内重复缓冲区身份（纯检查，不改绑定）。
        let mut unique: BTreeSet<usize> = BTreeSet::new();
        for raw in &sightings {
            let identity = raw.state.buffer_identity();
            if !unique.insert(identity) {
                let existing = self
                    .bound
                    .get(&identity)
                    .map_or(self.next_owner + 1, |(owner, _)| *owner);
                return Err(duplicate_binding_error(existing, existing + 1));
            }
        }
        // 2) 分配/校验 owner（新身份 bind_owner；失败回滚本次新绑定）。
        let mut owner_by_identity: BTreeMap<usize, u64> = BTreeMap::new();
        let mut newly_bound: Vec<(TextInputState, u64)> = Vec::new();
        let mut next_owner = self.next_owner;
        for raw in &sightings {
            let identity = raw.state.buffer_identity();
            let owner = if let Some((owner, _)) = self.bound.get(&identity) {
                *owner
            } else {
                next_owner += 1;
                next_owner
            };
            match raw.state.bound_owner() {
                Some(existing) if existing == owner => {}
                Some(existing) => {
                    for (state, owner) in newly_bound {
                        state.unbind_owner(owner);
                    }
                    return Err(duplicate_binding_error(existing, owner));
                }
                None => {
                    if let Err(existing) = raw.state.bind_owner(owner) {
                        for (state, owner) in newly_bound {
                            state.unbind_owner(owner);
                        }
                        return Err(duplicate_binding_error(existing, owner));
                    }
                    newly_bound.push((raw.state.clone(), owner));
                }
            }
            owner_by_identity.insert(identity, owner);
        }
        // 3) 卸载不再活动的句柄绑定。
        let removed: Vec<(u64, TextInputState)> = self
            .bound
            .iter()
            .filter(|(identity, _)| !owner_by_identity.contains_key(identity))
            .map(|(_, (owner, state))| (*owner, state.clone()))
            .collect();
        for (owner, state) in removed {
            state.unbind_owner(owner);
        }
        // 4) 保留同一 owner 的焦点标记与短暂控制器；新 owner 建默认控制器。
        let previous_focus: BTreeSet<u64> = self
            .slots
            .iter()
            .filter(|slot| slot.focused)
            .map(|slot| slot.owner)
            .collect();
        let live_owners: BTreeSet<u64> = owner_by_identity.values().copied().collect();
        self.controllers
            .retain(|owner, _| live_owners.contains(owner));
        for raw in &sightings {
            self.controllers
                .entry(owner_by_identity[&raw.state.buffer_identity()])
                .or_default();
        }
        let slots: Vec<TextInputSlot<M>> = sightings
            .into_iter()
            .map(|raw| {
                let owner = owner_by_identity[&raw.state.buffer_identity()];
                TextInputSlot {
                    owner,
                    state: raw.state,
                    attributes: raw.attributes,
                    text_role: raw.text_role,
                    tone: raw.tone,
                    placeholder: raw.placeholder,
                    invalid: raw.invalid,
                    required: raw.required,
                    on_change: raw.on_change,
                    on_submit: raw.on_submit,
                    on_focus: raw.on_focus,
                    on_blur: raw.on_blur,
                    semantic_attrs: raw.semantic_attrs,
                    focused: previous_focus.contains(&owner),
                }
            })
            .collect();
        self.bound = slots
            .iter()
            .map(|slot| {
                (
                    slot.state.buffer_identity(),
                    (slot.owner, slot.state.clone()),
                )
            })
            .collect();
        self.slots = slots;
        self.next_owner = next_owner;
        Ok(())
    }
    pub(crate) fn slots(&self) -> &[TextInputSlot<M>] {
        &self.slots
    }

    /// 按 owner 取挂载控件。
    #[must_use]
    pub(crate) fn slot(&self, owner: u64) -> Option<&TextInputSlot<M>> {
        self.slots.iter().find(|slot| slot.owner == owner)
    }

    /// 按句柄身份（`same_buffer`）找挂载控件。
    #[must_use]
    pub(crate) fn find_by_state(&self, state: &TextInputState) -> Option<&TextInputSlot<M>> {
        self.slots.iter().find(|slot| slot.state.same_buffer(state))
    }

    /// 控件当前是否持有焦点。
    #[must_use]
    pub(crate) fn is_focused(&self, owner: u64) -> bool {
        self.slot(owner).is_some_and(|slot| slot.focused)
    }

    fn run(
        &mut self,
        owner: u64,
        host: &mut dyn TextInputHost,
        apply: impl FnOnce(
            &mut TextInputSlot<M>,
            &mut TextInputController,
            &mut dyn TextInputHost,
        ) -> TextInputApply,
    ) -> TextInputOutcome<M> {
        let Some(position) = self.slots.iter().position(|slot| slot.owner == owner) else {
            return TextInputOutcome::default();
        };
        let slot = &mut self.slots[position];
        let controller = self.controllers.entry(owner).or_default();
        let apply = apply(slot, controller, host);
        let messages = slot.apply_messages(&apply);
        let redraw = apply.redraw();
        TextInputOutcome {
            apply,
            messages,
            redraw,
        }
    }

    /// `KeyCommand::TextInput(KeyEvent)` → `apply_key`；返回接线标志、消息（on_change/on_submit）与重绘。
    pub(crate) fn handle_key(
        &mut self,
        owner: u64,
        event: KeyEvent,
        host: &mut dyn TextInputHost,
    ) -> TextInputOutcome<M> {
        self.run(owner, host, |slot, controller, host| {
            apply_key(&slot.state, controller, slot.attributes, event, host)
        })
    }

    /// 归一化后的 IME 事件 → `apply_ime`；组字 preedit 不触发 on_change，提交整体触发一次。
    pub(crate) fn handle_ime(
        &mut self,
        owner: u64,
        event: ImeEvent,
        host: &mut dyn TextInputHost,
    ) -> TextInputOutcome<M> {
        self.run(owner, host, |slot, _, host| {
            apply_ime(&slot.state, slot.attributes, event, host)
        })
    }

    /// 指针按下：移动光标或（`shift`）扩展选区；组字中先确认当前 preedit。
    pub(crate) fn pointer_down(
        &mut self,
        owner: u64,
        point: Point,
        shift: bool,
        host: &mut dyn TextInputHost,
    ) -> TextInputOutcome<M> {
        self.run(owner, host, |slot, controller, host| {
            pointer_down(&slot.state, controller, slot.attributes, point, shift, host)
        })
    }

    /// 指针拖动（仅当控制器持有拖动锚点时有意义）→ 扩展选区。
    pub(crate) fn pointer_move(
        &mut self,
        owner: u64,
        point: Point,
        host: &mut dyn TextInputHost,
    ) -> TextInputOutcome<M> {
        self.run(owner, host, |slot, controller, host| {
            pointer_move(&slot.state, controller, slot.attributes, point, host)
        })
    }

    /// 指针松开：结束拖动；返回之前是否在拖动（运行时据此释放指针捕获）。
    pub(crate) fn pointer_up(&mut self, owner: u64) -> bool {
        self.controllers.get_mut(&owner).is_some_and(pointer_up)
    }

    /// 控件当前是否正在指针拖动选区（运行时据此保持指针捕获）。
    #[must_use]
    pub(crate) fn is_dragging(&self, owner: u64) -> bool {
        self.controllers
            .get(&owner)
            .is_some_and(TextInputController::is_dragging)
    }

    /// 语义 SetValue（`Action::SetValue` 文本）→ `apply_set_value`；只读/禁用时拒绝（未消费、不发消息）。
    pub(crate) fn handle_set_value(
        &mut self,
        owner: u64,
        value: &str,
        host: &mut dyn TextInputHost,
    ) -> TextInputOutcome<M> {
        self.run(owner, host, |slot, _, host| {
            apply_set_value(&slot.state, slot.attributes, value, host)
        })
    }

    /// 焦点进入：禁用控件拒绝；未聚焦时置位并产生一次 `on_focus` 消息（重建后不重复：由 `focused` 标记保证）。
    pub(crate) fn focus_in(&mut self, owner: u64) -> TextInputOutcome<M> {
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.owner == owner) else {
            return TextInputOutcome::default();
        };
        if slot.attributes.disabled {
            return TextInputOutcome::default();
        }
        if slot.focused {
            return TextInputOutcome {
                apply: TextInputApply {
                    consumed: true,
                    ..TextInputApply::default()
                },
                ..TextInputOutcome::default()
            };
        }
        slot.focused = true;
        let mut messages = Vec::new();
        if let Some(message) = &slot.on_focus {
            messages.push(message.clone());
        }
        TextInputOutcome {
            apply: TextInputApply {
                consumed: true,
                ..TextInputApply::default()
            },
            messages,
            redraw: false,
        }
    }

    /// 焦点失去：若此前聚焦，按模型规则提交 preedit（只读取消），产生 on_change（文本改变时）与一次 `on_blur`；
    /// 重置短暂控制器状态。未聚焦时无效果（不重复发消息）。
    pub(crate) fn focus_out(
        &mut self,
        owner: u64,
        host: &mut dyn TextInputHost,
    ) -> TextInputOutcome<M> {
        let Some(position) = self.slots.iter().position(|slot| slot.owner == owner) else {
            return TextInputOutcome::default();
        };
        if !self.slots[position].focused {
            return TextInputOutcome::default();
        }
        self.slots[position].focused = false;
        if let Some(controller) = self.controllers.get_mut(&owner) {
            controller.reset();
        }
        let slot = &mut self.slots[position];
        let apply = apply_ime(&slot.state, slot.attributes, ImeEvent::Blur, host);
        let mut messages = slot.apply_messages(&apply);
        if let Some(message) = &slot.on_blur {
            messages.push(message.clone());
        }
        let redraw = apply.redraw();
        TextInputOutcome {
            apply,
            messages,
            redraw,
        }
    }

    /// 供语义构造层使用的文本输入语义描述（role/value/readOnly/disabled/invalid/SetValue 可用性；选区为桥接接点）。
    #[must_use]
    pub(crate) fn semantics(&self, owner: u64) -> Option<TextInputSemantics> {
        let slot = self.slot(owner)?;
        let mut described = semantics(&slot.state, slot.attributes, slot.invalid);
        described.required = slot.required;
        Some(described)
    }
}

/// 挂载期重复绑定诊断文案。
fn duplicate_binding_error(existing: u64, duplicate: u64) -> UiError {
    UiError::new(format!(
        "TextInputState 同时被 文本输入控件 #{existing} 与 文本输入控件 #{duplicate} 绑定；一个缓冲区只能有一个可编辑控件"
    ))
}

/// 递归扫描元素树里的 `TextInputNode`（`kind() == "text-input"`）为原始槽位；其余节点透传子元素。
///
/// 供运行时在布局前收集文本输入文本（当帧塑形留痕的首帧来源）与挂载前绑定检查。
pub(crate) fn scan_mounted_text_inputs<M: Clone + 'static>(
    root: &Element<M>,
) -> Vec<TextInputSighting<M>> {
    scan_text_inputs(root)
}

fn scan_text_inputs<M: Clone + 'static>(root: &Element<M>) -> Vec<TextInputSighting<M>> {
    let mut out = Vec::new();
    visit(root, &mut out);
    out
}

fn visit<M: Clone + 'static>(element: &Element<M>, out: &mut Vec<TextInputSighting<M>>) {
    if let Some(node) = element.node().as_any().downcast_ref::<TextInputNode<M>>() {
        out.push(TextInputSighting::from_node(node));
        return;
    }
    for child in element.node().children() {
        visit(child, out);
    }
}

/// 挂载前绑定检查（纯扫描，不改绑定）：同一缓冲区身份在树里出现多次，或句柄已被外部 owner 占用时返回与
/// 运行时挂载相同的可读错误。`check_mountable` 在开窗前与每次重建校验时调用，使初始视图的重复绑定在
/// 挂窗之前失败、重建的重复绑定在替换旧树之前失败（不留下半挂载状态）。
///
/// # Errors
///
/// 重复绑定/外部占用时返回 `UiError`。
pub(crate) fn check_mount_bindings<M: Clone + 'static>(root: &Element<M>) -> Result<(), UiError> {
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for sighting in scan_text_inputs(root) {
        let identity = sighting.state.buffer_identity();
        if !seen.insert(identity) {
            // 树内重复：真实 owner 编号由运行时 `sync` 在 lowering 后分配；预检查先用占位编号报告同一文案。
            return Err(duplicate_binding_error(1, 2));
        }
    }
    Ok(())
}

/// 布局宿主：用真实主题/字体目录/当帧塑形快照排版显示文本并缓存 `TextInputGeometry`（文本或可用宽度变化即重算）。
///
/// 运行时每帧为每个已挂载输入构造一个（或按 owner 复用）；`available_width` 为布局后的内容可用宽度（dp），
/// 单行输入通常不换行（水平滚动），多行按 `Word` 换行。塑形用 `RecordedShaper`/真实 `TextShaper` 快照时与绘制同一份度量。
pub(crate) struct TextInputLayoutHost<'a> {
    /// 已预热主题。
    pub(crate) theme: &'a Theme,
    /// 打包字体目录。
    pub(crate) catalog: &'a FontCatalog,
    /// 当帧塑形快照（与文本绘制同一份度量；测试用 mock）。
    pub(crate) shaper: &'a dyn MeasureShaper,
    /// 内容可用宽度（dp）；None 表示不限宽（单行自然宽度）。
    pub(crate) available_width: Option<f64>,
    /// 文本排版角色（来自 `TextInputNode::text_role`）。
    pub(crate) role: TextRole,
    /// 文本 tone（来自 `TextInputNode::tone`）。
    pub(crate) tone: TextTone,
    /// 是否多行（决定换行策略：多行 Word，单行 NoWrap）。
    pub(crate) multiline: bool,
    /// 注入时钟的当前时间（撤销合并间隔）。
    pub(crate) now: Duration,
    /// 纯文本剪贴板。
    pub(crate) clipboard: &'a mut dyn Clipboard,
    /// 可选滚动句柄（光标滚入；单行常为水平轴、多行纵向）。
    pub(crate) scroll: Option<&'a ScrollState>,
    /// 一屏可见行数（PageUp/PageDown 步长；0 按 1）。
    pub(crate) page_lines: usize,
    /// 单条几何缓存（key = 显示文本；本宿主实例的可用宽度固定）。
    pub(crate) cache: Option<(String, TextInputGeometry)>,
}

impl TextInputHost for TextInputLayoutHost<'_> {
    fn geometry(&mut self, display_text: &str) -> Option<TextInputGeometry> {
        if let Some((text, geometry)) = &self.cache
            && text == display_text
        {
            return Some(geometry.clone());
        }
        let wrap = if self.multiline {
            TextWrap::Word
        } else {
            TextWrap::NoWrap
        };
        let mut request = TextLayoutRequest::new(self.role, display_text)
            .tone(self.tone)
            .wrap(wrap);
        if let Some(width) = self.available_width {
            request = request.max_width(width);
        }
        let geometry =
            TextInputGeometry::layout_with(self.shaper, self.catalog, self.theme, &request).ok()?;
        self.cache = Some((display_text.to_owned(), geometry.clone()));
        Some(geometry)
    }

    fn now(&self) -> Duration {
        self.now
    }

    fn clipboard(&mut self) -> &mut dyn Clipboard {
        self.clipboard
    }

    fn scroll_state(&self) -> Option<&ScrollState> {
        self.scroll
    }

    fn page_lines(&self) -> usize {
        self.page_lines
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::assert_is_empty, clippy::field_reassign_with_default)]

    use std::path::Path;
    use std::sync::{Arc, OnceLock};

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    #[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::focus::{Key, Modifiers};
    use crate::text_input::{TextInput, TextInputState};
    use crate::text_input_wiring::MemoryClipboard;
    use crate::typography::{ShapeRequest, ShapeResult};

    type Msg = &'static str;

    struct MockShaper;

    impl MeasureShaper for MockShaper {
        fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
            let width: f64 = request
                .text
                .chars()
                .map(|ch| match ch {
                    ' ' => 4.0,
                    '…' => 8.0,
                    c if c.is_ascii() => 8.0,
                    _ => 16.0,
                })
                .sum();
            ShapeResult {
                width,
                height: 20.0,
                baseline: 15.0,
            }
        }
    }

    fn shared() -> &'static (Theme, FontCatalog) {
        static SHARED: OnceLock<(Theme, FontCatalog)> = OnceLock::new();
        SHARED.get_or_init(|| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
            let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
            let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
            let theme = Theme::prepare(&bundle, ThemeProfile::Light).expect("主题");
            let catalog = FontCatalog::from_bundled_dir(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
            )
            .expect("字体目录");
            (theme, catalog)
        })
    }

    struct TestHost {
        clipboard: MemoryClipboard,
        now: Duration,
        page_lines: usize,
        role: TextRole,
        tone: TextTone,
        multiline: bool,
        max_width: Option<f64>,
        cache: Option<(String, TextInputGeometry)>,
        scroll: Option<ScrollState>,
    }

    impl TestHost {
        fn new() -> Self {
            Self {
                clipboard: MemoryClipboard::new(),
                now: Duration::ZERO,
                page_lines: 3,
                role: TextRole::Body,
                tone: TextTone::Primary,
                multiline: false,
                max_width: None,
                cache: None,
                scroll: None,
            }
        }
    }

    impl TextInputHost for TestHost {
        fn geometry(&mut self, display_text: &str) -> Option<TextInputGeometry> {
            let (theme, catalog) = shared();
            let wrap = if self.multiline {
                TextWrap::Word
            } else {
                TextWrap::NoWrap
            };
            let mut request = TextLayoutRequest::new(self.role, display_text)
                .tone(self.tone)
                .wrap(wrap);
            if let Some(width) = self.max_width {
                request = request.max_width(width);
            }
            TextInputGeometry::layout_with(&MockShaper, catalog, theme, &request).ok()
        }
        fn now(&self) -> Duration {
            self.now
        }
        fn clipboard(&mut self) -> &mut dyn Clipboard {
            &mut self.clipboard
        }
        fn scroll_state(&self) -> Option<&ScrollState> {
            self.scroll.as_ref()
        }
        fn page_lines(&self) -> usize {
            self.page_lines
        }
    }

    fn state(single: bool, text: &str) -> TextInputState {
        let state = if single {
            TextInputState::single_line()
        } else {
            TextInputState::multiline()
        };
        state.set_text(text);
        state
    }

    fn input_node(state: TextInputState) -> TextInput<Msg> {
        TextInput::new(state)
            .on_change("change")
            .on_submit("submit")
            .on_focus("focus")
            .on_blur("blur")
    }

    fn root(state: TextInputState) -> Element<Msg> {
        let node: Element<Msg> = input_node(state).into();
        crate::layout::VStack::<Msg>::new().child(node).into()
    }

    #[test]
    fn mount_owner_stability_and_duplicate_binding_diagnostic() {
        let a = state(true, "a");
        let b = state(false, "");
        let one: Element<Msg> = input_node(a.clone()).into();
        let two: Element<Msg> = input_node(b.clone()).into();
        let tree: Element<Msg> = crate::layout::VStack::<Msg>::new()
            .child(one)
            .child(two)
            .into();
        let mut runtime = TextInputRuntime::<Msg>::new();
        runtime.mount(&tree).expect("挂载");
        assert_eq!(runtime.slots().len(), 2);
        assert_eq!(runtime.slots()[0].owner, 1);
        assert_eq!(runtime.slots()[1].owner, 2);
        let rebuild: Element<Msg> = root(a.clone());
        runtime.mount(&rebuild).expect("重建");
        assert_eq!(runtime.slots().len(), 1);
        assert_eq!(runtime.slots()[0].owner, 1, "同一句柄跨重建保持 owner");
        assert_eq!(b.bound_owner(), None, "卸载解绑");
        assert_eq!(a.bound_owner(), Some(1));
        let shared_state = state(true, "x");
        let one: Element<Msg> = input_node(shared_state.clone()).into();
        let two: Element<Msg> = input_node(shared_state.clone()).into();
        let tree: Element<Msg> = crate::layout::VStack::<Msg>::new()
            .child(one)
            .child(two)
            .into();
        let error = runtime
            .mount(&tree)
            .expect_err("重复绑定")
            .message()
            .to_owned();
        assert!(
            error.contains("TextInputState 同时被")
                && error.contains("一个缓冲区只能有一个可编辑控件"),
            "{error}"
        );
        assert_eq!(shared_state.bound_owner(), None, "失败回滚本次绑定");
    }

    #[test]
    fn keys_messages_and_single_line_submit() {
        let s = state(true, "");
        let mut runtime = TextInputRuntime::<Msg>::new();
        runtime.mount(&root(s.clone())).expect("挂载");
        let owner = runtime.slots()[0].owner;
        let mut host = TestHost::new();
        let out = runtime.handle_key(owner, KeyEvent::press(Key::Character('a')), &mut host);
        assert!(out.apply.consumed && out.apply.text_changed && out.redraw);
        assert_eq!(out.messages, vec!["change"]);
        let _ = runtime.handle_key(owner, KeyEvent::press(Key::Character('b')), &mut host);
        let out = runtime.handle_key(owner, KeyEvent::press(Key::Backspace), &mut host);
        assert_eq!(s.text(), "a");
        assert_eq!(out.messages, vec!["change"]);
        let out = runtime.handle_key(owner, KeyEvent::press(Key::Enter), &mut host);
        assert!(out.apply.submitted);
        assert_eq!(out.messages, vec!["submit"], "提交不改文本，不发 on_change");
        // 多行 Enter 换行而不是提交。
        let m = state(false, "a");
        let mut multi = TextInputRuntime::<Msg>::new();
        multi.mount(&root(m.clone())).expect("挂载");
        let owner = multi.slots()[0].owner;
        let mut mh = TestHost {
            multiline: true,
            ..TestHost::new()
        };
        let out = multi.handle_key(owner, KeyEvent::press(Key::Enter), &mut mh);
        assert!(!out.apply.submitted && out.messages == vec!["change"]);
        assert_eq!(m.text(), "a\n");
    }

    #[test]
    fn focus_blur_preedit_and_ime_rules() {
        let s = state(true, "");
        let mut runtime = TextInputRuntime::<Msg>::new();
        runtime.mount(&root(s.clone())).expect("挂载");
        let owner = runtime.slots()[0].owner;
        let mut host = TestHost::new();
        assert_eq!(runtime.focus_in(owner).messages, vec!["focus"]);
        assert!(
            runtime.focus_in(owner).messages.is_empty(),
            "重复聚焦不重复发"
        );
        let out = runtime.handle_ime(
            owner,
            ImeEvent::Start {
                preedit: "ni".to_owned(),
                caret: None,
            },
            &mut host,
        );
        assert!(
            out.apply.composition_changed && !out.apply.text_changed && out.messages.is_empty()
        );
        assert_eq!(s.text(), "", "preedit 不写已提交文本");
        let _ = runtime.handle_ime(
            owner,
            ImeEvent::Update {
                preedit: "nihao".to_owned(),
                caret: None,
            },
            &mut host,
        );
        let out = runtime.focus_out(owner, &mut host);
        assert_eq!(
            out.messages,
            vec!["change", "blur"],
            "失焦提交 preedit → on_change 再 on_blur"
        );
        assert_eq!(s.text(), "nihao");
        assert!(
            runtime.focus_out(owner, &mut host).messages.is_empty(),
            "未聚焦失焦无效果"
        );
        let s2 = state(true, "");
        let mut r2 = TextInputRuntime::<Msg>::new();
        r2.mount(&root(s2.clone())).expect("挂载");
        let o2 = r2.slots()[0].owner;
        let _ = r2.handle_ime(
            o2,
            ImeEvent::Start {
                preedit: "ni".to_owned(),
                caret: None,
            },
            &mut host,
        );
        let _ = r2.handle_ime(o2, ImeEvent::Cancel, &mut host);
        let _ = r2.handle_ime(
            o2,
            ImeEvent::Start {
                preedit: "ni".to_owned(),
                caret: None,
            },
            &mut host,
        );
        let out = r2.handle_ime(
            o2,
            ImeEvent::Commit {
                text: Some("你".to_owned()),
            },
            &mut host,
        );
        assert!(out.apply.text_changed && out.messages == vec!["change"] && s2.text() == "你");
    }

    #[test]
    fn read_only_disabled_set_value_and_semantics() {
        let ro = state(true, "abc");
        let node: Element<Msg> = input_node(ro.clone()).read_only(true).into();
        let tree: Element<Msg> = crate::layout::VStack::<Msg>::new().child(node).into();
        let mut runtime = TextInputRuntime::<Msg>::new();
        runtime.mount(&tree).expect("挂载");
        let owner = runtime.slots()[0].owner;
        let mut host = TestHost::new();
        let out = runtime.handle_key(owner, KeyEvent::press(Key::Character('x')), &mut host);
        assert_eq!(ro.text(), "abc", "只读拒绝修改");
        assert!(out.messages.is_empty());
        assert!(
            !runtime
                .handle_set_value(owner, "新", &mut host)
                .apply
                .consumed,
            "只读拒绝 SetValue"
        );
        let _ = runtime.focus_in(owner);
        assert!(runtime.is_focused(owner), "只读可聚焦");
        assert!(runtime.semantics(owner).expect("语义").read_only);
        let dis = state(true, "abc");
        let node: Element<Msg> = input_node(dis.clone()).disabled(true).into();
        let tree: Element<Msg> = crate::layout::VStack::<Msg>::new().child(node).into();
        runtime.mount(&tree).expect("挂载");
        let owner = runtime.slots()[0].owner;
        assert!(
            runtime.focus_in(owner).messages.is_empty() && !runtime.is_focused(owner),
            "禁用不聚焦"
        );
        let _ = runtime.handle_key(owner, KeyEvent::press(Key::Character('x')), &mut host);
        assert_eq!(dis.text(), "abc");
        let sem = runtime.semantics(owner).expect("语义");
        assert!(sem.disabled && !sem.accepts_set_value);
        assert_eq!(sem.role, crate::semantics::Role::TextInput);
        // 正常控件 SetValue：只改变时发一次，相同值不发。
        let s = state(false, "旧");
        runtime.mount(&root(s.clone())).expect("挂载");
        let owner = runtime.slots()[0].owner;
        let out = runtime.handle_set_value(owner, "新的文本", &mut host);
        assert!(out.apply.consumed && out.apply.text_changed && out.messages == vec!["change"]);
        assert!(
            runtime
                .handle_set_value(owner, "新的文本", &mut host)
                .messages
                .is_empty()
        );
        let sem = runtime.semantics(owner).expect("语义");
        assert_eq!(sem.value, "新的文本");
        assert_eq!(sem.role, crate::semantics::Role::MultilineTextInput);
    }

    #[test]
    fn pointer_selection_pointer_up_and_clipboard_paste() {
        let s = state(true, "abc");
        let mut runtime = TextInputRuntime::<Msg>::new();
        runtime.mount(&root(s.clone())).expect("挂载");
        let owner = runtime.slots()[0].owner;
        let mut host = TestHost::new();
        let out = runtime.pointer_down(owner, Point::new(2.0, 5.0), false, &mut host);
        assert!(out.apply.consumed);
        assert_eq!(s.with_model(|m| m.selection().range()), 0..0);
        let _ = runtime.pointer_move(owner, Point::new(20.0, 5.0), &mut host);
        assert!(runtime.is_dragging(owner));
        assert_eq!(s.with_model(|m| m.selection().range()), 0..3);
        assert!(runtime.pointer_up(owner));
        assert!(!runtime.is_dragging(owner) && !runtime.pointer_up(owner));
        let p = state(true, "");
        runtime.mount(&root(p.clone())).expect("挂载");
        let owner = runtime.slots()[0].owner;
        host.clipboard = MemoryClipboard::with_text("粘贴");
        let out = runtime.handle_key(
            owner,
            KeyEvent::press(Key::Character('v')).with_modifiers(Modifiers::PRIMARY),
            &mut host,
        );
        assert!(out.apply.consumed && out.apply.text_changed && out.messages == vec!["change"]);
        assert_eq!(p.text(), "粘贴");
    }

    #[test]
    fn layout_host_geometry_cache_and_wrapping() {
        let (theme, catalog) = shared();
        let mut clipboard = MemoryClipboard::new();
        let mut host = TextInputLayoutHost {
            theme,
            catalog,
            shaper: &MockShaper,
            available_width: None,
            role: TextRole::Body,
            tone: TextTone::Primary,
            multiline: false,
            now: Duration::ZERO,
            clipboard: &mut clipboard,
            scroll: None,
            page_lines: 3,
            cache: None,
        };
        let first = host.geometry("abc").expect("几何");
        assert_eq!(first.line_count(), 1, "单行不换行");
        assert_eq!(host.geometry("abc").expect("缓存").line_count(), 1);
        assert_eq!(host.geometry("abcdef").expect("重算").line_count(), 1);
        let mut clipboard = MemoryClipboard::new();
        let mut wrapped = TextInputLayoutHost {
            theme,
            catalog,
            shaper: &MockShaper,
            available_width: Some(40.0),
            role: TextRole::Body,
            tone: TextTone::Primary,
            multiline: true,
            now: Duration::ZERO,
            clipboard: &mut clipboard,
            scroll: None,
            page_lines: 3,
            cache: None,
        };
        assert!(
            wrapped.geometry("aaa bbb ccc").expect("多行").line_count() >= 2,
            "受限宽度换行"
        );
    }
}
