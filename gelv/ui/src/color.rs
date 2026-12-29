//! sRGB 颜色值、source-over 合成与 WCAG 辅助（crate 私有）。
//!
//! 颜色模型与 [color-surfaces.md](../../../docs/design/liyunian-gelv/color-surfaces.md) §2 一致：
//! 值是带 alpha 的 sRGB，四个分量归一化到 `0.0..=1.0`；混合在 **sRGB 编码值** 上做 source-over，
//! 不转线性空间、不做亮度变换。这个模块只服务 crate 内部的绘制、状态层与测试；页面和公共样式面
//! 仍然只接收 `Token<Color>`，不导出裸颜色、合成结果或调色板。
//!
//! 这里不复制 `gelv-theme` 的完整对比度矩阵：只提供相对亮度与对比度的单点算法，
//! 供状态层实现与像素/数值测试使用。

// 合成与 WCAG 辅助是状态层运行时与测试共用的实现；当前切片还没有状态层的生产调用点，
// 由模块统一放行 dead_code，避免每个辅助上散落 allow。
#![allow(dead_code)]

use gelv_token::{Color, ThemeSnapshot, Token};

use crate::UiError;

/// sRGB（带 alpha）颜色值，四个分量归一化到 `0.0..=1.0`。
///
/// `gelv_token::Color` 是主题数据里的颜色值类型；`Srgb` 是绘制层与状态层实际参与合成的值。
/// 进入绘制的分量必须有限且落在 `0.0..=1.0`，越界直接报错，不夹取。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Srgb {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

