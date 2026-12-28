//! 焦点、键盘与指针的平台无关模型（[focus-keyboard.md](../../../docs/design/liyunian-gelv/focus-keyboard.md) §2–§7）。
//!
//! 本模块只提供**纯逻辑模型与接口**：不接触 GPUI/窗口/绘制/组件，不调用消息回调，也没有全局可变状态；
//! 焦点、键盘与指针状态都由调用方（运行时/状态层/适配层）显式持有。真实窗口的 GPUI 事件归一化、
//! 命中解析与焦点环绘制由适配层/运行时接线任务完成（见 [README §14](../../../gelv/ui/README.md) 与
//! `docs/notes/2026-12-27/2026-12-27-focus-model.md`）。
//!
//! # 三块模型
//!
//! - [`FocusModel`]：窗口级焦点状态。焦点目标是稳定的 [`FocusId`]（运行时身份 key，不用坐标或下标）；
//!   Tab/Shift+Tab 按逻辑阅读顺序移动停靠点（运行时每帧按 lowering 顺序重排目标，卸载后重挂不漂移），不按 z 或坐标排序；复合控件用一个 [`FocusScope`]
//!   表达 roving 焦点（[`RovingFocus`]：轴、FollowFocus/OnConfirm、环绕、Home/End、typeahead）；
//!   带 `trap(true)` 的作用域是模态：背景目标对键盘/语义变为 inert，Tab 在模态内循环；作用域关闭时
//!   焦点归还 `opener`；焦点目标被禁用/移除/卸载时按「roving 组入口 → 最近合法祖先 → 浮层打开者 →
//!   顶层模态内首个合法项 → 窗口默认 → 首个停靠点」回退。`focus-visible` 只由来源决定：指针聚焦不显示环，
//!   键盘/辅助技术/程序化聚焦显示；文本输入总是保留可见光标（[`FocusModel::caret_visible`]）。
//! - [`KeyDispatcher`]：平台无关的 [`KeyEvent`]/[`Modifiers`]/[`KeyChord`] 与按键分发。优先级从高到低：
//!   输入法消费的键（[`ImeDisposition::Consumed`]）→ 最顶层浮层/模态的局部键（Esc 关闭、非模态浮层 Tab
//!   离开）→ Tab/Shift+Tab 焦点导航 → 当前焦点控件本地键（roving 移动/typeahead、Enter/Space 激活、
//!   文本输入编辑键、滚动上下文导航键）→ 最近的祖先键盘作用域（[`KeyDispatcher`] 的上下文栈）→
//!   全局快捷键。已被消费的键不再冒泡；模态打开时后台上下文与全局快捷键失效（只剩顶层模态作用域链内的
//!   作用域快捷键）；重复键（`repeat`）不重复触发激活或破坏性命令；未消费的键原样返回给调用方作默认动作。
//!   快捷键注册按 `(作用域, 键组合)` 去重，同作用域冲突在注册时返回 [`ShortcutConflict`] 且冲突组合在分发时
//!   不执行任何动作（不依赖注册顺序）。
//! - [`PointerModel`]：指针状态机。hover 只在有效命中（`accepts_pointer`）目标上存在；pressed 与 hover 独立；
//!   按下进入同一交互事务并取得指针捕获（[`PointerCapture`]），离开控件/窗口仍把 move/up 送给原目标；
//!   release/cancel 释放捕获；捕获丢失按取消处理、不补发激活；按钮/可激活项只在目标内释放且未开始拖拽时
//!   激活，拖出释放取消；拖拽型目标（SplitPane 分隔条、滚动条 thumb 等，`draggable`）超过阈值后产生
//!   DragStart/DragMove/DragEnd；disabled 目标不接收指针（`accepts_pointer=false` 的命中被忽略）。命中本身由
//!   运行时用 [`Box::hit_test`](crate::box_model::LaidOutBox::hit_test) 在最终布局矩形与有效裁剪上解析后
//!   以 [`PointerHit`] 传入，本模型不再另算宽松/紧缩盒：圆角不缩命中、阴影/焦点环不参与命中。
//!
//! # 与其它子系统的接口约定
//!
//! - **状态层**：`FocusChange` 映射到状态层焦点事件（`cause == Pointer` → 指针来源、其余 → 键盘/辅助技术来源；
//!   `focus_visible` 即 focus-visible）；`PointerOutcome.events` 的 `HoverEnter/HoverLeave/Press/Release/
//!   CancelInteraction/Activate` 分别映射到 hover/pressed/激活状态；`invalidate_target`（禁用/卸载）对应
//!   状态层的 `SetDisabled`/`Unmount`。本模型只给结果值，不直接改状态层或发消息。
//! - **语义层**：[`FocusModel::snapshot`] 给出 `focused`、`focus_visible`、`caret_visible`、`modal` 与 `inert`
//!   目标清单，运行时据此设置语义节点的 focused 状态、模态标记与 inert 根；语义动作（Invoke/Select/Focus/
//!   Dismiss 等）必须走与本模块相同的激活/焦点命令路径，不另起一套逻辑。
//! - **动效层**：焦点环即时呈现，不做跨控件滑动或延迟（[motion.md](../../../docs/design/liyunian-gelv/motion.md)）；
//!   本模块不持有过渡，`focus_visible` 一变即成立。
//! - **文本输入**：焦点目标是 `FocusRole::TextInput` 时，编辑/导航键在控件本地层被识别为
//!   [`KeyCommand::TextInput`]（含字符、空格、退格/删除、方向键、Home/End、PageUp/PageDown 与主修饰键
//!   A/C/V/X/Z/Y），由后续 `TextInput` 接线把 [`KeyEvent`] 映射为编辑命令；IME 组字时先问输入法：
//!   `ImeDisposition::Consumed` 立即结束分发，`Composing` 表示输入法未消费该键、继续正常分发。
//! - **滚动**：焦点目标声明 `scrollable(true)`（可滚动容器/列表）时，方向键、Home/End、PageUp/PageDown
//!   由该控件优先消费并返回 [`KeyCommand::Scroll`]（[`ScrollCommand`]），不落到祖先/全局；滚动滚入视野由
//!   滚动子系统按焦点/活动项变化调用，不在本模型内。
//! - **运行时**：`KeyCommand` 与 `PointerOutcome` 的 `Activate`/`RovingSelect`/`RovingConfirm`/`DismissOverlay`/
//!   `Shortcut`/`FocusRequest` 是运行时映射到组件回调/消息的唯一入口；同一用户动作只产生一条命令；键盘、
//!   指针与语义动作共用这些命令。
//!
//! # 示例
//!
//! ```
//! use gelv_ui::focus::{FocusCause, FocusModel, FocusTarget, KeyEvent, KeyDispatcher, Key, KeyEnvironment, TabDirection};
//!
//! let mut focus = FocusModel::new();
//! focus.register_target(FocusTarget::new("save").role(gelv_ui::focus::FocusRole::Button));
//! focus.register_target(FocusTarget::new("cancel").role(gelv_ui::focus::FocusRole::Button));
//! focus.focus(&"save".into(), FocusCause::Keyboard).unwrap();
//! let change = focus.move_focus(TabDirection::Forward, FocusCause::Keyboard);
//! assert_eq!(focus.focused().map(|id| id.as_str()), Some("cancel"));
//! assert!(change.is_some());
//! let mut keys = KeyDispatcher::new();
//! let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &KeyEnvironment::default());
//! assert_eq!(outcome.command, Some(gelv_ui::focus::KeyCommand::Activate { target: "cancel".into(), key: gelv_ui::focus::ActivationKey::Enter }));
//! ```
#![allow(
    clippy::too_many_lines,
    clippy::module_name_repetitions,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::struct_excessive_bools,
    clippy::similar_names,
    clippy::doc_markdown,
    // 本模块用逐条展开的 if/if-let 与 match 把设计规则（回退链、分发优先级、指针事务）直接写出来，
    // 不改成 let-chain/`?`/合并分支的机械折叠，也不为 clone 风格做微调：可读性与可审查性优先。
    clippy::collapsible_if,
    clippy::question_mark,
    clippy::manual_contains,
    clippy::map_unwrap_or,
    clippy::match_same_arms,
    clippy::option_as_ref_cloned,
    clippy::semicolon_if_nothing_returned,
    clippy::assigning_clones,
    clippy::assert_is_empty
)]

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::geometry::Point;

/// 焦点目标的稳定身份（运行时身份 key，不是坐标、数组下标或语义 id）。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FocusId(String);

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
pub struct ScopeId(String);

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
pub struct PointerTargetId(String);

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
pub struct ActionId(String);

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
    id: FocusId,
    parent: Option<FocusId>,
    scope: Option<ScopeId>,
    role: FocusRole,
    label: String,
    tab_stop: bool,
    enabled: bool,
    focusable: bool,
    selected: bool,
    scrollable: bool,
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
    axis: RovingAxis,
    activation: RovingActivation,
    wrap: bool,
    home_end: bool,
    typeahead: bool,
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
    id: ScopeId,
    parent: Option<ScopeId>,
    roving: Option<RovingFocus>,
    trap: bool,
    opener: Option<FocusId>,
    initial: Option<FocusId>,
    dismiss_on_escape: bool,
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
    targets: Vec<FocusTarget>,
    scopes: Vec<FocusScope>,
    focused: Option<FocusId>,
    focus_visible: bool,
    focused_cause: Option<FocusCause>,
    window_default: Option<FocusId>,
}

impl FocusModel {
    /// 新建空焦点模型（没有焦点、没有目标、没有作用域）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 窗口默认焦点位置（找不到祖先/打开者/模态首项时的回退目标）；不改变当前焦点。
    pub fn set_window_default(&mut self, target: Option<FocusId>) {
        self.window_default = target;
    }

    /// 当前窗口默认焦点位置。
    #[must_use]
    pub fn window_default(&self) -> Option<&FocusId> {
        self.window_default.as_ref()
    }

    /// 以同 id 注册或更新目标（保留既有逻辑顺序）；焦点目标因此变为不可聚焦时自动回退并返回变化。
    pub fn register_target(&mut self, target: FocusTarget) -> Option<FocusChange> {
        let id = target.id.clone();
        if let Some(pos) = self.target_index(&id) {
            let was_focused = self.focused.as_ref() == Some(&id);
            self.targets[pos] = target;
            let legal = {
                let t = &self.targets[pos];
                t.enabled && t.focusable && self.reachable(t)
            };
            if was_focused && !legal {
                let parent = self.targets[pos].parent.clone();
                let scope = self.targets[pos].scope.clone();
                let enabled = self.targets[pos].enabled;
                let next = self.fallback_after_loss(parent.as_ref(), scope.as_ref());
                let reason = if enabled {
                    FocusReason::Fallback
                } else {
                    FocusReason::TargetDisabled
                };
                return self.transition(Some(id), next, FocusCause::Programmatic, reason);
            }
            None
        } else {
            self.targets.push(target);
            None
        }
    }

    /// 移除目标（卸载/分支卸载）；若它是当前焦点则按回退规则转移并返回变化。
    pub fn remove_target(&mut self, id: &FocusId) -> Option<FocusChange> {
        let Some(pos) = self.target_index(id) else {
            return None;
        };
        let removed = self.targets.remove(pos);
        if self.focused.as_ref() != Some(id) {
            return None;
        }
        let next = self.fallback_after_loss(removed.parent.as_ref(), removed.scope.as_ref());
        let reason = if next.is_some() && next == self.window_default {
            FocusReason::WindowDefault
        } else {
            FocusReason::Fallback
        };
        self.transition(Some(id.clone()), next, FocusCause::Programmatic, reason)
    }

    /// 按给定的逻辑顺序重排已注册目标：列出的目标按其出现顺序排在前，未列出的目标保持原相对顺序排在其后。
    ///
    /// 运行时每帧按 lowering（逻辑阅读）顺序同步目标：目标卸载后重新挂载（虚拟列表回收重建、条件分支）会
    /// 重新注册到末尾；只保留首次注册顺序会让 Tab 顺序随回收漂移。只改顺序，不改焦点、作用域与目标属性。
    pub fn reorder_targets(&mut self, order: &[FocusId]) {
        let mut rank: BTreeMap<&FocusId, usize> = BTreeMap::new();
        for (index, id) in order.iter().enumerate() {
            rank.entry(id).or_insert(index);
        }
        // 稳定排序：列出的目标按给定顺序在前，未列出的按原相对顺序排在最后。
        self.targets
            .sort_by_key(|target| rank.get(&target.id).copied().unwrap_or(usize::MAX));
    }

