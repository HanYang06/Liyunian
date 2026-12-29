//! focus 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 焦点目标的稳定身份（运行时身份 key，不是坐标、数组下标或语义 id）。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FocusId(pub(super) String);

impl FocusId {
    /// 用稳定 key 构造焦点标识。
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// 稳定 key 文本。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FocusId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for FocusId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for FocusId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl AsRef<str> for FocusId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// 焦点作用域与键盘上下文作用域的稳定身份（稳定 key，不是语义 id）。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeId(pub(super) String);

impl ScopeId {
    /// 用稳定 key 构造作用域标识。
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// 稳定 key 文本。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ScopeId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for ScopeId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ScopeId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// 指针命中目标的稳定身份（运行时把 `LaidOutBox::hit_test` 的最深命中节点映射到它的运行时身份 key）。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PointerTargetId(pub(super) String);

impl PointerTargetId {
    /// 用稳定 key 构造指针目标标识。
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// 稳定 key 文本。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PointerTargetId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for PointerTargetId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for PointerTargetId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// 快捷键动作的稳定标识符（由应用注册；本模块不内置业务动作）。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId(pub(super) String);

impl ActionId {
    /// 用稳定 key 构造动作标识。
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// 稳定 key 文本。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ActionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for ActionId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ActionId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// 焦点目标的激活键角色（闭集）。只决定 Enter/Space 的通用激活规则与文本输入语义，不描述外观。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusRole {
    /// 按钮：Enter 按下立即激活；Space 按下显示 pressed、在内部释放时激活；按住不重复。
    Button,
    /// 链接：与按钮相同的 Enter/Space 激活规则。
    Link,
    /// 复选框：Space 切换；Enter 不绑定。
    CheckBox,
    /// 开关：Space 切换；Enter 不绑定。
    Switch,
    /// 单选按钮：Space 选中；Enter 不绑定（方向键由 roving 组处理）。
    RadioButton,
    /// 标签页：无自身激活键（左右方向键由 FollowFocus roving 组处理）。
    Tab,
    /// 列表行：Enter 按下立即激活、Space 释放激活。
    ListItem,
    /// 菜单项：Enter 按下立即激活、Space 释放激活（在 OnConfirm 组内由组处理）。
    MenuItem,
    /// 组合框触发控件：Enter/Space 激活（打开请求），关闭态 Up/Down 产生 `Expand` 命令（打开并前进一步）。
    ComboBox,
    /// 列表选项：Enter 按下立即激活、Space 释放激活（在 OnConfirm 组内由组处理）。
    Option,
    /// 文本输入（TextField/TextArea）：编辑/导航键交给 TextInput 接线；总有可见光标。
    TextInput,
    /// 其他/纯容器：不绑定激活键（可用 `focusable(true)`/`tab_stop(false)` 作为指针或脚本可聚焦区域）。
    Other,
}

impl FocusRole {
    /// 该角色是否在 Enter 按下时立即激活。
    #[must_use]
    pub fn enter_activates(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Link
                | Self::ListItem
                | Self::MenuItem
                | Self::Option
                | Self::ComboBox
        )
    }

    /// 该角色是否使用 Space 激活（按下挂起、释放激活）。
    #[must_use]
    pub fn space_activates(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Link
                | Self::CheckBox
                | Self::Switch
                | Self::RadioButton
                | Self::ListItem
                | Self::MenuItem
                | Self::Option
                | Self::ComboBox
        )
    }

    /// 该角色是否是文本输入（编辑键走 TextInput 接线，且总有可见光标）。
    #[must_use]
    pub fn is_text_input(self) -> bool {
        matches!(self, Self::TextInput)
    }
}

/// 焦点变化的来源，决定 focus-visible 是否成立（[focus-keyboard.md](../../../docs/design/liyunian-gelv/focus-keyboard.md) §2.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusCause {
    /// 指针点击/按下引起：可聚焦但不显示焦点环。
    Pointer,
    /// 键盘操作（Tab、方向键、Enter/Space 等）引起：必须显示焦点环。
    Keyboard,
    /// 辅助技术动作（语义 Focus/Invoke 等）引起：显示焦点环。
    AssistiveTech,
    /// 运行时/脚本/浮层打开等程序化引起：显示焦点环（只有指针来源不显示）。
    Programmatic,
}

impl FocusCause {
    /// 该来源是否要求显示完整焦点环（指针以外的来源都显示）。
    #[must_use]
    pub fn shows_focus_ring(self) -> bool {
        !matches!(self, Self::Pointer)
    }
}

