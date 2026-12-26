#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments
)]
//! 文本绘制的最小真实截图验证 + 新基线（`tests/baselines/text/`）。
//!
//! 用例：中文/英文/数字/emoji 混排文本 ×（light、dark）×（100%、200% 有效 UiScale），再加一个矩形裁剪用例；
//! 每行是显式 run 计划（`TextRunFixture`），适配层按 run 的语义色 token 取色、按主字体族塑形后直接画字形。
//! 断言：
//! 1. 非空白：每行文本区域都有墨迹；200% 的墨迹像素数明显多于 100%；
//! 2. 无缺字方框：塑形报告里所有行/run 的缺字数（GlyphId 0）为 0（形状上不会出现 `.notdef`）；
//! 3. 颜色正确：TEXT_PRIMARY 行与 TEXT_SECONDARY 行各自最接近真实主题 token 色的墨迹像素，
//!    与 token 色的通道差在抗锯齿可解释范围内，且该行整体更靠近自己的 token 色而不是另一种；
//! 4. emoji 彩色：第一行（TEXT_PRIMARY 是中性色）文本区域里出现高饱和像素（Twemoji COLRv0 彩色字形）；
//! 5. 裁剪：`light-100-clip` 在裁剪矩形外与背景逐像素相等且矩形内有墨迹；未裁剪用例在同一矩形外有墨迹；
//!    裁剪矩形内的像素与未裁剪用例逐像素一致（裁剪只去掉矩形外内容）；
//! 6. 基线：`tests/baselines/text/<case>.png` 逐像素零差异比较；更新用 `GELV_UPDATE_BASELINES=1`（需评审）。
//!
//! 失败诊断写到 `target/gelv-ui-failures/text-<case>/`（actual.png、diff.png、report.txt）。
//! 本文件只启动一次真实窗口会话（一个测试二进制只能 `application().run` 一次）。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::{Point, Rect};
use gelv_ui::testing::{
    self, CapturedImage, RenderedTextCase, TextLineFixture, TextRenderCase, TextRunFixture,
    diff_images, load_png, save_png,
};
use gelv_ui::{Box, Theme, UiScale, tokens};

const ORIGIN_X: f64 = 40.0;
const ORIGIN_Y: f64 = 40.0;
const FONT_SIZE: f64 = 16.0;
const LINE_HEIGHT: f64 = 26.0;
const CLIP: Rect = Rect::new(40.0, 40.0, 60.0, 30.0);
const VIEWPORT_WIDTH: f64 = 1280.0;
const VIEWPORT_HEIGHT: f64 = 800.0;
const PROFILES: [ThemeProfile; 2] = [ThemeProfile::Light, ThemeProfile::Dark];
const SCALES: [f32; 2] = [1.0, 2.0];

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

/// 三行显式 run 计划：第一行含中文/英文/数字/emoji（TEXT_PRIMARY），第二行用 TEXT_SECONDARY，
/// 第三行是等宽代码（JetBrains Mono）。
fn mixed_lines() -> Vec<TextLineFixture> {
    vec![
        line(vec![
            run("格律 ", "Noto Sans SC", 600, tokens::TEXT_PRIMARY, false),
            run("Typography ", "Inter", 400, tokens::TEXT_PRIMARY, false),
            run("2026 ", "Inter", 500, tokens::TEXT_PRIMARY, false),
            run("😀", "Twemoji Mozilla", 600, tokens::TEXT_PRIMARY, true),
        ]),
        line(vec![
            run(
                "Hello, world! ",
                "Inter",
                400,
                tokens::TEXT_SECONDARY,
                false,
            ),
            run(
                "理与念。",
                "Noto Sans SC",
                400,
                tokens::TEXT_SECONDARY,
                false,
            ),
        ]),
        line(vec![run(
            "const n = 42;",
            "JetBrains Mono",
            400,
            tokens::TEXT_PRIMARY,
            false,
        )]),
    ]
}

fn baseline_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baselines/text")
}

fn failure_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/gelv-ui-failures")
}

