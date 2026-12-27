#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::items_after_statements,
    clippy::float_cmp,
    clippy::vec_init_then_push,
    clippy::cast_lossless,
    clippy::collapsible_if,
    clippy::semicolon_if_nothing_returned,
    clippy::type_complexity,
    clippy::manual_range_contains,
    clippy::uninlined_format_args,
    clippy::manual_assert_eq,
    clippy::assert_is_empty,
    clippy::redundant_closure_for_method_calls
)]
//! 公开 `Text` 原语驱动的真实窗口截图 + 像素/几何回归与基线（`tests/baselines/text/`）。
//!
//! 用例：light / dark × 100% / 200% 有效 UiScale 的完整排版样本（混排、全角标点、长中文 Word 换行、
//! 长 URL Anywhere 换行、省略号/最大行数、NoWrap+Clip 矩形裁剪、Start/Center/End 对齐、七种语义 tone、
//! 13 个 emoji 夹具、空串），再加一个 tracking=1.5dp 主题的 100% 用例（验证字距真的影响绘制位置）。
//!
//! 每个文本项都由公开 `Text` 经排版核心（`layout_text` + GPUI `Shaper`）得到 `TextLayout` 再映射到
//! `Node::Text` 逐簇绘制；测试不再手写 run/字号/字体夹具。断言：
//! 1. 基线：`tests/baselines/text/<case>.png` 逐像素零差异（更新用 `GELV_UPDATE_BASELINES=1`，需评审）；
//! 2. 几何/基线：行盒、首行基线、对齐偏移、尺寸与 100%/200% 的 dp 一致性；
//! 3. 非空白与颜色：每个可见文本项区域有墨迹；Primary/Secondary/Muted/Disabled/Danger/OnAccent/Inverse
//!    行最接近的墨迹像素与主题 `color.text.*` token 值在抗锯齿容差内；
//! 4. emoji：13 个夹具逐项有墨迹、无缺字方框；Twemoji 覆盖的项出现高饱和彩色像素，单色回退项（1️⃣、
//!    ✓、❤）是单色墨迹；
//! 5. 省略号/对齐/裁剪：末行以 U+2026 收尾且墨迹不超宽度预算；Center/End 墨迹落在对齐后的区间；
//!    `NoWrap+Clip` 在裁剪矩形外无墨迹、矩形内有墨迹；
//! 6. tracking：同一文本在 tracking=1.5dp 主题下的墨迹宽度大于普通主题（逐簇字距进入绘制位置）。
//!
//! 失败诊断写 `target/gelv-ui-failures/text-<case>/`（actual.png、diff.png、report.txt）。
//! 本文件只启动一次真实窗口会话（一个测试二进制只能 `application().run` 一次）。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gelv_theme::{ThemeBundle, ThemeProfile, ThemeSource};
use gelv_token::{Color, Length, Token};
use gelv_ui::geometry::{Point, Rect};
use gelv_ui::testing::{
    self, CapturedImage, RenderedTypographyCase, TextItem, TextItemReport, TypographyCase,
    diff_images, load_png, save_png,
};
use gelv_ui::typography::{RunKind, Text, TextAlign, TextOverflow, TextTone, TextWrap};
use gelv_ui::{Box, Theme, UiScale, tokens};

const VIEWPORT_WIDTH: f64 = 1280.0;
const VIEWPORT_HEIGHT: f64 = 800.0;
const TRACKING: &str = "1.5dp";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn baseline_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baselines/text")
}

fn failure_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/gelv-ui-failures")
}

/// 以真实 themes/base.css 为底，把 tracking 0dp 替换为 `1.5dp` 后准备 Light 主题。
fn tracking_theme() -> Theme {
    let root = repo_root();
    let base = std::fs::read_to_string(root.join("themes/base.css")).expect("base.css");
    assert!(base.contains("tracking: 0dp"));
    let base = base.replace("tracking: 0dp", &format!("tracking: {TRACKING}"));
    let mut bundle = ThemeBundle::new(ThemeSource::css_inline("base", "base.css", base));
    for profile in ThemeProfile::ALL {
        let path = root.join("themes").join(format!("{}.css", profile.name()));
        let text = std::fs::read_to_string(&path).expect("profile css");
        bundle = bundle.with_profile(
            profile,
            ThemeSource::css_inline(profile.name(), path.display().to_string(), text),
        );
    }
    Theme::prepare(&bundle, ThemeProfile::Light).expect("tracking theme prepares")
}

/// 文本项在绘制/像素检查里的类别。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    /// 对齐断言：Center / End 的墨迹应落在对齐后的区间。
    Center,
    End,
    /// 省略号 + 最大行数：末行 U+2026，墨迹不超宽度预算。
    Ellipsis,
    /// NoWrap + Clip + 节点裁剪矩形：矩形外无墨迹。
    Clipped,
    EmojiColored,
    EmojiMono,
    Empty,
    /// 与普通主题同文本比对墨迹宽度（tracking 生效）。
    Tracking,
}

struct Expected {
    item: TextItem,
    max_width: Option<f64>,
    align: TextAlign,
    tone: Token<Color>,
    kind: Kind,
    /// 区域背景（默认 BG_CANVAS；OnAccent/Inverse 落在 ACCENT_DEFAULT 色块上）。
    background: Token<Color>,
}

