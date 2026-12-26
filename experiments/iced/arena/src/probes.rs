//! Arena 的探针与测量：token 冒烟、字体/emoji、传播、截图矩阵、基准、PNG 差异。

use std::sync::Arc;
use std::time::Instant;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{
    Color as TokenColor, CssAdapter, Elevation, FontStack, KvAdapter, Length, SourceToken,
    TextStyle, Token, TokenStore,
};
use serde_json::{Value, json};

use crate::app::AppState;
use crate::harness::{self, PHYSICAL_HEIGHT, PHYSICAL_WIDTH};
use crate::model::{Model, Scene};
use crate::page::{Message, Metrics};
use crate::theme::{self, ArenaTheme};
use crate::tokens;

/// 传播实验的 override 源（只用于实验，不写回 themes/）。
pub const PROPAGATION_OVERRIDE_CSS: &str = r#":root {
    --color-accent-default: #b45309;
    --color-accent-hover: #92400e;
    --space-5: 20dp;
    --radius-4: 16dp;
}"#;

/// 用于与 GPUI 擂台对齐的缩放档位。
pub const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

/// 缩放档位的文件名后缀。
pub fn scale_label(scale: f32) -> &'static str {
    match scale {
        1.0 => "100",
        1.25 => "125",
        1.5 => "150",
        _ => "200",
    }
}

fn check(checks: &mut Vec<Value>, name: &str, pass: bool, detail: Value) {
    checks.push(json!({ "name": name, "pass": pass, "detail": detail }));
}

fn all_passed(checks: &[Value]) -> bool {
    checks
        .iter()
        .all(|check| check["pass"].as_bool().unwrap_or(false))
}

fn token_color_hex(color: TokenColor) -> String {
    let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        channel(color.r()),
        channel(color.g()),
        channel(color.b()),
        channel(color.a())
    )
}

fn error_summary(error: &gelv_token::TokenError) -> Value {
    json!({
        "stage": error.stage().as_str(),
        "message": error.message(),
        "key": error.key(),
        "field_path": error.field_path(),
        "expected_type": error.expected_type(),
        "raw_summary": error.raw_summary(),
    })
}

fn text_style_json(style: &TextStyle) -> Value {
    json!({
        "font_family": style.font_family.families().iter().map(|f| f.name().to_owned()).collect::<Vec<_>>(),
        "font_size": style.font_size.dp(),
        "font_weight": style.font_weight.value(),
        "line_height": style.line_height.dp(),
        "tracking": style.tracking.dp(),
    })
}

fn elevation_json(elevation: &Elevation) -> Value {
    json!({
        "shadow": elevation.shadow.iter().map(|layer| json!({
            "offset_x": layer.offset_x.dp(),
            "offset_y": layer.offset_y.dp(),
            "blur": layer.blur.dp(),
            "spread": layer.spread.dp(),
            "color": token_color_hex(layer.color),
        })).collect::<Vec<_>>(),
        "surface": token_color_hex(elevation.surface),
        "border": elevation.border.map(token_color_hex),
    })
}

fn font_names(stack: &FontStack) -> Vec<String> {
    stack
        .families()
        .iter()
        .map(|f| f.name().to_owned())
        .collect()
}

