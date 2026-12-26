//! 宿主窗口入口与根视图：GPUI 应用启动、字体注册、窗口创建、根视图渲染与读回。
//!
//! 只有这里和同目录的私有模块可以直接使用 `gpui` / `gpui_platform`。根视图 `UiRoot` 持有
//! 显式传入的 `Theme`（没有全局主题）与当前场景；每次 `render` 根据窗口逻辑视口和
//! `scale_factor()` 构造 [`RenderContext`]，把 Box 树画出来。

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Bounds, Context, Div, FocusHandle, IntoElement, ParentElement as _,
    Render, Styled as _, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_platform::application;

use crate::UiError;
use crate::box_model::{Box, LaidOutBox};
use crate::contract::{Node, RenderContext, TextNode};
use crate::geometry::Size as GeometrySize;
use crate::metrics::UiScale;
use crate::theme::Theme;

use super::fonts;
use super::paint;
use super::text::{self, ShapedTextInfo, TextShaper};

/// 测试与宿主窗口的固定逻辑视口宽度（dp 换算前的窗口逻辑像素）。
pub(crate) const VIEWPORT_WIDTH: f32 = 1280.0;
/// 测试与宿主窗口的固定逻辑视口高度。
pub(crate) const VIEWPORT_HEIGHT: f32 = 800.0;
/// 窗口标题。
const WINDOW_TITLE: &str = "格律";

/// 根视图的显式状态：主题、有效 UiScale 与场景。
#[derive(Clone)]
pub(crate) struct RootState {
    pub(crate) theme: Theme,
    pub(crate) ui_scale: UiScale,
    pub(crate) scene: Box,
}

/// 格律的根视图（GPUI `Render` 实体）。
///
/// 一个窗口对应一个 `UiRoot`；改状态走 [`set_state`](Self::set_state)，读回走
/// [`capture_info`](Self::capture_info)。GPUI 的 `Entity` / `Window` 类型不会出现在任何
/// 公共签名里。
pub(crate) struct UiRoot {
    state: Option<RootState>,
    last_layout: Option<LaidOutBox>,
    /// 文本节点（可重复塑形的数据）；当前切片没有把 Text 接进 Box 子项，见 README §6。
    text: Option<TextNode>,
    /// 最近一次渲染的文本测量信息（截图/测量读回用）。
    last_text: Option<ShapedTextInfo>,
    /// 最近一次文本塑形失败的信息（设置节点时已校验；正常输入不会出现）。
    last_text_error: Option<String>,
    focus_handle: FocusHandle,
    #[cfg(feature = "test-support")]
    probe_log: Option<Rc<RefCell<Vec<String>>>>,
}

