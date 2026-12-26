//! M1.5 独立验收（真实 `themes/base.css`、缓存与快照替换、需求集合与诊断显示顺序）。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gelv_token::{
    AdapterError, Color, CssAdapter, DemandSet, Elevation, FontStack, KvAdapter, KvBatch, KvEntry,
    Length, Number, RawValue, SourceLocation, SourceToken, Stage, TextStyle, Token, TokenError,
    TokenStore, TokenValue, TokenValueError,
};

const TYPE_HEADING: Token<TextStyle> = Token::new("type.heading");
const TYPE_TITLE: Token<TextStyle> = Token::new("type.title");
const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const TYPE_BODYSTRONG: Token<TextStyle> = Token::new("type.bodystrong");
const TYPE_LABEL: Token<TextStyle> = Token::new("type.label");
const TYPE_CAPTION: Token<TextStyle> = Token::new("type.caption");
const TYPE_CODE: Token<TextStyle> = Token::new("type.code");
const ELEVATION_FLAT: Token<Elevation> = Token::new("elevation.flat");
const ELEVATION_RAISED: Token<Elevation> = Token::new("elevation.raised");
const ELEVATION_OVERLAY: Token<Elevation> = Token::new("elevation.overlay");
const ELEVATION_MODAL: Token<Elevation> = Token::new("elevation.modal");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const FONT_MONO: Token<FontStack> = Token::new("font.mono");
const COLOR_BG_CANVAS: Token<Color> = Token::new("color.bg.canvas");
const COLOR_BG_RAISED: Token<Color> = Token::new("color.bg.raised");
const COLOR_BG_OVERLAY: Token<Color> = Token::new("color.bg.overlay");
const COLOR_BG_MODAL: Token<Color> = Token::new("color.bg.modal");
const COLOR_BORDER_SUBTLE: Token<Color> = Token::new("color.border.subtle");
const COLOR_SHADOW_CONTACT: Token<Color> = Token::new("color.shadow.contact");
const COLOR_SHADOW_AMBIENT: Token<Color> = Token::new("color.shadow.ambient");
const SPACE_3: Token<Length> = Token::new("space.3");

/// 一层阴影的几何（offset_x、offset_y、blur、spread）。
type LayerGeometry = (f64, f64, f64, f64);
/// 真实主题里一个 elevation 等级的期望：token、surface key、key 名与两层几何。
type ElevationExpectation = (
    Token<Elevation>,
    &'static str,
    &'static str,
    [LayerGeometry; 2],
);

/// 仓库根下 `themes/<name>` 的路径。
fn theme_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("themes")
        .join(name)
}

/// 内嵌 CSS 源。
fn css(content: &str) -> SourceToken {
    SourceToken::css_inline("css", "css", content)
}

/// 内嵌 JSON 源。
fn json(content: &str) -> SourceToken {
    SourceToken::json_inline("json", "json", content)
}

/// 断言诊断的阶段、key、字段路径、期望类型与原始值摘要。
fn assert_shape(
    error: &TokenError,
    stage: Stage,
    key: &str,
    path: Option<&str>,
    expected: &str,
    raw: &str,
) {
    assert_eq!(error.stage(), stage, "{error}");
    assert_eq!(error.key(), Some(key), "{error}");
    assert_eq!(error.field_path(), path, "{error}");
    assert_eq!(error.expected_type(), Some(expected), "{error}");
    assert_eq!(error.raw_summary(), Some(raw), "{error}");
}

/// 当前 `themes/` 是否已经落盘字体角色；M2 字体任务之后该条件为真，依赖断言随之跳过。
fn themes_declare_fonts() -> bool {
    let base = std::fs::read_to_string(theme_path("base.css")).expect("base.css must be readable");
    let light =
        std::fs::read_to_string(theme_path("light.css")).expect("light.css must be readable");
    base.contains("--font-ui:") || light.contains("--font-ui:")
}

