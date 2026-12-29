//! 驻留测量入口（HoldReport / run_hold）。

use crate::UiError;
use crate::adapter::test_support as raw;
use crate::box_model::Box as GelvBox;
use crate::geometry::Size;
use crate::metrics::UiScale;
use crate::theme::Theme;

/// 驻留会话的结果。
#[derive(Clone, Debug)]
pub struct HoldReport {
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// `heavy` 时实际发生的帧数；空闲时为 0。
    pub frames: u64,
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
}

/// 保持真实窗口运行 `seconds` 秒（`heavy` 时每帧刷新重绘），供外部进程采样内存。
///
/// 本函数会真实等待指定秒数（性能测量用途，不是确定性测试的时间推进）；确定性测试使用
/// `Clock` 而不是等待真实时间。
///
/// # Errors
///
/// 字体、窗口或持续刷新启动失败时返回 [`UiError`]。
pub fn run_hold(
    theme: Theme,
    ui_scale: UiScale,
    scene: GelvBox,
    heavy: bool,
    seconds: u64,
) -> Result<HoldReport, UiError> {
    let raw = raw::run_hold_session(theme, ui_scale, scene, heavy, seconds)?;
    Ok(HoldReport {
        first_frame_ms: raw.first_frame_ms,
        frames: raw.frames,
        system_scale: raw.system_scale,
        viewport_logical: raw.viewport_logical,
    })
}
