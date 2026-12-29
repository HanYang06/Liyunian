//! 视图宿主根视图（`ViewHost` 的真实窗口侧）：每帧推进消息/重建，再把当前 `Element` 画成 GPUI 元素，
//! 并把 GPUI 键盘/指针/窗口激活动作归一化为 `focus` 模型的平台无关事件。
//!
//! 分工：平台无关的 `ViewHost`/`MessageSender`/`RuntimeCore` 在 `crate::runtime`；本文件只负责
//! 窗口创建、GPUI 事件归一化、Box/Text 两种已接入根节点的绘制与唤醒泵（`MessageSender::send` →
//! 前景任务 → `refresh_windows`）。GPUI 类型只在本文件出现，不泄漏到公共 API。
//!
//! 当前分批状态：焦点/指针目标注册与激活命令消费要等交互原语（`Pressable`/`FocusScope`）合入；
//! 在此之前键盘/指针事件仍走 `KeyDispatcher`/`PointerModel`，但没有可命中/可聚焦目标，因此只
//! 产生模型状态变化（悬停/按压/捕获/焦点）时才请求帧，隐藏的输入不会触发重绘。

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use std::rc::Rc;

use std::sync::Arc;

use std::time::Duration;

use futures::channel::mpsc;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, CursorStyle, DispatchPhase, Div,
    ElementInputHandler, EntityInputHandler, FocusHandle, IntoElement, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Render, Styled as _, Subscription, UTF16Selection, Window, canvas, div, point, prelude::*, px,
    size,
};

use gpui_platform::application;

use crate::UiError;

use crate::contract::{RenderContext, TextScene, TextSceneItem};
use crate::focus::{
    Key, KeyEvent, KeyPhase, Modifiers as FocusModifiers, PointerButton, PointerEvent, PointerStyle,
};

use crate::geometry::{Point, Rect};
use crate::overlays::{OpenTrigger, OverlayKey, OverlayState, ToastId, ToastInfo};

use crate::overlays_wiring::{
    collect_overlay_declarations, overlay_content, parse_toast_item_key, toast_item_key,
    toast_region_key,
};

use crate::runtime::{
    FocusedTextInput, OverlayContentScene, OverlayPointerDown, RuntimeCore, TextInputPlacement,
    ToastPaintState, ViewHostParts, text_with_role,
};

use crate::runtime_semantics::ROOT_ACCESSIBLE_NAME;

use crate::scroll_wiring::scroll_line_step_dp;

use crate::semantics::ActionOutcome;

use crate::text_input::Selection;

use crate::text_input_runtime::TextInputEnv;

use crate::text_input_wiring::{ImeEvent, TextInputGeometry};
use crate::theme::Theme;

use crate::time::Clock;

use crate::typography::{FontCatalog, TextTone, TextWrap};
use std::ops::Range;

use super::a11y;

use super::app::{logical_size, render_text_scene, window_options};
use super::fonts::{self, register_packaged_fonts};

use super::icon;

use super::image::ImageStage;

use super::overlays::{
    OverlayPaintItem, OverlayPaintKind, OverlaySurface, measure_toast, measure_tooltip,
    paint_overlay_layer,
};

use super::paint;

use super::text::{RecordedShaper, RenderedTextItem, ShapeTrace, TextShaper};
use super::text_input::{self, GpuiClipboard};

use super::text_input::{ime_mark_event, ime_replace_event};

/// 运行时窗口标题（与静态场景的「格律」区分，便于测试与手工观察）。
const VIEW_WINDOW_TITLE: &str = "格律 — 页面";

/// 把 GPUI 的键名归一化为平台无关的 `focus::Key`（未识别的键返回 `None`，不进入分发）。
fn map_key(keystroke: &gpui::Keystroke) -> Option<Key> {
    let key = match keystroke.key.as_str() {
        "tab" => Key::Tab,
        "enter" => Key::Enter,
        "space" => Key::Space,
        "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" => Key::ArrowUp,
        "down" => Key::ArrowDown,
        "left" => Key::ArrowLeft,
        "right" => Key::ArrowRight,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        other => {
            let mut chars = other.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            Key::Character(first)
        }
    };
    Some(key)
}

