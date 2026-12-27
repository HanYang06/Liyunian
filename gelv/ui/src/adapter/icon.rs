//! 图标矢量绘制（GPUI 0.3.0 `PathBuilder`/`paint_path`）与真实窗口渲染探针（仅 `test-support`）。
//!
//! 选型：GPUI 0.3.0 的 `PathBuilder` 支持 `PathStyle::Stroke(StrokeOptions)`，可指定圆头端点
//! （`LineCap::Round`）与圆角连接（`LineJoin::Round`），并且 `Window::paint_path` 直接把路径作为
//! 场景图元交给 GPU 按当前 DPI 光栅化。因此图标不需要预栅格化位图、不需要纹理缓存或拉伸：
//! 每帧按目标 dp 尺寸、应用缩放与系统 DPI 把 24 单位网格的规范化几何映射到物理像素，圆环与
//! 圆点用标准三次贝塞尔近似（k = 4(√2−1)/3）。描边物理宽度取 `max(1, 2 × 物理边长 / 24)`，
//! 保证不细于 1 物理像素；尺寸或 UiScale 改变时下一帧自然以新的物理像素重画。
//!
//! 规则：
//! - 目标矩形是窗口逻辑像素（`Bounds<Pixels>`）；进入绘制前吸附到物理像素网格：取短边为
//!   物理边长（四舍五入、至少 1px），把正方形居中并吸附左上角，图标 24 单位网格等比映射；
//! - 填充点用 `PathBuilder::fill`，轮廓路径/圆用 `PathBuilder::default().with_style(Stroke)`；
//! - 颜色是已由主题快照解析的 crate 私有 `Srgb`；本模块不读 token、不造颜色；不读窗口之外的
//!   系统状态，不读 SVG 或任何图标文件；
//! - 运行时不建语义节点（装饰性隐藏/信息性命名由 M5 `Icon`/`IconButton` 与语义层处理）。
//! - 真实窗口探针把每个用例的 14×3 档图标按 dp 网格摆进真实窗口、`render_to_image` 读回，
//!   供像素探针核对墨迹、tone 颜色、裁切、居中、描边物理宽度与缩放同构。

#![allow(dead_code)] // 绘制入口等运行时/M5 Icon 节点接线后消费；探针只在 test-support 下使用。

use gpui::{
    AnyElement, Bounds, IntoElement, LineCap, LineJoin, ParentElement as _, PathBuilder, PathStyle,
    Pixels, Styled as _, Window, canvas, div, point, px,
};

use crate::color::Srgb;
use crate::contract::RenderContext;
use crate::geometry::Rect;
use crate::icons::{
    ICON_CANVAS, ICON_STROKE_WIDTH, Icon, IconPathCommand, IconShape, icon_geometry,
};
use crate::runtime::IconPaintItem;

use super::paint::to_hsla;

/// 三次贝塞尔近似四分之一圆的控制点比例（k = 4(√2 − 1) / 3）。
const KAPPA: f64 = 0.552_284_749_831_0;

