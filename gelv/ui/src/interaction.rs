//! 交互原语与元素语义附着：[`InteractionState`]、[`Pressable`]、[`FocusScope`] 与 [`SemanticId`] 相对标识。
//!
//! 本模块是 [component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §3.1（`Pressable<M>`）、
//! §3.2（`FocusScope<M>` 与 roving）、§6.6（语义 id、作用域与关系）与
//! [2026-12-27-element-runtime-contract.md](../../../docs/notes/2026-12-27/2026-12-27-element-runtime-contract.md) §5 `m4-interaction`
//! 行的平台无关实现：只描述交互、语义附着与视觉状态闭包，不接触 GPUI/窗口/绘制，不调用页面 `view`/`update`，
//! 也不接真实指针/键盘事件（由 `m4-host-runtime` 接线）。
//!
//! # 公开面
//!
//! - [`InteractionState`]：交给 `Pressable` 内容闭包的只读状态快照（`hovered`/`pressed`/`focus_visible`/`disabled`/
//!   `loading`/`selected`/`invalid`/`checked`/`expanded`，`Clone + Copy + Debug + Default`）。它与 crate 私有
//!   `state::InteractionState` 状态机同名但不同层：状态机是事件驱动的内部状态与过渡权重来源（`state` 模块保持
//!   私有），本类型是给组件闭包与语义推导用的公共快照；crate 内用别名 `state_layer` 区分。
//! - [`Pressable`]`<M>`：可激活原语。`new(content)` 接收视觉闭包（按 `InteractionState` 返回 `Element<M>`，只在
//!   挂载/重建或状态变化时求值，不调用页面 `view`/`update`）；链式设置语义角色/名称/描述、父层状态（`disabled`/
//!   `loading`/`selected`/`invalid`/`checked`/`expanded`）、`focusable`（默认 true）、`focus_radius`（圆角 token，
//!   焦点环形状由焦点/绘制子系统在窗口级焦点层绘制）、激活回调（`on_press(M)` / `on_press_with(impl Fn() -> M)`，
//!   两者互斥、后设者生效）与语义关系；经 `From`/`Into` 转成 `Element<M>`。
//! - [`FocusScope`]`<M>`：焦点作用域原语。包装内容 `Element<M>`，可设置 [`RovingFocus`] 配置（直接复用
//!   `focus` 模块的 `RovingFocus`/`RovingAxis`/`RovingActivation`，不定义第二套类型）、`trap(bool)` 模态陷阱、
//!   组语义角色/名称/描述与语义关系；经 `From`/`Into` 转成 `Element<M>`。
//! - 任意 `Element<M>` 的语义附着路径方法：`semantic_id`、`semantic_scope`、`labelled_by`、`described_by`、
//!   `error_message`、`controls`、`semantic_live(Live)`，返回包装后的元素（私有语义包装节点，`children()` 返回
//!   内部元素、`validate()` 继承内部校验）；多次调用逐层合并，不覆盖其它属性。相对 id 只保存，作用域前缀与关系
//!   解析由运行时完成。
//! - [`SemanticId`]（定义在 `semantics` 模块并根重导出）：非空、去空白后非空的相对标识，不得包含 `/`、空白或
//!   控制字符；`new -> Result<_, UiError>` 给可读中文错误，`From<&str>`/`From<String>` 非法值带 `#[track_caller]` panic。
//!
//! # crate 内接口（运行时/`m4-uia`/`m4-host-runtime` 消费）
//!
//! - 节点类型 `PressableNode<M>`/`FocusScopeNode<M>`/`SemanticWrapperNode<M>` 实现私有 `ElementNode<M>`，
//!   `Element::node().as_any().downcast_ref::<...>()` 或本模块的 `semantic_attrs_of(&Element<M>)` 读取；节点自身
//!   不产生诊断，静态校验递归进内容。
//! - `PressableNode::evaluate(&state)` 按给定公共 `InteractionState` 重新求值内容闭包；`evaluate_for(&transient)`
//!   先从 crate 私有 `state::InteractionState` 与本节点父层属性换算状态再求值。`children()` 返回创建节点时以
//!   Default 状态求值的基线子树（供静态校验与遍历），运行时用 `evaluate_for` 取实时子树。
//! - `PressableNode::activate() -> Activation<M>`：同步激活一次；`disabled` 或 `loading` 时 `accepted=false` 且不调用
//!   `on_press_with` 闭包、不产生消息；否则 `accepted=true`，`on_press_with` 闭包或 `on_press` 消息给出一条消息，
//!   两者都没设时为 `None`（无消息的激活）。
//! - `PressableNode::focus_role()` 把语义角色映射到 `focus::FocusRole`（`Button`/`ComboBox`→`Button`、`CheckBox`→
//!   `CheckBox`、`Switch`→`Switch`、`RadioButton`→`RadioButton`、`Tab`→`Tab`、`ListItem`→`ListItem`、`MenuItem`→
//!   `MenuItem`、`ListBoxOption`→`Option`；其余角色与未设角色返回 `None`，对应 `FocusRole::Other` 无键盘激活键），
//!   激活键由 `focus::KeyDispatcher` 的 `KeyCommand::Activate` 按该角色统一给出。
//! - `PressableNode::semantics(&transient) -> InteractiveSemantics`：只读语义描述（`role`/`name`/`description`/
//!   `states`/`actions`/`attrs`/`focusable`）；`FocusScopeNode::semantics() -> ScopeSemantics` 同理。运行时据此建
//!   `semantics::Node`（相对 id 加作用域前缀）并实现动作分发：可用动作按 `Role::allows` 过滤，语义动作与键盘/指针
//!   共用 `PressableNode::activate`。
//! - `FocusScopeNode::to_model_scope(ScopeId) -> focus::FocusScope`：给出 roving 配置与 `trap` 的挂载描述（`opener`/
//!   `initial` 由运行时按浮层/顺序补齐）；`roving()`/`is_trap()`/`content()` 供挂载使用。本模块不改 `focus` 语义。
//! - 状态层消费：crate 私有 `state::InteractionState` 仍是事件驱动状态源与 `StateWeights`/`paint_state` 的来源；
//!   `interaction_state_from_layer(&crate_state, checked, expanded)` 与 `PressableNode::target_state(&transient)`
//!   把状态机状态换算成公共 `InteractionState`，`state_weights(&InteractionState)` 把公共快照换算回五个视觉权重
//!   （供只持有公共快照的调用方）。`checked`/`expanded` 是父层属性，不在 crate 状态机里。
//!
//! # 关键决定
//!
//! - **未设 `role` 的 `Pressable`**：不产生语义节点（`semantics().role == None`）、`focus_role()` 返回 `None`（无键盘
//!   激活键，`FocusRole::Other`），但内容闭包、`focusable`、焦点环圆角、指针按下/释放与 `on_press`/`on_press_with`
//!   仍照常工作（纯指针可点的视觉区域，例如自定义图标按钮外壳由组件层显式设角色）。不默认成 `Button`：那会给未
//!   声明用途的容器/自绘区域凭空加 Invoke 动作与 Enter/Space 激活键，语义与键盘行为都不诚实；组件契约要求语义
//!   角色按行为显式选择。
//! - **`InteractionState::expanded()`**：契约 §3.1 的方法清单列了 `checked()` 而未列 `expanded()`；按 lead 的派发
//!   要求把父层 `expanded` 属性一并放进公共状态快照（只增访问器，不改既有名字），因为 ComboBox/下拉按钮的内容
//!   闭包同样需要按展开态选视觉语义。
//! - **`pressed` 不写入语义 `States.pressed`**：普通按钮不是切换按钮；把瞬时按下暴露成语义 pressed 会让 UIA
//!   误以为按钮具有 Toggle 模式。按下视觉由公共 `InteractionState::pressed()` 与状态层权重表达；可切换按钮以后
//!   如需语义 pressed 再按其属性补（`States.pressed` 字段本身保留可用）。
//! - **语义动作**：`Button` → `Invoke`（显式 `checked` 时加 `Toggle`；`expanded` 只写语义 `expanded` 状态，不产生
//!   动作，因为 `Role::allows` 对 Button 只允许 Invoke/Toggle/Focus）；`CheckBox`/`Switch` → `Toggle`；
//!   `RadioButton`/`Tab`/`ListBoxOption` → `Select`；`ListItem` → `Select`+`Invoke`；
//!   `MenuItem` → `Invoke`；`ComboBox` → `Expand`/`Collapse`（`expanded` 未设按折叠）；`focusable` 为真且角色允许时
//!   追加 `Focus`；全部再经 `Role::allows` 过滤，与语义模型的动作兼容表一致。
//! - **语义状态**：`disabled`/`invalid`/`busy`（= loading）直接来自快照；`checked` 对 `CheckBox`/`Switch`/`RadioButton`
//!   总是 `Some`（默认 `Off`），`Button` 仅显式设置时 `Some`；`selected` 对 `ListItem`/`Tab`/`ListBoxOption` 总是
//!   `Some(bool)`；`expanded` 在显式设置或 `ComboBox` 角色时 `Some(bool)`；`live` 来自 `semantic_live` 附着。
//! - **`SemanticId` 校验**：只拒绝会破坏相对路径或可读性的字符（空/仅空白、`/`、空白/控制字符），不强制小写——
//!   §6.6 的小写/数字/连字符是约定而非硬校验；错误消息可读（`UiError`），`From` 便捷入口带调用位置 panic。
//! - **多次语义附着**：每次调用包一层私有语义包装节点（相对 id 只保存，不在元素层拼作用域）；运行时用
//!   `semantic_attrs_of` 从内到外合并——`semantic_id`/`labelled_by`/`error_message`/`semantic_live` 后者覆盖，
//!   `described_by`/`controls` 追加去重，`semantic_scope` 置位。`Pressable`/`FocusScope` 的同名 builder 写入节点
//!   自身属性、不再包一层。
//! - **`on_press` 与 `on_press_with`**：两者写同一个“激活回调”槽位，后设置者替换前者（不会同时触发两条消息）；
//!   `on_press_with` 每次激活同步调用一次，只在 `accepted=true` 时调用。

#![allow(
    clippy::too_many_lines,
    clippy::module_name_repetitions,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use,
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    clippy::struct_excessive_bools,
    clippy::doc_markdown
)]

use std::any::Any;
use std::slice;

use gelv_token::{Length, Token};

use crate::element::{Element, ElementNode};
use crate::focus::{FocusRole, RovingFocus, ScopeId};
use crate::semantics::{
    Action, Collection, Live, RangeValue, Role, SemanticId, States, ToggleState,
};
use crate::state as state_layer;
use crate::text_input::{TextInputNode, TextInputState};

/// 组件内容闭包与语义推导使用的只读交互状态快照（公共类型；与 crate 私有 `state::InteractionState` 不同层）。
///
/// `Default` 表示静止挂载态：全部短暂状态为 false、`checked` 为 [`ToggleState::Off`]、`expanded` 为 false。
/// 它只由运行时/本模块构造并交给 `Pressable` 内容闭包，页面与组件闭包只读。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractionState {
    hovered: bool,
    pressed: bool,
    focus_visible: bool,
    disabled: bool,
    loading: bool,
    selected: bool,
    invalid: bool,
    checked: ToggleState,
    expanded: bool,
}

