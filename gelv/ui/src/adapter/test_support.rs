//! 测试会话驱动（仅 `test-support` 特性）：真实窗口、逐帧等待、截图读回、输入事件派发与持续刷新。
//!
//! 这里的函数都是 crate 私有的“原语”；公开的测试 API 在 [`crate::testing`] 里，包成平台无关类型。
//! 事件派发一律走 `AnyWindowHandle::update`（只借窗口、不借根视图租约），避免 M3 擂台里
//! 遇到的 `dispatch_keystroke` 同步 `draw()` 重入 panic。

#![allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, KeyBinding, KeyUpEvent, Keystroke, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, QuitMode,
    ScrollDelta, ScrollEvent, Window, WindowHandle, point, px,
};
use gpui_platform::application;

use crate::UiError;
use crate::box_model::{Box as GelvBox, LaidOutBox};
use crate::box_model::{Constraints, LeafMeasure, MeasureResult};
use crate::contract::{TextNode, TextScene};
use crate::element::Element;
use crate::geometry::Size as GeometrySize;
use crate::metrics::UiScale;
use crate::motion::ReducedMotion;
use crate::runtime::{MessageSender, RuntimeCore, ViewHostParts};
use crate::testing::{InputScript, InputStep};
use crate::theme::Theme;
use crate::time::{Clock, ManualClock};
use crate::tokens;
use crate::typography::{FontCatalog, Text, TextLayout, TextMeasure};

use super::app::{ProbeKey, RootState, UiRoot, logical_size, window_options};
use super::fonts::register_packaged_fonts;
use super::text::{RecordedShaper, ShapeTrace, ShapedTextInfo};
use super::view::ViewRoot;

/// 一次截图/几何渲染的输入：主题、有效 UiScale、Box 场景、可选文本节点与可选公开 Text 场景。
pub(crate) struct RenderCaseRaw {
    pub(crate) theme: Theme,
    pub(crate) ui_scale: UiScale,
    pub(crate) scene: GelvBox,
    pub(crate) text: Option<TextNode>,
    pub(crate) text_scene: Option<TextScene>,
}

/// 一个用例的读回结果：图像、排布后的几何、文本测量信息、公开 Text 场景读回、耗时。
pub(crate) struct RenderedCaseRaw {
    pub(crate) theme: Theme,
    pub(crate) ui_scale: UiScale,
    pub(crate) image: image::RgbaImage,
    pub(crate) layout: LaidOutBox,
    pub(crate) text: Option<ShapedTextInfo>,
    pub(crate) typography: Option<Vec<super::text::RenderedTextItem>>,
    pub(crate) switch_ms: f64,
}

/// 一次渲染会话的原始结果。
pub(crate) struct RenderSessionRaw {
    pub(crate) system_scale: f32,
    pub(crate) viewport_logical: GeometrySize,
    pub(crate) first_frame_ms: f64,
    pub(crate) cases: Vec<RenderedCaseRaw>,
}

/// 输入脚本一步的结果。
pub(crate) struct StepRaw {
    pub(crate) description: String,
    pub(crate) latency_ms: f64,
    pub(crate) handled: bool,
    pub(crate) events_added: usize,
}

/// 输入探针会话的原始结果。
pub(crate) struct InputSessionRaw {
    pub(crate) first_frame_ms: f64,
    pub(crate) system_scale: f32,
    pub(crate) viewport_logical: GeometrySize,
    pub(crate) events: Vec<String>,
    pub(crate) steps: Vec<StepRaw>,
    pub(crate) frame_intervals_ms: Vec<f64>,
}

/// 性能驻留会话的原始结果。
pub(crate) struct HoldRaw {
    pub(crate) first_frame_ms: f64,
    pub(crate) frames: u64,
    pub(crate) system_scale: f32,
    pub(crate) viewport_logical: GeometrySize,
}

/// 等待下一帧回调，返回从 `since` 到回调时刻的毫秒数。
///
/// 帧推进用 1ms 执行器轮询让出事件循环（真实窗口需要平台循环出帧）；这不是用固定 sleep
/// 推进格律时间——状态与动效时间只走可注入的 `Clock`。
pub(crate) async fn wait_next_frame(
    cx: &mut AsyncApp,
    any: AnyWindowHandle,
    since: Instant,
) -> Result<f64, UiError> {
    let fired = Rc::new(Cell::new(false));
    let at = Rc::new(Cell::new(0.0_f64));
    let fired_in = Rc::clone(&fired);
    let at_in = Rc::clone(&at);
    any.update(cx, |_, window, _| {
        window.on_next_frame(move |_, _| {
            at_in.set(since.elapsed().as_secs_f64() * 1000.0);
            fired_in.set(true);
        });
        window.refresh();
    })
    .map_err(|error| UiError::new(format!("注册帧回调失败: {error:#}")))?;
    for tick in 0..8000_u32 {
        if fired.get() {
            return Ok(at.get());
        }
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
        if tick % 8 == 0 {
            cx.update(gpui::App::refresh_windows);
        }
    }
    Err(UiError::new("等待下一帧超时（约 8 秒）"))
}

