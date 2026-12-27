//! 格律语义树：平台无关的无障碍语义模型（角色、名称、状态、动作、关系、可访问范围与快照）。
//!
//! 这是 M4 的无障碍语义层，不依赖 GPUI、AccessKit 或任何平台 API；平台桥（GPUI AccessKit/UIA）
//! 由适配层消费这里导出的快照与动作请求。语义树是验收与测试的单一来源
//! （[engineering-foundation.md](../../../docs/design/liyunian-gelv/engineering-foundation.md) `4.4）：
//! GPUI 的测试平台不暴露 UIA 树更新回调，所以快照从本模块导出。
//!
//! # 模型
//!
//! - 节点由 [`Node`] 构建器声明：稳定 [`NodeId`]、闭集 [`Role`]、名称/描述/帮助/值、[`States`]、
//!   动作、物理像素 bounds、集合位置、数值范围、标题级别、关系与父子关系；
//! - 树用 [`TreeBuilder`] 收集节点、唯一的焦点与显式 inert 根，[`TreeBuilder::build`] 校验后得到
//!   不可变的 [`SemanticTree`]。状态变化后重新构建一棵树（或按帧重建）；节点 ID 绑定稳定 key，
//!   重排、插入与虚拟列表回收都不会让已有节点换 ID；
//! - 可访问范围：存在模态节点时，只有最后一个模态子树及其祖先链可访问（其余后台子树自动 inert）；
//!   [`TreeBuilder::inert`] 可以显式隐藏子树。祖先链上的容器（例如窗口根 `Window`）保持可访问，
//!   这样平台桥仍能把模态子树挂到窗口根下；
//! - 动作：辅助技术触发动作时，适配层构造 [`ActionRequest`]，经 [`SemanticTree::dispatch`]
//!   校验后交给 [`ActionHandler`]。处理器必须与键盘、指针共用同一份命令逻辑
//!   （[accessibility.md](../../../docs/design/liyunian-gelv/accessibility.md) `8）；本模块只做
//!   校验与分发，不执行界面操作；
//! - 快照：[`SemanticTree::snapshot`] 导出 [`Snapshot`]（结构体、JSON 值或固定字段顺序的 JSON 文本），
//!   供语义树快照测试与 UIA/AccessKit 桥消费。
//!
//! # 稳定 ID
//!
//! [`NodeId`] 包装调用方持有的稳定 key，而不是数组下标或绘制顺序：列表/虚拟列表项用条目的稳定
//! key（scrolling.md：选择、焦点、展开状态绑定 key，不用临时数组下标），表单字段用字段 key，
//! 复合控件里没有独立业务 key 的子部分用 [`NodeId::child`] 组合（例如 `dialog.delete/error`）。
//! 重排、插入或回收只改变子节点顺序与存在性，不改变已有节点的 ID，所以焦点、inert、标签/描述/
//! 错误关联与快照对比都按 ID 对应。用下标拼 ID 是调用方的错误：本模型只能拒绝空 ID 与同树重复
//! ID，无法猜测语义上的下标用法。
//!
//! # 平台差异
//!
//! 角色取 accessibility.md `2 清单与 GPUI 0.3.0 → AccessKit 0.24 → UIA 可用角色的交集，映射差异
//! 记录在 [`Role`] 的逐项说明与 `docs/notes/2026-12-26-semantics-model.md` 里。要点：`Dialog` 在
//! UIA 中表现为顶层 `Window`；GPUI 不会自动把绘制文本放进 UIA，所以标题/正文/说明/状态消息必须
//! 显式建为 `Text`/`Heading` 节点；`Switch` 的 UIA 控制类型是 `Button`（靠 Toggle 模式表达）；
//! `RadioButton` 的选中由 checked 经 toggled 暴露；`Text` 对应 AccessKit `Label` / UIA `Text`。
//!
//! # 示例
//!
//! `
//! use gelv_ui::semantics::{Action, Node, Role, TreeBuilder};
//!
//! let tree = TreeBuilder::new()
//!     .add(
//!         Node::new("save", Role::Button)
//!             .name("保存")
//!             .action(Action::Invoke)
//!             .action(Action::Focus),
//!     )
//!     .focus("save")
//!     .build()
//!     .expect("语义树应通过校验");
//! let snapshot = tree.snapshot();
//! assert_eq!(snapshot.focus().map(|id| id.as_str()), Some("save"));
//! assert!(snapshot.to_json_string().contains("\"role\": \"button\""));
//! `

use std::collections::{HashMap, HashSet};
use std::fmt::{self, Write as _};

use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::error::UiError;
use crate::geometry::Rect;
use crate::metrics::UiScale;

/// 快照 schema 标识：字段名与角色/状态/动作字符串属于 v1 契约；改变语义或增删字段时递增版本。
pub const SNAPSHOT_SCHEMA: &str = "gelv-ui.semantics.v1";

/// 语义节点的稳定 ID：调用方提供的稳定 key（不是数组下标），同一棵树内唯一。
///
/// 绑定方式见模块文档：列表项用条目稳定 key，表单字段用字段 key，子部分用 [`NodeId::child`]。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(String);

