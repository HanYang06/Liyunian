//! 视图会话（ViewSession）的真实窗口驱动：独立 UI 线程运行 ViewHost 最小闭环运行时，测试线程经通道
//! 多次发脚本/推进时钟/截图并读回状态与几何（仅 test-support）。
//!
//! 复用 RuntimeCore、ViewRoot、MessageSender 唤醒泵与 test_support 的真实输入派发/settle，不修改
//! adapter/view.rs。ViewGeometry 在 capture 时：纯 Box 根用同一 RenderContext 重算 Box 树；Text 根复用
//! render_text_scene 取 TextLayout 尺寸与基线；布局/交互等根读取运行时当前帧的元素几何索引
//! （`RuntimeCore::frame_geometry_clone`：元素身份路径 + 已翻译 laid 路径），不在测试层重新 lowering。
//! 语义快照接点：RuntimeCore 提供语义树读回后填 Some，当前保持 None（不构造假数据）。

#![allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc as futures_mpsc;
use gpui::{AnyWindowHandle, App, AppContext as _, AsyncApp, QuitMode, WindowHandle};
use gpui_platform::application;

use crate::UiError;
use crate::box_model::{LaidOutBox, Overflow};
use crate::contract::{RenderContext, TextScene, TextSceneItem};
use crate::element::Element;
use crate::geometry::{Point, Rect};
use crate::metrics::UiScale;
use crate::motion::ReducedMotion;
use crate::runtime::{GeometryNode, GeometryNodeKind, MessageSender, RuntimeCore, ViewHostParts};
use crate::semantics::{ActionOutcome, ActionRequest};
use crate::testing::{
    CapturedImage, InputScript, ViewCapture, ViewGeometry, ViewNodeGeometry, ViewNodeKind,
    ViewOverlayGeometry, ViewScriptReport, ViewScrollbarGeometry, ViewStepReport,
};
use crate::theme::Theme;
use crate::time::{Clock, ManualClock};
use crate::typography::FontCatalog;

use super::app::{logical_size, render_text_scene, window_options};
use super::fonts::{packaged_fonts_dir, register_packaged_fonts};
use super::test_support::{describe_step, dispatch_step, settle_view, wait_next_frame};
use super::view::ViewRoot;

/// 初始化握手（窗口打开 + 首帧稳定）的等待上限：超时返回可读 `UiError` 并分离卡死的 UI 线程，
/// 避免真实窗口测试在首帧阶段永久挂起（曾发生过：首帧语义作者错误导致 UI 线程不回复，测试进程
/// 挂起超过 60 秒并阻塞整轮 gate）。
const SESSION_READY_TIMEOUT: Duration = Duration::from_secs(60);
/// 单条命令（脚本/推进时钟/捕获/语义动作）等待 UI 线程回复的上限；正常测试最慢一次回复在数秒内。
const SESSION_REPLY_TIMEOUT: Duration = Duration::from_secs(120);
/// 关闭时等待 UI 线程退出的上限；超时后分离线程，不让测试进程被卡死的线程永久拖住。
const SESSION_SHUTDOWN_JOIN_TIMEOUT: Duration = Duration::from_secs(5);

/// ViewSession 发往 UI 线程的命令（不携带页面状态/消息，脚本只含真实输入步骤）。
enum SessionCommand {
    /// 派发一个输入脚本（每步后等待运行时空闲）。
    RunScript(InputScript),
    /// 推进 ManualClock，并在核心有待处理工作/截止时间时刷新一帧。
    AdvanceClock(Duration),
    /// 捕获当前帧图像 + 几何 + 状态快照。
    Capture,
    /// 把一条语义动作请求派发给运行时（与真实窗口 AccessKit 动作同一条命令入口）。
    DispatchAction(ActionRequest),
    /// 关闭窗口并退出 UI 线程。
    Shutdown,
}

/// UI 线程回给测试线程的响应；状态 S 以克隆快照回传（ViewSession 的测试专用 Send 约束）。
/// `Capture` 携带整帧 `ViewCapture`（图像 + 几何 + 语义），是临时跨线程回复中最大的一支；改为 `Box` 会改变
/// 全部发送/接收点的形状，这里仅在测试会话的回复通道上保留直传并显式允许大小差。
#[allow(clippy::large_enum_variant)]
enum SessionReply<S> {
    /// 会话初始化完成（窗口打开、首帧稳定）。
    Ready(Result<(), UiError>),
    /// run_script 结果与该步后的状态快照。
    Script(Result<(ViewScriptReport, S), UiError>),
    /// advance_clock 结果与该步后的状态快照。
    Advance(Result<S, UiError>),
    /// capture 结果与该步后的状态快照。
    Capture(Result<(ViewCapture, S), UiError>),
    /// 语义动作派发结果（Handled/Rejected）与该步后的状态快照。
    Action(Result<(ActionOutcome, S), UiError>),
}

