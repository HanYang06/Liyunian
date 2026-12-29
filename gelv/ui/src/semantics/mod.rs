//! 格律语义树：平台无关的无障碍语义模型（角色、名称、状态、动作、关系、可访问范围与快照）。
//!
//! 这是 M4 的无障碍语义层，不依赖 GPUI、AccessKit 或任何平台 API；平台桥（GPUI AccessKit/UIA）
//! 由适配层消费这里导出的快照与动作请求。语义树是验收与测试的单一来源
//! （[engineering-foundation.md](../../../docs/design/liyunian-gelv/engineering-foundation.md) `4.4）：
//! GPUI 的测试平台不暴露 UIA 树更新回调，所以快照从本模块导出。
//!
//! # 模型
//!
//! - 节点由 [`Node`] 构建器声明：稳定 [`NodeId`]、闭集 [`Role`]、名称/描述/帮助/值、[`States`]、
//!   动作、物理像素 bounds、集合位置、数值范围、标题级别、关系与父子关系；
//! - 树用 [`TreeBuilder`] 收集节点、唯一的焦点与显式 inert 根，[`TreeBuilder::build`] 校验后得到
//!   不可变的 [`SemanticTree`]。状态变化后重新构建一棵树（或按帧重建）；节点 ID 绑定稳定 key，
//!   重排、插入与虚拟列表回收都不会让已有节点换 ID；
//! - 可访问范围：存在模态节点时，只有最后一个模态子树及其祖先链可访问（其余后台子树自动 inert）；
//!   [`TreeBuilder::inert`] 可以显式隐藏子树。祖先链上的容器（例如窗口根 `Window`）保持可访问，
//!   这样平台桥仍能把模态子树挂到窗口根下；
//! - 动作：辅助技术触发动作时，适配层构造 [`ActionRequest`]，经 [`SemanticTree::dispatch`]
//!   校验后交给 [`ActionHandler`]。处理器必须与键盘、指针共用同一份命令逻辑
//!   （[accessibility.md](../../../docs/design/liyunian-gelv/accessibility.md) `8）；本模块只做
//!   校验与分发，不执行界面操作；
//! - 快照：[`SemanticTree::snapshot`] 导出 [`Snapshot`]（结构体、JSON 值或固定字段顺序的 JSON 文本），
//!   供语义树快照测试与 UIA/AccessKit 桥消费。
//!
//! # 稳定 ID
//!
//! [`NodeId`] 包装调用方持有的稳定 key，而不是数组下标或绘制顺序：列表/虚拟列表项用条目的稳定
//! key（scrolling.md：选择、焦点、展开状态绑定 key，不用临时数组下标），表单字段用字段 key，
//! 复合控件里没有独立业务 key 的子部分用 [`NodeId::child`] 组合（例如 `dialog.delete/error`）。
//! 重排、插入或回收只改变子节点顺序与存在性，不改变已有节点的 ID，所以焦点、inert、标签/描述/
//! 错误关联与快照对比都按 ID 对应。用下标拼 ID 是调用方的错误：本模型只能拒绝空 ID 与同树重复
//! ID，无法猜测语义上的下标用法。
//!
//! # 平台差异
//!
//! 角色取 accessibility.md `2 清单与 GPUI 0.3.0 → AccessKit 0.24 → UIA 可用角色的交集，映射差异
//! 记录在 [`Role`] 的逐项说明与 `docs/notes/2026-12-26/2026-12-26-semantics-model.md` 里。要点：`Dialog` 在
//! UIA 中表现为顶层 `Window`；GPUI 不会自动把绘制文本放进 UIA，所以标题/正文/说明/状态消息必须
//! 显式建为 `Text`/`Heading` 节点；`Switch` 的 UIA 控制类型是 `Button`（靠 Toggle 模式表达）；
//! `RadioButton` 的选中由 checked 经 toggled 暴露；`Text` 对应 AccessKit `Label` / UIA `Text`。
//!
//! # 示例
//!
//! `
//! use gelv_ui::semantics::{Action, Node, Role, TreeBuilder};
//!
//! let tree = TreeBuilder::new()
//!     .add(
//!         Node::new("save", Role::Button)
//!             .name("保存")
//!             .action(Action::Invoke)
//!             .action(Action::Focus),
//!     )
//!     .focus("save")
//!     .build()
//!     .expect("语义树应通过校验");
//! let snapshot = tree.snapshot();
//! assert_eq!(snapshot.focus().map(|id| id.as_str()), Some("save"));
//! assert!(snapshot.to_json_string().contains("\"role\": \"button\""));
//! `

