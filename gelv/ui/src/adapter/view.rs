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
use crate::geometry::Point;
use crate::runtime::{RuntimeCore, ViewHostParts};
use crate::scroll_wiring::scroll_line_step_dp;
use crate::theme::Theme;
use crate::time::Clock;
use crate::typography::FontCatalog;

use super::app::{logical_size, render_text_scene, window_options};
use super::fonts::{self, register_packaged_fonts};
use super::image::ImageStage;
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
        // 窗口失焦：清指针 hover/pressed/capture（不产生消息；有状态变化才请求帧）。
        let activation = {
            let core = Rc::clone(&core);
            cx.observe_window_activation(window, move |_root, window, cx| {
                if !window.is_window_active() {
                    let changed = core.borrow_mut().handle_window_blur();
                    if changed {
                        cx.notify();
                    }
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

    /// 指针按下（左键）：命中测试由交互目标接入后提供；当前没有目标，`hit = None`。
    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        let now = self.clock.now();
        let mut core = self.core.borrow_mut();
        // 滚动条优先于内容：命中滚动条即消费指针（thumb → 开始拖动；轨道 → 按页；锁定 → Ignored）。
        if core.scroll_pointer_down(position, now) {
            drop(core);
            cx.notify();
            return;
        }
        let hit = core.pointer_hit_at(position);
        let changed = core.handle_pointer(
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
                hit,
            },
            now,
        );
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

    /// 指针移动：hover 目标变化才请求帧（无变化不重绘，空闲保持 0 帧）。
    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        let now = self.clock.now();
        let mut core = self.core.borrow_mut();
        // 拖动滚动条 thumb：继续按指针位置映射偏移（离开轨道/仍按几何夹到两端）；否则悬停显隐 +
        // 内容命中移动（有变化才请求帧）。
        let changed = if core.scroll_drag_active() {
            core.scroll_pointer_move(position, now)
        } else {
            let hovered = core.scroll_hover(position, now);
            let hit = core.pointer_hit_at(position);
            let pointer = core.handle_pointer(PointerEvent::Move { position, hit }, now);
            hovered || pointer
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
        if let Err(error) = self.sync_image_root(image_root.as_ref()) {
            self.fail(error, cx);
            return root;
        }
        let viewport_dp = self.render_context(window).viewport_dp();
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
        if let Some(error) = failure {
            self.fail(error, cx);
            return root;
        }
        // 直接按字段构造渲染上下文（不借用整个 self，便于同时可变借用 image_stage 绘制）。
        let render = RenderContext::new(
            &self.theme,
            self.ui_scale,
            window.scale_factor(),
            logical_size(window.viewport_size()),
        );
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
        for element in scroll_bar_elements {
            root = root.child(element);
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
    ) -> Result<(), UiError> {
        let Some(node) = image else {
            if let Some(stage) = self.image_stage.as_mut() {
                stage.clear();
            }
            return Ok(());
        };
        if self.image_stage.is_none() {
            let stage = ImageStage::<M>::new(crate::image::ImageRuntimeConfig::new())?;
            if let Some(wake) = self.core.borrow().sender().frame_wake() {
                stage.set_wake(Arc::new(move || wake.request()));
            }
            self.image_stage = Some(stage);
        }
        let density = self.ui_scale.effective();
        let messages = {
            let stage = self.image_stage.as_mut().expect("图像阶段刚刚创建");
            stage.show_root(node.clone(), Point::new(0.0, 0.0), None, density)?;
            stage.poll();
            stage.drain_messages()
        };
        // 帧内 send 不唤醒（去重）；本帧结束若队列仍有消息，render 末尾统一经唤醒泵预约下一帧，
        // step 才能处理 on_load/on_error 并触发 update/view 重建。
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
