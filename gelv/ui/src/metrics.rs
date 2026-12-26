//! 度量换算：有效 UiScale、逻辑单位与设备像素取整。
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

use crate::UiError;

/// token dp 到物理像素的单一有效缩放。
///
/// `UiScale` 是不可变值：它是系统 DPI 缩放与应用缩放的乘积（不是二者之一）。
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
}

impl Default for UiScale {
    fn default() -> Self {
        Self::ONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