impl NodeId {
    /// 用稳定 key 构造节点 ID；空或纯空白 ID 会在 [`TreeBuilder::build`] 被拒绝。
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// 原始 key 文本。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 以当前 ID 为前缀组合一个子部分 ID：`parent.child("error")` 得到 `parent/error`。
    ///
    /// 用于复合控件里没有独立业务 key 的子部分（标题、错误消息、选项标签）；有自身稳定 key 的
    /// 节点（列表项、表单字段）直接用那个 key，不要用序号拼接。
    #[must_use]
    pub fn child(&self, segment: impl AsRef<str>) -> Self {
        Self(format!("{}/{}", self.0, segment.as_ref()))
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for NodeId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for NodeId {
    fn from(key: &str) -> Self {
        Self(key.to_owned())
    }
}

impl From<String> for NodeId {
    fn from(key: String) -> Self {
        Self(key)
    }
}

impl From<&Self> for NodeId {
    fn from(id: &Self) -> Self {
        id.clone()
    }
}

/// 相对语义标识：组件在自身语义作用域内声明的稳定相对 key（不是全局 [`NodeId`]，也不是焦点身份）。
///
/// 运行时把作用域路径前缀到相对 id（[`NodeId::child`]）得到全局唯一的 `NodeId`；`semantic_id`、
/// `semantic_scope` 与 `labelled_by`/`described_by`/`error_message`/`controls` 存的也是相对标识，
/// 作用域解析与关系目标校验由运行时完成（目标缺失/自指是挂载期诊断）。
///
/// # 校验规则
///
/// - 非空且去掉首尾空白后非空；
/// - 不得包含 `/`（`/` 是作用域路径分隔符，保留给运行时前缀）；
/// - 不得包含任何空白或控制字符。
///
/// 约定使用小写字母、数字与连字符（例如 `name`、`value`、`error`）；校验只拒绝会破坏路径或
/// 可读性的字符，不强制小写，避免把组件作者已有的可读 key 判死。
///
/// 构造失败用可读中文 [`UiError`]；`From<&str>`/`From<String>` 是字面量便捷入口，非法值会带
/// `#[track_caller]` panic（消息同 [`SemanticId::new`] 的错误文本），仿组件契约 §3.5 的
/// `AccessibleName` 约定：动态文本走 `SemanticId::new(text)?`，字面量走 `.into()`。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SemanticId(String);

impl SemanticId {
    /// 校验并构造相对语义标识。
    ///
    /// # Errors
    ///
    /// 空或仅空白、包含 `/`、包含空白或控制字符时返回 [`UiError`]（可读中文消息）。
    pub fn new(id: impl Into<String>) -> Result<Self, UiError> {
        let id = id.into();
        validate_semantic_id(&id)?;
        Ok(Self(id))
    }

    /// 相对标识文本。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 校验相对语义标识并给出可读中文错误。
fn validate_semantic_id(id: &str) -> Result<(), UiError> {
    if id.trim().is_empty() {
        return Err(UiError::new("语义 id 不能为空或仅空白"));
    }
    if id.contains('/') {
        return Err(UiError::new(format!(
            "语义 id `{id}` 是相对标识，不得包含 '/'"
        )));
    }
    if let Some(ch) = id.chars().find(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err(UiError::new(format!(
            "语义 id `{id}` 不得包含空白或控制字符（发现 U+{:04X}）",
            ch as u32
        )));
    }
    Ok(())
}

impl fmt::Display for SemanticId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for SemanticId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for SemanticId {
    /// 字面量便捷入口：非法值带调用位置 panic（消息同 [`SemanticId::new`] 的错误文本）。
    #[track_caller]
    fn from(id: &str) -> Self {
        Self::new(id).unwrap_or_else(|error| panic!("{error}"))
    }
}

impl From<String> for SemanticId {
    /// 字面量便捷入口：非法值带调用位置 panic（消息同 [`SemanticId::new`] 的错误文本）。
    #[track_caller]
    fn from(id: String) -> Self {
        Self::new(id).unwrap_or_else(|error| panic!("{error}"))
    }
}

impl From<&Self> for SemanticId {
    fn from(id: &Self) -> Self {
        id.clone()
    }
}

/// 闭集语义角色：accessibility.md `2 清单与 AccessKit 0.24 / UIA 可用角色的交集。
///
/// 角色按行为而不是外观选择；装饰性内容不建节点。每个变体的说明同时给出 AccessKit 角色与
/// UIA 控制类型（由 accesskit_windows 0.34.0 的映射核对），差异见
/// `docs/notes/2026-12-26-semantics-model.md`。新增角色必须同时更新这里、README、守卫清单与桥接表。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// 顶层窗口（AccessKit Window；UIA Window）。语义树通常以它作为唯一根。
    Window,
    /// 对话框（AccessKit Dialog；UIA 中表现为顶层 Window）。标题是必需的可访问名称；
    /// `states.modal` 表示模态。
    Dialog,
    /// 区域容器（AccessKit Pane；UIA Pane）。
    Pane,
    /// 语义分组（AccessKit Group；UIA Group）。视觉分组不产生噪声节点，真正分组才用它。
    Group,
    /// 按钮（AccessKit Button；UIA Button；Invoke）。
    Button,
    /// 复选框（AccessKit CheckBox；UIA CheckBox；checked 三态经 toggled 暴露）。
    CheckBox,
    /// 单选按钮（AccessKit RadioButton；UIA RadioButton；checked 表示选中，Select 动作）。
    RadioButton,
    /// 单选组（AccessKit RadioGroup；UIA Group）。名称来自组标签。
    RadioGroup,
    /// 开关（AccessKit Switch；UIA Button，靠 Toggle 模式表达）。
    Switch,
    /// 组合框（AccessKit ComboBox；UIA ComboBox；expanded 状态与 Expand/Collapse 动作）。
    ComboBox,
    /// 单行文本输入框（AccessKit TextInput；UIA Edit）。
    TextInput,
    /// 多行文本输入框（AccessKit MultilineTextInput；UIA Edit）。
    MultilineTextInput,
    /// 列表容器（AccessKit List；UIA List）。集合总数放在 `collection`。
    List,
    /// 列表项（AccessKit ListItem；UIA ListItem；`selected` 支持 SelectionItem 模式）。
    ListItem,
    /// 选项列表容器（AccessKit ListBox；UIA List）。
    ListBox,
    /// 选项（AccessKit ListBoxOption；UIA ListItem；`selected` 支持 SelectionItem 模式）。
    ListBoxOption,
    /// 菜单（AccessKit Menu；UIA Menu）。
    Menu,
    /// 菜单项（AccessKit MenuItem；UIA MenuItem；Invoke）。
    MenuItem,
    /// 标签栏（AccessKit TabList；UIA Tab）。
    TabList,
    /// 标签（AccessKit Tab；UIA TabItem；`selected` 表示当前标签）。
    Tab,
    /// 标签面板（AccessKit TabPanel；UIA Pane）。
    TabPanel,
    /// 工具提示（AccessKit Tooltip；UIA ToolTip）。文本作为名称；触发者用 `described_by` 指向它。
    Tooltip,
    /// 进度（AccessKit ProgressIndicator；UIA ProgressBar）。值/范围/不确定态放在 `range`。
    Progress,
    /// 滑块（AccessKit Slider；UIA Slider）。范围放在 `range`；可执行 SetValue/Increment/Decrement。
    Slider,
    /// 分隔符（AccessKit Separator；UIA Separator）。纯装饰分隔不建节点。
    Separator,
    /// 信息性图像（AccessKit Image；UIA Image）。名称是替代文本；装饰图像不建节点。
    Image,
    /// 静态文本（AccessKit Label；UIA Text）。名称是文本内容本身。
    ///
    /// GPUI 不会自动把绘制出的文字放进 UIA，标题、正文、字段说明、错误与状态消息必须由格律
    /// 显式建为 Text/Heading 节点，这正是本层补偿的缺口。
    Text,
    /// 标题（AccessKit Heading；UIA Text）。`level` 为 1–6，仅用于它。
    Heading,
    /// 可滚动区域（AccessKit ScrollView；UIA Pane/region）。滚动范围与当前偏移放在 `range`（竖直方向：
    /// `value`=当前偏移、`min`=0、`max`=最大偏移；水平滚动偏移暂未建模）；可聚焦时声明 `Focus`。
    ScrollView,
}

impl Role {
    /// 全部角色（闭集，按声明顺序）。
    pub const ALL: &[Self] = &[
        Self::Window,
        Self::Dialog,
        Self::Pane,
        Self::Group,
        Self::Button,
        Self::CheckBox,
        Self::RadioButton,
        Self::RadioGroup,
        Self::Switch,
        Self::ComboBox,
        Self::TextInput,
        Self::MultilineTextInput,
        Self::List,
        Self::ListItem,
        Self::ListBox,
        Self::ListBoxOption,
        Self::Menu,
        Self::MenuItem,
        Self::TabList,
        Self::Tab,
        Self::TabPanel,
        Self::Tooltip,
        Self::Progress,
        Self::Slider,
        Self::Separator,
        Self::Image,
        Self::Text,
        Self::Heading,
        Self::ScrollView,
    ];

    /// 快照/桥接用的稳定字符串名（kebab-case）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Dialog => "dialog",
            Self::Pane => "pane",
            Self::Group => "group",
            Self::Button => "button",
            Self::CheckBox => "check-box",
            Self::RadioButton => "radio-button",
            Self::RadioGroup => "radio-group",
            Self::Switch => "switch",
            Self::ComboBox => "combo-box",
            Self::TextInput => "text-input",
            Self::MultilineTextInput => "multiline-text-input",
            Self::List => "list",
            Self::ListItem => "list-item",
            Self::ListBox => "list-box",
            Self::ListBoxOption => "list-box-option",
            Self::Menu => "menu",
            Self::MenuItem => "menu-item",
            Self::TabList => "tab-list",
            Self::Tab => "tab",
            Self::TabPanel => "tab-panel",
            Self::Tooltip => "tooltip",
            Self::Progress => "progress",
            Self::Slider => "slider",
            Self::Separator => "separator",
            Self::Image => "image",
            Self::Text => "text",
            Self::Heading => "heading",
            Self::ScrollView => "scroll-view",
        }
    }

