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
    AnyElement, App, AppContext as _, Context, Div, FocusHandle, IntoElement, KeyDownEvent,
    KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Render, Styled as _, Subscription, Window, div, prelude::*,
};
use gpui_platform::application;

use crate::UiError;
use crate::contract::{RenderContext, TextScene, TextSceneItem};
use crate::focus::{
    Key, KeyEvent, KeyPhase, Modifiers as FocusModifiers, PointerButton, PointerEvent,
};
use crate::geometry::{Point, Rect};
use crate::overlays::{OpenTrigger, OverlayKey, OverlayState, ToastId, ToastInfo};
use crate::overlays_wiring::{
    collect_overlay_declarations, overlay_content, parse_toast_item_key, toast_item_key,
    toast_region_key,
};
use crate::runtime::{OverlayPointerDown, RuntimeCore, ViewHostParts};
use crate::runtime_semantics::ROOT_ACCESSIBLE_NAME;
use crate::scroll_wiring::scroll_line_step_dp;
use crate::semantics::ActionOutcome;
use crate::theme::Theme;
use crate::time::Clock;
use crate::typography::FontCatalog;

use super::a11y;
use super::app::{logical_size, render_text_scene, window_options};
use super::fonts::{self, register_packaged_fonts};
use super::icon;
use super::image::ImageStage;
use super::overlays::{
    OverlayPaintItem, OverlayPaintKind, OverlaySurface, measure_overlay_content, measure_toast,
    measure_tooltip, paint_overlay_layer,
};
use super::paint;
use super::text::{RecordedShaper, ShapeTrace, TextShaper};

/// 运行时窗口标题（与静态场景的「格律」区分，便于测试与手工观察）。
const VIEW_WINDOW_TITLE: &str = "格律 — 页面";

