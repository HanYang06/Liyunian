//! 浮层内容、Tooltip 与 Toast 的测量/绘制。

#[allow(clippy::wildcard_imports)]
use super::*;

use std::sync::Arc;

use gpui::{AnyElement, Styled as _, Window, div, prelude::*, px};

use crate::contract::{RenderContext, TextScene, TextSceneItem};
use crate::error::UiError;
use crate::geometry::{Point, Rect, Size};
use crate::overlays::ToastInfo;
use crate::overlays_wiring::{
    TOAST_ACTION_HEIGHT_DP, TOAST_CLOSE_SIZE_DP, TOAST_MAX_WIDTH_DP, TOAST_PADDING_DP,
    toast_action_rect, toast_close_rect,
};
use crate::runtime::{FocusRingPaint, OverlayContentScene, ToastButtonState, ToastPaintState};
use crate::state as state_layer;
use crate::state::StateSurface;
use crate::theme::Theme;
use crate::tokens;
use crate::typography::{FontCatalog, Text, TextWrap};

use crate::adapter::app::render_text_scene;
use crate::adapter::icon::paint_icon_items;
use crate::adapter::paint::{OverlayBandGroup, paint_bands, to_hsla};
use crate::adapter::text::TextShaper;
use crate::adapter::text_input;
use crate::adapter::view::{text_input_bands, text_input_scene_item};

/// 绘制一项 Popup/Modal 内容（表面 + 运行时已 lowering/布局好的内容场景 + 文本叶）；返回窗口级绝对定位元素。
///
/// 内容场景由运行时 RuntimeHook 挂载管线产出（内容内 Pressable/FocusScope 等目标、状态层、文本项与
/// 基础树同一身份/作用域）；本函数只做表面与按内容内边距平移绘制（内容局部坐标放在内层 div 里）。
/// 内容内目标获得焦点时的焦点环由 [`paint_overlay_layer`] 平移到窗口坐标后在窗口级叠加。
#[allow(clippy::too_many_arguments)] // 绘制上下文（window/render/theme/catalog）与项定位/进度参数都必要，bundling 到结构体反而增加调用噪音。
pub(crate) fn paint_overlay_content_scene(
    window: &mut Window,
    render: &RenderContext<'_>,
    theme: &Theme,
    catalog: &Arc<FontCatalog>,
    content: &OverlayContentScene,
    rect: Rect,
    surface: OverlaySurface,
    progress: f32,
    offset: Point,
) -> Result<AnyElement, UiError> {
    let padding = surface_padding(surface, false, theme);
    let inner = Rect::new(
        padding,
        padding,
        (rect.size.width - padding * 2.0).max(0.0),
        (rect.size.height - padding * 2.0).max(0.0),
    );
    let wrapper = positioned_wrapper(render, rect, offset, progress);
    let elevation_token = match surface {
        OverlaySurface::Overlay => tokens::ELEVATION_OVERLAY,
        OverlaySurface::Modal => tokens::ELEVATION_MODAL,
    };
    let mut children: Vec<AnyElement> = Vec::new();
    children.push(
        surface_div(render, theme, rect.size, elevation_token, SURFACE_RADIUS_DP)
            .into_any_element(),
    );
    let mut inner_elements: Vec<AnyElement> = Vec::new();
    inner_elements
        .push(crate::adapter::paint::paint_scene(&content.laid, render).into_any_element());
    inner_elements.extend(crate::adapter::paint::paint_state_overlays(
        &content.overlays,
        render,
    ));
    // 活动指示叠加层（Spinner 弧/不定进度段）：内容局部坐标，随内容内边距平移。
    inner_elements.extend(crate::adapter::paint::paint_motion_items(
        &content.motion_items,
        render,
    ));
    // 低层图标：内容 laid 树局部坐标，裁剪 = 有效裁剪 ∩ 内容内矩形（tone 已在运行时按当前状态闭包解析）。
    inner_elements.extend(paint_icon_items(&content.icons, render));
    // 文本项 + 内容内文本输入（文本/占位/光标/选区/组字下划线；局部坐标与裁剪，随内容内边距平移）。
    if !content.text_items.is_empty() || !content.text_inputs.is_empty() {
        let input_start = content.text_items.len();
        let mut items = content.text_items.clone();
        for placement in &content.text_inputs {
            items.push(text_input_scene_item(placement));
        }
        let scene = TextScene { items };
        let (text_elements, reports) = render_text_scene(window, render, theme, catalog, &scene)?;
        // 文本输入选区背景在文本之下；光标/组字下划线在文本之上（与基础树同一规则）。
        let mut selection_groups: Vec<OverlayBandGroup> = Vec::new();
        let mut caret_groups: Vec<OverlayBandGroup> = Vec::new();
        for (placement, report) in content
            .text_inputs
            .iter()
            .zip(reports.iter().skip(input_start))
        {
            let (selection, above) = text_input_bands(placement, report, theme, render);
            let clip_px = render.physical_rect(placement.clip);
            let clip = text_input::PaintRect {
                x: f64::from(clip_px.x),
                y: f64::from(clip_px.y),
                width: f64::from(clip_px.width),
                height: f64::from(clip_px.height),
            };
            if !selection.is_empty() {
                selection_groups.push(OverlayBandGroup {
                    clip,
                    bands: selection,
                });
            }
            if !above.is_empty() {
                caret_groups.push(OverlayBandGroup { clip, bands: above });
            }
        }
        inner_elements.extend(paint_bands(&selection_groups, render));
        inner_elements.extend(text_elements);
        inner_elements.extend(paint_bands(&caret_groups, render));
    }
    let pad_logical = render.physical_to_logical(render.physical_len(padding));
    let inner_w = render.physical_to_logical(
        render
            .physical_rect(Rect::new(0.0, 0.0, inner.size.width, inner.size.height))
            .width,
    );
    let inner_h = render.physical_to_logical(
        render
            .physical_rect(Rect::new(0.0, 0.0, inner.size.width, inner.size.height))
            .height,
    );
    let inner_div = div()
        .absolute()
        .left(px(pad_logical))
        .top(px(pad_logical))
        .w(px(inner_w))
        .h(px(inner_h))
        .children(inner_elements);
    children.push(inner_div.into_any_element());
    Ok(wrapper.children(children).into_any_element())
}

