//! 视图宿主与运行时核心：`ViewHost<S, M>`、`MessageSender<M>`、消息批处理、帧步进与身份/事件接口。
//!
//! 设计依据：[component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §4/§5/§6
//! 与 [2026-12-27-element-runtime-contract.md](../../../docs/notes/2026-12-27-element-runtime-contract.md)。
//! 本模块是平台无关的公开入口：GPUI 只出现在 `adapter` 私有层（`adapter::view`），本模块不引用 GPUI。
//!
//! # 当前分批状态（m4-host-runtime 最小垂直切片）
//!
//! - 已实现：`ViewHost` 公开入口（固定主题、单窗口、应用缩放、减少动态效果与注入时钟）、
//!   `MessageSender`（线程安全队列、关闭后 no-op、入队即唤醒）、FIFO 批处理（每批更新后一次
//!   `view` + `validate` + 挂载，批内新投递进入下一批，每帧最多 [`MAX_MESSAGES_PER_FRAME`] 条、
//!   超出留到下一帧）、初始视图在开窗前校验（失败返回 `Err` 不挂载窗口）、后续重建失败结束宿主、
//!   帧步进与 `next_deadline` 预留、焦点/键盘/指针模型接入点（`FocusModel`/`KeyDispatcher`/
//!   `PointerModel` 由运行时核心持有；键盘与指针事件经适配层归一后进入这三个模型）。
//! - 当前可挂载的节点类别：`Box`（由既有 Box 布局/绘制协议画）与 `Text`（由排版核心排版、绘制）。
//!   其它节点类别（布局原语节点、`Pressable`/`FocusScope`、`Scroll`、浮层、`TextInput` 等）在挂载时
//!   以可读 `UiError` 结束，不静默跳过：它们由并行任务合入后在本模块的 `check_mountable`/
//!   `RuntimeCore` 上按同一协议扩展（见 `docs/notes/2026-12-27-host-runtime.md` 的分批接口）。
//! - 焦点/指针目标注册、`Pressable` 激活→消息、浮层/滚动/文本输入命令消费与状态层/过渡/计时器
//!   调度是预留接口：`RuntimeCore` 持有模型并提供 `handle_key`/`handle_pointer` 的命令出口，
//!   尚未有挂载节点注册可交互目标或持有过渡轨道（`next_deadline` 当前恒为 `None`）。

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::element::Element;
use crate::error::UiError;
use crate::focus::{
    FocusModel, ImeDisposition, KeyDispatcher, KeyEnvironment, KeyEvent, PointerEvent, PointerModel,
};
use crate::motion::ReducedMotion;
use crate::theme::Theme;
use crate::time::{Clock, SystemClock};

/// 每帧最多处理的消息条数（component-runtime.md §4.3 的固定上限：防止应用自激消息饿死渲染）。
///
/// 超过上限的消息留在同一队列里，下一帧继续按 FIFO 处理；一帧内可以处理多批（每批结束重建一次），
/// 但布局与绘制每帧只做一次（由适配层的根视图在一次 render 中完成）。
pub(crate) const MAX_MESSAGES_PER_FRAME: usize = 256;

/// 消息队列的共享状态：FIFO 队列、关闭标记与唤醒回调。
///
/// `MessageSender` 的所有克隆共享这一份状态；`wake` 由适配层在窗口打开后安装（入队并唤醒事件循环），
/// 宿主结束关闭队列后清空 `wake`，之后的 `send` 是无操作。
struct MailboxState<M> {
    queue: VecDeque<M>,
    closed: bool,
    /// 当前是否在某次 `ViewRoot::render` 的帧处理中：帧内 `send` 不重复唤醒（本帧结束统一决定下一帧）。
    frame_active: bool,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

/// 共享消息邮箱：`Mutex` 保护队列，使 `M: Send` 时 `MessageSender<M>` 自动 `Send + Sync`；
/// `M` 不是 `Send` 时只能在 UI 线程使用（与契约 §5.1 一致）。
struct SharedMailbox<M> {
    state: Mutex<MailboxState<M>>,
}

impl<M> SharedMailbox<M> {
    /// 新建空邮箱（未安装唤醒回调）。
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(MailboxState {
                queue: VecDeque::new(),
                closed: false,
                frame_active: false,
                wake: None,
            }),
        })
    }

    /// 入队一条消息并唤醒运行时；宿主已关闭时丢弃（不 panic）。
    fn push(&self, message: M) {
        // 锁内只做入队与读取唤醒回调；唤醒在锁外调用，避免回调里再次进入队列造成自锁。
        let wake = {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.closed {
                return;
            }
            state.queue.push_back(message);
            // 帧内（update 自投递/帧处理期间）不唤醒：本帧结束时由运行时按剩余队列决定是否预约下一帧。
            if state.frame_active {
                None
            } else {
                state.wake.clone()
            }
        };
        if let Some(wake) = wake {
            wake();
        }
    }

    /// 安装（或替换）唤醒回调；安装者可在安装后自行唤醒一次以冲刷已排队消息。
    fn install_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !state.closed {
            state.wake = Some(wake);
        }
    }

    /// 关闭邮箱：丢弃未处理消息、清空唤醒回调，之后的 `push` 是 no-op。
    fn close(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.closed = true;
        state.queue.clear();
        state.wake = None;
    }

    /// 取出队首至多 `max` 条消息（一批）；返回空表示当前没有待处理消息。
    fn take_batch(&self, max: usize) -> Vec<M> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = state.queue.len().min(max);
        state.queue.drain(..count).collect()
    }

    /// 进入一帧：帧内的 `push` 不再重复唤醒（避免同帧多批自投递产生多余空帧）。
    fn begin_frame(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.frame_active = true;
    }

    /// 结束一帧并返回是否仍有排队消息（适配层据此预约下一帧）。
    fn end_frame(&self) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.frame_active = false;
        !state.queue.is_empty()
    }

    /// 当前排队但未取出的消息数。
    fn pending(&self) -> usize {
        let state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.queue.len()
    }
}