/// 在 paint 阶段把图标矢量绘制到窗口逻辑矩形 `bounds`（物理像素吸附、按当前 DPI 缩放）。
///
/// 调用方必须处于 GPUI 绘制阶段（例如元素 `canvas` 的 paint 回调）；`bounds` 是窗口逻辑像素，
/// 通常是 `dp × 应用缩放` 后的布局盒。函数内部把正方形短边四舍五入到物理像素并居中吸附，
/// 再按 24 单位网格缩放几何；描边宽度不细于 1 物理像素。颜色是已解析的 sRGB（来自语义 tone）。
pub(crate) fn paint_icon(window: &mut Window, bounds: Bounds<Pixels>, icon: Icon, color: Srgb) {
    let scale_factor = f64::from(window.scale_factor());
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return;
    }
    let x0 = bounds.origin.x.to_f64() * scale_factor;
    let y0 = bounds.origin.y.to_f64() * scale_factor;
    let width = bounds.size.width.to_f64() * scale_factor;
    let height = bounds.size.height.to_f64() * scale_factor;
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return;
    }
    // 物理像素吸附：正方形短边四舍五入（至少 1px），以矩形中心对齐，左上角吸附到整像素。
    let side = width.min(height).round().max(1.0);
    let center_x = x0 + width / 2.0;
    let center_y = y0 + height / 2.0;
    let left = (center_x - side / 2.0).round();
    let top = (center_y - side / 2.0).round();
    let unit = side / ICON_CANVAS;
    let stroke_px = (ICON_STROKE_WIDTH * unit).max(1.0);
    let to_logical = |value: f64| px((value / scale_factor) as f32);
    let map_point = |x: f64, y: f64| point(to_logical(left + x * unit), to_logical(top + y * unit));
    let stroke = gpui::StrokeOptions {
        line_width: (stroke_px / scale_factor) as f32,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    };
    let hsla = to_hsla(color);
    for shape in icon_geometry(icon).shapes {
        match shape {
            IconShape::StrokePath(commands) => {
                let mut builder = PathBuilder::default().with_style(PathStyle::Stroke(stroke));
                for command in *commands {
                    match command {
                        IconPathCommand::MoveTo(x, y) => builder.move_to(map_point(*x, *y)),
                        IconPathCommand::LineTo(x, y) => builder.line_to(map_point(*x, *y)),
                        IconPathCommand::Close => builder.close(),
                    }
                }
                if let Ok(path) = builder.build() {
                    window.paint_path(path, hsla);
                }
            }
            IconShape::StrokeCircle { cx, cy, r } => {
                let mut builder = PathBuilder::default().with_style(PathStyle::Stroke(stroke));
                push_circle(&mut builder, &map_point, *cx, *cy, *r);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, hsla);
                }
            }
            IconShape::FilledCircle { cx, cy, r } => {
                let mut builder = PathBuilder::fill();
                push_circle(&mut builder, &map_point, *cx, *cy, *r);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, hsla);
                }
            }
        }
    }
}

/// 往路径构造器追加一个闭合圆（四段三次贝塞尔近似；起点在 (cx + r, cy)）。
fn push_circle(
    builder: &mut PathBuilder,
    map: &impl Fn(f64, f64) -> gpui::Point<Pixels>,
    cx: f64,
    cy: f64,
    r: f64,
) {
    let k = r * KAPPA;
    builder.move_to(map(cx + r, cy));
    builder.cubic_bezier_to(map(cx, cy + r), map(cx + r, cy + k), map(cx + k, cy + r));
    builder.cubic_bezier_to(map(cx - r, cy), map(cx - k, cy + r), map(cx - r, cy + k));
    builder.cubic_bezier_to(map(cx, cy - r), map(cx - r, cy - k), map(cx - k, cy - r));
    builder.cubic_bezier_to(map(cx + r, cy), map(cx + k, cy - r), map(cx + r, cy - k));
    builder.close();
}

/// 把图标包成绝对定位的 `canvas` 元素（dp 矩形；按 `app_scale` 换成窗口逻辑像素）。
///
/// 供后续运行时/M5 `Icon` 节点 lowering 使用：布局层给出 dp 正方形（边长来自 `size.icon.*`），
/// 这里只负责定位与绘制；颜色由调用方从语义 tone token 经主题快照解析后传入。
pub(crate) fn icon_element(icon: Icon, rect: Rect, color: Srgb, app_scale: f32) -> AnyElement {
    let scale = f64::from(app_scale);
    let left = (rect.origin.x * scale) as f32;
    let top = (rect.origin.y * scale) as f32;
    let width = (rect.size.width * scale) as f32;
    let height = (rect.size.height * scale) as f32;
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, (), window, _cx| {
            paint_icon(window, bounds, icon, color);
        },
    )
    .absolute()
    .left(px(left))
    .top(px(top))
    .w(px(width))
    .h(px(height))
    .into_any_element()
}

/// 把运行时的低层图标绘制项画成元素：按每个图标的最终 dp 矩形定位（× `app_scale` 换窗口逻辑像素），
/// 有祖先裁剪时用 `overflow_hidden` 包裹并把图标相对可见区偏移（只保留裁剪内可见部分）；图标本身在
/// `canvas` 的 paint 阶段调用 [`paint_icon`]（物理像素吸附、矢量重画、不缓存纹理）。
/// 层序：基础场景 → 状态层叠画 → 图标 → 文本 → 焦点环；图标不注册焦点/指针目标。
pub(crate) fn paint_icon_items(
    items: &[IconPaintItem],
    render: &RenderContext<'_>,
) -> Vec<AnyElement> {
    let app_scale = render.app_scale();
    let scale = app_scale as f32;
    let mut elements = Vec::with_capacity(items.len());
    for item in items {
        let visible = match item.clip {
            Some(clip) => match item.rect.intersect(&clip) {
                Some(visible) => visible,
                None => continue,
            },
            None => item.rect,
        };
        if visible.size.width <= 0.0 || visible.size.height <= 0.0 {
            continue;
        }
        let inner = icon_element(
            item.icon,
            Rect::new(
                item.rect.origin.x - visible.origin.x,
                item.rect.origin.y - visible.origin.y,
                item.rect.size.width,
                item.rect.size.height,
            ),
            item.color,
            scale,
        );
        let wrapper = div()
            .absolute()
            .left(px((visible.origin.x * app_scale) as f32))
            .top(px((visible.origin.y * app_scale) as f32))
            .w(px((visible.size.width * app_scale) as f32))
            .h(px((visible.size.height * app_scale) as f32))
            .overflow_hidden()
            .child(inner);
        elements.push(wrapper.into_any_element());
    }
    elements
}

