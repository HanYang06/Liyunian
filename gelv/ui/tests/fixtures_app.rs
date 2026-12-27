//! M4 真实窗口样例（布局 + 交互）：ViewSession 驱动一个 HStack/VStack/Text/Pressable 计数器表单；
//! 按几何中心悬停/按下/释放/点击按钮 → update → 重建 → 状态/画面变化；Tab 焦点环与 Enter 激活；
//! disabled 不激活；后台线程 sender 与布局/交互身份路径几何。一个测试二进制只启动一次 GPUI 应用。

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
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, CapturedImage, ViewNodeKind, ViewSession};
use gelv_ui::{
    Box, CrossAxis, Element, HStack, InteractionState, MainAxis, ManualClock, MessageSender,
    Pressable, SizeRule, Text, TextTone, Theme, UiScale, VStack, tokens,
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

#[derive(Clone, Default)]
struct State {
    count: u32,
    blocked: u32,
    log: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
    Blocked,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Inc => {
            state.count += 1;
            state.log.push(state.count);
        }
        Msg::Blocked => {
            state.blocked += 1;
            state.log.push(99);
        }
    }
}

/// 计数器表单：VStack[标题, 计数正文, HStack(占位, 保存 Pressable, 禁用 Pressable, 提示 Text)]。
/// 保存按钮内容 HStack 的指示点按 InteractionState 选语义色（静止 ACCENT_DEFAULT / 悬停 ACCENT_HOVER /
/// 按下 DANGER_PRESSED），标签 Text 在按钮内容内。
fn view(state: &State) -> Element<Msg> {
    let save: Element<Msg> = Pressable::<Msg>::new(|interaction: InteractionState| {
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
                .child(Text::label("保存").tone(TextTone::OnAccent)),
        )
    })
    .role(Role::Button)
    .name("保存")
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
                .child(Text::label("已禁用").tone(TextTone::Disabled)),
        )
    })
    .role(Role::Button)
    .name("已禁用")
    .disabled(true)
    .on_press(Msg::Blocked)
    .into();
    let row: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8)),
        )
        .child(save)
        .child(disabled_button)
        .child(Text::caption("Tab 聚焦，Enter 激活").tone(TextTone::Muted))
        .into();
    VStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("验收表单"))
        .child(Text::body(format!(
            "计数：{}（禁用触发：{}）",
            state.count, state.blocked
        )))
        .child(row)
        .into()
}

