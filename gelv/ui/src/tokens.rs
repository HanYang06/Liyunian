//! 格律标准语义角色的类型化 token 句柄。
//!
//! 这里不是注册表：每个常量只是一个带名字的 `Token<T>` 对象，声明它是为了让 rust-analyzer 能补全、
//! 跳转、改名，并让传错类型在编译期报错（见 [ui-foundation.md](../../../docs/design/liyunian-gelv/ui-foundation.md) §2.2）。
//! 值与来源都在主题文件里；本模块不读取任何文件，也不知道当前是哪个 profile。
//!
//! 106 个常量与 `gelv-theme` 的 `RoleInventory::standard()` 一一对应，单元测试会核对两者的 key 与数量；
//! 加角色时先在主题文档登记，再在 `gelv/theme` 的清单里加，最后在下面加句柄。

use gelv_token::{Color, Duration, Easing, Elevation, FontStack, Length, Number, TextStyle, Token};

/// 按族声明一组同类型 token 句柄，并同时导出本族的 key 清单供测试核对。
macro_rules! tokens_for {
    (
        $keys_ident:ident,
        $ty:ty,
        [ $( $name:ident => $key:literal ),* $(,)? ]
    ) => {
        $(
            #[doc = concat!("`", $key, "` 的 token 句柄。")]
            pub const $name: Token<$ty> = Token::new($key);
        )*
        #[cfg(test)]
        #[doc = "本族句柄的 key 清单（用于与角色清单对照）。"]
        pub(crate) const $keys_ident: &[&str] = &[ $( $key ),* ];
    };
}

// ---- 颜色（42）----
tokens_for!(
    COLOR_KEYS,
    Color,
    [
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
    ]
);

// ---- 间距（11）----
tokens_for!(
    SPACE_KEYS,
    Length,
    [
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
    ]
);

// ---- 控件 / 图标 / 命中区尺寸（7）----
tokens_for!(
    SIZE_KEYS,
    Length,
    [
    CONTROL_SM => "size.control.sm",
    CONTROL_MD => "size.control.md",
    CONTROL_LG => "size.control.lg",
    ICON_SM => "size.icon.sm",
    ICON_MD => "size.icon.md",
    ICON_LG => "size.icon.lg",
    HIT_MIN => "size.hit.min",
    ]
);

// ---- 圆角（7）----
tokens_for!(
    RADIUS_KEYS,
    Length,
    [
    RADIUS_1 => "radius.1",
    RADIUS_2 => "radius.2",
    RADIUS_3 => "radius.3",
    RADIUS_4 => "radius.4",
    RADIUS_5 => "radius.5",
    RADIUS_6 => "radius.6",
    RADIUS_FULL => "radius.full",
    ]
);

// ---- 线宽（3）----
tokens_for!(
    BORDER_KEYS,
    Length,
    [
    BORDER_1 => "border.1",
    BORDER_2 => "border.2",
    BORDER_3 => "border.3",
    ]
);

// ---- 透明度（7）----
tokens_for!(
    OPACITY_KEYS,
    Number,
    [
    OPACITY_0 => "opacity.0",
    OPACITY_1 => "opacity.1",
    OPACITY_2 => "opacity.2",
    OPACITY_3 => "opacity.3",
    OPACITY_4 => "opacity.4",
    OPACITY_5 => "opacity.5",
    OPACITY_6 => "opacity.6",
    ]
);

// ---- 动效时长（5）----
tokens_for!(
    DURATION_KEYS,
    Duration,
    [
    DURATION_INSTANT => "motion.duration.instant",
    DURATION_FAST => "motion.duration.fast",
    DURATION_NORMAL => "motion.duration.normal",
    DURATION_SLOW => "motion.duration.slow",
    DURATION_DELIBERATE => "motion.duration.deliberate",
    ]
);

// ---- 动效缓动（4）----
tokens_for!(
    EASING_KEYS,
    Easing,
    [
    EASING_STANDARD => "motion.easing.standard",
    EASING_ENTER => "motion.easing.enter",
    EASING_EXIT => "motion.easing.exit",
    EASING_LINEAR => "motion.easing.linear",
    ]
);

// ---- 浮层层级（4）----
tokens_for!(
    LAYER_KEYS,
    Number,
    [
    LAYER_BASE => "layer.base",
    LAYER_POPOVER => "layer.popover",
    LAYER_MODAL => "layer.modal",
    LAYER_TOAST => "layer.toast",
    ]
);

// ---- 响应式断点（2）----
tokens_for!(
    BREAKPOINT_KEYS,
    Length,
    [
    BREAKPOINT_COMPACT => "layout.breakpoint.compact",
    BREAKPOINT_EXPANDED => "layout.breakpoint.expanded",
    ]
);

// ---- 字体角色（3）----
tokens_for!(
    FONT_KEYS,
    FontStack,
    [
    FONT_UI => "font.ui",
    FONT_MONO => "font.mono",
    FONT_EMOJI => "font.emoji",
    ]
);

// ---- 排版角色（7）----
tokens_for!(
    TYPE_KEYS,
    TextStyle,
    [
    TYPE_HEADING => "type.heading",
    TYPE_TITLE => "type.title",
    TYPE_BODY => "type.body",
    TYPE_BODYSTRONG => "type.bodystrong",
    TYPE_LABEL => "type.label",
    TYPE_CAPTION => "type.caption",
    TYPE_CODE => "type.code",
    ]
);

// ---- 抬升角色（4）----
tokens_for!(
    ELEVATION_KEYS,
    Elevation,
    [
    ELEVATION_FLAT => "elevation.flat",
    ELEVATION_RAISED => "elevation.raised",
    ELEVATION_OVERLAY => "elevation.overlay",
    ELEVATION_MODAL => "elevation.modal",
    ]
);

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use gelv_theme::RoleInventory;

    #[allow(clippy::wildcard_imports)]
    use super::*;

    const ALL_GROUPS: [&[&str]; 13] = [
        COLOR_KEYS,
        SPACE_KEYS,
        SIZE_KEYS,
        RADIUS_KEYS,
        BORDER_KEYS,
        OPACITY_KEYS,
        DURATION_KEYS,
        EASING_KEYS,
        LAYER_KEYS,
        BREAKPOINT_KEYS,
        FONT_KEYS,
        TYPE_KEYS,
        ELEVATION_KEYS,
    ];

    #[test]
    fn token_constants_cover_standard_role_inventory_exactly_once() {
        let inventory = RoleInventory::standard();
        let mut keys: Vec<&str> = Vec::new();
        for group in ALL_GROUPS {
            keys.extend_from_slice(group);
        }
        assert_eq!(keys.len(), 106, "标准角色清单是 106 个");
        assert_eq!(keys.len(), inventory.len());
        let unique: BTreeSet<&str> = keys.iter().copied().collect();
        assert_eq!(unique.len(), keys.len(), "token 句柄的 key 不得重复");
        for key in &keys {
            assert!(
                inventory.get(key).is_some(),
                "token 常量 `{key}` 不在标准角色清单里（检查拼写或先登记角色）"
            );
        }
    }
}
