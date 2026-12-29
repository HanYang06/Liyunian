//! semantics_runtime 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 语义树根节点的保留 id（合成 Window；顶层相对 id 的作用域前缀是 `window`）。
pub(crate) const ROOT_ID: &str = "window";

/// 解析后的语义焦点状态：`focused`/`modal` 是全局语义 `NodeId`，`inert` 是 NodeId 列表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SemanticFocusState {
    /// 唯一焦点所在的语义节点。
    pub(crate) focused: Option<NodeId>,
    /// 活动模态作用域对应的语义节点（须是 `Dialog`）。
    pub(crate) modal: Option<NodeId>,
    /// 显式 inert 子树根（按 NodeId）。
    pub(crate) inert: Vec<NodeId>,
}

/// 把 `FocusSnapshot` 的 `FocusId`/`ScopeId` 经运行时映射解析成语义节点身份。
///
/// `node_of_focus` 把焦点身份映射到语义节点（没有语义节点的焦点目标返回 None，跳过）；`node_of_scope` 把模态作用域映射到
/// 其语义组节点。映射由运行时集成层提供（它知道每个节点分配了什么焦点身份）。
pub(crate) fn resolve_focus_state<F, S>(
    snapshot: &FocusSnapshot,
    node_of_focus: F,
    node_of_scope: S,
) -> SemanticFocusState
where
    F: Fn(&FocusId) -> Option<NodeId>,
    S: Fn(&ScopeId) -> Option<NodeId>,
{
    let focused = snapshot.focused.as_ref().and_then(&node_of_focus);
    let modal = snapshot.modal.as_ref().and_then(&node_of_scope);
    let mut inert: Vec<NodeId> = snapshot.inert.iter().filter_map(&node_of_focus).collect();
    inert.sort();
    inert.dedup();
    SemanticFocusState {
        focused,
        modal,
        inert,
    }
}

/// 语义节点的物理像素几何表访问器（由运行时按最终布局回填）。
pub(crate) trait SemanticGeometry {
    /// 语义节点（全局 `NodeId`）的物理像素 bounds；`None` 表示不写 bounds（无几何/被裁掉/屏幕外）。
    fn bounds(&self, node: &NodeId) -> Option<PixelBounds>;
}

/// 可测试的纯表实现：`NodeId -> PixelBounds`。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BoundsTable {
    pub(super) bounds: BTreeMap<NodeId, PixelBounds>,
}

impl BoundsTable {
    /// 空几何表（所有节点不写 bounds）。
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 记录一个节点的物理像素 bounds。
    pub(crate) fn insert(&mut self, node: impl Into<NodeId>, bounds: PixelBounds) {
        self.bounds.insert(node.into(), bounds);
    }

    /// 读取一个节点的 bounds。
    #[must_use]
    pub(crate) fn get(&self, node: &NodeId) -> Option<PixelBounds> {
        self.bounds.get(node).copied()
    }
}

impl SemanticGeometry for BoundsTable {
    fn bounds(&self, node: &NodeId) -> Option<PixelBounds> {
        self.bounds.get(node).copied()
    }
}

/// 节点级额外语义输入（由组件/运行时在已有语义描述之外补充，按全局 `NodeId` 键）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SemanticNodeExtras {
    /// 当前值（文本输入/组合框；`Node::value`）。
    pub(crate) value: Option<String>,
    /// 描述覆盖（运行时状态产生的可读描述，如图像加载失败「无法加载图片」；`Node::description`）。
    pub(crate) description: Option<String>,
    /// 帮助文本（`Node::help`）。
    pub(crate) help: Option<String>,
    /// 集合位置（虚拟列表的容器/项，0 起索引）。
    pub(crate) collection: Option<Collection>,
    /// 数值/范围值（滑块、进度）。
    pub(crate) range: Option<RangeValue>,
    /// 标题级别（仅 `Heading`，1–6）。
    pub(crate) level: Option<u8>,
}

