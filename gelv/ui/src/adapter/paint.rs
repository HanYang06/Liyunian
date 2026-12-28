//! 把排布后的 Box 子树画成 GPUI 元素。
//!
//! 规则（与 box-model.md §5、elevation.md §5 一致）：
//! - 盒子的背景与边框画在自己的 border box 上；圆角只作用这一层；
//! - 子项画在父项之后；父项开启 clip 时，子项放进一个定位到父项 padding box、带
//!   `overflow_hidden` 的矩形裁剪容器里（裁剪是矩形的，不切圆角）；
//! - 所有 dp 几何都先吸附到物理像素网格（`RenderContext::physical_rect`），再换算回
//!   GPUI 的窗口逻辑像素，保证 1dp 线不出现半物理像素的双线；边框线宽与圆角分别走
//!   `border_px`（至少 1 物理像素）与 `radius_px`（取整后夹到半边长）。
//! - `Box::elevation` 的配对表面与边界来自解析后的 `ResolvedElevation`；外阴影映射为 GPUI 的
//!   `BoxShadow`：`blur_radius` 直接对应高斯标准差 σ（GPUI/D3D11 把它当作 σ，不做 CSS 的
//!   2σ 换算），`spread_radius` 允许正负，偏移与圆角都用同一份物理像素吸附后的几何；
//!   阴影画在盒子的 border box 外、遵守本盒圆角，不被本盒 clip 裁掉，但受祖先 `overflow_hidden`
//!   矩形遮罩裁剪；阴影长度按逻辑单位（dp × 应用缩放）交给 GPUI，由它在着色器/场景里按系统 DPI
//!   重算，不拉伸位图。
//! - 颜色来自 `crate::color::Srgb`（sRGB 编码值，带 alpha）。半透明颜色不在 CPU 预合成，
//!   而是交给 GPUI 的 D3D11 路径：渲染目标 `B8G8R8A8_UNORM`（非 `_SRGB`），混合状态
//!   `SRC_ALPHA` / `INV_SRC_ALPHA` / `ADD`，着色器输出 sRGB 编码值，因此混合结果就是
//!   color-surfaces §2 约定的 sRGB 编码值 source-over，不需要线性空间转换；真实窗口
//!   像素探针见 `tests/color_blending.rs`，路径出处见 `docs/notes/2026-12-26/2026-12-26-metrics-color.md`。

use crate::box_model::LaidOutBox;
use crate::color::Srgb;
use crate::contract::{RenderContext, TextNode};
use crate::geometry::Rect;
use gpui::{
    AnyElement, Bounds, BoxShadow, Div, Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels,
    Rgba, StrokeOptions, Styled as _, TextAlign, canvas, div, point, prelude::*, px,
};

use crate::runtime::{FocusRingPaint, MotionPaintItem, MotionPaintKind, StateOverlay};
use crate::tokens;

use super::text::ShapedText;

/// 三次贝塞尔近似四分之一圆的控制点比例（k = 4(√2 − 1) / 3），与图标/圆点绘制同一近似。
const KAPPA: f64 = 0.552_284_749_831_0;

/// 一条叠加色带（物理像素）：选区背景、光标竖线、组字下划线共用（颜色来自语义 token）。
pub(crate) struct PaintBand {
    /// 物理像素矩形（已吸附物理像素网格）。
    pub(crate) rect: super::text_input::PaintRect,
    /// 填充颜色（sRGB 编码值，保留 alpha）。
    pub(crate) color: Srgb,
}

/// 一个裁剪容器内的叠加色带组：clip 为内容区裁剪矩形（物理像素），色带坐标是窗口物理像素。
pub(crate) struct OverlayBandGroup {
    /// 裁剪矩形（物理像素；窗口坐标）。
    pub(crate) clip: super::text_input::PaintRect,
    /// 该裁剪内的色带（物理像素；窗口坐标）。
    pub(crate) bands: Vec<PaintBand>,
}

