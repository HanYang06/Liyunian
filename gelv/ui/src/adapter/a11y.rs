//! 语义快照到 AccessKit / UI Automation 的桥（GPUI 类型只在本文件出现）。
//!
//! # GPUI 0.3.0 accessibility 事实（2026-12-27 核对 registry 源码）
//!
//! - GPUI 内部有一棵自己的 AccessKit 树：`gpui::Element::{a11y_role, write_a11y_info, a11y_synthetic_children}`
//!   由 GPUI 的 frame 收集，`gpui_platform_windows` 用 `accesskit_windows::Adapter` 挂到窗口 HWND（`accesskit_windows 0.34.0`、
//!   `accesskit 0.24.1`）。树只在 `window.is_a11y_active()`（有读屏/UIA 客户端连接）时构建并发送；GPUI 0.3.0 **不公开**
//!   “强制激活 a11y”或“注入自持 TreeUpdate”的接口（`Application::new_inaccessible` 只能关闭），因此无 UIA 客户端的测试
//!   无法读回 AccessKit/UIA 树；`Window::debug_a11y_tree_json()` 也只有树构建过才有值。
//! - GPUI 的 `.aria_*` setter 只覆盖一部分属性；本桥不走这些 setter，而是在 adapter 内**直接构造完整的 AccessKit 节点**
//!   （角色/名称/描述/值/全部状态/动作/bounds/关系/集合/数值范围/live），经 `A11ySubtreeBuilder::push_child` 作为合成节点
//!   挂到 GPUI 树里。GPUI 0.3.0 的 aria_* 缺口（disabled/required/invalid/read-only/busy/modal/live/multiselectable 与
//!   关系 setter）因此在本桥不存在——但**需要运行时集成层**（`m4-runtime-integration`）在 `adapter` 内提供一个实现
//!   `gpui::Element` 的根容器：`a11y_role() == Some(Role::Window)`、`write_a11y_info` 写根名称/描述、
//!   `a11y_synthetic_children` 调用 [`push_synthetic_children`]，并在每帧/重建后调用 [`register_action_listeners`] 把
//!   UIA 动作接回 `semantics_runtime::SemanticsRuntime::dispatch_action` + `SemanticCommandSink`。本任务不改 `adapter/view.rs`。
//! - 真实窗口 UIA 冒烟与 Narrator 人工门禁**未完成**：需要读屏/UIA 客户端激活 a11y 树才能观察；替代验证是下面的纯 CPU
//!   映射单元测试（角色/状态/动作/关系/集合/数值/focus/TreeUpdate 结构与确定性）。手动步骤见 `docs/notes/2026-12-27/2026-12-27-uia.md`。
//!
//! # 映射约定
//!
//! - 节点 id：`0x8000_0000_0000_0000 | fnv1a64(语义 NodeId)`（与 GPUI 自身哈希 id 分域；测试可复算）。
//! - 只输出 `accessible == true` 的节点；子节点与关系都过滤到可访问集合。根是语义树根（Window），`TreeUpdate::focus` 取快照焦点
//!   （不可达/缺失时退回根）；`push_synthetic_children` 不推根节点（GPUI 根容器自己承担 Window 语义），把根的 accessible 子节点设为
//!   容器节点的 children。
//! - 角色：`Text` → AccessKit `Label`（`accesskit_windows` 把 Label 映射为 UIA Text；其可访问名取 `value`，因此 `Label` 节点同时
//!   写 `label` 与 `value`=名称）；`Heading` → `Heading`；`Separator` → `Splitter`；其余同名（`RadioGroup`/`ListBox`/
//!   `ListBoxOption`/`TabList`/`Tab`/`TabPanel`/`Tooltip`/`Progress`→`ProgressIndicator`/`Slider`/`Image`/`ComboBox`/`Switch`…）。
//! - 状态：`disabled`/`selected`/`checked`→`toggled`/`pressed`→`toggled`（Button 且无 checked 时）/`expanded`/`required`/`invalid`→
//!   `Invalid::True`/`modal`/`read_only`/`busy`/`multiselectable`/`live`；`focused` 由 `TreeUpdate::focus` 表达（AccessKit 节点无
//!   focused 标志）。`help` 无独立 AccessKit 属性，按 accessibility.md 约定并入 `description` 的回退。
//! - 动作：Invoke/Toggle/Select → `Click`（AccessKit 无独立 Toggle/Select 动作；`accesskit_windows` 按角色把 Click 映射到
//!   Invoke/Toggle/SelectionItem 模式；收到 Click 时按节点已声明动作与角色语义还原：Invoke → Toggle → Select → Expand/Collapse）；
//!   Expand/Collapse → `Expand`/`Collapse`；SetValue → `SetValue`（文本/数值数据）；Increment/Decrement；Focus → `Focus`；
//!   **Dismiss 没有 AccessKit 动作**（accessibility.md 记录的平台缺口；UIA 侧经 Esc/关闭按钮 Invoke 走同一命令）。
//! - 集合：`Collection.total` → `size_of_set`，`index`（0 起）→ `position_in_set`（AccessKit 0 起；`accesskit_windows` 转 UIA 时 +1）；
//!   范围：`range` → `numeric_value`/`min_numeric_value`/`max_numeric_value`/`numeric_value_step`（不确定值 `None` 时不写数值）；
//!   `level` → `level`。