use std::collections::{HashMap, HashSet};
use std::fmt::{self, Write as _};

use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::error::UiError;

use crate::geometry::Rect;

use crate::metrics::UiScale;

/// 校验相对语义标识并给出可读中文错误。
fn validate_semantic_id(id: &str) -> Result<(), UiError> {
    if id.trim().is_empty() {
        return Err(UiError::new("语义 id 不能为空或仅空白"));
    }
    if id.contains('/') {
        return Err(UiError::new(format!(
            "语义 id `{id}` 是相对标识，不得包含 '/'"
        )));
    }
    if let Some(ch) = id.chars().find(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err(UiError::new(format!(
            "语义 id `{id}` 不得包含空白或控制字符（发现 U+{:04X}）",
            ch as u32
        )));
    }
    Ok(())
}

/// 角色允许的动作表（闭集；按 [`Action`] 的声明顺序排列，便于快照排序核对）。
const fn allowed_actions(role: Role) -> &'static [Action] {
    match role {
        Role::Button => &[Action::Invoke, Action::Toggle, Action::Focus],
        Role::CheckBox | Role::Switch => &[Action::Toggle, Action::Focus],
        Role::RadioButton | Role::Tab | Role::ListBoxOption => &[Action::Select, Action::Focus],
        Role::ComboBox => &[Action::Expand, Action::Collapse, Action::Focus],
        Role::TextInput | Role::MultilineTextInput => &[Action::SetValue, Action::Focus],
        Role::ListItem => &[Action::Select, Action::Invoke, Action::Focus],
        Role::Slider => &[
            Action::SetValue,
            Action::Increment,
            Action::Decrement,
            Action::Focus,
        ],
        Role::Dialog => &[Action::Dismiss],
        Role::Menu | Role::ListBox => &[Action::Focus, Action::Dismiss],
        Role::MenuItem => &[Action::Invoke, Action::Focus],
        Role::RadioGroup | Role::List | Role::TabList | Role::ScrollView => &[Action::Focus],
        Role::Window
        | Role::Pane
        | Role::Group
        | Role::TabPanel
        | Role::Tooltip
        | Role::Progress
        | Role::Separator
        | Role::Image
        | Role::Text
        | Role::Heading => &[],
    }
}

impl<F> ActionHandler for F
where
    F: FnMut(&ActionRequest) -> ActionOutcome,
{
    fn perform(&mut self, request: &ActionRequest) -> ActionOutcome {
        self(request)
    }
}

/// 校验节点 ID 非空且同树唯一；返回 ID → 输入下标的索引。
fn index_nodes(nodes: &[Node]) -> Result<HashMap<NodeId, usize>, SemanticError> {
    let mut index = HashMap::with_capacity(nodes.len());
    for (position, node) in nodes.iter().enumerate() {
        if node.id.as_str().trim().is_empty() {
            return Err(SemanticError::new(SemanticErrorKind::EmptyId {
                index: position,
                role: node.role,
            }));
        }
        if index.insert(node.id.clone(), position).is_some() {
            return Err(SemanticError::new(SemanticErrorKind::DuplicateId {
                id: node.id.clone(),
            }));
        }
    }
    Ok(index)
}