    /// 启用/禁用目标；禁用当前焦点目标时立即按回退规则转移并返回变化。
    pub fn set_enabled(&mut self, id: &FocusId, enabled: bool) -> Option<FocusChange> {
        let Some(pos) = self.target_index(id) else {
            return None;
        };
        if self.targets[pos].enabled == enabled {
            return None;
        }
        self.targets[pos].enabled = enabled;
        if !enabled && self.focused.as_ref() == Some(id) {
            let parent = self.targets[pos].parent.clone();
            let scope = self.targets[pos].scope.clone();
            let next = self.fallback_after_loss(parent.as_ref(), scope.as_ref());
            return self.transition(
                Some(id.clone()),
                next,
                FocusCause::Programmatic,
                FocusReason::TargetDisabled,
            );
        }
        None
    }

    /// 声明/更新作用域拓扑（roving 组、面板等），不移动焦点；已存在的同 id 作用域被替换。
    pub fn register_scope(&mut self, scope: FocusScope) {
        if let Some(pos) = self.scopes.iter().position(|s| s.id == scope.id) {
            self.scopes[pos] = scope;
        } else {
            self.scopes.push(scope);
        }
    }

    /// 打开浮层/模态作用域：登记并替换同 id 作用域，焦点进入声明初始项/首个启用成员（模态无成员时清空到 None）。
    ///
    /// 成员按作用域子树计算：浮层内容常把可聚焦项包在自身的 `FocusScope`（如 Menu/ListBox 的 roving 组）里，
    /// 这些目标是打开作用域的后代作用域成员，同样算作可进入的成员（成员自身的 roving 仍按它所属的子作用域工作）。
    /// 非模态浮层没有可聚焦成员时保持当前焦点不变（对应不抢焦点的 Popover）。
    pub fn open_scope(&mut self, scope: FocusScope) -> Option<FocusChange> {
        let scope_id = scope.id.clone();
        let trap = scope.trap;
        let initial = scope.initial.clone();
        if let Some(pos) = self.scopes.iter().position(|s| s.id == scope_id) {
            self.scopes.remove(pos);
        }
        self.scopes.push(scope);
        let mut next: Option<FocusId> = None;
        if let Some(init) = initial {
            if let Some(t) = self.target(&init) {
                // 初始焦点可以是作用域自身的直接成员，也可以位于其内的嵌套非模态作用域（如浮层内容里的
                // Menu/FocusScope roving 面板）：按祖先链判断归属，不再要求目标直接挂在打开的作用域上。
                if self.target_legal(t)
                    && t.scope.as_ref().is_some_and(|target_scope| {
                        self.scope_descends_from(Some(target_scope), &scope_id)
                    })
                {
                    next = Some(init);
                }
            }
        }
        if next.is_none() && self.scope(&scope_id).is_some_and(|s| s.roving.is_some()) {
            next = self.roving_entry(&scope_id, false);
        }
        if next.is_none() {
            next = self
                .targets
                .iter()
                .find(|t| {
                    t.scope.as_ref().is_some_and(|s| {
                        s == &scope_id || self.scope_descends_from(Some(s), &scope_id)
                    }) && self.target_legal(t)
                })
                .map(|t| t.id.clone());
        }
        if next.is_none() && trap {
            next = self.tab_stops().into_iter().next();
        }
        if next.is_none() && !trap {
            return None;
        }
        let previous = self.focused.clone();
        self.transition(previous, next, FocusCause::Keyboard, FocusReason::OpenScope)
    }

    /// 关闭作用域（连同其后代作用域）；若焦点在其内，归还打开者/回退并返回变化。
    pub fn close_scope(&mut self, id: &ScopeId) -> Option<FocusChange> {
        let Some(root) = self.scope(id).cloned() else {
            return None;
        };
        let closing: Vec<ScopeId> = self
            .scopes
            .iter()
            .filter(|s| &s.id == id || self.scope_descends_from(Some(&s.id), id))
            .map(|s| s.id.clone())
            .collect();
        let old_focused = self.focused.clone();
        let focus_inside = old_focused.as_ref().is_some_and(|f| {
            self.target(f)
                .is_some_and(|t| t.scope.as_ref().is_some_and(|s| closing.contains(s)))
        });
        self.scopes.retain(|s| !closing.contains(&s.id));
        if !focus_inside {
            return None;
        }
        let next = self.restore_target(root.opener.as_ref(), old_focused.as_ref());
        let reason = if root.opener.is_some() && next.as_ref() == root.opener.as_ref() {
            FocusReason::OpenerRestore
        } else if next.is_some() && next == self.window_default {
            FocusReason::WindowDefault
        } else {
            FocusReason::Fallback
        };
        self.transition(old_focused, next, FocusCause::Programmatic, reason)
    }

    /// 显式聚焦：目标必须已注册、启用、可聚焦且不在 inert 子树；失败返回 [`FocusError`]。
    ///
    /// 已聚焦同一目标且来源相同时不产生变化；来源改变只更新 focus-visible（可能返回变化）。
    pub fn focus(
        &mut self,
        id: &FocusId,
        cause: FocusCause,
    ) -> Result<Option<FocusChange>, FocusError> {
        let Some(t) = self.target(id) else {
            return Err(FocusError::UnknownTarget(id.clone()));
        };
        if !(t.enabled && t.focusable && self.reachable(t)) {
            return Err(FocusError::Unavailable(id.clone()));
        }
        let previous = self.focused.clone();
        Ok(self.transition(previous, Some(id.clone()), cause, FocusReason::FocusRequest))
    }

    /// 清除焦点（指针点击空白处等）；模态打开时拒绝清除（返回 None），避免把模态内必要焦点清掉。
    pub fn clear_focus(&mut self, cause: FocusCause) -> Option<FocusChange> {
        if self.top_modal_scope().is_some() {
            return None;
        }
        let previous = self.focused.clone();
        self.transition(previous, None, cause, FocusReason::Cleared)
    }

    /// Tab/Shift+Tab 按逻辑顺序移动停靠点；模态陷阱内首尾环绕，非模态到边界不移动（返回 None）。
    ///
    /// 当前焦点不在停靠点（例如非停靠点可聚焦区域）时，从它的逻辑位置之后/之前的第一个停靠点开始。
    pub fn move_focus(
        &mut self,
        direction: TabDirection,
        cause: FocusCause,
    ) -> Option<FocusChange> {
        let stops = self.tab_stops();
        if stops.is_empty() {
            return None;
        }
        let trap = self.top_modal_scope().is_some();
        let current = self.focused.clone();
        let stop_index = current
            .as_ref()
            .and_then(|c| stops.iter().position(|s| s == c));
        let current_order = current.as_ref().and_then(|c| self.target_index(c));
        let next = match (direction, stop_index) {
            (TabDirection::Forward, Some(i)) => {
                if i + 1 < stops.len() {
                    Some(stops[i + 1].clone())
                } else if trap {
                    Some(stops[0].clone())
                } else {
                    None
                }
            }
            (TabDirection::Backward, Some(i)) => {
                if i > 0 {
                    Some(stops[i - 1].clone())
                } else if trap {
                    Some(stops[stops.len() - 1].clone())
                } else {
                    None
                }
            }
            (TabDirection::Forward, None) => stops
                .iter()
                .find(|s| {
                    current_order.is_none_or(|pos| self.target_index(s).is_some_and(|i| i > pos))
                })
                .cloned()
                .or_else(|| if trap { stops.first().cloned() } else { None }),
            (TabDirection::Backward, None) => stops
                .iter()
                .rev()
                .find(|s| {
                    current_order.is_none_or(|pos| self.target_index(s).is_some_and(|i| i < pos))
                })
                .cloned()
                .or_else(|| if trap { stops.last().cloned() } else { None }),
        };
        let next = next?;
        if current.as_ref() == Some(&next) {
            return None;
        }
        self.transition(current, Some(next), cause, FocusReason::Tab { direction })
    }

    /// 当前 Tab 停靠点列表（逻辑顺序；roving 组只贡献一个停靠点，模态打开时只含可达目标）。
    #[must_use]
    pub fn tab_stops(&self) -> Vec<FocusId> {
        let mut stops = Vec::new();
        let mut seen_groups: Vec<&ScopeId> = Vec::new();
        for t in &self.targets {
            if let Some(scope_id) = &t.scope {
                // 作用域已关闭/未注册，或位于非模态浮层中的目标不进窗口 Tab 序列：
                // 非模态浮层的 Tab 由分发器关闭浮层并从打开者继续（listbox.md §4）。
                let Some(scope) = self.scope(scope_id) else {
                    continue;
                };
                if self.in_non_modal_overlay(scope_id) {
                    continue;
                }
                if scope.roving.is_some() {
                    if seen_groups.iter().any(|g| *g == scope_id) {
                        continue;
                    }
                    seen_groups.push(scope_id);
                    if let Some(entry) = self.roving_entry(scope_id, true) {
                        stops.push(entry);
                    }
                    continue;
                }
            }
            if t.tab_stop && self.target_legal(t) {
                stops.push(t.id.clone());
            }
        }
        stops
    }

    /// 焦点目标所属作用域的全部成员（含禁用项，按逻辑顺序）；用于运行时/测试读取组结构。
    #[must_use]
    pub fn scope_members(&self, scope: &ScopeId) -> Vec<&FocusTarget> {
        self.targets
            .iter()
            .filter(|t| t.scope.as_ref() == Some(scope))
            .collect()
    }

    /// 在焦点所在的 roving 组内按步进移动焦点（调用方保证该组存在；Home/End 未绑定时返回 None）。
    pub fn move_roving(&mut self, step: RovingStep, cause: FocusCause) -> Option<FocusChange> {
        let current = self.focused.clone()?;
        let target = self.target(&current)?.clone();
        let scope_id = target.scope.clone()?;
        let roving = self.scope(&scope_id)?.roving?;
        if matches!(step, RovingStep::First | RovingStep::Last) && !roving.home_end {
            return None;
        }
        let members: Vec<FocusId> = self
            .targets
            .iter()
            .filter(|t| t.scope.as_ref() == Some(&scope_id) && self.target_legal(t))
            .map(|t| t.id.clone())
            .collect();
        let index = members.iter().position(|m| m == &current)?;
        let len = members.len();
        let next_index = match step {
            RovingStep::Next => {
                if index + 1 < len {
                    index + 1
                } else if roving.wrap {
                    0
                } else {
                    return None;
                }
            }
            RovingStep::Previous => {
                if index > 0 {
                    index - 1
                } else if roving.wrap {
                    len - 1
                } else {
                    return None;
                }
            }
            RovingStep::First => 0,
            RovingStep::Last => len - 1,
        };
        let next = members[next_index].clone();
        if next == current {
            return None;
        }
        self.transition(
            Some(current),
            Some(next),
            cause,
            FocusReason::Roving { step },
        )
    }

    /// 把焦点移到当前 roving 组内的指定启用成员（typeahead 用）；target 必须与当前焦点同组。
    pub fn move_roving_to(
        &mut self,
        id: &FocusId,
        cause: FocusCause,
    ) -> Result<Option<FocusChange>, FocusError> {
        let Some(current) = self.focused.clone() else {
            return Err(FocusError::Unavailable(id.clone()));
        };
        let Some(target) = self.target(id) else {
            return Err(FocusError::UnknownTarget(id.clone()));
        };
        if !(target.enabled && target.focusable && self.reachable(target)) {
            return Err(FocusError::Unavailable(id.clone()));
        }
        let Some(scope_id) = target.scope.clone() else {
            return Err(FocusError::Unavailable(id.clone()));
        };
        let is_roving = self.scope(&scope_id).is_some_and(|s| s.roving.is_some());
        let current_in_scope = self
            .target(&current)
            .is_some_and(|t| t.scope.as_ref() == Some(&scope_id));
        if !is_roving || !current_in_scope {
            return Err(FocusError::Unavailable(id.clone()));
        }
        let previous = self.focused.clone();
        Ok(self.transition(previous, Some(id.clone()), cause, FocusReason::Typeahead))
    }

    /// 聚焦控件收到键盘输入时把 focus-visible 提升为 true（[state.rs](../state.rs) 的 `KeyInput` 语义）；返回是否改变。
    pub fn note_key_input(&mut self) -> bool {
        if self.focused.is_some() && !self.focus_visible {
            self.focus_visible = true;
            true
        } else {
            false
        }
    }

