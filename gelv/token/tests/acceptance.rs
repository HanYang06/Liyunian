//! Token 运行时契约的验收覆盖（tokens.md §9）。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gelv_token::{
    AdapterError, Color, DemandSet, Duration, Easing, FontFamily, FontWeight, KvAdapter, KvBatch,
    KvEntry, Length, Number, ParseContext, RawValue, SourceLocation, SourceToken, Stage, Token,
    TokenStore, TokenValue, TokenValueError,
};

const BG: Token<Color> = Token::new("color.bg.canvas");
const ALIAS: Token<Color> = Token::new("color.alias");
const BG_EARLY: Token<Color> = Token::new("color.early");
const REF_MISSING: Token<Color> = Token::new("ref.missing");
const SPACE_3: Token<Length> = Token::new("space.3");
const SPACE_FORWARD: Token<Length> = Token::new("space.forward");
const AB: Token<Length> = Token::new("a.b");
const OPACITY: Token<Number> = Token::new("opacity.5");
const NUM_BACK: Token<Number> = Token::new("num.back");
const NUM_Y: Token<Number> = Token::new("num.y");
const CYCLE_A: Token<Number> = Token::new("cycle.a");
const FAMILY: Token<FontFamily> = Token::new("type.ui.family");
const WEIGHT: Token<FontWeight> = Token::new("type.ui.weight");
const DURATION: Token<Duration> = Token::new("motion.duration.fast");
const EASING: Token<Easing> = Token::new("motion.easing.standard");
const MISSING: Token<Color> = Token::new("color.missing");
const CONFLICT_NUMBER: Token<Number> = Token::new("color.bg.canvas");

/// 用同一份文本内容构造 JSON 源，源标识和显示名都用 `id`。
fn json_source(id: &str, content: &str) -> SourceToken {
    SourceToken::json_inline(id, id, content)
}

/// 用同一份文本内容构造 TOML 源，源标识和显示名都用 `id`。
fn toml_source(id: &str, content: &str) -> SourceToken {
    SourceToken::toml_inline(id, id, content)
}

/// 同一份主题分别用 JSON 和 TOML 表达，得到相同的类型化值。
#[test]
fn json_and_toml_sources_produce_the_same_result() {
    let json = r##"{
        "color": {"bg": {"canvas": "#336699"}, "alias": {"$ref": "color.bg.canvas"}},
        "space": {"3": "8dp", "forward": {"$ref": "space.3"}},
        "opacity": {"5": 0.72},
        "type": {"ui": {"family": "Inter", "weight": 600}},
        "motion": {
            "duration": {"fast": "90ms"},
            "easing": {"standard": "cubic-bezier(0.2, 0.0, 0.0, 1.0)"}
        }
    }"##;
    let toml = r##"
        [color]
        alias = { "$ref" = "color.bg.canvas" }
        [color.bg]
        canvas = "#336699"

        [space]
        "3" = "8dp"
        forward = { "$ref" = "space.3" }

        [opacity]
        5 = 0.72

        [type.ui]
        family = "Inter"
        weight = 600

        [motion.duration]
        fast = "90ms"

        [motion.easing]
        standard = "cubic-bezier(0.2, 0.0, 0.0, 1.0)"
    "##;
    let build = |source: SourceToken| {
        TokenStore::new()
            .mount(source)
            .require(BG)
            .require(ALIAS)
            .require(SPACE_3)
            .require(SPACE_FORWARD)
            .require(OPACITY)
            .require(FAMILY)
            .require(WEIGHT)
            .require(DURATION)
            .require(EASING)
            .prepare()
            .expect("theme must prepare")
    };
    let from_json = build(json_source("json", json));
    let from_toml = build(toml_source("toml", toml));
    assert_eq!(from_json.get(BG), from_toml.get(BG));
    assert_eq!(from_json.get(ALIAS), from_toml.get(ALIAS));
    assert_eq!(from_json.get(SPACE_3).dp(), 8.0);
    assert_eq!(from_toml.get(SPACE_FORWARD).dp(), 8.0);
    assert_eq!(from_json.get(OPACITY).get(), 0.72);
    assert_eq!(from_toml.get(OPACITY).get(), 0.72);
    assert_eq!(from_json.get(FAMILY).name(), "Inter");
    assert_eq!(from_toml.get(WEIGHT).value(), 600);
    assert_eq!(from_json.get(DURATION).ms(), 90.0);
    assert_eq!(from_json.get(EASING), from_toml.get(EASING));
}