impl UiRoot {
    /// 创建根视图；初始状态可以为空（尚未设置主题与场景）。
    pub(crate) fn new(
        state: Option<RootState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            state,
            last_layout: None,
            text: None,
            last_text: None,
            last_text_error: None,
            focus_handle,
            #[cfg(feature = "test-support")]
            probe_log: None,
        }
    }

    /// 创建带输入探针日志的根视图（仅测试环境）。
    #[cfg(feature = "test-support")]
    pub(crate) fn new_with_probe(
        state: Option<RootState>,
        probe_log: Rc<RefCell<Vec<String>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut root = Self::new(state, window, cx);
        root.probe_log = Some(probe_log);
        root
    }

    /// 换主题 / UiScale / 场景，并请求一帧。
    pub(crate) fn set_state(
        &mut self,
        theme: Theme,
        ui_scale: UiScale,
        scene: Box,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state = Some(RootState {
            theme,
            ui_scale,
            scene,
        });
        cx.notify();
        window.refresh();
    }

    /// 最近一次渲染的几何、主题与有效 UiScale（截图/几何读回用）。
    pub(crate) fn capture_info(&self) -> Option<(LaidOutBox, Theme, UiScale)> {
        let state = self.state.as_ref()?;
        let layout = self.last_layout.clone()?;
        Some((layout, state.theme.clone(), state.ui_scale))
    }

    /// 设置（或清除）文本节点：校验请求不变量、清空上次测量并请求一帧。
    ///
    /// 文本节点本轮是独立于 Box 子项的渲染节点（`box_model.rs` 归 Box 核心任务，未扩展子项类型）；
    /// 塑形发生在每帧渲染阶段，用当前窗口文本系统与当前 `RenderContext` 取色/换算。
    ///
    /// # Errors
    ///
    /// 文本请求不变量不合法（run 含换行、字重越界、字号/行高非正等）时返回 [`UiError`]。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn set_text_state(
        &mut self,
        text: Option<TextNode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), UiError> {
        if let Some(node) = &text {
            text::validate_request(&node.request)?;
        }
        self.text = text;
        self.last_text = None;
        self.last_text_error = None;
        cx.notify();
        window.refresh();
        Ok(())
    }

    /// 最近一次渲染的文本测量信息（没有文本节点时为 `None`）。
    ///
    /// # Errors
    ///
    /// 最近一次渲染的文本塑形失败时返回该错误信息。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn capture_text_info(&self) -> Result<Option<ShapedTextInfo>, UiError> {
        if let Some(error) = &self.last_text_error {
            return Err(UiError::new(error.clone()));
        }
        Ok(self.last_text.clone())
    }

    /// 根视图的焦点句柄克隆。
    pub(crate) fn focus_handle_clone(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    /// 事件日志的追加（仅测试探针启用时生效）。
    #[cfg(feature = "test-support")]
    fn log_probe(&self, line: String) {
        if let Some(log) = &self.probe_log {
            log.borrow_mut().push(line);
        }
    }

    /// 当前应用缩放（dp → 窗口逻辑像素）。
    #[cfg(feature = "test-support")]
    fn app_scale(&self, window: &Window) -> f32 {
        let ui_scale = self
            .state
            .as_ref()
            .map_or(UiScale::ONE, |state| state.ui_scale);
        ui_scale.app_scale(window.scale_factor()).max(f32::EPSILON)
    }

    /// 探针动作：按键到达（绑定在 `GelvUiProbe` 上下文上的 `a`）。
    #[cfg(feature = "test-support")]
    fn on_probe_key(&mut self, _: &ProbeKey, _: &mut Window, _: &mut Context<Self>) {
        self.log_probe("key:probe".to_string());
    }

    /// 探针动作：左键按下（坐标换算回 dp 后记录）。
    #[cfg(feature = "test-support")]
    fn on_probe_mouse_down(
        &mut self,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        let scale = self.app_scale(window);
        let x = event.position.x.as_f32() / scale;
        let y = event.position.y.as_f32() / scale;
        self.log_probe(format!("mouse_down@{x:.1},{y:.1}"));
    }

    /// 探针动作：左键释放。
    #[cfg(feature = "test-support")]
    fn on_probe_mouse_up(
        &mut self,
        event: &gpui::MouseUpEvent,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        let scale = self.app_scale(window);
        let x = event.position.x.as_f32() / scale;
        let y = event.position.y.as_f32() / scale;
        self.log_probe(format!("mouse_up@{x:.1},{y:.1}"));
    }

    /// 探针动作：滚轮（记录位置与换算回 dp 的纵向增量）。
    #[cfg(feature = "test-support")]
    fn on_probe_scroll(
        &mut self,
        event: &gpui::ScrollEvent,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        let scale = self.app_scale(window);
        let x = event.position.x.as_f32() / scale;
        let y = event.position.y.as_f32() / scale;
        let dy = match event.delta {
            gpui::ScrollDelta::Pixels(point) => point.y.as_f32() / scale,
            gpui::ScrollDelta::Lines(point) => point.y * 16.0,
        };
        self.log_probe(format!("scroll@{x:.1},{y:.1}:{dy:.1}"));
    }
}

/// 测试探针用到的动作类型（只在 test-support 构建里存在）。
#[cfg(feature = "test-support")]
pub(crate) mod probe_actions {
    use gpui::actions;

    actions!(gelv_ui_probe, [ProbeKey]);
}