#![allow(clippy::too_many_lines, clippy::module_name_repetitions)]
#![allow(dead_code)] // 运行时集成（m4-runtime-integration）随后调用；当前切片由单元测试覆盖。

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::accesskit::{
    self as ak, Action as AkAction, ActionData, Invalid as AkInvalid, Live as AkLive,
    Node as AkNode, NodeId as AkNodeId, Role as AkRole, Toggled as AkToggled, Tree as AkTree,
    TreeId as AkTreeId, TreeUpdate as AkTreeUpdate,
};

use crate::semantics::{
    Action, ActionRequest, ActionValue, Live, NodeId, NodeSnapshot, Role, Snapshot, ToggleState,
};

/// 语义节点拥有的 AccessKit `NodeId` 域标记（最高位；GPUI 自身元素 id 为哈希）。
const A11Y_ID_DOMAIN: u64 = 0x8000_0000_0000_0000;

/// 确定性 FNV-1a 64 位哈希（跨进程/跨运行稳定，不依赖随机种子）。
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 语义 `NodeId` → AccessKit `NodeId`（确定性，带域标记）。
#[must_use]
pub(crate) fn accesskit_node_id(node: &NodeId) -> AkNodeId {
    AkNodeId(A11Y_ID_DOMAIN | (fnv1a64(node.as_str().as_bytes()) & !A11Y_ID_DOMAIN))
}

/// 语义角色 → AccessKit 角色（29 个角色全部覆盖）。
#[must_use]
pub(crate) fn accesskit_role(role: Role) -> AkRole {
    match role {
        Role::Window => AkRole::Window,
        Role::Dialog => AkRole::Dialog,
        Role::Pane => AkRole::Pane,
        Role::Group => AkRole::Group,
        Role::Button => AkRole::Button,
        Role::CheckBox => AkRole::CheckBox,
        Role::RadioButton => AkRole::RadioButton,
        Role::RadioGroup => AkRole::RadioGroup,
        Role::Switch => AkRole::Switch,
        Role::ComboBox => AkRole::ComboBox,
        Role::TextInput => AkRole::TextInput,
        Role::MultilineTextInput => AkRole::MultilineTextInput,
        Role::List => AkRole::List,
        Role::ListItem => AkRole::ListItem,
        Role::ListBox => AkRole::ListBox,
        Role::ListBoxOption => AkRole::ListBoxOption,
        Role::Menu => AkRole::Menu,
        Role::MenuItem => AkRole::MenuItem,
        Role::TabList => AkRole::TabList,
        Role::Tab => AkRole::Tab,
        Role::TabPanel => AkRole::TabPanel,
        Role::Tooltip => AkRole::Tooltip,
        Role::Progress => AkRole::ProgressIndicator,
        Role::Slider => AkRole::Slider,
        Role::Separator => AkRole::Splitter,
        Role::Image => AkRole::Image,
        Role::Text => AkRole::Label,
        Role::Heading => AkRole::Heading,
        Role::ScrollView => AkRole::ScrollView,
    }
}

/// 语义动作 → 一个或多个 AccessKit 动作（Dismiss 无对应，返回空；Click 覆盖 Invoke/Toggle/Select）。
#[must_use]
pub(crate) fn accesskit_actions(action: Action) -> &'static [AkAction] {
    match action {
        Action::Invoke | Action::Toggle | Action::Select => &[AkAction::Click],
        Action::Expand => &[AkAction::Expand],
        Action::Collapse => &[AkAction::Collapse],
        Action::SetValue => &[AkAction::SetValue],
        Action::Increment => &[AkAction::Increment],
        Action::Decrement => &[AkAction::Decrement],
        Action::Focus => &[AkAction::Focus],
        Action::Dismiss => &[],
    }
}

/// 节点声明的语义动作对应的 AccessKit 动作集合（去重保序）。
#[must_use]
pub(crate) fn node_accesskit_actions(node: &NodeSnapshot) -> Vec<AkAction> {
    let mut actions: Vec<AkAction> = Vec::new();
    for action in &node.actions {
        for mapped in accesskit_actions(*action) {
            if !actions.contains(mapped) {
                actions.push(*mapped);
            }
        }
    }
    actions
}

/// 由 snapshot 计算可访问节点集合。
fn accessible_ids(snapshot: &Snapshot) -> BTreeSet<&NodeId> {
    snapshot
        .nodes()
        .iter()
        .filter(|node| node.accessible)
        .map(|node| &node.id)
        .collect()
}

