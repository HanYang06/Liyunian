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

/// `ActionHandler` 实现：复核可达/禁用/动作/只读后映射为命令并交给 sink。
struct SemanticDispatcher<'a, S: SemanticCommandSink> {
    pub(super) nodes: &'a BTreeMap<NodeId, crate::semantics::NodeSnapshot>,
    pub(super) sink: &'a mut S,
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
    pub(super) id: NodeId,
    pub(super) role: Role,
    pub(super) parent: Option<NodeId>,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    pub(super) states: States,
    /// 节点当前值文本（组合框等；由 Pressable 语义提供）。
    pub(super) value: Option<String>,
    pub(super) actions: Vec<Action>,
    pub(super) attrs: SemanticAttrs,
    pub(super) scope: String,
    /// 由语义构建层自动附加的 controls 目标（浮层触发者 → 内容根；已是全局 NodeId，不再走相对 id 解析）。
    pub(super) extra_controls: Vec<NodeId>,
}

/// 遍历期构建器状态。
struct Walker<'a, M: Clone + 'static> {
    pub(super) input: &'a SemanticBuildInput,
    pub(super) raw: Vec<RawSemanticNode>,
    pub(super) used: BTreeSet<NodeId>,
    pub(super) auto: BTreeMap<String, usize>,
    /// 元素身份路径 → 语义节点 id（与运行时 `access_key` 同一编码）。
    pub(super) origins: BTreeMap<String, NodeId>,
    /// 反向映射：语义节点 id → 元素身份路径。
    pub(super) node_origins: BTreeMap<NodeId, String>,
    /// 下一个语义节点要附着的描述（Tooltip 文本 → 触发者 description；由触发者子树的首个语义节点消费）。
    pub(super) pending_description: Option<String>,
    /// 下一个语义节点要注入的浮层触发者展开状态（`Popup` 的 `open` → 触发者子树内首个支持 expanded 的节点）。
    pub(super) pending_expanded: Option<bool>,
    pub(super) _marker: std::marker::PhantomData<M>,
}

#[allow(clippy::unused_self)]
impl<M: Clone + 'static> Walker<'_, M> {
    pub(super) fn push(&mut self, node: RawSemanticNode) {
        self.raw.push(node);
    }

    /// 记录一个已分配语义节点的元素身份路径。
    pub(super) fn record_origin(&mut self, path: &str, id: &NodeId) {
        self.origins.insert(path.to_owned(), id.clone());
        self.node_origins.insert(id.clone(), path.to_owned());
    }

    /// 元素身份路径是否落在 `hidden_origins` 的某个隐藏子树根之下（含自身）。
    pub(super) fn origin_hidden(&self, path: &str) -> bool {
        self.input
            .hidden_origins
            .iter()
            .any(|root| origin_within(path, root))
    }

    /// 取出（并清除）Tooltip 待附着描述，与节点已有描述合并（已有描述在前，以 `；` 分隔）。
    pub(super) fn take_description(&mut self, existing: Option<String>) -> Option<String> {
        let Some(tooltip) = self.pending_description.take() else {
            return existing;
        };
        match existing.filter(|text| !text.trim().is_empty()) {
            Some(description) => Some(format!("{description}；{tooltip}")),
            None => Some(tooltip),
        }
    }

    /// 分配全局语义 `NodeId`：显式 `semantic_id` 或按角色自动段；重复 id 是可读诊断。
    pub(super) fn alloc_id(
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
    pub(super) fn check_states(
        &self,
        id: &NodeId,
        role: Role,
        states: &States,
    ) -> Result<(), UiError> {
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
    pub(super) fn check_actions(
        &self,
        id: &NodeId,
        role: Role,
        actions: &[Action],
    ) -> Result<(), UiError> {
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
    pub(super) fn check_error_state(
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
    pub(super) fn walk(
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

    pub(super) fn walk_target(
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
    pub(super) fn emit_group(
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

    pub(super) fn emit_text(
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

    pub(super) fn emit_pressable(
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
    pub(super) fn emit_scroll(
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
    pub(super) fn push_scroll_node(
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
    pub(super) fn emit_text_input(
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

    pub(super) fn emit_focus_scope(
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
    pub(super) fn emit_split(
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
    pub(super) fn emit_split_divider(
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
    pub(super) fn emit_icon(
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
    pub(super) fn emit_image(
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
    pub(super) fn overlay_parent(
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
    pub(super) fn emit_popup(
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
    pub(super) fn emit_tooltip(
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
    pub(super) fn emit_modal(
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

mod root_id;
#[allow(unused_imports)]
pub(crate) use root_id::BoundsTable;
#[allow(unused_imports)]
pub(crate) use root_id::ROOT_ID;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticAnnouncement;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticBuildInput;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticCommand;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticCommandSink;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticFocusState;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticGeometry;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticNodeExtras;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticToastButton;
#[allow(unused_imports)]
pub(crate) use root_id::SemanticsRuntime;
#[allow(unused_imports)]
pub(crate) use root_id::build_semantics;
#[allow(unused_imports)]
pub(crate) use root_id::resolve_focus_state;
#[allow(unused_imports)]
pub(crate) use root_id::semantic_command;
