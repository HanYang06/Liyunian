//! 工作区三栏与面板样例（M6，`samples::workspace`）：`SplitPane` + `Adaptive` 三栏、面板切换、主题与缩放。
//!
//! 只组合 `gelv_components` 的公开组件/原语表达一个「格律工作台」：
//! - 左栏：`Surface::flat` + `ListRow` 导航（收件箱 / 提醒 / 待办），选中态由父层状态传入；
//! - 中栏：面板内容（`ScrollArea` 内的邮件 `ListRow` 列表、提醒列表、待办卡片 + `Button`/`IconButton`）；
//! - 右栏（仅宽屏）：所选邮件详情（`Surface::raised`、`Badge`、`Divider`、`Text`、`Button`/`IconButton`）。
//!
//! 自适应三方案（`Adaptive` 按可用内联宽度与主题断点选一个，只挂载选中方案）：
//! - Compact（< `layout.breakpoint.compact`）：单栏，顶部 `Tabs` 切换面板（`ListRow` 导航与详情栏不挂载）；
//! - Medium：`SplitPane` 两栏（导航 + 面板内容），无详情栏；
//! - Expanded：`SplitPane` 嵌套三栏（导航 + 面板内容 + 详情栏，两个分隔条均可拖拽/双击复位）。
//!
//! 样例是纯展示状态（`WorkspaceState` 只有面板/选中邮件/完成标记/分隔比例/事件日志），没有业务存储、网络或真实邮件协议；
//! 所有尺寸/颜色/圆角/间距来自语义 token 或闭集，不接受裸样式。模块只依赖 `gelv_components` 的公开名字
//! （更新函数不依赖消息发送句柄；测试里再接入 `gelv_ui::MessageSender` 驱动的 `ViewSession`）。

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Adaptive, Badge, Box as GelvBox, Button, ControlSize, CrossAxis, Divider, Element, HStack,
    Icon, IconButton, IconName, IconSize, ListRow, ScrollArea, ScrollAxis, ScrollState, SizeRule,
    Spacer, SplitDirection, SplitPane, SplitRatio, SplitState, Surface, TabItem, Tabs, Text,
    TextTone, VStack, tokens,
};

/// 工作区的三个主面板。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorkspacePanel {
    /// 收件箱：邮件列表 + 详情（宽屏）。
    Inbox,
    /// 提醒：今日议程。
    Reminders,
    /// 待办：今日待办卡片与新建入口。
    Todos,
}

impl WorkspacePanel {
    /// 全部面板（导航顺序：收件箱 → 提醒 → 待办）。
    pub const ALL: [Self; 3] = [Self::Inbox, Self::Reminders, Self::Todos];

    /// 面板标签（可见文本、导航 `ListRow` 标题/可访问名称来源、`Tabs` 标签）。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Inbox => "收件箱",
            Self::Reminders => "提醒",
            Self::Todos => "待办",
        }
    }

    /// 导航图标（闭集 `IconName`；`ListRow.leading` 与 `TabItem.icon` 共用）。
    #[must_use]
    pub const fn icon(self) -> IconName {
        match self {
            Self::Inbox => IconName::Search,
            Self::Reminders => IconName::Info,
            Self::Todos => IconName::Check,
        }
    }

    /// 面板副标题（`Text::caption` 说明行）。
    #[must_use]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Inbox => "按时间倒序 · 点击邮件查看详情",
            Self::Reminders => "今日议程与提醒",
            Self::Todos => "今日待办与快速新建",
        }
    }
}

/// 样例内一封邮件的静态展示数据（不是业务存储，也没有真实协议字段）。
struct MailItem {
    subject: &'static str,
    sender: &'static str,
    snippet: &'static str,
    time: &'static str,
    body: &'static [&'static str],
}

