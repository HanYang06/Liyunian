//! 测试会话驱动（仅 `test-support` 特性）：真实窗口、逐帧等待、截图读回、输入事件派发与持续刷新。
//!
//! 这里的函数都是 crate 私有的“原语”；公开的测试 API 在 [`crate::testing`] 里，包成平台无关类型。
//! 事件派发一律走 `AnyWindowHandle::update`（只借窗口、不借根视图租约），避免 M3 擂台里
//! 遇到的 `dispatch_keystroke` 同步 `draw()` 重入 panic。

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, KeyBinding, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, QuitMode, ScrollDelta,
    ScrollEvent, Window, WindowHandle, point, px,
};
use gpui_platform::application;

use crate::UiError;
use crate::box_model::{Box as GelvBox, LaidOutBox};
use crate::box_model::{Constraints, LeafMeasure, MeasureResult};
use crate::contract::{TextNode, TextScene};
use crate::geometry::Size as GeometrySize;
use crate::metrics::UiScale;
use crate::testing::{InputScript, InputStep};
use crate::theme::Theme;
use crate::tokens;
use crate::typography::{FontCatalog, Text, TextLayout, TextMeasure};

use super::app::{ProbeKey, RootState, UiRoot, logical_size, window_options};
use super::fonts::register_packaged_fonts;
use super::text::{RecordedShaper, ShapeTrace, ShapedTextInfo};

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
async fn wait_next_frame(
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
fn describe_step(step: &InputStep) -> String {
    match step {
        InputStep::Key(key) => format!("key:{key}"),
        InputStep::Click { x, y } => format!("click@{x:.1},{y:.1}"),
        InputStep::Scroll { x, y, dy } => format!("scroll@{x:.1},{y:.1}:{dy:.1}"),
    }
}

/// 派发一步输入事件（键盘走 `dispatch_keystroke`，指针与滚轮走 `dispatch_event`）。
fn dispatch_step(
    cx: &mut AsyncApp,
    any: AnyWindowHandle,
    step: &InputStep,
    app_scale: f32,
) -> Result<bool, UiError> {
    match step {
        InputStep::Key(key) => {
            let keystroke = Keystroke::parse(key)
                .map_err(|error| UiError::new(format!("按键语法无效 `{key}`: {error}")))?;
            any.update(cx, |_, window, cx| window.dispatch_keystroke(keystroke, cx))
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
    }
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