impl Default for InteractionState {
    fn default() -> Self {
        Self {
            hovered: false,
            pressed: false,
            focus_visible: false,
            disabled: false,
            loading: false,
            selected: false,
            invalid: false,
            checked: ToggleState::Off,
            expanded: false,
        }
    }
}

impl InteractionState {
    /// 指针当前是否悬停在命中区内。
    #[must_use]
    pub fn hovered(&self) -> bool {
        self.hovered
    }

    /// 当前是否处于按下状态（与 hovered 独立；指针拖出后为 false）。
    #[must_use]
    pub fn pressed(&self) -> bool {
        self.pressed
    }

    /// 焦点环是否可见（键盘/辅助技术/程序化来源为 true，指针来源为 false）。
    #[must_use]
    pub fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    /// 是否禁用（父层属性或状态机禁用；禁用时不激活、不产生语义动作）。
    #[must_use]
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// 是否加载中（父层属性或状态机 loading；加载中不激活，但保留焦点与悬停）。
    #[must_use]
    pub fn loading(&self) -> bool {
        self.loading
    }

    /// 是否选中（父层属性或状态机选中）。
    #[must_use]
    pub fn selected(&self) -> bool {
        self.selected
    }

    /// 是否校验失败（父层属性或状态机 invalid）。
    #[must_use]
    pub fn invalid(&self) -> bool {
        self.invalid
    }

    /// 勾选/单选状态（父层 `checked(ToggleState)`）；默认 [`ToggleState::Off`]。
    #[must_use]
    pub fn checked(&self) -> ToggleState {
        self.checked
    }

    /// 展开状态（父层 `expanded(bool)`）；默认 false。
    ///
    /// 契约 §3.1 的方法清单未列此项；按 lead 派发要求把 `expanded` 一并放进快照（只增访问器）。
    #[must_use]
    pub fn expanded(&self) -> bool {
        self.expanded
    }

    /// crate 内：从状态层的状态机状态与本节点父层属性（`checked`/`expanded`）换算公共状态快照。
    pub(crate) fn from_layer(
        state: &state_layer::InteractionState,
        checked: ToggleState,
        expanded: bool,
    ) -> Self {
        Self {
            hovered: state.hovered(),
            pressed: state.pressed(),
            focus_visible: state.focus_visible(),
            disabled: state.disabled(),
            loading: state.loading(),
            selected: state.selected(),
            invalid: state.invalid(),
            checked,
            expanded,
        }
    }
}

/// crate 内：`Pressable` 一次激活的结果（`accepted=false` 表示被 disabled/loading 拒绝，闭包未被调用）。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Activation<M> {
    /// 是否接受本次激活（disabled/loading 时为 false）。
    pub(crate) accepted: bool,
    /// 激活产生的消息（无回调或未接受时为 None）。
    pub(crate) message: Option<M>,
}

/// crate 内：元素与交互节点上的语义附着属性（相对 id 只保存，不在这里拼作用域前缀）。
///
/// `collection`/`range` 是节点级附加语义输入（集合位置与数值/范围值）：写在 `Pressable`/`FocusScope`/
/// 任意 `Element` 的语义附加上，由语义构建层合并进 `semantics::Node`（运行时 `Extras` 覆盖同一字段）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SemanticAttrs {
    /// 节点自身的相对语义 id（`semantic_id`）。
    pub(crate) id: Option<SemanticId>,
    /// 是否在此处开启新的语义作用域（`semantic_scope`）；运行时用它切分相对 id 的命名空间。
    pub(crate) scope: bool,
    /// 标签节点（aria-labelledby）。
    pub(crate) labelled_by: Option<SemanticId>,
    /// 描述节点（aria-describedby；多次调用按顺序累积去重）。
    pub(crate) described_by: Vec<SemanticId>,
    /// 错误消息节点（aria-errormessage）。
    pub(crate) error_message: Option<SemanticId>,
    /// 被控制/弹出节点（aria-controls；多次调用按顺序累积去重）。
    pub(crate) controls: Vec<SemanticId>,
    /// 实时播报等级（`semantic_live`）。
    pub(crate) live: Option<Live>,
    /// 显式可访问名称（文本输入原语的 `name`；未设时由语义构建按 `labelled_by` 标签文本派生）。
    pub(crate) name: Option<String>,
    /// 集合位置（列表/选项/标签/单选组容器与项的 setsize/posinset；0 起索引）。
    pub(crate) collection: Option<Collection>,
    /// 数值/范围值（进度/滑块；`value=None` 表示不确定态）。
    pub(crate) range: Option<RangeValue>,
}

impl SemanticAttrs {
    /// 以内层属性为底、本层（外层）覆盖合并：`id`/`labelled_by`/`error_message`/`live` 后者覆盖，
    /// `described_by`/`controls` 追加去重，`scope` 取或。
    fn over(&self, inner: &Self) -> Self {
        let mut merged = inner.clone();
        if let Some(id) = &self.id {
            merged.id = Some(id.clone());
        }
        merged.scope |= self.scope;
        if let Some(labelled_by) = &self.labelled_by {
            merged.labelled_by = Some(labelled_by.clone());
        }
        for described in &self.described_by {
            if !merged.described_by.contains(described) {
                merged.described_by.push(described.clone());
            }
        }
        if let Some(error_message) = &self.error_message {
            merged.error_message = Some(error_message.clone());
        }
        for controlled in &self.controls {
            if !merged.controls.contains(controlled) {
                merged.controls.push(controlled.clone());
            }
        }
        if let Some(live) = self.live {
            merged.live = Some(live);
        }
        if let Some(name) = &self.name {
            merged.name = Some(name.clone());
        }
        if let Some(collection) = self.collection {
            merged.collection = Some(collection);
        }
        if let Some(range) = self.range {
            merged.range = Some(range);
        }
        merged
    }
}

/// 语义附着包装节点：把一组语义属性包在内部元素外，`children()` 返回内部元素（静态校验与遍历继承），
/// 属性由 [`semantic_attrs_of`] 从内到外合并读取。
pub(crate) struct SemanticWrapperNode<M: Clone + 'static> {
    attrs: SemanticAttrs,
    inner: Element<M>,
}

impl<M: Clone + 'static> SemanticWrapperNode<M> {
    /// 语义包装层合并进来的属性（运行时挂载时记录到内部元素身份，供后续语义树构建）。
    #[allow(dead_code)] // 运行时 LowerHook 下一步消费。
    pub(crate) fn attrs(&self) -> &SemanticAttrs {
        &self.attrs
    }

    /// 被包装的内部元素（运行时据此继续 lowering/挂载）。
    #[allow(dead_code)] // 运行时 LowerHook 下一步消费。
    pub(crate) fn inner(&self) -> &Element<M> {
        &self.inner
    }
}

impl<M: Clone + 'static> ElementNode<M> for SemanticWrapperNode<M> {
    fn children(&self) -> &[Element<M>] {
        slice::from_ref(&self.inner)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "semantic"
    }
}

impl<M: Clone + 'static> Element<M> {
    /// 为元素附加相对语义 id；作用域前缀与唯一性由运行时按 `semantic_scope` 与树结构补齐。
    #[must_use]
    pub fn semantic_id(self, id: impl Into<SemanticId>) -> Self {
        let attrs = SemanticAttrs {
            id: Some(id.into()),
            ..SemanticAttrs::default()
        };
        self.with_semantic_attrs(attrs)
    }

    /// 标记此元素开启新的语义作用域：其后代的相对语义 id 以该作用域路径为前缀（由运行时解析）。
    #[must_use]
    pub fn semantic_scope(self) -> Self {
        let attrs = SemanticAttrs {
            scope: true,
            ..SemanticAttrs::default()
        };
        self.with_semantic_attrs(attrs)
    }

    /// 关联标签节点（aria-labelledby；相对当前语义作用域的 id）。
    #[must_use]
    pub fn labelled_by(self, id: impl Into<SemanticId>) -> Self {
        let attrs = SemanticAttrs {
            labelled_by: Some(id.into()),
            ..SemanticAttrs::default()
        };
        self.with_semantic_attrs(attrs)
    }

    /// 关联描述节点（aria-describedby）；多次调用按顺序累积，重复 id 只保留第一次。
    #[must_use]
    pub fn described_by(self, id: impl Into<SemanticId>) -> Self {
        let mut attrs = SemanticAttrs::default();
        attrs.described_by.push(id.into());
        self.with_semantic_attrs(attrs)
    }

    /// 关联错误消息节点（aria-errormessage）。
    #[must_use]
    pub fn error_message(self, id: impl Into<SemanticId>) -> Self {
        let attrs = SemanticAttrs {
            error_message: Some(id.into()),
            ..SemanticAttrs::default()
        };
        self.with_semantic_attrs(attrs)
    }

    /// 关联被控制/弹出节点（aria-controls）；多次调用按顺序累积，重复 id 只保留第一次。
    #[must_use]
    pub fn controls(self, id: impl Into<SemanticId>) -> Self {
        let mut attrs = SemanticAttrs::default();
        attrs.controls.push(id.into());
        self.with_semantic_attrs(attrs)
    }

    /// 设置实时播报等级（live region）。
    #[must_use]
    pub fn semantic_live(self, live: Live) -> Self {
        let attrs = SemanticAttrs {
            live: Some(live),
            ..SemanticAttrs::default()
        };
        self.with_semantic_attrs(attrs)
    }

    /// 用一层私有语义包装节点包住当前元素（`Pressable`/`FocusScope` 自身不调用这里，它们写节点属性）。
    fn with_semantic_attrs(self, attrs: SemanticAttrs) -> Self {
        Element::from_node(SemanticWrapperNode { attrs, inner: self })
    }
}

/// crate 内：读取元素自身（含嵌套语义包装层）的合并语义属性；`Pressable`/`FocusScope`/`TextInput` 节点自身
/// 属性也是该合并链的底层。相对 id 只原样返回，不解析作用域前缀与关系目标。
#[allow(dead_code)] // 运行时/语义桥随后续任务消费；当前切片由单元测试覆盖。
pub(crate) fn semantic_attrs_of<M: Clone + 'static>(element: &Element<M>) -> SemanticAttrs {
    let node = element.node();
    if let Some(wrapper) = node.as_any().downcast_ref::<SemanticWrapperNode<M>>() {
        return wrapper.attrs.over(&semantic_attrs_of(&wrapper.inner));
    }
    if let Some(pressable) = node.as_any().downcast_ref::<PressableNode<M>>() {
        return pressable.attrs.clone();
    }
    if let Some(scope) = node.as_any().downcast_ref::<FocusScopeNode<M>>() {
        return scope.attrs.clone();
    }
    if let Some(input) = node.as_any().downcast_ref::<TextInputNode<M>>() {
        return input.semantic_attrs().clone();
    }
    SemanticAttrs::default()
}

