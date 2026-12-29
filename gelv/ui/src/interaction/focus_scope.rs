//! interaction 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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

/// crate 内：`FocusScope<M>` 转成的元素节点（由运行时 downcast 读取 roving/trap/组语义）。
#[allow(dead_code)] // 运行时/焦点接线随后续任务消费；当前切片由单元测试覆盖。
pub(crate) struct FocusScopeNode<M: Clone + 'static> {
    pub(super) content: Element<M>,
    pub(super) roving: Option<RovingFocus>,
    pub(super) trap: bool,
    pub(super) focus_ring: Option<Token<Length>>,
    pub(super) role: Option<Role>,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    pub(super) required: bool,
    pub(super) invalid: bool,
    pub(super) disabled: bool,
    pub(super) busy: bool,
    pub(super) attrs: SemanticAttrs,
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
