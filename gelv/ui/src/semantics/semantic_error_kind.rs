//! semantics 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 语义树校验或动作分发失败的结构化类别。
///
/// 变体携带定位所需的数据（节点 ID、角色、动作、关系类别、目标等）；[`Display`] 给出
/// 人类可读的中文消息，测试与调用方可用 [`SemanticError::kind`] 做精确断言。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SemanticErrorKind {
    /// 节点 ID 为空或纯空白；`index` 是输入顺序（0 起）。
    EmptyId {
        /// 输入顺序（0 起）。
        index: usize,
        /// 该节点的角色。
        role: Role,
    },
    /// 同一棵树里出现重复的节点 ID。
    DuplicateId {
        /// 重复的 ID。
        id: NodeId,
    },
    /// 节点声明了不存在的父节点。
    DanglingParent {
        /// 声明父节点的节点。
        node: NodeId,
        /// 不存在的父节点 ID。
        parent: NodeId,
    },
    /// 父子指针形成环；`chain` 按行走顺序列出环节点并把起点重复在末尾（例如 `a → b → a`）。
    ParentCycle {
        /// 环上的节点（末尾重复起点）。
        chain: Vec<NodeId>,
    },
    /// 非空树不是恰好一个根节点。
    MultipleRoots {
        /// 找到的全部根节点（输入顺序）。
        roots: Vec<NodeId>,
    },
    /// 角色要求可访问名称，但名称缺失或纯空白。
    MissingName {
        /// 缺少名称的节点。
        node: NodeId,
        /// 节点角色。
        role: Role,
    },
    /// 节点输入里直接设置了 `focused`；焦点只能由树级 focus 指定。
    FocusInInput {
        /// 违规节点。
        node: NodeId,
    },
    /// 只有 Dialog 可以标记模态。
    InvalidModal {
        /// 违规节点。
        node: NodeId,
        /// 节点角色。
        role: Role,
    },
    /// 状态不适用于该角色。
    UnsupportedState {
        /// 违规节点。
        node: NodeId,
        /// 节点角色。
        role: Role,
        /// 状态名（快照字段名，例如 `checked`、`read-only`）。
        state: &'static str,
    },
    /// 动作不在该角色的允许表里。
    UnsupportedAction {
        /// 违规节点。
        node: NodeId,
        /// 节点角色。
        role: Role,
        /// 不允许的动作。
        action: Action,
    },
    /// 标题级别无效：非 Heading 带 level，或 level 不在 1–6。
    InvalidLevel {
        /// 违规节点。
        node: NodeId,
        /// 节点角色。
        role: Role,
        /// 传入的级别。
        level: u8,
    },
    /// bounds 非有限或宽高为负。
    InvalidBounds {
        /// 违规节点。
        node: NodeId,
    },
    /// 集合索引超出总项数（`index >= total`，包括空集合带索引）。
    InvalidCollection {
        /// 违规节点。
        node: NodeId,
        /// 声明的总项数。
        total: usize,
        /// 声明的索引。
        index: Option<usize>,
    },
    /// 数值范围无效：非有限、min > max、value 越界或 step 非正。
    InvalidRange {
        /// 违规节点。
        node: NodeId,
    },
    /// 关系（label/description/error/controls）指向不存在的节点。
    DanglingRelation {
        /// 声明关系的节点。
        node: NodeId,
        /// 关系类别。
        relation: Relation,
        /// 不存在的目标 ID。
        target: NodeId,
    },
    /// 关系指向节点自己。
    SelfRelation {
        /// 声明关系的节点。
        node: NodeId,
        /// 关系类别。
        relation: Relation,
    },
    /// 声明了 error 关联但没有 invalid 状态（错误消息与 invalid 必须同时成立）。
    ErrorWithoutInvalid {
        /// 违规节点。
        node: NodeId,
    },
    /// inert 目标不存在。
    InertTargetNotFound {
        /// 不存在的 inert 根 ID。
        target: NodeId,
    },
    /// 焦点目标不存在。
    FocusTargetNotFound {
        /// 不存在的焦点 ID。
        target: NodeId,
    },
    /// 焦点目标已禁用。
    FocusTargetDisabled {
        /// 焦点目标。
        target: NodeId,
    },
    /// 焦点目标没有声明 focus 动作（不可聚焦）。
    FocusTargetNotFocusable {
        /// 焦点目标。
        target: NodeId,
    },
    /// 焦点目标对辅助技术不可达（inert 子树、后台或活动模态之外）。
    FocusTargetInaccessible {
        /// 焦点目标。
        target: NodeId,
    },
    /// 动作目标不存在。
    ActionTargetNotFound {
        /// 动作目标。
        target: NodeId,
    },
    /// 动作目标对辅助技术不可达（inert 子树、后台或活动模态之外）。
    ActionTargetInaccessible {
        /// 动作目标。
        node: NodeId,
        /// 请求的动作。
        action: Action,
    },
    /// 动作目标已禁用。
    ActionTargetDisabled {
        /// 动作目标。
        node: NodeId,
        /// 请求的动作。
        action: Action,
    },
    /// 节点没有声明该动作。
    ActionNotDeclared {
        /// 动作目标。
        node: NodeId,
        /// 请求的动作。
        action: Action,
    },
    /// 只读节点拒绝 SetValue。
    ActionTargetReadOnly {
        /// 动作目标。
        node: NodeId,
        /// 请求的动作。
        action: Action,
    },
    /// SetValue 缺少值或值类型不匹配（文本框要 Text，滑块要有限数值）。
    InvalidActionValue {
        /// 动作目标。
        node: NodeId,
        /// 请求的动作。
        action: Action,
    },
    /// 非 SetValue 动作不接受附加值。
    UnexpectedActionValue {
        /// 动作目标。
        node: NodeId,
        /// 请求的动作。
        action: Action,
    },
}