/// 视图会话的原始句柄（crate 私有）：命令发送端、响应接收端、消息发送句柄与 UI 线程。
pub(crate) struct ViewSessionRaw<S: Clone + Send + 'static, M: Clone + Send + 'static> {
    commands: futures_mpsc::UnboundedSender<SessionCommand>,
    responses: Receiver<SessionReply<S>>,
    sender: MessageSender<M>,
    thread: Option<JoinHandle<()>>,
}

impl<S: Clone + Send + 'static, M: Clone + Send + 'static> ViewSessionRaw<S, M> {
    /// 启动独立 UI 线程并等待窗口首帧稳定；失败时等待 UI 线程退出并返回可读错误。
    pub(crate) fn new(
        theme: Theme,
        ui_scale: UiScale,
        reduced_motion: ReducedMotion,
        clock: Arc<ManualClock>,
        state: S,
        view: Box<dyn Fn(&S) -> Element<M> + Send>,
        update: Box<dyn FnMut(&mut S, M, &MessageSender<M>) + Send>,
    ) -> Result<Self, UiError> {
        let (command_tx, command_rx) = futures_mpsc::unbounded::<SessionCommand>();
        let (reply_tx, reply_rx) = mpsc::channel::<SessionReply<S>>();
        let sender = MessageSender::<M>::new();
        let sender_for_ui = sender.clone();
        let started = Instant::now();
        let thread = thread::Builder::new()
            .name("gelv-view-session".to_owned())
            .spawn(move || {
                let reply = reply_tx;
                let reply_for_run = reply.clone();
                application()
                    .with_quit_mode(QuitMode::Explicit)
                    .run(move |cx: &mut App| {
                        let reply = reply_for_run;
                        if let Err(error) = register_packaged_fonts(cx) {
                            let _ = reply.send(SessionReply::Ready(Err(error)));
                            cx.quit();
                            return;
                        }
                        let sender_in_run = sender_for_ui.clone();
                        let (wake_tx, mut wake_rx) = futures_mpsc::unbounded::<()>();
                        sender_in_run.install_wake(Arc::new(move || {
                            let _ = wake_tx.unbounded_send(());
                        }));
                        cx.spawn(async move |cx: &mut AsyncApp| {
                            while wake_rx.next().await.is_some() {
                                cx.update(gpui::App::refresh_windows);
                            }
                        })
                        .detach();
                        let initial = view(&state);
                        if let Err(error) = initial
                            .validate()
                            .and_then(|()| crate::runtime::check_mountable(&initial))
                        {
                            let _ = reply.send(SessionReply::Ready(Err(error)));
                            cx.quit();
                            return;
                        }
                        let core_slot: Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>> =
                            Rc::new(RefCell::new(None));
                        let core_slot_in_open = Rc::clone(&core_slot);
                        let mut update = update;
                        let clock_dyn: Arc<dyn Clock + Send + Sync> = clock.clone();
                        let clock_for_root = clock.clone();
                        let parts = ViewHostParts {
                            theme: theme.clone(),
                            state,
                            view: Box::new(move |state: &S| view(state)),
                            update: Box::new(move |state, message, sender| {
                                update(state, message, sender);
                            }),
                            app_scale: 1.0,
                            reduced_motion,
                            clock: clock_dyn,
                            initial,
                            sender: sender_in_run.clone(),
                        };
                        let theme_for_window = theme.clone();
                        let runtime_error: Rc<RefCell<Option<Result<(), UiError>>>> =
                            Rc::new(RefCell::new(None));
                        let runtime_error_in_open = Rc::clone(&runtime_error);
                        let frames = Rc::new(Cell::new(0u64));
                        let frames_in_open = Rc::clone(&frames);
                        let options = window_options(cx, "格律 — 视图会话测试窗口");
                        let opening = cx.open_window(options, move |window, cx| {
                            super::app::place_silent_window(window);
                            let core = Rc::new(RefCell::new(RuntimeCore::new(parts)));
                            *core_slot_in_open.borrow_mut() = Some(Rc::clone(&core));
                            let clock_for_root: Arc<dyn Clock + Send + Sync> = clock_for_root;
                            cx.new(|cx| {
                                ViewRoot::new(
                                    core,
                                    theme_for_window,
                                    ui_scale,
                                    clock_for_root,
                                    runtime_error_in_open,
                                    frames_in_open,
                                    window,
                                    cx,
                                )
                            })
                        });
                        let reply_for_task = reply.clone();
                        let clock_for_task = clock;
                        let theme_for_task = theme;
                        let sender_for_task = sender_in_run;
                        let core_slot_for_task = core_slot;
                        let frames_for_task = frames;
                        let runtime_error_for_task = runtime_error;
                        cx.spawn(async move |cx: &mut AsyncApp| {
                            view_session_async(
                                opening,
                                started,
                                ui_scale,
                                theme_for_task,
                                clock_for_task,
                                command_rx,
                                reply_for_task,
                                core_slot_for_task,
                                frames_for_task,
                                sender_for_task,
                                runtime_error_for_task,
                                cx,
                            )
                            .await;
                            cx.update(|cx| cx.quit());
                        })
                        .detach();
                    });
            })
            .map_err(|error| UiError::new(format!("启动视图会话 UI 线程失败: {error}")))?;
        let mut raw = Self {
            commands: command_tx,
            responses: reply_rx,
            sender,
            thread: Some(thread),
        };
        match raw.responses.recv_timeout(SESSION_READY_TIMEOUT) {
            Ok(SessionReply::Ready(Ok(()))) => Ok(raw),
            Ok(SessionReply::Ready(Err(error))) => {
                raw.shutdown();
                Err(error)
            }
            Ok(_) => {
                raw.shutdown();
                Err(UiError::new("视图会话初始化响应异常"))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                raw.shutdown();
                Err(UiError::new(format!(
                    "视图会话初始化超时（{} 秒内未稳定首帧）",
                    SESSION_READY_TIMEOUT.as_secs()
                )))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                raw.shutdown();
                Err(UiError::new("视图会话 UI 线程在首帧前退出"))
            }
        }
    }