impl Srgb {
    /// 用归一化分量构造并校验 sRGB 值；非有限或越界分量直接报错。
    pub(crate) fn from_components(
        red: f64,
        green: f64,
        blue: f64,
        alpha: f64,
    ) -> Result<Self, UiError> {
        for (name, value) in [
            ("red", red),
            ("green", green),
            ("blue", blue),
            ("alpha", alpha),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(UiError::new(format!(
                    "sRGB 分量 {name} 必须是 0.0..=1.0 内的有限数，收到 {value}"
                )));
            }
        }
        Ok(Self {
            red,
            green,
            blue,
            alpha,
        })
    }

    /// 从已解析的 token 颜色转换；`0.0..=1.0` 约束在这里再次校验，不静默夹取。
    pub(crate) fn from_token(color: Color) -> Result<Self, UiError> {
        Self::from_components(color.r(), color.g(), color.b(), color.a())
    }

    /// 红色分量（sRGB 编码值，`0.0..=1.0`）。
    #[must_use]
    pub(crate) const fn red(self) -> f64 {
        self.red
    }

    /// 绿色分量（sRGB 编码值，`0.0..=1.0`）。
    #[must_use]
    pub(crate) const fn green(self) -> f64 {
        self.green
    }

    /// 蓝色分量（sRGB 编码值，`0.0..=1.0`）。
    #[must_use]
    pub(crate) const fn blue(self) -> f64 {
        self.blue
    }

    /// 透明度分量（`0.0..=1.0`）。
    #[must_use]
    pub(crate) const fn alpha(self) -> f64 {
        self.alpha
    }

    /// 把 `self` 作为前景，按 sRGB 编码值上的 source-over 叠到 `backdrop` 上。
    ///
    /// 不透明底色（`backdrop.alpha == 1`）时就是 color-surfaces §2 的
    /// `out = src * a + dst * (1 - a)`；底色自己也带 alpha 时按 Porter–Duff source-over 的
    /// 一般形式求未预乘的结果：`a_out = a_src + a_dst * (1 - a_src)`，
    /// `rgb_out = (rgb_src * a_src + rgb_dst * a_dst * (1 - a_src)) / a_out`。
    #[must_use]
    pub(crate) fn over(self, backdrop: Self) -> Self {
        let source_alpha = self.alpha;
        let backdrop_alpha = backdrop.alpha;
        let out_alpha = source_alpha + backdrop_alpha * (1.0 - source_alpha);
        if out_alpha <= 0.0 {
            // 前景与底色全透明：按 source-over 的定义结果是全透明黑。
            return Self {
                red: 0.0,
                green: 0.0,
                blue: 0.0,
                alpha: 0.0,
            };
        }
        let blend = |source: f64, backdrop: f64| {
            (source * source_alpha + backdrop * backdrop_alpha * (1.0 - source_alpha)) / out_alpha
        };
        Self {
            red: blend(self.red, backdrop.red),
            green: blend(self.green, backdrop.green),
            blue: blend(self.blue, backdrop.blue),
            alpha: out_alpha,
        }
    }

    /// 按从下到上的顺序把 `layers` 依次叠到 `backdrop` 上（后面的层盖在前面的层之上）。
    ///
    /// 状态层组合（selected 之后叠 hover/pressed）与阴影/半透明层叠加都走这一条路径，
    /// 不在调用点重复书写 source-over 公式。
    #[must_use]
    pub(crate) fn over_layers(backdrop: Self, layers: impl IntoIterator<Item = Self>) -> Self {
        layers
            .into_iter()
            .fold(backdrop, |current, layer| layer.over(current))
    }

    /// WCAG 2.x 相对亮度（只看 RGB；带 alpha 的颜色必须先合成到实际底色）。
    #[must_use]
    pub(crate) fn relative_luminance(self) -> f64 {
        0.2126 * linear_channel(self.red)
            + 0.7152 * linear_channel(self.green)
            + 0.0722 * linear_channel(self.blue)
    }

    /// WCAG 2.x 对比度 `(L亮 + 0.05) / (L暗 + 0.05)`。
    ///
    /// `background` 必须是已经合成到最终表面上的不透明底色；`foreground` 可以带 alpha，
    /// 会先按 source-over 叠到 `background` 上再比较亮度。
    #[must_use]
    pub(crate) fn contrast_ratio(foreground: Self, background: Self) -> f64 {
        let flattened = foreground.over(background);
        let foreground_luminance = flattened.relative_luminance();
        let background_luminance = background.relative_luminance();
        let lighter = foreground_luminance.max(background_luminance);
        let darker = foreground_luminance.min(background_luminance);
        (lighter + 0.05) / (darker + 0.05)
    }

    /// 量化为 8 位 RGBA 通道（每通道 `round(分量 × 255)`），供像素探针与测试期望使用。
    #[must_use]
    pub(crate) fn to_rgba8(self) -> [u8; 4] {
        let channel = |value: f64| (value * 255.0).round() as u8;
        [
            channel(self.red),
            channel(self.green),
            channel(self.blue),
            channel(self.alpha),
        ]
    }
}