/// 绘制文本输入的叠加层（选区背景在文本之下；光标/组字下划线在文本之上）：每个组是一个
/// `overflow_hidden` 的裁剪容器（文本内容区 ∩ 有效裁剪），色带绝对定位在容器内。
pub(crate) fn paint_bands(
    groups: &[OverlayBandGroup],
    render: &RenderContext<'_>,
) -> Vec<AnyElement> {
    let logical = |value: f64| render.physical_to_logical(value.round() as i32);
    groups
        .iter()
        .map(|group| {
            let mut children: Vec<AnyElement> = Vec::with_capacity(group.bands.len());
            for band in &group.bands {
                children.push(
                    div()
                        .absolute()
                        .left(px(logical(band.rect.x - group.clip.x)))
                        .top(px(logical(band.rect.y - group.clip.y)))
                        .w(px(logical(band.rect.width)))
                        .h(px(logical(band.rect.height)))
                        .bg(to_hsla(band.color))
                        .into_any_element(),
                );
            }
            div()
                .absolute()
                .left(px(logical(group.clip.x)))
                .top(px(logical(group.clip.y)))
                .w(px(logical(group.clip.width)))
                .h(px(logical(group.clip.height)))
                .overflow_hidden()
                .children(children)
                .into_any_element()
        })
        .collect()
}

/// 把已解析的 sRGB 颜色转成 GPUI 的颜色类型。
///
/// GPUI 用 `Hsla` 保存样式颜色，着色器再还原成 sRGB 编码的 `Rgba`；这里只做颜色类型转换，
/// 不做线性化、亮度变换或 alpha 预乘，混合空间由 GPUI/D3D11 的 UNORM 路径保持不变。
pub(crate) fn to_hsla(color: Srgb) -> Hsla {
    Rgba {
        r: color.red() as f32,
        g: color.green() as f32,
        b: color.blue() as f32,
        a: color.alpha() as f32,
    }
    .into()
}

/// 画整棵 Box 场景：先给根盒子一个铺满视口的相对定位容器，再把根节点与子项绝对定位进去。
pub(crate) fn paint_scene(root: &LaidOutBox, render: &RenderContext<'_>) -> Div {
    let mut elements: Vec<AnyElement> = Vec::new();
    append_node(&mut elements, root, render, (0, 0));
    div().relative().size_full().children(elements)
}

/// 绘制状态层叠画：在基础 Box 场景之后、文本之前，按目标内容根的 border box（裁剪到有效裁剪）
/// 与圆角叠画 `paint_state` 合成出的背景色。焦点环与文本前景不在这里处理。
pub(crate) fn paint_state_overlays(
    overlays: &[StateOverlay],
    render: &RenderContext<'_>,
) -> Vec<AnyElement> {
    overlays
        .iter()
        .map(|overlay| {
            let rect = render.physical_rect(overlay.rect);
            let radius_px = render.radius_px(overlay.radius_dp, rect.width, rect.height);
            let mut element = div()
                .absolute()
                .left(px(render.physical_to_logical(rect.x)))
                .top(px(render.physical_to_logical(rect.y)))
                .w(px(render.physical_to_logical(rect.width)))
                .h(px(render.physical_to_logical(rect.height)))
                .bg(to_hsla(overlay.color));
            if radius_px > 0 {
                element = element.rounded(px(render.physical_to_logical(radius_px)));
            }
            element.into_any_element()
        })
        .collect()
}

/// 绘制活动指示叠加层（运行时驱动的相位）：Spinner 弧段与 Progress 不定进度段。
///
/// 每个绘制项按物理像素吸附的盒子矩形定位并尊重有效裁剪（`overflow_hidden` 裁剪容器）；Spinner 用
/// 圆头描边弧沿内接圆旋转（相位 0 在 12 点钟方向起、顺时针 90° 弧），按盒子边框线宽取弧宽并不细于
/// 1 物理像素；不定进度用圆角填充重绘轨道底色并在其上按相位滑动 1/3 宽强调段（减少动态效果下相位
/// 固定为 0，停在左端静态起点）。颜色都是运行时已解析的 sRGB；适配层不读时钟与 token。
pub(crate) fn paint_motion_items(
    items: &[MotionPaintItem],
    render: &RenderContext<'_>,
) -> Vec<AnyElement> {
    let app_scale = render.app_scale();
    let mut elements: Vec<AnyElement> = Vec::with_capacity(items.len());
    for item in items {
        let rect = render.physical_rect(item.rect);
        if rect.width <= 0 || rect.height <= 0 {
            continue;
        }
        let item = *item;
        let canvas = canvas(
            |_, _, _| {},
            move |bounds, (), window, _cx| {
                paint_motion_item(&item, app_scale, bounds, window);
            },
        )
        .absolute()
        .w(px(render.physical_to_logical(rect.width)))
        .h(px(render.physical_to_logical(rect.height)));
        match item.clip.map(|clip| render.physical_rect(clip)) {
            Some(clip) if clip.width > 0 && clip.height > 0 => {
                let canvas = canvas
                    .left(px(render.physical_to_logical(rect.x - clip.x)))
                    .top(px(render.physical_to_logical(rect.y - clip.y)));
                elements.push(
                    div()
                        .absolute()
                        .left(px(render.physical_to_logical(clip.x)))
                        .top(px(render.physical_to_logical(clip.y)))
                        .w(px(render.physical_to_logical(clip.width)))
                        .h(px(render.physical_to_logical(clip.height)))
                        .overflow_hidden()
                        .child(canvas)
                        .into_any_element(),
                );
            }
            Some(_) => {}
            None => {
                elements.push(
                    canvas
                        .left(px(render.physical_to_logical(rect.x)))
                        .top(px(render.physical_to_logical(rect.y)))
                        .into_any_element(),
                );
            }
        }
    }
    elements
}

