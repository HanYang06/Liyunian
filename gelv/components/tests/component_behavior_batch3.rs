//! 批 3 组件真实窗口行为测试（`ViewSession` + 运行时 interaction 挂载）：`ListRow` 的点击/Enter 激活、
//! disabled 不激活、selected 视觉（可交互行由运行时状态层叠画、静态行直接铺 state.selected）、无 on_press
//! 静态行无按压反馈、行内 trailing `IconButton` 命中自身不触发行激活；`Tabs` 点击/方向键/Home/End 切换
//! （FollowFocus 自动激活、跳过 disabled、on_change 恰好一次）、只挂载选中面板（未选面板内 Pressable 不
//! 触达）、标签高度/面板位置随 ControlSize（像素/几何）。
//!
//! 一个测试二进制只启动一次 GPUI 应用：全部场景在同一 `ViewSession` 内按视图模式切换复用窗口。
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::doc_markdown
)]

use std::sync::Arc;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Box, ControlSize, Element, Icon, IconButton, ListRow, SizeRule, Surface, TabItem, Tabs, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{CapturedImage, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Pressable, Theme, UiScale};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Blank,
    Rows,
    RowsKeys,
    Tabs,
    TabsKeys,
    TabsSm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pane {
    List,
    Detail,
    Activity,
    Drafts,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    View(Mode),
    Change(Pane),
    Panel(Pane),
    Open(u32),
    More,
}

#[derive(Clone)]
struct AppState {
    mode: Option<Mode>,
    selected: Pane,
    log: Vec<String>,
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::View(mode) => {
            state.mode = Some(mode);
            // 键盘/TabsSm 场景从列表标签开始（与 pointer 场景的选中值解耦）。
            if matches!(mode, Mode::TabsKeys | Mode::TabsSm) {
                state.selected = Pane::List;
            }
        }
        Msg::Change(pane) => {
            state.selected = pane;
            state.log.push(format!("change:{pane:?}"));
        }
        Msg::Panel(pane) => state.log.push(format!("panel:{pane:?}")),
        Msg::Open(index) => state.log.push(format!("open:{index}")),
        Msg::More => state.log.push("more".to_owned()),
    }
}

fn full_size() -> SizeRule {
    SizeRule::fill(FillWeight::ONE)
}

/// 面板里的可点击内容（Pressable + 固定尺寸语义色盒）：验证只有选中面板的面板内交互目标被挂载。
fn panel_pressable(pane: Pane, background: Token<Color>) -> Element<Msg> {
    Pressable::<Msg>::new(move |_| {
        Element::from(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(background),
        )
    })
    .on_press(Msg::Panel(pane))
    .into()
}

fn panel_box(background: Token<Color>) -> Element<Msg> {
    Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(background)
        .into()
}

fn rows_view() -> Element<Msg> {
    // 5 行 × 固定 64dp：y∈[0,64) 可交互 + trailing IconButton；[64,128) 禁用；[128,192) 静态选中；
    // [192,256) 可交互选中；[256,320) 可交互（hover/pressed）。根 Surface::flat 是 BG_CANVAS 表面。
    let rows = gelv_ui::VStack::<Msg>::new()
        .width(full_size())
        .child(
            ListRow::new("会议纪要")
                .description("摘要文本")
                .meta("10:30")
                .trailing(IconButton::new(Icon::MoreHorizontal, "更多操作").on_press(Msg::More))
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(0)),
        )
        .child(
            ListRow::new("禁用行")
                .description("不可激活")
                .disabled(true)
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(1)),
        )
        .child(
            ListRow::new("静态选中行")
                .description("无 on_press 不显示按压反馈")
                .selected(true)
                .fixed_height(tokens::SPACE_9),
        )
        .child(
            ListRow::new("选中行")
                .meta("12:00")
                .selected(true)
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(3)),
        )
        .child(
            ListRow::new("悬停行")
                .description("有 on_press")
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(4)),
        );
    Surface::flat()
        .width(full_size())
        .height(full_size())
        .child(rows)
        .into()
}