/// 权威构建输入：运行时按挂载结果与最终布局填写。
#[derive(Clone, Debug, Default)]
pub(crate) struct SemanticBuildInput {
    /// 语义根 Window 的可访问名称（通常是窗口标题）；None/空白时不写 name。
    pub(crate) root_name: Option<String>,
    /// 语义根 Window 的描述。
    pub(crate) root_description: Option<String>,
    /// 解析后的焦点/模态/inert 语义状态。
    pub(crate) focus: SemanticFocusState,
    /// 物理像素几何表。
    pub(crate) bounds: BoundsTable,
    /// 每个含语义节点的 `Pressable` 当前的状态机状态（按全局 `NodeId`；缺省为静止新建状态）。
    pub(crate) pressable_states: BTreeMap<NodeId, state_layer::InteractionState>,
    /// 节点级额外语义输入（value/help/collection/range/level）。
    pub(crate) extras: BTreeMap<NodeId, SemanticNodeExtras>,
    /// 不进入语义树的节点（连同子树；如不可见浮层、未选布局方案）；语义 NodeId 列表。
    pub(crate) hidden: BTreeSet<NodeId>,
    /// 按运行时元素身份路径（`/`、`/0`、`/c`、…，与 `runtime::access_key` 同一编码）隐藏的子树根；
    /// 命中自身及其所有后代（`/` 与 `#divider` 段按路径边界匹配）。运行时用它隐藏未选 `Adaptive` 方案等
    /// 尚未分配 `NodeId` 的子树；与 `hidden` 同时生效。
    pub(crate) hidden_origins: BTreeSet<String>,
    /// 实时公告（Toast 等 live region 文本）：每条作为 Window 根下的 `Role::Text` 节点进入语义树
    /// （名称=公告文本、`states.live`=语气；稳定 id `window/live-announcement-{id}`）。由运行时按浮层公告队列消费，
    /// 空/仅空白或 `Live::Off` 的公告跳过。
    pub(crate) announcements: Vec<SemanticAnnouncement>,
    /// Toast 可交互按钮（动作/关闭）：可见且可交互 Toast 的按钮进入语义树为 `Role::Button`（名称=动作标签/
    /// 「关闭通知」，动作 `Invoke`/`Focus`）；稳定 id `window/toast-action-{id}` / `window/toast-close-{id}`。
    pub(crate) toast_buttons: Vec<SemanticToastButton>,
}

/// 一条 Toast 可交互按钮的语义输入（动作或关闭；由运行时按可见 Toast 模型生成）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SemanticToastButton {
    /// Toast 身份（`ToastId` 数值；用于稳定节点 id 与动作派发）。
    pub(crate) id: u64,
    /// true = 动作按钮（`on_action` 消息）；false = 关闭按钮（`on_dismiss`/移除消息）。
    pub(crate) action: bool,
    /// 可访问名称（动作标签或「关闭通知」）。
    pub(crate) name: String,
}

/// 一条待播报的 live region 公告（Toast 公告/状态消息的统一语义输入）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SemanticAnnouncement {
    /// 稳定序号（ToastId 数值；其它来源可由调用方分配确定性 id，用于稳定节点 id）。
    pub(crate) id: u64,
    /// 播报文本（空/仅空白跳过）。
    pub(crate) text: String,
    /// 播报语气（`Polite`/`Assertive`；`Off` 不进入语义树）。
    pub(crate) live: Live,
}

/// 语义命令：与指针/键盘相同的挂载节点命令路径（运行时实现 `SemanticCommandSink` 消费）。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SemanticCommand {
    /// 激活一个 `Pressable`（Invoke/Toggle/Select/Expand/Collapse 共用；禁用/加载由语义层拒绝）。
    Activate {
        /// 目标语义节点。
        node: NodeId,
    },
    /// 请求焦点（`FocusModel::focus`）。
    Focus {
        /// 目标语义节点。
        node: NodeId,
    },
    /// 关闭浮层/对话框（`Dialog`/`Menu`/`ListBox` 的 Dismiss；对应 `DismissReason` 路径）。
    Dismiss {
        /// 目标语义节点。
        node: NodeId,
    },
    /// 设置文本值（`TextInputState::replace_text_with_history` / SetValue 文本）。
    SetValueText {
        /// 目标语义节点。
        node: NodeId,
        /// 新文本。
        value: String,
    },
    /// 设置数值（滑块 SetValue 数值）。
    SetValueNumber {
        /// 目标语义节点。
        node: NodeId,
        /// 新数值（有限）。
        value: f64,
    },
    /// 增加一步（滑块）。
    Increment {
        /// 目标语义节点。
        node: NodeId,
    },
    /// 减少一步（滑块）。
    Decrement {
        /// 目标语义节点。
        node: NodeId,
    },
}