#[cfg(feature = "test-support")]
mod probe {
    use std::cell::RefCell;
    use std::future::Future;
    use std::rc::Rc;
    use std::time::Instant;

    use gelv_token::{Color, Token};
    use gpui::{
        AnyWindowHandle, App, AppContext as _, AsyncApp, Context, IntoElement, QuitMode, Render,
        Styled as _, Window, WindowHandle, div, prelude::*,
    };
    use gpui_platform::application;

    use crate::UiError;
    use crate::color::{Srgb, resolve};
    use crate::geometry::{Point, Rect, Size};
    use crate::icons::{Icon, IconSize};
    use crate::metrics::UiScale;
    use crate::theme::Theme;

    use super::super::app::{logical_size, window_options};
    use super::super::fonts::register_packaged_fonts;
    use super::super::paint::to_hsla;
    use super::super::test_support::wait_next_frame;
    use super::icon_element;

    /// 一个探针图标的原始输入：图标、尺寸档、语义 tone token 与盒左上角（dp）。
    pub(crate) struct IconProbeItemRaw {
        pub(crate) icon: Icon,
        pub(crate) size: IconSize,
        pub(crate) tone: Token<Color>,
        pub(crate) origin: Point,
    }

    /// 一个探针用例的原始输入：名字、主题、有效 UiScale、背景 token 与图标项。
    pub(crate) struct IconProbeCaseRaw {
        pub(crate) name: String,
        pub(crate) theme: Theme,
        pub(crate) ui_scale: UiScale,
        pub(crate) background: Token<Color>,
        pub(crate) items: Vec<IconProbeItemRaw>,
    }

    /// 一个用例读回的图像与元数据。
    pub(crate) struct IconProbeRenderedRaw {
        pub(crate) name: String,
        pub(crate) ui_scale: UiScale,
        pub(crate) image: image::RgbaImage,
    }

    /// 一次图标探针会话的原始结果。
    pub(crate) struct IconProbeSessionRaw {
        pub(crate) system_scale: f32,
        pub(crate) viewport_logical: Size,
        pub(crate) cases: Vec<IconProbeRenderedRaw>,
    }

    /// 渲染阶段实际使用的图标项（颜色与 dp 尺寸已由主题解析）。
    #[derive(Clone, Copy)]
    struct ProbeItem {
        icon: Icon,
        color: Srgb,
        origin: Point,
        size_dp: f64,
    }

    /// 探针根视图状态。
    #[derive(Clone)]
    struct ProbeState {
        background: Srgb,
        ui_scale: UiScale,
        items: Vec<ProbeItem>,
    }

    /// 图标探针根视图（真实窗口里的纯绘制根：背景 + 绝对定位的图标 canvas）。
    struct IconProbeRoot {
        state: Option<ProbeState>,
    }

    impl IconProbeRoot {
        fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
            let focus_handle = cx.focus_handle();
            window.focus(&focus_handle, cx);
            Self { state: None }
        }

