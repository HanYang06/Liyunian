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
    pub(super) fn with_semantic_attrs(self, attrs: SemanticAttrs) -> Self {
        Element::from_node(SemanticWrapperNode { attrs, inner: self })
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

mod focus_scope;
mod interaction_state;
#[allow(unused_imports)]
pub(crate) use focus_scope::FocusScopeNode;
#[allow(unused_imports)]
pub(crate) use focus_scope::ScopeSemantics;
#[allow(unused_imports)]
pub(crate) use interaction_state::Activation;
pub use interaction_state::FocusScope;
pub use interaction_state::InteractionState;
#[allow(unused_imports)]
pub(crate) use interaction_state::InteractiveSemantics;
pub use interaction_state::Pressable;
#[allow(unused_imports)]
pub(crate) use interaction_state::PressableNode;
#[allow(unused_imports)]
pub(crate) use interaction_state::SemanticAttrs;
#[allow(unused_imports)]
pub(crate) use interaction_state::SemanticWrapperNode;
#[allow(unused_imports)]
pub(crate) use interaction_state::focus_role_for;
#[allow(unused_imports)]
pub(crate) use interaction_state::interaction_state_from_layer;
#[allow(unused_imports)]
pub(crate) use interaction_state::semantic_attrs_of;
#[allow(unused_imports)]
pub(crate) use interaction_state::state_weights;