    /// 该角色是否允许暴露某个动作（闭集兼容表；构建时校验）。
    #[must_use]
    pub fn allows(self, action: Action) -> bool {
        allowed_actions(self).contains(&action)
    }

    /// 该角色是否必须有非空的可访问名称。
    ///
    /// 交互控件、内容（文本/标题/图像）、进度、工具提示、模态对话框与单选组/选项列表需要名称；
    /// 纯容器（Window/Pane/Group/List/Menu/TabList/TabPanel/Separator）可以匿名。
    const fn requires_name(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::CheckBox
                | Self::RadioButton
                | Self::RadioGroup
                | Self::Switch
                | Self::ComboBox
                | Self::TextInput
                | Self::MultilineTextInput
                | Self::ListItem
                | Self::ListBox
                | Self::ListBoxOption
                | Self::MenuItem
                | Self::Tab
                | Self::Tooltip
                | Self::Progress
                | Self::Slider
                | Self::Image
                | Self::Text
                | Self::Heading
                | Self::Dialog
        )
    }
}

impl fmt::Display for Role {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 角色允许的动作表（闭集；按 [`Action`] 的声明顺序排列，便于快照排序核对）。
const fn allowed_actions(role: Role) -> &'static [Action] {
    match role {
        Role::Button => &[Action::Invoke, Action::Toggle, Action::Focus],
        Role::CheckBox | Role::Switch => &[Action::Toggle, Action::Focus],
        Role::RadioButton | Role::Tab | Role::ListBoxOption => &[Action::Select, Action::Focus],
        Role::ComboBox => &[Action::Expand, Action::Collapse, Action::Focus],
        Role::TextInput | Role::MultilineTextInput => &[Action::SetValue, Action::Focus],
        Role::ListItem => &[Action::Select, Action::Invoke, Action::Focus],
        Role::Slider => &[
            Action::SetValue,
            Action::Increment,
            Action::Decrement,
            Action::Focus,
        ],
        Role::Dialog => &[Action::Dismiss],
        Role::Menu | Role::ListBox => &[Action::Focus, Action::Dismiss],
        Role::MenuItem => &[Action::Invoke, Action::Focus],
        Role::RadioGroup | Role::List | Role::TabList => &[Action::Focus],
        Role::ScrollView => &[Action::Focus],
        Role::Window
        | Role::Pane
        | Role::Group
        | Role::TabPanel
        | Role::Tooltip
        | Role::Progress
        | Role::Separator
        | Role::Image
        | Role::Text
        | Role::Heading => &[],
    }
}

/// 语义动作闭集。平台桥把它映射到 AccessKit/UIA 动作，并与键盘、指针共用同一命令逻辑。
///
/// 平台映射（accesskit_windows 0.34.0 核对）：UIA 的 Invoke、Toggle、SelectionItem.Select 都发
/// AccessKit `Click`；ExpandCollapse 发 `Expand`/`Collapse`；Value/RangeValue.SetValue 发
/// `SetValue`（带文本或数值数据）；SetFocus 发 `Focus`。`Increment`/`Decrement`/`Dismiss`
/// 在 UIA 侧没有独立动作（由键盘/关闭按钮走同一处理器），这是记录在案的桥接缺口。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    /// 激活（对应 Enter/Space/点击；UIA InvokePattern → AccessKit Click）。
    Invoke,
    /// 切换开/关（CheckBox、Switch、可切换 Button；UIA TogglePattern → AccessKit Click）。
    Toggle,
    /// 选中项（RadioButton、Tab、ListBoxOption、ListItem；UIA SelectionItemPattern.Select → Click）。
    Select,
    /// 展开（ComboBox、可展开 Button、Menu、ListBox；AccessKit Expand）。
    Expand,
    /// 折叠（AccessKit Collapse）。
    Collapse,
    /// 设置值（文本框接受文本、滑块接受有限数值；UIA Value/RangeValue.SetValue → AccessKit SetValue）。
    SetValue,
    /// 增加一步（Slider；UIA RangeValue 无独立 Increment 动作，桥接缺口见记录）。
    Increment,
    /// 减少一步（Slider；同 Increment 的桥接说明）。
    Decrement,
    /// 请求语义/键盘焦点（UIA SetFocus → AccessKit Focus）。
    Focus,
    /// 关闭/取消浮层（Dialog、Menu、ListBox；对应 Esc；AccessKit 没有 Dismiss 动作，
    /// 平台侧经 Esc 或关闭按钮 Invoke 走同一命令）。
    Dismiss,
}