/// 可克隆的消息投递句柄：入队并唤醒运行时，从不直接调用 `update`。
///
/// 在 UI 线程或（`M: Send` 时）任意线程投递一条消息；宿主结束后投递是无操作（不 panic）。
pub struct MessageSender<M: Clone + 'static> {
    shared: Arc<SharedMailbox<M>>,
}

impl<M: Clone + 'static> Clone for MessageSender<M> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<M: Clone + 'static> MessageSender<M> {
    /// 新建一个无人唤醒的消息句柄（由 [`ViewHost`] 与适配层持有并安装唤醒回调）。
    pub(crate) fn new() -> Self {
        Self {
            shared: SharedMailbox::new(),
        }
    }

    /// 投递一条消息：入队并唤醒运行时（宿主结束后无操作）。
    ///
    /// 入队不改变应用状态，也不在本调用栈里执行 `update`；消息由下一帧的批处理按 FIFO 取出。
    pub fn send(&self, message: M) {
        self.shared.push(message);
    }

    /// 适配层在窗口打开后安装唤醒回调（入队即请求事件循环刷新）。
    pub(crate) fn install_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.shared.install_wake(wake);
    }

    /// 宿主结束后关闭队列：丢弃未处理消息，之后的 `send` 是 no-op。
    pub(crate) fn close(&self) {
        self.shared.close();
    }

    /// 当前排队但尚未处理的消息数（帧调度与测试读回）。
    pub(crate) fn pending(&self) -> usize {
        self.shared.pending()
    }
}

/// 视图函数类型（`ViewHost`/`ViewHostParts`/`RuntimeCore` 装箱持有；`S` 为应用状态、`M` 为消息）。
pub(crate) type ViewFn<S, M> = Box<dyn Fn(&S) -> Element<M>>;
/// 更新函数类型（唯一修改应用状态的地方；同步，在 UI 线程运行）。
pub(crate) type UpdateFn<S, M> = Box<dyn FnMut(&mut S, M, &MessageSender<M>)>;

/// 视图宿主公开入口：显式主题 + 应用状态 + 纯视图函数 + 消息更新函数，运行到窗口关闭。
///
/// 与静态场景入口 [`Host`](crate::Host) 共存：`Host::new(theme, Box)` 画静态 Box 场景；
/// `ViewHost` 是带消息的页面元素树入口。第一版固定主题、单窗口；主题、`UiScale`、消息队列、
/// 焦点/键盘/指针模型都属于这个宿主实例，没有全局状态。
pub struct ViewHost<S: 'static, M: Clone + 'static> {
    theme: Theme,
    state: S,
    view: ViewFn<S, M>,
    update: UpdateFn<S, M>,
    app_scale: f32,
    reduced_motion: Option<ReducedMotion>,
    clock: Option<Arc<dyn Clock + Send + Sync>>,
}

impl<S: 'static, M: Clone + 'static> ViewHost<S, M> {
    /// 显式主题、初始状态、纯视图函数与消息更新函数。
    ///
    /// 默认应用缩放 1.0、注入的时钟为 [`SystemClock`]、减少动态效果为 [`ReducedMotion::Full`]；
    /// 确定性测试与需要显式覆盖的场景用 `with_*` 设置。`view` 只读 `&S`，`update` 是唯一修改
    /// 状态的地方；两者都在 UI 线程运行并拥有 `'static` 生命周期。
    pub fn new(
        theme: Theme,
        state: S,
        view: impl Fn(&S) -> Element<M> + 'static,
        update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    ) -> Self {
        Self {
            theme,
            state,
            view: Box::new(view),
            update: Box::new(update),
            app_scale: 1.0,
            reduced_motion: None,
            clock: None,
        }
    }