/// 嵌套对象展平与直接写点分 key 等价，JSON 与 TOML 都一样。
#[test]
fn nested_objects_and_dotted_keys_flatten_the_same() {
    let nested = r##"{"space":{"3":"8dp"},"color":{"bg":{"canvas":"#102030"}}}"##;
    let dotted_json = r##"{"space.3":"8dp","color.bg.canvas":"#102030"}"##;
    let dotted_toml = "space.3 = \"8dp\"\ncolor.bg.canvas = \"#102030\"\n";
    let from_nested = TokenStore::new()
        .mount(json_source("nested", nested))
        .require(SPACE_3)
        .require(BG)
        .prepare()
        .expect("nested theme must prepare");
    let from_dotted_json = TokenStore::new()
        .mount(json_source("dotted", dotted_json))
        .require(SPACE_3)
        .require(BG)
        .prepare()
        .expect("dotted JSON theme must prepare");
    let from_dotted_toml = TokenStore::new()
        .mount(toml_source("dotted", dotted_toml))
        .require(SPACE_3)
        .require(BG)
        .prepare()
        .expect("dotted TOML theme must prepare");
    assert_eq!(from_nested.get(SPACE_3).dp(), 8.0);
    assert_eq!(from_dotted_json.get(SPACE_3).dp(), 8.0);
    assert_eq!(from_dotted_toml.get(SPACE_3).dp(), 8.0);
    assert_eq!(from_nested.get(BG), from_dotted_json.get(BG));
    assert_eq!(from_nested.get(BG), from_dotted_toml.get(BG));
}

/// key 语法非法时在读源阶段报错，并带上源与 key。
#[test]
fn invalid_key_syntax_is_a_read_error() {
    let err = TokenStore::new()
        .mount(json_source("base", r##"{"Bad":{"Key":"8dp"}}"##))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Read);
    assert_eq!(err.source(), Some("base"));
    assert_eq!(err.key(), Some("Bad.Key"));
}

/// 后挂载的源覆盖先挂载的源，引用按合并后的最终表解析。
#[test]
fn later_sources_override_earlier_and_references_follow_the_merged_table() {
    let base = r##"{"color":{"bg":{"canvas":"#111111"},"alias":{"$ref":"color.bg.canvas"}},"space":{"3":"8dp"}}"##;
    let theme = r##"{"color":{"bg":{"canvas":"#222222"}}}"##;
    let user = r##"{"color":{"bg":{"canvas":"#333333"}}}"##;
    let snapshot = TokenStore::new()
        .mount(json_source("base", base))
        .mount(json_source("theme", theme))
        .mount(json_source("user", user))
        .require(BG)
        .require(ALIAS)
        .require(SPACE_3)
        .prepare()
        .expect("theme must prepare");
    assert_eq!(snapshot.get(BG).r(), f64::from(0x33_u8) / 255.0);
    assert_eq!(snapshot.get(ALIAS).r(), f64::from(0x33_u8) / 255.0);
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
}

/// 同一源内重复 key（JSON 原生重复、展平后重复、TOML 重复）都会被拒绝。
#[test]
fn duplicate_keys_in_one_source_fail() {
    let raw_duplicate = r##"{"space":{"3":"8dp","3":"16dp"}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", raw_duplicate))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Read);
    assert_eq!(err.source(), Some("base"));
    assert!(err.message().contains("duplicate key"));

    let flattened_duplicate = r##"{"a":{"b":"8dp"},"a.b":"16dp"}"##;
    let err = TokenStore::new()
        .mount(json_source("base", flattened_duplicate))
        .require(AB)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Read);
    assert_eq!(err.key(), Some("a.b"));
    assert!(err.message().contains("duplicate token key"));

    let toml_duplicate = "[space]\n\"3\" = \"8dp\"\n\"3\" = \"16dp\"\n";
    let err = TokenStore::new()
        .mount(toml_source("base", toml_duplicate))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Read);
    assert_eq!(err.source(), Some("base"));
}

