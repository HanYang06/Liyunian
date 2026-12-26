//! 集成测试共用夹具：一份满足全部文档门槛的合成主题，可按 JSON 或 TOML 源构造。
//!
//! 复合角色（`font.*`、`type.*`、`elevation.*`）使用 M1.5 冻结的真实原始形状：`font.*` 是字体族名列表，
//! `type.*` 是 `text-style(...)` 的 `$type` 映射，`elevation.*` 是含 `shadow-layer` 列表与 surface/border
//! 引用的 `elevation(...)` 映射。排版与抬升的取值对齐 `themes/base.css`。
#![allow(dead_code)]

use std::collections::BTreeMap;

use gelv_theme::{ThemeBundle, ThemeProfile, ThemeSource};
use serde_json::{Map, Value, json};

/// 扁平的 token 表：key -> 原始 JSON 值。
pub(crate) type Tokens = BTreeMap<String, Value>;

/// 满足全部对比度门槛（含高对比档）的合成配色，42 个 `color.*` 角色。
pub(crate) fn strong_palette() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        // 背景与表面
        ("color.bg.canvas", "#f4f4f6"),
        ("color.bg.surface", "#ffffff"),
        ("color.bg.subtle", "#efeff2"),
        ("color.bg.raised", "#ffffff"),
        ("color.bg.overlay", "#ffffff"),
        ("color.bg.modal", "#ffffff"),
        ("color.bg.scrim", "#00000066"),
        ("color.bg.disabled", "#e4e4e8"),
        // 文字
        ("color.text.primary", "#000000"),
        ("color.text.secondary", "#222222"),
        ("color.text.muted", "#2b2b2b"),
        ("color.text.disabled", "#a0a0a0"),
        ("color.text.inverse", "#ffffff"),
        ("color.text.onaccent", "#ffffff"),
        ("color.text.danger", "#6b110c"),
        // 边框
        ("color.border.subtle", "#4a4a4a"),
        ("color.border.default", "#404040"),
        ("color.border.strong", "#1f1f1f"),
        // 焦点
        ("color.focus.ring", "#002f6c"),
        ("color.focus.ringoffset", "#ffffff"),
        // 强调
        ("color.accent.default", "#00306f"),
        ("color.accent.hover", "#00234f"),
        ("color.accent.pressed", "#001838"),
        ("color.accent.onaccent", "#ffffff"),
        // 危险
        ("color.danger.default", "#6b110c"),
        ("color.danger.hover", "#530d09"),
        ("color.danger.pressed", "#3b0906"),
        ("color.danger.on", "#ffffff"),
        // 警告、成功、信息
        ("color.warning.default", "#5e3c00"),
        ("color.warning.on", "#ffffff"),
        ("color.success.default", "#0d4529"),
        ("color.success.on", "#ffffff"),
        ("color.info.default", "#0a4378"),
        ("color.info.on", "#ffffff"),
        // 文本选区
        ("color.selection.background", "#002f6c"),
        ("color.selection.text", "#ffffff"),
        // 状态层（半透明覆盖色）
        ("color.state.hover", "#0000000f"),
        ("color.state.pressed", "#00000014"),
        ("color.state.selected", "#00306f14"),
        ("color.state.disabled", "#0000000d"),
        // 阴影
        ("color.shadow.contact", "#00000026"),
        ("color.shadow.ambient", "#00000014"),
    ])
}

/// 在强配色上覆盖若干角色，返回新配色表。
pub(crate) fn palette_with(
    overrides: &[(&'static str, &'static str)],
) -> BTreeMap<&'static str, &'static str> {
    let mut palette = strong_palette();
    for (key, value) in overrides {
        palette.insert(*key, *value);
    }
    palette
}

/// 从配色表生成 42 个 `color.*` 的扁平 token 表。
pub(crate) fn color_tokens(palette: &BTreeMap<&'static str, &'static str>) -> Tokens {
    palette
        .iter()
        .map(|(key, value)| ((*key).to_owned(), json!(value)))
        .collect()
}

/// 一个排版角色的复合原始值：`text-style` 类型标签、对 `font.*` 角色的引用与三个长度/字重字段。
pub(crate) fn text_style(
    font_family: &str,
    font_size: &str,
    font_weight: u32,
    line_height: &str,
) -> Value {
    json!({
        "$type": "text-style",
        "font_family": { "$ref": font_family },
        "font_size": font_size,
        "font_weight": font_weight,
        "line_height": line_height,
        "tracking": "0dp"
    })
}

