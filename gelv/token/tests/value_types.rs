//! 标量 token 值格式及其校验规则。
#![allow(clippy::float_cmp)]

use gelv_token::{
    Color, Duration, Easing, FontFamily, FontStack, FontWeight, Length, Number, ParseContext,
    RawValue, SignedLength, TokenValue, TokenValueError,
};

/// 用独立上下文解析一个原始值；这些测试都不涉及引用。
fn parse<T: TokenValue>(raw: &RawValue) -> Result<T, TokenValueError> {
    let ctx = ParseContext::detached("test");
    T::from_raw(raw, &ctx)
}

/// 把列表包装成原始值。
fn list(items: Vec<RawValue>) -> RawValue {
    RawValue::List(items)
}

/// 把字符串包装成原始值。
fn text(value: &str) -> RawValue {
    RawValue::String(value.to_owned())
}

/// 把数值包装成原始值。
fn number(value: f64) -> RawValue {
    RawValue::Number(value)
}

/// 用极小容差比较两个浮点数。
fn assert_close(left: f64, right: f64) {
    assert!((left - right).abs() < 1e-12, "{left} != {right}");
}

/// Color 接受 #RRGGBB 与 #RRGGBBAA，并把各分量归一化到 0..=1。
#[test]
fn color_accepts_rrggbb_and_rrggbbaa_and_normalizes() {
    let color = parse::<Color>(&text("#ff8000")).expect("valid color");
    assert_eq!(color.r(), 1.0);
    assert_close(color.g(), 128.0 / 255.0);
    assert_eq!(color.b(), 0.0);
    assert_eq!(color.a(), 1.0);

    let with_alpha = parse::<Color>(&text("#FF800080")).expect("valid color with alpha");
    assert_close(with_alpha.a(), 128.0 / 255.0);
    assert_close(with_alpha.g(), 128.0 / 255.0);
}

/// Color 拒绝简写、缺 #、非法十六进制数字与长度不对的写法。
#[test]
fn color_rejects_everything_else() {
    for bad in [
        "#fff",
        "#12345",
        "#1234567",
        "#gggggg",
        "ff0000",
        "#ff0000ff00",
        " #ff0000",
        "#ff0000 ",
        "",
        "#",
    ] {
        assert!(
            parse::<Color>(&text(bad)).is_err(),
            "{bad:?} must not parse as a color"
        );
    }
    assert!(parse::<Color>(&number(1.0)).is_err());
}

/// Length 接受带 dp 单位的非负长度。
#[test]
fn length_accepts_non_negative_dp_values() {
    assert_eq!(parse::<Length>(&text("8dp")).expect("valid").dp(), 8.0);
    assert_eq!(parse::<Length>(&text("0dp")).expect("valid").dp(), 0.0);
    assert_eq!(parse::<Length>(&text("2.5dp")).expect("valid").dp(), 2.5);
    assert_eq!(parse::<Length>(&text("999dp")).expect("valid").dp(), 999.0);
}

/// Length 拒绝其他单位、负值以及各种畸形数字。
#[test]
fn length_rejects_other_units_negative_and_malformed_values() {
    for bad in [
        "8", "8px", "8DP", "-1dp", "-0dp", " 8dp", "8dp ", "dp", ".dp", "8.dp", "1e2dp", "+8dp",
        "8 dp", "nan",
    ] {
        assert!(
            parse::<Length>(&text(bad)).is_err(),
            "{bad:?} must not parse as a length"
        );
    }
    assert!(parse::<Length>(&number(8.0)).is_err());
}

/// Duration 接受带 ms 单位的非负时长。
#[test]
fn duration_accepts_non_negative_millisecond_values() {
    assert_eq!(parse::<Duration>(&text("90ms")).expect("valid").ms(), 90.0);
    assert_eq!(parse::<Duration>(&text("0ms")).expect("valid").ms(), 0.0);
    assert_eq!(parse::<Duration>(&text("1.5ms")).expect("valid").ms(), 1.5);
}

/// Duration 拒绝其他单位、负值与畸形写法。
#[test]
fn duration_rejects_other_units_and_negative_values() {
    for bad in [
        "90", "90s", "-1ms", "90 ms", "90MS", "ms", ".ms", "90.ms", "1e2ms", "+2ms",
    ] {
        assert!(
            parse::<Duration>(&text(bad)).is_err(),
            "{bad:?} must not parse as a duration"
        );
    }
    assert!(parse::<Duration>(&number(90.0)).is_err());
}

/// Easing 接受合法的 cubic-bezier 四点曲线。
#[test]
fn easing_accepts_cubic_bezier_with_four_numbers() {
    let easing = parse::<Easing>(&text("cubic-bezier(0.2, 0.0, 0.0, 1.0)")).expect("valid easing");
    assert_eq!(easing.x1(), 0.2);
    assert_eq!(easing.y1(), 0.0);
    assert_eq!(easing.x2(), 0.0);
    assert_eq!(easing.y2(), 1.0);
    let tight = parse::<Easing>(&text("cubic-bezier(0,0,1,1)")).expect("valid easing");
    assert_eq!(tight.x1(), 0.0);
    assert_eq!(tight.y2(), 1.0);
}

