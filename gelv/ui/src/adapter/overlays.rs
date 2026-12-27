//! 浮层与 Toast 的 GPUI 绘制（窗口级浮层宿主层）。
//!
//! 设计依据：overlays.md（`3 层级、`4 定位、`8 视口/裁剪）、color-surfaces.md（scrim 与浮层表面角色）、
//! elevation.md（overlay/modal 阴影与配对表面/边框）、motion.md（OverlayEnter/Exit、TooltipEnter/Hide、
//! ToastEnter/Exit）。本文件只做绘制与测量辅助：排序/可见性/输入资格由 [`crate::overlays_wiring::OverlayWiring`]
//! 与 [`crate::overlays::OverlayHost`] 决定，运行时按 `effective_order` 逐项组装 [`OverlayPaintItem`] 交给
//! [`paint_overlay_layer`]。
//!
//! 规则：
//! - scrim 用 `color.bg.scrim` 覆盖全视口（绘制在对应模态内容之下）；指针拦截由运行时按 `background_inert`
//!   与 `pointer_target` 路由，不依赖 GPUI 命中；
//! - 弹出层按定位结果 `rect` 绝对定位到窗口坐标（不受普通祖先裁剪），表面用 elevation 配对（overlay 用于
//!   Popup/Tooltip/Toast、modal 用于 Modal）：配对背景、边框（`border.1` 线宽）、圆角（Popup/Modal/Toast 取
//!   `radius.5` 12dp、Tooltip 取 `radius.3` 6dp）与外阴影都走 [`crate::elevation::resolve`] 与既有物理像素
//!   口径；内容子树 lowering 后按 `paint_scene` 绘制（不被普通祖先 clip），内容自身 clip/滚动按内容容器；
//! - 进场/退场进度 `progress`（0..=1，来自接线的 TransitionRuntime；减少动态效果恒为 1）驱动 wrapper 整体
//!   透明度与向下位移（进度 0 时下移 `offset`），除减少动态效果或槽位用尽外立即完成；Closing 期间仍绘制但
//!   运行时不会把输入路由给它；
//! - Toast 项：表面 elevation.overlay + 消息文本（纯文本、完整换行不省略）+ 可选动作标签与关闭按钮「×」；
//!   按钮命中矩形由 [`crate::overlays_wiring::toast_action_rect`]/[`toast_close_rect`] 给出（与绘制同一口径）；
//! - 文本全部经 `render_text_scene` 逐簇塑形/绘制（与公开 Text 场景同一管线）；本模块不新造字体/颜色值。

use std::sync::Arc;

use gpui::{AnyElement, BoxShadow, Div, Rgba, Styled as _, Window, div, prelude::*, px};

use crate::color::Srgb;
use crate::contract::{RenderContext, TextScene, TextSceneItem};
use crate::elevation;
use crate::error::UiError;
use crate::geometry::{Point, Rect, Size};
use crate::overlays::ToastInfo;
use crate::overlays_wiring::{
    TOAST_ACTION_HEIGHT_DP, TOAST_ACTION_WIDTH_DP, TOAST_CLOSE_SIZE_DP, TOAST_MAX_WIDTH_DP,
    TOAST_PADDING_DP, toast_action_rect, toast_close_rect,
};
use crate::runtime::{FocusRingPaint, OverlayContentScene, ToastButtonState, ToastPaintState};
use crate::state as state_layer;
use crate::state::StateSurface;
use crate::theme::Theme;
use crate::time::Clock;
use crate::tokens;
use crate::typography::{FontCatalog, Text, TextWrap};
use gelv_token::Elevation;

use super::app::render_text_scene;
use super::icon::paint_icon_items;
use super::image::ImageStage;
use super::paint::{OverlayBandGroup, paint_bands, paint_focus_ring, to_hsla};
use super::text::TextShaper;
use super::text_input;
use super::view::{text_input_bands, text_input_scene_item};

