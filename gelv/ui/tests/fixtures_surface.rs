//! M4 公开 API 薄样例（纯 CPU，不打开窗口）：用公开 API 构造跨原语组合并调用 validate，
//! 同时把契约错误表的关键项转成公开层断言。真实窗口冒烟见 fixtures_app.rs 与 fixtures_app_layout.rs。

#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::similar_names,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::{Point, Size};
use gelv_ui::image::{ImageFit, ImageFormat, ImageSource, fit_image};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{Live, Role, ToggleState};
use gelv_ui::testing::{self, ViewSession};
use gelv_ui::text_input::{EditCommand, TextInputModel};
use gelv_ui::{
    AccessibleName, Adaptive, Box, Clock, CrossAxis, DismissReason, Element, FocusScope, Grid,
    GridTrack, HStack, Icon, IconSize, InteractionState, MainAxis, ManualClock, MessageSender,
    Modal, OverlayAlign, OverlayPlacement, OverlaySide, Popup, Pressable, RovingActivation,
    RovingAxis, RovingFocus, ScrollAlign, ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState,
    SemanticId, SizeRule, Spacer, SplitDirection, SplitPane, SplitRatio, SplitState, Text,
    TextAlign, TextInput, TextInputState, TextOverflow, TextRole, TextTone, TextWrap,
    ToastEndReason, ToastHost, ToastHostState, ToastId, ToastSpec, Tooltip, VStack, ViewHost,
    VirtualListState, tokens,
};

/// 页面样例状态（仅用于公开构造链与签名引用，不打开窗口）。
#[derive(Clone, Default)]
struct State {
    count: u32,
}

/// 页面样例消息：覆盖交互、滚动、分隔、浮层与 Toast 回调的消息类型。
#[derive(Clone)]
enum Msg {
    Save,
    Undo,
    Scroll,
    Resize,
    Reset,
    Open(bool),
    Dismiss(DismissReason),
    ToastEnded(ToastId, ToastEndReason),
    Changed,
    Submitted,
    Focused,
    Blurred,
}

fn view(state: &State) -> Element<Msg> {
    VStack::new()
        .gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("视图宿主样例"))
        .child(Text::body(format!("计数：{}", state.count)))
        .into()
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Save | Msg::Undo => state.count += 1,
        _ => {}
    }
}

/// 断言静态校验失败且第一条诊断等于契约文本。
fn expect_diag(element: &Element<Msg>, expected: &str) {
    let error = element.validate().expect_err("期望静态校验失败");
    assert_eq!(error.message(), expected);
}

/// 近似比较浮点几何量。
fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "实际 {actual}，期望 {expected}"
    );
}

fn assert_send<T: Send>() {}
fn assert_clone<T: Clone>() {}
fn assert_session_type(_: Option<ViewSession<State, Msg>>) {}

#[test]
fn box_and_text_builders_produce_valid_elements() {
    // Box 组合：背景/边框/圆角/抬升/裁剪/内边距与嵌套子盒（Box::child 只接受 Box）。
    let card: Element<Msg> = Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .background(tokens::BG_SURFACE)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .radius(tokens::RADIUS_5)
        .elevation(tokens::ELEVATION_RAISED)
        .padding(tokens::SPACE_4)
        .clip(true)
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(tokens::BG_SUBTLE)
                .radius(tokens::RADIUS_3)
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_3))
                        .height(SizeRule::fixed(tokens::SPACE_3))
                        .background(tokens::ACCENT_DEFAULT)
                        .radius(tokens::RADIUS_FULL),
                ),
        )
        .into();
    card.validate().expect("Box 组合应通过静态校验");

    // Text 角色构造器：heading/body/caption/title/bodystrong/label/code。
    let texts: Vec<Element<Msg>> = vec![
        Text::heading("标题").into(),
        Text::title("页面标题").into(),
        Text::body("正文").into(),
        Text::bodystrong("强调正文").into(),
        Text::label("字段标签").into(),
        Text::caption("说明文字").into(),
        Text::code("let x = 1;").into(),
    ];
    for element in texts {
        element.validate().expect("Text 角色样例应通过静态校验");
    }

    // Text 语义选项：tone/align/wrap/max_lines/overflow。
    let styled: Element<Msg> = Text::body("一段很长的正文，超出两行时以省略号结尾。")
        .tone(TextTone::Secondary)
        .align(TextAlign::Center)
        .wrap(TextWrap::Word)
        .max_lines(2)
        .overflow(TextOverflow::Ellipsis)
        .into();
    styled.validate().expect("Text 语义选项应通过静态校验");
    let wraps = [TextWrap::NoWrap, TextWrap::Word, TextWrap::Anywhere];
    for wrap in wraps {
        let element: Element<Msg> = Text::caption("换行策略样例")
            .wrap(wrap)
            .tone(TextTone::Muted)
            .align(TextAlign::End)
            .overflow(TextOverflow::Clip)
            .into();
        element.validate().expect("TextWrap 变体应通过静态校验");
    }
}