/// 引用无论指向先出现还是后出现的目标都能解析。
#[test]
fn references_resolve_forward_and_backward() {
    let source = r##"{"color":{"early":{"$ref":"color.late"},"late":"#0a0b0c"},"space":{"forward":{"$ref":"space.3"},"3":"12dp"},"num":{"back":{"$ref":"num.base"},"base":42}}"##;
    let snapshot = TokenStore::new()
        .mount(json_source("base", source))
        .require(BG_EARLY)
        .require(SPACE_FORWARD)
        .require(NUM_BACK)
        .prepare()
        .expect("references must resolve in both directions");
    assert_eq!(snapshot.get(BG_EARLY).r(), f64::from(0x0a_u8) / 255.0);
    assert_eq!(snapshot.get(SPACE_FORWARD).dp(), 12.0);
    assert_eq!(snapshot.get(NUM_BACK).get(), 42.0);
}

/// 引用目标不存在时归入合并阶段错误。
#[test]
fn missing_reference_target_is_a_merge_error() {
    let source = r##"{"ref":{"missing":{"$ref":"no.such.key"}}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", source))
        .require(REF_MISSING)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Merge);
    assert_eq!(err.key(), Some("ref.missing"));
    assert_eq!(err.expected_type(), Some("Color"));
    assert!(
        err.message()
            .contains("reference target `no.such.key` is missing")
    );
    assert!(err.message().contains("reached from `ref.missing`"));
    assert_eq!(err.raw_summary(), Some("reference \"no.such.key\""));
    assert_eq!(err.source(), Some("base"));
}

/// 需求里的 key 在源中缺失时预热失败。
#[test]
fn missing_demanded_key_is_a_prepare_error() {
    let err = TokenStore::new()
        .mount(json_source("base", "{}"))
        .require(MISSING)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Prepare);
    assert_eq!(err.key(), Some("color.missing"));
    assert_eq!(err.expected_type(), Some("Color"));
    assert_eq!(err.source(), None);
}

/// 引用成环时预热失败，错误里给出完整环路径。
#[test]
fn reference_cycles_fail_preparation() {
    let source = r##"{"cycle":{"a":{"$ref":"cycle.b"},"b":{"$ref":"cycle.a"}}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", source))
        .require(CYCLE_A)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Merge);
    assert_eq!(err.key(), Some("cycle.a"));
    assert!(err.message().contains("reference cycle"));
    assert!(err.message().contains("cycle.a -> cycle.b -> cycle.a"));
}

/// 引用最终指向的值必须能转换成句柄的期望类型。
#[test]
fn reference_result_must_convert_to_the_expected_type() {
    let source = r##"{"color":{"x":"#ffffff"},"num":{"y":{"$ref":"color.x"}}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", source))
        .require(NUM_Y)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Prepare);
    assert_eq!(err.key(), Some("num.y"));
    assert_eq!(err.expected_type(), Some("Number"));
    assert_eq!(err.raw_summary(), Some("string \"#ffffff\""));
    assert!(err.message().contains("resolving references to `color.x`"));
}

/// 值缺失、类型不符或字面量非法都会让预热失败。
#[test]
fn missing_wrong_type_and_bad_literal_fail_preparation() {
    let wrong_type = r##"{"color":{"bg":{"canvas":123}}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", wrong_type))
        .require(BG)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Prepare);
    assert_eq!(err.source(), Some("base"));
    assert_eq!(err.expected_type(), Some("Color"));
    assert_eq!(err.raw_summary(), Some("number 123"));

    let bad_literal = r##"{"color":{"bg":{"canvas":"#12345"}}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", bad_literal))
        .require(BG)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Prepare);
    assert_eq!(err.expected_type(), Some("Color"));
    assert!(err.message().contains("invalid color"));
    assert_eq!(err.raw_summary(), Some("string \"#12345\""));

    let bad_length = r##"{"space":{"3":"8px"}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", bad_length))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(err.expected_type(), Some("Length"));
    assert!(err.message().contains("`dp` unit"));
}

/// 同一个 key 被两种句柄以不同类型需求时直接拒绝。
#[test]
fn same_key_with_different_types_is_rejected() {
    let source = r##"{"color":{"bg":{"canvas":"#111111"}}}"##;
    let err = TokenStore::new()
        .mount(json_source("base", source))
        .require(BG)
        .require(CONFLICT_NUMBER)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Prepare);
    assert_eq!(err.key(), Some("color.bg.canvas"));
    assert!(err.message().contains("different types"));
}

/// 读取时累计次数的测试适配器，用来证明预热之后快照不再访问源。
struct CountingAdapter {
    reads: Arc<AtomicUsize>,
    batch: KvBatch,
}