/// 一个抬升角色的复合原始值：`elevation` 类型标签、阴影层列表与 surface/border 角色引用。
///
/// `shadow_layers` 每项是 `(offset_x, offset_y, blur, spread, color_role)`；`border` 为 `None` 时省略字段。
pub(crate) fn elevation_value(
    surface: &str,
    border: Option<&str>,
    shadow_layers: &[(&str, &str, &str, &str, &str)],
) -> Value {
    let shadow: Vec<Value> = shadow_layers
        .iter()
        .map(|(offset_x, offset_y, blur, spread, color)| {
            json!({
                "$type": "shadow-layer",
                "offset_x": offset_x,
                "offset_y": offset_y,
                "blur": blur,
                "spread": spread,
                "color": { "$ref": color }
            })
        })
        .collect();
    let mut fields = Map::new();
    fields.insert("$type".to_owned(), json!("elevation"));
    fields.insert("shadow".to_owned(), Value::Array(shadow));
    fields.insert("surface".to_owned(), json!({ "$ref": surface }));
    if let Some(border) = border {
        fields.insert("border".to_owned(), json!({ "$ref": border }));
    }
    Value::Object(fields)
}

/// 共享 base 源里全部非配色角色（度量、动效、层级、断点、字体、排版、抬升）。
#[allow(clippy::too_many_lines)]
pub(crate) fn base_tokens() -> Tokens {
    let mut tokens = Tokens::new();
    // 间距刻度（theme-metrics §5.1）。
    for (key, value) in [
        ("space.0", "0dp"),
        ("space.1", "2dp"),
        ("space.2", "4dp"),
        ("space.3", "8dp"),
        ("space.4", "12dp"),
        ("space.5", "16dp"),
        ("space.6", "24dp"),
        ("space.7", "32dp"),
        ("space.8", "48dp"),
        ("space.9", "64dp"),
        ("space.10", "96dp"),
        // 控件、图标、命中区尺寸（§5.2）。
        ("size.control.sm", "28dp"),
        ("size.control.md", "32dp"),
        ("size.control.lg", "40dp"),
        ("size.icon.sm", "16dp"),
        ("size.icon.md", "20dp"),
        ("size.icon.lg", "24dp"),
        ("size.hit.min", "24dp"),
        // 圆角（§5.3）。
        ("radius.1", "2dp"),
        ("radius.2", "4dp"),
        ("radius.3", "6dp"),
        ("radius.4", "8dp"),
        ("radius.5", "12dp"),
        ("radius.6", "16dp"),
        ("radius.full", "999dp"),
        // 线宽（§5.4，不含 hairline）。
        ("border.1", "1dp"),
        ("border.2", "2dp"),
        ("border.3", "3dp"),
        // 布局断点（layout-responsive §8.2）。
        ("layout.breakpoint.compact", "640dp"),
        ("layout.breakpoint.expanded", "1024dp"),
        // 动效时长与缓动（motion §2）。
        ("motion.duration.instant", "0ms"),
        ("motion.duration.fast", "90ms"),
        ("motion.duration.normal", "150ms"),
        ("motion.duration.slow", "240ms"),
        ("motion.duration.deliberate", "320ms"),
        ("motion.easing.standard", "cubic-bezier(0.2, 0.0, 0.0, 1.0)"),
        ("motion.easing.enter", "cubic-bezier(0.0, 0.0, 0.2, 1.0)"),
        ("motion.easing.exit", "cubic-bezier(0.4, 0.0, 1.0, 1.0)"),
        ("motion.easing.linear", "cubic-bezier(0.0, 0.0, 1.0, 1.0)"),
    ] {
        tokens.insert(key.to_owned(), json!(value));
    }
    // 命名透明度（§5.5）。
    for (key, value) in [
        ("opacity.0", 0.0),
        ("opacity.1", 0.08),
        ("opacity.2", 0.16),
        ("opacity.3", 0.32),
        ("opacity.4", 0.5),
        ("opacity.5", 0.72),
        ("opacity.6", 1.0),
        // 浮层层级（overlays §3.1）。
        ("layer.base", 0.0),
        ("layer.popover", 100.0),
        ("layer.modal", 200.0),
        ("layer.toast", 300.0),
    ] {
        tokens.insert(key.to_owned(), json!(value));
    }
    // 字体角色：有序回退链（FontStack：字符串列表，顺序即回退顺序）。
    tokens.insert(
        "font.ui".to_owned(),
        json!(["Inter", "Noto Sans SC", "sans-serif"]),
    );
    tokens.insert(
        "font.mono".to_owned(),
        json!(["JetBrains Mono", "Noto Sans SC", "monospace"]),
    );
    tokens.insert(
        "font.emoji".to_owned(),
        json!(["Noto Color Emoji", "Segoe UI Emoji"]),
    );
    // 排版角色（typography §3）。
    for (key, value) in [
        ("type.heading", text_style("font.ui", "22dp", 600, "32dp")),
        ("type.title", text_style("font.ui", "16dp", 600, "24dp")),
        ("type.body", text_style("font.ui", "14dp", 400, "22dp")),
        (
            "type.bodystrong",
            text_style("font.ui", "14dp", 600, "22dp"),
        ),
        ("type.label", text_style("font.ui", "13dp", 500, "18dp")),
        ("type.caption", text_style("font.ui", "12dp", 400, "18dp")),
        ("type.code", text_style("font.mono", "13dp", 400, "20dp")),
    ] {
        tokens.insert(key.to_owned(), value);
    }
    // 抬升角色（elevation §2、§3）：与 themes/base.css 的真实配方同形。
    tokens.insert(
        "elevation.flat".to_owned(),
        elevation_value("color.bg.canvas", None, &[]),
    );
    tokens.insert(
        "elevation.raised".to_owned(),
        elevation_value(
            "color.bg.raised",
            Some("color.border.subtle"),
            &[
                ("0dp", "1dp", "2dp", "0dp", "color.shadow.contact"),
                ("0dp", "4dp", "12dp", "-2dp", "color.shadow.ambient"),
            ],
        ),
    );
    tokens.insert(
        "elevation.overlay".to_owned(),
        elevation_value(
            "color.bg.overlay",
            Some("color.border.subtle"),
            &[
                ("0dp", "2dp", "4dp", "0dp", "color.shadow.contact"),
                ("0dp", "8dp", "24dp", "-4dp", "color.shadow.ambient"),
            ],
        ),
    );
    tokens.insert(
        "elevation.modal".to_owned(),
        elevation_value(
            "color.bg.modal",
            Some("color.border.subtle"),
            &[
                ("0dp", "4dp", "8dp", "0dp", "color.shadow.contact"),
                ("0dp", "16dp", "48dp", "-8dp", "color.shadow.ambient"),
            ],
        ),
    );
    tokens
}

