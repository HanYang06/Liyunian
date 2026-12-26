#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names
)]
//! 文本适配层塑形/测量：真实窗口里的显式 run 计划（英文/中文/数字/emoji/等宽混排、空行、空请求），
//! 覆盖 light/dark 与 100%/200% 有效 UiScale。断言：
//! - 打包字体作为主字体生效：解析出的字体族名/字重与显式 run 一致（Inter / Noto Sans SC /
//!   JetBrains Mono / Twemoji Mozilla），不依赖系统回退承载打包字体；
//! - emoji 呈现序列 run 即使请求 600/700 字重也固定按 400 塑形，且 Twemoji 彩色字形
//!   `emoji_glyph_count > 0`（DirectWrite 的 `is_emoji` 只对彩色字形为真）；
//! - 无缺字方框：所有行/run 的缺字数（GlyphId 0）为 0；
//! - 测量：宽 = 各行宽最大值、高 = 行数 × 行高、首行基线 = `(行高 - ascent - descent)/2 + ascent`、
//!   空行/空请求/空 run 的字形数与基线；dp 口径在 100% 与 200% 缩放下一致；
//! - 文本颜色按 run 的语义色 token 进入塑形（像素级验证在 `text_draw.rs`）。
//!
//! 本文件只启动一次真实窗口会话（一个测试二进制只能 `application().run` 一次）。

use std::collections::BTreeSet;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::{Point, Rect};
use gelv_ui::testing::{self, TextLineFixture, TextRenderCase, TextRunFixture, TextRunReport};
use gelv_ui::{Box, UiScale, tokens};

const FONT_SIZE: f64 = 14.0;
const LINE_HEIGHT: f64 = 22.0;

fn run(text: &str, family: &str, weight: u16, color: Token<Color>, emoji: bool) -> TextRunFixture {
    TextRunFixture {
        text: text.to_string(),
        family: family.to_string(),
        weight,
        color,
        emoji,
    }
}

fn line(runs: Vec<TextRunFixture>) -> TextLineFixture {
    TextLineFixture { runs }
}

/// 显式混排行计划：英文/中文/数字/emoji 同一行 + 纯中文行 + 等宽代码行 + 空 run 行 + 零 run 行。
fn mixed_lines() -> Vec<TextLineFixture> {
    vec![
        line(vec![
            run("Hello, ", "Inter", 400, tokens::TEXT_PRIMARY, false),
            run("理与念", "Noto Sans SC", 400, tokens::TEXT_PRIMARY, false),
            run(" 123", "Inter", 500, tokens::TEXT_PRIMARY, false),
            run("😀", "Twemoji Mozilla", 600, tokens::TEXT_PRIMARY, true),
        ]),
        line(vec![run(
            "格律：排版、标点。",
            "Noto Sans SC",
            500,
            tokens::TEXT_SECONDARY,
            false,
        )]),
        line(vec![run(
            "let total = 42;",
            "JetBrains Mono",
            400,
            tokens::TEXT_PRIMARY,
            false,
        )]),
        line(vec![run("", "Inter", 400, tokens::TEXT_PRIMARY, false)]),
        line(Vec::new()),
    ]
}

fn case(
    name: &str,
    profile: ThemeProfile,
    ui_scale: f32,
    lines: Vec<TextLineFixture>,
    font_size: f64,
    line_height: f64,
    origin: Point,
) -> TextRenderCase {
    let theme = testing::repository_theme(profile).expect("真实主题必须能准备");
    TextRenderCase {
        name: name.to_string(),
        theme,
        ui_scale: UiScale::new(ui_scale).expect("合法 UiScale"),
        scene: Box::new().background(tokens::BG_CANVAS),
        lines,
        font_size,
        line_height,
        origin,
        clip: None,
    }
}

fn family_runs<'a>(runs: &'a [TextRunReport], family: &str) -> Vec<&'a TextRunReport> {
    runs.iter()
        .filter(|run| run.family.as_deref() == Some(family))
        .collect()
}

