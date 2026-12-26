//! 真实 `themes/` 集成：`CssAdapter` + `ThemeBundle::from_theme_dir` 读取 `base.css` 与四份配色。
//!
//! `themes/base.css` 已包含 `font.*` 字体角色（`font.ui` / `font.mono` / `font.emoji`），真实主题目录不带任何
//! 夹具即可四 profile 通过。`real_themes_prepare_with_inline_font_fixture` 仍用 inline CSS 夹具作为额外共享源，
//! 覆盖 `with_shared_source` 链路（夹具不改 `themes/`）。

use std::path::PathBuf;
use std::sync::Arc;

use gelv_theme::{
    ManifestValue, RoleIssue, RoleScope, ThemeBundle, ThemeError, ThemeProfile, ThemeSource,
};
use gelv_token::{CssAdapter, KvAdapter};

/// inline 字体夹具：只补 `font.*` 三组回退链，内容与字体选型无关。
const FONT_FIXTURE_CSS: &str = r#":root {
    --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
    --font-mono: ["JetBrains Mono", "Noto Sans SC", "monospace"];
    --font-emoji: ["Noto Color Emoji", "Segoe UI Emoji"];
}"#;

/// 仓库根下 `themes/` 的绝对路径。
fn themes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("themes")
}

/// 内置 CSS 适配器。
fn css_adapter() -> Arc<dyn KvAdapter> {
    Arc::new(CssAdapter)
}

/// `themes/base.css` 是否已经落盘 `font.*` 角色。
fn base_css_has_fonts() -> bool {
    let text =
        std::fs::read_to_string(themes_dir().join("base.css")).expect("themes/base.css must exist");
    // 只看声明（`--font-ui:`），因为 `type.*` 的 `var(--font-ui)` 引用也会出现在 base.css 里。
    text.contains("--font-ui:") && text.contains("--font-mono:") && text.contains("--font-emoji:")
}