    /// 当前焦点目标。
    #[must_use]
    pub fn focused(&self) -> Option<&FocusId> {
        self.focused.as_ref()
    }

    /// 当前是否显示焦点环。
    #[must_use]
    pub fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    /// 当前焦点的来源（没有焦点时为 None）。
    #[must_use]
    pub fn focused_cause(&self) -> Option<FocusCause> {
        self.focused_cause
    }

    /// 文本输入光标是否应可见：焦点目标是文本输入时恒为 true（指针聚焦不显示环时仍保留光标）。
    #[must_use]
    pub fn caret_visible(&self) -> bool {
        self.focused
            .as_ref()
            .and_then(|id| self.target(id))
            .is_some_and(|t| t.role.is_text_input() && t.enabled)
    }

    /// 当前焦点目标（完整属性）。
    #[must_use]
    pub fn focused_target(&self) -> Option<&FocusTarget> {
        self.focused.as_ref().and_then(|id| self.target(id))
    }

    /// 按 id 取目标。
    #[must_use]
    pub fn target(&self, id: &FocusId) -> Option<&FocusTarget> {
        self.targets.iter().find(|t| &t.id == id)
    }

    /// 全部已注册目标（逻辑顺序）。
    #[must_use]
    pub fn targets(&self) -> &[FocusTarget] {
        &self.targets
    }

    /// 按 id 取作用域。
    #[must_use]
    pub fn scope(&self, id: &ScopeId) -> Option<&FocusScope> {
        self.scopes.iter().find(|s| &s.id == id)
    }

    /// 全部作用域（声明/打开顺序，最后一个是最近打开的）。
    #[must_use]
    pub fn scopes(&self) -> &[FocusScope] {
        &self.scopes
    }

    /// 顶层模态作用域（最后一个 `trap` 作用域）；没有模态时为 None。
    #[must_use]
    pub fn top_modal(&self) -> Option<&ScopeId> {
        self.scopes.iter().rev().find(|s| s.trap).map(|s| &s.id)
    }

    /// 从给定作用域到最外层祖先的作用域链（含自身）；用于模态快捷键范围与祖先查找。
    #[must_use]
    pub fn scope_chain(&self, start: &ScopeId) -> Vec<ScopeId> {
        let mut chain = Vec::new();
        let mut cursor = Some(start.clone());
        let mut guard = 0usize;
        while let Some(id) = cursor {
            chain.push(id.clone());
            cursor = self.scope(&id).and_then(|s| s.parent.clone());
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        chain
    }

    /// 目标是否可达（存在且不在模态 inert 子树中）。
    #[must_use]
    pub fn is_reachable(&self, id: &FocusId) -> bool {
        self.target(id).is_some_and(|t| self.reachable(t))
    }

    /// 目标是否因顶层模态而 inert（目标存在但不可达）。
    #[must_use]
    pub fn is_inert(&self, id: &FocusId) -> bool {
        self.target(id).is_some_and(|t| !self.reachable(t))
    }

    /// 当前因顶层模态而 inert 的全部目标（逻辑顺序）。
    #[must_use]
    pub fn inert_targets(&self) -> Vec<FocusId> {
        self.targets
            .iter()
            .filter(|t| !self.reachable(t))
            .map(|t| t.id.clone())
            .collect()
    }

    /// 只读快照（语义树/状态层/测试同步用）。
    #[must_use]
    pub fn snapshot(&self) -> FocusSnapshot {
        FocusSnapshot {
            focused: self.focused.clone(),
            focus_visible: self.focus_visible,
            caret_visible: self.caret_visible(),
            modal: self.top_modal().cloned(),
            inert: self.inert_targets(),
        }
    }

    /// 目标在 `targets` 中的逻辑位置。
    fn target_index(&self, id: &FocusId) -> Option<usize> {
        self.targets.iter().position(|t| &t.id == id)
    }

    /// 目标是否启用、可聚焦且可达。
    fn target_legal(&self, target: &FocusTarget) -> bool {
        target.enabled && target.focusable && self.reachable(target)
    }

    /// 目标可达性：没有模态时全部可达；有模态时只有其作用域链包含顶层模态的目标可达。
    fn reachable(&self, target: &FocusTarget) -> bool {
        match self.top_modal_scope() {
            None => true,
            Some(trap) => self.scope_descends_from(target.scope.as_ref(), trap),
        }
    }

    /// 顶层模态作用域的内部引用。
    fn top_modal_scope(&self) -> Option<&ScopeId> {
        self.scopes.iter().rev().find(|s| s.trap).map(|s| &s.id)
    }

    /// 该作用域是否位于某个非模态浮层（有 opener 且非 trap）之下；这些成员不进窗口 Tab 序列，
    /// 由分发器在 Tab 时关闭浮层并从打开者继续（listbox.md §4：Tab 离开浮层即关闭）。
    fn in_non_modal_overlay(&self, scope: &ScopeId) -> bool {
        let mut cursor = Some(scope.clone());
        let mut guard = 0usize;
        while let Some(id) = cursor {
            let Some(current) = self.scope(&id) else {
                break;
            };
            if current.opener.is_some() && !current.trap {
                return true;
            }
            if current.trap {
                return false;
            }
            cursor = current.parent.clone();
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        false
    }

    /// 某个作用域（或其自身）是否位于 `ancestor` 之下。
    fn scope_descends_from(&self, scope: Option<&ScopeId>, ancestor: &ScopeId) -> bool {
        let mut cursor = scope.cloned();
        let mut guard = 0usize;
        while let Some(id) = cursor {
            if &id == ancestor {
                return true;
            }
            cursor = self.scope(&id).and_then(|s| s.parent.clone());
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        false
    }

    /// roving 组的单停靠点：当前焦点仍在本组合法成员上且 `prefer_current` 时用它，否则选中项优先、再首个启用项。
    fn roving_entry(&self, scope_id: &ScopeId, prefer_current: bool) -> Option<FocusId> {
        let members: Vec<&FocusTarget> = self
            .targets
            .iter()
            .filter(|t| t.scope.as_ref() == Some(scope_id) && self.target_legal(t))
            .collect();
        if members.is_empty() {
            return None;
        }
        if prefer_current {
            if let Some(current) = &self.focused {
                if members.iter().any(|t| &t.id == current) {
                    return Some(current.clone());
                }
            }
        }
        members
            .iter()
            .find(|t| t.selected)
            .or_else(|| members.first())
            .map(|t| t.id.clone())
    }

    /// 焦点目标所属的 roving 组作用域（若有）。
    fn roving_scope_of(&self, id: &FocusId) -> Option<&FocusScope> {
        let target = self.target(id)?;
        let scope_id = target.scope.as_ref()?;
        let scope = self.scope(scope_id)?;
        scope.roving.as_ref().map(|_| scope)
    }

    /// 焦点所在的最近浮层作用域（有 opener 的作用域链成员；含模态）；没有则退回顶层模态。
    fn overlay_scope_for_focus(&self) -> Option<ScopeId> {
        if let Some(current) = &self.focused {
            let mut cursor = self.target(current).and_then(|t| t.scope.clone());
            let mut guard = 0usize;
            while let Some(id) = cursor {
                let Some(scope) = self.scope(&id) else {
                    break;
                };
                if scope.opener.is_some() && (scope.trap || self.top_modal_scope().is_none()) {
                    return Some(id);
                }
                if scope.trap {
                    return Some(id);
                }
                cursor = scope.parent.clone();
                guard += 1;
                if guard > self.scopes.len() + 1 {
                    break;
                }
            }
        }
        self.top_modal_scope().cloned()
    }

    /// 焦点所在的最近非模态浮层作用域（Tab 离开时关闭）；模态内返回 None。
    fn non_modal_overlay_for_focus(&self) -> Option<ScopeId> {
        let current = self.focused.as_ref()?;
        let mut cursor = self.target(current).and_then(|t| t.scope.clone());
        let mut guard = 0usize;
        while let Some(id) = cursor {
            let Some(scope) = self.scope(&id) else {
                break;
            };
            if scope.trap {
                return None;
            }
            if scope.opener.is_some() {
                return Some(id);
            }
            cursor = scope.parent.clone();
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        None
    }

    /// 沿最近祖先链找第一个合法目标。
    fn ancestor_legal(&self, start: Option<&FocusId>) -> Option<FocusId> {
        let mut cursor = start.cloned();
        let mut guard = 0usize;
        while let Some(id) = cursor {
            let Some(t) = self.target(&id) else {
                break;
            };
            if self.target_legal(t) {
                return Some(id);
            }
            cursor = t.parent.clone();
            guard += 1;
            if guard > self.targets.len() + 1 {
                break;
            }
        }
        None
    }

    /// 窗口默认 → 首个停靠点。
    fn default_fallback(&self) -> Option<FocusId> {
        if let Some(default) = &self.window_default {
            if let Some(t) = self.target(default) {
                if self.target_legal(t) {
                    return Some(default.clone());
                }
            }
        }
        self.tab_stops().into_iter().next()
    }

    /// 关闭浮层/从丢失处回退：打开者 → 旧焦点（若仍合法）→ 默认。
    fn restore_target(
        &self,
        opener: Option<&FocusId>,
        old_focused: Option<&FocusId>,
    ) -> Option<FocusId> {
        if let Some(opener) = opener {
            if let Some(t) = self.target(opener) {
                if self.target_legal(t) {
                    return Some(opener.clone());
                }
                if let Some(found) = self.ancestor_legal(t.parent.as_ref()) {
                    return Some(found);
                }
            }
        }
        if let Some(old) = old_focused {
            if let Some(t) = self.target(old) {
                if let Some(found) = self.ancestor_legal(t.parent.as_ref()) {
                    return Some(found);
                }
            }
        }
        self.default_fallback()
    }

    /// 焦点目标被移除/禁用/不可聚焦后的回退链：roving 组入口 → 最近合法祖先 → 浮层打开者 → 顶层模态首项 → 默认。
    fn fallback_after_loss(
        &self,
        parent: Option<&FocusId>,
        scope: Option<&ScopeId>,
    ) -> Option<FocusId> {
        if let Some(scope_id) = scope {
            if self.scope(scope_id).is_some_and(|s| s.roving.is_some()) {
                if let Some(entry) = self.roving_entry(scope_id, false) {
                    return Some(entry);
                }
            }
        }
        if let Some(found) = self.ancestor_legal(parent) {
            return Some(found);
        }
        let mut cursor = scope.cloned();
        let mut guard = 0usize;
        while let Some(scope_id) = cursor {
            let Some(scope) = self.scope(&scope_id) else {
                break;
            };
            if let Some(opener) = &scope.opener {
                if let Some(t) = self.target(opener) {
                    if self.target_legal(t) {
                        return Some(opener.clone());
                    }
                    if let Some(found) = self.ancestor_legal(t.parent.as_ref()) {
                        return Some(found);
                    }
                }
            }
            cursor = scope.parent.clone();
            guard += 1;
            if guard > self.scopes.len() + 1 {
                break;
            }
        }
        if self.top_modal_scope().is_some() {
            if let Some(first) = self.tab_stops().into_iter().next() {
                return Some(first);
            }
        }
        self.default_fallback()
    }

    /// 应用一次焦点转移并返回变化；状态完全相同（同目标、同可见性、同来源）时不产生事件。
    fn transition(
        &mut self,
        previous: Option<FocusId>,
        next: Option<FocusId>,
        cause: FocusCause,
        reason: FocusReason,
    ) -> Option<FocusChange> {
        let visible = cause.shows_focus_ring() && next.is_some();
        let next_cause = next.as_ref().map(|_| cause);
        if self.focused == next && self.focus_visible == visible && self.focused_cause == next_cause
        {
            return None;
        }
        self.focused = next.clone();
        self.focus_visible = visible;
        self.focused_cause = next_cause;
        Some(FocusChange {
            previous,
            current: next,
            focus_visible: visible,
            cause,
            reason,
        })
    }
}

/// 平台无关的修饰键集合：`primary` 是适配层归一化后的主修饰键（Windows/Linux Ctrl，macOS Cmd）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers(u8);

impl Modifiers {
    /// 没有修饰键。
    pub const NONE: Self = Self(0);
    /// 仅 Shift。
    pub const SHIFT: Self = Self(1);
    /// 仅主修饰键（Ctrl/Cmd）。
    pub const PRIMARY: Self = Self(2);
    /// 仅 Alt。
    pub const ALT: Self = Self(4);

    /// 是否按住主修饰键。
    #[must_use]
    pub const fn primary(self) -> bool {
        self.0 & 2 != 0
    }

    /// 是否按住 Shift。
    #[must_use]
    pub const fn shift(self) -> bool {
        self.0 & 1 != 0
    }

    /// 是否按住 Alt。
    #[must_use]
    pub const fn alt(self) -> bool {
        self.0 & 4 != 0
    }

    /// 是否没有任何修饰键。
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// 叠加主修饰键。
    #[must_use]
    pub const fn with_primary(self) -> Self {
        Self(self.0 | 2)
    }

    /// 叠加 Shift。
    #[must_use]
    pub const fn with_shift(self) -> Self {
        Self(self.0 | 1)
    }

    /// 叠加 Alt。
    #[must_use]
    pub const fn with_alt(self) -> Self {
        Self(self.0 | 4)
    }

    /// 并集（两组合并）。
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// 平台无关的逻辑键（适配层把物理键归一化到这里；不绑定 GPUI）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    /// 字符键（已按当前布局与 Shift 得到字符；中文等输入法文本不走这里而走 IME 事件）。
    Character(char),
    /// Tab。
    Tab,
    /// Enter。
    Enter,
    /// 空格（独立于字符键，用于 Space 激活与 typeahead 清空规则）。
    Space,
    /// Escape。
    Escape,
    /// Backspace。
    Backspace,
    /// Delete。
    Delete,
    /// 上方向键。
    ArrowUp,
    /// 下方向键。
    ArrowDown,
    /// 左方向键。
    ArrowLeft,
    /// 右方向键。
    ArrowRight,
    /// Home。
    Home,
    /// End。
    End,
    /// PageUp。
    PageUp,
    /// PageDown。
    PageDown,
}

/// 键盘事件阶段（按下/释放）；Space 的激活依赖按下挂起、释放触发。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyPhase {
    /// 按下（首次按下 repeat=false，按住重复 repeat=true）。
    Press,
    /// 释放。
    Release,
}

/// 平台无关的按键事件（由适配层归一化后进入分发；主修饰键已按平台归一化到 [`Modifiers::PRIMARY`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    /// 逻辑键。
    pub key: Key,
    /// 修饰键。
    pub modifiers: Modifiers,
    /// 按下或释放。
    pub phase: KeyPhase,
    /// 是否为按住产生的重复事件。
    pub repeat: bool,
}

impl KeyEvent {
    /// 无修饰键的按下事件。
    #[must_use]
    pub const fn press(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::NONE,
            phase: KeyPhase::Press,
            repeat: false,
        }
    }

    /// 无修饰键的释放事件。
    #[must_use]
    pub const fn release(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::NONE,
            phase: KeyPhase::Release,
            repeat: false,
        }
    }