fn build_cases() -> (Vec<TextRenderCase>, BTreeMap<String, Theme>) {
    let mut cases = Vec::new();
    let mut themes = BTreeMap::new();
    for profile in PROFILES {
        for scale in SCALES {
            let name = format!("{}-{:.0}", profile.name(), scale * 100.0);
            let theme =
                testing::repository_theme(profile).expect("仓库真实主题必须能为每个 profile 准备");
            themes.insert(name.clone(), theme.clone());
            cases.push(TextRenderCase {
                name,
                theme,
                ui_scale: UiScale::new(scale).expect("合法 UiScale"),
                scene: Box::new().background(tokens::BG_CANVAS),
                lines: mixed_lines(),
                font_size: FONT_SIZE,
                line_height: LINE_HEIGHT,
                origin: Point::new(ORIGIN_X, ORIGIN_Y),
                clip: None,
            });
        }
    }
    let clip_theme = themes
        .get("light-100")
        .expect("light-100 主题已准备")
        .clone();
    themes.insert("light-100-clip".to_string(), clip_theme.clone());
    cases.push(TextRenderCase {
        name: "light-100-clip".to_string(),
        theme: clip_theme,
        ui_scale: UiScale::ONE,
        scene: Box::new().background(tokens::BG_CANVAS),
        lines: mixed_lines(),
        font_size: FONT_SIZE,
        line_height: LINE_HEIGHT,
        origin: Point::new(ORIGIN_X, ORIGIN_Y),
        clip: Some(CLIP),
    });
    (cases, themes)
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

fn line_rect(line_index: usize) -> Rect {
    Rect::new(
        ORIGIN_X,
        ORIGIN_Y + line_index as f64 * LINE_HEIGHT,
        VIEWPORT_WIDTH - ORIGIN_X * 2.0,
        LINE_HEIGHT,
    )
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
        .filter(|(_, _, pixel)| channel_diff(*pixel, background) > 12)
        .count()
}

/// 区域内最接近 `expected` 的墨迹像素与它的通道差。
fn nearest_ink(
    image: &CapturedImage,
    region: (i64, i64, i64, i64),
    expected: [u8; 3],
) -> (u32, usize) {
    let mut best = u32::MAX;
    let mut count = 0usize;
    for (_, _, pixel) in iter_region(image, region) {
        let distance = channel_diff(pixel, expected);
        if distance < best {
            best = distance;
        }
        if distance <= 48 {
            count += 1;
        }
    }
    (best, count)
}

/// 200% 下 `light-100` / `light-200` 等用例的文本区域（三行）。
fn text_area() -> Rect {
    Rect::new(
        ORIGIN_X,
        ORIGIN_Y,
        VIEWPORT_WIDTH - ORIGIN_X * 2.0,
        LINE_HEIGHT * 3.0,
    )
}

fn verify_case(
    case: &RenderedTextCase,
    theme: &Theme,
    update: bool,
    baselines: &Path,
    failures: &mut Vec<String>,
) {
    let effective = f64::from(case.ui_scale.effective());
    let background = rgb_of(theme, tokens::BG_CANVAS);
    let primary = rgb_of(theme, tokens::TEXT_PRIMARY);
    let secondary = rgb_of(theme, tokens::TEXT_SECONDARY);
    let image = &case.image;
    let text = &case.text;

    // 构造：三行文本；测量值与请求一致。
    if text.lines.len() != 3 {
        failures.push(format!("应有三行塑形报告，实际 {}", text.lines.len()));
    }
    if (text.height_dp - LINE_HEIGHT * 3.0).abs() > 1e-9 {
        failures.push(format!(
            "文本块高应为 {} dp，实际 {}",
            LINE_HEIGHT * 3.0,
            text.height_dp
        ));
    }
    if !(text.first_baseline_dp > 0.0 && text.first_baseline_dp < LINE_HEIGHT) {
        failures.push(format!(
            "首行基线应在行盒内，实际 {}",
            text.first_baseline_dp
        ));
    }

    // 1 + 2：每行有墨迹、无缺字方框、emoji 为彩色字形。
    let is_clip_case = case.name.ends_with("-clip");
    let mut line_inks = Vec::new();
    for (index, line) in text.lines.iter().enumerate() {
        if line.missing_glyph_count != 0 {
            failures.push(format!(
                "第 {index} 行出现缺字方框（GlyphId 0）{} 个: {:?}",
                line.missing_glyph_count, line.runs
            ));
        }
        let runs_missing: usize = line.runs.iter().map(|run| run.missing_glyph_count).sum();
        if runs_missing != 0 {
            failures.push(format!("第 {index} 行 run 缺字数合计 {runs_missing}"));
        }
        let region = dp_rect_px(line_rect(index), effective);
        let ink = ink_count(image, region, background);
        line_inks.push(ink);
        if !is_clip_case && ink < 80 {
            failures.push(format!("第 {index} 行文本区域墨迹像素过少（{ink}）"));
        }
    }
    if !is_clip_case && text.lines[0].emoji_glyph_count == 0 {
        failures.push("第一行应含彩色 emoji 字形（DirectWrite is_emoji）".to_string());
    }

    // 3：颜色正确（按行区域找最接近 token 色的墨迹像素）。
    if !is_clip_case {
        let primary_region = dp_rect_px(line_rect(0), effective);
        let secondary_region = dp_rect_px(line_rect(1), effective);
        let (primary_best, primary_close) = nearest_ink(image, primary_region, primary);
        let (secondary_best, secondary_close) = nearest_ink(image, secondary_region, secondary);
        if primary_best > 64 || primary_close < 5 {
            failures.push(format!(
                "第一行 TEXT_PRIMARY 颜色不符：最接近 token 色的通道差 {primary_best}，近色像素 {primary_close}（期望 {primary:?}）"
            ));
        }
        if secondary_best > 64 || secondary_close < 5 {
            failures.push(format!(
                "第二行 TEXT_SECONDARY 颜色不符：最接近 token 色的通道差 {secondary_best}，近色像素 {secondary_close}（期望 {secondary:?}）"
            ));
        }
        // 第一行（TEXT_PRIMARY）最接近的墨迹像素必须比 TEXT_SECONDARY 更接近 primary。
        let (primary_vs_secondary, _) = nearest_ink(image, primary_region, secondary);
        if primary_best >= primary_vs_secondary {
            failures.push(format!(
                "第一行墨迹更接近 TEXT_SECONDARY 而不是 TEXT_PRIMARY：{primary_best} vs {primary_vs_secondary}"
            ));
        }
        // 第二行（TEXT_SECONDARY）最接近的墨迹像素必须比 TEXT_PRIMARY 更接近 secondary。
        let (secondary_vs_primary, _) = nearest_ink(image, secondary_region, primary);
        if secondary_best >= secondary_vs_primary {
            failures.push(format!(
                "第二行墨迹更接近 TEXT_PRIMARY 而不是 TEXT_SECONDARY：{secondary_best} vs {secondary_vs_primary}"
            ));
        }
        // 4：emoji 彩色——第一行出现高饱和像素（文本色是中性色，饱和像素只来自 Twemoji 彩色字形）。
        let saturated = iter_region(image, primary_region)
            .filter(|(_, _, pixel)| {
                let max = pixel.iter().copied().max().unwrap_or(0);
                let min = pixel.iter().copied().min().unwrap_or(0);
                max - min > 40
            })
            .count();
        if saturated < 5 {
            failures.push(format!(
                "第一行没有出现彩色 emoji 像素（高饱和像素 {saturated}）"
            ));
        }
    }

    // 5：裁剪（与未裁剪用例对比）。
    if is_clip_case {
        let clip_px = dp_rect_px(CLIP, effective);
        let image_w = i64::from(image.width());
        let image_h = i64::from(image.height());
        let mut outside_ink = 0usize;
        let mut inside_ink = 0usize;
        for y in 0..image_h {
            for x in 0..image_w {
                let pixel = pixel_rgb(image, x as u32, y as u32);
                if channel_diff(pixel, background) <= 12 {
                    continue;
                }
                let inside = x >= clip_px.0 && x < clip_px.2 && y >= clip_px.1 && y < clip_px.3;
                if inside {
                    inside_ink += 1;
                } else {
                    outside_ink += 1;
                }
            }
        }
        if outside_ink != 0 {
            failures.push(format!("裁剪矩形外仍有 {outside_ink} 个墨迹像素"));
        }
        if inside_ink < 50 {
            failures.push(format!("裁剪矩形内墨迹像素过少（{inside_ink}）"));
        }
    }

    // 6：基线。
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
                failures.push(format!("读取基线失败 {}: {error}", baseline_path.display()));
            }
        }
    }

    if failures.is_empty() {
        let _ = line_inks;
    }
}