/// 语义树校验或动作分发失败；[`kind`](SemanticError::kind) 给出结构化类别，[`Display`] 给出可读消息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticError {
    pub(super) kind: SemanticErrorKind,
}

impl SemanticError {
    /// 由结构化类别构造错误（模块内部使用）。
    pub(super) fn new(kind: SemanticErrorKind) -> Self {
        Self { kind }
    }

    /// 结构化失败类别。
    #[must_use]
    pub fn kind(&self) -> &SemanticErrorKind {
        &self.kind
    }

    /// 人类可读的失败描述（与 `Display` 相同）。
    #[must_use]
    pub fn message(&self) -> String {
        self.to_string()
    }
}

#[allow(clippy::too_many_lines)] // 每个错误类别一条可读消息，集中在一个 match 里便于核对文案。
impl fmt::Display for SemanticError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            SemanticErrorKind::EmptyId { index, role } => {
                write!(
                    formatter,
                    "节点 ID 不能为空或纯空白：输入第 {index} 个节点（角色 {role}）"
                )
            }
            SemanticErrorKind::DuplicateId { id } => {
                write!(
                    formatter,
                    "节点 ID 重复：{id}（同一棵语义树内 ID 必须唯一）"
                )
            }
            SemanticErrorKind::DanglingParent { node, parent } => {
                write!(
                    formatter,
                    "节点 {node} 的父节点 {parent} 不存在（悬空的父引用）"
                )
            }
            SemanticErrorKind::ParentCycle { chain } => {
                let path = chain
                    .iter()
                    .map(NodeId::as_str)
                    .collect::<Vec<_>>()
                    .join(" → ");
                write!(formatter, "节点父子关系形成环：{path}")
            }
            SemanticErrorKind::MultipleRoots { roots } => {
                let list = roots
                    .iter()
                    .map(NodeId::as_str)
                    .collect::<Vec<_>>()
                    .join("、");
                write!(
                    formatter,
                    "语义树需要恰好一个根节点（空树除外），找到多个根：{list}"
                )
            }
            SemanticErrorKind::MissingName { node, role } => {
                write!(
                    formatter,
                    "节点 {node}（{role}）缺少可访问名称：name 不能为空或纯空白"
                )
            }
            SemanticErrorKind::FocusInInput { node } => {
                write!(
                    formatter,
                    "节点 {node} 不能在输入里设置 focused；焦点只用 TreeBuilder::focus 指定（focused 由树级焦点派生）"
                )
            }
            SemanticErrorKind::InvalidModal { node, role } => {
                write!(
                    formatter,
                    "节点 {node}（{role}）标记了 modal；只有 dialog 角色可以是模态"
                )
            }
            SemanticErrorKind::UnsupportedState { node, role, state } => {
                write!(formatter, "节点 {node}（{role}）不支持状态 {state}")
            }
            SemanticErrorKind::UnsupportedAction { node, role, action } => {
                write!(formatter, "节点 {node}（{role}）不支持动作 {action}")
            }
            SemanticErrorKind::InvalidLevel { node, role, level } => {
                write!(
                    formatter,
                    "节点 {node}（{role}）的 level={level} 无效：只有 heading 可以带 1–6 级标题"
                )
            }
            SemanticErrorKind::InvalidBounds { node } => {
                write!(formatter, "节点 {node} 的 bounds 无效：要求有限且宽高非负")
            }
            SemanticErrorKind::InvalidCollection { node, total, index } => {
                let index_text = index.map_or_else(|| "无".to_owned(), |value| value.to_string());
                write!(
                    formatter,
                    "节点 {node} 的集合信息无效：index={index_text} 必须小于 total={total}"
                )
            }
            SemanticErrorKind::InvalidRange { node } => {
                write!(
                    formatter,
                    "节点 {node} 的数值范围无效：要求有限、min ≤ max、value 在范围内且 step > 0"
                )
            }
            SemanticErrorKind::DanglingRelation {
                node,
                relation,
                target,
            } => {
                write!(
                    formatter,
                    "节点 {node} 的 {relation} 关联指向不存在的节点 {target}"
                )
            }
            SemanticErrorKind::SelfRelation { node, relation } => {
                write!(formatter, "节点 {node} 的 {relation} 关联不能指向自己")
            }
            SemanticErrorKind::ErrorWithoutInvalid { node } => {
                write!(
                    formatter,
                    "节点 {node} 有 error 关联但没有 invalid 状态（错误消息与 invalid 必须同时成立）"
                )
            }
            SemanticErrorKind::InertTargetNotFound { target } => {
                write!(formatter, "inert 目标 {target} 不存在")
            }
            SemanticErrorKind::FocusTargetNotFound { target } => {
                write!(formatter, "焦点目标 {target} 不存在")
            }
            SemanticErrorKind::FocusTargetDisabled { target } => {
                write!(formatter, "焦点目标 {target} 已禁用，不能获得焦点")
            }
            SemanticErrorKind::FocusTargetNotFocusable { target } => {
                write!(
                    formatter,
                    "焦点目标 {target} 没有声明 focus 动作（不可聚焦）"
                )
            }
            SemanticErrorKind::FocusTargetInaccessible { target } => {
                write!(
                    formatter,
                    "焦点目标 {target} 对辅助技术不可达（落在 inert 子树、后台或模态之外）"
                )
            }
            SemanticErrorKind::ActionTargetNotFound { target } => {
                write!(formatter, "动作目标 {target} 不存在")
            }
            SemanticErrorKind::ActionTargetInaccessible { node, action } => {
                write!(
                    formatter,
                    "节点 {node}（动作 {action}）对辅助技术不可达（落在 inert 子树、后台或模态之外）"
                )
            }
            SemanticErrorKind::ActionTargetDisabled { node, action } => {
                write!(formatter, "节点 {node} 已禁用，不能执行动作 {action}")
            }
            SemanticErrorKind::ActionNotDeclared { node, action } => {
                write!(formatter, "节点 {node} 没有声明动作 {action}")
            }
            SemanticErrorKind::ActionTargetReadOnly { node, action } => {
                write!(formatter, "节点 {node} 是只读的，不能执行动作 {action}")
            }
            SemanticErrorKind::InvalidActionValue { node, action } => {
                write!(
                    formatter,
                    "节点 {node} 的动作 {action} 缺少值或值类型不匹配（文本框要 text，滑块要有限数值）"
                )
            }
            SemanticErrorKind::UnexpectedActionValue { node, action } => {
                write!(formatter, "节点 {node} 的动作 {action} 不接受附加值")
            }
        }
    }
}