/// 解析父指针（悬空父节点报错）并检测父链上的环；返回每个节点的父下标。
fn parent_indices(
    nodes: &[Node],
    index: &HashMap<NodeId, usize>,
) -> Result<Vec<Option<usize>>, SemanticError> {
    let mut parents = Vec::with_capacity(nodes.len());
    for node in nodes {
        let parent = match &node.parent {
            Some(parent) => Some(*index.get(parent).ok_or_else(|| {
                SemanticError::new(SemanticErrorKind::DanglingParent {
                    node: node.id.clone(),
                    parent: parent.clone(),
                })
            })?),
            None => None,
        };
        parents.push(parent);
    }
    for start in 0..nodes.len() {
        let mut path: Vec<usize> = Vec::new();
        let mut current = Some(start);
        while let Some(position) = current {
            if let Some(found) = path.iter().position(|&visited| visited == position) {
                let mut chain: Vec<NodeId> = path[found..]
                    .iter()
                    .map(|&visited| nodes[visited].id.clone())
                    .collect();
                chain.push(nodes[path[found]].id.clone());
                return Err(SemanticError::new(SemanticErrorKind::ParentCycle { chain }));
            }
            path.push(position);
            current = parents[position];
        }
    }
    Ok(parents)
}

/// 前序遍历（子节点按加入顺序）；用显式栈避免深层语义树递归爆栈。
fn preorder(root: usize, children: &[Vec<usize>]) -> Vec<usize> {
    let mut order = Vec::with_capacity(children.len());
    let mut stack = vec![root];
    while let Some(position) = stack.pop() {
        order.push(position);
        for &child in children[position].iter().rev() {
            stack.push(child);
        }
    }
    order
}

/// 节点本身或其祖先链是否包含 `target`（父指针无环由前面保证）。
fn chain_contains(parents: &[Option<usize>], mut position: usize, target: usize) -> bool {
    loop {
        if position == target {
            return true;
        }
        match parents[position] {
            Some(parent) => position = parent,
            None => return false,
        }
    }
}

/// 校验四个关系字段的目标存在且不是自指（按输入顺序、字段固定顺序）。
fn validate_relations(nodes: &[Node], index: &HashMap<NodeId, usize>) -> Result<(), SemanticError> {
    let check = |node: &Node, relation: Relation, target: &NodeId| -> Result<(), SemanticError> {
        if target == &node.id {
            return Err(SemanticError::new(SemanticErrorKind::SelfRelation {
                node: node.id.clone(),
                relation,
            }));
        }
        if !index.contains_key(target) {
            return Err(SemanticError::new(SemanticErrorKind::DanglingRelation {
                node: node.id.clone(),
                relation,
                target: target.clone(),
            }));
        }
        Ok(())
    };
    for node in nodes {
        if let Some(target) = &node.labelled_by {
            check(node, Relation::Label, target)?;
        }
        for target in &node.described_by {
            check(node, Relation::Description, target)?;
        }
        if let Some(target) = &node.error_message {
            check(node, Relation::Error, target)?;
        }
        for target in &node.controls {
            check(node, Relation::Controls, target)?;
        }
    }
    Ok(())
}

/// 返回该角色不支持的第一个状态字段名（`checked` 等）；全部适用时返回 `None`。
fn unsupported_state(role: Role, states: &States) -> Option<&'static str> {
    if states.checked.is_some()
        && !matches!(role, Role::CheckBox | Role::RadioButton | Role::Switch)
    {
        return Some("checked");
    }
    if states.pressed.is_some() && role != Role::Button {
        return Some("pressed");
    }
    if states.selected.is_some()
        && !matches!(role, Role::ListItem | Role::ListBoxOption | Role::Tab)
    {
        return Some("selected");
    }
    if states.expanded.is_some()
        && !matches!(
            role,
            Role::ComboBox | Role::Button | Role::Menu | Role::ListBox
        )
    {
        return Some("expanded");
    }
    if states.read_only
        && !matches!(
            role,
            Role::TextInput | Role::MultilineTextInput | Role::ComboBox
        )
    {
        return Some("read-only");
    }
    if states.multiselectable && !matches!(role, Role::List | Role::ListBox) {
        return Some("multiselectable");
    }
    None
}

