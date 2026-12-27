#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::similar_names,
    clippy::redundant_closure_for_method_calls,
    clippy::assert_is_empty,
    clippy::manual_assert_eq,
    clippy::uninlined_format_args
)]
//! 真实窗口里 `typography::Shaper` 的 GPUI 实现与排版核心/适配层测量的一致性测试：
//! - 逐簇宽度之和 + 每簇 tracking == 行 run 宽度 / 行宽；行基线 = (行高 - (最大 ascent + 最大 descent))/2 + 最大 ascent
//!   （空行/短行含 strut）；首行基线、对齐偏移、行顶与测量尺寸；
//! - 空串 strut（width=0、height/baseline>0、0 字形）；省略号 U+2026 真实塑形；
//! - emoji 夹具路由与固定 400 字重、Twemoji 彩色字形（is_emoji）/Noto Emoji 单色回退；
//! - 缺字兜底（MissingGlyph）与字重替代（WeightSubstituted）诊断与真实塑形字重一致；
//! - tracking 每簇叠加；100% 与 200% UiScale 的 dp 口径测量一致。
//!
//! 本文件只启动一次真实窗口会话（`render_typography_cases`）。

use std::path::PathBuf;
use std::sync::OnceLock;

use gelv_theme::{ThemeBundle, ThemeProfile, ThemeSource};
use gelv_ui::geometry::{Point, Rect};
use gelv_ui::testing::{self, TextItem, TextItemReport, TextShapeReport, TypographyCase};
use gelv_ui::typography::{
    RunKind, Text, TextAlign, TextOverflow, TextWrap, TypographyDiagnostic, segment_text,
};
use gelv_ui::{Box, Theme, UiScale, tokens};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| prepare_with(|base| base.to_owned()))
}

/// 以真实 themes/base.css 为底，对文本内容做一处替换后准备 Light 主题（验证 tracking/字重诊断）。
fn prepare_with(transform: impl Fn(&str) -> String) -> Theme {
    let root = repo_root();
    let base = std::fs::read_to_string(root.join("themes/base.css")).expect("base.css");
    let base = transform(&base);
    let mut bundle = ThemeBundle::new(ThemeSource::css_inline("base", "base.css", base));
    for profile in ThemeProfile::ALL {
        let path = root.join("themes").join(format!("{}.css", profile.name()));
        let text = std::fs::read_to_string(&path).expect("profile css");
        bundle = bundle.with_profile(
            profile,
            ThemeSource::css_inline(profile.name(), path.display().to_string(), text),
        );
    }
    Theme::prepare(&bundle, ThemeProfile::Light).expect("theme prepares")
}