/// 真实 base.css 的 CSS 词法结果：type.* 与 elevation.* 是完整 Typed 值，origin 指向声明起点。
#[test]
fn real_base_css_parses_type_and_elevation_as_typed_values() {
    let path = theme_path("base.css");
    assert!(path.exists(), "missing theme file {}", path.display());
    let batch = CssAdapter
        .read(&SourceLocation::file(&path))
        .expect("the real base.css must read");
    let entry = |key: &str| {
        batch
            .entries
            .iter()
            .find(|entry| entry.key == key)
            .unwrap_or_else(|| panic!("missing {key} in base.css"))
    };
    let RawValue::Typed { type_name, fields } = &entry("type.body").value else {
        panic!("type.body must be a typed value");
    };
    assert_eq!(type_name, "text-style");
    assert_eq!(fields.len(), 5);
    assert_eq!(
        fields.get("font_family"),
        Some(&RawValue::Ref("font.ui".to_owned()))
    );
    assert_eq!(
        fields.get("font_size"),
        Some(&RawValue::String("14dp".to_owned()))
    );
    assert_eq!(fields.get("font_weight"), Some(&RawValue::Number(400.0)));
    assert_eq!(
        fields.get("line_height"),
        Some(&RawValue::String("22dp".to_owned()))
    );
    assert_eq!(
        fields.get("tracking"),
        Some(&RawValue::String("0dp".to_owned()))
    );
    let RawValue::Typed { type_name, fields } = &entry("type.code").value else {
        panic!("type.code must be a typed value");
    };
    assert_eq!(type_name, "text-style");
    assert_eq!(
        fields.get("font_family"),
        Some(&RawValue::Ref("font.mono".to_owned()))
    );
    let RawValue::Typed { type_name, fields } = &entry("elevation.raised").value else {
        panic!("elevation.raised must be a typed value");
    };
    assert_eq!(type_name, "elevation");
    assert_eq!(fields.len(), 3);
    assert_eq!(
        fields.get("surface"),
        Some(&RawValue::Ref("color.bg.raised".to_owned()))
    );
    assert_eq!(
        fields.get("border"),
        Some(&RawValue::Ref("color.border.subtle".to_owned()))
    );
    let Some(RawValue::List(layers)) = fields.get("shadow") else {
        panic!("elevation.raised.shadow must be a list");
    };
    assert_eq!(layers.len(), 2);
    assert!(matches!(&layers[0], RawValue::Typed { type_name, .. } if type_name == "shadow-layer"));
    let RawValue::Typed { type_name, fields } = &entry("elevation.flat").value else {
        panic!("elevation.flat must be a typed value");
    };
    assert_eq!(type_name, "elevation");
    assert_eq!(fields.len(), 2);
    assert_eq!(fields.get("shadow"), Some(&RawValue::List(Vec::new())));
    assert!(!fields.contains_key("border"));
    for key in [
        "type.heading",
        "type.title",
        "type.body",
        "type.bodystrong",
        "type.label",
        "type.caption",
        "type.code",
        "elevation.flat",
        "elevation.raised",
        "elevation.overlay",
        "elevation.modal",
    ] {
        let origin = entry(key).origin.as_deref().unwrap_or("");
        assert!(
            origin.starts_with("line ") && origin.contains(", column "),
            "{key}: origin {origin:?}"
        );
    }
}

