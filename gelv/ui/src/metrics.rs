//! 度量换算：有效 UiScale、逻辑单位、物理像素网格与取整。
//!
//! 只有一个有效缩放 `UiScale`，它把 token 的 dp 值换算成物理像素：
//! `物理像素 = 逻辑值 dp × UiScale.effective`。宿主把系统 DPI 缩放（GPUI 窗口的
//! `scale_factor()`）与应用缩放合成后传入；格律内部只认这一个有效值
//! （见 [theme-metrics.md](../../../docs/design/liyunian-gelv/theme-metrics.md) §4）。
//!
//! 因为 GPUI 的逻辑坐标系已经扣除了系统 DPI，适配器把 dp 画到窗口上时使用
//! `应用缩放 = UiScale.effective / 系统 DPI`：`窗口逻辑像素 = dp × 应用缩放`，
//! `物理像素 = 窗口逻辑像素 × 系统 DPI = dp × UiScale.effective`。
//! 布局断点比较也使用换算后的有效 dp：`有效 dp = 窗口逻辑宽度 / 应用缩放`。
//!
//! # 唯一的一套取整与吸附实现
//!
//! 布局全程使用 f64 dp，不逐步取整；取整只发生在绘制边界。下面这组 `pub(crate)` 方法
//! 是渲染上下文（`contract::RenderContext`）与适配层共同调用的唯一实现：
//! - `physical_px`：dp → 物理像素（不取整）；
//! - `snap_len`：长度取整到物理像素（`round`，半值远离零）；`snap_rect` 把矩形四条边分别
//!   取整后求宽高，避免逐边累加误差；
//! - `border_px`：配置了边框时的线宽物理像素，**至少 1 物理像素**；
//! - `hairline_px`：`border.hairline` 的保留语义，永远恰好 1 物理像素，不是固定 dp；
//! - `radius_px`：圆角先取整再夹到 `min(宽, 高) / 2`（物理像素），完全圆不会溢出盒尺寸；
//! - `to_logical`：物理像素换回 GPUI 窗口逻辑像素（除以系统 DPI）。
//!
//! 这些方法都不读窗口、不接事件；宿主在 DPI / 应用缩放变化后只需要调用公开的
//! [`UiScale::recompute`] 得到新的有效缩放，再整窗重建布局约束。

use crate::UiError;
use crate::geometry::{Rect, Size};

/// token dp 到物理像素的单一有效缩放。
///
/// `UiScale` 是不可变值：它是系统 DPI 缩放与应用缩放（系统 DPI × 应用缩放）。
/// 典型取值：100% → 1.0，125% → 1.25，150% → 1.5，200% → 2.0。v0 保证
/// 100%–200% 可测；`new` 只拒绝非有限或非正数，不限制上限，方便测试显式指定。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiScale(f64);

impl UiScale {
    /// 100% 缩放：1dp 对应 1 物理像素。
    pub const ONE: Self = Self(1.0);

    /// 用有效缩放构造 `UiScale`（`effective` 是 dp 到物理像素的倍数）。
    ///
    /// # Errors
    ///
    /// 非有限或非正数返回 [`UiError`]。
    pub fn new(effective: f32) -> Result<Self, UiError> {
        let effective = f64::from(effective);
        if !effective.is_finite() || effective <= 0.0 {
            return Err(UiError::new(format!(
                "UiScale 必须是有限正数，收到 {effective}"
            )));
        }
        Ok(Self(effective))
    }