/// 在 `bounds`（窗口逻辑像素）内绘制单个活动指示项（Spinner 弧或不定进度轨道+段）。
fn paint_motion_item(
    item: &MotionPaintItem,
    app_scale: f64,
    bounds: Bounds<Pixels>,
    window: &mut gpui::Window,
) {
    let scale = f64::from(window.scale_factor());
    if !scale.is_finite() || scale <= 0.0 || !app_scale.is_finite() || app_scale <= 0.0 {
        return;
    }
    let x = bounds.origin.x.to_f64();
    let y = bounds.origin.y.to_f64();
    let width = bounds.size.width.to_f64();
    let height = bounds.size.height.to_f64();
    if !x.is_finite() || !y.is_finite() || width <= 0.0 || height <= 0.0 {
        return;
    }
    match item.kind {
        MotionPaintKind::Spinner => {
            let stroke = (item.border_dp * app_scale).max(1.0 / scale);
            let cx = x + width / 2.0;
            let cy = y + height / 2.0;
            let radius = (width.min(height) - stroke) / 2.0;
            if radius <= 0.0 {
                return;
            }
            let start = -std::f64::consts::FRAC_PI_2 + item.phase * std::f64::consts::TAU;
            let sweep = std::f64::consts::FRAC_PI_2;
            let steps = 12_u32;
            let mut builder = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: stroke as f32,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                miter_limit: 4.0,
            }));
            for step in 0..=steps {
                let t = f64::from(step) / f64::from(steps);
                let angle = start + sweep * t;
                let x_pos = cx + radius * angle.cos();
                let y_pos = cy + radius * angle.sin();
                let point = point(px(x_pos as f32), px(y_pos as f32));
                if step == 0 {
                    builder.move_to(point);
                } else {
                    builder.line_to(point);
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, to_hsla(item.color));
            }
        }
        MotionPaintKind::Indeterminate => {
            let radius = (item.radius_dp * app_scale).clamp(0.0, height / 2.0);
            if let Some(track) = item.track {
                let mut builder = PathBuilder::fill();
                push_rounded_rect(&mut builder, x, y, width, height, radius);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, to_hsla(track));
                }
            }
            let segment_width = width / 3.0;
            let travel = (width - segment_width).max(0.0);
            let segment_x = x + item.phase.clamp(0.0, 1.0) * travel;
            let mut builder = PathBuilder::fill();
            push_rounded_rect(&mut builder, segment_x, y, segment_width, height, radius);
            if let Ok(path) = builder.build() {
                window.paint_path(path, to_hsla(item.color));
            }
        }
    }
}

/// 往路径构造器追加一个圆角矩形（逻辑像素坐标；圆角用三次贝塞尔近似，半径夹到半边长）。
fn push_rounded_rect(
    builder: &mut PathBuilder,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
) {
    let r = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    let to_point = |px_x: f64, px_y: f64| point(px(px_x as f32), px(px_y as f32));
    if r <= 0.0 {
        builder.move_to(to_point(x, y));
        builder.line_to(to_point(x + width, y));
        builder.line_to(to_point(x + width, y + height));
        builder.line_to(to_point(x, y + height));
        builder.close();
        return;
    }
    let k = r * KAPPA;
    builder.move_to(to_point(x + r, y));
    builder.line_to(to_point(x + width - r, y));
    builder.cubic_bezier_to(
        to_point(x + width, y + r),
        to_point(x + width - r + k, y),
        to_point(x + width, y + r - k),
    );
    builder.line_to(to_point(x + width, y + height - r));
    builder.cubic_bezier_to(
        to_point(x + width - r, y + height),
        to_point(x + width, y + height - r + k),
        to_point(x + width - r + k, y + height),
    );
    builder.line_to(to_point(x + r, y + height));
    builder.cubic_bezier_to(
        to_point(x, y + height - r),
        to_point(x + r - k, y + height),
        to_point(x, y + height - r + k),
    );
    builder.line_to(to_point(x, y + r));
    builder.cubic_bezier_to(
        to_point(x + r, y),
        to_point(x, y + r - k),
        to_point(x + r - k, y),
    );
    builder.close();
}

