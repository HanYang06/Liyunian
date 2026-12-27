//! 陈列室代表性前景/背景组合的对比度自动检查（四 profile，纯 CPU）。
//!
//! 复用 `gelv_theme` 的对比度检查（`prepare` 的 `contrast_report`）+ `Srgb::contrast_ratio`：
//! 主题自身的状态/表面组合由 prepare 自检；这里另外锁定陈列室里 Text/Icon/Button 实际使用的
//! 代表性组合（常规 ≥ 4.5:1、高对比 ≥ 7:1，与 icon-set / color-surfaces 的必要图形口径一致）。

use gelv_gallery::catalog::COLOR_ROLES;
use gelv_gallery::scene::PROFILES;
use gelv_gallery::theme_loader::prepare_theme;
use gelv_theme::{Srgb, ThemeProfile};
use gelv_ui::tokens;

#[test]
fn gallery_representative_pairs_meet_contrast_in_all_profiles() {
    for profile in PROFILES {
        let theme = prepare_theme(profile).expect("仓库真实主题必须能准备");
        let report = theme.contrast_report();
        assert!(
            report.is_ok(),
            "{profile:?} 主题 prepare 对比度自检未通过（失败 {} 项）",
            report.failure_count()
        );
        assert_eq!(report.failure_count(), 0, "{profile:?} 对比度自检失败数");
        let high = matches!(profile, ThemeProfile::LightHigh | ThemeProfile::DarkHigh);
        let threshold = if high { 7.0 } else { 4.5 };
        let pairs = [
            (tokens::TEXT_PRIMARY, tokens::BG_CANVAS),
            (tokens::TEXT_PRIMARY, tokens::BG_SURFACE),
            (tokens::TEXT_SECONDARY, tokens::BG_CANVAS),
            (tokens::TEXT_SECONDARY, tokens::BG_SURFACE),
            (tokens::TEXT_MUTED, tokens::BG_CANVAS),
            (tokens::TEXT_MUTED, tokens::BG_SURFACE),
            (tokens::TEXT_DANGER, tokens::BG_CANVAS),
            (tokens::TEXT_DANGER, tokens::BG_SURFACE),
            (tokens::TEXT_ONACCENT, tokens::ACCENT_DEFAULT),
            (tokens::TEXT_ONACCENT, tokens::DANGER_DEFAULT),
        ];
        for (foreground, background) in pairs {
            let ratio = Srgb::from_color(theme.snapshot().get(foreground))
                .contrast_ratio(Srgb::from_color(theme.snapshot().get(background)));
            assert!(
                ratio + 1e-9 >= threshold,
                "{profile:?}：{} on {} 对比度 {ratio:.2} < {threshold}",
                foreground.key(),
                background.key()
            );
        }
    }
}

#[test]
fn color_catalog_matches_the_42_standard_roles() {
    assert_eq!(COLOR_ROLES.len(), 42);
    let mut keys: Vec<&str> = COLOR_ROLES.iter().map(|(key, _)| *key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 42, "颜色角色 key 不得重复");
    assert!(keys.contains(&"bg.canvas"));
    assert!(keys.contains(&"text.onaccent"));
    assert!(keys.contains(&"shadow.ambient"));
    let theme = prepare_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备");
    // 每个颜色角色都能在当前 profile 的已预热快照里取到值（不 panic）。
    for (_, token) in COLOR_ROLES {
        let _ = theme.snapshot().get(token);
    }
}
