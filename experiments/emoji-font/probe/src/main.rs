//! GPUI 0.3.0 下 COLR 彩色 emoji 的最小真实窗口探针。
//!
//! 实验目的：验证上游 Noto Color Emoji 的 COLRv1 字体（Noto-COLRv1.ttf，OFL-1.1）经
//! `TextSystem::add_fonts` 注册后，在 Windows / D3D11 / GPUI 0.3.0 的真实窗口里能否画出
//! 彩色墨迹，并与单色 Noto Emoji 回退、CBDT 版本的已知“无墨迹”结果对照。
//!
//! 每次运行只渲染一个场景并保存 PNG 与塑形元数据；像素分析由
//! `scripts/analyze_emoji_pixels.py` 对 PNG 完成。所有场景都由 `scripts/run-probe.ps1` 串起来。

use std::borrow::Cow;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, Bounds, Context, Font, FontFallbacks, FontWeight, QuitMode, Render,
    SharedString, TextRun, Window, WindowBounds, WindowOptions, div, font, hsla, prelude::*, px,
    rgb, size,
};
use gpui_platform::application;
use serde_json::{Value, json};

/// emoji 夹具：与选型记录 §10 和 M3 擂台 `fonts_probe.rs` 的 14 项夹具对齐，去掉重复的 ⚠ 后
/// 这里保留 13 个独立样本；`COMBINED` 用空格隔开，另含全角竖线分隔纯文字样本。
const FIXTURES: [&str; 13] = [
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
    "✓",
    "❤",
];
const COMBINED: &str = "❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ｜ ✓ ❤";
const COLR_FAMILY: &str = "Noto Color Emoji";
const MONO_FAMILY: &str = "Noto Emoji";
const TWEMOJI_FAMILY: &str = "Twemoji Mozilla";
const BACKGROUND: u32 = 0xffffff;
const FOREGROUND: u32 = 0x111827;

/// 一行待渲染文本及其字体参数。
#[derive(Clone)]
struct Row {
    text: String,
    family: &'static str,
    fallbacks: Vec<&'static str>,
    size_px: f32,
    weight: f32,
}

