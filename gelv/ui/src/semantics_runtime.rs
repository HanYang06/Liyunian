//! 无障碍语义树的运行时构建与动作派发（crate 私有、平台无关）。
//!
//! 设计依据：component-runtime.md §6.5（语义树与 UIA）、§6.6（语义 id、作用域与关系）、
//! accessibility.md 与 [2026-12-27-uia.md](../../../docs/notes/2026-12-27/2026-12-27-uia.md)。本模块只做三件事：
//! 1) 从已挂载 `Element<M>` 树按逻辑阅读顺序构建 `semantics::Node` 并经 `TreeBuilder` 校验为 `SemanticTree`；
//! 2) 把 `semantics::ActionHandler` 派发成与指针/键盘相同的命令（`SemanticCommand` + `SemanticCommandSink`）；
//! 3) 产出确定性 `Snapshot`，供 `adapter::a11y` 映射到 AccessKit 节点与测试断言。
//!
//! # 作用域与 id 规则
//!
//! - 语义树根是合成的 Window 节点，id 固定为 `window`；顶层节点的声明作用域前缀也是 `window`：
//!   相对 id `save` 的全局 `NodeId` 是 `window/save`；根 window 的 `name` 来自运行时窗口标题。
//! - 带 `semantic_scope` 的节点成为作用域根：它自己的 id 是 `前缀/相对id`（没有显式 id 时自动生成），其后代的相对 id 以它的全局 id 为前缀；
//!   作用域节点的关系在当前（外层）作用域解析，后代的相对 id 在最近作用域内解析。
//! - 没有显式 `semantic_id` 的语义节点按角色自动生成段：`{role-kebab}-{n}`（n 是同一作用域内该角色的出现序号，1 起；跳过已占用的 id）。
//!   自动 id 与显式 id 共用同一命名空间；同一作用域内显式 id 重复是挂载期诊断。
//! - 关系目标只在声明者的最近作用域内解析（不跨作用域向上找）；目标不存在、自指、类型不符（labelled_by/described_by/error_message
//!   须指向 `Text`/`Heading` 静态文本；`controls` 须指向非静态文本节点）与 `error_message` 缺 `invalid` 都是可读中文 `UiError`。
//!
//! # 节点类别到语义
//!
//! - `Pressable`（有 `role`）：按 `interaction::InteractiveSemantics` 建节点（role/name/description/states/actions），内容是展示子树、
//!   不继续产生子语义节点（原子）；未设 `role` 时沿内容继续遍历（有语义标记时先合成 `Group` 节点）。
//! - `FocusScope`（有 `role`）：按 `ScopeSemantics` 建组节点并遍历内容为子节点；未设 `role` 时透明（有语义标记时合成 `Group`）；`trap(true)` 仅允许 `Dialog`。
//! - `Text`：`TextRole::Heading` → `Role::Heading`，其余 `Role::Text`，name 是文本内容；空/仅空白文本不建节点（装饰或未成形内容）。
//! - 其余元素（layout/Box/未知容器）：自身不建节点，按子元素顺序透传；带任意语义标记（id/scope/关系/live）时合成 `Role::Group` 节点，
//!   承载语义 id、作用域根与关系（例如在布局容器上声明 `.semantic_id("field").semantic_scope()`）。
//! - 文本输入原语（`TextInputNode`）：单行 `TextInput`/多行 `MultilineTextInput`，状态取节点属性（只读/禁用/无效/必填），
//!   动作 `SetValue` 与 `Focus`；名称/说明/错误关系来自语义附着（字段组件），当前值由运行时经 `SemanticNodeExtras::value` 提供。
//! - 运行时经 `SemanticNodeExtras`（value/help/collection/range/level）与 `hidden`/`focus` 输入为节点补充语义信息（例如滚动范围、图像失败描述与集合索引）。
//!
//! # 焦点、模态、inert 与可见性
//!
//! - `SemanticFocusState` 是解析后的语义节点身份：`focused`/`modal` 是全局 `NodeId`，`inert` 是 NodeId 列表；
//!   `resolve_focus_state` 把 `FocusSnapshot` 的 `FocusId`/`ScopeId` 经运行时映射（`FocusId -> NodeId`、`ScopeId -> NodeId`）解析过来。
//! - `focused` → `TreeBuilder::focus`（唯一焦点；节点须启用、声明 Focus 动作且可达，否则报语义映射 `UiError`）；`modal` → 对应 `Dialog` 节点的
//!   `states.modal = true`（非 Dialog 报错）；`inert` → `TreeBuilder::inert`（目标须存在）；`hidden` 里的节点连同子树不进入语义树（不可见浮层/未选方案）。
//! - `TreeBuilder` 计算 `accessible`（模态范围与 inert 子树不可达）；`SemanticsRuntime::dispatch_action` 对不可达/禁用/未声明动作一律 `Rejected`。
//!
//! # 几何与 bounds
//!
//! `SemanticGeometry` 由运行时按最终布局回填：`bounds(&NodeId) -> Option<PixelBounds>`（物理像素）。
//! 本模块提供 `BoundsTable`（`NodeId -> PixelBounds` 的纯表）；`None` 表示该节点没有几何（例如被完全裁剪/屏幕外/尚未布局），
//! 对应语义节点不写 `bounds` 但仍留在语义树里（inert/不可见才隐藏）。完全屏幕外或被父级裁剪到零面积的节点由运行时决定不填 bounds（记录在 README）。
//!
//! # 动作派发（`SemanticCommandSink`）
//!
//! 运行时实现 `SemanticCommandSink::dispatch(SemanticCommand) -> ActionOutcome`，把命令接到与指针/键盘相同的挂载节点路径：
//! - `Activate { node }`（Invoke/Toggle/Select/Expand/Collapse）→ 对应 `PressableNode::activate()`（消息走 `MessageSender`，disabled/loading 已在语义层拒绝）；
//! - `Focus { node }` → `FocusModel::focus(FocusId, cause)`；`Dismiss { node }` → 浮层 `request_dismiss_for_scope(DismissReason)`；
//! - `SetValueText`/`SetValueNumber` → 文本输入 `TextInputState::replace_text_with_history` / 滑块数值；`Increment`/`Decrement` → 滑块步进。
//!
//! `SemanticsRuntime::dispatch_action` 先经 `SemanticTree::dispatch` 做存在/可达/禁用/动作/值校验，再交给 `SemanticDispatcher`
//! （同样复核可达/禁用/动作/只读），最后调用 sink；sink 返回 `ActionOutcome::Rejected` 时原样返回。不存在/非法请求在语义层被拒绝为 `Rejected`。
//! 语义 `SetValueText` 已由运行时接到文本输入；`SetValueNumber`/`Increment`/`Decrement` 在 v0 没有滑块组件消费者，sink 返回 `Rejected` 且无副作用。文本输入、Image、图标与浮层节点的语义接入由运行时接入（见 `runtime_semantics`）。

#![allow(clippy::too_many_lines, clippy::module_name_repetitions)]
#![allow(dead_code)] // 保留给测试与运行时的 crate 内接口；部分 helper 仅测试使用。

use std::collections::{BTreeMap, BTreeSet};

use crate::element::Element;
use crate::error::UiError;
use crate::focus::{FocusId, FocusSnapshot, ScopeId};
use crate::interaction::{FocusScopeNode, PressableNode, SemanticAttrs, semantic_attrs_of};
use crate::semantics::{
    Action, ActionHandler, ActionOutcome, ActionRequest, ActionValue, Collection, Live, Node,
    NodeId, PixelBounds, RangeValue, Role, SemanticError, SemanticTree, Snapshot, States,
    TreeBuilder,
};
use crate::state as state_layer;
use crate::text_input::TextInputNode;
use crate::typography::TextRole;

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
    bounds: BTreeMap<NodeId, PixelBounds>,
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
    tree: SemanticTree,
    nodes: BTreeMap<NodeId, crate::semantics::NodeSnapshot>,
    /// 元素身份路径 → 语义节点 id（运行时集成按它把焦点/几何/状态映射到语义节点）。
    origins: BTreeMap<String, NodeId>,
    /// 反向映射：语义节点 id → 元素身份路径。
    node_origins: BTreeMap<NodeId, String>,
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

/// `ActionHandler` 实现：复核可达/禁用/动作/只读后映射为命令并交给 sink。
struct SemanticDispatcher<'a, S: SemanticCommandSink> {
    nodes: &'a BTreeMap<NodeId, crate::semantics::NodeSnapshot>,
    sink: &'a mut S,
}

impl<S: SemanticCommandSink> ActionHandler for SemanticDispatcher<'_, S> {
    fn perform(&mut self, request: &ActionRequest) -> ActionOutcome {
        let Some(node) = self.nodes.get(&request.target) else {
            return ActionOutcome::Rejected;
        };
        if !node.accessible || node.states.disabled || !node.actions.contains(&request.action) {
            return ActionOutcome::Rejected;
        }
        if request.action == Action::SetValue && node.states.read_only {
            return ActionOutcome::Rejected;
        }
        let Some(command) = semantic_command(request) else {
            return ActionOutcome::Rejected;
        };
        self.sink.dispatch(command)
    }
}

/// 语义标记是否为空（决定无固有语义的容器是否合成 `Group`）。
fn has_semantic_marks(attrs: &SemanticAttrs) -> bool {
    attrs.id.is_some()
        || attrs.scope
        || attrs.labelled_by.is_some()
        || !attrs.described_by.is_empty()
        || attrs.error_message.is_some()
        || !attrs.controls.is_empty()
        || attrs.live.is_some()
}

/// 子元素的元素身份路径（与运行时 `access_key` 的 `LowerStep::Child` 编码一致）。
fn child_origin(parent: &str, index: usize) -> String {
    if parent == "/" {
        format!("/{index}")
    } else {
        format!("{parent}/{index}")
    }
}

/// `Pressable`/`FocusScope` 内容槽的身份路径（`LowerStep::Content`）。
fn content_origin(parent: &str) -> String {
    if parent == "/" {
        "/c".to_owned()
    } else {
        format!("{parent}/c")
    }
}

/// 元素身份路径是否等于或位于 `root` 子树内（按 `/` 与 `#` 段边界，避免 `/1` 误配 `/10`）。
fn origin_within(path: &str, root: &str) -> bool {
    if root == "/" {
        return true;
    }
    if path == root {
        return true;
    }
    path.strip_prefix(root)
        .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('#'))
}

/// 应用合并后的 `live` 到状态集合。
fn states_with_live(attrs: &SemanticAttrs, mut states: States) -> States {
    if let Some(live) = attrs.live {
        states.live = live;
    }
    states
}

/// 解析后的关系目标（labelled_by、described_by、error_message、controls）。
type ResolvedRelations = (Option<NodeId>, Vec<NodeId>, Option<NodeId>, Vec<NodeId>);

/// 构建期原始节点（关系解析与 `Node` 生成前的中间形态）。
struct RawSemanticNode {
    id: NodeId,
    role: Role,
    parent: Option<NodeId>,
    name: Option<String>,
    description: Option<String>,
    states: States,
    /// 节点当前值文本（组合框等；由 Pressable 语义提供）。
    value: Option<String>,
    actions: Vec<Action>,
    attrs: SemanticAttrs,
    scope: String,
    /// 由语义构建层自动附加的 controls 目标（浮层触发者 → 内容根；已是全局 NodeId，不再走相对 id 解析）。
    extra_controls: Vec<NodeId>,
}

/// 遍历期构建器状态。
struct Walker<'a, M: Clone + 'static> {
    input: &'a SemanticBuildInput,
    raw: Vec<RawSemanticNode>,
    used: BTreeSet<NodeId>,
    auto: BTreeMap<String, usize>,
    /// 元素身份路径 → 语义节点 id（与运行时 `access_key` 同一编码）。
    origins: BTreeMap<String, NodeId>,
    /// 反向映射：语义节点 id → 元素身份路径。
    node_origins: BTreeMap<NodeId, String>,
    /// 下一个语义节点要附着的描述（Tooltip 文本 → 触发者 description；由触发者子树的首个语义节点消费）。
    pending_description: Option<String>,
    /// 下一个语义节点要注入的浮层触发者展开状态（`Popup` 的 `open` → 触发者子树内首个支持 expanded 的节点）。
    pending_expanded: Option<bool>,
    _marker: std::marker::PhantomData<M>,
}

