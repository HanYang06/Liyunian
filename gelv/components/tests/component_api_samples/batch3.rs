//! `component_api_samples` 的 `batch3` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 批 3 标签 key：与页面 `Msg` 分开的组件键枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Pane {
    List,
    Detail,
    Activity,
}

/// 批 3 组织与集合样例：ListRow 全槽位 + on_press、Tabs/TabItem/panel、重导出的 ScrollArea 与 SplitPane。
fn batch3_view(selected: Pane, disabled: bool) -> Element<Msg> {
    let rows = VStack::<Msg>::new()
        .gap(tokens::SPACE_1)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            ListRow::new("季度总结")
                .leading(Icon::new(Icon::Info).tone(TextTone::Secondary))
                .description("摘要文本")
                .meta("10:30")
                .trailing(IconButton::new(Icon::MoreHorizontal, "更多操作").on_press(Msg::Compose))
                .selected(true)
                .disabled(disabled)
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Send),
        )
        .child(
            ListRow::new("无动作静态行")
                .description("仅展示，不显示可按压反馈")
                .leading(Icon::new(Icon::Check))
                .selected(false),
        )
        .child(
            ListRow::new("带元信息的静态行")
                .meta("昨天")
                .description("长文本会在单行省略")
                .fixed_height(tokens::SPACE_8),
        );
    let tabs = Tabs::new(
        selected,
        vec![
            TabItem::new(Pane::List, "邮件")
                .icon(Icon::Info)
                .panel(Text::body("邮件列表面板")),
            TabItem::new(Pane::Detail, "阅读").panel(Text::body("阅读面板")),
            TabItem::new(Pane::Activity, "活动")
                .icon(Icon::Warning)
                .disabled(true)
                .panel(Text::body("活动面板")),
        ],
    )
    .label("工作区视图")
    .size(ControlSize::Md)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fixed(tokens::SPACE_10))
    .on_change(|_pane| Msg::Compose);
    let scroll = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Auto)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .on_scroll(Msg::Send)
        .child(rows);
    let split = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(scroll)
    .second(tabs)
    .draggable(true)
    .on_resize(Msg::Compose)
    .on_reset(Msg::Send);
    VStack::<Msg>::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(split)
        .into()
}

#[test]
fn batch3_samples_compile_and_validate() {
    for selected in [Pane::List, Pane::Detail, Pane::Activity] {
        let view: Element<Msg> = batch3_view(selected, false);
        view.validate().expect("批 3 样例必须通过静态校验");
        let disabled: Element<Msg> = batch3_view(selected, true);
        disabled.validate().expect("disabled 行合法");
    }
    // 重导出的是 gelv_ui 同一批类型：与 gelv_ui 路径可互相赋值（同一类型，不是第二套壳）。
    let state: ScrollState = gelv_ui::ScrollState::new();
    let scroll: ScrollArea<Msg> = ScrollArea::new(state.clone());
    let _: gelv_ui::ScrollArea<Msg> = scroll;
    let _: ScrollAxis = gelv_ui::ScrollAxis::Vertical;
    let _: ScrollBarVisibility = gelv_ui::ScrollBarVisibility::Auto;
    let _: ScrollAlign = gelv_ui::ScrollAlign::Start;
    let split_state: SplitState = gelv_ui::SplitState::new(SplitRatio::HALF);
    let split: SplitPane<Msg> = SplitPane::new(SplitDirection::Horizontal, split_state);
    let _: gelv_ui::SplitPane<Msg> = split;
    let _: SplitDirection = gelv_ui::SplitDirection::Horizontal;
    let _: SplitRatio = gelv_ui::SplitRatio::HALF;
    let list: VirtualListState<u32> = VirtualListState::new();
    let _: gelv_ui::VirtualListState<u32> = list.clone();
    let height: VirtualItemHeight = VirtualItemHeight::fixed(tokens::SPACE_9);
    let _: gelv_ui::VirtualItemHeight = height;
    // 虚拟列表状态与 ScrollArea 共用同一份 ScrollState。
    let shared: ScrollArea<Msg> = ScrollArea::new(list.scroll_state());
    let _: Element<Msg> = shared.child(Text::body("共用滚动状态的内容")).into();
}