/// 把内容局部坐标的焦点环平移到窗口坐标（内容内目标获得焦点时在窗口级叠加绘制，不被内容容器裁剪）。
pub(super) fn shifted_focus_ring(
    ring: &FocusRingPaint,
    rect: Rect,
    padding: f64,
) -> FocusRingPaint {
    let mut shifted = *ring;
    shifted.rect = Rect::new(
        rect.origin.x + padding + ring.rect.origin.x,
        rect.origin.y + padding + ring.rect.origin.y,
        ring.rect.size.width,
        ring.rect.size.height,
    );
    shifted
}

/// Toast 按钮悬停/按下状态层背景（局部坐标；表面 = 抬升 overlay 表面 BG_OVERLAY + 共享状态层）。
/// 仅 hover/pressed 至少一个为真时返回背景元素；焦点环单独在窗口级绘制。
fn toast_button_background(
    render: &RenderContext<'_>,
    theme: &Theme,
    rect: Rect,
    state: ToastButtonState,
) -> Option<AnyElement> {
    let weights = state.weights;
    if !state.hovered && !state.pressed && weights.hover <= 0.0 && weights.pressed <= 0.0 {
        return None;
    }
    let snapshot = theme.snapshot();
    let paint = state_layer::paint_state(
        weights,
        StateSurface::Neutral(tokens::BG_OVERLAY),
        tokens::TEXT_PRIMARY,
        snapshot,
    );
    let physical = render.physical_rect(rect);
    let radius_dp = snapshot.get(tokens::RADIUS_2).dp();
    let radius_px = render.radius_px(radius_dp, physical.width, physical.height);
    let mut element = div()
        .absolute()
        .left(px(render.physical_to_logical(physical.x)))
        .top(px(render.physical_to_logical(physical.y)))
        .w(px(render.physical_to_logical(physical.width)))
        .h(px(render.physical_to_logical(physical.height)))
        .bg(to_hsla(paint.background));
    if radius_px > 0 {
        element = element.rounded(px(render.physical_to_logical(radius_px)));
    }
    Some(element.into_any_element())
}

