//! Arena 使用的格律 token 句柄。
//!
//! 每个句柄是页面代码里唯一提到 key 的地方；页面通过 ArenaTheme 从真实快照取值。
//! 这里登记了标准清单的全部 106 个角色，预热时缺一个角色主题就不能启用。

use gelv_token::{
    Color, DemandSet, Duration, Easing, Elevation, FontStack, Length, Number, TextStyle, Token,
};

macro_rules! color_tokens {
    ($($name:ident => $key:literal),+ $(,)?) => {
        $(
            #[doc = concat!("颜色 token ", $key, "。")]
            pub const $name: Token<Color> = Token::new($key);
        )+
        /// 全部颜色角色，按声明顺序排列。
        pub fn colors() -> Vec<(&'static str, Token<Color>)> {
            vec![$(($key, $name)),+]
        }
    };
}

color_tokens!(
    BG_CANVAS => "color.bg.canvas",
    BG_SURFACE => "color.bg.surface",
    BG_SUBTLE => "color.bg.subtle",
    BG_RAISED => "color.bg.raised",
    BG_OVERLAY => "color.bg.overlay",
    BG_MODAL => "color.bg.modal",
    BG_SCRIM => "color.bg.scrim",
    BG_DISABLED => "color.bg.disabled",
    TEXT_PRIMARY => "color.text.primary",
    TEXT_SECONDARY => "color.text.secondary",
    TEXT_MUTED => "color.text.muted",
    TEXT_DISABLED => "color.text.disabled",
    TEXT_INVERSE => "color.text.inverse",
    TEXT_ONACCENT => "color.text.onaccent",
    TEXT_DANGER => "color.text.danger",
    BORDER_SUBTLE => "color.border.subtle",
    BORDER_DEFAULT => "color.border.default",
    BORDER_STRONG => "color.border.strong",
    FOCUS_RING => "color.focus.ring",
    FOCUS_RINGOFFSET => "color.focus.ringoffset",
    ACCENT_DEFAULT => "color.accent.default",
    ACCENT_HOVER => "color.accent.hover",
    ACCENT_PRESSED => "color.accent.pressed",
    ACCENT_ONACCENT => "color.accent.onaccent",
    DANGER_DEFAULT => "color.danger.default",
    DANGER_HOVER => "color.danger.hover",
    DANGER_PRESSED => "color.danger.pressed",
    DANGER_ON => "color.danger.on",
    WARNING_DEFAULT => "color.warning.default",
    WARNING_ON => "color.warning.on",
    SUCCESS_DEFAULT => "color.success.default",
    SUCCESS_ON => "color.success.on",
    INFO_DEFAULT => "color.info.default",
    INFO_ON => "color.info.on",
    SELECTION_BACKGROUND => "color.selection.background",
    SELECTION_TEXT => "color.selection.text",
    STATE_HOVER => "color.state.hover",
    STATE_PRESSED => "color.state.pressed",
    STATE_SELECTED => "color.state.selected",
    STATE_DISABLED => "color.state.disabled",
    SHADOW_CONTACT => "color.shadow.contact",
    SHADOW_AMBIENT => "color.shadow.ambient",
);

macro_rules! length_tokens {
    ($($name:ident => $key:literal),+ $(,)?) => {
        $(
            #[doc = concat!("长度 token ", $key, "。")]
            pub const $name: Token<Length> = Token::new($key);
        )+
        /// 全部长度角色，按声明顺序排列。
        pub fn lengths() -> Vec<(&'static str, Token<Length>)> {
            vec![$(($key, $name)),+]
        }
    };
}

length_tokens!(
    SPACE_0 => "space.0",
    SPACE_1 => "space.1",
    SPACE_2 => "space.2",
    SPACE_3 => "space.3",
    SPACE_4 => "space.4",
    SPACE_5 => "space.5",
    SPACE_6 => "space.6",
    SPACE_7 => "space.7",
    SPACE_8 => "space.8",
    SPACE_9 => "space.9",
    SPACE_10 => "space.10",
    CONTROL_SM => "size.control.sm",
    CONTROL_MD => "size.control.md",
    CONTROL_LG => "size.control.lg",
    ICON_SM => "size.icon.sm",
    ICON_MD => "size.icon.md",
    ICON_LG => "size.icon.lg",
    HIT_MIN => "size.hit.min",
    RADIUS_1 => "radius.1",
    RADIUS_2 => "radius.2",
    RADIUS_3 => "radius.3",
    RADIUS_4 => "radius.4",
    RADIUS_5 => "radius.5",
    RADIUS_6 => "radius.6",
    RADIUS_FULL => "radius.full",
    BORDER_1 => "border.1",
    BORDER_2 => "border.2",
    BORDER_3 => "border.3",
    BREAKPOINT_COMPACT => "layout.breakpoint.compact",
    BREAKPOINT_EXPANDED => "layout.breakpoint.expanded",
);

macro_rules! number_tokens {
    ($($name:ident => $key:literal),+ $(,)?) => {
        $(
            #[doc = concat!("数值 token ", $key, "。")]
            pub const $name: Token<Number> = Token::new($key);
        )+
        /// 全部数值角色（透明度与层级），按声明顺序排列。
        pub fn numbers() -> Vec<(&'static str, Token<Number>)> {
            vec![$(($key, $name)),+]
        }
    };
}

