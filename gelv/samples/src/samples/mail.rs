//! M6 集成样例：邮箱式多栏布局 + 虚拟列表（`samples::mail`）。
//!
//! 三栏薄页面（只组合 `gelv_components` / `gelv_ui` 公开 API，不引入业务存储/网络/邮件协议）：
//! - 左栏：文件夹导航（收件箱 10,000 / 已发送 12 / 归档 24），`ListRow` 带选中态与 `on_press`；
//! - 中栏：`VirtualList<u32, MailMsg>` 10k 虚拟邮件列表（固定行高 `space.10` = 96dp、`overscan(4)`、
//!   行 = `ListRow`（标题/发件人+摘要/时间/未读 Badge/选中态/`on_press`）；稳定 key = 索引，切换文件夹
//!   重置选中；`selected_key` 让选中/活动项成为固定实现项；`VirtualListState` 在页面状态里跨重建保留；
//! - 右栏：阅读栏（主题、发件人、时间、正文；未选时提示），工具栏「回复」`Button` 与「更多操作」`Menu`
//!   （标为未读 / 归档 / 分隔条 / 删除；`focus_content(true)` 的 Menu 面板是嵌套 roving `FocusScope`，
//!   打开后焦点进入首个启用项、方向键移动、Enter 选择、Esc/外部点击关闭并归还触发器）；
//! - `ToastHost`：回复/标记/归档/删除的反馈（删除为危险语气且可关闭）；Toast 按钮由运行时登记为窗口
//!   焦点目标；`ToastHostState` 非 `Send`，与组件测试一致放线程本地（`toast_host()`/`reset_toasts()`）；
//! - 所有状态变化写入 `MailState.log` 供 CPU/真实窗口验收；`update` 是纯状态机（不执行异步/存储）。
//!
//! 键盘与滚动路径：`VirtualList` 是单个 Tab 停靠点的 roving 列表（方向键/Home/End/`PageUp`/`PageDown` 移动
//! 活动项并最小滚入，Enter/Space 激活行自身 `on_press`）；行选中/未读标记/阅读栏联动；滚轮经
//! `ScrollArea` 运行时滚动并回收/重建实现项（`VirtualListState::scroll_state()` 可读回偏移）。

use std::cell::RefCell;
use std::collections::BTreeSet;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Badge, Button, DismissReason, Divider, Element, HStack, ListRow, Menu, MenuEntry, MenuItem,
    OverlayAlign, OverlayPlacement, OverlaySide, SizeRule, Surface, Text, TextTone, Toast,
    ToastEndReason, ToastHost, ToastHostState, ToastId, VStack, VirtualItemHeight, VirtualList,
    VirtualListState, tokens,
};
use gelv_ui::geometry::Point;

thread_local! {
    // Toast 宿主状态含 Rc 非 Send；样例把它放线程本地，MailState 保持 Send 供 ViewSession 使用。
    static TOASTS: RefCell<Option<ToastHostState<MailMsg>>> = const { RefCell::new(None) };
}

/// 当前线程的样例 Toast 宿主句柄（首次调用创建；传给页面 `ToastHost::new`）。
#[must_use]
pub fn toast_host() -> ToastHostState<MailMsg> {
    TOASTS.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

/// 重置当前线程的样例 Toast 宿主（新句柄；供多会话测试重置）。
pub fn reset_toasts() {
    TOASTS.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// 收件箱邮件数量：10,000 项虚拟列表规模（只实现可见窗口 ± overscan）。
const INBOX_MAIL_COUNT: usize = 10_000;
/// 已发送邮件数量。
const SENT_MAIL_COUNT: usize = 12;
/// 归档邮件数量。
const ARCHIVE_MAIL_COUNT: usize = 24;

/// 邮箱文件夹（样例闭集；各文件夹有固定数量的确定性邮件）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MailFolder {
    /// 收件箱（10,000 封）。
    #[default]
    Inbox,
    /// 已发送（12 封）。
    Sent,
    /// 归档（24 封）。
    Archive,
}

/// 各文件夹的邮件数量（收件箱 10,000 / 已发送 12 / 归档 24）。
#[must_use]
pub fn mail_count(folder: MailFolder) -> usize {
    match folder {
        MailFolder::Inbox => INBOX_MAIL_COUNT,
        MailFolder::Sent => SENT_MAIL_COUNT,
        MailFolder::Archive => ARCHIVE_MAIL_COUNT,
    }
}

impl MailFolder {
    /// 文件夹可见名称（也是侧栏 `ListRow` 的可访问名称）。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            MailFolder::Inbox => "收件箱",
            MailFolder::Sent => "已发送",
            MailFolder::Archive => "归档",
        }
    }

    /// 稳定前缀编号（邮件未读键 = 文件夹基址 + 索引）。
    ///
    /// 基址按 10,000 间隔分配，保证收件箱索引 0..9,999 不会与已发送/归档的键碰撞。
    const fn base(self) -> usize {
        match self {
            MailFolder::Inbox => 0,
            MailFolder::Sent => 10_000,
            MailFolder::Archive => 20_000,
        }
    }

    /// 该文件夹的邮件稳定未读键。
    #[must_use]
    pub fn mail_key(self, index: usize) -> u32 {
        u32::try_from(self.base() + index).unwrap_or(u32::MAX)
    }
}