#[test]
fn layout_primitives_build_valid_trees_and_report_contract_diagnostics() {
    // HStack：gap/justify/align(Baseline)/width/height，子项为 Text、Spacer、Box。
    let toolbar: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_3)
        .justify(MainAxis::SpaceBetween)
        .align(CrossAxis::Baseline)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(Text::label("收件箱"))
        .child(Spacer::new())
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(tokens::ACCENT_DEFAULT)
                .radius(tokens::RADIUS_3),
        )
        .into();
    toolbar.validate().expect("HStack 样例应通过静态校验");

    // VStack：标题 + 说明 + 嵌套 HStack。
    let page: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_4)
        .align(CrossAxis::Center)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("写邮件"))
        .child(Text::caption("多个地址用逗号分隔").tone(TextTone::Muted))
        .child(toolbar)
        .into();
    page.validate().expect("VStack 组合应通过静态校验");

    // Grid：固定列 + 自动列 + 分数列；缺列是静态错误。
    let grid: Element<Msg> = Grid::new()
        .columns([
            GridTrack::fixed(tokens::SPACE_9),
            GridTrack::auto(),
            GridTrack::fraction(2),
        ])
        .column_gap(tokens::SPACE_3)
        .row_gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::caption("名称"))
        .child(Text::caption("状态"))
        .child(Text::caption("操作"))
        .into();
    grid.validate().expect("Grid 样例应通过静态校验");
    let grid_missing: Element<Msg> = Grid::new().into();
    expect_diag(&grid_missing, "Grid 缺少列轨道");
    let grid_empty: Element<Msg> = Grid::new().columns(Vec::<GridTrack>::new()).into();
    expect_diag(&grid_empty, "Grid 缺少列轨道");

    // Adaptive：三个完整方案（Compact/Medium/Expanded）都必填。
    let adaptive: Element<Msg> = Adaptive::new()
        .compact(Text::body("紧凑布局"))
        .medium(Text::body("中等布局"))
        .expanded(Text::body("宽屏布局"))
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .into();
    adaptive.validate().expect("Adaptive 三方案应通过静态校验");
    let adaptive_none: Element<Msg> = Adaptive::new().into();
    expect_diag(&adaptive_none, "Adaptive 缺少 Compact 方案");
    let adaptive_medium: Element<Msg> = Adaptive::new().compact(Text::body("紧凑")).into();
    expect_diag(&adaptive_medium, "Adaptive 缺少 Medium 方案");
    let adaptive_expanded: Element<Msg> = Adaptive::new()
        .compact(Text::body("紧凑"))
        .medium(Text::body("中等"))
        .into();
    expect_diag(&adaptive_expanded, "Adaptive 缺少 Expanded 方案");

    // SplitPane：两窗格 + 共享 SplitState；缺任一窗格是静态错误。
    let split_state = SplitState::new(SplitRatio::percent(30));
    let split: Element<Msg> = SplitPane::new(SplitDirection::Horizontal, split_state.clone())
        .first(Box::new().background(tokens::BG_SURFACE))
        .second(Box::new().background(tokens::BG_SUBTLE))
        .min_first(tokens::SPACE_7)
        .min_second(tokens::SPACE_7)
        .draggable(true)
        .divider_name("调整窗格大小")
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .on_resize(Msg::Resize)
        .on_reset(Msg::Reset)
        .into();
    split.validate().expect("SplitPane 样例应通过静态校验");
    approx(f64::from(split_state.first_fraction()), 0.30);
    split_state.reset();
    approx(f64::from(split_state.first_fraction()), 0.30);
    assert_eq!(SplitRatio::HALF.first_percent(), 50);
    assert_eq!(SplitRatio::percent(0).first_percent(), 1);
    assert_eq!(SplitRatio::percent(100).first_percent(), 99);
    let split_no_second: Element<Msg> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(Box::new())
    .into();
    expect_diag(&split_no_second, "SplitPane 缺少第二窗格");
    let split_no_first: Element<Msg> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .second(Box::new())
    .into();
    expect_diag(&split_no_first, "SplitPane 缺少第一窗格");
    let split_empty: Element<Msg> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .into();
    expect_diag(&split_empty, "SplitPane 缺少第一窗格");

    // Spacer 单独成根也合法。
    let spacer: Element<Msg> = Spacer::new().into();
    spacer.validate().expect("Spacer 应通过静态校验");

    // VStack 的 Baseline 静态诊断（只有 HStack 支持）。
    let vstack_baseline: Element<Msg> = VStack::new()
        .align(CrossAxis::Baseline)
        .child(Text::body("文本"))
        .into();
    expect_diag(
        &vstack_baseline,
        "VStack 不支持基线对齐（只有 HStack 支持）",
    );
}