/// 把 GPUI 修饰键归一化为 `focus::Modifiers`（主修饰键：Ctrl 或平台键；Windows-first 下即 Ctrl）。
fn map_modifiers(modifiers: gpui::Modifiers) -> FocusModifiers {
    let mut out = FocusModifiers::NONE;
    if modifiers.control || modifiers.platform {
        out = out.with_primary();
    }
    if modifiers.shift {
        out = out.with_shift();
    }
    if modifiers.alt {
        out = out.with_alt();
    }
    out
}

/// 指针逻辑位置是否在窗口视口外（窗口级鼠标监听据此补足根元素命中盒过滤掉的窗外 move/up）。
fn pointer_outside_window(position: gpui::Point<gpui::Pixels>, window: &Window) -> bool {
    let viewport = window.viewport_size();
    let x = position.x.as_f32();
    let y = position.y.as_f32();
    x < 0.0 || y < 0.0 || x > viewport.width.as_f32() || y > viewport.height.as_f32()
}

/// 浮层绘制项中由接线层/运行时拥有的数据部分。
enum OverlayPaintSource {
    /// Popup/Modal 内容（运行时 RuntimeHook 挂载管线产出的 laid 场景，按声明键取出并克隆）。
    Content(Box<OverlayContentScene>),
    /// Tooltip 纯文本。
    Tooltip(String),
    /// Toast 快照与按钮绘制状态。
    Toast(ToastInfo, ToastPaintState),
}

/// 一项待绘制的浮层（拥有数据；在 [`overlay_elements_for_frame`] 内组装成 [`OverlayPaintItem`]）。
struct OverlayPaintEntry {
    pub(super) key: OverlayKey,
    pub(super) rect: Rect,
    pub(super) progress: f32,
    pub(super) offset: Point,
    pub(super) scrim: bool,
    pub(super) surface: OverlaySurface,
    pub(super) source: OverlayPaintSource,
}