/// 把点分 key 的扁平表嵌成嵌套 JSON 对象，JSON/TOML 适配器展平后得到同一张扁平表。
pub(crate) fn nest(tokens: &Tokens) -> Value {
    let mut root = Map::new();
    for (key, value) in tokens {
        let mut current = &mut root;
        let segments: Vec<&str> = key.split('.').collect();
        for (index, segment) in segments.iter().enumerate() {
            if index + 1 == segments.len() {
                current.insert((*segment).to_owned(), value.clone());
            } else {
                let child = current
                    .entry((*segment).to_owned())
                    .or_insert_with(|| Value::Object(Map::new()));
                current = child
                    .as_object_mut()
                    .expect("fixture path prefix must be an object");
            }
        }
    }
    Value::Object(root)
}

/// 用内嵌 JSON 源承载一张扁平 token 表。
pub(crate) fn json_source(id: &str, tokens: &Tokens) -> ThemeSource {
    ThemeSource::json_inline(id, format!("{id}.json"), nest(tokens).to_string())
}

/// 用内嵌 TOML 源承载同一张扁平 token 表，用于验证 JSON/TOML 适配器输出一致。
pub(crate) fn toml_source(id: &str, tokens: &Tokens) -> ThemeSource {
    let text = toml::to_string(&nest(tokens)).expect("fixture tokens must serialize to TOML");
    ThemeSource::toml_inline(id, format!("{id}.toml"), text)
}

/// 用共享 base 与四个 profile 的配色函数组装主题输入。
pub(crate) fn bundle_from(profile_tokens: impl Fn(ThemeProfile) -> Tokens) -> ThemeBundle {
    ThemeProfile::ALL.into_iter().fold(
        ThemeBundle::new(json_source("base", &base_tokens())),
        |bundle, profile| {
            let tokens = profile_tokens(profile);
            bundle.with_profile(profile, json_source(profile.name(), &tokens))
        },
    )
}

/// 四个 profile 都使用强配色的完整主题输入。
pub(crate) fn complete_bundle() -> ThemeBundle {
    bundle_from(|_| color_tokens(&strong_palette()))
}

/// 用给定 base 原始 token 表与四个强配色 profile 组装主题输入；用于改写共享角色的测试。
pub(crate) fn bundle_with_base_tokens(base: &Tokens) -> ThemeBundle {
    let palette = strong_palette();
    ThemeProfile::ALL.into_iter().fold(
        ThemeBundle::new(json_source("base", base)),
        |bundle, profile| {
            bundle.with_profile(
                profile,
                json_source(profile.name(), &color_tokens(&palette)),
            )
        },
    )
}
/// 四个 profile 都使用同一组配色覆盖的完整主题输入。
pub(crate) fn bundle_with_color_overrides(
    overrides: &[(&'static str, &'static str)],
) -> ThemeBundle {
    let palette = palette_with(overrides);
    bundle_from(|_| color_tokens(&palette))
}

/// 断言两个浮点数在 1e-9 内相等（避免 clippy 的 `float_cmp`）。
pub(crate) fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}