#[test]
fn scroll_area_and_virtual_list_shapes_work_and_missing_content_is_reported() {
    // ScrollState 公开模型：视口/内容/最大偏移与相对滚动。
    let scroll = ScrollState::new();
    assert_eq!(scroll.axis(), ScrollAxis::Vertical);
    approx(scroll.offset().x, 0.0);
    approx(scroll.offset().y, 0.0);
    scroll.set_metrics(Size::new(100.0, 80.0), Size::new(100.0, 200.0));
    approx(scroll.max_offset().x, 0.0);
    approx(scroll.max_offset().y, 120.0);
    let leftover = scroll.scroll_by(Point::new(0.0, 30.0));
    approx(leftover.y, 0.0);
    approx(scroll.offset().y, 30.0);
    let viewport = scroll.viewport();
    approx(viewport.width, 100.0);
    let content = scroll.content_size();
    approx(content.height, 200.0);
    scroll.set_axis(ScrollAxis::Both);
    assert_eq!(scroll.axis(), ScrollAxis::Both);

    // ScrollArea：共享 ScrollState + 轴/滚动条策略/宽高/on_scroll/内容。
    let area: Element<Msg> = ScrollArea::new(scroll.clone())
        .axis(ScrollAxis::Both)
        .scrollbar(ScrollBarVisibility::Always)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .on_scroll(Msg::Scroll)
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .background(tokens::BG_SURFACE),
        )
        .into();
    area.validate().expect("ScrollArea 样例应通过静态校验");
    let area_missing: Element<Msg> = ScrollArea::<Msg>::new(ScrollState::new()).into();
    expect_diag(&area_missing, "ScrollArea 缺少内容");

    // VirtualListState 公开 API：key 列表、按 key/索引定位与共享滚动句柄。
    let list = VirtualListState::<u32>::new();
    list.set_keys([10_u32, 20, 30]).expect("无重复 key");
    assert_eq!(list.item_count(), 3);
    assert_eq!(list.key_at(1), Some(20));
    assert_eq!(list.index_of(&30), Some(2));
    approx(list.offset().y, 0.0);
    list.set_viewport(Size::new(200.0, 100.0));
    approx(list.viewport().width, 200.0);
    list.set_selected_key(Some(20));
    assert_eq!(list.selected_key(), Some(20));
    list.scroll_to_index(2, ScrollAlign::Start);
    let shared = list.scroll_state();
    assert_eq!(shared.axis(), ScrollAxis::Vertical);
}

