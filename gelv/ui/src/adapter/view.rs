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
use crate::theme::Theme;
use crate::time::Clock;
use crate::typography::FontCatalog;

use super::app::{logical_size, render_text_scene, window_options};
use super::fonts::{self, register_packaged_fonts};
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
    focus_handle: FocusHandle,
    /// 运行时错误（渲染/重建失败）写回给宿主任务，由宿主结束窗口并返回 `Err`。
    outcome: Rc<RefCell<Option<Result<(), UiError>>>>,
    frames: Rc<Cell<u64>>,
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
            focus_handle,
            outcome,
            frames,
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
        let changed = self.core.borrow_mut().handle_pointer(PointerEvent::Down {
            position,
            button: PointerButton::Primary,
            hit: None,
        });
        if changed {
            cx.notify();
        }
    }

    /// 指针释放（左键）：在目标内释放时由 `PointerModel` 产生 `Activate`（当前没有目标）。
    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let position = self.dp_position(window, event.position);
        let changed = self.core.borrow_mut().handle_pointer(PointerEvent::Up {
            position,
            button: PointerButton::Primary,
            hit: None,
        });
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
        let changed = self.core.borrow_mut().handle_pointer(PointerEvent::Move {
            position,
            hit: None,
        });
        if changed {
            cx.notify();
        }
    }

    /// 滚轮事件：滚动子系统接入后路由到 `Scroll` 节点；当前没有滚动节点，事件不产生帧或消息。
    #[allow(clippy::unused_self)]
    fn on_scroll(
        &mut self,
        _event: &gpui::ScrollEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        // 预留接口：`Scroll` 节点合入后在这里把滚轮归一化为平台无关滚动命令并路由。
    }
}

