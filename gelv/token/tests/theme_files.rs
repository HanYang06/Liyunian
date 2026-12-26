//! 用仓库里真实的 `themes/*.css` 做只读冒烟：CSS 适配器能读取现有标量主题。
#![allow(clippy::float_cmp)]

use std::path::PathBuf;

use gelv_token::{Color, Duration, Easing, Length, Number, SourceToken, Stage, Token, TokenStore};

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
const COLOR_TEXT_INVERSE: Token<Color> = Token::new("color.text.inverse");
const COLOR_RING_OFFSET: Token<Color> = Token::new("color.focus.ringoffset");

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

/// 四份配色文件叠在基础主题上都能读取；引用型角色按合并后的表解析。
#[test]
fn all_color_profiles_prepare_with_base() {
    let base = theme_path("base.css");
    for profile in ["light.css", "dark.css", "light-high.css", "dark-high.css"] {
        let path = theme_path(profile);
        assert!(path.exists(), "missing theme file {}", path.display());
        let snapshot = TokenStore::new()
            .mount(SourceToken::css_file("base", &base))
            .mount(SourceToken::css_file(profile, &path))
            .require(SPACE_3)
            .require(COLOR_CANVAS)
            .require(COLOR_SURFACE)
            .require(COLOR_TEXT_INVERSE)
            .require(COLOR_RING_OFFSET)
            .prepare()
            .unwrap_or_else(|error| panic!("{profile} must prepare: {error}"));
        assert_eq!(snapshot.get(SPACE_3).dp(), 8.0, "{profile}");
        let _ = snapshot.get(COLOR_CANVAS);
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