/// 收件箱静态样例邮件（10 封；标题/发件人/摘要/时间/正文段落均为演示文本）。
const MAILS: [MailItem; 10] = [
    MailItem {
        subject: "周报与下周计划",
        sender: "林晓",
        snippet: "本周完成三栏工作台样例与性能基线复测，下周安排评审",
        time: "09:30",
        body: &[
            "大家好：",
            "本周完成了工作区三栏样例、面板切换与四主题/四缩放的静态校验；性能基线已按最新快照复测并冻结预算。",
            "下周请各模块负责人对照预算检查本模块的帧时间与内存占用，并在周会上同步结论。",
        ],
    },
    MailItem {
        subject: "设计评审纪要（三栏与窄屏）",
        sender: "陈默",
        snippet: "结论：窄屏单栏用 Tabs 切换面板，中屏保留导航与内容两栏",
        time: "08:15",
        body: &[
            "评审结论：",
            "一、Adaptive 三方案分别承载单栏、两栏与三栏；方案子树不重复挂载，选中方案以外不参与测量与命中。",
            "二、分隔条支持拖拽与双击复位，复位消息只在运行时真正重置后发出一次。",
        ],
    },
    MailItem {
        subject: "发布检查清单",
        sender: "周宁",
        snippet: "格式化、静态检查、组件守卫、截图与几何基线、性能预算",
        time: "昨天",
        body: &[
            "发布前请逐项确认：",
            "cargo fmt --all -- --check；cargo clippy 全目标；组件 api_surface 守卫；截图与几何基线评审；性能预算检查通过。",
        ],
    },
    MailItem {
        subject: "组件批次同步",
        sender: "李禾",
        snippet: "Tabs 自动激活、ListRow 选中态与行内动作的命中规则已冻结",
        time: "昨天",
        body: &[
            "组件批次同步如下：",
            "Tabs 的方向键移动自动激活并跳过禁用标签；ListRow 行内动作（trailing 槽位的 IconButton）命中优先于整行激活；禁用行不发出消息。",
        ],
    },
    MailItem {
        subject: "主题对比度核对",
        sender: "何雨",
        snippet: "四个主题（浅色/深色/高对比浅色/高对比深色）的文字与表面角色均通过阈值",
        time: "前天",
        body: &[
            "主题核对结果：",
            "主要文本、次要文本与强调表面上的反色文字在四个主题下均满足对比度要求；危险语义文字只在错误/失败语义下使用。",
        ],
    },
    MailItem {
        subject: "缩放到 200% 的检查",
        sender: "吴桐",
        snippet: "在 200% 有效缩放下核对导航栏与详情栏；Medium 方案在 800dp 宽度下成立",
        time: "前天",
        body: &[
            "缩放检查：",
            "窗口逻辑视口 1280×800、系统缩放 125% 时，有效 UiScale 2.0 对应 800dp 可用宽度，落在 Medium 区间（640–1024dp）；三栏切换到两栏，无内容溢出。",
        ],
    },
    MailItem {
        subject: "无障碍语义抽查",
        sender: "赵岚",
        snippet: "导航行是 ListItem（名称=标题、选中态）、分隔条是 Separator、按钮是 Button",
        time: "周三",
        body: &[
            "语义抽查记录：",
            "导航行与邮件行都通过 ListRow 的 Pressable 暴露 ListItem 角色、可访问名称与选中态；分隔条名称为「调整导航栏宽度」/「调整详情栏宽度」；按钮与图标按钮的名称来自可见标签或显式名称。",
        ],
    },
    MailItem {
        subject: "滚动与虚拟化进展",
        sender: "孙悦",
        snippet: "ScrollArea 运行时接线已完成；VirtualList 组件壳正在合入，后续补虚拟列表性能场景",
        time: "周三",
        body: &[
            "进展同步：",
            "ScrollArea 已接入运行时挂载、滚动条绘制与 on_scroll 消息；VirtualList 组件壳合入后，工作区列表样例可切换为虚拟列表以覆盖大列表场景。",
        ],
    },
    MailItem {
        subject: "浮层内容接入",
        sender: "钱枫",
        snippet: "弹层内容子树由运行时挂载；Dialog 焦点陷阱与关闭归还已可用",
        time: "周二",
        body: &[
            "浮层更新：",
            "弹层/模态内容子树现在由运行时挂载并参与交互与语义；工作台样例暂未使用浮层，删除确认等流程由 confirm 样例覆盖。",
        ],
    },
    MailItem {
        subject: "本周复盘与感谢",
        sender: "叶青",
        snippet: "感谢各位在并行推进中的配合，本周样例与验收均已按计划落盘",
        time: "周一",
        body: &[
            "谢谢大家：",
            "本周的组件、运行时接线、性能基线与样例都在按计划推进；请继续保持小步提交、自测通过后再合并的节奏。",
        ],
    },
];

