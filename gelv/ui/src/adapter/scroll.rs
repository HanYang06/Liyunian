//! 滚动条 overlay 的适配层绘制辅助（GPUI 类型只在本文件出现，不进入公开 API）。
//!
//! 内容本体随主 laid 树绘制：`ScrollArea` 的占位盒带 `clip(true)`，内容子树（由 `runtime_scroll::ScrollViewportLayout`
//! 按当前偏移平移到视口坐标并裁到有效可见区域）是它的子项，`paint_scene` 自然画出裁剪后的滚动内容；
//! 文本项也在同一 laid 树上取 `content_box.origin`/`effective_clip`。本模块只负责滚动条 overlay 层：
//!
//! - 每个滚动区域由 `runtime_scroll::ScrollBarLayer` 描述（`clip_rect` 有效可见区域、`geometry` 窗口
//!   坐标的轨道/thumb 矩形、`presence` 当前显隐/透明度）；滚动条不占内容布局、不随内容滚动；
//! - 轨道/thumb 的窗口坐标矩形来自 `ScrollGeometry`（贴视口右/下缘、内缩 `space.1`、厚度 `space.3`、
//!   最小 thumb 取 `size.hit.min`），按物理像素网格吸附（四边分别取整）、圆角取 `radius.full` 并夹到
//!   `min(宽, 高)/2`（胶囊）；滚动条层裁到有效可见区域（被祖先滚动区域裁掉的部分不画）；
//! - 颜色只用语义 token：轨道 `color.border.subtle` 再乘 `opacity.4`（基础主题 0.5）作中性半透明底，
//!   thumb `color.border.strong`（高对比 profile 下是纯黑/近白）；两者都再乘 `ScrollBarPresence.opacity`
//!   （`Auto` 淡出）；`Hidden`/不可见/透明度为 0 或没有滚动条几何时不生成任何滚动条层；
//! - 层顺序：适配层按逆序生成（内层在前、外层最后画在最上）；运行时把它追加在基础场景、状态层、
//!   文本项与焦点环之后（滚动条在内容与文字之上）。

use gelv_token::{Color, Length, Token};
use gpui::{AnyElement, Div, IntoElement, ParentElement as _, Styled as _, div, px};

use crate::color::Srgb;
use crate::contract::RenderContext;
use crate::geometry::{Point, Rect};
use crate::runtime_scroll::ScrollBarLayer;
use crate::theme::Theme;
use crate::tokens;

use super::paint;
/// 滚动条外观（颜色/圆角来自语义 token；几何来自 `scroll_wiring` 的 overlay 规格）。
///
/// 轨道用 `color.border.subtle` 乘 `opacity.4`（基础主题 0.5）作中性半透明底；thumb 用
/// `color.border.strong`（light/dark/high 四个 profile 下都与轨道和内容保持可辨的对比）；圆角
/// `radius.full`（胶囊）。`track_weight` 是从主题 `opacity.4` 解析的轨道透明度系数（不是颜色）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollBarStyle {
    /// 轨道颜色 token（`color.border.subtle`）。
    pub(crate) track: Token<Color>,
    /// thumb 颜色 token（`color.border.strong`）。
    pub(crate) thumb: Token<Color>,
    /// 圆角 token（`radius.full`，绘制时夹到 `min(宽, 高)/2`）。
    pub(crate) radius: Token<Length>,
    /// 轨道透明度系数（取自主题 `opacity.4`，与 `ScrollBarPresence.opacity` 相乘）。
    pub(crate) track_weight: f64,
}

impl ScrollBarStyle {
    /// 从主题取滚动条外观：颜色/圆角/透明度系数全部来自语义 token，不硬编码数值。
    #[must_use]
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        Self {
            track: tokens::BORDER_SUBTLE,
            thumb: tokens::BORDER_STRONG,
            radius: tokens::RADIUS_FULL,
            track_weight: theme.snapshot().get(tokens::OPACITY_4).get(),
        }
    }
}