/// 可激活原语：把内容闭包、语义描述、父层状态与激活回调收拢成一个 [`Element`] 节点。
///
/// 用 [`Pressable::new`] 构造后链式设置属性，再经 `From`/`Into` 转成 `Element<M>`。节点类型
/// `PressableNode` 保持 crate 私有；页面只拿到不透明元素。
pub struct Pressable<M: Clone + 'static> {
    content: Box<dyn Fn(InteractionState) -> Element<M>>,
    role: Option<Role>,
    name: Option<String>,
    description: Option<String>,
    disabled: bool,
    loading: bool,
    selected: bool,
    invalid: bool,
    required: bool,
    read_only: bool,
    value: Option<String>,
    checked: ToggleState,
    checked_explicit: bool,
    expanded: Option<bool>,
    focusable: bool,
    focus_radius: Option<Token<Length>>,
    on_press: Option<M>,
    on_press_with: Option<Box<dyn Fn() -> M>>,
    /// 激活时把焦点交给该文本输入（标签点击聚焦控件；不产生消息）。
    focus_text_input: Option<TextInputState>,
    /// 激活时把焦点移到同一容器内之后的下一个启用可聚焦目标（非文本控件标签点击聚焦控件；不产生消息）。
    focus_next: bool,
    attrs: SemanticAttrs,
}

impl<M: Clone + 'static> Pressable<M> {
    /// 由交互状态到视觉子树的构建函数；状态变化时只重新求值这棵子树，不调用页面 `view`/`update`。
    #[must_use]
    pub fn new(content: impl Fn(InteractionState) -> Element<M> + 'static) -> Self {
        Self {
            content: Box::new(content),
            role: None,
            name: None,
            description: None,
            disabled: false,
            loading: false,
            selected: false,
            invalid: false,
            required: false,
            read_only: false,
            value: None,
            checked: ToggleState::Off,
            checked_explicit: false,
            expanded: None,
            focusable: true,
            focus_radius: None,
            on_press: None,
            on_press_with: None,
            focus_text_input: None,
            focus_next: false,
            attrs: SemanticAttrs::default(),
        }
    }

    /// 语义角色（`Button`/`CheckBox`/`Switch`/`RadioButton`/`Tab`/`ListItem`/`MenuItem`/`ListBoxOption` 等）；
    /// 激活键、语义动作与状态由角色决定。未设角色时不产生语义节点、无键盘激活键，见模块文档。
    #[must_use]
    pub fn role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    /// 可访问名称（图标按钮等无可见文本的控件必须显式给出）。
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// 补充描述；不替代名称。
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// 父层传入的禁用状态；禁用时不激活、不发消息、不产生可触发动作的语义（语义节点保留并标 `disabled`）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 父层传入的加载状态；加载中不激活，但保留焦点与语义节点（`busy`）。
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// 父层传入的选中状态（`ListItem`/`Tab`/`ListBoxOption` 映射到语义 `selected`）。
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// 父层传入的校验失败状态（映射到语义 `invalid`）。
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// 勾选/单选状态（`CheckBox`/`Switch`/`RadioButton` 总是暴露；`Button` 仅显式设置时暴露）。
    #[must_use]
    pub fn checked(mut self, checked: ToggleState) -> Self {
        self.checked = checked;
        self.checked_explicit = true;
        self
    }

    /// 是否参与 Tab 焦点顺序；默认 true。位于 roving 焦点组中的项由组接管。
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// 焦点环形状（圆角 token）；由焦点子系统在窗口级焦点层绘制，避免被父级裁剪。
    /// 默认跟随内容 `Box` 的圆角（由运行时从布局结果读取）。
    #[must_use]
    pub fn focus_radius(mut self, radius: Token<Length>) -> Self {
        self.focus_radius = Some(radius);
        self
    }

    /// 激活时发出的消息值；disabled/loading 时不发。与 [`Self::on_press_with`] 写同一个激活槽位，
    /// 后设置者生效。
    #[must_use]
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self.on_press_with = None;
        self
    }

    /// 需要先写交互句柄再发消息时使用：闭包在 UI 线程同步执行并返回消息，每次激活调用一次，
    /// 只允许改交互句柄/组件内部短暂状态。与 [`Self::on_press`] 写同一个激活槽位，后设置者生效；
    /// disabled/loading 时不调用。
    #[must_use]
    pub fn on_press_with(mut self, action: impl Fn() -> M + 'static) -> Self {
        self.on_press_with = Some(Box::new(action));
        self.on_press = None;
        self
    }

    /// 激活时把焦点交给给定的文本输入句柄（标签点击聚焦控件）：不发送消息、不改变文本，只在
    /// 控件未禁用时生效；配合 `focusable(false)` 使用（标签不进入 Tab 顺序与语义节点）。
    #[must_use]
    pub fn focus_text_input(mut self, state: TextInputState) -> Self {
        self.focus_text_input = Some(state);
        self
    }

    /// 激活时把焦点移到同一容器内之后的下一个启用可聚焦目标（字段标签点击聚焦控件用：不产生消息、
    /// 不打开/提交控件；配合 `focusable(false)` 使用，标签不进入 Tab 顺序与语义节点）。
    #[must_use]
    pub fn focus_next(mut self, focus_next: bool) -> Self {
        self.focus_next = focus_next;
        self
    }

    /// 相对语义 id（相对当前语义作用域，见组件契约 §6.6）。
    #[must_use]
    pub fn semantic_id(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.id = Some(id.into());
        self
    }

    /// 关联标签节点（相对当前语义作用域的 id）。
    #[must_use]
    pub fn labelled_by(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.labelled_by = Some(id.into());
        self
    }

    /// 关联描述节点；按调用顺序累积，重复 id 只保留第一次。
    #[must_use]
    pub fn described_by(mut self, id: impl Into<SemanticId>) -> Self {
        let id = id.into();
        if !self.attrs.described_by.contains(&id) {
            self.attrs.described_by.push(id);
        }
        self
    }

    /// 关联错误消息节点。
    #[must_use]
    pub fn error_message(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.error_message = Some(id.into());
        self
    }

    /// 关联被控制/弹出节点；按调用顺序累积，重复 id 只保留第一次。
    #[must_use]
    pub fn controls(mut self, id: impl Into<SemanticId>) -> Self {
        let id = id.into();
        if !self.attrs.controls.contains(&id) {
            self.attrs.controls.push(id);
        }
        self
    }

    /// 集合位置（列表容器/项的 setsize 与 0 起索引；`Collection::container`/`Collection::item`）。
    #[must_use]
    pub fn collection(mut self, collection: Collection) -> Self {
        self.attrs.collection = Some(collection);
        self
    }

    /// 数值/范围值（进度条/滑块；`RangeValue::indeterminate` 表示不确定态）。
    #[must_use]
    pub fn range(mut self, range: RangeValue) -> Self {
        self.attrs.range = Some(range);
        self
    }

    /// 父层传入的必填状态（映射到语义 `required`；表单控件与组合框用，不改变激活行为）。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// 父层传入的只读状态（映射到语义 `read_only`；当前语义校验允许组合框与文本输入）。
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// 当前值文本（组合框等；映射到语义 `value`，不替代可访问名称）。
    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// 展开状态；设置后进入公共 [`InteractionState::expanded`] 与语义 `expanded`（`Button`/`ComboBox` 等）。
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// 创建节点时求值基线的初始状态：全部短暂状态为 false，父层属性按本节点设置。
    fn baseline_state(&self) -> InteractionState {
        InteractionState {
            hovered: false,
            pressed: false,
            focus_visible: false,
            disabled: self.disabled,
            loading: self.loading,
            selected: self.selected,
            invalid: self.invalid,
            checked: self.checked,
            expanded: self.expanded.unwrap_or(false),
        }
    }
}

impl<M: Clone + 'static> From<Pressable<M>> for Element<M> {
    fn from(pressable: Pressable<M>) -> Self {
        let baseline = {
            let state = pressable.baseline_state();
            let content = pressable.content.as_ref();
            content(state)
        };
        Element::from_node(PressableNode {
            content: pressable.content,
            role: pressable.role,
            name: pressable.name,
            description: pressable.description,
            disabled: pressable.disabled,
            loading: pressable.loading,
            selected: pressable.selected,
            invalid: pressable.invalid,
            required: pressable.required,
            read_only: pressable.read_only,
            value: pressable.value,
            checked: pressable.checked,
            checked_explicit: pressable.checked_explicit,
            expanded: pressable.expanded,
            focusable: pressable.focusable,
            focus_radius: pressable.focus_radius,
            on_press: pressable.on_press,
            on_press_with: pressable.on_press_with,
            focus_text_input: pressable.focus_text_input,
            focus_next: pressable.focus_next,
            attrs: pressable.attrs,
            baseline,
        })
    }
}

/// crate 内：`Pressable<M>` 转成的元素节点（由运行时/语义桥 downcast 读取与求值）。
#[allow(dead_code)] // 运行时/语义桥随后续任务消费；当前切片由单元测试覆盖。
pub(crate) struct PressableNode<M: Clone + 'static> {
    content: Box<dyn Fn(InteractionState) -> Element<M>>,
    role: Option<Role>,
    name: Option<String>,
    description: Option<String>,
    disabled: bool,
    loading: bool,
    selected: bool,
    invalid: bool,
    required: bool,
    read_only: bool,
    value: Option<String>,
    checked: ToggleState,
    checked_explicit: bool,
    expanded: Option<bool>,
    focusable: bool,
    focus_radius: Option<Token<Length>>,
    on_press: Option<M>,
    on_press_with: Option<Box<dyn Fn() -> M>>,
    /// 激活时移交焦点的文本输入句柄（标签点击聚焦；不产生消息）。
    focus_text_input: Option<TextInputState>,
    /// 激活时是否把焦点移到同一容器内之后的下一个启用可聚焦目标（标签点击聚焦控件）。
    focus_next: bool,
    attrs: SemanticAttrs,
    /// 创建节点时以“Default + 父层属性”求值的内容基线（静态校验与遍历用；运行时用 `evaluate_for` 实时求值）。
    baseline: Element<M>,
}

impl<M: Clone + 'static> ElementNode<M> for PressableNode<M> {
    fn children(&self) -> &[Element<M>] {
        slice::from_ref(&self.baseline)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "pressable"
    }
}

