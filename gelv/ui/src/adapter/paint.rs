//! 把排布后的 Box 子树画成 GPUI 元素。
//!
//! 规则（与 box-model.md §5、elevation.md §5 一致）：
//! - 盒子的背景与边框画在自己的 border box 上；圆角只作用这一层；
//! - 子项画在父项之后；父项开启 clip 时，子项放进一个定位到父项 padding box、带
//!   `overflow_hidden` 的矩形裁剪容器里（裁剪是矩形的，不切圆角）；
//! - 所有 dp 几何都先吸附到物理像素网格（`RenderContext::physical_rect`），再换算回
//!   GPUI 的窗口逻辑像素，保证 1dp 线不出现半物理像素的双线。

use gelv_token::Color;
use gpui::{AnyElement, Div, Hsla, Rgba, Styled as _, div, prelude::*, px};

use crate::box_model::LaidOutBox;
use crate::contract::RenderContext;

/// 把已解析的 sRGB 颜色转成 GPUI 的颜色类型。
fn to_hsla(color: Color) -> Hsla {
    Rgba {
        r: color.r() as f32,
        g: color.g() as f32,
        b: color.b() as f32,
        a: color.a() as f32,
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
    if let Some(background) = node.paint.background {
        box_element = box_element.bg(to_hsla(render.color(background)));
    }
    let border_px = render.physical_len(node.paint.border_width);
    if let (Some(border_color), true) = (node.paint.border_color, border_px > 0) {
        box_element = box_element
            .border(px(render.physical_to_logical(border_px)))
            .border_color(to_hsla(render.color(border_color)));
    }
    let radius_px = render
        .physical_len(node.paint.radius)
        .min(border_box.width.min(border_box.height) / 2);
    if radius_px > 0 {
        box_element = box_element.rounded(px(render.physical_to_logical(radius_px)));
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