fn approx(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

/// 一个文本项的构造 + 供断言用的期望（`Text` 不暴露 tone/align 读取器；测试知道自己构造了什么）。
struct Spec {
    item: TextItem,
    align: TextAlign,
    color_token: &'static str,
}

fn item(
    text: Text,
    origin: (f64, f64),
    max_width: Option<f64>,
    align: TextAlign,
    color_token: &'static str,
    clip: Option<Rect>,
) -> Spec {
    Spec {
        item: TextItem {
            text,
            origin: Point::new(origin.0, origin.1),
            max_width,
            clip,
        },
        align,
        color_token,
    }
}

/// 主场景文本项（light/dark × 100%/200% 与 typography_shaper 共用构造思路）。
fn main_specs() -> Vec<Spec> {
    vec![
        item(
            Text::body("Hello, 理与念 123！").tone(gelv_ui::TextTone::Secondary),
            (16.0, 16.0),
            Some(360.0),
            TextAlign::Start,
            "color.text.secondary",
            None,
        ),
        item(
            Text::heading("理与念 ❤️ 1️⃣ ✓"),
            (16.0, 56.0),
            Some(360.0),
            TextAlign::Start,
            "color.text.primary",
            None,
        ),
        item(
            Text::body("❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ✓ ❤"),
            (16.0, 100.0),
            Some(760.0),
            TextAlign::Start,
            "color.text.primary",
            None,
        ),
        item(
            Text::code("let total = 42; // 代码").tone(gelv_ui::TextTone::Muted),
            (16.0, 140.0),
            Some(400.0),
            TextAlign::Start,
            "color.text.muted",
            None,
        ),
        item(
            Text::body("Centered 居中")
                .align(TextAlign::Center)
                .wrap(TextWrap::NoWrap)
                .tone(gelv_ui::TextTone::Danger),
            (16.0, 180.0),
            Some(240.0),
            TextAlign::Center,
            "color.text.danger",
            None,
        ),
        item(
            Text::body("End 右对齐")
                .align(TextAlign::End)
                .wrap(TextWrap::NoWrap),
            (280.0, 180.0),
            Some(240.0),
            TextAlign::End,
            "color.text.primary",
            None,
        ),
        item(
            Text::body("https://example.com/liyunian/gelv/typography/integration?with=long&query=value")
                .wrap(TextWrap::Anywhere),
            (16.0, 220.0),
            Some(140.0),
            TextAlign::Start,
            "color.text.primary",
            None,
        ),
        item(
            Text::body("这是一段超过两行的长中文文本，用来验证省略号与最大行数在真实塑形下的测量与宽度一致性。")
                .max_lines(2)
                .overflow(TextOverflow::Ellipsis),
            (16.0, 280.0),
            Some(200.0),
            TextAlign::Start,
            "color.text.primary",
            None,
        ),
        item(
            Text::body("The quick brown fox jumps over the lazy dog. 理与念排版测试：中英文混排、数字 1234567890 与全角标点（，。！？）。"),
            (16.0, 340.0),
            Some(360.0),
            TextAlign::Start,
            "color.text.primary",
            None,
        ),
        item(
            Text::body(""),
            (16.0, 420.0),
            Some(200.0),
            TextAlign::Start,
            "color.text.primary",
            None,
        ),
        item(
            Text::body("A very long single line that must overflow the clip box in this test")
                .wrap(TextWrap::NoWrap),
            (420.0, 280.0),
            Some(140.0),
            TextAlign::Start,
            "color.text.primary",
            Some(Rect::new(420.0, 280.0, 140.0, 22.0)),
        ),
    ]
}

fn lookup<'a>(
    shaping: &'a [TextShapeReport],
    text: &str,
    family: &str,
    weight: u16,
    size_dp: f64,
) -> Option<&'a TextShapeReport> {
    shaping.iter().find(|trace| {
        trace.text == text
            && trace.family == family
            && trace.weight == weight
            && trace.size_dp == size_dp
    })
}