impl std::error::Error for SemanticError {}

/// 语义动作的附加值（SetValue 用）。
#[derive(Clone, Debug, PartialEq)]
pub enum ActionValue {
    /// 文本输入框的新值（纯文本；密码类以后单独设计，不在此泄漏明文）。
    Text(String),
    /// 滑块等数值控件的新值（必须有限）。
    Number(f64),
}

/// 一次语义动作请求：目标节点、动作与可选值。
///
/// 适配层从平台动作（例如 UIA Invoke/Toggle/SetValue）构造它并交给
/// [`SemanticTree::dispatch`]；键盘与指针也走同一个 [`ActionHandler`]。
#[derive(Clone, Debug, PartialEq)]
pub struct ActionRequest {
    /// 目标节点 ID。
    pub target: NodeId,
    /// 请求的动作。
    pub action: Action,
    /// SetValue 的值；其他动作必须为 `None`。
    pub value: Option<ActionValue>,
}

impl ActionRequest {
    /// 构造不带值的请求。
    #[must_use]
    pub fn new(target: impl Into<NodeId>, action: Action) -> Self {
        Self {
            target: target.into(),
            action,
            value: None,
        }
    }

    /// 追加 SetValue 的值。
    #[must_use]
    pub fn with_value(mut self, value: ActionValue) -> Self {
        self.value = Some(value);
        self
    }
}