#[allow(clippy::unused_self)]
impl<M: Clone + 'static> Walker<'_, M> {
    fn push(&mut self, node: RawSemanticNode) {
        self.raw.push(node);
    }

    /// 记录一个已分配语义节点的元素身份路径。
    fn record_origin(&mut self, path: &str, id: &NodeId) {
        self.origins.insert(path.to_owned(), id.clone());
        self.node_origins.insert(id.clone(), path.to_owned());
    }

    /// 元素身份路径是否落在 `hidden_origins` 的某个隐藏子树根之下（含自身）。
    fn origin_hidden(&self, path: &str) -> bool {
        self.input
            .hidden_origins
            .iter()
            .any(|root| origin_within(path, root))
    }

    /// 取出（并清除）Tooltip 待附着描述，与节点已有描述合并（已有描述在前，以 `；` 分隔）。
    fn take_description(&mut self, existing: Option<String>) -> Option<String> {
        let Some(tooltip) = self.pending_description.take() else {
            return existing;
        };
        match existing.filter(|text| !text.trim().is_empty()) {
            Some(description) => Some(format!("{description}；{tooltip}")),
            None => Some(tooltip),
        }
    }

    /// 分配全局语义 `NodeId`：显式 `semantic_id` 或按角色自动段；重复 id 是可读诊断。
    fn alloc_id(
        &mut self,
        attrs: &SemanticAttrs,
        scope: &str,
        role: Role,
    ) -> Result<NodeId, UiError> {
        if let Some(explicit) = &attrs.id {
            let segment = explicit.as_str();
            let global = format!("{scope}/{segment}");
            let id = NodeId::new(global);
            if self.used.contains(&id) {
                return Err(UiError::new(format!(
                    "语义节点 id 重复：`{id}`（作用域 `{scope}` 内相对 id `{segment}` 必须唯一）"
                )));
            }
            self.used.insert(id.clone());
            return Ok(id);
        }
        let base = role.as_str();
        let key = format!("{scope}|{base}");
        loop {
            let slot = self.auto.entry(key.clone()).or_insert(0);
            *slot += 1;
            let id = NodeId::new(format!("{scope}/{base}-{slot}"));
            if !self.used.contains(&id) {
                self.used.insert(id.clone());
                return Ok(id);
            }
        }
    }

    /// 检查角色的状态兼容性（与 `semantics` 的校验表一致，先给可读诊断）。
    fn check_states(&self, id: &NodeId, role: Role, states: &States) -> Result<(), UiError> {
        let bad = if states.checked.is_some()
            && !matches!(role, Role::CheckBox | Role::RadioButton | Role::Switch)
        {
            Some("checked")
        } else if states.pressed.is_some() && role != Role::Button {
            Some("pressed")
        } else if states.selected.is_some()
            && !matches!(role, Role::ListItem | Role::ListBoxOption | Role::Tab)
        {
            Some("selected")
        } else if states.expanded.is_some()
            && !matches!(
                role,
                Role::ComboBox | Role::Button | Role::Menu | Role::ListBox
            )
        {
            Some("expanded")
        } else if states.read_only
            && !matches!(
                role,
                Role::TextInput | Role::MultilineTextInput | Role::ComboBox
            )
        {
            Some("read_only")
        } else if states.multiselectable && !matches!(role, Role::List | Role::ListBox) {
            Some("multiselectable")
        } else {
            None
        };
        if let Some(state) = bad {
            return Err(UiError::new(format!(
                "语义状态与角色不兼容：节点 `{id}`（{}）不支持状态 {state}",
                role.as_str()
            )));
        }
        if states.modal && role != Role::Dialog {
            return Err(UiError::new(format!(
                "语义状态与角色不兼容：节点 `{id}`（{}）只有 dialog 角色可以是模态（modal）",
                role.as_str()
            )));
        }
        Ok(())
    }

    /// 检查动作闭集与角色的兼容性（先给可读诊断，避免落到语义树的英文错误）。
    fn check_actions(&self, id: &NodeId, role: Role, actions: &[Action]) -> Result<(), UiError> {
        for action in actions {
            if !role.allows(*action) {
                return Err(UiError::new(format!(
                    "语义动作与角色不兼容：节点 `{id}`（{}）不允许动作 {}",
                    role.as_str(),
                    action.as_str()
                )));
            }
        }
        Ok(())
    }

    /// 检查 `error_message` 与 `invalid` 必须同时成立（可读诊断，早于语义树校验）。
    fn check_error_state(
        &self,
        id: &NodeId,
        attrs: &SemanticAttrs,
        states: &States,
    ) -> Result<(), UiError> {
        if attrs.error_message.is_some() && !states.invalid {
            return Err(UiError::new(format!(
                "语义关系 error_message 要求节点 `{id}` 的 invalid 状态为 true（错误消息与 invalid 必须同时成立）"
            )));
        }
        Ok(())
    }

    /// 遍历一个元素：先合并其语义附着（含包装链），再按节点类别处理。
    fn walk(
        &mut self,
        element: &Element<M>,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        if self.origin_hidden(path) {
            return Ok(());
        }
        let attrs = semantic_attrs_of(element);
        self.walk_target(element, parent, scope, attrs, path)
    }

    fn walk_target(
        &mut self,
        element: &Element<M>,
        parent: &NodeId,
        scope: &str,
        attrs: SemanticAttrs,
        path: &str,
    ) -> Result<(), UiError> {
        if element.node().kind() == "semantic" {
            if let Some(inner) = element.node().children().first() {
                return self.walk_target(inner, parent, scope, attrs, path);
            }
            return Ok(());
        }
        if let Some(text) = element.as_text() {
            return self.emit_text(text, &attrs, parent, scope, path);
        }
        match element.node().kind() {
            "pressable" => self.emit_pressable(element, &attrs, parent, scope, path),
            "focus_scope" => self.emit_focus_scope(element, &attrs, parent, scope, path),
            "split" => self.emit_split(element, &attrs, parent, scope, path),
            // 虚拟列表：节点自身不建语义节点（外层 FocusScope 是 List 节点）；只遍历本帧实现项，项的身份路径
            // 为 `{path}/@{id}`（与运行时交互目标/几何一致）；未实现项不建节点但计入集合总数（Collection extras）。
            "virtual_list" => {
                let Some(ops) = element.node().as_virtual_list() else {
                    return Err(UiError::new("语义构建内部错误：virtual_list 节点无法读取"));
                };
                // 虚拟列表自带滚动区域：在列表项之上建 ScrollView 节点（与运行时 ScrollMount/滚动范围对齐），
                // 实现项作为其子节点（身份路径 `{path}/@{id}`，与 lowering 的 ItemId 段一致）。
                let Some(scroll_id) = self.push_scroll_node(&attrs, parent, scope, path)? else {
                    return Ok(());
                };
                for (_, item_id, item) in ops.cached_items() {
                    self.walk(&item, &scroll_id, scope, &format!("{path}/@{item_id}"))?;
                }
                Ok(())
            }
            "image" => self.emit_image(element, &attrs, parent, scope, path),
            "icon-glyph" => self.emit_icon(element, &attrs, parent, scope, path),
            "popup" => self.emit_popup(element, &attrs, parent, scope, path),
            "tooltip" => self.emit_tooltip(element, &attrs, parent, scope, path),
            "modal" => self.emit_modal(element, &attrs, parent, scope, path),
            "text-input" => self.emit_text_input(element, &attrs, parent, scope, path),
            "scroll" => self.emit_scroll(element, &attrs, parent, scope, path),
            _ => {
                if has_semantic_marks(&attrs) {
                    self.emit_group(element, &attrs, parent, scope, path, false)
                } else {
                    for (index, child) in element.node().children().iter().enumerate() {
                        self.walk(child, parent, scope, &child_origin(path, index))?;
                    }
                    Ok(())
                }
            }
        }
    }