impl<S: 'static, M: Clone + 'static> Render for ViewRoot<S, M> {
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root: gpui::Stateful<Div> = div().id("gelv-runtime-root").relative().size_full();
        self.frames.set(self.frames.get() + 1);
        // 进入一帧：帧内消息投递不重复唤醒（本帧结束时按剩余队列决定是否预约下一帧）。
        self.core.borrow().begin_frame();
        // 1) 每帧先推进消息（多批重建在这一次 render 里完成，布局/绘制仍只做一次）。
        let now = self.clock.now();
        let stepped = self.core.borrow_mut().step(now);
        if let Err(error) = stepped {
            self.fail(error, cx);
            return root;
        }
        // 2) 取当前根元素：Text 根单独走文本项路径；其余（Box 或布局原语节点）降成 Box 布局树。
        let (text_root, texts): (
            Option<crate::typography::Text>,
            Vec<crate::typography::Text>,
        ) = {
            let core = self.core.borrow();
            match core.current() {
                Some(element) => {
                    if let Some(text) = element.as_text() {
                        (Some(text.clone()), Vec::new())
                    } else {
                        let mut out = Vec::new();
                        collect_text_leaves(element, &mut out);
                        (None, out)
                    }
                }
                None => (None, Vec::new()),
            }
        };
        // 文本叶需要字体目录与塑形快照：在借主题之前准备（避免可变借用与渲染上下文冲突）。
        let catalog = if text_root.is_some() || !texts.is_empty() {
            match self.ensure_catalog() {
                Ok(catalog) => Some(catalog),
                Err(error) => {
                    self.fail(error, cx);
                    return root;
                }
            }
        } else {
            None
        };
        let factory: Option<crate::layout::TextLeafFactory> =
            if text_root.is_none() && !texts.is_empty() {
                let catalog = catalog.as_ref().expect("字体目录刚刚准备");
                match self.build_text_factory(window, &texts, catalog) {
                    Ok(factory) => Some(factory),
                    Err(error) => {
                        self.fail(error, cx);
                        return root;
                    }
                }
            } else {
                None
            };
        // 非 Text 根：布局原语经 `lower_element` 降成 Box 布局树（Adaptive 选中方案在 ChildLayout 内按
        // 容器可用内联宽度决定；交互节点等未知类别由 lower_element 返回可读错误）。
        let lowered: Option<Result<crate::box_model::Box, UiError>> = if text_root.is_none() {
            let core = self.core.borrow();
            core.current()
                .map(|element| crate::layout::lower_element(element, factory.as_ref()))
        } else {
            None
        };
        let render = self.render_context(window);
        let mut text_elements: Vec<AnyElement> = Vec::new();
        let mut failure: Option<UiError> = None;
        match lowered {
            Some(Ok(scene)) => {
                let laid = render.layout(&scene);
                root = root.child(paint::paint_scene(&laid, &render));
                // Text 叶的 Box 内容由 TextMeasure 测量；绘制在这里按 lowering 顺序把 Text 映射回 laid 盒的
                // content_box 并作为 TextScene 项画在 Box 场景之上（Box 的 clip 由 TextSceneItem.clip 继承有效裁剪）。
                if let Some(catalog) = catalog.as_ref()
                    && !texts.is_empty()
                {
                    let mut items = Vec::new();
                    let mut next = 0usize;
                    collect_text_items(&scene, &laid, &texts, &mut next, &mut items);
                    if !items.is_empty() {
                        let scene = TextScene { items };
                        match render_text_scene(window, &render, &self.theme, catalog, &scene) {
                            Ok((elements, _reports)) => text_elements = elements,
                            Err(error) => failure = Some(error),
                        }
                    }
                }
            }
            Some(Err(error)) => failure = Some(error),
            None => {}
        }
        if failure.is_none()
            && let Some(text) = text_root
        {
            // 文本根：作为一个文本项从窗口原点按可用宽度排版（Box 子项文本由布局节点降为 Text 叶）。
            let item = TextSceneItem {
                text,
                origin: Point::new(0.0, 0.0),
                max_width: Some(render.viewport_dp().width),
                clip: None,
            };
            let scene = TextScene { items: vec![item] };
            match catalog {
                Some(catalog) => {
                    match render_text_scene(window, &render, &self.theme, &catalog, &scene) {
                        Ok((elements, _reports)) => text_elements = elements,
                        Err(error) => failure = Some(error),
                    }
                }
                None => failure = Some(UiError::new("排版字体目录尚未准备好")),
            }
        }
        if let Some(error) = failure {
            self.fail(error, cx);
            return root;
        }
        for element in text_elements {
            root = root.child(element);
        }
        // 3) 本帧预算用尽仍有消息（每帧最多 256 条）或帧内自投递留下消息：预约下一帧继续，直到队列为空。
        let more = self.core.borrow().end_frame();
        if more {
            window.refresh();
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

/// 按 lowering 顺序把 `Text` 叶映射回 `LaidOutBox` 的 content_box，生成文本项（clip 取该盒的有效裁剪）。
fn collect_text_items(
    box_tree: &crate::box_model::Box,
    laid: &crate::box_model::LaidOutBox,
    texts: &[crate::typography::Text],
    next: &mut usize,
    out: &mut Vec<TextSceneItem>,
) {
    if box_tree.content.is_some()
        && let Some(text) = texts.get(*next)
    {
        *next += 1;
        let content = laid.geometry.content_box;
        out.push(TextSceneItem {
            text: text.clone(),
            origin: content.origin,
            max_width: Some(content.size.width),
            clip: laid.geometry.effective_clip,
        });
    }
    for (child_box, child_laid) in box_tree.children.iter().zip(laid.children.iter()) {
        collect_text_items(child_box, child_laid, texts, next, out);
    }
}

/// 收集元素树里所有 `Text` 叶（`children()` 递归；Adaptive 的全部方案都会遍历，未选方案多记几个快照无副作用）。
fn collect_text_leaves<M: Clone + 'static>(
    element: &crate::element::Element<M>,
    out: &mut Vec<crate::typography::Text>,
) {
    if let Some(text) = element.as_text() {
        out.push(text.clone());
        return;
    }
    for child in element.node().children() {
        collect_text_leaves(child, out);
    }
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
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