/// 语义动作处理结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionOutcome {
    /// 处理器接受并执行了请求（状态变化由下一次构建的快照体现）。
    Handled,
    /// 处理器按业务状态拒绝了请求；语义层不替业务做决定。
    Rejected,
}

/// 语义动作的接收者：由组件/宿主实现，必须与键盘、指针共用同一份命令逻辑。
///
/// 闭包 `FnMut(&ActionRequest) -> ActionOutcome` 自动实现本 trait，便于测试与临时桥接。
pub trait ActionHandler {
    /// 执行一个已经由语义树校验的动作；返回是否接受。
    fn perform(&mut self, request: &ActionRequest) -> ActionOutcome;
}

/// 语义树构建器：按逻辑阅读顺序收集节点、唯一焦点与显式 inert 根，构建时校验全部结构。
///
/// `add` 的顺序是父节点内子节点的顺序，也是快照的阅读顺序（前序）；它不是绘制顺序的转录。
#[derive(Clone, Debug, Default)]
pub struct TreeBuilder {
    pub(super) nodes: Vec<Node>,
    pub(super) focus: Option<NodeId>,
    pub(super) inert: Vec<NodeId>,
}

impl TreeBuilder {
    /// 空构建器（空树合法：快照为空、没有根/焦点/模态）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 加入一个节点；顺序是同一父节点内的逻辑阅读顺序。
    #[allow(clippy::should_implement_trait)] // 构建器方法，不是 std::ops::Add：追加节点而不是值相加。
    #[must_use]
    pub fn add(mut self, node: Node) -> Self {
        self.nodes.push(node);
        self
    }

    /// 指定唯一焦点（后一次调用覆盖前一次；焦点节点必须存在、启用、可聚焦且可访问）。
    #[must_use]
    pub fn focus(mut self, id: impl Into<NodeId>) -> Self {
        self.focus = Some(id.into());
        self
    }

    /// 标记一个显式 inert 子树的根（该节点及其子树对辅助技术不可达）；目标必须存在。
    #[must_use]
    pub fn inert(mut self, id: impl Into<NodeId>) -> Self {
        self.inert.push(id.into());
        self
    }

