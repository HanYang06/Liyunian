//! 字体注册表 / 字重匹配 / emoji 回退实测（GPUI 0.3.0 + 真实 assets/fonts + themes/base.css 的 FontStack）。
//!
//! 验证点：
//! - 打包字体注册后 `all_font_names()` 暴露的家族名（ID 16 vs ID 1：Inter Medium/SemiBold 是否成为独立家族）；
//! - Inter / Noto Sans SC / JetBrains Mono 在 400/500/600 下塑形宽度是否不同（静态字重是否被匹配到）；
//! - emoji 夹具在 type.body（font.ui 链）与 font.emoji 链下的字形归属、is_emoji 标志、缺字（glyph id 0）；
//! - Noto Color Emoji 是 CBDT/CBLC 彩色位图：GPUI 0.3.0 的 DirectWrite 路径是否把它当彩色字形（预期否）。

use std::collections::HashMap;

use gpui::{AsyncApp, Font, FontId, SharedString, TextRun, Window, WindowHandle, font, hsla, px};
use serde_json::{Value, json};

use super::bench::write_arena_json;
use super::page::ArenaView;
use super::theme::ArenaTheme;
use super::tokens::{FONT_EMOJI, TYPE_BODY, TYPE_CODE, TYPE_HEADING, TYPE_TITLE};

const EMOJI_FIXTURES: [&str; 14] = [
    "❤",
    "❤️",
    "⚠",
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
];

fn families_of(font: &Font) -> Vec<String> {
    let mut families = vec![font.family.to_string()];
    if let Some(fallbacks) = &font.fallbacks {
        families.extend(fallbacks.fallback_list().iter().cloned());
    }
    families
}