/// 一个滚动条矩形在物理像素坐标下的绘制描述（纯几何，供绘制与单元测试）：窗口物理像素吸附后的
/// 位置/尺寸与圆角物理像素（夹到 `min(宽, 高)/2`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScrollBarRectPx {
    /// 左边缘（物理像素，窗口坐标）。
    pub(crate) x: i32,
    /// 上边缘（物理像素，窗口坐标）。
    pub(crate) y: i32,
    /// 宽度（物理像素，非负）。
    pub(crate) width: i32,
    /// 高度（物理像素，非负）。
    pub(crate) height: i32,
    /// 圆角（物理像素，已夹到 `min(宽, 高)/2`）。
    pub(crate) radius_px: i32,
}

/// 计算滚动条某一矩形（dp，窗口坐标）的物理像素绘制矩形与圆角（与 Box 绘制同一吸附口径）。
#[must_use]
pub(crate) fn bar_rect_px(
    render: &RenderContext<'_>,
    rect: Rect,
    radius_dp: f64,
) -> ScrollBarRectPx {
    let snapped = render.physical_rect(rect);
    let radius_px = render.radius_px(radius_dp.max(0.0), snapped.width, snapped.height);
    ScrollBarRectPx {
        x: snapped.x,
        y: snapped.y,
        width: snapped.width,
        height: snapped.height,
        radius_px,
    }
}

/// 内容原点相对视口的位移（`−offset`，按物理像素吸附）：内容窗口位置 = 视口原点 + 该值。
/// 正偏移（向下/向右滚动）让内容向左/向上移动；非有限偏移按 0。
///
/// 运行时内容已由 `ScrollViewportLayout` 在主 laid 树里按偏移平移；本辅助保留给几何测试与后续独立内容层使用。
#[must_use]
#[allow(dead_code)]
pub(crate) fn content_offset_px(render: &RenderContext<'_>, offset: Point) -> (i32, i32) {
    let x = if offset.x.is_finite() { offset.x } else { 0.0 };
    let y = if offset.y.is_finite() { offset.y } else { 0.0 };
    (-render.physical_len(x), -render.physical_len(y))
}