/// 提醒面板的静态议程行（标题、说明、时间、图标）。
const REMINDERS: [(&str, &str, &str, IconName); 4] = [
    ("团队站会", "10:00 · 会议室 A", "今天", IconName::Info),
    (
        "设计走查",
        "14:00 · 三栏工作台与窄屏布局",
        "今天",
        IconName::Search,
    ),
    (
        "周报截止",
        "18:00 前提交本周进展",
        "今天",
        IconName::Warning,
    ),
    (
        "版本发布",
        "次日 09:00 冻结并打包",
        "明天",
        IconName::Success,
    ),
];

/// 待办面板的静态待办行（标题、说明、优先级徽标文案）。
const TODOS: [(&str, &str, &str); 3] = [
    ("复核组件守卫", "运行 api_surface 守卫与纯 CPU 样例", "高"),
    (
        "补齐主题缩放矩阵",
        "四个主题 × 100–200% 有效缩放静态校验",
        "中",
    ),
    ("同步工作区样例记录", "README 与 docs/notes 更新", "低"),
];

/// 样例内可读的状态事件日志（测试与演示读回；不代表业务日志）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceEvent {
    /// 切换面板（导航 `ListRow` 或 Compact 的 Tabs）。
    Panel(WorkspacePanel),
    /// 选中邮件行（详情栏跟随）。
    SelectMail(usize),
    /// 切换当前邮件的完成标记（详情栏 `IconButton`）。
    ToggleDone,
    /// 详情栏「回复」按钮。
    Reply,
    /// 详情栏「转发」按钮。
    Forward,
    /// 面板「刷新」按钮。
    Refresh,
    /// 待办面板「新建待办」按钮。
    NewTodo,
    /// 分隔条拖拽/键盘调整后的 `on_resize` 消息（最终比例以 `SplitState` 为准）。
    Resize,
    /// 分隔条双击/复位后的 `on_reset` 消息。
    Reset,
}

/// 工作区样例的父层状态（纯展示状态；句柄与比例由父层持有后传入视图）。
#[derive(Clone)]
pub struct WorkspaceState {
    /// 当前面板。
    pub panel: WorkspacePanel,
    /// 当前选中的邮件索引（0..[`MAILS`] 长度）。
    pub selected_mail: usize,
    /// 当前邮件是否已标记完成（详情栏 `IconButton` 切换）。
    pub done: bool,
    /// 导航栏/内容栏（Medium/Expanded 与 Expanded 内层）的共享分隔比例句柄。
    pub sidebar_split: SplitState,
    /// 内容栏/详情栏的共享分隔比例句柄（仅 Expanded 使用）。
    pub detail_split: SplitState,
    /// 收件箱列表的共享滚动句柄。
    pub inbox_scroll: ScrollState,
    /// 事件日志（按发生顺序追加；测试读回）。
    pub log: Vec<WorkspaceEvent>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            panel: WorkspacePanel::Inbox,
            selected_mail: 0,
            done: false,
            sidebar_split: SplitState::new(SplitRatio::percent(22)),
            detail_split: SplitState::new(SplitRatio::percent(58)),
            inbox_scroll: ScrollState::new(),
            log: Vec::new(),
        }
    }
}

impl WorkspaceState {
    /// 当前选中的邮件（索引夹取到静态邮件集范围内）。
    #[must_use]
    fn selected_mail_item(&self) -> &'static MailItem {
        &MAILS[self.selected_mail.min(MAILS.len() - 1)]
    }
}

