//! 滚动条 overlay 与滚动视口裁剪的适配层绘制辅助（GPUI 类型只在本文件出现，不进入公开 API）。
//!
//! 规则：
//! - 内容画在视口裁剪容器内，内容原点平移到 `viewport.origin − state.offset()`（dp → 物理像素吸附
//!   后换算回窗口逻辑像素，与 Box 绘制同一口径）；裁剪是矩形（视口盒）；滚动条是 overlay，不占内容
//!   布局、不随内容滚动；
//! - 轨道/thumb 的 dp 矩形来自 `scroll_wiring::ScrollGeometry`（贴视口右/下缘、内缩 `space.1`、厚度
//!   `space.3`，最小 thumb 取 `size.hit.min`）；绘制时按物理像素网格吸附（四边分别取整），圆角取
//!   `radius.full` 并夹到 `min(宽, 高)/2`（胶囊）；
//! - 颜色只用语义 token：轨道 `color.border.subtle` 再乘 `opacity.4`（0.5）作中性半透明底，thumb
//!   `color.border.strong`（高对比 profile 下是纯黑/近白）；两者都再乘 `ScrollBarPresence.opacity`
//!   （`Auto` 淡出）；`Hidden`/不可见/透明度为 0 时不生成任何滚动条元素；
//! - 不可滚动轴没有滚动条几何，自然不绘制；滚动条只按几何绘制，不改变内容布局或命中区（命中在
//!   `runtime_scroll` 用同一 `ScrollGeometry` 判定）。

// 运行时挂接（runtime.rs/adapter/view.rs）随 gpui-scout 的运行时批次合入；当前切片由本模块单元
// 测试与 scroll_wiring 协议测试消费。接入后移除本 allow。
#![allow(dead_code)]

use gelv_token::{Color, Length, Token};
use gpui::{AnyElement, Div, IntoElement, ParentElement as _, Styled as _, div, px};

use crate::color::Srgb;
use crate::contract::RenderContext;
use crate::geometry::{Point, Rect};
use crate::scroll::ScrollBarPresence;
use crate::scroll_wiring::ScrollGeometry;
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

/// 内容相对视口的物理像素平移量（`−offset`，按物理像素吸附）：内容原点画在视口原点 + 该值处。
/// 正偏移（向下/向右滚动）让内容向左/向上移动；非有限偏移按 0。
#[must_use]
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

/// 一个滚动条矩形（轨道或 thumb）的定位 div：绝对定位到窗口物理像素吸附矩形、按圆角上色。
fn bar_element(render: &RenderContext<'_>, rect: Rect, radius_dp: f64, color: Srgb) -> AnyElement {
    let bar = bar_rect_px(render, rect, radius_dp);
    let mut element: Div = div()
        .absolute()
        .left(px(render.physical_to_logical(bar.x)))
        .top(px(render.physical_to_logical(bar.y)))
        .w(px(render.physical_to_logical(bar.width)))
        .h(px(render.physical_to_logical(bar.height)))
        .bg(paint::to_hsla(color));
    if bar.radius_px > 0 {
        element = element.rounded(px(render.physical_to_logical(bar.radius_px)));
    }
    element.into_any_element()
}

/// 滚动条 overlay 元素（轨道 + thumb，按 presence 透明度）：只生成可见且透明度大于 0 的滚动条；
/// `Hidden`/`Auto` 不可见（`presence.visible == false`）或透明度为 0 时返回空。
///
/// 返回的元素是绝对定位到窗口坐标系的层（轨道在内容之上、不参与内容布局、不随内容滚动），
/// 由调用方追加到窗口根容器（与 `paint_scene` 同坐标系）。
#[must_use]
pub(crate) fn scrollbar_elements(
    render: &RenderContext<'_>,
    geometry: &ScrollGeometry,
    presence: ScrollBarPresence,
    style: ScrollBarStyle,
) -> Vec<AnyElement> {
    if !presence.visible || !presence.opacity.is_finite() || presence.opacity <= 0.0 {
        return Vec::new();
    }
    let opacity = presence.opacity.clamp(0.0, 1.0);
    let radius_dp = render.theme().snapshot().get(style.radius).dp();
    let mut out = Vec::new();
    for bar in [
        geometry.vertical_bar.as_ref(),
        geometry.horizontal_bar.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        let track_color = weighted(render, style.track, style.track_weight * opacity);
        if track_color.alpha() > 0.0 {
            out.push(bar_element(render, bar.track, radius_dp, track_color));
        }
        let thumb_color = weighted(render, style.thumb, opacity);
        if thumb_color.alpha() > 0.0 {
            out.push(bar_element(render, bar.thumb, radius_dp, thumb_color));
        }
    }
    out
}