/// M1.5 完成标准：真实 themes/base.css 的 type.* 与 elevation.* 能通过 prepare。
/// 主题文件已落盘 font.* 时直接用真实字体角色；若还没落盘（M1.5 实现合入时的状态），
/// 用与契约一致的 inline font 夹具补齐，两种状态都验证 type.*/elevation.* 可以 prepare。
#[test]
fn real_themes_prepare_all_type_roles_and_elevations_with_font_fixture() {
    let fonts = if themes_declare_fonts() {
        None
    } else {
        Some(SourceToken::css_inline(
            "fonts",
            "fonts-fixture",
            r##":root {
    --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
    --font-mono: ["JetBrains Mono", "Noto Sans SC", "monospace"];
}"##,
        ))
    };
    let type_roles = [
        (TYPE_HEADING, "type.heading", 22.0, 32.0, 600_u16, FONT_UI),
        (TYPE_TITLE, "type.title", 16.0, 24.0, 600, FONT_UI),
        (TYPE_BODY, "type.body", 14.0, 22.0, 400, FONT_UI),
        (TYPE_BODYSTRONG, "type.bodystrong", 14.0, 22.0, 600, FONT_UI),
        (TYPE_LABEL, "type.label", 13.0, 18.0, 500, FONT_UI),
        (TYPE_CAPTION, "type.caption", 12.0, 18.0, 400, FONT_UI),
        (TYPE_CODE, "type.code", 13.0, 20.0, 400, FONT_MONO),
    ];
    let geometry_of = |elevation: &Elevation| -> Vec<LayerGeometry> {
        elevation
            .shadow
            .iter()
            .map(|layer| {
                (
                    layer.offset_x.dp(),
                    layer.offset_y.dp(),
                    layer.blur.dp(),
                    layer.spread.dp(),
                )
            })
            .collect()
    };
    let mut light_snapshot: Option<(TextStyle, Vec<LayerGeometry>)> = None;
    for profile in ["light.css", "dark.css", "light-high.css", "dark-high.css"] {
        let base_path = theme_path("base.css");
        let profile_path = theme_path(profile);
        assert!(
            profile_path.exists(),
            "missing theme file {}",
            profile_path.display()
        );
        let mut store = TokenStore::new()
            .mount(SourceToken::css_file("base", &base_path))
            .mount(SourceToken::css_file(profile, &profile_path));
        if let Some(fonts) = &fonts {
            store = store.mount(fonts.clone());
        }
        for (token, ..) in type_roles {
            store = store.require(token);
        }
        for token in [
            ELEVATION_FLAT,
            ELEVATION_RAISED,
            ELEVATION_OVERLAY,
            ELEVATION_MODAL,
        ] {
            store = store.require(token);
        }
        for token in [FONT_UI, FONT_MONO] {
            store = store.require(token);
        }
        for token in [
            COLOR_BG_CANVAS,
            COLOR_BG_RAISED,
            COLOR_BG_OVERLAY,
            COLOR_BG_MODAL,
            COLOR_BORDER_SUBTLE,
            COLOR_SHADOW_CONTACT,
            COLOR_SHADOW_AMBIENT,
        ] {
            store = store.require(token);
        }
        let snapshot = store
            .prepare()
            .unwrap_or_else(|error| panic!("{profile} must prepare: {error}"));

        for (token, key, size, line_height, weight, font) in type_roles {
            let style = snapshot.get(token);
            assert_eq!(style.font_size.dp(), size, "{profile} {key}");
            assert_eq!(style.line_height.dp(), line_height, "{profile} {key}");
            assert_eq!(style.font_weight.value(), weight, "{profile} {key}");
            assert_eq!(style.tracking.dp(), 0.0, "{profile} {key}");
            assert_eq!(style.font_family, snapshot.get(font), "{profile} {key}");
        }
        let families = |stack: &FontStack| -> Vec<String> {
            stack
                .families()
                .iter()
                .map(|family| family.name().to_owned())
                .collect()
        };
        // 字体角色来自主题文件（或 M1.5 无字体夹具时的 inline 夹具）：非空且以通用族名收尾。
        let ui_families = families(&snapshot.get(FONT_UI));
        let mono_families = families(&snapshot.get(FONT_MONO));
        assert!(!ui_families.is_empty(), "{profile}");
        assert!(!mono_families.is_empty(), "{profile}");
        assert_eq!(
            ui_families.last().map(String::as_str),
            Some("sans-serif"),
            "{profile}"
        );
        assert_eq!(
            mono_families.last().map(String::as_str),
            Some("monospace"),
            "{profile}"
        );

        // 四个等级：flat 无阴影无边界；raised/overlay/modal 两层且配对 surface/border。
        let flat = snapshot.get(ELEVATION_FLAT);
        assert_eq!(flat.shadow.len(), 0, "{profile}");
        assert_eq!(flat.border, None, "{profile}");
        assert_eq!(flat.surface, snapshot.get(COLOR_BG_CANVAS), "{profile}");
        let expectations: [ElevationExpectation; 3] = [
            (
                ELEVATION_RAISED,
                "color.bg.raised",
                "elevation.raised",
                [(0.0, 1.0, 2.0, 0.0), (0.0, 4.0, 12.0, -2.0)],
            ),
            (
                ELEVATION_OVERLAY,
                "color.bg.overlay",
                "elevation.overlay",
                [(0.0, 2.0, 4.0, 0.0), (0.0, 8.0, 24.0, -4.0)],
            ),
            (
                ELEVATION_MODAL,
                "color.bg.modal",
                "elevation.modal",
                [(0.0, 4.0, 8.0, 0.0), (0.0, 16.0, 48.0, -8.0)],
            ),
        ];
        for (token, surface_key, key, geometry) in expectations {
            let elevation = snapshot.get(token);
            assert_eq!(elevation.shadow.len(), 2, "{profile} {key}");
            for (index, (offset_x, offset_y, blur, spread)) in geometry.into_iter().enumerate() {
                let layer = &elevation.shadow[index];
                assert_eq!(
                    layer.offset_x.dp(),
                    offset_x,
                    "{profile} {key}[{index}].offset_x"
                );
                assert_eq!(
                    layer.offset_y.dp(),
                    offset_y,
                    "{profile} {key}[{index}].offset_y"
                );
                assert_eq!(layer.blur.dp(), blur, "{profile} {key}[{index}].blur");
                assert_eq!(layer.spread.dp(), spread, "{profile} {key}[{index}].spread");
            }
            assert_eq!(
                elevation.shadow[0].color,
                snapshot.get(COLOR_SHADOW_CONTACT),
                "{profile} {key}"
            );
            assert_eq!(
                elevation.shadow[1].color,
                snapshot.get(COLOR_SHADOW_AMBIENT),
                "{profile} {key}"
            );
            let surface = token_for_key(surface_key);
            assert_eq!(elevation.surface, snapshot.get(surface), "{profile} {key}");
            assert_eq!(
                elevation.border,
                Some(snapshot.get(COLOR_BORDER_SUBTLE)),
                "{profile} {key}"
            );
        }
        let geometry = geometry_of(&snapshot.get(ELEVATION_RAISED));
        if let Some((light_body, light_geometry)) = &light_snapshot {
            // 排版与阴影几何跨 profile 不变；颜色由 profile 决定。
            assert_eq!(&snapshot.get(TYPE_BODY), light_body, "{profile}");
            assert_eq!(&geometry, light_geometry, "{profile}");
        } else {
            light_snapshot = Some((snapshot.get(TYPE_BODY), geometry));
        }
    }

    // 当前 themes 尚未落盘 font.*：缺少字体角色时 type.body 在合并阶段失败（surface 里注明 font.ui 缺失）。
    if !themes_declare_fonts() {
        let error = TokenStore::new()
            .mount(SourceToken::css_file("base", theme_path("base.css")))
            .mount(SourceToken::css_file("light", theme_path("light.css")))
            .require(TYPE_BODY)
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Merge);
        assert_eq!(error.key(), Some("type.body"));
        assert_eq!(error.field_path(), Some("font_family"));
        assert!(
            error
                .message()
                .contains("reference target `font.ui` is missing"),
            "{}",
            error.message()
        );
    }

    // elevation.* 不依赖 font.*：只用 base.css 与配色 profile 就能 prepare。
    let snapshot = TokenStore::new()
        .mount(SourceToken::css_file("base", theme_path("base.css")))
        .mount(SourceToken::css_file("light", theme_path("light.css")))
        .require(ELEVATION_RAISED)
        .require(ELEVATION_FLAT)
        .prepare()
        .expect("elevation must not depend on font roles");
    assert_eq!(snapshot.get(ELEVATION_RAISED).shadow.len(), 2);
}

