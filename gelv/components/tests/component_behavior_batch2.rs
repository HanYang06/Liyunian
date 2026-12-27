//! 批 2 输入组件真实窗口行为测试（Checkbox/Switch/RadioGroup；ViewSession + 运行时 interaction 挂载）：
//! 点击切换/像素与几何、indeterminate 激活为 true、disabled 不激活、invalid 不阻止交互、RadioGroup roving
//! FollowFocus 方向键移动即选中（一次 on_change、跳过禁用项、首尾环绕）、点击选择、已选项不取消、禁用组/项。
//! 一个测试二进制只启动一次 GPUI 应用：场景在同一 ViewSession 内按视图模式切换复用窗口。
//! TextField/TextArea 的文本输入行为依赖尚未合入的文本输入运行时接线（当前 CPU 样例/映射已覆盖），见过程记录。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::similar_names,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Box, Checkbox, ControlSize, Element, RadioGroup, RadioGroupDirection, RadioOption, SizeRule,
    Switch, VStack, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{CapturedImage, InputScript, ViewGeometry, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMode {
    Main,
    Indeterminate,
    Disabled,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    View(ViewMode),
    Check(bool),
    AutoSave(bool),
    Digest(u8),
}

#[derive(Clone)]
struct AppState {
    mode: ViewMode,
    checked: bool,
    auto_save: bool,
    digest: Option<u8>,
    log: Vec<&'static str>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: ViewMode::Main,
            checked: false,
            auto_save: false,
            digest: Some(0),
            log: Vec::new(),
        }
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::View(mode) => {
            state.mode = mode;
            state.checked = false;
            state.auto_save = false;
            state.digest = Some(0);
            state.log.clear();
        }
        Msg::Check(checked) => {
            state.checked = checked;
            state
                .log
                .push(if checked { "check:true" } else { "check:false" });
        }
        Msg::AutoSave(on) => {
            state.auto_save = on;
            state
                .log
                .push(if on { "switch:true" } else { "switch:false" });
        }
        Msg::Digest(value) => {
            state.digest = Some(value);
            state.log.push(match value {
                0 => "radio:0",
                1 => "radio:1",
                _ => "radio:other",
            });
        }
    }
}

fn top_spacer() -> Element<Msg> {
    Box::new()
        .height(SizeRule::fixed(tokens::SPACE_5))
        .width(SizeRule::fixed(tokens::SPACE_5))
        .into()
}

/// 主场景：Checkbox / Switch / RadioGroup（纵向；选中 0；选项 2 禁用；描述 + 必填标记）。
fn main_scene(state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(top_spacer())
        .child(
            Checkbox::new("接收通知")
                .checked(state.checked)
                .indeterminate(false)
                .size(ControlSize::Md)
                .on_change(Msg::Check),
        )
        .child(
            Switch::new("自动保存")
                .checked(state.auto_save)
                .size(ControlSize::Md)
                .on_change(Msg::AutoSave),
        )
        .child(
            RadioGroup::new(
                "摘要频率",
                state.digest,
                [
                    RadioOption::new(0_u8, "每天"),
                    RadioOption::new(1_u8, "每周"),
                    RadioOption::new(2_u8, "关闭").disabled(true),
                ],
            )
            .description("选择摘要发送频率")
            .required(true)
            .direction(RadioGroupDirection::Vertical)
            .size(ControlSize::Md)
            .on_change(Msg::Digest),
        )
        .into()
}