/// 分位数统计（毫秒）。
pub fn summarize_ms(samples: &[f64]) -> Value {
    if samples.is_empty() {
        return json!({ "count": 0 });
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let pct = |p: f64| -> f64 {
        let rank = ((n as f64 - 1.0) * p).round() as usize;
        sorted[rank.min(n - 1)]
    };
    json!({
        "count": n,
        "avg": sorted.iter().sum::<f64>() / n as f64,
        "p50": pct(0.50),
        "p95": pct(0.95),
        "max": sorted[n - 1],
        "min": sorted[0],
        "samples_ms": samples,
    })
}

/// 注册打包字体并返回加载结果摘要。
fn register_fonts() -> Result<Value, String> {
    let loaded = theme::register_bundled_fonts()?;
    let families = theme::font_families();
    let count = |name: &str| -> usize {
        families
            .iter()
            .filter(|(family, _)| family == name)
            .map(|(_, count)| *count)
            .sum()
    };
    let wanted = [
        "Inter",
        "JetBrains Mono",
        "Noto Sans SC",
        "Noto Color Emoji",
        "Noto Emoji",
        "Noto Sans Math",
        "Noto Sans Symbols 2",
        "Segoe UI",
        "Segoe UI Emoji",
        "Microsoft YaHei UI",
    ];
    let mut counts = serde_json::Map::new();
    for name in wanted {
        counts.insert(name.to_owned(), json!(count(name)));
    }
    Ok(json!({
        "files_loaded": loaded,
        "total_family_names": families.len(),
        "wanted_face_counts": Value::Object(counts),
    }))
}

// ============================================================================
// 1) Token 系统冒烟
// ============================================================================

/// 运行 token 系统冒烟并写 analysis/tokens.json。
pub fn run_tokens() -> Result<Value, String> {
    let mut checks: Vec<Value> = Vec::new();
    let themes_dir = theme::themes_dir();
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(&themes_dir, &adapter);
    let catalog = bundle.prepare_all().map_err(|error| error.to_string())?;

    // 1) 四个真实 profile 全部通过 ThemeBundle（角色/引用/语义/对比度）。
    let mut profiles = Vec::new();
    let mut all_profiles_ok = true;
    for profile in ThemeProfile::ALL {
        let prepared = catalog
            .get(profile)
            .ok_or_else(|| format!("缺少 profile {}", profile.name()))?;
        let manifest = prepared.manifest();
        let contrast = prepared.contrast_report();
        let refs = prepared.reference_report();
        let semantics = prepared.semantics_report();
        let snap = prepared.snapshot();
        let raised = snap.get(tokens::ELEVATION_RAISED);
        let flat = snap.get(tokens::ELEVATION_FLAT);
        let modal = snap.get(tokens::ELEVATION_MODAL);
        let body = snap.get(tokens::TYPE_BODY);
        let font_ui = snap.get(tokens::FONT_UI);
        let font_mono = snap.get(tokens::FONT_MONO);
        let font_emoji = snap.get(tokens::FONT_EMOJI);
        let ok = manifest.tokens().len() == 106
            && manifest.is_complete()
            && manifest.pending().is_empty()
            && semantics.checked() > 0
            && semantics.is_ok()
            && contrast.checks().len() == 265
            && contrast.failure_count() == 0
            && refs.is_ok();
        all_profiles_ok &= ok;
        profiles.push(json!({
            "profile": profile.name(),
            "ok": ok,
            "tokens": manifest.tokens().len(),
            "complete": manifest.is_complete(),
            "pending": manifest.pending().len(),
            "semantics_checked": semantics.checked(),
            "references_checked": refs.checked(),
            "contrast_checks": contrast.checks().len(),
            "contrast_exempt": contrast.exempt_count(),
            "contrast_failures": contrast.failure_count(),
            "bg_canvas": token_color_hex(snap.get(tokens::BG_CANVAS)),
            "accent_default": token_color_hex(snap.get(tokens::ACCENT_DEFAULT)),
            "elevation_raised_layers": raised.shadow.len(),
            "elevation_modal_layers": modal.shadow.len(),
            "elevation_flat_layers": flat.shadow.len(),
            "elevation_raised_surface_hex": token_color_hex(raised.surface),
            "elevation_raised_surface_matches_bg_raised": raised.surface == snap.get(tokens::BG_RAISED),
            "elevation_raised_border_matches_border_subtle": raised.border == Some(snap.get(tokens::BORDER_SUBTLE)),
            "elevation_raised_contact_matches": raised.shadow.first().is_some_and(|layer| layer.color == snap.get(tokens::SHADOW_CONTACT)),
            "type_body": text_style_json(&body),
            "font_ui_head": font_names(&font_ui).first().cloned(),
            "font_mono_head": font_names(&font_mono).first().cloned(),
            "font_emoji_head": font_names(&font_emoji).first().cloned(),
        }));
    }
    check(
        &mut checks,
        "four_real_profiles_prepare_with_gelv_theme",
        all_profiles_ok,
        json!(profiles),
    );

    // 2) font.* / type.* / elevation.* 真实落盘。
    let light = catalog
        .get(ThemeProfile::Light)
        .ok_or_else(|| "缺少 light".to_owned())?
        .snapshot();
    let ui = font_names(&light.get(tokens::FONT_UI));
    let mono = font_names(&light.get(tokens::FONT_MONO));
    let emoji = font_names(&light.get(tokens::FONT_EMOJI));
    let body = light.get(tokens::TYPE_BODY);
    let body_font_cjk = theme::choose_family(&body.font_family, "中文");
    let code = light.get(tokens::TYPE_CODE);
    let heading = light.get(tokens::TYPE_HEADING);
    let bodystrong = light.get(tokens::TYPE_BODYSTRONG);
    let raised = light.get(tokens::ELEVATION_RAISED);
    let font_checks = json!({
        "font_ui": ui,
        "font_mono": mono,
        "font_emoji": emoji,
        "type_body": text_style_json(&body),
        "type_code": text_style_json(&code),
        "type_heading": text_style_json(&heading),
        "type_bodystrong": text_style_json(&bodystrong),
        "arena_family_for_cjk_body": body_font_cjk,
        "elevation_raised": elevation_json(&raised),
    });
    check(
        &mut checks,
        "font_type_elevation_roles_landed",
        ui.first().map(String::as_str) == Some("Inter")
            && mono.first().map(String::as_str) == Some("JetBrains Mono")
            && emoji.first().map(String::as_str) == Some("Noto Color Emoji")
            && body.font_size.dp() == 14.0
            && body.line_height.dp() == 22.0
            && body.font_weight.value() == 400
            && code.font_family.families().first().map(|f| f.name()) == Some("JetBrains Mono")
            && heading.font_size.dp() == 22.0
            && bodystrong.font_weight.value() == 600
            && raised.shadow.len() >= 2
            && raised.surface == light.get(tokens::BG_RAISED)
            && raised.border == Some(light.get(tokens::BORDER_SUBTLE)),
        font_checks,
    );

    // 3) 派生引用：text.onaccent → accent.onaccent 等解析一致。
    let ref_checks = json!({
        "text_onaccent_equals_accent_onaccent": light.get(tokens::TEXT_ONACCENT) == light.get(tokens::ACCENT_ONACCENT),
        "text_inverse_equals_bg_surface": light.get(tokens::TEXT_INVERSE) == light.get(tokens::BG_SURFACE),
        "focus_ringoffset_equals_bg_surface": light.get(tokens::FOCUS_RINGOFFSET) == light.get(tokens::BG_SURFACE),
    });
    check(
        &mut checks,
        "reference_roles_resolve",
        ref_checks["text_onaccent_equals_accent_onaccent"] == true
            && ref_checks["text_inverse_equals_bg_surface"] == true
            && ref_checks["focus_ringoffset_equals_bg_surface"] == true,
        ref_checks,
    );

    // 4) CSS / JSON / TOML 标量等价。
    let css_scalar = SourceToken::css_inline(
        "css",
        "inline-css",
        r#":root {
            --color-bg-canvas: #f2f0eb;
            --space-3: 8dp;
            --radius-4: 8dp;
            --motion-duration-fast: 90ms;
            --opacity-4: 0.5;
            --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
        }"#,
    );
    let json_scalar = SourceToken::json_inline(
        "json",
        "inline-json",
        r##"{
            "color": { "bg": { "canvas": "#f2f0eb" } },
            "space": { "3": "8dp" },
            "radius": { "4": "8dp" },
            "motion": { "duration": { "fast": "90ms" } },
            "opacity": { "4": 0.5 },
            "font": { "ui": ["Inter", "Noto Sans SC", "sans-serif"] }
        }"##,
    );
    let toml_scalar = SourceToken::toml_inline(
        "toml",
        "inline-toml",
        r##"
[color.bg]
canvas = "#f2f0eb"
[space]
3 = "8dp"
[radius]
4 = "8dp"
[motion.duration]
fast = "90ms"
[opacity]
4 = 0.5
[font]
ui = ["Inter", "Noto Sans SC", "sans-serif"]
"##,
    );
    let prepare_scalars = |source: SourceToken| -> Value {
        let snapshot = TokenStore::new()
            .mount(source)
            .require(tokens::BG_CANVAS)
            .require(tokens::SPACE_3)
            .require(tokens::RADIUS_4)
            .require(tokens::DURATION_FAST)
            .require(tokens::OPACITY_4)
            .require(tokens::FONT_UI)
            .prepare()
            .expect("标量冒烟源应能 prepare");
        json!({
            "color_bg_canvas": token_color_hex(snapshot.get(tokens::BG_CANVAS)),
            "space_3_dp": snapshot.get(tokens::SPACE_3).dp(),
            "radius_4_dp": snapshot.get(tokens::RADIUS_4).dp(),
            "duration_fast_ms": snapshot.get(tokens::DURATION_FAST).ms(),
            "opacity_4": snapshot.get(tokens::OPACITY_4).get(),
            "font_ui": font_names(&snapshot.get(tokens::FONT_UI)),
        })
    };
    let css_values = prepare_scalars(css_scalar);
    let json_values = prepare_scalars(json_scalar);
    let toml_values = prepare_scalars(toml_scalar);
    check(
        &mut checks,
        "css_json_toml_same_scalars",
        css_values == json_values && css_values == toml_values,
        json!({ "css": css_values, "json": json_values, "toml": toml_values }),
    );

    // 5) 复合值：CSS 写法与 JSON 的 $type 映射等价（type.body 与 elevation.raised）。
    let css_composite = SourceToken::css_inline(
        "css-composite",
        "inline-css-composite",
        r#":root {
            --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
            --color-bg-raised: #f8f8f8;
            --color-border-subtle: #00000014;
            --color-shadow-contact: #0000001f;
            --color-shadow-ambient: #00000014;
            --type-body: text-style(
                font_family: var(--font-ui),
                font_size: 14dp,
                font_weight: 400,
                line_height: 22dp,
                tracking: -0.5dp
            );
            --elevation-raised: elevation(
                shadow: [
                    shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)),
                    shadow-layer(offset_x: 0dp, offset_y: 4dp, blur: 12dp, spread: -2dp, color: var(--color-shadow-ambient))
                ],
                surface: var(--color-bg-raised),
                border: var(--color-border-subtle)
            );
        }"#,
    );
    let json_composite = SourceToken::json_inline(
        "json-composite",
        "inline-json-composite",
        r##"{
            "font": { "ui": ["Inter", "Noto Sans SC", "sans-serif"] },
            "color": {
                "bg": { "raised": "#f8f8f8" },
                "border": { "subtle": "#00000014" },
                "shadow": { "contact": "#0000001f", "ambient": "#00000014" }
            },
            "type": {
                "body": {
                    "$type": "text-style",
                    "font_family": { "$ref": "font.ui" },
                    "font_size": "14dp",
                    "font_weight": 400,
                    "line_height": "22dp",
                    "tracking": "-0.5dp"
                }
            },
            "elevation": {
                "raised": {
                    "$type": "elevation",
                    "shadow": [
                        { "$type": "shadow-layer", "offset_x": "0dp", "offset_y": "1dp", "blur": "2dp", "spread": "0dp", "color": { "$ref": "color.shadow.contact" } },
                        { "$type": "shadow-layer", "offset_x": "0dp", "offset_y": "4dp", "blur": "12dp", "spread": "-2dp", "color": { "$ref": "color.shadow.ambient" } }
                    ],
                    "surface": { "$ref": "color.bg.raised" },
                    "border": { "$ref": "color.border.subtle" }
                }
            }
        }"##,
    );
    let prepare_composites = |source: SourceToken| -> Value {
        let snapshot = TokenStore::new()
            .mount(source)
            .require(tokens::TYPE_BODY)
            .require(tokens::ELEVATION_RAISED)
            .prepare()
            .expect("复合值冒烟源应能 prepare");
        json!({
            "type_body": text_style_json(&snapshot.get(tokens::TYPE_BODY)),
            "elevation_raised": elevation_json(&snapshot.get(tokens::ELEVATION_RAISED)),
        })
    };
    let css_comp = prepare_composites(css_composite);
    let json_comp = prepare_composites(json_composite);
    check(
        &mut checks,
        "css_json_same_composites",
        css_comp == json_comp,
        json!({ "css": css_comp, "json": json_comp }),
    );

    // 6) 覆盖顺序：后挂载覆盖先挂载。
    let base_src = SourceToken::css_file("base", themes_dir.join("base.css"));
    let light_src = SourceToken::css_file("light", themes_dir.join("light.css"));
    let override_src =
        SourceToken::css_inline("override", "arena-override", PROPAGATION_OVERRIDE_CSS);
    let prepare_trio = |sources: Vec<SourceToken>| -> Value {
        let mut store = TokenStore::new();
        for source in sources {
            store = store.mount(source);
        }
        let snapshot = store
            .require(tokens::ACCENT_DEFAULT)
            .require(tokens::ACCENT_HOVER)
            .require(tokens::SPACE_5)
            .require(tokens::RADIUS_4)
            .require(tokens::TEXT_ONACCENT)
            .prepare()
            .expect("覆盖顺序快照应能 prepare");
        json!({
            "accent_default": token_color_hex(snapshot.get(tokens::ACCENT_DEFAULT)),
            "accent_hover": token_color_hex(snapshot.get(tokens::ACCENT_HOVER)),
            "space_5_dp": snapshot.get(tokens::SPACE_5).dp(),
            "radius_4_dp": snapshot.get(tokens::RADIUS_4).dp(),
            "text_onaccent": token_color_hex(snapshot.get(tokens::TEXT_ONACCENT)),
        })
    };
    let normal = prepare_trio(vec![base_src.clone(), light_src.clone()]);
    let override_last = prepare_trio(vec![
        base_src.clone(),
        light_src.clone(),
        override_src.clone(),
    ]);
    let override_first = prepare_trio(vec![
        override_src.clone(),
        base_src.clone(),
        light_src.clone(),
    ]);
    check(
        &mut checks,
        "mount_order_later_overrides_earlier",
        override_last["accent_default"] == "#b45309ff"
            && override_last["accent_hover"] == "#92400eff"
            && override_last["space_5_dp"] == 20.0
            && override_last["radius_4_dp"] == 16.0
            && override_first == normal
            && override_last["text_onaccent"] == normal["text_onaccent"],
        json!({ "normal": normal, "override_last": override_last, "override_first_then_light": override_first }),
    );

    // 7) prepare 拒绝缺失、类型不符、缺少引用目标、复合字段缺失、JSON 类型错误。
    const MISSING: Token<TokenColor> = Token::new("color.does.not.exist");
    let missing_err = TokenStore::new()
        .mount(base_src.clone())
        .mount(light_src.clone())
        .require(MISSING)
        .prepare()
        .err()
        .map(|error| error_summary(&error));
    check(
        &mut checks,
        "prepare_rejects_missing_token",
        missing_err.as_ref().is_some_and(|error| {
            error["stage"] == "prepare"
                && error["message"] == "required token is missing"
                && error["key"] == "color.does.not.exist"
        }),
        json!(missing_err),
    );

    const CANVAS_AS_LENGTH: Token<Length> = Token::new("color.bg.canvas");
    let wrong_type_err = TokenStore::new()
        .mount(base_src.clone())
        .mount(light_src.clone())
        .require(CANVAS_AS_LENGTH)
        .prepare()
        .err()
        .map(|error| error_summary(&error));
    check(
        &mut checks,
        "prepare_rejects_wrong_type",
        wrong_type_err.as_ref().is_some_and(|error| {
            error["stage"] == "prepare"
                && error["key"] == "color.bg.canvas"
                && error["expected_type"] == "Length"
        }),
        json!(wrong_type_err),
    );

    let broken_ref = SourceToken::css_inline(
        "broken-ref",
        "inline-broken-ref",
        r#":root { --color-text-inverse: var(--color-does-not-exist); }"#,
    );
    let missing_ref_err = TokenStore::new()
        .mount(broken_ref)
        .require(tokens::TEXT_INVERSE)
        .prepare()
        .err()
        .map(|error| error_summary(&error));
    check(
        &mut checks,
        "prepare_rejects_missing_reference_target",
        missing_ref_err
            .as_ref()
            .is_some_and(|error| error["stage"] == "merge" && error["key"] == "color.text.inverse"),
        json!(missing_ref_err),
    );

    let bad_composite = SourceToken::css_inline(
        "bad-composite",
        "inline-bad-composite",
        r#":root { --type-body: text-style(font_size: 14dp); }"#,
    );
    let bad_composite_err = TokenStore::new()
        .mount(bad_composite)
        .require(tokens::TYPE_BODY)
        .prepare()
        .err()
        .map(|error| error_summary(&error));
    check(
        &mut checks,
        "prepare_rejects_missing_composite_field",
        bad_composite_err.as_ref().is_some_and(|error| {
            error["stage"] == "prepare"
                && error["key"] == "type.body"
                && error["field_path"] == "font_family"
        }),
        json!(bad_composite_err),
    );

    let bad_json = SourceToken::json_inline(
        "bad-json",
        "bad-json",
        r#"{ "color": { "bg": { "canvas": 42 } } }"#,
    );
    let bad_json_err = TokenStore::new()
        .mount(bad_json)
        .require(tokens::BG_CANVAS)
        .prepare()
        .err()
        .map(|error| error_summary(&error));
    check(
        &mut checks,
        "json_source_rejects_wrong_type",
        bad_json_err
            .as_ref()
            .is_some_and(|error| error["stage"] == "prepare" && error["key"] == "color.bg.canvas"),
        json!(bad_json_err),
    );

    // 8) 传播：override 精确改变预期 token，派生引用不跟着变。
    let base_theme = ArenaTheme::load(ThemeProfile::Light, 1.0, None)?;
    let overridden = ArenaTheme::load(ThemeProfile::Light, 1.0, Some(PROPAGATION_OVERRIDE_CSS))?;
    let mut changed_colors = Vec::new();
    for (name, token) in tokens::colors() {
        if base_theme.c(token) != overridden.c(token) {
            changed_colors.push(name);
        }
    }
    let mut changed_lengths = Vec::new();
    for (name, token) in tokens::lengths() {
        if base_theme.dp(token) != overridden.dp(token) {
            changed_lengths.push(name);
        }
    }
    changed_colors.sort_unstable();
    changed_lengths.sort_unstable();
    let propagation = json!({
        "override_css": PROPAGATION_OVERRIDE_CSS,
        "changed_color_tokens": changed_colors,
        "changed_length_tokens": changed_lengths,
        "expected_colors": ["color.accent.default", "color.accent.hover"],
        "expected_lengths": ["radius.4", "space.5"],
        "text_onaccent_unchanged": base_theme.c(tokens::TEXT_ONACCENT) == overridden.c(tokens::TEXT_ONACCENT),
        "accent_default_normal": harness::hex(base_theme.c(tokens::ACCENT_DEFAULT)),
        "accent_default_override": harness::hex(overridden.c(tokens::ACCENT_DEFAULT)),
        "space_5_normal": base_theme.dp(tokens::SPACE_5),
        "space_5_override": overridden.dp(tokens::SPACE_5),
        "radius_4_normal": base_theme.dp(tokens::RADIUS_4),
        "radius_4_override": overridden.dp(tokens::RADIUS_4),
    });
    check(
        &mut checks,
        "override_changes_exactly_expected_tokens",
        changed_colors == vec!["color.accent.default", "color.accent.hover"]
            && changed_lengths == vec!["radius.4", "space.5"]
            && propagation["text_onaccent_unchanged"] == true,
        propagation,
    );

    // 9) 四个 profile 的配色角色确实不同（light vs dark）。
    let dark_theme = ArenaTheme::load(ThemeProfile::Dark, 1.0, None)?;
    let mut differing = 0usize;
    let mut total = 0usize;
    for (_, token) in tokens::colors() {
        total += 1;
        if base_theme.c(token) != dark_theme.c(token) {
            differing += 1;
        }
    }
    check(
        &mut checks,
        "light_and_dark_differ_in_color_roles",
        differing == total,
        json!({ "differing": differing, "total": total }),
    );

    let passed = checks.iter().filter(|c| c["pass"] == true).count();
    let total = checks.len();
    let report = json!({
        "mode": "tokens",
        "theme_dir": themes_dir.display().to_string(),
        "checks": checks,
        "passed": passed,
        "total": total,
        "all_passed": all_passed(&checks),
    });
    harness::write_evidence("analysis/tokens.json", &report)?;
    if !all_passed(&checks) {
        return Err(format!("token 冒烟有失败项：{passed}/{total}"));
    }
    Ok(report)
}