#[test]
fn interaction_primitives_and_semantic_attachment_build_valid_elements() {
    // Button 形状：Pressable + Box（指示点）+ Text（标签）+ HStack 排布。
    let button: Element<Msg> = Pressable::<Msg>::new(|state: InteractionState| {
        let dot = if state.pressed() {
            tokens::ACCENT_PRESSED
        } else if state.hovered() {
            tokens::ACCENT_HOVER
        } else {
            tokens::ACCENT_DEFAULT
        };
        let ring = if state.focus_visible() {
            tokens::FOCUS_RING
        } else {
            tokens::BORDER_SUBTLE
        };
        HStack::new()
            .gap(tokens::SPACE_2)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_3))
                    .height(SizeRule::fixed(tokens::SPACE_3))
                    .radius(tokens::RADIUS_FULL)
                    .background(dot)
                    .border(ring, tokens::BORDER_1),
            )
            .child(Text::label("保存").tone(TextTone::OnAccent))
            .into()
    })
    .role(Role::Button)
    .name("保存")
    .description("保存当前更改")
    .disabled(false)
    .loading(false)
    .selected(false)
    .invalid(false)
    .checked(ToggleState::Off)
    .expanded(false)
    .focusable(true)
    .focus_radius(tokens::RADIUS_3)
    .on_press(Msg::Save)
    .on_press_with(|| Msg::Save)
    .semantic_id("save-button")
    .labelled_by("save-label")
    .described_by("save-hint")
    .error_message("save-error")
    .controls("save-panel")
    .into();
    button.validate().expect("Button 形状应通过静态校验");

    // 可切换控件（Switch）：checked/expanded/disabled/loading 父层属性。
    let toggle: Element<Msg> = Pressable::<Msg>::new(|state| {
        let mark = if state.checked() == ToggleState::On {
            "已开启"
        } else {
            "已关闭"
        };
        HStack::new()
            .gap(tokens::SPACE_2)
            .child(Text::label("启用通知"))
            .child(Text::caption(mark).tone(TextTone::Secondary))
            .into()
    })
    .role(Role::Switch)
    .name("启用通知")
    .checked(ToggleState::On)
    .expanded(true)
    .disabled(false)
    .loading(false)
    .on_press_with(|| Msg::Save)
    .into();
    toggle.validate().expect("Switch 形状应通过静态校验");

    // Dialog 形状：Modal + FocusScope（trap + Dialog 角色 + 名称）。
    let cancel: Element<Msg> = Pressable::<Msg>::new(|_| Text::label("取消").into())
        .role(Role::Button)
        .name("取消")
        .on_press(Msg::Dismiss(DismissReason::CloseButton))
        .into();
    let delete: Element<Msg> = button;
    let dialog_body: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_4)
        .child(Text::body("删除后无法恢复。"))
        .child(
            HStack::new()
                .gap(tokens::SPACE_2)
                .child(Spacer::new())
                .child(cancel)
                .child(delete),
        )
        .into();
    let dialog: Element<Msg> = FocusScope::new(
        Modal::new("删除这封邮件？", dialog_body)
            .description("删除后无法恢复。")
            .open(true)
            .show_close_button(true)
            .dismiss_on_escape(true)
            .dismiss_on_outside_press(false)
            .on_open_change(Msg::Open)
            .on_dismiss(Msg::Dismiss),
    )
    .trap(true)
    .role(Role::Dialog)
    .name("删除这封邮件？")
    .semantic_id("delete-dialog")
    .described_by("delete-dialog-description")
    .into();
    dialog
        .validate()
        .expect("Dialog 形状（Modal+FocusScope）应通过静态校验");

    // 单选组形状：FocusScope + RovingFocus + 多个 Pressable 单选按钮。
    let option_a: Element<Msg> = Pressable::<Msg>::new(|_| Text::label("选项 A").into())
        .role(Role::RadioButton)
        .name("选项 A")
        .checked(ToggleState::On)
        .selected(true)
        .on_press(Msg::Save)
        .into();
    let option_b: Element<Msg> = Pressable::<Msg>::new(|_| Text::label("选项 B").into())
        .role(Role::RadioButton)
        .name("选项 B")
        .checked(ToggleState::Off)
        .on_press(Msg::Save)
        .into();
    let radio_group: Element<Msg> = FocusScope::new(
        HStack::new()
            .gap(tokens::SPACE_3)
            .child(option_a)
            .child(option_b),
    )
    .roving(RovingFocus::new(
        RovingAxis::Horizontal,
        RovingActivation::FollowFocus,
    ))
    .role(Role::RadioGroup)
    .name("通知方式")
    .into();
    radio_group
        .validate()
        .expect("RovingFocus 单选组应通过静态校验");

    // Element 语义附着：id/作用域/关系/live。
    let annotated: Element<Msg> = Element::from(
        Box::new()
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_9))
            .background(tokens::BG_SURFACE),
    )
    .semantic_id("save-panel")
    .semantic_scope()
    .labelled_by("save-title")
    .described_by("save-hint")
    .error_message("save-error")
    .controls("save-dialog")
    .semantic_live(Live::Polite);
    annotated
        .validate()
        .expect("Element 语义附着应通过静态校验");

    // SemanticId 公开构造与错误文本。
    let id = SemanticId::new("save-button").expect("合法相对语义 id");
    assert_eq!(id.as_str(), "save-button");
    let empty = SemanticId::new("").expect_err("空语义 id 必须失败");
    assert_eq!(empty.message(), "语义 id 不能为空或仅空白");
    let blank = SemanticId::new("   ").expect_err("空白语义 id 必须失败");
    assert_eq!(blank.message(), "语义 id 不能为空或仅空白");
    let slash = SemanticId::new("save/button").expect_err("含斜杠的语义 id 必须失败");
    assert!(slash.message().contains("相对标识"));
    assert!(slash.message().contains("不得包含 '/'"));
}