    /// 消息发送句柄（克隆）。
    pub(crate) fn sender(&self) -> MessageSender<M> {
        self.sender.clone()
    }

    /// 派发脚本并等待 UI 线程返回报告与状态快照。
    pub(crate) fn run_script(
        &mut self,
        script: &InputScript,
    ) -> Result<(ViewScriptReport, S), UiError> {
        self.commands
            .unbounded_send(SessionCommand::RunScript(script.clone()))
            .map_err(|_| UiError::new("视图会话 UI 线程已退出（无法派发脚本）"))?;
        match self.recv_reply("脚本")? {
            SessionReply::Script(result) => result,
            _ => Err(UiError::new("视图会话响应与脚本命令不匹配")),
        }
    }

    /// 推进时钟并等待 UI 线程返回状态快照。
    pub(crate) fn advance_clock(&mut self, by: Duration) -> Result<S, UiError> {
        self.commands
            .unbounded_send(SessionCommand::AdvanceClock(by))
            .map_err(|_| UiError::new("视图会话 UI 线程已退出（无法推进时钟）"))?;
        match self.recv_reply("推进时钟")? {
            SessionReply::Advance(result) => result,
            _ => Err(UiError::new("视图会话响应与时钟命令不匹配")),
        }
    }

    /// 捕获当前帧并等待 UI 线程返回图像/几何与状态快照。
    pub(crate) fn capture(&mut self) -> Result<(ViewCapture, S), UiError> {
        self.commands
            .unbounded_send(SessionCommand::Capture)
            .map_err(|_| UiError::new("视图会话 UI 线程已退出（无法捕获）"))?;
        match self.recv_reply("捕获")? {
            SessionReply::Capture(result) => result,
            _ => Err(UiError::new("视图会话响应与捕获命令不匹配")),
        }
    }

    /// 在 UI 线程把语义动作请求派发给运行时（与真实窗口 AccessKit/UIA 动作同一个
    /// `RuntimeCore::dispatch_semantic_action` 入口）；返回结果与之后的状态快照。
    pub(crate) fn dispatch_action(
        &mut self,
        request: &ActionRequest,
    ) -> Result<(ActionOutcome, S), UiError> {
        self.commands
            .unbounded_send(SessionCommand::DispatchAction(request.clone()))
            .map_err(|_| UiError::new("视图会话 UI 线程已退出（无法派发语义动作）"))?;
        match self.recv_reply("语义动作")? {
            SessionReply::Action(result) => result,
            _ => Err(UiError::new("视图会话响应与语义动作命令不匹配")),
        }
    }