        fn set_case(&mut self, state: ProbeState, window: &mut Window, cx: &mut Context<Self>) {
            self.state = Some(state);
            cx.notify();
            window.refresh();
        }
    }

    impl Render for IconProbeRoot {
        fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let mut root = div().relative().size_full();
            if let Some(state) = &self.state {
                let system_scale = f64::from(window.scale_factor());
                let app_scale = f64::from(state.ui_scale.effective()) / system_scale;
                root = root.bg(to_hsla(state.background));
                let children: Vec<gpui::AnyElement> = state
                    .items
                    .iter()
                    .map(|item| {
                        let rect =
                            Rect::new(item.origin.x, item.origin.y, item.size_dp, item.size_dp);
                        icon_element(item.icon, rect, item.color, app_scale as f32)
                    })
                    .collect();
                root = root.children(children);
            }
            root
        }
    }

    /// 在一个真实窗口里按顺序切主题 / UiScale / 背景 / 图标矩阵并读回截图。
    pub(crate) fn run_icon_probe_session(
        cases: Vec<IconProbeCaseRaw>,
    ) -> Result<IconProbeSessionRaw, UiError> {
        let started = Instant::now();
        let outcome: Rc<RefCell<Option<Result<IconProbeSessionRaw, UiError>>>> =
            Rc::new(RefCell::new(None));
        let outcome_in_run = Rc::clone(&outcome);
        application()
            .with_quit_mode(QuitMode::Explicit)
            .run(move |cx: &mut App| {
                let outcome = Rc::clone(&outcome_in_run);
                if let Err(error) = register_packaged_fonts(cx) {
                    *outcome.borrow_mut() = Some(Err(error));
                    cx.quit();
                    return;
                }
                let options = window_options(cx, "格律 — 图标探针窗口");
                let opening = cx.open_window(options, move |window, cx| {
                    crate::adapter::app::place_silent_window(window);
                    cx.new(|cx| IconProbeRoot::new(window, cx))
                });
                let outcome_task = Rc::clone(&outcome);
                cx.spawn(async move |cx| {
                    let result = icon_probe_async(opening, started, cases, cx).await;
                    *outcome_task.borrow_mut() = Some(result);
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });
        outcome
            .borrow_mut()
            .take()
            .unwrap_or_else(|| Err(UiError::new("事件循环退出但没有产出结果")))
    }

    async fn icon_probe_async<F>(
        opening: F,
        started: Instant,
        cases: Vec<IconProbeCaseRaw>,
        cx: &mut AsyncApp,
    ) -> Result<IconProbeSessionRaw, UiError>
    where
        F: Future<Output = Result<WindowHandle<IconProbeRoot>, anyhow::Error>>,
    {
        let window = opening
            .await
            .map_err(|error| UiError::new(format!("打开窗口失败: {error:#}")))?;
        let any = AnyWindowHandle::from(window);
        let _first_frame_ms = wait_next_frame(cx, any, started).await?;
        let (system_scale, viewport_logical) = window
            .update(cx, |_, window, _| {
                (window.scale_factor(), logical_size(window.viewport_size()))
            })
            .map_err(|error| UiError::new(format!("读取窗口信息失败: {error:#}")))?;
        let mut rendered = Vec::with_capacity(cases.len());
        for case in cases {
            let IconProbeCaseRaw {
                name,
                theme,
                ui_scale,
                background,
                items,
            } = case;
            let backdrop = resolve(theme.snapshot(), background);
            let resolved_items: Vec<ProbeItem> = items
                .into_iter()
                .map(|item| ProbeItem {
                    icon: item.icon,
                    color: resolve(theme.snapshot(), item.tone),
                    origin: item.origin,
                    size_dp: item.size.dp(&theme),
                })
                .collect();
            let state = ProbeState {
                background: backdrop,
                ui_scale,
                items: resolved_items,
            };
            let started_at = Instant::now();
            window
                .update(cx, |root, window, cx| root.set_case(state, window, cx))
                .map_err(|error| UiError::new(format!("更新图标探针状态失败: {error:#}")))?;
            let _switch_ms = wait_next_frame(cx, any, started_at).await?;
            let image: image::RgbaImage = window
                .update(cx, |_, window, _| {
                    let image = window.render_to_image().map_err(|error| {
                        UiError::new(format!("render_to_image 失败: {error:#}"))
                    })?;
                    Ok::<_, UiError>(image)
                })
                .map_err(|error| UiError::new(format!("读回图标探针截图失败: {error:#}")))?
                .map_err(|error| UiError::new(format!("读回图标探针截图失败: {error}")))?;
            rendered.push(IconProbeRenderedRaw {
                name,
                ui_scale,
                image,
            });
        }
        Ok(IconProbeSessionRaw {
            system_scale,
            viewport_logical,
            cases: rendered,
        })
    }
}

#[cfg(feature = "test-support")]
pub(crate) use probe::{IconProbeCaseRaw, IconProbeItemRaw, run_icon_probe_session};