    /// 校验并构建不可变语义树。
    ///
    /// 校验顺序固定：ID 非空且唯一 → 父节点存在且无环 → 单根（空树除外）→ 关系目标存在且非自指
    /// → 节点自身的名称/模态/状态/动作/级别/bounds/集合/范围/错误关联 → inert 目标存在 →
    /// 模态可访问范围与焦点。焦点还要满足：启用、声明 `focus` 动作、可访问。
    ///
    /// # Errors
    ///
    /// 任一校验失败返回 [`SemanticError`]，[`SemanticError::kind`] 给出结构化类别，
    /// [`Display`] 给出带节点 ID/关系/目标的可读消息。
    #[allow(clippy::too_many_lines)] // 校验步骤在模块文档里按固定顺序列出，写成一条直线更易核对。
    pub fn build(self) -> Result<SemanticTree, SemanticError> {
        let nodes = self.nodes;
        let index = index_nodes(&nodes)?;
        let parents = parent_indices(&nodes, &index)?;
        let roots: Vec<usize> = (0..nodes.len()).filter(|&i| parents[i].is_none()).collect();
        if !nodes.is_empty() && roots.len() != 1 {
            return Err(SemanticError::new(SemanticErrorKind::MultipleRoots {
                roots: roots.iter().map(|&i| nodes[i].id.clone()).collect(),
            }));
        }
        // 单根且无环 ⇒ 每个节点都在根的可达子树里，前序遍历覆盖全部节点。
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        for (child, parent) in parents.iter().enumerate() {
            if let Some(parent) = parent {
                children[*parent].push(child);
            }
        }
        let order = roots
            .first()
            .map_or_else(Vec::new, |&root| preorder(root, &children));

        validate_relations(&nodes, &index)?;
        for node in &nodes {
            validate_node(node)?;
        }

        // 显式 inert 根（去重；缺失的目标按 inert 调用顺序报错）。
        let mut inert = HashSet::new();
        for target in &self.inert {
            let Some(&position) = index.get(target) else {
                return Err(SemanticError::new(SemanticErrorKind::InertTargetNotFound {
                    target: target.clone(),
                }));
            };
            inert.insert(position);
        }

        // 活动模态 = 前序遍历里最后一个 modal 节点（后打开的兄弟或更深的嵌套模态胜出）。
        let modal = order
            .iter()
            .rev()
            .copied()
            .find(|&position| nodes[position].states.modal);
        // 可访问范围：有活动模态时只有它的祖先链与子树可访问；显式 inert 再隐藏对应子树。
        let mut accessible = vec![true; nodes.len()];
        if let Some(modal_position) = modal {
            let mut ancestors = HashSet::new();
            let mut current = Some(modal_position);
            while let Some(position) = current {
                ancestors.insert(position);
                current = parents[position];
            }
            for &position in &order {
                let within = chain_contains(&parents, position, modal_position);
                accessible[position] = within || ancestors.contains(&position);
            }
        }
        for (position, slot) in accessible.iter_mut().enumerate() {
            let mut current = Some(position);
            while let Some(ancestor) = current {
                if inert.contains(&ancestor) {
                    *slot = false;
                    break;
                }
                current = parents[ancestor];
            }
        }

        // 焦点校验：存在 → 启用 → 声明 focus 动作 → 可访问。
        let focus_position = match &self.focus {
            Some(target) => Some(*index.get(target).ok_or_else(|| {
                SemanticError::new(SemanticErrorKind::FocusTargetNotFound {
                    target: target.clone(),
                })
            })?),
            None => None,
        };
        if let Some(position) = focus_position {
            let node = &nodes[position];
            if node.states.disabled {
                return Err(SemanticError::new(SemanticErrorKind::FocusTargetDisabled {
                    target: node.id.clone(),
                }));
            }
            if !node.actions.contains(&Action::Focus) {
                return Err(SemanticError::new(
                    SemanticErrorKind::FocusTargetNotFocusable {
                        target: node.id.clone(),
                    },
                ));
            }
            if !accessible[position] {
                return Err(SemanticError::new(
                    SemanticErrorKind::FocusTargetInaccessible {
                        target: node.id.clone(),
                    },
                ));
            }
        }

        // 快照节点按前序（逻辑阅读顺序）排列；动作按闭集声明顺序排序去重；focused 由树级焦点派生。
        let mut snapshot_nodes = Vec::with_capacity(nodes.len());
        for &position in &order {
            let node = &nodes[position];
            let mut states = node.states.clone();
            states.focused = focus_position == Some(position);
            let mut actions = node.actions.clone();
            actions.sort_unstable();
            actions.dedup();
            snapshot_nodes.push(NodeSnapshot {
                id: node.id.clone(),
                role: node.role,
                parent: parents[position].map(|parent| nodes[parent].id.clone()),
                name: node.name.clone(),
                description: node.description.clone(),
                help: node.help.clone(),
                value: node.value.clone(),
                states,
                actions,
                bounds: node.bounds,
                collection: node.collection,
                range: node.range,
                level: node.level,
                labelled_by: node.labelled_by.clone(),
                described_by: node.described_by.clone(),
                error_message: node.error_message.clone(),
                controls: node.controls.clone(),
                children: children[position]
                    .iter()
                    .map(|&child| nodes[child].id.clone())
                    .collect(),
                accessible: accessible[position],
            });
        }
        let snapshot = Snapshot {
            root: roots.first().map(|&root| nodes[root].id.clone()),
            focus: self.focus,
            modal: modal.map(|position| nodes[position].id.clone()),
            nodes: snapshot_nodes,
        };
        let lookup = snapshot
            .nodes
            .iter()
            .enumerate()
            .map(|(position, node)| (node.id.clone(), position))
            .collect();
        Ok(SemanticTree { snapshot, lookup })
    }
}