/// 工作区消息（全部由公开组件回调发出；字段均为 Copy，随枚举按值拷贝以避免回调传参告警）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceMsg {
    /// 切换到指定面板。
    Panel(WorkspacePanel),
    /// 选中指定邮件（越界忽略）。
    SelectMail(usize),
    /// 切换当前邮件的完成标记。
    ToggleDone,
    /// 详情栏「回复」。
    Reply,
    /// 详情栏「转发」。
    Forward,
    /// 面板「刷新」。
    Refresh,
    /// 待办面板「新建待办」。
    NewTodo,
    /// 分隔条调整（`on_resize`）。
    Resize,
    /// 分隔条复位（`on_reset`）。
    Reset,
}

/// 样例更新函数：只改父层状态（面板、选中邮件、完成标记、事件日志），不访问任何运行时内部。
pub fn update(state: &mut WorkspaceState, message: WorkspaceMsg) {
    match message {
        WorkspaceMsg::Panel(panel) => {
            state.panel = panel;
            state.log.push(WorkspaceEvent::Panel(panel));
        }
        WorkspaceMsg::SelectMail(index) => {
            if index < MAILS.len() {
                state.selected_mail = index;
                state.done = false;
                state.log.push(WorkspaceEvent::SelectMail(index));
            }
        }
        WorkspaceMsg::ToggleDone => {
            state.done = !state.done;
            state.log.push(WorkspaceEvent::ToggleDone);
        }
        WorkspaceMsg::Reply => state.log.push(WorkspaceEvent::Reply),
        WorkspaceMsg::Forward => state.log.push(WorkspaceEvent::Forward),
        WorkspaceMsg::Refresh => state.log.push(WorkspaceEvent::Refresh),
        WorkspaceMsg::NewTodo => state.log.push(WorkspaceEvent::NewTodo),
        WorkspaceMsg::Resize => state.log.push(WorkspaceEvent::Resize),
        WorkspaceMsg::Reset => {
            state.sidebar_split.reset();
            state.detail_split.reset();
            state.log.push(WorkspaceEvent::Reset);
        }
    }
}

/// 把自适应工作区放进一个填满视口的画布根（`SizeRule::fill(ONE)` 宽度 = 视口宽；Expanded/Medium/Compact 按断点自动选择）。
#[must_use]
pub fn view(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    Element::from(
        VStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(workspace_adaptive(state)),
    )
}

/// 未包裹的自适应节点（三段方案齐全，默认宽高 `Fill(1)`）：
/// 测试或嵌入方可把它放进 `HStack`/给定宽度容器里（如 `Fill` 权重）以验证 Compact/Medium/Expanded 三方案；
/// 需要完整窗口样例时用 [`view`]。
#[must_use]
pub fn workspace_adaptive(state: &WorkspaceState) -> Adaptive<WorkspaceMsg> {
    Adaptive::new()
        .compact(compact_plan(state))
        .medium(medium_plan(state))
        .expanded(expanded_plan(state))
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
}

/// Compact（< 640dp）：单栏，顶部 `Tabs` 在三个面板间切换（只挂载选中标签面板；无导航栏与详情栏）。
fn compact_plan(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    let tabs = Tabs::new(
        state.panel,
        WorkspacePanel::ALL.map(|panel| {
            TabItem::new(panel, panel.label())
                .icon(panel.icon())
                .panel(panel_content(state, panel))
        }),
    )
    .label("工作区面板")
    .size(ControlSize::Sm)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE))
    .on_change(WorkspaceMsg::Panel);
    tabs.into()
}

/// Medium（640–1024dp）：`SplitPane` 两栏 = 左侧导航（`ListRow`）+ 面板内容；无详情栏。
fn medium_plan(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    Element::from(split_panes(state, panel_content(state, state.panel)))
}

