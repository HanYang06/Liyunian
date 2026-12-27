#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::similar_names,
    clippy::uninlined_format_args,
    clippy::manual_assert_eq,
    clippy::assert_is_empty,
    clippy::redundant_closure_for_method_calls
)]
//! 文本叶测量（`TextMeasure` / `LeafMeasure`）与 Box 接线测试。
//!
//! - 纯值 mock `MeasureShaper`：`TextMeasure` + `Box::content` 的 Hug/换行/min-max/基线/固有宽度/省略号；
//! - 真实窗口 GPUI 塑形快照：`testing::measure_text_leaf_cases` 读回 `MeasureResult`、`Box` 测量与
//!   `TextLayout` 的一致性（`Shaper` 与适配层测量口径一致）。

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::box_model::{Constraints, LeafMeasure};
use gelv_ui::testing::{self, TextLeafCase};
use gelv_ui::typography::{
    FontCatalog, MeasureShaper, ShapeRequest, ShapeResult, Shaper, Text, TextMeasure, TextOverflow,
    TextWrap, TypographyError,
};
use gelv_ui::{Box, SizeRule, Theme, UiScale};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn catalog() -> &'static FontCatalog {
    static CATALOG: OnceLock<FontCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        FontCatalog::from_bundled_dir(repo_root().join("assets").join("fonts"))
            .expect("real assets catalog")
    })
}

fn theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("real theme prepares")
    })
}

/// 与 tests/typography_layout.rs 同一套确定性度量规则的 mock 测量 Shaper。
fn char_width(code: char, size: f64) -> f64 {
    let value = code as u32;
    if matches!(code, '\u{FE0F}' | '\u{FE0E}' | '\u{200D}' | '\u{20E3}')
        || (0x1F3FB..=0x1F3FF).contains(&value)
        || matches!(value, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF)
    {
        0.0
    } else if code == '…' || value < 0x80 {
        0.5 * size
    } else if value >= 0x2000 {
        size
    } else {
        0.75 * size
    }
}

struct MockMeasure;

impl MeasureShaper for MockMeasure {
    fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
        let width: f64 = request
            .text
            .chars()
            .map(|code| char_width(code, request.size_dp))
            .sum();
        ShapeResult {
            width,
            height: request.size_dp * 1.2,
            baseline: request.size_dp * 0.9,
        }
    }
}

/// 把 `MeasureShaper` 借成 `Text::layout` 需要的 `&mut dyn Shaper`（测试侧对比用）。
struct MockAdapter<'a>(&'a dyn MeasureShaper);

impl Shaper for MockAdapter<'_> {
    fn shape(&mut self, request: &ShapeRequest<'_>) -> ShapeResult {
        self.0.shape(request)
    }
}

