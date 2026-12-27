//! 视图性能脚本（仅 `test-support`）：真实窗口 + `ViewRoot` + 真实输入路径，逐步测「派发/投递/推进时钟 →
//! 下一帧回调」延迟、触发的帧数与连续刷新帧间隔，并统计空闲窗口（不主动刷新）期间的帧数；另提供按目标
//! 视口的重排耗时（求值/降层/布局/场景重建，含文本预排版）。供 `examples/perf_baseline.rs` 与 release
//! 性能基线使用；不改变运行时/公开语义。

#![allow(clippy::too_many_arguments, clippy::too_many_lines)]

/// 运行时核心共享句柄（与 `ViewSession` 相同的 `Rc<RefCell<…>>` 结构）。
type CoreHandle<S, M> = Rc<RefCell<RuntimeCore<S, M>>>;
/// 可空的运行时核心槽位（开窗后写入；驱动任务用它判断到期工作）。
type CoreSlot<S, M> = Rc<RefCell<Option<CoreHandle<S, M>>>>;
/// 运行时错误槽：`None` 正常，`Some(Ok(()))` 或 `Some(Err(_))` 为一次致命错误/标记。
type RuntimeErrorSlot = Rc<RefCell<Option<Result<(), UiError>>>>;
/// 性能窗口的产出与首帧回调毫秒数。
type PerfResult = Result<(PerfOutcome, f64), UiError>;
/// 页面视图函数（与运行时 `ViewHostParts` 的字段同型）。
type ViewFn<S, M> = Box<dyn Fn(&S) -> Element<M>>;
/// 页面更新函数（与运行时 `ViewHostParts` 的字段同型）。
type UpdateFn<S, M> = Box<dyn FnMut(&mut S, M, &MessageSender<M>)>;

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::channel::mpsc as futures_mpsc;
use gpui::{AnyWindowHandle, App, AppContext as _, AsyncApp, QuitMode, WindowHandle};
use gpui_platform::application;

use crate::UiError;
use crate::element::Element;
use crate::geometry::Size;
use crate::metrics::UiScale;
use crate::motion::ReducedMotion;
use crate::runtime::{MessageSender, RuntimeCore, ViewHostParts};
use crate::testing::{
    ViewPerfReport, ViewPerfStep, ViewPerfStepReport, ViewReflowCase, ViewReflowReport,
};
use crate::theme::Theme;
use crate::time::{Clock, ManualClock};

use super::app::{logical_size, place_window_offscreen, silent_window_options};
use super::fonts::register_packaged_fonts;
use super::test_support::{describe_step, dispatch_step, settle_view, wait_next_frame};
use super::view::ViewRoot;

/// 本次性能窗口要执行的工作。
enum PerfWork<M> {
    /// 逐步执行视图性能脚本（延迟/帧数/帧间隔/空闲帧）。
    Steps(Vec<ViewPerfStep<M>>),
    /// 逐个目标视口计时重排（大小可变高度列表等）。
    Reflow(Vec<Size>),
}

/// 性能窗口的产出。
enum PerfOutcome {
    Perf(ViewPerfReport),
    Reflow(ViewReflowReport),
}

/// 连续刷新 `count` 帧并在每帧回调记录相对 `start` 的毫秒数（最多 `target` 帧）。
fn record_cadence(
    window: &mut gpui::Window,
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
            record_cadence(window, marks.clone(), start, target);
            window.refresh();
        }
    });
}