/// 绘制一个滚动区域：视口裁剪层（含按偏移平移的内容场景）+ 滚动条 overlay 层。
///
/// `viewport_rect` 是父布局给视口盒的最终矩形（dp，窗口坐标）；`content` 是内容在内容坐标系
/// （原点 `(0, 0)`、自然尺寸）里的最终布局；`geometry` 是同一帧的 `ScrollGeometry`（偏移、滚动条
/// 轨道/thumb）；`presence` 是滚动条当前显隐/透明度（`state.scrollbar_presence(now, &tokens, reduced)`）。
/// 返回绝对定位到窗口坐标系的层：调用方把返回的元素追加到窗口根容器（与 `paint_scene` 同坐标系）。
/// 视口裁剪是矩形，内容在视口外不绘制；滚动条 overlay 不裁剪、不随内容滚动、不占内容布局。
#[must_use]
pub(crate) fn paint_scroll_area(
    render: &RenderContext<'_>,
    viewport_rect: Rect,
    content: &crate::box_model::LaidOutBox,
    geometry: &ScrollGeometry,
    presence: ScrollBarPresence,
    style: ScrollBarStyle,
) -> Vec<AnyElement> {
    let viewport_px = render.physical_rect(viewport_rect);
    let (offset_x, offset_y) = content_offset_px(render, geometry.offset);
    // 内容场景复用 Box 绘制（`paint_scene` 的绝对坐标相对它自己的原点）：把场景容器放在视口原点
    // 平移 −offset 处，裁剪容器再把整层裁到视口矩形。
    let scene = paint::paint_scene(content, render)
        .absolute()
        .left(px(render.physical_to_logical(offset_x)))
        .top(px(render.physical_to_logical(offset_y)));
    let clip = div()
        .absolute()
        .left(px(render.physical_to_logical(viewport_px.x)))
        .top(px(render.physical_to_logical(viewport_px.y)))
        .w(px(render.physical_to_logical(viewport_px.width)))
        .h(px(render.physical_to_logical(viewport_px.height)))
        .overflow_hidden()
        .child(scene);
    let mut layers: Vec<AnyElement> = Vec::new();
    layers.push(clip.into_any_element());
    layers.extend(scrollbar_elements(render, geometry, presence, style));
    layers
}

#[cfg(test)]
mod tests {
    //! 适配层滚动条绘制的纯几何/颜色单元测试（不打开窗口）：物理像素吸附、圆角夹取、`−offset`
    //! 平移、token 选色与 presence 透明度/隐藏。真实窗口的裁剪/像素探针在 `tests/scroll_wiring*.rs`
    //! （运行时挂接后）。

    #![allow(clippy::float_cmp, clippy::too_many_lines)]

    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::box_model::Box as LayoutBox;
    use crate::element::Element;
    use crate::geometry::Size;
    use crate::metrics::UiScale;
    use crate::scroll::{ScrollAxis, ScrollState};
    use crate::scroll_wiring::ScrollGeometry as Geometry;
    use crate::scroll_wiring::{ScrollBarOverlaySpec, scroll_geometry};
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

    /// 纵向（或横向）可滚动状态的几何：视口 300×100，内容 300×400（max 300）；按 `viewport_rect` 求几何。
    fn geometry_for(theme: &Theme, axis: ScrollAxis, viewport_rect: Rect) -> Geometry {
        let state = ScrollState::new();
        state.set_axis(axis);
        let (viewport, content) = if axis.scrolls_horizontal() {
            (Size::new(100.0, 300.0), Size::new(400.0, 300.0))
        } else {
            (Size::new(300.0, 100.0), Size::new(300.0, 400.0))
        };
        state.set_metrics(viewport, content);
        let element: Element<()> = crate::scroll::ScrollArea::new(state.clone())
            .axis(axis)
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("ScrollArea 产出 ScrollNode");
        scroll_geometry(
            node,
            viewport_rect,
            &ScrollBarOverlaySpec::from_theme(theme),
        )
    }

