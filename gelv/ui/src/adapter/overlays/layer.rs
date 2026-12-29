//! 整层浮层绘制入口 `paint_overlay_layer`。

#[allow(clippy::wildcard_imports)]
use super::*;

use std::sync::Arc;

use gpui::{AnyElement, Window};

use crate::contract::{RenderContext, TextScene, TextSceneItem};
use crate::error::UiError;
use crate::theme::Theme;
use crate::typography::{FontCatalog, Text};

use crate::adapter::app::render_text_scene;
use crate::adapter::image::ImageStage;
use crate::adapter::paint::paint_focus_ring;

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
                        let chrome = crate::adapter::image::error_chrome(render, &errors);
                        elements.extend(chrome.icons);
                        if !chrome.labels.is_empty() {
                            let items: Vec<TextSceneItem> = chrome
                                .labels
                                .iter()
                                .map(|label| TextSceneItem {
                                    text: Text::caption(crate::adapter::image::ERROR_LABEL)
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
                    let style = crate::adapter::scroll::ScrollBarStyle::from_theme(theme);
                    elements.extend(crate::adapter::scroll::paint_scroll_bar_layers(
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
