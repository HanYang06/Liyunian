//! 用仓库里真实的 `themes/*.css` 做只读冒烟：CSS 适配器能读取现有主题的标量与复合值。
#![allow(clippy::float_cmp)]

use std::path::PathBuf;

use gelv_token::{
    Color, Duration, Easing, Elevation, FontStack, Length, Number, SourceToken, Stage, TextStyle,
    Token, TokenStore,
};

const SPACE_3: Token<Length> = Token::new("space.3");
const BORDER_3: Token<Length> = Token::new("border.3");
const RADIUS_FULL: Token<Length> = Token::new("radius.full");
const BREAKPOINT_COMPACT: Token<Length> = Token::new("layout.breakpoint.compact");
const OPACITY_4: Token<Number> = Token::new("opacity.4");
const LAYER_MODAL: Token<Number> = Token::new("layer.modal");
const DURATION_FAST: Token<Duration> = Token::new("motion.duration.fast");
const EASING_STANDARD: Token<Easing> = Token::new("motion.easing.standard");
const COLOR_CANVAS: Token<Color> = Token::new("color.bg.canvas");
const COLOR_SURFACE: Token<Color> = Token::new("color.bg.surface");
const COLOR_RAISED: Token<Color> = Token::new("color.bg.raised");
const COLOR_OVERLAY: Token<Color> = Token::new("color.bg.overlay");
const COLOR_MODAL: Token<Color> = Token::new("color.bg.modal");
const COLOR_BORDER_SUBTLE: Token<Color> = Token::new("color.border.subtle");
const COLOR_SHADOW_CONTACT: Token<Color> = Token::new("color.shadow.contact");
const COLOR_SHADOW_AMBIENT: Token<Color> = Token::new("color.shadow.ambient");
const COLOR_TEXT_INVERSE: Token<Color> = Token::new("color.text.inverse");
const COLOR_RING_OFFSET: Token<Color> = Token::new("color.focus.ringoffset");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const FONT_MONO: Token<FontStack> = Token::new("font.mono");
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

/// 仓库根下 `themes/<name>` 的绝对路径。
fn theme_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("themes")
        .join(name)
}

/// 基础主题文件以文件型 CSS 源读取，其中每个标量族的代表 token 都能转换。
#[test]
fn base_css_theme_reads_scalars_from_a_real_file() {
    let base = theme_path("base.css");
    assert!(base.exists(), "missing theme file {}", base.display());
    let snapshot = TokenStore::new()
        .mount(SourceToken::css_file("base", &base))
        .require(SPACE_3)
        .require(BORDER_3)
        .require(RADIUS_FULL)
        .require(BREAKPOINT_COMPACT)
        .require(OPACITY_4)
        .require(LAYER_MODAL)
        .require(DURATION_FAST)
        .require(EASING_STANDARD)
        .prepare()
        .expect("the real base.css must prepare");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
    assert_eq!(snapshot.get(BORDER_3).dp(), 3.0);
    assert_eq!(snapshot.get(RADIUS_FULL).dp(), 999.0);
    assert_eq!(snapshot.get(BREAKPOINT_COMPACT).dp(), 640.0);
    assert_eq!(snapshot.get(OPACITY_4).get(), 0.5);
    assert_eq!(snapshot.get(LAYER_MODAL).get(), 200.0);
    assert_eq!(snapshot.get(DURATION_FAST).ms(), 90.0);
    let easing = snapshot.get(EASING_STANDARD);
    assert_eq!(
        (easing.x1(), easing.y1(), easing.x2(), easing.y2()),
        (0.2, 0.0, 0.0, 1.0)
    );
}