    /// 阻塞等待一个响应（最多 `SESSION_REPLY_TIMEOUT`）；UI 线程退出（发送端断开）或超时时返回可读错误。
    fn recv_reply(&self, what: &str) -> Result<SessionReply<S>, UiError> {
        match self.responses.recv_timeout(SESSION_REPLY_TIMEOUT) {
            Ok(reply) => Ok(reply),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(UiError::new(format!(
                "等待视图会话响应超时（{what}，{} 秒）",
                SESSION_REPLY_TIMEOUT.as_secs()
            ))),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(UiError::new("视图会话 UI 线程已退出"))
            }
        }
    }

    /// 请求关闭并等待 UI 线程结束（幂等；Drop 与初始化失败共用）。最多等待
    /// `SESSION_SHUTDOWN_JOIN_TIMEOUT`；超时则分离 UI 线程（进程退出时回收），不让挂起的线程拖住测试。
    fn shutdown(&mut self) {
        let _ = self.commands.unbounded_send(SessionCommand::Shutdown);
        if let Some(thread) = self.thread.take() {
            let deadline = Instant::now() + SESSION_SHUTDOWN_JOIN_TIMEOUT;
            while !thread.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
            // 未结束：drop JoinHandle 分离线程；测试以错误返回而不是永久挂起。
        }
    }
}

impl<S: Clone + Send + 'static, M: Clone + Send + 'static> Drop for ViewSessionRaw<S, M> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// UI 线程异步主体：打开窗口后等待首帧并响应命令，直到 Shutdown 或运行时致命错误。
#[allow(clippy::too_many_arguments)]
async fn view_session_async<S: Clone + Send + 'static, M: Clone + Send + 'static>(
    opening: impl Future<Output = Result<WindowHandle<ViewRoot<S, M>>, anyhow::Error>>,
    started: Instant,
    ui_scale: UiScale,
    theme: Theme,
    clock: Arc<ManualClock>,
    mut commands: futures_mpsc::UnboundedReceiver<SessionCommand>,
    reply: Sender<SessionReply<S>>,
    core_slot: Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>>,
    frames: Rc<Cell<u64>>,
    sender: MessageSender<M>,
    runtime_error: Rc<RefCell<Option<Result<(), UiError>>>>,
    cx: &mut AsyncApp,
) {
    let window = match opening.await {
        Ok(window) => window,
        Err(error) => {
            let _ = reply.send(SessionReply::Ready(Err(UiError::new(format!(
                "打开窗口失败: {error:#}"
            )))));
            return;
        }
    };
    let any = AnyWindowHandle::from(window);
    if let Err(error) = wait_next_frame(cx, any, started).await {
        let _ = reply.send(SessionReply::Ready(Err(error)));
        return;
    }
    if let Err(error) = settle_view(cx, &frames, &sender, &runtime_error).await {
        let _ = reply.send(SessionReply::Ready(Err(error)));
        return;
    }
    if let Some(Err(error)) = runtime_error.borrow_mut().take() {
        let _ = reply.send(SessionReply::Ready(Err(error)));
        return;
    }
    if let Err(error) = reply.send(SessionReply::Ready(Ok(()))) {
        let _ = error;
        return;
    }
    let mut catalog: Option<Arc<FontCatalog>> = None;
    while let Some(command) = commands.next().await {
        match command {
            SessionCommand::RunScript(script) => {
                let result = run_script_on_ui(
                    cx,
                    any,
                    &ui_scale,
                    &clock,
                    &script,
                    &frames,
                    &sender,
                    &runtime_error,
                    &core_slot,
                )
                .await;
                let result = finish_reply(result, &runtime_error, &core_slot);
                let _ = reply.send(SessionReply::Script(result));
                if is_fatal(&runtime_error) {
                    break;
                }
            }
            SessionCommand::AdvanceClock(by) => {
                clock.advance(by);
                let core = core_slot.borrow().as_ref().map(Rc::clone);
                if let Some(core) = core {
                    let now = clock.now();
                    let needs = {
                        let borrowed = core.borrow();
                        borrowed.needs_frame() || borrowed.next_deadline(now).is_some()
                    };
                    if needs {
                        if let Err(error) = any.update(cx, |_, window, _| window.refresh()) {
                            let _ = reply.send(SessionReply::Advance(Err(UiError::new(format!(
                                "刷新视图会话窗口失败: {error:#}"
                            )))));
                            break;
                        }
                        if let Err(error) = settle_view(cx, &frames, &sender, &runtime_error).await
                        {
                            let _ = reply.send(SessionReply::Advance(Err(error)));
                            break;
                        }
                    }
                }
                let result =
                    finish_reply(Ok(()), &runtime_error, &core_slot).map(|((), state)| state);
                let _ = reply.send(SessionReply::Advance(result));
                if is_fatal(&runtime_error) {
                    break;
                }
            }
            SessionCommand::Capture => {
                if let Err(error) = settle_view(cx, &frames, &sender, &runtime_error).await {
                    let _ = reply.send(SessionReply::Capture(Err(error)));
                    break;
                }
                let capture =
                    match capture_on_ui(cx, window, &theme, ui_scale, &core_slot, &mut catalog) {
                        Ok(capture) => capture,
                        Err(error) => {
                            let _ = reply.send(SessionReply::Capture(Err(error)));
                            break;
                        }
                    };
                let state = snapshot_state(&core_slot)
                    .ok_or_else(|| UiError::new("无法读回视图会话状态（运行时状态已被取出）"));
                let result = match state {
                    Ok(state) => {
                        if let Some(Err(error)) = runtime_error.borrow_mut().take() {
                            Err(error)
                        } else {
                            Ok((capture, state))
                        }
                    }
                    Err(error) => Err(error),
                };
                let _ = reply.send(SessionReply::Capture(result));
                if is_fatal(&runtime_error) {
                    break;
                }
            }
            SessionCommand::DispatchAction(request) => {
                let core = core_slot.borrow().as_ref().map(Rc::clone);
                let mut failure: Option<UiError> = None;
                let mut outcome = ActionOutcome::Rejected;
                match core {
                    Some(core) => {
                        let now = clock.now();
                        outcome = core.borrow_mut().dispatch_semantic_action(&request, now);
                        // 接受的动作可能已入队消息或改变焦点：请求一帧并等运行时空闲后再读回状态/语义快照。
                        if outcome == ActionOutcome::Handled {
                            if let Err(error) = any.update(cx, |_, window, _| window.refresh()) {
                                failure =
                                    Some(UiError::new(format!("刷新视图会话窗口失败: {error:#}")));
                            } else if let Err(error) =
                                settle_view(cx, &frames, &sender, &runtime_error).await
                            {
                                failure = Some(error);
                            }
                        }
                    }
                    None => failure = Some(UiError::new("运行时核心尚未建立")),
                }
                let result = match failure {
                    Some(error) => Err(error),
                    None => finish_reply(Ok(outcome), &runtime_error, &core_slot),
                };
                let _ = reply.send(SessionReply::Action(result));
                if is_fatal(&runtime_error) {
                    break;
                }
            }
            SessionCommand::Shutdown => {
                window
                    .update(cx, |_, window, _| {
                        window.remove_window();
                    })
                    .ok();
                break;
            }
        }
    }
    // 测试路径收尾：无论正常关闭还是运行时出错结束命令循环，都在窗口所属 UI 线程释放可能残留的系统
    // 鼠标捕获，避免离屏测试窗口把整机鼠标点击留在捕获状态（见 `app::release_mouse_capture`）。
    super::app::release_mouse_capture();
}