/// Tooltip 文本的最大宽度（dp；超出换行；完整显示不省略）。
pub(crate) const TOOLTIP_MAX_WIDTH_DP: f64 = 320.0;
/// 浮层表面圆角（radius.5 = 12dp，dp 数值）。
const SURFACE_RADIUS_DP: f64 = 12.0;
/// Tooltip 表面圆角（radius.3 = 6dp，dp 数值）。
const TOOLTIP_RADIUS_DP: f64 = 6.0;

/// 浮层表面外观等级。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlaySurface {
    /// 非模态浮层/Tooltip 使用 `elevation.overlay`（Tooltip 在绘制时改用更小圆角）。
    Overlay,
    /// 模态使用 `elevation.modal`。
    Modal,
}

/// 浮层内容种类（绘制项）。
pub(crate) enum OverlayPaintKind<'a> {
    /// Popup/Modal 的内容场景（运行时 RuntimeHook 挂载管线已 lowering/布局：laid 树、状态层、文本项、焦点环）。
    Content {
        /// 运行时产出的该浮层内容 laid 场景（按声明键；内容内交互目标与状态层/焦点环与基础树同一管线）。
        scene: &'a OverlayContentScene,
    },
    /// Tooltip 的纯文本。
    Tooltip {
        /// 提示文本。
        text: &'a str,
    },
    /// 单条 Toast（表面 + 消息 + 可选动作/关闭按钮；按钮状态层与焦点环）。
    Toast {
        /// Toast 快照（消息/tone/动作标签/关闭按钮）。
        info: ToastInfo,
        /// 动作/关闭按钮的 hover/pressed/focus 绘制状态（运行时按指针与焦点模型给出）。
        state: ToastPaintState,
    },
}

/// 一项要绘制的浮层层内容（由运行时按 `OverlayHost::effective_order` 组装）。
pub(crate) struct OverlayPaintItem<'a> {
    /// 声明键（诊断用；绘制不消费，保留给失败产物/后续调试）。
    #[allow(dead_code)]
    pub key: crate::overlays::OverlayKey,
    /// 最终窗口矩形（dp；Toast 项为堆叠布局矩形）。
    pub rect: Rect,
    /// 过渡进度 0..=1（0 完全透明并下移 offset，1 完全显示）。
    pub progress: f32,
    /// 未完成时的位移（dp，向下为正）。
    pub offset: Point,
    /// 是否在该项之下绘制模态 scrim（Modal 条目为 true）。
    pub scrim: bool,
    /// 表面等级。
    pub surface: OverlaySurface,
    /// 内容种类。
    pub kind: OverlayPaintKind<'a>,
}