#[test]
fn batch3_error_table_and_boundaries_are_readable() {
    // ListRow 空标题：静态校验错误（可访问名称来源）。
    let empty_row: Element<()> = ListRow::<()>::new("  ").into();
    let error = empty_row.validate().expect_err("ListRow 空标题必须报错");
    assert_eq!(error.message(), "ListRow 标题不能为空（可访问名称来源）");
    // 空标题即使带 on_press/槽位仍是同一诊断。
    let empty_interactive: Element<()> = ListRow::<()>::new("")
        .leading(Icon::new(Icon::Close))
        .on_press(())
        .into();
    assert_eq!(
        empty_interactive
            .validate()
            .expect_err("空标题仍报错")
            .message(),
        "ListRow 标题不能为空（可访问名称来源）"
    );
    // TabItem 空 label（即使该标签未选中也校验）。
    let empty_label: Element<()> = Tabs::new(
        0_u8,
        [
            TabItem::new(0_u8, "有效").panel(Text::body("面板")),
            TabItem::new(1_u8, "   ").panel(Text::body("未选面板")),
        ],
    )
    .into();
    assert_eq!(
        empty_label
            .validate()
            .expect_err("空 label 必须报错")
            .message(),
        "TabItem 标签不能为空（可访问名称来源）"
    );
    // 空 tabs。
    let empty_tabs: Element<()> = Tabs::<u8, ()>::new(0, Vec::<TabItem<u8, ()>>::new()).into();
    assert_eq!(
        empty_tabs
            .validate()
            .expect_err("空 tabs 必须报错")
            .message(),
        "Tabs 至少需要一个标签"
    );
    // 重复 key。
    let duplicate: Element<()> = Tabs::new(
        1_u8,
        [
            TabItem::new(1_u8, "甲").panel(Text::body("a")),
            TabItem::new(2_u8, "乙").panel(Text::body("b")),
            TabItem::new(1_u8, "丙").panel(Text::body("c")),
        ],
    )
    .into();
    assert_eq!(
        duplicate
            .validate()
            .expect_err("重复 key 必须报错")
            .message(),
        "Tabs 标签 key 重复"
    );
    // selected key 不在标签集合。
    let missing: Element<()> =
        Tabs::new(9_u8, [TabItem::new(1_u8, "甲").panel(Text::body("a"))]).into();
    assert_eq!(
        missing
            .validate()
            .expect_err("selected 不在集合必须报错")
            .message(),
        "Tabs 选中 key 不在标签集合"
    );
    // 选中标签缺少面板：静态错误；未选标签缺面板不影响（该面板不挂载）。
    let no_panel: Element<()> = Tabs::new(1_u8, [TabItem::new(1_u8, "甲")]).into();
    assert_eq!(
        no_panel
            .validate()
            .expect_err("选中标签缺面板必须报错")
            .message(),
        "Tabs 选中标签缺少面板"
    );
    let unselected_no_panel: Element<()> = Tabs::new(
        1_u8,
        [
            TabItem::new(1_u8, "甲").panel(Text::body("a")),
            TabItem::new(2_u8, "乙"),
        ],
    )
    .into();
    unselected_no_panel
        .validate()
        .expect("只有选中标签的面板必需；未选标签可缺面板");
    // 合法边界：无 on_press 静态行、单行省略字段、禁用标签、无 on_change 的 Tabs 都可发布。
    let static_row: Element<()> = ListRow::new("静态行")
        .description("很长的摘要")
        .meta("12:00")
        .selected(true)
        .disabled(true)
        .fixed_height(tokens::SPACE_8)
        .into();
    static_row.validate().expect("静态行合法");
    let tabs_no_callback: Element<()> = Tabs::new(
        0_u8,
        [
            TabItem::new(0_u8, "甲")
                .icon(Icon::Check)
                .panel(Text::body("a")),
            TabItem::new(1_u8, "乙")
                .disabled(true)
                .panel(Text::body("b")),
        ],
    )
    .into();
    tabs_no_callback
        .validate()
        .expect("无 on_change / 禁用标签合法");
    // 布局重导出仍是同一类型：VStack/HStack/Box/Text 可用于组合批 3 组件。
    let nested: Element<()> = VStack::<()>::new()
        .child(ListRow::new("行").on_press(()))
        .child(
            Tabs::new(
                0_u8,
                [TabItem::new(0_u8, "页").panel(HStack::<()>::new().child(Text::body("内容")))],
            )
            .on_change(|_key| ()),
        )
        .into();
    nested.validate().expect("组合样例合法");
}