/// Easing 拒绝关键字、参数个数不对、x 越界与非法数字。
#[test]
fn easing_rejects_bad_shapes_and_control_points() {
    for bad in [
        "linear",
        "cubic-bezier(0.2, 0.0, 0.0)",
        "cubic-bezier(0.2, 0.0, 0.0, 1.0, 2.0)",
        "cubic-bezier(0.2, 0.0, 0.0, 1.0",
        "cubic-bezier(-0.1, 0.0, 0.0, 1.0)",
        "cubic-bezier(0.2, 0.0, 1.1, 1.0)",
        "cubic-bezier(0.2, nope, 0.0, 1.0)",
        "cubic-bezier(0.2, NaN, 0.0, 1.0)",
    ] {
        assert!(
            parse::<Easing>(&text(bad)).is_err(),
            "{bad:?} must not parse as an easing"
        );
    }
}

/// `FontWeight` 只接受 1..=1000 的整数。
#[test]
fn font_weight_accepts_integers_in_range() {
    assert_eq!(
        parse::<FontWeight>(&number(400.0)).expect("valid").value(),
        400
    );
    assert_eq!(parse::<FontWeight>(&number(1.0)).expect("valid").value(), 1);
    assert_eq!(
        parse::<FontWeight>(&number(1000.0)).expect("valid").value(),
        1000
    );
    for bad in [0.0, 1001.0, 400.5, f64::NAN, f64::INFINITY] {
        assert!(
            parse::<FontWeight>(&number(bad)).is_err(),
            "{bad} must not parse as a font weight"
        );
    }
    assert!(parse::<FontWeight>(&text("400")).is_err());
}

/// `FontFamily` 必须是非空字符串。
#[test]
fn font_family_requires_a_non_empty_string() {
    let family = parse::<FontFamily>(&text("Microsoft YaHei")).expect("valid family");
    assert_eq!(family.name(), "Microsoft YaHei");
    assert!(parse::<FontFamily>(&text("")).is_err());
    assert!(parse::<FontFamily>(&text("   ")).is_err());
    assert!(parse::<FontFamily>(&number(1.0)).is_err());
}

/// Number 只接受有限数值。
#[test]
fn number_requires_a_finite_number() {
    assert_eq!(parse::<Number>(&number(0.72)).expect("valid").get(), 0.72);
    assert_eq!(parse::<Number>(&number(-3.0)).expect("valid").get(), -3.0);
    assert!(parse::<Number>(&number(f64::NAN)).is_err());
    assert!(parse::<Number>(&number(f64::INFINITY)).is_err());
    assert!(parse::<Number>(&text("0.72")).is_err());
}

/// `SignedLength` 与 `Length` 语法相同，但允许负号。
#[test]
fn signed_length_accepts_negative_dp_values() {
    assert_eq!(
        parse::<SignedLength>(&text("-2dp")).expect("valid").dp(),
        -2.0
    );
    assert_eq!(
        parse::<SignedLength>(&text("0dp")).expect("valid").dp(),
        0.0
    );
    assert_eq!(
        parse::<SignedLength>(&text("12.5dp")).expect("valid").dp(),
        12.5
    );
    assert!(parse::<SignedLength>(&text("-0dp")).is_ok());
    for bad in ["8px", "-8 px", "+2dp", "- 2dp", "-", "--2dp", "1e2dp"] {
        assert!(
            parse::<SignedLength>(&text(bad)).is_err(),
            "{bad:?} must not parse as a signed length"
        );
    }
    assert!(parse::<SignedLength>(&number(2.0)).is_err());
}

/// `FontStack` 接受有序、非空、无重复的字体族列表，并保留通用族名。
#[test]
fn font_stack_accepts_ordered_unique_families() {
    let stack = parse::<FontStack>(&list(vec![
        text("Inter"),
        text("Noto Sans SC"),
        text("sans-serif"),
    ]))
    .expect("valid font stack");
    let names: Vec<&str> = stack.families().iter().map(FontFamily::name).collect();
    assert_eq!(names, vec!["Inter", "Noto Sans SC", "sans-serif"]);
}

/// `FontStack` 拒绝裸字符串、空列表、非字符串项、空或全空白项与重复项。
#[test]
fn font_stack_rejects_invalid_lists() {
    assert!(parse::<FontStack>(&text("Inter")).is_err());
    assert!(parse::<FontStack>(&list(Vec::new())).is_err());
    assert!(parse::<FontStack>(&list(vec![number(1.0)])).is_err());
    assert!(parse::<FontStack>(&list(vec![text("")])).is_err());
    assert!(parse::<FontStack>(&list(vec![text("   ")])).is_err());
    assert!(parse::<FontStack>(&list(vec![text("Inter"), text("Inter")])).is_err());
    // 重复项按字符串完全相等判定，大小写不同不算重复。
    assert!(parse::<FontStack>(&list(vec![text("Inter"), text("inter")])).is_ok());
}

/// `FontStack` 的错误带条目下标：重复项指向后出现的那个下标。
#[test]
fn font_stack_errors_report_the_item_path() {
    let ctx = ParseContext::detached("font.ui");
    let raw = list(vec![text("Inter"), text("Inter")]);
    let error = FontStack::from_raw(&raw, &ctx).unwrap_err();
    assert_eq!(error.path(), Some("[1]"));
    assert!(error.message().contains("duplicate font family"));
    assert!(!error.is_reference());
}