fn body_spec(
    text: Text,
    origin: (f64, f64),
    max_width: Option<f64>,
    align: TextAlign,
    tone: Token<Color>,
    kind: Kind,
) -> Expected {
    Expected {
        item: TextItem {
            text,
            origin: Point::new(origin.0, origin.1),
            max_width,
            clip: None,
        },
        max_width,
        align,
        tone,
        kind,
        background: tokens::BG_CANVAS,
    }
}

fn accent_spec(text: Text, origin: (f64, f64), tone: Token<Color>) -> Expected {
    Expected {
        item: TextItem {
            text,
            origin: Point::new(origin.0, origin.1),
            max_width: Some(88.0),
            clip: None,
        },
        max_width: Some(88.0),
        align: TextAlign::Start,
        tone,
        kind: Kind::Plain,
        background: tokens::ACCENT_DEFAULT,
    }
}

/// 绝对定位的色块（用零尺寸盒子逐层 offset 累加 token 距离，坐标由主题 token 值推导）。
fn offset_chain(pairs: &[(Token<Length>, Token<Length>)], leaf: Box) -> Box {
    let mut current = leaf;
    for &(x, y) in pairs.iter().rev() {
        current = Box::new().offset(x, y).child(current);
    }
    current
}

fn dp(theme: &Theme, token: Token<Length>) -> f64 {
    theme.snapshot().get(token).dp()
}