    /// 替换修饰键。
    #[must_use]
    pub const fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }

    /// 设置是否重复。
    #[must_use]
    pub const fn with_repeat(mut self, repeat: bool) -> Self {
        self.repeat = repeat;
        self
    }

    /// 该事件对应的键组合（忽略阶段与重复标志）。
    #[must_use]
    pub const fn chord(&self) -> KeyChord {
        KeyChord {
            key: self.key,
            modifiers: self.modifiers,
        }
    }
}

/// 键组合：逻辑键 + 修饰键的精确匹配（快捷键注册与匹配的单位）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyChord {
    key: Key,
    modifiers: Modifiers,
}

impl KeyChord {
    /// 用逻辑键与修饰键构造。
    #[must_use]
    pub const fn new(key: Key, modifiers: Modifiers) -> Self {
        Self { key, modifiers }
    }

    /// 无修饰键的组合。
    #[must_use]
    pub const fn plain(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::NONE,
        }
    }

    /// 主修饰键 + 键（例如 Ctrl/Cmd+S）。
    #[must_use]
    pub const fn with_primary(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::PRIMARY,
        }
    }

    /// Shift + 键。
    #[must_use]
    pub const fn with_shift(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::SHIFT,
        }
    }

    /// 主修饰键 + Shift + 键。
    #[must_use]
    pub const fn with_primary_shift(key: Key) -> Self {
        Self {
            key,
            modifiers: Modifiers::PRIMARY.union(Modifiers::SHIFT),
        }
    }

    /// 逻辑键。
    #[must_use]
    pub const fn key(self) -> Key {
        self.key
    }

    /// 修饰键。
    #[must_use]
    pub const fn modifiers(self) -> Modifiers {
        self.modifiers
    }
}

/// 快捷键作用域：全局/窗口快捷键，或某个上下文/焦点作用域。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShortcutScope {
    /// 窗口/应用全局快捷键（最低优先级；模态打开时失效）。
    Global,
    /// 具名作用域（祖先键盘上下文栈或顶层模态作用域链中的快捷键）。
    Scope(ScopeId),
}

/// 同作用域快捷键冲突（注册时返回并记录，调试期应报告给开发者）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutConflict {
    /// 冲突所在作用域。
    pub scope: ShortcutScope,
    /// 冲突的键组合。
    pub chord: KeyChord,
    /// 先前已注册的动作。
    pub existing: ActionId,
    /// 本次试图注册的动作。
    pub requested: ActionId,
}

impl fmt::Display for ShortcutConflict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.scope {
            ShortcutScope::Global => write!(formatter, "全局快捷键冲突: {:?}", self.chord)?,
            ShortcutScope::Scope(scope) => {
                write!(formatter, "作用域 `{scope}` 快捷键冲突: {:?}", self.chord)?
            }
        }
        write!(
            formatter,
            " 已有 `{}`，又注册 `{}`",
            self.existing, self.requested
        )
    }
}

impl std::error::Error for ShortcutConflict {}

/// 快捷键注册表：按 `(作用域, 键组合)` 登记动作；冲突记录为 [`ShortcutConflict`]，冲突组合不分发任何动作。
#[derive(Clone, Debug, Default)]
pub struct ShortcutRegistry {
    entries: BTreeMap<(ShortcutScope, KeyChord), Vec<ActionId>>,
    conflicts: Vec<ShortcutConflict>,
}

impl ShortcutRegistry {
    /// 新建空注册表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册快捷键：同作用域同组合已有不同动作时记录冲突并返回 `Err`（该组合此后不分发任何动作）。
    ///
    /// 同一动作重复注册是幂等的；同组合在不同作用域注册不冲突（按分发优先级解析）。
    pub fn register(
        &mut self,
        scope: ShortcutScope,
        chord: KeyChord,
        action: ActionId,
    ) -> Result<(), ShortcutConflict> {
        let entry = self.entries.entry((scope.clone(), chord)).or_default();
        if entry.iter().any(|registered| registered == &action) {
            return Ok(());
        }
        if let Some(existing) = entry.first().cloned() {
            let conflict = ShortcutConflict {
                scope,
                chord,
                existing,
                requested: action.clone(),
            };
            entry.push(action);
            self.conflicts.push(conflict.clone());
            return Err(conflict);
        }
        entry.push(action);
        Ok(())
    }

    /// 某作用域某组合当前登记的动作列表（多于一个表示冲突，分发时不执行任何动作）。
    #[must_use]
    pub fn actions(&self, scope: &ShortcutScope, chord: KeyChord) -> Option<&[ActionId]> {
        self.entries.get(&(scope.clone(), chord)).map(Vec::as_slice)
    }

    /// 至今登记的冲突（按发生顺序）。
    #[must_use]
    pub fn conflicts(&self) -> &[ShortcutConflict] {
        &self.conflicts
    }
}

/// 输入法对当前键的处理结果（适配层先让输入法消费；应用快捷键永远不能抢在输入法之前）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImeDisposition {
    /// 没有组字会话。
    #[default]
    Inactive,
    /// 正在组字，但输入法未消费该键：正常进入编辑命令与快捷键分发。
    Composing,
    /// 输入法消费了该键：分发立即结束（不冒泡、不触发快捷键）。
    Consumed,
}

/// 一次按键分发的环境（由运行时/适配层给出；纯值，不读真实时间）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyEnvironment {
    /// 输入法状态。
    pub ime: ImeDisposition,
    /// 注入时钟的当前时刻（typeahead 缓冲 1 秒窗口与重复判定用）。
    pub now: Duration,
}

impl KeyEnvironment {
    /// 显式构造环境。
    #[must_use]
    pub const fn new(ime: ImeDisposition, now: Duration) -> Self {
        Self { ime, now }
    }
}

/// typeahead 缓冲窗口（约 1 秒无字符输入后清空，[listbox.md](../../../docs/design/liyunian-gelv/listbox.md) §5）。
pub const TYPEAHEAD_WINDOW: Duration = Duration::from_secs(1);

/// 方向键/Home/End/PageUp/PageDown 在滚动上下文里产生的滚动命令（供滚动子系统消费；不是滚动状态 API）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollCommand {
    /// 向上一行。
    LineUp,
    /// 向下一行。
    LineDown,
    /// 向左一行。
    LineLeft,
    /// 向右一行。
    LineRight,
    /// 上一页。
    PageUp,
    /// 下一页。
    PageDown,
    /// 回到开头。
    Home,
    /// 到末尾。
    End,
}

/// 激活键类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationKey {
    /// Enter。
    Enter,
    /// Space。
    Space,
}

/// 组合框关闭态方向键展开时的前进方向（`KeyCommand::Expand` 用）：Up 为上一项、Down 为下一项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpandStep {
    /// 上一项（ArrowUp）。
    Previous,
    /// 下一项（ArrowDown）。
    Next,
}

/// 被消费的键产生的命令（运行时把它映射为组件回调/消息；同一用户动作至多一条命令）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyCommand {
    /// 激活焦点控件（按钮/复选框/开关/单选/列表行/菜单项/选项的 Enter/Space 规则见 [`FocusRole`]）。
    Activate {
        /// 被激活的目标。
        target: FocusId,
        /// 触发激活的键。
        key: ActivationKey,
    },
    /// FollowFocus roving 组移动后产生的选中请求（方向键/Home/End，或 Space 选中当前项）。
    RovingSelect {
        /// roving 作用域。
        scope: ScopeId,
        /// 新的活动/焦点项。
        target: FocusId,
    },
    /// OnConfirm roving 组对活动项的确认请求（Enter/Space；列表/菜单随后关闭并归还焦点）。
    RovingConfirm {
        /// roving 作用域。
        scope: ScopeId,
        /// 被确认的活动项。
        target: FocusId,
    },
    /// 文本输入的编辑/导航键（交给 TextInput 接线映射为编辑命令）。
    TextInput(KeyEvent),
    /// 焦点控件在滚动上下文消费的滚动命令。
    Scroll(ScrollCommand),
    /// 组合框关闭态方向键展开意图：打开列表并从初始活动项前进一步（`Up`/`Down`）。
    Expand {
        /// 被激活的触发控件。
        target: FocusId,
        /// 打开后相对初始活动项的前进方向。
        step: ExpandStep,
    },
    /// 请求关闭最顶层浮层/模态（Esc 或 Tab 离开非模态浮层）。
    DismissOverlay {
        /// 要关闭的作用域。
        scope: ScopeId,
    },
    /// 快捷键动作（由运行时映射为应用动作/消息；本模块不内置业务动作）。
    Shortcut {
        /// 命中的作用域。
        scope: ShortcutScope,
        /// 动作标识。
        action: ActionId,
    },
}

/// 按键被哪一层消费（供运行时/测试判断优先级；`Conflict` 表示该快捷键处于冲突态、未执行动作）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySource {
    /// 输入法消费。
    Ime,
    /// 最顶层浮层/模态局部键（Esc 关闭、Tab 离开非模态浮层）。
    Overlay,
    /// Tab/Shift+Tab 焦点导航。
    Focus,
    /// 焦点控件本地键（roving 移动、激活键）。
    Control,
    /// 文本输入编辑键。
    TextInput,
    /// 滚动上下文命令。
    Scroll,
    /// 祖先作用域快捷键。
    Scope,
    /// 全局快捷键。
    Global,
    /// 冲突的快捷键组合（消费但不执行）。
    Conflict,
}

/// 一次按键分发的完整结果（纯值）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyOutcome {
    /// 原始按键事件。
    pub event: KeyEvent,
    /// 是否被某一层消费（未消费的键不再冒泡，可由运行时作为默认动作处理）。
    pub consumed: bool,
    /// 消费它的层（未消费为 None）。
    pub source: Option<KeySource>,
    /// 消费产生的命令（可能没有，例如只移动焦点或重复键被抑制）。
    pub command: Option<KeyCommand>,
    /// 分发过程中发生的焦点变化。
    pub focus_change: Option<FocusChange>,
}