/// Tab 移动方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabDirection {
    /// Tab：向逻辑顺序的下一个停靠点。
    Forward,
    /// Shift+Tab：向逻辑顺序的上一个停靠点。
    Backward,
}

/// roving 组内的移动步进。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RovingStep {
    /// 下一个启用项。
    Next,
    /// 上一个启用项。
    Previous,
    /// 第一个启用项（Home，需绑定 Home/End）。
    First,
    /// 最后一个启用项（End，需绑定 Home/End）。
    Last,
}

/// 焦点变化的原因（用于状态层/语义树/测试区分移动、回退与归还）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusReason {
    /// Tab/Shift+Tab 焦点导航。
    Tab {
        /// 移动方向。
        direction: TabDirection,
    },
    /// roving 组内方向键/Home/End 移动。
    Roving {
        /// 移动步进。
        step: RovingStep,
    },
    /// roving typeahead 移动。
    Typeahead,
    /// 显式聚焦请求（程序化/指针/辅助技术）。
    FocusRequest,
    /// 浮层/模态作用域打开时的初始焦点。
    OpenScope,
    /// 浮层关闭后归还打开者。
    OpenerRestore,
    /// 当前焦点目标被禁用后的回退。
    TargetDisabled,
    /// 当前焦点目标被移除/卸载后的回退。
    TargetRemoved,
    /// 其他回退（祖先/模态首项/首个停靠点）。
    Fallback,
    /// 回退到窗口默认焦点位置。
    WindowDefault,
    /// 主动清除焦点。
    Cleared,
}

/// 一次焦点变化的结果（纯值，供状态层/语义树/运行时消费）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusChange {
    /// 变化前的焦点（可能已不存在）。
    pub previous: Option<FocusId>,
    /// 变化后的焦点；`None` 表示窗口当前没有焦点。
    pub current: Option<FocusId>,
    /// 变化后是否显示焦点环（键盘/辅助技术/程序化来源为 true，指针来源为 false）。
    pub focus_visible: bool,
    /// 变化来源。
    pub cause: FocusCause,
    /// 变化原因。
    pub reason: FocusReason,
}

/// 焦点模型的错误（目标不存在、被禁用、不可聚焦或位于 inert 子树）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusError {
    /// 目标未注册（不存在/已卸载）。
    UnknownTarget(FocusId),
    /// 目标存在但不可聚焦（禁用、`focusable(false)` 或被模态遮挡为 inert）。
    Unavailable(FocusId),
}

impl fmt::Display for FocusError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTarget(id) => write!(formatter, "焦点目标 `{id}` 未注册"),
            Self::Unavailable(id) => write!(
                formatter,
                "焦点目标 `{id}` 当前不可聚焦（禁用/不可聚焦/inert）"
            ),
        }
    }
}

impl std::error::Error for FocusError {}

/// 一个可聚焦目标的描述（属性由运行时按挂载树同步；`register_target` 以同 id 覆盖更新）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusTarget {
    pub(super) id: FocusId,
    pub(super) parent: Option<FocusId>,
    pub(super) scope: Option<ScopeId>,
    pub(super) role: FocusRole,
    pub(super) label: String,
    pub(super) tab_stop: bool,
    pub(super) enabled: bool,
    pub(super) focusable: bool,
    pub(super) selected: bool,
    pub(super) scrollable: bool,
}

impl FocusTarget {
    /// 新建目标：默认启用、可聚焦、是 Tab 停靠点、不选中、不声明滚动上下文、角色为 [`FocusRole::Other`]。
    #[must_use]
    pub fn new(id: impl Into<FocusId>) -> Self {
        Self {
            id: id.into(),
            parent: None,
            scope: None,
            role: FocusRole::Other,
            label: String::new(),
            tab_stop: true,
            enabled: true,
            focusable: true,
            selected: false,
            scrollable: false,
        }
    }

    /// 最近的可聚焦祖先目标（焦点丢失回退用）；不是坐标上的父容器。
    #[must_use]
    pub fn parent(mut self, id: impl Into<FocusId>) -> Self {
        self.parent = Some(id.into());
        self
    }

    /// 所属焦点/键盘作用域（roving 组、模态或浮层作用域）。
    #[must_use]
    pub fn scope(mut self, id: impl Into<ScopeId>) -> Self {
        self.scope = Some(id.into());
        self
    }

    /// 激活键/文本输入角色。
    #[must_use]
    pub fn role(mut self, role: FocusRole) -> Self {
        self.role = role;
        self
    }