    /// 由系统 DPI 缩放与应用缩放合成有效 `UiScale`（`system_dpi × app_scale`）。
    ///
    /// `system_dpi` 是 GPUI 窗口的 `scale_factor()`（如 125% 显示为 1.25）；
    /// `app_scale` 是宿主选择的应用缩放（如 1.0 / 1.25 / 1.5 / 2.0）。
    ///
    /// # Errors
    ///
    /// 任一参数非有限或非正数，或乘积越界时返回 [`UiError`]。
    pub fn from_app_scale(system_dpi: f32, app_scale: f32) -> Result<Self, UiError> {
        let system = f64::from(system_dpi);
        let app = f64::from(app_scale);
        if !system.is_finite() || system <= 0.0 {
            return Err(UiError::new(format!(
                "系统 DPI 缩放必须是有限正数，收到 {system_dpi}"
            )));
        }
        if !app.is_finite() || app <= 0.0 {
            return Err(UiError::new(format!(
                "应用缩放必须是有限正数，收到 {app_scale}"
            )));
        }
        Self::new((system * app) as f32)
    }

    /// 系统 DPI 或应用缩放变化后重算有效 `UiScale`（纯数值 helper，不接窗口事件）。
    ///
    /// `previous_system_dpi` 是变化前的系统 DPI 缩放，用来从当前有效缩放反推应用缩放：
    /// `应用缩放 = self.effective / previous_system_dpi`。`new_system_dpi` 是变化后的系统 DPI；
    /// `app_scale_override` 为 `None` 时保留原应用缩放（例如窗口移到另一台显示器），
    /// 为 `Some(scale)` 时改用新的应用缩放（例如宿主切换缩放档位）。结果是
    /// `新有效 UiScale = new_system_dpi × 新应用缩放`。重算只是数值：调用方得到新值后
    /// 整窗重建布局约束，不在这里监听 `WM_DPICHANGED` 或宿主的缩放菜单。
    ///
    /// # Errors
    ///
    /// `previous_system_dpi`、`new_system_dpi` 或 `app_scale_override` 非有限或非正数，
    /// 或新有效缩放越界时返回 [`UiError`]。
    pub fn recompute(
        self,
        previous_system_dpi: f32,
        new_system_dpi: f32,
        app_scale_override: Option<f32>,
    ) -> Result<Self, UiError> {
        let previous_system = f64::from(previous_system_dpi);
        if !previous_system.is_finite() || previous_system <= 0.0 {
            return Err(UiError::new(format!(
                "变化前的系统 DPI 缩放必须是有限正数，收到 {previous_system_dpi}"
            )));
        }
        let app_scale = match app_scale_override {
            // 保留原应用缩放：有效缩放 / 原系统 DPI。
            None => self.effective_f64() / previous_system,
            // 应用缩放由宿主直接给出。
            Some(scale) => f64::from(scale),
        };
        Self::from_app_scale(new_system_dpi, app_scale as f32)
    }

    /// 有效缩放倍数：dp × effective = 物理像素。
    #[must_use]
    pub fn effective(self) -> f32 {
        self.0 as f32
    }

    /// 有效缩放的 f64 形式（适配器与几何换算内部使用）。
    #[must_use]
    pub(crate) const fn effective_f64(self) -> f64 {
        self.0
    }

    /// 在给定系统 DPI 下，应用缩放是多少（`effective / system_dpi`）。
    #[must_use]
    pub fn app_scale(self, system_dpi: f32) -> f32 {
        if system_dpi > 0.0 {
            (self.0 / f64::from(system_dpi)) as f32
        } else {
            0.0
        }
    }

    /// 适配器内部的应用缩放（f64，保留除法精度）；`system_dpi` 由渲染上下文保证为正数。
    #[must_use]
    pub(crate) fn app_scale_f64(self, system_dpi: f32) -> f64 {
        self.0 / f64::from(system_dpi)
    }

    /// 窗口逻辑视口换算成有效 dp 视口：`窗口逻辑尺寸 / 应用缩放`。
    ///
    /// 布局断点与根盒铺满视口都用有效 dp；不能只看窗口逻辑宽度。
    #[must_use]
    pub(crate) fn viewport_dp(self, viewport_logical: Size, system_dpi: f32) -> Size {
        let app_scale = self.app_scale_f64(system_dpi);
        Size::new(
            viewport_logical.width / app_scale,
            viewport_logical.height / app_scale,
        )
    }

