//! 动效与反馈收尾真实窗口行为测试（减少动态效果；`ReducedMotion::Reduced`）：
//! Spinner 与 Progress 不定进度保持静态忙碌表达（旋转弧/强调段停在相位 0），时钟推进后区域像素不变；
//! 单测 `activity_motion_phase_drives_frames_and_reduced_motion_stays_static` 另核对 next_deadline 为 None。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    ControlSize, Element, HStack, Progress, SizeRule, Spinner, StatusTone, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{Frame, ManualClock, Theme, UiScale};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {}

#[derive(Clone, Default)]
struct State;

fn update(_state: &mut State, _message: Msg, _sender: &gelv_ui::MessageSender<Msg>) {}

fn view(_state: &State) -> Element<Msg> {
    let spinner = Spinner::new("加载中")
        .size(ControlSize::Md)
        .tone(StatusTone::Accent);
    let progress = Progress::new("上传进度")
        .indeterminate(true)
        .size(ControlSize::Md)
        .tone(StatusTone::Accent);
    Frame::<Msg>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_4)
        .gap(tokens::SPACE_4)
        .background(tokens::BG_CANVAS)
        .child(
            HStack::<Msg>::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .gap(tokens::SPACE_4)
                .child(spinner)
                .child(progress),
        )
        .into()
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn pixel_rgb(image: &CapturedImage, x: u32, y: u32) -> [u8; 3] {
    let pixel = image.pixel(x, y).expect("像素坐标落在图像内");
    [pixel[0], pixel[1], pixel[2]]
}

fn probe(capture: &ViewCapture, dp_x: f64, dp_y: f64) -> [u8; 3] {
    let scale = f64::from(capture.geometry.ui_scale());
    pixel_rgb(
        &capture.image,
        (dp_x * scale).round() as u32,
        (dp_y * scale).round() as u32,
    )
}

fn node_rect(capture: &ViewCapture, path: &str) -> Rect {
    capture
        .geometry
        .node(path)
        .unwrap_or_else(|| panic!("缺少几何路径 {path}"))
        .border_box
}

fn region_same(left: &CapturedImage, right: &CapturedImage, rect: Rect, scale: f64) -> bool {
    let x0 = (rect.origin.x * scale).round().max(0.0) as u32;
    let y0 = (rect.origin.y * scale).round().max(0.0) as u32;
    let x1 = ((rect.origin.x + rect.size.width) * scale).round() as u32;
    let y1 = ((rect.origin.y + rect.size.height) * scale).round() as u32;
    for y in y0..y1.min(left.height()) {
        for x in x0..x1.min(left.width()) {
            if pixel_rgb(left, x, y) != pixel_rgb(right, x, y) {
                return false;
            }
        }
    }
    true
}

#[test]
fn reduced_motion_keeps_spinner_and_indeterminate_progress_static() {
    let host_theme = gelv_ui::testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题");
    let accent = rgb(&host_theme, tokens::ACCENT_DEFAULT);
    let bg_subtle = rgb(&host_theme, tokens::BG_SUBTLE);
    let border_subtle = rgb(&host_theme, tokens::BORDER_SUBTLE);
    let canvas = rgb(&host_theme, tokens::BG_CANVAS);
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        State,
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    let scale = f64::from(initial.geometry.ui_scale());
    let spinner = node_rect(&initial, "/0/0/c");
    let track = node_rect(&initial, "/0/1/c/0");
    let center_x = spinner.origin.x + spinner.size.width / 2.0;
    let center_y = spinner.origin.y + spinner.size.height / 2.0;
    // 静态轨道环（border.subtle）+ 中心点（强调色）+ 相位 0 的静态强调弧（右上象限）。
    assert_eq!(
        probe(&initial, spinner.origin.x + 1.0, center_y),
        border_subtle,
        "Spinner 静态轨道环"
    );
    assert_eq!(
        probe(&initial, center_x, center_y),
        accent,
        "Spinner 中心点"
    );
    let diagonal = 9.0 * std::f64::consts::FRAC_1_SQRT_2;
    let arc_probe = (center_x + diagonal, center_y - diagonal);
    assert_eq!(
        probe(&initial, arc_probe.0, arc_probe.1),
        accent,
        "减少动态效果下静态强调弧仍可见（相位 0 右上象限）"
    );
    assert_eq!(
        probe(&initial, spinner.origin.x + 5.0, center_y),
        canvas,
        "Spinner 轨道环内为画布"
    );
    // 不定进度：静态强调段在左端 1/3，右侧为轨道底色。
    let mid_y = track.origin.y + track.size.height / 2.0;
    assert_eq!(
        probe(&initial, track.origin.x + track.size.width * 0.10, mid_y),
        accent,
        "不定进度静态强调段（相位 0 左端 1/3）"
    );
    assert_eq!(
        probe(&initial, track.origin.x + track.size.width * 0.80, mid_y),
        bg_subtle,
        "不定进度静态轨道底色"
    );
    // 时钟推进 60ms（全动效下会转动/滑动）：减少动态效果下两区域逐像素不变。
    session
        .advance_clock(Duration::from_millis(60))
        .expect("推进 60ms");
    let later = session.capture().expect("60ms 后捕获");
    assert!(
        region_same(&initial.image, &later.image, spinner, scale),
        "减少动态效果下 Spinner 不转动（区域像素不变）"
    );
    assert!(
        region_same(&initial.image, &later.image, track, scale),
        "减少动态效果下不定进度不滑动（区域像素不变）"
    );
    assert_eq!(
        probe(&later, arc_probe.0, arc_probe.1),
        accent,
        "静态强调弧保持可见"
    );
    drop(session);
}