/// 语义命令接收者：运行时实现它，把命令接到与指针/键盘相同的挂载节点逻辑。
pub(crate) trait SemanticCommandSink {
    /// 执行一条命令；返回 `Handled` 表示已接受，`Rejected` 表示业务/能力拒绝（不产生消息或状态变化）。
    fn dispatch(&mut self, command: SemanticCommand) -> ActionOutcome;
}

/// 构建完成的语义树与动作派发索引（不可变，跨帧重建）。
#[derive(Clone, Debug)]
pub(crate) struct SemanticsRuntime {
    pub(super) tree: SemanticTree,
    pub(super) nodes: BTreeMap<NodeId, crate::semantics::NodeSnapshot>,
    /// 元素身份路径 → 语义节点 id（运行时集成按它把焦点/几何/状态映射到语义节点）。
    pub(super) origins: BTreeMap<String, NodeId>,
    /// 反向映射：语义节点 id → 元素身份路径。
    pub(super) node_origins: BTreeMap<NodeId, String>,
}

impl SemanticsRuntime {
    /// 底层不可变语义树（`snapshot()`/`dispatch()` 公共 API 可用）。
    #[must_use]
    pub(crate) fn tree(&self) -> &SemanticTree {
        &self.tree
    }

    /// 当前确定性语义快照（克隆）。
    #[must_use]
    pub(crate) fn snapshot(&self) -> Snapshot {
        self.tree.snapshot()
    }

    /// 按 id 读取快照节点（测试/诊断/桥接用）。
    #[must_use]
    pub(crate) fn node(&self, id: &str) -> Option<&crate::semantics::NodeSnapshot> {
        self.nodes.get(&NodeId::new(id))
    }

    /// 全部元素身份路径 → 语义节点 id 映射（不含空树）。
    #[must_use]
    pub(crate) fn origins(&self) -> &BTreeMap<String, NodeId> {
        &self.origins
    }

    /// 按元素身份路径读取语义节点 id。
    #[must_use]
    pub(crate) fn node_for_origin(&self, origin: &str) -> Option<&NodeId> {
        self.origins.get(origin)
    }

    /// 按语义节点 id 读取其元素身份路径（反向映射）。
    #[must_use]
    pub(crate) fn origin_of(&self, id: &NodeId) -> Option<&str> {
        self.node_origins.get(id).map(String::as_str)
    }

    /// 动作派发入口：语义校验失败（不存在/不可达/禁用/未声明动作/非法值）→ `Rejected`；否则交给 sink。
    pub(crate) fn dispatch_action<S: SemanticCommandSink>(
        &self,
        request: &ActionRequest,
        sink: &mut S,
    ) -> ActionOutcome {
        let mut dispatcher = SemanticDispatcher {
            nodes: &self.nodes,
            sink,
        };
        match self.tree.dispatch(request, &mut dispatcher) {
            Ok(outcome) => outcome,
            Err(_) => ActionOutcome::Rejected,
        }
    }

    /// 带语义错误文本的动作派发（调用方需要区分拒绝原因时使用）；sink 只在语义校验通过后被调用。
    pub(crate) fn dispatch_checked<S: SemanticCommandSink>(
        &self,
        request: &ActionRequest,
        sink: &mut S,
    ) -> Result<ActionOutcome, SemanticError> {
        let mut dispatcher = SemanticDispatcher {
            nodes: &self.nodes,
            sink,
        };
        self.tree.dispatch(request, &mut dispatcher)
    }
}