/// 视图宿主根视图：一个窗口对应一个 `ViewRoot`，核心 `RuntimeCore` 由 `Rc<RefCell<…>>` 共享给
/// 测试会话读回（真实宿主运行期间只有根视图持有）。
pub(crate) struct ViewRoot<S: 'static, M: Clone + 'static> {
    core: Rc<RefCell<RuntimeCore<S, M>>>,
    theme: Theme,
    ui_scale: crate::metrics::UiScale,
    clock: Arc<dyn Clock + Send + Sync>,
    catalog: Option<Arc<FontCatalog>>,
    /// 图像根阶段（每窗口 ImageRuntime + 单个 ImageMount<M> + 纹理缓存；首次遇到 Image 根时创建）。
    image_stage: Option<ImageStage<M>>,
    focus_handle: FocusHandle,
    /// 运行时错误（渲染/重建失败）写回给宿主任务，由宿主结束窗口并返回 `Err`。
    outcome: Rc<RefCell<Option<Result<(), UiError>>>>,
    frames: Rc<Cell<u64>>,
    /// 定时帧任务代次：每次渲染递增，使旧的过渡/计时器唤醒任务失效。
    timer_generation: Rc<Cell<u64>>,
    /// 指针按下序列（每次按下递增；按下/释放沿用同一序列，供浮层防误触）。
    press_sequence: u64,
    _activation: Subscription,
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 创建根视图并聚焦它（键盘事件从根节点冒泡到监听器）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        core: Rc<RefCell<RuntimeCore<S, M>>>,
        theme: Theme,
        ui_scale: crate::metrics::UiScale,
        clock: Arc<dyn Clock + Send + Sync>,
        outcome: Rc<RefCell<Option<Result<(), UiError>>>>,
        frames: Rc<Cell<u64>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        // 语义 bounds 的 dp → 物理像素换算与绘制同一 UiScale（窗口打开时确定）。
        core.borrow_mut().set_ui_scale(ui_scale);
        // 窗口失焦：清指针 hover/pressed/capture（不产生消息；有状态变化才请求帧）。
        // 窗口激活/失焦：失活暂停浮层计时并清指针状态；恢复后从剩余时长继续（有变化才请求帧）。
        let activation = {
            let core = Rc::clone(&core);
            let clock = Arc::clone(&clock);
            cx.observe_window_activation(window, move |_root, window, cx| {
                let active = window.is_window_active();
                let changed = core
                    .borrow_mut()
                    .handle_window_activation(active, clock.now());
                if changed {
                    cx.notify();
                }
            })
        };
        Self {
            core,
            theme,
            ui_scale,
            clock,
            catalog: None,
            image_stage: None,
            focus_handle,
            outcome,
            frames,
            timer_generation: Rc::new(Cell::new(0)),
            press_sequence: 0,
            _activation: activation,
        }
    }

    /// 把当前应用状态取出（测试会话结束时交还测试线程）。
    pub(crate) fn take_state(&mut self) -> Option<S> {
        self.core.borrow_mut().take_state()
    }

    /// 当前渲染上下文（由窗口逻辑视口、系统 DPI 与有效 UiScale 构造）。
    fn render_context(&self, window: &Window) -> RenderContext<'_> {
        RenderContext::new(
            &self.theme,
            self.ui_scale,
            window.scale_factor(),
            logical_size(window.viewport_size()),
        )
    }

    /// 应用缩放（dp → 窗口逻辑像素），与 `RenderContext::app_scale` 同口径。
    fn app_scale(&self, window: &Window) -> f64 {
        self.render_context(window).app_scale()
    }

    /// 运行时失败：写回宿主结果并结束事件循环。
    fn fail(&mut self, error: UiError, cx: &mut Context<Self>) {
        // 帧处理中途失败也要结束帧标记（否则后续 `send` 不再唤醒）。
        let _ = self.core.borrow().end_frame();
        *self.outcome.borrow_mut() = Some(Err(error));
        cx.quit();
    }

    /// 按键按下：归一化为 `focus::KeyEvent` 并交给运行时（焦点/键盘模型分发）。
    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = map_key(&event.keystroke) {
            let now = self.clock.now();
            let key_event = KeyEvent {
                key,
                modifiers: map_modifiers(event.keystroke.modifiers),
                phase: KeyPhase::Press,
                repeat: event.is_held,
            };
            let changed = self.core.borrow_mut().handle_key(key_event, now);
            if changed {
                cx.notify();
            }
        }
    }

    /// 按键释放：交给运行时（Space 在释放时激活、焦点环来源等规则在模型里）。
    fn on_key_up(&mut self, event: &KeyUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = map_key(&event.keystroke) {
            let now = self.clock.now();
            let key_event = KeyEvent {
                key,
                modifiers: map_modifiers(event.keystroke.modifiers),
                phase: KeyPhase::Release,
                repeat: false,
            };
            let changed = self.core.borrow_mut().handle_key(key_event, now);
            if changed {
                cx.notify();
            }
        }
    }

    /// 指针位置从窗口逻辑像素换算回 dp（与 Box 绘制/命中同一坐标体系）。
    fn dp_position(&self, window: &Window, position: gpui::Point<gpui::Pixels>) -> Point {
        let scale = self.app_scale(window).max(f64::EPSILON);
        Point::new(
            f64::from(position.x.as_f32()) / scale,
            f64::from(position.y.as_f32()) / scale,
        )
    }

    /// 指针按下（左键）：先经浮层接线路由（外部点击/锚点切换/遮罩消费、Toast 按钮、浮层内容、模态遮挡），
    /// 只有未被浮层消费/遮挡时才继续基础树目标命中与 `PointerModel`。
    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        self.press_sequence = self.press_sequence.wrapping_add(1);
        let now = self.clock.now();
        let mut core = self.core.borrow_mut();
        let control = core.handle_overlay_pointer_down(position, self.press_sequence, now);
        let changed = match control {
            OverlayPointerDown::Free => {
                // 滚动条优先于内容：命中滚动条即消费指针（thumb → 开始拖动；轨道 → 按页；锁定 → Ignored）。
                if core.scroll_pointer_down(position, now) {
                    drop(core);
                    cx.notify();
                    return;
                }
                let hit = core.pointer_hit_at(position);
                core.handle_pointer(
                    PointerEvent::Down {
                        position,
                        button: PointerButton::Primary,
                        hit,
                    },
                    now,
                )
            }
            OverlayPointerDown::Consumed
            | OverlayPointerDown::Overlay
            | OverlayPointerDown::Background => true,
        };
        drop(core);
        if changed {
            cx.notify();
        }
    }

    /// 指针释放（左键）：在目标内释放时由 `PointerModel` 产生 `Activate`（当前没有目标）。
    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let position = self.dp_position(window, event.position);
        let now = self.clock.now();
        let mut core = self.core.borrow_mut();
        // 正在拖动滚动条 thumb：结束拖动（释放指针捕获）；否则交 `PointerModel`（内容目标）。
        let changed = if core.scroll_drag_active() {
            core.scroll_pointer_up(now)
        } else {
            let hit = core.pointer_hit_at(position);
            core.handle_pointer(
                PointerEvent::Up {
                    position,
                    button: PointerButton::Primary,
                    hit,
                },
                now,
            )
        };
        drop(core);
        if changed {
            cx.notify();
        }
    }

    /// 指针移动：更新浮层悬停输入（Tooltip 悬停、Toast 悬停暂停计时）与基础 hover 目标；有变化才请求帧。
    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        let now = self.clock.now();
        let mut core = self.core.borrow_mut();
        let overlay_changed = core.handle_overlay_pointer_move(Some(position), now);
        // 拖动滚动条 thumb：继续按指针位置映射偏移（离开轨道/仍按几何夹到两端）；否则悬停显隐 +
        // 内容命中移动（有变化才请求帧）。
        let changed = if core.scroll_drag_active() {
            let moved = core.scroll_pointer_move(position, now);
            overlay_changed || moved
        } else {
            let hovered = core.scroll_hover(position, now);
            let hit = core.pointer_hit_at(position);
            let pointer = core.handle_pointer(PointerEvent::Move { position, hit }, now);
            overlay_changed || hovered || pointer
        };
        drop(core);
        if changed {
            cx.notify();
        }
    }

    /// 滚轮事件：GPUI 的增量是逻辑像素（`Pixels` = dp × 应用缩放；`Lines` 按正文字体行高换算），
    /// 指针位置换算回 dp 后交 `runtime_scroll`：按指针下滚动链（最内层先、边界传外层、轴独立、
    /// 不反弹）逐层消费；有偏移变化才请求帧。方向约定：+y 向下滚（查看更下方内容）。
    fn on_scroll(
        &mut self,
        event: &gpui::ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        let app_scale = self.app_scale(window);
        let logical = match event.delta {
            gpui::ScrollDelta::Pixels(delta) => {
                Point::new(f64::from(delta.x.as_f32()), f64::from(delta.y.as_f32()))
            }
            gpui::ScrollDelta::Lines(delta) => {
                let line = scroll_line_step_dp(&self.theme);
                Point::new(
                    f64::from(delta.x) * line * app_scale,
                    f64::from(delta.y) * line * app_scale,
                )
            }
        };
        let now = self.clock.now();
        let changed = self
            .core
            .borrow_mut()
            .scroll_wheel(position, logical, app_scale as f32, now);
        if changed {
            cx.notify();
        }
    }
}