/// 表面内边距（dp）：Popup/Modal/Toast 取 space.4 = 12dp；Tooltip 取 space.3 = 8dp。
fn surface_padding(surface: OverlaySurface, kind_is_tooltip: bool, theme: &Theme) -> f64 {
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
fn positioned_wrapper(render: &RenderContext<'_>, rect: Rect, offset: Point, opacity: f32) -> Div {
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
fn surface_div(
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
    inner_elements.push(super::paint::paint_scene(&content.laid, render).into_any_element());
    inner_elements.extend(super::paint::paint_state_overlays(
        &content.overlays,
        render,
    ));
    // 活动指示叠加层（Spinner 弧/不定进度段）：内容局部坐标，随内容内边距平移。
    inner_elements.extend(super::paint::paint_motion_items(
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
fn shifted_focus_ring(ring: &FocusRingPaint, rect: Rect, padding: f64) -> FocusRingPaint {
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
fn toast_focus_ring(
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

/// 绘制整层浮层（按运行时给出的顺序；模态条目前插入 scrim）。返回可直接追加到根视图的元素列表。
///
/// 内容项用运行时产出的内容场景绘制；内容内目标获得焦点时，其焦点环（内容局部坐标）平移成窗口坐标后
/// 紧跟在内容项之后叠加绘制（窗口级、不被内容容器裁剪）。
pub(crate) fn paint_overlay_layer<M: Clone + 'static>(
    window: &mut Window,
    render: &RenderContext<'_>,
    theme: &Theme,
    catalog: &Arc<FontCatalog>,
    items: &[OverlayPaintItem<'_>],
    mut image_stage: Option<&mut ImageStage<M>>,
) -> Result<Vec<AnyElement>, UiError> {
    let mut elements: Vec<AnyElement> = Vec::new();
    for item in items {
        if item.scrim {
            elements.push(paint_scrim(render, item.progress));
        }
        match &item.kind {
            OverlayPaintKind::Content { scene } => {
                elements.push(paint_overlay_content_scene(
                    window,
                    render,
                    theme,
                    catalog,
                    scene,
                    item.rect,
                    item.surface,
                    item.progress,
                    item.offset,
                )?);
                // 内容内的图像叶：ImageStage 已按身份键（overlay 前缀）对账/解码/轮询；这里按该内容的
                // 精确键集合在其浮层层序里绘制（窗口坐标，裁剪已与内容内矩形相交 + 自身有效裁剪）。
                if let Some(stage) = image_stage.as_deref_mut()
                    && !scene.image_keys.is_empty()
                {
                    let in_scene = |key: &str| scene.image_keys.iter().any(|own| own == key);
                    elements.extend(stage.paint_filtered(render, in_scene)?);
                    // Error 占位 chrome（图标 + 可选短文案）：仅本内容键集合内的 Error 项。
                    let errors: Vec<_> = stage
                        .error_items()
                        .into_iter()
                        .filter(|error| in_scene(&error.key))
                        .collect();
                    if !errors.is_empty() {
                        let chrome = super::image::error_chrome(render, &errors);
                        elements.extend(chrome.icons);
                        if !chrome.labels.is_empty() {
                            let items: Vec<TextSceneItem> = chrome
                                .labels
                                .iter()
                                .map(|label| TextSceneItem {
                                    text: Text::caption(super::image::ERROR_LABEL)
                                        .tone(crate::TextTone::Primary)
                                        .align(crate::TextAlign::Center),
                                    origin: label.origin,
                                    max_width: Some(label.max_width),
                                    clip: label.clip,
                                })
                                .collect();
                            let scene = TextScene { items };
                            let (label_elements, _reports) =
                                render_text_scene(window, render, theme, catalog, &scene)?;
                            elements.extend(label_elements);
                        }
                    }
                }
                // 内容内 ScrollArea 的滚动条层（窗口坐标；随浮层层序绘制在内容与图像之上、焦点环之下）。
                if !scene.scroll_bars.is_empty() {
                    let style = super::scroll::ScrollBarStyle::from_theme(theme);
                    elements.extend(super::scroll::paint_scroll_bar_layers(
                        render,
                        &scene.scroll_bars,
                        style,
                    ));
                }
                if let Some(ring) = scene.focus_ring.as_ref() {
                    let padding = surface_padding(item.surface, false, theme);
                    let shifted = shifted_focus_ring(ring, item.rect, padding);
                    elements.extend(paint_focus_ring(Some(&shifted), render));
                }
            }
            OverlayPaintKind::Tooltip { text } => {
                elements.push(paint_tooltip(
                    window,
                    render,
                    theme,
                    catalog,
                    text,
                    item.rect,
                    item.progress,
                    item.offset,
                )?);
            }
            OverlayPaintKind::Toast { info, state } => {
                elements.push(paint_toast(
                    window,
                    render,
                    theme,
                    catalog,
                    info,
                    *state,
                    item.rect,
                    item.progress,
                    item.offset,
                )?);
                if let Some(ring) = toast_focus_ring(render, theme, info, *state, item.rect) {
                    elements.extend(paint_focus_ring(Some(&ring), render));
                }
            }
        }
    }
    Ok(elements)
}

// 保留给运行时帧调度：读取时钟（避免未使用的导入告警；批次 2 挂接触发后随运行时使用）。
#[allow(dead_code)]
fn _deadline_probe(clock: &dyn Clock) -> std::time::Duration {
    clock.now()
}

/// 常量再导出给运行时测试（Toast 动作/关闭命中与绘制同一口径）。
#[allow(dead_code)]
pub(crate) const TOAST_BUTTON_ACTION_WIDTH: f64 = TOAST_ACTION_WIDTH_DP;