#[test]
fn overlay_primitives_build_valid_elements_and_report_contract_diagnostics() {
    // 一个可复用的触发器按钮（Pressable 形状）。
    fn trigger(label: &'static str, message: Msg) -> Element<Msg> {
        let name = label.to_owned();
        Pressable::<Msg>::new(move |_state| {
            HStack::new()
                .gap(tokens::SPACE_2)
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_3))
                        .height(SizeRule::fixed(tokens::SPACE_3))
                        .radius(tokens::RADIUS_FULL)
                        .background(tokens::ACCENT_DEFAULT),
                )
                .child(Text::label(name.clone()).tone(TextTone::OnAccent))
                .into()
        })
        .role(Role::Button)
        .name(label)
        .on_press(message)
        .into()
    }

    // Popup：触发器 + 内容 + 打开状态/位置/焦点/关闭策略/回调。
    let popup: Element<Msg> = Popup::new(trigger("排序", Msg::Open(true)))
        .content(
            VStack::new()
                .gap(tokens::SPACE_2)
                .child(Text::body("按日期排序"))
                .child(Text::body("按标题排序")),
        )
        .open(true)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(true)
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    popup.validate().expect("Popup 样例应通过静态校验");
    let popup_missing: Element<Msg> = Popup::new(trigger("排序", Msg::Open(true))).into();
    expect_diag(&popup_missing, "Popup 缺少内容");

    // Modal：标题 + 内容 + 描述/关闭策略/回调。
    let modal: Element<Msg> = Modal::new(
        "删除这封邮件？",
        VStack::new()
            .gap(tokens::SPACE_3)
            .child(Text::body("删除后无法恢复。"))
            .child(Text::caption("此操作不可撤销。").tone(TextTone::Danger)),
    )
    .description("删除后无法恢复。")
    .open(true)
    .show_close_button(true)
    .dismiss_on_escape(true)
    .dismiss_on_outside_press(false)
    .on_open_change(Msg::Open)
    .on_dismiss(Msg::Dismiss)
    .into();
    modal.validate().expect("Modal 样例应通过静态校验");
    let empty_title: Element<Msg> = Modal::new("", Box::new()).into();
    expect_diag(&empty_title, "Modal 标题不能为空（可访问名称来源）");
    let blank_title: Element<Msg> = Modal::new("   ", Box::new()).into();
    expect_diag(&blank_title, "Modal 标题不能为空（可访问名称来源）");

    // Tooltip：触发器 + 提示文本；空白文本是静态错误。
    let tooltip: Element<Msg> = Tooltip::new(trigger("保存", Msg::Save), "保存当前更改").into();
    tooltip.validate().expect("Tooltip 样例应通过静态校验");
    let tip_empty: Element<Msg> = Tooltip::new(Box::new(), "").into();
    expect_diag(&tip_empty, "Tooltip 提示文本不能为空");
    let tip_blank: Element<Msg> = Tooltip::new(Box::new(), "   ").into();
    expect_diag(&tip_blank, "Tooltip 提示文本不能为空");

    // Toast：ToastSpec 四种语气 + 动作 + 可关闭；ToastHostState 投递与 ToastHost 挂载点。
    let toasts = ToastHostState::<Msg>::new();
    toasts.push(
        ToastSpec::success("已保存")
            .action("撤销", Msg::Undo)
            .dismissible(true),
    );
    toasts.push(ToastSpec::info("正在同步"));
    toasts.push(ToastSpec::warning("网络较慢"));
    toasts.push(ToastSpec::danger("保存失败"));
    toasts.clear();
    toasts.push(
        ToastSpec::success("已保存")
            .action("撤销", Msg::Undo)
            .dismissible(true),
    );
    let host: Element<Msg> = ToastHost::new(toasts).on_remove(Msg::ToastEnded).into();
    host.validate().expect("ToastHost 样例应通过静态校验");
    let page_with_toasts: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_3)
        .child(Text::body("页面内容"))
        .child(ToastHost::new(ToastHostState::<Msg>::new()))
        .into();
    page_with_toasts
        .validate()
        .expect("ToastHost 与页面内容组合应通过静态校验");
}

