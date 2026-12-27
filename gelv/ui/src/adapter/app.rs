//! 宿主窗口入口与根视图：GPUI 应用启动、字体注册、窗口创建、根视图渲染与读回。
//!
//! 只有这里和同目录的私有模块可以直接使用 `gpui` / `gpui_platform`。根视图 `UiRoot` 持有
//! 显式传入的 `Theme`（没有全局主题）与当前场景；每次 `render` 根据窗口逻辑视口和
//! `scale_factor()` 构造 [`RenderContext`]，把 Box 树画出来。

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, FocusHandle, IntoElement,
    ParentElement as _, Render, Styled as _, Window, WindowBounds, WindowKind, WindowOptions, div,
    prelude::*, px, size,
};
use gpui_platform::application;

use crate::UiError;
use crate::box_model::{Box, LaidOutBox};
use crate::contract::{RenderContext, TextNode, TextScene};
use crate::geometry::Size as GeometrySize;
use crate::image::ImageScene;
use crate::metrics::UiScale;
use crate::theme::Theme;
use crate::typography::FontCatalog;

use super::fonts;
use super::image::{ImageStage, ImageStageCapture};
use super::paint;
use super::text::{self, RenderedTextItem, ShapeTrace, ShapedTextInfo, TextShaper};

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
    /// 公开 `Text` 场景（排版核心驱动，`set_text_scene` 设置；与 `text` 互斥）。
    text_scene: Option<TextScene>,
    /// 惰性构建的排版字体目录（纯解析 `assets/fonts/`，首次需要文本时构建一次）。
    catalog: Option<Arc<FontCatalog>>,
    /// 最近一次渲染的文本测量信息（截图/测量读回用）。
    last_text: Option<ShapedTextInfo>,
    /// 最近一次渲染的公开 `Text` 场景读回（排版/计划/颜色 token/塑形留痕）。
    last_typography: Option<Vec<RenderedTextItem>>,
    /// 最近一次文本塑形失败的信息（设置节点时已校验；正常输入不会出现）。
    last_text_error: Option<String>,
    /// 图像场景阶段（每窗口一个运行时 + 挂载项 + 纹理缓存；首次设置图像场景时创建）。
    /// 测试绘制入口无消息回调，固定为 ImageStage<()>。
    image_stage: Option<ImageStage<()>>,
    /// 最近一次渲染的图像绘制/场景错误（测试读回；正常输入不出现）。
    last_image_error: Option<String>,
    /// 测试支持：真实窗口图像脚本安装的解码闸门。
    #[cfg(feature = "test-support")]
    image_gate: Option<crate::image::ImageDecodeGate>,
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
            text_scene: None,
            catalog: None,
            last_text: None,
            last_typography: None,
            last_text_error: None,
            image_stage: None,
            last_image_error: None,
            #[cfg(feature = "test-support")]
            image_gate: None,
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
        if self.text.is_some() {
            self.text_scene = None;
        }
        self.last_text = None;
        self.last_typography = None;
        self.last_text_error = None;
        cx.notify();
        window.refresh();
        Ok(())
    }

    /// 设置（或清除）公开 `Text` 场景：校验文本项参数并在首次需要时构建排版字体目录。
    ///
    /// 每个文本项在渲染阶段按公开 `Text` 的语义（tone/align/wrap/max_lines/overflow）经排版核心
    /// `layout_text`（GPUI `Shaper`）得到 `TextLayout`，再映射为 `Node::Text` 逐簇绘制；与低级
    /// 夹具节点 `set_text_state` 互斥。
    ///
    /// # Errors
    ///
    /// 文本项的 `origin`/`max_width`/`clip` 非有限（或宽度为负）、或字体目录构建失败时返回 [`UiError`]。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn set_text_scene(
        &mut self,
        scene: Option<TextScene>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), UiError> {
        if let Some(scene) = &scene {
            for (index, item) in scene.items.iter().enumerate() {
                if !item.origin.x.is_finite() || !item.origin.y.is_finite() {
                    return Err(UiError::new(format!(
                        "第 {index} 个文本项的原点必须是有限数（dp），实际: ({}, {})",
                        item.origin.x, item.origin.y
                    )));
                }
                if let Some(width) = item.max_width
                    && (!width.is_finite() || width < 0.0)
                {
                    return Err(UiError::new(format!(
                        "第 {index} 个文本项的可用宽度必须是有限非负数（dp），实际: {width}"
                    )));
                }
                if let Some(clip) = item.clip
                    && (!clip.origin.x.is_finite()
                        || !clip.origin.y.is_finite()
                        || !clip.size.width.is_finite()
                        || !clip.size.height.is_finite()
                        || clip.size.width < 0.0
                        || clip.size.height < 0.0)
                {
                    return Err(UiError::new(format!(
                        "第 {index} 个文本项的裁剪矩形必须是有限非负矩形（dp），实际: {clip:?}"
                    )));
                }
            }
            self.ensure_catalog()?;
        }
        self.text_scene = scene;
        if self.text_scene.is_some() {
            self.text = None;
        }
        self.last_text = None;
        self.last_typography = None;
        self.last_text_error = None;
        cx.notify();
        window.refresh();
        Ok(())
    }

    /// 惰性构建排版字体目录（与 `fonts::register_packaged_fonts` 读取同一批 assets/fonts 文件；
    /// 目录是纯解析结果，确定性与主题/窗口无关，构建一次后复用）。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    fn ensure_catalog(&mut self) -> Result<(), UiError> {
        if self.catalog.is_none() {
            let catalog = FontCatalog::from_bundled_dir(fonts::packaged_fonts_dir())
                .map_err(|error| UiError::new(format!("构建排版字体目录失败: {error}")))?;
            self.catalog = Some(Arc::new(catalog));
        }
        Ok(())
    }

    /// 设置（或清除）图像场景：按索引对账挂载/卸载/来源切换，首次设置时创建每窗口图像阶段。
    ///
    /// 密度取根视图当前有效 UiScale（100% = 1.0、200% = 2.0）；盒子由场景项显式尺寸或来源
    /// 固有尺寸/已缓存元数据决定，缺失时返回可读 UiError（不等待像素撑开布局）。清除场景
    /// （None）会卸载全部图像句柄并释放纹理缓存。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn set_image_scene(
        &mut self,
        scene: Option<ImageScene>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), UiError> {
        let density = self
            .state
            .as_ref()
            .map_or(1.0, |state| state.ui_scale.effective());
        if scene.is_some() && self.image_stage.is_none() {
            let config = crate::image::ImageRuntimeConfig::new();
            #[cfg(feature = "test-support")]
            let stage = match self.image_gate.clone() {
                Some(gate) => ImageStage::<()>::with_test_gate(config, gate)?,
                None => ImageStage::<()>::new(config)?,
            };
            #[cfg(not(feature = "test-support"))]
            let stage = ImageStage::<()>::new(config)?;
            self.image_stage = Some(stage);
        }
        if let Some(stage) = self.image_stage.as_mut() {
            match scene {
                Some(scene) => stage.show(scene, density)?,
                None => stage.clear(),
            }
        }
        self.last_image_error = None;
        cx.notify();
        window.refresh();
        Ok(())
    }

    /// 测试支持：在创建图像阶段之前安装解码闸门（真实窗口图像脚本用 CloseGate/ReleaseGate 捕获占位）。
    #[cfg(feature = "test-support")]
    pub(crate) fn install_image_gate(&mut self, gate: crate::image::ImageDecodeGate) {
        self.image_gate = Some(gate);
    }

    /// 场景内全部图像项是否已离开 Loading（没有图像阶段视为已落定）。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn image_all_settled(&self) -> bool {
        self.image_stage
            .as_ref()
            .is_none_or(ImageStage::all_settled)
    }

    /// 清空运行时内存缓存（已显示条目保留固定）；返回移除条目数。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn clear_image_cache(&mut self) -> usize {
        self.image_stage.as_mut().map_or(0, ImageStage::clear_cache)
    }

    /// 最近一次图像场景的截图读回（图像项状态/盒子/内容矩形 + 纹理/运行时统计）。
    ///
    /// # Errors
    ///
    /// 最近一次渲染的图像绘制失败时返回该错误信息。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn capture_image_info(
        &self,
        window: &Window,
    ) -> Result<Option<ImageStageCapture>, UiError> {
        if let Some(error) = &self.last_image_error {
            return Err(UiError::new(error.clone()));
        }
        let Some(image_stage) = self.image_stage.as_ref() else {
            return Ok(None);
        };
        let Some(root_state) = self.state.as_ref() else {
            return Ok(None);
        };
        let render = RenderContext::new(
            &root_state.theme,
            root_state.ui_scale,
            window.scale_factor(),
            logical_size(window.viewport_size()),
        );
        Ok(Some(image_stage.capture_info(&render)))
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

    /// 最近一次渲染的公开 `Text` 场景读回（没有文本场景时为 `None`）。
    ///
    /// # Errors
    ///
    /// 最近一次渲染的文本排版/塑形失败时返回该错误信息。
    #[cfg_attr(not(feature = "test-support"), allow(dead_code))]
    pub(crate) fn capture_typography_info(&self) -> Result<Option<Vec<RenderedTextItem>>, UiError> {
        if let Some(error) = &self.last_text_error {
            return Err(UiError::new(error.clone()));
        }
        Ok(self.last_typography.clone())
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
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_logical = logical_size(window.viewport_size());
        let system_scale = window.scale_factor();
        let mut root: gpui::Stateful<Div> = div().id("gelv-ui-root").relative().size_full();
        let text_node = self.text.clone();
        let text_scene = self.text_scene.clone();
        let catalog = self.catalog.clone();
        let rendered = self.state.as_ref().map(|state| {
            let render =
                RenderContext::new(&state.theme, state.ui_scale, system_scale, viewport_logical);
            let laid = render.layout(&state.scene);
            let painted = paint::paint_scene(&laid, &render);
            let app_scale = render.app_scale();
            let mut text_elements: Vec<AnyElement> = Vec::new();
            let mut text_summary: Option<ShapedTextInfo> = None;
            let mut typography: Option<Vec<RenderedTextItem>> = None;
            let mut text_error: Option<String> = None;
            // 低级夹具节点（adapter 级显式 ShapeRequest 测试）：与公开 Text 场景互斥。
            if let Some(node) = text_node {
                let text_shaper = TextShaper::from_window(window, app_scale);
                match text_shaper.shape_lines(&node.request, &render) {
                    Ok(shaped_text) => {
                        text_summary = Some(shaped_text.info.clone());
                        text_elements.push(paint::paint_text(&node, &shaped_text, &render));
                    }
                    Err(error) => text_error = Some(error.to_string()),
                }
            }
            // 公开 Text 场景：排版核心 layout_text + GPUI Shaper → Node::Text → 逐簇绘制。
            if text_error.is_none()
                && let Some(scene) = text_scene
            {
                match catalog.as_deref() {
                    Some(catalog) => {
                        match render_text_scene(window, &render, &state.theme, catalog, &scene) {
                            Ok((elements, reports)) => {
                                text_elements.extend(elements);
                                typography = Some(reports);
                            }
                            Err(error) => {
                                text_elements.clear();
                                text_error = Some(error.to_string());
                            }
                        }
                    }
                    None => text_error = Some("排版字体目录尚未准备好".to_string()),
                }
            }
            (
                laid,
                painted,
                text_elements,
                typography,
                text_summary,
                text_error,
            )
        });
        if let Some((laid, painted, text_elements, typography, text_summary, text_error)) = rendered
        {
            self.last_layout = Some(laid);
            self.last_text = text_summary;
            self.last_typography = typography;
            self.last_text_error = text_error;
            root = root.child(painted);
            for element in text_elements {
                root = root.child(element);
            }
        } else {
            self.last_layout = None;
            self.last_text = None;
            self.last_typography = None;
            self.last_text_error = None;
        }
        // 图像场景：每帧先 poll 应用后台完成并刷新状态快照，再按当前主题/缩放绘制；
        // 绘制失败只记录错误（由截图读回报告），不 panic。
        let mut image_elements: Vec<AnyElement> = Vec::new();
        let mut image_error: Option<String> = None;
        if let Some(stage) = self.image_stage.as_mut() {
            stage.poll();
            if let Some(state) = self.state.as_ref() {
                let render = RenderContext::new(
                    &state.theme,
                    state.ui_scale,
                    system_scale,
                    viewport_logical,
                );
                match stage.paint(&render) {
                    Ok(elements) => image_elements = elements,
                    Err(error) => image_error = Some(error.to_string()),
                }
            }
        }
        self.last_image_error = image_error;
        for element in image_elements {
            root = root.child(element);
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

/// 渲染公开 `Text` 场景：逐项排版（GPUI `Shaper` + `TextLayout`）→ `Node::Text` → 逐簇绘制，
/// 并返回每项的排版/计划/颜色 token/塑形留痕读回。
pub(crate) fn render_text_scene(
    window: &mut Window,
    render: &RenderContext<'_>,
    theme: &Theme,
    catalog: &FontCatalog,
    scene: &TextScene,
) -> Result<(Vec<AnyElement>, Vec<RenderedTextItem>), UiError> {
    let app_scale = render.app_scale();
    let mut elements: Vec<AnyElement> = Vec::with_capacity(scene.items.len());
    let mut reports: Vec<RenderedTextItem> = Vec::with_capacity(scene.items.len());
    for (index, item) in scene.items.iter().enumerate() {
        // 记录排版阶段的全部 Shaper 请求（逐簇 + 空串 strut + 省略号）留痕：先排版再绘制。
        let trace: Rc<RefCell<Vec<ShapeTrace>>> = Rc::new(RefCell::new(Vec::new()));
        let mut layout_shaper =
            TextShaper::from_window_recording(window, app_scale, Rc::clone(&trace));
        let layout = item
            .text
            .layout(&mut layout_shaper, catalog, theme, item.max_width)
            .map_err(|error| UiError::new(format!("第 {index} 个文本项排版失败: {error}")))?;
        let plan = item.text.plan(catalog, theme);
        let style = plan.style.clone();
        let node = TextNode::from_layout(&layout, &style, item.origin, item.clip);
        // 逐簇塑形与绘制与排版同一套 GPUI Shaper/簇边界（见 adapter::text 模块文档）。
        let paint_shaper = TextShaper::from_window(window, app_scale);
        let shaped_text = paint_shaper
            .shape_lines(&node.request, render)
            .map_err(|error| UiError::new(format!("第 {index} 个文本项塑形失败: {error}")))?;
        elements.push(paint::paint_text(&node, &shaped_text, render));
        reports.push(RenderedTextItem {
            layout,
            plan,
            color_token: style.color_token,
            shaping: trace.borrow().clone(),
        });
    }
    Ok((elements, reports))
}

/// GPUI 的视口尺寸（逻辑像素）转成平台无关的几何尺寸。
pub(crate) fn logical_size(size: gpui::Size<gpui::Pixels>) -> GeometrySize {
    GeometrySize::new(
        f64::from(size.width.as_f32()),
        f64::from(size.height.as_f32()),
    )
}

/// 当前是否应把窗口显示到用户桌面。
///
/// `test-support` 构建（集成测试与测试驱动）默认**静默**：窗口显示在虚拟桌面之外的离屏位置
/// `(-32000, -32000)`、不抢焦点（`focus=false` → Windows `SW_SHOWNOACTIVATE`）并作为
/// `WindowKind::PopUp`（`WS_EX_TOOLWINDOW`，不占任务栏、无 Alt-Tab 条目）。GPUI 0.3.0 对
/// `show=false` 的隐藏窗口不派发下一帧回调（`wait_next_frame` 超时），因此静默必须保持窗口
/// 「已显示」而放到屏幕外；离屏窗口仍正常出帧、`render_to_image`、直接派发的键盘/指针事件与
/// 真实布局/渲染路径不变。调试或需要真实可见窗口的测试设置环境变量 `GELV_VISIBLE_WINDOWS=1`
/// 即恢复屏幕内居中、可激活的可见窗口。非 `test-support` 的生产入口默认可见。
pub(crate) fn windows_visible() -> bool {
    if cfg!(feature = "test-support") {
        std::env::var("GELV_VISIBLE_WINDOWS").is_ok_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
    } else {
        true
    }
}

/// 无条件把窗口移到虚拟桌面之外（-32000, -32000），不带 `SWP_SHOWWINDOW` 也不激活。
///
/// 性能基线/性能探针等必须静默的入口直接调用本函数（不检查 `windows_visible`）：即使非
/// `test-support` 构建或设置了 `GELV_VISIBLE_WINDOWS=1`，窗口也不会出现在用户桌面。
/// 常规静默测试入口走 [`place_silent_window`]，它在 `windows_visible()` 为真时保持窗口可见。
///
/// 前置条件与限制同 [`place_silent_window`]：必须在 `open_window` 回调里、首帧绘制前调用；窗口从
/// 正常创建到移到屏幕外之间理论上存在极短的首帧间隔，实测为 `IsWindowVisible` 且离屏。
///
/// 本函数是 crate 内唯一 `#[allow(unsafe_code)]`：GPUI 未暴露移动窗口的安全 API，仅调用一次 Win32
/// `SetWindowPos`（与 gpui_platform_windows 同一组 API）；其余代码仍受 `unsafe_code = "deny"` 约束。
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn place_window_offscreen(window: &Window) {
    use raw_window_handle::RawWindowHandle;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    // Win32 API 直接声明（user32 随系统提供，避免为单个调用引入 windows crate 依赖）。
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowPos(
            hwnd: *mut core::ffi::c_void,
            insert_after: *mut core::ffi::c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }
    // GPUI 的 `Window` 有同名固有方法 `window_handle() -> AnyWindowHandle`，这里显式调用
    // `raw_window_handle::HasWindowHandle` 的实现取得原生窗口句柄。
    let Ok(handle) = <Window as raw_window_handle::HasWindowHandle>::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            core::ptr::null_mut(),
            -32000,
            -32000,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// 非 Windows 平台无离屏句柄处理（当前目标平台为 Windows-first）；保留同签名供调用方无条件调用。
#[cfg(not(windows))]
pub(crate) fn place_window_offscreen(_window: &Window) {}

/// 测试会话收尾：在 UI 线程释放可能残留的系统鼠标捕获（仅 `test-support` 的 `ViewSession` 关闭路径调用）。
///
/// `ViewSession` 的合成指针事件经 `Window::dispatch_event` 直接派发，不经平台 `WM_LBUTTONDOWN`，本身不会
/// 调用 `SetCapture`；但测试窗口仍是真实平台窗口，若运行期间有真实点击落到窗口、或平台捕获在中止/异常
/// 路径残留，离屏窗口会继续截获整机鼠标点击。关闭会话时在窗口所属 UI 线程显式 `ReleaseCapture`（未持有
/// 捕获时该调用为无操作），保证测试退出不会把系统鼠标留给已离屏的测试窗口。
#[cfg(all(feature = "test-support", windows))]
#[allow(unsafe_code)]
pub(crate) fn release_mouse_capture() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn ReleaseCapture() -> i32;
    }
    unsafe {
        let _ = ReleaseCapture();
    }
}

/// 非 Windows 平台（或未启用测试支持）无系统鼠标捕获可释放；保留同签名供测试会话无条件调用。
#[cfg(all(feature = "test-support", not(windows)))]
pub(crate) fn release_mouse_capture() {}

/// 静默窗口：`open_window` 回调在 GPUI 创建并显示窗口之后、首帧绘制之前调用。
///
/// GPUI 0.3.0 的 `WindowOptions` 只接受屏幕内的 `window_bounds`（显示器中心点检查失败会回退默认
/// 居中位置），`show=false` 的隐藏窗口和最小化窗口都不派发下一帧回调（`wait_next_frame` 超时）。
/// 因此窗口仍以 `show: true` 正常创建（GPUI 完成显示与渲染面初始化），随后在本回调里用 Win32
/// `SetWindowPos` 把原生窗口移到虚拟桌面之外（-32000, -32000），不带 `SWP_SHOWWINDOW` 也不激活：
/// 窗口保持「可绘制/可截图/可接收直接派发输入与 UIA」的可见状态，但不在任何显示器可见区域内、
/// 不抢前台焦点；配合 `WindowKind::PopUp`（`WS_EX_TOOLWINDOW`）不占任务栏/Alt-Tab。
/// `GELV_VISIBLE_WINDOWS=1` 或生产入口直接返回，保持屏幕内居中可激活。
///
/// 限制：窗口从正常创建到移到屏幕外之间理论上存在极短的首帧间隔；当前实测为 `IsWindowVisible`
/// 且离屏，不在桌面留下可见画面。
pub(crate) fn place_silent_window(window: &Window) {
    if windows_visible() {
        return;
    }
    place_window_offscreen(window);
}

/// 按显式可见性生成窗口选项（固定逻辑视口；可见时居中，静默时不抢焦点且无任务栏）。
fn window_options_with_visibility(cx: &mut App, title: &str, visible: bool) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(VIEWPORT_WIDTH), px(VIEWPORT_HEIGHT)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..Default::default()
        }),
        // 静默：以不抢焦点的工具窗口正常创建（GPUI 完成显示/渲染面初始化），回调里
        // `place_silent_window` / `place_window_offscreen` 立即把窗口移到屏幕外；回调在首帧绘制前同步执行。
        show: true,
        focus: visible,
        kind: if visible {
            WindowKind::Normal
        } else {
            WindowKind::PopUp
        },
        ..Default::default()
    }
}

/// 窗口选项：固定逻辑视口，居中打开。
///
/// 测试默认静默：正常显示创建但 `focus=false`（不抢前台焦点）、`WindowKind::PopUp`
/// （`WS_EX_TOOLWINDOW`，不占任务栏/Alt-Tab），随后由 `place_silent_window` 在回调里移到屏幕外；
/// `GELV_VISIBLE_WINDOWS=1` 时恢复 `WindowKind::Normal`、居中可见可激活（见 [`windows_visible`]）。
pub(crate) fn window_options(cx: &mut App, title: &str) -> WindowOptions {
    window_options_with_visibility(cx, title, windows_visible())
}

/// 必须静默的入口（性能基线/性能探针）使用的窗口选项：无视 `test-support` 特性与
/// `GELV_VISIBLE_WINDOWS`，始终是不抢焦点、无任务栏（`WindowKind::PopUp`）的工具窗口，
/// 再由 [`place_window_offscreen`] 无条件移到屏幕外。
pub(crate) fn silent_window_options(cx: &mut App, title: &str) -> WindowOptions {
    window_options_with_visibility(cx, title, false)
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
                place_silent_window(window);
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