/// 一封样例邮件（确定性生成，不读取存储/网络）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailRecord {
    /// 发件人显示名与地址。
    pub sender: String,
    /// 邮件主题（行标题/可访问名称）。
    pub subject: String,
    /// 列表摘要（单行省略）。
    pub preview: String,
    /// 时间标签（单行省略）。
    pub time: String,
    /// 阅读栏正文。
    pub body: String,
}

const SENDERS: [&str; 8] = [
    "财务组 <finance@example.com>",
    "设计评审 <design@example.com>",
    "发布机器人 <release@example.com>",
    "周岚 <zhoulan@example.com>",
    "许衡 <xuheng@example.com>",
    "项目办公室 <pmo@example.com>",
    "客服值班 <support@example.com>",
    "运维告警 <ops@example.com>",
];

const SUBJECTS: [&str; 8] = [
    "季度预算复核",
    "界面走查记录",
    "发布检查清单",
    "周报与下周计划",
    "评审意见汇总",
    "月度例会纪要",
    "用户反馈摘录",
    "夜间巡检报告",
];

/// 生成指定文件夹/索引的确定性邮件（主题在文件夹内唯一：主题 + 序号）。
#[must_use]
pub fn mail_record(folder: MailFolder, index: usize) -> MailRecord {
    let serial = folder.base() + index + 1;
    let sender = SENDERS[serial % SENDERS.len()];
    let subject = format!("{} · {}", SUBJECTS[serial % SUBJECTS.len()], serial);
    let hour = 8 + serial % 10;
    let minute = (serial * 7) % 60;
    MailRecord {
        sender: sender.to_owned(),
        subject: subject.clone(),
        preview: format!("请查收「{subject}」的相关材料，如有疑问请在本周内回复。"),
        time: format!("{hour:02}:{minute:02}"),
        body: format!("你好：\n\n关于「{subject}」，请查收附件材料并在本周内反馈。\n\n—— {sender}"),
    }
}

/// 菜单动作（闭集样例键；`Eq` 供 Menu 重复 key 诊断）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MailAction {
    /// 标为未读（重新加入未读集合）。
    MarkUnread,
    /// 归档当前邮件。
    Archive,
    /// 删除当前邮件（危险动作，位于菜单最后）。
    Delete,
}

impl MailAction {
    /// 动作日志标签。
    fn label(self) -> &'static str {
        match self {
            MailAction::MarkUnread => "mark-unread",
            MailAction::Archive => "archive",
            MailAction::Delete => "delete",
        }
    }
}

/// 样例消息：文件夹/邮件选择、工具栏动作、Menu 开关协议、Toast 事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailMsg {
    /// 切换文件夹（重置选中与列表活动项/滚动位置到顶部）。
    Folder(MailFolder),
    /// 选中邮件（行 `on_press`：点击/Enter/Space）；标记已读并更新阅读栏。
    Select(usize),
    /// 点击「回复」。
    Reply,
    /// Menu 打开/关闭请求（页面触发器发 `true`）。
    MenuOpen(bool),
    /// Menu 关闭请求（Esc / 外部点击 / 父层关闭）。
    MenuDismiss(DismissReason),
    /// Menu 选择启用项。
    MenuSelected(MailAction),
    /// Toast 被宿主移除（只记日志）。
    ToastRemoved(ToastId, ToastEndReason),
}

