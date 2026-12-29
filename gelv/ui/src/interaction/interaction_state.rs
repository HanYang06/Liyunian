//! interaction 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 组件内容闭包与语义推导使用的只读交互状态快照（公共类型；与 crate 私有 `state::InteractionState` 不同层）。
///
/// `Default` 表示静止挂载态：全部短暂状态为 false、`checked` 为 [`ToggleState::Off`]、`expanded` 为 false。
/// 它只由运行时/本模块构造并交给 `Pressable` 内容闭包，页面与组件闭包只读。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractionState {
    pub(super) hovered: bool,
    pub(super) pressed: bool,
    pub(super) focus_visible: bool,
    pub(super) disabled: bool,
    pub(super) loading: bool,
    pub(super) selected: bool,
    pub(super) invalid: bool,
    pub(super) checked: ToggleState,
    pub(super) expanded: bool,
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
    pub(super) fn over(&self, inner: &Self) -> Self {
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
    pub(super) attrs: SemanticAttrs,
    pub(super) inner: Element<M>,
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
    pub(super) content: Box<dyn Fn(InteractionState) -> Element<M>>,
    pub(super) role: Option<Role>,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    pub(super) disabled: bool,
    pub(super) loading: bool,
    pub(super) selected: bool,
    pub(super) invalid: bool,
    pub(super) required: bool,
    pub(super) read_only: bool,
    pub(super) value: Option<String>,
    pub(super) checked: ToggleState,
    pub(super) checked_explicit: bool,
    pub(super) expanded: Option<bool>,
    pub(super) focusable: bool,
    pub(super) focus_radius: Option<Token<Length>>,
    pub(super) on_press: Option<M>,
    pub(super) on_press_with: Option<Box<dyn Fn() -> M>>,
    /// 激活时把焦点交给该文本输入（标签点击聚焦控件；不产生消息）。
    pub(super) focus_text_input: Option<TextInputState>,
    /// 激活时把焦点移到同一容器内之后的下一个启用可聚焦目标（非文本控件标签点击聚焦控件；不产生消息）。
    pub(super) focus_next: bool,
    pub(super) attrs: SemanticAttrs,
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
    pub(super) fn baseline_state(&self) -> InteractionState {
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

/// crate 内：`Pressable<M>` 转成的元素节点（由运行时/语义桥 downcast 读取与求值）。
#[allow(dead_code)] // 运行时/语义桥随后续任务消费；当前切片由单元测试覆盖。
pub(crate) struct PressableNode<M: Clone + 'static> {
    pub(super) content: Box<dyn Fn(InteractionState) -> Element<M>>,
    pub(super) role: Option<Role>,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    pub(super) disabled: bool,
    pub(super) loading: bool,
    pub(super) selected: bool,
    pub(super) invalid: bool,
    pub(super) required: bool,
    pub(super) read_only: bool,
    pub(super) value: Option<String>,
    pub(super) checked: ToggleState,
    pub(super) checked_explicit: bool,
    pub(super) expanded: Option<bool>,
    pub(super) focusable: bool,
    pub(super) focus_radius: Option<Token<Length>>,
    pub(super) on_press: Option<M>,
    pub(super) on_press_with: Option<Box<dyn Fn() -> M>>,
    /// 激活时移交焦点的文本输入句柄（标签点击聚焦；不产生消息）。
    pub(super) focus_text_input: Option<TextInputState>,
    /// 激活时是否把焦点移到同一容器内之后的下一个启用可聚焦目标（标签点击聚焦控件）。
    pub(super) focus_next: bool,
    pub(super) attrs: SemanticAttrs,
    /// 创建节点时以“Default + 父层属性”求值的内容基线（静态校验与遍历用；运行时用 `evaluate_for` 实时求值）。
    pub(super) baseline: Element<M>,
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
    pub(super) fn derive_actions(&self) -> Vec<Action> {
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
    pub(super) fn derive_states(&self, state: &InteractionState) -> States {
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