/// 绘制窗口级焦点环：在基础树与文本之后、所有裁剪之外，按控件 border box 外扩「间隔 + 环宽」
/// 绘制两层圆角描边——外层为 `color.focus.ring` 的环，内侧间隔以 `color.focus.ringoffset` 填充，
/// 环宽/间隔/圆角都随应用缩放吸附到物理像素。
pub(crate) fn paint_focus_ring(
    ring: Option<&FocusRingPaint>,
    render: &RenderContext<'_>,
) -> Vec<AnyElement> {
    let Some(ring) = ring else {
        return Vec::new();
    };
    let ring_px = render.border_px(ring.width_dp);
    let gap_px = render.border_px(ring.gap_dp);
    // 物理像素口径：环宽与间隔各自至少 1 物理像素，外扩矩形先吸附物理网格。
    let outer_dp = ring.width_dp + ring.gap_dp;
    let outer = render.physical_rect(Rect::new(
        ring.rect.origin.x - outer_dp,
        ring.rect.origin.y - outer_dp,
        ring.rect.size.width + 2.0 * outer_dp,
        ring.rect.size.height + 2.0 * outer_dp,
    ));
    let radius_px = render.radius_px(ring.radius_dp + outer_dp, outer.width, outer.height);
    let ring_offset = to_hsla(render.color(tokens::FOCUS_RINGOFFSET));
    let ring_color = to_hsla(ring.color);
    let layer = |border_px: i32, color: Hsla| -> AnyElement {
        let mut element = div()
            .absolute()
            .left(px(render.physical_to_logical(outer.x)))
            .top(px(render.physical_to_logical(outer.y)))
            .w(px(render.physical_to_logical(outer.width)))
            .h(px(render.physical_to_logical(outer.height)))
            .border(px(render.physical_to_logical(border_px)))
            .border_color(color);
        if radius_px > 0 {
            element = element.rounded(px(render.physical_to_logical(radius_px)));
        }
        element.into_any_element()
    };
    vec![
        layer(ring_px + gap_px, ring_offset),
        layer(ring_px, ring_color),
    ]
}

/// 递归追加一个节点：先画自己的背景/边框，再按 clip 与否追加子项。
///
/// `origin` 是当前坐标系的物理像素原点（窗口原点，或最近一层裁剪容器的 padding box 原点）。
fn append_node(
    elements: &mut Vec<AnyElement>,
    node: &LaidOutBox,
    render: &RenderContext<'_>,
    origin: (i32, i32),
) {
    let border_box = render.physical_rect(node.geometry.border_box);
    let rel_x = border_box.x - origin.0;
    let rel_y = border_box.y - origin.1;
    let mut box_element = div()
        .absolute()
        .left(px(render.physical_to_logical(rel_x)))
        .top(px(render.physical_to_logical(rel_y)))
        .w(px(render.physical_to_logical(border_box.width)))
        .h(px(render.physical_to_logical(border_box.height)));
    // elevation 统一配对：背景与边框颜色只来自等级解析结果；没有 elevation 时走原来的语义色 token。
    let (background, border_color) = if let Some(elevation) = &node.paint.elevation {
        (Some(elevation.surface), elevation.border)
    } else {
        (
            node.paint.background.map(|token| render.color(token)),
            node.paint.border_color.map(|token| render.color(token)),
        )
    };
    if let Some(background) = background {
        box_element = box_element.bg(to_hsla(background));
    }
    let border_px = render.border_px(node.paint.border_width);
    if let (Some(border_color), true) = (border_color, border_px > 0) {
        box_element = box_element
            .border(px(render.physical_to_logical(border_px)))
            .border_color(to_hsla(border_color));
    }
    let radius_px = render.radius_px(node.paint.radius, border_box.width, border_box.height);
    if radius_px > 0 {
        box_element = box_element.rounded(px(render.physical_to_logical(radius_px)));
    }
    // 多层外阴影：列表顺序即绘制顺序（后列出的层叠在上面）；blur_radius 就是高斯 sigma。
    if let Some(elevation) = &node.paint.elevation
        && !elevation.shadow.is_empty()
    {
        let shadows: Vec<BoxShadow> = elevation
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
        box_element = box_element.shadow(shadows);
    }
    elements.push(box_element.into_any_element());

    let clips = node.geometry.clip_rect.is_some();
    if clips {
        // 裁剪容器定位在 padding box；子项坐标改为相对它的原点。
        let padding_box = render.physical_rect(node.geometry.padding_box);
        let wrapper_x = padding_box.x - origin.0;
        let wrapper_y = padding_box.y - origin.1;
        let mut wrapper = div()
            .absolute()
            .left(px(render.physical_to_logical(wrapper_x)))
            .top(px(render.physical_to_logical(wrapper_y)))
            .w(px(render.physical_to_logical(padding_box.width)))
            .h(px(render.physical_to_logical(padding_box.height)))
            .overflow_hidden();
        let mut clipped_children: Vec<AnyElement> = Vec::new();
        for child in &node.children {
            append_node(
                &mut clipped_children,
                child,
                render,
                (padding_box.x, padding_box.y),
            );
        }
        wrapper = wrapper.children(clipped_children);
        elements.push(wrapper.into_any_element());
    } else {
        for child in &node.children {
            append_node(elements, child, render, origin);
        }
    }
}