/// 四份配色文件叠在基础主题上都能读取；真实 base.css 的七个排版角色与四个抬升等级
/// 都能解析，引用型颜色角色与字体角色按合并后的表追链。
#[test]
#[allow(clippy::too_many_lines)]
fn all_profiles_prepare_with_base_colors_and_composites() {
    let base = theme_path("base.css");
    // 当前 themes/*.css 尚未落盘 font.ui / font.mono；用与契约一致的内联字体角色源补齐，
    // 让真实 base.css 里的 type.* 与 elevation.* 复合值可以完整预热。
    let fonts = SourceToken::css_inline(
        "fonts",
        "smoke-fonts",
        r#":root {
            --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
            --font-mono: ["JetBrains Mono", "Noto Sans SC", "monospace"];
        }"#,
    );
    for profile in ["light.css", "dark.css", "light-high.css", "dark-high.css"] {
        let path = theme_path(profile);
        assert!(path.exists(), "missing theme file {}", path.display());
        let snapshot = TokenStore::new()
            .mount(SourceToken::css_file("base", &base))
            .mount(SourceToken::css_file(profile, &path))
            .mount(fonts.clone())
            .require(SPACE_3)
            .require(COLOR_CANVAS)
            .require(COLOR_SURFACE)
            .require(COLOR_RAISED)
            .require(COLOR_OVERLAY)
            .require(COLOR_MODAL)
            .require(COLOR_BORDER_SUBTLE)
            .require(COLOR_SHADOW_CONTACT)
            .require(COLOR_SHADOW_AMBIENT)
            .require(COLOR_TEXT_INVERSE)
            .require(COLOR_RING_OFFSET)
            .require(FONT_UI)
            .require(FONT_MONO)
            .require(TYPE_HEADING)
            .require(TYPE_TITLE)
            .require(TYPE_BODY)
            .require(TYPE_BODYSTRONG)
            .require(TYPE_LABEL)
            .require(TYPE_CAPTION)
            .require(TYPE_CODE)
            .require(ELEVATION_FLAT)
            .require(ELEVATION_RAISED)
            .require(ELEVATION_OVERLAY)
            .require(ELEVATION_MODAL)
            .prepare()
            .unwrap_or_else(|error| panic!("{profile} must prepare: {error}"));
        assert_eq!(snapshot.get(SPACE_3).dp(), 8.0, "{profile}");
        // color.text.inverse 与 color.focus.ringoffset 都引用 color.bg.surface。
        assert_eq!(
            snapshot.get(COLOR_TEXT_INVERSE),
            snapshot.get(COLOR_SURFACE),
            "{profile}"
        );
        assert_eq!(
            snapshot.get(COLOR_RING_OFFSET),
            snapshot.get(COLOR_SURFACE),
            "{profile}"
        );

        // 七个排版角色都能解析，并引用正确的字体角色。
        let body = snapshot.get(TYPE_BODY);
        assert_eq!(body.font_family, snapshot.get(FONT_UI), "{profile}");
        assert_eq!(body.font_size.dp(), 14.0, "{profile}");
        assert_eq!(body.line_height.dp(), 22.0, "{profile}");
        assert_eq!(body.font_weight.value(), 400, "{profile}");
        assert_eq!(body.tracking.dp(), 0.0, "{profile}");
        let code = snapshot.get(TYPE_CODE);
        assert_eq!(code.font_family, snapshot.get(FONT_MONO), "{profile}");
        assert_eq!(code.font_size.dp(), 13.0, "{profile}");
        assert_eq!(code.line_height.dp(), 20.0, "{profile}");
        for (token, font) in [
            (TYPE_HEADING, FONT_UI),
            (TYPE_TITLE, FONT_UI),
            (TYPE_BODY, FONT_UI),
            (TYPE_BODYSTRONG, FONT_UI),
            (TYPE_LABEL, FONT_UI),
            (TYPE_CAPTION, FONT_UI),
            (TYPE_CODE, FONT_MONO),
        ] {
            assert_eq!(
                snapshot.get(token).font_family,
                snapshot.get(font),
                "{profile}"
            );
        }

        // flat 没有阴影与边界；其余等级至少两层阴影并配对 profile 的表面与边界。
        let flat = snapshot.get(ELEVATION_FLAT);
        assert_eq!(flat.shadow.len(), 0, "{profile}");
        assert_eq!(flat.border, None, "{profile}");
        assert_eq!(flat.surface, snapshot.get(COLOR_CANVAS), "{profile}");

        let raised = snapshot.get(ELEVATION_RAISED);
        assert_eq!(raised.shadow.len(), 2, "{profile}");
        assert_eq!(raised.shadow[1].spread.dp(), -2.0, "{profile}");
        assert_eq!(
            raised.shadow[0].color,
            snapshot.get(COLOR_SHADOW_CONTACT),
            "{profile}"
        );
        assert_eq!(
            raised.shadow[1].color,
            snapshot.get(COLOR_SHADOW_AMBIENT),
            "{profile}"
        );
        assert_eq!(raised.surface, snapshot.get(COLOR_RAISED), "{profile}");
        assert_eq!(
            raised.border,
            Some(snapshot.get(COLOR_BORDER_SUBTLE)),
            "{profile}"
        );

        let overlay = snapshot.get(ELEVATION_OVERLAY);
        assert_eq!(overlay.shadow.len(), 2, "{profile}");
        assert_eq!(overlay.shadow[1].spread.dp(), -4.0, "{profile}");
        assert_eq!(overlay.surface, snapshot.get(COLOR_OVERLAY), "{profile}");
        assert_eq!(
            overlay.border,
            Some(snapshot.get(COLOR_BORDER_SUBTLE)),
            "{profile}"
        );

        let modal = snapshot.get(ELEVATION_MODAL);
        assert_eq!(modal.shadow.len(), 2, "{profile}");
        assert_eq!(modal.shadow[1].offset_y.dp(), 16.0, "{profile}");
        assert_eq!(modal.shadow[1].spread.dp(), -8.0, "{profile}");
        assert_eq!(modal.surface, snapshot.get(COLOR_MODAL), "{profile}");
        assert_eq!(
            modal.border,
            Some(snapshot.get(COLOR_BORDER_SUBTLE)),
            "{profile}"
        );
    }
}

/// 缺少主题文件时是挂载阶段错误，而不是读取错误。
#[test]
fn missing_theme_file_is_a_mount_error() {
    let error = TokenStore::new()
        .mount(SourceToken::css_file(
            "missing",
            theme_path("no-such-theme.css"),
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Mount);
    assert_eq!(error.source(), Some("missing"));
}
