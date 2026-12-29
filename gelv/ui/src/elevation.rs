//! 抬升与阴影的解析层（crate 私有）。
//!
//! 页面只能通过 [`crate::box_model::Box::elevation`] 选择语义等级 token；裸阴影、裸模糊、裸偏移
//! 和自定义贝塞尔式阴影都不公开。本模块把已预热主题快照里的 `elevation.*` 复合 token
//! （`gelv_token::Elevation`，字段见 tokens.md §3.7 与 elevation.md §2–§3）转换成绘制层用的值：
//! 每层的偏移/高斯标准差 σ/扩散（dp）、sRGB 带 alpha 颜色，以及配对的 surface 与可选 border 颜色。
//!
//! **错误与非法情形**：主题在 `gelv_theme` 的 prepare 阶段已经保证 `elevation.*` 是 `elevation(...)`
//! 复合值、字段齐全、`shadow` 是 `shadow-layer` 列表、`surface`/`border`/`color` 是颜色 token 引用并
//! 已解析成合法 `#RRGGBB`/`#RRGGBBAA`，`Length` 非负且有限、`SignedLength` 有限。因此这里正常路径
//! 不做失败返回；对超出 token 保证的非有限值做防御性清洗（归 0、blur 夹到 >= 0），颜色若意外越界
//! 则以角色 key 报出可读 panic，不静默夹取颜色。未登记/未预热的 token 按 `ThemeSnapshot::get` 的
//! 既有契约失败（编程错误），不做 fallback。

use gelv_token::{Color, Elevation, ThemeSnapshot, Token};

use crate::color::Srgb;

/// 解析后的单个外阴影层（dp 与 sRGB）。
///
/// `offset_x`/`offset_y`/`spread` 可正可负；`blur` 是高斯模糊的标准差 sigma（dp，>= 0）；
/// `color` 保留 alpha，合成按 sRGB 编码值 source-over。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShadowLayerSpec {
    /// 水平偏移（dp，可正可负）。
    pub(crate) offset_x: f64,
    /// 垂直偏移（dp，可正可负）。
    pub(crate) offset_y: f64,
    /// 高斯模糊标准差 sigma（dp，>= 0）。
    pub(crate) blur: f64,
    /// 模糊前向外扩张（正）或向内收缩（负）的长度（dp）。
    pub(crate) spread: f64,
    /// 阴影颜色（sRGB 带 alpha）。
    pub(crate) color: Srgb,
}

impl ShadowLayerSpec {
    /// 做防御性清洗后构造一层：非有限的偏移/σ/spread 归 0，负的 σ 夹到 0；允许负的偏移与 spread。
    ///
    /// token 转换器已经拒绝非有限值与负 blur，这里是绘制边界前的最后一道防线，保证 GPUI 收到
    /// 的长度总是有限且 σ 非负。
    pub(crate) fn sanitized(
        offset_x: f64,
        offset_y: f64,
        blur: f64,
        spread: f64,
        color: Srgb,
    ) -> Self {
        Self {
            offset_x: finite_or_zero(offset_x),
            offset_y: finite_or_zero(offset_y),
            blur: finite_or_zero(blur).max(0.0),
            spread: finite_or_zero(spread),
            color,
        }
    }
}

/// 解析后的抬升等级：配对表面、可选边界与阴影层列表（顺序与 token 一致）。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ResolvedElevation {
    /// 阴影层，顺序与 token 的 `shadow` 列表一致（列表顺序即绘制顺序，后列出的层叠在上面）。
    pub(crate) shadow: Vec<ShadowLayerSpec>,
    /// 配对的背景表面颜色（`color.bg.*` 角色解析后的 sRGB）。
    pub(crate) surface: Srgb,
    /// 可选边界颜色（`color.border.*` 角色解析后的 sRGB）；`None` 表示没有边界。
    pub(crate) border: Option<Srgb>,
}