    /// 隐藏但不影响几何的 presence（不可见）。
    fn hidden_presence() -> ScrollBarPresence {
        ScrollBarPresence {
            visible: false,
            opacity: 0.0,
            fading: false,
        }
    }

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
        // 125%：物理像素 = dp × 1.25（10、2.5→3、10、120）；圆角 5。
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
    fn scrollbar_elements_follow_visibility_presence_and_scrollable_axes() {
        let theme = theme();
        let style = ScrollBarStyle::from_theme(&theme);
        let ctx = render_context(&theme, 1.0, 1.0);
        let vertical = geometry_for(
            &theme,
            ScrollAxis::Vertical,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        );
        assert!(vertical.vertical_bar.is_some());
        assert!(vertical.horizontal_bar.is_none());
        let shown = ScrollBarPresence {
            visible: true,
            opacity: 1.0,
            fading: false,
        };
        // 可见纵向滚动条：轨道 + thumb 两个元素。
        assert_eq!(scrollbar_elements(&ctx, &vertical, shown, style).len(), 2);
        // 淡出中（visible=true，opacity 0.5）：仍生成两个元素（alpha 由 presence.opacity 缩放）。
        let fading = ScrollBarPresence {
            visible: true,
            opacity: 0.5,
            fading: true,
        };
        assert_eq!(scrollbar_elements(&ctx, &vertical, fading, style).len(), 2);
        // Hidden / Auto 未显示（visible=false）或透明度 0：不生成任何元素（不绘制）。
        assert!(scrollbar_elements(&ctx, &vertical, hidden_presence(), style).is_empty());
        let zero = ScrollBarPresence {
            visible: true,
            opacity: 0.0,
            fading: true,
        };
        assert!(scrollbar_elements(&ctx, &vertical, zero, style).is_empty());
        // 双轴可滚动：纵向 + 横向各一组（4 个元素）。
        let both_state = ScrollState::new();
        both_state.set_axis(ScrollAxis::Both);
        both_state.set_metrics(Size::new(50.0, 40.0), Size::new(96.0, 96.0));
        let element: Element<()> = crate::scroll::ScrollArea::new(both_state.clone())
            .axis(ScrollAxis::Both)
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("scroll");
        let both = scroll_geometry(
            node,
            Rect::new(0.0, 0.0, 50.0, 40.0),
            &ScrollBarOverlaySpec::from_theme(&theme),
        );
        assert_eq!(scrollbar_elements(&ctx, &both, shown, style).len(), 4);
        // 不可滚动轴：内容不超过视口，没有滚动条几何 → 不生成元素。
        let short_state = ScrollState::new();
        short_state.set_axis(ScrollAxis::Vertical);
        short_state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 40.0));
        let element: Element<()> = crate::scroll::ScrollArea::new(short_state.clone())
            .axis(ScrollAxis::Vertical)
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("scroll");
        let short = scroll_geometry(
            node,
            Rect::new(0.0, 0.0, 300.0, 100.0),
            &ScrollBarOverlaySpec::from_theme(&theme),
        );
        assert!(short.vertical_bar.is_none());
        assert!(scrollbar_elements(&ctx, &short, shown, style).is_empty());
    }

    #[test]
    fn paint_scroll_area_layers_are_clip_plus_scrollbars() {
        let theme = theme();
        let style = ScrollBarStyle::from_theme(&theme);
        let ctx = render_context(&theme, 1.0, 1.0);
        let viewport_rect = Rect::new(20.0, 30.0, 300.0, 100.0);
        let geometry = geometry_for(&theme, ScrollAxis::Vertical, viewport_rect);
        let content = LayoutBox::new().height(crate::box_model::SizeRule::fixed(tokens::SPACE_10));
        let laid = crate::scroll_wiring::layout_box_content(
            &content,
            &theme,
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
        );
        let shown = ScrollBarPresence {
            visible: true,
            opacity: 1.0,
            fading: false,
        };
        // 可见滚动条：视口裁剪层 1 个 + 轨道/thumb 2 个。
        let layers = paint_scroll_area(&ctx, viewport_rect, &laid, &geometry, shown, style);
        assert_eq!(layers.len(), 3);
        // 隐藏滚动条：只有视口裁剪层（内容仍按视口裁剪绘制）。
        let layers = paint_scroll_area(
            &ctx,
            viewport_rect,
            &laid,
            &geometry,
            hidden_presence(),
            style,
        );
        assert_eq!(layers.len(), 1);
        // 偏移不改变层数（内容层在裁剪容器内平移，滚动条不随内容滚动）。
        let state = ScrollState::new();
        state.set_axis(ScrollAxis::Vertical);
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        state.scroll_to(Point::new(0.0, 120.0));
        let element: Element<()> = crate::scroll::ScrollArea::new(state.clone())
            .axis(ScrollAxis::Vertical)
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("scroll");
        let scrolled = scroll_geometry(
            node,
            viewport_rect,
            &ScrollBarOverlaySpec::from_theme(&theme),
        );
        assert_eq!(scrolled.offset.y, 120.0);
        let layers = paint_scroll_area(&ctx, viewport_rect, &laid, &scrolled, shown, style);
        assert_eq!(layers.len(), 3);
        // 纵向几何的滚动条矩形在视口右缘内缩处：x = 20 + 300 − 2 − 8 = 310。
        let bar = scrolled.vertical_bar.expect("纵向滚动条");
        approx(bar.track.origin.x, 310.0);
    }
}