impl Action {
    /// 全部动作（闭集，按声明顺序；快照里的动作也按这个顺序排列）。
    pub const ALL: &[Self] = &[
        Self::Invoke,
        Self::Toggle,
        Self::Select,
        Self::Expand,
        Self::Collapse,
        Self::SetValue,
        Self::Increment,
        Self::Decrement,
        Self::Focus,
        Self::Dismiss,
    ];

    /// 快照/桥接用的稳定字符串名（kebab-case）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Invoke => "invoke",
            Self::Toggle => "toggle",
            Self::Select => "select",
            Self::Expand => "expand",
            Self::Collapse => "collapse",
            Self::SetValue => "set-value",
            Self::Increment => "increment",
            Self::Decrement => "decrement",
            Self::Focus => "focus",
            Self::Dismiss => "dismiss",
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 三态开/关值：checked（复选框/单选/开关）与 pressed（可切换按钮）共用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToggleState {
    /// 关（UIA Off / AccessKit Toggled::False）。
    Off,
    /// 开（UIA On / AccessKit Toggled::True）。
    On,
    /// 混合（UIA Indeterminate / AccessKit Toggled::Mixed；例如部分选中的复选框）。
    Mixed,
}

impl ToggleState {
    /// 快照/桥接用的稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Mixed => "mixed",
        }
    }
}

impl From<bool> for ToggleState {
    fn from(value: bool) -> Self {
        if value { Self::On } else { Self::Off }
    }
}

impl fmt::Display for ToggleState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 实时播报等级（accessibility.md `5）：一般信息 polite，紧急且可能打断用户 assertive。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Live {
    /// 不播报（默认）。
    #[default]
    Off,
    /// 礼貌播报：当前朗读结束后再播报。
    Polite,
    /// 强播报：可能打断当前朗读（只用于紧急信息）。
    Assertive,
}

impl Live {
    /// 快照/桥接用的稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Polite => "polite",
            Self::Assertive => "assertive",
        }
    }
}

impl fmt::Display for Live {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 节点状态集合。
///
/// 布尔字段表示“该状态适用于本节点且成立”；可选字段（`Option`）的 `None` 表示“该状态不适用”，
/// `Some(false)` 表示“适用但为假”。这个区别对无障碍很重要：ARIA 里没有 `selected` 与
/// `selected="false"` 不同，后者才会让 UIA 生成 SelectionItem 模式。
///
/// `focused` 只由树级焦点派生（[`TreeBuilder::focus`]），不能写在节点输入里；[`TreeBuilder::build`]
/// 会拒绝输入里 `focused = true` 的节点。
#[allow(clippy::struct_excessive_bools)] // 独立可适用的无障碍状态位，不是互斥的配置开关。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct States {
    /// 当前语义/键盘焦点所在（由树级焦点派生）。
    pub focused: bool,
    /// 禁用：不接收焦点、指针或激活动作，UIA 侧应置 IsEnabled=false。
    pub disabled: bool,
    /// 选中：`Some(false)` 表示可选择但当前未选中（ListItem/ListBoxOption/Tab）。
    pub selected: Option<bool>,
    /// 勾选/单选选中（CheckBox/RadioButton/Switch）；三态。
    pub checked: Option<ToggleState>,
    /// 按下（可切换 Button）；三态。
    pub pressed: Option<ToggleState>,
    /// 展开（ComboBox/Button/Menu/ListBox）；`Some(false)` 表示折叠。
    pub expanded: Option<bool>,
    /// 必填（表单控件与单选组）。
    pub required: bool,
    /// 校验失败。带 `error_message` 关联时它必须为 `true`。
    pub invalid: bool,
    /// 模态（只有 Dialog 可以；决定可访问范围，见模块文档）。
    pub modal: bool,
    /// 只读（文本输入框与组合框；SetValue 被拒绝；组合框的只读由组件保证不打开/不改变）。
    pub read_only: bool,
    /// 忙碌（加载中；名称不因 spinner 隐藏）。
    pub busy: bool,
    /// 多选容器（List/ListBox；UIA SelectionPattern.CanSelectMultiple）。
    pub multiselectable: bool,
    /// 实时播报等级。
    pub live: Live,
}

/// 节点之间的语义关系类别（用于错误报告与快照字段）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relation {
    /// `labelled_by`：标签节点（aria-labelledby）。
    Label,
    /// `described_by`：描述/帮助节点（aria-describedby）。
    Description,
    /// `error_message`：错误消息节点（aria-errormessage）。
    Error,
    /// `controls`：被控制/弹出的节点（aria-controls；例如 ComboBox → 选项列表）。
    Controls,
}

impl Relation {
    /// 快照/错误消息用的稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Description => "description",
            Self::Error => "error",
            Self::Controls => "controls",
        }
    }
}

impl fmt::Display for Relation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 语义节点在窗口物理像素坐标系中的矩形（原点在窗口客户区左上角，y 向下）。
///
/// 单位是物理像素而不是 dp：UIA 的 BoundingRectangle 与 AccessKit 的 bounds 都期望物理像素；
/// 布局结果（[`Rect`]，dp）用 [`PixelBounds::from_dp`] 按与绘制一致的取整规则换算。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PixelBounds {
    /// 左边 x（物理像素）。
    pub x: f64,
    /// 上边 y（物理像素）。
    pub y: f64,
    /// 宽（物理像素，非负）。
    pub width: f64,
    /// 高（物理像素，非负）。
    pub height: f64,
}

impl PixelBounds {
    /// 直接给出物理像素矩形。
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// 把 dp 矩形按有效 UiScale 换算成物理像素矩形。
    ///
    /// 与渲染适配层一致：x、y、右、下边分别 `round(dp × scale)` 再求宽高，避免逐边累加误差
    /// （theme-metrics `4.1）；布局几何本身不取整。
    #[must_use]
    pub fn from_dp(rect: Rect, ui_scale: UiScale) -> Self {
        let scale = f64::from(ui_scale.effective());
        let x = (rect.origin.x * scale).round();
        let y = (rect.origin.y * scale).round();
        let right = (rect.right() * scale).round();
        let bottom = (rect.bottom() * scale).round();
        Self {
            x,
            y,
            width: (right - x).max(0.0),
            height: (bottom - y).max(0.0),
        }
    }
}