number_tokens!(
    OPACITY_0 => "opacity.0",
    OPACITY_1 => "opacity.1",
    OPACITY_2 => "opacity.2",
    OPACITY_3 => "opacity.3",
    OPACITY_4 => "opacity.4",
    OPACITY_5 => "opacity.5",
    OPACITY_6 => "opacity.6",
    LAYER_BASE => "layer.base",
    LAYER_POPOVER => "layer.popover",
    LAYER_MODAL => "layer.modal",
    LAYER_TOAST => "layer.toast",
);

/// 时长 token。
pub const DURATION_INSTANT: Token<Duration> = Token::new("motion.duration.instant");
/// 时长 token。
pub const DURATION_FAST: Token<Duration> = Token::new("motion.duration.fast");
/// 时长 token。
pub const DURATION_NORMAL: Token<Duration> = Token::new("motion.duration.normal");
/// 时长 token。
pub const DURATION_SLOW: Token<Duration> = Token::new("motion.duration.slow");
/// 时长 token。
pub const DURATION_DELIBERATE: Token<Duration> = Token::new("motion.duration.deliberate");

/// 缓动 token。
pub const EASING_STANDARD: Token<Easing> = Token::new("motion.easing.standard");
/// 缓动 token。
pub const EASING_ENTER: Token<Easing> = Token::new("motion.easing.enter");
/// 缓动 token。
pub const EASING_EXIT: Token<Easing> = Token::new("motion.easing.exit");
/// 缓动 token。
pub const EASING_LINEAR: Token<Easing> = Token::new("motion.easing.linear");

/// 字体角色。
pub const FONT_UI: Token<FontStack> = Token::new("font.ui");
/// 字体角色。
pub const FONT_MONO: Token<FontStack> = Token::new("font.mono");
/// 字体角色。
pub const FONT_EMOJI: Token<FontStack> = Token::new("font.emoji");

/// 排版角色。
pub const TYPE_HEADING: Token<TextStyle> = Token::new("type.heading");
/// 排版角色。
pub const TYPE_TITLE: Token<TextStyle> = Token::new("type.title");
/// 排版角色。
pub const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
/// 排版角色。
pub const TYPE_BODYSTRONG: Token<TextStyle> = Token::new("type.bodystrong");
/// 排版角色。
pub const TYPE_LABEL: Token<TextStyle> = Token::new("type.label");
/// 排版角色。
pub const TYPE_CAPTION: Token<TextStyle> = Token::new("type.caption");
/// 排版角色。
pub const TYPE_CODE: Token<TextStyle> = Token::new("type.code");

/// 抬升角色。
pub const ELEVATION_FLAT: Token<Elevation> = Token::new("elevation.flat");
/// 抬升角色。
pub const ELEVATION_RAISED: Token<Elevation> = Token::new("elevation.raised");
/// 抬升角色。
pub const ELEVATION_OVERLAY: Token<Elevation> = Token::new("elevation.overlay");
/// 抬升角色。
pub const ELEVATION_MODAL: Token<Elevation> = Token::new("elevation.modal");

/// 全部 106 个标准角色的需求集合；缺一个，主题就不能启用。
pub fn demands() -> DemandSet {
    let mut set = DemandSet::new();
    for (_, token) in colors() {
        set.require(token);
    }
    for (_, token) in lengths() {
        set.require(token);
    }
    for (_, token) in numbers() {
        set.require(token);
    }
    set.require(DURATION_INSTANT);
    set.require(DURATION_FAST);
    set.require(DURATION_NORMAL);
    set.require(DURATION_SLOW);
    set.require(DURATION_DELIBERATE);
    set.require(EASING_STANDARD);
    set.require(EASING_ENTER);
    set.require(EASING_EXIT);
    set.require(EASING_LINEAR);
    set.require(FONT_UI);
    set.require(FONT_MONO);
    set.require(FONT_EMOJI);
    set.require(TYPE_HEADING);
    set.require(TYPE_TITLE);
    set.require(TYPE_BODY);
    set.require(TYPE_BODYSTRONG);
    set.require(TYPE_LABEL);
    set.require(TYPE_CAPTION);
    set.require(TYPE_CODE);
    set.require(ELEVATION_FLAT);
    set.require(ELEVATION_RAISED);
    set.require(ELEVATION_OVERLAY);
    set.require(ELEVATION_MODAL);
    set
}

/// 全部排版角色，按声明顺序排列。
pub fn type_roles() -> Vec<(&'static str, Token<TextStyle>)> {
    vec![
        ("type.heading", TYPE_HEADING),
        ("type.title", TYPE_TITLE),
        ("type.body", TYPE_BODY),
        ("type.bodystrong", TYPE_BODYSTRONG),
        ("type.label", TYPE_LABEL),
        ("type.caption", TYPE_CAPTION),
        ("type.code", TYPE_CODE),
    ]
}

/// 全部抬升角色，按声明顺序排列。
pub fn elevation_roles() -> Vec<(&'static str, Token<Elevation>)> {
    vec![
        ("elevation.flat", ELEVATION_FLAT),
        ("elevation.raised", ELEVATION_RAISED),
        ("elevation.overlay", ELEVATION_OVERLAY),
        ("elevation.modal", ELEVATION_MODAL),
    ]
}