// ============================================================================
// 2) 字体与 emoji 探针
// ============================================================================

/// 渲染字体/emoji 小样并分析颜色像素，写 analysis/typography.json。
pub fn run_typography() -> Result<Value, String> {
    let fonts = register_fonts()?;
    let mut renderer = harness::new_renderer("tiny-skia");

    let mut cases = Vec::new();
    for (slug, family) in [
        ("noto-color-emoji", "Noto Color Emoji"),
        ("noto-emoji", "Noto Emoji"),
        ("segoe-ui-emoji", "Segoe UI Emoji"),
        ("noto-sans-sc", "Noto Sans SC"),
        ("inter", "Inter"),
    ] {
        let font = iced::Font {
            family: iced::font::Family::Name(family),
            weight: iced::font::Weight::Normal,
            stretch: iced::font::Stretch::Normal,
            style: iced::font::Style::Normal,
        };
        let sample = iced::widget::text("😀 👨‍👩‍👧‍👦 ❤️ ⚠️ ☀ 🏳️‍🌈")
            .font(font)
            .size(32.0)
            .color(iced::Color::from_rgb8(0x1C, 0x24, 0x30))
            .shaping(iced::advanced::text::Shaping::Advanced);
        let element: iced::Element<'static, Message> =
            iced::widget::container(sample).padding(12).into();
        let shot = harness::render_element(
            &mut renderer,
            element,
            iced::Size::new(520.0, 96.0),
            1.0,
            iced::Color::WHITE,
            iced::Color::from_rgb8(0x1C, 0x24, 0x30),
        );
        let file = format!("screenshots/emoji-{slug}.png");
        harness::save_png(&theme::evidence_dir().join(&file), &shot)?;

        let mut ink = 0usize;
        let mut chromatic = 0usize;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0u32, 0u32);
        for y in 0..shot.size.height {
            for x in 0..shot.size.width {
                let index = ((y * shot.size.width + x) * 4) as usize;
                let r = shot.rgba[index];
                let g = shot.rgba[index + 1];
                let b = shot.rgba[index + 2];
                let distance = 255u16.saturating_sub(u16::from(r))
                    + 255u16.saturating_sub(u16::from(g))
                    + 255u16.saturating_sub(u16::from(b));
                if distance > 24 {
                    ink += 1;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                    let max = r.max(g).max(b);
                    let min = r.min(g).min(b);
                    if max - min > 24 {
                        chromatic += 1;
                    }
                }
            }
        }
        let verdict = if ink < 40 {
            "nothing"
        } else if chromatic > 20 {
            "color"
        } else {
            "monochrome"
        };
        let bbox = if ink > 0 {
            json!([min_x, min_y, max_x - min_x + 1, max_y - min_y + 1])
        } else {
            Value::Null
        };
        cases.push(json!({
            "family": family,
            "file": file,
            "sample": "😀 👨‍👩‍👧‍👦 ❤️ ⚠️ ☀ 🏳️‍🌈",
            "ink_pixels": ink,
            "chromatic_pixels": chromatic,
            "bbox": bbox,
            "verdict": verdict,
            "sha256": harness::sha256_hex(&shot.rgba),
        }));
    }

    // UI 字体栈的普通 emoji 行（Noto Sans SC 负责中文，emoji 走 iced 平台回退）。
    let stack_sample = iced::widget::text("Emoji 回退：😀 👨‍👩‍👧‍👦 ❤️ ⚠️ ☀")
        .font(iced::Font::with_name("Noto Sans SC"))
        .size(24.0)
        .color(iced::Color::from_rgb8(0x1C, 0x24, 0x30))
        .shaping(iced::advanced::text::Shaping::Advanced);
    let element: iced::Element<'static, Message> =
        iced::widget::container(stack_sample).padding(12).into();
    let shot = harness::render_element(
        &mut renderer,
        element,
        iced::Size::new(520.0, 72.0),
        1.0,
        iced::Color::WHITE,
        iced::Color::from_rgb8(0x1C, 0x24, 0x30),
    );
    harness::save_png(
        &theme::evidence_dir().join("screenshots/emoji-ui-stack.png"),
        &shot,
    )?;

    let report = json!({
        "mode": "typography",
        "fonts": fonts,
        "emoji_cases": cases,
        "ui_stack_sample": "screenshots/emoji-ui-stack.png",
        "note": "color = 有足够多非灰度像素（彩色字形画出来了）；monochrome = 只有灰度墨迹；nothing = 没画出来。UI 字体栈的 emoji 回退由 cosmic-text 平台回退决定，不是 font.emoji 的打包顺序。",
    });
    harness::write_evidence("analysis/typography.json", &report)?;
    Ok(report)
}