impl KeyOutcome {
    /// 未被任何层消费（可作为默认动作/命令返回给调用方）。
    #[must_use]
    pub fn unhandled(event: KeyEvent) -> Self {
        Self {
            event,
            consumed: false,
            source: None,
            command: None,
            focus_change: None,
        }
    }

    /// 被某一层消费的结果。
    #[must_use]
    pub fn consumed(
        event: KeyEvent,
        source: KeySource,
        command: Option<KeyCommand>,
        focus_change: Option<FocusChange>,
    ) -> Self {
        Self {
            event,
            consumed: true,
            source: Some(source),
            command,
            focus_change,
        }
    }

    /// 是否允许把原事件当作默认动作处理。
    #[must_use]
    pub fn allows_default(&self) -> bool {
        !self.consumed
    }
}

/// 按键分发器：持有快捷键注册表、键盘上下文作用域栈、typeahead 缓冲与 Space 挂起激活；纯逻辑、无 GPUI。
#[derive(Clone, Debug, Default)]
pub struct KeyDispatcher {
    shortcuts: ShortcutRegistry,
    contexts: Vec<ScopeId>,
    typeahead: TypeaheadBuffer,
    space_pending: Option<FocusId>,
}

/// typeahead 缓冲（连续字符在 [`TYPEAHEAD_WINDOW`] 内合并；由分发器在非字符键/焦点变化/指针按下时清空）。
#[derive(Clone, Debug, Default)]
pub(crate) struct TypeaheadBuffer {
    buffer: String,
    last: Option<Duration>,
}

impl TypeaheadBuffer {
    /// 清空缓冲（非字符键、焦点变化、指针按下、列表关闭/重开）。
    pub(crate) fn clear(&mut self) {
        self.buffer.clear();
        self.last = None;
    }

    /// 追加一个字符；距离上次超过窗口时先清空。
    pub(crate) fn push(&mut self, ch: char, now: Duration, window: Duration) {
        if let Some(last) = self.last {
            if now.saturating_sub(last) > window {
                self.buffer.clear();
            }
        }
        self.buffer.push(ch);
        self.last = Some(now);
    }

    /// 当前缓冲文本。
    pub(crate) fn text(&self) -> &str {
        &self.buffer
    }
}

impl KeyDispatcher {
    /// 新建空分发器（无快捷键、无上下文、无挂起激活）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 快捷键注册表（只读）。
    #[must_use]
    pub fn shortcuts(&self) -> &ShortcutRegistry {
        &self.shortcuts
    }

    /// 注册快捷键（同作用域冲突返回 [`ShortcutConflict`] 并记录）。
    pub fn register_shortcut(
        &mut self,
        scope: ShortcutScope,
        chord: KeyChord,
        action: impl Into<ActionId>,
    ) -> Result<(), ShortcutConflict> {
        self.shortcuts.register(scope, chord, action.into())
    }

    /// 压入一个祖先键盘上下文作用域（栈顶最内层，离焦点最近）。
    pub fn push_context(&mut self, scope: ScopeId) {
        self.contexts.push(scope);
    }

    /// 弹出最近压入的指定作用域（从栈顶向下找）；返回是否弹出了。
    pub fn pop_context(&mut self, scope: &ScopeId) -> bool {
        if let Some(index) = self.contexts.iter().rposition(|s| s == scope) {
            self.contexts.remove(index);
            true
        } else {
            false
        }
    }

    /// 当前上下文作用域栈（从最外层到最内层）。
    #[must_use]
    pub fn context_stack(&self) -> &[ScopeId] {
        &self.contexts
    }

    /// 清空 typeahead 缓冲（运行时在指针按下/点击、浮层关闭与重开时调用）。
    pub fn reset_typeahead(&mut self) {
        self.typeahead.clear();
    }

    /// 分发一次按键；`focus` 是窗口焦点模型（分发可能移动焦点或清挂起激活）。
    pub fn dispatch(
        &mut self,
        focus: &mut FocusModel,
        event: KeyEvent,
        env: &KeyEnvironment,
    ) -> KeyOutcome {
        if event.phase == KeyPhase::Press && !matches!(event.key, Key::Character(_)) {
            self.typeahead.clear();
        }
        if env.ime == ImeDisposition::Consumed {
            return KeyOutcome::consumed(event, KeySource::Ime, None, None);
        }
        if self.space_pending.as_ref() != focus.focused() {
            self.space_pending = None;
        }
        if event.phase == KeyPhase::Release {
            return self.dispatch_release(focus, event);
        }
        if focus.focused().is_some() {
            focus.note_key_input();
        }
        if let Some(outcome) = self.dispatch_overlay_keys(focus, event) {
            return outcome;
        }
        if event.key == Key::Tab && !event.modifiers.primary() && !event.modifiers.alt() {
            let direction = if event.modifiers.shift() {
                TabDirection::Backward
            } else {
                TabDirection::Forward
            };
            let change = focus.move_focus(direction, FocusCause::Keyboard);
            self.space_pending = None;
            self.typeahead.clear();
            return KeyOutcome {
                event,
                consumed: true,
                source: Some(KeySource::Focus),
                command: None,
                focus_change: change,
            };
        }
        if let Some(outcome) = self.dispatch_control_keys(focus, event, env) {
            return outcome;
        }
        if let Some(outcome) = self.dispatch_shortcuts(focus, event) {
            return outcome;
        }
        KeyOutcome::unhandled(event)
    }

    /// 最顶层浮层/模态局部键：Esc 关闭请求；非模态浮层内 Tab 关闭浮层并按正常顺序继续。
    fn dispatch_overlay_keys(
        &mut self,
        focus: &mut FocusModel,
        event: KeyEvent,
    ) -> Option<KeyOutcome> {
        let plain = !event.modifiers.primary() && !event.modifiers.alt();
        if event.key == Key::Escape && plain {
            let scope_id = focus.overlay_scope_for_focus()?;
            let (allow, trap) = focus
                .scope(&scope_id)
                .map(|s| (s.allows_escape_dismiss(), s.is_trap()))
                .unwrap_or((false, false));
            if allow {
                return Some(KeyOutcome {
                    event,
                    consumed: true,
                    source: Some(KeySource::Overlay),
                    command: Some(KeyCommand::DismissOverlay { scope: scope_id }),
                    focus_change: None,
                });
            }
            if trap {
                return Some(KeyOutcome::consumed(event, KeySource::Overlay, None, None));
            }
            return None;
        }
        if event.key == Key::Tab && plain {
            let scope_id = focus.non_modal_overlay_for_focus()?;
            let close_change = focus.close_scope(&scope_id);
            self.space_pending = None;
            self.typeahead.clear();
            let direction = if event.modifiers.shift() {
                TabDirection::Backward
            } else {
                TabDirection::Forward
            };
            let move_change = focus.move_focus(direction, FocusCause::Keyboard);
            return Some(KeyOutcome {
                event,
                consumed: true,
                source: Some(KeySource::Overlay),
                command: Some(KeyCommand::DismissOverlay { scope: scope_id }),
                focus_change: move_change.or(close_change),
            });
        }
        None
    }

    /// 当前焦点控件的本地键：roving 组 → 激活键 → 文本输入编辑键 → 滚动上下文导航键。
    fn dispatch_control_keys(
        &mut self,
        focus: &mut FocusModel,
        event: KeyEvent,
        env: &KeyEnvironment,
    ) -> Option<KeyOutcome> {
        let current = focus.focused().cloned()?;
        let target = focus.target(&current)?.clone();
        if !target.is_enabled() {
            return None;
        }
        let plain = !event.modifiers.primary() && !event.modifiers.alt();
        let roving: Option<(ScopeId, RovingFocus)> =
            focus.roving_scope_of(&current).and_then(|scope| {
                scope
                    .roving_config()
                    .map(|config| (scope.id().clone(), *config))
            });
        let in_roving = roving.is_some();
        if let Some((scope_id, config)) = roving {
            if plain {
                if let Some(step) = roving_step_for_key(config.axis_value(), event.key) {
                    let change = focus.move_roving(step, FocusCause::Keyboard);
                    let command = if change.is_some()
                        && config.activation_value() == RovingActivation::FollowFocus
                    {
                        focus.focused().map(|f| KeyCommand::RovingSelect {
                            scope: scope_id.clone(),
                            target: f.clone(),
                        })
                    } else {
                        None
                    };
                    self.typeahead.clear();
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: change,
                    });
                }
                if matches!(event.key, Key::Home | Key::End) && config.has_home_end() {
                    let step = if event.key == Key::Home {
                        RovingStep::First
                    } else {
                        RovingStep::Last
                    };
                    let change = focus.move_roving(step, FocusCause::Keyboard);
                    let command = if change.is_some()
                        && config.activation_value() == RovingActivation::FollowFocus
                    {
                        focus.focused().map(|f| KeyCommand::RovingSelect {
                            scope: scope_id.clone(),
                            target: f.clone(),
                        })
                    } else {
                        None
                    };
                    self.typeahead.clear();
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: change,
                    });
                }
            }
            if let Key::Character(ch) = event.key {
                if config.has_typeahead() && plain {
                    self.typeahead.push(ch, env.now, TYPEAHEAD_WINDOW);
                    let next_id: Option<FocusId> = {
                        let members: Vec<FocusTarget> = focus
                            .scope_members(&scope_id)
                            .into_iter()
                            .filter(|t| t.is_enabled() && t.is_focusable())
                            .cloned()
                            .collect();
                        let labels: Vec<(&FocusId, &str)> =
                            members.iter().map(|t| (t.id(), t.label_text())).collect();
                        let current_index = members.iter().position(|t| t.id() == &current);
                        typeahead_match(&labels, current_index, self.typeahead.text())
                            .map(|index| members[index].id().clone())
                    };
                    let change = next_id.and_then(|id| {
                        focus
                            .move_roving_to(&id, FocusCause::Keyboard)
                            .ok()
                            .flatten()
                    });
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command: None,
                        focus_change: change,
                    });
                }
            }
            if event.key == Key::Space && plain {
                if !event.repeat {
                    self.space_pending = Some(current.clone());
                }
                self.typeahead.clear();
                return Some(KeyOutcome::consumed(event, KeySource::Control, None, None));
            }
            if event.key == Key::Enter
                && plain
                && config.activation_value() == RovingActivation::OnConfirm
            {
                self.typeahead.clear();
                let command = if event.repeat {
                    None
                } else {
                    Some(KeyCommand::RovingConfirm {
                        scope: scope_id.clone(),
                        target: current.clone(),
                    })
                };
                return Some(KeyOutcome {
                    event,
                    consumed: true,
                    source: Some(KeySource::Control),
                    command,
                    focus_change: None,
                });
            }
        }
        if plain && !in_roving {
            match event.key {
                // 组合框（Select 触发控件）关闭态 Up/Down：打开请求 + 打开后从初始活动项前进一步；
                // Enter/Space 仍走下面的激活键（打开且不移动）。重复按下不重复产生展开命令。
                Key::ArrowUp | Key::ArrowDown if target.role_value() == FocusRole::ComboBox => {
                    self.typeahead.clear();
                    let command = if event.repeat {
                        None
                    } else {
                        Some(KeyCommand::Expand {
                            target: current.clone(),
                            step: if event.key == Key::ArrowUp {
                                ExpandStep::Previous
                            } else {
                                ExpandStep::Next
                            },
                        })
                    };
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: None,
                    });
                }
                Key::Enter if target.role_value().enter_activates() => {
                    let command = if event.repeat {
                        None
                    } else {
                        Some(KeyCommand::Activate {
                            target: current.clone(),
                            key: ActivationKey::Enter,
                        })
                    };
                    return Some(KeyOutcome {
                        event,
                        consumed: true,
                        source: Some(KeySource::Control),
                        command,
                        focus_change: None,
                    });
                }
                Key::Space if target.role_value().space_activates() => {
                    if !event.repeat {
                        self.space_pending = Some(current.clone());
                    }
                    self.typeahead.clear();
                    return Some(KeyOutcome::consumed(event, KeySource::Control, None, None));
                }
                _ => {}
            }
        }
        if target.role_value().is_text_input() && is_text_editing_key(event) {
            self.typeahead.clear();
            return Some(KeyOutcome {
                event,
                consumed: true,
                source: Some(KeySource::TextInput),
                command: Some(KeyCommand::TextInput(event)),
                focus_change: None,
            });
        }
        if target.is_scrollable() && plain {
            if let Some(command) = scroll_command_for(event.key) {
                self.typeahead.clear();
                return Some(KeyOutcome {
                    event,
                    consumed: true,
                    source: Some(KeySource::Scroll),
                    command: Some(KeyCommand::Scroll(command)),
                    focus_change: None,
                });
            }
        }
        None
    }

    /// 释放事件：只有 Space 的释放参与激活（按下挂起、释放触发；重复按下不重新挂起）。
    fn dispatch_release(&mut self, focus: &mut FocusModel, event: KeyEvent) -> KeyOutcome {
        if event.key != Key::Space {
            return KeyOutcome::unhandled(event);
        }
        let Some(pending) = self.space_pending.take() else {
            return KeyOutcome::unhandled(event);
        };
        if focus.focused() != Some(&pending) {
            return KeyOutcome::unhandled(event);
        }
        let Some(target) = focus.target(&pending).cloned() else {
            return KeyOutcome::consumed(event, KeySource::Control, None, None);
        };
        if !target.is_enabled() {
            return KeyOutcome::consumed(event, KeySource::Control, None, None);
        }
        let command = if let Some(scope) = focus.roving_scope_of(&pending) {
            let scope_id = scope.id().clone();
            let activation = scope
                .roving_config()
                .map_or(RovingActivation::OnConfirm, |config| {
                    config.activation_value()
                });
            match activation {
                RovingActivation::FollowFocus => Some(KeyCommand::RovingSelect {
                    scope: scope_id,
                    target: pending.clone(),
                }),
                RovingActivation::OnConfirm => Some(KeyCommand::RovingConfirm {
                    scope: scope_id,
                    target: pending.clone(),
                }),
            }
        } else if target.role_value().space_activates() {
            Some(KeyCommand::Activate {
                target: pending.clone(),
                key: ActivationKey::Space,
            })
        } else {
            None
        };
        KeyOutcome {
            event,
            consumed: true,
            source: Some(KeySource::Control),
            command,
            focus_change: None,
        }
    }

    /// 祖先上下文作用域（内层在前）→ 全局快捷键；模态打开时只允许顶层模态作用域链内的作用域。
    fn dispatch_shortcuts(&self, focus: &FocusModel, event: KeyEvent) -> Option<KeyOutcome> {
        let chord = event.chord();
        let modal = focus.top_modal().cloned();
        let modal_chain: Vec<ScopeId> = modal
            .as_ref()
            .map(|scope| focus.scope_chain(scope))
            .unwrap_or_default();
        let mut candidates: Vec<ScopeId> = Vec::new();
        for context in self.contexts.iter().rev() {
            if modal.is_some() && !modal_chain.contains(context) {
                continue;
            }
            if !candidates.contains(context) {
                candidates.push(context.clone());
            }
        }
        if modal.is_some() {
            for scope in &modal_chain {
                if !candidates.contains(scope) {
                    candidates.push(scope.clone());
                }
            }
        }
        for scope in candidates {
            if let Some(outcome) =
                resolve_shortcut(&self.shortcuts, &ShortcutScope::Scope(scope), event, chord)
            {
                return Some(outcome);
            }
        }
        if modal.is_none() {
            if let Some(outcome) =
                resolve_shortcut(&self.shortcuts, &ShortcutScope::Global, event, chord)
            {
                return Some(outcome);
            }
        }
        None
    }
}