/// 校验单个节点自身的名称、模态、状态/动作兼容性、级别、bounds、集合、范围与错误关联。
fn validate_node(node: &Node) -> Result<(), SemanticError> {
    if node.states.focused {
        return Err(SemanticError::new(SemanticErrorKind::FocusInInput {
            node: node.id.clone(),
        }));
    }
    if node.states.modal && node.role != Role::Dialog {
        return Err(SemanticError::new(SemanticErrorKind::InvalidModal {
            node: node.id.clone(),
            role: node.role,
        }));
    }
    if let Some(state) = unsupported_state(node.role, &node.states) {
        return Err(SemanticError::new(SemanticErrorKind::UnsupportedState {
            node: node.id.clone(),
            role: node.role,
            state,
        }));
    }
    let mut actions = node.actions.clone();
    actions.sort_unstable();
    actions.dedup();
    for action in actions {
        if !node.role.allows(action) {
            return Err(SemanticError::new(SemanticErrorKind::UnsupportedAction {
                node: node.id.clone(),
                role: node.role,
                action,
            }));
        }
    }
    if node.role.requires_name()
        && node
            .name
            .as_deref()
            .is_none_or(|name| name.trim().is_empty())
    {
        return Err(SemanticError::new(SemanticErrorKind::MissingName {
            node: node.id.clone(),
            role: node.role,
        }));
    }
    if let Some(level) = node.level
        && (node.role != Role::Heading || !(1..=6).contains(&level))
    {
        return Err(SemanticError::new(SemanticErrorKind::InvalidLevel {
            node: node.id.clone(),
            role: node.role,
            level,
        }));
    }
    if let Some(bounds) = node.bounds {
        let valid = bounds.x.is_finite()
            && bounds.y.is_finite()
            && bounds.width.is_finite()
            && bounds.height.is_finite()
            && bounds.width >= 0.0
            && bounds.height >= 0.0;
        if !valid {
            return Err(SemanticError::new(SemanticErrorKind::InvalidBounds {
                node: node.id.clone(),
            }));
        }
    }
    if let Some(collection) = node.collection
        && collection
            .index
            .is_some_and(|index| index >= collection.total)
    {
        return Err(SemanticError::new(SemanticErrorKind::InvalidCollection {
            node: node.id.clone(),
            total: collection.total,
            index: collection.index,
        }));
    }
    if let Some(range) = node.range {
        let finite = range.min.is_finite()
            && range.max.is_finite()
            && range.min <= range.max
            && range.step.is_none_or(|step| step.is_finite() && step > 0.0)
            && range
                .value
                .is_none_or(|value| value.is_finite() && value >= range.min && value <= range.max);
        if !finite {
            return Err(SemanticError::new(SemanticErrorKind::InvalidRange {
                node: node.id.clone(),
            }));
        }
    }
    if node.error_message.is_some() && !node.states.invalid {
        return Err(SemanticError::new(SemanticErrorKind::ErrorWithoutInvalid {
            node: node.id.clone(),
        }));
    }
    Ok(())
}

/// JSON 文本里的 ID 字段：有值写字符串，无值写 `null`。
fn optional_id(id: Option<&NodeId>) -> Json {
    id.map_or(Json::Null, |id| Json::Text(id.0.clone()))
}

/// JSON 文本里的文本字段：有值写字符串，无值写 `null`。
fn optional_text(text: Option<&str>) -> Json {
    text.map_or(Json::Null, |text| Json::Text(text.to_owned()))
}

/// JSON 文本里的可选布尔字段。
fn optional_bool(value: Option<bool>) -> Json {
    value.map_or(Json::Null, Json::Bool)
}

/// JSON 文本里的三态字段（`off`/`on`/`mixed`）。
fn optional_toggle(value: Option<ToggleState>) -> Json {
    value.map_or(Json::Null, |state| Json::Text(state.as_str().to_owned()))
}

/// JSON 文本里的 ID 数组（保持声明顺序）。
fn id_array(ids: &[NodeId]) -> Json {
    Json::Array(ids.iter().map(|id| Json::Text(id.0.clone())).collect())
}