/// 运行一个输入脚本（每步真实派发 + settle + 帧计数），返回逐步报告。
async fn run_script_on_ui<S: Clone + Send + 'static, M: Clone + Send + 'static>(
    cx: &mut AsyncApp,
    any: AnyWindowHandle,
    ui_scale: &UiScale,
    clock: &Arc<ManualClock>,
    script: &InputScript,
    frames: &Rc<Cell<u64>>,
    sender: &MessageSender<M>,
    runtime_error: &Rc<RefCell<Option<Result<(), UiError>>>>,
    core_slot: &Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>>,
) -> Result<ViewScriptReport, UiError> {
    let system_scale = any
        .update(cx, |_, window, _| window.scale_factor())
        .map_err(|error| UiError::new(format!("读取窗口缩放失败: {error:#}")))?;
    let app_scale = ui_scale.app_scale(system_scale);
    let _ = clock;
    let mut steps = Vec::with_capacity(script.steps().len());
    for step in script.steps() {
        let frames_before = frames.get();
        let description = describe_step(step);
        let handled = dispatch_step(cx, any, step, app_scale)?;
        settle_view(cx, frames, sender, runtime_error).await?;
        if let Some(Err(error)) = runtime_error.borrow_mut().take() {
            return Err(error);
        }
        if core_slot.borrow().is_none() {
            return Err(UiError::new("运行时核心在脚本执行期间丢失"));
        }
        steps.push(ViewStepReport {
            description,
            handled,
            frames_before,
            frames_after: frames.get(),
        });
    }
    Ok(ViewScriptReport {
        steps,
        frames: frames.get(),
    })
}