    /// 应用缩放（100% = 1.0、125% = 1.25、150% = 1.5、200% = 2.0）；非法值在 [`run`](Self::run)
    /// 时报错，不 panic。
    #[must_use]
    pub fn with_app_scale(mut self, app_scale: f32) -> Self {
        self.app_scale = app_scale;
        self
    }

    /// 显式覆盖减少动态效果（测试与确定性环境应总是注入）。
    #[must_use]
    pub fn with_reduced_motion(mut self, reduced_motion: ReducedMotion) -> Self {
        self.reduced_motion = Some(reduced_motion);
        self
    }

    /// 注入单调时钟（默认 [`SystemClock`]；确定性测试用 `Arc<ManualClock>`）。
    #[must_use]
    pub fn with_clock(mut self, clock: Arc<dyn Clock + Send + Sync>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// 打开窗口、构建初始视图并运行到窗口关闭；作者错误或运行时失败返回可读的 `UiError`。
    ///
    /// 应用缩放非法、初始视图 `validate()` 失败或当前节点类别尚不可挂载时，在打开窗口之前返回
    /// `Err`（不挂载窗口）；后续重建的诊断失败或渲染失败结束宿主并返回 `Err`。窗口关闭后返回
    /// `Ok(())`，挂载树、消息队列与队列上的唤醒回调随之释放，之后的 `MessageSender::send` 是 no-op。
    ///
    /// # Errors
    ///
    /// 应用缩放非法、打包字体缺失/注册失败、窗口创建失败、视图校验失败或运行时失败时返回
    /// [`UiError`]。
    pub fn run(self) -> Result<(), UiError> {
        if !self.app_scale.is_finite() || self.app_scale <= 0.0 {
            return Err(UiError::new(format!(
                "应用缩放必须是有限正数，收到 {}",
                self.app_scale
            )));
        }
        let sender = MessageSender::new();
        // 初始视图在开窗前校验：作者错误不挂载窗口、不进入运行循环。
        let initial = (self.view)(&self.state);
        initial.validate()?;
        check_mountable(&initial)?;
        let parts = ViewHostParts {
            theme: self.theme,
            state: self.state,
            view: self.view,
            update: self.update,
            app_scale: self.app_scale,
            reduced_motion: self.reduced_motion.unwrap_or(ReducedMotion::Full),
            clock: self.clock.unwrap_or_else(|| Arc::new(SystemClock::new())),
            initial,
            sender,
        };
        crate::adapter::view::run_view_window(parts)
    }
}

/// 宿主在开窗之前拆分出的运行时输入（适配层私有入口用；不进入公开 API）。
pub(crate) struct ViewHostParts<S: 'static, M: Clone + 'static> {
    pub(crate) theme: Theme,
    pub(crate) state: S,
    pub(crate) view: ViewFn<S, M>,
    pub(crate) update: UpdateFn<S, M>,
    pub(crate) app_scale: f32,
    pub(crate) reduced_motion: ReducedMotion,
    pub(crate) clock: Arc<dyn Clock + Send + Sync>,
    pub(crate) initial: Element<M>,
    pub(crate) sender: MessageSender<M>,
}

/// 一帧内消息批处理的统计（测试读回与调试用；不进入公开 API）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameStats {
    /// 本帧处理的消息总数（≤ [`MAX_MESSAGES_PER_FRAME`]）。
    pub(crate) messages: usize,
    /// 本帧处理的批数（每批结束一次 `view` + 校验 + 重建）。
    pub(crate) batches: usize,
    /// 本帧重建次数（等于批数；初始挂载不算）。
    pub(crate) rebuilds: usize,
    /// 本帧结束时仍在队列里、留到下一帧的消息数。
    pub(crate) remaining: usize,
}