fn run_fonts_inner(theme: &ArenaTheme, window: &mut Window) -> Value {
    let ts = window.text_system();
    let all_names = ts.all_font_names();
    let relevant: Vec<String> = all_names
        .iter()
        .filter(|name| {
            [
                "Inter",
                "Noto",
                "JetBrains",
                "Consolas",
                "Segoe UI Symbol",
                "Segoe UI Emoji",
                "Microsoft YaHei UI",
                "SimSun-ExtB",
            ]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        })
        .cloned()
        .collect();

    let ui_font = theme.text(TYPE_BODY).font;
    let mono_font = theme.text(TYPE_CODE).font;
    let emoji_font = theme.font(FONT_EMOJI);
    let ui_families = families_of(&ui_font);
    let mono_families = families_of(&mono_font);
    let emoji_families = families_of(&emoji_font);

    // 把所有存在的链成员预先解析，建立 FontId → 家族名映射，供回退 run 识别。
    let mut id_map: HashMap<FontId, String> = HashMap::new();
    for name in ui_families
        .iter()
        .chain(mono_families.iter())
        .chain(emoji_families.iter())
    {
        if all_names.iter().any(|available| available == name) {
            let id = ts.resolve_font(&font(name.clone()));
            id_map.insert(id, name.clone());
        }
    }
    let family_of = |id: FontId| -> String {
        id_map
            .get(&id)
            .cloned()
            .or_else(|| ts.get_font_for_id(id).map(|f| f.family.to_string()))
            .unwrap_or_else(|| "<unknown>".to_string())
    };

    let shape = |text: &str, font: &Font, size_px: f32| -> Value {
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: hsla(0.0, 0.0, 0.0, 1.0),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = ts.shape_line(
            SharedString::from(text.to_owned()),
            px(size_px),
            &[run],
            None,
        );
        let runs: Vec<Value> = line
            .runs
            .iter()
            .map(|run| {
                let glyphs: Vec<Value> = run
                    .glyphs
                    .iter()
                    .map(|g| {
                        json!({ "id": g.id.0, "byte_index": g.index, "x": g.position.x.as_f32(), "is_emoji": g.is_emoji })
                    })
                    .collect();
                json!({
                    "family": family_of(run.font_id),
                    "font_id": run.font_id.0,
                    "glyph_count": glyphs.len(),
                    "any_is_emoji": glyphs.iter().any(|g| g["is_emoji"] == true),
                    "tofu_glyphs": glyphs.iter().filter(|g| g["id"] == 0).count(),
                    "glyphs": glyphs,
                })
            })
            .collect();
        json!({
            "text": text,
            "width": line.width().as_f32(),
            "ascent": line.ascent.as_f32(),
            "descent": line.descent.as_f32(),
            "runs": runs,
        })
    };

    // 1) 字重匹配：同一家族 400/500/600 的塑形宽度与首字形。不同说明真实匹配到 Regular/Medium/SemiBold。
    let mut weight_checks = Vec::new();
    for (label, font) in [
        ("Inter", &ui_font),
        ("Noto Sans SC", &font("Noto Sans SC")),
        ("JetBrains Mono", &mono_font),
    ] {
        let mut widths = Vec::new();
        let mut first_glyphs = Vec::new();
        let mut metrics = Vec::new();
        let mut h_bounds = Vec::new();
        for weight in [400.0_f32, 500.0, 600.0] {
            let mut weighted = font.clone();
            weighted.weight = gpui::FontWeight(weight);
            let sample = if label == "JetBrains Mono" {
                shape("Hamburgefonstiv 123", &weighted, 16.0)
            } else {
                shape("Hamburgefonstiv 理与念 123", &weighted, 16.0)
            };
            widths.push(sample["width"].as_f64().unwrap_or(0.0));
            first_glyphs.push(
                sample["runs"]
                    .as_array()
                    .and_then(|runs| runs.first())
                    .and_then(|run| run["glyphs"].as_array())
                    .and_then(|glyphs| glyphs.first())
                    .and_then(|g| g["id"].as_u64())
                    .unwrap_or(0),
            );
            // 等宽字体 400/500/600 的 advance 相同，无法用宽度区分字重；改看
            // 字体度量与字形轮廓包围盒（typographic_bounds 读的是选中字体的实际轮廓）。
            let id = ts.resolve_font(&weighted);
            metrics.push(json!({
                "font_id": id.0,
                "units_per_em": ts.units_per_em(id),
                "cap_height_16px": ts.cap_height(id, px(16.0)).as_f32(),
                "x_height_16px": ts.x_height(id, px(16.0)).as_f32(),
                "ascent_16px": ts.ascent(id, px(16.0)).as_f32(),
                "descent_16px": ts.descent(id, px(16.0)).as_f32(),
            }));
            h_bounds.push(
                ts.typographic_bounds(id, px(16.0), 'H')
                    .ok()
                    .map(|b| json!({"w": b.size.width.as_f32(), "h": b.size.height.as_f32()})),
            );
        }
        let distinct_by =
            |values: &[f64]| -> bool { values.windows(2).any(|p| (p[0] - p[1]).abs() > 0.001) };
        let width_distinct = distinct_by(&widths);
        let cap_distinct = distinct_by(
            &metrics
                .iter()
                .map(|m| m["cap_height_16px"].as_f64().unwrap_or(0.0))
                .collect::<Vec<_>>(),
        );
        let xh_distinct = distinct_by(
            &metrics
                .iter()
                .map(|m| m["x_height_16px"].as_f64().unwrap_or(0.0))
                .collect::<Vec<_>>(),
        );
        let asc_distinct = distinct_by(
            &metrics
                .iter()
                .map(|m| m["ascent_16px"].as_f64().unwrap_or(0.0))
                .collect::<Vec<_>>(),
        );
        let desc_distinct = distinct_by(
            &metrics
                .iter()
                .map(|m| m["descent_16px"].as_f64().unwrap_or(0.0))
                .collect::<Vec<_>>(),
        );
        let bounds_distinct = distinct_by(
            &h_bounds
                .iter()
                .map(|b| b.as_ref().and_then(|v| v["w"].as_f64()).unwrap_or(0.0))
                .collect::<Vec<_>>(),
        );
        let distinct = width_distinct
            || cap_distinct
            || xh_distinct
            || asc_distinct
            || desc_distinct
            || bounds_distinct;
        weight_checks.push(json!({
            "family": label,
            "widths_400_500_600": widths,
            "first_glyph_ids": first_glyphs,
            "metrics_400_500_600": metrics,
            "h_typographic_bounds_400_500_600": h_bounds,
            "distinct_signals": {
                "advance_width": width_distinct,
                "cap_height": cap_distinct,
                "x_height": xh_distinct,
                "ascent": asc_distinct,
                "descent": desc_distinct,
                "h_glyph_bounds": bounds_distinct,
            },
            "weights_distinct": distinct,
        }));
    }

    // 1b) 中文排版：type.body / type.title / type.heading 的真实字体链塑形中文，
    //     观察实际命中的家族（回退只查系统集合，中文应落到系统 Noto Sans SC）与字重。
    let cjk_text = "理与念 · 格律：中文排版与标点，。！？";
    let mut cjk_checks = Vec::new();
    for (label, token) in [
        ("type.body", TYPE_BODY),
        ("type.title", TYPE_TITLE),
        ("type.heading", TYPE_HEADING),
    ] {
        let attrs = theme.text(token);
        let shaped = shape(cjk_text, &attrs.font, attrs.size.as_f32());
        let runs: Vec<Value> = shaped["runs"]
            .as_array()
            .map(|runs| {
                runs.iter()
                    .map(|run| {
                        json!({
                            "family": run["family"],
                            "glyph_count": run["glyph_count"],
                            "tofu_glyphs": run["tofu_glyphs"],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        cjk_checks.push(json!({
            "token": label,
            "weight": attrs.weight.0,
            "font_size_px": attrs.size.as_f32(),
            "width": shaped["width"],
            "runs": runs,
        }));
    }
    // 同一中文样本在 font.ui 链上按 400/500/600 塑形：CJK 是等宽方块字，advance 宽度不随字重变；
    // 改看回退命中的 FontId 与「理」的实际轮廓包围盒，判断回退字重是否跟随。
    let mut cjk_weight_widths = Vec::new();
    let mut cjk_weight_probe = Vec::new();
    for weight in [400.0_f32, 500.0, 600.0] {
        let mut weighted = ui_font.clone();
        weighted.weight = gpui::FontWeight(weight);
        let shaped = shape("理与念格律中文排版", &weighted, 20.0);
        cjk_weight_widths.push(shaped["width"].as_f64().unwrap_or(0.0));
        let first = shaped["runs"].as_array().and_then(|runs| runs.first());
        let font_id = first
            .and_then(|run| run["font_id"].as_u64())
            .map(|v| FontId(v as usize));
        let glyph_bounds = font_id
            .and_then(|id| ts.typographic_bounds(id, px(20.0), '理').ok())
            .map(|b| json!({"w": b.size.width.as_f32(), "h": b.size.height.as_f32()}));
        cjk_weight_probe.push(json!({
            "weight": weight,
            "width": shaped["width"],
            "family": first.map(|run| run["family"].clone()),
            "font_id": font_id.map(|id| id.0),
            "cap_height_20px": font_id.map(|id| ts.cap_height(id, px(20.0)).as_f32()),
            "glyph_bounds_li_20px": glyph_bounds,
        }));
    }

    // 2) Emoji 夹具：font.ui 链（type.body）与 font.emoji 链分别塑形。
    let mut emoji_via_body = Vec::new();
    let mut emoji_via_emoji = Vec::new();
    for text in EMOJI_FIXTURES {
        emoji_via_body.push(shape(text, &ui_font, 16.0));
        emoji_via_emoji.push(shape(text, &emoji_font, 16.0));
    }

    let summarize = |cases: &[Value]| -> Value {
        let mut used: Vec<String> = Vec::new();
        let mut any_is_emoji = false;
        let mut total_tofu = 0u64;
        for case in cases {
            for run in case["runs"].as_array().unwrap() {
                let family = run["family"].as_str().unwrap_or("<unknown>").to_string();
                if !used.contains(&family) {
                    used.push(family);
                }
                any_is_emoji |= run["any_is_emoji"] == true;
                total_tofu += run["tofu_glyphs"].as_u64().unwrap_or(0);
            }
        }
        json!({ "used_families": used, "any_is_emoji": any_is_emoji, "total_tofu_glyphs": total_tofu })
    };

    json!({
        "available_relevant_font_names": relevant,
        "legacy_weight_family_names_present": {
            "Inter Medium": all_names.iter().any(|n| n == "Inter Medium"),
            "Inter SemiBold": all_names.iter().any(|n| n == "Inter SemiBold"),
            "Noto Sans SC Medium": all_names.iter().any(|n| n == "Noto Sans SC Medium"),
            "Noto Sans SC SemiBold": all_names.iter().any(|n| n == "Noto Sans SC SemiBold"),
        },
        "stacks": {
            "font_ui": ui_families,
            "font_mono": mono_families,
            "font_emoji": emoji_families,
        },
        "weight_checks": weight_checks,
        "cjk_checks": cjk_checks,
        "cjk_weight_widths_400_500_600": cjk_weight_widths,
        "cjk_weight_probe": cjk_weight_probe,
        "emoji_via_body": { "summary": summarize(&emoji_via_body), "cases": emoji_via_body },
        "emoji_via_emoji_role": { "summary": summarize(&emoji_via_emoji), "cases": emoji_via_emoji },
    })
}

/// 运行字体/emoji 实测并写 `evidence/arena/analysis/<out>.json`。
pub async fn run_fonts(
    window: WindowHandle<ArenaView>,
    out: &str,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    for _ in 0..6 {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(30))
            .await;
        cx.update(|cx| cx.refresh_windows());
    }
    let report = window
        .update(cx, |view, window, _| {
            let mut report = run_fonts_inner(view.theme(), window);
            report["mode"] = json!("fonts");
            report["out"] = json!(out);
            report["profile"] = json!(view.theme().profile.key());
            report
        })
        .map_err(|e| format!("字体探针 update_window 失败: {e:#}"))?;
    write_arena_json(&format!("{out}.json"), &report);
    Ok(report)
}