/// 在一个作用域里解析快捷键：冲突或无匹配 → None/冲突结果；重复按键不重复执行动作（仍消费该组合）。
fn resolve_shortcut(
    registry: &ShortcutRegistry,
    scope: &ShortcutScope,
    event: KeyEvent,
    chord: KeyChord,
) -> Option<KeyOutcome> {
    let actions = registry.actions(scope, chord)?;
    let source = if matches!(scope, ShortcutScope::Global) {
        KeySource::Global
    } else {
        KeySource::Scope
    };
    if actions.len() > 1 {
        return Some(KeyOutcome {
            event,
            consumed: true,
            source: Some(KeySource::Conflict),
            command: None,
            focus_change: None,
        });
    }
    let action = actions[0].clone();
    let command = if event.repeat {
        None
    } else {
        Some(KeyCommand::Shortcut {
            scope: scope.clone(),
            action,
        })
    };
    Some(KeyOutcome {
        event,
        consumed: true,
        source: Some(source),
        command,
        focus_change: None,
    })
}

/// 方向键按 roving 轴映射到步进（Both：Up/Left 上一个、Down/Right 下一个）。
fn roving_step_for_key(axis: RovingAxis, key: Key) -> Option<RovingStep> {
    match (axis, key) {
        (RovingAxis::Vertical | RovingAxis::Both, Key::ArrowUp) => Some(RovingStep::Previous),
        (RovingAxis::Vertical | RovingAxis::Both, Key::ArrowDown) => Some(RovingStep::Next),
        (RovingAxis::Horizontal | RovingAxis::Both, Key::ArrowLeft) => Some(RovingStep::Previous),
        (RovingAxis::Horizontal | RovingAxis::Both, Key::ArrowRight) => Some(RovingStep::Next),
        _ => None,
    }
}

/// 该键是否是文本输入的编辑/导航键（Tab、Escape 不在此列：Tab 走焦点顺序，Esc 走浮层/快捷键）。
fn is_text_editing_key(event: KeyEvent) -> bool {
    let modifiers = event.modifiers;
    if !modifiers.primary() && !modifiers.alt() {
        match event.key {
            Key::Character(_)
            | Key::Space
            | Key::Backspace
            | Key::Delete
            | Key::Enter
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown => return true,
            Key::Tab | Key::Escape => {}
        }
    }
    if modifiers.primary() && !modifiers.alt() {
        match event.key {
            Key::Character(character) => {
                return matches!(
                    character.to_ascii_lowercase(),
                    'a' | 'c' | 'v' | 'x' | 'z' | 'y'
                );
            }
            Key::Backspace
            | Key::Delete
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::Home
            | Key::End => return true,
            _ => {}
        }
    }
    false
}

/// 导航键到滚动命令的映射（滚动上下文里由焦点控件优先消费）。
fn scroll_command_for(key: Key) -> Option<ScrollCommand> {
    match key {
        Key::ArrowUp => Some(ScrollCommand::LineUp),
        Key::ArrowDown => Some(ScrollCommand::LineDown),
        Key::ArrowLeft => Some(ScrollCommand::LineLeft),
        Key::ArrowRight => Some(ScrollCommand::LineRight),
        Key::PageUp => Some(ScrollCommand::PageUp),
        Key::PageDown => Some(ScrollCommand::PageDown),
        Key::Home => Some(ScrollCommand::Home),
        Key::End => Some(ScrollCommand::End),
        _ => None,
    }
}

/// typeahead 查找：返回应在的成员下标（忽略大小写前缀匹配、跳过标签开头空白；规则见 listbox.md §5）。
fn typeahead_match(
    labels: &[(&FocusId, &str)],
    current: Option<usize>,
    buffer: &str,
) -> Option<usize> {
    let texts: Vec<&str> = labels.iter().map(|(_, label)| *label).collect();
    typeahead_match_labels(&texts, current, buffer)
}

/// 按可见标签列表做 typeahead 查找（与 [`typeahead_match`] 同一算法；虚拟列表只物化启用项标签时复用）。
pub(crate) fn typeahead_match_labels(
    labels: &[&str],
    current: Option<usize>,
    buffer: &str,
) -> Option<usize> {
    let count = labels.len();
    if count == 0 {
        return None;
    }
    let normalized: Vec<String> = labels
        .iter()
        .map(|label| label.trim_start().to_lowercase())
        .collect();
    let query = buffer.to_lowercase();
    if let Some(index) = current {
        if normalized
            .get(index)
            .is_some_and(|label| label.starts_with(&query))
        {
            return Some(index);
        }
    }
    let start = current.map_or(0, |index| (index + 1) % count);
    for offset in 0..count {
        let index = (start + offset) % count;
        if normalized[index].starts_with(&query) {
            return Some(index);
        }
    }
    let last_character = buffer.chars().last()?.to_lowercase().to_string();
    for offset in 0..count {
        let index = (start + offset) % count;
        if normalized[index].starts_with(&last_character) {
            return Some(index);
        }
    }
    None
}

/// 指针拖动启动阈值（dp）的默认值：按下后移动超过该距离才进入拖拽（SplitPane/滚动条等）。
pub const DRAG_THRESHOLD_DEFAULT: f64 = 4.0;

/// 指针模型的选项（拖拽阈值；纯值，不含样式 token）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerOptions {
    drag_threshold: f64,
}

impl Default for PointerOptions {
    fn default() -> Self {
        Self {
            drag_threshold: DRAG_THRESHOLD_DEFAULT,
        }
    }
}

impl PointerOptions {
    /// 默认选项（阈值为 [`DRAG_THRESHOLD_DEFAULT`]）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置拖动阈值（dp）；非有限或负值按 0 处理。
    #[must_use]
    pub fn drag_threshold(mut self, dp: f64) -> Self {
        self.drag_threshold = if dp.is_finite() { dp.max(0.0) } else { 0.0 };
        self
    }

    /// 当前拖动阈值（dp）。
    #[must_use]
    pub fn drag_threshold_dp(&self) -> f64 {
        self.drag_threshold
    }
}

/// 指针按键（平台无关；适配层把左/右/中键归一化到这里）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    /// 主键（Windows 左键）。
    Primary,
    /// 次键（Windows 右键）。
    Secondary,
    /// 中键。
    Middle,
}

/// 指针样式角色（闭集结果，由悬停/拖拽状态导出；不是唯一可交互信号）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerStyle {
    /// 非交互区域（无命中）。
    #[default]
    Default,
    /// 可点击（按钮、链接、开关等 `activation` 目标）。
    Clickable,
    /// 文本输入（文本字段/区域）。
    TextInput,
    /// 拖动（拖拽事务进行中：SplitPane 分隔条、滚动条 thumb）。
    Drag,
    /// 禁用控件（不接收指针、不可命中）。
    Disabled,
}

/// 一次命中的解析结果：运行时用最终布局矩形与有效裁剪（[`LaidOutBox::hit_test`](crate::box_model::LaidOutBox::hit_test)）
/// 找到最深命中节点后，把它的运行时身份与属性填入这里；本模型不再另算命中盒。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerHit {
    /// 命中目标的稳定身份。
    pub target: PointerTargetId,
    /// 目标是否接受指针（启用且可交互）；禁用/只读装饰目标为 false（模型按未命中处理）。
    pub accepts_pointer: bool,
    /// 按下是否请求焦点（指针点击可聚焦目标）。
    pub focusable: bool,
    /// 指针样式角色。
    pub style: PointerStyle,
    /// 是否为拖拽型目标（超过阈值产生 DragStart/DragMove/DragEnd；为 false 时只做按压事务）。
    pub draggable: bool,
    /// 是否在目标内释放时激活（按钮/选项/开关等）；false 表示按下不产生激活（如文本选择、拖拽条）。
    pub activation: bool,
}

impl PointerHit {
    /// 可交互可激活目标的默认命中（`accepts_pointer=true`、`focusable=true`、`Clickable`、非拖拽、释放时激活）。
    #[must_use]
    pub fn new(target: impl Into<PointerTargetId>) -> Self {
        Self {
            target: target.into(),
            accepts_pointer: true,
            focusable: true,
            style: PointerStyle::Clickable,
            draggable: false,
            activation: true,
        }
    }

    /// 禁用/不接收指针的命中（模型按未命中处理，用于显式表达命中测试排除 disabled 目标）。
    #[must_use]
    pub fn disabled(target: impl Into<PointerTargetId>) -> Self {
        Self {
            target: target.into(),
            accepts_pointer: false,
            focusable: false,
            style: PointerStyle::Disabled,
            draggable: false,
            activation: false,
        }
    }
}