/// 用塑形留痕与排版计划重算并核对一项文本的测量：run/行宽、基线、对齐、首行基线、尺寸、
/// 颜色 token、emoji 字重与解析出的字体。
fn verify_item(name: &str, report: &TextItemReport, spec: &Spec, allow_missing: bool) {
    let layout = &report.layout;
    let plan = &report.plan;
    let max_width = spec.item.max_width;
    assert_eq!(
        report.color_token, spec.color_token,
        "{name}: tone 必须映射到语义颜色 token"
    );
    let line_height = plan.style.line_height;
    let tracking = plan.style.tracking;
    for trace in &report.shaping {
        assert!(
            trace.width_dp.is_finite() && trace.width_dp >= 0.0,
            "{name}: {trace:?}"
        );
        assert!(
            trace.height_dp.is_finite() && trace.height_dp > 0.0,
            "{name}: {trace:?}"
        );
        assert!(
            trace.baseline_dp.is_finite()
                && trace.baseline_dp > 0.0
                && trace.baseline_dp <= trace.height_dp,
            "{name}: {trace:?}"
        );
        assert!(trace.glyph_count == 0 || trace.missing_glyph_count <= trace.glyph_count);
        if !allow_missing {
            assert_eq!(
                trace.missing_glyph_count, 0,
                "{name}: 出现缺字方框: {trace:?}"
            );
        }
    }
    if layout.is_empty() {
        assert!(report.shaping.is_empty(), "{name}: 空文本不产生塑形请求");
        assert!(plan.runs.is_empty());
        assert!(approx(layout.size.width, 0.0, 1e-12));
        assert!(approx(layout.size.height, 0.0, 1e-12));
        assert_eq!(layout.first_baseline, None);
        return;
    }
    let strut = report
        .shaping
        .iter()
        .find(|trace| trace.text.is_empty())
        .unwrap_or_else(|| panic!("{name}: 非空排版必须请求空串 strut"));
    assert!(
        approx(strut.width_dp, 0.0, 1e-12),
        "{name}: strut 宽度必须为 0"
    );
    assert_eq!(strut.glyph_count, 0, "{name}: strut 不产生字形");
    assert_eq!(strut.missing_glyph_count, 0);
    let mut content_width = 0.0_f64;
    for (index, line) in layout.lines.iter().enumerate() {
        let mut ascent = strut.baseline_dp;
        let mut descent = strut.height_dp - strut.baseline_dp;
        let mut expected_line_width = 0.0_f64;
        for run in &line.runs {
            let mut expected_run_width = 0.0_f64;
            for cluster in segment_text(&run.text) {
                if cluster.newline || cluster.text.is_empty() {
                    continue;
                }
                let trace = lookup(
                    &report.shaping,
                    &cluster.text,
                    &run.family,
                    run.weight,
                    run.size,
                )
                .unwrap_or_else(|| {
                    panic!(
                        "{name}: 缺少簇 {:?}（family={} weight={} size={}）的塑形留痕",
                        cluster.text, run.family, run.weight, run.size
                    )
                });
                expected_run_width += trace.width_dp + run.tracking;
                ascent = ascent.max(trace.baseline_dp);
                descent = descent.max(trace.height_dp - trace.baseline_dp);
            }
            assert!(
                approx(run.width, expected_run_width, 1e-6),
                "{name}: run {:?} 宽度 {} != 留痕合计 {}",
                run.text,
                run.width,
                expected_run_width
            );
            expected_line_width += run.width;
            assert_eq!(run.size, plan.style.font_size);
            assert_eq!(run.line_height, line_height);
            assert_eq!(run.tracking, tracking);
            if run.kind == RunKind::Emoji {
                assert_eq!(run.weight, 400, "{name}: emoji run 固定 400 字重");
                assert_eq!(run.requested_weight, 400);
            }
            if run.ellipsis {
                assert_eq!(run.text, "…");
                assert!(run.width > 0.0);
            }
            if !run.fallback {
                assert!(run.bundled, "{name}: 非 fallback 的 run 应是打包字体");
                for cluster in segment_text(&run.text) {
                    if cluster.newline || cluster.text.is_empty() {
                        continue;
                    }
                    let trace = lookup(
                        &report.shaping,
                        &cluster.text,
                        &run.family,
                        run.weight,
                        run.size,
                    )
                    .expect("trace exists");
                    assert_eq!(
                        trace.resolved_family.as_deref(),
                        Some(run.family.as_str()),
                        "{name}: 主字体族必须真实解析为计划选中的打包族（簇 {:?}）",
                        cluster.text
                    );
                    assert_eq!(
                        trace.resolved_weight,
                        Some(run.weight),
                        "{name}: 实际塑形字重必须等于计划字重（簇 {:?}）",
                        cluster.text
                    );
                }
            }
        }
        assert!(
            approx(line.width, expected_line_width, 1e-6),
            "{name}: 第 {index} 行宽 {} != run 合计 {}",
            line.width,
            expected_line_width
        );
        assert_eq!(line.height, line_height);
        assert!(approx(line.top, index as f64 * line_height, 1e-9));
        let expected_baseline = (line_height - (ascent + descent)) / 2.0 + ascent;
        assert!(
            approx(line.baseline, expected_baseline, 1e-6),
            "{name}: 第 {index} 行基线 {} != 重算 {}",
            line.baseline,
            expected_baseline
        );
        content_width = content_width.max(line.width);
    }
    assert!(approx(layout.content_width, content_width, 1e-6));
    assert!(approx(
        layout.size.height,
        layout.lines.len() as f64 * line_height,
        1e-9
    ));
    let reference_width = max_width.unwrap_or(content_width);
    assert!(approx(layout.size.width, reference_width, 1e-9));
    for line in &layout.lines {
        // TextAlign 是 #[non_exhaustive] 闭集：用相等比较而不是穷尽 match。
        let expected_offset = if spec.align == TextAlign::Start {
            0.0
        } else if spec.align == TextAlign::Center {
            (reference_width - line.width) / 2.0
        } else {
            reference_width - line.width
        };
        assert!(
            approx(line.offset_x, expected_offset, 1e-6),
            "{name}: 对齐偏移 {} != {}",
            line.offset_x,
            expected_offset
        );
    }
    assert_eq!(
        layout.first_baseline,
        layout.lines.first().map(|line| line.top + line.baseline)
    );
    // 布局 run（按行拆分）必须落在字体计划对应的 run 范围内，且族/字重/路由一致（省略号 run 除外）。
    for run in layout
        .lines
        .iter()
        .flat_map(|line| line.runs.iter())
        .filter(|run| !run.ellipsis)
    {
        let planned = plan
            .runs
            .iter()
            .find(|planned| planned.start <= run.start && run.end <= planned.end)
            .unwrap_or_else(|| {
                panic!(
                    "{name}: 布局 run {:?}（{}..{}）没有对应字体计划 run",
                    run.text, run.start, run.end
                )
            });
        assert_eq!(run.family, planned.family, "{name}: {:?} 族", run.text);
        assert_eq!(run.weight, planned.weight, "{name}: {:?} 字重", run.text);
        assert_eq!(run.kind, planned.kind, "{name}: {:?} 路由", run.text);
        assert_eq!(run.requested_weight, planned.requested_weight);
        assert_eq!(run.bundled, planned.bundled);
        assert_eq!(run.fallback, planned.fallback);
    }
}