/// 探针动作句柄的 crate 内别名。
#[cfg(feature = "test-support")]
pub(crate) use probe_actions::ProbeKey;

impl Render for UiRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_logical = logical_size(window.viewport_size());
        let system_scale = window.scale_factor();
        let mut root: gpui::Stateful<Div> = div().id("gelv-ui-root").relative().size_full();
        let rendered = self.state.as_ref().map(|state| {
            let render =
                RenderContext::new(&state.theme, state.ui_scale, system_scale, viewport_logical);
            let laid = render.layout(&state.scene);
            let painted = paint::paint_scene(&laid, &render);
            // 文本节点：每帧用当前窗口文本系统塑形，再交给 `paint::paint_text` 绘制（与 Box 同一坐标系）。
            let mut text_element = None;
            let mut text_summary = None;
            let mut text_error = None;
            if let Some(node) = self.text.clone().map(Node::from_text)
                && let Some(text_node) = node.as_text()
            {
                let text_shaper = TextShaper::from_window(window);
                match text_shaper.shape(&text_node.request, &render) {
                    Ok(shaped_text) => {
                        text_summary = Some(shaped_text.info.clone());
                        text_element = Some(paint::paint_text(text_node, &shaped_text, &render));
                    }
                    Err(error) => text_error = Some(error.to_string()),
                }
            }
            (laid, painted, text_element, text_summary, text_error)
        });
        if let Some((laid, painted, text_element, text_summary, text_error)) = rendered {
            self.last_layout = Some(laid);
            self.last_text = text_summary;
            self.last_text_error = text_error;
            root = root.child(painted);
            if let Some(element) = text_element {
                root = root.child(element);
            }
        } else {
            self.last_layout = None;
            self.last_text = None;
            self.last_text_error = None;
        }
        root = root.track_focus(&self.focus_handle);
        #[cfg(feature = "test-support")]
        {
            root = root
                .key_context("GelvUiProbe")
                .on_action(cx.listener(Self::on_probe_key))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(Self::on_probe_mouse_down),
                )
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(Self::on_probe_mouse_up),
                )
                .on_scroll(cx.listener(Self::on_probe_scroll));
        }
        root
    }
}

/// GPUI 的视口尺寸（逻辑像素）转成平台无关的几何尺寸。
pub(crate) fn logical_size(size: gpui::Size<gpui::Pixels>) -> GeometrySize {
    GeometrySize::new(
        f64::from(size.width.as_f32()),
        f64::from(size.height.as_f32()),
    )
}

/// 窗口选项：固定逻辑视口，居中打开。
pub(crate) fn window_options(cx: &mut App, title: &str) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(VIEWPORT_WIDTH), px(VIEWPORT_HEIGHT)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// 宿主交互入口：注册打包字体、打开真实窗口并运行事件循环，直到窗口关闭。
///
/// `app_scale` 是宿主选择的应用缩放；有效 `UiScale = 系统 DPI × app_scale` 在窗口创建时
/// 由 `window.scale_factor()` 求出（跨显示器 DPI 变化后的重算由后续任务接入）。
pub(crate) fn run_host_window(theme: Theme, app_scale: f32, scene: Box) -> Result<(), UiError> {
    let outcome: Rc<RefCell<Option<Result<(), UiError>>>> = Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            if let Err(error) = fonts::register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            let options = window_options(cx, WINDOW_TITLE);
            let opening = cx.open_window(options, move |window, cx| {
                let ui_scale = UiScale::from_app_scale(window.scale_factor(), app_scale)
                    .unwrap_or(UiScale::ONE);
                cx.new(|cx| {
                    UiRoot::new(
                        Some(RootState {
                            theme,
                            ui_scale,
                            scene,
                        }),
                        window,
                        cx,
                    )
                })
            });
            let outcome_for_open = Rc::clone(&outcome);
            cx.spawn(async move |cx| {
                if let Err(error) = opening.await {
                    *outcome_for_open.borrow_mut() =
                        Some(Err(UiError::new(format!("打开窗口失败: {error:#}"))));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    let result = outcome.borrow_mut().take();
    result.unwrap_or(Ok(()))
}
