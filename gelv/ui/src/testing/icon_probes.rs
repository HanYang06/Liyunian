//! 图标渲染探针矩阵（IconProbeItem / IconProbeCase / render_icon_probes）。
#[allow(clippy::wildcard_imports)]
use super::*;

use gelv_token::{Color, Token};

use crate::UiError;
use crate::adapter::icon as raw_icon;
use crate::geometry::{Point, Size};
use crate::icons::{Icon, IconSize};
use crate::metrics::UiScale;
use crate::theme::Theme;

/// 图标渲染探针中的一个图标项（仅 `test-support` 特性）。
///
/// `origin` 是图标正方形布局盒左上角（dp，相对视口左上角）；边长由 `size` 对应的 `size.icon.*`
/// token 决定；`tone` 是语义前景色 token（如 `color.text.primary`、`color.info.default`）。
#[derive(Clone, Copy, Debug)]
pub struct IconProbeItem {
    /// 图标标识（闭集）。
    pub icon: Icon,
    /// 尺寸档（映射到 `size.icon.sm/md/lg`）。
    pub size: IconSize,
    /// 语义 tone token（只接受语义颜色角色，不是裸颜色）。
    pub tone: Token<Color>,
    /// 图标盒左上角（dp）。
    pub origin: Point,
}

/// 一个图标渲染探针用例：主题、有效 UiScale、背景 token 与图标项。
#[derive(Clone)]
pub struct IconProbeCase {
    /// 用例名（读回结果按此对照）。
    pub name: String,
    /// 已预热主题。
    pub theme: Theme,
    /// 有效 UiScale（dp → 物理像素的倍数）。
    pub ui_scale: UiScale,
    /// 全视口背景 token（图标绘制在其上）。
    pub background: Token<Color>,
    /// 图标项（位置为 dp）。
    pub items: Vec<IconProbeItem>,
}

/// 一个图标探针用例的读回结果：名字、有效 UiScale 与 RGBA 图像。
#[derive(Clone)]
pub struct IconProbeRendered {
    /// 用例名。
    pub name: String,
    /// 该用例的有效 UiScale。
    pub ui_scale: UiScale,
    /// 读回的 RGBA 图像（物理像素；`pixel(x, y)` 取四通道）。
    pub image: CapturedImage,
}

/// 一次图标探针会话的结果：系统 DPI 缩放、逻辑视口与各用例图像。
#[derive(Clone)]
pub struct IconProbeSession {
    /// 窗口系统 DPI 缩放（`window.scale_factor()`）。
    pub system_scale: f32,
    /// 窗口逻辑视口尺寸（dp 布局换算前的窗口逻辑像素）。
    pub viewport_logical: Size,
    /// 各用例的读回图像（顺序与输入一致）。
    pub cases: Vec<IconProbeRendered>,
}

/// 在一个真实窗口里渲染图标探针矩阵并读回图像（仅 `test-support` 特性）。
///
/// 每个用例依次切换主题、有效 `UiScale`、背景与图标项；图标经 `adapter::icon` 的 GPUI 路径
/// 绘制按物理像素吸附、从 24 单位网格矢量重画（不预栅格化、不拉伸）。返回 `CapturedImage`，
/// 测试可按 `origin × ui_scale` 与 `size.icon.* × ui_scale` 定位物理像素并核对墨迹、tone 颜色、
/// 裁切、居中与不同 UiScale 下的重画结果。真实窗口需要可用的交互桌面。
///
/// # Errors
///
/// 打开窗口、切换用例、等待帧或读回图像失败时返回 [`UiError`]。
pub fn render_icon_probes(cases: Vec<IconProbeCase>) -> Result<IconProbeSession, UiError> {
    let raw_cases: Vec<raw_icon::IconProbeCaseRaw> = cases
        .into_iter()
        .map(|case| raw_icon::IconProbeCaseRaw {
            name: case.name,
            theme: case.theme,
            ui_scale: case.ui_scale,
            background: case.background,
            items: case
                .items
                .into_iter()
                .map(|item| raw_icon::IconProbeItemRaw {
                    icon: item.icon,
                    size: item.size,
                    tone: item.tone,
                    origin: item.origin,
                })
                .collect(),
        })
        .collect();
    let raw = raw_icon::run_icon_probe_session(raw_cases)?;
    Ok(IconProbeSession {
        system_scale: raw.system_scale,
        viewport_logical: raw.viewport_logical,
        cases: raw
            .cases
            .into_iter()
            .map(|case| IconProbeRendered {
                name: case.name,
                ui_scale: case.ui_scale,
                image: CapturedImage::from_image(case.image),
            })
            .collect(),
    })
}