    /// 可见标签（typeahead 匹配用；不匹配 value/内部 key/无障碍名称附加部分）。
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// 是否参与 Tab 顺序（默认 true；非停靠点可聚焦区域设 false；roving 组内成员由组统一计算）。
    #[must_use]
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// 是否启用；禁用目标不可聚焦、不参与 Tab 与 roving、也不接收指针。
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// 是否可接收焦点（禁用时无论该值如何都不可聚焦；只读文本输入保持 true）。
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// 父层受控的选中状态（roving 组 Tab 进入时优先停在当前选中且启用的项）。
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// 是否声明有可滚动上下文（方向键/Home/End/PageUp/PageDown 由该控件优先消费为滚动命令）。
    #[must_use]
    pub fn scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
        self
    }

    /// 稳定身份。
    #[must_use]
    pub fn id(&self) -> &FocusId {
        &self.id
    }

    /// 最近可聚焦祖先。
    #[must_use]
    pub fn parent_id(&self) -> Option<&FocusId> {
        self.parent.as_ref()
    }

    /// 所属焦点作用域。
    #[must_use]
    pub fn scope_id(&self) -> Option<&ScopeId> {
        self.scope.as_ref()
    }

    /// 激活键/文本输入角色。
    #[must_use]
    pub fn role_value(&self) -> FocusRole {
        self.role
    }

    /// 可见标签。
    #[must_use]
    pub fn label_text(&self) -> &str {
        &self.label
    }

    /// 是否参与 Tab 顺序。
    #[must_use]
    pub fn is_tab_stop(&self) -> bool {
        self.tab_stop
    }

    /// 是否启用。
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// 是否可聚焦。
    #[must_use]
    pub fn is_focusable(&self) -> bool {
        self.focusable
    }

    /// 是否选中。
    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// 是否有可滚动上下文。
    #[must_use]
    pub fn is_scrollable(&self) -> bool {
        self.scrollable
    }
}

/// roving 焦点组的移动轴。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RovingAxis {
    /// 纵向：Up/Down 移动。
    Vertical,
    /// 横向：Left/Right 移动。
    Horizontal,
    /// 双向：Up/Left 为上一个，Down/Right 为下一个（线性顺序，不做二维网格）。
    Both,
}

/// roving 焦点组的激活方式（[component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §3.2）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RovingActivation {
    /// 焦点移动同时激活该项（RadioGroup、Tabs）。
    FollowFocus,
    /// 移动只改活动焦点，Enter/Space 才激活/确认（Menu、Listbox）。
    OnConfirm,
}

/// roving 组的闭集配置：轴、激活方式、是否首尾环绕、是否绑定 Home/End、是否启用首字符 typeahead。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RovingFocus {
    pub(super) axis: RovingAxis,
    pub(super) activation: RovingActivation,
    pub(super) wrap: bool,
    pub(super) home_end: bool,
    pub(super) typeahead: bool,
}

impl RovingFocus {
    /// 新建配置：默认环绕、绑定 Home/End、不启用 typeahead。
    #[must_use]
    pub fn new(axis: RovingAxis, activation: RovingActivation) -> Self {
        Self {
            axis,
            activation,
            wrap: true,
            home_end: true,
            typeahead: false,
        }
    }

    /// 是否首尾环绕（默认 true）。
    #[must_use]
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// 是否绑定 Home/End（默认 true；RadioGroup v0 为 false）。
    #[must_use]
    pub fn home_end(mut self, bound: bool) -> Self {
        self.home_end = bound;
        self
    }

    /// 是否启用首字符 typeahead（默认 false；Menu/Listbox 为 true）。
    #[must_use]
    pub fn typeahead(mut self, enabled: bool) -> Self {
        self.typeahead = enabled;
        self
    }

    /// 移动轴。
    #[must_use]
    pub fn axis_value(&self) -> RovingAxis {
        self.axis
    }

    /// 激活方式。
    #[must_use]
    pub fn activation_value(&self) -> RovingActivation {
        self.activation
    }

    /// 是否首尾环绕。
    #[must_use]
    pub fn wraps(&self) -> bool {
        self.wrap
    }

    /// 是否绑定 Home/End。
    #[must_use]
    pub fn has_home_end(&self) -> bool {
        self.home_end
    }

    /// 是否启用 typeahead。
    #[must_use]
    pub fn has_typeahead(&self) -> bool {
        self.typeahead
    }
}

/// 焦点/键盘作用域：roving 组、浮层或模态（`trap`）。作用域是逻辑分组，不是新的窗口或进程。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusScope {
    pub(super) id: ScopeId,
    pub(super) parent: Option<ScopeId>,
    pub(super) roving: Option<RovingFocus>,
    pub(super) trap: bool,
    pub(super) opener: Option<FocusId>,
    pub(super) initial: Option<FocusId>,
    pub(super) dismiss_on_escape: bool,
}

