//! ViewGeometry 真实窗口测试（交互根）：FocusScope + Pressable 嵌套、`/c` 内容身份路径、语义包装透明、
//! 按几何中心点击命中、Tab/Enter 激活、禁用不激活、焦点环像素与语义快照接点（当前保持 None）。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, CapturedImage, ViewNodeKind, ViewSession};
use gelv_ui::{
    Box, CrossAxis, Element, FocusScope, HStack, InteractionState, MainAxis, ManualClock,
    MessageSender, Pressable, SizeRule, Text, TextTone, Theme, UiScale, VStack, tokens,
};

fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn pixel(image: &CapturedImage, x_dp: f64, y_dp: f64) -> [u8; 3] {
    let x = x_dp.round().max(0.0) as u32;
    let y = y_dp.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

#[track_caller]
fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "实际 {actual}，期望 {expected}"
    );
}

/// 包围盒中心（用于从几何推导点击坐标；UiScale::ONE 时 dp 坐标即捕获像素）。
fn center(rect: gelv_ui::geometry::Rect) -> (f64, f64) {
    (
        rect.origin.x + rect.size.width / 2.0,
        rect.origin.y + rect.size.height / 2.0,
    )
}

#[derive(Clone, Default)]
struct State {
    count: u32,
    nested: u32,
    blocked: u32,
    log: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
    Nested,
    Blocked,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Inc => {
            state.count += 1;
            state.log.push(1);
        }
        Msg::Nested => {
            state.nested += 1;
            state.log.push(2);
        }
        Msg::Blocked => {
            state.blocked += 1;
            state.log.push(9);
        }
    }
}

/// 交互根：FocusScope(Group) → VStack[标题, 正文, HStack(Pressable 增加 / 禁用 / 嵌套 FocusScope(Pressable)), 语义 Box]。
fn view(state: &State) -> Element<Msg> {
    let primary: Element<Msg> = Pressable::<Msg>::new(|interaction: InteractionState| {
        let indicator = if interaction.pressed() {
            tokens::DANGER_PRESSED
        } else if interaction.hovered() {
            tokens::ACCENT_HOVER
        } else {
            tokens::ACCENT_DEFAULT
        };
        Element::from(
            HStack::new()
                .gap(tokens::SPACE_2)
                .justify(MainAxis::Center)
                .align(CrossAxis::Center)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_3))
                        .height(SizeRule::fixed(tokens::SPACE_3))
                        .radius(tokens::RADIUS_FULL)
                        .background(indicator),
                )
                .child(Text::label("增加").tone(TextTone::OnAccent)),
        )
    })
    .role(Role::Button)
    .name("增加计数")
    .focus_radius(tokens::RADIUS_3)
    .on_press(Msg::Inc)
    .into();
    let disabled_button: Element<Msg> = Pressable::<Msg>::new(|interaction: InteractionState| {
        let indicator = if interaction.disabled() {
            tokens::BG_DISABLED
        } else {
            tokens::DANGER_DEFAULT
        };
        Element::from(
            HStack::new()
                .gap(tokens::SPACE_2)
                .justify(MainAxis::Center)
                .align(CrossAxis::Center)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_3))
                        .height(SizeRule::fixed(tokens::SPACE_3))
                        .radius(tokens::RADIUS_FULL)
                        .background(indicator),
                )
                .child(Text::label("禁用").tone(TextTone::Disabled)),
        )
    })
    .role(Role::Button)
    .name("禁用按钮")
    .disabled(true)
    .on_press(Msg::Blocked)
    .into();
    let nested_button: Element<Msg> = Pressable::<Msg>::new(|interaction: InteractionState| {
        let indicator = if interaction.pressed() {
            tokens::DANGER_PRESSED
        } else if interaction.hovered() {
            tokens::ACCENT_HOVER
        } else {
            tokens::SUCCESS_DEFAULT
        };
        Element::from(
            HStack::new()
                .gap(tokens::SPACE_2)
                .justify(MainAxis::Center)
                .align(CrossAxis::Center)
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_3))
                        .height(SizeRule::fixed(tokens::SPACE_3))
                        .radius(tokens::RADIUS_FULL)
                        .background(indicator),
                )
                .child(Text::label("嵌套").tone(TextTone::Primary)),
        )
    })
    .role(Role::Button)
    .name("嵌套按钮")
    .focus_radius(tokens::RADIUS_3)
    .on_press(Msg::Nested)
    .into();
    let nested_scope: Element<Msg> = FocusScope::new(HStack::new().child(nested_button))
        .role(Role::Group)
        .name("嵌套组")
        .semantic_id("nested-group")
        .into();
    let row: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8)),
        )
        .child(primary)
        .child(disabled_button)
        .child(nested_scope)
        .into();
    let badge: Element<Msg> = Element::from(
        Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .background(tokens::BG_SURFACE)
            .radius(tokens::RADIUS_3)
            .child(
                Box::new()
                    .offset(tokens::SPACE_2, tokens::SPACE_2)
                    .width(SizeRule::fixed(tokens::SPACE_4))
                    .height(SizeRule::fixed(tokens::SPACE_4))
                    .background(tokens::ACCENT_DEFAULT),
            ),
    )
    .semantic_id("badge")
    .semantic_scope();
    let content: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("交互几何"))
        .child(Text::body(format!(
            "计数 {} / 嵌套 {} / 禁用 {}",
            state.count, state.nested, state.blocked
        )))
        .child(row)
        .child(badge)
        .into();
    FocusScope::new(content)
        .role(Role::Group)
        .name("表单区域")
        .semantic_id("form")
        .into()
}