/// 运行时核心（平台无关，crate 私有）：状态、视图/更新回调、消息邮箱、焦点/键盘/指针模型与
/// 当前挂载树的根元素。适配层的根视图持有一个 `Rc<RefCell<RuntimeCore>>`，在每帧开头调用
/// [`step`](Self::step) 处理消息与重建，再读取 [`current`](Self::current) 布局与绘制。
///
/// 设计决定：核心与适配层之间只通过 `Element<M>` 交换视图描述；`Box`/`Text` 的布局与绘制复用
/// 现有 Box 与排版/绘制路径（不在核心内重复一份几何）。后续子系统接入时在 `mount` 阶段按
/// `ElementNode::as_any().downcast_ref` 扩展节点类别，并按 `MountedNode` 的接口挂到同一帧管线上。
pub(crate) struct RuntimeCore<S: 'static, M: Clone + 'static> {
    state: Option<S>,
    view: ViewFn<S, M>,
    update: UpdateFn<S, M>,
    sender: MessageSender<M>,
    current: Option<Element<M>>,
    /// 窗口焦点模型（挂载的焦点目标/作用域由交互原语接入后注册；当前为空）。
    focus: FocusModel,
    /// 键盘分发器（IME > 浮层 > Tab > 控件本地键 > 上下文/全局快捷键；命令由运行时消费）。
    keys: KeyDispatcher,
    /// 指针状态机（hover/pressed/捕获/拖拽；命中由最终布局与有效裁剪驱动）。
    pointer: PointerModel,
    /// 减少动态效果（传给状态层/动效；当前没有状态层消费者时仍保存以便读回）。
    #[allow(dead_code)] // 状态层/过渡接入后消费；当前通过读回方法暴露。
    reduced_motion: ReducedMotion,
    /// 视图调用次数（每次挂载/重建一次；CPU 测试核对「每批一次 view」）。
    views: u64,
    /// 更新调用次数（每条消息一次 `update`）。
    updates: u64,
    /// `step` 调用次数（帧步进；初始挂载不算）。
    frames: u64,
}

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 由宿主拆分出的输入建立运行时核心（`initial` 已在开窗前校验并检查可挂载）。
    pub(crate) fn new(parts: ViewHostParts<S, M>) -> Self {
        Self {
            state: Some(parts.state),
            view: parts.view,
            update: parts.update,
            sender: parts.sender,
            current: Some(parts.initial),
            focus: FocusModel::new(),
            keys: KeyDispatcher::new(),
            pointer: PointerModel::new(),
            reduced_motion: parts.reduced_motion,
            views: 1,
            updates: 0,
            frames: 0,
        }
    }

    /// 消息句柄克隆（测试与异步回投用）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn sender(&self) -> MessageSender<M> {
        self.sender.clone()
    }

    /// 当前挂载树的根元素（`step` 之后读回，供适配层布局/绘制）。
    pub(crate) fn current(&self) -> Option<&Element<M>> {
        self.current.as_ref()
    }

    /// 当前应用状态（只读；测试读回）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn state(&self) -> Option<&S> {
        self.state.as_ref()
    }

    /// 取出应用状态（测试会话结束时把状态交还测试线程；之后核心不再使用）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn take_state(&mut self) -> Option<S> {
        self.state.take()
    }

    /// 减少动态效果设置。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn reduced_motion(&self) -> ReducedMotion {
        self.reduced_motion
    }

    /// 焦点模型只读访问（测试与后续焦点环绘制）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn focus_model(&self) -> &FocusModel {
        &self.focus
    }

    /// 指针模型只读访问（测试读回 hover/pressed/捕获状态）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn pointer_model(&self) -> &PointerModel {
        &self.pointer
    }

    /// 视图调用次数（初始挂载算第 1 次；每批消息后 +1）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn views(&self) -> u64 {
        self.views
    }

    /// `update` 调用次数（每条消息一次）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn updates(&self) -> u64 {
        self.updates
    }

    /// `step` 调用次数。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn frames(&self) -> u64 {
        self.frames
    }

    /// 进入一帧（由适配层在 `render` 开头调用）：帧内 `send` 不重复唤醒。
    pub(crate) fn begin_frame(&self) {
        self.sender.shared.begin_frame();
    }

    /// 结束一帧并返回是否仍有排队消息（适配层据此 `window.refresh()` 预约下一帧）。
    pub(crate) fn end_frame(&self) -> bool {
        self.sender.shared.end_frame()
    }

    /// 是否有待处理消息（帧调度与唤醒判断；当前测试与后续计时器调度消费）。
    #[allow(dead_code)]
    pub(crate) fn needs_frame(&self) -> bool {
        self.sender.pending() > 0
    }

    /// 下一个截止时间（过渡运行时 `next_deadline` 与计时器到期时间的最小值，绝对时刻）。
    ///
    /// 当前最小切片尚未有状态层/过渡/计时器消费者，恒为 `None`；接入时在这里汇总各子系统的
    /// `next_deadline(now)`（注入时钟的 `Duration` 口径）并返回最小值，适配层据此预约下一帧。
    #[allow(dead_code, clippy::unused_self)] // 帧调度扩展点：状态层/过渡/计时器接入后消费。
    pub(crate) fn next_deadline(&self, _now: Duration) -> Option<Duration> {
        None
    }

    /// 一帧的消息处理：按 FIFO 批处理——每批最多取到本帧剩余预算，逐条 `update`，批结束调用一次
    /// `view` + `validate` + 重建；批内（含 `update` 自投递）新入队的消息进入下一批，同帧继续直到
    /// 预算用尽或队列为空；`view` 校验/可挂载检查失败时返回 `Err`（旧树不再使用，宿主结束）。
    ///
    /// 布局与绘制不在这里做：适配层在一次 `render` 中调用本方法后，对最终 `current()` 只做一次
    /// 布局与绘制（同一帧多批只出一次画面）。
    #[allow(clippy::similar_names)] // `state` 与 `stats` 在同一段批处理里出现，名字接近但语义不同。
    pub(crate) fn step(&mut self, _now: Duration) -> Result<FrameStats, UiError> {
        self.frames += 1;
        let mut stats = FrameStats::default();
        loop {
            let budget = MAX_MESSAGES_PER_FRAME - stats.messages;
            if budget == 0 {
                break;
            }
            let batch = self.sender.shared.take_batch(budget);
            if batch.is_empty() {
                break;
            }
            stats.messages += batch.len();
            for message in batch {
                self.updates += 1;
                let state = self
                    .state
                    .as_mut()
                    .expect("运行时核心的状态在宿主结束前始终存在");
                let sender = self.sender.clone();
                (self.update)(state, message, &sender);
            }
            self.rebuild()?;
            stats.batches += 1;
            stats.rebuilds += 1;
        }
        stats.remaining = self.sender.pending();
        Ok(stats)
    }

    /// 重建一棵视图：`view(&S)` → `validate()` → 可挂载检查 → 替换当前根元素。
    ///
    /// 校验是挂载的事务边界：失败时不替换当前树并把 `Err` 交给宿主（宿主结束并返回错误）；
    /// 旧树的回调不会在新树里继续生效（新树是全新的 `Element`，适配层不缓存旧节点回调）。
    fn rebuild(&mut self) -> Result<(), UiError> {
        let element = {
            let state = self
                .state
                .as_ref()
                .expect("运行时核心的状态在宿主结束前始终存在");
            (self.view)(state)
        };
        self.views += 1;
        element.validate()?;
        check_mountable(&element)?;
        self.current = Some(element);
        Ok(())
    }

    /// 键盘事件入口（归一化后的平台无关按键）：经 `KeyDispatcher` 分发到焦点/键盘模型。
    ///
    /// 返回是否需要新的一帧（焦点变化或产生命令）；只移动焦点或消费按键但无可见变化时不请求帧。
    /// 命令消费（激活→`Pressable` 消息、roving、文本输入、滚动、浮层关闭、快捷键）由接入这些
    /// 子系统的节点注册表实现；当前没有目标/命令消费者，`KeyOutcome` 的焦点变化即全部反馈。
    pub(crate) fn handle_key(&mut self, event: KeyEvent, now: Duration) -> bool {
        let env = KeyEnvironment::new(ImeDisposition::Inactive, now);
        let outcome = self.keys.dispatch(&mut self.focus, event, &env);
        outcome.focus_change.is_some() || outcome.command.is_some()
    }

    /// 指针事件入口（命中已由适配层按最终布局与有效裁剪求成 `PointerHit`）：交给 `PointerModel`。
    ///
    /// 输出事件（hover/pressed/捕获/拖拽/激活/聚焦请求）由运行时消费；当前没有交互目标，
    /// 因此输出事件只用于决定是否请求一帧；`Pressable` 接入后在这里把 `Activate` 映射为消息。
    pub(crate) fn handle_pointer(&mut self, event: PointerEvent) -> bool {
        let outcome = self.pointer.handle(event);
        !outcome.events.is_empty()
    }

    /// 窗口失焦：清指针 hover/pressed/capture（`PointerModel::WindowBlur`）并返回是否请求帧。
    pub(crate) fn handle_window_blur(&mut self) -> bool {
        let outcome = self.pointer.handle(PointerEvent::WindowBlur);
        !outcome.events.is_empty()
    }

    /// 指针离开窗口：清 hover（`PointerEvent::Leave`）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn handle_pointer_leave(&mut self) -> bool {
        let outcome = self.pointer.handle(PointerEvent::Leave);
        !outcome.events.is_empty()
    }

    /// 测试/后续集成用：在核心的焦点模型里注册一个焦点目标（`Pressable` 挂载时会调用同一模型）。
    #[cfg(test)]
    pub(crate) fn focus_mut_for_tests(&mut self) -> &mut FocusModel {
        &mut self.focus
    }

    /// 测试用：把焦点设到某个目标（等价于适配层以指针来源点击聚焦的模型调用）。
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn focus_for_tests(
        &mut self,
        id: &crate::focus::FocusId,
        cause: crate::focus::FocusCause,
    ) -> bool {
        self.focus.focus(id, cause).ok().flatten().is_some()
    }
}

