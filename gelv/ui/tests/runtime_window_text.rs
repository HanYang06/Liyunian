//! `ViewHost` 真实窗口集成测试（Text 根）：公开 `Text` → 排版核心（`TextMeasure`/`TextLayout`）→
//! `TextScene`/`Node::Text` 逐簇绘制与消息驱动重建（换文案后画面变化）。
//!
//! 本文件只启动一次真实 GPUI 会话（一个二进制一次 `application().run`）。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::float_cmp
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewRunStep};
use gelv_ui::{Element, ManualClock, Text, Theme, UiScale, tokens};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

#[derive(Default)]
struct State {
    count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
}

fn view(state: &State) -> Element<Msg> {
    let text = if state.count == 0 {
        Text::body("Hello, 理与念！Typography 2026")
    } else {
        Text::title("Changed 改变").tone(gelv_ui::TextTone::Danger)
    };
    Element::from(text)
}

/// 统计与背景参考像素差异明显的像素数（墨迹 / 文本字形）。
fn ink_count(image: &CapturedImage, background: [u8; 3]) -> usize {
    let mut count = 0usize;
    let width = image.width();
    let height = image.height();
    for y in 0..height.min(400) {
        for x in 0..width {
            let pixel = image.pixel(x, y).expect("像素在图像内");
            let delta = pixel[0]
                .abs_diff(background[0])
                .max(pixel[1].abs_diff(background[1]))
                .max(pixel[2].abs_diff(background[2]));
            if delta > 40 {
                count += 1;
            }
        }
    }
    count
}

fn differing_pixels(left: &CapturedImage, right: &CapturedImage) -> usize {
    assert_eq!(
        (left.width(), left.height()),
        (right.width(), right.height())
    );
    let mut count = 0usize;
    for y in 0..left.height().min(400) {
        for x in 0..left.width() {
            let a = left.pixel(x, y).expect("像素在图像内");
            let b = right.pixel(x, y).expect("像素在图像内");
            let delta = a[0]
                .abs_diff(b[0])
                .max(a[1].abs_diff(b[1]))
                .max(a[2].abs_diff(b[2]));
            if delta > 30 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn view_host_paints_public_text_root_and_rebuilds_on_message() {
    let host_theme = theme();
    let steps = vec![
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("initial".to_string()),
        ViewRunStep::Send(Msg::Inc),
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("changed".to_string()),
        ViewRunStep::AdvanceClock(Duration::from_millis(50)),
        ViewRunStep::WaitIdle,
        ViewRunStep::CloseWindow,
    ];
    let report = testing::run_view_script(
        host_theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State::default(),
        view,
        |state: &mut State, message: Msg, _sender: &gelv_ui::MessageSender<Msg>| match message {
            Msg::Inc => state.count += 1,
        },
        steps,
    )
    .expect("Text 根视图宿主会话成功");
    let state = report.state.expect("状态取回");
    assert_eq!(state.count, 1);
    assert_eq!(report.captures.len(), 2);
    let initial = &report.captures[0].image;
    let changed = &report.captures[1].image;
    // 背景参考取窗口右下角（文本只画在左上角区域，右下角必为空白背景）。
    let reference = initial
        .pixel(initial.width() - 8, initial.height() - 8)
        .expect("右下角像素存在");
    let background = [reference[0], reference[1], reference[2]];
    let ink_initial = ink_count(initial, background);
    let ink_changed = ink_count(changed, background);
    assert!(
        ink_initial > 100,
        "Text 根应画出真实字形墨迹（{ink_initial} 像素）"
    );
    assert!(ink_changed > 100, "换文案后仍有墨迹（{ink_changed} 像素）");
    let changed_pixels = differing_pixels(initial, changed);
    assert!(
        changed_pixels > 30,
        "消息驱动重建后画面文案变化（{changed_pixels} 个像素不同）"
    );
    // 空闲/推进时钟不产生帧（无过渡/计时器）。
    assert_eq!(report.steps[0].frames_after, report.steps[0].frames_before);
    assert_eq!(report.steps[6].frames_after, report.steps[6].frames_before);
    assert_eq!(report.steps[5].frames_after, report.steps[5].frames_before);
    assert!(
        report.steps[3].frames_after == report.steps[2].frames_after
            || report.steps[3].frames_after >= report.steps[2].frames_after
    );
    let _ = tokens::TEXT_PRIMARY;
}
