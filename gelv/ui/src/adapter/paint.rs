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
//!   像素探针见 `tests/color_blending.rs`，路径出处见 `docs/notes/2026-12-26-metrics-color.md`。

use crate::box_model::LaidOutBox;
use crate::color::Srgb;
use crate::contract::{RenderContext, TextNode};
use crate::geometry::Rect;
use gpui::{
    AnyElement, BoxShadow, Div, Hsla, Rgba, Styled as _, TextAlign, canvas, div, point, prelude::*,
    px,
};

use super::text::ShapedText;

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
/// - 文本原点（dp）与每行行盒顶部都吸附到物理像素网格后再换算回窗口逻辑像素（与 Box 相同的取整口径）；
/// - 每行调用 GPUI `ShapedLine::paint`：行盒左上角为原点，基线由 GPUI 按
///   `(行高 - ascent - descent) / 2 + ascent` 计算，与适配层测出的首行基线一致；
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
    // 每行行盒顶部相对文本原点的逻辑像素偏移：逐行按 dp 位置吸附到物理像素网格（避免行距漂移）。
    let line_offsets: Vec<f32> = (0..shaped.lines.len())
        .map(|index| {
            let top_dp = node.origin.y + index as f64 * info.line_height_dp;
            let top_px = render.physical_px(top_dp).round() as i32;
            render.physical_to_logical(top_px - text_box.y)
        })
        .collect();
    let lines: Vec<gpui::ShapedLine> = shaped.lines.clone();
    let text_element = canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            for (line, offset) in lines.iter().zip(line_offsets.iter()) {
                let line_origin = point(bounds.origin.x, bounds.origin.y + px(*offset));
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