/// 文本绘制分支（`contract::Node::Text`）：把已塑形的行画进与 Box 相同的坐标系。
///
/// - 文本原点（dp）吸附到物理像素网格后再换算回窗口逻辑像素（与 Box 相同的取整口径）；
/// - 每簇的排版位置（`x_dp`/`y_dp`，已含对齐偏移、逐簇 tracking 推进与按行基线的基线对齐）
///   换算成相对 canvas 原点的逻辑像素偏移，逐簇调用 GPUI `ShapedLine::paint`；
/// - `node.clip` 为 `Some` 时，用与 Box 裁剪相同的“物理像素吸附矩形 + `overflow_hidden`”容器
///   包住文本（只沿矩形裁剪、不切圆角）；`None` 时不加容器；
/// - 文本不先排成位图：字形由 GPUI 在 paint 阶段按当前窗口缩放直接栅格化。
pub(crate) fn paint_text(
    node: &TextNode,
    shaped: &ShapedText,
    render: &RenderContext<'_>,
) -> AnyElement {
    let info = &shaped.info;
    let app_scale = render.app_scale();
    let text_box = render.physical_rect(Rect::new(
        node.origin.x,
        node.origin.y,
        info.width_dp.max(0.0),
        info.height_dp.max(0.0),
    ));
    let line_height_px = px((info.line_height_dp * app_scale) as f32);
    // 逐簇：簇行盒相对节点原点的逻辑像素偏移（dp × app_scale；不逐簇吸附，保持 tracking/对齐精度）。
    let glyph_runs: Vec<(gpui::ShapedLine, f32, f32)> = shaped
        .glyph_runs
        .iter()
        .map(|run| {
            (
                run.line.clone(),
                (run.x_dp * app_scale) as f32,
                (run.y_dp * app_scale) as f32,
            )
        })
        .collect();
    let text_element = canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            for (line, x, y) in &glyph_runs {
                let line_origin = point(bounds.origin.x + px(*x), bounds.origin.y + px(*y));
                let _ = line.paint(
                    line_origin,
                    line_height_px,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        },
    )
    .absolute()
    .w(px(render.physical_to_logical(text_box.width)))
    .h(px(render.physical_to_logical(text_box.height)));
    match node.clip {
        Some(clip) => {
            let clip_px = render.physical_rect(clip);
            let text_element = text_element
                .left(px(render.physical_to_logical(text_box.x - clip_px.x)))
                .top(px(render.physical_to_logical(text_box.y - clip_px.y)));
            div()
                .absolute()
                .left(px(render.physical_to_logical(clip_px.x)))
                .top(px(render.physical_to_logical(clip_px.y)))
                .w(px(render.physical_to_logical(clip_px.width)))
                .h(px(render.physical_to_logical(clip_px.height)))
                .overflow_hidden()
                .child(text_element)
                .into_any_element()
        }
        None => text_element
            .left(px(render.physical_to_logical(text_box.x)))
            .top(px(render.physical_to_logical(text_box.y)))
            .into_any_element(),
    }
}