/// 按 key 取颜色句柄（真实主题测试里的 surface 配对）。
fn token_for_key(key: &str) -> Token<Color> {
    match key {
        "color.bg.raised" => COLOR_BG_RAISED,
        "color.bg.overlay" => COLOR_BG_OVERLAY,
        "color.bg.modal" => COLOR_BG_MODAL,
        other => panic!("unexpected surface key {other}"),
    }
}

/// 统计读取次数的测试适配器。
struct ReadingAdapter {
    reads: Arc<AtomicUsize>,
    batch: KvBatch,
}

impl KvAdapter for ReadingAdapter {
    fn read(&self, _location: &SourceLocation) -> Result<KvBatch, AdapterError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.batch.clone())
    }
}

/// 统计转换次数的测试值类型。
static CONVERSIONS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, PartialEq)]
struct Probe(u64);

impl TokenValue for Probe {
    const TYPE_NAME: &'static str = "Probe";

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_raw(
        raw: &RawValue,
        _ctx: &gelv_token::ParseContext<'_>,
    ) -> Result<Self, TokenValueError> {
        CONVERSIONS.fetch_add(1, Ordering::SeqCst);
        match raw {
            RawValue::Number(value) => Ok(Self(*value as u64)),
            other => Err(TokenValueError::new(format!(
                "expected a number, got {}",
                other.summary()
            ))),
        }
    }
}