impl<S: 'static, M: Clone + 'static> Render for ViewRoot<S, M> {
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root: gpui::Stateful<Div> = div().id("gelv-runtime-root").relative().size_full();
        self.frames.set(self.frames.get() + 1);
        // 每次渲染递增定时任务代次：旧的过渡/截止时间唤醒任务随之失效。
        let timer_generation = self.timer_generation.get().wrapping_add(1);
        self.timer_generation.set(timer_generation);
        // 进入一帧：帧内消息投递不重复唤醒（本帧结束时按剩余队列决定是否预约下一帧）。
        self.core.borrow().begin_frame();
        // 上一帧末记下的 on_resize 延迟消息在本帧开头入队，由这一步的批处理消费（每帧每个分隔条至多一条）。
        self.core.borrow_mut().flush_outgoing();
        // 1) 每帧先推进消息（多批重建在这一次 render 里完成，布局/绘制仍只做一次）。
        let now = self.clock.now();
        let stepped = self.core.borrow_mut().step(now);
        if let Err(error) = stepped {
            self.fail(error, cx);
            return root;
        }
        // 1.5) 图像根（独立节点，身份路径 "/"）：挂载/对账/轮询先于绘制；来源/选项变化在本帧同步，
        // 回调消息入队后由下一帧 step 处理并触发 update/view 重建。图像根与 Text 根一样不参与
        // 布局 lowering/交互挂载：先清掉上一帧可能残留的 FrameScene、文本叶与语义记录（布局根路径不变）。
        let image_root: Option<crate::image::ImageNode<M>> = self
            .core
            .borrow()
            .current()
            .and_then(|element| element.as_image().cloned());
        if image_root.is_some() {
            self.core.borrow_mut().clear_frame();
        }
        let viewport_dp = self.render_context(window).viewport_dp();
        if let Err(error) = self.sync_image_root(image_root.as_ref(), viewport_dp) {
            self.fail(error, cx);
            return root;
        }
        // 文本根没有布局帧；把视口写入核心供语义根 Window bounds 使用（非文本根在 layout_frame 里更新）。
        self.core.borrow_mut().set_viewport_dp(viewport_dp);
        // Text 根单独走文本项路径（不做交互 lowering）；其余（布局/交互根）走「求值 → lowering → 布局 → 对账」循环；
        // Image 根走独立的图像阶段（见 1.5）。
        let text_root: Option<crate::typography::Text> = {
            let core = self.core.borrow();
            core.current()
                .and_then(|element| element.as_text().cloned())
        };
        let mut catalog: Option<Arc<FontCatalog>> = None;
        let mut failure: Option<UiError> = None;
        if text_root.is_none() && image_root.is_none() {
            for _pass in 0..crate::runtime::MAX_MOUNT_PASSES {
                self.core.borrow_mut().evaluate_live(now);
                let texts: Vec<crate::typography::Text> = self.core.borrow().live_texts().to_vec();
                let pass_catalog = if texts.is_empty() {
                    None
                } else {
                    match self.ensure_catalog() {
                        Ok(catalog) => Some(catalog),
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                };
                let factory: Option<crate::layout::TextLeafFactory> = match &pass_catalog {
                    Some(catalog) => match self.build_text_factory(window, &texts, catalog) {
                        Ok(factory) => Some(factory),
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    },
                    None => None,
                };
                let layout =
                    self.core
                        .borrow_mut()
                        .layout_frame(viewport_dp, factory.as_ref(), now);
                match layout {
                    Ok(needs_reeval) => {
                        catalog = pass_catalog;
                        if !needs_reeval {
                            break;
                        }
                    }
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
        } else if text_root.is_some() {
            if let Err(error) = self.ensure_catalog() {
                failure = Some(error);
            } else {
                catalog = self.catalog.clone();
            }
        }
        // 语义树：布局/焦点/状态确定后重建缓存；语义作者错误与其它挂载期诊断一样结束宿主并返回。
        if failure.is_none()
            && let Err(error) = self.core.borrow_mut().refresh_semantics()
        {
            failure = Some(error);
        }
        if let Some(error) = failure {
            self.fail(error, cx);
            return root;
        }
        // 1.6) 布局内图像叶（Box/布局根）：按运行时本帧收集的图像项（身份路径 + 节点快照 + 布局给出的
        // border box/有效裁剪）与图像阶段对账并轮询；Text 根清空布局图像叶；Image 根由 1.5 的
        // show_root 对账（键集合不含 root 时卸载根项，见 `sync_layout_images`/`show_layout`）。
        if image_root.is_none() {
            let layout_images = if text_root.is_none() {
                self.core.borrow().image_items().to_vec()
            } else {
                Vec::new()
            };
            if let Err(error) = self.sync_layout_images(&layout_images) {
                self.fail(error, cx);
                return root;
            }
        }
        // 浮层声明/内容需要字体目录（即使基础树没有文本叶）：有浮层声明时同样准备 catalog。
        let has_overlay_decls = {
            let core = self.core.borrow();
            core.current()
                .is_some_and(|element| !collect_overlay_declarations(element).is_empty())
        };
        if has_overlay_decls && catalog.is_none() {
            match self.ensure_catalog() {
                Ok(built) => catalog = Some(built),
                Err(error) => {
                    self.fail(error, cx);
                    return root;
                }
            }
        }
        // 1.7) 错误占位 chrome：Error 状态图像项画 `error` 图标（danger.default）与空间允许时的
        // “无法加载图片”短文案（caption / text.primary；盒子尺寸与相邻布局不变）。短文案需要字体目录：
        // 仅在确有足够大的 Error 盒时惰性准备（与文本根/浮层同一 `ensure_catalog`）。
        let error_items = self
            .image_stage
            .as_ref()
            .map_or_else(Vec::new, ImageStage::error_items);
        if error_items
            .iter()
            .any(|item| super::image::error_wants_label(&self.theme, item))
        {
            match self.ensure_catalog() {
                Ok(built) => {
                    if catalog.is_none() {
                        catalog = Some(built);
                    }
                }
                Err(error) => {
                    self.fail(error, cx);
                    return root;
                }
            }
        }
        // 直接按字段构造渲染上下文（不借用整个 self，便于同时可变借用 image_stage 绘制）。
        let render = RenderContext::new(
            &self.theme,
            self.ui_scale,
            window.scale_factor(),
            logical_size(window.viewport_size()),
        );
        let semantics = self.core.borrow().semantics_snapshot().cloned();
        let mut text_elements: Vec<AnyElement> = Vec::new();
        let mut image_elements: Vec<AnyElement> = Vec::new();
        let mut scroll_bar_elements: Vec<AnyElement> = Vec::new();
        let mut paint_failure: Option<UiError> = None;
        if let Some(text) = text_root {
            // 文本根：作为一个文本项从窗口原点按可用宽度排版。
            let item = TextSceneItem {
                text,
                origin: Point::new(0.0, 0.0),
                max_width: Some(render.viewport_dp().width),
                clip: None,
            };
            let scene = TextScene { items: vec![item] };
            match catalog.as_ref() {
                Some(catalog) => {
                    match render_text_scene(window, &render, &self.theme, catalog, &scene) {
                        Ok((elements, _reports)) => text_elements = elements,
                        Err(error) => paint_failure = Some(error),
                    }
                }
                None => paint_failure = Some(UiError::new("排版字体目录尚未准备好")),
            }
        } else if image_root.is_some() {
            // 图像根绘制（纹理/占位/fit/圆角，根场景无祖先裁剪）；根以画布色为底（Box/布局根自带背景；
            // Text 根维持窗口默认底）。绘制失败经 paint_failure 转为运行时错误。
            root = root.bg(paint::to_hsla(render.color(crate::tokens::BG_CANVAS)));
            if let Some(stage) = self.image_stage.as_mut() {
                match stage.paint(&render) {
                    Ok(elements) => image_elements = elements,
                    Err(error) => paint_failure = Some(error),
                }
            }
        } else {
            let core = self.core.borrow();
            let scene = core.frame();
            if let Some(scene) = scene {
                // 基础层：Box 背景/边框/圆角/裁剪/阴影；其上状态层叠画；再其上是文本；焦点环最后在窗口级层。
                root = root.child(paint::paint_scene(&scene.laid, &render));
                root = root.children(paint::paint_state_overlays(&scene.overlays, &render));
                // 低层图标（IconGlyph）：在基础场景与状态层之后、文本之前矢量重画；尊重祖先裁剪。
                root = root.children(icon::paint_icon_items(&scene.icon_items, &render));
                if !scene.text_items.is_empty() {
                    match catalog.as_ref() {
                        Some(catalog) => {
                            let text_scene = TextScene {
                                items: scene.text_items.clone(),
                            };
                            match render_text_scene(
                                window,
                                &render,
                                &self.theme,
                                catalog,
                                &text_scene,
                            ) {
                                Ok((elements, _reports)) => text_elements = elements,
                                Err(error) => paint_failure = Some(error),
                            }
                        }
                        None => paint_failure = Some(UiError::new("排版字体目录尚未准备好")),
                    }
                }
                root = root.children(paint::paint_focus_ring(scene.focus_ring.as_ref(), &render));
                // 滚动条 overlay：内容本体随主 laid 树绘制（裁剪在占位盒内），滚动条层追加在文本项之后。
                let style = crate::adapter::scroll::ScrollBarStyle::from_theme(&self.theme);
                scroll_bar_elements = crate::adapter::scroll::paint_scroll_bar_layers(
                    &render,
                    &scene.scroll_bars,
                    style,
                );
            }
            // 布局内图像叶：在基础场景/文本之后按 lowering 顺序绘制（纹理/占位/fit/圆角；祖先有效裁剪
            // 继承自 laid 几何）；图像不参与命中/焦点，焦点环已在上面绘制。
            if let Some(stage) = self.image_stage.as_mut() {
                match stage.paint(&render) {
                    Ok(elements) => image_elements = elements,
                    Err(error) => paint_failure = Some(error),
                }
            }
        }
        // Error 占位 chrome（图标元素 + 可选短文案）：在图像元素之后追加；短文案排版失败转为运行时错误。
        let error_chrome = super::image::error_chrome(&render, &error_items);
        let error_icon_elements = error_chrome.icons;
        let mut error_text_elements: Vec<AnyElement> = Vec::new();
        if !error_chrome.labels.is_empty() {
            match catalog.as_ref().or(self.catalog.as_ref()) {
                Some(error_catalog) => {
                    let items: Vec<TextSceneItem> = error_chrome
                        .labels
                        .iter()
                        .map(|label| TextSceneItem {
                            text: crate::Text::caption(super::image::ERROR_LABEL)
                                .tone(crate::TextTone::Primary)
                                .align(crate::TextAlign::Center),
                            origin: label.origin,
                            max_width: Some(label.max_width),
                            clip: label.clip,
                        })
                        .collect();
                    let scene = TextScene { items };
                    match render_text_scene(window, &render, &self.theme, error_catalog, &scene) {
                        Ok((elements, _reports)) => error_text_elements = elements,
                        Err(error) => paint_failure = Some(error),
                    }
                }
                None => paint_failure = Some(UiError::new("排版字体目录尚未准备好")),
            }
        }
        if let Some(error) = paint_failure {
            self.fail(error, cx);
            return root;
        }
        // 滚动 `on_scroll` 通知（每区域帧末至多一条）：消息在 `end_frame()` 之后发送以触发唤醒。
        let scroll_messages = self.core.borrow_mut().take_scroll_messages(now);
        for element in text_elements {
            root = root.child(element);
        }
        for element in image_elements {
            root = root.child(element);
        }
        for element in error_icon_elements {
            root = root.child(element);
        }
        for element in error_text_elements {
            root = root.child(element);
        }
        for element in scroll_bar_elements {
            root = root.child(element);
        }
        // 浮层宿主层：收集声明/锚点 → 同步/tick → 测量定位/打开 → Toast 布局 → 按宿主顺序绘制
        // （scrim/表面/内容/文本），绘制在基础场景/文本/焦点环之后（窗口级绝对定位，不被普通祖先裁剪）。
        if has_overlay_decls && let Some(catalog) = catalog.as_ref() {
            let anchors = self.core.borrow().overlay_anchors().clone();
            let root_element = self.core.borrow_mut().take_current();
            if let Some(root_element) = root_element {
                let result = overlay_elements_for_frame(
                    &self.core,
                    &self.theme,
                    window,
                    &render,
                    &root_element,
                    catalog,
                    &anchors,
                    now,
                );
                self.core.borrow_mut().restore_current(root_element);
                match result {
                    Ok(elements) => {
                        for element in elements {
                            root = root.child(element);
                        }
                    }
                    Err(error) => {
                        self.fail(error, cx);
                        return root;
                    }
                }
            }
        }
        // 无障碍根：GPUI 根容器承担语义树根 Window（角色 + 名称），合成节点由 `a11y_synthetic_children`
        // 在 GPUI 构建 a11y 树时推入；语义快照每帧从运行时缓存取（仅语义变化才重建）。
        if let Some(snapshot) = semantics.as_ref() {
            let root_name = snapshot
                .root()
                .and_then(|id| snapshot.node(id.as_str()))
                .and_then(|node| node.name.clone())
                .unwrap_or_else(|| ROOT_ACCESSIBLE_NAME.to_owned());
            let snapshot_for_children = snapshot.clone();
            root = root
                .role(gpui::accesskit::Role::Window)
                .aria_label(root_name)
                .a11y_synthetic_children(move |builder| {
                    a11y::push_synthetic_children(builder, &snapshot_for_children);
                });
        }
        // 动作监听：GPUI 每帧 `a11y.begin_frame` 清空监听表，因此每帧（且仅在 a11y 激活时）重新注册；
        // 回调在 UI 线程经 `dispatch_semantic_action` 走与指针/键盘相同的命令入口，然后请求下一帧。
        if window.is_a11y_active()
            && let Some(snapshot) = semantics.as_ref()
        {
            let action_core = Rc::clone(&self.core);
            let action_clock = Arc::clone(&self.clock);
            a11y::register_action_listeners(window, snapshot, move |request, window, _app| {
                let now = action_clock.now();
                let outcome = action_core
                    .borrow_mut()
                    .dispatch_semantic_action(&request, now);
                if outcome == ActionOutcome::Handled {
                    window.refresh();
                }
            });
        }
        // 活动过渡的早截止时间驱动的定时帧（注入时钟口径）；空闲不预约。
        // 只预约“未来”的截止时间：等于/早于当前注入时刻的截止时间由推进时钟的一侧（或本次已发出的
        // 刷新）负责，若在这里立即唤醒会与返回「结束当刻」的滚动条淡出截止时间形成自重绘循环。
        let deadline = self.core.borrow().next_deadline(now);
        if let Some(deadline) = deadline
            && deadline > now
        {
            self.schedule_deadline(deadline, timer_generation, cx);
        }
        // 2) 本帧预算用尽仍有消息（每帧最多 256 条）或帧内自投递留下消息：预约下一帧继续，直到队列为空。
        //    滚动 `on_scroll` 消息在 `end_frame()` 之后发送：渲染期间 `window.refresh()` 是 no-op，帧激活期
        //    内的 `send` 也不唤醒；帧结束后发送才触发唤醒泵 → 下一帧批处理消费。
        let more = self.core.borrow().end_frame();
        if more {
            if let Some(wake) = self.core.borrow().sender().frame_wake() {
                wake.request();
            } else {
                window.refresh();
            }
        }
        if !scroll_messages.is_empty() {
            let sender = self.core.borrow().sender();
            for message in scroll_messages {
                sender.send(message);
            }
        }
        root.track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
    }
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 按状态层过渡的最早截止时间预约一次定时唤醒：在注入时钟到达截止时间而本帧尚未刷新时请求下一帧。
    ///
    /// 任务在每次渲染后由 `timer_generation` 换代失效；注入时钟未推进时不请求帧（只按剩余时间的小步长
    /// 轮询，最多 8ms 一次），窗口关闭/根视图释放后自动退出。
    fn schedule_deadline(&self, deadline: Duration, generation: u64, cx: &mut Context<Self>) {
        let clock = Arc::clone(&self.clock);
        let weak = Rc::downgrade(&self.timer_generation);
        cx.spawn(async move |_view, cx: &mut gpui::AsyncApp| {
            while let Some(cell) = weak.upgrade() {
                if cell.get() != generation {
                    break;
                }
                let current = clock.now();
                if current >= deadline {
                    cx.update(gpui::App::refresh_windows);
                    break;
                }
                let remaining = deadline.saturating_sub(current);
                let sleep = remaining.min(Duration::from_millis(8));
                cx.background_executor().timer(sleep).await;
            }
        })
        .detach();
    }
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 图像根挂载/对账/轮询（每窗口一个 ImageRuntime + 单个 ImageMount<M>，身份路径 "/"）。
    ///
    /// 来源/选项/回调更新走 ImageStage 的 sync（相同为空操作）；视图移除时 unmount 并释放纹理。
    /// poll 把 ImageEvent::Load/Error 经 ImageMount 映射为 on_load/on_error 消息并经 MessageSender
    /// 入队（每个来源请求至多一次，由运行时保证），下一帧 step 处理并触发 update/view 重建。
    /// 解码完成由 ImageRuntime 的唤醒回调请求一帧（不忙轮询）；缓存命中挂载即 Loaded，无 Loading 帧。
    fn sync_image_root(
        &mut self,
        image: Option<&crate::image::ImageNode<M>>,
        viewport_dp: crate::geometry::Size,
    ) -> Result<(), UiError> {
        let Some(node) = image else {
            // 根不是 Image 时不在这里清空阶段：布局内图像叶由 1.6 的 `sync_layout_images` 对账，
            // 根图像项（键 `root`）在非 Image 根的下一帧对账里因键集合不含它而被 unmount。
            return Ok(());
        };
        self.ensure_image_stage()?;
        // 根图像的 `ImageView::width/height(SizeRule)` 按主题与视口换算为显式 dp（`Fixed`→长度 token
        // dp、`Fill`→视口对应 dp、`Hug`→固有尺寸/纵横比），再交由 `show_root` 的 resolve_box。
        let node = crate::image::image_root_node(node, &self.theme, viewport_dp);
        let density = self.ui_scale.effective();
        let (messages, intrinsics) = {
            let stage = self.image_stage.as_mut().expect("图像阶段刚刚创建");
            stage.show_root(node, Point::new(0.0, 0.0), None, density)?;
            stage.poll();
            (stage.drain_messages(), stage.intrinsics().clone())
        };
        self.core.borrow_mut().set_image_intrinsics(intrinsics);
        // 帧内 send 不唤醒（去重）；本帧结束若队列仍有消息，render 末尾统一经唤醒泵预约下一帧，
        // step 才能处理 on_load/on_error 并触发 update/view 重建。
        let sender = self.core.borrow().sender();
        for message in messages {
            sender.send(message);
        }
        Ok(())
    }

    /// 惰性创建每窗口图像阶段并安装解码完成唤醒（根图像与布局内图像叶共用同一运行时/纹理缓存）。
    fn ensure_image_stage(&mut self) -> Result<(), UiError> {
        if self.image_stage.is_none() {
            let stage = ImageStage::<M>::new(crate::image::ImageRuntimeConfig::new())?;
            if let Some(wake) = self.core.borrow().sender().frame_wake() {
                stage.set_wake(Arc::new(move || wake.request()));
            }
            self.image_stage = Some(stage);
        }
        Ok(())
    }

    /// 布局内图像叶对账/轮询（与根图像共用一个 `ImageStage`）：按身份路径 sync/挂载/unmount；盒子与
    /// 有效裁剪直接取运行时布局结果（与布局测量一致，加载状态与像素不改变盒子）；poll 把
    /// on_load/on_error 消息经 `MessageSender` 入队，帧末由唤醒泵预约下一帧。`items` 为空时卸载全部
    /// 布局图像叶（Text 根、无图像的布局根，以及从 Image 根切换过来时的根项）。
    fn sync_layout_images(
        &mut self,
        items: &[crate::runtime::FrameImageItem<M>],
    ) -> Result<(), UiError> {
        if items.is_empty() && self.image_stage.is_none() {
            return Ok(());
        }
        self.ensure_image_stage()?;
        let density = self.ui_scale.effective();
        let (messages, intrinsics) = {
            let stage = self.image_stage.as_mut().expect("图像阶段刚刚创建");
            stage.show_layout(items, density)?;
            stage.poll();
            (stage.drain_messages(), stage.intrinsics().clone())
        };
        self.core.borrow_mut().set_image_intrinsics(intrinsics);
        let sender = self.core.borrow().sender();
        for message in messages {
            sender.send(message);
        }
        Ok(())
    }

    /// 惰性构建排版字体目录（纯解析 `assets/fonts/`，首次文本根时一次）。
    fn ensure_catalog(&mut self) -> Result<Arc<FontCatalog>, UiError> {
        if self.catalog.is_none() {
            let catalog = FontCatalog::from_bundled_dir(fonts::packaged_fonts_dir())
                .map_err(|error| UiError::new(format!("加载排版字体目录失败: {error}")))?;
            self.catalog = Some(Arc::new(catalog));
        }
        Ok(self
            .catalog
            .as_ref()
            .map(Arc::clone)
            .expect("字体目录刚刚构建"))
    }

    /// 为布局树里的 `Text` 叶构建 `TextLeafFactory`：先用 recording `TextShaper` 对每个文本做一次
    /// 自然排版记录全部簇/空串/省略号度量，再以 `RecordedShaper` 纯值快照驱动 `TextMeasure`。
    /// 主题/缩放/字体变化时每帧重建（快照只覆盖记录到的请求；未命中在排版时返回 `InvalidShape` 错误）。
    fn build_text_factory(
        &mut self,
        window: &Window,
        texts: &[crate::typography::Text],
        catalog: &Arc<FontCatalog>,
    ) -> Result<crate::layout::TextLeafFactory, UiError> {
        let app_scale = f64::from(self.ui_scale.app_scale(window.scale_factor()));
        let trace: Rc<RefCell<Vec<ShapeTrace>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let mut shaper =
                TextShaper::from_window_recording(window, app_scale, Rc::clone(&trace));
            for text in texts {
                if let Err(error) = text.layout(&mut shaper, catalog, &self.theme, None) {
                    return Err(UiError::new(format!("文本叶预排版失败: {error}")));
                }
            }
        }
        let recorded: Arc<dyn crate::typography::MeasureShaper> =
            Arc::new(RecordedShaper::from_trace(&trace.borrow()));
        Ok(crate::layout::typography_text_factory(
            Arc::clone(catalog),
            self.theme.clone(),
            recorded,
        ))
    }
}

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

/// 视图宿主交互入口：注册打包字体、打开真实窗口、安装消息唤醒泵，运行事件循环直到窗口关闭
/// 或运行时错误。
///
/// 打开成功时 `run` 返回后由调用方关闭消息邮箱（`sender.close()`）；窗口关闭路径 outcome 为
/// `None`，返回 `Ok(())`；运行时错误在根视图里写入 outcome 并 `cx.quit()`，返回 `Err`。
pub(crate) fn run_view_window<S: 'static, M: Clone + 'static>(
    parts: ViewHostParts<S, M>,
) -> Result<(), UiError> {
    let outcome: Rc<RefCell<Option<Result<(), UiError>>>> = Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    let sender_for_close = parts.sender.clone();
    let app_scale = parts.app_scale;
    let theme = parts.theme.clone();
    application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            if let Err(error) = register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            // 唤醒泵：MessageSender::send（任意线程）→ futures 通道 → 前景任务 → refresh_windows。
            let (wake_tx, mut wake_rx) = mpsc::unbounded::<()>();
            parts.sender.install_wake(Arc::new(move || {
                let _ = wake_tx.unbounded_send(());
            }));
            cx.spawn(async move |cx: &mut gpui::AsyncApp| {
                while wake_rx.recv().await.is_ok() {
                    cx.update(gpui::App::refresh_windows);
                }
            })
            .detach();
            let theme_for_window = theme.clone();
            let outcome_for_open = Rc::clone(&outcome);
            let options = window_options(cx, VIEW_WINDOW_TITLE);
            let opening = cx.open_window(options, move |window, cx| {
                let ui_scale =
                    crate::metrics::UiScale::from_app_scale(window.scale_factor(), app_scale)
                        .unwrap_or(crate::metrics::UiScale::ONE);
                let clock = Arc::clone(&parts.clock);
                let theme = theme_for_window.clone();
                let outcome = Rc::clone(&outcome_for_open);
                let frames = Rc::new(Cell::new(0u64));
                let core = Rc::new(RefCell::new(RuntimeCore::new(parts)));
                cx.new(|cx| {
                    ViewRoot::new(core, theme, ui_scale, clock, outcome, frames, window, cx)
                })
            });
            let outcome_for_task = Rc::clone(&outcome);
            cx.spawn(async move |cx: &mut gpui::AsyncApp| {
                if let Err(error) = opening.await {
                    *outcome_for_task.borrow_mut() =
                        Some(Err(UiError::new(format!("打开窗口失败: {error:#}"))));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    sender_for_close.close();
    let result = outcome.borrow_mut().take();
    result.unwrap_or(Ok(()))
}

/// 浮层绘制项中由接线层拥有的数据部分（内容子树仍按声明键从根元素借用）。
enum OverlayPaintSource {
    /// Popup/Modal 内容（按声明键从根元素借用内容子树）。
    Content,
    /// Tooltip 纯文本。
    Tooltip(String),
    /// Toast 快照。
    Toast(ToastInfo),
}

/// 一项待绘制的浮层（拥有数据；在 [`overlay_elements_for_frame`] 内组装成 [`OverlayPaintItem`]）。
struct OverlayPaintEntry {
    key: OverlayKey,
    rect: Rect,
    progress: f32,
    offset: Point,
    scrim: bool,
    surface: OverlaySurface,
    source: OverlayPaintSource,
}

/// 一帧的浮层宿主层：同步声明与锚点、推进过渡/Tooltip/Toast（返回消息入队）、测量并完成打开请求、
/// 同步 Toast 区域/条目镜像与布局，最后按宿主有效顺序组装绘制项交给 [`paint_overlay_layer`]。
///
/// 对 `RuntimeCore` 的访问都在短小的 `borrow`/`borrow_mut` 内完成（测量/绘制前不持有借用）；渲染期
/// 消息经发送句柄入队，帧内不唤醒（由 `end_frame` 剩余队列或 `next_deadline` 预约下一帧）。
#[allow(clippy::too_many_arguments)]
// 帧上下文、根元素、锚点与字体目录都来自 render 局部，打包成结构体只增样板。
#[allow(clippy::too_many_lines)] // 一帧浮层宿主层的同步/tick/测量/打开/Toast/绘制项组装按顺序完整展开，便于审查帧管线。
fn overlay_elements_for_frame<S: 'static, M: Clone + 'static>(
    core: &Rc<RefCell<RuntimeCore<S, M>>>,
    theme: &Theme,
    window: &mut Window,
    render: &RenderContext<'_>,
    root_element: &crate::element::Element<M>,
    catalog: &Arc<FontCatalog>,
    anchors: &BTreeMap<OverlayKey, Rect>,
    now: Duration,
) -> Result<Vec<AnyElement>, UiError> {
    let declarations = collect_overlay_declarations(root_element);
    let sender = core.borrow().sender();
    let viewport = render.viewport_dp();
    // 1) 声明同步（登记/更新/移除、父层关闭连带、锚点变化回退）与每帧推进（进场/退场过渡、Closing
    //    移除、Tooltip 延迟/焦点、Toast 计时与事件）；返回的消息统一经发送句柄入队。
    let messages = {
        let mut core = core.borrow_mut();
        let (wiring, focus) = core.overlays_and_focus();
        let mut messages = wiring.sync_declarations(declarations, anchors, focus);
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
            measure_tooltip(window, render, theme, catalog, text)?
        } else if let Some(content) = overlay_content(root_element, &key) {
            let (is_modal, max_size) = {
                let core = core.borrow();
                let wiring = core.overlays();
                (wiring.declaration_modal(&key), wiring.safe_size(viewport))
            };
            let surface = if is_modal {
                OverlaySurface::Modal
            } else {
                OverlaySurface::Overlay
            };
            measure_overlay_content(window, render, theme, catalog, content, surface, max_size)?
        } else {
            continue;
        };
        // 先求定位再释放只读借用，随后才能可变访问接线与焦点。
        let position = core.borrow().overlays().position_for(&key, size, viewport);
        if let Some(position) = position {
            let mut core = core.borrow_mut();
            let (wiring, focus) = core.overlays_and_focus();
            let _ = wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now);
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
            let size = measure_toast(window, render, theme, catalog, &info)?;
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
            (surface, info.modal, OverlayPaintSource::Content)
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
        entries.push(OverlayPaintEntry {
            key: toast_item_key(id),
            rect,
            progress,
            offset,
            scrim: false,
            surface: OverlaySurface::Overlay,
            source: OverlayPaintSource::Toast(info),
        });
    }
    let paint_items: Vec<OverlayPaintItem<'_, M>> = entries
        .iter()
        .filter_map(|entry| match &entry.source {
            OverlayPaintSource::Content => {
                let element = overlay_content(root_element, &entry.key)?;
                Some(OverlayPaintItem {
                    key: entry.key.clone(),
                    rect: entry.rect,
                    progress: entry.progress,
                    offset: entry.offset,
                    scrim: entry.scrim,
                    surface: entry.surface,
                    kind: OverlayPaintKind::Content { element },
                })
            }
            OverlayPaintSource::Tooltip(text) => Some(OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Tooltip {
                    text: text.as_str(),
                },
            }),
            OverlayPaintSource::Toast(info) => Some(OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Toast { info: info.clone() },
            }),
        })
        .collect();
    let painted = paint_overlay_layer(window, render, theme, catalog, &paint_items)?;
    // 公告暂存（live region 语义接入前先清空，避免无界累积）。
    {
        let mut core = core.borrow_mut();
        let (wiring, _focus) = core.overlays_and_focus();
        let _ = wiring.take_announcements();
    }
    Ok(painted)
}