/// 样例页面状态（可 Clone + Send；不持有 Toast 宿主）。
#[derive(Clone)]
pub struct MailState {
    /// 当前文件夹（默认收件箱）。
    pub folder: MailFolder,
    /// 当前选中的邮件索引（当前文件夹内；None = 未选）。
    pub selected: Option<usize>,
    /// 未读邮件键集合（`MailFolder::mail_key`；初始全部未读）。
    pub unread: BTreeSet<u32>,
    /// 虚拟列表状态（滚动偏移/实现窗口/活动键/`selected_key`；跨重建保留）。
    pub list: VirtualListState<u32>,
    /// 「更多操作」Menu 是否打开（父层持有）。
    pub menu_open: bool,
    /// 事件日志（供 CPU/真实窗口验收读回）。
    pub log: Vec<String>,
}

impl MailState {
    /// 初始状态：收件箱、未选中、全部邮件未读、列表未滚动、无浮层、日志空。
    #[must_use]
    pub fn new() -> Self {
        let mut unread = BTreeSet::new();
        for folder in [MailFolder::Inbox, MailFolder::Sent, MailFolder::Archive] {
            for index in 0..mail_count(folder) {
                unread.insert(folder.mail_key(index));
            }
        }
        Self {
            folder: MailFolder::Inbox,
            selected: None,
            unread,
            list: VirtualListState::new(),
            menu_open: false,
            log: Vec::new(),
        }
    }

    /// 当前文件夹的未读数量（侧栏计数）。
    #[must_use]
    pub fn unread_count(&self, folder: MailFolder) -> usize {
        (0..mail_count(folder))
            .filter(|index| self.unread.contains(&folder.mail_key(*index)))
            .count()
    }

    /// 当前选中邮件的记录（未选为 None）。
    #[must_use]
    pub fn selected_mail(&self) -> Option<MailRecord> {
        self.selected.map(|index| mail_record(self.folder, index))
    }
}

impl Default for MailState {
    fn default() -> Self {
        Self::new()
    }
}

/// 关闭原因 → 稳定日志标签。
fn reason_label(reason: DismissReason) -> &'static str {
    match reason {
        DismissReason::Escape => "escape",
        DismissReason::OutsidePress => "outside-press",
        DismissReason::CloseButton => "close-button",
        _ => "other",
    }
}

/// 页面更新：只改样例状态、经 Toast 宿主投递反馈并记录日志；不执行异步/存储/网络。
///
/// # Panics
///
/// 样例内建 Toast 文案固定且非空；若文案被改成空串，`Toast::validate().expect(...)` 会 panic（开发者错误）。
#[allow(clippy::needless_pass_by_value)] // 与 `ViewHost` 的 update 回调以值传入消息保持一致，便于测试/页面直接调用。
pub fn update(state: &mut MailState, message: MailMsg) {
    match message {
        MailMsg::Folder(folder) => {
            state.folder = folder;
            state.selected = None;
            state.list.set_selected_key(None);
            state.list.scroll_state().scroll_to(Point::new(0.0, 0.0));
            state.log.push(format!("folder:{}", folder.label()));
        }
        MailMsg::Select(index) => {
            if index >= mail_count(state.folder) {
                return;
            }
            state.selected = Some(index);
            let key = state.folder.mail_key(index);
            state.unread.remove(&key);
            state
                .list
                .set_selected_key(Some(u32::try_from(index).unwrap_or(u32::MAX)));
            state.log.push(format!("select:{index}"));
        }
        MailMsg::Reply => {
            let Some(record) = state.selected_mail() else {
                return;
            };
            state.log.push("reply".to_owned());
            let toast = Toast::info(format!("已打开回复：{}", record.subject)).dismissible(false);
            toast.validate().expect("样例回复 Toast 必须通过组件校验");
            toast_host().push(toast);
        }
        MailMsg::MenuOpen(open) => {
            if open {
                state.menu_open = true;
                state.log.push("menu:open".to_owned());
            }
        }
        MailMsg::MenuDismiss(reason) => {
            state.menu_open = false;
            state
                .log
                .push(format!("menu:dismiss:{}", reason_label(reason)));
        }
        MailMsg::MenuSelected(action) => {
            state.menu_open = false;
            let Some(index) = state.selected else {
                return;
            };
            let key = state.folder.mail_key(index);
            state.log.push(format!("menu:{}:{index}", action.label()));
            match action {
                MailAction::MarkUnread => {
                    state.unread.insert(key);
                    let toast = Toast::info("已标为未读").dismissible(false);
                    toast.validate().expect("样例 Toast 必须通过组件校验");
                    toast_host().push(toast);
                }
                MailAction::Archive => {
                    let toast = Toast::success("已归档邮件").dismissible(false);
                    toast.validate().expect("样例 Toast 必须通过组件校验");
                    toast_host().push(toast);
                }
                MailAction::Delete => {
                    let toast = Toast::danger("已删除邮件").dismissible(true);
                    toast.validate().expect("样例 Toast 必须通过组件校验");
                    toast_host().push(toast);
                }
            }
        }
        MailMsg::ToastRemoved(id, reason) => {
            state
                .log
                .push(format!("toast:removed:{}:{}", id.value(), reason));
        }
    }
}