/// 检查根元素是否属于当前已接入挂载的节点类别（`Box`/`Text`）；其它节点类别报可读错误。
///
/// 这是分批接入的边界：并行任务（布局原语、交互原语、滚动、浮层、文本输入等）合入后，在这里
/// 增加对应 `as_any().downcast_ref` 分派与挂载逻辑；未接入的类别不会静默跳过，也不会被当作
/// 空白界面继续运行。
pub(crate) fn check_mountable<M: Clone + 'static>(element: &Element<M>) -> Result<(), UiError> {
    if element.as_box().is_some() || element.as_text().is_some() {
        return Ok(());
    }
    // 布局原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane）已接入 lowering：用探针叶工厂试降一次，
    // 能降成 Box 即说明类别已挂载；交互/滚动/浮层/文本输入等节点随后续批次在 layout::lower_element
    // 与运行时挂载表上扩展。未知类别返回含节点 kind 的可读错误，不静默跳过。
    let factory: crate::layout::TextLeafFactory =
        Arc::new(|_text: crate::typography::Text| -> Result<Arc<dyn crate::box_model::LeafMeasure>, UiError> {
            Ok(Arc::new(ProbeLeaf))
        });
    match crate::layout::lower_element(element, Some(&factory)) {
        Ok(_) => Ok(()),
        Err(error) => Err(UiError::new(format!(
            "运行时尚未接入元素节点类别 `{}`：当前可挂载 Box、Text 与布局原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane）；{}（交互/滚动/文本输入/浮层节点随后续批次接入）",
            element.node().kind(),
            error.message()
        ))),
    }
}