impl KvAdapter for CountingAdapter {
    fn read(&self, _location: &SourceLocation) -> Result<KvBatch, AdapterError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.batch.clone())
    }
}

/// 只由测试值类型 `Counted` 使用，统计预热时调用了几次转换。
static CONVERSIONS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
/// 统计转换次数的测试值类型。
struct Counted(u64);

impl TokenValue for Counted {
    const TYPE_NAME: &'static str = "Counted";

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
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

/// 预热只读取源一次、转换一次；之后 get 只读缓存，不再碰源。
#[test]
fn snapshot_reads_are_cached_and_never_touch_sources_again() {
    let reads = Arc::new(AtomicUsize::new(0));
    CONVERSIONS.store(0, Ordering::SeqCst);
    let token = Token::<Counted>::new("counted.value");
    let batch = KvBatch {
        entries: vec![KvEntry::new("counted.value", RawValue::Number(7.0))],
        diagnostics: Vec::new(),
    };
    let source = SourceToken::new(
        "counted",
        SourceLocation::inline("counted", ""),
        Arc::new(CountingAdapter {
            reads: Arc::clone(&reads),
            batch,
        }),
    );
    let snapshot = TokenStore::new()
        .mount(source)
        .require(token)
        .prepare()
        .expect("theme must prepare");
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(CONVERSIONS.load(Ordering::SeqCst), 1);
    for _ in 0..5 {
        assert_eq!(snapshot.get(token).0, 7);
    }
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(CONVERSIONS.load(Ordering::SeqCst), 1);
}

/// `DemandSet` 可累积并去重需求；未预热的句柄和错误类型返回 `Use` 阶段错误。
#[test]
fn demand_set_collects_handles_and_reports_use_errors() {
    let source = r##"{"color":{"bg":{"canvas":"#0a141e"}},"space":{"3":"8dp"}}"##;
    let mut demands = DemandSet::new();
    demands.require(BG);
    demands.require(SPACE_3);
    demands.require(BG);
    assert_eq!(demands.len(), 3);
    let snapshot = TokenStore::new()
        .mount(json_source("base", source))
        .with_demands(&demands)
        .prepare()
        .expect("theme must prepare");
    assert_eq!(snapshot.get(BG), snapshot.get(BG));
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
    let err = snapshot.try_get(MISSING).unwrap_err();
    assert_eq!(err.stage(), Stage::Use);
    assert_eq!(err.key(), Some("color.missing"));
    assert_eq!(err.expected_type(), Some("Color"));
    let wrong_type = snapshot
        .try_get(Token::<Number>::new("space.3"))
        .unwrap_err();
    assert_eq!(wrong_type.stage(), Stage::Use);
    assert_eq!(wrong_type.key(), Some("space.3"));
}

/// get 遇到未预热的句柄（编程错误）立即 panic。
#[test]
#[should_panic(expected = "token was not prepared in this theme snapshot")]
fn get_panics_for_a_handle_outside_the_demand_set() {
    let snapshot = TokenStore::new()
        .mount(json_source(
            "base",
            r##"{"color":{"bg":{"canvas":"#0a141e"}}}"##,
        ))
        .require(BG)
        .prepare()
        .expect("theme must prepare");
    let _ = snapshot.get(MISSING);
}

/// 主题切换是整份快照替换，旧快照与新快照互不影响。
#[test]
fn switching_themes_replaces_the_whole_snapshot() {
    let light = TokenStore::new()
        .mount(json_source(
            "light",
            r##"{"color":{"bg":{"canvas":"#ffffff"}}}"##,
        ))
        .require(BG)
        .prepare()
        .expect("light theme must prepare");
    let dark = TokenStore::new()
        .mount(json_source(
            "dark",
            r##"{"color":{"bg":{"canvas":"#000000"}}}"##,
        ))
        .require(BG)
        .prepare()
        .expect("dark theme must prepare");
    assert_eq!(light.get(BG).r(), 1.0);
    assert_eq!(dark.get(BG).r(), 0.0);
    assert_eq!(light.get(BG).r(), 1.0);
    let shared = light.clone();
    assert_eq!(shared.get(BG).r(), 1.0);
}

#[derive(Debug, Clone, PartialEq)]
/// 用自定义 `TokenValue` 验证数组保留与扩展点。
struct LengthList(Vec<Length>);

impl TokenValue for LengthList {
    const TYPE_NAME: &'static str = "LengthList";

    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        match raw {
            RawValue::List(items) => items
                .iter()
                .map(|item| ctx.parse::<Length>(item))
                .collect::<Result<Vec<_>, _>>()
                .map(Self),
            other => Err(TokenValueError::new(format!(
                "expected a list, got {}",
                other.summary()
            ))),
        }
    }
}