    /// 无固有语义但有语义标记的容器：合成 `Group` 节点作为 id/作用域/关系宿主。
    /// `content_slot` 为真表示子项来自 `Pressable`/`FocusScope` 的内容槽（身份段是 `/c` 而非 `/{index}`）。
    #[allow(clippy::too_many_arguments)]
    fn emit_group(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
        content_slot: bool,
    ) -> Result<(), UiError> {
        let id = self.alloc_id(attrs, scope, Role::Group)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let states = states_with_live(attrs, States::default());
        self.check_error_state(&id, attrs, &states)?;
        let description = self.take_description(None);
        let child_scope = if attrs.scope {
            id.as_str().to_owned()
        } else {
            scope.to_owned()
        };
        self.push(RawSemanticNode {
            id: id.clone(),
            role: Role::Group,
            parent: Some(parent.clone()),
            name: None,
            description,
            value: None,
            states,
            actions: Vec::new(),
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        for (index, child) in element.node().children().iter().enumerate() {
            let child_path = if content_slot {
                content_origin(path)
            } else {
                child_origin(path, index)
            };
            self.walk(child, &id, &child_scope, &child_path)?;
        }
        Ok(())
    }

    fn emit_text(
        &mut self,
        text: &crate::typography::Text,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let content = text.content();
        if content.trim().is_empty() {
            return Ok(());
        }
        let role = if text.role() == TextRole::Heading {
            Role::Heading
        } else {
            Role::Text
        };
        let id = self.alloc_id(attrs, scope, role)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let states = states_with_live(attrs, States::default());
        self.check_error_state(&id, attrs, &states)?;
        let description = self.take_description(None);
        self.push(RawSemanticNode {
            id,
            role,
            parent: Some(parent.clone()),
            name: Some(content.to_owned()),
            description,
            value: None,
            states,
            actions: Vec::new(),
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        Ok(())
    }

    fn emit_pressable(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element.node().as_any().downcast_ref::<PressableNode<M>>() else {
            return Err(UiError::new("语义构建内部错误：pressable 节点无法读取"));
        };
        let Some(role) = node.role() else {
            if has_semantic_marks(attrs) {
                return self.emit_group(element, attrs, parent, scope, path, true);
            }
            for child in element.node().children() {
                self.walk(child, parent, scope, &content_origin(path))?;
            }
            return Ok(());
        };
        let id = self.alloc_id(attrs, scope, role)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let resting = state_layer::InteractionState::new();
        let transient = self.input.pressable_states.get(&id).unwrap_or(&resting);
        let mut semantics = node.semantics(transient);
        semantics.description = self.take_description(semantics.description);
        let mut states = states_with_live(attrs, semantics.states);
        // 浮层触发者：expanded 状态由运行时按 Popup 的 `open` 注入（Button/ComboBox/Menu/ListBox 角色允许）。
        if matches!(
            role,
            Role::Button | Role::ComboBox | Role::Menu | Role::ListBox
        ) && let Some(expanded) = self.pending_expanded.take()
        {
            states.expanded = Some(expanded);
        }
        self.check_states(&id, role, &states)?;
        self.check_actions(&id, role, &semantics.actions)?;
        self.check_error_state(&id, attrs, &states)?;
        self.push(RawSemanticNode {
            id,
            role,
            parent: Some(parent.clone()),
            name: semantics.name,
            description: semantics.description,
            value: semantics.value,
            states,
            actions: semantics.actions,
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        // 激活原语的内容是展示子树：不再产生子语义节点（原子语义）。
        Ok(())
    }

    /// `ScrollArea` 滚动区域（`ScrollNode`）：`Role::ScrollView` 节点（名称默认「滚动区域」，可由外层语义附着
    /// 显式命名），动作 `Focus`（对应运行时滚动区域焦点目标）；当前滚动偏移/范围由运行时经
    /// `SemanticBuildInput::extras.range` 填入。内容元素作为子节点（身份路径 `{path}/0`）。
    fn emit_scroll(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        if element.as_scroll().is_none() {
            return Err(UiError::new("语义构建内部错误：scroll 节点无法读取"));
        }
        let Some(id) = self.push_scroll_node(attrs, parent, scope, path)? else {
            return Ok(());
        };
        for (index, child) in element.node().children().iter().enumerate() {
            self.walk(child, &id, scope, &child_origin(path, index))?;
        }
        Ok(())
    }

    /// 建立可滚动区域语义节点（`ScrollArea` 与 `VirtualList` 共用）：分配 id、记录 origin、检查状态/动作并
    /// push `Role::ScrollView` 节点（动作 `Focus`；隐藏子树返回 `None`）。名称取显式语义附着或默认「滚动区域」。
    fn push_scroll_node(
        &mut self,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<Option<NodeId>, UiError> {
        let id = self.alloc_id(attrs, scope, Role::ScrollView)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(None);
        }
        let states = states_with_live(attrs, States::default());
        let actions = vec![Action::Focus];
        self.check_states(&id, Role::ScrollView, &states)?;
        self.check_actions(&id, Role::ScrollView, &actions)?;
        self.check_error_state(&id, attrs, &states)?;
        let name = attrs.name.clone().unwrap_or_else(|| "滚动区域".to_owned());
        self.push(RawSemanticNode {
            id: id.clone(),
            role: Role::ScrollView,
            parent: Some(parent.clone()),
            name: Some(name),
            description: None,
            states,
            // 当前值/范围由运行时经 extras（scroll range）写入。
            value: None,
            actions,
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        Ok(Some(id))
    }

    /// 文本输入原语（`TextInputNode`）：单行 `Role::TextInput` / 多行 `Role::MultilineTextInput`。
    ///
    /// 状态取节点属性（`read_only`/`disabled`/`invalid`/`required`）并应用外层 `live`；动作固定为
    /// `SetValue` 与 `Focus`（只读/禁用由语义派发层拒绝 `SetValue`，禁用节点不可激活）。名称/描述/错误关系
    /// 来自节点的语义附着（字段组件写显式 `name(label)`，可见标签存在时另写 `labelled_by("label")`、
    /// `described_by("description")`/`error_message("error")`）；当前值由运行时经 `SemanticBuildInput::extras`
    /// （`value`）提供；输入原语没有子语义节点（原子语义）。
    fn emit_text_input(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element.node().as_any().downcast_ref::<TextInputNode<M>>() else {
            return Err(UiError::new("语义构建内部错误：text-input 节点无法读取"));
        };
        let role = if node.state().is_multiline() {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        };
        let id = self.alloc_id(attrs, scope, role)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let states = States {
            read_only: node.read_only(),
            disabled: node.disabled(),
            invalid: node.invalid(),
            required: node.required(),
            ..States::default()
        };
        let states = states_with_live(attrs, states);
        let actions = crate::text_input_wiring::TextInputSemantics::ACTIONS.to_vec();
        self.check_states(&id, role, &states)?;
        self.check_actions(&id, role, &actions)?;
        self.check_error_state(&id, attrs, &states)?;
        self.push(RawSemanticNode {
            id,
            role,
            parent: Some(parent.clone()),
            name: attrs.name.clone(),
            description: None,
            states,
            // 文本输入的当前值由运行时经 `SemanticBuildInput::extras`（`value`）提供。
            value: None,
            actions,
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        Ok(())
    }

    fn emit_focus_scope(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element.node().as_any().downcast_ref::<FocusScopeNode<M>>() else {
            return Err(UiError::new("语义构建内部错误：focus_scope 节点无法读取"));
        };
        let mut semantics = node.semantics();
        let Some(role) = semantics.role else {
            if has_semantic_marks(attrs) {
                return self.emit_group(element, attrs, parent, scope, path, true);
            }
            for child in element.node().children() {
                self.walk(child, parent, scope, &content_origin(path))?;
            }
            return Ok(());
        };
        semantics.description = self.take_description(semantics.description);
        let id = self.alloc_id(attrs, scope, role)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let mut states = states_with_live(attrs, semantics.states);
        if matches!(
            role,
            Role::Button | Role::ComboBox | Role::Menu | Role::ListBox
        ) && let Some(expanded) = self.pending_expanded.take()
        {
            states.expanded = Some(expanded);
        }
        if states.modal && role != Role::Dialog {
            return Err(UiError::new(format!(
                "语义状态与角色不兼容：节点 `{id}`（{}）只有 dialog 角色可以是模态（FocusScope trap(true) 只用于 Dialog）",
                role.as_str()
            )));
        }
        self.check_states(&id, role, &states)?;
        self.check_actions(&id, role, &semantics.actions)?;
        self.check_error_state(&id, attrs, &states)?;
        let child_scope = if attrs.scope {
            id.as_str().to_owned()
        } else {
            scope.to_owned()
        };
        self.push(RawSemanticNode {
            id: id.clone(),
            role,
            parent: Some(parent.clone()),
            name: semantics.name,
            description: semantics.description,
            value: None,
            states,
            actions: semantics.actions,
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        for child in element.node().children() {
            self.walk(child, &id, &child_scope, &content_origin(path))?;
        }
        Ok(())
    }

    /// `SplitPane`：两个窗格按逻辑顺序遍历，并在两者之间暴露分隔条 `Separator` 语义节点（名称来自
    /// `AccessibleName`）。分隔条身份段固定为 `#divider`（与运行时 `divider_key` 同一编码）。
    fn emit_split(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element
            .node()
            .as_any()
            .downcast_ref::<crate::layout::SplitNode<M>>()
        else {
            return Err(UiError::new("语义构建内部错误：split 节点无法读取"));
        };
        let divider_name = node.divider_name().as_str().to_owned();
        let (node_parent, child_scope) = if has_semantic_marks(attrs) {
            let id = self.alloc_id(attrs, scope, Role::Group)?;
            self.record_origin(path, &id);
            if self.input.hidden.contains(&id) {
                return Ok(());
            }
            let states = states_with_live(attrs, States::default());
            self.check_error_state(&id, attrs, &states)?;
            let child_scope = if attrs.scope {
                id.as_str().to_owned()
            } else {
                scope.to_owned()
            };
            self.push(RawSemanticNode {
                id: id.clone(),
                role: Role::Group,
                parent: Some(parent.clone()),
                name: None,
                description: None,
                value: None,
                states,
                actions: Vec::new(),
                attrs: attrs.clone(),
                scope: scope.to_owned(),
                extra_controls: Vec::new(),
            });
            (id, child_scope)
        } else {
            (parent.clone(), scope.to_owned())
        };
        let children = element.node().children();
        for (index, child) in children.iter().enumerate() {
            if index == 1 {
                self.emit_split_divider(path, &divider_name, &node_parent, &child_scope)?;
            }
            self.walk(
                child,
                &node_parent,
                &child_scope,
                &child_origin(path, index),
            )?;
        }
        if children.len() <= 1 {
            self.emit_split_divider(path, &divider_name, &node_parent, &child_scope)?;
        }
        Ok(())
    }

    /// 分隔条 `Separator` 节点：名称为可访问名称，无动作（`Role::Separator` 在闭集动作表里不可聚焦；
    /// 分隔条仍可由键盘/指针调整，焦点映射时跳过它）。
    fn emit_split_divider(
        &mut self,
        split_path: &str,
        name: &str,
        parent: &NodeId,
        scope: &str,
    ) -> Result<(), UiError> {
        let origin = format!("{split_path}#divider");
        if self.origin_hidden(&origin) {
            return Ok(());
        }
        let id = self.alloc_id(&SemanticAttrs::default(), scope, Role::Separator)?;
        self.record_origin(&origin, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        self.push(RawSemanticNode {
            id,
            role: Role::Separator,
            parent: Some(parent.clone()),
            name: Some(name.to_owned()),
            description: None,
            value: None,
            states: States::default(),
            actions: Vec::new(),
            attrs: SemanticAttrs::default(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        Ok(())
    }

    /// 信息性 `IconGlyph` 节点（`icon-glyph`）：`accessible_name` 置非装饰性且带名称时暴露 `Role::Image`
    /// （名称取可访问名称，不从图标登记名推断）；装饰性图标不产生语义节点（accessibility.md §3 / icon-set.md）。
    /// 图标无动作、不可聚焦；附着属性（`semantic_id`/关系等）经语义包装层合并后随节点保留。
    /// 图标记录由运行时在布局后产出（`RuntimeCore::icon_semantic_records`），其 `rect` 为语义 bounds 的来源。
    fn emit_icon(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(glyph) = crate::icons::icon_glyph_of(element) else {
            return Err(UiError::new("语义构建内部错误：icon-glyph 节点无法读取"));
        };
        if glyph.is_decorative() {
            return Ok(());
        }
        let Some(name) = glyph.name() else {
            return Ok(());
        };
        let id = self.alloc_id(attrs, scope, Role::Image)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let states = states_with_live(attrs, States::default());
        self.check_error_state(&id, attrs, &states)?;
        let description = self.take_description(None);
        self.push(RawSemanticNode {
            id,
            role: Role::Image,
            parent: Some(parent.clone()),
            name: Some(name.as_str().to_owned()),
            description,
            value: None,
            states,
            actions: Vec::new(),
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        Ok(())
    }
    /// 信息性 `Image` 节点：有非空 `alt` 且未声明装饰性时暴露 `Role::Image`（名称取 alt）；装饰性或无 alt 的
    /// 图像不产生语义节点（accessibility.md §3）。Image 节点当前只作为根挂载，身份路径是 `/`。
    fn emit_image(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element
            .node()
            .as_any()
            .downcast_ref::<crate::image::ImageNode<M>>()
        else {
            return Err(UiError::new("语义构建内部错误：image 节点无法读取"));
        };
        if node.decorative {
            return Ok(());
        }
        let Some(alt) = node.alt.clone().filter(|alt| !alt.trim().is_empty()) else {
            return Ok(());
        };
        let id = self.alloc_id(attrs, scope, Role::Image)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let states = states_with_live(attrs, States::default());
        self.check_error_state(&id, attrs, &states)?;
        let description = self.take_description(None);
        self.push(RawSemanticNode {
            id,
            role: Role::Image,
            parent: Some(parent.clone()),
            name: Some(alt),
            description,
            value: None,
            states,
            actions: Vec::new(),
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        Ok(())
    }

    /// 浮层节点的语义包装容器：带语义标记时在浮层元素身份上合成 `Group`（承载 id/作用域/关系/live）。
    /// 返回 `Hidden` 表示该组被 `hidden` 按 NodeId 隐藏（整个子树跳过）。
    fn overlay_parent(
        &mut self,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<OverlayParent, UiError> {
        if !has_semantic_marks(attrs) {
            return Ok(OverlayParent::Plain);
        }
        let id = self.alloc_id(attrs, scope, Role::Group)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(OverlayParent::Hidden);
        }
        let states = states_with_live(attrs, States::default());
        self.check_error_state(&id, attrs, &states)?;
        let description = self.take_description(None);
        let child_scope = if attrs.scope {
            id.as_str().to_owned()
        } else {
            scope.to_owned()
        };
        self.push(RawSemanticNode {
            id: id.clone(),
            role: Role::Group,
            parent: Some(parent.clone()),
            name: None,
            description,
            value: None,
            states,
            actions: Vec::new(),
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        Ok(OverlayParent::Group(id, child_scope))
    }

    /// `Popup`：触发者子树占浮层节点同一 Box 槽位（运行时身份段 `/c`，语义 origin 同编码），内容子树按
    /// 元素树子项下标 1（`/1`）遍历并由运行时按 `overlay_visibility` 隐藏/显示（关闭时不进语义树）。
    fn emit_popup(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element
            .node()
            .as_any()
            .downcast_ref::<crate::overlays::PopupNode<M>>()
        else {
            return Err(UiError::new("语义构建内部错误：popup 节点无法读取"));
        };
        let (node_parent, child_scope) = match self.overlay_parent(attrs, parent, scope, path)? {
            OverlayParent::Hidden => return Ok(()),
            OverlayParent::Plain => (parent.clone(), scope.to_owned()),
            OverlayParent::Group(id, child_scope) => (id, child_scope),
        };
        // 触发者：暴露展开状态（expanded，由 Popup 的 open 同步）；触发者子树内首个支持 expanded 的语义节点消费，
        // 未消费时不泄漏到内容或后续兄弟。遍历后再按「声明打开且内容未被隐藏」校正（闭合/隐藏内容不算展开）。
        let saved_expanded = self.pending_expanded.take();
        self.pending_expanded = Some(node.open);
        let trigger_start = self.raw.len();
        let trigger_result = self.walk(
            node.trigger(),
            &node_parent,
            &child_scope,
            &content_origin(path),
        );
        self.pending_expanded = saved_expanded;
        trigger_result?;
        let trigger_id = self.raw.get(trigger_start).map(|raw| raw.id.clone());
        let content_path = child_origin(path, 1);
        let trigger_end = self.raw.len();
        // 触发者 expanded 取「声明打开且内容未被隐藏」；闭合浮层内容不 lowering 时也不会被当作可见。
        let content_visible =
            node.open && node.content().is_some() && !self.origin_hidden(&content_path);
        let expanded_role = self.raw[trigger_start..trigger_end]
            .iter()
            .position(|candidate| {
                matches!(
                    candidate.role,
                    Role::Button | Role::ComboBox | Role::Menu | Role::ListBox
                )
            })
            .map(|offset| trigger_start + offset);
        if let Some(index) = expanded_role {
            self.raw[index].states.expanded = Some(content_visible);
        }
        let content_start = self.raw.len();
        if let Some(content) = node.content() {
            self.walk(content, &node_parent, &child_scope, &content_path)?;
        }
        // 触发者 controls：指向浮层内容根自身的语义节点（仅当内容根产生非静态文本节点时；纯文本/无标记
        // 容器不产生可被 controls 指向的节点，省略该关系）。
        if let Some(trigger_id) = trigger_id
            && let Some(target) = self.origins.get(&content_path).cloned()
            && let Some(target_role) = self
                .raw
                .iter()
                .find(|raw| raw.id == target)
                .map(|raw| raw.role)
            && !matches!(target_role, Role::Text | Role::Heading)
            && let Some(trigger_index) = self.raw.iter().position(|raw| raw.id == trigger_id)
        {
            let scope_prefix = format!("{}/", self.raw[trigger_index].scope);
            if let Some(rel) = target.as_str().strip_prefix(&scope_prefix)
                && let Ok(rel_id) = crate::semantics::SemanticId::new(rel.to_owned())
                && !self.raw[trigger_index].attrs.controls.contains(&rel_id)
            {
                self.raw[trigger_index].attrs.controls.push(rel_id);
            }
        }
        if content_visible && self.raw.len() > content_start {
            // controls 的目标必须是可控制的非静态文本节点（role 关系校验）：取内容子树里第一个非 Text/Heading 节点；
            // 纯文本内容的浮层不建 controls 关系（只报告 expanded）。
            let content_root = self.raw[content_start..]
                .iter()
                .find(|candidate| !matches!(candidate.role, Role::Text | Role::Heading))
                .map(|candidate| candidate.id.clone());
            if let (Some(index), Some(content_root)) = (expanded_role, content_root) {
                self.raw[index].extra_controls.push(content_root);
            }
        }
        Ok(())
    }

    /// `Tooltip`：不产生可聚焦的 Tooltip 语义节点，也不进入焦点顺序；提示文本作为触发者（`/c` 槽位）
    /// 首个语义节点的 `description` 附着（触发者已有描述时以 `；` 合并）。
    fn emit_tooltip(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element
            .node()
            .as_any()
            .downcast_ref::<crate::overlays::TooltipNode<M>>()
        else {
            return Err(UiError::new("语义构建内部错误：tooltip 节点无法读取"));
        };
        let (node_parent, child_scope) = match self.overlay_parent(attrs, parent, scope, path)? {
            OverlayParent::Hidden => return Ok(()),
            OverlayParent::Plain => (parent.clone(), scope.to_owned()),
            OverlayParent::Group(id, child_scope) => (id, child_scope),
        };
        // 保存外层待附着描述，Tooltip 文本只属于它的触发者子树（未消费也不泄漏到后续兄弟节点）。
        let text = node.text.trim();
        let saved = self.pending_description.take();
        if !text.is_empty() {
            self.pending_description = Some(text.to_owned());
        }
        let result = self.walk(
            node.trigger(),
            &node_parent,
            &child_scope,
            &content_origin(path),
        );
        self.pending_description = saved;
        result
    }

    /// `Modal`：暴露顶层 `Role::Dialog` 语义节点（名称=可见标题、描述=可选 description、`states.modal=true`、
    /// 动作 `Dismiss`——经运行时 `OverlayWiring::dismiss_scope` 与键盘 Esc 同一路径关闭）；内容子树在
    /// Dialog 作用域下按子项 0（`/0`）遍历，由 `overlay_visibility` 决定隐藏/显示。
    fn emit_modal(
        &mut self,
        element: &Element<M>,
        attrs: &SemanticAttrs,
        parent: &NodeId,
        scope: &str,
        path: &str,
    ) -> Result<(), UiError> {
        let Some(node) = element
            .node()
            .as_any()
            .downcast_ref::<crate::overlays::ModalNode<M>>()
        else {
            return Err(UiError::new("语义构建内部错误：modal 节点无法读取"));
        };
        let id = self.alloc_id(attrs, scope, Role::Dialog)?;
        self.record_origin(path, &id);
        if self.input.hidden.contains(&id) {
            return Ok(());
        }
        let mut states = states_with_live(attrs, States::default());
        states.modal = true;
        let description = self.take_description(node.description.clone());
        let actions = vec![Action::Dismiss];
        self.check_states(&id, Role::Dialog, &states)?;
        self.check_actions(&id, Role::Dialog, &actions)?;
        self.check_error_state(&id, attrs, &states)?;
        let child_scope = if attrs.scope {
            id.as_str().to_owned()
        } else {
            scope.to_owned()
        };
        self.push(RawSemanticNode {
            id: id.clone(),
            role: Role::Dialog,
            parent: Some(parent.clone()),
            name: Some(node.title.clone()),
            description,
            value: None,
            states,
            actions,
            attrs: attrs.clone(),
            scope: scope.to_owned(),
            extra_controls: Vec::new(),
        });
        self.walk(node.content(), &id, &child_scope, &child_origin(path, 0))
    }
}

/// 浮层节点的语义包装容器结果（见 `overlay_parent`）。
enum OverlayParent {
    /// 无语义标记：按对外的父/作用域直接遍历子项。
    Plain,
    /// 语义组被 `hidden` 按 NodeId 隐藏：整棵子树跳过。
    Hidden,
    /// 已合成语义 `Group`：后续子项的父节点与作用域。
    Group(NodeId, String),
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::assert_is_empty,
        clippy::field_reassign_with_default,
        clippy::type_complexity
    )]

    use super::*;
    use crate::box_model::Box;
    use crate::focus::{
        FocusCause, FocusId, FocusModel, FocusRole, FocusScope as ModelFocusScope, FocusTarget,
        ScopeId,
    };
    use crate::interaction::{FocusScope, Pressable};
    use crate::layout::VStack;
    use crate::semantics::{SemanticId, ToggleState};
    use crate::typography::Text;

    type Msg = &'static str;

    fn text_body(text: &str) -> Element<Msg> {
        Text::body(text).into()
    }

    fn pressable() -> Pressable<Msg> {
        Pressable::new(|_| Element::from(Box::new()))
    }

    fn button(name: &str, id: &str) -> Element<Msg> {
        let pressable: Pressable<Msg> = pressable().role(Role::Button).name(name).semantic_id(id);
        pressable.into()
    }

    fn build(root: &Element<Msg>, input: &SemanticBuildInput) -> Result<SemanticsRuntime, UiError> {
        build_semantics(root, input)
    }

    fn build_ok(root: &Element<Msg>) -> SemanticsRuntime {
        build(root, &SemanticBuildInput::default()).expect("语义树应构建成功")
    }

    fn build_err(root: &Element<Msg>) -> String {
        build(root, &SemanticBuildInput::default())
            .expect_err("应返回挂载期诊断")
            .message()
            .to_owned()
    }

    fn ids(runtime: &SemanticsRuntime) -> Vec<String> {
        runtime
            .snapshot()
            .nodes()
            .iter()
            .map(|node| node.id.as_str().to_owned())
            .collect()
    }

    #[derive(Default)]
    struct FakeSink {
        commands: Vec<SemanticCommand>,
        outcome: Option<ActionOutcome>,
    }

    impl SemanticCommandSink for FakeSink {
        fn dispatch(&mut self, command: SemanticCommand) -> ActionOutcome {
            self.commands.push(command);
            self.outcome.unwrap_or(ActionOutcome::Handled)
        }
    }

    #[test]
    fn tree_reading_order_scope_prefix_relations_and_text() {
        let label = text_body("邮箱").semantic_id("label");
        let hint = text_body("用于登录").semantic_id("hint");
        let pressable: Pressable<Msg> = pressable()
            .role(Role::Button)
            .name("提交")
            .semantic_id("submit")
            .labelled_by("label")
            .described_by("hint")
            .described_by("hint")
            .invalid(true)
            .error_message("error");
        let submit: Element<Msg> = pressable.into();
        let error = text_body("邮箱不能为空").semantic_id("error");
        let field: Element<Msg> = VStack::<Msg>::new()
            .child(label)
            .child(hint)
            .child(submit)
            .child(error)
            .into();
        let field = field.semantic_id("field").semantic_scope();
        let heading: Element<Msg> = Text::heading("设置").into();
        let root: Element<Msg> = VStack::<Msg>::new().child(heading).child(field).into();
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("设置 — 格律".to_owned());
        let runtime = build(&root, &input).expect("语义树");
        let snapshot = runtime.snapshot();
        assert_eq!(
            ids(&runtime),
            vec![
                "window",
                "window/heading-1",
                "window/field",
                "window/field/label",
                "window/field/hint",
                "window/field/submit",
                "window/field/error",
            ]
        );
        let root_node = snapshot.node("window").expect("根");
        assert_eq!(root_node.role, Role::Window);
        assert_eq!(root_node.name.as_deref(), Some("设置 — 格律"));
        assert_eq!(
            root_node.children,
            vec![NodeId::new("window/heading-1"), NodeId::new("window/field")]
        );
        let heading = snapshot.node("window/heading-1").expect("标题");
        assert_eq!(heading.role, Role::Heading);
        assert_eq!(heading.name.as_deref(), Some("设置"));
        let field = snapshot.node("window/field").expect("字段组");
        assert_eq!(field.role, Role::Group);
        assert_eq!(
            field.children,
            vec![
                NodeId::new("window/field/label"),
                NodeId::new("window/field/hint"),
                NodeId::new("window/field/submit"),
                NodeId::new("window/field/error"),
            ]
        );
        let submit = snapshot.node("window/field/submit").expect("按钮");
        assert_eq!(submit.role, Role::Button);
        assert_eq!(submit.name.as_deref(), Some("提交"));
        assert_eq!(
            submit.labelled_by.as_ref().map(NodeId::as_str),
            Some("window/field/label")
        );
        assert_eq!(
            submit
                .described_by
                .iter()
                .map(NodeId::as_str)
                .collect::<Vec<_>>(),
            vec!["window/field/hint"],
            "重复 described_by 去重"
        );
        assert_eq!(
            submit.error_message.as_ref().map(NodeId::as_str),
            Some("window/field/error")
        );
        assert!(submit.states.invalid);
        assert_eq!(submit.actions, vec![Action::Invoke, Action::Focus]);
        let error = snapshot.node("window/field/error").expect("错误文本");
        assert_eq!(error.role, Role::Text);
        assert_eq!(error.name.as_deref(), Some("邮箱不能为空"));
    }

    #[test]
    fn static_text_roles_empty_skipped_and_live() {
        let heading: Element<Msg> = Text::heading("标题").into();
        let title: Element<Msg> = Text::title("面板").into();
        let empty: Element<Msg> = Text::body("   ").into();
        let live: Element<Msg> =
            text_body("已保存").semantic_live(crate::semantics::Live::Assertive);
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(heading)
            .child(title)
            .child(empty)
            .child(live)
            .into();
        let runtime = build_ok(&root);
        let snapshot = runtime.snapshot();
        assert_eq!(
            ids(&runtime),
            vec![
                "window",
                "window/heading-1",
                "window/text-1",
                "window/text-2"
            ]
        );
        assert_eq!(
            snapshot.node("window/heading-1").expect("heading").role,
            Role::Heading
        );
        assert_eq!(
            snapshot
                .node("window/text-1")
                .expect("text")
                .name
                .as_deref(),
            Some("面板")
        );
        assert_eq!(
            snapshot.node("window/text-1").expect("text").role,
            Role::Text
        );
        assert_eq!(
            snapshot.node("window/text-2").expect("live").states.live,
            crate::semantics::Live::Assertive
        );
    }

    #[test]
    fn pressable_semantics_states_actions_and_focus_scope_trap() {
        let check: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::CheckBox)
                .name("同意")
                .checked(ToggleState::On)
                .semantic_id("agree");
            pressable.into()
        };
        let combo: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::ComboBox)
                .name("选择")
                .expanded(true)
                .semantic_id("combo");
            pressable.into()
        };
        let radio: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::RadioGroup)
            .name("通知")
            .semantic_id("notify")
            .into();
        let dialog_content: Element<Msg> = button("确认", "ok");
        let dialog: Element<Msg> = FocusScope::new(dialog_content)
            .trap(true)
            .role(Role::Dialog)
            .name("删除确认")
            .semantic_id("confirm")
            .into();
        let dialog = dialog.semantic_scope();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(check)
            .child(combo)
            .child(radio)
            .child(dialog)
            .into();
        let runtime = build_ok(&root);
        let snapshot = runtime.snapshot();
        let check = snapshot.node("window/agree").expect("复选框");
        assert_eq!(check.states.checked, Some(ToggleState::On));
        assert_eq!(check.actions, vec![Action::Toggle, Action::Focus]);
        let combo = snapshot.node("window/combo").expect("组合框");
        assert_eq!(combo.states.expanded, Some(true));
        assert_eq!(combo.actions, vec![Action::Collapse, Action::Focus]);
        let radio = snapshot.node("window/notify").expect("单选组");
        assert_eq!(radio.role, Role::RadioGroup);
        assert_eq!(radio.actions, vec![Action::Focus]);
        assert!(!radio.states.modal);
        let dialog = snapshot.node("window/confirm").expect("对话框");
        assert_eq!(dialog.role, Role::Dialog);
        assert!(dialog.states.modal);
        assert_eq!(dialog.actions, vec![Action::Dismiss]);
        assert_eq!(dialog.name.as_deref(), Some("删除确认"));
        assert_eq!(dialog.children, vec![NodeId::new("window/confirm/ok")]);
        // 焦点组只允许 Dialog 使用 trap(true)。
        let bad: Element<Msg> = FocusScope::new(Box::new())
            .trap(true)
            .role(Role::RadioGroup)
            .name("组")
            .into();
        assert!(build_err(&bad).contains("只有 dialog 角色可以是模态"));
    }

    #[test]
    fn pressable_states_come_from_state_layer_lookup() {
        let pressable: Pressable<Msg> = pressable()
            .role(Role::Button)
            .name("保存")
            .semantic_id("save");
        let element: Element<Msg> = pressable.into();
        let root: Element<Msg> = VStack::<Msg>::new().child(element).into();
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::SetLoading(true));
        let mut input = SemanticBuildInput::default();
        input
            .pressable_states
            .insert(NodeId::new("window/save"), layer);
        let runtime = build(&root, &input).expect("语义树");
        let node = runtime.node("window/save").expect("按钮").clone();
        assert!(node.states.busy, "状态机 loading → 语义 busy");
        assert!(!node.states.disabled);
    }

    #[test]
    fn relations_resolve_and_diagnose_missing_self_duplicate_type_and_scope() {
        // 目标缺失。
        let missing: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .labelled_by("missing");
            pressable.into()
        };
        let error = build_err(&missing);
        assert!(error.contains("语义关系目标不存在"), "{error}");
        assert!(error.contains("window/missing"), "{error}");
        // 自指。
        let selfish: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .semantic_id("self-id")
                .labelled_by("self-id");
            pressable.into()
        };
        assert!(build_err(&selfish).contains("语义关系不能指向自身"));
        // 重复 id。
        let dup: Element<Msg> = VStack::<Msg>::new()
            .child(button("一", "dup"))
            .child(button("二", "dup"))
            .into();
        let error = build_err(&dup);
        assert!(error.contains("语义节点 id 重复"), "{error}");
        assert!(error.contains("window/dup"), "{error}");
        // 类型规则：labelled_by 必须指向静态文本。
        let other = button("另一个按钮", "other");
        let bad_type: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .labelled_by("other");
            let element: Element<Msg> = pressable.into();
            VStack::<Msg>::new().child(other).child(element).into()
        };
        let error = build_err(&bad_type);
        assert!(error.contains("语义关系目标类型不符"), "{error}");
        // error_message 要求 invalid。
        let bad_error: Element<Msg> = VStack::<Msg>::new()
            .child(text_body("出错了").semantic_id("err"))
            .child({
                let pressable: Pressable<Msg> = pressable()
                    .role(Role::Button)
                    .name("按钮")
                    .error_message("err");
                let element: Element<Msg> = pressable.into();
                element
            })
            .into();
        assert!(build_err(&bad_error).contains("error_message 要求节点"));
        // 作用域内解析：外层 label 不能被内层按钮引用。
        let outer_label = VStack::<Msg>::new().child(text_body("邮件").semantic_id("label"));
        let inner_button: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .labelled_by("label");
            pressable.into()
        };
        let scope: Element<Msg> = VStack::<Msg>::new().child(inner_button).into();
        let scope = scope.semantic_id("form").semantic_scope();
        let cross: Element<Msg> = VStack::<Msg>::new().child(outer_label).child(scope).into();
        let error = build_err(&cross);
        assert!(error.contains("语义关系目标不存在"), "{error}");
        assert!(
            error.contains("window/form/label"),
            "关系在最近作用域内解析：{error}"
        );
        // controls 必须指向非静态文本节点。
        let bad_controls: Element<Msg> = VStack::<Msg>::new()
            .child(text_body("说明").semantic_id("hint"))
            .child({
                let pressable: Pressable<Msg> =
                    pressable().role(Role::Button).name("按钮").controls("hint");
                let element: Element<Msg> = pressable.into();
                element
            })
            .into();
        assert!(build_err(&bad_controls).contains("语义关系目标类型不符"));
    }

    #[test]
    fn focus_modal_inert_are_applied_and_action_dispatch_rejects_unreachable() {
        let outside = button("外部", "outside");
        let inside = button("确认", "inside");
        let dialog: Element<Msg> = FocusScope::new(inside)
            .trap(true)
            .role(Role::Dialog)
            .name("确认框")
            .semantic_id("dialog")
            .into();
        let dialog = dialog.semantic_scope();
        let root: Element<Msg> = VStack::<Msg>::new().child(outside).child(dialog).into();
        let mut input = SemanticBuildInput::default();
        input.focus = SemanticFocusState {
            focused: Some(NodeId::new("window/dialog/inside")),
            modal: Some(NodeId::new("window/dialog")),
            inert: vec![NodeId::new("window/outside")],
        };
        let runtime = build(&root, &input).expect("语义树");
        let snapshot = runtime.snapshot();
        assert_eq!(snapshot.focus(), Some(&NodeId::new("window/dialog/inside")));
        assert_eq!(snapshot.modal(), Some(&NodeId::new("window/dialog")));
        assert!(
            runtime
                .node("window/dialog/inside")
                .expect("inside")
                .states
                .focused
        );
        assert!(!runtime.node("window/outside").expect("outside").accessible);
        assert!(
            runtime
                .node("window/dialog/inside")
                .expect("inside")
                .accessible
        );
        assert!(runtime.node("window/dialog").expect("dialog").states.modal);

        let mut sink = FakeSink::default();
        let outcome = runtime.dispatch_action(
            &ActionRequest::new("window/dialog/inside", Action::Invoke),
            &mut sink,
        );
        assert_eq!(outcome, ActionOutcome::Handled);
        assert_eq!(
            sink.commands,
            vec![SemanticCommand::Activate {
                node: NodeId::new("window/dialog/inside")
            }]
        );
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog/inside", Action::Focus),
                &mut sink
            ),
            ActionOutcome::Handled
        );
        assert_eq!(
            sink.commands.last(),
            Some(&SemanticCommand::Focus {
                node: NodeId::new("window/dialog/inside")
            })
        );
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog", Action::Dismiss),
                &mut sink
            ),
            ActionOutcome::Handled
        );
        assert_eq!(
            sink.commands.last(),
            Some(&SemanticCommand::Dismiss {
                node: NodeId::new("window/dialog")
            })
        );
        // inert/不可达：语义层拒绝，不到 sink。
        let before = sink.commands.len();
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/outside", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(sink.commands.len(), before);
        // 未知目标、未声明动作、值不合法都拒绝。
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/nope", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        // sink 拒绝时原样返回。
        let mut rejecting = FakeSink {
            commands: Vec::new(),
            outcome: Some(ActionOutcome::Rejected),
        };
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog/inside", Action::Invoke),
                &mut rejecting
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(rejecting.commands.len(), 1);
    }

    #[test]
    fn resolve_focus_state_maps_focus_snapshot_ids() {
        let mut focus = FocusModel::new();
        focus.register_target(
            FocusTarget::new("inside")
                .scope("dialog")
                .role(FocusRole::Button),
        );
        focus.register_target(FocusTarget::new("outside").role(FocusRole::Button));
        focus
            .focus(&FocusId::new("outside"), FocusCause::Keyboard)
            .expect("聚焦 outside");
        focus
            .open_scope(
                ModelFocusScope::new("dialog")
                    .trap(true)
                    .opener("outside")
                    .initial("inside"),
            )
            .expect("打开模态");
        let snapshot = focus.snapshot();
        let state = resolve_focus_state(
            &snapshot,
            |id| match id.as_str() {
                "inside" => Some(NodeId::new("window/dialog/inside")),
                "outside" => Some(NodeId::new("window/outside")),
                _ => None,
            },
            |scope| (scope.as_str() == "dialog").then(|| NodeId::new("window/dialog")),
        );
        assert_eq!(state.focused, Some(NodeId::new("window/dialog/inside")));
        assert_eq!(state.modal, Some(NodeId::new("window/dialog")));
        assert_eq!(state.inert, vec![NodeId::new("window/outside")]);
        // 映射不到的焦点身份被忽略。
        let ignored = resolve_focus_state(&snapshot, |_| None, |_| None);
        assert_eq!(ignored, SemanticFocusState::default());
        let _ = ScopeId::new("dialog");
    }

    #[test]
    fn focus_and_inert_mapping_errors_are_readable() {
        let root = button("按钮", "save");
        let mut input = SemanticBuildInput::default();
        input.focus.focused = Some(NodeId::new("window/missing"));
        let error = build(&root, &input)
            .expect_err("焦点目标缺失")
            .message()
            .to_owned();
        assert!(error.contains("焦点语义映射错误"), "{error}");
        // 没有 Focus 动作的节点不能承载焦点（focusable(false) 的按钮只有 Invoke）。
        let no_focus: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("无焦点")
                .focusable(false)
                .semantic_id("nofocus");
            pressable.into()
        };
        let mut input = SemanticBuildInput::default();
        input.focus.focused = Some(NodeId::new("window/nofocus"));
        let error = build(&no_focus, &input)
            .expect_err("非焦点角色")
            .message()
            .to_owned();
        assert!(error.contains("语义树构建失败"), "{error}");
        assert!(error.contains("没有声明 focus 动作"), "{error}");
        // inert 缺失。
        let root = button("按钮", "save");
        let mut input = SemanticBuildInput::default();
        input.focus.inert = vec![NodeId::new("window/none")];
        let error = build(&root, &input)
            .expect_err("inert 缺失")
            .message()
            .to_owned();
        assert!(error.contains("inert 语义映射错误"), "{error}");
        // 模态目标不是 Dialog。
        let root = button("按钮", "save");
        let mut input = SemanticBuildInput::default();
        input.focus.modal = Some(NodeId::new("window/save"));
        let error = build(&root, &input)
            .expect_err("模态角色错误")
            .message()
            .to_owned();
        assert!(error.contains("不是 dialog"), "{error}");
    }

    #[test]
    fn geometry_extras_collection_range_level_and_hidden() {
        let item0: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::ListItem)
                .name("条目一")
                .selected(true)
                .semantic_id("item-0");
            pressable.into()
        };
        let item1: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::ListItem)
                .name("条目二")
                .semantic_id("item-1");
            pressable.into()
        };
        let list: Element<Msg> = FocusScope::new(VStack::<Msg>::new().child(item0).child(item1))
            .role(Role::ListBox)
            .name("条目列表")
            .semantic_id("list")
            .into();
        let list = list.semantic_scope();
        let heading: Element<Msg> = Text::heading("标题").into();
        let heading = heading.semantic_id("title");
        let hidden_hint = text_body("隐藏说明").semantic_id("hidden-hint");
        let volume: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::Slider)
            .name("音量")
            .semantic_id("volume")
            .into();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(heading)
            .child(list)
            .child(hidden_hint)
            .child(volume)
            .into();
        let mut input = SemanticBuildInput::default();
        input.extras.insert(
            NodeId::new("window/list"),
            SemanticNodeExtras {
                help: Some("可用方向键".to_owned()),
                collection: Some(Collection::container(120)),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/list/item-0"),
            SemanticNodeExtras {
                collection: Some(Collection::item(120, 0)),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/list/item-1"),
            SemanticNodeExtras {
                collection: Some(Collection::item(120, 5)),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/title"),
            SemanticNodeExtras {
                level: Some(2),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/volume"),
            SemanticNodeExtras {
                range: Some(RangeValue::new(40.0, 0.0, 100.0).step(5.0)),
                ..SemanticNodeExtras::default()
            },
        );
        input
            .bounds
            .insert("window/list", PixelBounds::new(10.0, 20.0, 300.0, 400.0));
        input.bounds.insert(
            "window/list/item-0",
            PixelBounds::new(10.0, 20.0, 300.0, 48.0),
        );
        input.hidden.insert(NodeId::new("window/hidden-hint"));
        let runtime = build(&root, &input).expect("语义树");
        let snapshot = runtime.snapshot();
        assert!(
            snapshot.node("window/hidden-hint").is_none(),
            " hidden 节点不进入语义树"
        );
        let list = snapshot.node("window/list").expect("列表");
        assert_eq!(list.collection, Some(Collection::container(120)));
        assert_eq!(list.help.as_deref(), Some("可用方向键"));
        assert_eq!(
            list.bounds,
            Some(PixelBounds::new(10.0, 20.0, 300.0, 400.0))
        );
        assert_eq!(list.role, Role::ListBox);
        assert_eq!(list.actions, vec![Action::Focus, Action::Dismiss]);
        let item0 = snapshot.node("window/list/item-0").expect("item0");
        assert_eq!(item0.collection, Some(Collection::item(120, 0)));
        assert_eq!(item0.states.selected, Some(true));
        assert_eq!(
            item0.actions,
            vec![Action::Invoke, Action::Select, Action::Focus]
        );
        assert_eq!(
            item0.bounds,
            Some(PixelBounds::new(10.0, 20.0, 300.0, 48.0))
        );
        let item1 = snapshot.node("window/list/item-1").expect("item1");
        assert_eq!(item1.collection, Some(Collection::item(120, 5)));
        let title = snapshot.node("window/title").expect("标题");
        assert_eq!(title.level, Some(2));
        let volume = snapshot.node("window/volume").expect("滑块");
        assert_eq!(
            volume.range,
            Some(RangeValue::new(40.0, 0.0, 100.0).step(5.0))
        );
    }

    #[test]
    fn hidden_scope_and_root_and_deterministic_reruns() {
        let inner = button("内部", "inner");
        let scope: Element<Msg> = VStack::<Msg>::new().child(inner).into();
        let scope = scope.semantic_id("form").semantic_scope();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(text_body("外部").semantic_id("outer"))
            .child(scope)
            .into();
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("窗口".to_owned());
        input.hidden.insert(NodeId::new("window/form"));
        let runtime = build(&root, &input).expect("语义树");
        assert_eq!(ids(&runtime), vec!["window", "window/outer"]);
        // 根隐藏 → 空语义树。
        let mut hidden_root = SemanticBuildInput::default();
        hidden_root.hidden.insert(NodeId::new(ROOT_ID));
        let empty = build(&root, &hidden_root).expect("空树合法");
        let snapshot = empty.snapshot();
        assert!(snapshot.nodes().is_empty());
        assert_eq!(snapshot.root(), None);
        assert_eq!(snapshot.focus(), None);
        // 确定性复跑：快照与固定字段 JSON 完全一致。
        let runtime = build(
            &root,
            &SemanticBuildInput {
                root_name: Some("窗口".to_owned()),
                ..SemanticBuildInput::default()
            },
        )
        .expect("语义树");
        let first = runtime.snapshot();
        let second = build(
            &root,
            &SemanticBuildInput {
                root_name: Some("窗口".to_owned()),
                ..SemanticBuildInput::default()
            },
        )
        .expect("语义树")
        .snapshot();
        assert_eq!(first, second);
        assert_eq!(first.to_json_string(), second.to_json_string());
        assert_eq!(
            first.to_json_string(),
            r#"{
  "schema": "gelv-ui.semantics.v1",
  "root": "window",
  "focus": null,
  "modal": null,
  "nodes": [
    {
      "id": "window",
      "role": "window",
      "parent": null,
      "name": "窗口",
      "description": null,
      "help": null,
      "value": null,
      "states": {"focused": false, "disabled": false, "selected": null, "checked": null, "pressed": null, "expanded": null, "required": false, "invalid": false, "modal": false, "read_only": false, "busy": false, "multiselectable": false, "live": "off"},
      "actions": [],
      "bounds": null,
      "collection": null,
      "range": null,
      "level": null,
      "labelled_by": null,
      "described_by": [],
      "error_message": null,
      "controls": [],
      "children": ["window/outer", "window/form"],
      "accessible": true
    },
    {
      "id": "window/outer",
      "role": "text",
      "parent": "window",
      "name": "外部",
      "description": null,
      "help": null,
      "value": null,
      "states": {"focused": false, "disabled": false, "selected": null, "checked": null, "pressed": null, "expanded": null, "required": false, "invalid": false, "modal": false, "read_only": false, "busy": false, "multiselectable": false, "live": "off"},
      "actions": [],
      "bounds": null,
      "collection": null,
      "range": null,
      "level": null,
      "labelled_by": null,
      "described_by": [],
      "error_message": null,
      "controls": [],
      "children": [],
      "accessible": true
    },
    {
      "id": "window/form",
      "role": "group",
      "parent": "window",
      "name": null,
      "description": null,
      "help": null,
      "value": null,
      "states": {"focused": false, "disabled": false, "selected": null, "checked": null, "pressed": null, "expanded": null, "required": false, "invalid": false, "modal": false, "read_only": false, "busy": false, "multiselectable": false, "live": "off"},
      "actions": [],
      "bounds": null,
      "collection": null,
      "range": null,
      "level": null,
      "labelled_by": null,
      "described_by": [],
      "error_message": null,
      "controls": [],
      "children": ["window/form/inner"],
      "accessible": true
    },
    {
      "id": "window/form/inner",
      "role": "button",
      "parent": "window/form",
      "name": "内部",
      "description": null,
      "help": null,
      "value": null,
      "states": {"focused": false, "disabled": false, "selected": null, "checked": null, "pressed": null, "expanded": null, "required": false, "invalid": false, "modal": false, "read_only": false, "busy": false, "multiselectable": false, "live": "off"},
      "actions": ["invoke", "focus"],
      "bounds": null,
      "collection": null,
      "range": null,
      "level": null,
      "labelled_by": null,
      "described_by": [],
      "error_message": null,
      "controls": [],
      "children": [],
      "accessible": true
    }
  ]
}"#,
        );
    }

    #[test]
    fn action_handler_maps_all_actions_and_checks_permissions() {
        // 用公共语义 API 构造含文本输入/滑块的快照（当前原语层还没有它们，验证命令映射与复核逻辑）。
        let snapshot = TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("窗口"))
            .add(
                Node::new("window/ti", Role::TextInput)
                    .parent("window")
                    .name("名称")
                    .action(Action::SetValue)
                    .action(Action::Focus),
            )
            .add(
                Node::new("window/sl", Role::Slider)
                    .parent("window")
                    .name("音量")
                    .action(Action::SetValue)
                    .action(Action::Increment)
                    .action(Action::Decrement)
                    .action(Action::Focus),
            )
            .build()
            .expect("语义树")
            .snapshot();
        let nodes: BTreeMap<NodeId, crate::semantics::NodeSnapshot> = snapshot
            .nodes()
            .iter()
            .map(|node| (node.id.clone(), node.clone()))
            .collect();
        let mut sink = FakeSink::default();
        {
            let mut dispatcher = SemanticDispatcher {
                nodes: &nodes,
                sink: &mut sink,
            };
            let request = ActionRequest::new("window/ti", Action::SetValue)
                .with_value(ActionValue::Text("新值".to_owned()));
            assert_eq!(dispatcher.perform(&request), ActionOutcome::Handled);
            let request = ActionRequest::new("window/sl", Action::SetValue)
                .with_value(ActionValue::Number(12.0));
            assert_eq!(dispatcher.perform(&request), ActionOutcome::Handled);
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/sl", Action::Increment)),
                ActionOutcome::Handled
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/sl", Action::Decrement)),
                ActionOutcome::Handled
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/sl", Action::Invoke)),
                ActionOutcome::Rejected,
                "未声明动作拒绝"
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/nope", Action::Invoke)),
                ActionOutcome::Rejected
            );
        }
        assert_eq!(
            sink.commands,
            vec![
                SemanticCommand::SetValueText {
                    node: NodeId::new("window/ti"),
                    value: "新值".to_owned()
                },
                SemanticCommand::SetValueNumber {
                    node: NodeId::new("window/sl"),
                    value: 12.0
                },
                SemanticCommand::Increment {
                    node: NodeId::new("window/sl")
                },
                SemanticCommand::Decrement {
                    node: NodeId::new("window/sl")
                },
            ]
        );
        // 闭集动作纯映射。
        for (action, expected) in [
            (
                Action::Invoke,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Toggle,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Select,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Expand,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Collapse,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Focus,
                SemanticCommand::Focus {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Dismiss,
                SemanticCommand::Dismiss {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Increment,
                SemanticCommand::Increment {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Decrement,
                SemanticCommand::Decrement {
                    node: NodeId::new("n"),
                },
            ),
        ] {
            assert_eq!(
                semantic_command(&ActionRequest::new("n", action)),
                Some(expected),
                "{action:?}"
            );
        }
        assert_eq!(
            semantic_command(&ActionRequest::new("n", Action::SetValue)),
            None,
            "SetValue 缺值没有命令"
        );
    }

    #[test]
    fn handler_rejects_inaccessible_and_read_only_nodes() {
        let snapshot = TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("窗口"))
            .add(
                Node::new("window/ti", Role::TextInput)
                    .parent("window")
                    .name("名称")
                    .read_only(true)
                    .action(Action::SetValue),
            )
            .add(
                Node::new("window/hidden", Role::Button)
                    .parent("window")
                    .name("隐藏")
                    .action(Action::Invoke),
            )
            .inert("window/hidden")
            .build()
            .expect("语义树")
            .snapshot();
        let nodes: BTreeMap<NodeId, crate::semantics::NodeSnapshot> = snapshot
            .nodes()
            .iter()
            .map(|node| (node.id.clone(), node.clone()))
            .collect();
        let mut sink = FakeSink::default();
        {
            let mut dispatcher = SemanticDispatcher {
                nodes: &nodes,
                sink: &mut sink,
            };
            let request = ActionRequest::new("window/ti", Action::SetValue)
                .with_value(ActionValue::Text("值".to_owned()));
            assert_eq!(
                dispatcher.perform(&request),
                ActionOutcome::Rejected,
                "只读拒绝 SetValue"
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/hidden", Action::Invoke)),
                ActionOutcome::Rejected,
                "inert 拒绝"
            );
        }
        assert!(sink.commands.is_empty());
        // 通过运行时的 dispatch_action 同样拒绝（校验在语义树层）。
        let runtime = SemanticsRuntime {
            tree: TreeBuilder::new()
                .add(Node::new("window", Role::Window).name("窗口"))
                .add(
                    Node::new("window/hidden", Role::Button)
                        .parent("window")
                        .name("隐藏")
                        .action(Action::Invoke),
                )
                .inert("window/hidden")
                .build()
                .expect("语义树"),
            nodes,
            origins: BTreeMap::new(),
            node_origins: BTreeMap::new(),
        };
        let mut sink = FakeSink::default();
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/hidden", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        assert!(sink.commands.is_empty());
        assert!(
            runtime
                .dispatch_checked(
                    &ActionRequest::new("window/hidden", Action::Invoke),
                    &mut sink
                )
                .is_err()
        );
    }

    #[test]
    fn duplicate_auto_ids_are_avoided_and_reserved_root_id_is_diagnosed() {
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(button("一", "button-1"))
            .child(button("二", "button-2"))
            .into();
        let runtime = build_ok(&root);
        assert_eq!(
            ids(&runtime),
            vec!["window", "window/button-1", "window/button-2"]
        );
        // 自动 id 遇到显式占用会跳过。
        let first: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("一")
                .semantic_id("button-1");
            pressable.into()
        };
        let auto: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable().role(Role::Button).name("二");
            pressable.into()
        };
        let root: Element<Msg> = VStack::<Msg>::new().child(first).child(auto).into();
        let runtime = build_ok(&root);
        assert_eq!(
            ids(&runtime),
            vec!["window", "window/button-1", "window/button-2"]
        );
        // 顶层显式相对 id `window` 落在 `window/window`（作用域前缀避免与根 id 冲突）。
        let named: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("根")
                .semantic_id(ROOT_ID);
            pressable.into()
        };
        let runtime = build_ok(&named);
        assert_eq!(ids(&runtime), vec!["window", "window/window"]);
    }