fn approx(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

fn content_constraints(available_width: f64, max_width: f64) -> Constraints {
    Constraints {
        min_width: 0.0,
        max_width,
        min_height: 0.0,
        max_height: f64::INFINITY,
        available_width,
        available_height: f64::INFINITY,
    }
}

fn text_measure(text: Text) -> TextMeasure {
    TextMeasure::new(
        text,
        Arc::new(catalog().clone()),
        theme().clone(),
        Arc::new(MockMeasure),
    )
}

#[test]
fn text_measure_hug_measures_mock_shaper_layout_and_box_baseline() {
    let text = Text::body("abc def ghi");
    let measure = text_measure(text.clone());
    let constraints = content_constraints(120.0, 120.0);
    let mut adapter = MockAdapter(&MockMeasure);
    let layout = text
        .layout(&mut adapter, catalog(), theme(), Some(120.0))
        .expect("mock layout");
    assert_eq!(layout.lines.len(), 1);
    // 纯值 mock：14dp 字号下每个 ASCII 码点 0.5em = 7dp，11 个码点一条 77dp 的行。
    assert!(approx(layout.content_width, 77.0, 1e-9));
    assert!(approx(layout.size.height, 22.0, 1e-9));
    assert!(approx(layout.first_baseline.expect("baseline"), 15.2, 1e-9));
    let layout_for = measure.layout_for(constraints).expect("layout_for");
    assert_eq!(layout_for, layout, "TextMeasure 与 Text::layout 必须一致");
    let leaf = LeafMeasure::measure(&measure, constraints);
    assert!(approx(leaf.size.width, 77.0, 1e-9));
    assert!(approx(leaf.size.height, 22.0, 1e-9));
    assert!(approx(leaf.baseline, 15.2, 1e-9));
    assert!(leaf.has_baseline);
    assert!(approx(leaf.intrinsic.max_width, 77.0, 1e-9));
    assert!(approx(leaf.intrinsic.min_width, 7.0, 1e-9));
    assert!(approx(leaf.overflow.width, 0.0, 1e-9));
    // Box Hug：内容 = 叶测量结果；基线与固有宽度一致。
    let boxed = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .content(Arc::new(text_measure(text)));
    let measured = boxed.measure(theme(), constraints);
    assert!(approx(measured.size.width, 77.0, 1e-9));
    assert!(approx(measured.size.height, 22.0, 1e-9));
    assert!(approx(measured.baseline, 15.2, 1e-9));
    assert!(measured.has_baseline);
    assert!(approx(measured.intrinsic.min_width, 7.0, 1e-9));
    assert!(approx(measured.intrinsic.max_width, 77.0, 1e-9));
}

#[test]
fn text_measure_wraps_within_available_width_and_reports_intrinsic_widths() {
    let text = Text::body("abc def ghi");
    let measure = text_measure(text);
    let constraints = content_constraints(60.0, 60.0);
    let layout = measure.layout_for(constraints).expect("layout_for");
    // Word 换行："abc def "（8 码点 56dp）+ "ghi"（21dp）。
    assert_eq!(layout.lines.len(), 2);
    assert_eq!(layout.lines[0].text, "abc def ");
    assert_eq!(layout.lines[1].text, "ghi");
    assert!(approx(layout.content_width, 56.0, 1e-9));
    assert!(approx(layout.size.height, 44.0, 1e-9));
    let leaf = LeafMeasure::measure(&measure, constraints);
    assert!(approx(leaf.size.width, 56.0, 1e-9));
    assert!(approx(leaf.size.height, 44.0, 1e-9));
    assert!(approx(leaf.baseline, 15.2, 1e-9));
    assert!(approx(leaf.intrinsic.max_width, 77.0, 1e-9));
    assert!(approx(leaf.intrinsic.min_width, 7.0, 1e-9));
    assert!(approx(leaf.overflow.width, 0.0, 1e-9));
    let boxed = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .content(Arc::new(text_measure(Text::body("abc def ghi"))));
    let measured = boxed.measure(theme(), constraints);
    assert!(approx(measured.size.width, 56.0, 1e-9));
    assert!(approx(measured.size.height, 44.0, 1e-9));
    assert!(approx(measured.baseline, 15.2, 1e-9));
    assert!(measured.has_baseline);
    // 约束最小宽度：Hug 盒子被夹到 80dp，内容仍按可用宽度 60 换行。
    let min_box = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .content(Arc::new(text_measure(Text::body("abc def ghi"))));
    let widened = min_box.measure(
        theme(),
        Constraints {
            min_width: 80.0,
            ..constraints
        },
    );
    assert!(approx(widened.size.width, 80.0, 1e-9));
}

#[test]
fn text_measure_ellipsis_truncation_and_nowrap_overflow_with_mock_shaper() {
    let ellipsis_text = Text::body("abcdefghij")
        .wrap(TextWrap::NoWrap)
        .max_lines(1)
        .overflow(TextOverflow::Ellipsis);
    let measure = text_measure(ellipsis_text);
    let constraints = content_constraints(60.0, 60.0);
    let layout = measure.layout_for(constraints).expect("layout");
    assert!(layout.truncated);
    assert_eq!(layout.lines.len(), 1);
    assert!(layout.lines[0].ellipsized);
    assert_eq!(layout.lines[0].text, "abcdefg…");
    assert!(layout.lines[0].runs.last().is_some_and(|run| run.ellipsis));
    assert!(approx(layout.content_width, 56.0, 1e-9));
    let leaf = LeafMeasure::measure(&measure, constraints);
    assert!(approx(leaf.size.width, 56.0, 1e-9));
    assert!(approx(leaf.size.height, 22.0, 1e-9));
    assert!(approx(leaf.overflow.width, 0.0, 1e-9));
    // NoWrap + Clip：行宽 70dp 超出可用宽度 60 → 叶内容仍报告 70dp 宽与 10dp 溢出。
    let clip_text = Text::body("abcdefghij").wrap(TextWrap::NoWrap);
    let clip_measure = text_measure(clip_text);
    let clip_layout = clip_measure.layout_for(constraints).expect("layout");
    assert_eq!(clip_layout.lines.len(), 1);
    assert!(approx(clip_layout.content_width, 70.0, 1e-9));
    let clip_leaf = LeafMeasure::measure(&clip_measure, constraints);
    assert!(approx(clip_leaf.size.width, 70.0, 1e-9));
    assert!(approx(clip_leaf.overflow.width, 10.0, 1e-9));
}

struct BadMeasure;

impl MeasureShaper for BadMeasure {
    fn shape(&self, _request: &ShapeRequest<'_>) -> ShapeResult {
        ShapeResult {
            width: f64::NAN,
            height: -1.0,
            baseline: f64::INFINITY,
        }
    }
}

#[test]
fn text_measure_maps_invalid_shaper_metrics_to_invalid_shape_and_zero_fallback() {
    let measure = TextMeasure::new(
        Text::body("abc"),
        Arc::new(catalog().clone()),
        theme().clone(),
        Arc::new(BadMeasure),
    );
    let constraints = content_constraints(100.0, 100.0);
    let error = measure
        .layout_for(constraints)
        .expect_err("非法度量必须报错");
    assert!(
        matches!(error, TypographyError::InvalidShape { .. }),
        "应为 InvalidShape，实际: {error:?}"
    );
    // LeafMeasure 不能返回错误：按 0×0、无基线返回（Box 会正常测量为 0）。
    let fallback = LeafMeasure::measure(&measure, constraints);
    assert!(approx(fallback.size.width, 0.0, 1e-12));
    assert!(approx(fallback.size.height, 0.0, 1e-12));
    assert!(!fallback.has_baseline);
    assert!(approx(fallback.baseline, 0.0, 1e-12));
}

#[test]
fn real_window_shaper_leaf_measurements_match_typography_layout() {
    let long_cjk = "格律是理与念的界面基座：它把字体目录、emoji 呈现序列、断行、省略、对齐、行盒与基线都放在平台无关的排版核心里，适配层只负责用真实 GPUI 文本系统塑形与绘制。";
    let cases = vec![
        TextLeafCase {
            name: "body-hug-100".to_string(),
            theme: theme().clone(),
            ui_scale: UiScale::new(1.0).expect("ui scale"),
            text: Text::body("Hello, 理与念！"),
            constraints: content_constraints(300.0, 300.0),
        },
        TextLeafCase {
            name: "body-hug-200".to_string(),
            theme: theme().clone(),
            ui_scale: UiScale::new(2.0).expect("ui scale"),
            text: Text::body("Hello, 理与念！"),
            constraints: content_constraints(300.0, 300.0),
        },
        TextLeafCase {
            name: "heading-emoji".to_string(),
            theme: theme().clone(),
            ui_scale: UiScale::ONE,
            text: Text::heading("格律 Typography 2026 😀"),
            constraints: content_constraints(400.0, 400.0),
        },
        TextLeafCase {
            name: "long-cjk-wrapped".to_string(),
            theme: theme().clone(),
            ui_scale: UiScale::ONE,
            text: Text::body(long_cjk),
            constraints: content_constraints(180.0, 180.0),
        },
        TextLeafCase {
            name: "code-nowrap".to_string(),
            theme: theme().clone(),
            ui_scale: UiScale::ONE,
            text: Text::code("const n = 42;"),
            constraints: content_constraints(260.0, 260.0),
        },
        TextLeafCase {
            name: "ellipsis".to_string(),
            theme: theme().clone(),
            ui_scale: UiScale::ONE,
            text: Text::body("这是一段超过两行的长中文文本，用来验证省略号与最大行数在真实塑形下的测量与宽度一致性，末尾应当用真正的 U+2026 省略号收尾。")
                .max_lines(2)
                .overflow(TextOverflow::Ellipsis),
            constraints: content_constraints(160.0, 160.0),
        },
        TextLeafCase {
            name: "empty".to_string(),
            theme: theme().clone(),
            ui_scale: UiScale::ONE,
            text: Text::body(""),
            constraints: content_constraints(240.0, 240.0),
        },
    ];
    let session = testing::measure_text_leaf_cases(cases).expect("真实窗口文本叶测量会话必须成功");
    assert_eq!(session.cases.len(), 7);
    assert!(session.system_scale > 0.0);
    let by_name = |name: &str| {
        session
            .cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("缺少用例 {name}"))
    };
    for case in &session.cases {
        let layout = &case.layout;
        let measured = case.measured;
        assert!(
            approx(measured.size.height, layout.size.height, 1e-9),
            "{}: 叶高度必须等于 layout.size.height",
            case.name
        );
        assert!(
            approx(measured.size.width, layout.content_width, 1e-9),
            "{}: 叶宽度必须等于 layout.content_width（实际 {} vs {}）",
            case.name,
            measured.size.width,
            layout.content_width
        );
        assert_eq!(measured.has_baseline, layout.first_baseline.is_some());
        let expected_baseline = layout.first_baseline.unwrap_or(layout.size.height);
        assert!(
            approx(measured.baseline, expected_baseline, 1e-9),
            "{}: 叶基线必须等于 layout 首行基线",
            case.name
        );
        assert!(measured.intrinsic.min_width <= measured.intrinsic.max_width + 1e-9);
        assert!(measured.intrinsic.max_width >= measured.size.width - 1e-9);
        assert!(measured.intrinsic.min_width > 0.0 || layout.is_empty());
        // Box Hug 与叶测量一致（border/padding 为 0）：尺寸、基线、固有宽度。
        assert!(
            approx(case.box_measured.size.width, measured.size.width, 1e-9),
            "{}: Box Hug 宽 {} vs 叶 {}",
            case.name,
            case.box_measured.size.width,
            measured.size.width
        );
        assert!(approx(
            case.box_measured.size.height,
            measured.size.height,
            1e-9
        ));
        assert!(approx(case.box_measured.baseline, measured.baseline, 1e-9));
        // 真实 GPUI 塑形的宽度/高度/基线必须有限且量纲合理。
        for trace in &case.shaping {
            assert!(
                trace.width_dp.is_finite() && trace.width_dp >= 0.0,
                "{:?}",
                trace
            );
            assert!(
                trace.height_dp.is_finite() && trace.height_dp > 0.0,
                "{:?}",
                trace
            );
            assert!(
                trace.baseline_dp.is_finite() && trace.baseline_dp > 0.0,
                "{:?}",
                trace
            );
            assert!(trace.height_dp >= trace.baseline_dp, "{:?}", trace);
        }
        if !layout.is_empty() {
            assert!(
                !case.shaping.is_empty(),
                "{}: 非空文本必须有塑形留痕",
                case.name
            );
            let strut = case
                .shaping
                .iter()
                .find(|trace| trace.text.is_empty())
                .unwrap_or_else(|| panic!("{}: 应有空串 strut 请求", case.name));
            assert!(approx(strut.width_dp, 0.0, 1e-12));
            assert!(strut.glyph_count == 0);
            assert!(strut.missing_glyph_count == 0);
            assert!(strut.height_dp > 0.0 && strut.baseline_dp > 0.0);
        }
        if case.name == "empty" {
            assert!(layout.is_empty());
            assert!(approx(layout.size.width, 0.0, 1e-12));
            assert!(approx(layout.size.height, 0.0, 1e-12));
            assert!(case.shaping.is_empty(), "空文本不产生任何塑形请求");
            assert!(!measured.has_baseline);
        }
    }
    // 长中文在 180dp 内按 Word 换行（多行）且不溢出宽度预算。
    let wrapped = by_name("long-cjk-wrapped");
    assert!(
        wrapped.layout.lines.len() >= 3,
        "长中文应换行: {}",
        wrapped.layout.lines.len()
    );
    assert!(wrapped.layout.content_width <= 180.0 + 1e-6);
    for line in &wrapped.layout.lines {
        assert!(line.width <= 180.0 + 1e-6, "行宽不得超预算: {}", line.width);
        for run in &line.runs {
            assert!(!run.text.is_empty());
        }
    }
    let wrapped_shaping = &wrapped.shaping;
    assert!(
        wrapped_shaping
            .iter()
            .all(|trace| trace.missing_glyph_count == 0)
    );
    // 省略号：max_lines(2) + Ellipsis 截断，末行以 U+2026 收尾；塑形留痕包含省略号请求。
    let ellipsis = by_name("ellipsis");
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
            .any(|trace| trace.text == "…" && trace.width_dp > 0.0),
        "省略号必须用真正的 U+2026 真实塑形"
    );
    assert!(ellipsis.layout.content_width <= 160.0 + 1e-6);
    // 100% 与 200% 缩放的 dp 口径测量一致。
    let at_100 = by_name("body-hug-100");
    let at_200 = by_name("body-hug-200");
    assert_eq!(at_100.layout.lines.len(), at_200.layout.lines.len());
    assert!(
        approx(at_100.measured.size.width, at_200.measured.size.width, 0.5),
        "dp 宽度 100% vs 200%: {} vs {}",
        at_100.measured.size.width,
        at_200.measured.size.width
    );
    assert!(approx(
        at_100.measured.size.height,
        at_200.measured.size.height,
        1e-9
    ));
    assert!(
        approx(at_100.measured.baseline, at_200.measured.baseline, 0.05),
        "dp 基线 100% vs 200%: {} vs {}",
        at_100.measured.baseline,
        at_200.measured.baseline
    );
    println!(
        "文本叶测量通过：{} 个用例；body-hug 100% 宽 {:.2} dp / 高 {:.2} dp / 基线 {:.2} dp；长中文 {} 行",
        session.cases.len(),
        at_100.measured.size.width,
        at_100.measured.size.height,
        at_100.measured.baseline,
        wrapped.layout.lines.len()
    );
}