fn fail_case(case: &RenderedTextCase, failures: &[String]) {
    let dir = failure_root().join(format!("text-{}", case.name));
    let _ = save_png(dir.join("actual.png"), &case.image);
    let _ = fs::write(dir.join("report.txt"), failures.join("\n"));
}

fn run_suite(update: bool) {
    let (cases, themes) = build_cases();
    let session = testing::render_text_cases(cases).expect("真实窗口文本渲染会话必须成功");
    assert_eq!(session.cases.len(), 5, "四个混排用例 + 一个裁剪用例");
    assert!(session.first_frame_ms > 0.0);
    let baselines = baseline_root();
    if update {
        fs::create_dir_all(&baselines).expect("创建文本基线目录");
        let manifest = serde_json::json!({
            "runner": format!("Windows 11；窗口 scale_factor={}（125% 显示）", session.system_scale),
            "logical_viewport": [VIEWPORT_WIDTH, VIEWPORT_HEIGHT],
            "profiles": ["light", "dark"],
            "ui_scales": [1.0, 2.0],
            "fonts": "assets/fonts/ 动态扫描全部 TTF（当前 7 族 13 个，开窗前注册）；显式 primary family：Inter / Noto Sans SC / JetBrains Mono / Twemoji Mozilla",
            "fixture": "三行显式 run 文本（中文/英文/数字/emoji + TEXT_SECONDARY 行 + 等宽代码行），字号 16dp / 行高 26dp / 原点 (40,40)dp",
            "cases": ["light-100", "light-200", "dark-100", "dark-200", "light-100-clip"],
            "notes": "同机同配置逐字节比较（零容差）。文本基线由文本适配层切片建立（task-29）；排版层（typography）接入后由真实 Text 原语重建。",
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
        let mut failures = Vec::new();
        verify_case(case, theme, update, &baselines, &mut failures);
        if !failures.is_empty() {
            fail_case(case, &failures);
            for failure in &failures {
                all_failures.push(format!("[{}] {failure}", case.name));
            }
        }
    }

    // 缩放的墨迹量关系：200% 的墨迹像素数应明显多于 100%（同一 light profile）。
    let light_theme = themes.get("light-100").expect("light-100 主题存在");
    let light_bg = rgb_of(light_theme, tokens::BG_CANVAS);
    let ink_at = |name: &str| -> usize {
        let case = session
            .cases
            .iter()
            .find(|case| case.name == name)
            .expect("用例存在");
        let effective = f64::from(case.ui_scale.effective());
        ink_count(&case.image, dp_rect_px(text_area(), effective), light_bg)
    };
    let ink_100 = ink_at("light-100");
    let ink_200 = ink_at("light-200");
    if ink_100 < 500 {
        all_failures.push(format!("light-100 文本区域墨迹过少（{ink_100}）"));
    }
    if ink_200 <= ink_100 + ink_100 / 2 {
        all_failures.push(format!(
            "light-200 墨迹像素（{ink_200}）应明显多于 light-100（{ink_100}）"
        ));
    }

    // 裁剪对照：未裁剪用例在同一矩形外必须有墨迹；裁剪矩形内的像素与未裁剪用例一致。
    let unclipped = session
        .cases
        .iter()
        .find(|case| case.name == "light-100")
        .expect("light-100 用例存在");
    let clipped = session
        .cases
        .iter()
        .find(|case| case.name == "light-100-clip")
        .expect("light-100-clip 用例存在");
    let clip_px = dp_rect_px(CLIP, 1.0);
    let image_w = i64::from(unclipped.image.width());
    let image_h = i64::from(unclipped.image.height());
    let mut unclipped_outside_ink = 0usize;
    let mut inside_mismatch = 0usize;
    for y in 0..image_h {
        for x in 0..image_w {
            let inside = x >= clip_px.0 && x < clip_px.2 && y >= clip_px.1 && y < clip_px.3;
            let a = pixel_rgb(&unclipped.image, x as u32, y as u32);
            let b = pixel_rgb(&clipped.image, x as u32, y as u32);
            if inside {
                if a != b {
                    inside_mismatch += 1;
                }
            } else if channel_diff(a, light_bg) > 12 {
                unclipped_outside_ink += 1;
            }
        }
    }
    if unclipped_outside_ink == 0 {
        all_failures.push("未裁剪用例在裁剪矩形外没有墨迹（对照失效）".to_string());
    }
    if inside_mismatch != 0 {
        all_failures.push(format!(
            "裁剪矩形内有 {inside_mismatch} 个像素与未裁剪用例不一致（裁剪不应改变矩形内像素）"
        ));
    }

    assert!(
        all_failures.is_empty(),
        "{} 处文本渲染校验失败（诊断产物在 {}）:\n{}",
        all_failures.len(),
        failure_root().display(),
        all_failures.join("\n")
    );
    println!(
        "文本绘制通过：5 个用例（light/dark × 100/200% + clip）；首帧 {:.1} ms；墨迹 100%={} / 200%={}",
        session.first_frame_ms, ink_100, ink_200
    );
}

#[test]
fn mixed_script_text_renders_and_matches_baselines() {
    let update = std::env::var_os("GELV_UPDATE_BASELINES").is_some();
    run_suite(update);
}