    /// dp → 物理像素（不取整，布局与阴影几何在适配层边界才取整）。
    #[must_use]
    pub(crate) fn physical_px(self, dp: f64) -> f64 {
        dp * self.0
    }

    /// 把逻辑长度取整到物理像素（`round`）：线宽、圆角与物理网格吸附的唯一入口。
    #[must_use]
    pub(crate) fn snap_len(self, dp: f64) -> i32 {
        self.physical_px(dp).round() as i32
    }

    /// `border.hairline` 的保留语义：最细可见线恒为 1 物理像素，与缩放无关（不依赖实例）。
    #[must_use]
    pub(crate) const fn hairline_px() -> i32 {
        1
    }

    /// 配置了边框时的物理线宽：取整后至少 1 物理像素（极小线宽不会消失成 0）。
    #[must_use]
    pub(crate) fn border_px(self, dp: f64) -> i32 {
        self.snap_len(dp).max(Self::hairline_px())
    }

    /// 圆角的物理像素：先取整，再夹到 `min(宽, 高) / 2`（物理像素，整数除法向下取整）。
    ///
    /// 负半径按 0 处理（正常 token 长度非负）；`radius.full = 999dp` 因此始终是完全圆。
    #[must_use]
    pub(crate) fn radius_px(self, radius_dp: f64, box_width_px: i32, box_height_px: i32) -> i32 {
        let radius_px = self.snap_len(radius_dp.max(0.0));
        radius_px.clamp(0, box_width_px.min(box_height_px) / 2)
    }

    /// 把 dp 矩形吸附到物理像素网格：四条边分别取整再求宽高（不会逐边累加误差）。
    #[must_use]
    pub(crate) fn snap_rect(self, rect: Rect) -> PhysicalRect {
        let x = self.snap_len(rect.origin.x);
        let y = self.snap_len(rect.origin.y);
        let right = self.snap_len(rect.right());
        let bottom = self.snap_len(rect.bottom());
        PhysicalRect {
            x,
            y,
            width: (right - x).max(0),
            height: (bottom - y).max(0),
        }
    }

    /// 把物理像素值换算回 GPUI 窗口逻辑像素（绘图用）。
    #[must_use]
    pub(crate) fn to_logical(physical_px: i32, system_dpi: f32) -> f32 {
        physical_px as f32 / system_dpi
    }
}

/// 物理像素矩形（整数，原点在窗口左上角）。只在适配器与几何报告边界出现。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PhysicalRect {
    /// 左边缘（物理像素）。
    pub(crate) x: i32,
    /// 上边缘（物理像素）。
    pub(crate) y: i32,
    /// 宽度（物理像素，非负）。
    pub(crate) width: i32,
    /// 高度（物理像素，非负）。
    pub(crate) height: i32,
}