    #[test]
    fn semantic_id_scope_prefix_is_used_for_auto_ids_inside_scope() {
        let a = button("一", "a");
        let scope: Element<Msg> = VStack::<Msg>::new().child(a).into();
        let scope = scope.semantic_id("form").semantic_scope();
        let outside = button("二", "b");
        let root: Element<Msg> = VStack::<Msg>::new().child(scope).child(outside).into();
        let runtime = build_ok(&root);
        assert_eq!(
            ids(&runtime),
            vec!["window", "window/form", "window/form/a", "window/b"],
            "作用域节点后代用作用域 id 前缀，作用域外仍用 window 前缀"
        );
        let _ = SemanticId::from("ok");
    }

    #[test]
    fn origins_map_elements_and_hidden_origins_hide_subtrees_without_prefix_leaks() {
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(button("一", "a"))
            .child(button("二", "b"))
            .into();
        let runtime = build_ok(&root);
        assert!(
            runtime.node_for_origin("/").is_none(),
            "合成 Window 根不属于元素身份路径（根元素自身才占 `/`）"
        );
        assert_eq!(
            runtime.node_for_origin("/0").map(NodeId::as_str),
            Some("window/a")
        );
        assert_eq!(
            runtime.node_for_origin("/1").map(NodeId::as_str),
            Some("window/b")
        );
        assert_eq!(runtime.origin_of(&NodeId::new("window/b")), Some("/1"));
        // 按身份路径隐藏 `/0`（自身与后代）：保留 `/1`。
        let mut input = SemanticBuildInput::default();
        input.hidden_origins.insert("/0".to_owned());
        let hidden = build(&root, &input).expect("按身份隐藏子树");
        assert_eq!(ids(&hidden), vec!["window", "window/b"]);
        assert!(hidden.node_for_origin("/0").is_none());
        // 前缀按路径段边界匹配：`/1` 不隐藏 `/10`。
        let many: Element<Msg> = VStack::<Msg>::new()
            .children((0..11).map(|index| button("项", &format!("b{index}"))))
            .into();
        let mut input = SemanticBuildInput::default();
        input.hidden_origins.insert("/1".to_owned());
        let runtime = build(&many, &input).expect("前缀边界");
        assert!(
            runtime.origins().contains_key("/10"),
            "`/10` 不应被 `/1` 隐藏"
        );
        assert!(!runtime.origins().contains_key("/1"));
    }