/// 把一个快照节点映射成 AccessKit 节点（子节点与关系只保留可访问节点）。
fn map_node(node: &NodeSnapshot, accessible: &BTreeSet<&NodeId>) -> AkNode {
    let mut out = AkNode::new(accesskit_role(node.role));
    if let Some(name) = &node.name {
        out.set_label(name.clone());
    }
    if let Some(description) = node.description.clone().or_else(|| node.help.clone()) {
        out.set_description(description);
    }
    match node.role {
        // `accesskit_windows` 对 Label 角色从 `value` 读可访问名（`label_comes_from_value`）；同时保留 label 供其它平台。
        Role::Text => {
            let text = node
                .value
                .clone()
                .or_else(|| node.name.clone())
                .unwrap_or_default();
            out.set_value(text);
        }
        _ => {
            if let Some(value) = &node.value {
                out.set_value(value.clone());
            }
        }
    }
    let states = &node.states;
    if states.disabled {
        out.set_disabled();
    }
    if let Some(selected) = states.selected {
        out.set_selected(selected);
    }
    if let Some(checked) = states.checked {
        out.set_toggled(toggled(checked));
    } else if let Some(pressed) = states.pressed {
        out.set_toggled(toggled(pressed));
    }
    if let Some(expanded) = states.expanded {
        out.set_expanded(expanded);
    }
    if states.required {
        out.set_required();
    }
    if states.invalid {
        out.set_invalid(AkInvalid::True);
    }
    if states.modal {
        out.set_modal();
    }
    if states.read_only {
        out.set_read_only();
    }
    if states.busy {
        out.set_busy();
    }
    if states.multiselectable {
        out.set_multiselectable();
    }
    out.set_live(live(states.live));
    if let Some(bounds) = node.bounds {
        out.set_bounds(ak::Rect {
            x0: bounds.x,
            y0: bounds.y,
            x1: bounds.x + bounds.width,
            y1: bounds.y + bounds.height,
        });
    }
    if let Some(collection) = node.collection {
        out.set_size_of_set(collection.total);
        if let Some(index) = collection.index {
            out.set_position_in_set(index);
        }
    }
    if let Some(range) = node.range {
        if let Some(value) = range.value {
            out.set_numeric_value(value);
        }
        out.set_min_numeric_value(range.min);
        out.set_max_numeric_value(range.max);
        if let Some(step) = range.step {
            out.set_numeric_value_step(step);
        }
        // 可滚动区域：`range` 是竖直滚动偏移范围（value=当前偏移、min=0、max=最大偏移），同时写 AccessKit 的
        // scroll_y 属性（UIA ScrollPattern 数据）；水平轴未建模，写 0 范围表示不可横向滚动。
        if node.role == Role::ScrollView {
            if let Some(value) = range.value {
                out.set_scroll_y(value);
            }
            out.set_scroll_y_min(range.min);
            out.set_scroll_y_max(range.max);
            out.set_scroll_x(0.0);
            out.set_scroll_x_min(0.0);
            out.set_scroll_x_max(0.0);
        }
    }
    if let Some(level) = node.level {
        out.set_level(usize::from(level));
    }
    let children: Vec<AkNodeId> = node
        .children
        .iter()
        .filter(|child| accessible.contains(child))
        .map(accesskit_node_id)
        .collect();
    out.set_children(children);
    if let Some(target) = node
        .labelled_by
        .as_ref()
        .filter(|id| accessible.contains(id))
    {
        out.set_labelled_by(vec![accesskit_node_id(target)]);
    }
    let described: Vec<AkNodeId> = node
        .described_by
        .iter()
        .filter(|id| accessible.contains(id))
        .map(accesskit_node_id)
        .collect();
    out.set_described_by(described);
    if let Some(target) = node
        .error_message
        .as_ref()
        .filter(|id| accessible.contains(id))
    {
        out.set_error_message(accesskit_node_id(target));
    }
    let controls: Vec<AkNodeId> = node
        .controls
        .iter()
        .filter(|id| accessible.contains(id))
        .map(accesskit_node_id)
        .collect();
    out.set_controls(controls);
    for action in node_accesskit_actions(node) {
        out.add_action(action);
    }
    out
}

fn toggled(state: ToggleState) -> AkToggled {
    match state {
        ToggleState::Off => AkToggled::False,
        ToggleState::On => AkToggled::True,
        ToggleState::Mixed => AkToggled::Mixed,
    }
}

fn live(level: Live) -> AkLive {
    match level {
        Live::Off => AkLive::Off,
        Live::Polite => AkLive::Polite,
        Live::Assertive => AkLive::Assertive,
    }
}