/// 动作 → 命令的纯映射（不读 sink；供 `perform` 与单元测试直接覆盖全部闭集动作）。
#[must_use]
pub(crate) fn semantic_command(request: &ActionRequest) -> Option<SemanticCommand> {
    let node = request.target.clone();
    match request.action {
        Action::Invoke | Action::Toggle | Action::Select | Action::Expand | Action::Collapse => {
            Some(SemanticCommand::Activate { node })
        }
        Action::Focus => Some(SemanticCommand::Focus { node }),
        Action::Dismiss => Some(SemanticCommand::Dismiss { node }),
        Action::SetValue => match request.value.as_ref() {
            Some(ActionValue::Text(value)) => Some(SemanticCommand::SetValueText {
                node,
                value: value.clone(),
            }),
            Some(ActionValue::Number(value)) => Some(SemanticCommand::SetValueNumber {
                node,
                value: *value,
            }),
            None => None,
        },
        Action::Increment => Some(SemanticCommand::Increment { node }),
        Action::Decrement => Some(SemanticCommand::Decrement { node }),
    }
}

/// 运行时入口：从元素树与构建输入生成语义树 + 动作派发索引。
///
/// 错误都是可读中文 `UiError`（重复 id、关系目标缺失/自指/类型不符、状态或动作与角色不兼容、焦点/模态/inert 映射错误、
/// 语义树校验失败）；不吞诊断。
pub(crate) fn build_semantics<M: Clone + 'static>(
    root: &Element<M>,
    input: &SemanticBuildInput,
) -> Result<SemanticsRuntime, UiError> {
    let root_id = NodeId::new(ROOT_ID);
    if input.hidden.contains(&root_id) {
        let tree = TreeBuilder::new()
            .build()
            .map_err(|error| UiError::new(format!("语义树构建失败：{error}")))?;
        return Ok(SemanticsRuntime {
            tree,
            nodes: BTreeMap::new(),
            origins: BTreeMap::new(),
            node_origins: BTreeMap::new(),
        });
    }
    let mut walker = Walker::<M> {
        input,
        raw: Vec::new(),
        used: BTreeSet::new(),
        auto: BTreeMap::new(),
        origins: BTreeMap::new(),
        node_origins: BTreeMap::new(),
        pending_description: None,
        pending_expanded: None,
        _marker: std::marker::PhantomData,
    };
    walker.used.insert(root_id.clone());
    let root_name = input
        .root_name
        .clone()
        .filter(|name| !name.trim().is_empty());
    let root_description = input
        .root_description
        .clone()
        .filter(|text| !text.trim().is_empty());
    walker.push(RawSemanticNode {
        id: root_id.clone(),
        role: Role::Window,
        parent: None,
        name: root_name,
        description: root_description,
        value: None,
        states: States::default(),
        actions: Vec::new(),
        attrs: SemanticAttrs::default(),
        scope: ROOT_ID.to_owned(),
        extra_controls: Vec::new(),
    });
    walker.walk(root, &root_id, ROOT_ID, "/")?;
    // 实时公告（Toast 等 live region）：Window 根下的 Text 节点，名称=公告文本、states.live=语气；
    // 稳定 id `window/live-announcement-{id}`（与作者显式 id 冲突时追加序号避免重复）。
    for announcement in &input.announcements {
        let text = announcement.text.trim();
        if text.is_empty() || announcement.live == Live::Off {
            continue;
        }
        let mut id = NodeId::new(format!("{ROOT_ID}/live-announcement-{}", announcement.id));
        let mut suffix = 1_u32;
        while walker.used.contains(&id) {
            id = NodeId::new(format!(
                "{ROOT_ID}/live-announcement-{}-{suffix}",
                announcement.id
            ));
            suffix += 1;
        }
        walker.used.insert(id.clone());
        let states = States {
            live: announcement.live,
            ..States::default()
        };
        walker.push(RawSemanticNode {
            id,
            role: Role::Text,
            parent: Some(root_id.clone()),
            name: Some(text.to_owned()),
            description: None,
            value: None,
            states,
            actions: Vec::new(),
            attrs: SemanticAttrs::default(),
            scope: ROOT_ID.to_owned(),
            extra_controls: Vec::new(),
        });
    }
    // Toast 可交互按钮（动作/关闭）：Window 根下的 Button 节点（名称=标签；动作 Invoke/Focus）。
    for button in &input.toast_buttons {
        let name = button.name.trim();
        if name.is_empty() {
            continue;
        }
        let segment = if button.action {
            "toast-action"
        } else {
            "toast-close"
        };
        let mut id = NodeId::new(format!("{ROOT_ID}/{segment}-{}", button.id));
        let mut suffix = 1_u32;
        while walker.used.contains(&id) {
            id = NodeId::new(format!("{ROOT_ID}/{segment}-{}-{suffix}", button.id));
            suffix += 1;
        }
        walker.used.insert(id.clone());
        walker.push(RawSemanticNode {
            id,
            role: Role::Button,
            parent: Some(root_id.clone()),
            name: Some(name.to_owned()),
            description: None,
            value: None,
            states: States::default(),
            actions: vec![Action::Invoke, Action::Focus],
            attrs: SemanticAttrs::default(),
            scope: ROOT_ID.to_owned(),
            extra_controls: Vec::new(),
        });
    }
    let raw = std::mem::take(&mut walker.raw);

    // 1) 关系解析与诊断（目标存在、非自指、类型规则）。
    let roles: BTreeMap<NodeId, Role> = raw
        .iter()
        .map(|node| (node.id.clone(), node.role))
        .collect();
    let mut resolved: Vec<ResolvedRelations> = Vec::with_capacity(raw.len());
    for node in &raw {
        let resolve = |rel: &crate::semantics::SemanticId,
                       field: &str|
         -> Result<NodeId, UiError> {
            let target = NodeId::new(format!("{}/{}", node.scope, rel.as_str()));
            let Some(&target_role) = roles.get(&target) else {
                return Err(UiError::new(format!(
                    "语义关系目标不存在：节点 `{}` 的 {field} 指向 `{target}`（相对 id `{}` 在作用域 `{}` 内未找到）",
                    node.id,
                    rel.as_str(),
                    node.scope
                )));
            };
            if target == node.id {
                return Err(UiError::new(format!(
                    "语义关系不能指向自身：节点 `{}` 的 {field} 指向 `{target}`",
                    node.id
                )));
            }
            let static_text = matches!(target_role, Role::Text | Role::Heading);
            let ok = if field == "controls" {
                !static_text
            } else {
                static_text
            };
            if !ok {
                let expected = if field == "controls" {
                    "非静态文本节点"
                } else {
                    "静态文本节点（Text/Heading）"
                };
                return Err(UiError::new(format!(
                    "语义关系目标类型不符：节点 `{}` 的 {field} 需指向{expected}，而 `{target}` 是 {}",
                    node.id,
                    target_role.as_str()
                )));
            }
            Ok(target)
        };
        let labelled_by = match &node.attrs.labelled_by {
            Some(rel) => Some(resolve(rel, "labelled_by")?),
            None => None,
        };
        let mut described_by = Vec::new();
        for rel in &node.attrs.described_by {
            described_by.push(resolve(rel, "described_by")?);
        }
        let error_message = match &node.attrs.error_message {
            Some(rel) => Some(resolve(rel, "error_message")?),
            None => None,
        };
        let mut controls = Vec::new();
        for rel in &node.attrs.controls {
            controls.push(resolve(rel, "controls")?);
        }
        for target in &node.extra_controls {
            if !controls.contains(target) {
                controls.push(target.clone());
            }
        }
        resolved.push((labelled_by, described_by, error_message, controls));
    }

    // 2) 生成语义节点。
    let mut builder = TreeBuilder::new();
    let mut present: BTreeSet<NodeId> = BTreeSet::new();
    for (node, (labelled_by, described_by, error_message, controls)) in raw.iter().zip(resolved) {
        present.insert(node.id.clone());
        let mut states = node.states.clone();
        states.focused = false;
        if input.focus.modal.as_ref() == Some(&node.id) {
            if node.role != Role::Dialog {
                return Err(UiError::new(format!(
                    "模态语义映射错误：节点 `{}`（{}）不是 dialog，不能承载 FocusSnapshot 的模态作用域",
                    node.id,
                    node.role.as_str()
                )));
            }
            states.modal = true;
        }
        let mut out = Node::new(node.id.clone(), node.role);
        if let Some(parent) = &node.parent {
            out = out.parent(parent.clone());
        }
        // 可访问名称：显式名称优先；文本输入原语不设名称，按可访问名称计算取 `labelled_by` 指向的标签
        // 文本（字段组件把可见标签 Text 标为 `semantic_id("label")` 并让输入指向它）。标签节点已通过
        // 关系类型校验（静态文本）且存在；标签为空时仍按缺名称报可读诊断。
        let derived_name = if matches!(node.role, Role::TextInput | Role::MultilineTextInput) {
            labelled_by.as_ref().and_then(|target| {
                raw.iter()
                    .find(|candidate| &candidate.id == target)
                    .and_then(|candidate| candidate.name.clone())
            })
        } else {
            None
        };
        if let Some(name) = node.name.as_ref().or(derived_name.as_ref()) {
            out = out.name(name.clone());
        }
        if let Some(description) = &node.description {
            out = out.description(description.clone());
        }
        if let Some(value) = &node.value {
            out = out.value(value.clone());
        }
        out = out.states(states);
        for action in &node.actions {
            out = out.action(*action);
        }
        // 语义附着上的集合位置与范围值（组件在 Pressable/FocusScope 上声明）；运行时 extras 可覆盖。
        if let Some(collection) = node.attrs.collection {
            out = out.collection(collection);
        }
        if let Some(range) = node.attrs.range {
            out = out.range(range);
        }
        if let Some(extra) = input.extras.get(&node.id) {
            if let Some(description) = &extra.description {
                out = out.description(description.clone());
            }
            if let Some(value) = &extra.value {
                out = out.value(value.clone());
            }
            if let Some(help) = &extra.help {
                out = out.help(help.clone());
            }
            if let Some(collection) = extra.collection {
                out = out.collection(collection);
            }
            if let Some(range) = extra.range {
                out = out.range(range);
            }
            if let Some(level) = extra.level {
                out = out.level(level);
            }
        }
        if let Some(bounds) = input.bounds.get(&node.id) {
            out = out.bounds(bounds);
        }
        if let Some(target) = labelled_by {
            out = out.labelled_by(target);
        }
        for target in described_by {
            out = out.described_by(target);
        }
        if let Some(target) = error_message {
            out = out.error_message(target);
        }
        for target in controls {
            out = out.controls(target);
        }
        builder = builder.add(out);
    }

    // 3) 焦点与 inert 映射（目标必须存在）。
    if let Some(focused) = &input.focus.focused {
        if !present.contains(focused) {
            return Err(UiError::new(format!(
                "焦点语义映射错误：焦点目标 `{focused}` 不在语义树中"
            )));
        }
        builder = builder.focus(focused.clone());
    }
    for inert in &input.focus.inert {
        if !present.contains(inert) {
            return Err(UiError::new(format!(
                "inert 语义映射错误：inert 目标 `{inert}` 不在语义树中"
            )));
        }
        builder = builder.inert(inert.clone());
    }
    let tree = builder
        .build()
        .map_err(|error| UiError::new(format!("语义树构建失败：{error}")))?;
    let snapshot = tree.snapshot();
    let nodes = snapshot
        .nodes()
        .iter()
        .map(|node| (node.id.clone(), node.clone()))
        .collect();
    Ok(SemanticsRuntime {
        tree,
        nodes,
        origins: walker.origins,
        node_origins: walker.node_origins,
    })
}
