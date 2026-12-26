//! Token 系统冒烟（不需要窗口）：用真实 `gelv-token` 验证
//! 1) CSS / JSON / TOML 三种源读出同样的标量值；
//! 2) 仓库 themes/base.css + 四份配色能完整 prepare（含字体夹具）；
//! 3) 覆盖顺序：后挂载的源覆盖先挂载的源；
//! 4) prepare 拒绝缺失 token、缺失引用目标、类型不符（含 JSON 类型错误）；
//! 5) 传播：override 源改动 3 个 token 后快照里哪些值变化。

use gelv_token::{Color, Length, SourceToken, Stage, Token, TokenStore};
use serde_json::{Value, json};

use super::bench::write_arena_json;
use super::theme::{ArenaTheme, PROPAGATION_OVERRIDE_CSS, Profile, themes_dir};
use super::tokens::*;

fn hex_of(color: Color) -> String {
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        channel(color.r()),
        channel(color.g()),
        channel(color.b()),
        channel(color.a())
    )
}

fn summary_of(err: &gelv_token::TokenError) -> Value {
    json!({
        "stage": match err.stage() { Stage::Mount => "mount", Stage::Read => "read", Stage::Merge => "merge", Stage::Prepare => "prepare", Stage::Use => "use" },
        "message": err.message(),
        "key": err.key(),
        "expected_type": err.expected_type(),
        "raw_summary": err.raw_summary(),
    })
}