/// 把命令结果与运行时错误/状态快照合并成响应：有运行时错误则返回错误；否则读取状态克隆。
fn finish_reply<S: Clone + Send + 'static, M: Clone + Send + 'static, T>(
    result: Result<T, UiError>,
    runtime_error: &Rc<RefCell<Option<Result<(), UiError>>>>,
    core_slot: &Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>>,
) -> Result<(T, S), UiError> {
    if let Some(Err(error)) = runtime_error.borrow_mut().take() {
        return Err(error);
    }
    match result {
        Ok(value) => {
            let state = snapshot_state(core_slot)
                .ok_or_else(|| UiError::new("无法读回视图会话状态（运行时状态已被取出）"))?;
            Ok((value, state))
        }
        Err(error) => Err(error),
    }
}

/// 是否有已记录且尚未取走的运行时致命错误。
fn is_fatal(runtime_error: &Rc<RefCell<Option<Result<(), UiError>>>>) -> bool {
    matches!(runtime_error.borrow().as_ref(), Some(Err(_)))
}

/// 从运行时核心克隆当前应用状态。
fn snapshot_state<S: Clone + Send + 'static, M: Clone + Send + 'static>(
    core_slot: &Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>>,
) -> Option<S> {
    core_slot
        .borrow()
        .as_ref()
        .and_then(|core| core.borrow().state().cloned())
}