// ============================================================================
// 3) Token 传播截图对比
// ============================================================================

/// 渲染 normal / override 两张工作区截图并报告像素差异与 token 变化。
pub fn run_propagation() -> Result<Value, String> {
    let _fonts = register_fonts()?;
    let mut renderer = harness::new_renderer("tiny-skia");
    let normal = ArenaTheme::load(ThemeProfile::Light, 1.0, None)?;
    let overridden = ArenaTheme::load(ThemeProfile::Light, 1.0, Some(PROPAGATION_OVERRIDE_CSS))?;
    let normal_model = Model::for_scene(&normal, Scene::Workspace);
    let override_model = Model::for_scene(&overridden, Scene::Workspace);

    let (normal_shot, _) = harness::render_with(&mut renderer, &normal, &normal_model, 1.0);
    let (override_shot, _) = harness::render_with(&mut renderer, &overridden, &override_model, 1.0);
    harness::save_png(
        &theme::evidence_dir().join("screenshots/propagation-light-normal-100.png"),
        &normal_shot,
    )?;
    harness::save_png(
        &theme::evidence_dir().join("screenshots/propagation-light-override-100.png"),
        &override_shot,
    )?;
    let (different, total, max) = harness::diff_stats(&normal_shot.rgba, &override_shot.rgba);
    let mut changed_colors = Vec::new();
    for (name, token) in tokens::colors() {
        if normal.c(token) != overridden.c(token) {
            changed_colors.push(name.to_owned());
        }
    }
    let mut changed_lengths = Vec::new();
    for (name, token) in tokens::lengths() {
        if normal.dp(token) != overridden.dp(token) {
            changed_lengths.push(name.to_owned());
        }
    }
    changed_colors.sort();
    changed_lengths.sort();

    let report = json!({
        "mode": "propagation",
        "override_css": PROPAGATION_OVERRIDE_CSS,
        "changed_colors": changed_colors,
        "changed_lengths": changed_lengths,
        "screenshots": {
            "normal": "screenshots/propagation-light-normal-100.png",
            "override": "screenshots/propagation-light-override-100.png",
            "normal_sha256": harness::sha256_hex(&normal_shot.rgba),
            "override_sha256": harness::sha256_hex(&override_shot.rgba),
        },
        "pixel_diff": {
            "different_pixels": different,
            "total_abs_diff": total,
            "max_channel_diff": max,
            "total_pixels": u64::from(PHYSICAL_WIDTH) * u64::from(PHYSICAL_HEIGHT),
        },
        "notes": "override 源只改 4 个 token（accent.default、accent.hover、space.5、radius.4）；accent 色块/按钮/选中态与间距/圆角变化体现在截图像素差里。",
    });
    harness::write_evidence("analysis/propagation.json", &report)?;
    Ok(report)
}