/// 独立 AccessKit `TreeUpdate`（供测试与未来直接注入平台用）：只含可访问节点，根 = 语义根，focus = 快照焦点（不可达退回根）。
#[must_use]
pub(crate) fn accesskit_tree_update(snapshot: &Snapshot) -> AkTreeUpdate {
    let accessible = accessible_ids(snapshot);
    let root_id = snapshot
        .root()
        .filter(|id| accessible.contains(id))
        .cloned()
        .unwrap_or_else(|| NodeId::new(crate::semantics_runtime::ROOT_ID));
    let nodes: Vec<(AkNodeId, AkNode)> = snapshot
        .nodes()
        .iter()
        .filter(|node| node.accessible)
        .map(|node| (accesskit_node_id(&node.id), map_node(node, &accessible)))
        .collect();
    let focus = snapshot
        .focus()
        .filter(|id| accessible.contains(id))
        .map_or_else(|| accesskit_node_id(&root_id), accesskit_node_id);
    AkTreeUpdate {
        nodes,
        tree: Some(AkTree::new(accesskit_node_id(&root_id))),
        tree_id: AkTreeId::ROOT,
        focus,
    }
}

/// 把语义树作为合成节点挂到 GPUI 的 AccessKit 树（在根容器的 `a11y_synthetic_children` 中调用）。
///
/// 不推根 Window 节点（GPUI 根容器自己承担 Window 语义：`a11y_role() == Some(Role::Window)` 并由 `write_a11y_info`
/// 写根名称/描述）；推其余可访问节点为叶子（每个节点自带 children/关系/动作），最后把容器节点的 children 设为根的
/// 可访问子节点。返回推送数量（诊断/测试用）。
pub(crate) fn push_synthetic_children(
    builder: &mut gpui::A11ySubtreeBuilder<'_>,
    snapshot: &Snapshot,
) -> usize {
    let accessible = accessible_ids(snapshot);
    let Some(root) = snapshot
        .root()
        .filter(|id| accessible.contains(id))
        .cloned()
    else {
        builder.parent_node().clear_children();
        return 0;
    };
    let mut pushed = 0usize;
    for node in snapshot.nodes() {
        if !node.accessible || node.id == root {
            continue;
        }
        let ak_node = map_node(node, &accessible);
        if builder.push_child(accesskit_node_id(&node.id), ak_node) {
            pushed += 1;
        }
    }
    let root_children: Vec<AkNodeId> = snapshot.node(root.as_str()).map_or_else(Vec::new, |node| {
        node.children
            .iter()
            .filter(|child| accessible.contains(child))
            .map(accesskit_node_id)
            .collect()
    });
    builder.parent_node().set_children(root_children);
    pushed
}

/// 由 AccessKit 动作 + 可选的平台数据还原语义动作请求（Click 按角色/已声明动作还原为 Invoke/Toggle/Select/Expand/Collapse）。
#[must_use]
pub(crate) fn semantic_action_request(
    node: &NodeSnapshot,
    action: AkAction,
    data: Option<&ActionData>,
) -> Option<ActionRequest> {
    let declared = |wanted: Action| node.actions.contains(&wanted);
    match action {
        AkAction::Click => {
            let clickable = if declared(Action::Invoke) {
                Some(Action::Invoke)
            } else if declared(Action::Toggle) {
                Some(Action::Toggle)
            } else if declared(Action::Select) {
                Some(Action::Select)
            } else {
                let prefer_collapse = node.states.expanded == Some(true);
                let order = if prefer_collapse {
                    [Action::Collapse, Action::Expand]
                } else {
                    [Action::Expand, Action::Collapse]
                };
                order.into_iter().find(|candidate| declared(*candidate))
            };
            clickable.map(|wanted| ActionRequest::new(node.id.clone(), wanted))
        }
        AkAction::Focus => {
            declared(Action::Focus).then(|| ActionRequest::new(node.id.clone(), Action::Focus))
        }
        AkAction::Expand => {
            declared(Action::Expand).then(|| ActionRequest::new(node.id.clone(), Action::Expand))
        }
        AkAction::Collapse => declared(Action::Collapse)
            .then(|| ActionRequest::new(node.id.clone(), Action::Collapse)),
        AkAction::Increment => declared(Action::Increment)
            .then(|| ActionRequest::new(node.id.clone(), Action::Increment)),
        AkAction::Decrement => declared(Action::Decrement)
            .then(|| ActionRequest::new(node.id.clone(), Action::Decrement)),
        AkAction::SetValue => {
            if !declared(Action::SetValue) {
                return None;
            }
            let value = match data {
                Some(ActionData::Value(text)) => ActionValue::Text(text.to_string()),
                Some(ActionData::NumericValue(number)) => ActionValue::Number(*number),
                _ => return None,
            };
            Some(ActionRequest::new(node.id.clone(), Action::SetValue).with_value(value))
        }
        _ => None,
    }
}