/// Expanded（≥ 1024dp）：`SplitPane` 嵌套三栏 = 导航 + 内容 + 详情。
fn expanded_plan(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    let detail = SplitPane::new(SplitDirection::Horizontal, state.detail_split.clone())
        .first(panel_content(state, state.panel))
        .second(detail_pane(state))
        .min_first(tokens::SPACE_10)
        .min_second(tokens::SPACE_10)
        .divider_name("调整详情栏宽度")
        .on_resize(WorkspaceMsg::Resize)
        .on_reset(WorkspaceMsg::Reset)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE));
    Element::from(
        SplitPane::new(SplitDirection::Horizontal, state.sidebar_split.clone())
            .first(sidebar(state))
            .second(detail)
            .min_first(tokens::SPACE_9)
            .min_second(tokens::SPACE_10)
            .divider_name("调整导航栏宽度")
            .on_resize(WorkspaceMsg::Resize)
            .on_reset(WorkspaceMsg::Reset)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE)),
    )
}

/// 导航栏 + 内容栏的两栏 `SplitPane`（Medium 使用；Expanded 的左侧外层复用同一 `SplitState` 比例）。
fn split_panes(state: &WorkspaceState, content: Element<WorkspaceMsg>) -> SplitPane<WorkspaceMsg> {
    SplitPane::new(SplitDirection::Horizontal, state.sidebar_split.clone())
        .first(sidebar(state))
        .second(content)
        .min_first(tokens::SPACE_9)
        .min_second(tokens::SPACE_10)
        .divider_name("调整导航栏宽度")
        .on_resize(WorkspaceMsg::Resize)
        .on_reset(WorkspaceMsg::Reset)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
}

/// 左侧导航栏：`Surface::flat` + 标题/徽标 + 三个 `ListRow` 导航（selected 由当前面板传入）+ 重置分栏按钮。
fn sidebar(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    let header = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_2)
        .child(Text::label("工作台"))
        .child(Spacer::new())
        .child(Badge::accent("三栏"));
    let mut nav = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_1);
    for panel in WorkspacePanel::ALL {
        nav = nav.child(
            ListRow::new(panel.label())
                .leading(Icon::new(panel.icon()).size(IconSize::Md))
                .description(panel.subtitle())
                .selected(state.panel == panel)
                .fixed_height(tokens::SPACE_10)
                .on_press(WorkspaceMsg::Panel(panel)),
        );
    }
    let footer = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_2)
        .child(Text::caption("拖拽分隔条调整栏宽，双击复位").tone(TextTone::Muted))
        .child(
            Button::quiet("重置分栏")
                .size(ControlSize::Sm)
                .on_press(WorkspaceMsg::Reset),
        );
    let column = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(header)
        .child(Divider::horizontal().decorative(true))
        .child(nav)
        .child(Spacer::new())
        .child(footer);
    Surface::flat()
        .padding(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(column)
        .into()
}

/// 面板内容容器：`Surface::flat` + 标题行（标题/说明/刷新按钮）+ 各面板主体。
fn panel_content(state: &WorkspaceState, panel: WorkspacePanel) -> Element<WorkspaceMsg> {
    let header = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_3)
        .child(Text::title(panel.label()))
        .child(Text::caption(panel.subtitle()).tone(TextTone::Muted))
        .child(Spacer::new())
        .child(
            Button::secondary("刷新")
                .size(ControlSize::Sm)
                .on_press(WorkspaceMsg::Refresh),
        );
    let body: Element<WorkspaceMsg> = match panel {
        WorkspacePanel::Inbox => mail_list(state),
        WorkspacePanel::Reminders => reminders_list(),
        WorkspacePanel::Todos => todos_panel(),
    };
    let column = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(header)
        .child(body);
    Surface::flat()
        .padding(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(column)
        .into()
}