#[allow(dead_code)] // 运行时/语义桥随后续任务消费；当前切片由单元测试覆盖。
impl<M: Clone + 'static> PressableNode<M> {
    /// 节点自身附着的语义属性（相对 id 原样保存）。
    pub(crate) fn attrs(&self) -> &SemanticAttrs {
        &self.attrs
    }

    /// 语义角色；未设角色时为 None（不产生语义节点）。
    pub(crate) fn role(&self) -> Option<Role> {
        self.role
    }

    /// 映射到焦点子系统的激活键角色；未设或未覆盖的角色返回 None（运行时按 `FocusRole::Other` 注册）。
    pub(crate) fn focus_role(&self) -> Option<FocusRole> {
        self.role.and_then(focus_role_for)
    }

    /// 是否声明参与 Tab 焦点顺序（默认 true；禁用/加载不在这里改写，运行时用语义 `states` 决定）。
    pub(crate) fn is_focusable(&self) -> bool {
        self.focusable
    }

    /// 激活时要移交焦点的文本输入句柄（标签点击聚焦控件；`None` 表示普通激活）。
    pub(crate) fn focus_text_input(&self) -> Option<&TextInputState> {
        self.focus_text_input.as_ref()
    }

    /// 激活时是否把焦点移到同一容器内之后的下一个启用可聚焦目标（标签点击聚焦控件）。
    pub(crate) fn focus_next(&self) -> bool {
        self.focus_next
    }

    /// 父层声明的禁用状态。
    pub(crate) fn is_disabled(&self) -> bool {
        self.disabled
    }

    /// 父层声明的加载状态。
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    /// 焦点环圆角的 token 句柄（未设时运行时跟随内容 `Box` 的圆角）。
    pub(crate) fn focus_radius(&self) -> Option<Token<Length>> {
        self.focus_radius
    }

    /// 可访问名称。
    pub(crate) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// 补充描述。
    pub(crate) fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// 把 crate 私有状态机的瞬时状态与本节点父层属性（disabled/loading/selected/invalid/checked/expanded）
    /// 合成公共 [`InteractionState`]；不修改状态机本身。
    pub(crate) fn target_state(
        &self,
        transient: &state_layer::InteractionState,
    ) -> InteractionState {
        let mut state =
            InteractionState::from_layer(transient, self.checked, self.expanded.unwrap_or(false));
        state.disabled |= self.disabled;
        state.loading |= self.loading;
        state.selected |= self.selected;
        state.invalid |= self.invalid;
        state
    }

    /// 以给定公共状态重新求值内容闭包（不调用页面 `view`/`update`）。
    pub(crate) fn evaluate(&self, state: &InteractionState) -> Element<M> {
        (self.content)(*state)
    }

    /// 从 crate 私有状态机的瞬时状态求值当前视觉子树（先换算状态再调用 [`Self::evaluate`]）。
    pub(crate) fn evaluate_for(&self, transient: &state_layer::InteractionState) -> Element<M> {
        let state = self.target_state(transient);
        self.evaluate(&state)
    }

    /// 同步激活一次：disabled/loading 时 `accepted=false` 且不调用闭包、不发消息；否则 `on_press_with`
    /// 闭包调用一次，或给出 `on_press` 消息；都没设时 `message=None`（无消息的激活）。
    pub(crate) fn activate(&self) -> Activation<M> {
        if self.disabled || self.loading {
            return Activation {
                accepted: false,
                message: None,
            };
        }
        let message = if let Some(action) = &self.on_press_with {
            Some(action())
        } else {
            self.on_press.clone()
        };
        Activation {
            accepted: true,
            message,
        }
    }

    /// 语义描述（供运行时/`m4-uia` 建 `semantics::Node` 与分发动作）；`transient` 只影响状态字段。
    pub(crate) fn semantics(
        &self,
        transient: &state_layer::InteractionState,
    ) -> InteractiveSemantics {
        let state = self.target_state(transient);
        InteractiveSemantics {
            role: self.role,
            name: self.name.clone(),
            description: self.description.clone(),
            value: self.value.clone(),
            states: self.derive_states(&state),
            actions: self.derive_actions(),
            attrs: self.attrs.clone(),
            focusable: self.focusable,
        }
    }

    /// 按角色与属性推导可用语义动作，再经 `Role::allows` 过滤、按 `Action::ALL` 顺序排列。
    fn derive_actions(&self) -> Vec<Action> {
        let Some(role) = self.role else {
            return Vec::new();
        };
        let mut actions: Vec<Action> = Vec::new();
        match role {
            Role::Button => {
                actions.push(Action::Invoke);
                if self.checked_explicit {
                    actions.push(Action::Toggle);
                }
                // expanded 只写语义状态：Role::allows 对 Button 不允许 Expand/Collapse（只有 ComboBox 允许），
                // 这里不再推入动作，保留状态字段表达「可展开按钮当前展开与否」。
            }
            Role::CheckBox | Role::Switch => actions.push(Action::Toggle),
            Role::RadioButton | Role::Tab | Role::ListBoxOption => actions.push(Action::Select),
            Role::ListItem => {
                actions.push(Action::Select);
                actions.push(Action::Invoke);
            }
            Role::ComboBox => actions.push(if self.expanded.unwrap_or(false) {
                Action::Collapse
            } else {
                Action::Expand
            }),
            // MenuItem 与未覆盖角色先给 Invoke，再经 Role::allows 过滤（MenuItem 保留 Invoke，其余通常被过滤）。
            _ => actions.push(Action::Invoke),
        }
        if self.focusable {
            actions.push(Action::Focus);
        }
        actions.retain(|action| role.allows(*action));
        actions.sort_by_key(|action| Action::ALL.iter().position(|candidate| candidate == action));
        actions.dedup();
        actions
    }

    /// 按角色与公共状态推导语义状态：disabled/invalid/busy 来自快照，checked/selected/expanded 按角色
    /// 与父层属性；`pressed` 不写（普通按钮不是切换按钮），`focused` 留空由运行时填。`live` 取节点自身
    /// 属性（`Pressable`/`FocusScope` 没有 `semantic_live` builder，外层 `Element::semantic_live` 由运行时
    /// 合并 `semantic_attrs_of` 后写入 `States.live`）。
    fn derive_states(&self, state: &InteractionState) -> States {
        let mut states = States {
            disabled: state.disabled,
            invalid: state.invalid,
            required: self.required,
            read_only: self.read_only,
            busy: state.loading,
            live: self.attrs.live.unwrap_or_default(),
            ..States::default()
        };
        states.checked = match self.role {
            Some(Role::CheckBox | Role::Switch | Role::RadioButton) => Some(state.checked),
            Some(Role::Button) => self.checked_explicit.then_some(state.checked),
            _ => None,
        };
        states.selected = match self.role {
            Some(Role::ListItem | Role::Tab | Role::ListBoxOption) => Some(state.selected),
            _ => None,
        };
        states.expanded = match (self.expanded, self.role) {
            (Some(expanded), _) => Some(expanded),
            (None, Some(Role::ComboBox)) => Some(false),
            _ => None,
        };
        states
    }
}

/// crate 内：`Pressable` 节点的只读语义描述（运行时据此建 `semantics::Node`、实现动作分发与焦点注册）。
#[allow(dead_code)] // 运行时/语义桥随后续任务消费；当前切片由单元测试覆盖。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InteractiveSemantics {
    /// 语义角色；未设角色时为 None（不产生语义节点）。
    pub(crate) role: Option<Role>,
    /// 可访问名称。
    pub(crate) name: Option<String>,
    /// 补充描述。
    pub(crate) description: Option<String>,
    /// 当前值文本（组合框等；`Node::value`）。
    pub(crate) value: Option<String>,
    /// 语义状态（disabled/invalid/busy/required/read_only/checked/selected/expanded/live 等；`pressed`/`focused`
    /// 留空由运行时补）。
    pub(crate) states: States,
    /// 可用动作（已按 `Role::allows` 过滤并按 `Action::ALL` 顺序排列）。
    pub(crate) actions: Vec<Action>,
    /// 语义附着属性（相对 id/关系/live/scope）。
    pub(crate) attrs: SemanticAttrs,
    /// 是否声明参与 Tab 焦点顺序。
    pub(crate) focusable: bool,
}

/// crate 内：语义角色 → 焦点激活键角色。
///
/// `Button`/`ComboBox` → `Button`（Enter 立即激活、Space 释放激活）；`CheckBox`/`Switch`/`RadioButton` → 同名角色
/// （Space）；`Tab` → `Tab`（无自身激活键，由 roving 组处理）；`ListItem`/`MenuItem` → 同名；`ListBoxOption` →
/// `Option`。其余角色与未设角色返回 `None`，运行时按 `FocusRole::Other` 注册（无键盘激活键）。
#[allow(dead_code)] // 运行时/焦点接线随后续任务消费；当前切片由单元测试覆盖。
pub(crate) fn focus_role_for(role: Role) -> Option<FocusRole> {
    match role {
        Role::Button => Some(FocusRole::Button),
        Role::ComboBox => Some(FocusRole::ComboBox),
        Role::CheckBox => Some(FocusRole::CheckBox),
        Role::Switch => Some(FocusRole::Switch),
        Role::RadioButton => Some(FocusRole::RadioButton),
        Role::Tab => Some(FocusRole::Tab),
        Role::ListItem => Some(FocusRole::ListItem),
        Role::MenuItem => Some(FocusRole::MenuItem),
        Role::ListBoxOption => Some(FocusRole::Option),
        _ => None,
    }
}

/// crate 内：把 crate 私有 `state::InteractionState` 状态机换算成公共 [`InteractionState`]；
/// `checked`/`expanded` 是父层属性（不在状态机里），由调用方传入。
#[allow(dead_code)] // 运行时/状态层接线随后续任务消费；当前切片由单元测试覆盖。
pub(crate) fn interaction_state_from_layer(
    state: &state_layer::InteractionState,
    checked: ToggleState,
    expanded: bool,
) -> InteractionState {
    InteractionState::from_layer(state, checked, expanded)
}

/// crate 内：把公共 [`InteractionState`] 快照换算成状态层的五个视觉权重（0/1 目标值）。
///
/// 与状态层的 `StateWeights::from_state` 不同，这里不区分“未挂载”：公共快照本身只描述已挂载控件的状态，
/// 默认快照得到全零权重。供只持有公共快照的调用方（运行时/测试）接 `StateLayer`/`paint_state`。
#[allow(dead_code)] // 运行时/状态层接线随后续任务消费；当前切片由单元测试覆盖。
pub(crate) fn state_weights(state: &InteractionState) -> state_layer::StateWeights {
    let unit = |value: bool| if value { 1.0 } else { 0.0 };
    state_layer::StateWeights {
        hover: unit(state.hovered),
        pressed: unit(state.pressed),
        selected: unit(state.selected),
        disabled: unit(state.disabled),
        focus_visible: unit(state.focus_visible),
    }
}

/// 焦点作用域原语：包装内容元素并声明 roving 配置、模态陷阱与组语义。
///
/// 用 [`FocusScope::new`] 构造后链式设置，再经 `From`/`Into` 转成 `Element<M>`。`roving` 直接复用 `focus`
/// 模块的 [`RovingFocus`]（不定义第二套类型）；`trap(true)` 只用于模态（Dialog）。
pub struct FocusScope<M: Clone + 'static> {
    content: Element<M>,
    roving: Option<RovingFocus>,
    trap: bool,
    focus_ring: Option<Token<Length>>,
    role: Option<Role>,
    name: Option<String>,
    description: Option<String>,
    required: bool,
    invalid: bool,
    disabled: bool,
    busy: bool,
    attrs: SemanticAttrs,
}