/// §9.6：预热只读取一次、每个需求只转换一次；之后 get 只读缓存，不再碰源。
#[test]
fn prepare_reads_once_converts_each_demand_and_get_never_touches_sources() {
    let reads = Arc::new(AtomicUsize::new(0));
    CONVERSIONS.store(0, Ordering::SeqCst);
    let value = Token::<Probe>::new("probe.value");
    let alias = Token::<Probe>::new("probe.alias");
    let batch = KvBatch {
        entries: vec![
            KvEntry::new("probe.value", RawValue::Number(7.0)),
            KvEntry::new("probe.alias", RawValue::Ref("probe.value".to_owned())),
        ],
        diagnostics: Vec::new(),
    };
    let source = SourceToken::new(
        "probe",
        SourceLocation::inline("probe", ""),
        Arc::new(ReadingAdapter {
            reads: Arc::clone(&reads),
            batch,
        }),
    );
    let snapshot = TokenStore::new()
        .mount(source)
        .require(value)
        .require(value)
        .require(alias)
        .prepare()
        .expect("probe theme must prepare");
    // 读取一次；probe.value 只转换一次（重复需求去重），别名解析到同一最终值但作为另一需求再转换一次。
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(CONVERSIONS.load(Ordering::SeqCst), 2);
    let shared = snapshot.clone();
    for _ in 0..5 {
        assert_eq!(snapshot.get(value).0, 7);
        assert_eq!(snapshot.get(alias).0, 7);
        assert_eq!(shared.get(value).0, 7);
    }
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(CONVERSIONS.load(Ordering::SeqCst), 2);
}

