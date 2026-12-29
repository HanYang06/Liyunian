//! `component_api_samples` 的 `samples` 部分（原文件机械拆分，纯移动）。

// ---------------------------------------------------------------------------
// 契约 `6 五段样例的可编译落地（2026-12-27 API 审计）：按当前实际公开 API 原样编译。
// 与契约记录的文字差异（已写入 docs/notes/2026-12-26/2026-12-26-component-api-contract.md `12 与
// docs/notes/2026-12-27/2026-12-27-api-audit.md）：`SizeRule::fill` 的参数是 `FillWeight`（`FillWeight::ONE`）
// 而不是裸整数；其余调用形状与契约一致。每段只构造视图并调用 `Element::validate()`，不开窗口。
// ---------------------------------------------------------------------------

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_mail_list {
    use std::sync::Arc;

    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Element, Icon, IconButton, ListRow, SizeRule, Surface, TextTone, VirtualItemHeight,
        VirtualList, VirtualListState, tokens,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct MailId(u64);

    struct Mail {
        id: MailId,
        subject: String,
        snippet: String,
        time: String,
        flagged: bool,
    }

    #[derive(Clone)]
    enum Msg {
        Open(MailId),
        More(MailId),
    }

    struct MailListState {
        mails: Arc<[Mail]>,
        selected: Option<MailId>,
        list: VirtualListState<MailId>,
    }

    /// 邮件列表：虚拟列表 + 业务行（ListRow 组合）。
    fn mail_list(state: &MailListState) -> Element<Msg> {
        let selected = state.selected;
        let keys = state.mails.clone();
        let items = state.mails.clone();
        Surface::flat()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                VirtualList::new(state.mails.len(), move |index| keys[index].id)
                    .state(state.list.clone())
                    .item_height(VirtualItemHeight::fixed(tokens::SPACE_9))
                    .overscan(4)
                    .selected_key(selected)
                    .item(move |index| {
                        let mail = &items[index];
                        let row = ListRow::new(mail.subject.clone())
                            .description(mail.snippet.clone())
                            .meta(mail.time.clone())
                            .trailing(
                                IconButton::new(Icon::MoreHorizontal, "更多操作")
                                    .on_press(Msg::More(mail.id)),
                            )
                            .fixed_height(tokens::SPACE_9)
                            .selected(selected == Some(mail.id))
                            .on_press(Msg::Open(mail.id));
                        let row = if mail.flagged {
                            row.leading(
                                Icon::new(Icon::Warning)
                                    .tone(TextTone::Danger)
                                    .accessible_name("已标记"),
                            )
                        } else {
                            row
                        };
                        row.into()
                    }),
            )
            .into()
    }

    #[test]
    fn mail_list_sample_compiles_and_validates() {
        let state = MailListState {
            mails: Arc::from(vec![Mail {
                id: MailId(1),
                subject: "项目周报".to_owned(),
                snippet: "本周完成三栏工作台与虚拟列表。".to_owned(),
                time: "09:30".to_owned(),
                flagged: false,
            }]),
            selected: Some(MailId(1)),
            list: VirtualListState::new(),
        };
        mail_list(&state)
            .validate()
            .expect("邮件列表样例必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_compose_form {
    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Button, Element, HStack, SizeRule, Spacer, Surface, Text, TextArea, TextAreaHeight,
        TextField, TextInputState, TextTone, VStack, tokens,
    };

    #[derive(Clone)]
    enum Msg {
        DraftChanged,
        Send,
        Cancel,
    }

    struct ComposeState {
        to: TextInputState,
        subject: TextInputState,
        body: TextInputState,
        to_error: Option<String>,
        subject_error: Option<String>,
        sending: bool,
    }

    impl ComposeState {
        fn can_send(&self) -> bool {
            !self.sending
                && self.to_error.is_none()
                && self.subject_error.is_none()
                && !self.to.text().trim().is_empty()
        }
    }

    /// 写邮件表单：字段框架 + 字数 + 发送/取消操作区。
    fn compose_form(state: &ComposeState) -> Element<Msg> {
        let body_chars = state.body.text().chars().count();
        Surface::raised()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(FillWeight::ONE))
            .child(
                VStack::new()
                    .gap(tokens::SPACE_4)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .child(Text::title("写邮件"))
                    .child(
                        TextField::new("收件人", state.to.clone())
                            .description("多个地址用逗号分隔")
                            .error(state.to_error.clone())
                            .required(true)
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged)
                            .on_submit(Msg::Send),
                    )
                    .child(
                        TextField::new("主题", state.subject.clone())
                            .error(state.subject_error.clone())
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged),
                    )
                    .child(
                        TextArea::new("正文", state.body.clone())
                            .height(TextAreaHeight::auto_grow(6, 14))
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged),
                    )
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_2)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .child(Text::caption(format!("{body_chars} 字")).tone(TextTone::Muted))
                            .child(Spacer::new())
                            .child(
                                Button::secondary("取消")
                                    .disabled(state.sending)
                                    .on_press(Msg::Cancel),
                            )
                            .child(
                                Button::primary("发送")
                                    .disabled(!state.can_send())
                                    .loading(state.sending)
                                    .on_press(Msg::Send),
                            ),
                    ),
            )
            .into()
    }

    #[test]
    fn compose_form_sample_compiles_and_validates() {
        let state = ComposeState {
            to: TextInputState::single_line(),
            subject: TextInputState::single_line(),
            body: TextInputState::multiline(),
            to_error: None,
            subject_error: Some("主题不能为空".to_owned()),
            sending: false,
        };
        state.to.set_text("friend@example.com");
        compose_form(&state)
            .validate()
            .expect("写邮件样例必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_delete_dialog {
    use gelv_components::{
        Button, Dialog, DialogSize, DismissReason, Element, HStack, Text, tokens,
    };

    #[derive(Clone)]
    #[allow(clippy::enum_variant_names)] // 四个变体都以 Delete 结尾，直接对应删除确认流程的四类回调消息。
    enum Msg {
        RequestDelete,
        CancelDelete,
        ConfirmDelete,
        DismissDelete(DismissReason),
    }

    struct MailScreenState {
        confirm_open: bool,
        deleting: bool,
    }

    /// 邮件阅读区操作条：触发按钮；点它把 confirm_open 置为 true。
    fn reader_actions() -> Element<Msg> {
        HStack::new()
            .gap(tokens::SPACE_2)
            .child(Button::danger("删除").on_press(Msg::RequestDelete))
            .into()
    }

    /// 删除确认框：危险动作放最后，初始焦点落在第一个可交互项（取消）。
    fn delete_confirm(state: &MailScreenState) -> Element<Msg> {
        Dialog::new("删除这封邮件？")
            .open(state.confirm_open)
            .size(DialogSize::Sm)
            .dismiss_on_outside_press(false)
            .body(Text::body("删除后无法恢复。"))
            .actions([
                Button::secondary("取消").on_press(Msg::CancelDelete),
                Button::danger("删除")
                    .loading(state.deleting)
                    .disabled(state.deleting)
                    .on_press(Msg::ConfirmDelete),
            ])
            .on_dismiss(Msg::DismissDelete)
            .into()
    }

    #[test]
    fn delete_dialog_sample_compiles_and_validates() {
        let state = MailScreenState {
            confirm_open: true,
            deleting: false,
        };
        reader_actions()
            .validate()
            .expect("触发按钮必须通过组件校验");
        delete_confirm(&state)
            .validate()
            .expect("删除确认框必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_workbench {
    use std::sync::Arc;

    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Adaptive, Element, ListRow, ScrollArea, ScrollAxis, ScrollState, SizeRule, SplitDirection,
        SplitPane, SplitRatio, SplitState, Surface, TabItem, Tabs, Text, TextTone, VStack,
        VirtualItemHeight, VirtualList, VirtualListState, tokens,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct MailId(u64);

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Folder {
        Inbox,
        Drafts,
        Sent,
    }

    impl Folder {
        fn label(self) -> &'static str {
            match self {
                Folder::Inbox => "收件箱",
                Folder::Drafts => "草稿",
                Folder::Sent => "已发送",
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Pane {
        List,
        Detail,
    }

    struct Mail {
        id: MailId,
        subject: String,
        snippet: String,
        time: String,
        body: String,
    }

    #[derive(Clone)]
    enum Msg {
        OpenFolder(Folder),
        OpenMail(MailId),
        PaneChanged(Pane),
        SplitResized,
    }

    struct WorkbenchState {
        folder: Folder,
        mails: Arc<[Mail]>,
        selected: Option<MailId>,
        pane: Pane,
        sidebar_scroll: ScrollState,
        list_scroll: VirtualListState<MailId>,
        detail_scroll: ScrollState,
        outer_split: SplitState,
        inner_split: SplitState,
    }

    fn sidebar(state: &WorkbenchState) -> Element<Msg> {
        let folder = state.folder;
        let folders = [Folder::Inbox, Folder::Drafts, Folder::Sent];
        Surface::flat()
            .padding(tokens::SPACE_2)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                ScrollArea::new(state.sidebar_scroll.clone())
                    .axis(ScrollAxis::Vertical)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(
                        VStack::new()
                            .gap(tokens::SPACE_1)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .children(folders.into_iter().map(move |candidate| {
                                ListRow::new(candidate.label())
                                    .selected(folder == candidate)
                                    .on_press(Msg::OpenFolder(candidate))
                            })),
                    ),
            )
            .into()
    }

    fn mail_list(state: &WorkbenchState) -> Element<Msg> {
        let selected = state.selected;
        let keys = state.mails.clone();
        let items = state.mails.clone();
        Surface::flat()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                VirtualList::new(state.mails.len(), move |index| keys[index].id)
                    .state(state.list_scroll.clone())
                    .item_height(VirtualItemHeight::fixed(tokens::SPACE_9))
                    .selected_key(selected)
                    .item(move |index| {
                        let mail = &items[index];
                        ListRow::new(mail.subject.clone())
                            .description(mail.snippet.clone())
                            .meta(mail.time.clone())
                            .fixed_height(tokens::SPACE_9)
                            .selected(selected == Some(mail.id))
                            .on_press(Msg::OpenMail(mail.id))
                            .into()
                    }),
            )
            .into()
    }

    fn reading_pane(state: &WorkbenchState) -> Element<Msg> {
        let content: Element<Msg> = match state
            .selected
            .and_then(|id| state.mails.iter().find(|mail| mail.id == id))
        {
            Some(mail) => VStack::new()
                .gap(tokens::SPACE_3)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(Text::title(mail.subject.clone()))
                .child(Text::caption(mail.time.clone()).tone(TextTone::Muted))
                .child(Text::body(mail.body.clone()))
                .into(),
            None => VStack::new()
                .gap(tokens::SPACE_3)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(Text::body("选择一封邮件开始阅读。"))
                .into(),
        };
        Surface::flat()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                ScrollArea::new(state.detail_scroll.clone())
                    .axis(ScrollAxis::Vertical)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(content),
            )
            .into()
    }

    fn plan_compact(state: &WorkbenchState) -> Element<Msg> {
        Tabs::new(
            state.pane,
            [
                TabItem::new(Pane::List, "邮件").panel(mail_list(state)),
                TabItem::new(Pane::Detail, "阅读").panel(reading_pane(state)),
            ],
        )
        .label("工作台面板")
        .on_change(Msg::PaneChanged)
        .into()
    }

    fn plan_two_column(state: &WorkbenchState) -> Element<Msg> {
        SplitPane::new(SplitDirection::Horizontal, state.inner_split.clone())
            .min_first(tokens::SPACE_10)
            .min_second(tokens::SPACE_10)
            .divider_name("调整列表宽度")
            .on_resize(Msg::SplitResized)
            .first(mail_list(state))
            .second(reading_pane(state))
            .into()
    }

    fn plan_three_column(state: &WorkbenchState) -> Element<Msg> {
        SplitPane::new(SplitDirection::Horizontal, state.outer_split.clone())
            .min_first(tokens::SPACE_9)
            .min_second(tokens::SPACE_10)
            .divider_name("调整侧栏宽度")
            .on_resize(Msg::SplitResized)
            .first(sidebar(state))
            .second(
                SplitPane::new(SplitDirection::Horizontal, state.inner_split.clone())
                    .min_first(tokens::SPACE_10)
                    .min_second(tokens::SPACE_10)
                    .divider_name("调整列表宽度")
                    .on_resize(Msg::SplitResized)
                    .first(mail_list(state))
                    .second(reading_pane(state)),
            )
            .into()
    }

    /// 工作台：Expanded 三栏（嵌套 SplitPane）、Medium 两栏、Compact 单栏 Tabs。
    /// 三套方案引用同一组父层句柄，断点切换保留滚动、焦点与选中；Adaptive 只挂载当前方案。
    fn workbench(state: &WorkbenchState) -> Element<Msg> {
        Surface::flat()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                Adaptive::new()
                    .compact(plan_compact(state))
                    .medium(plan_two_column(state))
                    .expanded(plan_three_column(state)),
            )
            .into()
    }

    #[test]
    fn workbench_sample_compiles_and_validates() {
        let state = WorkbenchState {
            folder: Folder::Inbox,
            mails: Arc::from(vec![Mail {
                id: MailId(1),
                subject: "项目周报".to_owned(),
                snippet: "本周进展".to_owned(),
                time: "09:30".to_owned(),
                body: "正文……".to_owned(),
            }]),
            selected: Some(MailId(1)),
            pane: Pane::List,
            sidebar_scroll: ScrollState::new(),
            list_scroll: VirtualListState::new(),
            detail_scroll: ScrollState::new(),
            outer_split: SplitState::new(SplitRatio::percent(20)),
            inner_split: SplitState::new(SplitRatio::HALF),
        };
        workbench(&state)
            .validate()
            .expect("工作台样例必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_settings {
    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Button, Checkbox, Element, HStack, Select, SelectOption, SizeRule, Spacer, Surface, Switch,
        Text, TextTone, VStack, tokens,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Digest {
        Immediately,
        Daily,
        Weekly,
    }

    #[derive(Clone)]
    enum Msg {
        NotificationsChanged(bool),
        SoundChanged(bool),
        AutoReplyChanged(bool),
        DigestChanged(Digest),
        DigestOpenChanged(bool),
        Save,
        Reset,
    }

    #[allow(clippy::struct_excessive_bools)] // 设置页的独立开关/保存标记都是父层受控状态，逐项具名更清楚。
    struct SettingsState {
        notifications: bool,
        sound: bool,
        auto_reply: bool,
        digest: Digest,
        digest_open: bool,
        saving: bool,
    }

    /// 设置页：所有控件都是父层受控状态，事件带出“下一次的值”。
    fn settings(state: &SettingsState) -> Element<Msg> {
        Surface::raised()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(FillWeight::ONE))
            .child(
                VStack::new()
                    .gap(tokens::SPACE_4)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .child(Text::title("通知设置"))
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_3)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .child(
                                Switch::new("新邮件通知")
                                    .checked(state.notifications)
                                    .on_change(Msg::NotificationsChanged),
                            )
                            .child(Spacer::new())
                            .child(
                                Text::caption(if state.notifications {
                                    "已开启"
                                } else {
                                    "已关闭"
                                })
                                .tone(TextTone::Muted),
                            ),
                    )
                    .child(
                        Checkbox::new("播放提示音")
                            .checked(state.sound)
                            .disabled(state.saving)
                            .on_change(Msg::SoundChanged),
                    )
                    .child(
                        Checkbox::new("自动回复")
                            .checked(state.auto_reply)
                            .disabled(state.saving)
                            .on_change(Msg::AutoReplyChanged),
                    )
                    .child(
                        Select::new(
                            "摘要频率",
                            Some(state.digest),
                            [
                                SelectOption::new(Digest::Immediately, "立即发送"),
                                SelectOption::new(Digest::Daily, "每日汇总"),
                                SelectOption::new(Digest::Weekly, "每周汇总"),
                            ],
                        )
                        .open(state.digest_open)
                        .disabled(state.saving)
                        .on_change(Msg::DigestChanged)
                        .on_open_change(Msg::DigestOpenChanged),
                    )
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_2)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .child(Spacer::new())
                            .child(
                                Button::secondary("恢复默认")
                                    .disabled(state.saving)
                                    .on_press(Msg::Reset),
                            )
                            .child(
                                Button::primary("保存")
                                    .disabled(state.saving)
                                    .loading(state.saving)
                                    .on_press(Msg::Save),
                            ),
                    ),
            )
            .into()
    }

    #[test]
    fn settings_sample_compiles_and_validates() {
        let state = SettingsState {
            notifications: true,
            sound: false,
            auto_reply: true,
            digest: Digest::Daily,
            digest_open: false,
            saving: false,
        };
        settings(&state)
            .validate()
            .expect("设置页样例必须通过组件校验");
    }
}