/// 数组保持顺序，外部自定义的 `TokenValue` 也能通过预热和读取。
#[test]
fn arrays_are_preserved_and_custom_value_types_work() {
    let source = r##"{"list":{"sizes":["13dp","14dp","22dp"]}}"##;
    let token = Token::<LengthList>::new("list.sizes");
    let snapshot = TokenStore::new()
        .mount(json_source("base", source))
        .require(token)
        .prepare()
        .expect("theme must prepare");
    let sizes: Vec<f64> = snapshot
        .get(token)
        .0
        .iter()
        .map(|length| length.dp())
        .collect();
    assert_eq!(sizes, vec![13.0, 14.0, 22.0]);
}

/// 形状不合法的 `$ref` 对象在读取阶段报错。
#[test]
fn malformed_reference_objects_fail_reading() {
    for content in [
        r##"{"color":{"x":{"$ref":1}}}"##,
        r##"{"color":{"x":{"$ref":"color.y","extra":"#ffffff"}}}"##,
    ] {
        let err = TokenStore::new()
            .mount(json_source("base", content))
            .require(MISSING)
            .prepare()
            .unwrap_err();
        assert_eq!(err.stage(), Stage::Read);
        assert_eq!(err.source(), Some("base"));
    }
}

/// 源文件不存在归入挂载阶段错误；存在的文件可正常读取。
#[test]
fn missing_file_is_a_mount_error_and_present_files_are_read() {
    let missing_path = std::env::temp_dir().join("gelv-token-does-not-exist-4d1f2a.json");
    let err = TokenStore::new()
        .mount(SourceToken::json_file("missing", missing_path))
        .require(BG)
        .prepare()
        .unwrap_err();
    assert_eq!(err.stage(), Stage::Mount);
    assert_eq!(err.source(), Some("missing"));

    let path = std::env::temp_dir().join(format!(
        "gelv-token-file-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::write(&path, r##"{"color":{"bg":{"canvas":"#010203"}}}"##)
        .expect("temp file must be written");
    let snapshot = TokenStore::new()
        .mount(SourceToken::json_file("file", &path))
        .require(BG)
        .prepare()
        .expect("file theme must prepare");
    let _ = std::fs::remove_file(&path);
    assert_eq!(snapshot.get(BG).r(), f64::from(1_u8) / 255.0);
}

/// TOML 的非有限浮点在读取阶段拒绝并附上字面量的字节位置；有限浮点仍正常转换。
#[test]
fn toml_non_finite_floats_fail_reading_with_position() {
    for (source, location, key) in [
        ("opacity.5 = nan\n", "bytes 12..15", "opacity.5"),
        ("opacity.5 = +nan\n", "bytes 12..16", "opacity.5"),
        ("opacity.5 = inf\n", "bytes 12..15", "opacity.5"),
        ("opacity.5 = -inf\n", "bytes 12..16", "opacity.5"),
        ("[opacity]\n\"5\" = nan\n", "bytes 16..19", "opacity.5"),
        ("opacity.5 = [1.0, nan]\n", "bytes 18..21", "opacity.5"),
        ("opacity.5 = { a = nan }\n", "bytes 18..21", "opacity.5.a"),
    ] {
        let error = TokenStore::new()
            .mount(toml_source("bad", source))
            .require(OPACITY)
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Read, "{source:?}");
        assert_eq!(error.source(), Some("bad"), "{source:?}");
        assert_eq!(error.key(), Some(key), "{source:?}");
        assert_eq!(error.location(), Some(location), "{source:?}");
        assert!(
            error.message().contains("finite"),
            "{source:?}: {}",
            error.message()
        );
    }

    let snapshot = TokenStore::new()
        .mount(toml_source("ok", "opacity.5 = 0.72\n"))
        .require(OPACITY)
        .prepare()
        .expect("finite TOML floats must prepare");
    assert_eq!(snapshot.get(OPACITY).get(), 0.72);
}