impl<M: Clone + 'static> FocusScope<M> {
    /// 用内容元素构造焦点作用域（默认非模态、无 roving、无语义角色）。
    #[must_use]
    pub fn new(content: impl Into<Element<M>>) -> Self {
        Self {
            content: content.into(),
            roving: None,
            trap: false,
            focus_ring: None,
            role: None,
            name: None,
            description: None,
            required: false,
            invalid: false,
            disabled: false,
            busy: false,
            attrs: SemanticAttrs::default(),
        }
    }

    /// 作为 roving 焦点组：组内只有一个 Tab 停靠点，方向键在启用的可聚焦项间移动
    /// （配置直接复用 `focus::RovingFocus`）。
    #[must_use]
    pub fn roving(mut self, config: RovingFocus) -> Self {
        self.roving = Some(config);
        self
    }

    /// 模态焦点陷阱：背景目标 inert、Tab 在作用域内循环；关闭/卸载时把焦点归还打开者（若仍存在）。
    #[must_use]
    pub fn trap(mut self, trap: bool) -> Self {
        self.trap = trap;
        self
    }

    /// 容器焦点环：焦点位于本作用域（含其子作用域）内时在容器边缘绘制焦点环（圆角 token；默认不绘制）。
    /// 启用后域内成员不再各自重复绘制焦点环（如 Select 的 Listbox：环在列表容器边缘，活动项另有轮廓）。
    #[must_use]
    pub fn focus_ring(mut self, radius: Token<Length>) -> Self {
        self.focus_ring = Some(radius);
        self
    }

    /// 组语义：必填（表单控件与单选组；只写入语义状态，不改变焦点/键盘行为）。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// 组语义：校验失败（带 `error_message` 关联时它必须为 true；禁用时是否抑制由组件决定）。
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// 组语义：禁用（只写入语义状态；组内各项的焦点/激活由组件逐项禁用）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 组语义：忙碌/加载中（写入 `states.busy`；只影响语义，不改变焦点/键盘行为；例如 Spinner 的
    /// `Role::Progress` 名称与 busy 并存，读屏不只听到一个无名转动图形）。
    #[must_use]
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// 组语义：`RadioGroup`/`TabList`/`List`/`Menu`/`Dialog` 等角色。
    #[must_use]
    pub fn role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    /// 组名称。
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// 组描述。
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// 相对语义 id（相对当前语义作用域，见组件契约 §6.6）。
    #[must_use]
    pub fn semantic_id(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.id = Some(id.into());
        self
    }

    /// 关联标签节点（相对当前语义作用域的 id）。
    #[must_use]
    pub fn labelled_by(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.labelled_by = Some(id.into());
        self
    }

    /// 关联描述节点；按调用顺序累积，重复 id 只保留第一次。
    #[must_use]
    pub fn described_by(mut self, id: impl Into<SemanticId>) -> Self {
        let id = id.into();
        if !self.attrs.described_by.contains(&id) {
            self.attrs.described_by.push(id);
        }
        self
    }

    /// 关联错误消息节点。
    #[must_use]
    pub fn error_message(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.error_message = Some(id.into());
        self
    }

    /// 集合位置（组的 setsize；容器索引为 `None`，用 `Collection::container`）。
    #[must_use]
    pub fn collection(mut self, collection: Collection) -> Self {
        self.attrs.collection = Some(collection);
        self
    }

    /// 数值/范围值（进度条/滑块；`RangeValue::indeterminate` 表示不确定态）。
    #[must_use]
    pub fn range(mut self, range: RangeValue) -> Self {
        self.attrs.range = Some(range);
        self
    }
}

impl<M: Clone + 'static> From<FocusScope<M>> for Element<M> {
    fn from(scope: FocusScope<M>) -> Self {
        Element::from_node(FocusScopeNode {
            content: scope.content,
            roving: scope.roving,
            trap: scope.trap,
            focus_ring: scope.focus_ring,
            role: scope.role,
            name: scope.name,
            description: scope.description,
            required: scope.required,
            invalid: scope.invalid,
            disabled: scope.disabled,
            busy: scope.busy,
            attrs: scope.attrs,
        })
    }
}

/// crate 内：`FocusScope<M>` 转成的元素节点（由运行时 downcast 读取 roving/trap/组语义）。
#[allow(dead_code)] // 运行时/焦点接线随后续任务消费；当前切片由单元测试覆盖。
pub(crate) struct FocusScopeNode<M: Clone + 'static> {
    content: Element<M>,
    roving: Option<RovingFocus>,
    trap: bool,
    focus_ring: Option<Token<Length>>,
    role: Option<Role>,
    name: Option<String>,
    description: Option<String>,
    required: bool,
    invalid: bool,
    disabled: bool,
    busy: bool,
    attrs: SemanticAttrs,
}

impl<M: Clone + 'static> ElementNode<M> for FocusScopeNode<M> {
    fn children(&self) -> &[Element<M>] {
        slice::from_ref(&self.content)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "focus_scope"
    }
}

#[allow(dead_code)] // 运行时/焦点接线随后续任务消费；当前切片由单元测试覆盖。
impl<M: Clone + 'static> FocusScopeNode<M> {
    /// 节点自身附着的语义属性（相对 id 原样保存）。
    pub(crate) fn attrs(&self) -> &SemanticAttrs {
        &self.attrs
    }

    /// roving 配置（非 roving 组为 None）。
    pub(crate) fn roving(&self) -> Option<RovingFocus> {
        self.roving
    }

    /// 是否模态焦点陷阱。
    pub(crate) fn is_trap(&self) -> bool {
        self.trap
    }

    /// 容器焦点环圆角 token（`None` 表示不在容器边缘绘制焦点环）。
    pub(crate) fn focus_ring(&self) -> Option<Token<Length>> {
        self.focus_ring
    }

    /// 被包装的内容元素（作用域内成员）。
    pub(crate) fn content(&self) -> &Element<M> {
        &self.content
    }

    /// 组语义角色。
    pub(crate) fn role(&self) -> Option<Role> {
        self.role
    }

    /// 组名称。
    pub(crate) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// 组描述。
    pub(crate) fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// 到焦点模型的挂载描述：`focus::FocusScope::new(id).trap(self.trap)` 并按配置 `.roving(config)`；
    /// `parent`/`opener`/`initial`/`dismiss_on_escape` 由运行时按浮层与焦点顺序补齐。不修改 `focus` 语义。
    pub(crate) fn to_model_scope(&self, id: ScopeId) -> crate::focus::FocusScope {
        let mut scope = crate::focus::FocusScope::new(id).trap(self.trap);
        if let Some(roving) = self.roving {
            scope = scope.roving(roving);
        }
        scope
    }

    /// 组语义描述（只读）：`modal = trap`、`live` 来自语义附着、`required/invalid/disabled` 来自
    /// `FocusScope::required/invalid/disabled` 显式声明；动作按 `Role::allows` 推导：
    /// `Focus`（RadioGroup/List/TabList/Menu/ListBox）与 `Dismiss`（Dialog/Menu/ListBox），按 `Action::ALL` 顺序。
    pub(crate) fn semantics(&self) -> ScopeSemantics {
        ScopeSemantics {
            role: self.role,
            name: self.name.clone(),
            description: self.description.clone(),
            states: States {
                modal: self.trap,
                live: self.attrs.live.unwrap_or_default(),
                required: self.required,
                invalid: self.invalid,
                disabled: self.disabled,
                busy: self.busy,
                ..States::default()
            },
            actions: scope_actions(self.role),
            attrs: self.attrs.clone(),
        }
    }
}

/// 根据组角色推导可用动作（只含 `Role::allows` 允许的 `Focus`/`Dismiss`，按 `Action::ALL` 顺序）。
fn scope_actions(role: Option<Role>) -> Vec<Action> {
    let Some(role) = role else {
        return Vec::new();
    };
    let mut actions = Vec::new();
    for action in [Action::Focus, Action::Dismiss] {
        if role.allows(action) {
            actions.push(action);
        }
    }
    actions
}

