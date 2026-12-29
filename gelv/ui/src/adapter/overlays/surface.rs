//! 浮层表面/遮罩/定位包装等绘制基础件。

#[allow(clippy::wildcard_imports)]
use super::*;

use gpui::{AnyElement, BoxShadow, Div, Rgba, Styled as _, div, prelude::*, px};

use crate::color::Srgb;
use crate::contract::RenderContext;
use crate::elevation;
use crate::geometry::{Point, Rect, Size};
use crate::theme::Theme;
use crate::tokens;
use gelv_token::Elevation;

use crate::adapter::paint::to_hsla;

/// 表面内边距（dp）：Popup/Modal/Toast 取 space.4 = 12dp；Tooltip 取 space.3 = 8dp。
pub(super) fn surface_padding(
    surface: OverlaySurface,
    kind_is_tooltip: bool,
    theme: &Theme,
) -> f64 {
    let _ = surface;
    if kind_is_tooltip {
        theme.snapshot().get(tokens::SPACE_3).dp()
    } else {
        theme.snapshot().get(tokens::SPACE_4).dp()
    }
}

/// 生成带透明度的 sRGB→Hsla 颜色（用于 scrim 与表面的进/退场淡入淡出）。
fn hsla_with_opacity(color: Srgb, opacity: f32) -> gpui::Hsla {
    Rgba {
        r: color.red() as f32,
        g: color.green() as f32,
        b: color.blue() as f32,
        a: (color.alpha() as f32) * opacity.clamp(0.0, 1.0),
    }
    .into()
}

/// 绘制视口全屏遮罩（`color.bg.scrim`；透明度随模态进/退场进度）。指针拦截由运行时按模态路由。
#[must_use]
pub(crate) fn paint_scrim(render: &RenderContext<'_>, opacity: f32) -> AnyElement {
    let color = render.color(tokens::BG_SCRIM);
    div()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .size_full()
        .bg(hsla_with_opacity(color, opacity))
        .into_any_element()
}

/// 绝对定位 wrapper（窗口坐标 dp → 窗口逻辑像素；含位移和整体透明度）。
pub(super) fn positioned_wrapper(
    render: &RenderContext<'_>,
    rect: Rect,
    offset: Point,
    opacity: f32,
) -> Div {
    let shifted = Rect::new(
        rect.origin.x + offset.x,
        rect.origin.y + offset.y,
        rect.size.width.max(0.0),
        rect.size.height.max(0.0),
    );
    let physical = render.physical_rect(shifted);
    let left = render.physical_to_logical(physical.x);
    let top = render.physical_to_logical(physical.y);
    let width = render.physical_to_logical(physical.width);
    let height = render.physical_to_logical(physical.height);
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(height))
        .opacity(opacity.clamp(0.0, 1.0))
}

/// 绘制表面（配对背景/边框/圆角/外阴影）：坐标相对 wrapper 原点（0,0,size）。
pub(super) fn surface_div(
    render: &RenderContext<'_>,
    theme: &Theme,
    size: Size,
    elevation_token: gelv_token::Token<Elevation>,
    radius_dp: f64,
) -> Div {
    let resolved = elevation::resolve(theme.snapshot(), elevation_token);
    let physical = render.physical_rect(Rect::new(0.0, 0.0, size.width, size.height));
    let mut element = div()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .w(px(render.physical_to_logical(physical.width)))
        .h(px(render.physical_to_logical(physical.height)))
        .bg(to_hsla(resolved.surface));
    if let Some(border) = resolved.border {
        let border_px = render.border_px(theme.snapshot().get(tokens::BORDER_1).dp());
        if border_px > 0 {
            element = element
                .border(px(render.physical_to_logical(border_px)))
                .border_color(to_hsla(border));
        }
    }
    let radius_px = render.radius_px(radius_dp, physical.width, physical.height);
    if radius_px > 0 {
        element = element.rounded(px(render.physical_to_logical(radius_px)));
    }
    if !resolved.shadow.is_empty() {
        let shadows: Vec<BoxShadow> = resolved
            .shadow
            .iter()
            .map(|layer| {
                BoxShadow::new(
                    px(render.shadow_logical_px(layer.offset_x)),
                    px(render.shadow_logical_px(layer.offset_y)),
                    to_hsla(layer.color),
                )
                .blur_radius(px(render.shadow_logical_px(layer.blur)))
                .spread_radius(px(render.shadow_logical_px(layer.spread)))
            })
            .collect();
        element = element.shadow(shadows);
    }
    element
}
