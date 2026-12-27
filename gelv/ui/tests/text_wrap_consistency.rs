//! 文本测量与绘制一致性真实窗口测试（`ViewSession` + `UiScale::ONE`，125% 显示下有效缩放仍为 1.0 dp/物理像素口径）：
//! 四角色单行文本（body/caption/heading/label）、中英混排、长 body 单行、窄盒 Word 折行、NoWrap/Ellipsis、
//! max_lines、Pressable 内容闭包内文本、TextInput 多行占位/输入文本、ScrollArea 裁剪内的文本。
//! 断言同时检查布局盒高度（测量）与盒外是否出现第二行墨迹（绘制），覆盖「测量单行但绘制末字折行」缺陷。
//! 一个测试二进制只启动一次 GPUI 应用：所有场景在同一 `ViewSession` 内按模式切换复用同一窗口。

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

use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{
    Box, Element, HStack, ManualClock, MessageSender, Pressable, ScrollArea, ScrollBarVisibility,
    ScrollState, SizeRule, Text, TextInput, TextInputState, TextOverflow, TextWrap, Theme, UiScale,
    VStack, tokens,
};

const LONG_BODY: &str = "晨光穿过窗棂落在书页上";
const MIXED_BODY: &str = "Selected 已选 label";
const PLACEHOLDER: &str = "请输入正文内容示例";
const INPUT_TEXT: &str = "已选内容较长需要换行显示";

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("themes"),
        &adapter,
    );
    Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Roles,
    Wrap,
    PressableText,
    Inputs,
    ScrollClip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Mode(Mode),
    Noop,
}

#[derive(Clone)]
struct AppState {
    mode: Mode,
    scroll: ScrollState,
    input_empty: TextInputState,
    input_text: TextInputState,
}

impl Default for AppState {
    fn default() -> Self {
        let input_text = TextInputState::multiline();
        input_text.set_text(INPUT_TEXT);
        Self {
            mode: Mode::Roles,
            scroll: ScrollState::new(),
            input_empty: TextInputState::multiline(),
            input_text,
        }
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    if let Msg::Mode(mode) = message {
        state.mode = mode;
    }
}

fn spacer(
    width: gelv_token::Token<gelv_token::Length>,
    height: gelv_token::Token<gelv_token::Length>,
) -> Element<Msg> {
    Element::from(
        Box::new()
            .width(SizeRule::fixed(width))
            .height(SizeRule::fixed(height)),
    )
}

fn row(role_text: Element<Msg>) -> Element<Msg> {
    Element::from(
        HStack::new()
            .height(SizeRule::fixed(tokens::SPACE_9))
            .child(spacer(tokens::SPACE_8, tokens::SPACE_9))
            .child(role_text),
    )
}

fn fixed_box(text: Element<Msg>) -> Element<Msg> {
    Element::from(
        HStack::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .child(text),
    )
}

fn input_row(input: Element<Msg>) -> Element<Msg> {
    Element::from(
        HStack::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .child(spacer(tokens::SPACE_5, tokens::SPACE_10))
            .child(input),
    )
}

fn view(state: &AppState) -> Element<Msg> {
    match state.mode {
        Mode::Roles => Element::from(
            VStack::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(row(Element::from(Text::body("已选"))))
                .child(row(Element::from(Text::caption("中性"))))
                .child(row(Element::from(Text::heading("格律 · 组件陈列室"))))
                .child(row(Element::from(Text::label("已选"))))
                .child(row(Element::from(Text::body(MIXED_BODY))))
                .child(row(Element::from(Text::body(LONG_BODY)))),
        ),
        Mode::Wrap => Element::from(
            VStack::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(fixed_box(Element::from(Text::body(LONG_BODY))))
                .child(fixed_box(Element::from(
                    Text::body(LONG_BODY)
                        .wrap(TextWrap::NoWrap)
                        .overflow(TextOverflow::Ellipsis),
                )))
                .child(fixed_box(Element::from(
                    Text::body(LONG_BODY)
                        .max_lines(2)
                        .overflow(TextOverflow::Ellipsis),
                ))),
        ),
        Mode::PressableText => Element::from(
            VStack::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(spacer(tokens::SPACE_10, tokens::SPACE_10))
                .child(Element::from(
                    Pressable::new(|_| {
                        Element::from(
                            HStack::new()
                                .height(SizeRule::fixed(tokens::SPACE_9))
                                .child(spacer(tokens::SPACE_8, tokens::SPACE_9))
                                .child(Text::body("已选")),
                        )
                    })
                    .role(Role::Button)
                    .name("pressable-text")
                    .on_press(Msg::Noop),
                )),
        ),
        Mode::Inputs => {
            // TextInput 必须显式提供可访问名称：placeholder 只是提示文字，不能冒充 name（语义校验会拒绝无名输入）。
            let placeholder_input: Element<Msg> = TextInput::new(state.input_empty.clone())
                .name("占位输入")
                .placeholder(PLACEHOLDER)
                .into();
            let text_input: Element<Msg> = TextInput::new(state.input_text.clone())
                .name("输入文本")
                .placeholder(PLACEHOLDER)
                .into();
            Element::from(
                VStack::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(input_row(placeholder_input))
                    .child(input_row(text_input)),
            )
        }
        Mode::ScrollClip => Element::from(
            HStack::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_10))
                .child(
                    ScrollArea::new(state.scroll.clone())
                        .scrollbar(ScrollBarVisibility::Hidden)
                        .child(Element::from(Text::body("已选"))),
                ),
        ),
    }
}