#[test]
fn image_resource_and_text_input_model_shapes_work_through_public_api() {
    // ImageFormat 按内容识别 PNG/JPEG/WebP/GIF/SVG；未知内容返回 None。
    let png_bytes: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    assert_eq!(ImageFormat::detect(&png_bytes), Some(ImageFormat::Png));
    assert_eq!(
        ImageFormat::detect(&[0xFF, 0xD8, 0xFF, 0xE0]),
        Some(ImageFormat::Jpeg)
    );
    assert_eq!(
        ImageFormat::detect(b"GIF89a\x01\x00\x01\x00"),
        Some(ImageFormat::Gif)
    );
    assert_eq!(
        ImageFormat::detect(b"RIFF\x10\x00\x00\x00WEBPVP8 "),
        Some(ImageFormat::WebP)
    );
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"><rect width=\"8\" height=\"8\" fill=\"#f00\"/></svg>";
    assert_eq!(ImageFormat::detect(svg), Some(ImageFormat::Svg));
    assert_eq!(ImageFormat::detect(b"not an image"), None);

    // ImageSource：稳定 id/version、逻辑尺寸、多密度变体；空 id 是错误。
    let source = ImageSource::from_bytes("logo", 1, png_bytes.clone()).expect("合法来源 id");
    assert_eq!(source.id(), "logo");
    assert_eq!(source.version(), 1);
    assert!(source.logical_size().is_none());
    let sized = source
        .clone()
        .with_logical_size(Size::new(64.0, 32.0))
        .expect("合法逻辑尺寸");
    let logical = sized.logical_size().expect("已设置逻辑尺寸");
    approx(logical.width, 64.0);
    approx(logical.height, 32.0);
    let variant = source
        .clone()
        .with_variant(2.0, png_bytes.clone())
        .expect("合法密度变体");
    let densities = variant.density_variants();
    assert!(
        densities
            .iter()
            .any(|density| (*density - 1.0).abs() < 1e-6)
    );
    assert!(
        densities
            .iter()
            .any(|density| (*density - 2.0).abs() < 1e-6)
    );
    let empty_id = ImageSource::from_bytes("", 1, png_bytes).expect_err("空来源 id 必须失败");
    assert_eq!(empty_id.message(), "ImageSource 的 id 不得为空或全空白");

    // fit_image：Cover / Contain / Original 与非法尺寸错误。
    let box_size = Size::new(100.0, 50.0);
    let intrinsic = Size::new(10.0, 10.0);
    let contain = fit_image(ImageFit::Contain, box_size, intrinsic).expect("Contain 有效");
    approx(contain.origin.x, 25.0);
    approx(contain.origin.y, 0.0);
    approx(contain.size.width, 50.0);
    approx(contain.size.height, 50.0);
    let cover = fit_image(ImageFit::Cover, box_size, intrinsic).expect("Cover 有效");
    approx(cover.origin.x, 0.0);
    approx(cover.origin.y, -25.0);
    approx(cover.size.width, 100.0);
    approx(cover.size.height, 100.0);
    let original =
        fit_image(ImageFit::Original, Size::new(100.0, 100.0), intrinsic).expect("Original 有效");
    approx(original.origin.x, 45.0);
    approx(original.size.width, 10.0);
    let bad_fit = fit_image(ImageFit::Cover, Size::new(0.0, 50.0), intrinsic)
        .expect_err("零尺寸盒子必须失败");
    assert!(bad_fit.message().contains("宽高必须是有限正数"));

    // 文本输入内核（TextInputModel）；TextInputState/TextInput 公开原语样例见下一个测试。
    let mut single = TextInputModel::single_line();
    let _ = single.apply(EditCommand::InsertText("你好".to_owned()), Duration::ZERO);
    assert_eq!(single.text(), "你好");
    let _ = single.set_text("abc");
    assert_eq!(single.text(), "abc");
    let _ = single.replace_text_with_history("替换后的文本");
    assert_eq!(single.text(), "替换后的文本");
    let mut multi = TextInputModel::new();
    let _ = multi.apply(EditCommand::InsertText("第一行".to_owned()), Duration::ZERO);
    let _ = multi.apply(EditCommand::InsertNewline, Duration::from_millis(1));
    let _ = multi.apply(
        EditCommand::InsertText("第二行".to_owned()),
        Duration::from_millis(2),
    );
    assert_eq!(multi.text(), "第一行\n第二行");
}