/// 通过校验的不可变语义树：导出快照并分发语义动作。
#[derive(Clone, Debug)]
pub struct SemanticTree {
    pub(super) snapshot: Snapshot,
    pub(super) lookup: HashMap<NodeId, usize>,
}

impl SemanticTree {
    /// 当前语义快照（确定性导出；克隆成本与节点数线性）。
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.clone()
    }

    /// 校验并分发一个语义动作请求。
    ///
    /// 校验顺序：目标存在 → 可访问（inert/模态范围）→ 未禁用 → 已声明该动作 → 只读节点拒绝
    /// SetValue → SetValue 的值类型与角色匹配、其他动作不接受附加值。全部通过后调用
    /// [`ActionHandler::perform`] 并原样返回其 [`ActionOutcome`]；校验失败时处理器不会被调用。
    ///
    /// # Errors
    ///
    /// 目标不存在、不可达、禁用、未声明动作、只读、值不匹配时返回 [`SemanticError`]。
    pub fn dispatch(
        &self,
        request: &ActionRequest,
        handler: &mut impl ActionHandler,
    ) -> Result<ActionOutcome, SemanticError> {
        let Some(&position) = self.lookup.get(&request.target) else {
            return Err(SemanticError::new(
                SemanticErrorKind::ActionTargetNotFound {
                    target: request.target.clone(),
                },
            ));
        };
        let node = &self.snapshot.nodes[position];
        let action = request.action;
        if !node.accessible {
            return Err(SemanticError::new(
                SemanticErrorKind::ActionTargetInaccessible {
                    node: node.id.clone(),
                    action,
                },
            ));
        }
        if node.states.disabled {
            return Err(SemanticError::new(
                SemanticErrorKind::ActionTargetDisabled {
                    node: node.id.clone(),
                    action,
                },
            ));
        }
        if !node.actions.contains(&action) {
            return Err(SemanticError::new(SemanticErrorKind::ActionNotDeclared {
                node: node.id.clone(),
                action,
            }));
        }
        if action == Action::SetValue && node.states.read_only {
            return Err(SemanticError::new(
                SemanticErrorKind::ActionTargetReadOnly {
                    node: node.id.clone(),
                    action,
                },
            ));
        }
        match action {
            Action::SetValue => {
                let valid = match node.role {
                    Role::TextInput | Role::MultilineTextInput => {
                        matches!(request.value.as_ref(), Some(ActionValue::Text(_)))
                    }
                    Role::Slider => matches!(
                        request.value.as_ref(),
                        Some(ActionValue::Number(value)) if value.is_finite()
                    ),
                    _ => false,
                };
                if !valid {
                    return Err(SemanticError::new(SemanticErrorKind::InvalidActionValue {
                        node: node.id.clone(),
                        action,
                    }));
                }
            }
            _ => {
                if request.value.is_some() {
                    return Err(SemanticError::new(
                        SemanticErrorKind::UnexpectedActionValue {
                            node: node.id.clone(),
                            action,
                        },
                    ));
                }
            }
        }
        Ok(handler.perform(request))
    }
}

/// 语义树快照：一份确定性的导出结构，供语义树快照测试与 UIA/AccessKit 桥消费。
///
/// [`nodes`](Self::nodes) 按前序遍历（逻辑阅读顺序）排列；[`accessible`](NodeSnapshot::accessible)
/// 为 `false` 的节点（inert 子树、模态后台）仍出现在结构快照里并保留结构字段，但平台桥与
/// [`accessible_nodes`](Self::accessible_nodes) 不暴露它们。
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub(super) root: Option<NodeId>,
    pub(super) focus: Option<NodeId>,
    pub(super) modal: Option<NodeId>,
    pub(super) nodes: Vec<NodeSnapshot>,
}

impl Snapshot {
    /// 根节点 ID；空树为 `None`。
    #[must_use]
    pub fn root(&self) -> Option<&NodeId> {
        self.root.as_ref()
    }