/// 一帧的浮层宿主同步：收集声明与锚点、推进过渡/Tooltip/Toast（返回消息入队）、测量并完成打开请求、
/// 同步 Toast 区域/条目镜像与布局。返回本帧是否有浮层打开或焦点因浮层变化（调用方据此再跑一轮布局并
/// 预约下一帧）。
///
/// 对 `RuntimeCore` 的访问都在短小的 `borrow`/`borrow_mut` 内完成（测量前不持有借用）；渲染期消息经
/// 发送句柄入队，帧内不唤醒（由 `end_frame` 剩余队列或 `next_deadline` 预约下一帧）。
#[allow(clippy::too_many_arguments)]
// 帧上下文、根元素、锚点与字体目录都来自 render 局部，打包成结构体只增样板。
#[allow(clippy::too_many_lines)] // 一帧浮层宿主层的同步/tick/测量/打开/Toast 按顺序完整展开，便于审查帧管线。
fn sync_overlay_host_for_frame<S: 'static, M: Clone + 'static>(
    core: &Rc<RefCell<RuntimeCore<S, M>>>,
    theme: &Theme,
    ui_scale: crate::metrics::UiScale,
    window: &mut Window,
    root_element: &crate::element::Element<M>,
    catalog: &Arc<FontCatalog>,
    anchors: &BTreeMap<OverlayKey, Rect>,
    now: Duration,
) -> Result<bool, UiError> {
    // 独立构造渲染上下文（视口/缩放由窗口与主题给出；与后续绘制同一口径，但不借用 ViewRoot 的其它字段）。
    let render = RenderContext::new(
        theme,
        ui_scale,
        window.scale_factor(),
        logical_size(window.viewport_size()),
    );
    let declarations = collect_overlay_declarations(root_element);
    let sender = core.borrow().sender();
    let viewport = render.viewport_dp();
    // 本帧是否打开了浮层（作用域/焦点变更发生在绘制前，需要预约下一帧做状态层对账与焦点环绘制）。
    let mut opened_any = false;
    // 嵌套在浮层内容里的浮层：触发者锚点记录在父内容局部坐标里（运行时 laid 内容树），这里按父浮层在
    // 宿主里的窗口矩形 + 表面内边距换算成窗口坐标（父浮层已登记且处于 Opening/Open/Closing 时；多层嵌套
    // 由外向内迭代直到不再有新增）。基础树锚点（anchors）保持不变。
    let mut effective_anchors = anchors.clone();
    let nested_anchors = {
        let core = core.borrow();
        match core.frame() {
            Some(frame) => frame.overlay_nested_anchors.clone(),
            None => BTreeMap::new(),
        }
    };
    if !nested_anchors.is_empty() {
        let padding_dp = theme.snapshot().get(crate::tokens::SPACE_4).dp();
        for _ in 0..=nested_anchors.len() {
            let mut progressed = false;
            for (key, (parent, local)) in &nested_anchors {
                if effective_anchors.contains_key(key) {
                    continue;
                }
                let parent_rect = {
                    let core = core.borrow();
                    core.overlays().host().info(parent).and_then(|info| {
                        matches!(
                            info.state,
                            OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                        )
                        .then_some(info.position.rect)
                    })
                };
                if let Some(rect) = parent_rect {
                    effective_anchors.insert(
                        key.clone(),
                        Rect::new(
                            rect.origin.x + padding_dp + local.origin.x,
                            rect.origin.y + padding_dp + local.origin.y,
                            local.size.width,
                            local.size.height,
                        ),
                    );
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
    }
    // 1) 声明同步（登记/更新/移除、父层关闭连带、锚点变化回退）与每帧推进（进场/退场过渡、Closing
    //    移除、Tooltip 延迟/焦点、Toast 计时与事件）；返回的消息统一经发送句柄入队。
    let messages = {
        let mut core = core.borrow_mut();
        let (wiring, focus) = core.overlays_and_focus();
        let mut messages = wiring.sync_declarations(declarations, &effective_anchors, focus);
        messages.extend(wiring.tick(now, focus));
        messages
    };
    for message in messages {
        sender.send(message);
    }
    // 2) Toast 区域（`toast` 区域条目）每帧按当前视口同步；条目镜像在布局后同步（见步骤 4）。
    {
        let mut core = core.borrow_mut();
        let (wiring, focus) = core.overlays_and_focus();
        wiring.ensure_toast_region(viewport, focus);
    }
    // 3) 打开请求：测量自然尺寸→定位→complete_open。Tooltip 只有文本；Popup/Modal 按内容元素测量
    //    （Modal 用模态表面与安全区最大尺寸）。
    let open_keys = core.borrow().overlays().open_requests();
    for key in open_keys {
        let tooltip = core
            .borrow()
            .overlays()
            .tooltip_text(&key)
            .map(str::to_owned);
        let size = if let Some(text) = tooltip.as_deref() {
            measure_tooltip(window, &render, theme, catalog, text)?
        } else if overlay_content(root_element, &key).is_some() {
            // Popup/Modal 内容尺寸来自运行时同一挂载管线的浮层内容布局（含表面内边距；受限安全区）。
            let size = {
                let core = core.borrow();
                core.frame()
                    .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
            };
            let Some(size) = size else {
                continue;
            };
            size
        } else {
            continue;
        };
        // 焦点提示（opener = 触发者焦点目标/当前焦点；initial = 内容里首个可聚焦目标）写回接线，随后
        // complete_open → OverlayHost::show 以同一 id 打开作用域（trap/initial/opener 进 FocusModel）。
        let hint = core.borrow().overlay_focus_hint(&key);
        {
            let mut core = core.borrow_mut();
            let (wiring, _focus) = core.overlays_and_focus();
            wiring.set_focus_hint(&key, hint);
        }
        // 先求定位再释放只读借用，随后才能可变访问接线与焦点。
        let position = core.borrow().overlays().position_for(&key, size, viewport);
        if let Some(position) = position {
            let mut core = core.borrow_mut();
            let (wiring, focus) = core.overlays_and_focus();
            if wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now) {
                opened_any = true;
            }
        }
    }
    // 4) Toast：量所有可见条的尺寸→堆叠布局（bottom-end，最新靠锚角）→镜像条目矩形到宿主并把
    //    `toast-item:<id>` 条目登记为可交互/非交互（模态时非交互）。没有可见条时也同步一次以清理残留。
    let toast_visible = {
        let core = core.borrow();
        match core.overlays().toast_model() {
            Some(model) => model.visible_ids(),
            None => Vec::new(),
        }
    };
    let mut toast_sizes: BTreeMap<ToastId, crate::geometry::Size> = BTreeMap::new();
    for id in &toast_visible {
        let info = core.borrow().overlays().toast_info(*id);
        if let Some(info) = info {
            let size = measure_toast(window, &render, theme, catalog, &info)?;
            toast_sizes.insert(*id, size);
        }
    }
    let toast_rects = core
        .borrow()
        .overlays()
        .layout_toasts(&toast_sizes, viewport);
    {
        let mut core = core.borrow_mut();
        let (wiring, focus) = core.overlays_and_focus();
        wiring.sync_toast_items(&toast_rects, focus);
    }
    // Toast 动作/关闭按钮登记为焦点目标（追加在窗口焦点顺序末尾；每条先动作后关闭），焦点在其上暂停计时。
    // 焦点目标增删可能改变当前焦点（移除聚焦的 Toast 按钮时按回退规则转移），有变化则预约下一帧。
    let focus_before = core.borrow().focus_model().focused().cloned();
    core.borrow_mut().sync_toast_focus_targets();
    let focus_after = core.borrow().focus_model().focused().cloned();
    if focus_before != focus_after {
        opened_any = true;
    }
    // 浮层打开（open_scope 移入初始焦点/焦点陷阱）与 Toast 焦点目标增删可能改变焦点：立即对账一次，
    // 让焦点状态层过渡从本帧时钟开始计时（下一帧/时钟到期即可绘制焦点环）。
    core.borrow_mut().reconcile_after_overlay(now);
    Ok(opened_any)
}

/// 一帧的浮层宿主绘制：按宿主有效顺序组装绘制项（Tooltip 文本 / Popup/Modal 内容场景 / Toast 快照与
/// 按钮状态）交给 [`paint_overlay_layer`] 绘制，并把本帧 Toast 公告转交运行时暂存。
///
/// 宿主同步/打开已由 [`sync_overlay_host_for_frame`] 完成（本帧新定位的宿主已触发补跑布局轮），这里只
/// 消费最终帧场景、图像阶段与 Toast 模型。对 `RuntimeCore` 的访问都在短小的 `borrow` 内完成。
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)] // 绘制项组装（浮层/Tooltip/Toast）+ 绘制 + 公告转交按顺序完整展开。
fn paint_overlay_elements_for_frame<S: 'static, M: Clone + 'static>(
    core: &Rc<RefCell<RuntimeCore<S, M>>>,
    theme: &Theme,
    window: &mut Window,
    render: &RenderContext<'_>,
    root_element: &crate::element::Element<M>,
    catalog: &Arc<FontCatalog>,
    image_stage: Option<&mut ImageStage<M>>,
) -> Result<Vec<AnyElement>, UiError> {
    // 5) 按宿主有效顺序组装绘制项：非 Toast 浮层（Tooltip 文本或 Popup/Modal 内容）按条目状态绘制，
    //    Toast 条目以堆叠矩形单独画在最后（`toast` 区域与 `toast-item:*` 条目只用于输入/语义，不直接绘制）。
    let order = core.borrow().overlays().host().effective_order();
    let region = toast_region_key();
    let mut entries: Vec<OverlayPaintEntry> = Vec::new();
    for key in order {
        if key == region || parse_toast_item_key(&key).is_some() {
            continue;
        }
        let Some(info) = core.borrow().overlays().host().info(&key) else {
            continue;
        };
        if matches!(info.state, OverlayState::Closed) {
            continue;
        }
        let (progress, offset, tooltip_text) = {
            let core = core.borrow();
            let wiring = core.overlays();
            (
                wiring.overlay_progress(&key),
                wiring.overlay_offset(&key),
                wiring.tooltip_text(&key).map(str::to_owned),
            )
        };
        let (surface, scrim, source) = if let Some(text) = tooltip_text {
            (
                OverlaySurface::Overlay,
                false,
                OverlayPaintSource::Tooltip(text),
            )
        } else if overlay_content(root_element, &key).is_some() {
            let surface = if info.modal {
                OverlaySurface::Modal
            } else {
                OverlaySurface::Overlay
            };
            let scene = {
                let core_ref = core.borrow();
                core_ref
                    .frame()
                    .and_then(|frame| frame.overlay_contents.get(&key).cloned())
            };
            let Some(scene) = scene else {
                continue;
            };
            (
                surface,
                info.modal,
                OverlayPaintSource::Content(Box::new(scene)),
            )
        } else {
            continue;
        };
        entries.push(OverlayPaintEntry {
            key,
            rect: info.position.rect,
            progress,
            offset,
            scrim,
            surface,
            source,
        });
    }
    let toast_paint_ids = {
        let core = core.borrow();
        let wiring = core.overlays();
        match wiring.toast_model() {
            Some(model) => {
                let mut ids = model.visible_ids();
                ids.extend(model.closing_ids());
                ids
            }
            None => Vec::new(),
        }
    };
    for id in toast_paint_ids {
        let (info, rect, progress, offset) = {
            let core = core.borrow();
            let wiring = core.overlays();
            let Some(info) = wiring.toast_info(id) else {
                continue;
            };
            let Some(rect) = wiring.toast_rect(id) else {
                continue;
            };
            (
                info,
                rect,
                wiring.toast_progress(id),
                wiring.toast_offset(id),
            )
        };
        let state = core.borrow().toast_paint_state(&info);
        entries.push(OverlayPaintEntry {
            key: toast_item_key(id),
            rect,
            progress,
            offset,
            scrim: false,
            surface: OverlaySurface::Overlay,
            source: OverlayPaintSource::Toast(info, state),
        });
    }
    let paint_items: Vec<OverlayPaintItem<'_>> = entries
        .iter()
        .map(|entry| match &entry.source {
            OverlayPaintSource::Content(scene) => OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Content {
                    scene: scene.as_ref(),
                },
            },
            OverlayPaintSource::Tooltip(text) => OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Tooltip {
                    text: text.as_str(),
                },
            },
            OverlayPaintSource::Toast(info, state) => OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Toast {
                    info: info.clone(),
                    state: *state,
                },
            },
        })
        .collect();
    let painted = paint_overlay_layer(window, render, theme, catalog, &paint_items, image_stage)?;
    // Toast 公告转入运行时暂存（供语义树/live region 消费一次；不再每帧丢弃，模型只在首次可见时 Announce）。
    let announced = {
        let mut core = core.borrow_mut();
        let (wiring, _focus) = core.overlays_and_focus();
        wiring.take_announcements()
    };
    core.borrow_mut().push_overlay_announcements(announced);
    Ok(painted)
}