#[test]
fn text_input_state_and_primitive_build_valid_elements() {
    // 单行句柄：共享文本、程序设置、可撤销替换；TextInput 原语绑定 on_change/on_submit/on_focus/on_blur 与语义关系。
    let state = TextInputState::single_line();
    assert!(!state.is_multiline());
    state.set_text("草稿");
    assert_eq!(state.text(), "草稿");
    state.replace_text_with_history("新草稿");
    assert_eq!(state.text(), "新草稿");
    let field: Element<Msg> = TextInput::new(state.clone())
        .text_role(TextRole::Body)
        .tone(TextTone::Primary)
        .placeholder("请输入收件人")
        .disabled(false)
        .read_only(false)
        .invalid(false)
        .on_change(Msg::Changed)
        .on_submit(Msg::Submitted)
        .on_focus(Msg::Focused)
        .on_blur(Msg::Blurred)
        .semantic_id("to-input")
        .labelled_by("to-label")
        .described_by("to-hint")
        .error_message("to-error")
        .into();
    field.validate().expect("TextInput 单行样例应通过静态校验");

    // 多行句柄：保留换行；TextArea 形状的 TextInput 只配 on_change/焦点回调（Enter 由组件决定提交）。
    let area_state = TextInputState::multiline();
    assert!(area_state.is_multiline());
    area_state.set_text("第一行\r\n第二行");
    assert_eq!(area_state.text(), "第一行\n第二行");
    let area: Element<Msg> = TextInput::new(area_state.clone())
        .text_role(TextRole::Body)
        .tone(TextTone::Primary)
        .placeholder("正文")
        .disabled(false)
        .read_only(false)
        .invalid(false)
        .on_change(Msg::Changed)
        .on_focus(Msg::Focused)
        .on_blur(Msg::Blurred)
        .semantic_id("body-input")
        .labelled_by("body-label")
        .described_by("body-hint")
        .into();
    area.validate().expect("TextInput 多行样例应通过静态校验");

    // 只读/禁用/无效是父层属性，仍是合法的公开组合形状。
    let read_only: Element<Msg> = TextInput::new(state.clone())
        .read_only(true)
        .tone(TextTone::Secondary)
        .placeholder("只读字段")
        .into();
    read_only.validate().expect("只读 TextInput 应通过静态校验");
    let disabled: Element<Msg> = TextInput::new(state.clone()).disabled(true).into();
    disabled.validate().expect("禁用 TextInput 应通过静态校验");
    let invalid: Element<Msg> = TextInput::new(state)
        .invalid(true)
        .error_message("to-error")
        .into();
    invalid.validate().expect("无效态 TextInput 应通过静态校验");
}

#[test]
fn accessible_name_error_table_is_asserted_through_public_api() {
    let name = AccessibleName::new("保存").expect("非空可访问名称");
    assert_eq!(name.as_str(), "保存");
    let empty = AccessibleName::new("").expect_err("空名称必须失败");
    assert_eq!(empty.message(), "可访问名称不能为空或仅空白");
    let blank = AccessibleName::new("   ").expect_err("空白名称必须失败");
    assert_eq!(blank.message(), "可访问名称不能为空或仅空白");
}

#[test]
fn runtime_host_and_view_session_public_signatures_are_referenceable() {
    // 只构造公开入口与引用类型，不调用 run()：不打开窗口、不启动 GPUI 应用。
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备");
    let clock: Arc<dyn Clock + Send + Sync> = Arc::new(ManualClock::new());
    let host: ViewHost<State, Msg> = ViewHost::new(theme, State::default(), view, update)
        .with_app_scale(1.0)
        .with_reduced_motion(ReducedMotion::Full)
        .with_clock(clock);
    assert!(std::any::type_name_of_val(&host).contains("ViewHost"));
    assert_send::<MessageSender<Msg>>();
    assert_clone::<MessageSender<Msg>>();
    let session_fn: fn(Option<ViewSession<State, Msg>>) = assert_session_type;
    assert!(std::any::type_name::<ViewSession<State, Msg>>().contains("ViewSession"));
    let _ = session_fn;
}

#[test]
fn icon_glyph_and_image_view_public_shapes_and_diagnostics() {
    use gelv_ui::icons::IconGlyph;
    use gelv_ui::image::ImageView;

    // IconGlyph：装饰性（默认）不建语义节点；信息性必须给可访问名称，缺名是静态校验诊断。
    let decorative: Element<Msg> = IconGlyph::new(Icon::Check)
        .size(IconSize::Md)
        .tone(TextTone::Primary)
        .decorative(true)
        .into();
    decorative.validate().expect("装饰性图标合法");
    let informative: Element<Msg> = IconGlyph::new(Icon::Info)
        .size(IconSize::Sm)
        .tone(TextTone::Secondary)
        .accessible_name("提示")
        .into();
    informative.validate().expect("信息性图标带名称合法");
    let missing: Element<Msg> = IconGlyph::new(Icon::Info).decorative(false).into();
    expect_diag(
        &missing,
        "IconGlyph 声明为信息性图标，必须提供可访问名称（accessible_name）",
    );

    // ImageView：信息性（alt 经 AccessibleName）与装饰性（语义隐藏）两种公开形状；尺寸用 SizeRule 闭集。
    let source = ImageSource::from_bytes(
        "fixture-icon-source",
        1,
        b"not-decoded-cpu-fixture".to_vec(),
    )
    .expect("合法来源");
    let portrait: Element<Msg> = ImageView::new(source.clone(), "示例图像")
        .fit(ImageFit::Contain)
        .radius(tokens::RADIUS_3)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .into();
    portrait.validate().expect("信息性 ImageView 合法");
    let decorative_image: Element<Msg> = ImageView::<Msg>::decorative(source)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .into();
    decorative_image.validate().expect("装饰性 ImageView 合法");
    // alt 在构造前经 AccessibleName 校验：空/仅空白不可作为信息性图像名称。
    assert!(AccessibleName::new("  ").is_err());
}