impl Row {
    /// 由字体族、回退列表与字号构造一行；字重由调用方另设。
    fn new(
        text: &str,
        family: &'static str,
        fallbacks: &[&'static str],
        size_px: f32,
        weight: f32,
    ) -> Self {
        Self {
            text: text.to_owned(),
            family,
            fallbacks: fallbacks.to_vec(),
            size_px,
            weight,
        }
    }

    /// 把行参数换算成 GPUI 的 Font（主字体 + 可选回退列表 + 字重）。
    fn font(&self) -> Font {
        let mut value = font(self.family);
        value.weight = FontWeight(self.weight);
        if !self.fallbacks.is_empty() {
            value.fallbacks = Some(FontFallbacks::from_fonts(
                self.fallbacks
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect(),
            ));
        }
        value
    }
}

/// 一个待测场景：窗口逻辑尺寸与从上到下的文本行。
struct Scenario {
    width: f32,
    height: f32,
    rows: Vec<Row>,
}

/// 按命令行给出的场景名构造场景，并写清楚每行对应的夹具含义。
fn scenario(name: &str) -> anyhow::Result<Scenario> {
    let colr_primary = [COLR_FAMILY];
    let mono_primary = [MONO_FAMILY];
    let colr = match name {
        // 逐夹具对照：COLRv1 主字体 + Noto Emoji 回退。
        "colr-fixtures" => Scenario {
            width: 1000.0,
            height: 660.0,
            rows: FIXTURES
                .iter()
                .map(|text| Row::new(text, COLR_FAMILY, &mono_primary, 20.0, 400.0))
                .collect(),
        },
        // 逐夹具对照：单色 Noto Emoji 主字体 + COLRv1 回退（同尺寸）。
        "mono-fixtures" => Scenario {
            width: 1000.0,
            height: 660.0,
            rows: FIXTURES
                .iter()
                .map(|text| Row::new(text, MONO_FAMILY, &colr_primary, 20.0, 400.0))
                .collect(),
        },
        // 多种字号：14 / 20 / 28 / 40 逻辑像素，COLRv1 主字体。
        // 最大 40 是为了让 13 个 emoji 的整行夹具在本机 1920×1080@125% 屏幕上不折行（Noto Emoji 字宽较大）。
        "colr-sizes" => Scenario {
            width: 1400.0,
            height: 420.0,
            rows: [14.0_f32, 20.0, 28.0, 40.0]
                .iter()
                .map(|size_px| Row::new(COMBINED, COLR_FAMILY, &mono_primary, *size_px, 400.0))
                .collect(),
        },
        // 单色对照：20 / 40 逻辑像素，Noto Emoji 主字体。
        "mono-sizes" => Scenario {
            width: 1400.0,
            height: 300.0,
            rows: [20.0_f32, 40.0]
                .iter()
                .map(|size_px| Row::new(COMBINED, MONO_FAMILY, &colr_primary, *size_px, 400.0))
                .collect(),
        },
        // 字重：正文/标签/强调常用的 400 / 500 / 600 下 COLRv1 是否仍绘制、是否被合成加粗。
        "colr-weights" => Scenario {
            width: 1400.0,
            height: 380.0,
            rows: [400.0_f32, 500.0, 600.0]
                .iter()
                .map(|weight| Row::new(COMBINED, COLR_FAMILY, &mono_primary, 32.0, *weight))
                .collect(),
        },
        // COLRv0 替代：Twemoji Mozilla 主字体，逐夹具对照。
        "twemoji-fixtures" => Scenario {
            width: 1000.0,
            height: 660.0,
            rows: FIXTURES
                .iter()
                .map(|text| Row::new(text, TWEMOJI_FAMILY, &mono_primary, 20.0, 400.0))
                .collect(),
        },
        // COLRv0 替代：Twemoji Mozilla 在 14 / 20 / 28 / 40 逻辑像素下的整行夹具。
        "twemoji-sizes" => Scenario {
            width: 1400.0,
            height: 420.0,
            rows: [14.0_f32, 20.0, 28.0, 40.0]
                .iter()
                .map(|size_px| Row::new(COMBINED, TWEMOJI_FAMILY, &mono_primary, *size_px, 400.0))
                .collect(),
        },
        // COLRv0 替代：Twemoji Mozilla 在 400 / 500 / 600 字重下的整行夹具。
        "twemoji-weights" => Scenario {
            width: 1400.0,
            height: 380.0,
            rows: [400.0_f32, 500.0, 600.0]
                .iter()
                .map(|weight| Row::new(COMBINED, TWEMOJI_FAMILY, &mono_primary, 32.0, *weight))
                .collect(),
        },
        other => anyhow::bail!(
            "未知场景 `{other}`；可用：colr-fixtures, mono-fixtures, colr-sizes, mono-sizes, colr-weights, twemoji-fixtures, twemoji-sizes, twemoji-weights"
        ),
    };
    Ok(colr)
}

/// 只做渲染的视图：纯白背景，文本用深色，行间留 12 逻辑像素空白供像素分析切行。
struct ProbeView {
    rows: Vec<Row>,
}

impl Render for ProbeView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut column = div()
            .size_full()
            .bg(rgb(BACKGROUND))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(24.0));
        for row in &self.rows {
            column = column.child(
                div()
                    .w_full()
                    .font(row.font())
                    .text_size(px(row.size_px))
                    .line_height(px(row.size_px * 1.4))
                    .font_weight(FontWeight(row.weight))
                    .text_color(rgb(FOREGROUND))
                    .child(row.text.clone()),
            );
        }
        column
    }
}

type Outcome = RefCell<Option<Result<(), String>>>;

/// 读取实验自带的字体文件并注册到 GPUI 文本系统。
fn register_fonts(app: &App, fonts_dir: &Path) -> anyhow::Result<Vec<Value>> {
    let mut list = Vec::new();
    let mut bytes_list = Vec::new();
    for (file, family) in [
        ("Noto-COLRv1.ttf", COLR_FAMILY),
        ("NotoEmoji-Regular.ttf", MONO_FAMILY),
        ("Twemoji.Mozilla.ttf", TWEMOJI_FAMILY),
    ] {
        let path = fonts_dir.join(file);
        let bytes =
            fs::read(&path).map_err(|error| anyhow::anyhow!("读取 {file} 失败：{error}"))?;
        list.push(json!({
            "file": file,
            "expected_family": family,
            "bytes": bytes.len(),
            "path": path.display().to_string(),
        }));
        bytes_list.push(Cow::Owned(bytes));
    }
    app.text_system()
        .add_fonts(bytes_list)
        .map_err(|error| anyhow::anyhow!("add_fonts 失败：{error:#}"))?;
    Ok(list)
}