/// 把屏幕 dp 坐标换成窗口捕获像素（`UiScale::ONE`：有效缩放 1.0，捕获图像素 = dp）。
fn pixel(image: &CapturedImage, x_dp: f64, y_dp: f64) -> [u8; 3] {
    let x = x_dp.round().max(0.0) as u32;
    let y = y_dp.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

fn background(capture: &ViewCapture) -> [u8; 3] {
    let image = &capture.image;
    pixel(
        image,
        f64::from(image.width()) - 8.0,
        f64::from(image.height()) - 8.0,
    )
}

fn differing(image: &CapturedImage, bg: [u8; 3], x0: f64, x1: f64, y0: f64, y1: f64) -> usize {
    let mut count = 0;
    let (x_start, x_end) = (
        x0.round().max(0.0) as u32,
        x1.round().min(f64::from(image.width())) as u32,
    );
    let (y_start, y_end) = (
        y0.round().max(0.0) as u32,
        y1.round().min(f64::from(image.height())) as u32,
    );
    for y in y_start..y_end {
        for x in x_start..x_end {
            let p = pixel(image, f64::from(x), f64::from(y));
            let delta = p[0]
                .abs_diff(bg[0])
                .max(p[1].abs_diff(bg[1]))
                .max(p[2].abs_diff(bg[2]));
            if delta > 40 {
                count += 1;
            }
        }
    }
    count
}

/// 在给定 dp 原点处取面积最小的几何节点（文本叶比其父布局盒小）。
fn smallest_node_at(capture: &ViewCapture, x: f64, y: f64) -> Option<(f64, f64)> {
    capture
        .geometry
        .nodes()
        .iter()
        .filter(|node| {
            (node.border_box.origin.x - x).abs() < 0.75
                && (node.border_box.origin.y - y).abs() < 0.75
                && node.border_box.size.width > 0.0
                && node.border_box.size.height > 0.0
        })
        .min_by(|a, b| {
            let area_a = a.border_box.size.width * a.border_box.size.height;
            let area_b = b.border_box.size.width * b.border_box.size.height;
            area_a
                .partial_cmp(&area_b)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|node| (node.border_box.size.width, node.border_box.size.height))
}

/// 断言：文本盒高度为期望行高（单行或指定行数），盒内首行有墨迹，盒外下方在本行范围内没有第二行墨迹。
fn assert_no_wrap_below(
    capture: &ViewCapture,
    x: f64,
    y: f64,
    expected_height: f64,
    row_bottom: f64,
    x_end: f64,
    label: &str,
) {
    let bg = background(capture);
    let (width, height) = smallest_node_at(capture, x, y)
        .unwrap_or_else(|| panic!("{label}: 找不到 ({x}, {y}) 处的文本盒几何"));
    assert!(
        (height - expected_height).abs() < 0.75,
        "{label}: 测量高度应为 {expected_height}dp（单行/指定行数），实际 {height}dp（宽 {width}dp）"
    );
    let inside = differing(&capture.image, bg, x, x + width + 8.0, y, y + height);
    assert!(
        inside > 10,
        "{label}: 文本盒内应有字形墨迹（{inside} 像素）"
    );
    let below = differing(
        &capture.image,
        bg,
        x - 4.0,
        x_end,
        y + height + 2.0,
        row_bottom - 2.0,
    );
    assert_eq!(
        below,
        0,
        "{label}: 绘制不得把末字折到下一行（盒外 {below} 像素墨迹；盒高 {height}dp，盒底 y={}）",
        y + height
    );
}

fn switch(session: &mut ViewSession<AppState, Msg>, mode: Mode) {
    session.sender().send(Msg::Mode(mode));
    let _ = session.capture().expect("切换模式后捕获");
}

#[test]
fn runtime_text_measurement_and_painting_share_wrap_width() {
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) 四个角色 + 中英混排 + 长 body 自然宽单行：测量高度 = 单行行高，盒外无第二行墨迹 =====

    let roles = session.capture().expect("角色场景捕获");
    let rows = [
        ("body 已选", 0.0, 22.0),
        ("caption 中性", 64.0, 18.0),
        ("heading 格律 · 组件陈列室", 128.0, 32.0),
        ("label 已选", 192.0, 18.0),
        ("mixed 中英混排 body", 256.0, 22.0),
        ("long body 自然宽单行", 320.0, 22.0),
    ];
    for (label, row_top, expected_height) in rows {
        assert_no_wrap_below(
            &roles,
            48.0,
            row_top,
            expected_height,
            row_top + 64.0,
            480.0,
            label,
        );
    }

    // ===== 2) 窄盒（96dp）折行与测量断点一致；NoWrap/Ellipsis 与 max_lines(2) 不回归 =====

    switch(&mut session, Mode::Wrap);
    let wrap = session.capture().expect("折行场景捕获");
    let bg = background(&wrap);
    // 第一行：长 body 在 96dp 盒内 Word 折行，测量高度 = 多行行高（22dp 的整数倍且大于单行）。
    let (_, wrap_height) = smallest_node_at(&wrap, 0.0, 0.0).expect("折行文本盒几何");
    let lines = (wrap_height / 22.0).round() as usize;
    assert!(lines >= 2, "窄盒长 body 应折成多行（高度 {wrap_height}dp）");
    assert!(
        (wrap_height - lines as f64 * 22.0).abs() < 0.75,
        "折行高度应是行高 22dp 的整数倍（{wrap_height}dp）"
    );
    // 每行带内都应有墨迹（绘制行数与测量行数一致），盒外下方无墨迹。
    for line in 0..lines {
        let ink = differing(
            &wrap.image,
            bg,
            0.0,
            96.0,
            line as f64 * 22.0,
            (line + 1) as f64 * 22.0,
        );
        assert!(ink > 10, "折行第 {} 行应有墨迹（{ink} 像素）", line + 1);
    }
    let below_wrap = differing(&wrap.image, bg, 0.0, 96.0, wrap_height + 2.0, 94.0);
    assert_eq!(
        below_wrap, 0,
        "窄盒折行不得在测量高度之外再画一行（{below_wrap} 像素）"
    );
    // 第二行：NoWrap + Ellipsis，单行高度、有墨迹、不越出盒宽/不换行。
    assert_no_wrap_below(&wrap, 0.0, 96.0, 22.0, 192.0, 140.0, "NoWrap+Ellipsis");
    let ellipsis_ink = differing(&wrap.image, bg, 0.0, 96.0, 96.0, 118.0);
    assert!(ellipsis_ink > 10, "NoWrap+Ellipsis 应在单行内显示截断文本");
    let beyond = differing(&wrap.image, bg, 100.0, 220.0, 96.0, 190.0);
    assert_eq!(beyond, 0, "NoWrap+Ellipsis 不绘出盒宽之外（{beyond} 像素）");
    // 第三行：max_lines(2) + Ellipsis，测量高度两行、盒外无第三行。
    assert_no_wrap_below(
        &wrap,
        0.0,
        192.0,
        44.0,
        288.0,
        140.0,
        "max_lines(2)+Ellipsis",
    );

    // ===== 3) Pressable 内容闭包内的 Text：单行不折行 =====

    switch(&mut session, Mode::PressableText);
    let pressable = session.capture().expect("Pressable 文本场景捕获");
    assert_no_wrap_below(
        &pressable,
        48.0,
        96.0,
        22.0,
        160.0,
        480.0,
        "Pressable 内容 Text",
    );

    // ===== 4) TextInput：多行占位文字与输入文本的测量/绘制行数一致 =====

    switch(&mut session, Mode::Inputs);
    let inputs = session.capture().expect("文本输入场景捕获");
    let bg = background(&inputs);
    for (label, row_top) in [("TextInput 占位", 0.0), ("TextInput 输入文本", 96.0)] {
        let (_, height) = smallest_node_at(&inputs, 16.0, row_top)
            .unwrap_or_else(|| panic!("{label}: 找不到输入叶盒几何"));
        assert!(height >= 22.0, "{label}: 输入叶至少一行高（{height}dp）");
        let within = differing(&inputs.image, bg, 16.0, 96.0, row_top, row_top + height);
        assert!(within > 10, "{label}: 输入内容应有墨迹（{within} 像素）");
        let below = differing(
            &inputs.image,
            bg,
            16.0,
            96.0,
            row_top + height + 2.0,
            row_top + 94.0,
        );
        assert_eq!(
            below, 0,
            "{label}: 绘制不得在测量高度之外再画一行（{below} 像素；盒高 {height}dp）"
        );
    }

    // ===== 5) ScrollArea 裁剪内文本：单行文本不因裁剪/视口宽度多折一行 =====

    switch(&mut session, Mode::ScrollClip);
    let scroll = session.capture().expect("滚动裁剪场景捕获");
    assert_no_wrap_below(
        &scroll,
        0.0,
        0.0,
        22.0,
        96.0,
        96.0,
        "ScrollArea 裁剪内 Text",
    );

    drop(session);
}