/// 探针叶：`check_mountable` 只判断类别能否 lower，不读取测量结果（真实测量用 `TextMeasure`）。
struct ProbeLeaf;

impl crate::box_model::LeafMeasure for ProbeLeaf {
    fn measure(
        &self,
        _constraints: crate::box_model::Constraints,
    ) -> crate::box_model::MeasureResult {
        crate::box_model::MeasureResult {
            size: crate::geometry::Size::default(),
            baseline: 0.0,
            has_baseline: false,
            intrinsic: crate::box_model::IntrinsicSize::default(),
            overflow: crate::box_model::Overflow::default(),
        }
    }
}

/// 视图描述缓存（预留给后续挂载树的身份对齐）：
///
/// 身份规则（component-runtime.md §4.4）：虚拟列表项用稳定 key `K`；绑定父层交互句柄的控件
/// （`TextInputState`/`ScrollState`/`SplitState`/`VirtualListState`/`ToastHostState`）按句柄身份；
/// 其余节点按「父身份 + 声明顺序」的路径。当前挂载树只有 `Box`/`Text` 叶子，没有短暂状态/焦点
/// 目标/句柄；接入交互原语时在本文件加 `MountedNode` 与身份路径表（`Vec` 稳定栈即可，使用
/// `Rc<RefCell<...>>` 让核心保持单线程）。本类型先作为接口占位：`identity_path` 预留了
/// 「父身份 + 子项序号」的字符串路径格式，供后续实现按同一规则比较。
#[allow(dead_code)] // 身份表接口占位：交互/布局/滚动节点合入后使用。
pub(crate) fn identity_path(parent: &str, index: usize) -> String {
    if parent.is_empty() {
        format!("/{index}")
    } else {
        format!("{parent}/{index}")
    }
}

#[cfg(test)]
mod tests {
    use std::any::Any;

    use super::*;
    use crate::box_model::Box as GelvBox;
    use crate::element::ElementNode;
    use crate::focus::{FocusTarget, Key, KeyEvent, PointerHit};
    use crate::geometry::Point;
    use crate::motion::ReducedMotion;
    use crate::time::SystemClock;
    use crate::typography::Text;