/// 对一个场景的每行做与渲染相同的塑形，记录实际命中的字形与字体，供“有无缺字”核对。
fn shape_rows(window: &mut Window, rows: &[Row]) -> Vec<Value> {
    let ts = window.text_system();
    rows.iter()
        .map(|row| {
            let font = row.font();
            let run = TextRun {
                len: row.text.len(),
                font,
                color: hsla(0.0, 0.0, 0.0, 1.0),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = ts.shape_line(
                SharedString::from(row.text.clone()),
                px(row.size_px),
                &[run],
                None,
            );
            let runs: Vec<Value> = line
                .runs
                .iter()
                .map(|shaped| {
                    let family = ts
                        .get_font_for_id(shaped.font_id)
                        .map(|value| value.family.to_string())
                        .unwrap_or_else(|| "<unknown>".to_owned());
                    let glyphs: Vec<Value> = shaped
                        .glyphs
                        .iter()
                        .map(|glyph| {
                            json!({
                                "id": glyph.id.0,
                                "byte_index": glyph.index,
                                "x": glyph.position.x.as_f32(),
                                "is_emoji": glyph.is_emoji,
                            })
                        })
                        .collect();
                    json!({
                        "family": family,
                        "glyph_count": shaped.glyphs.len(),
                        "tofu_glyphs": shaped.glyphs.iter().filter(|glyph| glyph.id.0 == 0).count(),
                        "any_is_emoji": shaped.glyphs.iter().any(|glyph| glyph.is_emoji),
                        "glyphs": glyphs,
                    })
                })
                .collect();
            json!({
                "text": row.text,
                "family": row.family,
                "fallbacks": row.fallbacks,
                "size_px": row.size_px,
                "weight": row.weight,
                "width": line.width().as_f32(),
                "ascent": line.ascent.as_f32(),
                "descent": line.descent.as_f32(),
                "runs": runs,
            })
        })
        .collect()
}

fn main() -> anyhow::Result<()> {
    let scenario_name = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "colr-fixtures".to_owned());
    let scenario = scenario(&scenario_name)?;
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let experiment_dir = manifest_dir
        .parent()
        .ok_or_else(|| anyhow::anyhow!("probe 目录没有父目录"))?
        .to_path_buf();
    let fonts_dir = experiment_dir.join("fonts");
    let evidence_dir = experiment_dir.join("evidence");
    let screenshots_dir = evidence_dir.join("screenshots");
    let analysis_dir = evidence_dir.join("analysis");
    fs::create_dir_all(&screenshots_dir)?;
    fs::create_dir_all(&analysis_dir)?;
    let shot_path = screenshots_dir.join(format!("{scenario_name}.png"));
    let json_path = analysis_dir.join(format!("{scenario_name}.json"));

    let rows = scenario.rows.clone();
    let outcome: Rc<Outcome> = Rc::new(RefCell::new(None));
    let outcome_in_run = outcome.clone();
    let fonts_dir_in_run = fonts_dir.clone();
    let shot_path_in_run = shot_path.clone();
    let json_path_in_run = json_path.clone();
    let width = scenario.width;
    let height = scenario.height;
    let scenario_name_owned = scenario_name.clone();
    let font_files: Vec<Value> = [
        ("Noto-COLRv1.ttf", COLR_FAMILY),
        ("NotoEmoji-Regular.ttf", MONO_FAMILY),
        ("Twemoji.Mozilla.ttf", TWEMOJI_FAMILY),
    ]
    .iter()
    .map(|(file, family)| {
        let path = fonts_dir.join(file);
        json!({
            "file": file,
            "expected_family": family,
            "bytes": fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0),
        })
    })
    .collect();
    let font_files_in_task = font_files.clone();

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = outcome_in_run.clone();
            if let Err(error) = register_fonts(cx, &fonts_dir_in_run) {
                *outcome.borrow_mut() = Some(Err(format!("注册字体失败：{error:#}")));
                cx.quit();
                return;
            }
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            let rows_for_view = rows.clone();
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    focus: false,
                    show: true,
                    ..Default::default()
                },
                move |_, cx| cx.new(|_| ProbeView { rows: rows_for_view }),
            );
            let outcome = outcome.clone();
            let rows_in_task = rows.clone();
            let shot_path = shot_path_in_run.clone();
            let json_path = json_path_in_run.clone();
            let scenario_name = scenario_name_owned.clone();
            let font_files = font_files_in_task.clone();
            cx.spawn(async move |cx| {
                let window = match opening.await {
                    Ok(window) => window,
                    Err(error) => {
                        *outcome.borrow_mut() = Some(Err(format!("open_window 失败：{error:#}")));
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let handle: AnyWindowHandle = *window;
                for _ in 0..8 {
                    cx.background_executor().timer(Duration::from_millis(40)).await;
                    cx.update(|cx| cx.refresh_windows());
                }
                // 先塑形，确认每行实际命中的家族与字形（无缺字、is_emoji 标志）；
                // 再等两帧后截图，避免塑形/布局尚未稳定就读取 backbuffer。
                let shaped = match handle.update(cx, |_, window, _| shape_rows(window, &rows_in_task)) {
                    Ok(shaped) => shaped,
                    Err(error) => {
                        *outcome.borrow_mut() = Some(Err(format!("塑形窗口更新失败：{error:#}")));
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                for _ in 0..2 {
                    cx.background_executor().timer(Duration::from_millis(40)).await;
                    cx.update(|cx| cx.refresh_windows());
                }
                let captured = handle.update(cx, |_, window, _| {
                    let bounds = window.bounds();
                    let viewport = window.viewport_size();
                    let scale = window.scale_factor();
                    let image = window.render_to_image();
                    (bounds, viewport, scale, image)
                });
                match captured {
                    Ok((bounds, viewport, scale, Ok(image))) => {
                        let saved = image.save(&shot_path);
                        let names = handle.update(cx, |_, window, _| {
                            window
                                .text_system()
                                .all_font_names()
                                .into_iter()
                                .filter(|name| name.contains("Noto"))
                                .collect::<Vec<_>>()
                        });
                        let names = names.unwrap_or_default();
                        let metadata = json!({
                            "scenario": scenario_name,
                            "os": "windows",
                            "gpui": "0.3.0",
                            "font_family_primary": if scenario_name.starts_with("mono") {
                                MONO_FAMILY
                            } else if scenario_name.starts_with("twemoji") {
                                TWEMOJI_FAMILY
                            } else {
                                COLR_FAMILY
                            },
                            "window": {
                                "bounds": format!("{bounds:?}"),
                                "viewport": format!("{viewport:?}"),
                                "scale_factor": scale,
                            },
                            "noto_font_names_visible": names,
                            "font_files": font_files,
                            "screenshot": format!("evidence/screenshots/{scenario_name}.png"),
                            "image": { "width": image.width(), "height": image.height() },
                            "save_ok": saved.is_ok(),
                            "rows": shaped,
                        });
                        // 异步闭包不返回 Result，序列化错误在这里显式转成失败结果。
                        let write_result = serde_json::to_vec_pretty(&metadata)
                            .map_err(|error| format!("序列化元数据失败：{error}"))
                            .and_then(|bytes| {
                                fs::write(&json_path, bytes)
                                    .map_err(|error| format!("写元数据失败：{error}"))
                            });
                        if let Err(error) = write_result {
                            *outcome.borrow_mut() = Some(Err(error));
                        } else {
                            println!(
                                "scenario={scenario_name} scale={scale} image={}x{} saved={:?} path={} json={}",
                                image.width(),
                                image.height(),
                                saved.is_ok(),
                                shot_path.display(),
                                json_path.display()
                            );
                            *outcome.borrow_mut() = Some(Ok(()));
                        }
                    }
                    Ok((_, _, _, Err(error))) => {
                        *outcome.borrow_mut() = Some(Err(format!("render_to_image 失败：{error:#}")));
                    }
                    Err(error) => {
                        *outcome.borrow_mut() = Some(Err(format!("update_window 失败：{error:#}")));
                    }
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    match outcome.borrow().as_ref() {
        Some(Ok(())) => Ok(()),
        Some(Err(error)) => anyhow::bail!("{error}"),
        None => anyhow::bail!("事件循环退出但没有产出结果"),
    }
}