/// Toast 动作/关闭按钮的焦点环（窗口坐标；焦点可见且焦点在该按钮上时返回）。
pub(super) fn toast_focus_ring(
    render: &RenderContext<'_>,
    theme: &Theme,
    info: &ToastInfo,
    state: ToastPaintState,
    rect: Rect,
) -> Option<FocusRingPaint> {
    let local = Rect::new(0.0, 0.0, rect.size.width, rect.size.height);
    let snapshot = theme.snapshot();
    let ring_for =
        |button: Option<Rect>, state: Option<ToastButtonState>| -> Option<FocusRingPaint> {
            let (button, state) = (button?, state?);
            state.focus_visible.then(|| FocusRingPaint {
                rect: Rect::new(
                    rect.origin.x + button.origin.x,
                    rect.origin.y + button.origin.y,
                    button.size.width,
                    button.size.height,
                ),
                radius_dp: snapshot.get(tokens::RADIUS_2).dp(),
                color: render.color(tokens::FOCUS_RING),
                width_dp: snapshot.get(tokens::BORDER_2).dp(),
                gap_dp: snapshot.get(tokens::SPACE_1).dp(),
            })
        };
    ring_for(toast_action_rect(local, info), state.action)
        .or_else(|| ring_for(toast_close_rect(local, info), state.close))
}

/// 测量 Tooltip 文本（caption，换行在 TOOLTIP_MAX_WIDTH_DP 内；含表面内边距）。
pub(crate) fn measure_tooltip(
    window: &mut Window,
    render: &RenderContext<'_>,
    theme: &Theme,
    catalog: &Arc<FontCatalog>,
    text: &str,
) -> Result<Size, UiError> {
    let padding = surface_padding(OverlaySurface::Overlay, true, theme);
    let mut shaper = TextShaper::from_window(window, render.app_scale());
    let layout = Text::caption(text)
        .wrap(TextWrap::Word)
        .layout(&mut shaper, catalog, theme, Some(TOOLTIP_MAX_WIDTH_DP))
        .map_err(|error| UiError::new(format!("Tooltip 文本排版失败: {error}")))?;
    let width = (layout.content_width + padding * 2.0).min(TOOLTIP_MAX_WIDTH_DP);
    Ok(Size::new(width, layout.size.height + padding * 2.0))
}

/// 绘制 Tooltip（overlay 表面、较小圆角 + caption 文本）。
#[allow(clippy::too_many_arguments)] // 绘制上下文与定位/进度参数都必要。
pub(crate) fn paint_tooltip(
    window: &mut Window,
    render: &RenderContext<'_>,
    theme: &Theme,
    catalog: &Arc<FontCatalog>,
    text: &str,
    rect: Rect,
    progress: f32,
    offset: Point,
) -> Result<AnyElement, UiError> {
    let padding = surface_padding(OverlaySurface::Overlay, true, theme);
    let inner_width = (rect.size.width - padding * 2.0).max(0.0);
    let mut shaper = TextShaper::from_window(window, render.app_scale());
    let layout = Text::caption(text)
        .wrap(TextWrap::Word)
        .layout(&mut shaper, catalog, theme, Some(inner_width.max(1.0)))
        .map_err(|error| UiError::new(format!("Tooltip 文本排版失败: {error}")))?;
    let _ = layout;
    let mut children: Vec<AnyElement> = Vec::new();
    children.push(
        surface_div(
            render,
            theme,
            rect.size,
            tokens::ELEVATION_OVERLAY,
            TOOLTIP_RADIUS_DP,
        )
        .into_any_element(),
    );
    let items = vec![TextSceneItem {
        text: Text::caption(text).wrap(TextWrap::Word),
        origin: Point::new(padding, padding),
        max_width: Some(inner_width),
        clip: None,
    }];
    let scene = TextScene { items };
    let (text_elements, _reports) = render_text_scene(window, render, theme, catalog, &scene)?;
    children.extend(text_elements);
    Ok(positioned_wrapper(render, rect, offset, progress)
        .children(children)
        .into_any_element())
}