fn run(
    session: &mut ViewSession<State, Msg>,
    script: testing::InputScript,
) -> testing::ViewScriptReport {
    session.run_script(&script).expect("输入脚本应成功")
}

#[test]
fn view_geometry_interaction_root_reports_nested_identity_paths_and_click_hits() {
    let light = theme();
    let ring = rgb_of(&light, tokens::FOCUS_RING);
    let ring_offset = rgb_of(&light, tokens::FOCUS_RINGOFFSET);
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        light,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("交互根 ViewSession 应能打开真实窗口并稳定首帧");

    let initial = session.capture().expect("交互根捕获应成功");
    // 运行时语义快照已接入：根 FocusScope(Group "表单区域") 带子语义节点与最终布局 bounds。
    let semantics = initial
        .semantics
        .as_ref()
        .expect("交互根应有语义快照（runtime-uia 已接入）");
    let root_group = semantics.node("window/form").expect("根组语义节点");
    assert_eq!(root_group.role, Role::Group);
    assert_eq!(root_group.name.as_deref(), Some("表单区域"));
    assert_eq!(
        semantics
            .node("window/button-1")
            .and_then(|node| node.name.as_deref()),
        Some("增加计数")
    );
    assert!(
        semantics
            .node("window/button-1")
            .and_then(|node| node.bounds)
            .is_some(),
        "按钮有最终布局 bounds"
    );
    assert!(
        semantics
            .node("window/button-2")
            .expect("禁用按钮语义节点")
            .states
            .disabled
    );
    assert!(semantics.node("window/nested-group").is_some());
    assert!(semantics.node("window/badge").is_some());
    assert!(initial.geometry.overlays().is_empty());
    let geometry = &initial.geometry;
    // 根 FocusScope / → 内容 VStack /c → 标题 /c/0、正文 /c/1、行 /c/2、语义 Box /c/3；
    // Pressable/FocusScope 内容统一 /c 下降；语义包装透明（/c/3 直接是被包装 Box）。
    let paths: Vec<&str> = geometry
        .nodes()
        .iter()
        .map(|node| node.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            "/",
            "/c",
            "/c/0",
            "/c/1",
            "/c/2",
            "/c/2/0",
            "/c/2/1",
            "/c/2/1/c",
            "/c/2/1/c/0",
            "/c/2/1/c/1",
            "/c/2/2",
            "/c/2/2/c",
            "/c/2/2/c/0",
            "/c/2/2/c/1",
            "/c/2/3",
            "/c/2/3/c",
            "/c/2/3/c/0",
            "/c/2/3/c/0/c",
            "/c/2/3/c/0/c/0",
            "/c/2/3/c/0/c/1",
            "/c/3",
            "/c/3/0",
        ],
        "交互根元素身份路径与顺序"
    );
    let root = geometry.node("/").expect("FocusScope 根");
    assert_eq!(root.kind, ViewNodeKind::Box);
    assert_eq!(
        geometry.node("/c").expect("内容 VStack").kind,
        ViewNodeKind::Box
    );
    assert_eq!(
        geometry.node("/c/0").expect("标题").kind,
        ViewNodeKind::Text
    );
    assert_eq!(
        geometry.node("/c/1").expect("正文").kind,
        ViewNodeKind::Text
    );
    assert!(geometry.node("/c/0").expect("标题").has_baseline);
    assert_eq!(
        geometry.node("/c/2/1/c/1").expect("主按钮标签").kind,
        ViewNodeKind::Text
    );
    assert_eq!(
        geometry.node("/c/2/2/c/1").expect("禁用按钮标签").kind,
        ViewNodeKind::Text
    );
    assert_eq!(
        geometry.node("/c/2/3/c/0/c/1").expect("嵌套按钮标签").kind,
        ViewNodeKind::Text
    );
    // 交互父节点与其内容根共用同一 laid 几何；语义包装不额外产生节点/路径。
    let primary = geometry.node("/c/2/1").expect("主 Pressable");
    let primary_content = geometry.node("/c/2/1/c").expect("主按钮内容");
    assert_eq!(primary.border_box, primary_content.border_box);
    assert_eq!(primary.content_box, primary_content.content_box);
    let primary_indicator = geometry.node("/c/2/1/c/0").expect("主按钮指示点");
    approx(primary_indicator.border_box.size.width, 8.0);
    approx(primary_indicator.border_box.size.height, 8.0);
    approx(primary.border_box.size.width, 96.0);
    approx(primary.border_box.size.height, 48.0);
    let disabled = geometry.node("/c/2/2").expect("禁用 Pressable");
    approx(disabled.border_box.size.width, 96.0);
    approx(disabled.border_box.size.height, 48.0);
    let nested = geometry.node("/c/2/3/c/0").expect("嵌套 Pressable");
    let nested_content = geometry.node("/c/2/3/c/0/c").expect("嵌套按钮内容");
    assert_eq!(nested.border_box, nested_content.border_box);
    approx(nested.border_box.size.width, 64.0);
    approx(nested.border_box.size.height, 48.0);
    // 嵌套组与内层节点都在行内首尾排布：主按钮在禁用按钮左侧，嵌套按钮在禁用按钮右侧。
    assert!(primary.border_box.origin.x < disabled.border_box.origin.x);
    assert!(disabled.border_box.origin.x < nested.border_box.origin.x);
    approx(primary.border_box.origin.y, disabled.border_box.origin.y);
    approx(primary.border_box.origin.y, nested.border_box.origin.y);
    let badge = geometry.node("/c/3").expect("语义包装 Box");
    assert_eq!(badge.kind, ViewNodeKind::Box);
    approx(badge.border_box.size.width, 96.0);
    approx(badge.border_box.size.height, 48.0);
    assert!(
        geometry.node("/c/3/c").is_none(),
        "语义包装透明，不产生 /c 路径"
    );
    assert!(geometry.node("/c/3/0").is_some(), "Box 子项仍按 /0 报告");
    let badge_child = geometry.node("/c/3/0").expect("badge 子盒");
    assert!(badge_child.border_box.origin.x >= badge.border_box.origin.x);
    assert!(badge_child.border_box.origin.y >= badge.border_box.origin.y);

    // ===== 键盘：Tab 先聚焦第一个启用 Pressable（主按钮）并显示焦点环，Enter 激活；
    // 再 Tab 到嵌套 FocusScope 内的 Pressable，Enter 激活。=====
    run(&mut session, testing::InputScript::new().key("tab"));
    let focus_primary = session.capture().expect("主按钮焦点捕获");
    let primary_now = focus_primary
        .geometry
        .node("/c/2/1")
        .expect("主 Pressable")
        .border_box;
    let cy = primary_now.origin.y + primary_now.size.height / 2.0;
    assert_eq!(
        pixel(&focus_primary.image, primary_now.origin.x - 3.0, cy),
        ring,
        "主按钮外环（左缘外 3dp）为焦点环色"
    );
    assert_eq!(
        pixel(&focus_primary.image, primary_now.origin.x - 1.0, cy),
        ring_offset,
        "环与控件之间 2dp 间隔为 focus.ringoffset"
    );
    run(&mut session, testing::InputScript::new().key("enter"));
    assert_eq!(session.state().log, vec![1], "Enter 激活主按钮");
    assert_eq!(session.state().count, 1);
    run(&mut session, testing::InputScript::new().key("tab"));
    let focus_nested = session.capture().expect("嵌套按钮焦点捕获");
    let nested_now = focus_nested
        .geometry
        .node("/c/2/3/c/0")
        .expect("嵌套 Pressable")
        .border_box;
    let ncy = nested_now.origin.y + nested_now.size.height / 2.0;
    assert_eq!(
        pixel(&focus_nested.image, nested_now.origin.x - 3.0, ncy),
        ring,
        "Tab 后焦点环移到嵌套按钮"
    );
    assert_ne!(
        pixel(&focus_nested.image, primary_now.origin.x - 3.0, cy),
        ring,
        "旧按钮外环消失"
    );
    run(&mut session, testing::InputScript::new().key("enter"));
    assert_eq!(session.state().log, vec![1, 2], "Enter 激活嵌套按钮");
    assert_eq!(session.state().nested, 1);
    assert_eq!(session.state().blocked, 0);

    // ===== 指针：按几何中心点击主按钮 → 命中 Pressable → update/重建 → 状态/画面变化；几何保持。=====
    let after_keyboard = session.capture().expect("键盘激活后捕获");
    let (px, py) = center(primary.border_box);
    run(&mut session, testing::InputScript::new().click(px, py));
    let after_click = session.capture().expect("主按钮点击后捕获");
    assert_eq!(session.state().count, 2);
    assert_eq!(session.state().nested, 1);
    assert_eq!(session.state().log, vec![1, 2, 1]);
    assert!(
        testing::diff_images(&after_keyboard.image, &after_click.image).diff_pixels > 0,
        "点击激活后画面变化"
    );
    assert_eq!(
        after_click
            .geometry
            .node("/c/2/1")
            .expect("主 Pressable")
            .border_box,
        primary.border_box,
        "状态变化不改变交互节点几何"
    );

    // 点击嵌套 FocusScope 内的 Pressable 中心：命中嵌套按钮 → 记录消息 2。
    let (nx, ny) = center(nested.border_box);
    run(&mut session, testing::InputScript::new().click(nx, ny));
    let after_nested = session.capture().expect("嵌套按钮点击后捕获");
    assert_eq!(session.state().count, 2);
    assert_eq!(session.state().nested, 2);
    assert_eq!(session.state().log, vec![1, 2, 1, 2]);
    assert!(testing::diff_images(&after_click.image, &after_nested.image).diff_pixels > 0);

    // 指针先到根空白区域清掉嵌套按钮悬停态，再点击禁用按钮中心：不命中可激活目标，状态与画面不变。
    let (dx, dy) = center(disabled.border_box);
    let (bx, by) = center(root.border_box);
    run(&mut session, testing::InputScript::new().move_to(bx, by));
    let after_blank = session.capture().expect("移至空白区域后捕获");
    assert_eq!(session.state().log, vec![1, 2, 1, 2]);
    run(&mut session, testing::InputScript::new().click(dx, dy));
    assert_eq!(
        session.state().blocked,
        0,
        "disabled 不激活、不调用 on_press"
    );
    assert_eq!(session.state().log, vec![1, 2, 1, 2]);
    let after_disabled = session.capture().expect("禁用按钮点击后捕获");
    assert_eq!(
        testing::diff_images(&after_blank.image, &after_disabled.image).diff_pixels,
        0,
        "禁用按钮不产生悬停/按下/激活视觉"
    );

    // 同一会话再次捕获稳定；交互根几何在状态变化后保持路径集合。
    let last = session.capture().expect("最终捕获");
    assert_eq!(
        last.geometry
            .node("/c/2/1")
            .expect("主 Pressable")
            .border_box,
        primary.border_box
    );
    assert_eq!(last.geometry.nodes().len(), initial.geometry.nodes().len());
    assert!(
        last.geometry
            .to_json_string()
            .contains("\"/c/2/3/c/0/c/1\"")
    );
}