/// 侧栏文件夹行（`ListRow`；选中态与未读数）。
fn folder_row<M: Clone + 'static>(folder: MailFolder, selected: bool, unread: usize) -> ListRow<M> {
    ListRow::new(folder.label())
        .description(format!("未读 {unread}"))
        .selected(selected)
}

/// 样例视图：三栏（文件夹导航 / 虚拟邮件列表 / 阅读栏）+ `ToastHost`。
#[allow(clippy::too_many_lines)] // 三栏薄页面的完整组合（侧栏/虚拟列表/阅读栏/浮层/ToastHost）在一个视图函数内平铺。
pub fn view(state: &MailState) -> Element<MailMsg> {
    let sidebar = Surface::raised()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_3)
        .child(
            VStack::<MailMsg>::new()
                .gap(tokens::SPACE_2)
                .child(Text::title("邮箱"))
                .child(
                    folder_row::<MailMsg>(
                        MailFolder::Inbox,
                        state.folder == MailFolder::Inbox,
                        state.unread_count(MailFolder::Inbox),
                    )
                    .on_press(MailMsg::Folder(MailFolder::Inbox)),
                )
                .child(
                    folder_row::<MailMsg>(
                        MailFolder::Sent,
                        state.folder == MailFolder::Sent,
                        state.unread_count(MailFolder::Sent),
                    )
                    .on_press(MailMsg::Folder(MailFolder::Sent)),
                )
                .child(
                    folder_row::<MailMsg>(
                        MailFolder::Archive,
                        state.folder == MailFolder::Archive,
                        state.unread_count(MailFolder::Archive),
                    )
                    .on_press(MailMsg::Folder(MailFolder::Archive)),
                ),
        );

    let folder = state.folder;
    let selected = state.selected;
    let unread = state.unread.clone();
    let list_state = state.list.clone();
    let list = VirtualList::<u32, MailMsg>::new(mail_count(folder), move |index| {
        u32::try_from(index).unwrap_or(u32::MAX)
    })
    .item(move |index| {
        let record = mail_record(folder, index);
        let is_unread = unread.contains(&folder.mail_key(index));
        let mut row = ListRow::new(record.subject)
            .description(format!("{} · {}", record.sender, record.preview))
            .meta(record.time)
            .selected(selected == Some(index))
            .fixed_height(tokens::SPACE_10)
            .on_press(MailMsg::Select(index));
        if is_unread {
            row = row.trailing(Badge::accent("未读"));
        }
        row.into()
    })
    .state(list_state)
    .selected_key(selected.map(|index| u32::try_from(index).unwrap_or(u32::MAX)))
    .item_height(VirtualItemHeight::Estimated(tokens::SPACE_10))
    .overscan(4)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE));

    let list_pane = Surface::raised()
        .width(SizeRule::fill(FillWeight::TWO))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_2)
        .child(list);

    let reader_body: Element<MailMsg> = if let Some(record) = state.selected_mail() {
        let index = state.selected.unwrap_or_default();
        let is_unread = state.unread.contains(&state.folder.mail_key(index));
        let more_trigger = Button::secondary("更多操作").on_press(MailMsg::MenuOpen(true));
        let more_menu = Menu::<MailAction, MailMsg>::new(more_trigger)
            .open(state.menu_open)
            .items([
                MenuEntry::item(MenuItem::new(MailAction::MarkUnread, "标为未读")),
                MenuEntry::item(MenuItem::new(MailAction::Archive, "归档")),
                MenuEntry::separator(),
                MenuEntry::item(MenuItem::new(MailAction::Delete, "删除")),
            ])
            .placement(OverlayPlacement::new(
                OverlaySide::Bottom,
                OverlayAlign::End,
            ))
            .on_select(MailMsg::MenuSelected)
            .on_open_change(MailMsg::MenuOpen)
            .on_dismiss(MailMsg::MenuDismiss);
        let mut header = HStack::<MailMsg>::new()
            .gap(tokens::SPACE_2)
            .align(gelv_components::CrossAxis::Center)
            .child(Text::title(record.subject));
        if is_unread {
            header = header.child(Badge::accent("未读"));
        }
        VStack::<MailMsg>::new()
            .gap(tokens::SPACE_3)
            .child(header)
            .child(Text::body(format!("发件人：{}", record.sender)).tone(TextTone::Secondary))
            .child(Text::caption(record.time).tone(TextTone::Secondary))
            .child(Divider::horizontal().decorative(true))
            .child(Text::body(record.body))
            .child(
                HStack::<MailMsg>::new()
                    .gap(tokens::SPACE_2)
                    .child(Button::secondary("回复").on_press(MailMsg::Reply))
                    .child(more_menu),
            )
            .into()
    } else {
        VStack::<MailMsg>::new()
            .gap(tokens::SPACE_2)
            .child(Text::body("从中间列表选择一封邮件"))
            .child(
                Text::caption("方向键移动活动项；Enter/Space 打开当前邮件")
                    .tone(TextTone::Secondary),
            )
            .into()
    };
    let reader = Surface::raised()
        .width(SizeRule::fill(FillWeight::THREE))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_4)
        .child(reader_body);

    Surface::flat()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_5)
        .child(
            VStack::<MailMsg>::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .gap(tokens::SPACE_3)
                .child(
                    HStack::<MailMsg>::new()
                        .width(SizeRule::fill(FillWeight::ONE))
                        .height(SizeRule::fill(FillWeight::ONE))
                        .gap(tokens::SPACE_4)
                        .child(sidebar)
                        .child(list_pane)
                        .child(reader),
                )
                .child(ToastHost::new(toast_host()).on_remove(MailMsg::ToastRemoved)),
        )
        .into()
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// CPU 状态机：10k 收件箱初始集合与未读键唯一、末项选择/越界忽略、文件夹切换重置、选择标已读、
    /// 回复与菜单动作日志、未读重标、关闭协议、各状态视图静态校验（不启动 GPUI）与 `ToastRemoved` 日志。
    #[allow(clippy::too_many_lines)] // CPU 状态机覆盖全部消息分支，保持单测可读顺序。
    #[test]
    fn mail_state_machine_folders_selection_actions_and_views_validate() {
        reset_toasts();
        let mut state = MailState::new();
        assert_eq!(state.folder, MailFolder::Inbox);
        assert_eq!(state.selected, None);
        assert_eq!(mail_count(MailFolder::Inbox), 10_000);
        assert_eq!(mail_count(MailFolder::Sent), 12);
        assert_eq!(mail_count(MailFolder::Archive), 24);
        assert_eq!(state.unread_count(MailFolder::Inbox), 10_000);
        assert_eq!(state.unread_count(MailFolder::Sent), 12);
        assert_eq!(state.unread_count(MailFolder::Archive), 24);
        assert!(state.log.is_empty(), "初始不应有日志：{:?}", state.log);
        // 10k 收件箱下未读键必须跨文件夹唯一：收件箱索引 1,000 曾与旧已发送基址碰撞。
        assert_eq!(state.unread.len(), 10_000 + 12 + 24, "未读键总数");
        assert_ne!(
            MailFolder::Inbox.mail_key(1_000),
            MailFolder::Sent.mail_key(0),
            "收件箱第 1,000 封与已发送第 0 封未读键不碰撞"
        );
        assert_ne!(
            MailFolder::Inbox.mail_key(2_000),
            MailFolder::Archive.mail_key(0),
            "收件箱第 2,000 封与归档第 0 封未读键不碰撞"
        );
        // 主题在文件夹内唯一（虚拟列表稳定身份/语义名称）。
        let subjects: BTreeSet<String> = (0..mail_count(MailFolder::Inbox))
            .map(|index| mail_record(MailFolder::Inbox, index).subject)
            .collect();
        assert_eq!(subjects.len(), 10_000, "收件箱 10,000 封主题互不重复");
        assert!(view(&state).validate().is_ok(), "初始视图静态校验");
        assert!(state.selected_mail().is_none());

        // 收件箱末项：选中索引 9,999 标已读并同步 selected_key；越界索引 10,000 忽略。
        update(&mut state, MailMsg::Select(9_999));
        assert_eq!(state.selected, Some(9_999));
        assert_eq!(state.unread_count(MailFolder::Inbox), 9_999);
        assert_eq!(state.list.selected_key(), Some(9_999));
        assert_eq!(
            state.selected_mail().map(|record| record.subject),
            Some(mail_record(MailFolder::Inbox, 9_999).subject)
        );
        assert_eq!(state.log.last().map(String::as_str), Some("select:9999"));
        assert!(view(&state).validate().is_ok(), "选中末项视图静态校验");
        let log_len = state.log.len();
        update(&mut state, MailMsg::Select(10_000));
        assert_eq!(state.selected, Some(9_999), "越界选择不改状态");
        assert_eq!(state.log.len(), log_len, "越界选择不记日志");

        // 文件夹切换：重置选中/活动键/滚动到顶部并记录日志。
        state.list.scroll_state().scroll_to(Point::new(0.0, 30.0));
        update(&mut state, MailMsg::Folder(MailFolder::Archive));
        assert_eq!(state.folder, MailFolder::Archive);
        assert_eq!(state.selected, None);
        assert_eq!(state.list.selected_key(), None);
        assert!(state.list.scroll_state().offset().y.abs() < 0.001);
        assert_eq!(state.log.last().map(String::as_str), Some("folder:归档"));
        assert!(view(&state).validate().is_ok());

        // 选择：标记已读、selected_key 同步、阅读栏记录；越界选择忽略（归档 24 封）。
        update(&mut state, MailMsg::Select(0));
        assert_eq!(state.selected, Some(0));
        assert_eq!(state.unread_count(MailFolder::Archive), 23);
        assert_eq!(state.list.selected_key(), Some(0));
        assert_eq!(state.log.last().map(String::as_str), Some("select:0"));
        assert_eq!(
            state.selected_mail().map(|record| record.subject),
            Some(mail_record(MailFolder::Archive, 0).subject)
        );
        let log_len = state.log.len();
        update(&mut state, MailMsg::Select(999));
        assert_eq!(state.selected, Some(0), "越界选择不改状态");
        assert_eq!(state.log.len(), log_len, "越界选择不记日志");
        assert!(view(&state).validate().is_ok());

        // 回复：仅选中时记录并投递 Toast；视图仍合法。
        update(&mut state, MailMsg::Reply);
        assert_eq!(state.log.last().map(String::as_str), Some("reply"));
        assert!(view(&state).validate().is_ok());

        // 菜单：打开 → 标为未读（重新入未读集合）→ 关闭协议 Escape → 打开 → 归档/删除日志。
        update(&mut state, MailMsg::MenuOpen(true));
        assert!(state.menu_open);
        assert_eq!(state.log.last().map(String::as_str), Some("menu:open"));
        assert!(view(&state).validate().is_ok(), "菜单打开态视图合法");
        update(&mut state, MailMsg::MenuSelected(MailAction::MarkUnread));
        assert!(!state.menu_open, "选择后父层关闭菜单");
        assert_eq!(state.unread_count(MailFolder::Archive), 24, "标为未读");
        assert_eq!(
            state.log.last().map(String::as_str),
            Some("menu:mark-unread:0")
        );
        update(&mut state, MailMsg::MenuOpen(true));
        update(&mut state, MailMsg::MenuDismiss(DismissReason::Escape));
        assert!(!state.menu_open);
        assert_eq!(
            state.log.last().map(String::as_str),
            Some("menu:dismiss:escape")
        );
        update(&mut state, MailMsg::MenuSelected(MailAction::Archive));
        assert_eq!(state.log.last().map(String::as_str), Some("menu:archive:0"));
        update(&mut state, MailMsg::MenuSelected(MailAction::Delete));
        assert_eq!(state.log.last().map(String::as_str), Some("menu:delete:0"));

        // 未选中时菜单动作忽略（无选中项）。
        update(&mut state, MailMsg::Folder(MailFolder::Inbox));
        let log_len = state.log.len();
        update(&mut state, MailMsg::MenuSelected(MailAction::Delete));
        assert_eq!(state.log.len(), log_len, "未选中时动作忽略");
        update(&mut state, MailMsg::Reply);
        assert_eq!(state.log.len(), log_len, "未选中时回复忽略");
        // 各文件夹视图静态校验（含已发送/收件箱）。
        for folder in [MailFolder::Inbox, MailFolder::Sent, MailFolder::Archive] {
            update(&mut state, MailMsg::Folder(folder));
            assert!(view(&state).validate().is_ok(), "{folder:?} 视图校验");
        }
        // ToastRemoved 日志格式。
        let id = ToastId::new(7);
        update(
            &mut state,
            MailMsg::ToastRemoved(id, ToastEndReason::Dismissed),
        );
        assert!(
            state
                .log
                .last()
                .is_some_and(|line| line.starts_with("toast:removed:7:")),
            "ToastRemoved 日志：{:?}",
            state.log.last()
        );
    }
}