/// 打开性能窗口并等首帧稳定后执行 `work`（在 UI 线程）；返回产出与「函数入口 → 首帧回调」毫秒数。
fn run_window<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: ViewFn<S, M>,
    update: UpdateFn<S, M>,
    work: PerfWork<M>,
) -> Result<(PerfOutcome, f64), UiError> {
    let started = Instant::now();
    let outcome: Rc<RefCell<Option<PerfResult>>> = Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    let sender = MessageSender::<M>::new();
    let sender_for_close = sender.clone();
    let frames = Rc::new(Cell::new(0u64));
    let frames_in_run = Rc::clone(&frames);
    // 运行时致命错误槽在 `ViewRoot::fail`/`drive_async` 里写入；`cx.quit()` 可能早于任务写回 outcome，
    // 这里保留一份外部句柄，事件循环退出后优先返回真实运行时错误（而不是笼统的「没有产出结果」）。
    let runtime_error_out: RuntimeErrorSlot = Rc::new(RefCell::new(None));
    let runtime_error_in_run = Rc::clone(&runtime_error_out);
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            if let Err(error) = register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            let sender_in_run = sender.clone();
            let (wake_tx, mut wake_rx) = futures_mpsc::unbounded::<()>();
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
            let clock_dyn: Arc<dyn Clock + Send + Sync> = clock.clone();
            let clock_for_task = clock;
            let clock_for_window = Arc::clone(&clock_dyn);
            let theme_for_window = theme.clone();
            let core_slot: CoreSlot<S, M> = Rc::new(RefCell::new(None));
            let core_slot_in_open = Rc::clone(&core_slot);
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
            let runtime_error = Rc::clone(&runtime_error_in_run);
            let runtime_error_in_open = Rc::clone(&runtime_error);
            let frames_in_open = Rc::clone(&frames_in_run);
            // 性能窗口必须始终静默：离屏（-32000,-32000）、不抢焦点、无任务栏。用无条件离屏助手
            // （不看 `GELV_VISIBLE_WINDOWS` 也不看 `test-support` 特性）避免桌面残留「视图性能窗口」。
            let options = silent_window_options(cx, "格律 — 视图性能窗口");
            let opening = cx.open_window(options, move |window, cx| {
                place_window_offscreen(window);
                let core = Rc::new(RefCell::new(RuntimeCore::new(parts)));
                *core_slot_in_open.borrow_mut() = Some(Rc::clone(&core));
                cx.new(|cx| {
                    ViewRoot::new(
                        core,
                        theme_for_window,
                        ui_scale,
                        clock_for_window,
                        runtime_error_in_open,
                        frames_in_open,
                        window,
                        cx,
                    )
                })
            });
            let outcome_for_task = Rc::clone(&outcome);
            let sender_for_task = sender_in_run;
            let frames_for_task = Rc::clone(&frames_in_run);
            let runtime_error_for_task = Rc::clone(&runtime_error);
            cx.spawn(async move |cx: &mut AsyncApp| {
                let result = drive_async(
                    opening,
                    started,
                    ui_scale,
                    clock_for_task,
                    work,
                    sender_for_task,
                    frames_for_task,
                    runtime_error_for_task,
                    core_slot,
                    cx,
                )
                .await;
                *outcome_for_task.borrow_mut() = Some(result);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    sender_for_close.close();
    match outcome.borrow_mut().take() {
        Some(result) => result,
        None => Err(match runtime_error_out.borrow_mut().take() {
            Some(Err(error)) => error,
            _ => UiError::new("事件循环退出但没有产出视图性能结果"),
        }),
    }
}

/// 性能窗口的异步主体：等首帧稳定，再按 `work` 执行脚本或重排测量。
async fn drive_async<S: 'static, M: Clone + Send + 'static>(
    opening: impl Future<Output = Result<WindowHandle<ViewRoot<S, M>>, anyhow::Error>>,
    started: Instant,
    ui_scale: UiScale,
    clock: Arc<ManualClock>,
    work: PerfWork<M>,
    sender: MessageSender<M>,
    frames: Rc<Cell<u64>>,
    runtime_error: RuntimeErrorSlot,
    core_slot: CoreSlot<S, M>,
    cx: &mut AsyncApp,
) -> Result<(PerfOutcome, f64), UiError> {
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
    settle_view(cx, &frames, &sender, &runtime_error).await?;
    if let Some(Err(error)) = runtime_error.borrow_mut().take() {
        return Err(error);
    }
    let ready_ms = started.elapsed().as_secs_f64() * 1000.0;
    match work {
        PerfWork::Reflow(viewports) => {
            let mut cases = Vec::with_capacity(viewports.len());
            for size in viewports {
                let now = clock.now();
                let layout_ms = window
                    .update(cx, |root, window, _| {
                        root.time_layout_reflow(window, size, now)
                    })
                    .map_err(|error| UiError::new(format!("重排计时失败: {error:#}")))??;
                // 恢复真实窗口视口：强制刷新一帧并等运行时空闲。
                let _ = wait_next_frame(cx, any, Instant::now()).await?;
                settle_view(cx, &frames, &sender, &runtime_error).await?;
                if let Some(Err(error)) = runtime_error.borrow_mut().take() {
                    return Err(error);
                }
                cases.push(ViewReflowCase {
                    viewport: size,
                    layout_ms,
                });
            }
            Ok((
                PerfOutcome::Reflow(ViewReflowReport {
                    first_frame_ms,
                    ready_ms,
                    system_scale,
                    viewport_logical,
                    cases,
                }),
                first_frame_ms,
            ))
        }
        PerfWork::Steps(steps) => {
            let mut reports = Vec::with_capacity(steps.len());
            let mut frame_intervals_ms: Vec<f64> = Vec::new();
            for step in steps {
                let frames_before = frames.get();
                match step {
                    ViewPerfStep::IdleMs(ms) => {
                        // 空闲窗口：不调用 refresh_windows，只让平台事件循环跑真实时间（按墙钟截止，平台定时器粒度不放大等待）；
                        // 帧只能来自消息唤醒/输入/到期工作。
                        let deadline = Instant::now() + Duration::from_millis(ms);
                        while Instant::now() < deadline {
                            cx.background_executor()
                                .timer(Duration::from_millis(1))
                                .await;
                        }
                        let idle_frames = frames.get() - frames_before;
                        reports.push(ViewPerfStepReport {
                            description: format!("idle:{ms}ms"),
                            latency_ms: 0.0,
                            handled: true,
                            frames: u32::try_from(idle_frames).unwrap_or(u32::MAX),
                        });
                    }
                    ViewPerfStep::Frames(count) => {
                        let target = count as usize;
                        let marks: Rc<RefCell<Vec<f64>>> = Rc::new(RefCell::new(Vec::new()));
                        let cadence_start = Instant::now();
                        any.update(cx, |_, window, _| {
                            record_cadence(window, Rc::clone(&marks), cadence_start, target);
                            window.refresh();
                        })
                        .map_err(|error| UiError::new(format!("启动帧间隔采集失败: {error:#}")))?;
                        for tick in 0..12_000_u32 {
                            if marks.borrow().len() >= target {
                                break;
                            }
                            cx.background_executor()
                                .timer(Duration::from_millis(1))
                                .await;
                            if tick % 8 == 0 {
                                cx.update(gpui::App::refresh_windows);
                            }
                        }
                        let marks = marks.borrow().clone();
                        if marks.len() < target {
                            return Err(UiError::new(format!(
                                "帧间隔采集超时（{}/{target} 帧）",
                                marks.len()
                            )));
                        }
                        frame_intervals_ms.extend(marks.windows(2).map(|pair| pair[1] - pair[0]));
                        let span = marks.last().copied().unwrap_or(0.0);
                        settle_view(cx, &frames, &sender, &runtime_error).await?;
                        if let Some(Err(error)) = runtime_error.borrow_mut().take() {
                            return Err(error);
                        }
                        reports.push(ViewPerfStepReport {
                            description: format!("frames:{count}"),
                            latency_ms: span,
                            handled: true,
                            frames: u32::try_from(frames.get() - frames_before).unwrap_or(u32::MAX),
                        });
                    }
                    ViewPerfStep::Input(input) => {
                        let description = describe_step(&input);
                        let step_start = Instant::now();
                        let fired = Rc::new(Cell::new(false));
                        let at = Rc::new(Cell::new(0.0_f64));
                        let fired_in = Rc::clone(&fired);
                        let at_in = Rc::clone(&at);
                        any.update(cx, |_, window, _| {
                            window.on_next_frame(move |_, _| {
                                at_in.set(step_start.elapsed().as_secs_f64() * 1000.0);
                                fired_in.set(true);
                            });
                        })
                        .map_err(|error| UiError::new(format!("注册帧回调失败: {error:#}")))?;
                        let handled = dispatch_step(cx, any, &input, app_scale)?;
                        let ticks = if handled { 8000_u32 } else { 60_u32 };
                        for tick in 0..ticks {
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
                        let triggered = fired.get();
                        let latency_ms = if triggered { at.get() } else { 0.0 };
                        if triggered {
                            settle_view(cx, &frames, &sender, &runtime_error).await?;
                            if let Some(Err(error)) = runtime_error.borrow_mut().take() {
                                return Err(error);
                            }
                        }
                        reports.push(ViewPerfStepReport {
                            description,
                            latency_ms,
                            handled,
                            frames: u32::try_from(frames.get() - frames_before).unwrap_or(u32::MAX),
                        });
                    }
                    ViewPerfStep::Send(message) => {
                        let step_start = Instant::now();
                        let fired = Rc::new(Cell::new(false));
                        let at = Rc::new(Cell::new(0.0_f64));
                        let fired_in = Rc::clone(&fired);
                        let at_in = Rc::clone(&at);
                        any.update(cx, |_, window, _| {
                            window.on_next_frame(move |_, _| {
                                at_in.set(step_start.elapsed().as_secs_f64() * 1000.0);
                                fired_in.set(true);
                            });
                        })
                        .map_err(|error| UiError::new(format!("注册帧回调失败: {error:#}")))?;
                        sender.send(message);
                        let mut at_ms = 0.0;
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
                        if fired.get() {
                            at_ms = at.get();
                            settle_view(cx, &frames, &sender, &runtime_error).await?;
                            if let Some(Err(error)) = runtime_error.borrow_mut().take() {
                                return Err(error);
                            }
                        }
                        reports.push(ViewPerfStepReport {
                            description: "send".to_owned(),
                            latency_ms: at_ms,
                            handled: true,
                            frames: u32::try_from(frames.get() - frames_before).unwrap_or(u32::MAX),
                        });
                    }
                    ViewPerfStep::AdvanceClock(by) => {
                        clock.advance(by);
                        // 到期工作（动画/过渡/计时器）由核心的 `needs_frame`/`next_deadline` 决定是否要帧：
                        // 只有活动期间才 refresh 并等待下一帧；无事可做时不发帧（frames=0, handled=false）。
                        let needs = core_slot.borrow().as_ref().is_some_and(|core| {
                            let borrowed = core.borrow();
                            borrowed.needs_frame() || borrowed.next_deadline(clock.now()).is_some()
                        });
                        if !needs {
                            reports.push(ViewPerfStepReport {
                                description: format!("advance_clock:{}ms", by.as_millis()),
                                latency_ms: 0.0,
                                handled: false,
                                frames: u32::try_from(frames.get() - frames_before)
                                    .unwrap_or(u32::MAX),
                            });
                            continue;
                        }
                        let step_start = Instant::now();
                        let fired = Rc::new(Cell::new(false));
                        let at = Rc::new(Cell::new(0.0_f64));
                        let fired_in = Rc::clone(&fired);
                        let at_in = Rc::clone(&at);
                        any.update(cx, |_, window, _| {
                            window.on_next_frame(move |_, _| {
                                at_in.set(step_start.elapsed().as_secs_f64() * 1000.0);
                                fired_in.set(true);
                            });
                            window.refresh();
                        })
                        .map_err(|error| UiError::new(format!("刷新窗口失败: {error:#}")))?;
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
                        let at_ms = if fired.get() { at.get() } else { 0.0 };
                        if fired.get() {
                            settle_view(cx, &frames, &sender, &runtime_error).await?;
                            if let Some(Err(error)) = runtime_error.borrow_mut().take() {
                                return Err(error);
                            }
                        }
                        reports.push(ViewPerfStepReport {
                            description: format!("advance_clock:{}ms", by.as_millis()),
                            latency_ms: at_ms,
                            handled: true,
                            frames: u32::try_from(frames.get() - frames_before).unwrap_or(u32::MAX),
                        });
                    }
                }
            }
            Ok((
                PerfOutcome::Perf(ViewPerfReport {
                    first_frame_ms,
                    ready_ms,
                    system_scale,
                    viewport_logical,
                    frames: frames.get(),
                    steps: reports,
                    frame_intervals_ms,
                }),
                first_frame_ms,
            ))
        }
    }
}

/// 运行一次视图性能脚本：打开真实窗口并等首帧稳定，然后逐步执行 [`ViewPerfStep`]。
pub(crate) fn run_view_perf<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: ViewFn<S, M>,
    update: UpdateFn<S, M>,
    steps: Vec<ViewPerfStep<M>>,
) -> Result<ViewPerfReport, UiError> {
    match run_window(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        view,
        update,
        PerfWork::Steps(steps),
    )? {
        (PerfOutcome::Perf(report), _) => Ok(report),
        (PerfOutcome::Reflow(_), _) => Err(UiError::new("视图性能窗口产出类型不匹配")),
    }
}

/// 测量目标视口下的重排耗时：打开真实窗口并等首帧稳定，然后逐个视口计时（每个视口后恢复真实窗口渲染）。
pub(crate) fn run_view_reflow<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: ViewFn<S, M>,
    update: UpdateFn<S, M>,
    viewports: Vec<Size>,
) -> Result<ViewReflowReport, UiError> {
    match run_window(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        view,
        update,
        PerfWork::Reflow(viewports),
    )? {
        (PerfOutcome::Reflow(report), _) => Ok(report),
        (PerfOutcome::Perf(_), _) => Err(UiError::new("视图性能窗口产出类型不匹配")),
    }
}