/// 从已预热主题快照解析一个 elevation token。
///
/// `Token<Elevation>` 是编制期固定的四个标准等级句柄（`tokens::ELEVATION_FLAT/RAISED/OVERLAY/MODAL`），
/// 均属于 `Theme::prepare` 的必需语义角色。缺失或未预热按 `ThemeSnapshot::get` 既有契约失败。
#[must_use]
pub(crate) fn resolve(snapshot: &ThemeSnapshot, token: Token<Elevation>) -> ResolvedElevation {
    let elevation = snapshot.get(token);
    resolve_value(token.key(), &elevation)
}

/// 把 token 运行时已转换的 `Elevation` 转换成绘制值（含防御性清洗与颜色转换）。
fn resolve_value(key: &str, elevation: &Elevation) -> ResolvedElevation {
    let shadow = elevation
        .shadow
        .iter()
        .map(|layer| {
            ShadowLayerSpec::sanitized(
                layer.offset_x.dp(),
                layer.offset_y.dp(),
                layer.blur.dp(),
                layer.spread.dp(),
                srgb_from_color(layer.color, key),
            )
        })
        .collect();
    ResolvedElevation {
        shadow,
        surface: srgb_from_color(elevation.surface, key),
        border: elevation.border.map(|color| srgb_from_color(color, key)),
    }
}

/// 把 token 层的颜色转成绘制用 `Srgb`；十六进制解析已保证分量在 0..=1，意外越界时带角色 key 报错。
fn srgb_from_color(color: Color, key: &str) -> Srgb {
    Srgb::from_token(color).unwrap_or_else(|error| panic!("抬升角色 `{key}` 的颜色值非法：{error}"))
}

/// 非有限值归 0。
fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