impl FocusScope {
    /// 新建作用域：默认非模态陷阱、无 roving、Esc 可关闭。
    #[must_use]
    pub fn new(id: impl Into<ScopeId>) -> Self {
        Self {
            id: id.into(),
            parent: None,
            roving: None,
            trap: false,
            opener: None,
            initial: None,
            dismiss_on_escape: true,
        }
    }

    /// 外层作用域（用于嵌套模态/浮层与祖先链；对可达性与快捷键屏蔽生效）。
    #[must_use]
    pub fn parent(mut self, id: impl Into<ScopeId>) -> Self {
        self.parent = Some(id.into());
        self
    }

    /// 作为 roving 焦点组（组内只有一个 Tab 停靠点，方向键在成员间移动）。
    #[must_use]
    pub fn roving(mut self, roving: RovingFocus) -> Self {
        self.roving = Some(roving);
        self
    }

    /// 模态焦点陷阱：背景目标 inert、Tab 在作用域内循环；关闭时归还打开者。
    #[must_use]
    pub fn trap(mut self, trap: bool) -> Self {
        self.trap = trap;
        self
    }

    /// 打开该作用域的控件（浮层/模态关闭后焦点归还它，按普通回退规则处理失效打开者）。
    #[must_use]
    pub fn opener(mut self, id: impl Into<FocusId>) -> Self {
        self.opener = Some(id.into());
        self
    }

    /// 打开时声明的初始焦点（仍须是作用域内启用可聚焦的成员）。
    #[must_use]
    pub fn initial(mut self, id: impl Into<FocusId>) -> Self {
        self.initial = Some(id.into());
        self
    }

    /// Esc 是否产生关闭请求（默认 true；禁用时模态仍吞掉 Esc，不落给后台快捷键）。
    #[must_use]
    pub fn dismiss_on_escape(mut self, allow: bool) -> Self {
        self.dismiss_on_escape = allow;
        self
    }

    /// 作用域身份。
    #[must_use]
    pub fn id(&self) -> &ScopeId {
        &self.id
    }

    /// 外层作用域。
    #[must_use]
    pub fn parent_id(&self) -> Option<&ScopeId> {
        self.parent.as_ref()
    }

    /// roving 配置（非 roving 组为 None）。
    #[must_use]
    pub fn roving_config(&self) -> Option<&RovingFocus> {
        self.roving.as_ref()
    }

    /// 是否模态焦点陷阱。
    #[must_use]
    pub fn is_trap(&self) -> bool {
        self.trap
    }

    /// 打开者。
    #[must_use]
    pub fn opener_id(&self) -> Option<&FocusId> {
        self.opener.as_ref()
    }

    /// 声明的初始焦点。
    #[must_use]
    pub fn initial_id(&self) -> Option<&FocusId> {
        self.initial.as_ref()
    }

    /// Esc 是否允许关闭请求。
    #[must_use]
    pub fn allows_escape_dismiss(&self) -> bool {
        self.dismiss_on_escape
    }
}

/// 焦点树的只读快照：供语义树同步（focused/模态/inert）与状态层/测试读取。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusSnapshot {
    /// 当前焦点目标。
    pub focused: Option<FocusId>,
    /// 是否显示完整焦点环。
    pub focus_visible: bool,
    /// 文本输入是否总有可见光标（焦点目标是文本输入时为 true，与焦点环来源无关）。
    pub caret_visible: bool,
    /// 顶层模态作用域（没有模态时为 None）。
    pub modal: Option<ScopeId>,
    /// 因顶层模态而 inert 的目标（语义树应对这些目标及其子树隐藏/不可达）。
    pub inert: Vec<FocusId>,
}

/// 窗口级焦点模型：无全局可变状态，由调用方（运行时）显式持有。
///
/// 目标按注册顺序构成逻辑阅读顺序（不按 z 坐标或屏幕位置排序）；作用域按打开/声明顺序存放，
/// 最后一个 `trap` 作用域决定模态可达范围。所有修改方法都返回可能发生的焦点变化（`Option<FocusChange>`），
/// 不改任何业务状态、不调用回调。
#[derive(Clone, Debug, Default)]
pub struct FocusModel {
    pub(super) targets: Vec<FocusTarget>,
    pub(super) scopes: Vec<FocusScope>,
    pub(super) focused: Option<FocusId>,
    pub(super) focus_visible: bool,
    pub(super) focused_cause: Option<FocusCause>,
    pub(super) window_default: Option<FocusId>,
}