/// 连续刷新：每帧回调里再挂一帧并 `refresh`，直到截止时间；帧数写入 `frames`。
fn chain_refresh(window: &mut Window, frames: Rc<Cell<u64>>, deadline: Instant) {
    window.on_next_frame(move |window, _| {
        frames.set(frames.get() + 1);
        if Instant::now() < deadline {
            chain_refresh(window, frames.clone(), deadline);
            window.refresh();
        }
    });
}

/// 帧节拍采集：每帧回调记录时间并再挂一帧（最多 `target` 帧）。
fn record_frame_cadence(
    window: &mut Window,
    marks: Rc<RefCell<Vec<f64>>>,
    start: Instant,
    target: usize,
) {
    window.on_next_frame(move |window, _| {
        let reached = {
            let mut marks = marks.borrow_mut();
            marks.push(start.elapsed().as_secs_f64() * 1000.0);
            marks.len()
        };
        if reached < target {
            record_frame_cadence(window, marks.clone(), start, target);
            window.refresh();
        }
    });
}

/// 跑一个渲染会话：一个真实窗口，按顺序切换主题 / UiScale / 场景并读回图像与几何。
pub(crate) fn run_render_session(cases: Vec<RenderCaseRaw>) -> Result<RenderSessionRaw, UiError> {
    let started = Instant::now();
    let outcome: Rc<RefCell<Option<Result<RenderSessionRaw, UiError>>>> =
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
            let options = window_options(cx, "格律 — 测试窗口");
            let opening = cx.open_window(options, move |window, cx| {
                super::app::place_silent_window(window);
                cx.new(|cx| UiRoot::new(None, window, cx))
            });
            let outcome_task = Rc::clone(&outcome);
            cx.spawn(async move |cx| {
                let result = render_session_async(opening, started, cases, cx).await;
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

/// 渲染会话的异步主体。
async fn render_session_async<F>(
    opening: F,
    started: Instant,
    cases: Vec<RenderCaseRaw>,
    cx: &mut AsyncApp,
) -> Result<RenderSessionRaw, UiError>
where
    F: Future<Output = Result<WindowHandle<UiRoot>, anyhow::Error>>,
{
    let window = opening
        .await
        .map_err(|error| UiError::new(format!("打开窗口失败: {error:#}")))?;
    let any = AnyWindowHandle::from(window);
    let first_frame_ms = wait_next_frame(cx, any, started).await?;
    let (system_scale, viewport_logical) = window
        .update(cx, |_, window, _| {
            (window.scale_factor(), logical_size(window.viewport_size()))
        })
        .map_err(|error| UiError::new(format!("读取窗口信息失败: {error:#}")))?;
    let mut rendered = Vec::with_capacity(cases.len());
    for case in cases {
        let RenderCaseRaw {
            theme,
            ui_scale,
            scene,
            text,
            text_scene,
        } = case;
        let started_at = Instant::now();
        let updated = window
            .update(cx, |root, window, cx| {
                root.set_state(theme.clone(), ui_scale, scene, window, cx);
                root.set_text_state(text, window, cx)?;
                root.set_text_scene(text_scene, window, cx)
            })
            .map_err(|error| UiError::new(format!("更新根视图状态失败: {error:#}")))?;
        updated?;
        let switch_ms = wait_next_frame(cx, any, started_at).await?;
        let captured = window
            .update(cx, |root, window, _| {
                let image = window
                    .render_to_image()
                    .map_err(|error| UiError::new(format!("render_to_image 失败: {error:#}")))?;
                let (layout, theme, ui_scale) = root
                    .capture_info()
                    .ok_or_else(|| UiError::new("窗口尚未渲染任何画面"))?;
                let text = root.capture_text_info()?;
                let typography = root.capture_typography_info()?;
                Ok::<_, UiError>((image, layout, theme, ui_scale, text, typography))
            })
            .map_err(|error| UiError::new(format!("读回截图失败: {error:#}")))?;
        let (image, layout, theme, ui_scale, text, typography) = captured?;
        rendered.push(RenderedCaseRaw {
            theme,
            ui_scale,
            image,
            layout,
            text,
            typography,
            switch_ms,
        });
    }
    Ok(RenderSessionRaw {
        system_scale,
        viewport_logical,
        first_frame_ms,
        cases: rendered,
    })
}

/// 一次文本叶测量用例的输入：主题、有效 UiScale、公开 `Text` 与内容区约束。
pub(crate) struct TextLeafCaseRaw {
    pub(crate) theme: Theme,
    pub(crate) ui_scale: UiScale,
    pub(crate) text: Text,
    pub(crate) constraints: Constraints,
}

/// 一个文本叶测量用例的读回：Box 叶测量结果、对应 `TextLayout` 与 GPUI 塑形留痕。
pub(crate) struct TextLeafCaseResultRaw {
    pub(crate) measured: MeasureResult,
    /// 同一个文本叶挂在 `Box::width(hug).height(hug).content(...)` 下、以同一约束测得的盒子结果。
    pub(crate) box_measured: MeasureResult,
    pub(crate) layout: TextLayout,
    pub(crate) shaping: Vec<ShapeTrace>,
}

/// 一次文本叶测量会话的原始结果。
pub(crate) struct TextLeafSessionRaw {
    pub(crate) system_scale: f32,
    pub(crate) cases: Vec<TextLeafCaseResultRaw>,
}

/// 跑一次文本叶测量会话：真实窗口里的 GPUI 塑形先记录为纯值快照，再由公开 `TextMeasure`
/// （`LeafMeasure`）在无窗口的纯测量路径里复现同一组度量，验证 `Shaper` 与 `TextMeasure`/排版
/// 核心的一致性。
pub(crate) fn run_text_leaf_session(
    cases: Vec<TextLeafCaseRaw>,
) -> Result<TextLeafSessionRaw, UiError> {
    let started = Instant::now();
    let outcome: Rc<RefCell<Option<Result<TextLeafSessionRaw, UiError>>>> =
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
            let options = window_options(cx, "格律 — 文本叶测量");
            let opening = cx.open_window(options, move |window, cx| {
                super::app::place_silent_window(window);
                cx.new(|cx| UiRoot::new(None, window, cx))
            });
            let outcome_task = Rc::clone(&outcome);
            cx.spawn(async move |cx| {
                let result = text_leaf_session_async(opening, started, cases, cx).await;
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

async fn text_leaf_session_async<F>(
    opening: F,
    started: Instant,
    cases: Vec<TextLeafCaseRaw>,
    cx: &mut AsyncApp,
) -> Result<TextLeafSessionRaw, UiError>
where
    F: Future<Output = Result<WindowHandle<UiRoot>, anyhow::Error>>,
{
    let window = opening
        .await
        .map_err(|error| UiError::new(format!("打开窗口失败: {error:#}")))?;
    let any = AnyWindowHandle::from(window);
    let _ = wait_next_frame(cx, any, started).await?;
    let catalog = Arc::new(
        FontCatalog::from_bundled_dir(super::fonts::packaged_fonts_dir())
            .map_err(|error| UiError::new(format!("构建排版字体目录失败: {error}")))?,
    );
    let system_scale = window
        .update(cx, |_, window, _| window.scale_factor())
        .map_err(|error| UiError::new(format!("读取窗口缩放失败: {error:#}")))?;
    let mut results = Vec::with_capacity(cases.len());
    for case in cases {
        let catalog_for_case = Arc::clone(&catalog);
        let result = window
            .update(
                cx,
                |_, window, _| -> Result<TextLeafCaseResultRaw, UiError> {
                    let app_scale =
                        f64::from(case.ui_scale.effective()) / f64::from(window.scale_factor());
                    let bound = case
                        .constraints
                        .max_width
                        .min(case.constraints.available_width);
                    let wrap_width = bound.is_finite().then(|| bound.max(0.0));
                    let trace: Rc<RefCell<Vec<ShapeTrace>>> = Rc::new(RefCell::new(Vec::new()));
                    let mut shaper = super::text::TextShaper::from_window_recording(
                        window,
                        app_scale,
                        Rc::clone(&trace),
                    );
                    // 记录：用与 TextMeasure 相同的换行宽度跑一次排版，捕捉全部簇/空串/省略号请求。
                    case.text
                        .layout(
                            &mut shaper,
                            catalog_for_case.as_ref(),
                            &case.theme,
                            wrap_width,
                        )
                        .map_err(|error| UiError::new(format!("文本叶测量预排版失败: {error}")))?;
                    let recorded = RecordedShaper::from_trace(&trace.borrow());
                    let measure = TextMeasure::new(
                        case.text.clone(),
                        Arc::clone(&catalog_for_case),
                        case.theme.clone(),
                        Arc::new(recorded),
                    );
                    let layout = measure
                        .layout_for(case.constraints)
                        .map_err(|error| UiError::new(format!("文本叶测量失败: {error}")))?;
                    let measured = LeafMeasure::measure(&measure, case.constraints);
                    let shaper_for_box: Arc<dyn crate::typography::MeasureShaper> =
                        Arc::new(RecordedShaper::from_trace(&trace.borrow()));
                    let box_content = TextMeasure::new(
                        case.text.clone(),
                        Arc::clone(&catalog_for_case),
                        case.theme.clone(),
                        shaper_for_box,
                    );
                    let boxed = GelvBox::new()
                        .width(crate::box_model::SizeRule::hug())
                        .height(crate::box_model::SizeRule::hug())
                        .content(Arc::new(box_content));
                    let box_measured = boxed.measure(&case.theme, case.constraints);
                    Ok(TextLeafCaseResultRaw {
                        measured,
                        box_measured,
                        layout,
                        shaping: trace.borrow().clone(),
                    })
                },
            )
            .map_err(|error| UiError::new(format!("文本叶测量窗口更新失败: {error:#}")))??;
        results.push(result);
    }
    Ok(TextLeafSessionRaw {
        system_scale,
        cases: results,
    })
}

/// 跑一次输入探针会话：派发脚本里的按键 / 指针 / 滚轮步骤并采集事件日志、延迟与帧节拍。
pub(crate) fn run_input_session(
    theme: Theme,
    ui_scale: UiScale,
    script: &InputScript,
) -> Result<InputSessionRaw, UiError> {
    let started = Instant::now();
    let steps: Vec<InputStep> = script.steps().to_vec();
    let probe_log: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let outcome: Rc<RefCell<Option<Result<InputSessionRaw, UiError>>>> =
        Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    let probe_in_run = Rc::clone(&probe_log);
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            if let Err(error) = register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            cx.bind_keys([KeyBinding::new("a", ProbeKey, Some("GelvUiProbe"))]);
            let probe_for_window = Rc::clone(&probe_in_run);
            let theme_for_window = theme.clone();
            let options = window_options(cx, "格律 — 输入探针");
            let opening = cx.open_window(options, move |window, cx| {
                super::app::place_silent_window(window);
                cx.new(|cx| {
                    UiRoot::new_with_probe(
                        Some(RootState {
                            theme: theme_for_window,
                            ui_scale,
                            scene: GelvBox::new().background(tokens::BG_CANVAS),
                        }),
                        probe_for_window,
                        window,
                        cx,
                    )
                })
            });
            let outcome_task = Rc::clone(&outcome);
            cx.spawn(async move |cx| {
                let result =
                    input_session_async(opening, probe_in_run, started, steps, ui_scale, cx).await;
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

/// 输入会话的异步主体。
async fn input_session_async<F>(
    opening: F,
    probe_log: Rc<RefCell<Vec<String>>>,
    started: Instant,
    steps: Vec<InputStep>,
    ui_scale: UiScale,
    cx: &mut AsyncApp,
) -> Result<InputSessionRaw, UiError>
where
    F: Future<Output = Result<WindowHandle<UiRoot>, anyhow::Error>>,
{
    let window = opening
        .await
        .map_err(|error| UiError::new(format!("打开窗口失败: {error:#}")))?;
    let any = AnyWindowHandle::from(window);
    let first_frame_ms = wait_next_frame(cx, any, started).await?;
    let (system_scale, viewport_logical) = window
        .update(cx, |_, window, _| {
            (window.scale_factor(), logical_size(window.viewport_size()))
        })
        .map_err(|error| UiError::new(format!("读取窗口信息失败: {error:#}")))?;
    let focus = window
        .update(cx, |root, _, _| root.focus_handle_clone())
        .map_err(|error| UiError::new(format!("读取焦点句柄失败: {error:#}")))?;
    window
        .update(cx, |_, window, cx| window.focus(&focus, cx))
        .map_err(|error| UiError::new(format!("聚焦根视图失败: {error:#}")))?;
    let app_scale = ui_scale.app_scale(system_scale);
    let mut reports = Vec::with_capacity(steps.len());
    for step in steps {
        let description = describe_step(&step);
        let before = probe_log.borrow().len();
        let step_start = Instant::now();
        let fired = Rc::new(Cell::new(false));
        let at = Rc::new(Cell::new(-1.0_f64));
        let fired_in = Rc::clone(&fired);
        let at_in = Rc::clone(&at);
        any.update(cx, |_, window, _| {
            window.on_next_frame(move |_, _| {
                at_in.set(step_start.elapsed().as_secs_f64() * 1000.0);
                fired_in.set(true);
            });
        })
        .map_err(|error| UiError::new(format!("注册帧回调失败: {error:#}")))?;
        let handled_hint = dispatch_step(cx, any, &step, app_scale)?;
        for tick in 0..8000_u32 {
            if fired.get() {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(1))
                .await;
            if tick % 8 == 0 {
                cx.update(gpui::App::refresh_windows);
            }
        }
        if !fired.get() {
            return Err(UiError::new(format!("等待 {description} 的下一帧超时")));
        }
        let events_added = probe_log.borrow().len() - before;
        reports.push(StepRaw {
            description,
            latency_ms: at.get(),
            handled: handled_hint || events_added > 0,
            events_added,
        });
    }
    // 连续刷新 48 帧测帧节拍（真实窗口绘制节奏）。
    let marks: Rc<RefCell<Vec<f64>>> = Rc::new(RefCell::new(Vec::new()));
    let cadence_start = Instant::now();
    any.update(cx, |_, window, _| {
        record_frame_cadence(window, marks.clone(), cadence_start, 48);
        window.refresh();
    })
    .map_err(|error| UiError::new(format!("启动帧节拍采集失败: {error:#}")))?;
    for tick in 0..12000_u32 {
        if marks.borrow().len() >= 48 {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
        if tick % 8 == 0 {
            cx.update(gpui::App::refresh_windows);
        }
    }
    let frame_intervals_ms: Vec<f64> = {
        let marks = marks.borrow();
        marks.windows(2).map(|pair| pair[1] - pair[0]).collect()
    };
    let events = probe_log.borrow().clone();
    Ok(InputSessionRaw {
        first_frame_ms,
        system_scale,
        viewport_logical,
        events,
        steps: reports,
        frame_intervals_ms,
    })
}

/// 步骤的可读描述（报告用）。
pub(crate) fn describe_step(step: &InputStep) -> String {
    match step {
        InputStep::Key(key) => format!("key:{key}"),
        InputStep::Click { x, y } => format!("click@{x:.1},{y:.1}"),
        InputStep::Scroll { x, y, dy } => format!("scroll@{x:.1},{y:.1}:{dy:.1}"),
        InputStep::MoveTo { x, y } => format!("move_to@{x:.1},{y:.1}"),
        InputStep::Hover { x, y } => format!("hover@{x:.1},{y:.1}"),
        InputStep::PointerDown { x, y } => format!("pointer_down@{x:.1},{y:.1}"),
        InputStep::PointerUp { x, y } => format!("pointer_up@{x:.1},{y:.1}"),
        InputStep::ImeSetComposition(text) => format!("ime_set_composition:{text}"),
        InputStep::ImeCommit(text) => format!("ime_commit:{text}"),
        InputStep::ImeCancel => "ime_cancel".to_string(),
    }
}

/// 派发一步输入事件（键盘走 `dispatch_keystroke` 再补同一击键的 `KeyUp`，指针与滚轮走 `dispatch_event`）。
pub(crate) fn dispatch_step(
    cx: &mut AsyncApp,
    any: AnyWindowHandle,
    step: &InputStep,
    app_scale: f32,
) -> Result<bool, UiError> {
    match step {
        InputStep::Key(key) => {
            let keystroke = Keystroke::parse(key)
                .map_err(|error| UiError::new(format!("按键语法无效 `{key}`: {error}")))?;
            any.update(cx, |_, window, cx| {
                let handled = window.dispatch_keystroke(keystroke.clone(), cx);
                // GPUI 的 `dispatch_keystroke` 只派发 KeyDown；真实平台按键还有 KeyUp。运行时契约规定
                // Button/ComboBox/ListBoxOption 的 Space 是按下挂起、释放激活，所以同一步里补发同一击键的
                // KeyUp，走 `ViewRoot::on_key_up` 的释放阶段（与真实键盘一致；非 Space 的释放无副作用）。
                let _ = window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
                handled
            })
            .map_err(|error| UiError::new(format!("派发按键失败: {error:#}")))
        }
        InputStep::Click { x, y } => {
            let position = point(px(*x as f32 * app_scale), px(*y as f32 * app_scale));
            any.update(cx, |_, window, cx| {
                let _ = window.dispatch_event(
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position,
                        pressed_button: None,
                        modifiers: Modifiers::default(),
                    }),
                    cx,
                );
                let _ = window.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                let _ = window.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                    }),
                    cx,
                );
                window.refresh();
                true
            })
            .map_err(|error| UiError::new(format!("派发点击失败: {error:#}")))
        }
        InputStep::Scroll { x, y, dy } => {
            let position = point(px(*x as f32 * app_scale), px(*y as f32 * app_scale));
            any.update(cx, |_, window, cx| {
                let _ = window.dispatch_event(
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position,
                        pressed_button: None,
                        modifiers: Modifiers::default(),
                    }),
                    cx,
                );
                let _ = window.dispatch_event(
                    PlatformInput::Scroll(ScrollEvent {
                        position,
                        delta: ScrollDelta::Pixels(point(px(0.0), px(*dy as f32 * app_scale))),
                        ..Default::default()
                    }),
                    cx,
                );
                window.refresh();
                true
            })
            .map_err(|error| UiError::new(format!("派发滚轮失败: {error:#}")))
        }
        InputStep::MoveTo { x, y } | InputStep::Hover { x, y } => {
            let position = point(px(*x as f32 * app_scale), px(*y as f32 * app_scale));
            any.update(cx, |_, window, cx| {
                let _ = window.dispatch_event(
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position,
                        pressed_button: None,
                        modifiers: Modifiers::default(),
                    }),
                    cx,
                );
                window.refresh();
                true
            })
            .map_err(|error| UiError::new(format!("派发指针移动失败: {error:#}")))
        }
        InputStep::PointerDown { x, y } => {
            let position = point(px(*x as f32 * app_scale), px(*y as f32 * app_scale));
            any.update(cx, |_, window, cx| {
                let _ = window.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                window.refresh();
                true
            })
            .map_err(|error| UiError::new(format!("派发指针按下失败: {error:#}")))
        }
        InputStep::PointerUp { x, y } => {
            let position = point(px(*x as f32 * app_scale), px(*y as f32 * app_scale));
            any.update(cx, |_, window, cx| {
                let _ = window.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                    }),
                    cx,
                );
                window.refresh();
                true
            })
            .map_err(|error| UiError::new(format!("派发指针释放失败: {error:#}")))
        }
        InputStep::ImeSetComposition(_) | InputStep::ImeCommit(_) | InputStep::ImeCancel => {
            // IME 步骤是纯输入表示：输入脚本不模拟平台 IME 组合事件（真实 IME 经 ViewRoot 的
            // EntityInputHandler/WM_CHAR 路径），保留真实帧刷新以维持脚本节拍，但不假装已消费。
            any.update(cx, |_, window, _| {
                window.refresh();
                false
            })
            .map_err(|error| UiError::new(format!("IME no-op 步骤刷新失败: {error:#}")))
        }
    }
}