// ============================================================================
// 4) 截图矩阵
// ============================================================================

fn shot_meta(
    theme: &ArenaTheme,
    model: &Model,
    scale: f32,
    name: &str,
    shot: &iced::window::Screenshot,
) -> Value {
    let logical = harness::logical_size(scale);
    let metrics = Metrics::compute(theme, model, logical);
    json!({
        "name": name,
        "file": format!("screenshots/{name}.png"),
        "profile": theme.profile.name(),
        "scale": scale,
        "logical_width": logical.width,
        "logical_height": logical.height,
        "physical_width": shot.size.width,
        "physical_height": shot.size.height,
        "sha256": harness::sha256_hex(&shot.rgba),
        "size_class": match metrics.class { crate::page::SizeClass::Compact => "compact", crate::page::SizeClass::Medium => "medium", crate::page::SizeClass::Expanded => "expanded" },
        "rows_realized": metrics.rows_realized,
        "first_row": metrics.first_row,
        "last_row": metrics.last_row,
        "list_viewport_h": metrics.list_viewport_h,
        "reader_body_h": metrics.reader_body_h,
        "accent_default": harness::hex(theme.c(tokens::ACCENT_DEFAULT)),
        "bg_canvas": harness::hex(theme.c(tokens::BG_CANVAS)),
    })
}