/// §9.6 / §9.7：文件源预热后删除仍可读取；修改文件后新快照取新值，旧快照不被污染（整快照替换）。
#[test]
fn snapshot_is_independent_of_sources_and_replacement_is_atomic() {
    // 内联源的同内容换主题：旧快照不变。
    let light = TokenStore::new()
        .mount(css(":root { --color-bg-raised: #FFFFFF; --space-3: 8dp; }"))
        .require(COLOR_BG_RAISED)
        .require(SPACE_3)
        .prepare()
        .expect("light theme");
    let dark = TokenStore::new()
        .mount(css(
            ":root { --color-bg-raised: #000000; --space-3: 16dp; }",
        ))
        .require(COLOR_BG_RAISED)
        .require(SPACE_3)
        .prepare()
        .expect("dark theme");
    let light_clone = light.clone();
    assert_eq!(light.get(COLOR_BG_RAISED).r(), 1.0);
    assert_eq!(light.get(SPACE_3).dp(), 8.0);
    assert_eq!(dark.get(COLOR_BG_RAISED).r(), 0.0);
    assert_eq!(dark.get(SPACE_3).dp(), 16.0);
    assert_eq!(light.get(COLOR_BG_RAISED).r(), 1.0);
    assert_eq!(light_clone.get(SPACE_3).dp(), 8.0);

    // 文件源：prepare 后删除文件，快照仍能读取（读取阶段不再碰源）。
    let path = std::env::temp_dir().join(format!(
        "gelv-m15-accept-{}-{}.css",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::write(&path, ":root { --space-3: 8dp; }").expect("write v1");
    let v1 = TokenStore::new()
        .mount(SourceToken::css_file("file", &path))
        .require(SPACE_3)
        .prepare()
        .expect("v1 must prepare");
    std::fs::remove_file(&path).expect("remove source file after prepare");
    assert_eq!(v1.get(SPACE_3).dp(), 8.0);
    std::fs::write(&path, ":root { --space-3: 24dp; }").expect("write v2");
    let v2 = TokenStore::new()
        .mount(SourceToken::css_file("file", &path))
        .require(SPACE_3)
        .prepare()
        .expect("v2 must prepare");
    let _ = std::fs::remove_file(&path);
    assert_eq!(v2.get(SPACE_3).dp(), 24.0);
    assert_eq!(v1.get(SPACE_3).dp(), 8.0);

    // 自定义 SourceToken::css 构造入口同样可用。
    let custom = TokenStore::new()
        .mount(SourceToken::css(
            "lower",
            SourceLocation::inline("lower", ":root { --space-3: 4dp; }"),
        ))
        .require(SPACE_3)
        .prepare()
        .expect("SourceToken::css must work");
    assert_eq!(custom.get(SPACE_3).dp(), 4.0);
}

/// §9.6 / 使用阶段：未预热句柄与类型不符返回 Use 错误；需求集合去重并统一校验。
#[test]
fn demand_set_and_use_errors() {
    let mut demands = DemandSet::new();
    demands.require(COLOR_BG_RAISED);
    demands.require(SPACE_3);
    demands.require(COLOR_BG_RAISED);
    assert_eq!(demands.len(), 3);
    assert!(!demands.is_empty());
    let snapshot = TokenStore::new()
        .mount(css(":root { --color-bg-raised: #0A141E; --space-3: 8dp; }"))
        .with_demands(&demands)
        .prepare()
        .expect("theme must prepare");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
    assert_eq!(
        snapshot.get(COLOR_BG_RAISED).b(),
        f64::from(0x1E_u8) / 255.0
    );

    let not_prepared = snapshot
        .try_get(Token::<Number>::new("opacity.4"))
        .unwrap_err();
    assert_eq!(not_prepared.stage(), Stage::Use);
    assert_eq!(not_prepared.key(), Some("opacity.4"));
    assert_eq!(not_prepared.expected_type(), Some("Number"));

    let wrong_type = snapshot
        .try_get(Token::<Number>::new("space.3"))
        .unwrap_err();
    assert_eq!(wrong_type.stage(), Stage::Use);
    assert_eq!(wrong_type.key(), Some("space.3"));
    assert_eq!(wrong_type.expected_type(), Some("Number"));

    // 任一需求在预热阶段失败，整个主题就不能封存：先成功的需求不能让错误被吞掉。
    let error = TokenStore::new()
        .mount(css(":root { --a: 1dp; --b: 2px; }"))
        .require(Token::<Length>::new("a"))
        .require(Token::<Length>::new("b"))
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "b",
        None,
        "Length",
        "string \"2px\"",
    );
    assert!(error.message().contains("`dp` unit"));
}

/// §7 / §9.16：诊断显示顺序固定为阶段、消息、key、字段路径、期望类型、原始值摘要、源标识、位置。
#[test]
fn error_display_order_matches_section_7() {
    // 带 key、字段路径、期望类型、原始值摘要、源和位置的预热错误。
    let error = TokenStore::new()
        .mount(css(
            ":root {\n  --font-ui: [\"Inter\"];\n  --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp);\n}",
        ))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "[prepare] missing required field `tracking` (key: type.body) (field: tracking) (expected: TextStyle) (raw: text-style with 4 field(s)) (source: css) (at: line 3, column 3)"
    );

    // 带 key、字段路径、期望类型、原始值摘要、源和位置的合并错误。
    let error = TokenStore::new()
        .mount(css(
            ":root {\n  --elevation-raised: elevation(shadow: [], surface: var(--color-missing));\n}",
        ))
        .require(ELEVATION_RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "[merge] reference target `color.missing` is missing (reached from `elevation.raised`) (key: elevation.raised) (field: surface) (expected: Elevation) (raw: elevation with 2 field(s)) (source: css) (at: line 2, column 3)"
    );

    // JSON 适配器没有位置：省略 at，其余顺序不变。
    let error = TokenStore::new()
        .mount(json(r##"{"font":{"ui":["Inter"]},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp"}}}"##))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "[prepare] missing required field `tracking` (key: type.body) (field: tracking) (expected: TextStyle) (raw: text-style with 4 field(s)) (source: json)"
    );

    // 缺失需求只有 key 与期望类型：其余字段跳过。
    let error = TokenStore::new()
        .mount(css(":root {}"))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "[prepare] required token is missing (key: space.3) (expected: Length)"
    );

    // 使用错误只有阶段、消息、key 与期望类型。
    let snapshot = TokenStore::new()
        .mount(css(":root { --color-bg-raised: #FFFFFF; }"))
        .require(COLOR_BG_RAISED)
        .prepare()
        .expect("theme must prepare");
    let error = snapshot.try_get(SPACE_3).unwrap_err();
    assert_eq!(
        error.to_string(),
        "[use] token was not prepared in this theme snapshot (key: space.3) (expected: Length)"
    );

    // 读取错误：消息后先 key（若实现能映射声明名）、再源、再位置；其余字段不出现。
    let error = TokenStore::new()
        .mount(css(":root {\n  --space-3: calc(1dp);\n}"))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read);
    let display = error.to_string();
    let message_end = display.find(" (source: css)").expect("source segment");
    assert!(
        display.starts_with("[read] the CSS function `calc()` is not supported in this dialect"),
        "{display}"
    );
    assert_eq!(
        &display[message_end..],
        " (source: css) (at: line 2, column 14)",
        "{display}"
    );
    if let Some(key_index) = display.find(" (key: space.3)") {
        assert!(key_index < message_end, "{display}");
    }
    assert!(!display.contains("(expected:"));
    assert!(!display.contains("(raw:"));
    assert!(!display.contains("(field:"));
}