    fn test_theme() -> Theme {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
        let bundle = gelv_theme::ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    /// 用 Box 根构造一个测试核心，并返回核心与消息句柄。
    fn core_with<S: 'static, M: Clone + 'static>(
        state: S,
        view: impl Fn(&S) -> Element<M> + 'static,
        update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    ) -> (RuntimeCore<S, M>, MessageSender<M>) {
        let sender = MessageSender::new();
        let initial = view(&state);
        initial.validate().expect("测试初始视图必须有效");
        check_mountable(&initial).expect("测试根必须是 Box/Text");
        let parts = ViewHostParts {
            theme: test_theme(),
            state,
            view: Box::new(view),
            update: Box::new(update),
            app_scale: 1.0,
            reduced_motion: ReducedMotion::Full,
            clock: Arc::new(SystemClock::new()),
            initial,
            sender: sender.clone(),
        };
        (RuntimeCore::new(parts), sender)
    }

    /// 盒根视图（不依赖状态）。
    fn box_view<S>(_state: &S) -> Element<usize> {
        Element::from(GelvBox::new())
    }

    #[test]
    fn messages_are_fifo_one_rebuild_per_batch() {
        let log: std::rc::Rc<std::cell::RefCell<Vec<usize>>> =
            std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log_for_update = std::rc::Rc::clone(&log);
        let (mut core, sender) = core_with(0_usize, box_view::<usize>, move |state, message, _| {
            *state += 1;
            log_for_update.borrow_mut().push(message);
        });
        assert_eq!(core.views(), 1, "初始挂载算一次 view");
        sender.send(1);
        sender.send(2);
        sender.send(3);
        assert!(core.needs_frame());
        let stats = core.step(Duration::ZERO).expect("批处理成功");
        assert_eq!(stats.messages, 3);
        assert_eq!(stats.batches, 1);
        assert_eq!(stats.rebuilds, 1);
        assert_eq!(stats.remaining, 0);
        assert_eq!(*core.state().expect("状态存在"), 3);
        assert_eq!(*log.borrow(), vec![1, 2, 3], "批内按 FIFO 逐条 update");
        assert_eq!(core.updates(), 3);
        assert_eq!(core.views(), 2, "一批只重建一次（初始 + 本批）");
        assert_eq!(core.frames(), 1);
        assert!(!core.needs_frame());
    }

    #[test]
    fn messages_sent_during_update_enter_next_batch_in_same_frame() {
        let (mut core, sender) = core_with(
            0_usize,
            box_view::<usize>,
            |state, message: usize, sender| {
                *state += 1;
                if message > 0 {
                    sender.send(message - 1);
                }
            },
        );
        sender.send(3);
        let stats = core.step(Duration::ZERO).expect("批处理成功");
        assert_eq!(stats.messages, 4, "3 → 2 → 1 → 0 四条消息");
        assert_eq!(stats.batches, 4, "update 内新投递进入下一批，不递归");
        assert_eq!(stats.rebuilds, 4, "每批结束一次 view + 校验 + 重建");
        assert_eq!(stats.remaining, 0);
        assert_eq!(*core.state().expect("状态存在"), 4);
        assert_eq!(core.views(), 5);
        assert_eq!(core.updates(), 4);
        assert!(!core.needs_frame());
    }

    #[test]
    fn per_frame_limit_is_256_and_remainder_continues_next_frame() {
        let (mut core, sender) =
            core_with(0_usize, box_view::<usize>, |state, message: usize, _| {
                *state += message;
            });
        assert_eq!(MAX_MESSAGES_PER_FRAME, 256);
        for _ in 0..300 {
            sender.send(1);
        }
        let first = core.step(Duration::ZERO).expect("第一批处理");
        assert_eq!(first.messages, 256);
        assert_eq!(first.batches, 1);
        assert_eq!(first.remaining, 44);
        assert_eq!(*core.state().expect("状态存在"), 256);
        assert!(core.needs_frame());
        assert_eq!(core.views(), 2);
        let second = core.step(Duration::ZERO).expect("下一帧处理剩余");
        assert_eq!(second.messages, 44);
        assert_eq!(second.remaining, 0);
        assert_eq!(*core.state().expect("状态存在"), 300);
        assert_eq!(core.views(), 3);
        assert!(!core.needs_frame());
    }

    #[test]
    fn rebuild_diagnostic_ends_with_error_and_keeps_previous_tree() {
        let (mut core, sender) = core_with(
            0_usize,
            |state: &usize| -> Element<usize> {
                if *state == 0 {
                    Element::from(GelvBox::new())
                } else {
                    Element::diagnostic("重建诊断：视图非法")
                }
            },
            |state, _message, _| {
                *state = 1;
            },
        );
        sender.send(1);
        let error = core.step(Duration::ZERO).expect_err("重建诊断必须返回错误");
        assert!(error.message().contains("重建诊断"), "{}", error.message());
        assert!(
            core.current().expect("旧树仍在").as_box().is_some(),
            "校验是挂载的事务边界：失败的树不替换当前树"
        );
    }

    #[test]
    fn unsupported_node_kind_is_reported_not_skipped() {
        struct UnknownNode;
        impl<M: Clone + 'static> ElementNode<M> for UnknownNode {
            fn as_any(&self) -> &dyn Any {
                self
            }
            fn kind(&self) -> &'static str {
                "unknown-node"
            }
        }
        let element: Element<()> = Element::from_node(UnknownNode);
        let error = check_mountable(&element).expect_err("未接入节点类别必须报错");
        assert!(error.message().contains("unknown-node"));
        assert!(error.message().contains("尚未接入"));
        // Text 根可挂载。
        let text: Element<()> = Element::from(Text::body("正文"));
        assert!(check_mountable(&text).is_ok());
    }

    #[test]
    #[allow(clippy::assert_is_empty)]
    fn sender_from_threads_is_fifo_and_close_makes_send_a_noop() {
        let sender = MessageSender::<usize>::new();
        let worker = sender.clone();
        let handle = std::thread::spawn(move || {
            worker.send(1);
            worker.send(2);
            worker.send(3);
        });
        handle.join().expect("后台线程正常结束");
        assert_eq!(sender.pending(), 3, "跨线程入队保持顺序与数量");
        assert_eq!(sender.shared.take_batch(10), vec![1, 2, 3]);
        sender.close();
        sender.send(4);
        sender.clone().send(5);
        assert_eq!(sender.pending(), 0, "宿主结束后 send 是 no-op");
        assert!(sender.shared.take_batch(10).is_empty());
    }

    #[test]
    fn focus_targets_are_model_driven_and_survive_rebuild() {
        let (mut core, sender) = core_with(0_usize, box_view::<usize>, |state, _message, _| {
            *state += 1;
        });
        core.focus_mut_for_tests()
            .register_target(FocusTarget::new("a"));
        core.focus_mut_for_tests()
            .register_target(FocusTarget::new("b"));
        assert_eq!(core.focus_model().focused(), None);
        assert!(
            core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO),
            "Tab 移动焦点应请求一帧"
        );
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("a".to_string())
        );
        assert!(core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO));
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("b".to_string())
        );
        assert!(
            !core.handle_key(KeyEvent::press(Key::Character('x')), Duration::ZERO),
            "未被消费的字符键不请求帧"
        );
        // 重建（消息驱动）不重置焦点模型：FocusModel 归运行时核心所有，按稳定 FocusId 保留。
        sender.send(1);
        core.step(Duration::ZERO).expect("重建成功");
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("b".to_string())
        );
        // 焦点目标移除后模型回退（由 FocusModel::remove_target 负责）。
        let removed = core
            .focus_mut_for_tests()
            .remove_target(&crate::focus::FocusId::new("b"));
        assert!(removed.is_some(), "移除当前焦点目标应产生回退变化");
        assert_ne!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("b".to_string())
        );
    }

    #[test]
    fn pointer_model_hover_change_requests_frame_and_blur_is_harmless() {
        let (mut core, _sender) = core_with(0_usize, box_view::<usize>, |_state, _message, _| {});
        let position = Point::new(10.0, 12.0);
        assert!(
            !core.handle_pointer(PointerEvent::Move {
                position,
                hit: None,
            }),
            "没有命中目标时移动不请求帧"
        );
        assert!(
            core.handle_pointer(PointerEvent::Move {
                position,
                hit: Some(PointerHit::new("target-a")),
            }),
            "hover 目标变化应请求一帧"
        );
        assert_eq!(
            core.pointer_model()
                .hovered()
                .map(|t| t.as_str().to_owned()),
            Some("target-a".to_string())
        );
        let leave = core.handle_pointer_leave();
        assert!(leave, "离开窗口清 hover 应产生输出事件");
        assert_eq!(core.pointer_model().hovered(), None);
        assert!(!core.handle_window_blur(), "无事务时窗口失焦不请求帧");
    }

    #[test]
    fn reduced_motion_is_stored_and_no_deadline_yet() {
        let sender = MessageSender::<usize>::new();
        let initial = box_view::<usize>(&0);
        let parts = ViewHostParts {
            theme: test_theme(),
            state: 0_usize,
            view: Box::new(box_view::<usize>),
            update: Box::new(
                |_state: &mut usize, _message: usize, _sender: &MessageSender<usize>| {},
            ),
            app_scale: 1.0,
            reduced_motion: ReducedMotion::Reduced,
            clock: Arc::new(SystemClock::new()),
            initial,
            sender: sender.clone(),
        };
        let mut core = RuntimeCore::new(parts);
        assert_eq!(core.reduced_motion(), ReducedMotion::Reduced);
        assert_eq!(core.next_deadline(Duration::from_millis(7)), None);
        let stats = core
            .step(Duration::from_millis(7))
            .expect("空队列 step 成功");
        assert_eq!(stats.messages, 0);
        assert_eq!(stats.batches, 0);
        assert_eq!(stats.rebuilds, 0);
        assert_eq!(core.views(), 1, "空队列不重建");
    }

    #[test]
    fn identity_path_is_parent_plus_declaration_order() {
        assert_eq!(identity_path("", 0), "/0");
        assert_eq!(identity_path("/0", 2), "/0/2");
        assert_eq!(identity_path("/0/2", 1), "/0/2/1");
    }
}