/// 渲染 4 profile × 4 scale 的主画面，外加 5 个场景（1x，四个 profile），写 analysis/matrix.json。
pub fn run_matrix() -> Result<Value, String> {
    let _fonts = register_fonts()?;
    let mut themes = Vec::new();
    for profile in ThemeProfile::ALL {
        themes.push(ArenaTheme::load(profile, 1.0, None)?);
    }
    let mut renderer = harness::new_renderer("tiny-skia");
    let mut shots: Vec<Value> = Vec::new();

    for theme in &themes {
        for scale in SCALES {
            let model = Model::for_scene(theme, Scene::Workspace);
            let (shot, _messages) = harness::render_with(&mut renderer, theme, &model, scale);
            let name = format!("workspace-{}-{}", theme.profile.name(), scale_label(scale));
            harness::save_png(
                &theme::evidence_dir().join(format!("screenshots/{name}.png")),
                &shot,
            )?;
            shots.push(shot_meta(theme, &model, scale, &name, &shot));
        }
    }

    for theme in &themes {
        for scene in [
            Scene::Scrolled,
            Scene::Palette,
            Scene::Modal,
            Scene::Popover,
            Scene::Typography,
        ] {
            let model = Model::for_scene(theme, scene);
            let (shot, _messages) = harness::render_with(&mut renderer, theme, &model, 1.0);
            let name = format!("{}-{}-100", scene.key(), theme.profile.name());
            harness::save_png(
                &theme::evidence_dir().join(format!("screenshots/{name}.png")),
                &shot,
            )?;
            shots.push(shot_meta(theme, &model, 1.0, &name, &shot));
        }
    }

    // 同进程重复渲染确定性：两次 workspace-light-100 比较哈希。
    let light = &themes[0];
    let model = Model::for_scene(light, Scene::Workspace);
    let (a, _) = harness::render_with(&mut renderer, light, &model, 1.0);
    let (b, _) = harness::render_with(&mut renderer, light, &model, 1.0);
    let repeat_same = harness::sha256_hex(&a.rgba) == harness::sha256_hex(&b.rgba);

    let report = json!({
        "mode": "matrix",
        "viewport_physical": [PHYSICAL_WIDTH, PHYSICAL_HEIGHT],
        "scales": SCALES,
        "profiles": ["light", "dark", "light-high", "dark-high"],
        "shots": shots,
        "determinism_in_process": {
            "workspace-light-100-repeat-same": repeat_same,
            "hash_a": harness::sha256_hex(&a.rgba),
            "hash_b": harness::sha256_hex(&b.rgba),
        },
    });
    harness::write_evidence("analysis/matrix.json", &report)?;
    Ok(report)
}