fn rows_keys_view() -> Element<Msg> {
    // Tab 顺序：第一行 → 第二行（禁用行不可聚焦、静态行无目标）。
    let rows = gelv_ui::VStack::<Msg>::new()
        .width(full_size())
        .child(
            ListRow::new("第一行")
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(10)),
        )
        .child(
            ListRow::new("禁用行")
                .disabled(true)
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(11)),
        )
        .child(
            ListRow::new("第二行")
                .selected(true)
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(12)),
        )
        .child(ListRow::new("静态行").fixed_height(tokens::SPACE_9));
    Surface::flat()
        .width(full_size())
        .height(full_size())
        .child(rows)
        .into()
}

fn tabs_view(selected: Pane, interactive_panels: bool, size: ControlSize) -> Element<Msg> {
    let panel = |pane: Pane, color: Token<Color>| -> Element<Msg> {
        if interactive_panels {
            panel_pressable(pane, color)
        } else {
            panel_box(color)
        }
    };
    let tabs = Tabs::new(
        selected,
        vec![
            TabItem::new(Pane::List, "邮件")
                .icon(Icon::Info)
                .panel(panel(Pane::List, tokens::ACCENT_DEFAULT)),
            TabItem::new(Pane::Detail, "阅读").panel(panel(Pane::Detail, tokens::SUCCESS_DEFAULT)),
            TabItem::new(Pane::Activity, "活动")
                .disabled(true)
                .panel(panel(Pane::Activity, tokens::DANGER_DEFAULT)),
            TabItem::new(Pane::Drafts, "草稿").panel(panel(Pane::Drafts, tokens::INFO_DEFAULT)),
        ],
    )
    .label("工作区视图")
    .size(size)
    .width(full_size())
    .height(full_size())
    .on_change(Msg::Change);
    Surface::flat()
        .width(full_size())
        .height(full_size())
        .child(tabs)
        .into()
}

fn tabs_sm_view(selected: Pane) -> Element<Msg> {
    // Sm 档（标签高 28dp）+ 24dp 高面板（SPACE_6）；面板无交互目标。
    let panel = |color: Token<Color>| -> Element<Msg> {
        Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_6))
            .background(color)
            .into()
    };
    let tabs = Tabs::new(
        selected,
        vec![
            TabItem::new(Pane::List, "邮件").panel(panel(tokens::DANGER_DEFAULT)),
            TabItem::new(Pane::Detail, "阅读").panel(panel(tokens::SUCCESS_DEFAULT)),
        ],
    )
    .label("小档标签")
    .size(ControlSize::Sm)
    .width(full_size())
    .height(full_size())
    .on_change(Msg::Change);
    Surface::flat()
        .width(full_size())
        .height(full_size())
        .child(tabs)
        .into()
}