/// 取清单里某个颜色角色的 `#rrggbbaa`。
fn color_hex(theme: &gelv_theme::PreparedTheme, key: &str) -> String {
    match theme
        .manifest()
        .token(key)
        .unwrap_or_else(|| panic!("{key} must be exported"))
        .value()
    {
        ManifestValue::Color { hex } => hex.clone(),
        other => panic!("{key} must export as a color, got {other:?}"),
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn real_themes_prepare_with_inline_font_fixture() {
    let dir = themes_dir();
    for name in [
        "base.css",
        "light.css",
        "dark.css",
        "light-high.css",
        "dark-high.css",
    ] {
        assert!(dir.join(name).exists(), "missing theme file {name}");
    }
    let adapter = css_adapter();
    let fonts = ThemeSource::css_inline("fonts-fixture", "fonts-fixture.css", FONT_FIXTURE_CSS);
    let bundle = ThemeBundle::from_theme_dir(&dir, &adapter).with_shared_source(fonts);
    assert_eq!(bundle.shared_sources().len(), 1);
    let catalog = bundle
        .prepare_all()
        .expect("real themes must prepare with the inline font fixture");
    assert_eq!(catalog.iter().count(), 4);

    for profile in ThemeProfile::ALL {
        let theme = catalog.get(profile).expect("profile is prepared");
        // 106 个角色全部导出，没有待接入角色。
        assert_eq!(theme.manifest().tokens().len(), 106, "profile {profile}");
        assert_eq!(theme.manifest().pending().len(), 0);
        assert!(theme.manifest().is_complete());
        // 语义规则全部通过，实际评估 24 条。
        assert!(
            theme.semantics_report().is_ok(),
            "profile {profile}: {}",
            theme.semantics_report()
        );
        assert_eq!(theme.semantics_report().checked(), 24);
        // 改名残留检查通过：真实 CSS 的引用（含 var 别名、elevation 与 text-style 字段）都已登记。
        assert!(
            theme.reference_report().is_ok(),
            "profile {profile}: {}",
            theme.reference_report()
        );
        assert!(theme.reference_report().checked() >= 20);
        // 真实配色通过完整对比度矩阵。
        let contrast = theme.contrast_report();
        assert!(contrast.is_ok(), "profile {profile}: {contrast}");
        assert_eq!(contrast.checks().len(), 265);
        assert_eq!(contrast.exempt_count(), 13);
        assert_eq!(contrast.failure_count(), 0);

        // 字体栈来自 inline 夹具并通过共享源导出。
        assert_eq!(
            theme.manifest().token("font.ui").expect("font.ui").value(),
            &ManifestValue::FontStack {
                families: vec![
                    "Inter".to_owned(),
                    "Noto Sans SC".to_owned(),
                    "sans-serif".to_owned(),
                ]
            }
        );
        // 排版角色来自真实 base.css 的 text-style 复合值，字体引用解析到夹具的 FontStack。
        match theme
            .manifest()
            .token("type.body")
            .expect("type.body")
            .value()
        {
            ManifestValue::TextStyle {
                font_family,
                font_size,
                font_weight,
                line_height,
                tracking,
            } => {
                assert_eq!(
                    font_family,
                    &vec![
                        "Inter".to_owned(),
                        "Noto Sans SC".to_owned(),
                        "sans-serif".to_owned(),
                    ]
                );
                assert!(*font_size > 0.0);
                assert!(*line_height >= *font_size);
                assert!((1..=1000).contains(font_weight));
                assert!(tracking.is_finite());
            }
            other => panic!("type.body must export as a text-style, got {other:?}"),
        }
        match theme
            .manifest()
            .token("type.code")
            .expect("type.code")
            .value()
        {
            ManifestValue::TextStyle { font_family, .. } => assert_eq!(
                font_family,
                &vec![
                    "JetBrains Mono".to_owned(),
                    "Noto Sans SC".to_owned(),
                    "monospace".to_owned(),
                ]
            ),
            other => panic!("type.code must export as a text-style, got {other:?}"),
        }

        // 抬升配方来自真实 base.css：raised/overlay/modal 至少两层阴影，surface 与配对角色颜色一致。
        for (key, surface_role) in [
            ("elevation.raised", "color.bg.raised"),
            ("elevation.overlay", "color.bg.overlay"),
            ("elevation.modal", "color.bg.modal"),
        ] {
            match theme
                .manifest()
                .token(key)
                .unwrap_or_else(|| panic!("{key} must be exported"))
                .value()
            {
                ManifestValue::Elevation {
                    shadow,
                    surface,
                    border,
                } => {
                    assert!(shadow.len() >= 2, "{key} needs at least two shadow layers");
                    assert_eq!(surface, &color_hex(theme, surface_role));
                    assert!(
                        border.is_some(),
                        "{key} pairs with color.border.subtle in themes/base.css"
                    );
                    for layer in shadow {
                        assert_eq!(layer.color.len(), 9, "shadow color must be #rrggbbaa");
                        assert!(layer.blur >= 0.0);
                    }
                }
                other => panic!("{key} must export as an elevation, got {other:?}"),
            }
        }
        match theme
            .manifest()
            .token("elevation.flat")
            .expect("elevation.flat")
            .value()
        {
            ManifestValue::Elevation {
                shadow,
                surface,
                border,
            } => {
                assert_eq!(shadow.len(), 0, "flat has no shadow layers");
                assert_eq!(surface, &color_hex(theme, "color.bg.canvas"));
                assert!(border.is_none(), "flat omits its border in themes/base.css");
            }
            other => panic!("elevation.flat must export as an elevation, got {other:?}"),
        }
        // 导出的颜色值与快照一致（清单来自已预热快照）。
        let canvas = theme
            .snapshot()
            .get(gelv_token::Token::<gelv_token::Color>::new(
                "color.bg.canvas",
            ));
        assert_eq!(
            color_hex(theme, "color.bg.canvas"),
            gelv_theme::Srgb::from_color(canvas).to_hex()
        );
    }
}

#[test]
fn real_themes_without_font_fixture_reflect_font_status() {
    let adapter = css_adapter();
    let bundle = ThemeBundle::from_theme_dir(themes_dir(), &adapter);
    if base_css_has_fonts() {
        // font.* 已落盘：真实主题目录本身就能四 profile 全部通过，不再需要任何夹具。
        let catalog = bundle
            .prepare_all()
            .expect("real themes must prepare without the font fixture");
        for profile in ThemeProfile::ALL {
            let theme = catalog.get(profile).expect("profile is prepared");
            assert_eq!(theme.manifest().tokens().len(), 106);
            assert!(theme.manifest().is_complete());
            assert!(theme.contrast_report().is_ok());
            assert!(theme.semantics_report().is_ok());
        }
    } else {
        // 若检出尚未落盘 font.*：真实主题目录只缺三个字体角色；其余角色、引用扫描没有问题。
        let error = bundle
            .prepare(ThemeProfile::Light)
            .expect_err("font.* are not in themes/base.css yet");
        match error {
            ThemeError::Roles(report) => {
                let missing: Vec<&str> = report
                    .issues()
                    .iter()
                    .map(|issue| match issue {
                        RoleIssue::Missing { key, scope, .. } => {
                            assert_eq!(*scope, RoleScope::Shared);
                            *key
                        }
                        other => panic!("unexpected role issue: {other}"),
                    })
                    .collect();
                assert_eq!(missing, vec!["font.emoji", "font.mono", "font.ui"]);
                assert_eq!(report.len(), 3);
            }
            other => panic!("expected only missing font roles, got: {other}"),
        }
    }
}