/// 测量一条 Toast 的自然尺寸（消息完整换行不省略；Hug 宽受 TOAST_MAX_WIDTH_DP 限制；含内边距与可选动作行）。
pub(crate) fn measure_toast(
    window: &mut Window,
    render: &RenderContext<'_>,
    theme: &Theme,
    catalog: &Arc<FontCatalog>,
    info: &ToastInfo,
) -> Result<Size, UiError> {
    let padding = TOAST_PADDING_DP;
    let close_extra = if info.dismissible {
        TOAST_CLOSE_SIZE_DP + 4.0
    } else {
        0.0
    };
    let max_text = (TOAST_MAX_WIDTH_DP - padding * 2.0 - close_extra).max(1.0);
    let mut shaper = TextShaper::from_window(window, render.app_scale());
    let layout = Text::body(info.message.clone())
        .wrap(TextWrap::Word)
        .layout(&mut shaper, catalog, theme, Some(max_text))
        .map_err(|error| UiError::new(format!("Toast 消息排版失败: {error}")))?;
    let natural = (layout.content_width + padding * 2.0 + close_extra).min(TOAST_MAX_WIDTH_DP);
    let width = natural.max(padding * 2.0 + 48.0).min(TOAST_MAX_WIDTH_DP);
    let mut height = layout.size.height + padding * 2.0;
    if info.action_label.is_some() {
        height += TOAST_ACTION_HEIGHT_DP + 4.0;
    }
    Ok(Size::new(width, height))
}

/// 绘制一条 Toast（overlay 表面 + 消息文本 + 可选动作标签与关闭按钮「×」）。
#[allow(clippy::too_many_arguments)] // 绘制上下文与定位/进度参数都必要。
pub(crate) fn paint_toast(
    window: &mut Window,
    render: &RenderContext<'_>,
    theme: &Theme,
    catalog: &Arc<FontCatalog>,
    info: &ToastInfo,
    state: ToastPaintState,
    rect: Rect,
    progress: f32,
    offset: Point,
) -> Result<AnyElement, UiError> {
    let padding = TOAST_PADDING_DP;
    let local = Rect::new(0.0, 0.0, rect.size.width, rect.size.height);
    let close_extra = if info.dismissible {
        TOAST_CLOSE_SIZE_DP + 4.0
    } else {
        0.0
    };
    let max_text = (rect.size.width - padding * 2.0 - close_extra).max(1.0);
    let mut children: Vec<AnyElement> = Vec::new();
    children.push(
        surface_div(
            render,
            theme,
            rect.size,
            tokens::ELEVATION_OVERLAY,
            SURFACE_RADIUS_DP,
        )
        .into_any_element(),
    );
    // 按钮状态层（hover/pressed 背景）：在表面之上、文本之下；焦点环在窗口级叠加。
    if let (Some(button), Some(button_state)) = (toast_action_rect(local, info), state.action)
        && let Some(background) = toast_button_background(render, theme, button, button_state)
    {
        children.push(background);
    }
    if let (Some(button), Some(button_state)) = (toast_close_rect(local, info), state.close)
        && let Some(background) = toast_button_background(render, theme, button, button_state)
    {
        children.push(background);
    }
    // 消息文本（完整换行，不省略）。
    let mut items: Vec<TextSceneItem> = vec![TextSceneItem {
        text: Text::body(info.message.clone()).wrap(TextWrap::Word),
        origin: Point::new(padding, padding),
        max_width: Some(max_text),
        clip: None,
    }];
    // 动作标签（底部左侧按钮区域）。
    if let Some(action) = &info.action_label
        && let Some(button) = toast_action_rect(local, info)
    {
        let _ = action;
        let _ = button;
    }
    if let Some(label) = &info.action_label
        && let Some(button) = toast_action_rect(local, info)
    {
        items.push(TextSceneItem {
            text: Text::label(label.clone()),
            origin: Point::new(button.origin.x + 4.0, button.origin.y + 4.0),
            max_width: Some((button.size.width - 8.0).max(1.0)),
            clip: None,
        });
    }
    if info.dismissible
        && let Some(button) = toast_close_rect(local, info)
    {
        items.push(TextSceneItem {
            text: Text::label("×"),
            origin: Point::new(button.origin.x + 6.0, button.origin.y + 2.0),
            max_width: Some((button.size.width - 8.0).max(1.0)),
            clip: None,
        });
    }
    let scene = TextScene { items };
    let (text_elements, _reports) = render_text_scene(window, render, theme, catalog, &scene)?;
    children.extend(text_elements);
    Ok(positioned_wrapper(render, rect, offset, progress)
        .children(children)
        .into_any_element())
}