/// 集合位置（list/虚拟列表语义）：逻辑总项数与可选的 0 起逻辑索引。
///
/// 容器（List/ListBox/Menu/TabList/RadioGroup）用 `Collection::container(total)` 给出总项数；
/// 项（ListItem/ListBoxOption/Tab/RadioButton…）用 `Collection::item(total, index)` 给出完整
/// setsize/posinset 信息。`index` 与数据侧的逻辑索引一致（0 起），虚拟化只实现视口附近项时
/// 未实现项仍计入 `total`，不丢计数。桥接换算：AccessKit 的 `position_in_set` 是 0 起的
/// （accesskit_windows 转 UIA 时 +1），UIA/ARIA 的 posinset 是 1 起的；我们用 0 起的 `index`，
/// 桥接层按平台换算（见记录）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Collection {
    /// 逻辑总项数（setsize）。
    pub total: usize,
    /// 0 起逻辑索引（posinset - 1）；容器为 `None`。
    pub index: Option<usize>,
}

impl Collection {
    /// 容器侧集合信息：只给出总项数，不带索引。
    #[must_use]
    pub const fn container(total: usize) -> Self {
        Self { total, index: None }
    }

    /// 项侧集合信息：总项数与 0 起逻辑索引（必须小于 `total`）。
    #[must_use]
    pub const fn item(total: usize, index: usize) -> Self {
        Self {
            total,
            index: Some(index),
        }
    }
}

/// 数值/范围值（滑块、进度）：当前值、最小值、最大值与步长。
///
/// `value` 为 `None` 表示不确定态（进度圈的“不确定”）；确定态时 `value` 必须落在
/// `[min, max]` 内。所有数值必须有限；滑块步长必须为正。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeValue {
    /// 当前值；`None` 表示不确定态（例如不确定进度）。
    pub value: Option<f64>,
    /// 最小值。
    pub min: f64,
    /// 最大值。
    pub max: f64,
    /// 步长（滑块用；进度可为 `None`）。
    pub step: Option<f64>,
}

impl RangeValue {
    /// 构造确定态范围值。
    #[must_use]
    pub const fn new(value: f64, min: f64, max: f64) -> Self {
        Self {
            value: Some(value),
            min,
            max,
            step: None,
        }
    }

    /// 构造不确定态范围值（`value = None`）。
    #[must_use]
    pub const fn indeterminate(min: f64, max: f64) -> Self {
        Self {
            value: None,
            min,
            max,
            step: None,
        }
    }

    /// 追加步长。
    #[must_use]
    pub const fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }
}

/// 语义节点输入（构建器）：由原语/组件在渲染或布局时填写，交给 [`TreeBuilder::add`]。
///
/// 所有方法都是链式配置；[`TreeBuilder::build`] 会校验名称、角色/状态/动作兼容、关系目标、
/// 集合与范围值等。装饰性内容不要建节点；抽象容器不必都有节点（accessibility.md `2）。
#[derive(Clone, Debug)]
pub struct Node {
    id: NodeId,
    role: Role,
    parent: Option<NodeId>,
    name: Option<String>,
    description: Option<String>,
    help: Option<String>,
    value: Option<String>,
    states: States,
    actions: Vec<Action>,
    bounds: Option<PixelBounds>,
    collection: Option<Collection>,
    range: Option<RangeValue>,
    level: Option<u8>,
    labelled_by: Option<NodeId>,
    described_by: Vec<NodeId>,
    error_message: Option<NodeId>,
    controls: Vec<NodeId>,
}

impl Node {
    /// 用稳定 ID 与角色构造节点。
    #[must_use]
    pub fn new(id: impl Into<NodeId>, role: Role) -> Self {
        Self {
            id: id.into(),
            role,
            parent: None,
            name: None,
            description: None,
            help: None,
            value: None,
            states: States::default(),
            actions: Vec::new(),
            bounds: None,
            collection: None,
            range: None,
            level: None,
            labelled_by: None,
            described_by: Vec::new(),
            error_message: None,
            controls: Vec::new(),
        }
    }

    /// 逻辑父节点 ID；缺省表示根节点（非空树必须恰好有一个根，空树除外）。
    #[must_use]
    pub fn parent(mut self, id: impl Into<NodeId>) -> Self {
        self.parent = Some(id.into());
        self
    }

    /// 可访问名称：来自可见文本或显式标签，不是 placeholder；图标按钮/图像/进度等必须有名称。
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// 补充描述（aria-describedby 风格的说明文本）；不替代名称。
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// 帮助文本（UIA HelpText）；平台没有独立帮助属性，桥接层可把它作为描述的补充。
    #[must_use]
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// 当前值：文本输入框的文本、组合框的当前文本等（静态文本的内容放 `name`，不是 `value`）。
    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// 一次替换整个状态集合；[`States::focused`] 不能在这里设成 true（由树级焦点派生）。
    #[must_use]
    pub fn states(mut self, states: States) -> Self {
        self.states = states;
        self
    }

    /// 追加一个动作（重复声明会被去重；只允许该角色兼容表里的动作，否则构建失败）。
    #[must_use]
    pub fn action(mut self, action: Action) -> Self {
        self.actions.push(action);
        self
    }

    /// 物理像素 bounds（相对窗口客户区）；由布局结果经 [`PixelBounds::from_dp`] 换算。
    #[must_use]
    pub fn bounds(mut self, bounds: PixelBounds) -> Self {
        self.bounds = Some(bounds);
        self
    }

    /// 集合位置：容器给总项数，项给总项数与 0 起逻辑索引。
    #[must_use]
    pub fn collection(mut self, collection: Collection) -> Self {
        self.collection = Some(collection);
        self
    }

    /// 数值/范围值（Slider、Progress）。
    #[must_use]
    pub fn range(mut self, range: RangeValue) -> Self {
        self.range = Some(range);
        self
    }

    /// 标题级别（1–6；只用于 Heading）。
    #[must_use]
    pub fn level(mut self, level: u8) -> Self {
        self.level = Some(level);
        self
    }

    /// 标签节点关联（aria-labelledby）。
    #[must_use]
    pub fn labelled_by(mut self, id: impl Into<NodeId>) -> Self {
        self.labelled_by = Some(id.into());
        self
    }