// ============================================================================
// 5) 基准
// ============================================================================

/// 构建一次 UserInterface 但不绘制（测非虚拟化 10000 行的构建/布局成本）。
fn build_only_ms(
    renderer: &mut iced_test::renderer::Renderer,
    element: iced::Element<'static, Message>,
) -> f64 {
    let start = Instant::now();
    let _ui = iced_test::runtime::UserInterface::<
        Message,
        iced::Theme,
        iced_test::renderer::Renderer,
    >::build(
        element,
        iced::Size::new(1200.0, 800.0),
        iced_test::runtime::user_interface::Cache::default(),
        renderer,
    );
    start.elapsed().as_secs_f64() * 1000.0
}

/// 运行无头基准，写 analysis/bench.json。
pub fn run_bench() -> Result<Value, String> {
    // 冷启动：字体注册 + 主题准备。
    let font_start = Instant::now();
    let _fonts = register_fonts()?;
    let font_register_ms = font_start.elapsed().as_secs_f64() * 1000.0;

    let theme_start = Instant::now();
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(theme::themes_dir(), &adapter);
    let catalog = bundle.prepare_all().map_err(|error| error.to_string())?;
    let theme_prepare_all_ms = theme_start.elapsed().as_secs_f64() * 1000.0;
    let catalog_tokens: usize = catalog.iter().map(|t| t.manifest().tokens().len()).sum();

    let state_start = Instant::now();
    let mut state = AppState::new(ThemeProfile::Light, Scene::Workspace)?;
    let app_state_new_ms = state_start.elapsed().as_secs_f64() * 1000.0;

    let renderer_start = Instant::now();
    let mut renderer = harness::new_renderer("tiny-skia");
    let renderer_new_ms = renderer_start.elapsed().as_secs_f64() * 1000.0;

    // 预热一帧（字体/字形缓存/主题加载后的首次绘制）。
    let theme_light = state.theme().clone();
    let warmup = harness::time_frame(&mut renderer, &theme_light, &state.model, 1.0);
    let mut warm_samples = Vec::new();
    let mut warm_builds = Vec::new();
    for _ in 0..8 {
        let report = harness::time_frame(&mut renderer, &state.theme().clone(), &state.model, 1.0);
        warm_samples.push(report.total_ms);
        warm_builds.push(report.build_ms);
    }

    // 输入：快速捕获交替追加/退格 40 次。
    let mut typing_ms = Vec::new();
    let mut typing_build_ms = Vec::new();
    for index in 0..40 {
        let mut next = state.model.capture.value.clone();
        if index % 2 == 0 {
            next.push('字');
        } else {
            next.pop();
        }
        state.apply(Message::CaptureChanged(next));
        let report = harness::time_frame(&mut renderer, &state.theme().clone(), &state.model, 1.0);
        typing_ms.push(report.total_ms);
        typing_build_ms.push(report.build_ms);
    }
    let capture_undo_depth = state.model.capture.undo_depth();

    // 滚动：虚拟列表 48 步，每步 +90dp。
    let mut scroll_ms = Vec::new();
    let mut scroll_build_ms = Vec::new();
    let mut rows_per_frame = Vec::new();
    let mut offset = 0.0_f32;
    for _ in 0..48 {
        offset += 90.0;
        state.apply(Message::Scrolled(offset));
        let report = harness::time_frame(&mut renderer, &state.theme().clone(), &state.model, 1.0);
        scroll_ms.push(report.total_ms);
        scroll_build_ms.push(report.build_ms);
        rows_per_frame.push(report.rows_realized);
    }

    // 跳到第 9000 项附近的一帧。
    let row_height = state.theme().dp(tokens::CONTROL_LG)
        + state.theme().dp(tokens::SPACE_6)
        + state.theme().dp(tokens::SPACE_1);
    state.apply(Message::Scrolled(9000.0 * row_height));
    let jump_report = harness::time_frame(&mut renderer, &state.theme().clone(), &state.model, 1.0);
    let jump_metrics = Metrics::compute(state.theme(), &state.model, harness::logical_size(1.0));

    // 主题切换：light -> dark（用已准备快照，不重新读文件）。
    let dark_theme = ArenaTheme::load(ThemeProfile::Dark, 1.0, None)?;
    let dark_model = Model::for_scene(&dark_theme, Scene::Workspace);
    let switch_cold = harness::time_frame(&mut renderer, &dark_theme, &dark_model, 1.0);
    let switch_warm = harness::time_frame(&mut renderer, &dark_theme, &dark_model, 1.0);

    // 浮层打开：命令面板与模态各测一帧（再测第二帧）。
    let palette_model = Model::for_scene(&theme_light, Scene::Palette);
    let palette_cold = harness::time_frame(&mut renderer, &theme_light, &palette_model, 1.0);
    let palette_warm = harness::time_frame(&mut renderer, &theme_light, &palette_model, 1.0);
    let modal_model = Model::for_scene(&theme_light, Scene::Modal);
    let modal_cold = harness::time_frame(&mut renderer, &theme_light, &modal_model, 1.0);
    let modal_warm = harness::time_frame(&mut renderer, &theme_light, &modal_model, 1.0);

    // 非虚拟化 10000 行：只测构建+布局（不含绘制），与虚拟化原型的构建耗时对比。
    let rows: Vec<iced::Element<'static, Message>> = (0..crate::model::TOTAL_MAILS)
        .map(|index| {
            iced::widget::container(iced::widget::text(format!("Item {index}")).size(14.0))
                .height(iced::Length::Fixed(66.0))
                .into()
        })
        .collect();
    let non_virtualized = iced::widget::scrollable(iced::widget::column(rows))
        .height(iced::Length::Fixed(400.0))
        .into();
    let non_virtualized_build_ms = build_only_ms(&mut renderer, non_virtualized);
    let virtualized_build_ms = warm_builds.first().copied().unwrap_or(0.0);

    // wgpu 无头对照（同机 GPU；每帧含截图读回）。状态复位到顶部。
    state.apply(Message::Scrolled(0.0));
    let mut gpu = harness::new_renderer("wgpu");
    let gpu_theme = state.theme().clone();
    let _gpu_warmup = harness::time_frame(&mut gpu, &gpu_theme, &state.model, 1.0);
    let mut gpu_warm_samples = Vec::new();
    for _ in 0..8 {
        let report = harness::time_frame(&mut gpu, &gpu_theme, &state.model, 1.0);
        gpu_warm_samples.push(report.total_ms);
    }
    let mut gpu_typing = Vec::new();
    for index in 0..20 {
        let mut next = state.model.capture.value.clone();
        if index % 2 == 0 {
            next.push('字');
        } else {
            next.pop();
        }
        state.apply(Message::CaptureChanged(next));
        let report = harness::time_frame(&mut gpu, &gpu_theme, &state.model, 1.0);
        gpu_typing.push(report.total_ms);
    }
    let mut gpu_scroll = Vec::new();
    let mut gpu_offset = 0.0_f32;
    for _ in 0..24 {
        gpu_offset += 90.0;
        state.apply(Message::Scrolled(gpu_offset));
        let report = harness::time_frame(&mut gpu, &gpu_theme, &state.model, 1.0);
        gpu_scroll.push(report.total_ms);
    }

    let report = json!({
        "mode": "bench",
        "environment": {
            "profile": "debug（cargo run，未开 release）",
            "renderer": "tiny-skia 无头 CPU",
            "physical": [PHYSICAL_WIDTH, PHYSICAL_HEIGHT],
            "note": "耗时只用于同机量级对比，不是 release 性能预算；绝对数字含 CPU 光栅化与读回。",
        },
        "startup": {
            "font_register_ms": font_register_ms,
            "theme_prepare_all_ms": theme_prepare_all_ms,
            "theme_prepared_tokens": catalog_tokens,
            "app_state_new_ms": app_state_new_ms,
            "renderer_new_ms": renderer_new_ms,
            "first_frame_total_ms": warmup.total_ms,
            "first_frame_build_ms": warmup.build_ms,
            "first_frame_rows_realized": warmup.rows_realized,
            "description": "冷启动近似：注册 7 个字体族文件 + ThemeBundle prepare_all（4 profile）+ AppState::new（再准备 4 份）+ tiny-skia 渲染器 + 第一帧；不含 iced 窗口/交换链创建。",
        },
        "warm_frames": {
            "total_ms": summarize_ms(&warm_samples),
            "build_ms": summarize_ms(&warm_builds),
        },
        "typing_40": {
            "total_ms": summarize_ms(&typing_ms),
            "build_ms": summarize_ms(&typing_build_ms),
            "capture_undo_depth": capture_undo_depth,
            "description": "在快速捕获输入框交替追加/退格 40 次：消息 → 重建页面 → 布局 → 绘制 → CPU 读回（无头），不含操作系统按键到事件的排队与呈现延迟。",
        },
        "scroll_48": {
            "total_ms": summarize_ms(&scroll_ms),
            "build_ms": summarize_ms(&scroll_build_ms),
            "rows_realized_per_frame": rows_per_frame,
            "rows_realized_min": rows_per_frame.iter().min().copied(),
            "rows_realized_max": rows_per_frame.iter().max().copied(),
            "description": "虚拟列表 48 步滚动（每步 +90dp），每帧只实现视口 + overscan 的行。",
        },
        "jump_9000": {
            "total_ms": jump_report.total_ms,
            "build_ms": jump_report.build_ms,
            "rows_realized": jump_report.rows_realized,
            "first_row": jump_metrics.first_row,
            "last_row": jump_metrics.last_row,
        },
        "theme_switch_light_to_dark": {
            "cold_total_ms": switch_cold.total_ms,
            "warm_total_ms": switch_warm.total_ms,
        },
        "overlays": {
            "palette_cold_ms": palette_cold.total_ms,
            "palette_warm_ms": palette_warm.total_ms,
            "modal_cold_ms": modal_cold.total_ms,
            "modal_warm_ms": modal_warm.total_ms,
        },
        "non_virtualized_10000": {
            "build_layout_ms": non_virtualized_build_ms,
            "virtualized_first_frame_build_ms": virtualized_build_ms,
            "description": "非虚拟化：10000 行固定高度容器 + text 放进 scrollable，只测构建/布局；虚拟化：主页面首帧构建（含全部页面元素）。",
        },
        "wgpu_frames": {
            "renderer": "wgpu 无头 GPU 对照（含截图 GPU 读回）",
            "warm_total_ms": summarize_ms(&gpu_warm_samples),
            "typing_20_total_ms": summarize_ms(&gpu_typing),
            "scroll_24_total_ms": summarize_ms(&gpu_scroll),
            "note": "wgpu 无头请求 HighPerformance 适配器，本机为 RTX 3050 Laptop；总数含 1200x800 截图读回，不是有头窗口的呈现延迟。",
        },
    });
    harness::write_evidence("analysis/bench.json", &report)?;
    Ok(report)
}

/// 比较两张 PNG（--mode diff）。
pub fn run_diff(a: &str, b: &str) -> Result<Value, String> {
    let (wa, ha, pa) = harness::load_png(std::path::Path::new(a))?;
    let (wb, hb, pb) = harness::load_png(std::path::Path::new(b))?;
    let report = if wa != wb || ha != hb || pa.len() != pb.len() {
        json!({
            "mode": "diff",
            "a": a,
            "b": b,
            "same_size": false,
            "a_size": [wa, ha],
            "b_size": [wb, hb],
        })
    } else {
        let (different, total, max) = harness::diff_stats(&pa, &pb);
        json!({
            "mode": "diff",
            "a": a,
            "b": b,
            "same_size": true,
            "width": wa,
            "height": ha,
            "different_pixels": different,
            "total_abs_diff": total,
            "max_channel_diff": max,
            "different_ratio": different as f64 / (wa as f64 * ha as f64),
        })
    };
    Ok(report)
}