/// 把阴影长度（dp）换算成 GPUI 窗口逻辑像素（不吸附物理像素）。
///
/// `app_scale = UiScale.effective / 系统 DPI`。GPUI 的 `BoxShadow` 长度是窗口逻辑像素，D3D11 路径
/// 在 `paint_drop_shadows` 里把 `blur_radius` 乘以 `scale_factor` 还原成物理像素（`window.rs`），
/// 所以 `dp × app_scale × 系统 DPI = dp × UiScale.effective`：阴影在 100%–200% 缩放下每次按逻辑
/// 单位重算，不缩放已栅格化的位图。偏移、σ 与 spread 都走这一条换算，不单独取整。
#[must_use]
pub(crate) fn shadow_logical_px(dp: f64, app_scale: f64) -> f32 {
    (finite_or_zero(dp) * app_scale) as f32
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    #[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::color;
    use crate::theme::Theme;
    use crate::tokens;

    /// 用仓库真实主题准备指定 profile。
    fn repository_theme(profile: ThemeProfile) -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备")
    }

    #[test]
    fn resolves_all_four_levels_with_paired_roles() {
        for profile in [
            ThemeProfile::Light,
            ThemeProfile::Dark,
            ThemeProfile::LightHigh,
            ThemeProfile::DarkHigh,
        ] {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let contact = color::resolve(snapshot, tokens::SHADOW_CONTACT);
            let ambient = color::resolve(snapshot, tokens::SHADOW_AMBIENT);

            // flat：无阴影、配对 canvas、无边界。
            let flat = resolve(snapshot, tokens::ELEVATION_FLAT);
            assert!(flat.shadow.is_empty(), "{profile}: flat 不得有阴影层");
            assert_eq!(flat.surface, color::resolve(snapshot, tokens::BG_CANVAS));
            assert_eq!(flat.border, None);

            // raised / overlay / modal：各两层，配对 surface 与 border，颜色与 token 角色一致。
            let levels = [
                (
                    tokens::ELEVATION_RAISED,
                    tokens::BG_RAISED,
                    (0.0, 1.0, 2.0, 0.0),
                    (0.0, 4.0, 12.0, -2.0),
                ),
                (
                    tokens::ELEVATION_OVERLAY,
                    tokens::BG_OVERLAY,
                    (0.0, 2.0, 4.0, 0.0),
                    (0.0, 8.0, 24.0, -4.0),
                ),
                (
                    tokens::ELEVATION_MODAL,
                    tokens::BG_MODAL,
                    (0.0, 4.0, 8.0, 0.0),
                    (0.0, 16.0, 48.0, -8.0),
                ),
            ];
            for (level, surface, contact_spec, ambient_spec) in levels {
                let resolved = resolve(snapshot, level);
                assert_eq!(
                    resolved.surface,
                    color::resolve(snapshot, surface),
                    "{profile}: {} 的配对 surface 不符",
                    level.key()
                );
                assert_eq!(
                    resolved.border,
                    Some(color::resolve(snapshot, tokens::BORDER_SUBTLE)),
                    "{profile}: {} 的配对 border 不符",
                    level.key()
                );
                assert_eq!(
                    resolved.shadow.len(),
                    2,
                    "{profile}: {} 应有两层阴影",
                    level.key()
                );
                let [first, second] = resolved.shadow.as_slice() else {
                    panic!("层数应为 2");
                };
                let expect_layer =
                    |layer: &ShadowLayerSpec, spec: (f64, f64, f64, f64), color: Srgb| {
                        assert!((layer.offset_x - spec.0).abs() < 1e-9);
                        assert!((layer.offset_y - spec.1).abs() < 1e-9);
                        assert!((layer.blur - spec.2).abs() < 1e-9);
                        assert!((layer.spread - spec.3).abs() < 1e-9);
                        assert_eq!(layer.color, color);
                    };
                // 顺序与 base.css 一致：contact 在前（先画），ambient 在后。
                expect_layer(first, contact_spec, contact);
                expect_layer(second, ambient_spec, ambient);
                // 颜色保留 alpha：阴影色来自带 alpha 的 color.shadow.* 角色。
                assert!(first.color.alpha() > 0.0 && first.color.alpha() < 1.0);
                assert!(second.color.alpha() > 0.0 && second.color.alpha() < 1.0);
            }
        }
    }

    #[test]
    fn sanitizes_non_finite_and_negative_values_defensively() {
        let color = Srgb::from_components(0.1, 0.2, 0.3, 0.4).expect("合法测试颜色");
        // 允许负的 offset 与 spread；只有 blur 被夹到非负。
        let negative = ShadowLayerSpec::sanitized(-3.0, -4.0, 2.0, -2.0, color);
        assert!((negative.offset_x + 3.0).abs() < 1e-9);
        assert!((negative.offset_y + 4.0).abs() < 1e-9);
        assert!((negative.blur - 2.0).abs() < 1e-9);
        assert!((negative.spread + 2.0).abs() < 1e-9);
        assert_eq!(negative.color, color);
        // 非有限偏移/spread 归 0，负或非有限 blur 归 0。
        let dirty =
            ShadowLayerSpec::sanitized(f64::NAN, f64::INFINITY, -5.0, f64::NEG_INFINITY, color);
        assert_eq!(dirty.offset_x, 0.0);
        assert_eq!(dirty.offset_y, 0.0);
        assert_eq!(dirty.blur, 0.0);
        assert_eq!(dirty.spread, 0.0);
        let nan_blur = ShadowLayerSpec::sanitized(0.0, 0.0, f64::NAN, 0.0, color);
        assert_eq!(nan_blur.blur, 0.0);
    }

    #[test]
    fn shadow_lengths_recompute_in_logical_units_across_scales() {
        // 系统 DPI 125%：有效 UiScale 1.0/1.25/1.5/2.0 对应应用缩放 0.8/1.0/1.2/1.6。
        let system_scale = 1.25_f64;
        for effective in [1.0_f64, 1.25, 1.5, 2.0] {
            let app_scale = effective / system_scale;
            let logical = shadow_logical_px(1.0, app_scale);
            // 交给 GPUI 的是逻辑像素；GPUI 再乘系统 DPI 回到物理像素 = 有效 UiScale。
            let physical_back = f64::from(logical) * system_scale;
            assert!((physical_back - effective).abs() < 1e-6, "{effective}");
        }
        // 非有限长度不会进入绘制。
        assert_eq!(shadow_logical_px(f64::NAN, 1.0), 0.0);
        assert_eq!(shadow_logical_px(f64::INFINITY, 1.0), 0.0);
    }
}