/// 把语义颜色 token 按权重（`0.0..=1.0`）缩放 alpha 后的 sRGB；权重非有限按 0（不绘制）。
fn weighted(render: &RenderContext<'_>, token: Token<Color>, weight: f64) -> Srgb {
    let color = render.color(token);
    let weight = if weight.is_finite() {
        weight.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let alpha = (color.alpha() * weight).clamp(0.0, 1.0);
    Srgb::from_components(color.red(), color.green(), color.blue(), alpha)
        .expect("按权重缩放后的 alpha 仍在 0.0..=1.0 内")
}

/// 有效裁剪容器：绝对定位到 `clip`（物理像素吸附后的窗口矩形）、`overflow_hidden`。
fn clip_wrapper(render: &RenderContext<'_>, clip: crate::metrics::PhysicalRect) -> Div {
    div()
        .absolute()
        .left(px(render.physical_to_logical(clip.x)))
        .top(px(render.physical_to_logical(clip.y)))
        .w(px(render.physical_to_logical(clip.width)))
        .h(px(render.physical_to_logical(clip.height)))
        .overflow_hidden()
}

/// 一个滚动条矩形（轨道或 thumb）的定位 div：绝对定位到 `clip` 内的相对物理像素矩形、按圆角上色。
/// `rect` 是窗口坐标（dp）；`clip` 是所在裁剪容器的窗口物理矩形，子项坐标相对它的原点。
fn bar_element(
    render: &RenderContext<'_>,
    rect: Rect,
    clip: crate::metrics::PhysicalRect,
    radius_dp: f64,
    color: Srgb,
) -> AnyElement {
    let bar = bar_rect_px(render, rect, radius_dp);
    let rel_x = bar.x - clip.x;
    let rel_y = bar.y - clip.y;
    let mut element: Div = div()
        .absolute()
        .left(px(render.physical_to_logical(rel_x)))
        .top(px(render.physical_to_logical(rel_y)))
        .w(px(render.physical_to_logical(bar.width)))
        .h(px(render.physical_to_logical(bar.height)))
        .bg(paint::to_hsla(color));
    if bar.radius_px > 0 {
        element = element.rounded(px(render.physical_to_logical(bar.radius_px)));
    }
    element.into_any_element()
}

/// 绘制一帧的滚动条 overlay 层（按逆序：内层在前、外层最后画在最上）：每层是裁剪到该区域有效
/// 可见区域的容器，轨道/thumb 的窗口坐标矩形相对裁剪原点物理像素吸附定位；`Hidden`/不可见/透明度
/// 为 0/没有滚动条几何不生成层。调用方把返回的元素追加在基础场景、状态层、文本项与焦点环之后
/// （滚动条在内容与文字之上，不随内容滚动）。
#[must_use]
pub(crate) fn paint_scroll_bar_layers(
    render: &RenderContext<'_>,
    layers: &[ScrollBarLayer],
    style: ScrollBarStyle,
) -> Vec<AnyElement> {
    let radius_dp = render.theme().snapshot().get(style.radius).dp();
    let mut bar_layers: Vec<AnyElement> = Vec::new();
    for layer in layers {
        let presence = layer.presence;
        if !presence.visible || !presence.opacity.is_finite() || presence.opacity <= 0.0 {
            continue;
        }
        let opacity = presence.opacity.clamp(0.0, 1.0);
        let clip = render.physical_rect(layer.clip_rect);
        let mut bars: Vec<AnyElement> = Vec::new();
        for bar in layer.bars() {
            let track_color = weighted(render, style.track, style.track_weight * opacity);
            if track_color.alpha() > 0.0 {
                bars.push(bar_element(render, bar.track, clip, radius_dp, track_color));
            }
            let thumb_color = weighted(render, style.thumb, opacity);
            if thumb_color.alpha() > 0.0 {
                bars.push(bar_element(render, bar.thumb, clip, radius_dp, thumb_color));
            }
        }
        if !bars.is_empty() {
            bar_layers.push(clip_wrapper(render, clip).children(bars).into_any_element());
        }
    }
    bar_layers.reverse();
    bar_layers
}
#[cfg(test)]
mod tests {
    //! 适配层滚动条绘制的纯几何/颜色单元测试（不打开窗口）：物理像素吸附、圆角夹取、`−offset`
    //! 平移、token 选色与 presence 透明度、滚动条层数与显隐/不可滚动轴。真实窗口的裁剪/像素探针在
    //! `tests/scroll_wiring*.rs`。

    #![allow(clippy::float_cmp, clippy::too_many_lines)]

    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::geometry::Size;
    use crate::metrics::UiScale;
    use crate::runtime_scroll::ScrollBarLayer;
    use crate::scroll::{ScrollAxis, ScrollBarPresence, ScrollState};
    use crate::scroll_wiring::{ScrollBarOverlaySpec, geometry_for_state};
    use crate::tokens;

    /// 真实仓库主题（与其它单元测试同一路径，不依赖 test-support 特性）。
    fn theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    /// 浮点近似断言。
    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    /// 按有效缩放与系统 DPI 构造渲染上下文（窗口逻辑视口 1280×800）。
    fn render_context(theme: &Theme, effective: f32, system_scale: f32) -> RenderContext<'_> {
        RenderContext::new(
            theme,
            UiScale::new(effective).expect("合法缩放"),
            system_scale,
            Size::new(1280.0, 800.0),
        )
    }

    /// 一个滚动条层：状态（视口 300×100、内容 300×400 → max 300）、窗口视口矩形 `viewport_rect`、
    /// 有效可见区域 `clip_rect` 与 presence。
    fn layer_for(
        theme: &Theme,
        state: &ScrollState,
        viewport_rect: Rect,
        clip_rect: Rect,
        presence: ScrollBarPresence,
    ) -> ScrollBarLayer {
        state.set_axis(ScrollAxis::Vertical);
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        let geometry = geometry_for_state(
            state,
            viewport_rect,
            &ScrollBarOverlaySpec::from_theme(theme),
        );
        ScrollBarLayer {
            key: String::new(),
            clip_rect,
            geometry,
            presence,
        }
    }

    const VISIBLE: ScrollBarPresence = ScrollBarPresence {
        visible: true,
        opacity: 1.0,
        fading: false,
    };

    #[test]
    fn bar_rects_snap_to_physical_pixels_at_100_125_200_percent() {
        let theme = theme();
        // 视口 300×100 的纵向轨道（贴右缘内缩 2dp、厚 8dp）：x 290..298、y 2..98；thumb 24dp。
        let track = Rect::new(290.0, 2.0, 8.0, 96.0);
        let radius_dp = theme.snapshot().get(tokens::RADIUS_FULL).dp();
        // 100%：1dp = 1px；胶囊圆角夹到 min(8, 96)/2 = 4px。
        let ctx = render_context(&theme, 1.0, 1.0);
        let bar = bar_rect_px(&ctx, track, radius_dp);
        assert_eq!((bar.x, bar.y, bar.width, bar.height), (290, 2, 8, 96));
        assert_eq!(bar.radius_px, 4, "radius.full 夹到 min(宽, 高)/2");
        // 125%：物理像素 = dp × 1.25（363、3、10、120）；圆角 5。
        let ctx = render_context(&theme, 1.25, 1.0);
        let bar = bar_rect_px(&ctx, track, radius_dp);
        assert_eq!((bar.x, bar.y, bar.width, bar.height), (363, 3, 10, 120));
        assert_eq!(bar.radius_px, 5);
        // 200%：物理像素 = dp × 2；圆角 8。
        let ctx = render_context(&theme, 2.0, 1.0);
        let bar = bar_rect_px(&ctx, track, radius_dp);
        assert_eq!((bar.x, bar.y, bar.width, bar.height), (580, 4, 16, 192));
        assert_eq!(bar.radius_px, 8);
        // 子像素吸附：四边分别取整（0.4..0.8dp 在 100% 下是 1px 宽，不是 0），圆角随宽度夹到 0。
        let ctx = render_context(&theme, 1.0, 1.0);
        let sliver = bar_rect_px(&ctx, Rect::new(0.4, 0.0, 0.4, 10.0), radius_dp);
        assert_eq!(
            (sliver.x, sliver.y, sliver.width, sliver.height),
            (0, 0, 1, 10)
        );
        assert_eq!(sliver.radius_px, 0);
    }

    #[test]
    fn content_offset_is_snapped_negated_offset() {
        let theme = theme();
        let ctx = render_context(&theme, 1.0, 1.0);
        assert_eq!(content_offset_px(&ctx, Point::new(0.0, 0.0)), (0, 0));
        // 偏移向下 12dp：内容场景上移 12px（并且子像素按物理像素吸附）。
        assert_eq!(content_offset_px(&ctx, Point::new(10.0, 12.0)), (-10, -12));
        assert_eq!(content_offset_px(&ctx, Point::new(0.5, 12.4)), (-1, -12));
        // 非有限偏移按 0（不产生 NaN 定位）。
        assert_eq!(
            content_offset_px(&ctx, Point::new(f64::NAN, f64::INFINITY)),
            (0, 0)
        );
        // 200% 缩放下按物理像素吸附：偏移 3dp → 6px，逻辑像素 = 6 / 系统 DPI(=1) = 6。
        let ctx = render_context(&theme, 2.0, 1.0);
        assert_eq!(content_offset_px(&ctx, Point::new(0.0, 3.0)), (0, -6));
    }

    #[test]
    fn style_colors_and_presence_opacity_come_from_tokens() {
        let theme = theme();
        let style = ScrollBarStyle::from_theme(&theme);
        assert_eq!(style.track, tokens::BORDER_SUBTLE);
        assert_eq!(style.thumb, tokens::BORDER_STRONG);
        assert_eq!(style.radius, tokens::RADIUS_FULL);
        approx(
            style.track_weight,
            theme.snapshot().get(tokens::OPACITY_4).get(),
        );
        approx(style.track_weight, 0.5);
        let ctx = render_context(&theme, 1.0, 1.0);
        let track = weighted(&ctx, style.track, style.track_weight * 0.5);
        let thumb = weighted(&ctx, style.thumb, 0.5);
        approx(
            track.alpha(),
            ctx.color(style.track).alpha() * style.track_weight * 0.5,
        );
        approx(thumb.alpha(), ctx.color(style.thumb).alpha() * 0.5);
        // 轨道与 thumb 用不同语义角色：thumb 的亮度/对比与轨道可区分（不是同一颜色）。
        assert_ne!(
            (track.red(), track.green(), track.blue()),
            (thumb.red(), thumb.green(), thumb.blue())
        );
        // 权重夹取/非有限按 0（alpha 为 0，不绘制）。
        assert_eq!(weighted(&ctx, style.thumb, f64::NAN).alpha(), 0.0);
        assert_eq!(weighted(&ctx, style.thumb, -1.0).alpha(), 0.0);
        approx(
            weighted(&ctx, style.thumb, 5.0).alpha(),
            ctx.color(style.thumb).alpha(),
        );
    }

    #[test]
    fn paint_scroll_bar_layers_respects_presence_axis_and_order() {
        let theme = theme();
        let style = ScrollBarStyle::from_theme(&theme);
        let ctx = render_context(&theme, 1.0, 1.0);
        let state = ScrollState::new();
        let viewport_rect = Rect::new(20.0, 30.0, 300.0, 100.0);
        // 可见：纵向轨道/thumb 同在一个裁剪容器里 → 1 层。
        let layer = layer_for(&theme, &state, viewport_rect, viewport_rect, VISIBLE);
        assert_eq!(layer.bars().len(), 1);
        assert_eq!(
            paint_scroll_bar_layers(&ctx, std::slice::from_ref(&layer), style).len(),
            1
        );
        // 隐藏 / 透明度 0：不生成层。
        let hidden = ScrollBarLayer {
            presence: ScrollBarPresence {
                visible: false,
                opacity: 0.0,
                fading: false,
            },
            ..layer.clone()
        };
        assert!(paint_scroll_bar_layers(&ctx, std::slice::from_ref(&hidden), style).is_empty());
        // 淡出中（opacity 0.5）：仍生成滚动条层。
        let fading = ScrollBarLayer {
            presence: ScrollBarPresence {
                visible: true,
                opacity: 0.5,
                fading: true,
            },
            ..layer.clone()
        };
        assert_eq!(
            paint_scroll_bar_layers(&ctx, std::slice::from_ref(&fading), style).len(),
            1
        );
        // 嵌套两层：滚动条层 2 个（按逆序：内层在前、外层最后）。
        let outer_state = ScrollState::new();
        let inner_state = ScrollState::new();
        let outer = layer_for(&theme, &outer_state, viewport_rect, viewport_rect, VISIBLE);
        let inner_rect = Rect::new(40.0, 50.0, 200.0, 60.0);
        let inner = layer_for(&theme, &inner_state, inner_rect, inner_rect, VISIBLE);
        assert_eq!(
            paint_scroll_bar_layers(&ctx, &[outer, inner], style).len(),
            2
        );
        // 不可滚动轴：内容高度不超过视口 → 没有滚动条几何 → 不生成层。
        let short = ScrollState::new();
        short.set_axis(ScrollAxis::Vertical);
        short.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 40.0));
        let short_layer = ScrollBarLayer {
            key: String::new(),
            clip_rect: viewport_rect,
            geometry: geometry_for_state(
                &short,
                viewport_rect,
                &ScrollBarOverlaySpec::from_theme(&theme),
            ),
            presence: VISIBLE,
        };
        assert!(short_layer.geometry.vertical_bar.is_none());
        assert!(
            paint_scroll_bar_layers(&ctx, std::slice::from_ref(&short_layer), style).is_empty()
        );
        // 偏移改变不改变层数（滚动条不随内容滚动）；轨道 x 按视口右缘定位。
        state.scroll_to(Point::new(0.0, 120.0));
        let scrolled = layer_for(&theme, &state, viewport_rect, viewport_rect, VISIBLE);
        assert_eq!(
            paint_scroll_bar_layers(&ctx, std::slice::from_ref(&scrolled), style).len(),
            1
        );
        assert_eq!(scrolled.geometry.offset.y, 120.0);
        let bar = scrolled.geometry.vertical_bar.expect("纵向滚动条");
        // 视口右缘内缩：x = 20 + 300 − 2 − 8 = 310（窗口坐标，不随内容偏移）。
        approx(bar.track.origin.x, 310.0);
    }
}