/// 运行时指针角色 → GPUI 系统光标（`Default`/`Disabled` 都回到默认箭头）。
fn cursor_style_for(style: PointerStyle) -> CursorStyle {
    match style {
        PointerStyle::Clickable => CursorStyle::PointingHand,
        PointerStyle::TextInput => CursorStyle::IBeam,
        PointerStyle::Drag => CursorStyle::ClosedHand,
        PointerStyle::Default | PointerStyle::Disabled => CursorStyle::Arrow,
    }
}

#[cfg(test)]
mod cursor_tests {
    use super::{CursorStyle, PointerStyle, cursor_style_for};

    #[test]
    fn pointer_style_maps_to_system_cursor() {
        assert_eq!(cursor_style_for(PointerStyle::Default), CursorStyle::Arrow);
        assert_eq!(
            cursor_style_for(PointerStyle::Clickable),
            CursorStyle::PointingHand
        );
        assert_eq!(
            cursor_style_for(PointerStyle::TextInput),
            CursorStyle::IBeam
        );
        assert_eq!(
            cursor_style_for(PointerStyle::Drag),
            CursorStyle::ClosedHand
        );
        assert_eq!(cursor_style_for(PointerStyle::Disabled), CursorStyle::Arrow);
    }
}

mod view_root;
mod view_root_2;
mod view_root_3;
#[allow(unused_imports)]
pub(crate) use view_root::ViewRoot;
#[allow(unused_imports)]
pub(crate) use view_root_2::text_input_bands;
#[allow(unused_imports)]
pub(crate) use view_root_2::text_input_scene_item;
#[allow(unused_imports)]
pub(crate) use view_root_3::run_view_window;