    /// 追加一个描述/帮助节点关联（aria-describedby）。
    #[must_use]
    pub fn described_by(mut self, id: impl Into<NodeId>) -> Self {
        self.described_by.push(id.into());
        self
    }

    /// 错误消息节点关联（aria-errormessage）；设置后节点必须带 `invalid` 状态。
    #[must_use]
    pub fn error_message(mut self, id: impl Into<NodeId>) -> Self {
        self.error_message = Some(id.into());
        self
    }

    /// 追加一个被控制/弹出的节点关联（aria-controls；例如 ComboBox 指向 ListBox）。
    #[must_use]
    pub fn controls(mut self, id: impl Into<NodeId>) -> Self {
        self.controls.push(id.into());
        self
    }

    /// 设置禁用状态。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.states.disabled = disabled;
        self
    }

    /// 设置选中状态（`Some(false)` 才让 ListItem/ListBoxOption/Tab 暴露“可选中且未选中”）。
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.states.selected = Some(selected);
        self
    }

    /// 设置勾选/单选状态（CheckBox/RadioButton/Switch）；三态。
    #[must_use]
    pub fn checked(mut self, checked: impl Into<ToggleState>) -> Self {
        self.states.checked = Some(checked.into());
        self
    }

    /// 设置按下状态（Button）；三态。
    #[must_use]
    pub fn pressed(mut self, pressed: impl Into<ToggleState>) -> Self {
        self.states.pressed = Some(pressed.into());
        self
    }

    /// 设置展开状态（ComboBox/Button/Menu/ListBox）。
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.states.expanded = Some(expanded);
        self
    }

    /// 设置必填状态。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.states.required = required;
        self
    }

    /// 设置校验失败状态。
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.states.invalid = invalid;
        self
    }

    /// 设置模态状态（只有 Dialog 可以）。
    #[must_use]
    pub fn modal(mut self, modal: bool) -> Self {
        self.states.modal = modal;
        self
    }

    /// 设置只读状态（文本输入框；SetValue 会被拒绝）。
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.states.read_only = read_only;
        self
    }

    /// 设置忙碌/加载状态。
    #[must_use]
    pub fn busy(mut self, busy: bool) -> Self {
        self.states.busy = busy;
        self
    }

    /// 设置多选容器状态（List/ListBox）。
    #[must_use]
    pub fn multiselectable(mut self, multiselectable: bool) -> Self {
        self.states.multiselectable = multiselectable;
        self
    }

    /// 设置实时播报等级。
    #[must_use]
    pub fn live(mut self, live: Live) -> Self {
        self.states.live = live;
        self
    }
}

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
    kind: SemanticErrorKind,
}