fn approx(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

#[test]
fn shaping_and_measurement_of_explicit_runs() {
    let mut cases = vec![
        case(
            "light-100-mixed",
            ThemeProfile::Light,
            1.0,
            mixed_lines(),
            FONT_SIZE,
            LINE_HEIGHT,
            Point::new(24.0, 24.0),
        ),
        case(
            "dark-200-mixed",
            ThemeProfile::Dark,
            2.0,
            mixed_lines(),
            FONT_SIZE,
            LINE_HEIGHT,
            Point::new(48.0, 48.0),
        ),
        case(
            "light-100-emoji-weight",
            ThemeProfile::Light,
            1.0,
            vec![line(vec![run(
                "😀🚀",
                "Twemoji Mozilla",
                700,
                tokens::TEXT_PRIMARY,
                true,
            )])],
            20.0,
            28.0,
            Point::new(24.0, 24.0),
        ),
        case(
            "light-100-empty",
            ThemeProfile::Light,
            1.0,
            vec![
                line(vec![run("", "Inter", 400, tokens::TEXT_PRIMARY, false)]),
                line(Vec::new()),
            ],
            FONT_SIZE,
            LINE_HEIGHT,
            Point::new(24.0, 24.0),
        ),
        case(
            "light-100-no-lines",
            ThemeProfile::Light,
            1.0,
            Vec::new(),
            FONT_SIZE,
            LINE_HEIGHT,
            Point::new(24.0, 24.0),
        ),
        case(
            "light-100-clipped",
            ThemeProfile::Light,
            1.0,
            mixed_lines(),
            FONT_SIZE,
            LINE_HEIGHT,
            Point::new(24.0, 24.0),
        ),
    ];
    // 最后一个用例带矩形裁剪：塑形/测量不受影响（裁剪只影响绘制，见 text_draw.rs）。
    cases[5].clip = Some(Rect::new(24.0, 24.0, 80.0, 30.0));

    let session = testing::render_text_cases(cases).expect("真实窗口文本会话必须成功");
    assert_eq!(session.cases.len(), 6);
    assert!(session.first_frame_ms > 0.0, "首帧耗时必须有读数");
    assert!(session.system_scale > 0.0);
    assert!(approx(session.viewport_logical.width, 1280.0, 1e-6));
    assert!(approx(session.viewport_logical.height, 800.0, 1e-6));

    let mixed = &session.cases[0];
    assert_eq!(mixed.profile, "light");
    assert!(approx(f64::from(mixed.ui_scale.effective()), 1.0, 1e-6));
    let text = &mixed.text;
    assert!(approx(text.font_size_dp, FONT_SIZE, 1e-9));
    assert!(approx(text.line_height_dp, LINE_HEIGHT, 1e-9));
    assert_eq!(
        text.lines.len(),
        5,
        "五行计划：混排/中文/等宽/空 run/零 run"
    );
    assert!(approx(text.height_dp, 5.0 * LINE_HEIGHT, 1e-9));
    let max_width = text
        .lines
        .iter()
        .map(|line| line.width_dp)
        .fold(0.0_f64, f64::max);
    assert!(approx(text.width_dp, max_width, 1e-9), "宽 = 各行宽最大值");
    assert!(
        text.first_baseline_dp > 0.0 && text.first_baseline_dp < LINE_HEIGHT,
        "首行基线应在行盒内: {}",
        text.first_baseline_dp
    );

    // 第一行：英文/中文/数字/emoji 四段显式 run。
    let line0 = &text.lines[0];
    assert!(
        line0.width_dp > 80.0,
        "混排行宽度应有量级: {}",
        line0.width_dp
    );
    assert!(
        line0.glyph_count >= 12,
        "混排行字形数: {}",
        line0.glyph_count
    );
    assert_eq!(line0.missing_glyph_count, 0, "混排行不得有缺字方框");
    assert!(
        line0.emoji_glyph_count > 0,
        "Twemoji COLR 彩色字形应有 is_emoji 字形: {:?}",
        line0.runs
    );
    assert!(line0.ascent_dp > 0.0 && line0.descent_dp > 0.0);
    let expected_baseline =
        (text.line_height_dp - line0.ascent_dp - line0.descent_dp) / 2.0 + line0.ascent_dp;
    assert!(
        // 基线在适配层按窗口逻辑像素（f32）计算后再换算回 dp，这里允许 f32 舍入误差（约 1e-6 dp）。
        approx(text.first_baseline_dp, expected_baseline, 1e-4),
        "首行基线公式: {} vs {}",
        text.first_baseline_dp,
        expected_baseline
    );

    let inter = family_runs(&line0.runs, "Inter");
    let inter_weights: BTreeSet<u16> = inter.iter().filter_map(|run| run.weight).collect();
    assert!(
        inter_weights.contains(&400) && inter_weights.contains(&500),
        "Inter 两个 run 的字重应分别为 400/500: {:?}",
        line0.runs
    );
    let cjk = family_runs(&line0.runs, "Noto Sans SC");
    assert!(
        !cjk.is_empty(),
        "中文 run 应由 Noto Sans SC 主字体塑形: {:?}",
        line0.runs
    );
    assert!(cjk.iter().all(|run| run.weight == Some(400)));
    assert!(cjk.iter().all(|run| run.missing_glyph_count == 0));
    let emoji = family_runs(&line0.runs, "Twemoji Mozilla");
    assert!(
        !emoji.is_empty(),
        "emoji run 应由 Twemoji Mozilla 主字体塑形: {:?}",
        line0.runs
    );
    assert!(
        emoji.iter().all(|run| run.weight == Some(400)),
        "emoji 呈现序列 run 固定 400 字重（即使请求 600）: {:?}",
        line0.runs
    );
    assert!(emoji.iter().map(|run| run.glyph_count).sum::<usize>() >= 1);

    // 第二行：纯中文行（500 字重）。
    let line1 = &text.lines[1];
    assert!(line1.width_dp > 40.0);
    assert_eq!(line1.missing_glyph_count, 0);
    let cjk_line = family_runs(&line1.runs, "Noto Sans SC");
    assert!(
        !cjk_line.is_empty(),
        "中文行应以 Noto Sans SC 塑形: {:?}",
        line1.runs
    );
    assert!(cjk_line.iter().all(|run| run.weight == Some(500)));

    // 第三行：等宽代码行。
    let line2 = &text.lines[2];
    assert!(line2.width_dp > 40.0);
    assert_eq!(line2.missing_glyph_count, 0);
    let mono = family_runs(&line2.runs, "JetBrains Mono");
    assert!(
        !mono.is_empty(),
        "等宽行应以 JetBrains Mono 塑形: {:?}",
        line2.runs
    );
    assert!(mono.iter().all(|run| run.weight == Some(400)));

    // 第四行：空 run（有字体信息但 0 字节）——0 字形、0 缺字、占一行行高；ascent/descent 取首 run 主字体空格探针行的行度量。
    let line3 = &text.lines[3];
    assert!(approx(line3.width_dp, 0.0, 1e-12));
    assert_eq!(line3.glyph_count, 0);
    assert_eq!(line3.missing_glyph_count, 0);
    assert_eq!(line3.runs.len(), 0);
    assert!(approx(line3.height_dp, LINE_HEIGHT, 1e-9));
    assert!(line3.ascent_dp > 0.0 && line3.descent_dp > 0.0);
    // 第五行：零 run——0 字形、0 宽，ascent/descent 为 0（首行时基线退化为行高一半）。
    let line4 = &text.lines[4];
    assert!(approx(line4.width_dp, 0.0, 1e-12));
    assert_eq!(line4.glyph_count, 0);
    assert!(approx(line4.ascent_dp, 0.0, 1e-12));
    assert!(approx(line4.descent_dp, 0.0, 1e-12));

    // 200% 缩放 + dark：同字号/行高的 dp 口径测量应与 100% 一致（塑形按逻辑像素缩放，dp 结果不随缩放变）。
    let scaled = &session.cases[1];
    assert_eq!(scaled.profile, "dark");
    assert!(approx(f64::from(scaled.ui_scale.effective()), 2.0, 1e-6));
    assert_eq!(scaled.text.lines.len(), 5);
    assert_eq!(scaled.text.lines[0].glyph_count, line0.glyph_count);
    assert_eq!(scaled.text.lines[0].missing_glyph_count, 0);
    assert!(
        approx(scaled.text.width_dp, text.width_dp, 0.5),
        "宽（dp）在 100%/200% 下应一致: {} vs {}",
        scaled.text.width_dp,
        text.width_dp
    );
    assert!(
        approx(scaled.text.first_baseline_dp, text.first_baseline_dp, 0.05),
        "首行基线（dp）在 100%/200% 下应一致: {} vs {}",
        scaled.text.first_baseline_dp,
        text.first_baseline_dp
    );
    for (left, right) in scaled.text.lines.iter().zip(text.lines.iter()) {
        assert!(approx(left.width_dp, right.width_dp, 0.5));
        assert_eq!(left.glyph_count, right.glyph_count);
        assert_eq!(left.missing_glyph_count, 0);
    }

    // 独立 emoji 用例：请求 700 字重，塑形固定 400，彩色字形存在且无缺字。
    let emoji_case = &session.cases[2];
    assert_eq!(emoji_case.text.lines.len(), 1);
    let emoji_line = &emoji_case.text.lines[0];
    assert!(
        emoji_line.width_dp > 20.0,
        "两个 emoji 应有宽度: {}",
        emoji_line.width_dp
    );
    assert_eq!(emoji_line.missing_glyph_count, 0);
    assert!(
        emoji_line.emoji_glyph_count >= 2,
        "😀🚀 应为彩色 emoji 字形"
    );
    let emoji_runs = family_runs(&emoji_line.runs, "Twemoji Mozilla");
    assert!(!emoji_runs.is_empty(), "{:?}", emoji_line.runs);
    assert!(
        emoji_runs.iter().all(|run| run.weight == Some(400)),
        "请求 700 也必须按 400 塑形: {:?}",
        emoji_line.runs
    );
    assert!(emoji_case.text.first_baseline_dp > 0.0);
    assert!(approx(emoji_case.text.height_dp, 28.0, 1e-9));

    // 空文本：两行都 0 字形/0 宽/0 缺字，高度仍是 2 × 行高。
    let empty = &session.cases[3];
    assert_eq!(empty.text.lines.len(), 2);
    assert!(approx(empty.text.width_dp, 0.0, 1e-12));
    assert!(approx(empty.text.height_dp, 2.0 * LINE_HEIGHT, 1e-9));
    assert!(empty.text.first_baseline_dp > 0.0 && empty.text.first_baseline_dp < LINE_HEIGHT);
    for line in &empty.text.lines {
        assert_eq!(line.glyph_count, 0);
        assert_eq!(line.missing_glyph_count, 0);
        assert_eq!(line.runs.len(), 0);
    }
    // 空 run 行用首 run 的 Inter 字体度量；零 run 行没有字体信息（ascent/descent 为 0）。
    assert!(empty.text.lines[0].ascent_dp > 0.0);
    assert!(approx(empty.text.lines[1].ascent_dp, 0.0, 1e-12));

    // 零行请求：全部为 0（宽、高、基线、行数）。
    let none = &session.cases[4];
    assert_eq!(none.text.lines.len(), 0);
    assert!(approx(none.text.width_dp, 0.0, 1e-12));
    assert!(approx(none.text.height_dp, 0.0, 1e-12));
    assert!(approx(none.text.first_baseline_dp, 0.0, 1e-12));

    // 带矩形裁剪的用例：塑形/测量与无裁剪完全一致（裁剪只影响绘制）。
    let clipped = &session.cases[5];
    assert_eq!(clipped.text, mixed.text, "裁剪不得改变塑形/测量");
    assert!(clipped.text.lines[0].emoji_glyph_count > 0);

    println!(
        "text shaping/measurement passed: {} cases; mixed width {:.2} dp / height {:.2} dp / baseline {:.2} dp; line0 glyphs {} (emoji {})",
        session.cases.len(),
        mixed.text.width_dp,
        mixed.text.height_dp,
        mixed.text.first_baseline_dp,
        line0.glyph_count,
        line0.emoji_glyph_count
    );
}

/// 请求不变量在会话开始前就被拒绝（不打开窗口、不 panic）。
#[test]
fn invalid_text_requests_are_errors() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("真实主题必须能准备");
    let make = |lines: Vec<TextLineFixture>, font_size: f64, line_height: f64| TextRenderCase {
        name: "invalid".to_string(),
        theme: theme.clone(),
        ui_scale: UiScale::ONE,
        scene: Box::new().background(tokens::BG_CANVAS),
        lines,
        font_size,
        line_height,
        origin: Point::new(0.0, 0.0),
        clip: None,
    };
    let newline = make(
        vec![line(vec![run(
            "a\nb",
            "Inter",
            400,
            tokens::TEXT_PRIMARY,
            false,
        )])],
        FONT_SIZE,
        LINE_HEIGHT,
    );
    let error = testing::render_text_cases(vec![newline]).expect_err("run 内换行必须报错");
    assert!(error.to_string().contains("换行"), "{error}");

    let bad_weight = make(
        vec![line(vec![run(
            "x",
            "Inter",
            0,
            tokens::TEXT_PRIMARY,
            false,
        )])],
        FONT_SIZE,
        LINE_HEIGHT,
    );
    let error = testing::render_text_cases(vec![bad_weight]).expect_err("字重越界必须报错");
    assert!(error.to_string().contains("字重"), "{error}");

    let bad_size = make(Vec::new(), 0.0, LINE_HEIGHT);
    let error = testing::render_text_cases(vec![bad_size]).expect_err("字号非正必须报错");
    assert!(error.to_string().contains("字号"), "{error}");
}