/// 在 UI 线程捕获当前帧图像、重算元素几何并构造 ViewCapture（语义快照暂 None）。
fn capture_on_ui<S: Clone + Send + 'static, M: Clone + Send + 'static>(
    cx: &mut AsyncApp,
    window: WindowHandle<ViewRoot<S, M>>,
    theme: &Theme,
    ui_scale: UiScale,
    core_slot: &Rc<RefCell<Option<Rc<RefCell<RuntimeCore<S, M>>>>>>,
    catalog: &mut Option<Arc<FontCatalog>>,
) -> Result<ViewCapture, UiError> {
    window
        .update(cx, |_, window, _| {
            let image = window
                .render_to_image()
                .map_err(|error| UiError::new(format!("读取视图会话画面失败: {error:#}")))?;
            let system_scale = window.scale_factor();
            let viewport_logical = logical_size(window.viewport_size());
            let core_rc = core_slot
                .borrow()
                .as_ref()
                .map(Rc::clone)
                .ok_or_else(|| UiError::new("运行时核心尚未建立"))?;
            let (root_box, root_text, root_image, core_geometry, semantics_snapshot) = {
                let borrowed = core_rc.borrow();
                let current = borrowed.current();
                let root_image = current.is_some_and(|element| element.as_image().is_some());
                (
                    current.and_then(|element| element.as_box().cloned()),
                    current.and_then(|element| element.as_text().cloned()),
                    root_image,
                    // 布局/交互等根的当前帧布局树与元素几何索引由运行时持有（身份路径 + laid 路径）；
                    // 测试扩展只读回它，不自行 lowering（交互内容闭包/Adaptive 选择只有运行时有）。
                    // Image 根不参与布局帧（运行时已清掉上一帧场景），读回为空。
                    if root_image {
                        None
                    } else {
                        borrowed.frame_geometry_clone()
                    },
                    // 语义快照由运行时核心在每帧 `refresh_semantics` 缓存（含 Box/Text/Image 根的最小语义树）。
                    borrowed.semantics_snapshot().cloned(),
                )
            };
            // 兜底：捕获前若语义树尚未构建（例如无渲染帧），在 UI 线程按当前布局/焦点重建一次。
            let semantics_snapshot = if semantics_snapshot.is_some() {
                semantics_snapshot
            } else {
                core_rc.borrow_mut().refresh_semantics().map_err(|error| {
                    UiError::new(format!("语义树构建失败: {}", error.message()))
                })?;
                core_rc.borrow().semantics_snapshot().cloned()
            };
            if root_box.is_none() && root_text.is_none() && core_geometry.is_none() && !root_image {
                return Err(UiError::new("运行时没有当前挂载元素"));
            }
            // 图像根（独立节点）：允许截图；几何节点暂为空（Image 的 ViewNodeKind/几何属于测试扩展
            // 后续条目，Box/Text/布局根路径不变）。
            let render = RenderContext::new(theme, ui_scale, system_scale, viewport_logical);
            let mut nodes = Vec::new();
            if let Some(scene) = root_box {
                let laid: LaidOutBox = render.layout(&scene);
                collect_view_geometry(&mut nodes, &laid, "/");
            } else if let Some(text) = root_text {
                if catalog.is_none() {
                    let built = FontCatalog::from_bundled_dir(packaged_fonts_dir())
                        .map_err(|error| UiError::new(format!("加载排版字体目录失败: {error}")))?;
                    *catalog = Some(Arc::new(built));
                }
                let scene = TextScene {
                    items: vec![TextSceneItem {
                        text,
                        origin: Point::new(0.0, 0.0),
                        max_width: Some(render.viewport_dp().width),
                        clip: None,
                    }],
                };
                let catalog_ref = catalog.as_ref().expect("字体目录刚刚准备");
                let (_elements, reports) =
                    render_text_scene(window, &render, theme, catalog_ref, &scene)?;
                let layout = reports
                    .first()
                    .map(|report| &report.layout)
                    .ok_or_else(|| UiError::new("Text 根排版报告缺失"))?;
                let size = layout.size;
                let rect = Rect::new(0.0, 0.0, size.width, size.height);
                let has_baseline = layout.first_baseline.is_some();
                nodes.push(ViewNodeGeometry {
                    path: "/".to_owned(),
                    kind: ViewNodeKind::Text,
                    border_box: rect,
                    padding_box: rect,
                    content_box: rect,
                    baseline: layout.first_baseline.unwrap_or(size.height),
                    has_baseline,
                    clip_rect: None,
                    effective_clip: None,
                    overflow: Overflow::default(),
                });
            } else if let Some((laid, geometry)) = core_geometry {
                // 布局原语/交互等根：按元素身份路径报告几何，laid 路径用于取最终布局盒。
                collect_core_geometry(&mut nodes, &laid, &geometry);
            }
            // 浮层区域几何：宿主条目矩形（Popup/Modal/Tooltip，按绘制顺序）与 Toast 堆叠矩形
            // （可见 + 关闭中，退场沿用旧矩形）；`toast` 区域与 `toast-item:*` 交互镜像条目不重复报告。
            let (overlays, scrollbars) = {
                let core_rc = core_slot.borrow().as_ref().map(Rc::clone);
                let mut out: Vec<ViewOverlayGeometry> = Vec::new();
                let mut bars: Vec<ViewScrollbarGeometry> = Vec::new();
                if let Some(core_rc) = core_rc {
                    let core = core_rc.borrow();
                    let wiring = core.overlays();
                    let region = crate::overlays_wiring::toast_region_key();
                    for key in wiring.host().effective_order() {
                        if key == region
                            || crate::overlays_wiring::parse_toast_item_key(&key).is_some()
                        {
                            continue;
                        }
                        if let Some(info) = wiring.host().info(&key) {
                            out.push(ViewOverlayGeometry {
                                path: key.as_str().to_owned(),
                                rect: info.position.rect,
                            });
                        }
                    }
                    if let Some(model) = wiring.toast_model() {
                        let mut ids = model.visible_ids();
                        ids.extend(model.closing_ids());
                        for id in ids {
                            if let Some(rect) = wiring.toast_rect(id) {
                                out.push(ViewOverlayGeometry {
                                    path: crate::overlays_wiring::toast_item_key(id)
                                        .as_str()
                                        .to_owned(),
                                    rect,
                                });
                            }
                        }
                    }
                    // 浮层内容元素几何：内容元素身份路径（与语义 origin 同一编码，如 /3/1/0）→ 窗口矩形
                    // （宿主窗口矩形 + 表面内边距 + 内容 laid 树局部 border box；仅在宿主已定位时报告）。
                    if let Some(frame) = core.frame() {
                        let padding = theme.snapshot().get(crate::tokens::SPACE_4).dp();
                        for (key, scene) in &frame.overlay_contents {
                            if scene.geometry.is_empty() {
                                continue;
                            }
                            let Some(host_rect) = wiring.host().info(key).and_then(|info| {
                                matches!(
                                    info.state,
                                    crate::overlays::OverlayState::Opening
                                        | crate::overlays::OverlayState::Open
                                        | crate::overlays::OverlayState::Closing
                                )
                                .then_some(info.position.rect)
                            }) else {
                                continue;
                            };
                            for (path, local) in &scene.geometry {
                                out.push(ViewOverlayGeometry {
                                    path: path.clone(),
                                    rect: Rect::new(
                                        host_rect.origin.x + padding + local.origin.x,
                                        host_rect.origin.y + padding + local.origin.y,
                                        local.size.width,
                                        local.size.height,
                                    ),
                                });
                            }
                        }
                        // 滚动条几何（基础树滚动区域；浮层内容内滚动条按 overlay 前缀的键跳过，
                        // 由浮层内容几何/绘制层负责）：纵向在前、横向在后，路径 `<area>#scrollbar-v/h`。
                        for layer in &frame.scroll_bars {
                            if layer.key.starts_with("overlay:") {
                                continue;
                            }
                            for bar in layer.bars() {
                                let suffix = match bar.orientation {
                                    crate::scroll::ScrollBarOrientation::Vertical => "v",
                                    _ => "h",
                                };
                                bars.push(ViewScrollbarGeometry {
                                    path: format!("{}#scrollbar-{suffix}", layer.key),
                                    area: layer.key.clone(),
                                    orientation: bar.orientation,
                                    track: bar.track,
                                    thumb: bar.thumb,
                                    clip_rect: layer.clip_rect,
                                    visible: layer.presence.visible,
                                    opacity: layer.presence.opacity,
                                });
                            }
                        }
                    }
                }
                (out, bars)
            };
            let geometry = ViewGeometry {
                profile: theme.profile().name().to_owned(),
                ui_scale: ui_scale.effective(),
                system_scale,
                viewport_logical,
                image_size: (image.width(), image.height()),
                nodes,
                overlays,
                scrollbars,
            };
            Ok(ViewCapture {
                image: CapturedImage::from_image(image),
                geometry,
                semantics: semantics_snapshot,
            })
        })
        .map_err(|error| UiError::new(format!("捕获视图会话画面失败: {error:#}")))?
}