/// 主样本的构造：返回（背景场景、文本项期望列表）。
fn specimen(theme: &Theme) -> (Box, Vec<Expected>) {
    let long_cjk = "格律是理与念的界面基座：它把字体目录、emoji 呈现序列、断行、省略、对齐、行盒与基线都放在平台无关的排版核心里，适配层只负责用真实 GPUI 文本系统塑形与绘制。";
    let mut specs: Vec<Expected> = Vec::new();
    // 行 0：标题混排（中文/英文/数字）。
    specs.push(body_spec(
        Text::heading("格律 Typography 2026"),
        (16.0, 12.0),
        Some(520.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Plain,
    ));
    // 行 1：正文混排 + 全角标点。
    specs.push(body_spec(
        Text::body("Hello, 理与念！全角标点：，。？！；（）【】 1234567890")
            .tone(TextTone::Secondary),
        (16.0, 48.0),
        Some(700.0),
        TextAlign::Start,
        tokens::TEXT_SECONDARY,
        Kind::Plain,
    ));
    // 行 2：Word 换行段落（中英混排、数字、全角标点）。
    specs.push(body_spec(
        Text::body("The quick brown fox jumps over the lazy dog. 理与念排版测试：中英文混排、数字 1234567890 与全角标点（，。！？）。"),
        (16.0, 76.0),
        Some(340.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Plain,
    ));
    // 行 3：长中文 Word 换行（多行）。
    specs.push(body_spec(
        Text::body(long_cjk),
        (16.0, 150.0),
        Some(340.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Plain,
    ));
    // 行 4：长 URL Anywhere 换行。
    specs.push(body_spec(
        Text::body(
            "https://example.com/liyunian/gelv/typography/integration?with=long&query=value",
        )
        .wrap(TextWrap::Anywhere),
        (16.0, 250.0),
        Some(200.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Plain,
    ));
    // 行 4 右：Ellipsis + max_lines(2)。
    specs.push(body_spec(
        Text::body(long_cjk)
            .max_lines(2)
            .overflow(TextOverflow::Ellipsis),
        (240.0, 250.0),
        Some(180.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Ellipsis,
    ));
    // 行 4 右更远：NoWrap + Clip + 节点矩形裁剪（行宽超预算，裁在矩形处）。
    let mut clip_spec = body_spec(
        Text::body("A very long single line that must overflow the clip box in this test")
            .wrap(TextWrap::NoWrap),
        (450.0, 250.0),
        Some(120.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Clipped,
    );
    clip_spec.item.clip = Some(Rect::new(450.0, 250.0, 120.0, 22.0));
    specs.push(clip_spec);
    // 行 4 下方：NoWrap + Ellipsis + max_lines(1)。
    specs.push(body_spec(
        Text::body("Another long single line that ends with an ellipsis")
            .wrap(TextWrap::NoWrap)
            .max_lines(1)
            .overflow(TextOverflow::Ellipsis),
        (450.0, 286.0),
        Some(120.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Ellipsis,
    ));
    // 行 5：Center / End / Start 对齐（NoWrap；对齐参考宽度 = max_width）。
    specs.push(body_spec(
        Text::body("Centered 居中")
            .align(TextAlign::Center)
            .wrap(TextWrap::NoWrap)
            .tone(TextTone::Danger),
        (16.0, 326.0),
        Some(200.0),
        TextAlign::Center,
        tokens::TEXT_DANGER,
        Kind::Center,
    ));
    specs.push(body_spec(
        Text::body("End 右对齐")
            .align(TextAlign::End)
            .wrap(TextWrap::NoWrap)
            .tone(TextTone::Muted),
        (240.0, 326.0),
        Some(200.0),
        TextAlign::End,
        tokens::TEXT_MUTED,
        Kind::End,
    ));
    specs.push(body_spec(
        Text::body("Start 左对齐").wrap(TextWrap::NoWrap),
        (470.0, 326.0),
        Some(200.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Plain,
    ));
    // 行 5b：max_lines(1) + Clip（不追加省略号）。
    specs.push(body_spec(
        Text::body(long_cjk).max_lines(1),
        (16.0, 356.0),
        Some(260.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Plain,
    ));
    // 行 5c：tracking 对比文本（NoWrap；在 light-100-tracking 里同文本再画一次比对墨迹宽度）。
    specs.push(body_spec(
        Text::body("Tracking 理与念 12345").wrap(TextWrap::NoWrap),
        (470.0, 356.0),
        Some(400.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Tracking,
    ));
    // 行 6：语义 tone 行（Primary / Secondary / Muted / Disabled）。
    specs.push(body_spec(
        Text::label("Primary 标签"),
        (16.0, 388.0),
        Some(150.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Plain,
    ));
    specs.push(body_spec(
        Text::label("Secondary 次要").tone(TextTone::Secondary),
        (150.0, 388.0),
        Some(150.0),
        TextAlign::Start,
        tokens::TEXT_SECONDARY,
        Kind::Plain,
    ));
    specs.push(body_spec(
        Text::label("Muted 弱化").tone(TextTone::Muted),
        (280.0, 388.0),
        Some(150.0),
        TextAlign::Start,
        tokens::TEXT_MUTED,
        Kind::Plain,
    ));
    specs.push(body_spec(
        Text::label("Disabled 禁用").tone(TextTone::Disabled),
        (420.0, 388.0),
        Some(150.0),
        TextAlign::Start,
        tokens::TEXT_DISABLED,
        Kind::Plain,
    ));
    // 行 6 右上：ACCENT_DEFAULT 色块上的 OnAccent 与 Inverse 文本（由 Box 场景画出色块，文本画在其上）。
    let x = dp(theme, tokens::SPACE_10) * 6.0 + dp(theme, tokens::SPACE_6);
    let y_onaccent = dp(theme, tokens::SPACE_4);
    let y_inverse = dp(theme, tokens::SPACE_8) + dp(theme, tokens::SPACE_4);
    specs.push(accent_spec(
        Text::label("强调 Aa").tone(TextTone::OnAccent),
        (x + 4.0, y_onaccent + 6.0),
        tokens::TEXT_ONACCENT,
    ));
    specs.push(accent_spec(
        Text::label("Inverse 反色").tone(TextTone::Inverse),
        (x + 4.0, y_inverse + 6.0),
        tokens::TEXT_INVERSE,
    ));
    // 行 7：13 个 emoji 夹具（两行网格，每格 92dp）。
    let colored = [
        "❤️",
        "⚠️",
        "☀️",
        "1️⃣",
        "🇨🇳",
        "👍🏽",
        "👨‍👩‍👧‍👦",
        "🧑‍💻",
        "⭐",
        "✅",
        "❌",
    ];
    let mono = ["✓", "❤"];
    for (index, fixture) in colored.iter().chain(mono.iter()).enumerate() {
        let (row, col) = if index < 7 {
            (0, index)
        } else {
            (1, index - 7)
        };
        let origin = (16.0 + col as f64 * 92.0, 430.0 + row as f64 * 28.0);
        specs.push(body_spec(
            Text::body(*fixture),
            origin,
            Some(80.0),
            TextAlign::Start,
            tokens::TEXT_PRIMARY,
            if matches!(index, 3 | 11 | 12) {
                Kind::EmojiMono
            } else {
                Kind::EmojiColored
            },
        ));
    }
    // 行 8：空串（0 行、0×0、无墨迹）。
    specs.push(body_spec(
        Text::body(""),
        (16.0, 486.0),
        Some(100.0),
        TextAlign::Start,
        tokens::TEXT_PRIMARY,
        Kind::Empty,
    ));
    // 背景场景：根画布 + 两个 ACCENT_DEFAULT 色块（各 96×32dp，位置由 token 累加）。
    let step = |dy: f64| -> Vec<(Token<Length>, Token<Length>)> {
        let mut pairs: Vec<(Token<Length>, Token<Length>)> = Vec::new();
        for _ in 0..6 {
            pairs.push((tokens::SPACE_10, tokens::SPACE_0));
        }
        // x 余下 24dp、y 用 SPACE_* 组合：dy=12 → SPACE_4；dy=60 → SPACE_8 + SPACE_4。
        if dy > 48.0 {
            pairs.push((tokens::SPACE_6, tokens::SPACE_8));
            pairs.push((tokens::SPACE_0, tokens::SPACE_4));
        } else {
            pairs.push((tokens::SPACE_6, tokens::SPACE_4));
        }
        pairs
    };
    let block = |dy: f64| -> Box {
        offset_chain(
            &step(dy),
            Box::new()
                .width(gelv_ui::SizeRule::fixed(tokens::SPACE_10))
                .height(gelv_ui::SizeRule::fixed(tokens::SPACE_7))
                .background(tokens::ACCENT_DEFAULT),
        )
    };
    let scene = Box::new()
        .background(tokens::BG_CANVAS)
        .child(block(y_onaccent))
        .child(block(y_inverse));
    (scene, specs)
}

/// tracking 用例的文本项（同文本在 no-tracking light-100 样本中也有一项，用于墨迹宽度对比）。
fn tracking_specs() -> Vec<Expected> {
    vec![
        body_spec(
            Text::body("Tracking 理与念 12345").wrap(TextWrap::NoWrap),
            (16.0, 16.0),
            Some(400.0),
            TextAlign::Start,
            tokens::TEXT_PRIMARY,
            Kind::Tracking,
        ),
        body_spec(
            Text::heading("格律 Tracking 2026").wrap(TextWrap::NoWrap),
            (16.0, 56.0),
            Some(500.0),
            TextAlign::Start,
            tokens::TEXT_PRIMARY,
            Kind::Plain,
        ),
        body_spec(
            Text::body("Center 居中")
                .align(TextAlign::Center)
                .wrap(TextWrap::NoWrap)
                .tone(TextTone::Danger),
            (16.0, 104.0),
            Some(300.0),
            TextAlign::Center,
            tokens::TEXT_DANGER,
            Kind::Center,
        ),
        body_spec(
            Text::body("End 右对齐")
                .align(TextAlign::End)
                .wrap(TextWrap::NoWrap)
                .tone(TextTone::Muted),
            (16.0, 140.0),
            Some(300.0),
            TextAlign::End,
            tokens::TEXT_MUTED,
            Kind::End,
        ),
    ]
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn channel_diff(left: [u8; 3], right: [u8; 3]) -> u32 {
    (0..3)
        .map(|index| u32::from(left[index].abs_diff(right[index])))
        .max()
        .unwrap_or(0)
}

fn pixel_rgb(image: &CapturedImage, x: u32, y: u32) -> [u8; 3] {
    let pixel = image.pixel(x, y).expect("像素坐标必须落在图像内");
    [pixel[0], pixel[1], pixel[2]]
}

fn dp_rect_px(rect: Rect, effective: f64) -> (i64, i64, i64, i64) {
    let x = (rect.origin.x * effective).round() as i64;
    let y = (rect.origin.y * effective).round() as i64;
    let right = (rect.right() * effective).round() as i64;
    let bottom = (rect.bottom() * effective).round() as i64;
    (x, y, right, bottom)
}

fn iter_region(
    image: &CapturedImage,
    region: (i64, i64, i64, i64),
) -> impl Iterator<Item = (u32, u32, [u8; 3])> + '_ {
    let width = i64::from(image.width());
    let height = i64::from(image.height());
    let (left, top, right, bottom) = region;
    (top.max(0)..bottom.min(height)).flat_map(move |y| {
        (left.max(0)..right.min(width))
            .map(move |x| (x as u32, y as u32, pixel_rgb(image, x as u32, y as u32)))
    })
}

fn ink_count(image: &CapturedImage, region: (i64, i64, i64, i64), background: [u8; 3]) -> usize {
    iter_region(image, region)
        .filter(|(_, _, pixel)| channel_diff(*pixel, background) > 16)
        .count()
}

fn chromatic_count(
    image: &CapturedImage,
    region: (i64, i64, i64, i64),
    background: [u8; 3],
) -> usize {
    iter_region(image, region)
        .filter(|(_, _, pixel)| {
            if channel_diff(*pixel, background) <= 16 {
                return false;
            }
            let max = pixel.iter().copied().max().unwrap_or(0);
            let min = pixel.iter().copied().min().unwrap_or(0);
            max - min > 40
        })
        .count()
}

fn nearest_ink(
    image: &CapturedImage,
    region: (i64, i64, i64, i64),
    expected: [u8; 3],
) -> (u32, usize) {
    let mut best = u32::MAX;
    let mut close = 0usize;
    for (_, _, pixel) in iter_region(image, region) {
        let distance = channel_diff(pixel, expected);
        if distance < best {
            best = distance;
        }
        if distance <= 80 {
            close += 1;
        }
    }
    (best, close)
}

/// 区域内墨迹的物理像素包围盒（与背景差 > 24 的像素）。
fn ink_bbox(
    image: &CapturedImage,
    region: (i64, i64, i64, i64),
    background: [u8; 3],
) -> Option<(i64, i64, i64, i64)> {
    let mut bbox: Option<(i64, i64, i64, i64)> = None;
    for (x, y, pixel) in iter_region(image, region) {
        if channel_diff(pixel, background) > 24 {
            let x = i64::from(x);
            let y = i64::from(y);
            bbox = Some(match bbox {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    bbox
}

fn approx(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

fn item_rect(spec: &Expected, report: &TextItemReport) -> Rect {
    let layout = &report.layout;
    // Center/End/Ellipsis 需要完整参考宽度来覆盖对齐后的墨迹；其余按实际内容宽度取区域，
    // 避免把相邻色块/文本项的像素算进本项。
    let width = match spec.kind {
        Kind::Center | Kind::End | Kind::Ellipsis => spec
            .max_width
            .unwrap_or(layout.content_width)
            .max(layout.content_width),
        _ => layout.content_width + layout.lines.first().map_or(0.0, |line| line.offset_x),
    };
    let height = layout
        .size
        .height
        .max(layout.lines.first().map_or(0.0, |line| line.height));
    Rect::new(
        spec.item.origin.x,
        spec.item.origin.y,
        width.max(1.0),
        height.max(1.0),
    )
}

fn verify_case(
    case: &RenderedTypographyCase,
    theme: &Theme,
    specs: &[Expected],
    update: bool,
    baselines: &Path,
    failures: &mut Vec<String>,
) {
    let effective = f64::from(case.ui_scale.effective());
    let image = &case.image;
    let bg = rgb_of(theme, tokens::BG_CANVAS);
    if case.items.len() != specs.len() {
        failures.push(format!(
            "文本项数量不符：期望 {} 实际 {}",
            specs.len(),
            case.items.len()
        ));
        return;
    }
    for (index, (report, spec)) in case.items.iter().zip(specs.iter()).enumerate() {
        let label = format!("item[{index}]");
        let layout = &report.layout;
        let plan = &report.plan;
        let expected_color = spec.tone.key();
        if report.color_token != expected_color {
            failures.push(format!(
                "{label}: tone token {} != 期望 {expected_color}",
                report.color_token
            ));
        }
        let region_bg = rgb_of(theme, spec.background);
        // 基础几何/基线断言。
        if spec.kind == Kind::Empty {
            if !layout.is_empty() {
                failures.push(format!("{label}: 空串应产生 0 行"));
            }
            if !approx(layout.size.width, 0.0, 1e-12) || !approx(layout.size.height, 0.0, 1e-12) {
                failures.push(format!("{label}: 空串应为 0×0，实际 {:?}", layout.size));
            }
            if layout.first_baseline.is_some() {
                failures.push(format!("{label}: 空串不应有首行基线"));
            }
            let region = dp_rect_px(
                Rect::new(spec.item.origin.x, spec.item.origin.y, 100.0, 8.0),
                effective,
            );
            let ink = ink_count(image, region, bg);
            if ink != 0 {
                failures.push(format!("{label}: 空串区域不应有任何墨迹（{ink}）"));
            }
            continue;
        }
        if layout.is_empty() {
            failures.push(format!("{label}: 非空文本不应产生空布局"));
            continue;
        }
        let line_height = plan.style.line_height;
        if !approx(
            layout.size.height,
            layout.lines.len() as f64 * line_height,
            1e-9,
        ) {
            failures.push(format!(
                "{label}: 高度 {} != 行数 {} × 行高 {}",
                layout.size.height,
                layout.lines.len(),
                line_height
            ));
        }
        if let Some(expected_width) = spec.max_width {
            if !approx(layout.size.width, expected_width, 1e-9) {
                failures.push(format!(
                    "{label}: 有 max_width 时 size.width 应等于 {expected_width}，实际 {}",
                    layout.size.width
                ));
            }
        }
        if layout.first_baseline != layout.lines.first().map(|line| line.top + line.baseline) {
            failures.push(format!("{label}: 首行基线与行盒不一致"));
        }
        for (line_index, line) in layout.lines.iter().enumerate() {
            if !approx(line.top, line_index as f64 * line_height, 1e-9) {
                failures.push(format!("{label}: 第 {line_index} 行 top {} 错位", line.top));
            }
            if !approx(line.height, line_height, 1e-9) {
                failures.push(format!(
                    "{label}: 第 {line_index} 行高 {} != {line_height}",
                    line.height
                ));
            }
            let expected_offset = if spec.align == TextAlign::Start {
                0.0
            } else if spec.align == TextAlign::Center {
                (spec.max_width.unwrap_or(layout.content_width) - line.width) / 2.0
            } else {
                spec.max_width.unwrap_or(layout.content_width) - line.width
            };
            if !approx(line.offset_x, expected_offset, 1e-6) {
                failures.push(format!(
                    "{label}: 第 {line_index} 行对齐偏移 {} != {expected_offset}",
                    line.offset_x
                ));
            }
            // NoWrap + Clip 的行允许超预算（由调用方按裁剪矩形切掉）；其余换行/省略用例不得超预算。
            if spec.kind != Kind::Clipped
                && line.width > spec.max_width.unwrap_or(f64::INFINITY) + 1e-6
            {
                failures.push(format!(
                    "{label}: 第 {line_index} 行宽 {} 超预算 {:?}",
                    line.width, spec.max_width
                ));
            }
            for run in &line.runs {
                if run.kind == RunKind::Emoji && run.weight != 400 {
                    failures.push(format!("{label}: emoji run 字重 {} != 400", run.weight));
                }
            }
        }
        // 塑形留痕：缺字计数/emoji 着色/字体族解析。
        for trace in &report.shaping {
            if trace.missing_glyph_count != 0 {
                failures.push(format!("{label}: 塑形出现缺字方框: {trace:?}"));
            }
            if !trace.width_dp.is_finite() || trace.width_dp < 0.0 {
                failures.push(format!("{label}: 非法塑形宽度: {trace:?}"));
            }
        }
        if matches!(spec.kind, Kind::EmojiColored | Kind::EmojiMono) {
            let fixture = spec.item.text.content();
            if let Some(trace) = report.shaping.iter().find(|trace| trace.text == fixture) {
                if trace.glyph_count == 0 {
                    failures.push(format!("{label}: emoji 夹具 {fixture} 无字形（空白）"));
                }
                let expected_family = if fixture == "1️⃣" {
                    "Noto Emoji"
                } else if fixture == "✓" || fixture == "❤" {
                    "Inter"
                } else {
                    "Twemoji Mozilla"
                };
                if trace.family != expected_family {
                    failures.push(format!(
                        "{label}: emoji 夹具 {fixture} 期望族 {expected_family}，实际 {}",
                        trace.family
                    ));
                }
                if trace.weight != 400 {
                    failures.push(format!(
                        "{label}: emoji 夹具 {fixture} 字重 {} != 400",
                        trace.weight
                    ));
                }
                if spec.kind == Kind::EmojiColored && trace.emoji_glyph_count == 0 {
                    failures.push(format!(
                        "{label}: 彩色 emoji 夹具 {fixture} 应有 COLR 彩色字形（is_emoji=0）"
                    ));
                }
                if spec.kind == Kind::EmojiMono && trace.emoji_glyph_count != 0 {
                    failures.push(format!(
                        "{label}: 单色/文字呈现夹具 {fixture} 不应标记为彩色 emoji（is_emoji={}）",
                        trace.emoji_glyph_count
                    ));
                }
            } else {
                failures.push(format!("{label}: emoji 夹具 {fixture} 缺少塑形留痕"));
            }
        }
        // 区域：按项的对齐与裁剪推导。
        let (_, ink_region) = if spec.kind == Kind::Clipped {
            let clip = spec.item.clip.expect("Clipped 必须有 clip 矩形");
            (dp_rect_px(clip, effective), dp_rect_px(clip, effective))
        } else {
            let rect = item_rect(spec, report);
            let padded = Rect::new(
                rect.origin.x - 1.0,
                rect.origin.y - 1.0,
                rect.size.width + 2.0,
                rect.size.height + 2.0,
            );
            (dp_rect_px(padded, effective), dp_rect_px(padded, effective))
        };
        let ink = ink_count(image, ink_region, region_bg);
        let min_ink = if matches!(spec.kind, Kind::EmojiColored | Kind::EmojiMono) {
            6
        } else {
            12
        };
        if ink < min_ink {
            failures.push(format!("{label}: 区域墨迹过少（{ink}），文本可能为空"));
        }
        let bbox = ink_bbox(image, ink_region, region_bg);
        // tone 颜色：最近墨迹像素必须接近语义 token 颜色。
        let check_tone = !matches!(spec.kind, Kind::EmojiColored | Kind::EmojiMono);
        if check_tone {
            let expected = rgb_of(theme, spec.tone);
            let (best, close) = nearest_ink(image, ink_region, expected);
            if best > 110 || close < 2 {
                failures.push(format!(
                    "{label}: 颜色不符 tone {}：最近墨迹差 {best}，近色像素 {close}（期望 {expected:?}）",
                    spec.tone.key()
                ));
            }
        }
        match spec.kind {
            Kind::Clipped => {
                let clip = spec.item.clip.expect("clip");
                // 裁剪矩形外（右侧 200dp 内）不得有墨迹。
                let outside = dp_rect_px(
                    Rect::new(
                        clip.right(),
                        clip.origin.y - 1.0,
                        200.0,
                        clip.size.height + 2.0,
                    ),
                    effective,
                );
                let outside_ink = ink_count(image, outside, bg);
                if outside_ink != 0 {
                    failures.push(format!("{label}: 裁剪矩形外出现 {outside_ink} 个墨迹像素"));
                }
                if layout.content_width <= clip.size.width + 1.0 {
                    failures.push(format!(
                        "{label}: Clip 用例的内容宽 {} 未超预算 {}（对照失效）",
                        layout.content_width, clip.size.width
                    ));
                }
            }
            Kind::Ellipsis => {
                if !layout.truncated {
                    failures.push(format!("{label}: Ellipsis 用例应标记 truncated"));
                }
                let last = layout.lines.last().expect("last line");
                if !last.ellipsized || !last.text.ends_with('…') {
                    failures.push(format!(
                        "{label}: Ellipsis 末行应以 U+2026 收尾，实际 {:?}",
                        last.text
                    ));
                }
                if !last.runs.last().is_some_and(|run| run.ellipsis) {
                    failures.push(format!("{label}: Ellipsis 末行应有省略号 run"));
                }
                if !report
                    .shaping
                    .iter()
                    .any(|trace| trace.text == "…" && trace.width_dp > 0.0)
                {
                    failures.push(format!("{label}: 省略号必须经真实塑形（U+2026）"));
                }
                if let Some((x0, _, x1, _)) = bbox {
                    let limit =
                        (spec.item.origin.x + spec.max_width.unwrap_or(0.0) + 3.0) * effective;
                    if x1 as f64 > limit {
                        failures.push(format!("{label}: 省略号行墨迹右缘 {x1} 超预算 {limit:.1}"));
                    }
                    if x0 < 0 {
                        failures.push(format!("{label}: 墨迹越界 {x0}"));
                    }
                }
            }
            Kind::Center | Kind::End => {
                let line = &layout.lines[0];
                if let Some((x0, _, x1, _)) = bbox {
                    let x0_dp = x0 as f64 / effective;
                    let x1_dp = x1 as f64 / effective;
                    let expected_left = spec.item.origin.x + line.offset_x;
                    let expected_right = expected_left + line.width;
                    if x0_dp < expected_left - 4.0 || x0_dp > expected_left + 4.0 {
                        failures.push(format!(
                            "{label}: 对齐后墨迹左缘 {x0_dp:.1}dp 与 {expected_left:.1}dp 不符"
                        ));
                    }
                    if x1_dp > expected_right + 3.0 || x1_dp < expected_right - 5.0 {
                        failures.push(format!(
                            "{label}: 对齐后墨迹右缘 {x1_dp:.1}dp 与 {expected_right:.1}dp 不符"
                        ));
                    }
                }
            }
            Kind::EmojiColored | Kind::EmojiMono => {
                // 彩色 emoji 必须出现高饱和像素；单色回退项由塑形留痕（is_emoji 计数为 0）与
                // 有墨迹共同验证（DirectWrite 子像素抗锯齿会让单色墨迹边缘带少量彩色条纹）。
                let chromatic = chromatic_count(image, ink_region, region_bg);
                if spec.kind == Kind::EmojiColored && chromatic < 1 {
                    failures.push(format!("{label}: 彩色 emoji 区域没有高饱和像素"));
                }
            }

            _ => {}
        }
    }

    // 基线比较。
    let baseline_path = baselines.join(format!("{}.png", case.name));
    if update {
        if let Err(error) = save_png(&baseline_path, image) {
            failures.push(format!("写入基线失败: {error}"));
        }
    } else {
        match load_png(&baseline_path) {
            Ok(expected) => {
                let diff = diff_images(&expected, image);
                if !diff.same_size || diff.diff_pixels != 0 {
                    failures.push(format!(
                        "截图与基线不一致: same_size={} diff_pixels={} max_channel_diff={}",
                        diff.same_size, diff.diff_pixels, diff.max_channel_diff
                    ));
                    let dir = failure_root().join(format!("text-{}", case.name));
                    let _ = save_png(dir.join("diff.png"), &diff.diff_image);
                }
            }
            Err(error) => {
                failures.push(format!("读取基线失败 {}: {error}", baseline_path.display()))
            }
        }
    }
}

fn fail_case(case: &RenderedTypographyCase, failures: &[String]) {
    let dir = failure_root().join(format!("text-{}", case.name));
    let _ = save_png(dir.join("actual.png"), &case.image);
    let _ = fs::write(dir.join("report.txt"), failures.join("\n"));
}

fn build_cases() -> (
    Vec<TypographyCase>,
    BTreeMap<String, Theme>,
    BTreeMap<String, Vec<Expected>>,
) {
    let mut cases = Vec::new();
    let mut themes = BTreeMap::new();
    let mut specs_map = BTreeMap::new();
    for profile in [ThemeProfile::Light, ThemeProfile::Dark] {
        for scale in [1.0_f32, 2.0_f32] {
            let name = format!("{}-{:.0}", profile.name(), scale * 100.0);
            let theme = testing::repository_theme(profile).expect("仓库真实主题必须可准备");
            let (scene, specs) = specimen(&theme);
            cases.push(TypographyCase {
                name: name.clone(),
                theme: theme.clone(),
                ui_scale: UiScale::new(scale).expect("合法 UiScale"),
                scene,
                items: specs.iter().map(|spec| spec.item.clone()).collect(),
            });
            themes.insert(name.clone(), theme);
            specs_map.insert(name, specs);
        }
    }
    let theme = tracking_theme();
    let specs = tracking_specs();
    cases.push(TypographyCase {
        name: "light-100-tracking".to_string(),
        theme: theme.clone(),
        ui_scale: UiScale::ONE,
        scene: Box::new().background(tokens::BG_CANVAS),
        items: specs.iter().map(|spec| spec.item.clone()).collect(),
    });
    themes.insert("light-100-tracking".to_string(), theme);
    specs_map.insert("light-100-tracking".to_string(), specs);
    (cases, themes, specs_map)
}

fn run_suite(update: bool) {
    let (cases, themes, specs_map) = build_cases();
    let session = testing::render_typography_cases(cases).expect("公开 Text 渲染会话必须成功");
    assert_eq!(session.cases.len(), 5, "light/dark × 100%/200% + tracking");
    assert!(session.first_frame_ms > 0.0);
    assert!(approx(session.viewport_logical.width, VIEWPORT_WIDTH, 1e-6));
    assert!(approx(
        session.viewport_logical.height,
        VIEWPORT_HEIGHT,
        1e-6
    ));
    let baselines = baseline_root();
    if update {
        fs::create_dir_all(&baselines).expect("创建文本基线目录");
        let manifest = serde_json::json!({
            "runner": format!("Windows 11；窗口 scale_factor={}（125% 显示）", session.system_scale),
            "logical_viewport": [VIEWPORT_WIDTH, VIEWPORT_HEIGHT],
            "profiles": ["light", "dark"],
            "ui_scales": [1.0, 2.0],
            "fonts": "assets/fonts/ 动态扫描全部 TTF（当前 7 族 13 个，开窗前注册）",
            "fixture": "公开 Text 原语驱动的完整排版样本：标题/正文混排、全角标点、Word/Anywhere/NoWrap、长中文、长 URL、Ellipsis+max_lines、NoWrap+Clip、Start/Center/End、七种 tone（含 Accent 色块上的 OnAccent/Inverse）、13 个 emoji 夹具、空串；另加 tracking=1.5dp 主题用例",
            "cases": ["light-100", "light-200", "dark-100", "dark-200", "light-100-tracking"],
            "notes": "由公开 Text 驱动的真实窗口截图基线（task-37 排版集成）；同机同配置逐字节比较。旧的显式 ShapeRequest 夹具基线（5 张，含 light-100-clip）已由本目录新基线替换。",
        });
        fs::write(
            baselines.join("manifest.json"),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&manifest).expect("manifest 可序列化")
            ),
        )
        .expect("写入文本基线 manifest");
    }
    let mut all_failures = Vec::new();
    for case in &session.cases {
        let theme = themes.get(&case.name).expect("用例主题存在");
        let specs = specs_map.get(&case.name).expect("用例期望存在");
        let mut failures = Vec::new();
        verify_case(case, theme, specs, update, &baselines, &mut failures);
        if !failures.is_empty() {
            fail_case(case, &failures);
            for failure in &failures {
                all_failures.push(format!("[{}] {failure}", case.name));
            }
        }
    }
    // 跨用例：100% 与 200% 的 dp 测量一致；tracking 墨迹比普通主题更宽。
    let get_case = |name: &str| {
        session
            .cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("缺少用例 {name}"))
    };
    for (low, high) in [("light-100", "light-200"), ("dark-100", "dark-200")] {
        let a = get_case(low);
        let b = get_case(high);
        if a.items.len() != b.items.len() {
            all_failures.push(format!("[{low}/{high}] 用例文本项数量不一致"));
            continue;
        }
        for (index, (ia, ib)) in a.items.iter().zip(b.items.iter()).enumerate() {
            if ia.layout.lines.len() != ib.layout.lines.len() {
                all_failures.push(format!("[{low}/{high} item {index}] 行数不等"));
            }
            if !approx(ia.layout.size.height, ib.layout.size.height, 1e-9) {
                all_failures.push(format!("[{low}/{high} item {index}] dp 高度不等"));
            }
            if !approx(ia.layout.content_width, ib.layout.content_width, 0.5) {
                all_failures.push(format!(
                    "[{low}/{high} item {index}] dp 内容宽 100%={} 200%={}",
                    ia.layout.content_width, ib.layout.content_width
                ));
            }
            match (ia.layout.first_baseline, ib.layout.first_baseline) {
                (Some(ba), Some(bb)) => {
                    if !approx(ba, bb, 0.05) {
                        all_failures.push(format!(
                            "[{low}/{high} item {index}] dp 首行基线 {ba} vs {bb}"
                        ));
                    }
                }
                (None, None) => {}
                _ => all_failures.push(format!("[{low}/{high} item {index}] 首行基线存在性不一致")),
            }
            if ia.plan.runs != ib.plan.runs {
                all_failures.push(format!("[{low}/{high} item {index}] 字体计划与缩放相关"));
            }
            if ia.plan.diagnostics != ib.plan.diagnostics {
                all_failures.push(format!("[{low}/{high} item {index}] 诊断与缩放相关"));
            }
            let request_sequence = |report: &TextItemReport| -> Vec<(String, String, u16)> {
                report
                    .shaping
                    .iter()
                    .map(|t| (t.text.clone(), t.family.clone(), t.weight))
                    .collect()
            };
            if request_sequence(ia) != request_sequence(ib) {
                all_failures.push(format!(
                    "[{low}/{high} item {index}] 塑形请求序列与缩放相关"
                ));
            }
        }
    }
    // tracking 绘制位置：同一文本在 tracking=1.5dp 主题下墨迹应更宽（逐簇字距进入 glyph 位置）。
    let plain = get_case("light-100");
    let tracked = get_case("light-100-tracking");
    let tracking_specs = specs_map.get("light-100").expect("light-100 期望");
    let tracking_index = tracking_specs
        .iter()
        .position(|spec| spec.kind == Kind::Tracking)
        .expect("普通样本中应有 tracking 对比项");
    let tracked_specs = specs_map.get("light-100-tracking").expect("tracking 期望");
    let tracked_index = tracked_specs
        .iter()
        .position(|spec| spec.kind == Kind::Tracking)
        .expect("tracking 用例应有对比项");
    let bbox_width = |case: &RenderedTypographyCase,
                      index: usize,
                      spec: &Expected,
                      theme: &Theme,
                      scale: f64|
     -> Option<i64> {
        let report = &case.items[index];
        let region = dp_rect_px(item_rect(spec, report), scale);
        let bg = rgb_of(theme, tokens::BG_CANVAS);
        ink_bbox(&case.image, region, bg).map(|(x0, _, x1, _)| x1 - x0)
    };
    let plain_theme = themes.get("light-100").expect("light-100 主题");
    let tracked_theme = themes.get("light-100-tracking").expect("tracking 主题");
    let plain_width = bbox_width(
        plain,
        tracking_index,
        &tracking_specs[tracking_index],
        plain_theme,
        1.0,
    );
    let tracked_width = bbox_width(
        tracked,
        tracked_index,
        &tracked_specs[tracked_index],
        tracked_theme,
        1.0,
    );
    match (plain_width, tracked_width) {
        (Some(normal), Some(tracked_w)) => {
            let delta = tracked_w - normal;
            if delta < 10 || delta > 60 {
                all_failures.push(format!(
                    "tracking 绘制：墨迹宽 普通={normal}px tracking={tracked_w}px（差 {delta}px，期望约 24px）"
                ));
            } else {
                println!(
                    "tracking 绘制：墨迹宽 普通={normal}px → tracking=1.5dp {tracked_w}px（+{delta}px）"
                );
            }
        }
        _ => all_failures.push("tracking 对比缺少墨迹包围盒".to_string()),
    }
    assert!(
        all_failures.is_empty(),
        "{} 处文本渲染校验失败（诊断产物在 {}）:\n{}",
        all_failures.len(),
        failure_root().display(),
        all_failures.join("\n")
    );
    println!(
        "文本绘制（公开 Text）通过：5 个用例（light/dark × 100%/200% + tracking）；首帧 {:.1} ms",
        session.first_frame_ms
    );
}

#[test]
fn public_text_specimens_match_baselines_and_pixel_checks() {
    let update = std::env::var_os("GELV_UPDATE_BASELINES").is_some();
    run_suite(update);
}