/// WCAG 2.x 的 sRGB 线性化：编码值 `<= 0.04045` 用线性段，其余用幂函数段。
fn linear_channel(encoded: f64) -> f64 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// 经已预热快照解析语义颜色角色，返回绘制与合成用的 `Srgb`。
///
/// 缺失或未预热的角色按 `ThemeSnapshot::get` 的既有契约直接失败；数值越界（token 的十六进制
/// 解析已经保证不会发生）在这里给出带角色 key 的可读错误，不静默夹取。
#[must_use]
pub(crate) fn resolve(snapshot: &ThemeSnapshot, token: Token<Color>) -> Srgb {
    Srgb::from_token(snapshot.get(token))
        .unwrap_or_else(|error| panic!("主题角色 `{}` 的颜色值非法：{error}", token.key()))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    #[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::theme::Theme;
    use crate::tokens;

    /// 断言两个浮点数在约定容差内相等，避免测试依赖浮点精确相等。
    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-12,
            "期望 {expected}，实际 {actual}"
        );
    }

    /// 从十六进制字面量构造测试颜色（非法字面量直接让测试失败）。
    fn hex(text: &str) -> Srgb {
        Srgb::from_token(Color::from_hex(text).expect("测试字面量必须是合法颜色"))
            .expect("合法十六进制颜色必须能转成 Srgb")
    }

    /// 从分量构造测试颜色；测试只传合法值。
    fn rgba(red: f64, green: f64, blue: f64, alpha: f64) -> Srgb {
        Srgb::from_components(red, green, blue, alpha).expect("测试分量必须在 0..=1 内")
    }

    /// 用仓库真实主题准备指定 profile。
    fn repository_theme(profile: ThemeProfile) -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备")
    }

    #[test]
    fn token_conversion_preserves_normalized_components() {
        let orange = hex("#ff8000");
        assert_close(orange.red(), 1.0);
        assert_close(orange.green(), 128.0 / 255.0);
        assert_close(orange.blue(), 0.0);
        assert_close(orange.alpha(), 1.0);

        let translucent = hex("#10203040");
        assert_close(translucent.red(), 16.0 / 255.0);
        assert_close(translucent.green(), 32.0 / 255.0);
        assert_close(translucent.blue(), 48.0 / 255.0);
        assert_close(translucent.alpha(), 64.0 / 255.0);
        assert_eq!(translucent.to_rgba8(), [16, 32, 48, 64]);
    }

    #[test]
    fn invalid_components_are_rejected_instead_of_clamped() {
        for bad in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let error =
                Srgb::from_components(bad, 0.5, 0.5, 1.0).expect_err("越界或非有限分量必须报错");
            assert!(
                error.message().contains("sRGB 分量 red"),
                "错误消息: {error}"
            );
            let error =
                Srgb::from_components(0.5, 0.5, 0.5, bad).expect_err("越界或非有限 alpha 必须报错");
            assert!(
                error.message().contains("sRGB 分量 alpha"),
                "错误消息: {error}"
            );
        }
        let error =
            Srgb::from_components(0.5, bad_value(), 0.5, 1.0).expect_err("越界绿色分量必须报错");
        assert!(
            error.message().contains("sRGB 分量 green"),
            "错误消息: {error}"
        );
        let error =
            Srgb::from_components(0.5, 0.5, bad_value(), 1.0).expect_err("越界蓝色分量必须报错");
        assert!(
            error.message().contains("sRGB 分量 blue"),
            "错误消息: {error}"
        );
    }

    /// 测试用的越界通道值。
    fn bad_value() -> f64 {
        -1.0
    }

    #[test]
    fn source_over_matches_srgb_formula_on_opaque_backdrop() {
        let white = hex("#ffffff");
        let black_half = rgba(0.0, 0.0, 0.0, 0.5);
        let blended = black_half.over(white);
        for channel in [blended.red(), blended.green(), blended.blue()] {
            assert_close(channel, 0.5);
        }
        assert_close(blended.alpha(), 1.0);
        assert_eq!(blended.to_rgba8(), [128, 128, 128, 255]);

        // 完全透明的前景不改变底色；完全不透明的前景完全盖住底色。
        let transparent = rgba(1.0, 0.0, 0.0, 0.0);
        assert_close(transparent.over(white).red(), 1.0);
        assert_close(transparent.over(white).green(), 1.0);
        assert_close(white.over(hex("#000000")).red(), 1.0);

        // 带色相的半透明层：红色 25% 叠在蓝色上。
        let red_quarter = rgba(1.0, 0.0, 0.0, 0.25);
        let blue = rgba(0.0, 0.0, 1.0, 1.0);
        let mixed = red_quarter.over(blue);
        assert_close(mixed.red(), 0.25);
        assert_close(mixed.green(), 0.0);
        assert_close(mixed.blue(), 0.75);
        assert_close(mixed.alpha(), 1.0);
    }

    #[test]
    fn source_over_handles_translucent_backdrop() {
        let source = rgba(1.0, 0.0, 0.0, 0.5);
        let backdrop = rgba(0.0, 0.0, 1.0, 0.5);
        let out = source.over(backdrop);
        assert_close(out.alpha(), 0.75);
        assert_close(out.red(), 2.0 / 3.0);
        assert_close(out.green(), 0.0);
        assert_close(out.blue(), 1.0 / 3.0);
        // 两层全透明得到全透明黑，不留 NaN。
        let empty = rgba(0.0, 0.0, 0.0, 0.0).over(rgba(0.0, 0.0, 0.0, 0.0));
        assert_close(empty.alpha(), 0.0);
        assert_close(empty.red(), 0.0);
    }

    #[test]
    fn over_layers_applies_bottom_to_top_and_order_matters() {
        let backdrop = hex("#fbfaf8");
        let selected = rgba(0.176, 0.357, 0.722, 0.12);
        let hover = rgba(0.114, 0.106, 0.094, 0.08);
        let pressed = rgba(0.114, 0.106, 0.094, 0.12);
        let combined = Srgb::over_layers(backdrop, [selected, hover, pressed]);
        let manual = pressed.over(hover.over(selected.over(backdrop)));
        assert_close(combined.red(), manual.red());
        assert_close(combined.green(), manual.green());
        assert_close(combined.blue(), manual.blue());
        assert_close(combined.alpha(), manual.alpha());
        let reversed = Srgb::over_layers(backdrop, [pressed, hover, selected]);
        assert!((combined.red() - reversed.red()).abs() > 1e-6);
        // 空层列表就是底色本身。
        let unchanged = Srgb::over_layers(backdrop, []);
        assert_close(unchanged.red(), backdrop.red());
        assert_close(unchanged.alpha(), backdrop.alpha());
    }

    #[test]
    fn wcag_relative_luminance_matches_primary_reference_values() {
        assert_close(hex("#ffffff").relative_luminance(), 1.0);
        assert_close(hex("#000000").relative_luminance(), 0.0);
        assert_close(hex("#ff0000").relative_luminance(), 0.2126);
        assert_close(hex("#00ff00").relative_luminance(), 0.7152);
        assert_close(hex("#0000ff").relative_luminance(), 0.0722);
    }

    #[test]
    fn contrast_ratio_uses_wcag_formula_and_composites_foreground_alpha() {
        let white = hex("#ffffff");
        let black = hex("#000000");
        assert_close(Srgb::contrast_ratio(white, black), 21.0);
        assert_close(Srgb::contrast_ratio(black, white), 21.0);
        let grey = hex("#767676");
        assert!((Srgb::contrast_ratio(grey, white) - 4.541).abs() < 0.002);
        // 半透明黑的前景先叠到白底上再计算，等于 50% 灰对白底的结果。
        let half_black = rgba(0.0, 0.0, 0.0, 0.5);
        let composited = half_black.over(white);
        assert_close(
            Srgb::contrast_ratio(half_black, white),
            Srgb::contrast_ratio(composited, white),
        );
        assert!(Srgb::contrast_ratio(half_black, white) > 3.9);
        assert!(Srgb::contrast_ratio(half_black, white) < 4.0);
    }

    #[test]
    fn resolve_reads_real_theme_roles_through_snapshot() {
        for profile in [
            ThemeProfile::Light,
            ThemeProfile::Dark,
            ThemeProfile::LightHigh,
            ThemeProfile::DarkHigh,
        ] {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let canvas = resolve(snapshot, tokens::BG_CANVAS);
            let direct =
                Srgb::from_token(snapshot.get(tokens::BG_CANVAS)).expect("token 颜色必须合法");
            assert_close(canvas.red(), direct.red());
            assert_close(canvas.green(), direct.green());
            assert_close(canvas.blue(), direct.blue());
            assert_close(canvas.alpha(), 1.0);
            let hover = resolve(snapshot, tokens::STATE_HOVER);
            assert!(
                hover.alpha() > 0.0 && hover.alpha() < 1.0,
                "{profile} 的状态层必须半透明"
            );
        }
        let light = repository_theme(ThemeProfile::Light);
        assert_eq!(
            resolve(light.snapshot(), tokens::BG_CANVAS).to_rgba8(),
            [0xf2, 0xf0, 0xeb, 0xff]
        );
    }
}
