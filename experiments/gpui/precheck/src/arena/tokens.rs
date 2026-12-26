//! Arena 使用的格律 token 句柄。
//!
//! 每个句柄都是页面代码里唯一提到 key 的地方；页面本身只通过 `ArenaTheme` 取值。
//! `demands()` 把页面要用到的全部句柄登记给 `TokenStore::prepare`，缺一个就不能启用主题。

use gelv_token::{
    Color, DemandSet, Duration, Easing, Elevation, FontStack, Length, Number, TextStyle, Token,
};

macro_rules! color_tokens {
    ($($name:ident => $key:literal),+ $(,)?) => {
        $(
            #[doc = concat!("颜色 token `", $key, "`。")]
            pub const $name: Token<Color> = Token::new($key);
        )+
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
    SUCCESS_DEFAULT => "color.success.default",
    INFO_DEFAULT => "color.info.default",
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
            #[doc = concat!("长度 token `", $key, "`。")]
            pub const $name: Token<Length> = Token::new($key);
        )+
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

/// 数值 token。
pub const OPACITY_0: Token<Number> = Token::new("opacity.0");
/// 数值 token。
pub const OPACITY_1: Token<Number> = Token::new("opacity.1");
/// 数值 token。
pub const OPACITY_2: Token<Number> = Token::new("opacity.2");
/// 数值 token。
pub const OPACITY_3: Token<Number> = Token::new("opacity.3");
/// 数值 token。
pub const OPACITY_4: Token<Number> = Token::new("opacity.4");
/// 数值 token。
pub const OPACITY_5: Token<Number> = Token::new("opacity.5");
/// 数值 token。
pub const OPACITY_6: Token<Number> = Token::new("opacity.6");

/// 层级 token。
pub const LAYER_BASE: Token<Number> = Token::new("layer.base");
/// 层级 token。
pub const LAYER_POPOVER: Token<Number> = Token::new("layer.popover");
/// 层级 token。
pub const LAYER_MODAL: Token<Number> = Token::new("layer.modal");
/// 层级 token。
pub const LAYER_TOAST: Token<Number> = Token::new("layer.toast");

/// 字体角色 token。
pub const FONT_UI: Token<FontStack> = Token::new("font.ui");
/// 字体角色 token。
pub const FONT_MONO: Token<FontStack> = Token::new("font.mono");
/// 字体角色 token。
pub const FONT_EMOJI: Token<FontStack> = Token::new("font.emoji");

/// 排版角色 token。
pub const TYPE_HEADING: Token<TextStyle> = Token::new("type.heading");
/// 排版角色 token。
pub const TYPE_TITLE: Token<TextStyle> = Token::new("type.title");
/// 排版角色 token。
pub const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
/// 排版角色 token。
pub const TYPE_BODYSTRONG: Token<TextStyle> = Token::new("type.bodystrong");
/// 排版角色 token。
pub const TYPE_LABEL: Token<TextStyle> = Token::new("type.label");
/// 排版角色 token。
pub const TYPE_CAPTION: Token<TextStyle> = Token::new("type.caption");
/// 排版角色 token。
pub const TYPE_CODE: Token<TextStyle> = Token::new("type.code");

/// 抬升等级 token。
pub const ELEVATION_FLAT: Token<Elevation> = Token::new("elevation.flat");
/// 抬升等级 token。
pub const ELEVATION_RAISED: Token<Elevation> = Token::new("elevation.raised");
/// 抬升等级 token。
pub const ELEVATION_OVERLAY: Token<Elevation> = Token::new("elevation.overlay");
/// 抬升等级 token。
pub const ELEVATION_MODAL: Token<Elevation> = Token::new("elevation.modal");

/// 页面与 token 冒烟用到的全部 token 句柄集合。
pub fn demands() -> DemandSet {
    let mut d = DemandSet::new();
    for token in [
        BG_CANVAS,
        BG_SURFACE,
        BG_SUBTLE,
        BG_RAISED,
        BG_OVERLAY,
        BG_MODAL,
        BG_SCRIM,
        BG_DISABLED,
        TEXT_PRIMARY,
        TEXT_SECONDARY,
        TEXT_MUTED,
        TEXT_DISABLED,
        TEXT_INVERSE,
        TEXT_ONACCENT,
        TEXT_DANGER,
        BORDER_SUBTLE,
        BORDER_DEFAULT,
        BORDER_STRONG,
        FOCUS_RING,
        FOCUS_RINGOFFSET,
        ACCENT_DEFAULT,
        ACCENT_HOVER,
        ACCENT_PRESSED,
        ACCENT_ONACCENT,
        DANGER_DEFAULT,
        DANGER_HOVER,
        DANGER_PRESSED,
        DANGER_ON,
        WARNING_DEFAULT,
        SUCCESS_DEFAULT,
        INFO_DEFAULT,
        SELECTION_BACKGROUND,
        SELECTION_TEXT,
        STATE_HOVER,
        STATE_PRESSED,
        STATE_SELECTED,
        STATE_DISABLED,
        SHADOW_CONTACT,
        SHADOW_AMBIENT,
    ] {
        d.require(token);
    }
    for token in [
        SPACE_0,
        SPACE_1,
        SPACE_2,
        SPACE_3,
        SPACE_4,
        SPACE_5,
        SPACE_6,
        SPACE_7,
        SPACE_8,
        SPACE_9,
        SPACE_10,
        CONTROL_SM,
        CONTROL_MD,
        CONTROL_LG,
        ICON_SM,
        ICON_MD,
        ICON_LG,
        HIT_MIN,
        RADIUS_1,
        RADIUS_2,
        RADIUS_3,
        RADIUS_4,
        RADIUS_5,
        RADIUS_6,
        RADIUS_FULL,
        BORDER_1,
        BORDER_2,
        BORDER_3,
        BREAKPOINT_COMPACT,
        BREAKPOINT_EXPANDED,
    ] {
        d.require(token);
    }
    for token in [
        DURATION_INSTANT,
        DURATION_FAST,
        DURATION_NORMAL,
        DURATION_SLOW,
        DURATION_DELIBERATE,
    ] {
        d.require(token);
    }
    for token in [
        OPACITY_0,
        OPACITY_1,
        OPACITY_2,
        OPACITY_3,
        OPACITY_4,
        OPACITY_5,
        OPACITY_6,
        LAYER_BASE,
        LAYER_POPOVER,
        LAYER_MODAL,
        LAYER_TOAST,
    ] {
        d.require(token);
    }
    d.require(FONT_UI);
    d.require(FONT_MONO);
    d.require(FONT_EMOJI);
    d.require(TYPE_HEADING);
    d.require(TYPE_TITLE);
    d.require(TYPE_BODY);
    d.require(TYPE_BODYSTRONG);
    d.require(TYPE_LABEL);
    d.require(TYPE_CAPTION);
    d.require(TYPE_CODE);
    d.require(ELEVATION_FLAT);
    d.require(ELEVATION_RAISED);
    d.require(ELEVATION_OVERLAY);
    d.require(ELEVATION_MODAL);
    d.require(EASING_STANDARD);
    d
}