#[test]
fn fixtures_app_form_click_keyboard_focus_ring_and_geometry_smoke() {
    let light = theme();
    let ring = rgb_of(&light, tokens::FOCUS_RING);
    let ring_offset = rgb_of(&light, tokens::FOCUS_RINGOFFSET);
    let accent = rgb_of(&light, tokens::ACCENT_DEFAULT);
    let accent_hover = rgb_of(&light, tokens::ACCENT_HOVER);
    let danger_pressed = rgb_of(&light, tokens::DANGER_PRESSED);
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
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    assert_eq!(session.state().count, 0);
    assert!(session.state().log.is_empty());

    // 初始画面与几何：布局根 VStack /，Text 叶 /0 /1，HStack /2；保存 Pressable /2/1（内容 /c），
    // 禁用 Pressable /2/2（内容 /c），提示 Text /2/3；指示点 /2/1/c/0。
    let initial = session.capture().expect("初始捕获");
    assert_eq!(initial.geometry.profile(), "light");
    assert!((initial.geometry.ui_scale() - 1.0).abs() < 1e-6);
    assert!(initial.geometry.system_scale() > 0.0);
    assert!(initial.image.width() > 0 && initial.image.height() > 0);
    assert_eq!(
        initial.geometry.image_size(),
        (initial.image.width(), initial.image.height())
    );
    // 运行时语义树：布局/交互根有完整语义快照（Window 根 + 标题/计数/提示 Text + 保存/禁用 Button）。
    let semantics = initial.semantics.as_ref().expect("布局根应有语义快照");
    let ids: Vec<&str> = semantics
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(
        ids,
        vec![
            "window",
            "window/text-1",
            "window/text-2",
            "window/button-1",
            "window/button-2",
            "window/text-3",
        ]
    );
    assert_eq!(
        semantics
            .node("window")
            .and_then(|node| node.name.as_deref()),
        Some("格律应用")
    );
    let save_node = semantics.node("window/button-1").expect("保存按钮语义节点");
    assert_eq!(save_node.role, Role::Button);
    assert_eq!(save_node.name.as_deref(), Some("保存"));
    assert!(save_node.bounds.is_some(), "保存按钮有最终布局 bounds");
    assert!(
        semantics
            .node("window/button-2")
            .expect("禁用按钮语义节点")
            .states
            .disabled
    );
    assert!(initial.geometry.overlays().is_empty());
    let geometry = &initial.geometry;
    let paths: Vec<&str> = geometry
        .nodes()
        .iter()
        .map(|node| node.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            "/", "/0", "/1", "/2", "/2/0", "/2/1", "/2/1/c", "/2/1/c/0", "/2/1/c/1", "/2/2",
            "/2/2/c", "/2/2/c/0", "/2/2/c/1", "/2/3",
        ]
    );
    let system_scale = f64::from(geometry.system_scale());
    let app_scale = f64::from(geometry.ui_scale()) / system_scale;
    let viewport = geometry.viewport_logical();
    let expected_width = viewport.width / app_scale;
    let expected_height = viewport.height / app_scale;
    let root = geometry.node("/").expect("根几何");
    approx(root.border_box.origin.x, 0.0);
    approx(root.border_box.size.width, expected_width);
    approx(root.border_box.size.height, expected_height);
    assert_eq!(root.kind, ViewNodeKind::Box);
    for path in ["/0", "/1", "/2/1/c/1", "/2/2/c/1", "/2/3"] {
        assert_eq!(
            geometry.node(path).expect("Text 节点").kind,
            ViewNodeKind::Text,
            "{path} 应为 Text 叶"
        );
    }
    assert!(geometry.node("/0").expect("标题").has_baseline);
    let save = geometry.node("/2/1").expect("保存 Pressable");
    let save_content = geometry.node("/2/1/c").expect("保存内容");
    assert_eq!(
        save.border_box, save_content.border_box,
        "交互父与内容根共几何"
    );
    approx(save.border_box.origin.x, 104.0);
    approx(save.border_box.size.width, 96.0);
    approx(save.border_box.size.height, 48.0);
    let indicator = geometry.node("/2/1/c/0").expect("指示点").border_box;
    approx(indicator.size.width, 8.0);
    approx(indicator.size.height, 8.0);
    let disabled = geometry.node("/2/2").expect("禁用 Pressable");
    assert!(disabled.border_box.origin.x > save.border_box.origin.x);
    approx(disabled.border_box.size.width, 96.0);
    approx(disabled.border_box.size.height, 48.0);
    let caption = geometry.node("/2/3").expect("提示 Text");
    assert!(caption.border_box.origin.x > disabled.border_box.origin.x);

    // 初始指示点颜色是静止语义色（ACCENT_DEFAULT）。
    let ind_center = (
        indicator.origin.x + indicator.size.width / 2.0,
        indicator.origin.y + indicator.size.height / 2.0,
    );
    assert_eq!(
        pixel(&initial.image, ind_center.0, ind_center.1),
        accent,
        "初始按钮指示点为强调色"
    );

    // 注入时钟推进：没有到期过渡/计时器，状态与画面不变。
    session
        .advance_clock(Duration::from_millis(16))
        .expect("推进注入时钟");
    assert_eq!(session.state().count, 0);
    let after_clock = session.capture().expect("推进时钟后捕获");
    assert_eq!(
        testing::diff_images(&initial.image, &after_clock.image).diff_pixels,
        0,
        "无到期过渡时画面保持"
    );

    // 后台线程经 sender 投递消息：下一次 capture 前 update 重建，画面/状态变化。
    let sender = session.sender();
    std::thread::spawn(move || sender.send(Msg::Inc))
        .join()
        .expect("后台投递线程正常结束");
    let after_sender = session.capture().expect("后台消息后捕获");
    assert_eq!(session.state().count, 1);
    assert_eq!(session.state().log, vec![1]);
    assert!(testing::diff_images(&initial.image, &after_sender.image).diff_pixels > 0);
    assert_eq!(
        after_sender
            .geometry
            .node("/2/1")
            .expect("保存 Pressable")
            .border_box,
        save.border_box
    );

    // 悬停 → 按下 → 释放：指示点按 InteractionState 选 ACCENT_HOVER / DANGER_PRESSED / 回到悬停色；
    // 释放激活一次 → update/rebuild；状态与画面变化。
    let (sx, sy) = (
        save.border_box.origin.x + save.border_box.size.width / 2.0,
        save.border_box.origin.y + save.border_box.size.height / 2.0,
    );
    session
        .run_script(&testing::InputScript::new().hover(sx, sy))
        .expect("悬停脚本应成功");
    let hovered = session.capture().expect("悬停捕获");
    assert_eq!(
        pixel(&hovered.image, ind_center.0, ind_center.1),
        accent_hover,
        "悬停时内容闭包改选 ACCENT_HOVER"
    );
    assert_eq!(session.state().count, 1, "悬停不激活");
    session
        .run_script(&testing::InputScript::new().pointer_down(sx, sy))
        .expect("按下脚本应成功");
    let pressed = session.capture().expect("按下捕获");
    assert_eq!(
        pixel(&pressed.image, ind_center.0, ind_center.1),
        danger_pressed,
        "按下时内容闭包改选 DANGER_PRESSED"
    );
    assert_eq!(session.state().count, 1, "按下不激活（释放才激活）");
    session
        .run_script(&testing::InputScript::new().pointer_up(sx, sy))
        .expect("释放脚本应成功");
    let released = session.capture().expect("释放捕获");
    assert_eq!(session.state().count, 2, "释放激活一次 → update 生效");
    assert_eq!(session.state().log, vec![1, 2]);
    assert_eq!(
        pixel(&released.image, ind_center.0, ind_center.1),
        accent_hover,
        "释放后仍悬停：回到悬停色"
    );
    assert!(testing::diff_images(&after_sender.image, &released.image).diff_pixels > 0);
    assert_eq!(
        released
            .geometry
            .node("/2/1")
            .expect("保存 Pressable")
            .border_box,
        save.border_box,
        "状态变化不改变交互节点几何"
    );

    // 指针移到根空白区域（清掉悬停），再点击禁用按钮中心：disabled 不命中、不激活、不产生悬停/按下视觉。
    let (dx, dy) = (
        disabled.border_box.origin.x + disabled.border_box.size.width / 2.0,
        disabled.border_box.origin.y + disabled.border_box.size.height / 2.0,
    );
    let (bx, by) = (
        root.border_box.origin.x + root.border_box.size.width / 2.0,
        root.border_box.origin.y + root.border_box.size.height / 2.0,
    );
    session
        .run_script(&testing::InputScript::new().move_to(bx, by))
        .expect("移出脚本应成功");
    let blank = session.capture().expect("空白区域捕获");
    session
        .run_script(&testing::InputScript::new().click(dx, dy))
        .expect("禁用按钮点击脚本应成功");
    assert_eq!(session.state().blocked, 0, "disabled 不激活");
    assert_eq!(session.state().log, vec![1, 2]);
    let after_disabled = session.capture().expect("禁用按钮点击后捕获");
    assert_eq!(
        testing::diff_images(&blank.image, &after_disabled.image).diff_pixels,
        0,
        "禁用按钮不产生悬停/按下/激活视觉"
    );

    // 键盘：Tab 聚焦唯一启用的 Pressable（保存）；焦点环像素（外环 2dp + 间隔 2dp）；Enter 激活。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 脚本应成功");
    let focused = session.capture().expect("焦点捕获");
    let focus_rect = focused
        .geometry
        .node("/2/1")
        .expect("保存 Pressable")
        .border_box;
    let cy = focus_rect.origin.y + focus_rect.size.height / 2.0;
    assert_eq!(
        pixel(&focused.image, focus_rect.origin.x - 3.0, cy),
        ring,
        "外环（左缘外 3dp）为焦点环色"
    );
    assert_eq!(
        pixel(&focused.image, focus_rect.origin.x - 1.0, cy),
        ring_offset,
        "环与控件之间 2dp 间隔为 focus.ringoffset"
    );
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 脚本应成功");
    assert_eq!(session.state().count, 3, "Enter 激活保存按钮");
    assert_eq!(session.state().log, vec![1, 2, 3]);
    assert_eq!(session.state().blocked, 0);

    // 最终捕获：几何路径集合稳定、JSON 含交互内容身份路径。
    let last = session.capture().expect("最终捕获");
    assert_eq!(last.geometry.nodes().len(), initial.geometry.nodes().len());
    assert_eq!(
        last.geometry.node("/2/2/c/1").expect("禁用标签").border_box,
        geometry.node("/2/2/c/1").expect("禁用标签").border_box
    );
    assert!(last.geometry.to_json_string().contains("\"/2/1/c/1\""));
}