fn view(state: &AppState) -> Element<Msg> {
    match state.mode {
        ViewMode::Main => main_scene(state),
        ViewMode::Indeterminate => VStack::<Msg>::new()
            .gap(tokens::SPACE_3)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(top_spacer())
            .child(
                Checkbox::new("部分选中")
                    .checked(state.checked)
                    .indeterminate(!state.checked)
                    .size(ControlSize::Lg)
                    .on_change(Msg::Check),
            )
            .into(),
        ViewMode::Disabled => VStack::<Msg>::new()
            .gap(tokens::SPACE_3)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(top_spacer())
            .child(
                Checkbox::new("禁用的复选")
                    .disabled(true)
                    .size(ControlSize::Md)
                    .on_change(Msg::Check),
            )
            .child(
                Switch::new("禁用的开关")
                    .disabled(true)
                    .size(ControlSize::Md)
                    .on_change(Msg::AutoSave),
            )
            .child(
                RadioGroup::new(
                    "禁用的频率",
                    state.digest,
                    [
                        RadioOption::new(0_u8, "每天"),
                        RadioOption::new(1_u8, "每周"),
                        RadioOption::new(2_u8, "关闭").disabled(true),
                    ],
                )
                .disabled(true)
                .required(true)
                .direction(RadioGroupDirection::Vertical)
                .on_change(Msg::Digest),
            )
            .into(),
        ViewMode::Invalid => VStack::<Msg>::new()
            .gap(tokens::SPACE_3)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(top_spacer())
            .child(
                Checkbox::new("必选的复选")
                    .checked(state.checked)
                    .invalid(true)
                    .size(ControlSize::Md)
                    .on_change(Msg::Check),
            )
            .child(
                Switch::new("无效的开关")
                    .checked(state.auto_save)
                    .invalid(true)
                    .size(ControlSize::Md)
                    .on_change(Msg::AutoSave),
            )
            .child(
                RadioGroup::new(
                    "必选的频率",
                    state.digest,
                    [
                        RadioOption::new(0_u8, "每天"),
                        RadioOption::new(1_u8, "每周"),
                    ],
                )
                .description("请选择一项")
                .error(Some("请选择摘要频率".to_owned()))
                .required(true)
                .direction(RadioGroupDirection::Vertical)
                .on_change(Msg::Digest),
            )
            .into(),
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

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let x = x.round().max(0.0) as u32;
    let y = y.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

/// 从 ViewGeometry 的节点中心取点击坐标（UiScale::ONE：dp 即捕获像素）。
fn center(geometry: &ViewGeometry, path: &str) -> (f64, f64) {
    let rect = geometry
        .node(path)
        .unwrap_or_else(|| panic!("缺少几何路径 {path}"))
        .border_box;
    (
        rect.origin.x + rect.size.width / 2.0,
        rect.origin.y + rect.size.height / 2.0,
    )
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

/// 切到空白指针位置（清掉悬停），避免悬停颜色影响像素探针。
const BLANK: (f64, f64) = (1200.0, 700.0);

fn switch(session: &mut ViewSession<AppState, Msg>, mode: ViewMode) -> ViewGeometry {
    session.sender().send(Msg::View(mode));
    let _ = session.capture().expect("切换视图后捕获");
    run(session, InputScript::new().move_to(BLANK.0, BLANK.1));
    session.capture().expect("切到空白后捕获").geometry
}

#[test]
fn checkbox_switch_radio_group_behave_over_real_window_input_and_pixels() {
    let host_theme = theme();
    let accent = rgb(&host_theme, tokens::ACCENT_DEFAULT);
    let bg_surface = rgb(&host_theme, tokens::BG_SURFACE);
    let bg_subtle = rgb(&host_theme, tokens::BG_SUBTLE);
    let bg_disabled = rgb(&host_theme, tokens::BG_DISABLED);
    let mark = rgb(&host_theme, tokens::TEXT_ONACCENT);
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) 主场景：几何身份路径与初始像素 ===== =>
    let initial = session.capture().expect("初始捕获");
    assert!(session.state().log.is_empty());
    let geometry = initial.geometry.clone();
    // 根 VStack /；占位 /0；Checkbox /1（内容 /1/c，指示器 /1/c/0，标签 /1/c/1）；
    // Switch /2（内容 /2/c，轨道 /2/c/0，滑块 /2/c/0/0，标签 /2/c/1）；
    // RadioGroup 字段根 /3（标签行 /3/0、组 /3/1（内容 /3/1/c、选项 0..2）、消息区 /3/2）。
    for path in [
        "/1",
        "/1/c",
        "/1/c/0",
        "/1/c/1",
        "/2",
        "/2/c",
        "/2/c/0",
        "/2/c/0/0",
        "/2/c/1",
        "/3",
        "/3/0",
        "/3/0/0",
        "/3/0/1",
        "/3/1",
        "/3/1/c",
        "/3/1/c/0",
        "/3/1/c/0/c",
        "/3/1/c/0/c/0",
        "/3/1/c/0/c/0/0",
        "/3/1/c/0/c/1",
        "/3/1/c/1",
        "/3/1/c/1/c/0",
        "/3/1/c/2",
        "/3/2",
    ] {
        assert!(geometry.node(path).is_some(), "缺少几何路径 {path}");
    }
    assert!(
        geometry.node("/3/1/c/2/c").is_some(),
        "禁用选项仍在几何/语义树中"
    );
    // 初始像素：Checkbox 指示器中心 = 表面色（未选）；Switch 轨道中心 = bg.subtle（未选）；
    // RadioGroup 选项 0（选中）指示器中心 = accent 内点；选项 1（未选）中心 = 表面色。
    let (check_x, check_y) = center(&initial.geometry, "/1/c/0");
    let (switch_x, switch_y) = center(&initial.geometry, "/2/c/0");
    let (radio0_x, radio0_y) = center(&initial.geometry, "/3/1/c/0/c/0");
    let (radio1_x, radio1_y) = center(&initial.geometry, "/3/1/c/1/c/0");
    assert_eq!(
        pixel(&initial.image, check_x, check_y),
        bg_surface,
        "未选复选指示器中心"
    );
    assert_eq!(
        pixel(&initial.image, switch_x, switch_y),
        bg_subtle,
        "关闭开关轨道中心"
    );
    assert_eq!(
        pixel(&initial.image, radio0_x, radio0_y),
        accent,
        "选中单选项内点"
    );
    assert_eq!(
        pixel(&initial.image, radio1_x, radio1_y),
        bg_surface,
        "未选单选项中心"
    );

    // ===== 2) Checkbox：点击切换 → on_change(next) 消息 → update/rebuild；像素/画面变化 ===== =>
    let (cx, cy) = center(&initial.geometry, "/1");
    run(&mut session, InputScript::new().click(cx, cy));
    let after_check = session.capture().expect("复选点击后捕获");
    assert!(session.state().checked);
    assert_eq!(session.state().log, vec!["check:true"]);
    assert!(testing_diff(&initial.image, &after_check.image));
    let (ix, iy) = center(&after_check.geometry, "/1/c/0");
    assert_eq!(
        pixel(&after_check.image, ix, iy),
        mark,
        "选中复选中心为勾选标记色"
    );
    assert!(
        after_check.geometry.node("/1/c/0/0").is_some(),
        "选中后出现圆点标记"
    );
    run(&mut session, InputScript::new().click(cx, cy));
    run(&mut session, InputScript::new().move_to(BLANK.0, BLANK.1));
    let after_uncheck = session.capture().expect("复选再次点击后捕获");
    assert!(!session.state().checked);
    assert_eq!(session.state().log, vec!["check:true", "check:false"]);
    assert_eq!(
        pixel(&after_uncheck.image, ix, iy),
        bg_surface,
        "取消后回到表面色"
    );

    // ===== 3) Switch：点击切换（on_change(!checked)）→ update/rebuild；轨道像素 ===== =>
    let (sx, sy) = center(&initial.geometry, "/2");
    run(&mut session, InputScript::new().click(sx, sy));
    run(&mut session, InputScript::new().move_to(BLANK.0, BLANK.1));
    let switch_on = session.capture().expect("开关打开后捕获");
    assert!(session.state().auto_save);
    assert_eq!(
        session.state().log,
        vec!["check:true", "check:false", "switch:true"]
    );
    let (tx, ty) = center(&switch_on.geometry, "/2/c/0");
    assert_eq!(
        pixel(&switch_on.image, tx, ty),
        accent,
        "打开开关轨道中心 accent"
    );
    // 点击期间悬停着轨道（hover）时是 accent.hover；指针移开后为 accent.default。
    run(&mut session, InputScript::new().click(sx, sy));
    run(&mut session, InputScript::new().move_to(BLANK.0, BLANK.1));
    let switch_off = session.capture().expect("开关关闭后捕获");
    assert!(!session.state().auto_save);
    assert_eq!(session.state().log.last().copied(), Some("switch:false"));
    assert_eq!(
        pixel(&switch_off.image, tx, ty),
        bg_subtle,
        "关闭开关轨道中心 bg.subtle"
    );

    // ===== 4) RadioGroup：点击选中项不取消/不发消息；点击其它项发一次；禁用项不响应 ===== =>
    let (r0x, r0y) = center(&initial.geometry, "/3/1/c/0");
    let (r1x, r1y) = center(&initial.geometry, "/3/1/c/1");
    let (r2x, r2y) = center(&initial.geometry, "/3/1/c/2");
    let log_before = session.state().log.clone();
    run(&mut session, InputScript::new().click(r0x, r0y));
    let after_selected_click = session.capture().expect("点击已选项捕获");
    assert_eq!(
        session.state().log,
        log_before,
        "点击已选中项不取消、不发消息"
    );
    assert_eq!(session.state().digest, Some(0));
    // 点击选项 1：发一次 radio:1；指示器内点移动。
    run(&mut session, InputScript::new().click(r1x, r1y));
    run(&mut session, InputScript::new().move_to(BLANK.0, BLANK.1));
    let after_r1 = session.capture().expect("点击选项 1 后捕获");
    assert_eq!(session.state().digest, Some(1));
    assert_eq!(session.state().log.last().copied(), Some("radio:1"));
    assert_eq!(session.state().log.len(), log_before.len() + 1);
    assert!(testing_diff(&after_selected_click.image, &after_r1.image));
    let (i0x, i0y) = center(&after_r1.geometry, "/3/1/c/0/c/0");
    let (i1x, i1y) = center(&after_r1.geometry, "/3/1/c/1/c/0");
    let (i2x, i2y) = center(&after_r1.geometry, "/3/1/c/2/c/0");
    assert_eq!(
        pixel(&after_r1.image, i0x, i0y),
        bg_surface,
        "旧选中项内点消失"
    );
    assert_eq!(pixel(&after_r1.image, i1x, i1y), accent, "新选中项出现内点");
    assert_eq!(
        pixel(&after_r1.image, i2x, i2y),
        bg_disabled,
        "禁用项无内点（bg.disabled 指示器）"
    );
    // 点击禁用选项 2 与再次点击已选中的选项 1：均不发消息、不取消。
    let log_before_disabled = session.state().log.clone();
    run(
        &mut session,
        InputScript::new().click(r2x, r2y).click(r1x, r1y),
    );
    assert_eq!(
        session.state().log,
        log_before_disabled,
        "禁用项/已选项点击不发消息"
    );
    assert_eq!(session.state().digest, Some(1));

    // ===== 5) RadioGroup roving：指针点击已选 0 聚焦组内；方向键 FollowFocus 移动即选中 ===== =>
    // 先回到选中 0（点击选项 0，发 radio:0），再测方向键；禁用项 2 在 1 之后被跳过并首尾环绕。
    run(&mut session, InputScript::new().click(r0x, r0y));
    assert_eq!(session.state().digest, Some(0));
    let log_len = session.state().log.len();
    run(&mut session, InputScript::new().key("right"));
    assert_eq!(session.state().digest, Some(1), "Right：0→1 并选中");
    assert_eq!(
        session.state().log.len(),
        log_len + 1,
        "移动即选中发一次 on_change"
    );
    assert_eq!(session.state().log.last().copied(), Some("radio:1"));
    run(&mut session, InputScript::new().key("right"));
    assert_eq!(
        session.state().digest,
        Some(0),
        "Right：1→跳过禁用 2→环绕到 0"
    );
    assert_eq!(session.state().log.len(), log_len + 2);
    assert_eq!(session.state().log.last().copied(), Some("radio:0"));
    run(&mut session, InputScript::new().key("left"));
    assert_eq!(
        session.state().digest,
        Some(1),
        "Left：0→跳过禁用 2→环绕到 1"
    );
    assert_eq!(session.state().log.len(), log_len + 3);
    run(&mut session, InputScript::new().key("down"));
    assert_eq!(
        session.state().digest,
        Some(0),
        "Down 与 Right 同义（跳过禁用 2 环绕）"
    );
    assert_eq!(session.state().log.len(), log_len + 4);

    // ===== 6) Indeterminate：Mixed 视觉；激活约定 on_change(true) ===== =>
    let ind_geometry = switch(&mut session, ViewMode::Indeterminate);
    let indent = session.capture().expect("混合场景捕获");
    assert!(session.state().log.is_empty());
    assert!(
        ind_geometry.node("/1/c/0/0").is_some(),
        "混合态显示横条标记"
    );
    let (mx, my) = center(&indent.geometry, "/1/c/0");
    assert_eq!(pixel(&indent.image, mx, my), mark, "混合态中心为标记色");
    let (ix, iy) = center(&indent.geometry, "/1");
    run(&mut session, InputScript::new().click(ix, iy));
    let after_indeterminate = session.capture().expect("混合激活后捕获");
    assert!(
        session.state().checked,
        "indeterminate 激活约定 on_change(true)"
    );
    assert_eq!(session.state().log, vec!["check:true"]);
    assert!(testing_diff(&indent.image, &after_indeterminate.image));

    // ===== 7) Disabled：点击/键盘都不激活、不发消息 ===== =>
    let disabled_geometry = switch(&mut session, ViewMode::Disabled);
    let disabled_initial = session.capture().expect("禁用场景捕获");
    let (dcx, dcy) = center(&disabled_geometry, "/1");
    let (dsx, dsy) = center(&disabled_geometry, "/2");
    let (dr1x, dr1y) = center(&disabled_geometry, "/3/1/c/1");
    run(
        &mut session,
        InputScript::new()
            .click(dcx, dcy)
            .click(dsx, dsy)
            .click(dr1x, dr1y)
            .key("tab")
            .key("right")
            .key("enter")
            .key("space"),
    );
    let disabled_after = session.capture().expect("禁用交互后捕获");
    assert!(
        session.state().log.is_empty(),
        "禁用组件点击/键盘不产生消息"
    );
    assert!(!session.state().checked);
    assert!(!session.state().auto_save);
    assert_eq!(session.state().digest, Some(0));
    assert!(!testing_diff(
        &disabled_initial.image,
        &disabled_after.image
    ));

    // ===== 8) Invalid：错误取代说明、invalid 指示；invalid 不阻止交互 ===== =>
    let invalid_geometry = switch(&mut session, ViewMode::Invalid);
    let invalid_initial = session.capture().expect("无效场景捕获");
    // RadioGroup 消息区变成错误行（图标 + 错误文字）：/3/2 为 HStack，/3/2/1 为 error Text。
    assert!(
        invalid_geometry.node("/3/2/1").is_some(),
        "错误取代说明渲染错误文本"
    );
    assert!(
        invalid_geometry.node("/3/2/0").is_some(),
        "错误行含装饰错误图标槽"
    );
    assert_eq!(session.state().digest, Some(0));
    let (vx, vy) = center(&invalid_geometry, "/1");
    run(&mut session, InputScript::new().click(vx, vy));
    let invalid_after = session.capture().expect("无效复选点击后捕获");
    assert!(
        session.state().checked,
        "invalid 不阻止激活（父层校验回来）"
    );
    assert_eq!(session.state().log, vec!["check:true"]);
    assert!(testing_diff(&invalid_initial.image, &invalid_after.image));
}

/// 两个捕获图像是否存在像素差异（不依赖 testing 模块的 diff 细节）。
fn testing_diff(left: &CapturedImage, right: &CapturedImage) -> bool {
    if left.width() != right.width() || left.height() != right.height() {
        return true;
    }
    for y in 0..left.height() {
        for x in 0..left.width() {
            if left.pixel(x, y) != right.pixel(x, y) {
                return true;
            }
        }
    }
    false
}