impl SemanticError {
    /// 由结构化类别构造错误（模块内部使用）。
    fn new(kind: SemanticErrorKind) -> Self {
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

impl<F> ActionHandler for F
where
    F: FnMut(&ActionRequest) -> ActionOutcome,
{
    fn perform(&mut self, request: &ActionRequest) -> ActionOutcome {
        self(request)
    }
}

/// 语义树构建器：按逻辑阅读顺序收集节点、唯一焦点与显式 inert 根，构建时校验全部结构。
///
/// `add` 的顺序是父节点内子节点的顺序，也是快照的阅读顺序（前序）；它不是绘制顺序的转录。
#[derive(Clone, Debug, Default)]
pub struct TreeBuilder {
    nodes: Vec<Node>,
    focus: Option<NodeId>,
    inert: Vec<NodeId>,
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

/// 校验节点 ID 非空且同树唯一；返回 ID → 输入下标的索引。
fn index_nodes(nodes: &[Node]) -> Result<HashMap<NodeId, usize>, SemanticError> {
    let mut index = HashMap::with_capacity(nodes.len());
    for (position, node) in nodes.iter().enumerate() {
        if node.id.as_str().trim().is_empty() {
            return Err(SemanticError::new(SemanticErrorKind::EmptyId {
                index: position,
                role: node.role,
            }));
        }
        if index.insert(node.id.clone(), position).is_some() {
            return Err(SemanticError::new(SemanticErrorKind::DuplicateId {
                id: node.id.clone(),
            }));
        }
    }
    Ok(index)
}

/// 解析父指针（悬空父节点报错）并检测父链上的环；返回每个节点的父下标。
fn parent_indices(
    nodes: &[Node],
    index: &HashMap<NodeId, usize>,
) -> Result<Vec<Option<usize>>, SemanticError> {
    let mut parents = Vec::with_capacity(nodes.len());
    for node in nodes {
        let parent = match &node.parent {
            Some(parent) => Some(*index.get(parent).ok_or_else(|| {
                SemanticError::new(SemanticErrorKind::DanglingParent {
                    node: node.id.clone(),
                    parent: parent.clone(),
                })
            })?),
            None => None,
        };
        parents.push(parent);
    }
    for start in 0..nodes.len() {
        let mut path: Vec<usize> = Vec::new();
        let mut current = Some(start);
        while let Some(position) = current {
            if let Some(found) = path.iter().position(|&visited| visited == position) {
                let mut chain: Vec<NodeId> = path[found..]
                    .iter()
                    .map(|&visited| nodes[visited].id.clone())
                    .collect();
                chain.push(nodes[path[found]].id.clone());
                return Err(SemanticError::new(SemanticErrorKind::ParentCycle { chain }));
            }
            path.push(position);
            current = parents[position];
        }
    }
    Ok(parents)
}

/// 前序遍历（子节点按加入顺序）；用显式栈避免深层语义树递归爆栈。
fn preorder(root: usize, children: &[Vec<usize>]) -> Vec<usize> {
    let mut order = Vec::with_capacity(children.len());
    let mut stack = vec![root];
    while let Some(position) = stack.pop() {
        order.push(position);
        for &child in children[position].iter().rev() {
            stack.push(child);
        }
    }
    order
}

/// 节点本身或其祖先链是否包含 `target`（父指针无环由前面保证）。
fn chain_contains(parents: &[Option<usize>], mut position: usize, target: usize) -> bool {
    loop {
        if position == target {
            return true;
        }
        match parents[position] {
            Some(parent) => position = parent,
            None => return false,
        }
    }
}

/// 校验四个关系字段的目标存在且不是自指（按输入顺序、字段固定顺序）。
fn validate_relations(nodes: &[Node], index: &HashMap<NodeId, usize>) -> Result<(), SemanticError> {
    let check = |node: &Node, relation: Relation, target: &NodeId| -> Result<(), SemanticError> {
        if target == &node.id {
            return Err(SemanticError::new(SemanticErrorKind::SelfRelation {
                node: node.id.clone(),
                relation,
            }));
        }
        if !index.contains_key(target) {
            return Err(SemanticError::new(SemanticErrorKind::DanglingRelation {
                node: node.id.clone(),
                relation,
                target: target.clone(),
            }));
        }
        Ok(())
    };
    for node in nodes {
        if let Some(target) = &node.labelled_by {
            check(node, Relation::Label, target)?;
        }
        for target in &node.described_by {
            check(node, Relation::Description, target)?;
        }
        if let Some(target) = &node.error_message {
            check(node, Relation::Error, target)?;
        }
        for target in &node.controls {
            check(node, Relation::Controls, target)?;
        }
    }
    Ok(())
}

/// 返回该角色不支持的第一个状态字段名（`checked` 等）；全部适用时返回 `None`。
fn unsupported_state(role: Role, states: &States) -> Option<&'static str> {
    if states.checked.is_some()
        && !matches!(role, Role::CheckBox | Role::RadioButton | Role::Switch)
    {
        return Some("checked");
    }
    if states.pressed.is_some() && role != Role::Button {
        return Some("pressed");
    }
    if states.selected.is_some()
        && !matches!(role, Role::ListItem | Role::ListBoxOption | Role::Tab)
    {
        return Some("selected");
    }
    if states.expanded.is_some()
        && !matches!(
            role,
            Role::ComboBox | Role::Button | Role::Menu | Role::ListBox
        )
    {
        return Some("expanded");
    }
    if states.read_only
        && !matches!(
            role,
            Role::TextInput | Role::MultilineTextInput | Role::ComboBox
        )
    {
        return Some("read-only");
    }
    if states.multiselectable && !matches!(role, Role::List | Role::ListBox) {
        return Some("multiselectable");
    }
    None
}

/// 校验单个节点自身的名称、模态、状态/动作兼容性、级别、bounds、集合、范围与错误关联。
fn validate_node(node: &Node) -> Result<(), SemanticError> {
    if node.states.focused {
        return Err(SemanticError::new(SemanticErrorKind::FocusInInput {
            node: node.id.clone(),
        }));
    }
    if node.states.modal && node.role != Role::Dialog {
        return Err(SemanticError::new(SemanticErrorKind::InvalidModal {
            node: node.id.clone(),
            role: node.role,
        }));
    }
    if let Some(state) = unsupported_state(node.role, &node.states) {
        return Err(SemanticError::new(SemanticErrorKind::UnsupportedState {
            node: node.id.clone(),
            role: node.role,
            state,
        }));
    }
    let mut actions = node.actions.clone();
    actions.sort_unstable();
    actions.dedup();
    for action in actions {
        if !node.role.allows(action) {
            return Err(SemanticError::new(SemanticErrorKind::UnsupportedAction {
                node: node.id.clone(),
                role: node.role,
                action,
            }));
        }
    }
    if node.role.requires_name()
        && node
            .name
            .as_deref()
            .is_none_or(|name| name.trim().is_empty())
    {
        return Err(SemanticError::new(SemanticErrorKind::MissingName {
            node: node.id.clone(),
            role: node.role,
        }));
    }
    if let Some(level) = node.level
        && (node.role != Role::Heading || !(1..=6).contains(&level))
    {
        return Err(SemanticError::new(SemanticErrorKind::InvalidLevel {
            node: node.id.clone(),
            role: node.role,
            level,
        }));
    }
    if let Some(bounds) = node.bounds {
        let valid = bounds.x.is_finite()
            && bounds.y.is_finite()
            && bounds.width.is_finite()
            && bounds.height.is_finite()
            && bounds.width >= 0.0
            && bounds.height >= 0.0;
        if !valid {
            return Err(SemanticError::new(SemanticErrorKind::InvalidBounds {
                node: node.id.clone(),
            }));
        }
    }
    if let Some(collection) = node.collection
        && collection
            .index
            .is_some_and(|index| index >= collection.total)
    {
        return Err(SemanticError::new(SemanticErrorKind::InvalidCollection {
            node: node.id.clone(),
            total: collection.total,
            index: collection.index,
        }));
    }
    if let Some(range) = node.range {
        let finite = range.min.is_finite()
            && range.max.is_finite()
            && range.min <= range.max
            && range.step.is_none_or(|step| step.is_finite() && step > 0.0)
            && range
                .value
                .is_none_or(|value| value.is_finite() && value >= range.min && value <= range.max);
        if !finite {
            return Err(SemanticError::new(SemanticErrorKind::InvalidRange {
                node: node.id.clone(),
            }));
        }
    }
    if node.error_message.is_some() && !node.states.invalid {
        return Err(SemanticError::new(SemanticErrorKind::ErrorWithoutInvalid {
            node: node.id.clone(),
        }));
    }
    Ok(())
}

/// 通过校验的不可变语义树：导出快照并分发语义动作。
#[derive(Clone, Debug)]
pub struct SemanticTree {
    snapshot: Snapshot,
    lookup: HashMap<NodeId, usize>,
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
    root: Option<NodeId>,
    focus: Option<NodeId>,
    modal: Option<NodeId>,
    nodes: Vec<NodeSnapshot>,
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
    fn to_json_tree(&self) -> Json {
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

impl NodeSnapshot {
    /// 构建一个节点的 JSON 中间表示（字段顺序即 v1 契约顺序）。
    fn to_json_tree(&self) -> Json {
        let states = &self.states;
        let states_json = Json::Inline(vec![
            ("focused", Json::Bool(states.focused)),
            ("disabled", Json::Bool(states.disabled)),
            ("selected", optional_bool(states.selected)),
            ("checked", optional_toggle(states.checked)),
            ("pressed", optional_toggle(states.pressed)),
            ("expanded", optional_bool(states.expanded)),
            ("required", Json::Bool(states.required)),
            ("invalid", Json::Bool(states.invalid)),
            ("modal", Json::Bool(states.modal)),
            ("read_only", Json::Bool(states.read_only)),
            ("busy", Json::Bool(states.busy)),
            ("multiselectable", Json::Bool(states.multiselectable)),
            ("live", Json::Text(states.live.as_str().to_owned())),
        ]);
        let bounds_json = self.bounds.map_or(Json::Null, |bounds| {
            Json::Inline(vec![
                ("x", Json::Float(bounds.x)),
                ("y", Json::Float(bounds.y)),
                ("width", Json::Float(bounds.width)),
                ("height", Json::Float(bounds.height)),
            ])
        });
        let collection_json = self.collection.map_or(Json::Null, |collection| {
            Json::Inline(vec![
                ("total", Json::Unsigned(collection.total)),
                ("index", collection.index.map_or(Json::Null, Json::Unsigned)),
            ])
        });
        let range_json = self.range.map_or(Json::Null, |range| {
            Json::Inline(vec![
                ("value", range.value.map_or(Json::Null, Json::Float)),
                ("min", Json::Float(range.min)),
                ("max", Json::Float(range.max)),
                ("step", range.step.map_or(Json::Null, Json::Float)),
            ])
        });
        let actions_json = self
            .actions
            .iter()
            .map(|action| Json::Text(action.as_str().to_owned()))
            .collect();
        Json::Object(vec![
            ("id", Json::Text(self.id.0.clone())),
            ("role", Json::Text(self.role.as_str().to_owned())),
            ("parent", optional_id(self.parent.as_ref())),
            ("name", optional_text(self.name.as_deref())),
            ("description", optional_text(self.description.as_deref())),
            ("help", optional_text(self.help.as_deref())),
            ("value", optional_text(self.value.as_deref())),
            ("states", states_json),
            ("actions", Json::Array(actions_json)),
            ("bounds", bounds_json),
            ("collection", collection_json),
            ("range", range_json),
            (
                "level",
                self.level
                    .map_or(Json::Null, |level| Json::Unsigned(usize::from(level))),
            ),
            ("labelled_by", optional_id(self.labelled_by.as_ref())),
            ("described_by", id_array(&self.described_by)),
            ("error_message", optional_id(self.error_message.as_ref())),
            ("controls", id_array(&self.controls)),
            ("children", id_array(&self.children)),
            ("accessible", Json::Bool(self.accessible)),
        ])
    }
}

/// JSON 文本里的 ID 字段：有值写字符串，无值写 `null`。
fn optional_id(id: Option<&NodeId>) -> Json {
    id.map_or(Json::Null, |id| Json::Text(id.0.clone()))
}

/// JSON 文本里的文本字段：有值写字符串，无值写 `null`。
fn optional_text(text: Option<&str>) -> Json {
    text.map_or(Json::Null, |text| Json::Text(text.to_owned()))
}

/// JSON 文本里的可选布尔字段。
fn optional_bool(value: Option<bool>) -> Json {
    value.map_or(Json::Null, Json::Bool)
}

/// JSON 文本里的三态字段（`off`/`on`/`mixed`）。
fn optional_toggle(value: Option<ToggleState>) -> Json {
    value.map_or(Json::Null, |state| Json::Text(state.as_str().to_owned()))
}

/// JSON 文本里的 ID 数组（保持声明顺序）。
fn id_array(ids: &[NodeId]) -> Json {
    Json::Array(ids.iter().map(|id| Json::Text(id.0.clone())).collect())
}

/// 快照 JSON 的私有中间表示。
///
/// 对象保留字段声明顺序；文本输出不依赖 serde_json 的 Map 实现（BTreeMap 还是 IndexMap 取决于
/// feature 统一），所以 [`Snapshot::to_json_string`] 在任何构建组合下逐字节一致。
enum Json {
    Null,
    Bool(bool),
    Unsigned(usize),
    Float(f64),
    Text(String),
    Array(Vec<Self>),
    /// 多行对象（顶层与节点）。
    Object(Vec<(&'static str, Self)>),
    /// 单行对象（states、bounds、collection、range）。
    Inline(Vec<(&'static str, Self)>),
}

impl Json {
    /// 转成 serde_json 的值（用于结构化断言；保留加入顺序，但 Map 实现可能重排键）。
    fn to_value(&self) -> JsonValue {
        match self {
            Self::Null => JsonValue::Null,
            Self::Bool(value) => JsonValue::Bool(*value),
            Self::Unsigned(value) => JsonValue::from(*value),
            Self::Float(value) => {
                serde_json::Number::from_f64(*value).map_or(JsonValue::Null, JsonValue::Number)
            }
            Self::Text(value) => JsonValue::String(value.clone()),
            Self::Array(items) => JsonValue::Array(items.iter().map(Self::to_value).collect()),
            Self::Object(fields) | Self::Inline(fields) => {
                let mut map = JsonMap::new();
                for (key, value) in fields {
                    map.insert((*key).to_owned(), value.to_value());
                }
                JsonValue::Object(map)
            }
        }
    }

    /// 写出确定的文本；`indent` 是当前值起始行所在的缩进列数。
    fn write(&self, out: &mut String, indent: usize) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Unsigned(value) => {
                let _ = write!(out, "{value}");
            }
            Self::Float(value) => match serde_json::Number::from_f64(*value) {
                Some(number) => {
                    let _ = write!(out, "{number}");
                }
                None => out.push_str("null"),
            },
            Self::Text(value) => {
                let _ = write!(out, "{}", JsonValue::String(value.clone()));
            }
            Self::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                let block = items
                    .iter()
                    .any(|item| matches!(item, Self::Object(_) | Self::Array(_)));
                if block {
                    out.push_str("[\n");
                    for (position, item) in items.iter().enumerate() {
                        push_indent(out, indent + 2);
                        item.write(out, indent + 2);
                        if position + 1 < items.len() {
                            out.push(',');
                        }
                        out.push('\n');
                    }
                    push_indent(out, indent);
                    out.push(']');
                } else {
                    out.push('[');
                    for (position, item) in items.iter().enumerate() {
                        if position > 0 {
                            out.push_str(", ");
                        }
                        item.write(out, indent);
                    }
                    out.push(']');
                }
            }
            Self::Object(fields) => {
                if fields.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (position, (key, value)) in fields.iter().enumerate() {
                    push_indent(out, indent + 2);
                    let _ = write!(out, "{}: ", JsonValue::String((*key).to_owned()));
                    value.write(out, indent + 2);
                    if position + 1 < fields.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push('}');
            }
            Self::Inline(fields) => {
                out.push('{');
                for (position, (key, value)) in fields.iter().enumerate() {
                    if position > 0 {
                        out.push_str(", ");
                    }
                    let _ = write!(out, "{}: ", JsonValue::String((*key).to_owned()));
                    value.write(out, indent);
                }
                out.push('}');
            }
        }
    }
}

/// 写 `indent` 个空格。
fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push(' ');
    }
}
