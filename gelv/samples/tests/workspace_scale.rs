//! 工作区样例的真实窗口缩放/深色测试（`samples::workspace`，Dark + 有效 UiScale 2.0）：
//! 系统缩放 125% × UiScale 2.0 → 可用宽度 800dp，`Adaptive` 选 Medium 两栏（导航 + 内容，无详情栏）；
//! 语义 bounds 是物理像素（= dp × UiScale），点击坐标按 dp 换算；核对 200% 下的按钮高度（物理像素）、
//! Dark 主题的主按钮表面色与面板切换。一个测试二进制只启动一次 GPUI 应用。
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_components::tokens;
use gelv_samples::samples::workspace::{
    self, WorkspaceEvent, WorkspaceMsg, WorkspacePanel, WorkspaceState,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{NodeSnapshot, PixelBounds, Role, Snapshot};
use gelv_ui::testing::{self, CapturedImage, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

const UI_SCALE: f64 = 2.0;

fn view(state: &WorkspaceState) -> gelv_components::Element<WorkspaceMsg> {
    workspace::view(state)
}

fn update(
    state: &mut WorkspaceState,
    message: WorkspaceMsg,
    _sender: &MessageSender<WorkspaceMsg>,
) {
    workspace::update(state, message);
}

fn semantics(capture: &ViewCapture) -> &Snapshot {
    capture.semantics.as_ref().expect("样例应有语义快照")
}

fn find<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> Option<&'a NodeSnapshot> {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
}

fn node<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> &'a NodeSnapshot {
    find(snapshot, role, name).unwrap_or_else(|| {
        panic!(
            "语义树缺少 {role:?} \"{name}\"；现有节点: {:?}",
            snapshot
                .nodes()
                .iter()
                .map(|node| (node.role, node.name.clone()))
                .collect::<Vec<_>>()
        )
    })
}

fn bounds(node: &NodeSnapshot, what: &str) -> PixelBounds {
    node.bounds
        .unwrap_or_else(|| panic!("{what} 应有语义 bounds"))
}

/// 语义 bounds（物理像素）→ 点击坐标（dp）：物理像素 = dp × UiScale。
fn center_dp(bounds: PixelBounds) -> (f64, f64) {
    (
        (bounds.x + bounds.width / 2.0) / UI_SCALE,
        (bounds.y + bounds.height / 2.0) / UI_SCALE,
    )
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

#[track_caller]
fn rgb_close(actual: [u8; 3], expected: [u8; 3], tolerance: u8, context: &str) {
    let delta = actual
        .iter()
        .zip(expected.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(
        delta <= tolerance,
        "{context}: 实际 {actual:?} 期望 {expected:?}（容差 {tolerance}，差 {delta}）"
    );
}

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let value = image
        .pixel(x.round().max(0.0) as u32, y.round().max(0.0) as u32)
        .expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

#[test]
fn workspace_dark_200_percent_medium_two_column_layout_and_primary_button_color() {
    let theme = testing::repository_theme(ThemeProfile::Dark).expect("仓库真实深色主题");
    let ui_scale = UiScale::new(2.0).expect("有效缩放 2.0");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme.clone(),
        ui_scale,
        ReducedMotion::Full,
        Arc::clone(&clock),
        WorkspaceState::default(),
        view,
        update,
    )
    .expect("工作区样例（Dark@200%）应能打开真实窗口并稳定首帧");
    let accent = rgb_of(&theme, tokens::ACCENT_DEFAULT);
    let initial = session.capture().expect("初始捕获");
    {
        let snapshot = semantics(&initial);
        assert_eq!(
            initial.geometry.ui_scale(),
            2.0,
            "ViewGeometry 报告有效 UiScale 2.0"
        );
        // 800dp 可用宽 → Medium：导航 ListItem + 主标题存在，详情栏不挂载。
        let nav = node(snapshot, Role::ListItem, "收件箱");
        assert_eq!(nav.states.selected, Some(true));
        let nav_b = bounds(nav, "200% 导航行");
        let main_b = bounds(node(snapshot, Role::Text, "收件箱"), "200% 主标题");
        assert!(
            nav_b.x + nav_b.width <= main_b.x,
            "Medium 导航在内容左侧：{nav_b:?} vs {main_b:?}"
        );
        // 200% 物理像素：800dp 视口的导航栏第一占比 22% ≈ 176dp = 352px，主内容从约 352px 之后开始。
        assert!(
            main_b.x >= 340.0 && main_b.x <= 560.0,
            "200% 下 22% 导航栏后的主内容起点应约在 352–460 物理像素（x={}）",
            main_b.x
        );
        let divider = node(snapshot, Role::Separator, "调整导航栏宽度");
        let divider_b = bounds(divider, "200% 导航分隔条");
        assert!(
            divider_b.x >= 300.0 && divider_b.x <= 420.0,
            "200% 下导航分隔条应位于约 176dp=352px（x={}）",
            divider_b.x
        );
        assert!(
            find(snapshot, Role::Separator, "调整详情栏宽度").is_none(),
            "Medium 无详情分隔条"
        );
        assert!(find(snapshot, Role::Button, "转发").is_none());
        assert!(find(snapshot, Role::Button, "回复").is_none());
        assert_eq!(
            initial.image.width(),
            1600,
            "窗口逻辑视口 1280 逻辑像素 × 系统缩放 1.25 = 1600 物理像素"
        );
    }

    // 点击导航「待办」（坐标 = 物理 bounds 中心 / 2.0）→ 待办面板带 primary「新建待办」。
    let (x, y) = {
        let snapshot = semantics(&initial);
        center_dp(bounds(
            node(snapshot, Role::ListItem, "待办"),
            "200% 待办导航行",
        ))
    };
    session
        .run_script(&InputScript::new().click(x, y))
        .expect("200% 点击 待办");
    assert_eq!(session.state().panel, WorkspacePanel::Todos);
    assert_eq!(
        session.state().log,
        vec![WorkspaceEvent::Panel(WorkspacePanel::Todos)]
    );
    let todos = session.capture().expect("待办捕获");
    assert!(
        testing::diff_images(&initial.image, &todos.image).diff_pixels > 0,
        "切到待办面板后画面变化"
    );
    {
        let snapshot = semantics(&todos);
        node(snapshot, Role::Text, "今日待办");
        let new_todo = node(snapshot, Role::Button, "新建待办");
        let new_b = bounds(new_todo, "200% 新建待办按钮");
        // ControlSize::Sm 高度 size.control.sm = 28dp → 200% 下 56 物理像素。
        assert!(
            (new_b.height - 56.0).abs() <= 4.0,
            "200% 下 Sm 按钮高度应约 56 物理像素（实际 {}）",
            new_b.height
        );
        // Dark 主题 primary 按钮表面 = accent.default；在按钮内左侧取样（避开文字与圆角）。
        let swatch = pixel(&todos.image, new_b.x + 14.0, new_b.y + new_b.height / 2.0);
        rgb_close(
            swatch,
            accent,
            3,
            "Dark@200% 新建待办按钮表面为 accent.default",
        );
        let (bx, by) = center_dp(new_b);
        session
            .run_script(&InputScript::new().click(bx, by))
            .expect("200% 点击 新建待办");
    }
    assert_eq!(
        session.state().log.last().copied(),
        Some(WorkspaceEvent::NewTodo)
    );
}