/// crate 内：`FocusScope` 节点的只读语义描述（运行时据此建组语义节点与注册焦点作用域）。
#[allow(dead_code)] // 运行时/语义桥随后续任务消费；当前切片由单元测试覆盖。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScopeSemantics {
    /// 组语义角色；未设时为 None（只作焦点分组，不产生语义节点）。
    pub(crate) role: Option<Role>,
    /// 组名称。
    pub(crate) name: Option<String>,
    /// 组描述。
    pub(crate) description: Option<String>,
    /// 组语义状态（`modal = trap`、`live` 来自语义附着、`required/invalid/disabled` 来自 FocusScope 显式声明）。
    pub(crate) states: States,
    /// 可用动作（`Focus`/`Dismiss`，已按 `Role::allows` 过滤）。
    pub(crate) actions: Vec<Action>,
    /// 语义附着属性（相对 id/关系/live/scope）。
    pub(crate) attrs: SemanticAttrs,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::assert_is_empty, clippy::float_cmp, clippy::type_complexity)]

    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use crate::box_model::Box;
    use crate::focus::{
        ActivationKey, FocusCause, FocusId, FocusModel, FocusReason, FocusTarget, Key, KeyCommand,
        KeyDispatcher, KeyEnvironment, KeyEvent, RovingActivation, RovingAxis,
    };
    use crate::semantics::SemanticId;
    use crate::tokens;
    use crate::typography::Text;

    /// 把 `Pressable` 元素向下转型为私有节点（测试用）。
    fn pressable<M: Clone + 'static>(element: &Element<M>) -> &PressableNode<M> {
        element
            .node()
            .as_any()
            .downcast_ref::<PressableNode<M>>()
            .expect("应为 Pressable 节点")
    }

    /// 把 `FocusScope` 元素向下转型为私有节点（测试用）。
    fn scope_node<M: Clone + 'static>(element: &Element<M>) -> &FocusScopeNode<M> {
        element
            .node()
            .as_any()
            .downcast_ref::<FocusScopeNode<M>>()
            .expect("应为 FocusScope 节点")
    }

    #[test]
    fn interaction_state_default_is_resting_and_getters_match_fields() {
        let resting = InteractionState::default();
        assert!(!resting.hovered());
        assert!(!resting.pressed());
        assert!(!resting.focus_visible());
        assert!(!resting.disabled());
        assert!(!resting.loading());
        assert!(!resting.selected());
        assert!(!resting.invalid());
        assert_eq!(resting.checked(), ToggleState::Off);
        assert!(!resting.expanded());
        let active = InteractionState {
            hovered: true,
            pressed: true,
            focus_visible: true,
            disabled: true,
            loading: true,
            selected: true,
            invalid: true,
            checked: ToggleState::Mixed,
            expanded: true,
        };
        assert!(active.hovered() && active.pressed() && active.focus_visible());
        assert!(active.disabled() && active.loading() && active.selected() && active.invalid());
        assert_eq!(active.checked(), ToggleState::Mixed);
        assert!(active.expanded());
        assert_ne!(resting, active);
        assert_eq!(
            resting,
            InteractionState {
                checked: ToggleState::Off,
                ..resting
            }
        );
    }

    #[test]
    fn semantic_id_validates_and_formats() {
        let id = SemanticId::new("field-1").expect("合法相对 id");
        assert_eq!(id.as_str(), "field-1");
        assert_eq!(id.to_string(), "field-1");
        assert_eq!(SemanticId::from("field-1"), id);
        assert_eq!(SemanticId::from(String::from("field-1")), id);
        assert_eq!(SemanticId::from(&id), id);
        assert_eq!(id.as_ref(), "field-1");
        for (raw, expected) in [
            ("", "语义 id 不能为空或仅空白"),
            ("   ", "语义 id 不能为空或仅空白"),
            ("a/b", "语义 id `a/b` 是相对标识，不得包含 '/'"),
            ("a b", "语义 id `a b` 不得包含空白或控制字符（发现 U+0020）"),
        ] {
            let error = SemanticId::new(raw).expect_err("非法相对 id");
            assert_eq!(error.message(), expected, "{raw:?}");
        }
        let control = SemanticId::new("a\u{7}b").expect_err("控制字符");
        assert!(
            control.message().contains("U+0007"),
            "{}",
            control.message()
        );
        // 校验只拒绝破坏路径/可读性的字符，不强制小写：可读 key 原样保留。
        assert_eq!(
            SemanticId::new("Field_Name")
                .expect("大写可读 key")
                .as_str(),
            "Field_Name"
        );
    }

    #[test]
    #[should_panic(expected = "语义 id `a/b` 是相对标识，不得包含 '/'")]
    fn semantic_id_from_str_panics_with_new_error_text() {
        let _: SemanticId = "a/b".into();
    }

    #[test]
    #[should_panic(expected = "语义 id 不能为空或仅空白")]
    fn semantic_id_from_string_panics_with_new_error_text() {
        let _: SemanticId = String::from("   ").into();
    }

    #[test]
    fn pressable_builder_defaults_and_chain() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into()).into();
        let node = pressable(&element);
        assert_eq!(node.role(), None);
        assert_eq!(node.focus_role(), None);
        assert!(node.is_focusable());
        assert!(!node.is_disabled());
        assert!(!node.is_loading());
        assert_eq!(node.focus_radius(), None);
        assert_eq!(node.name(), None);
        assert_eq!(node.description(), None);
        assert_eq!(node.attrs(), &SemanticAttrs::default());
        assert_eq!(element.node().kind(), "pressable");
        assert_eq!(element.node().children().len(), 1);
        assert!(element.validate().is_ok());

        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .name("保存")
            .description("保存当前表单")
            .disabled(true)
            .loading(true)
            .selected(true)
            .invalid(true)
            .checked(ToggleState::On)
            .focusable(false)
            .focus_radius(tokens::RADIUS_5)
            .expanded(true)
            .semantic_id("save")
            .labelled_by("save-label")
            .described_by("save-hint")
            .described_by("save-hint")
            .controls("form")
            .error_message("save-error")
            .on_press("press")
            .into();
        let node = pressable(&element);
        assert_eq!(node.role(), Some(Role::Button));
        assert_eq!(node.focus_role(), Some(FocusRole::Button));
        assert_eq!(node.name(), Some("保存"));
        assert_eq!(node.description(), Some("保存当前表单"));
        assert!(node.is_disabled());
        assert!(node.is_loading());
        assert!(!node.is_focusable());
        assert_eq!(node.focus_radius(), Some(tokens::RADIUS_5));
        let attrs = node.attrs();
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("save"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("save-label")
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["save-hint"]
        );
        assert_eq!(
            attrs
                .controls
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["form"]
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("save-error")
        );
        let semantics = node.semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.name.as_deref(), Some("保存"));
        assert_eq!(semantics.description.as_deref(), Some("保存当前表单"));
        assert!(!semantics.focusable);
        assert_eq!(semantics.attrs, attrs.clone());
    }

    #[test]
    fn content_closure_evaluates_per_state_without_touching_page() {
        let evaluations = Rc::new(Cell::new(0));
        let counter = Rc::clone(&evaluations);
        let element: Element<&'static str> = Pressable::new(move |state| {
            counter.set(counter.get() + 1);
            Element::diagnostic(format!(
                "h={} p={} f={} d={} l={} s={} i={} c={} e={}",
                state.hovered(),
                state.pressed(),
                state.focus_visible(),
                state.disabled(),
                state.loading(),
                state.selected(),
                state.invalid(),
                state.checked().as_str(),
                state.expanded()
            ))
        })
        .into();
        assert_eq!(evaluations.get(), 1, "构建元素时求值一次基线");
        assert_eq!(
            element.validate().expect_err("基线诊断").message(),
            "h=false p=false f=false d=false l=false s=false i=false c=off e=false"
        );
        let node = pressable(&element);
        let hovered = InteractionState {
            hovered: true,
            ..InteractionState::default()
        };
        let evaluated = node.evaluate(&hovered);
        assert_eq!(evaluations.get(), 2, "每次求值恰好调用一次内容闭包");
        assert_eq!(
            evaluated.validate().expect_err("诊断").message(),
            "h=true p=false f=false d=false l=false s=false i=false c=off e=false"
        );
        let pressed = InteractionState {
            pressed: true,
            checked: ToggleState::On,
            expanded: true,
            ..InteractionState::default()
        };
        assert_eq!(
            node.evaluate(&pressed)
                .validate()
                .expect_err("诊断")
                .message(),
            "h=false p=true f=false d=false l=false s=false i=false c=on e=true"
        );
        assert_eq!(evaluations.get(), 3);
    }

    #[test]
    fn activate_emits_on_press_message_and_rejects_disabled_or_loading() {
        let enabled: Element<&'static str> =
            Pressable::new(|_| Box::new().into()).on_press("go").into();
        assert_eq!(
            pressable(&enabled).activate(),
            Activation {
                accepted: true,
                message: Some("go")
            }
        );
        let disabled: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("go")
            .disabled(true)
            .into();
        assert_eq!(
            pressable(&disabled).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
        let loading: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("go")
            .loading(true)
            .into();
        assert_eq!(
            pressable(&loading).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
    }

    #[test]
    fn on_press_with_runs_once_per_activation_and_is_blocked_when_disabled_or_loading() {
        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "dynamic"
            })
            .into();
        let node = pressable(&element);
        assert_eq!(calls.get(), 0, "构建不求值激活闭包");
        assert_eq!(
            node.activate(),
            Activation {
                accepted: true,
                message: Some("dynamic")
            }
        );
        assert_eq!(calls.get(), 1, "每次激活同步调用一次");
        assert_eq!(node.activate().message, Some("dynamic"));
        assert_eq!(calls.get(), 2);

        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let blocked: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "blocked"
            })
            .disabled(true)
            .into();
        assert_eq!(
            pressable(&blocked).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
        assert_eq!(calls.get(), 0, "disabled 不调用闭包");

        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let blocked: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "blocked"
            })
            .loading(true)
            .into();
        assert_eq!(
            pressable(&blocked).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
        assert_eq!(calls.get(), 0, "loading 不调用闭包");
    }

    #[test]
    fn on_press_and_on_press_with_share_one_slot_and_last_writer_wins() {
        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("static")
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "dynamic"
            })
            .into();
        assert_eq!(pressable(&element).activate().message, Some("dynamic"));
        assert_eq!(calls.get(), 1);

        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "dynamic"
            })
            .on_press("static")
            .into();
        assert_eq!(pressable(&element).activate().message, Some("static"));
        assert_eq!(calls.get(), 0, "被 on_press 替换后不再调用闭包");
    }

    #[test]
    fn activation_without_callback_is_accepted_without_message() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into()).into();
        assert_eq!(
            pressable(&element).activate(),
            Activation {
                accepted: true,
                message: None
            }
        );
    }

    #[test]
    fn target_state_mixes_state_layer_with_parent_attributes() {
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::PointerEnter);
        let _ = layer.apply(state_layer::InteractionEvent::PointerPress);
        let _ = layer.apply(state_layer::InteractionEvent::FocusGained(
            state_layer::FocusSource::Keyboard,
        ));
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .loading(true)
            .selected(true)
            .invalid(true)
            .checked(ToggleState::On)
            .expanded(true)
            .into();
        let state = pressable(&element).target_state(&layer);
        assert!(state.hovered() && state.pressed() && state.focus_visible());
        assert!(!state.disabled(), "状态机与父层都未禁用");
        assert!(state.loading(), "父层 loading 并入快照");
        assert!(state.selected() && state.invalid());
        assert_eq!(state.checked(), ToggleState::On);
        assert!(state.expanded());

        let weights = state_weights(&state);
        assert_eq!(weights.hover, 1.0);
        assert_eq!(weights.pressed, 1.0);
        assert_eq!(weights.selected, 1.0);
        assert_eq!(weights.disabled, 0.0);
        assert_eq!(weights.focus_visible, 1.0);
        let idle = state_weights(&InteractionState::default());
        assert_eq!(idle, state_layer::StateWeights::default());

        let disabled_element: Element<&'static str> =
            Pressable::new(|_| Box::new().into()).disabled(true).into();
        let disabled_state =
            pressable(&disabled_element).target_state(&state_layer::InteractionState::new());
        assert!(disabled_state.disabled(), "父层 disabled 并入快照");
        assert_eq!(state_weights(&disabled_state).disabled, 1.0);
        // 状态机的选中/禁用/加载/失败属性同样进入公共快照。
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::SetSelected(true));
        let _ = layer.apply(state_layer::InteractionEvent::SetLoading(true));
        let _ = layer.apply(state_layer::InteractionEvent::SetInvalid(true));
        let converted = interaction_state_from_layer(&layer, ToggleState::Mixed, true);
        assert!(converted.selected() && converted.loading() && converted.invalid());
        assert_eq!(converted.checked(), ToggleState::Mixed);
        assert!(converted.expanded());
        let _ = layer.apply(state_layer::InteractionEvent::SetDisabled(true));
        let converted = interaction_state_from_layer(&layer, ToggleState::Off, false);
        assert!(converted.disabled());
        assert!(
            converted.selected() && converted.loading() && converted.invalid(),
            "状态机禁用只清悬停/按下/焦点，保留持久属性（选中/加载/失败）"
        );
        assert!(
            !converted.hovered() && !converted.pressed() && !converted.focus_visible(),
            "禁用清掉瞬时表现状态"
        );
    }

    #[test]
    fn evaluate_for_reads_transient_state_and_applies_parent_attributes() {
        let element: Element<&'static str> = Pressable::new(|state| {
            Element::diagnostic(format!(
                "h={} p={} f={} d={} l={}",
                state.hovered(),
                state.pressed(),
                state.focus_visible(),
                state.disabled(),
                state.loading()
            ))
        })
        .loading(true)
        .into();
        let node = pressable(&element);
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::PointerEnter);
        let rendered = node.evaluate_for(&layer);
        assert_eq!(
            rendered.validate().expect_err("诊断").message(),
            "h=true p=false f=false d=false l=true"
        );
        let _ = layer.apply(state_layer::InteractionEvent::PointerPress);
        let _ = layer.apply(state_layer::InteractionEvent::FocusGained(
            state_layer::FocusSource::Keyboard,
        ));
        let rendered = node.evaluate_for(&layer);
        assert_eq!(
            rendered.validate().expect_err("诊断").message(),
            "h=true p=true f=true d=false l=true"
        );
    }

    #[test]
    fn pressable_validate_inherits_baseline_content_diagnostics() {
        let ok: Element<&'static str> = Pressable::new(|_| Box::new().into()).into();
        assert!(ok.validate().is_ok());
        let broken: Element<&'static str> = Pressable::new(|_| Element::diagnostic("内容诊断"))
            .invalid(true)
            .into();
        assert_eq!(
            broken.validate().expect_err("继承内容诊断").message(),
            "内容诊断"
        );
    }

    /// 默认角色下读取一次语义描述（瞬时状态取新建状态机状态）。
    fn semantics_of(role: Role) -> InteractiveSemantics {
        let element: Element<&'static str> =
            Pressable::new(|_| Box::new().into()).role(role).into();
        pressable(&element).semantics(&state_layer::InteractionState::new())
    }

    #[test]
    fn semantics_roles_drive_actions_and_state_fields() {
        let table: [(
            Role,
            Vec<Action>,
            Option<ToggleState>,
            Option<bool>,
            Option<bool>,
        ); 11] = [
            (
                Role::Button,
                vec![Action::Invoke, Action::Focus],
                None,
                None,
                None,
            ),
            (
                Role::CheckBox,
                vec![Action::Toggle, Action::Focus],
                Some(ToggleState::Off),
                None,
                None,
            ),
            (
                Role::Switch,
                vec![Action::Toggle, Action::Focus],
                Some(ToggleState::Off),
                None,
                None,
            ),
            (
                Role::RadioButton,
                vec![Action::Select, Action::Focus],
                Some(ToggleState::Off),
                None,
                None,
            ),
            (
                Role::Tab,
                vec![Action::Select, Action::Focus],
                None,
                Some(false),
                None,
            ),
            (
                Role::ListItem,
                vec![Action::Invoke, Action::Select, Action::Focus],
                None,
                Some(false),
                None,
            ),
            (
                Role::MenuItem,
                vec![Action::Invoke, Action::Focus],
                None,
                None,
                None,
            ),
            (
                Role::ListBoxOption,
                vec![Action::Select, Action::Focus],
                None,
                Some(false),
                None,
            ),
            (
                Role::ComboBox,
                vec![Action::Expand, Action::Focus],
                None,
                None,
                Some(false),
            ),
            (Role::RadioGroup, vec![Action::Focus], None, None, None),
            (Role::Text, Vec::new(), None, None, None),
        ];
        for (role, actions, checked, selected, expanded) in table {
            let semantics = semantics_of(role);
            assert_eq!(semantics.role, Some(role));
            assert_eq!(semantics.actions, actions, "{role:?} 动作");
            assert_eq!(semantics.states.checked, checked, "{role:?} checked");
            assert_eq!(semantics.states.selected, selected, "{role:?} selected");
            assert_eq!(semantics.states.expanded, expanded, "{role:?} expanded");
            assert!(!semantics.states.disabled);
            assert!(!semantics.states.invalid);
            assert!(!semantics.states.busy);
            assert_eq!(
                semantics.states.pressed, None,
                "{role:?} 不暴露语义 pressed"
            );
            assert!(!semantics.states.modal);
            assert_eq!(semantics.states.live, Live::Off);
            assert!(semantics.focusable);
        }
    }

    #[test]
    fn semantics_attributes_refine_checked_selected_expanded_states_and_actions() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .checked(ToggleState::On)
            .expanded(true)
            .disabled(true)
            .loading(true)
            .invalid(true)
            .selected(true)
            .into();
        let semantics = pressable(&element).semantics(&state_layer::InteractionState::new());
        assert_eq!(
            semantics.actions,
            vec![Action::Invoke, Action::Toggle, Action::Focus],
            "Button 不允许 Expand/Collapse（Role::allows 过滤）"
        );
        assert!(semantics.states.disabled && semantics.states.invalid && semantics.states.busy);
        assert_eq!(semantics.states.checked, Some(ToggleState::On));
        assert_eq!(semantics.states.expanded, Some(true));
        assert_eq!(semantics.states.selected, None, "Button 不暴露 selected");
        assert_eq!(semantics.states.live, Live::Off);
        // Pressable 自身没有 semantic_live builder：live 由外层 Element 附着，运行时合并 semantic_attrs_of 后写入语义。
        let live_wrapped = element.semantic_live(Live::Assertive);
        assert_eq!(semantic_attrs_of(&live_wrapped).live, Some(Live::Assertive));
        // 未显式设置 checked 的 Button 不暴露 checked；折叠态给 Expand。
        let button: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .expanded(false)
            .into();
        let semantics = pressable(&button).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.actions, vec![Action::Invoke, Action::Focus]);
        assert_eq!(semantics.states.checked, None);
        assert_eq!(
            semantics.states.expanded,
            Some(false),
            "expanded 状态仍写入语义"
        );
        // CheckBox 的 checked 来自父层属性；RadioButton 的 checked 同理；ListItem/Tab 的 selected 来自父层。
        let check: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::CheckBox)
            .checked(ToggleState::Mixed)
            .into();
        let semantics = pressable(&check).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.states.checked, Some(ToggleState::Mixed));
        let row: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::ListItem)
            .selected(true)
            .into();
        let semantics = pressable(&row).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.states.selected, Some(true));
        // ComboBox expanded(true) → Collapse；focusable(false) 去掉 Focus 动作。
        let combo: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::ComboBox)
            .expanded(true)
            .focusable(false)
            .into();
        let semantics = pressable(&combo).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.actions, vec![Action::Collapse]);
        assert_eq!(semantics.states.expanded, Some(true));
        // 未设角色：不产生语义节点、无动作，但状态仍从父层属性推导。
        let plain: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .disabled(true)
            .checked(ToggleState::On)
            .into();
        let semantics = pressable(&plain).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.role, None);
        assert!(semantics.actions.is_empty());
        assert!(semantics.states.disabled);
        assert_eq!(semantics.states.checked, None);
    }

    #[test]
    fn semantics_pressed_state_never_comes_from_transient_pointer_press() {
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::PointerEnter);
        let _ = layer.apply(state_layer::InteractionEvent::PointerPress);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .into();
        let node = pressable(&element);
        let semantics = node.semantics(&layer);
        assert_eq!(semantics.states.pressed, None, "普通按钮不暴露语义 pressed");
        let state = node.target_state(&layer);
        assert!(state.pressed(), "公共视觉快照仍含 pressed");
        assert_eq!(state_weights(&state).pressed, 1.0);
    }

    #[test]
    fn focus_role_mapping_matches_key_dispatcher_activation_keys() {
        let cases: [(Role, Option<FocusRole>, bool, bool); 12] = [
            (Role::Button, Some(FocusRole::Button), true, true),
            (Role::ComboBox, Some(FocusRole::ComboBox), true, true),
            (Role::CheckBox, Some(FocusRole::CheckBox), false, true),
            (Role::Switch, Some(FocusRole::Switch), false, true),
            (Role::RadioButton, Some(FocusRole::RadioButton), false, true),
            (Role::Tab, Some(FocusRole::Tab), false, false),
            (Role::ListItem, Some(FocusRole::ListItem), true, true),
            (Role::MenuItem, Some(FocusRole::MenuItem), true, true),
            (Role::ListBoxOption, Some(FocusRole::Option), true, true),
            (Role::RadioGroup, None, false, false),
            (Role::Text, None, false, false),
            (Role::Dialog, None, false, false),
        ];
        for (role, expected_focus_role, enter_activates, space_activates) in cases {
            assert_eq!(focus_role_for(role), expected_focus_role, "{role:?} 映射");
            let mut focus = FocusModel::new();
            let target = FocusId::new("target");
            focus.register_target(
                FocusTarget::new("target").role(expected_focus_role.unwrap_or(FocusRole::Other)),
            );
            focus
                .focus(&target, FocusCause::Keyboard)
                .expect("聚焦目标");
            let mut keys = KeyDispatcher::new();
            let env = KeyEnvironment::default();
            let enter = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env);
            if enter_activates {
                assert_eq!(
                    enter.command,
                    Some(KeyCommand::Activate {
                        target: target.clone(),
                        key: ActivationKey::Enter
                    }),
                    "{role:?} 的 Enter 激活"
                );
            } else {
                assert_eq!(enter.command, None, "{role:?} 不绑定 Enter");
            }
            let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env);
            let release = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env);
            if space_activates {
                assert_eq!(
                    release.command,
                    Some(KeyCommand::Activate {
                        target,
                        key: ActivationKey::Space
                    }),
                    "{role:?} 的 Space 激活"
                );
            } else {
                assert_eq!(release.command, None, "{role:?} 不绑定 Space");
            }
        }
    }

    #[test]
    fn pressable_node_and_focus_scope_report_focus_roles_and_activation_entry() {
        for role in [
            Role::Button,
            Role::CheckBox,
            Role::Switch,
            Role::RadioButton,
            Role::Tab,
            Role::ListItem,
            Role::MenuItem,
            Role::ListBoxOption,
            Role::ComboBox,
        ] {
            let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
                .role(role)
                .on_press("pressed")
                .into();
            let node = pressable(&element);
            assert!(focus_role_for(role).is_some(), "{role:?} 应映射到焦点角色");
            assert_eq!(node.focus_role(), focus_role_for(role));
            // 键盘激活（KeyCommand::Activate）、指针内部释放与语义动作共用 activate()。
            assert_eq!(
                node.activate(),
                Activation {
                    accepted: true,
                    message: Some("pressed")
                },
                "{role:?}"
            );
        }
        // 未设角色：无键盘激活键、无语义节点，但指针/语义激活入口仍接受并给出消息。
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("clicked")
            .into();
        let node = pressable(&element);
        assert_eq!(node.role(), None);
        assert_eq!(node.focus_role(), None);
        assert_eq!(
            node.activate(),
            Activation {
                accepted: true,
                message: Some("clicked")
            }
        );
    }

    #[test]
    fn focus_scope_builder_defaults_and_node_mount_description() {
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content).into();
        let node = scope_node(&element);
        assert_eq!(node.roving(), None);
        assert!(!node.is_trap());
        assert_eq!(node.role(), None);
        assert_eq!(node.name(), None);
        assert_eq!(node.description(), None);
        assert_eq!(node.attrs(), &SemanticAttrs::default());
        assert!(node.content().validate().is_ok());
        assert!(element.validate().is_ok());
        assert_eq!(element.node().kind(), "focus_scope");
        assert_eq!(element.node().children().len(), 1);
        let semantics = node.semantics();
        assert_eq!(semantics.role, None);
        assert!(semantics.actions.is_empty());
        assert!(!semantics.states.modal);
        assert_eq!(semantics.states.live, Live::Off);
        let mounted = node.to_model_scope(ScopeId::new("plain"));
        assert_eq!(mounted, crate::focus::FocusScope::new("plain"));

        let roving = RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm)
            .wrap(false)
            .home_end(true)
            .typeahead(true);
        let content: Element<&'static str> = Text::body("组内容").into();
        let element: Element<&'static str> = FocusScope::new(content)
            .roving(roving)
            .trap(true)
            .role(Role::Dialog)
            .name("删除确认")
            .description("确认后不可恢复")
            .semantic_id("confirm")
            .labelled_by("confirm-title")
            .described_by("confirm-body")
            .described_by("confirm-body")
            .error_message("confirm-error")
            .into();
        let node = scope_node(&element);
        assert_eq!(node.roving(), Some(roving));
        assert!(node.is_trap());
        assert_eq!(node.role(), Some(Role::Dialog));
        assert_eq!(node.name(), Some("删除确认"));
        assert_eq!(node.description(), Some("确认后不可恢复"));
        assert!(node.content().validate().is_ok());
        let attrs = node.attrs();
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("confirm"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("confirm-title")
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["confirm-body"]
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("confirm-error")
        );
        assert!(attrs.controls.is_empty());
        let mounted = node.to_model_scope(ScopeId::new("confirm-scope"));
        assert_eq!(
            mounted,
            crate::focus::FocusScope::new("confirm-scope")
                .trap(true)
                .roving(roving)
        );
        assert_eq!(mounted.id(), &ScopeId::new("confirm-scope"));
        let semantics = node.semantics();
        assert_eq!(semantics.role, Some(Role::Dialog));
        assert_eq!(semantics.name.as_deref(), Some("删除确认"));
        assert_eq!(semantics.description.as_deref(), Some("确认后不可恢复"));
        assert!(semantics.states.modal);
        assert_eq!(semantics.actions, vec![Action::Dismiss]);
        assert_eq!(
            semantics.attrs.id.as_ref().map(SemanticId::as_str),
            Some("confirm")
        );
    }

    #[test]
    fn focus_scope_semantics_actions_follow_group_role() {
        for (role, expected) in [
            (Role::RadioGroup, vec![Action::Focus]),
            (Role::List, vec![Action::Focus]),
            (Role::TabList, vec![Action::Focus]),
            (Role::Menu, vec![Action::Focus, Action::Dismiss]),
            (Role::ListBox, vec![Action::Focus, Action::Dismiss]),
            (Role::Dialog, vec![Action::Dismiss]),
            (Role::Text, Vec::new()),
        ] {
            let content: Element<&'static str> = Box::new().into();
            let element: Element<&'static str> = FocusScope::new(content).role(role).into();
            let semantics = scope_node(&element).semantics();
            assert_eq!(semantics.role, Some(role));
            assert_eq!(semantics.actions, expected, "{role:?} 动作");
        }
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content).role(Role::RadioGroup).into();
        let semantics = scope_node(&element).semantics();
        assert_eq!(semantics.states.live, Live::Off);
        assert!(!semantics.states.modal);
        // FocusScope 自身没有 semantic_live builder：live 由外层 Element 附着，运行时合并 semantic_attrs_of 后写入语义。
        let live_wrapped = element.semantic_live(Live::Polite);
        assert_eq!(semantic_attrs_of(&live_wrapped).live, Some(Live::Polite));
    }

    #[test]
    fn focus_scope_mount_description_drives_trap_and_opener_restore_in_focus_model() {
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content)
            .trap(true)
            .role(Role::Dialog)
            .into();
        let node = scope_node(&element);
        let mut focus = FocusModel::new();
        focus.register_target(FocusTarget::new("open").role(FocusRole::Button));
        focus.register_target(
            FocusTarget::new("dialog-ok")
                .scope("dialog")
                .role(FocusRole::Button),
        );
        focus.register_target(
            FocusTarget::new("dialog-cancel")
                .scope("dialog")
                .role(FocusRole::Button),
        );
        focus
            .focus(&FocusId::new("open"), FocusCause::Keyboard)
            .expect("聚焦打开者");
        let scope = node
            .to_model_scope(ScopeId::new("dialog"))
            .opener("open")
            .initial("dialog-ok");
        let change = focus.open_scope(scope).expect("打开模态作用域");
        assert_eq!(change.current, Some(FocusId::new("dialog-ok")));
        assert_eq!(focus.top_modal(), Some(&ScopeId::new("dialog")));
        assert!(focus.is_inert(&FocusId::new("open")));
        let close = focus
            .close_scope(&ScopeId::new("dialog"))
            .expect("关闭模态作用域");
        assert_eq!(close.current, Some(FocusId::new("open")));
        assert_eq!(close.reason, FocusReason::OpenerRestore);
        assert!(!focus.is_inert(&FocusId::new("open")));
    }

    #[test]
    fn focus_scope_mount_description_drives_roving_single_tab_stop_in_focus_model() {
        let roving = RovingFocus::new(RovingAxis::Horizontal, RovingActivation::FollowFocus);
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content)
            .roving(roving)
            .role(Role::TabList)
            .into();
        let node = scope_node(&element);
        let mut focus = FocusModel::new();
        focus.register_target(FocusTarget::new("before").role(FocusRole::Button));
        for (key, selected, enabled) in [
            ("tab1", false, true),
            ("tab2", true, true),
            ("tab3", false, false),
        ] {
            focus.register_target(
                FocusTarget::new(key)
                    .scope("tabs")
                    .role(FocusRole::Tab)
                    .selected(selected)
                    .enabled(enabled),
            );
        }
        focus.register_target(FocusTarget::new("after").role(FocusRole::Button));
        focus.register_scope(node.to_model_scope(ScopeId::new("tabs")));
        assert_eq!(
            focus.tab_stops(),
            vec![
                FocusId::new("before"),
                FocusId::new("tab2"),
                FocusId::new("after")
            ],
            "roving 组只占一个 Tab 停靠点（选中且启用的项）"
        );
        assert_eq!(focus.scope_members(&ScopeId::new("tabs")).len(), 3);
        let mut keys = KeyDispatcher::new();
        focus
            .focus(&FocusId::new("tab2"), FocusCause::Keyboard)
            .expect("聚焦组入口");
        let outcome = keys.dispatch(
            &mut focus,
            KeyEvent::press(Key::ArrowRight),
            &KeyEnvironment::default(),
        );
        assert_eq!(
            outcome.command,
            Some(KeyCommand::RovingSelect {
                scope: ScopeId::new("tabs"),
                target: FocusId::new("tab1")
            }),
            "方向键在组内移动、跳过禁用项并环绕"
        );
    }

    #[test]
    fn element_semantic_attachments_merge_across_calls() {
        let plain: Element<&'static str> = Box::new().into();
        assert_eq!(semantic_attrs_of(&plain), SemanticAttrs::default());
        let decorated = plain
            .labelled_by("field-label")
            .error_message("field-error")
            .semantic_live(Live::Polite)
            .semantic_id("field")
            .described_by("field-hint")
            .controls("field-list")
            .described_by("field-extra")
            .described_by("field-hint")
            .controls("field-list")
            .semantic_scope()
            .semantic_id("field-override");
        assert!(decorated.validate().is_ok());
        assert_eq!(decorated.node().kind(), "semantic");
        assert_eq!(
            decorated.node().children().len(),
            1,
            "包装节点只包一层内部元素"
        );
        let attrs = semantic_attrs_of(&decorated);
        assert_eq!(
            attrs.id.as_ref().map(SemanticId::as_str),
            Some("field-override"),
            "外层 semantic_id 覆盖内层"
        );
        assert!(attrs.scope);
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("field-label")
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("field-error")
        );
        assert_eq!(attrs.live, Some(Live::Polite));
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["field-hint", "field-extra"],
            "described_by 累积去重且保持内→外顺序"
        );
        assert_eq!(
            attrs
                .controls
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["field-list"]
        );
        // 内层已有的其它属性不被外层单独一项覆盖。
        let plain: Element<&'static str> = Box::new().into();
        let layered = plain
            .semantic_scope()
            .labelled_by("label")
            .semantic_id("inner")
            .described_by("hint");
        let attrs = semantic_attrs_of(&layered);
        assert!(attrs.scope);
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("inner"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("label")
        );
        assert_eq!(attrs.described_by.len(), 1);
    }

    #[test]
    fn semantic_wrapper_inherits_inner_diagnostics_and_wraps_text() {
        let broken: Element<&'static str> = Element::diagnostic("按钮缺少可访问名称");
        let wrapped = broken.semantic_id("button").described_by("hint");
        assert_eq!(
            wrapped.validate().expect_err("继承内部诊断").message(),
            "按钮缺少可访问名称"
        );
        let text: Element<&'static str> = Text::body("文本").into();
        let wrapped_text = text
            .semantic_id("title")
            .semantic_scope()
            .semantic_live(Live::Assertive);
        assert!(wrapped_text.validate().is_ok());
        let attrs = semantic_attrs_of(&wrapped_text);
        assert!(attrs.scope);
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("title"));
        assert_eq!(attrs.live, Some(Live::Assertive));
    }

    #[test]
    fn pressable_and_focus_scope_semantic_builders_feed_own_attrs_and_outer_wrappers_merge() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .semantic_id("save")
            .labelled_by("save-label")
            .error_message("save-error")
            .described_by("save-hint")
            .controls("save-menu")
            .into();
        let node = pressable(&element);
        assert_eq!(
            node.attrs().id.as_ref().map(SemanticId::as_str),
            Some("save")
        );
        assert_eq!(semantic_attrs_of(&element), *node.attrs());
        let wrapped = element.semantic_id("outer").described_by("outer-hint");
        let attrs = semantic_attrs_of(&wrapped);
        assert_eq!(
            attrs.id.as_ref().map(SemanticId::as_str),
            Some("outer"),
            "外层包装覆盖节点自身 id"
        );
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("save-label"),
            "外层未覆盖的属性保留节点自身值"
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["save-hint", "outer-hint"]
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("save-error")
        );
        assert_eq!(
            attrs
                .controls
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["save-menu"]
        );

        let content: Element<&'static str> = Box::new().into();
        let scope: Element<&'static str> = FocusScope::new(content)
            .semantic_id("group")
            .labelled_by("group-label")
            .described_by("group-hint")
            .error_message("group-error")
            .into();
        let node = scope_node(&scope);
        assert_eq!(
            node.attrs().id.as_ref().map(SemanticId::as_str),
            Some("group")
        );
        assert_eq!(semantic_attrs_of(&scope), *node.attrs());
        let wrapped = scope.semantic_id("outer");
        let attrs = semantic_attrs_of(&wrapped);
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("outer"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("group-label")
        );
    }
}