fn view(state: &AppState) -> Element<Msg> {
    match state.mode.unwrap_or(Mode::Blank) {
        Mode::Blank => Box::new().background(tokens::BG_CANVAS).into(),
        Mode::Rows => rows_view(),
        Mode::RowsKeys => rows_keys_view(),
        Mode::Tabs => tabs_view(state.selected, true, ControlSize::Md),
        Mode::TabsKeys => tabs_view(state.selected, false, ControlSize::Md),
        Mode::TabsSm => tabs_sm_view(state.selected),
    }
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

/// 把半透明状态层 token 以 sRGB 编码值 source-over 叠在给定底色上的期望像素（与运行时状态层同一口径）。
fn blend(theme: &Theme, under: [u8; 3], token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let alpha = color.a();
    let channel = |value: u8, over: f64| {
        (f64::from(value) * (1.0 - alpha) + over * 255.0 * alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(under[0], color.r()),
        channel(under[1], color.g()),
        channel(under[2], color.b()),
    ]
}

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let x = x.round().max(0.0) as u32;
    let y = y.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

fn max_diff(left: [u8; 3], right: [u8; 3]) -> u8 {
    (0..3)
        .map(|i| left[i].abs_diff(right[i]))
        .max()
        .unwrap_or(0)
}

fn assert_pixel(image: &CapturedImage, x: f64, y: f64, expected: [u8; 3], context: &str) {
    let actual = pixel(image, x, y);
    assert!(
        max_diff(actual, expected) <= 3,
        "{context}: 实际 {actual:?} 期望 {expected:?}（差 {}）",
        max_diff(actual, expected)
    );
}

fn node_rect(capture: &ViewCapture, path: &str) -> Rect {
    capture
        .geometry
        .node(path)
        .unwrap_or_else(|| {
            panic!(
                "缺少节点几何 {path}；现有路径：{:?}",
                capture
                    .geometry
                    .nodes()
                    .iter()
                    .map(|node| node.path.clone())
                    .collect::<Vec<_>>()
            )
        })
        .border_box
}

fn center(rect: Rect) -> (f64, f64) {
    (
        rect.origin.x + rect.size.width / 2.0,
        rect.origin.y + rect.size.height / 2.0,
    )
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

fn switch(session: &mut ViewSession<AppState, Msg>, mode: Mode) {
    session.sender().send(Msg::View(Mode::Blank));
    let _ = session.capture().expect("清空场景捕获");
    session.sender().send(Msg::View(mode));
    let _ = session.capture().expect("切换视图后捕获");
}

#[test]
fn list_row_and_tabs_behave_over_real_window_input_and_pixels() {
    let host_theme = theme();
    let canvas = rgb(&host_theme, tokens::BG_CANVAS);
    let surface = rgb(&host_theme, tokens::BG_SURFACE);
    let accent = rgb(&host_theme, tokens::ACCENT_DEFAULT);
    let success = rgb(&host_theme, tokens::SUCCESS_DEFAULT);
    let danger = rgb(&host_theme, tokens::DANGER_DEFAULT);
    let info = rgb(&host_theme, tokens::INFO_DEFAULT);
    let row_selected_static = blend(&host_theme, canvas, tokens::STATE_SELECTED);
    let row_selected = blend(&host_theme, surface, tokens::STATE_SELECTED);
    let row_hover = blend(&host_theme, surface, tokens::STATE_HOVER);
    let row_pressed = blend(&host_theme, surface, tokens::STATE_PRESSED);
    let row_disabled = blend(&host_theme, surface, tokens::STATE_DISABLED);
    let clock = Arc::new(ManualClock::new());
    let state = AppState {
        mode: Some(Mode::Rows),
        selected: Pane::List,
        log: Vec::new(),
    };
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        state,
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) ListRow 初始像素：可交互行基础表面 bg.surface；禁用行状态层渐变；静态选中行直接铺
    // state.selected（叠在 canvas 上）；可交互选中行 = bg.surface + 运行时 selected 层。 =====
    let initial = session.capture().expect("ListRow 初始捕获");
    assert_pixel(&initial.image, 600.0, 10.0, surface, "可交互行基础表面");
    assert_pixel(&initial.image, 600.0, 70.0, row_disabled, "禁用行状态层");
    assert_pixel(
        &initial.image,
        600.0,
        140.0,
        row_selected_static,
        "静态选中行背景",
    );
    assert_pixel(
        &initial.image,
        600.0,
        200.0,
        row_selected,
        "可交互选中行选中层",
    );
    assert_pixel(
        &initial.image,
        600.0,
        270.0,
        surface,
        "未选中可交互行基础表面",
    );
    let log_len = session.state().log.len();

    // ===== 2) hover / pressed / 点击激活：行 4（y∈[256,320)）=====
    run(&mut session, InputScript::new().hover(600.0, 288.0));
    let hovered = session.capture().expect("悬停行捕获");
    assert_pixel(&hovered.image, 600.0, 270.0, row_hover, "行悬停状态层");
    assert_eq!(session.state().log.len(), log_len, "悬停不发消息");
    run(&mut session, InputScript::new().pointer_down(600.0, 288.0));
    let pressed = session.capture().expect("按下行捕获");
    assert_pixel(&pressed.image, 600.0, 270.0, row_pressed, "行按下状态层");
    assert_eq!(session.state().log.len(), log_len, "按下未释放不发消息");
    run(&mut session, InputScript::new().pointer_up(600.0, 288.0));
    assert_eq!(
        session.state().log,
        vec!["open:4"],
        "行内释放激活 on_press 一次"
    );
    // 点击行 0 主体（x=600 在文本列空白处）→ open:0。
    run(&mut session, InputScript::new().click(600.0, 32.0));
    assert_eq!(
        session.state().log,
        vec!["open:4", "open:0"],
        "点击行主体激活 on_press"
    );
    // trailing IconButton 命中自身：点击其中心只发 IconButton 的消息，不触发行 on_press。
    let trailing = node_rect(&initial, "/0/0/c/2/c");
    assert!(
        trailing.origin.x > 1000.0 && trailing.origin.y >= 0.0,
        "trailing 槽位在行尾：{trailing:?}"
    );
    let (tx, ty) = center(trailing);
    run(&mut session, InputScript::new().click(tx, ty));
    assert_eq!(
        session.state().log,
        vec!["open:4", "open:0", "more"],
        "行内 IconButton 点击只触发 IconButton 消息，不触发行激活"
    );
    // 禁用行点击不激活。
    run(&mut session, InputScript::new().click(600.0, 96.0));
    assert_eq!(session.state().log.len(), 3, "disabled 行点击不激活");
    // 可交互选中行点击仍可激活。
    run(&mut session, InputScript::new().click(600.0, 224.0));
    assert_eq!(
        session.state().log,
        vec!["open:4", "open:0", "more", "open:3"],
        "选中行仍可点击激活"
    );
    // 静态行（无 on_press）：悬停/按下不产生任何可按压反馈与消息（背景保持 state.selected）。
    run(&mut session, InputScript::new().hover(600.0, 160.0));
    let static_hover = session.capture().expect("静态行悬停捕获");
    assert_pixel(
        &static_hover.image,
        600.0,
        140.0,
        row_selected_static,
        "静态行悬停无可按压反馈",
    );
    run(&mut session, InputScript::new().pointer_down(600.0, 160.0));
    let static_pressed = session.capture().expect("静态行按下捕获");
    assert_pixel(
        &static_pressed.image,
        600.0,
        140.0,
        row_selected_static,
        "静态行按下无可按压反馈",
    );
    run(&mut session, InputScript::new().pointer_up(600.0, 160.0));
    assert_eq!(
        session.state().log,
        vec!["open:4", "open:0", "more", "open:3"],
        "静态行不产生消息"
    );

    // ===== 3) ListRow 键盘：Tab 顺序（禁用行跳过、静态行无目标）、Enter 立即激活 =====
    switch(&mut session, Mode::RowsKeys);
    let before_keys = session.state().log.len();
    run(&mut session, InputScript::new().key("tab").key("enter"));
    assert_eq!(
        &session.state().log[before_keys..],
        &["open:10".to_owned()],
        "Tab 聚焦第一行，Enter 激活一次"
    );
    run(&mut session, InputScript::new().key("tab").key("enter"));
    assert_eq!(
        &session.state().log[before_keys..],
        &["open:10".to_owned(), "open:12".to_owned()],
        "Tab 跳过禁用行与静态行，落在第二行；Enter 激活"
    );

    // ===== 4) Tabs 指针：点击标签切换 → on_change → 父层更新 selected → 旧面板不显示、新面板显示 =====
    switch(&mut session, Mode::Tabs);
    let before_tabs = session.state().log.len();
    let tabs_initial = session.capture().expect("Tabs 初始捕获");
    // Md：标签高 32dp、标签条 [0,32)、面板原点 y=32+8=40（几何断言）。
    assert_eq!(
        node_rect(&tabs_initial, "/0/0/c").size.height,
        32.0,
        "Md 标签条高度 = size.control.md"
    );
    assert_eq!(
        node_rect(&tabs_initial, "/0/0/c/0/c").size.height,
        32.0,
        "Md 标签高度 = size.control.md"
    );
    let panel_rect = node_rect(&tabs_initial, "/0/1/c");
    assert_eq!(
        (panel_rect.origin.x, panel_rect.origin.y),
        (0.0, 40.0),
        "Md 面板在标签条下方 8dp"
    );
    assert_eq!(
        (panel_rect.size.width, panel_rect.size.height),
        (96.0, 32.0)
    );
    let indicator = node_rect(&tabs_initial, "/0/0/c/0/c/1");
    assert_eq!(
        (indicator.size.width, indicator.size.height),
        (32.0, 2.0),
        "指示线 32×2dp"
    );
    assert_eq!(
        indicator.origin.y + indicator.size.height,
        32.0,
        "指示线贴标签底部"
    );
    let (ix, iy) = center(indicator);
    assert_pixel(
        &tabs_initial.image,
        ix,
        iy,
        accent,
        "选中标签底部指示线 accent",
    );
    // 选中标签行含图标槽：文本仍在标签内（指示线是标签自身宽度内居中的 32dp 短线）。
    assert!(node_rect(&tabs_initial, "/0/0/c/0/c").size.width >= 32.0);
    assert_pixel(
        &tabs_initial.image,
        10.0,
        50.0,
        accent,
        "选中标签（邮件）面板显示",
    );
    assert_eq!(session.state().selected, Pane::List);
    // 点击第 2 个标签（阅读）：on_change(Detail) 一次 → 父层更新 → 面板换成 SUCCESS。
    let (dx, dy) = center(node_rect(&tabs_initial, "/0/0/c/1/c"));
    run(&mut session, InputScript::new().click(dx, dy));
    assert_eq!(
        &session.state().log[before_tabs..],
        &["change:Detail".to_owned()],
        "点击未选标签激活 on_change 一次"
    );
    assert_eq!(session.state().selected, Pane::Detail);
    let detail = session.capture().expect("Detail 面板捕获");
    assert_pixel(&detail.image, 10.0, 50.0, success, "新面板（阅读）显示");
    let detail_panel = node_rect(&detail, "/0/1/c");
    // 面板内 Pressable：选中 Detail 后点击面板只产生 Detail 面板的消息（List 面板未挂载）。
    let (px, py) = center(detail_panel);
    run(&mut session, InputScript::new().click(px, py));
    assert_eq!(
        &session.state().log[before_tabs..],
        &["change:Detail".to_owned(), "panel:Detail".to_owned()],
        "新选中面板内的 Pressable 可点击激活",
    );
    // 切回 List：面板变 ACCENT，且面板内 Pressable 是 List 的（Detail 面板未挂载）。
    let (lx, ly) = center(node_rect(&detail, "/0/0/c/0/c"));
    run(&mut session, InputScript::new().click(lx, ly));
    let list_back = session.capture().expect("切回 List 捕获");
    assert_pixel(&list_back.image, 10.0, 50.0, accent, "切回 List 后面板显示");
    let (px, py) = center(node_rect(&list_back, "/0/1/c"));
    run(&mut session, InputScript::new().click(px, py));
    // 禁用标签（活动）：点击不切换、不发 on_change。
    let (ax, ay) = center(node_rect(&list_back, "/0/0/c/2/c"));
    let before_disabled = session.state().log.len();
    run(&mut session, InputScript::new().click(ax, ay));
    assert_eq!(
        session.state().log.len(),
        before_disabled,
        "禁用标签点击不激活"
    );
    assert_eq!(session.state().selected, Pane::List, "禁用标签不改变选中");
    // 点击草稿标签：切到 Drafts（INFO 面板），面板内 Pressable 是 Drafts 的。
    let (qx, qy) = center(node_rect(&list_back, "/0/0/c/3/c"));
    run(&mut session, InputScript::new().click(qx, qy));
    let drafts = session.capture().expect("Drafts 面板捕获");
    assert_pixel(&drafts.image, 10.0, 50.0, info, "草稿面板显示");
    let (px, py) = center(node_rect(&drafts, "/0/1/c"));
    run(&mut session, InputScript::new().click(px, py));
    assert_eq!(
        &session.state().log[before_tabs..],
        &[
            "change:Detail".to_owned(),
            "panel:Detail".to_owned(),
            "change:List".to_owned(),
            "panel:List".to_owned(),
            "change:Drafts".to_owned(),
            "panel:Drafts".to_owned(),
        ],
        "指针切换顺序与各面板内交互目标"
    );

    // ===== 5) Tabs 键盘：FollowFocus roving 自动激活（on_change 一次）、跳过 disabled、环绕与 Home/End =====
    switch(&mut session, Mode::TabsKeys);
    let before_roving = session.state().log.len();
    let roving_initial = session.capture().expect("TabsKeys 初始捕获");
    assert_pixel(
        &roving_initial.image,
        10.0,
        50.0,
        accent,
        "初始选中 List 面板",
    );
    // Tab 进入 roving 组：落在选中标签（List），不产生 on_change。
    run(&mut session, InputScript::new().key("tab"));
    assert_eq!(
        session.state().log.len(),
        before_roving,
        "Tab 进入选中标签不发消息"
    );
    // Right → 下一个启用标签 Detail，自动激活。
    run(&mut session, InputScript::new().key("right"));
    let d1 = session.capture().expect("方向键到 Detail");
    assert_pixel(
        &d1.image,
        10.0,
        50.0,
        success,
        "方向键移动并自动激活 Detail",
    );
    // Right → 跳过禁用 Activity，落 Drafts。
    run(&mut session, InputScript::new().key("right"));
    let d2 = session.capture().expect("方向键跳过禁用到 Drafts");
    assert_pixel(&d2.image, 10.0, 50.0, info, "跳过禁用标签到 Drafts");
    // Right 从最后一个环绕回 List。
    run(&mut session, InputScript::new().key("right"));
    let d3 = session.capture().expect("环绕回 List");
    assert_pixel(&d3.image, 10.0, 50.0, accent, "末项 Right 环绕到 List");
    // Left 从第一个环绕到最后一个（Drafts）。
    run(&mut session, InputScript::new().key("left"));
    // Home → 第一个启用标签（List）；End → 最后一个启用标签（Drafts）。
    run(&mut session, InputScript::new().key("home"));
    let d4 = session.capture().expect("Home 到 List");
    assert_pixel(&d4.image, 10.0, 50.0, accent, "Home 到首标签");
    run(&mut session, InputScript::new().key("end"));
    let d5 = session.capture().expect("End 到 Drafts");
    assert_pixel(&d5.image, 10.0, 50.0, info, "End 到尾标签");
    assert_eq!(
        &session.state().log[before_roving..],
        &[
            "change:Detail".to_owned(),
            "change:Drafts".to_owned(),
            "change:List".to_owned(),
            "change:Drafts".to_owned(),
            "change:List".to_owned(),
            "change:Drafts".to_owned(),
        ],
        "roving FollowFocus 每次自动激活恰好一次、跳过禁用标签、环绕与 Home/End"
    );
    assert!(
        session
            .state()
            .log
            .iter()
            .all(|entry| entry != "change:Activity"),
        "禁用标签永不被激活"
    );

    // ===== 6) ControlSize 几何：Sm 标签高 28dp、面板原点 y=28+8=36；像素确认面板/指示线位置 =====
    switch(&mut session, Mode::TabsSm);
    let sm = session.capture().expect("TabsSm 捕获");
    assert_eq!(
        node_rect(&sm, "/0/0/c/0/c").size.height,
        28.0,
        "Sm 标签高度 = size.control.sm"
    );
    let sm_panel = node_rect(&sm, "/0/1/c");
    assert_eq!(
        (sm_panel.origin.x, sm_panel.origin.y),
        (0.0, 36.0),
        "Sm 面板在 28dp 标签条下方 8dp"
    );
    assert_eq!((sm_panel.size.width, sm_panel.size.height), (96.0, 24.0));
    let sm_indicator = node_rect(&sm, "/0/0/c/0/c/1");
    assert_eq!(
        (sm_indicator.size.width, sm_indicator.size.height),
        (32.0, 2.0),
        "Sm 指示线 32×2dp"
    );
    assert_eq!(
        sm_indicator.origin.y + sm_indicator.size.height,
        28.0,
        "Sm 指示线贴 28dp 标签底部"
    );
    let (six, siy) = center(sm_indicator);
    assert_pixel(&sm.image, six, siy, accent, "Sm 选中指示线 accent");
    assert_pixel(
        &sm.image,
        10.0,
        40.0,
        danger,
        "Sm 面板从 y=36 开始（y=40 处为面板色）",
    );
    assert_pixel(
        &sm.image,
        10.0,
        30.0,
        canvas,
        "Sm 标签条与面板间 8dp 间隙（y=30 为背景）",
    );
    assert_pixel(
        &sm.image,
        10.0,
        50.0,
        danger,
        "Sm 面板覆盖 y=36..60（y=50 仍为面板色）",
    );
    assert_pixel(
        &sm.image,
        10.0,
        62.0,
        canvas,
        "Sm 面板在 y=60 结束（y=62 回到背景）",
    );
}