    /// 当前焦点节点 ID。
    #[must_use]
    pub fn focus(&self) -> Option<&NodeId> {
        self.focus.as_ref()
    }

    /// 活动模态根（前序遍历里最后一个 modal 节点）；没有模态为 `None`。
    #[must_use]
    pub fn modal(&self) -> Option<&NodeId> {
        self.modal.as_ref()
    }

    /// 全部节点（前序；含不可访问节点）。
    #[must_use]
    pub fn nodes(&self) -> &[NodeSnapshot] {
        &self.nodes
    }

    /// 按 ID 找节点（线性查找；快照通常很小）。
    #[must_use]
    pub fn node(&self, id: &str) -> Option<&NodeSnapshot> {
        self.nodes.iter().find(|node| node.id.as_str() == id)
    }

    /// 只包含对辅助技术可达的节点（按前序）；桥接层据此建立可见的语义子树。
    pub fn accessible_nodes(&self) -> impl Iterator<Item = &NodeSnapshot> + '_ {
        self.nodes.iter().filter(|node| node.accessible)
    }

    /// JSON 值形式（字段内容是 v1 契约；对象键序由 serde_json 的 Map 实现决定，不用于逐字节比较）。
    #[must_use]
    pub fn to_json_value(&self) -> JsonValue {
        self.to_json_tree().to_value()
    }

    /// 固定字段顺序的 JSON 文本（缩进 2 空格，末尾无换行）。
    ///
    /// 文本由本模块的私有写入器生成，不依赖 serde_json Map 的实现顺序（BTreeMap/IndexMap 随
    /// feature 统一变化）；同一棵树在任何构建组合下逐字节一致，适合快照对比与失败产物。
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut out = String::new();
        self.to_json_tree().write(&mut out, 0);
        out
    }

    /// 构建有字段顺序的 JSON 中间表示。
    pub(super) fn to_json_tree(&self) -> Json {
        let nodes = self.nodes.iter().map(NodeSnapshot::to_json_tree).collect();
        Json::Object(vec![
            ("schema", Json::Text(SNAPSHOT_SCHEMA.to_owned())),
            ("root", optional_id(self.root.as_ref())),
            ("focus", optional_id(self.focus.as_ref())),
            ("modal", optional_id(self.modal.as_ref())),
            ("nodes", Json::Array(nodes)),
        ])
    }
}

/// 快照里的一个节点。字段与 v1 JSON 契约一一对应；[`Display`] 消息与错误用 [`NodeId`]。
#[derive(Clone, Debug, PartialEq)]
pub struct NodeSnapshot {
    /// 稳定 ID。
    pub id: NodeId,
    /// 角色。
    pub role: Role,
    /// 父节点 ID；根为 `None`。
    pub parent: Option<NodeId>,
    /// 可访问名称。
    pub name: Option<String>,
    /// 补充描述。
    pub description: Option<String>,
    /// 帮助文本。
    pub help: Option<String>,
    /// 当前值（文本输入/组合框）。
    pub value: Option<String>,
    /// 状态集合（含由树级焦点派生的 `focused`）。
    pub states: States,
    /// 已声明的动作（按 [`Action::ALL`] 的声明顺序排序去重）。
    pub actions: Vec<Action>,
    /// 物理像素 bounds。
    pub bounds: Option<PixelBounds>,
    /// 集合位置（总数与 0 起索引）。
    pub collection: Option<Collection>,
    /// 数值/范围值。
    pub range: Option<RangeValue>,
    /// 标题级别（1–6；仅 Heading）。
    pub level: Option<u8>,
    /// 标签节点关联。
    pub labelled_by: Option<NodeId>,
    /// 描述/帮助节点关联（保持声明顺序）。
    pub described_by: Vec<NodeId>,
    /// 错误消息节点关联。
    pub error_message: Option<NodeId>,
    /// 被控制/弹出的节点关联（保持声明顺序）。
    pub controls: Vec<NodeId>,
    /// 逻辑子节点（结构全集，按加入顺序；桥接层需按 `accessible` 过滤）。
    pub children: Vec<NodeId>,
    /// 当前是否对辅助技术可达（不在 inert 子树、在活动模态的祖先链或子树内）。
    pub accessible: bool,
}