/// 运行全部冒烟，写 `evidence/arena/analysis/tokens.json`。
pub fn run() -> anyhow::Result<Value> {
    let mut checks: Vec<Value> = Vec::new();
    let mut check = |name: &str, pass: bool, detail: Value| {
        checks.push(json!({ "name": name, "pass": pass, "detail": detail }));
    };

    // ---- 1) CSS / JSON / TOML 三种源读同样的标量 ----
    let css_src = SourceToken::css_inline(
        "css",
        "inline-css",
        r##":root {
            --color-bg-canvas: #f2f0eb;
            --space-3: 8dp;
            --radius-4: 8dp;
            --motion-duration-fast: 90ms;
            --opacity-4: 0.5;
            --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
        }"##,
    );
    let json_src = SourceToken::json_inline(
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
    let toml_src = SourceToken::toml_inline(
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
    let prepare_scalars = |source: SourceToken, label: &str| -> Value {
        let snapshot = TokenStore::new()
            .mount(source)
            .require(BG_CANVAS)
            .require(SPACE_3)
            .require(RADIUS_4)
            .require(DURATION_FAST)
            .require(OPACITY_4)
            .require(FONT_UI)
            .prepare()
            .unwrap_or_else(|err| panic!("{label} 源 prepare 失败: {err}"));
        json!({
            "source_kind": label,
            "color_bg_canvas": hex_of(snapshot.get(BG_CANVAS)),
            "space_3_dp": snapshot.get(SPACE_3).dp(),
            "radius_4_dp": snapshot.get(RADIUS_4).dp(),
            "duration_fast_ms": snapshot.get(DURATION_FAST).ms(),
            "opacity_4": snapshot.get(OPACITY_4).get(),
            "font_ui": snapshot.get(FONT_UI).families().iter().map(|f| f.name().to_string()).collect::<Vec<_>>(),
        })
    };
    let css_values = prepare_scalars(css_src, "css");
    let json_values = prepare_scalars(json_src, "json");
    let toml_values = prepare_scalars(toml_src, "toml");
    let same_values = |a: &Value, b: &Value| {
        a["color_bg_canvas"] == b["color_bg_canvas"]
            && a["space_3_dp"] == b["space_3_dp"]
            && a["radius_4_dp"] == b["radius_4_dp"]
            && a["duration_fast_ms"] == b["duration_fast_ms"]
            && a["opacity_4"] == b["opacity_4"]
            && a["font_ui"] == b["font_ui"]
    };
    check(
        "css_json_toml_same_scalars",
        same_values(&css_values, &json_values) && same_values(&css_values, &toml_values),
        json!({ "css": css_values, "json": json_values, "toml": toml_values }),
    );

    // ---- 2) 四份真实配色 + base.css + 字体夹具完整 prepare ----
    let mut profiles = Vec::new();
    let mut all_profiles_ok = true;
    for profile in Profile::ALL {
        match ArenaTheme::load(profile, 1.0, None) {
            Ok(theme) => {
                let raised = theme.snapshot().get(ELEVATION_RAISED);
                let body = theme.snapshot().get(TYPE_BODY);
                let code = theme.snapshot().get(TYPE_CODE);
                let font_ui = theme.snapshot().get(FONT_UI);
                let font_mono = theme.snapshot().get(FONT_MONO);
                let font_emoji = theme.snapshot().get(FONT_EMOJI);
                let ui_families: Vec<String> = font_ui
                    .families()
                    .iter()
                    .map(|f| f.name().to_string())
                    .collect();
                let emoji_families: Vec<String> = font_emoji
                    .families()
                    .iter()
                    .map(|f| f.name().to_string())
                    .collect();
                let type_refs_resolve = body.font_family == font_ui
                    && code.font_family == font_mono
                    && theme.snapshot().get(TYPE_HEADING).font_family == font_ui
                    && theme.snapshot().get(TYPE_TITLE).font_family == font_ui
                    && theme.snapshot().get(TYPE_BODYSTRONG).font_family == font_ui
                    && theme.snapshot().get(TYPE_LABEL).font_family == font_ui
                    && theme.snapshot().get(TYPE_CAPTION).font_family == font_ui;
                let easing = theme.snapshot().get(EASING_STANDARD);
                let easing_curve = [easing.x1(), easing.y1(), easing.x2(), easing.y2()];
                let mut entry = json!({
                    "easing_standard_cubic_bezier": easing_curve,
                    "font_ui": ui_families,
                    "font_mono": font_mono.families().iter().map(|f| f.name().to_string()).collect::<Vec<_>>(),
                    "font_emoji_first": emoji_families.first().cloned(),
                    "type_refs_resolve_to_font_roles": type_refs_resolve,
                    "profile": profile.key(),
                    "canvas": hex_of(theme.raw_color(BG_CANVAS)),
                    "surface": hex_of(theme.raw_color(BG_SURFACE)),
                    "accent": hex_of(theme.raw_color(ACCENT_DEFAULT)),
                    "text_primary": hex_of(theme.raw_color(TEXT_PRIMARY)),
                    "space_5_dp": theme.length_dp(SPACE_5),
                    "radius_4_dp": theme.length_dp(RADIUS_4),
                    "font_ui_first": ui_families.first().cloned(),
                    "type_body_size_dp": body.font_size.dp(),
                    "type_body_line_height_dp": body.line_height.dp(),
                    "elevation_raised_shadows": raised.shadow.len(),
                    "elevation_raised_surface_matches": raised.surface == theme.raw_color(BG_RAISED),
                    "elevation_raised_border_matches": raised.border == Some(theme.raw_color(BORDER_SUBTLE)),
                    "elevation_raised_contact_matches": raised.shadow.first().is_some_and(|l| l.color == theme.raw_color(SHADOW_CONTACT)),
                });
                // 引用型颜色角色应解析到同一值：text.onaccent → accent.onaccent；text.inverse → bg.surface；focus.ringoffset → bg.surface。
                let onaccent = theme.raw_color(TEXT_ONACCENT) == theme.raw_color(ACCENT_ONACCENT);
                let inverse = theme.raw_color(TEXT_INVERSE) == theme.raw_color(BG_SURFACE);
                let ringoffset = theme.raw_color(FOCUS_RINGOFFSET) == theme.raw_color(BG_SURFACE);
                entry["references_resolve"] =
                    json!({ "onaccent": onaccent, "inverse": inverse, "ringoffset": ringoffset });
                let ok = type_refs_resolve
                    && ui_families.first().map(String::as_str) == Some("Inter")
                    && ui_families.iter().any(|f| f == "Noto Sans SC")
                    && ui_families.last().map(String::as_str) == Some("sans-serif")
                    && emoji_families.first().map(String::as_str) == Some("Noto Color Emoji")
                    && raised.shadow.len() >= 2
                    && raised.surface == theme.raw_color(BG_RAISED)
                    && raised.border == Some(theme.raw_color(BORDER_SUBTLE))
                    && raised
                        .shadow
                        .first()
                        .is_some_and(|l| l.color == theme.raw_color(SHADOW_CONTACT))
                    && onaccent
                    && inverse
                    && ringoffset
                    && body.font_size.dp() == 14.0
                    && easing_curve == [0.2, 0.0, 0.0, 1.0];
                all_profiles_ok &= ok;
                entry["ok"] = json!(ok);
                profiles.push(entry);
            }
            Err(error) => {
                all_profiles_ok = false;
                profiles.push(
                    json!({ "profile": profile.key(), "ok": false, "error": error.to_string() }),
                );
            }
        }
    }
    check(
        "four_profiles_prepare_with_real_font_roles",
        all_profiles_ok,
        json!(profiles),
    );

    // ---- 3) 覆盖顺序：后挂载的源覆盖先挂载的源 ----
    let themes = themes_dir();
    let base_src = SourceToken::css_file("base", themes.join("base.css"));
    let light_src = SourceToken::css_file("light", themes.join("light.css"));
    let override_src =
        SourceToken::css_inline("override", "arena-override", PROPAGATION_OVERRIDE_CSS);
    let prepare_trio = |sources: Vec<SourceToken>| -> Value {
        let mut store = TokenStore::new();
        for source in sources {
            store = store.mount(source);
        }
        let snapshot = store
            .require(ACCENT_DEFAULT)
            .require(SPACE_5)
            .require(RADIUS_4)
            .prepare()
            .expect("覆盖顺序快照应能 prepare");
        json!({
            "accent": hex_of(snapshot.get(ACCENT_DEFAULT)),
            "space_5_dp": snapshot.get(SPACE_5).dp(),
            "radius_4_dp": snapshot.get(RADIUS_4).dp(),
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
        "mount_order_later_overrides_earlier",
        override_last["accent"] == "#b45309ff"
            && override_last["space_5_dp"] == 20.0
            && override_last["radius_4_dp"] == 16.0
            && override_first["accent"] == normal["accent"]
            && override_first["space_5_dp"] == normal["space_5_dp"]
            && override_first["radius_4_dp"] == normal["radius_4_dp"],
        json!({ "normal": normal, "override_last": override_last, "override_first_then_light": override_first }),
    );

    // ---- 4) prepare 拒绝缺失/错误类型 ----
    const MISSING: Token<Color> = Token::new("color.does.not.exist");
    let missing_err = TokenStore::new()
        .mount(base_src.clone())
        .mount(light_src.clone())
        .require(MISSING)
        .prepare()
        .err()
        .map(|e| summary_of(&e));
    check(
        "prepare_rejects_missing_token",
        missing_err.as_ref().is_some_and(|e| {
            e["stage"] == "prepare"
                && e["message"] == "required token is missing"
                && e["key"] == "color.does.not.exist"
        }),
        json!(missing_err),
    );

    // 缺引用目标：内联 CSS 里的 type.body 引用未定义的 font.ui。
    let dangling_ref = SourceToken::css_inline(
        "dangling",
        "dangling-ref",
        r#":root { --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }"#,
    );
    let missing_ref_err = TokenStore::new()
        .mount(dangling_ref)
        .require(TYPE_BODY)
        .prepare()
        .err()
        .map(|e| summary_of(&e));
    check(
        "prepare_rejects_missing_reference_target",
        missing_ref_err.as_ref().is_some_and(|e| {
            e["stage"] == "merge"
                && e["key"] == "type.body"
                && e["message"].as_str().is_some_and(|m| m.contains("font.ui"))
        }),
        json!(missing_ref_err),
    );

    // 类型不符：把颜色 key 当 Length 请求。
    const CANVAS_AS_LENGTH: Token<Length> = Token::new("color.bg.canvas");
    let wrong_type_err = TokenStore::new()
        .mount(base_src.clone())
        .mount(light_src.clone())
        .require(CANVAS_AS_LENGTH)
        .prepare()
        .err()
        .map(|e| summary_of(&e));
    check(
        "prepare_rejects_wrong_type",
        wrong_type_err.as_ref().is_some_and(|e| {
            e["stage"] == "prepare"
                && e["key"] == "color.bg.canvas"
                && e["expected_type"] == "Length"
        }),
        json!(wrong_type_err),
    );

    // JSON 类型错误：颜色写成了数字。
    let bad_json = SourceToken::json_inline(
        "bad-json",
        "bad-json",
        r#"{ "color": { "bg": { "canvas": 42 } } }"#,
    );
    let bad_json_err = TokenStore::new()
        .mount(bad_json)
        .require(BG_CANVAS)
        .prepare()
        .err()
        .map(|e| summary_of(&e));
    check(
        "json_source_rejects_wrong_type",
        bad_json_err
            .as_ref()
            .is_some_and(|e| e["stage"] == "prepare" && e["key"] == "color.bg.canvas"),
        json!(bad_json_err),
    );

    // ---- 5) 传播：override 改了哪些快照 token ----
    let base_theme = ArenaTheme::load(Profile::Light, 1.0, None)?;
    let overridden = ArenaTheme::load(Profile::Light, 1.0, Some(PROPAGATION_OVERRIDE_CSS))?;
    let color_tokens: [(&str, Token<Color>); 39] = [
        ("color.bg.canvas", BG_CANVAS),
        ("color.bg.surface", BG_SURFACE),
        ("color.bg.subtle", BG_SUBTLE),
        ("color.bg.raised", BG_RAISED),
        ("color.bg.overlay", BG_OVERLAY),
        ("color.bg.modal", BG_MODAL),
        ("color.bg.scrim", BG_SCRIM),
        ("color.bg.disabled", BG_DISABLED),
        ("color.text.primary", TEXT_PRIMARY),
        ("color.text.secondary", TEXT_SECONDARY),
        ("color.text.muted", TEXT_MUTED),
        ("color.text.disabled", TEXT_DISABLED),
        ("color.text.inverse", TEXT_INVERSE),
        ("color.text.onaccent", TEXT_ONACCENT),
        ("color.text.danger", TEXT_DANGER),
        ("color.border.subtle", BORDER_SUBTLE),
        ("color.border.default", BORDER_DEFAULT),
        ("color.border.strong", BORDER_STRONG),
        ("color.focus.ring", FOCUS_RING),
        ("color.focus.ringoffset", FOCUS_RINGOFFSET),
        ("color.accent.default", ACCENT_DEFAULT),
        ("color.accent.hover", ACCENT_HOVER),
        ("color.accent.pressed", ACCENT_PRESSED),
        ("color.accent.onaccent", ACCENT_ONACCENT),
        ("color.danger.default", DANGER_DEFAULT),
        ("color.danger.hover", DANGER_HOVER),
        ("color.danger.pressed", DANGER_PRESSED),
        ("color.danger.on", DANGER_ON),
        ("color.warning.default", WARNING_DEFAULT),
        ("color.success.default", SUCCESS_DEFAULT),
        ("color.info.default", INFO_DEFAULT),
        ("color.selection.background", SELECTION_BACKGROUND),
        ("color.selection.text", SELECTION_TEXT),
        ("color.state.hover", STATE_HOVER),
        ("color.state.pressed", STATE_PRESSED),
        ("color.state.selected", STATE_SELECTED),
        ("color.state.disabled", STATE_DISABLED),
        ("color.shadow.contact", SHADOW_CONTACT),
        ("color.shadow.ambient", SHADOW_AMBIENT),
    ];
    let mut changed_colors = Vec::new();
    for (name, token) in color_tokens {
        if base_theme.raw_color(token) != overridden.raw_color(token) {
            changed_colors.push(name);
        }
    }
    let length_tokens: [(&str, Token<Length>); 28] = [
        ("space.0", SPACE_0),
        ("space.1", SPACE_1),
        ("space.2", SPACE_2),
        ("space.3", SPACE_3),
        ("space.4", SPACE_4),
        ("space.5", SPACE_5),
        ("space.6", SPACE_6),
        ("space.7", SPACE_7),
        ("space.8", SPACE_8),
        ("space.9", SPACE_9),
        ("space.10", SPACE_10),
        ("size.control.sm", CONTROL_SM),
        ("size.control.md", CONTROL_MD),
        ("size.control.lg", CONTROL_LG),
        ("size.icon.sm", ICON_SM),
        ("size.icon.md", ICON_MD),
        ("size.icon.lg", ICON_LG),
        ("size.hit.min", HIT_MIN),
        ("radius.1", RADIUS_1),
        ("radius.2", RADIUS_2),
        ("radius.3", RADIUS_3),
        ("radius.4", RADIUS_4),
        ("radius.5", RADIUS_5),
        ("radius.6", RADIUS_6),
        ("radius.full", RADIUS_FULL),
        ("border.1", BORDER_1),
        ("border.2", BORDER_2),
        ("border.3", BORDER_3),
    ];
    let mut changed_lengths = Vec::new();
    for (name, token) in length_tokens {
        if base_theme.length_dp(token) != overridden.length_dp(token) {
            changed_lengths.push(name);
        }
    }
    // 派生引用：color.text.onaccent 引用 accent.onaccent（未被 override），不应跟着 accent.default 变。
    let derived_followed =
        overridden.raw_color(TEXT_ONACCENT) != base_theme.raw_color(TEXT_ONACCENT);
    let propagation = json!({
        "override_css": PROPAGATION_OVERRIDE_CSS,
        "changed_color_tokens": changed_colors,
        "changed_length_tokens": changed_lengths,
        "derived_text_onaccent_followed": derived_followed,
        "expected_changed": ["color.accent.default", "color.accent.hover", "space.5", "radius.4"],
    });
    check(
        "override_changes_exactly_expected_tokens",
        changed_colors == vec!["color.accent.default", "color.accent.hover"]
            && changed_lengths == vec!["space.5", "radius.4"]
            && !derived_followed,
        propagation.clone(),
    );

    // 四个 profile 之间颜色 token 全部不同（角色一一对应、值按 profile 变化）。
    let light = ArenaTheme::load(Profile::Light, 1.0, None)?;
    let dark = ArenaTheme::load(Profile::Dark, 1.0, None)?;
    let mut differing = 0usize;
    let mut total = 0usize;
    for (_, token) in color_tokens {
        total += 1;
        if light.raw_color(token) != dark.raw_color(token) {
            differing += 1;
        }
    }
    check(
        "light_and_dark_differ_in_all_color_tokens",
        differing == total,
        json!({ "differing": differing, "total": total }),
    );

    let all_pass = checks.iter().all(|c| c["pass"].as_bool().unwrap_or(false));
    let report = json!({
        "all_pass": all_pass,
        "checks": checks,
        "profiles": profiles,
    });
    let path = write_arena_json("tokens.json", &report);
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    println!("wrote {}", path.display());
    Ok(report)
}