#[test]
fn real_window_shaper_measurements_match_layout_and_diagnostics() {
    let light_100_specs = main_specs();
    let light_200_specs = main_specs();
    let tracking_specs = vec![item(
        Text::body("abc 理与念"),
        (16.0, 16.0),
        Some(220.0),
        TextAlign::Start,
        "color.text.primary",
        None,
    )];
    let weight_specs = vec![item(
        Text::body("Hello 理与念"),
        (16.0, 16.0),
        Some(300.0),
        TextAlign::Start,
        "color.text.primary",
        None,
    )];
    let missing_specs = vec![item(
        Text::body("🫩"),
        (16.0, 16.0),
        Some(200.0),
        TextAlign::Start,
        "color.text.primary",
        None,
    )];
    let build_case =
        |name: &str, theme: &Theme, ui_scale: UiScale, specs: &[Spec]| -> TypographyCase {
            TypographyCase {
                name: name.to_string(),
                theme: theme.clone(),
                ui_scale,
                scene: Box::new().background(tokens::BG_CANVAS),
                items: specs.iter().map(|spec| spec.item.clone()).collect(),
            }
        };
    let tracking_theme = prepare_with(|base| base.replace("tracking: 0dp", "tracking: 1.5dp"));
    let weight_theme = prepare_with(|base| base.replace("font_weight: 400", "font_weight: 700"));
    let cases = vec![
        build_case(
            "light-100",
            theme(),
            UiScale::new(1.0).expect("ui scale"),
            &light_100_specs,
        ),
        build_case(
            "light-200",
            theme(),
            UiScale::new(2.0).expect("ui scale"),
            &light_200_specs,
        ),
        build_case(
            "tracking-100",
            &tracking_theme,
            UiScale::ONE,
            &tracking_specs,
        ),
        build_case("weight-700", &weight_theme, UiScale::ONE, &weight_specs),
        build_case("missing-glyph", theme(), UiScale::ONE, &missing_specs),
    ];
    let session = testing::render_typography_cases(cases).expect("公开 Text 排版会话必须成功");
    assert_eq!(session.cases.len(), 5);
    assert!(session.first_frame_ms > 0.0);
    let by_name = |name: &str| {
        session
            .cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("缺少用例 {name}"))
    };

    // ---- light-100：逐项重算一致性 + emoji/省略号/任意换行断言 ----
    let at_100 = by_name("light-100");
    assert_eq!(at_100.profile, "light");
    assert_eq!(at_100.items.len(), light_100_specs.len());
    for (index, (report, spec)) in at_100.items.iter().zip(light_100_specs.iter()).enumerate() {
        verify_item(&format!("light-100[{index}]"), report, spec, false);
    }
    // 混排：中文字符走 Noto Sans SC，拉丁/数字走 Inter，! 与全角标点落中文族。
    let mixed = &at_100.items[0];
    let mixed_runs: Vec<(&str, &str)> = mixed
        .plan
        .runs
        .iter()
        .map(|run| (run.text.as_str(), run.family.as_str()))
        .collect();
    assert!(
        mixed_runs
            .iter()
            .any(|(text, family)| text.contains("Hello") && *family == "Inter"),
        "混排英文应走 Inter: {mixed_runs:?}"
    );
    assert!(
        mixed_runs
            .iter()
            .any(|(text, family)| text.contains("理与念") && *family == "Noto Sans SC"),
        "混排中文应走 Noto Sans SC: {mixed_runs:?}"
    );
    assert!(
        mixed_runs
            .iter()
            .any(|(text, family)| text.contains('！') && *family == "Noto Sans SC"),
        "全角标点应落中文族: {mixed_runs:?}"
    );
    assert!(
        mixed.layout.diagnostics.is_empty(),
        "{:?}",
        mixed.layout.diagnostics
    );
    // 标题 emoji：emoji run 固定 400，文字仍是 600。
    let heading = &at_100.items[1];
    assert!(
        heading
            .plan
            .runs
            .iter()
            .any(|run| run.kind == RunKind::Emoji
                && run.weight == 400
                && run.requested_weight == 400)
    );
    assert!(
        heading.plan.runs.iter().any(|run| run.kind == RunKind::Text
            && run.weight == 600
            && run.family == "Noto Sans SC")
    );
    // emoji 夹具：路由族、固定 400 字重、真实字形（彩色 / 单色）、无缺字。
    let emoji_item = &at_100.items[2];
    for (fixture, expected_family, colored) in [
        ("❤️", "Twemoji Mozilla", true),
        ("⚠️", "Twemoji Mozilla", true),
        ("☀️", "Twemoji Mozilla", true),
        ("1️⃣", "Noto Emoji", false),
        ("🇨🇳", "Twemoji Mozilla", true),
        ("👍🏽", "Twemoji Mozilla", true),
        ("👨‍👩‍👧‍👦", "Twemoji Mozilla", true),
        ("🧑‍💻", "Twemoji Mozilla", true),
        ("⭐", "Twemoji Mozilla", true),
        ("✅", "Twemoji Mozilla", true),
        ("❌", "Twemoji Mozilla", true),
        ("✓", "Inter", false),
        ("❤", "Inter", false),
    ] {
        let trace = emoji_item
            .shaping
            .iter()
            .find(|trace| trace.text == fixture)
            .unwrap_or_else(|| panic!("emoji 夹具 {fixture} 缺少塑形留痕"));
        assert_eq!(trace.family, expected_family, "{fixture}: 路由族");
        assert_eq!(trace.weight, 400, "{fixture}: 固定 400 字重");
        assert_eq!(
            trace.resolved_family.as_deref(),
            Some(expected_family),
            "{fixture}: 实际解析字体"
        );
        assert_eq!(trace.resolved_weight, Some(400), "{fixture}: 实际字重");
        assert!(trace.glyph_count >= 1, "{fixture}: 不得为空白 emoji");
        assert_eq!(trace.missing_glyph_count, 0, "{fixture}: 不得为缺字方框");
        if colored {
            assert!(
                trace.emoji_glyph_count >= 1,
                "{fixture}: Twemoji COLR 彩色字形 is_emoji 计数应 > 0: {trace:?}"
            );
        } else {
            assert_eq!(
                trace.emoji_glyph_count, 0,
                "{fixture}: 单色/文字呈现不应标记为彩色 emoji: {trace:?}"
            );
        }
        assert!(
            emoji_item
                .plan
                .runs
                .iter()
                .any(|run| run.text.contains(fixture) && run.family == expected_family),
            "{fixture}: 字体计划应选中 {expected_family}"
        );
    }
    // 任意换行（Anywhere）长 URL：多行且不拆簇、不超预算。
    let url = &at_100.items[6];
    assert!(
        url.layout.lines.len() >= 2,
        "长 URL 应多行: {:?}",
        url.layout.lines
    );
    for line in &url.layout.lines {
        assert!(
            line.width <= 140.0 + 1e-6,
            "URL 行宽 {} > 140dp",
            line.width
        );
        assert!(!line.text.is_empty());
    }
    assert!(
        url.layout
            .lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<String>()
            .replace(' ', "")
            == "https://example.com/liyunian/gelv/typography/integration?with=long&query=value"
    );
    // 省略号（Ellipsis + max_lines=2）：末行以 U+2026 收尾，留痕有真正的省略号塑形请求。
    let ellipsis = &at_100.items[7];
    assert!(ellipsis.layout.truncated);
    assert_eq!(ellipsis.layout.lines.len(), 2);
    let last = ellipsis.layout.lines.last().expect("last line");
    assert!(last.ellipsized);
    assert!(last.text.ends_with('…'));
    assert!(last.runs.last().is_some_and(|run| run.ellipsis));
    assert!(
        ellipsis
            .shaping
            .iter()
            .any(|trace| trace.text == "…" && trace.width_dp > 0.0 && trace.glyph_count >= 1),
        "省略号必须用真正的 U+2026 真实塑形"
    );
    assert!(ellipsis.layout.content_width <= 200.0 + 1e-6);
    // Word 换行：多行，不硬切英文单词/长数字。
    let word = &at_100.items[8];
    assert!(
        word.layout.lines.len() >= 2,
        "Word 段落应多行: {:?}",
        word.layout.lines
    );
    for line in &word.layout.lines {
        assert!(
            line.width <= 360.0 + 1e-6,
            "Word 行宽 {} > 360dp",
            line.width
        );
        assert!(!line.text.trim_end().ends_with("1234"), "不得拆长数字");
    }
    // 空文本：0 行、0×0、无基线、无塑形请求。
    let empty = &at_100.items[9];
    assert!(empty.layout.is_empty());
    assert!(empty.shaping.is_empty());
    // 对齐：Center/End 的 offset_x 已在 verify_item 按下式核对；这里再断言偏移非零。
    assert!(at_100.items[4].layout.lines[0].offset_x > 0.0);
    assert!(at_100.items[5].layout.lines[0].offset_x > 0.0);
    // NoWrap + Clip：内容宽超预算（行不拆），节点 clip 只影响绘制（像素验证在 text_draw.rs）。
    let clip_item = &at_100.items[10];
    assert_eq!(clip_item.layout.lines.len(), 1);
    assert!(clip_item.layout.content_width > 140.0);
    assert!(approx(clip_item.layout.size.width, 140.0, 1e-9));

    // ---- light-200：同样的项在 200% UiScale 下 dp 测量一致 ----
    let at_200 = by_name("light-200");
    assert_eq!(at_200.items.len(), light_200_specs.len());
    for (index, (report, spec)) in at_200.items.iter().zip(light_200_specs.iter()).enumerate() {
        verify_item(&format!("light-200[{index}]"), report, spec, false);
    }
    for (index, (a, b)) in at_100.items.iter().zip(at_200.items.iter()).enumerate() {
        assert_eq!(a.layout.lines.len(), b.layout.lines.len(), "[{index}] 行数");
        assert!(approx(a.layout.size.height, b.layout.size.height, 1e-9));
        assert!(
            approx(a.layout.content_width, b.layout.content_width, 0.5),
            "[{index}] dp 内容宽 100%={} 200%={}",
            a.layout.content_width,
            b.layout.content_width
        );
        assert!(
            approx(a.layout.size.width, b.layout.size.width, 0.5),
            "[{index}] dp 尺寸宽"
        );
        if let (Some(ba), Some(bb)) = (a.layout.first_baseline, b.layout.first_baseline) {
            assert!(approx(ba, bb, 0.05), "[{index}] dp 首行基线 {ba} vs {bb}");
        } else {
            assert_eq!(a.layout.first_baseline, b.layout.first_baseline);
        }
        for (la, lb) in a.layout.lines.iter().zip(b.layout.lines.iter()) {
            assert_eq!(la.text, lb.text, "[{index}] 行文本");
            assert!(
                approx(la.width, lb.width, 0.5),
                "[{index}] 行宽 {} vs {}",
                la.width,
                lb.width
            );
            assert!(approx(la.baseline, lb.baseline, 0.05), "[{index}] 行基线");
            assert_eq!(la.runs.len(), lb.runs.len());
            for (ra, rb) in la.runs.iter().zip(lb.runs.iter()) {
                assert_eq!(ra.text, rb.text);
                assert_eq!(ra.family, rb.family);
                assert_eq!(ra.weight, rb.weight);
                assert_eq!(ra.kind, rb.kind);
            }
        }
        assert_eq!(a.plan.runs, b.plan.runs, "[{index}] 字体计划与缩放无关");
        assert_eq!(a.plan.diagnostics, b.plan.diagnostics);
        assert_eq!(
            a.shaping
                .iter()
                .map(|t| (t.text.as_str(), t.family.as_str(), t.weight))
                .collect::<Vec<_>>(),
            b.shaping
                .iter()
                .map(|t| (t.text.as_str(), t.family.as_str(), t.weight))
                .collect::<Vec<_>>(),
            "[{index}] 塑形请求序列与缩放无关"
        );
        for (ta, tb) in a.shaping.iter().zip(b.shaping.iter()) {
            assert!(
                approx(ta.width_dp, tb.width_dp, 0.5),
                "[{index}] 簇宽 dp {} vs {}",
                ta.width_dp,
                tb.width_dp
            );
            assert!(
                approx(ta.baseline_dp, tb.baseline_dp, 0.05),
                "[{index}] 簇基线 dp"
            );
            assert!(
                approx(ta.height_dp, tb.height_dp, 0.05),
                "[{index}] 簇高 dp"
            );
            assert_eq!(ta.glyph_count, tb.glyph_count);
            assert_eq!(ta.missing_glyph_count, 0);
            assert_eq!(ta.emoji_glyph_count, tb.emoji_glyph_count);
        }
    }

    // ---- tracking：每簇叠加 1.5dp 进入 run/行宽与排版 ----
    let tracking = by_name("tracking-100");
    let tracking_spec = &tracking_specs[0];
    verify_item("tracking-100[0]", &tracking.items[0], tracking_spec, false);
    let tracking_line = &tracking.items[0].layout.lines[0];
    assert!(tracking_line.runs.iter().all(|run| run.tracking == 1.5));
    let mut cluster_count = 0usize;
    let mut raw_width = 0.0_f64;
    for run in &tracking_line.runs {
        for cluster in segment_text(&run.text) {
            if cluster.newline || cluster.text.is_empty() {
                continue;
            }
            let trace = lookup(
                &tracking.items[0].shaping,
                &cluster.text,
                &run.family,
                run.weight,
                run.size,
            )
            .unwrap_or_else(|| panic!("缺少簇 {:?} 的留痕", cluster.text));
            raw_width += trace.width_dp;
            cluster_count += 1;
        }
    }
    assert_eq!(cluster_count, 7, "'abc 理与念' 的 grapheme 簇数（含空格）");
    assert!(
        approx(
            tracking_line.width,
            raw_width + 1.5 * cluster_count as f64,
            1e-6
        ),
        "tracking 必须按簇叠加: 行宽 {} vs 原始 {} + 1.5×{}",
        tracking_line.width,
        raw_width,
        cluster_count
    );

    // ---- 字重替代：请求 700，打包族最近可用 600，诊断与真实塑形字重一致 ----
    let weight = by_name("weight-700");
    verify_item("weight-700[0]", &weight.items[0], &weight_specs[0], false);
    let weight_report = &weight.items[0];
    assert!(
        weight_report.plan.diagnostics.iter().any(|d| matches!(
            d,
            TypographyDiagnostic::WeightSubstituted { family, requested: 700, used: 600 } if family == "Inter"
        )),
        "应输出 Inter 700→600 的字重替代诊断: {:?}",
        weight_report.plan.diagnostics
    );
    assert!(
        weight_report.plan.diagnostics.iter().any(|d| matches!(
            d,
            TypographyDiagnostic::WeightSubstituted { family, requested: 700, used: 600 } if family == "Noto Sans SC"
        )),
        "应输出 Noto Sans SC 700→600 的字重替代诊断: {:?}",
        weight_report.plan.diagnostics
    );
    for run in weight_report
        .layout
        .lines
        .iter()
        .flat_map(|line| line.runs.iter())
    {
        assert_eq!(run.requested_weight, 700);
        assert_eq!(run.weight, 600, "合成粗体不启用，实际使用最近可用 600");
    }
    for trace in &weight_report.shaping {
        assert_eq!(
            trace.weight, 600,
            "真实塑形字重必须是替代后的 600: {trace:?}"
        );
        assert_eq!(trace.resolved_weight, Some(600), "{trace:?}");
    }
    assert_eq!(weight_report.plan.style.requested_weight, 700);

    // ---- 缺字兜底：系统 emoji 栈尾族 + MissingGlyph 诊断（真实塑形照常给出度量） ----
    let missing = by_name("missing-glyph");
    verify_item(
        "missing-glyph[0]",
        &missing.items[0],
        &missing_specs[0],
        true,
    );
    let missing_report = &missing.items[0];
    let missing_diag = missing_report
        .plan
        .diagnostics
        .iter()
        .find_map(|d| match d {
            TypographyDiagnostic::MissingGlyph {
                cluster,
                fallback_family,
            } if cluster == "🫩" => Some(fallback_family.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "应输出 🫩 的 MissingGlyph 兜底诊断: {:?}",
                missing_report.plan.diagnostics
            )
        });
    let missing_run = missing_report
        .layout
        .lines
        .iter()
        .flat_map(|line| line.runs.iter())
        .find(|run| run.text == "🫩")
        .expect("🫩 应产生一个 emoji run");
    assert_eq!(missing_run.family, missing_diag);
    assert!(missing_run.fallback);
    assert_eq!(missing_run.weight, 400);
    assert!(
        missing_report.shaping.iter().any(|trace| trace.text == "🫩"
            && trace.family == missing_diag
            && trace.width_dp >= 0.0),
        "兜底族也要经过真实塑形并给出度量"
    );
    println!(
        "真实窗口 Shaper 一致性通过：5 个用例；light-100 混排宽 {:.2} dp / 基线 {:.2} dp；emoji 夹具 13 项；错误诊断 {:?}",
        mixed.layout.content_width,
        mixed.layout.first_baseline.unwrap_or(0.0),
        weight_report.plan.diagnostics
    );
}