/// 为快照里所有可访问节点的每个 AccessKit 动作注册监听器；回调收到还原后的语义 `ActionRequest`。
///
/// 运行时集成层在重建/挂载后调用，并把回调接到 `SemanticsRuntime::dispatch_action` + `SemanticCommandSink`
/// （回调里再按需请求下一帧）。回调同时拿到 GPUI 的 `Window`/`App`，便于 `window.refresh()` 请求下一帧。
/// GPUI 0.3.0 在每帧 `a11y.begin_frame` 清空动作监听表，因此调用方应在每帧渲染（仅在 `is_a11y_active()` 时）
/// 重新注册，避免监听丢失或未激活期间累积重复监听。节点 id 由 [`accesskit_node_id`] 计算，与
/// [`push_synthetic_children`] 一致。
pub(crate) fn register_action_listeners(
    window: &mut gpui::Window,
    snapshot: &Snapshot,
    on_request: impl FnMut(ActionRequest, &mut gpui::Window, &mut gpui::App) + 'static,
) {
    let handler = Rc::new(RefCell::new(on_request));
    for node in snapshot.nodes().iter().filter(|node| node.accessible) {
        let id = accesskit_node_id(&node.id);
        for action in node_accesskit_actions(node) {
            let node_snapshot = node.clone();
            let handler = Rc::clone(&handler);
            window.on_a11y_action(id, action, move |data, window, app| {
                if let Some(request) = semantic_action_request(&node_snapshot, action, data) {
                    (handler.borrow_mut())(request, window, app);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::assert_is_empty,
        clippy::field_reassign_with_default,
        clippy::too_many_lines
    )]

    #[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::semantics::{
        Collection, Node, PixelBounds, RangeValue, Role, States, ToggleState, TreeBuilder,
    };

    fn ak(id: &str) -> AkNodeId {
        accesskit_node_id(&NodeId::new(id))
    }

    fn find<'a>(update: &'a AkTreeUpdate, id: &str) -> &'a AkNode {
        let key = ak(id);
        &update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == key)
            .unwrap_or_else(|| panic!("缺少节点 {id}"))
            .1
    }

    fn has(update: &AkTreeUpdate, id: &str) -> bool {
        let key = ak(id);
        update.nodes.iter().any(|(node_id, _)| *node_id == key)
    }

    /// 属性映射用快照：所有节点可访问（无模态/inert），覆盖角色/状态/动作/关系/集合/范围/级别/bounds/live。
    fn mapping_snapshot() -> Snapshot {
        let mut ti_states = States::default();
        ti_states.required = true;
        ti_states.read_only = true;
        ti_states.invalid = true;
        ti_states.busy = true;
        let mut save_states = States::default();
        save_states.disabled = false;
        let combo_states = States {
            expanded: Some(false),
            ..States::default()
        };
        let mut combo_expanded = combo_states.clone();
        combo_expanded.expanded = Some(true);
        let checkbox_states = States {
            checked: Some(ToggleState::Mixed),
            ..States::default()
        };
        let opt_states = States {
            selected: Some(true),
            ..States::default()
        };
        let disabled_states = States {
            disabled: true,
            ..States::default()
        };
        TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("窗口"))
            .add(
                Node::new("window/save", Role::Button)
                    .parent("window")
                    .name("保存")
                    .states(save_states)
                    .action(Action::Invoke)
                    .action(Action::Focus)
                    .bounds(PixelBounds::new(10.0, 20.0, 100.0, 30.0))
                    .labelled_by("window/label")
                    .described_by("window/desc")
                    .controls("window/list"),
            )
            .add(
                Node::new("window/label", Role::Text)
                    .parent("window")
                    .name("保存标签"),
            )
            .add(
                Node::new("window/desc", Role::Text)
                    .parent("window")
                    .name("说明")
                    .live(Live::Assertive),
            )
            .add(
                Node::new("window/list", Role::ListBox)
                    .parent("window")
                    .name("列表")
                    .action(Action::Focus)
                    .action(Action::Dismiss)
                    .multiselectable(true)
                    .collection(Collection::container(120)),
            )
            .add(
                Node::new("window/list/opt", Role::ListBoxOption)
                    .parent("window/list")
                    .name("选项五")
                    .states(opt_states)
                    .action(Action::Select)
                    .action(Action::Focus)
                    .collection(Collection::item(120, 5)),
            )
            .add(
                Node::new("window/check", Role::CheckBox)
                    .parent("window")
                    .name("同意")
                    .states(checkbox_states)
                    .action(Action::Toggle)
                    .action(Action::Focus),
            )
            .add(
                Node::new("window/combo", Role::ComboBox)
                    .parent("window")
                    .name("选择")
                    .states(combo_states)
                    .action(Action::Expand)
                    .action(Action::Collapse)
                    .action(Action::Focus),
            )
            .add(
                Node::new("window/combo-open", Role::ComboBox)
                    .parent("window")
                    .name("已展开")
                    .states(combo_expanded)
                    .action(Action::Expand)
                    .action(Action::Collapse)
                    .action(Action::Focus),
            )
            .add(
                Node::new("window/volume", Role::Slider)
                    .parent("window")
                    .name("音量")
                    .action(Action::SetValue)
                    .action(Action::Increment)
                    .action(Action::Decrement)
                    .action(Action::Focus)
                    .range(RangeValue::new(40.0, 0.0, 100.0).step(5.0)),
            )
            .add(
                Node::new("window/title", Role::Heading)
                    .parent("window")
                    .name("标题")
                    .level(2),
            )
            .add(
                Node::new("window/disabled", Role::Button)
                    .parent("window")
                    .name("禁用")
                    .states(disabled_states)
                    .action(Action::Invoke),
            )
            .add(
                Node::new("window/ti", Role::TextInput)
                    .parent("window")
                    .name("输入")
                    .value("abc")
                    .states(ti_states)
                    .action(Action::SetValue)
                    .action(Action::Focus)
                    .error_message("window/desc"),
            )
            .add(
                Node::new("window/tab", Role::Tab)
                    .parent("window")
                    .name("标签一")
                    .action(Action::Select)
                    .action(Action::Focus),
            )
            .focus("window/save")
            .build()
            .expect("语义树")
            .snapshot()
    }

    #[test]
    fn accesskit_role_mapping_covers_all_28_roles() {
        let table: [(Role, AkRole); 29] = [
            (Role::Window, AkRole::Window),
            (Role::Dialog, AkRole::Dialog),
            (Role::Pane, AkRole::Pane),
            (Role::Group, AkRole::Group),
            (Role::Button, AkRole::Button),
            (Role::CheckBox, AkRole::CheckBox),
            (Role::RadioButton, AkRole::RadioButton),
            (Role::RadioGroup, AkRole::RadioGroup),
            (Role::Switch, AkRole::Switch),
            (Role::ComboBox, AkRole::ComboBox),
            (Role::TextInput, AkRole::TextInput),
            (Role::MultilineTextInput, AkRole::MultilineTextInput),
            (Role::List, AkRole::List),
            (Role::ListItem, AkRole::ListItem),
            (Role::ListBox, AkRole::ListBox),
            (Role::ListBoxOption, AkRole::ListBoxOption),
            (Role::Menu, AkRole::Menu),
            (Role::MenuItem, AkRole::MenuItem),
            (Role::TabList, AkRole::TabList),
            (Role::Tab, AkRole::Tab),
            (Role::TabPanel, AkRole::TabPanel),
            (Role::Tooltip, AkRole::Tooltip),
            (Role::Progress, AkRole::ProgressIndicator),
            (Role::Slider, AkRole::Slider),
            (Role::Separator, AkRole::Splitter),
            (Role::Image, AkRole::Image),
            (Role::Text, AkRole::Label),
            (Role::Heading, AkRole::Heading),
            (Role::ScrollView, AkRole::ScrollView),
        ];
        assert_eq!(Role::ALL.len(), 29);
        for (role, expected) in table {
            assert_eq!(accesskit_role(role), expected, "{role:?}");
        }
    }

    #[test]
    fn tree_update_maps_names_states_actions_relations_bounds_collection_range_and_live() {
        let snapshot = mapping_snapshot();
        let update = accesskit_tree_update(&snapshot);
        assert_eq!(
            update.nodes.len(),
            snapshot.nodes().len(),
            "全部可访问节点都映射"
        );
        assert_eq!(
            update.tree.as_ref().map(|tree| tree.root),
            Some(ak("window"))
        );
        assert_eq!(update.focus, ak("window/save"));

        let save = find(&update, "window/save");
        assert_eq!(save.role(), AkRole::Button);
        assert_eq!(save.label(), Some("保存"));
        assert_eq!(save.labelled_by(), &[ak("window/label")]);
        assert_eq!(save.described_by(), &[ak("window/desc")]);
        assert_eq!(save.controls(), &[ak("window/list")]);
        assert_eq!(
            save.bounds()
                .map(|rect| (rect.x0, rect.y0, rect.x1, rect.y1)),
            Some((10.0, 20.0, 110.0, 50.0))
        );
        assert!(save.supports_action(AkAction::Click));
        assert!(save.supports_action(AkAction::Focus));
        assert!(!save.supports_action(AkAction::Expand));

        let label = find(&update, "window/label");
        assert_eq!(label.role(), AkRole::Label);
        assert_eq!(label.label(), Some("保存标签"));
        assert_eq!(
            label.value(),
            Some("保存标签"),
            "Label 角色的名称同时写 value（UIA 名取 value）"
        );
        let desc = find(&update, "window/desc");
        assert_eq!(desc.live(), Some(AkLive::Assertive));

        let list = find(&update, "window/list");
        assert_eq!(list.role(), AkRole::ListBox);
        assert_eq!(list.size_of_set(), Some(120));
        assert_eq!(list.position_in_set(), None);
        assert!(list.is_multiselectable(), "ListBox 多选状态");
        assert!(list.supports_action(AkAction::Focus));
        assert!(
            !list.supports_action(AkAction::Click),
            "Dismiss 无 AccessKit 动作，不产生 Click"
        );
        let opt = find(&update, "window/list/opt");
        assert_eq!(opt.role(), AkRole::ListBoxOption);
        assert_eq!(opt.size_of_set(), Some(120));
        assert_eq!(
            opt.position_in_set(),
            Some(5),
            "语义 0 起索引原样传给 AccessKit（UIA 桥 +1）"
        );
        assert_eq!(opt.is_selected(), Some(true));
        assert!(opt.supports_action(AkAction::Click));
        assert!(opt.supports_action(AkAction::Focus));

        let check = find(&update, "window/check");
        assert_eq!(check.toggled(), Some(AkToggled::Mixed));
        assert!(check.supports_action(AkAction::Click));
        let combo = find(&update, "window/combo");
        assert_eq!(combo.is_expanded(), Some(false));
        assert!(combo.supports_action(AkAction::Expand));
        assert!(combo.supports_action(AkAction::Collapse));
        assert!(!combo.supports_action(AkAction::Click));
        let combo_open = find(&update, "window/combo-open");
        assert_eq!(combo_open.is_expanded(), Some(true));

        let volume = find(&update, "window/volume");
        assert_eq!(volume.numeric_value(), Some(40.0));
        assert_eq!(volume.min_numeric_value(), Some(0.0));
        assert_eq!(volume.max_numeric_value(), Some(100.0));
        assert_eq!(volume.numeric_value_step(), Some(5.0));
        for action in [
            AkAction::SetValue,
            AkAction::Increment,
            AkAction::Decrement,
            AkAction::Focus,
        ] {
            assert!(volume.supports_action(action), "{action:?}");
        }
        let title = find(&update, "window/title");
        assert_eq!(title.role(), AkRole::Heading);
        assert_eq!(title.level(), Some(2));
        let disabled = find(&update, "window/disabled");
        assert!(disabled.is_disabled());
        let ti = find(&update, "window/ti");
        assert!(ti.is_required());
        assert!(ti.is_read_only());
        assert_eq!(ti.invalid(), Some(AkInvalid::True));
        assert!(ti.is_busy());
        assert_eq!(ti.value(), Some("abc"));
        assert_eq!(ti.error_message(), Some(ak("window/desc")));
        assert!(ti.supports_action(AkAction::SetValue));
        // 确定性复跑。
        let again = accesskit_tree_update(&snapshot);
        assert_eq!(update.focus, again.focus);
        assert_eq!(update.nodes.len(), again.nodes.len());
        let ids_a: Vec<AkNodeId> = update.nodes.iter().map(|(id, _)| *id).collect();
        let ids_b: Vec<AkNodeId> = again.nodes.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids_a, ids_b);
    }

    #[test]
    fn modal_scope_inert_and_focus_filter_the_accesskit_tree() {
        let snapshot = TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("窗口"))
            .add(
                Node::new("window/dialog", Role::Dialog)
                    .parent("window")
                    .name("确认")
                    .modal(true)
                    .action(Action::Dismiss),
            )
            .add(
                Node::new("window/dialog/inside", Role::Button)
                    .parent("window/dialog")
                    .name("确认")
                    .action(Action::Invoke)
                    .action(Action::Focus),
            )
            .add(
                Node::new("window/outside", Role::Button)
                    .parent("window")
                    .name("后台")
                    .action(Action::Invoke)
                    .action(Action::Focus),
            )
            .inert("window/outside")
            .focus("window/dialog/inside")
            .build()
            .expect("语义树")
            .snapshot();
        let update = accesskit_tree_update(&snapshot);
        assert!(has(&update, "window"));
        assert!(has(&update, "window/dialog"));
        assert!(has(&update, "window/dialog/inside"));
        assert!(
            !has(&update, "window/outside"),
            "inert/模态外的节点不进入 AccessKit 树"
        );
        assert_eq!(update.focus, ak("window/dialog/inside"));
        let dialog = find(&update, "window/dialog");
        assert_eq!(dialog.role(), AkRole::Dialog);
        assert!(dialog.is_modal());
        assert_eq!(dialog.children(), &[ak("window/dialog/inside")]);
        assert!(
            !dialog.supports_action(AkAction::Click),
            "Dismiss 不映射 AccessKit 动作"
        );
        assert_eq!(
            find(&update, "window").children(),
            &[ak("window/dialog")],
            "隐藏的后台子节点被过滤"
        );
    }

    #[test]
    fn accesskit_actions_and_semantic_action_request_restore_click_meaning() {
        let snapshot = mapping_snapshot();
        let node = |id: &str| snapshot.node(id).expect("节点").clone();
        // 闭集动作映射。
        assert!(
            accesskit_actions(Action::Dismiss).is_empty(),
            "Dismiss 无 AccessKit 动作"
        );
        assert_eq!(accesskit_actions(Action::Invoke), &[AkAction::Click]);
        assert_eq!(accesskit_actions(Action::Toggle), &[AkAction::Click]);
        assert_eq!(accesskit_actions(Action::Select), &[AkAction::Click]);
        assert_eq!(accesskit_actions(Action::Expand), &[AkAction::Expand]);
        assert_eq!(accesskit_actions(Action::Collapse), &[AkAction::Collapse]);
        assert_eq!(accesskit_actions(Action::SetValue), &[AkAction::SetValue]);
        assert_eq!(accesskit_actions(Action::Increment), &[AkAction::Increment]);
        assert_eq!(accesskit_actions(Action::Decrement), &[AkAction::Decrement]);
        assert_eq!(accesskit_actions(Action::Focus), &[AkAction::Focus]);
        assert_eq!(
            node_accesskit_actions(&node("window/save")),
            vec![AkAction::Click, AkAction::Focus]
        );
        assert_eq!(
            node_accesskit_actions(&node("window/check")),
            vec![AkAction::Click, AkAction::Focus]
        );
        assert_eq!(
            node_accesskit_actions(&node("window/list")),
            vec![AkAction::Focus]
        );
        assert!(node_accesskit_actions(&node("window/label")).is_empty());
        // Click 还原：Invoke → Toggle → Select → Expand/Collapse。
        let click = |id: &str| semantic_action_request(&node(id), AkAction::Click, None);
        assert_eq!(
            click("window/save"),
            Some(ActionRequest::new("window/save", Action::Invoke))
        );
        assert_eq!(
            click("window/check"),
            Some(ActionRequest::new("window/check", Action::Toggle))
        );
        assert_eq!(
            click("window/tab"),
            Some(ActionRequest::new("window/tab", Action::Select))
        );
        assert_eq!(
            click("window/combo"),
            Some(ActionRequest::new("window/combo", Action::Expand))
        );
        assert_eq!(
            click("window/combo-open"),
            Some(ActionRequest::new("window/combo-open", Action::Collapse))
        );
        assert_eq!(click("window/label"), None, "没有可点击动作的节点不还原");
        // Focus。
        assert_eq!(
            semantic_action_request(&node("window/save"), AkAction::Focus, None),
            Some(ActionRequest::new("window/save", Action::Focus))
        );
        // SetValue 数据。
        let data = ActionData::Value("新值".into());
        assert_eq!(
            semantic_action_request(&node("window/ti"), AkAction::SetValue, Some(&data)),
            Some(
                ActionRequest::new("window/ti", Action::SetValue)
                    .with_value(ActionValue::Text("新值".to_owned()))
            )
        );
        assert_eq!(
            semantic_action_request(&node("window/ti"), AkAction::SetValue, None),
            None
        );
        let numeric = ActionData::NumericValue(12.5);
        assert_eq!(
            semantic_action_request(&node("window/volume"), AkAction::SetValue, Some(&numeric)),
            Some(
                ActionRequest::new("window/volume", Action::SetValue)
                    .with_value(ActionValue::Number(12.5))
            )
        );
        // Increment / Decrement / Expand / Collapse。
        assert_eq!(
            semantic_action_request(&node("window/volume"), AkAction::Increment, None),
            Some(ActionRequest::new("window/volume", Action::Increment))
        );
        assert_eq!(
            semantic_action_request(&node("window/volume"), AkAction::Decrement, None),
            Some(ActionRequest::new("window/volume", Action::Decrement))
        );
        assert_eq!(
            semantic_action_request(&node("window/combo"), AkAction::Expand, None),
            Some(ActionRequest::new("window/combo", Action::Expand))
        );
        assert_eq!(
            semantic_action_request(&node("window/save"), AkAction::Expand, None),
            None
        );
        // 其它 AccessKit 动作不还原。
        assert_eq!(
            semantic_action_request(&node("window/save"), AkAction::Blur, None),
            None
        );
        assert_eq!(
            semantic_action_request(
                &node("window/save"),
                AkAction::Click,
                Some(&ActionData::NumericValue(1.0))
            ),
            Some(ActionRequest::new("window/save", Action::Invoke))
        );
    }

    #[test]
    fn accesskit_node_ids_are_deterministic_and_in_the_bridge_domain() {
        let a = accesskit_node_id(&NodeId::new("window/save"));
        let b = accesskit_node_id(&NodeId::new("window/save"));
        let c = accesskit_node_id(&NodeId::new("window/check"));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.0 & A11Y_ID_DOMAIN, A11Y_ID_DOMAIN, "最高位域标记");
        assert_ne!(accesskit_node_id(&NodeId::new("window")), AkNodeId(0));
    }
    /// 可滚动区域：`Role::ScrollView` + `range` 同时映射为 AccessKit 的 scroll_x/y 属性（竖直范围与当前偏移）。
    #[test]
    fn scroll_view_range_maps_to_accesskit_scroll_properties() {
        let snapshot = TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("窗口"))
            .add(
                Node::new("window/scroll", Role::ScrollView)
                    .parent("window")
                    .name("滚动区域")
                    .action(Action::Focus)
                    .range(RangeValue::new(30.0, 0.0, 120.0)),
            )
            .build()
            .expect("语义树")
            .snapshot();
        let update = accesskit_tree_update(&snapshot);
        let node = find(&update, "window/scroll");
        assert_eq!(node.role(), AkRole::ScrollView);
        assert_eq!(node.scroll_y(), Some(30.0), "当前竖直偏移");
        assert_eq!(node.scroll_y_min(), Some(0.0));
        assert_eq!(node.scroll_y_max(), Some(120.0));
        assert_eq!(node.scroll_x(), Some(0.0));
        assert!(node.supports_action(AkAction::Focus));
    }
}