impl Default for UiScale {
    fn default() -> Self {
        Self::ONE
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// 断言两个浮点数在容差内相等（缩放换算使用 f32/f64 混合，存在舍入）。
    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-5,
            "期望 {expected}，实际 {actual}"
        );
    }

    /// 四档参考缩放，覆盖 v0 的 100%–200% 范围。
    fn reference_scales() -> [UiScale; 4] {
        [1.0, 1.25, 1.5, 2.0].map(|scale| UiScale::new(scale).expect("参考缩放必须合法"))
    }

    #[test]
    fn effective_and_app_scale_compose() {
        let scale = UiScale::from_app_scale(1.25, 1.5).expect("valid scale");
        assert!((scale.effective() - 1.875).abs() < 1e-6);
        assert!((scale.app_scale(1.25) - 1.5).abs() < 1e-6);
        assert!((UiScale::ONE.effective() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn rejects_invalid_scales() {
        assert!(UiScale::new(0.0).is_err());
        assert!(UiScale::new(-1.0).is_err());
        assert!(UiScale::new(f32::NAN).is_err());
        assert!(UiScale::from_app_scale(1.25, f32::INFINITY).is_err());
        assert!(UiScale::from_app_scale(0.0, 1.0).is_err());
    }

    #[test]
    fn recompute_preserves_app_scale_or_applies_override() {
        // 125% 系统 DPI × 120% 应用缩放 = 150% 有效缩放。
        let before = UiScale::from_app_scale(1.25, 1.2).expect("合法组合");
        assert_close(before.effective_f64(), 1.5);
        // 窗口移到 150% DPI 的显示器：应用缩放保持 120%，有效缩放变为 180%。
        let moved = before
            .recompute(1.25, 1.5, None)
            .expect("仅系统 DPI 变化必须能重算");
        assert_close(moved.effective_f64(), 1.8);
        assert_close(f64::from(moved.app_scale(1.5)), 1.2);
        // 宿主把应用缩放切到 200%：系统 DPI 仍是 125%，有效缩放 250%。
        let zoomed = before
            .recompute(1.25, 1.25, Some(2.0))
            .expect("应用缩放变化必须能重算");
        assert_close(zoomed.effective_f64(), 2.5);
        assert_close(f64::from(zoomed.app_scale(1.25)), 2.0);
        // 两个轴同时变：系统 150% × 应用 80% = 120%。
        let both = before
            .recompute(1.25, 1.5, Some(0.8))
            .expect("两个轴同时变化必须能重算");
        assert_close(both.effective_f64(), 1.2);
    }

    #[test]
    fn recompute_rejects_invalid_environment_values() {
        let before = UiScale::from_app_scale(1.25, 1.2).expect("合法组合");
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(
                before.recompute(bad, 1.5, None).is_err(),
                "旧系统 DPI {bad}"
            );
            assert!(
                before.recompute(1.25, bad, None).is_err(),
                "新系统 DPI {bad}"
            );
            assert!(
                before.recompute(1.25, 1.5, Some(bad)).is_err(),
                "应用缩放 {bad}"
            );
        }
        // 失败的重算不改变原值：UiScale 是不可变值。
        assert_close(before.effective_f64(), 1.5);
    }

    #[test]
    fn snap_lengths_at_100_125_150_200_percent() {
        // (dp, [100%, 125%, 150%, 200%] 的物理像素期望)
        let cases: [(f64, [i32; 4]); 6] = [
            (1.0, [1, 1, 2, 2]),
            (2.0, [2, 3, 3, 4]),
            (3.0, [3, 4, 5, 6]),
            (8.0, [8, 10, 12, 16]),
            (12.0, [12, 15, 18, 24]),
            (96.0, [96, 120, 144, 192]),
        ];
        for (dp, expected) in cases {
            for (index, scale) in reference_scales().into_iter().enumerate() {
                assert_eq!(scale.snap_len(dp), expected[index], "{dp}dp @ {index}");
            }
        }
    }

    #[test]
    fn snap_rect_rounds_edges_independently() {
        let scale = UiScale::ONE;
        // 宽 0.4dp 取整是 0，但左边 0.4 与右边 0.8 分别取整后得到 1px 宽（边分别吸附）。
        let rect = Rect::new(0.4, 0.0, 0.4, 10.0);
        let snapped = scale.snap_rect(rect);
        assert_eq!(
            (snapped.x, snapped.y, snapped.width, snapped.height),
            (0, 0, 1, 10)
        );
        assert_eq!(scale.snap_len(0.4), 0);
        // 1.2dp..4.5dp @125%：x=round(1.5)=2，right=round(5.625)=6，宽 4（不是 round(3.3×1.25)=4 的巧合）。
        let scale = UiScale::new(1.25).expect("合法缩放");
        let snapped = scale.snap_rect(Rect::new(1.2, 1.2, 3.3, 3.3));
        assert_eq!(
            (snapped.x, snapped.y, snapped.width, snapped.height),
            (2, 2, 4, 4)
        );
        // 高度为零的矩形不会得到负宽高。
        let empty = scale.snap_rect(Rect::new(1.0, 1.0, -5.0, 0.0));
        assert_eq!((empty.width, empty.height), (0, 0));
    }

    #[test]
    fn border_width_is_at_least_one_physical_pixel() {
        for scale in reference_scales() {
            // 极小或零线宽仍至少 1 物理像素，不会因取整成 0 而消失。
            assert_eq!(scale.border_px(0.0), 1);
            assert_eq!(scale.border_px(0.1), 1);
            assert!(scale.border_px(0.25) >= 1);
            assert!(scale.border_px(1.0) >= 1);
        }
        let expected: [i32; 4] = [1, 1, 2, 2];
        for (index, scale) in reference_scales().into_iter().enumerate() {
            assert_eq!(scale.border_px(1.0), expected[index], "border.1 @ {index}");
        }
        // 0.75dp 在 200% 下是 1.5px，按 half-away-from-zero 取整为 2px。
        let double = UiScale::new(2.0).expect("合法缩放");
        assert_eq!(double.border_px(0.75), 2);
    }

    #[test]
    fn hairline_is_exactly_one_physical_pixel_at_every_scale() {
        for scale in reference_scales() {
            assert_eq!(UiScale::hairline_px(), 1);
            // 任何配置了边框的线宽都不比 hairline 细。
            for dp in [0.0, 0.1, 0.5, 1.0, 3.0] {
                assert!(scale.border_px(dp) >= UiScale::hairline_px());
            }
        }
        // hairline 不是固定 dp：200% 下 0.5dp 的边框被抬到 1px，而 1dp 边框是 2px。
        let double = UiScale::new(2.0).expect("合法缩放");
        assert_eq!(double.border_px(0.5), 1);
        assert_eq!(double.border_px(1.0), 2);
    }

    #[test]
    fn radius_rounds_then_clamps_to_half_the_box() {
        let scale = UiScale::ONE;
        assert_eq!(scale.radius_px(999.0, 96, 48), 24);
        assert_eq!(scale.radius_px(16.0, 96, 48), 16);
        // 奇数像素边长：41 / 2 向下取整为 20，不会超过半个盒。
        assert_eq!(scale.radius_px(100.0, 41, 41), 20);
        assert_eq!(scale.radius_px(12.0, 41, 41), 12);
        // 负半径按 0 处理；零尺寸盒的圆角为 0。
        assert_eq!(scale.radius_px(-5.0, 100, 100), 0);
        assert_eq!(scale.radius_px(8.0, 0, 100), 0);
        // 200% 下 12dp 圆角是 24px，盒 40×40px 时夹到 20px。
        let double = UiScale::new(2.0).expect("合法缩放");
        assert_eq!(double.radius_px(12.0, 40, 40), 20);
        assert_eq!(double.radius_px(12.0, 96, 96), 24);
    }

    #[test]
    fn logical_and_physical_units_round_trip_through_system_dpi() {
        // 有效 1.25、系统 DPI 1.25 → 应用缩放 1.0，窗口逻辑 1280×800 对应有效 dp 1280×800。
        let scale = UiScale::new(1.25).expect("合法缩放");
        let physical = scale.snap_rect(Rect::new(0.0, 0.0, 1280.0, 800.0));
        assert_eq!((physical.width, physical.height), (1600, 1000));
        let logical = UiScale::to_logical(physical.width, 1.25);
        assert!((logical - 1280.0).abs() < 1e-3);
        let viewport = scale.viewport_dp(Size::new(f64::from(logical), 800.0), 1.25);
        assert!((viewport.width - 1280.0).abs() < 1e-3);
        // 有效 1.5、系统 DPI 1.25 → 应用缩放 1.2；1280×800 逻辑视口对应 1066.67×666.67 有效 dp。
        let scale = UiScale::from_app_scale(1.25, 1.2).expect("合法组合");
        assert_close(scale.app_scale_f64(1.25), 1.2);
        let viewport = scale.viewport_dp(Size::new(1280.0, 800.0), 1.25);
        assert_close(viewport.width, 1280.0 / 1.2);
        assert_close(viewport.height, 800.0 / 1.2);
    }
}