/// 快照 JSON 的私有中间表示。
///
/// 对象保留字段声明顺序；文本输出不依赖 serde_json 的 Map 实现（BTreeMap 还是 IndexMap 取决于
/// feature 统一），所以 [`Snapshot::to_json_string`] 在任何构建组合下逐字节一致。
enum Json {
    Null,
    Bool(bool),
    Unsigned(usize),
    Float(f64),
    Text(String),
    Array(Vec<Self>),
    /// 多行对象（顶层与节点）。
    Object(Vec<(&'static str, Self)>),
    /// 单行对象（states、bounds、collection、range）。
    Inline(Vec<(&'static str, Self)>),
}

impl Json {
    /// 转成 serde_json 的值（用于结构化断言；保留加入顺序，但 Map 实现可能重排键）。
    pub(super) fn to_value(&self) -> JsonValue {
        match self {
            Self::Null => JsonValue::Null,
            Self::Bool(value) => JsonValue::Bool(*value),
            Self::Unsigned(value) => JsonValue::from(*value),
            Self::Float(value) => {
                serde_json::Number::from_f64(*value).map_or(JsonValue::Null, JsonValue::Number)
            }
            Self::Text(value) => JsonValue::String(value.clone()),
            Self::Array(items) => JsonValue::Array(items.iter().map(Self::to_value).collect()),
            Self::Object(fields) | Self::Inline(fields) => {
                let mut map = JsonMap::new();
                for (key, value) in fields {
                    map.insert((*key).to_owned(), value.to_value());
                }
                JsonValue::Object(map)
            }
        }
    }

    /// 写出确定的文本；`indent` 是当前值起始行所在的缩进列数。
    pub(super) fn write(&self, out: &mut String, indent: usize) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Unsigned(value) => {
                let _ = write!(out, "{value}");
            }
            Self::Float(value) => match serde_json::Number::from_f64(*value) {
                Some(number) => {
                    let _ = write!(out, "{number}");
                }
                None => out.push_str("null"),
            },
            Self::Text(value) => {
                let _ = write!(out, "{}", JsonValue::String(value.clone()));
            }
            Self::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                let block = items
                    .iter()
                    .any(|item| matches!(item, Self::Object(_) | Self::Array(_)));
                if block {
                    out.push_str("[\n");
                    for (position, item) in items.iter().enumerate() {
                        push_indent(out, indent + 2);
                        item.write(out, indent + 2);
                        if position + 1 < items.len() {
                            out.push(',');
                        }
                        out.push('\n');
                    }
                    push_indent(out, indent);
                    out.push(']');
                } else {
                    out.push('[');
                    for (position, item) in items.iter().enumerate() {
                        if position > 0 {
                            out.push_str(", ");
                        }
                        item.write(out, indent);
                    }
                    out.push(']');
                }
            }
            Self::Object(fields) => {
                if fields.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (position, (key, value)) in fields.iter().enumerate() {
                    push_indent(out, indent + 2);
                    let _ = write!(out, "{}: ", JsonValue::String((*key).to_owned()));
                    value.write(out, indent + 2);
                    if position + 1 < fields.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push('}');
            }
            Self::Inline(fields) => {
                out.push('{');
                for (position, (key, value)) in fields.iter().enumerate() {
                    if position > 0 {
                        out.push_str(", ");
                    }
                    let _ = write!(out, "{}: ", JsonValue::String((*key).to_owned()));
                    value.write(out, indent);
                }
                out.push('}');
            }
        }
    }
}

/// 写 `indent` 个空格。
fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push(' ');
    }
}

mod node_snapshot;
mod semantic_error_kind;
mod snapshot_schema;
pub use semantic_error_kind::ActionHandler;
pub use semantic_error_kind::ActionOutcome;
pub use semantic_error_kind::ActionRequest;
pub use semantic_error_kind::ActionValue;
pub use semantic_error_kind::NodeSnapshot;
pub use semantic_error_kind::SemanticError;
pub use semantic_error_kind::SemanticErrorKind;
pub use semantic_error_kind::SemanticTree;
pub use semantic_error_kind::Snapshot;
pub use semantic_error_kind::TreeBuilder;
pub use snapshot_schema::Action;
pub use snapshot_schema::Collection;
pub use snapshot_schema::Live;
pub use snapshot_schema::Node;
pub use snapshot_schema::NodeId;
pub use snapshot_schema::PixelBounds;
pub use snapshot_schema::RangeValue;
pub use snapshot_schema::Relation;
pub use snapshot_schema::Role;
pub use snapshot_schema::SNAPSHOT_SCHEMA;
pub use snapshot_schema::SemanticId;
pub use snapshot_schema::States;
pub use snapshot_schema::ToggleState;