/// 按运行时元素几何索引收集 `ViewNodeGeometry`（先序；身份路径来自索引，几何取 laid 节点）。
///
/// 索引由运行时按 lowering/挂载顺序生成：布局原语与 Box/Text、Pressable/FocusScope（含 `/c` 内容）与
/// 透明语义包装、Adaptive 只含选中方案、SplitPane 含合成分隔条（`<split-key>#divider`）。Text 叶的
/// laid 节点由 `TextMeasure` 测量，其内容框/基线/裁剪与 runtime-layout 的文本绘制同一份几何。
fn collect_core_geometry(
    nodes: &mut Vec<ViewNodeGeometry>,
    laid: &LaidOutBox,
    geometry: &[GeometryNode],
) {
    for entry in geometry {
        let Some(node) = laid_node_at(laid, &entry.laid_path) else {
            continue;
        };
        nodes.push(ViewNodeGeometry {
            path: entry.path.clone(),
            kind: match entry.kind {
                GeometryNodeKind::Box => ViewNodeKind::Box,
                GeometryNodeKind::Text => ViewNodeKind::Text,
                GeometryNodeKind::Divider => ViewNodeKind::Divider,
                GeometryNodeKind::Image => ViewNodeKind::Image,
                GeometryNodeKind::Icon => ViewNodeKind::Icon,
                GeometryNodeKind::Scroll => ViewNodeKind::Scroll,
            },
            border_box: node.geometry.border_box,
            padding_box: node.geometry.padding_box,
            content_box: node.geometry.content_box,
            baseline: node.geometry.baseline,
            has_baseline: node.geometry.has_baseline,
            clip_rect: node.geometry.clip_rect,
            effective_clip: node.geometry.effective_clip,
            overflow: node.geometry.overflow,
        });
    }
}

/// 按 laid 子项索引路径取排布后的盒（与运行时 `laid_node_at` 同一口径）。
fn laid_node_at<'a>(mut node: &'a LaidOutBox, path: &[usize]) -> Option<&'a LaidOutBox> {
    for &index in path {
        node = node.children.get(index)?;
    }
    Some(node)
}

/// 收集 Box 树的 ViewGeometry 节点（先序；根 /，子项 /0、/0/1...）。
fn collect_view_geometry(nodes: &mut Vec<ViewNodeGeometry>, node: &LaidOutBox, path: &str) {
    nodes.push(ViewNodeGeometry {
        path: path.to_owned(),
        kind: ViewNodeKind::Box,
        border_box: node.geometry.border_box,
        padding_box: node.geometry.padding_box,
        content_box: node.geometry.content_box,
        baseline: node.geometry.baseline,
        has_baseline: node.geometry.has_baseline,
        clip_rect: node.geometry.clip_rect,
        effective_clip: node.geometry.effective_clip,
        overflow: node.geometry.overflow,
    });
    for (index, child) in node.children.iter().enumerate() {
        let child_path = if path == "/" {
            format!("/{index}")
        } else {
            format!("{path}/{index}")
        };
        collect_view_geometry(nodes, child, &child_path);
    }
}