/// 收件箱邮件列表：`ScrollArea`（共享滚动句柄）+ 邮件 `ListRow`（leading 头像色块、description 发件人+摘要、meta 时间、selected、`on_press` 选中）。
fn mail_list(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    let mut list = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_1);
    for (index, mail) in MAILS.iter().enumerate() {
        let avatar = GelvBox::new()
            .width(SizeRule::fixed(tokens::SPACE_7))
            .height(SizeRule::fixed(tokens::SPACE_7))
            .radius(tokens::RADIUS_FULL)
            .background(if index % 2 == 0 {
                tokens::ACCENT_DEFAULT
            } else {
                tokens::INFO_DEFAULT
            });
        list = list.child(
            ListRow::new(mail.subject)
                .leading(avatar)
                .description(format!("{}：{}", mail.sender, mail.snippet))
                .meta(mail.time)
                .selected(index == state.selected_mail)
                .fixed_height(tokens::SPACE_10)
                .on_press(WorkspaceMsg::SelectMail(index)),
        );
    }
    Element::from(
        ScrollArea::new(state.inbox_scroll.clone())
            .axis(ScrollAxis::Vertical)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(list),
    )
}

/// 提醒面板：静态 `ListRow` 议程（无 `on_press` 的静态行；leading 图标、description 时间地点、meta 今天/明天）。
fn reminders_list() -> Element<WorkspaceMsg> {
    let mut list = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_1);
    for (title, description, meta, icon) in REMINDERS {
        list = list.child(
            ListRow::new(title)
                .leading(Icon::new(icon).size(IconSize::Md))
                .description(description)
                .meta(meta)
                .fixed_height(tokens::SPACE_10),
        );
    }
    Element::from(list)
}

/// 待办面板：`Surface::raised` 卡片（标题 + 徽标 + 待办 `ListRow` + `Button`/`IconButton` 动作行）。
fn todos_panel() -> Element<WorkspaceMsg> {
    let mut rows = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_1);
    for (title, description, priority) in TODOS {
        rows = rows.child(
            ListRow::new(title)
                .description(description)
                .meta(priority)
                .fixed_height(tokens::SPACE_9),
        );
    }
    let header = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_2)
        .child(Text::label("今日待办"))
        .child(Spacer::new())
        .child(Badge::warning("3 项"));
    let actions = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_2)
        .child(
            Button::primary("新建待办")
                .leading_icon(IconName::Plus)
                .size(ControlSize::Sm)
                .on_press(WorkspaceMsg::NewTodo),
        )
        .child(
            IconButton::quiet(IconName::Search, "搜索待办")
                .size(ControlSize::Sm)
                .on_press(WorkspaceMsg::Refresh),
        )
        .child(Spacer::new())
        .child(Text::caption("快捷键：Tab 聚焦，Enter 激活").tone(TextTone::Muted));
    let card = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(header)
        .child(rows)
        .child(Divider::horizontal().decorative(true))
        .child(actions);
    Element::from(
        VStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                Surface::raised()
                    .padding(tokens::SPACE_4)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .child(card),
            ),
    )
}

