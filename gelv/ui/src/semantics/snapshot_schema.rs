//! semantics 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 快照 schema 标识：字段名与角色/状态/动作字符串属于 v1 契约；改变语义或增删字段时递增版本。
pub const SNAPSHOT_SCHEMA: &str = "gelv-ui.semantics.v1";

/// 语义节点的稳定 ID：调用方提供的稳定 key（不是数组下标），同一棵树内唯一。
///
/// 绑定方式见模块文档：列表项用条目稳定 key，表单字段用字段 key，子部分用 [`NodeId::child`]。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub(super) String);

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
pub struct SemanticId(pub(super) String);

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
/// `docs/notes/2026-12-26/2026-12-26-semantics-model.md`。新增角色必须同时更新这里、README、守卫清单与桥接表。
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
    pub(super) const fn requires_name(self) -> bool {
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
    pub(super) id: NodeId,
    pub(super) role: Role,
    pub(super) parent: Option<NodeId>,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    pub(super) help: Option<String>,
    pub(super) value: Option<String>,
    pub(super) states: States,
    pub(super) actions: Vec<Action>,
    pub(super) bounds: Option<PixelBounds>,
    pub(super) collection: Option<Collection>,
    pub(super) range: Option<RangeValue>,
    pub(super) level: Option<u8>,
    pub(super) labelled_by: Option<NodeId>,
    pub(super) described_by: Vec<NodeId>,
    pub(super) error_message: Option<NodeId>,
    pub(super) controls: Vec<NodeId>,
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