/// 指针输入事件（平台无关；位置是窗口 dp 坐标，命中已由运行时解析）。
#[derive(Clone, Debug, PartialEq)]
pub enum PointerEvent {
    /// 指针移动。
    Move {
        /// 窗口坐标（dp）。
        position: Point,
        /// 当前有效命中（未命中/不可交互为 None）。
        hit: Option<PointerHit>,
    },
    /// 按键按下。
    Down {
        /// 窗口坐标（dp）。
        position: Point,
        /// 按下的按键。
        button: PointerButton,
        /// 当前有效命中。
        hit: Option<PointerHit>,
    },
    /// 按键释放。
    Up {
        /// 窗口坐标（dp）。
        position: Point,
        /// 释放的按键。
        button: PointerButton,
        /// 当前有效命中。
        hit: Option<PointerHit>,
    },
    /// 指针离开窗口（清 hover；已取得的捕获与拖拽事务保留，仍把 move/up 送给原目标）。
    Leave,
    /// 窗口失焦（清 hover 并取消当前事务：释放捕获、不补发激活）。
    WindowBlur,
    /// 系统取消当前交互事务（释放捕获、不补发激活）。
    Cancel,
    /// 指针捕获丢失（按取消处理，不补发激活）。
    CaptureLost,
}

/// 指针捕获记录：一次按下事务的原目标与按键（release/cancel/丢失时释放）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerCapture {
    /// 捕获目标。
    pub target: PointerTargetId,
    /// 发起事务的按键。
    pub button: PointerButton,
}

/// 进行中的拖拽会话（超过阈值后开始；位置为窗口 dp 坐标）。
#[derive(Clone, Debug, PartialEq)]
pub struct DragState {
    /// 拖拽目标。
    pub target: PointerTargetId,
    /// 发起事务的按键。
    pub button: PointerButton,
    /// 按下/拖拽起点。
    pub origin: Point,
    /// 最新指针位置。
    pub position: Point,
}