#[test]
fn full_acceptance_page_composes_public_primitives() {
    // 跨原语验收页（纯 CPU 静态校验）：Text + IconGlyph + ImageView + TextInput（字段与语义关系）
    // + ScrollArea + Pressable + Popup（Menu 内容）+ Modal（Dialog 内容）+ Tooltip + ToastHost 同一棵树。
    use gelv_ui::icons::IconGlyph;
    use gelv_ui::image::ImageView;

    let input = TextInputState::single_line();
    input.set_text("草稿");
    let source = ImageSource::from_bytes("fixture-page-image", 1, b"cpu-fixture".to_vec())
        .expect("合法来源");
    let name_input: Element<Msg> = TextInput::new(input)
        .placeholder("例如：理与念")
        .required(true)
        .invalid(true)
        .semantic_id("name-input")
        .labelled_by("name-label")
        .described_by("name-hint")
        .error_message("name-error")
        .on_change(Msg::Changed)
        .on_submit(Msg::Submitted)
        .into();
    let button = |label: &'static str, id: &'static str, message: Msg| -> Element<Msg> {
        Element::from(
            Pressable::new(|_: InteractionState| {
                Element::from(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .height(SizeRule::fixed(tokens::SPACE_7))
                        .background(tokens::BG_SURFACE),
                )
            })
            .role(Role::Button)
            .name(label)
            .semantic_id(id)
            .on_press(message),
        )
    };
    let menu: Element<Msg> = Element::from(
        FocusScope::new(
            VStack::new()
                .gap(tokens::SPACE_2)
                .child(button("弹层甲", "menu-a", Msg::Save))
                .child(button("弹层乙", "menu-b", Msg::Undo)),
        )
        .role(Role::Menu)
        .name("操作菜单")
        .semantic_id("menu"),
    );
    let popup = Popup::new(button("菜单", "menu-trigger", Msg::Open(true)))
        .open(false)
        .content(menu)
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss);
    let modal = Modal::new(
        "删除文件？",
        VStack::new()
            .gap(tokens::SPACE_2)
            .child(button("确认", "modal-ok", Msg::Save))
            .child(button("取消", "modal-cancel", Msg::Undo)),
    )
    .description("不可恢复")
    .open(false)
    .on_open_change(Msg::Open)
    .on_dismiss(Msg::Dismiss);
    let tooltip = Tooltip::new(button("帮助", "help", Msg::Reset), "显示帮助");
    let scroll: Element<Msg> = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Auto)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .on_scroll(Msg::Scroll)
        .child(VStack::new().child(Text::body("滚动内容")))
        .into();
    let field: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_1)
        .child(Element::from(Text::label("显示名称")).semantic_id("name-label"))
        .child(name_input)
        .child(Element::from(Text::caption("必填；最多 32 个字符")).semantic_id("name-hint"))
        .child(
            Element::from(Text::caption("显示名称不能为空"))
                .semantic_id("name-error")
                .semantic_live(Live::Polite),
        )
        .into();
    let page: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("格律 M4 运行时验收"))
        .child(
            HStack::new()
                .gap(tokens::SPACE_2)
                .child(IconGlyph::new(Icon::Info).accessible_name("提示"))
                .child(IconGlyph::new(Icon::Check))
                .child(
                    ImageView::new(source.clone(), "示例图像")
                        .width(SizeRule::fixed(tokens::SPACE_8))
                        .height(SizeRule::fixed(tokens::SPACE_8)),
                )
                .child(
                    ImageView::<Msg>::decorative(source)
                        .width(SizeRule::fixed(tokens::SPACE_8))
                        .height(SizeRule::fixed(tokens::SPACE_8)),
                ),
        )
        .child(field)
        .child(
            HStack::new()
                .gap(tokens::SPACE_2)
                .child(button("保存", "save", Msg::Save))
                .child(button("打开对话框", "open-modal", Msg::Open(true))),
        )
        .child(scroll)
        .child(popup)
        .child(tooltip)
        .child(ToastHost::new(ToastHostState::<Msg>::new()).on_remove(Msg::ToastEnded))
        .child(modal)
        .into();
    page.validate().expect("跨原语验收样例页应通过静态校验");
}