/// 详情栏（Expanded 右栏）：所选邮件的 `Surface::raised` 卡片（头像 + 发件人/时间 + 完成徽标 + 标题 + 正文 + Divider + 动作按钮）。
fn detail_pane(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    let mail = state.selected_mail_item();
    let avatar = GelvBox::new()
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .radius(tokens::RADIUS_FULL)
        .background(tokens::ACCENT_DEFAULT);
    let sender_block = VStack::new()
        .gap(tokens::SPACE_1)
        .child(Text::label(mail.sender))
        .child(Text::caption(format!("{} · 发件人", mail.time)).tone(TextTone::Secondary));
    let badge = if state.done {
        Badge::success("已完成")
    } else {
        Badge::neutral("待处理")
    };
    let header = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_2)
        .child(avatar)
        .child(sender_block)
        .child(Spacer::new())
        .child(badge);
    let mut body = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_2);
    for paragraph in mail.body {
        body = body.child(Text::body(*paragraph));
    }
    let actions = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_2)
        .child(
            Button::primary("回复")
                .size(ControlSize::Sm)
                .on_press(WorkspaceMsg::Reply),
        )
        .child(
            Button::secondary("转发")
                .size(ControlSize::Sm)
                .on_press(WorkspaceMsg::Forward),
        )
        .child(
            IconButton::quiet(
                IconName::Check,
                if state.done {
                    "取消完成"
                } else {
                    "标记完成"
                },
            )
            .size(ControlSize::Sm)
            .on_press(WorkspaceMsg::ToggleDone),
        )
        .child(Spacer::new())
        .child(Text::caption("详情").tone(TextTone::Muted));
    let card = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(header)
        .child(Text::title(mail.subject))
        .child(Divider::horizontal())
        .child(body)
        .child(Spacer::new())
        .child(actions);
    Surface::raised()
        .padding(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(card)
        .into()
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// CPU 状态机：面板/邮件选择/完成标记/越界忽略/事件日志/复位与各状态视图静态校验（不启动 GPUI）。
    #[test]
    fn workspace_state_machine_and_views_validate_cpu() {
        let mut state = WorkspaceState::default();
        assert_eq!(state.panel, WorkspacePanel::Inbox);
        assert_eq!(state.selected_mail, 0);
        assert!(!state.done);
        assert_eq!(state.log.len(), 0, "初始日志为空");
        assert!(view(&state).validate().is_ok(), "默认视图静态校验");
        assert!(
            Element::from(workspace_adaptive(&state)).validate().is_ok(),
            "自适应节点三方案静态校验"
        );

        update(&mut state, WorkspaceMsg::Panel(WorkspacePanel::Reminders));
        assert_eq!(state.panel, WorkspacePanel::Reminders);
        assert_eq!(
            state.log.last(),
            Some(&WorkspaceEvent::Panel(WorkspacePanel::Reminders))
        );
        update(&mut state, WorkspaceMsg::Panel(WorkspacePanel::Todos));
        assert_eq!(state.panel, WorkspacePanel::Todos);
        update(&mut state, WorkspaceMsg::Panel(WorkspacePanel::Inbox));

        // 邮件选择：有效索引选中并复位完成标记；越界忽略且不记日志。
        update(&mut state, WorkspaceMsg::SelectMail(2));
        assert_eq!(state.selected_mail, 2);
        assert_eq!(state.log.last(), Some(&WorkspaceEvent::SelectMail(2)));
        update(&mut state, WorkspaceMsg::ToggleDone);
        assert!(state.done);
        assert_eq!(state.log.last(), Some(&WorkspaceEvent::ToggleDone));
        let selected_before = state.selected_mail;
        let log_len = state.log.len();
        update(&mut state, WorkspaceMsg::SelectMail(MAILS.len()));
        assert_eq!(state.selected_mail, selected_before, "越界选择忽略");
        assert_eq!(state.log.len(), log_len, "越界选择不记日志");
        update(&mut state, WorkspaceMsg::SelectMail(0));
        assert!(!state.done, "重新选择邮件复位完成标记");

        for message in [
            WorkspaceMsg::Reply,
            WorkspaceMsg::Forward,
            WorkspaceMsg::Refresh,
            WorkspaceMsg::NewTodo,
            WorkspaceMsg::Resize,
            WorkspaceMsg::Reset,
        ] {
            let before = state.log.len();
            update(&mut state, message);
            assert_eq!(state.log.len(), before + 1, "{message:?} 记入日志");
        }
        assert_eq!(state.log.last(), Some(&WorkspaceEvent::Reset));
        assert!(view(&state).validate().is_ok(), "状态变化后视图静态校验");
        // 切到各面板后视图/自适应节点保持静态合法。
        for panel in [
            WorkspacePanel::Inbox,
            WorkspacePanel::Reminders,
            WorkspacePanel::Todos,
        ] {
            update(&mut state, WorkspaceMsg::Panel(panel));
            assert!(view(&state).validate().is_ok(), "{panel:?} 视图校验");
            assert!(
                Element::from(workspace_adaptive(&state)).validate().is_ok(),
                "{panel:?} 自适应校验"
            );
        }
    }
}