// ===== 视图宿主（`ViewHost`）测试会话：真实窗口 + 脚本化消息/输入/时钟/截图 =====

/// 视图宿主测试脚本的一步（原始层，平台无关）。
pub(crate) enum ViewScriptStepRaw<M> {
    /// 在 UI 线程直接经 `MessageSender::send` 投递一条消息。
    Send(M),
    /// 在后台线程经 `MessageSender::send` 投递一条消息（验证跨线程唤醒与队列）。
    SendFromThread(M),
    /// 派发一个按键（`Keystroke::parse` 语法，走真实输入分发路径）。
    Key(&'static str),
    /// 在 dp 坐标左键点击（移动→按下→释放）。
    Click { x: f64, y: f64 },
    /// 在 dp 坐标滚动（负值向上）。
    Scroll { x: f64, y: f64, dy: f64 },
    /// 推进注入的 `ManualClock`（不真实等待；不强制刷新帧）。
    AdvanceClock(Duration),
    /// 等待宿主空闲（队列清空且帧计数稳定）。
    WaitIdle,
    /// 读回当前帧图像。
    Capture(String),
    /// 取出状态并移除窗口（模拟用户关闭窗口，作为最后一步）。
    CloseWindow,
}

/// 视图宿主测试会话的一次截图读回。
pub(crate) struct ViewCaptureRaw {
    pub(crate) name: String,
    pub(crate) image: image::RgbaImage,
}

/// 视图宿主测试脚本一步的报告。
pub(crate) struct ViewStepReportRaw {
    pub(crate) description: String,
    pub(crate) frames_before: u64,
    pub(crate) frames_after: u64,
    pub(crate) handled: bool,
}

/// 一次视图宿主测试会话的原始结果。
pub(crate) struct ViewRunReportRaw<S> {
    pub(crate) state: Option<S>,
    pub(crate) system_scale: f32,
    pub(crate) viewport_logical: GeometrySize,
    pub(crate) first_frame_ms: f64,
    pub(crate) frames: u64,
    pub(crate) captures: Vec<ViewCaptureRaw>,
    pub(crate) steps: Vec<ViewStepReportRaw>,
}

/// 跑一次视图宿主真实窗口会话（轻量驱动）：与 `ViewHost::run` 共用 `RuntimeCore`、`ViewRoot`
/// 与消息唤醒泵，但由测试驱动脚本（发消息、真实输入、推进时钟、截图、关闭窗口）。一个测试二进制
/// 只能调用一次（`application().run` 不重入）。
pub(crate) fn run_view_script<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: Box<dyn Fn(&S) -> Element<M>>,
    update: Box<dyn FnMut(&mut S, M, &MessageSender<M>)>,
    steps: Vec<ViewScriptStepRaw<M>>,
) -> Result<ViewRunReportRaw<S>, UiError> {
    let started = Instant::now();
    let outcome: Rc<RefCell<Option<Result<ViewRunReportRaw<S>, UiError>>>> =
        Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    let runtime_error: Rc<RefCell<Option<Result<(), UiError>>>> = Rc::new(RefCell::new(None));
    let runtime_error_in_run = Rc::clone(&runtime_error);
    let sender = MessageSender::<M>::new();
    let sender_for_close = sender.clone();
    let frames = Rc::new(Cell::new(0u64));
    let frames_in_run = Rc::clone(&frames);
    let clock_for_task = Arc::clone(&clock);
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            let runtime_error = Rc::clone(&runtime_error_in_run);
            if let Err(error) = register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            let sender_in_run = sender.clone();
            let (wake_tx, mut wake_rx) = futures::channel::mpsc::unbounded::<()>();
            sender_in_run.install_wake(Arc::new(move || {
                let _ = wake_tx.unbounded_send(());
            }));
            cx.spawn(async move |cx: &mut AsyncApp| {
                while wake_rx.recv().await.is_ok() {
                    cx.update(gpui::App::refresh_windows);
                }
            })
            .detach();
            let initial = view(&state);
            if let Err(error) = initial
                .validate()
                .and_then(|()| crate::runtime::check_mountable(&initial))
            {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            let core_slot: Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>> =
                Rc::new(RefCell::new(None));
            let core_in_open = Rc::clone(&core_slot);
            let clock_in_open = Arc::clone(&clock);
            let clock_dyn: Arc<dyn Clock + Send + Sync> = clock;
            let parts = ViewHostParts {
                theme: theme.clone(),
                state,
                view,
                update,
                app_scale: 1.0,
                reduced_motion,
                clock: clock_dyn,
                initial,
                sender: sender_in_run.clone(),
            };
            let theme_for_window = theme.clone();
            let frames_in_open = Rc::clone(&frames_in_run);
            let runtime_error_in_open = Rc::clone(&runtime_error);
            let options = window_options(cx, "格律 — 运行时测试窗口");
            let opening = cx.open_window(options, move |window, cx| {
                super::app::place_silent_window(window);
                let clock_dyn: Arc<dyn Clock + Send + Sync> = clock_in_open;
                let core = Rc::new(RefCell::new(RuntimeCore::new(parts)));
                *core_in_open.borrow_mut() = Some(Rc::clone(&core));
                let theme_for_window = theme_for_window.clone();
                cx.new(|cx| {
                    ViewRoot::new(
                        core,
                        theme_for_window,
                        ui_scale,
                        clock_dyn,
                        Rc::clone(&runtime_error_in_open),
                        Rc::clone(&frames_in_open),
                        window,
                        cx,
                    )
                })
            });
            let outcome_for_task = Rc::clone(&outcome);
            let runtime_error_for_task = Rc::clone(&runtime_error);
            let sender_for_task = sender_in_run.clone();
            let frames_for_task = Rc::clone(&frames_in_run);
            cx.spawn(async move |cx: &mut AsyncApp| {
                let result = view_script_async(
                    opening,
                    started,
                    ui_scale,
                    steps,
                    sender_for_task,
                    clock_for_task,
                    core_slot,
                    frames_for_task,
                    runtime_error_for_task,
                    cx,
                )
                .await;
                *outcome_for_task.borrow_mut() = Some(result);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    sender_for_close.close();
    if let Some(result) = outcome.borrow_mut().take() {
        return result;
    }
    if let Some(Err(error)) = runtime_error.borrow_mut().take() {
        return Err(error);
    }
    Err(UiError::new("事件循环退出但没有产出视图运行结果"))
}

/// 视图宿主测试脚本的异步主体：打开窗口后逐步执行脚本并读回结果。
#[allow(clippy::too_many_arguments)]
async fn view_script_async<S: 'static, M: Clone + Send + 'static>(
    opening: impl Future<Output = Result<WindowHandle<ViewRoot<S, M>>, anyhow::Error>>,
    started: Instant,
    ui_scale: UiScale,
    steps: Vec<ViewScriptStepRaw<M>>,
    sender: MessageSender<M>,
    clock: Arc<ManualClock>,
    _core_slot: Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>>,
    frames: Rc<Cell<u64>>,
    runtime_error: Rc<RefCell<Option<Result<(), UiError>>>>,
    cx: &mut AsyncApp,
) -> Result<ViewRunReportRaw<S>, UiError> {
    let window = opening
        .await
        .map_err(|error| UiError::new(format!("打开窗口失败: {error:#}")))?;
    let any = AnyWindowHandle::from(window);
    let first_frame_ms = wait_next_frame(cx, any, started).await?;
    let (system_scale, viewport_logical) = window
        .update(cx, |_, window, _| {
            (window.scale_factor(), logical_size(window.viewport_size()))
        })
        .map_err(|error| UiError::new(format!("读取窗口信息失败: {error:#}")))?;
    let app_scale = ui_scale.app_scale(system_scale);
    // 先等窗口首帧完全稳定（激活/首帧可能多出一帧），再开始记录脚本的帧计数基线。
    settle_view(cx, &frames, &sender, &runtime_error).await?;
    let mut captures = Vec::new();
    let mut reports = Vec::new();
    let mut state_out: Option<S> = None;
    let mut closed = false;
    for step in steps {
        let frames_before = frames.get();
        let (description, handled) = match step {
            ViewScriptStepRaw::Send(message) => {
                sender.send(message);
                ("send".to_string(), true)
            }
            ViewScriptStepRaw::SendFromThread(message) => {
                let sender = sender.clone();
                std::thread::spawn(move || sender.send(message))
                    .join()
                    .map_err(|_| UiError::new("消息投递线程异常结束"))?;
                ("send_from_thread".to_string(), true)
            }
            ViewScriptStepRaw::Key(key) => {
                let handled = dispatch_step(cx, any, &InputStep::Key(key), app_scale)?;
                (format!("key:{key}"), handled)
            }
            ViewScriptStepRaw::Click { x, y } => {
                let handled = dispatch_step(cx, any, &InputStep::Click { x, y }, app_scale)?;
                (format!("click@{x:.1},{y:.1}"), handled)
            }
            ViewScriptStepRaw::Scroll { x, y, dy } => {
                let handled = dispatch_step(cx, any, &InputStep::Scroll { x, y, dy }, app_scale)?;
                (format!("scroll@{x:.1},{y:.1}:{dy:.1}"), handled)
            }
            ViewScriptStepRaw::AdvanceClock(by) => {
                clock.advance(by);
                (format!("advance_clock:{:?}", by.as_millis()), true)
            }
            ViewScriptStepRaw::WaitIdle => ("wait_idle".to_string(), true),
            ViewScriptStepRaw::Capture(name) => {
                let image = window
                    .update(cx, |_, window, _| {
                        window.render_to_image().map_err(|error| {
                            UiError::new(format!("render_to_image 失败: {error:#}"))
                        })
                    })
                    .map_err(|error| UiError::new(format!("读取画面失败: {error:#}")))??;
                let description = format!("capture:{name}");
                captures.push(ViewCaptureRaw { name, image });
                (description, true)
            }
            ViewScriptStepRaw::CloseWindow => {
                state_out = window
                    .update(cx, |root, _, _| root.take_state())
                    .map_err(|error| UiError::new(format!("取出状态失败: {error:#}")))?;
                window
                    .update(cx, |_, window, _| window.remove_window())
                    .map_err(|error| UiError::new(format!("关闭窗口失败: {error:#}")))?;
                closed = true;
                ("close_window".to_string(), true)
            }
        };
        let settles =
            !matches!(description.as_str(), s if s.starts_with("capture:") || s == "close_window");
        if settles {
            settle_view(cx, &frames, &sender, &runtime_error).await?;
            if let Some(Err(error)) = runtime_error.borrow_mut().take() {
                return Err(error);
            }
        }
        let frames_after = frames.get();
        reports.push(ViewStepReportRaw {
            description,
            frames_before,
            frames_after,
            handled,
        });
        if closed {
            break;
        }
    }
    if !closed {
        state_out = window
            .update(cx, |root, _, _| root.take_state())
            .map_err(|error| UiError::new(format!("取出状态失败: {error:#}")))?;
    }
    if let Some(Err(error)) = runtime_error.borrow_mut().take() {
        return Err(error);
    }
    Ok(ViewRunReportRaw {
        state: state_out,
        system_scale,
        viewport_logical,
        first_frame_ms,
        frames: frames.get(),
        captures,
        steps: reports,
    })
}

/// 等待视图宿主空闲：消息队列为空且帧计数连续 30 个 1ms 轮询不变（约 30ms 稳定窗口）。
/// 不主动 `refresh_windows`：帧只能来自消息唤醒或输入导致的 `notify`，这样空闲 0 帧的断言才可信。
pub(crate) async fn settle_view<M: Clone + Send + 'static>(
    cx: &mut AsyncApp,
    frames: &Rc<Cell<u64>>,
    sender: &MessageSender<M>,
    runtime_error: &Rc<RefCell<Option<Result<(), UiError>>>>,
) -> Result<(), UiError> {
    let mut stable = 0u32;
    let mut last = frames.get();
    for _ in 0..8000_u32 {
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
        if matches!(runtime_error.borrow().as_ref(), Some(Err(_))) {
            return Ok(());
        }
        let current = frames.get();
        if current == last && sender.pending() == 0 {
            stable += 1;
        } else {
            stable = 0;
            last = current;
        }
        if stable >= 30 {
            return Ok(());
        }
    }
    Err(UiError::new("等待视图宿主空闲超时（约 8 秒）"))
}

/// 性能驻留会话：保持窗口运行 `seconds` 秒；`heavy` 时连续刷新重绘。供外部进程采样内存。
pub(crate) fn run_hold_session(
    theme: Theme,
    ui_scale: UiScale,
    scene: GelvBox,
    heavy: bool,
    seconds: u64,
) -> Result<HoldRaw, UiError> {
    let started = Instant::now();
    let outcome: Rc<RefCell<Option<Result<HoldRaw, UiError>>>> = Rc::new(RefCell::new(None));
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
            let options = window_options(cx, "格律 — 性能驻留");
            let opening = cx.open_window(options, move |window, cx| {
                super::app::place_silent_window(window);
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
            let outcome_task = Rc::clone(&outcome);
            cx.spawn(async move |cx| {
                let result = hold_session_async(opening, started, heavy, seconds, cx).await;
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

/// 驻留会话的异步主体。
async fn hold_session_async<F>(
    opening: F,
    started: Instant,
    heavy: bool,
    seconds: u64,
    cx: &mut AsyncApp,
) -> Result<HoldRaw, UiError>
where
    F: Future<Output = Result<WindowHandle<UiRoot>, anyhow::Error>>,
{
    let window = opening
        .await
        .map_err(|error| UiError::new(format!("打开窗口失败: {error:#}")))?;
    let any = AnyWindowHandle::from(window);
    let first_frame_ms = wait_next_frame(cx, any, started).await?;
    let (system_scale, viewport_logical) = window
        .update(cx, |_, window, _| {
            (window.scale_factor(), logical_size(window.viewport_size()))
        })
        .map_err(|error| UiError::new(format!("读取窗口信息失败: {error:#}")))?;
    let frames = Rc::new(Cell::new(0_u64));
    if heavy {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        let frames_for_chain = Rc::clone(&frames);
        any.update(cx, |_, window, _| {
            chain_refresh(window, frames_for_chain, deadline);
            window.refresh();
        })
        .map_err(|error| UiError::new(format!("启动持续刷新失败: {error:#}")))?;
    }
    cx.background_executor()
        .timer(Duration::from_secs(seconds))
        .await;
    Ok(HoldRaw {
        first_frame_ms,
        frames: frames.get(),
        system_scale,
        viewport_logical,
    })
}