    #[test]
    fn split_pane_exposes_separator_between_panes_with_accessible_name() {
        use crate::layout::{SplitDirection, SplitPane, SplitRatio, SplitState};
        let split: Element<Msg> = SplitPane::<Msg>::new(
            SplitDirection::Horizontal,
            SplitState::new(SplitRatio::HALF),
        )
        .divider_name("调整侧栏宽度")
        .first(text_body("左"))
        .second(button("右", "right"))
        .into();
        let runtime = build_ok(&split);
        assert_eq!(
            ids(&runtime),
            vec![
                "window",
                "window/text-1",
                "window/separator-1",
                "window/right"
            ],
            "分隔条节点位于两个窗格之间"
        );
        let snapshot = runtime.snapshot();
        let separator = snapshot.node("window/separator-1").expect("分隔条节点");
        assert_eq!(separator.role, Role::Separator);
        assert_eq!(separator.name.as_deref(), Some("调整侧栏宽度"));
        assert!(
            separator.actions.is_empty(),
            "闭集动作表里 Separator 没有动作"
        );
        assert_eq!(
            separator.parent.as_ref().map(NodeId::as_str),
            Some("window")
        );
        assert_eq!(
            runtime.node_for_origin("/#divider").map(NodeId::as_str),
            Some("window/separator-1")
        );
        assert_eq!(
            runtime.node_for_origin("/0").map(NodeId::as_str),
            Some("window/text-1")
        );
        assert_eq!(
            runtime.node_for_origin("/1").map(NodeId::as_str),
            Some("window/right")
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 同一浮层语义场景内覆盖 Menu/Dialog/Tooltip live/Toast 按钮与隐藏。
    fn overlay_semantics_modal_dialog_menu_tooltip_description_announcements_and_toast_buttons() {
        use crate::overlays::{Modal, Popup, Tooltip};
        let popup_trigger: Element<Msg> = pressable().role(Role::Button).name("打开菜单").into();
        let menu_item: Element<Msg> = pressable().role(Role::MenuItem).name("菜单项").into();
        let menu: Element<Msg> = FocusScope::new(VStack::new().child(menu_item))
            .role(Role::Menu)
            .name("操作菜单")
            .semantic_id("menu")
            .into();
        let popup: Element<Msg> = Popup::<Msg>::new(popup_trigger)
            .open(true)
            .content(menu)
            .into();
        let modal_button: Element<Msg> = pressable().role(Role::Button).name("确认").into();
        let modal: Element<Msg> =
            Modal::<Msg>::new("删除文件？", VStack::new().child(modal_button))
                .description("不可恢复")
                .open(true)
                .into();
        let tooltip_trigger: Element<Msg> = pressable().role(Role::Button).name("帮助").into();
        let tooltip: Element<Msg> = Tooltip::<Msg>::new(tooltip_trigger, "显示帮助").into();
        let root: Element<Msg> = VStack::new()
            .child(popup)
            .child(modal)
            .child(tooltip)
            .into();
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("窗口".to_owned());
        input.announcements = vec![
            SemanticAnnouncement {
                id: 7,
                text: "已保存".to_owned(),
                live: Live::Polite,
            },
            SemanticAnnouncement {
                id: 8,
                text: "删除失败".to_owned(),
                live: Live::Assertive,
            },
            SemanticAnnouncement {
                id: 9,
                text: "   ".to_owned(),
                live: Live::Polite,
            },
            SemanticAnnouncement {
                id: 10,
                text: "静默".to_owned(),
                live: Live::Off,
            },
        ];
        input.toast_buttons = vec![
            SemanticToastButton {
                id: 3,
                action: true,
                name: "撤销".to_owned(),
            },
            SemanticToastButton {
                id: 3,
                action: false,
                name: "关闭通知".to_owned(),
            },
        ];
        let runtime = build(&root, &input).expect("浮层语义树");
        let snapshot = runtime.snapshot();
        // 触发者 origin 用运行时 `/c` 槽位；Popup 内容按元素树子项 `/1`；Modal 内容 `/0`；Tooltip 触发者 `/c`。
        assert_eq!(
            runtime.node_for_origin("/0/c").map(NodeId::as_str),
            Some("window/button-1"),
            "Popup 触发者 origin 使用 /c 槽位"
        );
        assert_eq!(
            runtime.node_for_origin("/0/1").map(NodeId::as_str),
            Some("window/menu")
        );
        assert_eq!(
            runtime.node_for_origin("/0/1/c/0").map(NodeId::as_str),
            Some("window/menu-item-1")
        );
        assert_eq!(
            runtime.node_for_origin("/1").map(NodeId::as_str),
            Some("window/dialog-1")
        );
        assert_eq!(
            runtime.node_for_origin("/1/0/0").map(NodeId::as_str),
            Some("window/button-2")
        );
        assert_eq!(
            runtime.node_for_origin("/2/c").map(NodeId::as_str),
            Some("window/button-3"),
            "Tooltip 触发者 origin 使用 /c 槽位"
        );
        // 浮层触发者语义：expanded 按 Popup 的 open 注入；controls 指向内容语义根（Menu，非静态文本）。
        let popup_trigger = snapshot.node("window/button-1").expect("Popup 触发者");
        assert_eq!(
            popup_trigger.states.expanded,
            Some(true),
            "Popup 打开时触发者 expanded=true"
        );
        assert_eq!(
            popup_trigger.controls,
            vec![NodeId::new("window/menu")],
            "触发者 controls 指向浮层内容语义根 menu"
        );
        let menu = snapshot.node("window/menu").expect("菜单节点");
        assert_eq!(menu.role, Role::Menu);
        assert_eq!(menu.name.as_deref(), Some("操作菜单"));
        assert_eq!(menu.actions, vec![Action::Focus, Action::Dismiss]);
        let item = snapshot.node("window/menu-item-1").expect("菜单项");
        assert_eq!(item.role, Role::MenuItem);
        assert_eq!(item.name.as_deref(), Some("菜单项"));
        assert_eq!(item.actions, vec![Action::Invoke, Action::Focus]);
        let dialog = snapshot.node("window/dialog-1").expect("Dialog 节点");
        assert_eq!(dialog.role, Role::Dialog);
        assert_eq!(dialog.name.as_deref(), Some("删除文件？"));
        assert_eq!(dialog.description.as_deref(), Some("不可恢复"));
        assert!(dialog.states.modal);
        assert_eq!(dialog.actions, vec![Action::Dismiss]);
        assert_eq!(
            snapshot.modal().map(NodeId::as_str),
            Some("window/dialog-1")
        );
        let help = snapshot.node("window/button-3").expect("Tooltip 触发者");
        assert_eq!(help.name.as_deref(), Some("帮助"));
        assert_eq!(help.description.as_deref(), Some("显示帮助"));
        assert!(
            !snapshot
                .nodes()
                .iter()
                .any(|node| node.name.as_deref() == Some("显示帮助")),
            "Tooltip 文本只作 description，不建节点/不进焦点顺序"
        );
        let polite = snapshot
            .node("window/live-announcement-7")
            .expect("Polite 公告");
        assert_eq!(polite.role, Role::Text);
        assert_eq!(polite.name.as_deref(), Some("已保存"));
        assert_eq!(polite.states.live, Live::Polite);
        let assertive = snapshot
            .node("window/live-announcement-8")
            .expect("Assertive 公告");
        assert_eq!(assertive.states.live, Live::Assertive);
        assert!(snapshot.node("window/live-announcement-9").is_none());
        assert!(snapshot.node("window/live-announcement-10").is_none());
        let undo = snapshot
            .node("window/toast-action-3")
            .expect("Toast 动作按钮");
        assert_eq!(undo.role, Role::Button);
        assert_eq!(undo.name.as_deref(), Some("撤销"));
        assert_eq!(undo.actions, vec![Action::Invoke, Action::Focus]);
        let close = snapshot
            .node("window/toast-close-3")
            .expect("Toast 关闭按钮");
        assert_eq!(close.name.as_deref(), Some("关闭通知"));
        // hidden_origins 隐藏 Modal 整棵子树（Dialog 与内容都不进入语义树），Popup 触发者仍保留。
        let mut hidden = SemanticBuildInput {
            root_name: Some("窗口".to_owned()),
            ..SemanticBuildInput::default()
        };
        hidden.hidden_origins.insert("/1".to_owned());
        let runtime = build(&root, &hidden).expect("隐藏 Modal 子树");
        assert!(runtime.snapshot().node("window/dialog-1").is_none());
        assert!(
            !runtime
                .snapshot()
                .nodes()
                .iter()
                .any(|node| node.name.as_deref() == Some("确认")),
            "隐藏 Modal 后内容按钮不进入语义树"
        );
        assert!(runtime.snapshot().node("window/button-1").is_some());
    }

    #[test]
    fn popup_trigger_expanded_and_controls_follow_open_state_and_content_root() {
        use crate::overlays::Popup;
        let trigger: Element<Msg> = pressable().role(Role::Button).name("打开").into();
        let menu: Element<Msg> = FocusScope::new(VStack::new().child(text_body("项")))
            .role(Role::Menu)
            .name("菜单")
            .semantic_id("menu")
            .into();
        let popup: Element<Msg> = Popup::<Msg>::new(trigger).open(false).content(menu).into();
        // 关闭且内容被运行时隐藏（hidden_origins 隐藏 Popup 内容子树 `/1`；根即 Popup 时触发者 `/c`、内容 `/1`）：
        // expanded=false，controls 不指向不存在的节点（关系保持有效）。
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("窗口".to_owned());
        input.hidden_origins.insert("/1".to_owned());
        let runtime = build(&popup, &input).expect("关闭 Popup 语义树");
        let snapshot = runtime.snapshot();
        let trigger_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.name.as_deref() == Some("打开"))
            .expect("触发者节点");
        assert_eq!(trigger_node.states.expanded, Some(false));
        assert!(
            trigger_node.controls.is_empty(),
            "内容隐藏时 controls 省略（目标不存在会让关系诊断失败）"
        );
        assert!(
            snapshot.node("window/menu").is_none(),
            "关闭 Popup 内容隐藏"
        );
        // 打开（不隐藏内容）：expanded=true，controls 指向内容根 Menu。
        let open_input = SemanticBuildInput {
            root_name: Some("窗口".to_owned()),
            ..SemanticBuildInput::default()
        };
        let open_popup: Element<Msg> =
            Popup::<Msg>::new(pressable().role(Role::Button).name("打开"))
                .open(true)
                .content(
                    FocusScope::new(VStack::new().child(text_body("项")))
                        .role(Role::Menu)
                        .name("菜单")
                        .semantic_id("menu"),
                )
                .into();
        let runtime = build(&open_popup, &open_input).expect("打开 Popup 语义树");
        let snapshot = runtime.snapshot();
        let trigger_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.name.as_deref() == Some("打开"))
            .expect("触发者节点");
        assert_eq!(trigger_node.states.expanded, Some(true));
        assert_eq!(trigger_node.controls, vec![NodeId::new("window/menu")]);
        // 内容根只有静态文本（如 Popover 简单说明）：expanded 仍注入，controls 省略（静态文本不能作 controls 目标）。
        let text_popup: Element<Msg> =
            Popup::<Msg>::new(pressable().role(Role::Button).name("说明"))
                .open(true)
                .content(text_body("按发件人筛选"))
                .into();
        let runtime = build(&text_popup, &open_input).expect("Popover 文本内容语义树");
        let snapshot = runtime.snapshot();
        let trigger_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.name.as_deref() == Some("说明"))
            .expect("触发者节点");
        assert_eq!(trigger_node.states.expanded, Some(true));
        assert!(
            trigger_node.controls.is_empty(),
            "静态文本内容不作 controls 目标（关系类型规则）"
        );
    }

    #[test]
    fn component_attrs_supply_collection_range_and_popup_trigger_expanded_controls() {
        // 1) 进度/不确定进度：FocusScope::range 写入语义 range（value=None 表示不确定态）。
        let progress: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::Progress)
            .name("上传进度")
            .range(RangeValue::new(0.5, 0.0, 1.0))
            .into();
        let spinner: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::Progress)
            .name("加载中")
            .range(RangeValue::indeterminate(0.0, 1.0))
            .into();
        // 2) 集合位置：单选组的容器与项（setsize + 0 起索引）。
        let option = |label: &str, index: usize| -> Element<Msg> {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::RadioButton)
                .name(label)
                .checked(ToggleState::Off)
                .collection(Collection::item(3, index));
            pressable.into()
        };
        let group: Element<Msg> = FocusScope::new(
            VStack::<Msg>::new()
                .child(option("甲", 0))
                .child(option("乙", 1))
                .child(option("丙", 2)),
        )
        .role(Role::RadioGroup)
        .name("选项")
        .collection(Collection::container(3))
        .into();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(progress)
            .child(spinner)
            .child(group)
            .into();
        let runtime = build_ok(&root);
        let snapshot = runtime.snapshot();
        let progress = snapshot.node("window/progress-1").expect("Progress 节点");
        assert_eq!(progress.role, Role::Progress);
        assert_eq!(progress.name.as_deref(), Some("上传进度"));
        assert_eq!(progress.range, Some(RangeValue::new(0.5, 0.0, 1.0)));
        assert!(progress.actions.is_empty(), "Progress 无闭集动作");
        let spinner = snapshot.node("window/progress-2").expect("Spinner 节点");
        assert_eq!(spinner.name.as_deref(), Some("加载中"));
        assert_eq!(
            spinner.range,
            Some(RangeValue::indeterminate(0.0, 1.0)),
            "不定进度 value=None 表达不确定态"
        );
        let group = snapshot.node("window/radio-group-1").expect("单选组");
        assert_eq!(group.role, Role::RadioGroup);
        assert_eq!(group.name.as_deref(), Some("选项"));
        assert_eq!(group.collection, Some(Collection::container(3)));
        let first = snapshot.node("window/radio-button-1").expect("第一个选项");
        assert_eq!(first.role, Role::RadioButton);
        assert_eq!(first.name.as_deref(), Some("甲"));
        assert_eq!(first.collection, Some(Collection::item(3, 0)));
        assert_eq!(first.states.checked, Some(ToggleState::Off));
        assert_eq!(first.actions, vec![Action::Select, Action::Focus]);
        let third = snapshot.node("window/radio-button-3").expect("第三个选项");
        assert_eq!(third.collection, Some(Collection::item(3, 2)));
        // 3) 运行时 extras 的描述覆盖（失败图像「无法加载图片」路径）。
        let mut input = SemanticBuildInput::default();
        input.extras.insert(
            NodeId::new("window/progress-1"),
            SemanticNodeExtras {
                description: Some("无法加载图片".to_owned()),
                ..SemanticNodeExtras::default()
            },
        );
        let overridden = build(&root, &input).expect("extras 描述覆盖");
        assert_eq!(
            overridden
                .snapshot()
                .node("window/progress-1")
                .expect("Progress")
                .description
                .as_deref(),
            Some("无法加载图片")
        );
        // 4) Popup 触发者自动得到展开状态与 controls 关系（内容可见时），内容隐藏时只保留折叠态。
        let trigger: Pressable<Msg> = pressable()
            .role(Role::Button)
            .name("打开菜单")
            .semantic_id("trigger");
        // 选项语义（Select 展开内容同型）：selected/disabled/集合位置与动作。
        let list_option =
            |label: &str, selected: bool, disabled: bool, index: usize| -> Element<Msg> {
                let option: Pressable<Msg> = pressable()
                    .role(Role::ListBoxOption)
                    .name(label)
                    .selected(selected)
                    .disabled(disabled)
                    .collection(Collection::item(3, index));
                option.into()
            };
        let content: Element<Msg> = FocusScope::new(
            VStack::<Msg>::new()
                .child(list_option("甲", true, false, 0))
                .child(list_option("乙", false, true, 1))
                .child(list_option("丙", false, false, 2)),
        )
        .role(Role::ListBox)
        .name("选项列表")
        .collection(Collection::container(3))
        .semantic_id("listbox")
        .into();
        let popup: Element<Msg> = crate::overlays::Popup::new(trigger)
            .open(true)
            .content(content)
            .into();
        let root: Element<Msg> = VStack::<Msg>::new().child(popup).into();
        let open = build_ok(&root);
        let snapshot = open.snapshot();
        let trigger = snapshot.node("window/trigger").expect("触发者");
        assert_eq!(
            trigger.states.expanded,
            Some(true),
            "展开时触发者 expanded=true"
        );
        assert_eq!(
            trigger.controls,
            vec![NodeId::new("window/listbox")],
            "展开时触发者 controls 指向内容根"
        );
        let listbox = snapshot.node("window/listbox").expect("内容 ListBox");
        assert_eq!(listbox.role, Role::ListBox);
        assert_eq!(listbox.collection, Some(Collection::container(3)));
        let option = |name: &str| {
            snapshot
                .nodes()
                .iter()
                .find(|node| node.role == Role::ListBoxOption && node.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("缺少选项 {name}"))
        };
        let first = option("甲");
        assert_eq!(first.states.selected, Some(true), "选中项 selected=true");
        assert!(!first.states.disabled);
        assert_eq!(first.collection, Some(Collection::item(3, 0)));
        assert_eq!(first.actions, vec![Action::Select, Action::Focus]);
        let disabled = option("乙");
        assert!(disabled.states.disabled, "禁用项 disabled=true");
        assert_eq!(disabled.states.selected, Some(false));
        assert_eq!(disabled.collection, Some(Collection::item(3, 1)));
        assert_eq!(option("丙").collection, Some(Collection::item(3, 2)));
        let mut closed = SemanticBuildInput::default();
        closed.hidden_origins.insert("/0/1".to_owned());
        let closed = build(&root, &closed).expect("关闭状态语义树");
        let snapshot = closed.snapshot();
        let trigger = snapshot.node("window/trigger").expect("触发者");
        assert_eq!(
            trigger.states.expanded,
            Some(false),
            "关闭时触发者 expanded=false"
        );
        assert!(trigger.controls.is_empty(), "关闭时不建悬空 controls 关系");
        assert!(snapshot.node("window/listbox").is_none());
    }
}