/// 指针状态机的输出事件（运行时映射到状态层/焦点/消息；不直接调用回调）。
#[derive(Clone, Debug, PartialEq)]
pub enum PointerEventOut {
    /// 指针进入交互目标。
    HoverEnter {
        /// 新 hover 目标。
        target: PointerTargetId,
    },
    /// 指针离开交互目标（同时清除该目标的 pressed 视觉）。
    HoverLeave {
        /// 离开的 hover 目标。
        target: PointerTargetId,
    },
    /// 在交互目标上按下（或在捕获中重新进入原目标）：pressed 开始。
    Press {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 释放按键并结束按压视觉（是否激活由 Activate 事件另行表达）。
    Release {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 事务被取消/捕获丢失（清 pressed 视觉，不产生激活）。
    CancelInteraction {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 在目标内释放且未开始拖拽：激活目标。
    Activate {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 按下可聚焦目标：请求把焦点移到这里（运行时以 [`FocusCause::Pointer`] 调 [`FocusModel::focus`]）。
    FocusRequest {
        /// 目标。
        target: PointerTargetId,
    },
    /// 按下后取得指针捕获（同一交互事务）。
    CaptureAcquired {
        /// 捕获目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 捕获已释放（release/cancel/丢失/禁用卸载）。
    CaptureReleased {
        /// 原捕获目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 拖拽超过阈值开始。
    DragStart {
        /// 拖拽目标。
        target: PointerTargetId,
        /// 起点。
        origin: Point,
        /// 当前位置。
        position: Point,
    },
    /// 拖拽进行中的移动。
    DragMove {
        /// 拖拽目标。
        target: PointerTargetId,
        /// 起点。
        origin: Point,
        /// 当前位置。
        position: Point,
        /// 相对起点的位移。
        delta: Point,
    },
    /// 拖拽结束（release 为 cancelled=false；cancel/丢失/禁用卸载为 true）。
    DragEnd {
        /// 拖拽目标。
        target: PointerTargetId,
        /// 起点。
        origin: Point,
        /// 结束位置。
        position: Point,
        /// 是否被取消（取消不补发激活）。
        cancelled: bool,
    },
    /// 指针样式变化。
    StyleChanged(PointerStyle),
}

/// 一次指针处理的结果：输出事件与处理后指针样式。
#[derive(Clone, Debug, PartialEq)]
pub struct PointerOutcome {
    /// 按发生顺序排列的输出事件。
    pub events: Vec<PointerEventOut>,
    /// 处理后的指针样式。
    pub pointer_style: PointerStyle,
}

/// 当前按压事务的内部记录（按下时的命中属性在事务期间保持不变）。
#[derive(Clone, Debug)]
struct PointerTransaction {
    target: PointerTargetId,
    button: PointerButton,
    origin: Point,
    draggable: bool,
    activation: bool,
}

/// 指针状态机：hover、pressed、指针捕获、拖拽与指针样式；纯逻辑、无 GPUI、不直接调用消息回调。
#[derive(Clone, Debug)]
pub struct PointerModel {
    options: PointerOptions,
    hover: Option<PointerHit>,
    transaction: Option<PointerTransaction>,
    capture: Option<PointerCapture>,
    drag: Option<DragState>,
    style: PointerStyle,
    last_position: Option<Point>,
}

impl Default for PointerModel {
    fn default() -> Self {
        Self {
            options: PointerOptions::default(),
            hover: None,
            transaction: None,
            capture: None,
            drag: None,
            style: PointerStyle::Default,
            last_position: None,
        }
    }
}

impl PointerModel {
    /// 新建指针模型（默认选项）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 使用指定选项新建指针模型。
    #[must_use]
    pub fn with_options(options: PointerOptions) -> Self {
        Self {
            options,
            ..Self::default()
        }
    }

    /// 当前选项。
    #[must_use]
    pub fn options(&self) -> PointerOptions {
        self.options
    }

    /// 当前 hover 目标（仅在有效命中上）。
    #[must_use]
    pub fn hovered(&self) -> Option<&PointerTargetId> {
        self.hover.as_ref().map(|hit| &hit.target)
    }

    /// 当前 pressed 视觉目标：捕获目标且指针仍在其命中区内（与 hover 独立；拖出后为 None）。
    #[must_use]
    pub fn pressed(&self) -> Option<&PointerTargetId> {
        let capture = self.capture.as_ref()?;
        let hover_target = self.hover.as_ref().map(|hit| &hit.target)?;
        if hover_target == &capture.target {
            Some(&capture.target)
        } else {
            None
        }
    }

    /// 当前指针捕获（按下事务期间存在）。
    #[must_use]
    pub fn captured(&self) -> Option<&PointerCapture> {
        self.capture.as_ref()
    }

    /// 当前进行中的拖拽会话（超过阈值后才存在）。
    #[must_use]
    pub fn dragging(&self) -> Option<&DragState> {
        self.drag.as_ref()
    }

    /// 当前指针样式角色。
    #[must_use]
    pub fn pointer_style(&self) -> PointerStyle {
        self.style
    }

    /// 最近一次指针位置（窗口 dp 坐标；捕获事务越过窗口后仍会更新）。
    #[must_use]
    pub fn last_position(&self) -> Option<Point> {
        self.last_position
    }

    /// 处理一次指针事件并返回输出事件与样式。
    pub fn handle(&mut self, event: PointerEvent) -> PointerOutcome {
        let mut events = Vec::new();
        match event {
            PointerEvent::Move { position, hit } => {
                self.last_position = Some(position);
                self.update_hover(valid_hit(hit), &mut events);
                self.advance_capture(position, &mut events);
            }
            PointerEvent::Down {
                position,
                button,
                hit,
            } => {
                self.last_position = Some(position);
                self.update_hover(valid_hit(hit.clone()), &mut events);
                if self.capture.is_none() {
                    if let Some(valid) = valid_hit(hit) {
                        let target = valid.target.clone();
                        self.capture = Some(PointerCapture {
                            target: target.clone(),
                            button,
                        });
                        self.transaction = Some(PointerTransaction {
                            target: target.clone(),
                            button,
                            origin: position,
                            draggable: valid.draggable,
                            activation: valid.activation,
                        });
                        events.push(PointerEventOut::Press {
                            target: target.clone(),
                            button,
                        });
                        events.push(PointerEventOut::CaptureAcquired {
                            target: target.clone(),
                            button,
                        });
                        if valid.focusable {
                            events.push(PointerEventOut::FocusRequest { target });
                        }
                    }
                }
            }
            PointerEvent::Up {
                position,
                button,
                hit,
            } => {
                self.last_position = Some(position);
                self.update_hover(valid_hit(hit), &mut events);
                self.finish_release(position, button, &mut events);
            }
            PointerEvent::Leave => {
                self.update_hover(None, &mut events);
            }
            PointerEvent::WindowBlur => {
                self.update_hover(None, &mut events);
                self.cancel_transaction(&mut events);
            }
            PointerEvent::Cancel | PointerEvent::CaptureLost => {
                self.cancel_transaction(&mut events);
            }
        }
        self.refresh_style(&mut events);
        PointerOutcome {
            events,
            pointer_style: self.style,
        }
    }

    /// 目标被禁用/卸载/移出命中树：清 hover 与相关按下/捕获/拖拽事务（不补发激活）。
    pub fn invalidate_target(&mut self, target: &PointerTargetId) -> PointerOutcome {
        let mut events = Vec::new();
        if self.hover.as_ref().is_some_and(|hit| &hit.target == target) {
            self.hover = None;
            events.push(PointerEventOut::HoverLeave {
                target: target.clone(),
            });
        }
        if self
            .capture
            .as_ref()
            .is_some_and(|capture| &capture.target == target)
        {
            self.cancel_transaction(&mut events);
        } else if self
            .transaction
            .as_ref()
            .is_some_and(|transaction| &transaction.target == target)
        {
            self.transaction = None;
        }
        self.refresh_style(&mut events);
        PointerOutcome {
            events,
            pointer_style: self.style,
        }
    }

    /// 更新 hover 目标；捕获期间指针重新进入原捕获目标时补发 Press 以恢复 pressed 视觉。
    fn update_hover(&mut self, hit: Option<PointerHit>, events: &mut Vec<PointerEventOut>) {
        let new_target = hit.as_ref().map(|h| h.target.clone());
        let old_target = self.hover.as_ref().map(|h| h.target.clone());
        if old_target != new_target {
            if let Some(old) = &old_target {
                events.push(PointerEventOut::HoverLeave {
                    target: old.clone(),
                });
            }
            if let Some(new) = &new_target {
                events.push(PointerEventOut::HoverEnter {
                    target: new.clone(),
                });
                if let Some(capture) = &self.capture {
                    if &capture.target == new {
                        events.push(PointerEventOut::Press {
                            target: new.clone(),
                            button: capture.button,
                        });
                    }
                }
            }
        }
        self.hover = hit;
    }

    /// 捕获事务中的移动：超过阈值开始拖拽，拖拽中持续发 DragMove（离开控件/窗口仍送原目标）。
    fn advance_capture(&mut self, position: Point, events: &mut Vec<PointerEventOut>) {
        if self.capture.is_none() {
            return;
        }
        let Some(transaction) = self.transaction.as_ref().cloned() else {
            return;
        };
        if let Some(drag) = &mut self.drag {
            drag.position = position;
            events.push(PointerEventOut::DragMove {
                target: drag.target.clone(),
                origin: drag.origin,
                position,
                delta: Point::new(position.x - drag.origin.x, position.y - drag.origin.y),
            });
            return;
        }
        if !transaction.draggable {
            return;
        }
        let dx = position.x - transaction.origin.x;
        let dy = position.y - transaction.origin.y;
        let distance = (dx * dx + dy * dy).sqrt();
        if distance >= self.options.drag_threshold {
            let drag = DragState {
                target: transaction.target.clone(),
                button: transaction.button,
                origin: transaction.origin,
                position,
            };
            events.push(PointerEventOut::DragStart {
                target: drag.target.clone(),
                origin: drag.origin,
                position,
            });
            self.drag = Some(drag);
        }
    }

    /// 释放按键：仅与捕获按键一致时结束事务；目标内释放且未开始拖拽才激活，目标外释放取消。
    fn finish_release(
        &mut self,
        position: Point,
        button: PointerButton,
        events: &mut Vec<PointerEventOut>,
    ) {
        let Some(capture) = self.capture.clone() else {
            return;
        };
        if capture.button != button {
            return;
        }
        let Some(transaction) = self.transaction.take() else {
            self.capture = None;
            self.drag = None;
            return;
        };
        let target = capture.target.clone();
        let hovered = self
            .hover
            .as_ref()
            .filter(|hit| hit.target == target)
            .cloned();
        events.push(PointerEventOut::Release {
            target: target.clone(),
            button,
        });
        if let Some(drag) = self.drag.take() {
            events.push(PointerEventOut::DragEnd {
                target: target.clone(),
                origin: drag.origin,
                position,
                cancelled: false,
            });
        } else if let Some(hit) = hovered {
            if hit.activation && hit.accepts_pointer && transaction.activation {
                events.push(PointerEventOut::Activate {
                    target: target.clone(),
                    button,
                });
            }
        }
        events.push(PointerEventOut::CaptureReleased { target, button });
        self.capture = None;
    }

    /// 取消/丢失/失焦/目标失效：释放捕获、结束拖拽（cancelled），不补发激活。
    fn cancel_transaction(&mut self, events: &mut Vec<PointerEventOut>) {
        let Some(capture) = self.capture.take() else {
            self.transaction = None;
            self.drag = None;
            return;
        };
        let target = capture.target.clone();
        events.push(PointerEventOut::CancelInteraction {
            target: target.clone(),
            button: capture.button,
        });
        if let Some(drag) = self.drag.take() {
            events.push(PointerEventOut::DragEnd {
                target: target.clone(),
                origin: drag.origin,
                position: drag.position,
                cancelled: true,
            });
        }
        events.push(PointerEventOut::CaptureReleased {
            target,
            button: capture.button,
        });
        self.transaction = None;
    }

    /// 重算指针样式：拖拽中为 Drag，否则取 hover 命中的样式（无 hover 为 Default）。
    fn refresh_style(&mut self, events: &mut Vec<PointerEventOut>) {
        let next = if self.drag.is_some() {
            PointerStyle::Drag
        } else {
            self.hover
                .as_ref()
                .map_or(PointerStyle::Default, |hit| hit.style)
        };
        if next != self.style {
            self.style = next;
            events.push(PointerEventOut::StyleChanged(next));
        }
    }
}

/// 过滤无效命中：`accepts_pointer=false` 或样式为 Disabled 的命中按未命中处理（disabled 不可命中）。
fn valid_hit(hit: Option<PointerHit>) -> Option<PointerHit> {
    hit.filter(|h| h.accepts_pointer && h.style != PointerStyle::Disabled)
}

#[cfg(test)]
mod tests {
    use super::{
        ActionId, FocusId, FocusModel, FocusRole, FocusTarget, ImeDisposition, Key, KeyChord,
        KeyEnvironment, KeyEvent, KeyPhase, KeySource, Modifiers, PointerModel, PointerOptions,
        PointerStyle, RovingAxis, RovingFocus, RovingStep, ScrollCommand, ShortcutRegistry,
        ShortcutScope, TYPEAHEAD_WINDOW, is_text_editing_key, roving_step_for_key,
        scroll_command_for, typeahead_match,
    };

    #[test]
    fn modifiers_copy_and_primary_normalization() {
        let modifiers = Modifiers::PRIMARY;
        assert!(modifiers.primary());
        assert!(!modifiers.shift());
        assert!(!modifiers.alt());
        let combined = Modifiers::PRIMARY.union(Modifiers::SHIFT).with_alt();
        assert!(combined.primary() && combined.shift() && combined.alt());
        assert!(Modifiers::default().is_empty());
        assert!(!Modifiers::SHIFT.is_empty());
    }

    #[test]
    fn key_event_chord_and_shortcut_registry_conflicts_are_order_independent() {
        let event = KeyEvent::press(Key::Character('s')).with_modifiers(Modifiers::PRIMARY);
        assert_eq!(event.chord(), KeyChord::with_primary(Key::Character('s')));
        assert_eq!(event.phase, KeyPhase::Press);
        assert!(!event.repeat);

        let mut registry = ShortcutRegistry::new();
        let scope = ShortcutScope::Global;
        assert!(
            registry
                .register(scope.clone(), event.chord(), ActionId::new("save"))
                .is_ok()
        );
        // 同动作重复注册幂等。
        assert!(
            registry
                .register(scope.clone(), event.chord(), ActionId::new("save"))
                .is_ok()
        );
        assert!(registry.conflicts().is_empty());
        // 同作用域不同动作：注册失败并记录冲突；该组合保留两个动作，分发时不选边。
        let conflict = registry
            .register(scope.clone(), event.chord(), ActionId::new("search"))
            .expect_err("conflict");
        assert_eq!(conflict.existing, ActionId::new("save"));
        assert_eq!(conflict.requested, ActionId::new("search"));
        assert_eq!(registry.conflicts().len(), 1);
        assert_eq!(
            registry
                .actions(&scope, event.chord())
                .map(<[ActionId]>::len),
            Some(2)
        );
        // 不同作用域同组合不冲突。
        let scoped = ShortcutScope::Scope("panel".into());
        assert!(
            registry
                .register(scoped.clone(), event.chord(), ActionId::new("other"))
                .is_ok()
        );
        assert_eq!(
            registry
                .actions(&scoped, event.chord())
                .map(<[ActionId]>::len),
            Some(1)
        );
    }

    #[test]
    fn reordered_targets_follow_lowering_order_and_keep_unlisted_after() {
        let mut focus = FocusModel::new();
        for id in ["list", "reply", "more"] {
            let _ = focus.register_target(FocusTarget::new(id).role(FocusRole::Button));
        }
        // 列表项卸载后重挂：重新注册到末尾；按 lowering 顺序重排回工具栏之前。
        let _ = focus.register_target(FocusTarget::new("item-0").role(FocusRole::Button));
        focus.reorder_targets(&[
            FocusId::new("reply"),
            FocusId::new("more"),
            FocusId::new("item-0"),
            FocusId::new("list"),
        ]);
        let stops = |focus: &FocusModel| -> Vec<String> {
            focus
                .tab_stops()
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect()
        };
        assert_eq!(stops(&focus), vec!["reply", "more", "item-0", "list"]);
        // 未列出的目标（如 Toast 按钮）保持原相对顺序排在最后。
        let _ = focus.register_target(FocusTarget::new("toast").role(FocusRole::Button));
        focus.reorder_targets(&[FocusId::new("item-0"), FocusId::new("reply")]);
        assert_eq!(
            stops(&focus),
            vec!["item-0", "reply", "more", "list", "toast"]
        );
    }

    #[test]
    fn typeahead_matching_prefers_current_prefix_then_wraps_and_falls_back_to_last_char() {
        let ids: Vec<FocusId> = ["a", "b", "c", "d"]
            .iter()
            .map(|id| FocusId::new(*id))
            .collect();
        let labels = [
            ("a", "Apple"),
            ("b", "Banana"),
            ("c", "Blueberry"),
            ("d", "  cherry"),
        ];
        let pairs: Vec<(&FocusId, &str)> = ids
            .iter()
            .zip(labels)
            .map(|(id, (_, label))| (id, label))
            .collect();
        // 首字符：从活动项之后环绕找第一个前缀匹配。
        assert_eq!(typeahead_match(&pairs, Some(0), "b"), Some(1));
        // 当前项仍以完整缓冲区为前缀则保持不动。
        assert_eq!(typeahead_match(&pairs, Some(1), "ba"), Some(1));
        // 缓冲区内追加字符当前项不匹配时，从当前项之后环绕查找。
        assert_eq!(typeahead_match(&pairs, Some(1), "bl"), Some(2));
        // 完整缓冲无匹配时退回最后一个字符，可在同首字符项间循环（当前 Banana 之后是 Blueberry）。
        assert_eq!(typeahead_match(&pairs, Some(1), "x"), None);
        assert_eq!(typeahead_match(&pairs, Some(1), "bb"), Some(2));
        // 当前项仍匹配时保持（Blueberry 以 b 开头）；当前项不匹配时环绕。
        assert_eq!(typeahead_match(&pairs, Some(2), "b"), Some(2));
        assert_eq!(typeahead_match(&pairs, Some(3), "b"), Some(1));
        assert_eq!(typeahead_match(&pairs, None, "b"), Some(1));
        // 标签开头空白被跳过；大小写不敏感。
        assert_eq!(typeahead_match(&pairs, Some(2), "c"), Some(3));
        assert_eq!(typeahead_match(&pairs, Some(3), "BL"), Some(2));
        assert_eq!(typeahead_match(&pairs, Some(0), "z"), None);
        assert_eq!(typeahead_match(&[], None, "a"), None);
    }

    #[test]
    fn text_editing_keys_cover_edit_set_but_not_tab_escape_or_shortcuts() {
        assert!(is_text_editing_key(KeyEvent::press(Key::Character('a'))));
        assert!(is_text_editing_key(KeyEvent::press(Key::Space)));
        assert!(is_text_editing_key(KeyEvent::press(Key::Backspace)));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::ArrowLeft).with_modifiers(Modifiers::SHIFT)
        ));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::Character('a')).with_modifiers(Modifiers::PRIMARY)
        ));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::Character('z'))
                .with_modifiers(Modifiers::PRIMARY.union(Modifiers::SHIFT))
        ));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::Backspace).with_modifiers(Modifiers::PRIMARY)
        ));
        assert!(!is_text_editing_key(KeyEvent::press(Key::Tab)));
        assert!(!is_text_editing_key(KeyEvent::press(Key::Escape)));
        assert!(!is_text_editing_key(
            KeyEvent::press(Key::Character('s')).with_modifiers(Modifiers::PRIMARY)
        ));
        assert!(!is_text_editing_key(
            KeyEvent::press(Key::Character('a'))
                .with_modifiers(Modifiers::PRIMARY.union(Modifiers::ALT))
        ));
        assert!(!is_text_editing_key(
            KeyEvent::press(Key::Enter).with_modifiers(Modifiers::PRIMARY)
        ));
    }

    #[test]
    fn scroll_mapping_and_roving_axis_steps_follow_closed_tables() {
        assert_eq!(
            scroll_command_for(Key::ArrowUp),
            Some(ScrollCommand::LineUp)
        );
        assert_eq!(
            scroll_command_for(Key::ArrowDown),
            Some(ScrollCommand::LineDown)
        );
        assert_eq!(
            scroll_command_for(Key::PageDown),
            Some(ScrollCommand::PageDown)
        );
        assert_eq!(scroll_command_for(Key::Home), Some(ScrollCommand::Home));
        assert_eq!(scroll_command_for(Key::Character('a')), None);
        assert_eq!(
            roving_step_for_key(RovingAxis::Vertical, Key::ArrowUp),
            Some(RovingStep::Previous)
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Vertical, Key::ArrowRight),
            None
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Horizontal, Key::ArrowRight),
            Some(RovingStep::Next)
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Both, Key::ArrowLeft),
            Some(RovingStep::Previous)
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Both, Key::ArrowDown),
            Some(RovingStep::Next)
        );
    }

    #[test]
    fn defaults_are_conservative_for_roving_options_and_pointer_threshold() {
        let roving = RovingFocus::new(RovingAxis::Vertical, super::RovingActivation::FollowFocus);
        assert!(roving.wraps());
        assert!(roving.has_home_end());
        assert!(!roving.has_typeahead());
        let options = PointerOptions::new();
        assert!((options.drag_threshold_dp() - super::DRAG_THRESHOLD_DEFAULT).abs() < f64::EPSILON);
        assert!((options.drag_threshold(f64::NAN).drag_threshold_dp() - 0.0).abs() < f64::EPSILON);
        assert!((options.drag_threshold(-2.0).drag_threshold_dp() - 0.0).abs() < f64::EPSILON);
        assert!((options.drag_threshold(7.5).drag_threshold_dp() - 7.5).abs() < f64::EPSILON);
        let model = PointerModel::with_options(options);
        assert_eq!(model.pointer_style(), PointerStyle::Default);
        assert!(
            model.hovered().is_none() && model.pressed().is_none() && model.captured().is_none()
        );
        // 一个最小的目标构造检查（构建器默认值）。
        let target = FocusTarget::new("t")
            .role(FocusRole::Button)
            .label("保存")
            .scrollable(true);
        assert!(
            target.is_tab_stop()
                && target.is_enabled()
                && target.is_focusable()
                && target.is_scrollable()
        );
        assert!(!target.is_selected());
        assert_eq!(target.role_value(), FocusRole::Button);
        assert_eq!(target.label_text(), "保存");
        // 环境与 typeahead 窗口常量不依赖真实时间。
        let env = KeyEnvironment::new(ImeDisposition::Consumed, std::time::Duration::ZERO);
        assert_eq!(env.ime, ImeDisposition::Consumed);
        assert_eq!(TYPEAHEAD_WINDOW, std::time::Duration::from_secs(1));
        assert_eq!(KeySource::Ime, KeySource::Ime);
    }
}
