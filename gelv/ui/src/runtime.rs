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

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gelv_token::{Color, Length, Token};

use crate::box_model::{
    Box as GelvBox, Constraints, FillWeight, IntrinsicSize, LaidOutBox, LeafMeasure, MeasureResult,
    Overflow, SizeRule,
};
use crate::color::Srgb;
use crate::contract::{LayoutContext, TextSceneItem};
use crate::element::Element;
use crate::error::UiError;
use crate::focus::{
    ExpandStep, FocusCause, FocusId, FocusModel, FocusRole, FocusTarget, ImeDisposition, Key,
    KeyCommand, KeyDispatcher, KeyEnvironment, KeyEvent, KeyPhase, PointerEvent, PointerEventOut,
    PointerHit, PointerModel, PointerStyle, PointerTargetId, RovingFocus, ScopeId,
    TYPEAHEAD_WINDOW, TypeaheadBuffer,
};
use crate::geometry::{Point, Rect, Size};
use crate::icons::Icon;
use crate::image::{ImageIntrinsicKey, ImageNode, image_leaf_box};
use crate::interaction::{
    FocusScopeNode, InteractionState, InteractiveSemantics, PressableNode, ScopeSemantics,
    SemanticAttrs, SemanticWrapperNode, semantic_attrs_of,
};
use crate::layout::{
    self, AdaptiveNode, LayoutNodeKind, LowerHook, LowerStep, SplitDirection, SplitGeometry,
    SplitKey, SplitNode, TextLeafFactory,
};
use crate::metrics::UiScale;
use crate::motion::{Activity, ReducedMotion, StandardTransition, TransitionTokens};
use crate::overlays::{
    DismissReason, ModalNode, OverlayInfo, OverlayKey, OverlayState, PopupNode, ToastHostNode,
    ToastId, ToastInfo, TooltipNode,
};
use crate::overlays_wiring::{
    OverlayKind, OverlayWiring, ToastAnnouncement, ToastHit, collect_overlay_anchors,
    collect_overlay_declarations, nested_overlay_keys, overlay_content, overlay_content_keys,
    overlay_placeholder_box, overlay_scope_id, toast_action_rect, toast_close_rect, toast_item_key,
    wrap_overlay_anchor,
};
use crate::runtime_scroll::{
    ScrollAreaFrame, ScrollBarLayer, ScrollMount, ScrollRuntime, sanitize_viewport,
    scroll_chain_for_area, scroll_placeholder,
};
use crate::runtime_semantics::{self, BuiltSemantics, SemanticFrame};
use crate::scroll::{ScrollBarGeometry, ScrollBarPressOutcome, ScrollState};
use crate::scroll_wiring::{
    ScrollBarOverlaySpec, ScrollGeometry, geometry_for_state, scroll_line_step_dp,
};
use crate::semantics::{ActionOutcome, ActionRequest, NodeId, Role, Snapshot, ToggleState};
use crate::semantics_runtime::{
    SemanticAnnouncement, SemanticCommand, SemanticCommandSink, SemanticToastButton,
};
use crate::state as state_layer;
use crate::state::{FocusSource, InteractionEvent, StateLayer, StateSurface};
use crate::text_input::TextInputNode;
use crate::text_input_runtime::{
    NullTextInputHost, TextInputEnv, TextInputLayoutHost, TextInputOutcome, TextInputRuntime,
    TextInputSighting,
};
use crate::text_input_wiring::{ImeEvent, TextInputDisplay, TextInputHost, TextInputSemantics};
use crate::theme::Theme;
use crate::time::{Clock, SystemClock};
use crate::tokens;
use crate::typography::{Text, TextRole, TextTone, TextWrap};
use crate::virtual_list::{VirtualListLayout, VirtualListRuntime};

/// 每帧最多处理的消息条数（component-runtime.md §4.3 的固定上限：防止应用自激消息饿死渲染）。
///
/// 超过上限的消息留在同一队列里，下一帧继续按 FIFO 处理；一帧内可以处理多批（每批结束重建一次），
/// 但布局与绘制每帧只做一次（由适配层的根视图在一次 render 中完成）。
pub(crate) const MAX_MESSAGES_PER_FRAME: usize = 256;

/// 连续动画（活动指示、状态层权重过渡、浮层过渡、程序化滚动动画）的帧节奏：运行时有活动动画时每至多该
/// 间隔预约下一帧，静止后不预约任何帧。它是显示刷新的调度量子，不是用户可见动效时长；动效相位与时长
/// 仍只来自主题 `motion.*` token（活动指示用 `ProgressLoop` = `slow` + `linear`）。
pub(crate) const ANIMATION_FRAME_INTERVAL: Duration = Duration::from_millis(16);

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

    /// 取得可跨线程持有的“请求一帧”唤醒句柄（只复制宿主已安装的唤醒回调，不携带消息类型 M）。
    ///
    /// 供后台完成通知（如图像解码完成）使用：不增加消息、不改变帧内 `send` 的去重语义；
    /// 未安装唤醒回调或宿主已关闭时返回 `None`。
    pub(crate) fn frame_wake(&self) -> Option<FrameWake> {
        let wake = {
            let state = self
                .shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.closed {
                None
            } else {
                state.wake.clone()
            }
        };
        wake.map(FrameWake)
    }

    /// 当前排队但尚未处理的消息数（帧调度与测试读回）。
    pub(crate) fn pending(&self) -> usize {
        self.shared.pending()
    }
}

/// 可跨线程持有的“请求一帧”唤醒句柄（不携带消息类型 M；与 `MessageSender` 共用同一唤醒回调）。
#[derive(Clone)]
pub(crate) struct FrameWake(Arc<dyn Fn() + Send + Sync>);

impl FrameWake {
    /// 唤醒宿主的事件循环请求一帧（未阻塞、无消息投递；与 `send` 的唤醒走同一通道）。
    pub(crate) fn request(&self) {
        (self.0)();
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

/// 指针按下经浮层接线后的路由结果（适配层据此决定是否继续基础树/目标路由）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlayPointerDown {
    /// 没有浮层意图/遮挡：继续基础树目标命中与 PointerModel。
    Free,
    /// 被浮层外部点击/锚点切换/遮罩策略消费（唯一关闭消息已入队）。
    Consumed,
    /// 指针落在可接收输入的浮层（弹层内容/Toast 表面）上：已处理 Toast 按钮，不路由到基础树。
    Overlay,
    /// 模态遮罩拦截后台：不路由到基础树（后台 inert）。
    Background,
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

/// 一帧内最多重跑「求值 → lowering → 布局 → 状态层对账」的轮数。
///
/// 新挂载目标第一次对账才发现父层属性/焦点/悬停并改变公共快照时，需要在下一次求值把新快照交给内容闭包；
/// 正常情况两轮收敛，保留 4 轮上限防止内容闭包按状态自激（页面 `view`/`update` 不参与循环）。
pub(crate) const MAX_MOUNT_PASSES: usize = 4;

/// 焦点环描边宽度（dp）：取 `border.2`；环与控件之间的间隔取 `space.1`（2dp），间隔以
/// `color.focus.ringoffset` 填充，使焦点环在相邻表面上仍清晰分离。
const FOCUS_RING_WIDTH: Token<Length> = tokens::BORDER_2;
/// 焦点环与控件边界之间的间隔（dp）。
const FOCUS_RING_GAP: Token<Length> = tokens::SPACE_1;

/// 双击分隔条复位的最大按下间隔（与 Windows 默认双击时间同量级；注入时钟口径）。
const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);
/// 双击复位的最大按下位置偏移（dp）。
const DOUBLE_CLICK_DISTANCE: f64 = 4.0;

/// 目标类别：可激活的 `Pressable` 或 `SplitPane` 分隔条。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetKind {
    /// `Pressable`：内容闭包求值、激活消息、焦点目标与指针命中。
    Pressable,
    /// `SplitPane` 分隔条：可拖拽/键盘调整/双击复位的指针与焦点目标。
    SplitDivider,
}

/// `Pressable` 节点父层属性的快照（由 `target_state(&resting)` 取得）：状态层只表达短暂状态，
/// 这些持久/父层属性在每次对账时以 `Set*` 事件同步进状态机。
#[allow(clippy::struct_excessive_bools)] // 父层属性就是一组独立布尔/枚举开关，保留具名字段便于逐条对照。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParentAttrs {
    disabled: bool,
    loading: bool,
    selected: bool,
    invalid: bool,
    checked: ToggleState,
    expanded: bool,
}

impl ParentAttrs {
    /// 从「静止状态 + 父层属性」的公共快照读取父层属性。
    fn from_snapshot(snapshot: &InteractionState) -> Self {
        Self {
            disabled: snapshot.disabled(),
            loading: snapshot.loading(),
            selected: snapshot.selected(),
            invalid: snapshot.invalid(),
            checked: snapshot.checked(),
            expanded: snapshot.expanded(),
        }
    }
}

/// 交互目标在运行时身份表里的条目：稳定 ID、状态层、最近一次求值出的内容与挂载元数据。
struct TargetEntry<M: Clone + 'static> {
    key: String,
    access: Vec<LowerStep>,
    kind: TargetKind,
    focus_id: FocusId,
    pointer_id: PointerTargetId,
    layer: StateLayer,
    /// `Pressable` 最近一次求值的内容子树（`Element` 不可 Clone，由本条目拥有）。
    content: Option<Element<M>>,
    /// 最近一次求值使用的公共状态快照（与 `evaluate` 输入一致）。
    snapshot: InteractionState,
    /// 内容求值时的页面代次（页面重建后必须重新求值）。
    generation: u64,
    parent: ParentAttrs,
    parent_focus: Option<FocusId>,
    scope: Option<ScopeId>,
    split_key: Option<String>,
    attrs: SemanticAttrs,
    semantics: Option<InteractiveSemantics>,
    /// 本帧是否已挂载（来自选中的 Adaptive 方案且 lowered 节点在布局树中存在）。
    active: bool,
    /// lowering 时记录的 Box 子项索引路径（含 Adaptive 方案位）。
    box_path: Vec<usize>,
    /// 经 Adaptive 选择改写后的 laid 路径（仅活动目标有值）。
    laid_path: Option<Vec<usize>>,
    /// 内容根 `Box` 的背景 token（状态层叠画表面类型来源）与圆角 token（焦点环回退圆角）。
    background: Option<Token<Color>>,
    radius: Option<Token<Length>>,
    focus_radius: Option<Token<Length>>,
    focusable: bool,
    role: FocusRole,
    name: String,
    description: Option<String>,
    /// 已应用过 WindowBlur 的标记（窗口失焦期间不重复下发）。
    blurred_applied: bool,
    /// 所属 laid 树：None 为基础树；Some(key) 为该浮层声明的内容 laid 树（身份键前缀 overlay:<key>）。
    tree: Option<OverlayKey>,
    /// 本帧 lowering 顺序号（交互目标与文本输入共用计数器；浮层初始焦点按它取内容内首个可聚焦项）。
    order: u64,
}

/// `Adaptive` 节点记录：lowered 路径、方案存在位，以及布局后求出的选中方案位置与 laid 路径。
#[derive(Clone, Debug)]
struct AdaptiveRecord {
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    tree: Option<OverlayKey>,
    box_path: Vec<usize>,
    /// 元素身份路径（未选方案按其子路径 `origin/{position}` 隐藏语义子树）。
    origin: String,
    present: [bool; 3],
    selected_position: Option<usize>,
    laid_path: Option<Vec<usize>>,
}

/// lowering 时收集的 `SplitPane` 候选（布局后再求几何并激活）。
struct SplitCandidate {
    access: Vec<LowerStep>,
    box_path: Vec<usize>,
    /// 元素身份键（基础树 = 访问路径；浮层内容 = `overlay:<key>/` 前缀 + 内容内访问路径）。
    split_key: String,
    divider_name: String,
    draggable: bool,
    parent_scope: Option<ScopeId>,
    parent_focus: Option<FocusId>,
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    tree: Option<OverlayKey>,
}

/// 已布局的活动 `SplitPane` 运行记录（分隔条命中优先于窗格内容；拖拽/键盘/复位都基于这份几何）。
#[derive(Clone)]
struct SplitRuntime {
    key: String,
    target_key: String,
    access: Vec<LowerStep>,
    geometry: SplitGeometry,
    /// 分隔条命中矩形（窗口坐标；浮层内容内由内容局部裁剪矩形按宿主矩形 + 内边距平移）。
    divider_hit: Rect,
    /// 分隔条命中矩形的内容 laid 树局部坐标（浮层内容焦点环绘制用；基础树与 `divider_hit` 相同）。
    local_divider_hit: Rect,
    draggable: bool,
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    tree: Option<OverlayKey>,
}

/// 进行中的分隔条拖拽：捕获由 `PointerModel` 持有，这里记录抓取偏移与目标身份。
#[derive(Clone)]
struct SplitDrag {
    split_key: String,
    pointer_id: PointerTargetId,
    access: Vec<LowerStep>,
    grab_offset: f64,
    /// 所属 laid 树（`with_split_in` 按它选内容根；基础树为 None）。
    tree: Option<OverlayKey>,
}

/// 焦点作用域条目（`FocusScopeNode` 的挂载描述与模型同步状态）。
struct ScopeEntry {
    key: String,
    id: ScopeId,
    parent: Option<ScopeId>,
    roving: Option<RovingFocus>,
    trap: bool,
    focus_ring: Option<Token<Length>>,
    role: Option<Role>,
    name: Option<String>,
    description: Option<String>,
    attrs: SemanticAttrs,
    semantics: ScopeSemantics,
    box_path: Vec<usize>,
    active: bool,
    /// 该 trap 作用域是否已通过 `open_scope` 打开（新挂载 → 打开；消失 → 关闭归还）。
    trap_open: bool,
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    tree: Option<OverlayKey>,
}

/// 语义挂载记录类别：构建语义树（与后续文本输入/图像/浮层接线）所需的全部语义来源描述。
#[allow(dead_code)]
// 语义记录字段供测试与后续图像/浮层/文本输入接线读回；当前由几何映射消费 rect/key。
#[derive(Clone, Debug)]
pub(crate) enum SemanticRecordKind {
    /// `Pressable` 节点的语义描述（动作/状态/焦点角色）。
    Pressable(InteractiveSemantics),
    /// `FocusScope` 组的语义描述。
    Scope(ScopeSemantics),
    /// 仅带语义附着的元素（无交互角色）。
    Attrs,
    /// 分隔条（名称来自 `AccessibleName`）。
    Divider(String),
    /// `Text` 静态节点：`Heading` 或 `Text`，名称是文本内容（空/仅空白文本不记录）。
    Text {
        /// 语义角色（`Role::Heading` 或 `Role::Text`）。
        role: Role,
        /// 文本内容（可访问名称）。
        name: String,
    },
    /// `Image` 节点（根或布局叶）：`alt` 与装饰性声明（语义树据此决定是否建 `Role::Image` 节点）。
    Image {
        /// 信息性 alt（非空）；装饰性或无 alt 时为 `None`。
        name: Option<String>,
        /// 是否声明为装饰性（对辅助技术隐藏）。
        decorative: bool,
    },
    /// 文本输入（role/value/选区/只读/禁用/无效/SetValue 可用性；由 `text_input_runtime::semantics` 生成）。
    TextInput(TextInputSemantics),
}

/// 语义挂载记录（身份路径、类别与合并后的附着属性）。
#[allow(dead_code)] // 见 `SemanticRecordKind`。
#[derive(Clone, Debug)]
pub(crate) struct SemanticRecord {
    pub(crate) key: String,
    pub(crate) kind: SemanticRecordKind,
    pub(crate) attrs: SemanticAttrs,
    pub(crate) box_path: Vec<usize>,
    pub(crate) laid_path: Option<Vec<usize>>,
    /// 最终布局几何（dp，border box 已按有效裁剪与视口裁掉；被裁光/未布局为 `None`）。供 bounds 物理像素映射。
    pub(crate) rect: Option<Rect>,
}

/// 状态层叠画的颜色与几何（dp）：只画在目标内容根表面之后、文本之前。
#[derive(Clone, Copy, Debug)]
pub(crate) struct StateOverlay {
    pub(crate) rect: Rect,
    pub(crate) radius_dp: f64,
    pub(crate) color: Srgb,
}

/// 运行时驱动的活动指示动画种类：由 `Box`/`Frame` 的 `Activity` 声明决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MotionPaintKind {
    /// Spinner：盒内接圆上旋转的强调弧（静态轨道环/中心点由组件盒子绘制）。
    Spinner,
    /// Progress 不定进度：盒为轨道矩形，重绘轨道底色并滑动一段强调色（覆盖静态分段）。
    Indeterminate,
}

/// 活动指示的绘制项（dp）：布局后由运行时从 laid 树收集（基础树为窗口坐标，浮层内容为内容局部坐标），
/// 相位由注入时钟与 `ProgressLoop` token 计算；减少动态效果下相位固定为 0 的静态表达且不请求帧。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MotionPaintItem {
    pub(crate) kind: MotionPaintKind,
    /// 所在盒子的 border box（dp）。
    pub(crate) rect: Rect,
    /// 有效裁剪（dp；祖先裁剪 ∩ 自身 clip）；绘制被限制在该矩形内。
    pub(crate) clip: Option<Rect>,
    /// 盒子夹取后的圆角（dp；不定进度轨道用）。
    pub(crate) radius_dp: f64,
    /// 边框线宽（dp；Spinner 弧宽取它）。
    pub(crate) border_dp: f64,
    /// 轨道底色（不定进度重绘轨道时用；取盒子背景色）。
    pub(crate) track: Option<Srgb>,
    /// 强调色（Spinner 弧 / 不定进度段）。
    pub(crate) color: Srgb,
    /// 0..=1 的循环相位（减少动态效果下为 0）。
    pub(crate) phase: f64,
}

/// 窗口级焦点环（在基础树与文本之后、所有裁剪之外绘制）：矩形为控件 border box（dp）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct FocusRingPaint {
    pub(crate) rect: Rect,
    pub(crate) radius_dp: f64,
    pub(crate) color: Srgb,
    pub(crate) width_dp: f64,
    pub(crate) gap_dp: f64,
}

/// 测试扩展 `ViewGeometry` 读回的元素几何条目（crate 内）：元素身份路径、类别与当前帧 laid 路径。
///
/// `path` 采用运行时身份路径（根 `/`；布局/Box 子项 `/0`、`/0/1`；`Pressable`/`FocusScope` 内容下降
/// `/c`；`SplitPane` 的合成视觉分隔条为 `<split-key>#divider`，与运行时身份表中分隔条的键一致）。
/// `laid_path` 是经 Adaptive 选中方案改写后的 laid 子树索引路径；捕获层用它取 `LaidOutBox` 的最终几何。
#[derive(Clone, Debug)]
pub(crate) struct GeometryNode {
    pub(crate) path: String,
    pub(crate) kind: GeometryNodeKind,
    pub(crate) laid_path: Vec<usize>,
}

/// `ViewGeometry` 读回的节点类别（捕获层映射到公开 `testing::ViewNodeKind`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GeometryNodeKind {
    /// Box 与布局/交互原语（语义包装透明，归入被包装元素）。
    Box,
    /// `Text` 原语叶（排版测量出的盒、基线与裁剪）。
    Text,
    /// `SplitPane` 的合成视觉分隔条（非元素子项）。
    Divider,
    /// `ImageView` 图像叶（lowering 后的图像盒；`ViewNodeKind::Image`）。
    Image,
    /// `IconGlyph` 图标字形节点（lowering 后的图标盒；`ViewNodeKind::Icon`）。
    Icon,
    /// `ScrollArea` 滚动区域占位盒（`ViewNodeKind::Scroll`；内容子树按 laid 子项 0 继续）。
    Scroll,
}

/// 一个低层图标元素的绘制项（platform 无关）：图标、最终布局盒（dp）、解析后的 tone 颜色与有效裁剪。
#[derive(Clone, Debug)]
pub(crate) struct IconPaintItem {
    /// 元素身份路径键（基础树元素路径或浮层内容叶的 overlay:<key>/... 前缀键；绘制不消费，几何读回用）。
    pub(crate) key: String,
    /// 图标标识（闭集）。
    pub(crate) icon: Icon,
    /// 图标槽布局盒（dp；即 `IconGlyph` 占位盒的最终 border box，布局后取）。
    pub(crate) rect: Rect,
    /// 从主题 `TextTone` → `color.text.*` 解析出的 sRGB（与文字同一口径）。
    pub(crate) color: Srgb,
    /// 祖先裁剪（dp）；绘制时按此矩形裁剪（`None` 不裁剪）。
    pub(crate) clip: Option<Rect>,
}

/// 信息性图标（`accessible_name` 设置）的语义记录：角色固定 `Role::Image`、名称来自可访问名称。
/// 与 `SemanticRecord` 分列表保存，避免与语义树构建（runtime-uia）正在写的主记录结构交叉；
/// 语义树构建器应把每条记录作为不可聚焦、无动作的 Image 节点（名称、附着属性、相对 id/路径）并入语义树。
#[allow(dead_code)] // 语义树构建（runtime-uia）随后续任务消费。
#[derive(Clone, Debug)]
pub(crate) struct IconSemanticRecord {
    /// 元素身份路径键（与 `access_key` 同规则；语义相对 id/作用域前缀由构建器处理）。
    pub(crate) key: String,
    /// 语义角色：固定 `Role::Image`。
    pub(crate) role: Role,
    /// 可访问名称（`IconGlyph::accessible_name`；不从图标登记名推断）。
    pub(crate) name: String,
    /// 合并后的语义附着属性（外层 `Element::semantic_id`/关系等）。
    pub(crate) attrs: SemanticAttrs,
    /// lowering 的 Box 子项路径。
    pub(crate) box_path: Vec<usize>,
    /// 布局后的 laid 路径（供构建器按最终几何建节点）。
    pub(crate) laid_path: Option<Vec<usize>>,
    /// 图标槽最终 border box（dp；语义 bounds 的几何来源）。
    pub(crate) rect: Rect,
}

/// 每帧 lowering 捕获的低层图标元素记录（布局前；布局后解析为绘制项与语义记录）。
#[derive(Clone, Debug)]
struct IconRecord {
    key: String,
    icon: Icon,
    tone: TextTone,
    decorative: bool,
    name: Option<String>,
    attrs: SemanticAttrs,
    box_path: Vec<usize>,
}

/// 文本输入 lowering 收集记录（每帧收集；布局后按 Adaptive 选择过滤为活动节点）。
struct InputSighting<M: Clone + 'static> {
    key: String,
    box_path: Vec<usize>,
    parent_focus: Option<FocusId>,
    scope: Option<ScopeId>,
    sighting: TextInputSighting<M>,
    /// lowering 顺序号（与 Pressable 目标共用；浮层初始焦点按它取首个可聚焦项）。
    order: u64,
}

/// 本帧活动的文本输入：稳定 id、布局几何与裁剪（供命中、焦点、场景与事件路由）。
#[derive(Clone)]
struct ActiveTextInput {
    key: String,
    box_path: Vec<usize>,
    laid_path: Vec<usize>,
    owner: u64,
    focus_id: FocusId,
    pointer_id: PointerTargetId,
    disabled: bool,
    parent_focus: Option<FocusId>,
    scope: Option<ScopeId>,
    /// 所属 laid 树：None 基础树；Some(key) 浮层内容 laid 树（此时 origin/clip 是内容 laid 树局部坐标，
    /// 窗口坐标在查询时按宿主矩形 + 表面内边距换算）。
    tree: Option<OverlayKey>,
    /// lowering 顺序号（与 Pressable 目标共用；浮层初始焦点按它取首个可聚焦项）。
    order: u64,
    origin: Point,
    content_width: f64,
    /// 输入自身的最终内容盒（窗口坐标，已投影布局；不含祖先裁剪）：焦点滚入按它判断光标是否被输入自身裁剪。
    content: Rect,
    clip: Rect,
}

/// 一帧的文本输入场景项（dp；适配层按它排版文本并叠画光标/选区/组字下划线）。
#[derive(Clone)]
#[allow(clippy::struct_excessive_bools)] // focused/disabled/multiline 是独立可同时成立的场景属性。
pub(crate) struct TextInputPlacement {
    /// 内容区原点（窗口 dp）。
    pub(crate) origin: Point,
    /// 内容区宽度（dp；文本换行与几何的可用宽度）。
    pub(crate) content_width: f64,
    /// 文本/叠加层的裁剪矩形（内容区 ∩ 有效裁剪，窗口 dp）。
    pub(crate) clip: Rect,
    /// 文本排版角色。
    pub(crate) role: TextRole,
    /// 文本语义 tone（占位符改用禁用色 tone，由适配层决定）。
    pub(crate) tone: TextTone,
    /// 是否多行（换行策略与段落保留）。
    pub(crate) multiline: bool,
    /// 占位文字。
    pub(crate) placeholder: Option<String>,
    /// 显示快照（含 preedit 替换、显示光标与显示选区）。
    pub(crate) display: TextInputDisplay,
    /// 已提交文本是否为空（与 `display` 共同决定占位符是否显示）。
    pub(crate) committed_empty: bool,
    /// 当前是否聚焦（光标可见性来源）。
    pub(crate) focused: bool,
    /// 是否禁用（禁用不画光标、不接事件）。
    pub(crate) disabled: bool,
}

/// 当前聚焦文本输入的实时快照（IME 适配层查询与候选框定位用；显示文本含 preedit）。
pub(crate) struct FocusedTextInput {
    /// 显示快照。
    pub(crate) display: TextInputDisplay,
    /// 已提交文本的选区（组字时以显示光标折叠表示）。
    pub(crate) selection: crate::text_input::Selection,
    /// 只读（IME 不接受组字）。
    pub(crate) read_only: bool,
    /// 禁用。
    pub(crate) disabled: bool,
    /// 是否多行。
    pub(crate) multiline: bool,
    /// 排版角色。
    pub(crate) role: TextRole,
    /// 语义 tone。
    pub(crate) tone: TextTone,
    /// 内容区原点（窗口 dp）。
    pub(crate) origin: Point,
    /// 内容区宽度（dp）。
    pub(crate) content_width: f64,
}

/// 浮层内容里的一条文本输入解析结果（布局后、resolve_text_inputs 前）：sighting、相对内容 laid 树的路径
/// 与内容局部几何（origin/clip 相对内容原点）。
struct OverlayInputRecord<M: Clone + 'static> {
    record: InputSighting<M>,
    laid_path: Vec<usize>,
    origin: Point,
    content_width: f64,
    /// 内容局部的内容盒（输入自身最终盒的高度供焦点滚入判定；浮层内容输入不参与基础树滚入）。
    content: Rect,
    clip: Rect,
}

/// 浮层内容里的一条图像叶（内容 laid 树局部坐标）：身份键带 overlay 前缀；适配层/运行时按宿主浮层
/// 矩形 + 表面内边距换算成窗口坐标后交给 ImageStage 解码/绘制。
struct OverlayContentImage<M: Clone + 'static> {
    key: String,
    node: ImageNode<M>,
    rect: Rect,
    clip: Option<Rect>,
}

/// 浮层内容布局结果：内容构建中间项、总尺寸（含表面内边距）、嵌套浮层的局部锚点（声明键 → (父浮层键,
/// 父浮层内容局部坐标矩形)）与内容内信息性图标语义记录（几何为内容局部坐标）。
struct OverlayContentLayout<M: Clone + 'static> {
    builds: Vec<OverlayContentBuild<M>>,
    sizes: BTreeMap<OverlayKey, Size>,
    nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)>,
    icon_semantics: Vec<IconSemanticRecord>,
    /// 浮层内容里的虚拟列表布局后是否需要再跑一轮「求值 → 布局」（视口/高度/待修正请求变化）。
    virtual_reeval: bool,
}

/// 浮层内容布局中间结果（目标已解析；状态层/焦点环在 reconcile_layers 之后按最新权重构建）。
struct OverlayContentBuild<M: Clone + 'static> {
    key: OverlayKey,
    laid: LaidOutBox,
    targets: Vec<String>,
    text_items: Vec<TextSceneItem>,
    hit_targets: HashMap<Vec<usize>, PointerTargetId>,
    inner_size: Size,
    /// 内容里的图像叶（内容局部坐标；宿主位置已知时另生成窗口坐标的 Stage 项）。
    images: Vec<OverlayContentImage<M>>,
    /// 内容里解析好的图标绘制项（内容局部坐标）。
    icons: Vec<IconPaintItem>,
    /// 内容里解析好的文本输入（resolve_text_inputs 消费后成为活动挂载）。
    inputs: Vec<OverlayInputRecord<M>>,
    /// 内容元素几何（身份路径 → 内容局部 border box）。
    geometry: Vec<(String, Rect)>,
    /// 内容里 ScrollArea 的本地帧/滚动条（内容 laid 树局部坐标）与对应挂载（布局帧按宿主已定位时换算
    /// 为窗口坐标并入全局滚动帧/挂载表；未定位时本帧不挂载）。
    scroll_frames: Vec<ScrollAreaFrame>,
    scroll_bars_local: Vec<ScrollBarLayer>,
    scroll_mounts: Vec<ScrollMount<M>>,
    /// 内容内 SplitPane 的运行记录（几何已按宿主矩形 + 内边距平移为窗口坐标；`local_divider_hit` 为内容
    /// 局部命中矩形供焦点环绘制）。
    splits: Vec<SplitRuntime>,
}

/// 单个浮层内容（Popup/Modal）的 laid 场景：内容树原点为内容原点 (0,0)，绘制时按浮层内矩形平移。
#[derive(Clone)]
pub(crate) struct OverlayContentScene {
    pub(crate) laid: LaidOutBox,
    pub(crate) overlays: Vec<StateOverlay>,
    pub(crate) focus_ring: Option<FocusRingPaint>,
    pub(crate) text_items: Vec<TextSceneItem>,
    /// 内容 laid 路径 → 交互目标（该浮层内容树里活动的 Pressable 与文本输入）。
    pub(crate) hit_targets: HashMap<Vec<usize>, PointerTargetId>,
    /// 内容里的图标绘制项（内容 laid 树局部坐标，随内容内边距平移后绘制）。
    pub(crate) icons: Vec<IconPaintItem>,
    /// 内容内图像叶的身份键（ImageStage 按精确键集合在浮层层序里绘制；盒/裁剪由 Stage 持有）。
    pub(crate) image_keys: Vec<String>,
    /// 内容里的文本输入场景项（origin/clip 为内容 laid 树局部坐标；适配层按浮层内矩形平移）。
    pub(crate) text_inputs: Vec<TextInputPlacement>,
    /// 内容元素几何读回（元素树身份路径 → 内容 laid 树局部 border box；适配层捕获时按宿主矩形 +
    /// 表面内边距换算为窗口坐标并入 ViewGeometry::overlays，供 gallery/验收读取内容内元素几何）。
    pub(crate) geometry: Vec<(String, Rect)>,
    /// 内容内 ScrollArea 的滚动条绘制层（窗口坐标；宿主已定位时在内容层序里绘制）。
    pub(crate) scroll_bars: Vec<ScrollBarLayer>,
    /// 内容内的活动指示绘制项（内容 laid 树局部坐标；随内容内边距平移后绘制）。
    pub(crate) motion_items: Vec<MotionPaintItem>,
    /// 内容尺寸（不含表面内边距；适配层可用于内层绘制区域校验/测试读回）。
    #[allow(dead_code)]
    pub(crate) inner_size: Size,
}

/// 一帧的挂载结果：布局树、状态层/焦点环叠画、文本项与命中映射（platform 无关，适配层只读它绘制）。
pub(crate) struct FrameScene {
    pub(crate) laid: LaidOutBox,
    pub(crate) overlays: Vec<StateOverlay>,
    pub(crate) focus_ring: Option<FocusRingPaint>,
    /// 低层图标元素绘制项（在基础场景与状态层之后、文本之前绘制；尊重祖先裁剪）。
    pub(crate) icon_items: Vec<IconPaintItem>,
    /// 活动指示绘制项（基础场景窗口坐标；在状态层之后、图标与文本之前绘制；尊重有效裁剪）。
    pub(crate) motion_items: Vec<MotionPaintItem>,
    pub(crate) text_items: Vec<TextSceneItem>,
    /// 按元素身份路径排列的几何索引（`ViewGeometry` 读回；只含当前帧挂载/选中的节点）。
    pub(crate) geometry: Vec<GeometryNode>,
    /// 本帧活动的文本输入（按 lowering 顺序；文本排版与光标/选区叠加由适配层绘制）。
    pub(crate) text_inputs: Vec<TextInputPlacement>,
    /// laid 路径 → 交互目标（只含活动的 `Pressable`；分隔条按 `divider_hit` 优先命中）。
    hit_targets: HashMap<Vec<usize>, PointerTargetId>,
    splits: Vec<SplitRuntime>,
    /// 滚动条 overlay 绘制数据（预序：外层在前、内层在后；适配层追加在文本项之后绘制）。
    pub(crate) scroll_bars: Vec<ScrollBarLayer>,
    /// 浮层内容 laid 场景（按声明键；运行时在同一挂载管线里 lowering/布局，适配层据此绘制与命中）。
    pub(crate) overlay_contents: BTreeMap<OverlayKey, OverlayContentScene>,
    /// 浮层内容总尺寸（内容 + 表面内边距；position_for 的测定尺寸）。
    pub(crate) overlay_content_sizes: BTreeMap<OverlayKey, Size>,
    /// 嵌套在浮层内容里的浮层触发者局部锚点：嵌套声明键 → (父浮层键, 父内容局部坐标矩形)。
    /// 适配层按父浮层在宿主里的窗口矩形 + 表面内边距把它换算成窗口坐标后并入 sync_declarations 的锚点表。
    pub(crate) overlay_nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)>,
}

/// 布局内图像叶的每帧场景项：身份路径、节点快照（来源/适合/圆角/回调/alt/装饰）与布局确定的盒子。
///
/// 由 `layout_frame` 在 lowering → 布局后按最终 laid 路径收集（Adaptive 只保留选中方案内的图像叶），
/// 适配层据此用每窗口 `ImageStage` 对账、轮询并绘制；图像不参与命中/焦点/状态层（不可聚焦、
/// 不接收指针），但作为 `SemanticRecordKind::Image` 进入 `semantic_records`（alt/装饰性供
/// `m4-uia` 的语义树构建消费：信息性 → `Role::Image` + alt 名称，装饰性隐藏）。
#[derive(Clone)]
pub(crate) struct FrameImageItem<M: Clone + 'static> {
    /// 元素身份路径（`access_key`，如 `/0/c`）。
    pub(crate) key: String,
    /// 节点快照（含 on_load/on_error 回调消息、alt 与 decorative）。
    pub(crate) node: ImageNode<M>,
    /// 布局确定的 border box（dp）。
    pub(crate) border_box: Rect,
    /// 祖先/自身有效裁剪（dp）；None 不裁剪。
    pub(crate) clip: Option<Rect>,
}

/// lowering 收集的一条图像叶记录（布局前）：身份路径、节点快照与 lowered Box 路径。
struct ImageLeafRecord<M: Clone + 'static> {
    key: String,
    node: ImageNode<M>,
    box_path: Vec<usize>,
}

/// 交互挂载的持久状态（跨帧/跨重建按身份保留）：目标状态层、作用域、Adaptive/Split 记录与语义记录。
struct MountState<M: Clone + 'static> {
    targets: BTreeMap<String, TargetEntry<M>>,
    scopes: BTreeMap<String, ScopeEntry>,
    adaptives: Vec<AdaptiveRecord>,
    split_candidates: Vec<SplitCandidate>,
    /// 本轮 lowering 收集的图像叶记录（布局后翻译为 `FrameImageItem`）。
    images: Vec<ImageLeafRecord<M>>,
    seen_targets: Vec<String>,
    seen_scopes: Vec<String>,
    /// 每帧 lowering 重新收集的「身份路径 → 合并语义属性」。
    semantics: BTreeMap<String, SemanticAttrs>,
    /// 每帧 lowering 重新收集的「身份路径 → lowered Box 路径」（语义附着容器几何）。
    semantic_paths: BTreeMap<String, Vec<usize>>,
    /// 上帧挂载后导出的语义记录（供 m4-uia 与单元测试读回）。
    semantic_records: Vec<SemanticRecord>,
    /// 本帧 lowering 捕获的低层图标元素（每轮 begin_pass 清空，布局后解析为绘制项）。
    icons: Vec<IconRecord>,
    /// 信息性图标语义记录（独立于 `semantic_records`；装饰性图标不在此列）。
    icon_semantic_records: Vec<IconSemanticRecord>,
    /// 布局/挂载诊断（例如 SplitPane 最小和溢出）；出现时同样以 `UiError` 结束宿主，不静默。
    diagnostics: Vec<String>,
    split_drag: Option<SplitDrag>,
    last_divider_press: Option<(String, Duration, Point)>,
    /// 本轮 lowering 收集的滚动挂载元数据（预序；布局后由运行时取走并解析成帧/滚动条数据）。
    scroll_mounts: Vec<ScrollMount<M>>,
    /// 文本输入运行时（句柄绑定、owner、控制器与焦点标记；跨帧/跨重建保留）。
    text_inputs: TextInputRuntime<M>,
    /// 每帧 lowering 收集的文本输入 sightings（布局后解析为活动节点）。
    input_sightings: Vec<InputSighting<M>>,
    /// 本轮 lowering 的交互顺序计数器（Pressable 目标与 TextInput 共用；begin_pass 归零）。
    lower_order: u64,
    /// 本帧活动的文本输入（已解析 laid 路径/几何；命中/焦点/场景/事件路由共用）。
    text_input_places: Vec<ActiveTextInput>,
    /// 已注册到焦点模型的文本输入焦点目标（卸载时移除）。
    text_input_focus_ids: Vec<FocusId>,
    /// 每个文本输入 owner 的当前内容宽度（事件处理时构造几何宿主用）。
    text_input_widths: BTreeMap<u64, f64>,
    /// 多行文本输入的内部纵向滚动句柄（按 owner；内容超过可见行上限/固定行数时承载内部滚动）。
    text_input_scroll: BTreeMap<u64, ScrollState>,
    /// 多行文本输入内部滚动自然内容高度缓存：owner → (显示文本, 内容宽度, 自然高度 dp, 上次观察到的
    /// 光标偏移, 上一次是否聚焦)。光标偏移与聚焦状态单独记录是为了让纯光标移动（Ctrl+End、方向键、
    /// 点击定位等文本/宽度不变的情况）与聚焦进入（焦点落到末尾等已隐藏光标）也触发内部滚入。
    text_input_metrics: BTreeMap<u64, (String, f64, f64, usize, bool)>,
    /// 正在拖拽选区的文本输入 owner（按下时设置；释放/取消清除）。
    text_input_drag: Option<u64>,
    /// 虚拟列表内核表（按列表身份路径键控；跨帧保留活动/选中 key 与稳定 id 映射，帧内由 evaluate_live 求值、
    /// lowering/几何/语义/定位复用节点上的实现项缓存）。
    virtual_lists: BTreeMap<String, Box<dyn VirtualListRuntime<M>>>,
    /// 虚拟列表身份路径 →（逻辑项稳定 id → 占位盒 laid 子项下标）：语义记录把 `/@id` 还原为 Box 路径用。
    virtual_positions: BTreeMap<String, BTreeMap<usize, usize>>,
    /// 本轮 lowering 见到的虚拟列表身份路径（清理已卸载内核）。
    seen_virtual: Vec<String>,
    /// evaluate_live 求值虚拟列表时的运行时诊断（例如重复 key），由下一轮 layout_frame 以 `UiError` 结束宿主。
    virtual_error: Option<String>,
}

impl<M: Clone + 'static> MountState<M> {
    /// 新建空挂载状态。
    fn new() -> Self {
        Self {
            targets: BTreeMap::new(),
            scopes: BTreeMap::new(),
            adaptives: Vec::new(),
            split_candidates: Vec::new(),
            images: Vec::new(),
            seen_targets: Vec::new(),
            seen_scopes: Vec::new(),
            semantics: BTreeMap::new(),
            semantic_paths: BTreeMap::new(),
            semantic_records: Vec::new(),
            icons: Vec::new(),
            icon_semantic_records: Vec::new(),
            diagnostics: Vec::new(),
            split_drag: None,
            last_divider_press: None,
            scroll_mounts: Vec::new(),
            text_inputs: TextInputRuntime::new(),
            input_sightings: Vec::new(),
            lower_order: 0,
            text_input_places: Vec::new(),
            text_input_focus_ids: Vec::new(),
            text_input_widths: BTreeMap::new(),
            text_input_scroll: BTreeMap::new(),
            text_input_metrics: BTreeMap::new(),
            text_input_drag: None,
            virtual_lists: BTreeMap::new(),
            virtual_positions: BTreeMap::new(),
            seen_virtual: Vec::new(),
            virtual_error: None,
        }
    }

    /// 新一轮「求值 → lowering → 布局」开始：清掉逐帧的候选与活动标记（身份表与状态层保留）。
    fn begin_pass(&mut self) {
        for entry in self.targets.values_mut() {
            entry.active = false;
            entry.laid_path = None;
        }
        for scope in self.scopes.values_mut() {
            scope.active = false;
        }
        self.adaptives.clear();
        self.split_candidates.clear();
        self.images.clear();
        self.seen_targets.clear();
        self.seen_scopes.clear();
        self.semantics.clear();
        self.scroll_mounts.clear();
        self.semantic_paths.clear();
        self.icons.clear();
        self.icon_semantic_records.clear();
        self.input_sightings.clear();
        self.seen_virtual.clear();
        self.virtual_positions.clear();

        self.lower_order = 0;
    }

    /// 取下一个 lowering 顺序号（每帧从 0 递增；交互目标与文本输入共用同一计数器）。
    fn next_lower_order(&mut self) -> u64 {
        let order = self.lower_order;
        self.lower_order = self.lower_order.wrapping_add(1);
        order
    }
}

/// 元素身份路径 → 稳定字符串（根为空路径 `/`；子项 `/0`、内容下降 `/c`）。
fn access_key(access: &[LowerStep]) -> String {
    if access.is_empty() {
        return "/".to_owned();
    }
    let mut key = String::new();
    for step in access {
        match step {
            LowerStep::Child(index) => {
                key.push('/');
                key.push_str(&index.to_string());
            }
            LowerStep::Content => key.push_str("/c"),
            LowerStep::ItemId(id) => {
                key.push_str("/@");
                key.push_str(&id.to_string());
            }
        }
    }
    key
}

/// 由元素身份路径找它所属的虚拟列表实现项：返回（列表身份路径, 项稳定 id）。按最长匹配的列表身份前缀，
/// 因此嵌套虚拟列表的内层项优先归内层列表；路径不在任何虚拟列表实现项内时返回 `None`。
fn virtual_item_at_key<M: Clone + 'static>(
    kernels: &BTreeMap<String, Box<dyn VirtualListRuntime<M>>>,
    key: &str,
) -> Option<(String, usize)> {
    let mut best: Option<(String, usize)> = None;
    for origin in kernels.keys() {
        let Some(rest) = key.strip_prefix(origin.as_str()) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix("/@") else {
            continue;
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            continue;
        }
        let Ok(id) = digits.parse::<usize>() else {
            continue;
        };
        let after = &rest[digits.len()..];
        if !(after.is_empty() || after.starts_with('/')) {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(known, _)| origin.len() > known.len())
        {
            best = Some((origin.clone(), id));
        }
    }
    best
}

/// 把元素身份路径还原成 lowered Box 子项索引路径（忽略 `/c` 内容槽与 `#divider` 后缀），并把虚拟列表项的
/// `/@<id>` 段按 `positions`（列表身份路径 → id → 占位盒 laid 子项下标）还原为占位盒子项下标。
fn origin_box_path_with_virtual(
    origin: &str,
    positions: &BTreeMap<String, BTreeMap<usize, usize>>,
) -> Vec<usize> {
    let path = origin.strip_suffix("#divider").unwrap_or(origin);
    let mut out = Vec::new();
    let mut prefix = String::new();
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        if let Some(id_text) = segment.strip_prefix('@') {
            if let Ok(id) = id_text.parse::<usize>()
                && let Some(position) = positions.get(&prefix).and_then(|map| map.get(&id))
            {
                out.push(*position);
            }
            prefix.push('/');
            prefix.push_str(segment);
            continue;
        }
        prefix.push('/');
        prefix.push_str(segment);
        if segment == "c" {
            continue;
        }
        if let Ok(index) = segment.parse::<usize>() {
            out.push(index);
        }
    }
    out
}

/// `Pressable` 的稳定焦点 ID。
fn pressable_focus_id(key: &str) -> FocusId {
    FocusId::new(format!("focus:{key}"))
}

/// `Pressable` 的稳定指针目标 ID。
fn pressable_pointer_id(key: &str) -> PointerTargetId {
    PointerTargetId::new(format!("pointer:{key}"))
}

/// 指针聚焦目标的来源：`Role::ListBox` 作用域内的活动项成员用 `Keyboard` 来源（焦点可见与容器焦点环/
/// 活动轮廓保持，指针悬停与按下不吞掉列表高亮）；其余目标照常 `Pointer`（不显示焦点环）。
fn pointer_focus_cause<M: Clone + 'static>(
    mount: &MountState<M>,
    focus_id: &FocusId,
) -> FocusCause {
    let in_listbox = mount
        .targets
        .values()
        .filter(|entry| entry.active && &entry.focus_id == focus_id)
        .any(|entry| {
            entry.scope.as_ref().is_some_and(|scope_id| {
                mount
                    .scopes
                    .values()
                    .any(|scope| &scope.id == scope_id && scope.role == Some(Role::ListBox))
            })
        });
    if in_listbox {
        FocusCause::Keyboard
    } else {
        FocusCause::Pointer
    }
}

/// `FocusScope` 的稳定作用域 ID。
fn scope_id_for(key: &str) -> ScopeId {
    ScopeId::new(format!("scope:{key}"))
}

/// 分隔条目标的身份表键（与 `Pressable` 的访问路径键区分）。
fn divider_key(split_key: &str) -> String {
    format!("{split_key}#divider")
}

/// 分隔条的稳定焦点 ID。
fn divider_focus_id(key: &str) -> FocusId {
    FocusId::new(format!("divider:{key}"))
}

/// 分隔条的稳定指针目标 ID。
fn divider_pointer_id(key: &str) -> PointerTargetId {
    PointerTargetId::new(format!("split:{key}"))
}

/// 文本输入的稳定焦点 ID（按缓冲区 owner：同一句柄跨重建/跨 Adaptive 方案保持同一焦点目标；新句柄不继承旧焦点）。
fn text_input_focus_id(owner: u64) -> FocusId {
    FocusId::new(format!("input-focus:{owner}"))
}

/// 文本输入的稳定指针目标 ID。
fn text_input_pointer_id(key: &str) -> PointerTargetId {
    PointerTargetId::new(format!("input-pointer:{key}"))
}

/// 按角色构造 `Text`（`Text::new` 私有；七个语义构造器是闭集）。
pub(crate) fn text_with_role(role: TextRole, content: &str) -> Text {
    match role {
        TextRole::Heading => Text::heading(content),
        TextRole::Title => Text::title(content),
        TextRole::Body => Text::body(content),
        TextRole::BodyStrong => Text::bodystrong(content),
        TextRole::Label => Text::label(content),
        TextRole::Caption => Text::caption(content),
        TextRole::Code => Text::code(content),
    }
}

/// 文本输入的测量/绘制文本：已提交文本为空且未组字时用占位文字（占位也为空时用单个空格取行高度量）。
fn text_input_shown_text(
    state: &crate::text_input::TextInputState,
    placeholder: Option<&str>,
) -> String {
    let display = state.display();
    if !display.text.is_empty() {
        return display.text;
    }
    match placeholder {
        Some(text) if !text.is_empty() => text.to_owned(),
        _ => " ".to_owned(),
    }
}

/// 文本输入叶测量：把当前显示文本交给 `TextLeafFactory` 的 `TextMeasure` 测量（行高/基线/自然宽），
/// 换行策略与 `TextInputGeometry` 一致（单行 NoWrap、多行 Word）；空文本用占位文字或空格保证至少一行高。
struct TextInputLeaf {
    state: crate::text_input::TextInputState,
    role: TextRole,
    tone: TextTone,
    multiline: bool,
    placeholder: Option<String>,
    factory: TextLeafFactory,
    /// 最小可见行数（仅多行且设置时非零；0 不约束高度下限）。
    min_rows: u8,
    /// 最大可见行数（仅多行且设置时；None 不约束高度上限）。
    max_rows: Option<u8>,
    /// 每行高度（dp；由真实主题 `type.<role>` 行高解析，0 表示不约束）。
    line_height: f64,
}

impl LeafMeasure for TextInputLeaf {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        let shown = text_input_shown_text(&self.state, self.placeholder.as_deref());
        let wrap = if self.multiline {
            TextWrap::Word
        } else {
            TextWrap::NoWrap
        };
        let shaped = text_with_role(self.role, &shown).tone(self.tone).wrap(wrap);
        match (self.factory)(shaped) {
            Ok(inner) => {
                let mut measured = inner.measure(constraints);
                // 行数范围（TextAreaHeight）：至少 min_rows 行高（空文本也预留），至多 max_rows 行高
                // （超出部分由内容盒裁剪；外层字段框不随内容增长）。
                if self.line_height > 0.0 {
                    let min_height = f64::from(self.min_rows) * self.line_height;
                    let max_height = self.max_rows.map(|rows| f64::from(rows) * self.line_height);
                    if measured.size.height < min_height {
                        measured.size.height = min_height;
                    }
                    if let Some(max_height) = max_height
                        && measured.size.height > max_height
                    {
                        measured.size.height = max_height;
                    }
                }
                measured
            }
            Err(_) => MeasureResult {
                size: Size::default(),
                baseline: 0.0,
                has_baseline: false,
                intrinsic: IntrinsicSize::default(),
                overflow: Overflow::default(),
            },
        }
    }
}

/// 复用借用的文本输入环境：把 `&mut Option<&mut TextInputEnv>` 临时借成一次调用的 `Option<&mut TextInputEnv>`。
fn reborrow_env<'a, 'c>(
    env: &'a mut Option<&mut TextInputEnv<'c>>,
) -> Option<&'a mut TextInputEnv<'c>> {
    env.as_mut().map(|inner| &mut **inner)
}

/// Toast 动作按钮的稳定焦点 ID（追加在窗口焦点顺序末尾；`toast_action_focus_id`/`toast_close_focus_id` 成对）。
fn toast_action_focus_id(id: ToastId) -> FocusId {
    FocusId::new(format!("toast-action:{}", id.value()))
}

/// Toast 关闭按钮的稳定焦点 ID。
fn toast_close_focus_id(id: ToastId) -> FocusId {
    FocusId::new(format!("toast-close:{}", id.value()))
}

/// 解析 Toast 按钮焦点 ID：返回 (Toast 身份, 是否动作按钮)。
fn parse_toast_focus_id(focus_id: &FocusId) -> Option<(ToastId, bool)> {
    let text = focus_id.as_str();
    if let Some(rest) = text.strip_prefix("toast-action:") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), true));
    }
    if let Some(rest) = text.strip_prefix("toast-close:") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), false));
    }
    None
}

/// 解析语义树里的 Toast 按钮节点 id（`window/toast-action-{id}` / `window/toast-close-{id}`）；
/// 返回 (Toast 身份, 是否动作按钮)。
fn parse_toast_semantic_node(node: &NodeId) -> Option<(ToastId, bool)> {
    let text = node.as_str();
    if let Some(rest) = text.strip_prefix("window/toast-action-") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), true));
    }
    if let Some(rest) = text.strip_prefix("window/toast-close-") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), false));
    }
    None
}

/// 浮层/Toast 的语义可见性与输入资格快照（供语义树/无障碍桥构建隐藏与 inert 状态）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OverlayVisibility {
    pub(crate) key: OverlayKey,
    pub(crate) parent: Option<OverlayKey>,
    pub(crate) modal: bool,
    pub(crate) semantic_visible: bool,
    pub(crate) can_receive_input: bool,
    pub(crate) state: OverlayState,
}

/// 一条 Toast 动作/关闭按钮的绘制状态（hover/pressed 来自运行时指针跟踪；focused/focus_visible 来自焦点模型）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // hovered/pressed/focused/focus_visible 是独立可同时成立的按钮绘制状态。
pub(crate) struct ToastButtonState {
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    pub(crate) focused: bool,
    pub(crate) focus_visible: bool,
    /// 运行时状态层推进后的 hover/pressed 权重（0..=1；hover/pressed 过渡的插值结果，适配层按它着色，
    /// 因而过渡期间不是二值跳变）。
    pub(crate) weights: state_layer::StateWeights,
}

/// 一条 Toast 的动作/关闭按钮绘制状态（无对应按钮为 None）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ToastPaintState {
    pub(crate) action: Option<ToastButtonState>,
    pub(crate) close: Option<ToastButtonState>,
}

/// 在身份表里取或新建目标条目（新建条目时创建状态层并套用父层属性）。
#[allow(clippy::too_many_arguments)]
fn ensure_entry<'a, M: Clone + 'static>(
    mount: &'a mut MountState<M>,
    key: &str,
    access: &[LowerStep],
    kind: TargetKind,
    parent: ParentAttrs,
    theme: &Theme,
    clock: &Arc<dyn Clock + Send + Sync>,
    reduced_motion: ReducedMotion,
) -> &'a mut TargetEntry<M> {
    let order = mount.next_lower_order();
    if !mount.targets.contains_key(key) {
        let (focus_id, pointer_id) = match kind {
            TargetKind::Pressable => (pressable_focus_id(key), pressable_pointer_id(key)),
            TargetKind::SplitDivider => (divider_focus_id(key), divider_pointer_id(key)),
        };
        let entry = TargetEntry {
            key: key.to_owned(),
            access: access.to_vec(),
            kind,
            focus_id,
            pointer_id,
            layer: StateLayer::new(theme, Arc::clone(clock), reduced_motion),
            content: None,
            snapshot: InteractionState::default(),
            generation: 0,
            parent,
            parent_focus: None,
            scope: None,
            split_key: None,
            attrs: SemanticAttrs::default(),
            semantics: None,
            active: false,
            box_path: Vec::new(),
            laid_path: None,
            background: None,
            radius: None,
            focus_radius: None,
            focusable: false,
            role: FocusRole::Other,
            name: String::new(),
            description: None,
            blurred_applied: false,
            tree: None,
            order: 0,
        };
        mount.targets.insert(key.to_owned(), entry);
    }
    let entry = mount.targets.get_mut(key).expect("目标刚刚插入");
    entry.order = order;
    entry.parent = parent;
    // 父层属性立即同步进状态机（禁用会清短暂状态、加载清 pressed）；重复设置不产生变化。
    for event in [
        InteractionEvent::SetDisabled(parent.disabled),
        InteractionEvent::SetLoading(parent.loading),
        InteractionEvent::SetSelected(parent.selected),
        InteractionEvent::SetInvalid(parent.invalid),
    ] {
        let _ = entry.layer.apply(event);
    }
    entry
}

/// 自适应方案存在位：读取 `AdaptiveNode` 的三个方案是否已设置。
fn adaptive_present<M: Clone + 'static>(node: &AdaptiveNode<M>) -> [bool; 3] {
    [
        node.has_plan(layout::SizeClass::Compact),
        node.has_plan(layout::SizeClass::Medium),
        node.has_plan(layout::SizeClass::Expanded),
    ]
}

/// 把 lowering 时的 Box 路径（含 Adaptive 方案位）翻译为 laid 路径：
/// `Adaptive` 在 laid 树里只有选中方案一个子项（下标 0），未选方案的目标返回 `None`（不注册/不命中）。
fn translate_path(path: &[usize], adaptives: &[AdaptiveRecord]) -> Option<Vec<usize>> {
    translate_path_in(path, adaptives, None)
}

/// 浮层内容 laid 树内的 Adaptive 路径翻译（只匹配 tree == Some(key) 的记录）。
fn translate_path_overlay(
    path: &[usize],
    adaptives: &[AdaptiveRecord],
    tree: &OverlayKey,
) -> Option<Vec<usize>> {
    translate_path_in(path, adaptives, Some(tree))
}

/// 按 laid 树过滤的路径翻译：tree 为 None 只见基础树记录，Some(key) 只见该浮层内容树的记录。
fn translate_path_in(
    path: &[usize],
    adaptives: &[AdaptiveRecord],
    tree: Option<&OverlayKey>,
) -> Option<Vec<usize>> {
    let mut out = Vec::with_capacity(path.len());
    let mut index = 0_usize;
    while index < path.len() {
        if let Some(record) = adaptives.iter().find(|record| {
            record.tree.as_ref() == tree
                && record.box_path.len() == index
                && path[..index] == record.box_path[..]
        }) {
            let selected = record.selected_position?;
            if path[index] != selected {
                return None;
            }
            out.push(0);
            index += 1;
            continue;
        }
        out.push(path[index]);
        index += 1;
    }
    Some(out)
}

/// 按 laid 子项索引路径取排布后的盒子。
fn laid_node_at<'a>(mut node: &'a LaidOutBox, path: &[usize]) -> Option<&'a LaidOutBox> {
    for &index in path {
        node = node.children.get(index)?;
    }
    Some(node)
}

/// 与 `LaidOutBox::hit_test` 同一判定（逆序深入子项、再比自身 `hit_rect`），同时记录命中节点路径。
fn hit_path(node: &LaidOutBox, point: Point) -> Option<Vec<usize>> {
    fn walk(node: &LaidOutBox, point: Point, path: &mut Vec<usize>) -> bool {
        for (index, child) in node.children.iter().enumerate().rev() {
            path.push(index);
            if walk(child, point, path) {
                return true;
            }
            path.pop();
        }
        node.geometry.hit_rect.contains(point)
    }
    let mut path = Vec::new();
    if walk(node, point, &mut path) {
        Some(path)
    } else {
        None
    }
}

/// 收集 lowered Box 树里所有带内容（文本叶）的节点路径（先序，与文本收集顺序一致）。
fn collect_content_paths(node: &GelvBox, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    if node.content.is_some() {
        out.push(path.clone());
    }
    for (index, child) in node.children.iter().enumerate() {
        path.push(index);
        collect_content_paths(child, path, out);
        path.pop();
    }
}

/// 浮层声明键（`root` 或 `root/0/1`）→ 元素树身份路径（`/` 或 `/0/1`；与 runtime_semantics 的 origin
/// 编码一致：浮层键已按元素树子项下标构造，嵌套内容子项下标含 Popup=1/Modal=0）。
fn overlay_element_path(key: &OverlayKey) -> String {
    let text = key.as_str();
    let rest = text.strip_prefix("root").unwrap_or(text);
    if rest.is_empty() {
        "/".to_owned()
    } else {
        rest.to_owned()
    }
}

/// 矩形与可选裁剪矩形的交集；结果可能为空（由调用方跳过）。
fn clip_rect(rect: Rect, clip: Option<Rect>) -> Rect {
    let Some(clip) = clip else {
        return rect;
    };
    let left = rect.origin.x.max(clip.origin.x);
    let top = rect.origin.y.max(clip.origin.y);
    let right = (rect.origin.x + rect.size.width).min(clip.origin.x + clip.size.width);
    let bottom = (rect.origin.y + rect.size.height).min(clip.origin.y + clip.size.height);
    Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

/// 语义节点可见矩形：`raw` 先按节点有效裁剪、再按视口裁剪；被裁光或非正面积返回 `None`
/// （语义运行时对不写 bounds 的节点仍保留语义节点，只有 hidden/inert 才从语义树排除）。
fn semantic_visible_rect(raw: Rect, clip: Option<Rect>, viewport: Size) -> Option<Rect> {
    let clipped = clip_rect(raw, clip);
    let viewport_rect = Rect::new(0.0, 0.0, viewport.width, viewport.height);
    let visible = clip_rect(clipped, Some(viewport_rect));
    (visible.size.width > 0.0 && visible.size.height > 0.0).then_some(visible)
}

/// 浮层声明树路径（`collect_overlay_declarations` 的 `root/...` 编码：每个 `children()` 下标都计入，包括语义包装）
/// → 语义元素身份路径（`runtime::access_key`/语义构建同编码：`SemanticWrapper` 透明、`Pressable`/`FocusScope` 内容 `/c`、
/// `Popup`/`Tooltip` 触发者 `/c` 而内容 `/1`、`Modal` 内容 `/0`、其余容器按子项下标）。运行时浮层记录键用声明键，
/// 语义 origin/隐藏 origin 用语义路径；`overlay_origins` 用本映射对齐两者（否则含字段 `semantic_scope` 包装的
/// `Select` 等浮层的内容 origin 会与语义节点 origin 错位，闭合/遮挡时内容不会被隐藏、几何也取不到）。
fn semantic_overlay_paths<M: Clone + 'static>(root: &Element<M>) -> BTreeMap<String, String> {
    fn content_slot(path: &str) -> String {
        if path == "/" {
            "/c".to_owned()
        } else {
            format!("{path}/c")
        }
    }
    fn child_path(path: &str, index: usize) -> String {
        if path == "/" {
            format!("/{index}")
        } else {
            format!("{path}/{index}")
        }
    }
    fn walk<M: Clone + 'static>(
        element: &Element<M>,
        decl_path: &str,
        sem_path: &str,
        out: &mut BTreeMap<String, String>,
    ) {
        out.insert(decl_path.to_owned(), sem_path.to_owned());
        let kind = element.node().kind();
        for (index, child) in element.node().children().iter().enumerate() {
            let child_decl = format!("{decl_path}/{index}");
            let child_sem = match kind {
                // 语义包装节点透明（不消耗路径段）。
                "semantic" => sem_path.to_owned(),
                // 激活/焦点作用域的内容槽是 `/c`（语义 walk 对 Pressable 原子内容不建节点，但嵌套声明仍映射）。
                "pressable" | "focus_scope" => content_slot(sem_path),
                // Popup/Tooltip 触发者占 `/c` 槽位，Popup 内容为子项 `/1`；Modal 内容为子项 `/0`。
                "popup" | "tooltip" => {
                    if index == 0 {
                        content_slot(sem_path)
                    } else {
                        child_path(sem_path, index)
                    }
                }
                _ => child_path(sem_path, index),
            };
            walk(child, &child_decl, &child_sem, out);
        }
    }
    let mut out = BTreeMap::new();
    walk(root, "root", "/", &mut out);
    out
}

/// 按元素身份路径（`/3/0`…）取元素树节点（根为 `/`）；路径无效返回 None。
fn element_at_path<'a, M: Clone + 'static>(
    root: &'a Element<M>,
    path: &str,
) -> Option<&'a Element<M>> {
    let mut element = root;
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        let index: usize = segment.parse().ok()?;
        element = element.node().children().get(index)?;
    }
    Some(element)
}

/// 指针在分割轴上的绝对内联坐标（水平取 x、垂直取 y）。
fn inline_coord(direction: crate::layout::SplitDirection, point: Point) -> f64 {
    match direction {
        crate::layout::SplitDirection::Horizontal => point.x,
        crate::layout::SplitDirection::Vertical => point.y,
    }
}

/// 分隔条视觉矩形的内联起点（拖动抓取偏移与 apply_drag 的坐标基准）。
fn divider_inline_start(direction: crate::layout::SplitDirection, divider: Rect) -> f64 {
    match direction {
        crate::layout::SplitDirection::Horizontal => divider.origin.x,
        crate::layout::SplitDirection::Vertical => divider.origin.y,
    }
}

/// 两点的平方距离（双击判定的距离阈值用）。
fn distance_squared(a: Point, b: Point) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

/// 文本叶的换行上界记录槽：`LeafMeasure::measure` 收到的换行宽度（与 `TextMeasure::wrap_width` 同一函数）。
///
/// 外层 `Option` 表示该 Text 叶是否被测量过（未选中 `Adaptive` 方案的文本不被测量）；内层
/// `Option<f64>` 是换行上界（`None` 表示无界/自然宽）。绘制重排复用这里记录的上界，使
/// 「测量用来折行的宽度」与「绘制用来折行的宽度」是同一个数：单行自然宽盒不会因为把盒宽
/// 当作上界而多折一行，窄盒折行、省略号与 `max_lines` 的截断位置也与测量一致。
#[derive(Clone, Copy, Default)]
struct TextWrapObservation {
    /// 是否被测量过（未选中 `Adaptive` 方案的文本不被测量）。
    measured: bool,
    /// 换行上界（`None` 表示无界/自然宽）。
    max_width: Option<f64>,
}

#[derive(Clone, Default)]
struct TextWrapSlot(Arc<Mutex<TextWrapObservation>>);

impl TextWrapSlot {
    /// 记录最近一次测量的换行上界（`layout` 的最后一次测量对应最终排布使用的几何）。
    fn record(&self, width: Option<f64>) {
        if let Ok(mut guard) = self.0.lock() {
            *guard = TextWrapObservation {
                measured: true,
                max_width: width,
            };
        }
    }

    /// 已记录的上界；从未测量过返回 `None`。
    fn recorded(&self) -> Option<TextWrapObservation> {
        self.0
            .lock()
            .ok()
            .and_then(|guard| guard.measured.then_some(*guard))
    }
}

/// 包装 `TextLeafFactory`：为每个 Text 叶分配记录槽并包装 `LeafMeasure`，测量时记录换行上界后转发。
/// 槽按调用顺序（= lowering 的文本叶顺序）保存，绘制阶段按同一顺序取回。
struct TextWrapRecorder {
    inner: Option<TextLeafFactory>,
    slots: Arc<Mutex<Vec<TextWrapSlot>>>,
}

impl TextWrapRecorder {
    /// 包装给定工厂（`None` 时保持「无文本工厂」语义：含 Text 的 lowering 仍会报可读错误）。
    fn new(inner: Option<TextLeafFactory>) -> Self {
        Self {
            inner,
            slots: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// 生成包装后的工厂；每次调用分配一个新槽并返回包装叶测量。
    fn factory(&self) -> Option<TextLeafFactory> {
        let inner = self.inner.clone()?;
        let slots = Arc::clone(&self.slots);
        Some(Arc::new(
            move |text: Text| -> Result<Arc<dyn LeafMeasure>, UiError> {
                let slot = TextWrapSlot::default();
                if let Ok(mut guard) = slots.lock() {
                    guard.push(slot.clone());
                }
                let leaf = inner(text)?;
                Ok(Arc::new(WrapRecordingLeaf { inner: leaf, slot }) as Arc<dyn LeafMeasure>)
            },
        ))
    }

    /// 当前已分配槽的快照（Arcs 共享；布局后读取槽内已记录的换行上界）。
    fn snapshot(&self) -> Vec<TextWrapSlot> {
        match self.slots.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => Vec::new(),
        }
    }
}

/// 记录换行上界后把测量转发给真实 `TextMeasure` 的叶测量包装。
struct WrapRecordingLeaf {
    inner: Arc<dyn LeafMeasure>,
    slot: TextWrapSlot,
}

impl LeafMeasure for WrapRecordingLeaf {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        self.slot
            .record(crate::typography::TextMeasure::wrap_width(constraints));
        self.inner.measure(constraints)
    }
}

/// lowering 扩展 hook：把 `SemanticWrapper`/`FocusScope`/`Pressable` 节点降为 Box，并把元素身份路径上的
/// 交互目标、作用域、Adaptive/Split 与语义属性登记到挂载状态；同时求值 `Pressable` 内容闭包。
struct RuntimeHook<'a, M: Clone + 'static> {
    mount: &'a mut MountState<M>,
    theme: &'a Theme,
    clock: &'a Arc<dyn Clock + Send + Sync>,
    reduced_motion: ReducedMotion,
    generation: u64,
    text_leaf: Option<TextLeafFactory>,
    pressable_stack: Vec<FocusId>,
    scope_stack: Vec<ScopeId>,
    /// 基础 lowering 顺序的浮层声明键队列（与元素树路径规则一致，见 `base_overlay_keys`）。
    overlay_keys: VecDeque<OverlayKey>,
    /// 浮层声明键 → 触发者锚点观测槽（布局完成后由 `collect_overlay_anchors` 收集）。
    overlay_anchors: BTreeMap<OverlayKey, Arc<Mutex<Option<Rect>>>>,
    /// 每窗口图像阶段报告的来源固有逻辑尺寸（供图像叶 lowering 取缓存元数据）。
    image_intrinsics: &'a HashMap<ImageIntrinsicKey, Size>,
    /// 当前正在 lowering 的 laid 树：None 为基础树；Some(key) 为该浮层声明的内容树。
    overlay_key: Option<OverlayKey>,
    /// 目标身份键前缀：基础树为空串；浮层内容树为 `overlay:<key>`（内容内目标键由此带前缀，避免与基础树冲突）。
    target_prefix: String,
    /// 基础树 lowering 时记录的触发者首个焦点目标（Popup/Tooltip 触发者子树内的目标，供打开时作 opener）。
    trigger_focus: BTreeMap<OverlayKey, crate::focus::FocusId>,
    /// 本帧视口尺寸（dp）：虚拟列表按宽高规则估计视口/求实现集合时用。
    viewport_dp: Size,
}

impl<M: Clone + 'static> RuntimeHook<'_, M> {
    /// 滚动区域焦点目标归属的焦点作用域：浮层内容 lowering 传最近的浮层/非 roving 组作用域。
    ///
    /// roving 组（`Menu`/`ListBox` 等）只贡献一个 Tab 停靠点，滚动区域不应成为 roving 成员，因此遇到
    /// roving 作用域时继续向上找；浮层根作用域 id 为 `overlay:<key>`（不带 `scope:` 前缀）直接返回。
    fn scroll_target_scope(&self) -> Option<ScopeId> {
        for id in self.scope_stack.iter().rev() {
            let Some(key) = id.as_str().strip_prefix("scope:") else {
                return Some(id.clone());
            };
            match self.mount.scopes.get(key) {
                Some(entry) if entry.roving.is_some() => {}
                _ => return Some(id.clone()),
            }
        }
        None
    }

    /// 进入浮层触发者子树：PopUp/Tooltip 的触发者占用浮层节点同一 Box 槽位，身份路径追加 `Content`。
    fn lower_overlay_trigger(
        &mut self,
        trigger: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<GelvBox, UiError> {
        let mut child_access = access.to_vec();
        child_access.push(LowerStep::Content);
        let text_leaf = self.text_leaf.clone();
        layout::lower_element_at(trigger, text_leaf.as_ref(), box_path, &child_access, self)
    }

    /// 进入交互节点内容子树：在同一 Box 槽位、身份路径追加 `Content` 后递归 lowering。
    fn lower_content(
        &mut self,
        content: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<GelvBox, UiError> {
        let mut child_access = access.to_vec();
        child_access.push(LowerStep::Content);
        let text_leaf = self.text_leaf.clone();
        layout::lower_element_at(content, text_leaf.as_ref(), box_path, &child_access, self)
    }

    /// 记录文本输入 sighting 并降为「宽 Fill、高 Hug、叶测量为当前显示文本」的 Box。
    ///
    /// 节点本身不画字段框/背景（字段框架由外层 Box/M5 组件提供）；布局高度由排版行盒决定（单行一行高、
    /// 多行按 Word 换行行数），空文本用占位文字或空格保证至少一行高。
    fn lower_text_input(
        &mut self,
        input: &TextInputNode<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<GelvBox, UiError> {
        let sighting = TextInputSighting::from_node(input);
        let order = self.mount.next_lower_order();
        // 身份键随 lowering 树前缀（基础树为空串；浮层内容为 overlay:<key>），内容内输入与基础树键不冲突。
        self.mount.input_sightings.push(InputSighting {
            key: format!("{}{}", self.target_prefix, access_key(access)),
            box_path: box_path.to_vec(),
            parent_focus: self.pressable_stack.last().cloned(),
            scope: self.scope_stack.last().cloned(),
            sighting,
            order,
        });
        let Some(factory) = self.text_leaf.clone() else {
            return Err(UiError::new(
                "TextInput 节点需要 TextLeafFactory 提供文本测量（排版集成接点：TextMeasure）",
            ));
        };
        let multiline = input.state().is_multiline();
        let line_height =
            crate::typography::resolve_text_style(self.theme, input.text_role(), input.tone())
                .line_height;
        // 行数约束（仅多行输入）：高度下限/上限 = 行数 × 真实主题行高（`type.<role>`）；0/未设不约束。
        // 组件层不读裸像素：`TextAreaHeight` 经 `TextInput::min_rows/max_rows` 交给运行时按主题换算。
        let (min_rows, max_rows) = if multiline {
            match input.min_rows() {
                Some(min_rows) => (
                    min_rows,
                    input.max_rows().map(|max_rows| max_rows.max(min_rows)),
                ),
                None => (0, input.max_rows().map(|max_rows| max_rows.max(1))),
            }
        } else {
            (0, None)
        };
        let leaf = TextInputLeaf {
            state: input.state().clone(),
            role: input.text_role(),
            tone: input.tone(),
            multiline,
            placeholder: input.placeholder().map(str::to_owned),
            factory,
            min_rows,
            max_rows,
            line_height,
        };
        let mut block = GelvBox::new();
        block.width = Some(SizeRule::fill(FillWeight::ONE));
        block.height = Some(SizeRule::Hug);
        if line_height > 0.0 {
            if min_rows > 0 {
                block = block.min_height_dp(f64::from(min_rows) * line_height);
            }
            if let Some(max_rows) = max_rows {
                block = block.max_height_dp(f64::from(max_rows) * line_height);
            }
        }
        block.content = Some(Arc::new(leaf));
        Ok(block)
    }
}

impl<M: Clone + 'static> LowerHook<M> for RuntimeHook<'_, M> {
    #[allow(clippy::too_many_lines)] // 交互节点 lowering 的三类分支与状态同步独立成段，保持在一个入口内便于对照身份路径。
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<GelvBox>, UiError> {
        let any = element.node().as_any();
        let key = format!("{}{}", self.target_prefix, access_key(access));
        // 图像叶：按 SizeRule/显式 dp 与固有逻辑尺寸在 lowering 时确定盒（像素不参与），并把身份路径
        // 与节点快照记入本轮挂载；布局后由 layout_frame 翻译为 laid 路径并收集进图像项。
        if let Some(image) = any.downcast_ref::<ImageNode<M>>() {
            let leaf = image_leaf_box(image, self.theme, self.image_intrinsics)?;
            self.mount.images.push(ImageLeafRecord {
                key,
                node: image.clone(),
                box_path: box_path.to_vec(),
            });
            return Ok(Some(leaf));
        }
        // 低层图标元素：在 lowering 阶段捕获图标/尺寸/tone/装饰性/可访问名称与身份路径，返回图标槽尺寸的
        // 空白盒（布局后由 LaidOutBox 取最终矩形与有效裁剪；绘制项在图标/语义记录中输出）。
        if let Some(glyph) = crate::icons::icon_glyph_of(element) {
            let attrs = self
                .mount
                .semantics
                .get(&key)
                .cloned()
                .unwrap_or_else(|| semantic_attrs_of(element));
            self.mount.icons.push(IconRecord {
                key,
                icon: glyph.icon(),
                tone: glyph.glyph_tone(),
                decorative: glyph.is_decorative(),
                name: glyph.name().map(|name| name.as_str().to_owned()),
                attrs,
                box_path: box_path.to_vec(),
            });
            let side = glyph.glyph_size().token();
            return Ok(Some(
                GelvBox::new()
                    .width(crate::box_model::SizeRule::fixed(side))
                    .height(crate::box_model::SizeRule::fixed(side)),
            ));
        }
        // 语义包装层透明：外层最先把合并后的语义属性记到该身份（外层优先、内层不再覆盖）。
        if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
            if !self.mount.semantics.contains_key(&key) {
                self.mount
                    .semantics
                    .insert(key.clone(), semantic_attrs_of(element));
                self.mount
                    .semantic_paths
                    .insert(key.clone(), box_path.to_vec());
            }
            let text_leaf = self.text_leaf.clone();
            let block = layout::lower_element_at(
                wrapper.inner(),
                text_leaf.as_ref(),
                box_path,
                access,
                self,
            )?;
            return Ok(Some(block));
        }
        if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
            let id = scope_id_for(&key);
            let parent = self.scope_stack.last().cloned();
            let attrs = self
                .mount
                .semantics
                .get(&key)
                .cloned()
                .unwrap_or_else(|| scope.attrs().clone());
            let semantics = scope.semantics();
            {
                let entry = self
                    .mount
                    .scopes
                    .entry(key.clone())
                    .or_insert_with(|| ScopeEntry {
                        key: key.clone(),
                        id: id.clone(),
                        parent: None,
                        roving: None,
                        trap: false,
                        focus_ring: None,
                        role: None,
                        name: None,
                        description: None,
                        attrs: SemanticAttrs::default(),
                        semantics: semantics.clone(),
                        box_path: Vec::new(),
                        active: false,
                        trap_open: false,
                        tree: None,
                    });
                entry.tree.clone_from(&self.overlay_key);
                entry.parent = parent;
                entry.roving = scope.roving();
                entry.trap = scope.is_trap();
                entry.focus_ring = scope.focus_ring();
                entry.role = scope.role();
                entry.name = scope.name().map(str::to_owned);
                entry.description = scope.description().map(str::to_owned);
                entry.attrs = attrs;
                entry.semantics = semantics;
                entry.box_path = box_path.to_vec();
                entry.active = true;
            }
            if !self.mount.seen_scopes.iter().any(|seen| seen == &key) {
                self.mount.seen_scopes.push(key);
            }
            self.scope_stack.push(id);
            let lowered = self.lower_content(scope.content(), box_path, access);
            self.scope_stack.pop();
            return lowered.map(Some);
        }
        if let Some(pressable) = any.downcast_ref::<PressableNode<M>>() {
            let resting = state_layer::InteractionState::new();
            let parent = ParentAttrs::from_snapshot(&pressable.target_state(&resting));
            let attrs = self
                .mount
                .semantics
                .get(&key)
                .cloned()
                .unwrap_or_else(|| pressable.attrs().clone());
            let (content, focus_id) = {
                let entry = ensure_entry(
                    self.mount,
                    &key,
                    access,
                    TargetKind::Pressable,
                    parent,
                    self.theme,
                    self.clock,
                    self.reduced_motion,
                );
                entry.access = access.to_vec();
                entry.box_path = box_path.to_vec();
                entry.parent_focus = self.pressable_stack.last().cloned();
                entry.scope = self.scope_stack.last().cloned();
                entry.focusable = pressable.is_focusable();
                entry.role = pressable.focus_role().unwrap_or(FocusRole::Other);
                entry.name = pressable.name().map_or_else(String::new, str::to_owned);
                entry.description = pressable.description().map(str::to_owned);
                entry.focus_radius = pressable.focus_radius();
                entry.attrs = attrs;
                entry.tree.clone_from(&self.overlay_key);
                entry.semantics = Some(pressable.semantics(entry.layer.state()));
                // 内容闭包只在公共状态快照或页面代次变化时重新求值（不调用页面 view/update）。
                let desired = pressable.target_state(entry.layer.state());
                if entry.content.is_none()
                    || entry.snapshot != desired
                    || entry.generation != self.generation
                {
                    entry.content = Some(pressable.evaluate(&desired));
                    entry.snapshot = desired;
                    entry.generation = self.generation;
                }
                (
                    entry.content.take().expect("Pressable 内容刚刚求值"),
                    entry.focus_id.clone(),
                )
            };
            if !self.mount.seen_targets.iter().any(|seen| seen == &key) {
                self.mount.seen_targets.push(key.clone());
            }
            self.pressable_stack.push(focus_id);
            let lowered = self.lower_content(&content, box_path, access);
            self.pressable_stack.pop();
            // 内容子树由身份表继续拥有（旧求值子树在重新求值后被替换/丢弃）。
            if let Some(entry) = self.mount.targets.get_mut(&key) {
                entry.content = Some(content);
            }
            let block = lowered?;
            if let Some(entry) = self.mount.targets.get_mut(&key) {
                entry.background = block.background;
                entry.radius = block.radius;
            }
            return Ok(Some(block));
        }
        if let Some(ops) = element.node().as_virtual_list() {
            // 虚拟列表：与 `ScrollArea` 同构的滚动占位盒占用本槽位（`box_path`），子项只包含本帧实现项
            // （`evaluate_live` 已求值并缓存在节点上；缓存为空且逻辑项非空时才在此求值一次，避免同帧重复
            // 调用 `item` 闭包）。子项占用占位盒 laid 子项下标 `position`（按实现升序）、身份路径追加稳定段
            // `ItemId(id)`（`/@<id>`）；布局时由占位盒的 `VirtualListLayout` 按前缀偏移定位并平移裁剪。
            // 虚拟列表身份键与 evaluate_live 的 `eval_walk` 同一规则（基础树为元素路径；浮层内容带
            // `overlay:<key>` 前缀），内核跨帧保留在挂载表里；浮层内容内的虚拟列表与基础树同一管线。
            let origin = format!("{}{}", self.target_prefix, access_key(access));
            let kernel = self
                .mount
                .virtual_lists
                .entry(origin.clone())
                .or_insert_with(|| ops.new_kernel());
            ops.configure_kernel(kernel.as_mut(), &origin, self.theme)?;
            if ops.cached_item_count() == 0 && ops.item_count() > 0 {
                ops.update_kernel(kernel.as_mut(), &origin, self.theme, self.viewport_dp)?;
            }
            if let Some(kernel) = self.mount.virtual_lists.get_mut(&origin) {
                kernel.set_box_path(box_path);
            }
            let items = ops.cached_items();
            let (tops, offset_y, total_height) = match self.mount.virtual_lists.get(&origin) {
                Some(kernel) => kernel.layout_snapshot(),
                None => (Vec::new(), 0.0, 0.0),
            };
            let positions = items
                .iter()
                .enumerate()
                .map(|(position, (_, id, _))| (*id, position))
                .collect();
            self.mount
                .virtual_positions
                .insert(origin.clone(), positions);
            if !self.mount.seen_virtual.iter().any(|seen| seen == &origin) {
                self.mount.seen_virtual.push(origin.clone());
            }
            // 滚动接线复用：同一份共享 `ScrollState`（`VirtualListState::scroll_state`）、滚动条固定 `Auto`、
            // 无 `on_scroll` 回调（列表没有列表级事件：行自己的 `on_press` 才是消息来源）。
            let scroll_state = self
                .mount
                .virtual_lists
                .get(&origin)
                .map_or_else(ScrollState::new, |kernel| kernel.scroll_state());
            self.mount.scroll_mounts.push(
                ScrollMount::from_parts(
                    scroll_state,
                    crate::scroll::ScrollBarVisibility::Auto,
                    None,
                    box_path,
                )
                .with_key(&origin),
            );
            let mut children = Vec::with_capacity(items.len());
            for (position, (_, id, item)) in items.iter().enumerate() {
                let mut child_box_path = box_path.to_vec();
                child_box_path.push(position);
                let mut child_access = access.to_vec();
                child_access.push(LowerStep::ItemId(*id));
                let text_leaf = self.text_leaf.clone();
                let lowered = layout::lower_element_at(
                    item,
                    text_leaf.as_ref(),
                    &child_box_path,
                    &child_access,
                    self,
                )?;
                children.push(lowered);
            }
            let mut placeholder = GelvBox::new()
                .width(ops.width())
                .height(ops.height())
                .clip(true);
            placeholder.layout = Some(std::sync::Arc::new(VirtualListLayout::new(
                tops,
                offset_y,
                total_height,
            )));
            placeholder.children = children;
            return Ok(Some(placeholder));
        }
        if let Some(node) = element.as_scroll() {
            // 滚动区域：占位盒占用本槽位（`box_path`），内容作为占位盒的子项（路径 `box_path + [0]`、身份
            // `access + Child(0)`，与 `ScrollNode::children()` = 内容一致），用同一个 hook 递归降低——内容里的
            // `Pressable`/`FocusScope`/`Text` 与嵌套滚动区域按同一路径/身份登记与收集；内容 laid 子树由占位盒
            // 的 `ScrollViewportLayout` 在布局时按滚动约束排布、按偏移平移并裁到视口。
            // 先登记本挂载点（预序：外层在前、内层在后），再 lowering 内容——内容里的嵌套滚动区域
            // 因此排在外层之后（滚轮/键盘链与 `on_scroll` 通知下标都按本次序）。
            // 浮层内容内的 ScrollArea 焦点目标归属所在浮层作用域（最近的非 roving 组作用域）并记录可聚焦
            // 祖先；基础树滚动目标保持既有注册（无 scope/parent），不改变基础 Tab 顺序与回归行为。
            let focus_scope = if self.overlay_key.is_some() {
                self.scroll_target_scope()
            } else {
                None
            };
            let parent_focus = if self.overlay_key.is_some() {
                self.pressable_stack.last().cloned()
            } else {
                None
            };
            self.mount.scroll_mounts.push(
                ScrollMount::new(node, box_path)
                    .with_key(&key)
                    .with_tree(self.overlay_key.clone())
                    .with_scope(focus_scope)
                    .with_parent_focus(parent_focus),
            );
            let content = match node.content() {
                Some(content) => {
                    let mut child_box_path = box_path.to_vec();
                    child_box_path.push(0);
                    let mut child_access = access.to_vec();
                    child_access.push(LowerStep::Child(0));
                    let text_leaf = self.text_leaf.clone();
                    let lowered = layout::lower_element_at(
                        content,
                        text_leaf.as_ref(),
                        &child_box_path,
                        &child_access,
                        self,
                    )?;
                    Some(lowered)
                }
                None => None,
            };
            return Ok(Some(scroll_placeholder(node, content)));
        }
        // 浮层节点：Popup/Tooltip 降为其触发者（AnchorProbe 包装记录触发者窗口矩形）；Modal/ToastHost 降为
        // 零尺寸出流占位（浮层内容由窗口级浮层宿主层单独测量/绘制，不参与基础布局）。
        if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
            let key = self.overlay_keys.pop_front();
            let target_start = self.mount.seen_targets.len();
            let child = self.lower_overlay_trigger(node.trigger(), box_path, access)?;
            if let Some(key) = key.as_ref()
                && let Some(trigger) = self.mount.seen_targets[target_start..]
                    .iter()
                    .find_map(|target_key| self.mount.targets.get(target_key))
                && let Some(focus_id) = Some(trigger.focus_id.clone())
            {
                self.trigger_focus.insert(key.clone(), focus_id);
            }
            let wrapped = wrap_overlay_anchor(key, child, &mut self.overlay_anchors);
            return Ok(Some(wrapped));
        }
        if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
            let key = self.overlay_keys.pop_front();
            let child = self.lower_overlay_trigger(node.trigger(), box_path, access)?;
            let wrapped = wrap_overlay_anchor(key, child, &mut self.overlay_anchors);
            return Ok(Some(wrapped));
        }
        if any.downcast_ref::<ModalNode<M>>().is_some()
            || any.downcast_ref::<ToastHostNode<M>>().is_some()
        {
            let _ = self.overlay_keys.pop_front();
            return Ok(Some(overlay_placeholder_box()));
        }
        if let Some(input) = any.downcast_ref::<TextInputNode<M>>() {
            let block = self.lower_text_input(input, box_path, access)?;
            return Ok(Some(block));
        }
        Ok(None)
    }

    fn layout_node(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
        kind: LayoutNodeKind,
    ) {
        let any = element.node().as_any();
        match kind {
            LayoutNodeKind::Adaptive => {
                if let Some(node) = any.downcast_ref::<AdaptiveNode<M>>() {
                    self.mount.adaptives.push(AdaptiveRecord {
                        tree: self.overlay_key.clone(),
                        box_path: box_path.to_vec(),
                        origin: access_key(access),
                        present: adaptive_present(node),
                        selected_position: None,
                        laid_path: None,
                    });
                }
            }
            LayoutNodeKind::Split => {
                if let Some(node) = any.downcast_ref::<SplitNode<M>>() {
                    // 身份键随 lowering 树前缀（浮层内容为 overlay:<key>/…，与内容内 Pressable/Scroll 目标一致）。
                    let split_key = format!("{}{}", self.target_prefix, access_key(access));
                    let draggable = node.draggable();
                    let parent_scope = if self.overlay_key.is_some() {
                        self.scroll_target_scope()
                    } else {
                        self.scope_stack.last().cloned()
                    };
                    let parent_focus = self.pressable_stack.last().cloned();
                    let tree = self.overlay_key.clone();
                    self.mount.split_candidates.push(SplitCandidate {
                        access: access.to_vec(),
                        box_path: box_path.to_vec(),
                        split_key: split_key.clone(),
                        divider_name: node.divider_name().as_str().to_owned(),
                        draggable,
                        parent_scope: parent_scope.clone(),
                        parent_focus: parent_focus.clone(),
                        tree: tree.clone(),
                    });
                    if draggable {
                        let key = divider_key(&split_key);
                        let resting = ParentAttrs {
                            disabled: false,
                            loading: false,
                            selected: false,
                            invalid: false,
                            checked: ToggleState::Off,
                            expanded: false,
                        };
                        let entry = ensure_entry(
                            self.mount,
                            &key,
                            access,
                            TargetKind::SplitDivider,
                            resting,
                            self.theme,
                            self.clock,
                            self.reduced_motion,
                        );
                        entry.access = access.to_vec();
                        entry.box_path = box_path.to_vec();
                        entry.kind = TargetKind::SplitDivider;
                        entry.split_key = Some(split_key);
                        entry.tree = tree;
                        entry.scope = parent_scope;
                        entry.parent_focus = parent_focus;
                        if !self.mount.seen_targets.iter().any(|seen| seen == &key) {
                            self.mount.seen_targets.push(key);
                        }
                    }
                }
            }
        }
    }
}

/// 沿元素树（根 + `Pressable` 缓存内容）求值需要更新的内容闭包，并按 lowering 顺序收集 `Text` 叶。
///
/// 只有公共状态快照或页面代次发生变化时才重新求值内容闭包；保留旧缓存内容继续遍历以更新嵌套目标并
/// 收集其中的文本。
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn eval_walk<M: Clone + 'static>(
    element: &Element<M>,
    prefix: &str,
    access: &mut Vec<LowerStep>,
    mount: &mut MountState<M>,
    theme: &Theme,
    clock: &Arc<dyn Clock + Send + Sync>,
    reduced_motion: ReducedMotion,
    generation: u64,
    texts: &mut Vec<Text>,
    text_keys: &mut Vec<String>,
    viewport: Size,
) {
    if let Some(text) = element.as_text() {
        texts.push(text.clone());
        // 与 `live_texts` 平行的元素身份路径（语义节点 Text 的 bounds 与 SemanticRecord 按它查几何）。
        text_keys.push(format!("{prefix}{}", access_key(access)));
        return;
    }
    if element.as_box().is_some() {
        return;
    }
    // 虚拟列表：按节点数据配置内核（逻辑项数/按需 key 源/高度/overscan/选中 key），按估计视口求实现集合并把
    // 实现项缓存在节点上（只对实现索引调用一次 key_at 与 item 闭包）；随后递归收集实现项内的文本与交互目标。
    if let Some(ops) = element.node().as_virtual_list() {
        let key = format!("{prefix}{}", access_key(access));
        let kernel = mount
            .virtual_lists
            .entry(key.clone())
            .or_insert_with(|| ops.new_kernel());
        if let Err(error) = ops.update_kernel(kernel.as_mut(), &key, theme, viewport) {
            mount.virtual_error = Some(error.message().to_owned());
            return;
        }
        for (_, id, item) in ops.cached_items() {
            access.push(LowerStep::ItemId(id));
            eval_walk(
                &item,
                prefix,
                access,
                mount,
                theme,
                clock,
                reduced_motion,
                generation,
                texts,
                text_keys,
                viewport,
            );
            access.pop();
        }
        return;
    }
    let any = element.node().as_any();
    if let Some(pressable) = any.downcast_ref::<PressableNode<M>>() {
        let key = format!("{prefix}{}", access_key(access));
        let resting = state_layer::InteractionState::new();
        let parent = ParentAttrs::from_snapshot(&pressable.target_state(&resting));
        let entry = ensure_entry(
            mount,
            &key,
            access,
            TargetKind::Pressable,
            parent,
            theme,
            clock,
            reduced_motion,
        );
        let desired = pressable.target_state(entry.layer.state());
        if entry.content.is_none() || entry.snapshot != desired || entry.generation != generation {
            entry.content = Some(pressable.evaluate(&desired));
            entry.snapshot = desired;
            entry.generation = generation;
        }
        let content = mount
            .targets
            .get_mut(&key)
            .and_then(|entry| entry.content.take());
        if let Some(content) = content {
            access.push(LowerStep::Content);
            eval_walk(
                &content,
                prefix,
                access,
                mount,
                theme,
                clock,
                reduced_motion,
                generation,
                texts,
                text_keys,
                viewport,
            );
            access.pop();
            if let Some(entry) = mount.targets.get_mut(&key) {
                entry.content = Some(content);
            }
        }
        return;
    }
    if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
        access.push(LowerStep::Content);
        eval_walk(
            scope.content(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
        return;
    }
    if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
        eval_walk(
            wrapper.inner(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        return;
    }
    // 浮层节点：基础树与其内容树里的触发者按基础 lowering 的同一身份路径（Content 步）求值；浮层内容由
    // evaluate_live 在本轮末尾以 overlay:<key> 前缀单独求值（Popup/Modal），这里不进入内容子树；
    // Modal/ToastHost 在基础树 lowering 里是零尺寸占位，不进入任何子项。
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        access.push(LowerStep::Content);
        eval_walk(
            node.trigger(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
        return;
    }
    if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
        access.push(LowerStep::Content);
        eval_walk(
            node.trigger(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
        return;
    }
    if any.downcast_ref::<ModalNode<M>>().is_some()
        || any.downcast_ref::<ToastHostNode<M>>().is_some()
    {
        return;
    }
    for (index, child) in element.node().children().iter().enumerate() {
        access.push(LowerStep::Child(index));
        eval_walk(
            child,
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
    }
}

/// 从根元素（`Pressable` 的内容与浮层触发者沿身份表缓存下降、虚拟列表的实现项缓存按 `/@<id>` 段展开）
/// 按身份路径定位任意元素。返回拥有的 `Element`（克隆共享不可变节点，廉价），虚拟列表项不在元素树常驻子项里
/// 也可沿缓存定位。
fn locate_element<M: Clone + 'static>(
    element: &Element<M>,
    rest: &[LowerStep],
    prefix: &mut Vec<LowerStep>,
    key_prefix: &str,
    targets: &BTreeMap<String, TargetEntry<M>>,
) -> Option<Element<M>> {
    if rest.is_empty() {
        return Some(element.clone());
    }
    let node = element.node();
    let any = node.as_any();
    if any.downcast_ref::<PressableNode<M>>().is_some() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        let key = format!("{key_prefix}{}", access_key(prefix));
        let content = targets.get(&key)?.content.as_ref()?.clone();
        prefix.push(LowerStep::Content);
        let found = locate_element(&content, tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        prefix.push(LowerStep::Content);
        let found = locate_element(scope.content(), tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(popup) = any.downcast_ref::<PopupNode<M>>() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        prefix.push(LowerStep::Content);
        let found = locate_element(popup.trigger(), tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(tooltip) = any.downcast_ref::<TooltipNode<M>>() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        prefix.push(LowerStep::Content);
        let found = locate_element(tooltip.trigger(), tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
        return locate_element(wrapper.inner(), rest, prefix, key_prefix, targets);
    }
    let (step, tail) = rest.split_first()?;
    match step {
        LowerStep::Child(index) => {
            let child = node.children().get(*index)?.clone();
            prefix.push(LowerStep::Child(*index));
            let found = locate_element(&child, tail, prefix, key_prefix, targets);
            prefix.pop();
            found
        }
        LowerStep::ItemId(id) => {
            // 虚拟列表实现项：从节点本帧缓存的实现项里按稳定 id 取元素（回收的项不在缓存里，定位返回 None）。
            let ops = node.as_virtual_list()?;
            let item = ops
                .cached_items()
                .into_iter()
                .find(|(_, current, _)| current == id)
                .map(|(_, _, element)| element)?;
            prefix.push(LowerStep::ItemId(*id));
            let found = locate_element(&item, tail, prefix, key_prefix, targets);
            prefix.pop();
            found
        }
        LowerStep::Content => None,
    }
}

/// 运行时核心（平台无关，crate 私有）：状态、视图/更新回调、消息邮箱、焦点/键盘/指针模型与
/// 当前挂载树的根元素。适配层的根视图持有一个 `Rc<RefCell<RuntimeCore>>`，在每帧开头调用
/// [`step`](Self::step) 处理消息与重建，再读取 [`current`](Self::current) 布局与绘制。
///
/// 设计决定：核心与适配层之间只通过 `Element<M>` 交换视图描述；`Box`/`Text` 的布局与绘制复用
/// 现有 Box 与排版/绘制路径（不在核心内重复一份几何）。后续子系统接入时在 `mount` 阶段按
/// `ElementNode::as_any().downcast_ref` 扩展节点类别，并按 `MountedNode` 的接口挂到同一帧管线上。
// 运行时核心是整帧管线的单一聚合点，四个布尔量各自独立地记录不同子系统的状态（语义缓存失效、
// 窗口失焦、活动指示循环、按下修饰键），并不构成互斥状态机；拆成枚举反而会让跨子系统读写变绕。
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct RuntimeCore<S: 'static, M: Clone + 'static> {
    state: Option<S>,
    view: ViewFn<S, M>,
    update: UpdateFn<S, M>,
    sender: MessageSender<M>,
    current: Option<Element<M>>,
    /// 宿主主题（挂载 lowering、SplitPane 几何与状态层着色共用同一份已预热主题）。
    theme: Theme,
    /// 注入时钟（状态层/过渡与注入时刻读取；与适配层 `ViewRoot` 同一对象）。
    clock: Arc<dyn Clock + Send + Sync>,
    /// 窗口焦点模型（挂载的焦点目标/作用域按身份注册/移除，重建保留模型）。
    focus: FocusModel,
    /// 键盘分发器（IME > 浮层 > Tab > 控件本地键 > 上下文/全局快捷键；命令由运行时消费）。
    keys: KeyDispatcher,
    /// 指针状态机（hover/pressed/捕获/拖拽；命中由最终布局与有效裁剪驱动）。
    pointer: PointerModel,
    /// 减少动态效果（传给每个状态层的过渡运行器）。
    reduced_motion: ReducedMotion,
    /// 视图调用次数（每次挂载/重建一次；CPU 测试核对「每批一次 view」）。
    views: u64,
    /// 更新调用次数（每条消息一次 `update`）。
    updates: u64,
    /// `step` 调用次数（帧步进；初始挂载不算）。
    frames: u64,
    /// 交互挂载身份表（跨帧/跨重建保留状态层与作用域）。
    mount: MountState<M>,
    /// 最近一次布局帧的挂载结果（布局树、状态层叠画、焦点环、文本项与命中映射）。
    scene: Option<FrameScene>,
    /// 本帧按 lowering 顺序收集的 `Text` 叶（与 `FrameScene::text_items` 对齐）。
    live_texts: Vec<Text>,
    /// 每窗口图像阶段报告的已加载来源固有逻辑尺寸（来源 → dp）；供图像叶 lowering 取缓存元数据。
    image_intrinsics: HashMap<ImageIntrinsicKey, Size>,
    /// 每窗口图像阶段报告的 Error 状态图像项（元素身份路径；根图像为 `/`）。语义节点据此给出
    /// 「无法加载图片」描述（accessibility.md §4/§5：加载失败要可读，不只靠占位图形）。
    image_failures: BTreeSet<String>,
    /// 最近一次布局帧收集的布局内图像叶（按 lowering 顺序；Adaptive 只含选中方案内的叶）。
    image_items: Vec<FrameImageItem<M>>,
    /// 与 `live_texts` 平行的元素身份路径（`eval_walk` 收集）。
    live_text_keys: Vec<String>,
    /// 有效 UI 缩放（语义 bounds 的 dp → 物理像素换算；`ViewRoot` 开窗口时设置，CPU 测试默认 1.0）。
    ui_scale: UiScale,
    /// 最近一帧的视口尺寸（dp；语义根 Window bounds 与视口裁剪）。
    viewport_dp: Size,
    /// 缓存的语义树与快照（`semantics_dirty` 时由 [`refresh_semantics`](Self::refresh_semantics) 重建）。
    semantics: Option<BuiltSemantics>,
    /// 语义树缓存是否失效（重建/布局/焦点/指针/窗口失焦后置真）。
    semantics_dirty: bool,
    /// 页面代次：每次重建 +1，`Pressable` 内容据此强制重新求值。
    page_generation: u64,
    /// 窗口当前是否失去激活（失焦期间状态层不再接收 hover/焦点事件，直到下一次输入）。
    window_blurred: bool,
    /// 当前帧是否存在需要连续帧的活动指示（Spinner/Progress 不定循环）且未开启减少动态效果。
    motion_active: bool,
    /// 本帧待入队的 `on_resize` 消息（每帧每个分隔条至多一条，最终值以 `SplitState` 为准）。
    pending_resize: BTreeMap<String, M>,
    /// 尚未接线命令的记录（文本输入/滚动/浮层关闭/快捷键由后续批次消费）。
    deferred_commands: Vec<KeyCommand>,
    /// 键盘 Space 按下挂起的目标（按下显示 pressed 视觉，释放激活后清除）。
    key_pressed: Option<FocusId>,
    /// 滚动接线：按句柄身份保存 `on_scroll` 节流与观察偏移、悬停/靠近状态的运行时协议。
    scroll: ScrollRuntime,
    /// 最近一次 lowering 收集的滚动挂载元数据（预序；与 `scroll_frames`/`scroll_bars` 对齐）。
    scroll_mounts: Vec<ScrollMount<M>>,
    /// 最近一帧布局后的滚动区域快照（预序、窗口坐标几何；指针/键盘路由与帧截止时间用）。
    scroll_frames: Vec<ScrollAreaFrame>,
    /// 最近一帧的滚动条绘制数据（预序；适配层追加在文本项之后绘制）。
    scroll_bars: Vec<ScrollBarLayer>,
    /// 活跃滚动区域的焦点目标（下标与 `scroll_frames` 相同；稳定 id `scroll:<handle>`）。
    scroll_targets: Vec<FocusId>,
    /// 上次做过焦点最小滚入的焦点目标：只在焦点目标变化时调用 `reveal_rect`（避免每帧滚动/抖动）。
    last_focus_reveal: Option<FocusId>,
    /// 过渡 token（滚动条淡出/动画时长的唯一来源）。
    scroll_tokens: TransitionTokens,
    /// 正在拖动的滚动区域下标（指针捕获由滚动运行时持有：窗口内离开轨道/视口继续追踪）。
    scroll_drag: Option<usize>,
    /// 窗口级浮层接线（声明收集→宿主/焦点/Toast/Tooltip/过渡；见 `overlays_wiring`）。
    overlays: OverlayWiring<M>,
    /// 最近一次布局记录的浮层触发者锚点（声明键 → 窗口坐标 dp）。
    overlay_anchors: BTreeMap<OverlayKey, Rect>,
    /// 本次指针按下的 Shift 状态（Shift+点击扩展文本选区；由适配层在按下前设置）。
    pointer_shift: bool,
    /// 基础树 lowering 记录的触发者焦点目标（Popup/Tooltip 触发者子树内首个目标，打开时作焦点 opener）。
    overlay_trigger_focus: BTreeMap<OverlayKey, FocusId>,
    /// Toast 动作/关闭按钮的焦点目标（每帧同步；每条 Toast 先动作后关闭，追加在窗口焦点顺序末尾）。
    toast_focus_targets: Vec<FocusId>,
    /// 指针当前悬停/按下的 Toast 按钮命中（Toast 按钮状态层绘制用；Surface/取消时清空）。
    toast_hover: Option<ToastHit>,
    toast_pressed: Option<ToastHit>,
    /// Toast 动作/关闭按钮的状态层（按焦点目标 id；hover/pressed/focused 权重过渡与绘制共用）。
    toast_layers: BTreeMap<FocusId, StateLayer>,
    /// 尚未被语义树/live region 取走的 Toast 公告暂存（只在模型 Announce 事件时追加，不重复播报）。
    overlay_announcements: Vec<ToastAnnouncement>,
    /// 最近一次被语义树消费的公告（live region 节点来源；新公告到达时整体替换，避免每次重建丢失）。
    semantic_announcements: Vec<ToastAnnouncement>,
    /// 组合框关闭态 Up/Down 的待展开步进（触发控件焦点 id, 步进）：打开后的下一帧在列表里前进一步。
    pending_expand: Option<(FocusId, ExpandStep)>,
    /// 虚拟列表 typeahead 缓冲（只对带惰性标签来源的列表生效；非字符键/指针按下/浮层开关清空）。
    virtual_typeahead: TypeaheadBuffer,
    /// 上一次观察到的打开中浮层键集合（浮层打开/关闭转变时清空键盘与虚拟列表 typeahead 缓冲）。
    open_overlays_snapshot: BTreeSet<OverlayKey>,
}

/// 收集当前帧的元素几何索引（按元素身份路径先序；只含已挂载/选中节点）。
/// 活动指示的循环周期（秒）：取标准过渡 `ProgressLoop` 的时长角色（`slow`，线性缓动）；非正或非有限时
/// 返回 `None`（不循环、不请求动画帧，保持静态）。
fn progress_period(tokens: &TransitionTokens) -> Option<f64> {
    let period = tokens.duration(StandardTransition::ProgressLoop.timing().duration());
    let seconds = period.as_secs_f64();
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// 活动指示的循环相位 `0..=1`：减少动态效果下恒为 0（静态忙碌表达）；否则按注入时钟的绝对时间对
/// `ProgressLoop` 周期取模（`linear` 缓动即恒等推进，不依赖真实 sleep 或系统时间）。
fn progress_phase(tokens: &TransitionTokens, now: Duration, reduced_motion: ReducedMotion) -> f64 {
    if reduced_motion.is_reduced() {
        return 0.0;
    }
    progress_period(tokens).map_or(0.0, |period| {
        let elapsed = now.as_secs_f64() % period;
        (elapsed / period).clamp(0.0, 1.0)
    })
}

/// 收集 laid 树里带 `Activity` 声明的活动指示绘制项（先父后子；相位由运行时统一给出）。
///
/// 盒子本身的背景/边框/圆角/裁剪已由基础场景绘制；这里只产出运行时叠加绘制的弧或进度段。
fn collect_motion_items(laid: &LaidOutBox, phase: f64, theme: &Theme) -> Vec<MotionPaintItem> {
    fn visit(node: &LaidOutBox, phase: f64, theme: &Theme, items: &mut Vec<MotionPaintItem>) {
        if let Some(activity) = node.paint.activity {
            let snapshot = theme.snapshot();
            let (kind, track, color_token) = match activity {
                Activity::Spinner { color } => (MotionPaintKind::Spinner, None, color),
                Activity::Indeterminate { fill } => (
                    MotionPaintKind::Indeterminate,
                    node.paint
                        .background
                        .map(|token| crate::color::resolve(snapshot, token)),
                    fill,
                ),
            };
            items.push(MotionPaintItem {
                kind,
                rect: node.geometry.border_box,
                clip: node.geometry.effective_clip,
                radius_dp: node.paint.radius,
                border_dp: node.paint.border_width,
                track,
                color: crate::color::resolve(snapshot, color_token),
                phase,
            });
        }
        for child in &node.children {
            visit(child, phase, theme, items);
        }
    }
    let mut items = Vec::new();
    visit(laid, phase, theme, &mut items);
    items
}

/// 收集当前帧的元素几何索引（按元素身份路径先序；只含已挂载/选中节点）。
fn collect_geometry_nodes<M: Clone + 'static>(
    current: &Element<M>,
    mount: &MountState<M>,
    splits: &[SplitRuntime],
) -> Vec<GeometryNode> {
    let mut nodes = Vec::new();
    let mut access = Vec::new();
    let mut box_path = Vec::new();
    geometry_element(
        current,
        &mut access,
        &mut box_path,
        mount,
        &mount.adaptives,
        splits,
        &mut nodes,
    );
    nodes
}

/// 记录一个已挂载元素的几何条目；Adaptive 未选方案经 `translate_path` 返回 `None` 而自然略过。
fn geometry_push(
    access: &[LowerStep],
    box_path: &[usize],
    kind: GeometryNodeKind,
    adaptives: &[AdaptiveRecord],
    nodes: &mut Vec<GeometryNode>,
) {
    let Some(laid_path) = translate_path(box_path, adaptives) else {
        return;
    };
    nodes.push(GeometryNode {
        path: access_key(access),
        kind,
        laid_path,
    });
}

/// 按元素身份路径遍历元素树，产出与 lowering 顺序一致的几何索引。
///
/// `SemanticWrapper` 透明（不产生步骤/不覆盖被包装元素）；`Pressable`/`FocusScope` 内容以 `Content`
/// 步骤下降并共用同一 Box 槽位；`Adaptive` 只进入选中方案（与运行时挂载/命中一致）；`SplitPane` 额外
/// 产出合成视觉分隔条（laid 子项 2）。`Box` 子项没有 `Element` 表示，按 Box 树子项序号继续。
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // 各类元素的分支与子项下降规则按 lowering 顺序完整展开，便于与挂载/命中对照。
fn geometry_element<M: Clone + 'static>(
    element: &Element<M>,
    access: &mut Vec<LowerStep>,
    box_path: &mut Vec<usize>,
    mount: &MountState<M>,
    adaptives: &[AdaptiveRecord],
    splits: &[SplitRuntime],
    nodes: &mut Vec<GeometryNode>,
) {
    match element.node().kind() {
        "semantic" => {
            if let Some(inner) = element.node().children().first() {
                geometry_element(inner, access, box_path, mount, adaptives, splits, nodes);
            }
        }
        // FocusScope 内容、Popup/Tooltip 的触发者都与 lowering 同样下降 Content 步并共用同一 Box 槽位。
        "focus_scope" | "popup" | "tooltip" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            if let Some(content) = element.node().children().first() {
                access.push(LowerStep::Content);
                geometry_element(content, access, box_path, mount, adaptives, splits, nodes);
                access.pop();
            }
        }
        "pressable" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            let key = access_key(access);
            if let Some(content) = mount
                .targets
                .get(&key)
                .and_then(|entry| entry.content.as_ref())
            {
                access.push(LowerStep::Content);
                geometry_element(content, access, box_path, mount, adaptives, splits, nodes);
                access.pop();
            }
        }
        "box" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            if let Some(scene) = element.as_box() {
                geometry_box_tree(scene, access, box_path, adaptives, nodes);
            }
        }
        // Modal/ToastHost 在基础布局里是零尺寸占位；内容子树由运行时独立 laid 树挂载，不在基础几何索引里。
        "modal" | "toast-host" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
        }
        "text" => geometry_push(access, box_path, GeometryNodeKind::Text, adaptives, nodes),
        "image" => geometry_push(access, box_path, GeometryNodeKind::Image, adaptives, nodes),
        "icon-glyph" => geometry_push(access, box_path, GeometryNodeKind::Icon, adaptives, nodes),
        "scroll" => {
            // 滚动区域：占位盒为本节点（laid 路径 = 本槽位），内容 lowering 为占位盒子项 0（与
            // `ScrollMount`/`geometry_element` 的 `Child(0)`/子项序号约定一致）。
            geometry_push(access, box_path, GeometryNodeKind::Scroll, adaptives, nodes);
            if let Some(content) = element.node().children().first() {
                access.push(LowerStep::Child(0));
                box_path.push(0);
                geometry_element(content, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
        }
        "adaptive" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            let selected = adaptives
                .iter()
                .find(|record| record.tree.is_none() && record.box_path == *box_path)
                .and_then(|record| record.selected_position);
            if let Some(position) = selected
                && let Some(child) = element.node().children().get(position)
            {
                access.push(LowerStep::Child(position));
                box_path.push(position);
                geometry_element(child, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
        }
        "virtual_list" => {
            // 虚拟列表：占位盒几何 + 每个实现项（按实现升序 = 占位盒 laid 子项下标）沿节点本帧缓存递归；
            // 实现项的身份段 `/@<id>` 与交互目标/焦点 id/语义节点的路径一致。
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            if let Some(ops) = element.node().as_virtual_list() {
                for (position, (_, id, item)) in ops.cached_items().into_iter().enumerate() {
                    access.push(LowerStep::ItemId(id));
                    box_path.push(position);
                    geometry_element(&item, access, box_path, mount, adaptives, splits, nodes);
                    box_path.pop();
                    access.pop();
                }
            }
        }
        "split" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            for (index, child) in element.node().children().iter().enumerate() {
                access.push(LowerStep::Child(index));
                box_path.push(index);
                geometry_element(child, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
            if splits
                .iter()
                .any(|split| split.tree.is_none() && split.access.as_slice() == access.as_slice())
                && let Some(mut divider_path) = translate_path(box_path, adaptives)
            {
                divider_path.push(2);
                nodes.push(GeometryNode {
                    path: format!("{}#divider", access_key(access)),
                    kind: GeometryNodeKind::Divider,
                    laid_path: divider_path,
                });
            }
        }
        _ => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            for (index, child) in element.node().children().iter().enumerate() {
                access.push(LowerStep::Child(index));
                box_path.push(index);
                geometry_element(child, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
        }
    }
}

/// `Box` 子项树：子项不是 `Element`，按声明顺序追加 `Child(index)`/子项序号（与既有 `/0`、`/0/0` 路径一致）。
fn geometry_box_tree(
    scene: &GelvBox,
    access: &mut Vec<LowerStep>,
    box_path: &mut Vec<usize>,
    adaptives: &[AdaptiveRecord],
    nodes: &mut Vec<GeometryNode>,
) {
    for (index, child) in scene.children.iter().enumerate() {
        access.push(LowerStep::Child(index));
        box_path.push(index);
        geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
        geometry_box_tree(child, access, box_path, adaptives, nodes);
        box_path.pop();
        access.pop();
    }
}

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 由宿主拆分出的输入建立运行时核心（`initial` 已在开窗前校验并检查可挂载）。
    pub(crate) fn new(parts: ViewHostParts<S, M>) -> Self {
        let theme = parts.theme.clone();
        let clock = Arc::clone(&parts.clock);
        let scroll_tokens = TransitionTokens::from_theme(&theme);
        let overlays = OverlayWiring::new(&theme, Arc::clone(&clock), parts.reduced_motion);
        Self {
            state: Some(parts.state),
            view: parts.view,
            update: parts.update,
            sender: parts.sender,
            current: Some(parts.initial),
            theme,
            clock,
            focus: FocusModel::new(),
            keys: KeyDispatcher::new(),
            pointer: PointerModel::new(),
            reduced_motion: parts.reduced_motion,
            views: 1,
            updates: 0,
            frames: 0,
            mount: MountState::new(),
            scene: None,
            live_texts: Vec::new(),
            image_intrinsics: HashMap::new(),
            image_failures: BTreeSet::new(),
            image_items: Vec::new(),
            live_text_keys: Vec::new(),
            ui_scale: UiScale::ONE,
            viewport_dp: Size::default(),
            semantics: None,
            semantics_dirty: true,
            page_generation: 1,
            window_blurred: false,
            motion_active: false,
            pending_resize: BTreeMap::new(),
            deferred_commands: Vec::new(),
            key_pressed: None,
            scroll: ScrollRuntime::new(),
            scroll_mounts: Vec::new(),
            scroll_frames: Vec::new(),
            scroll_bars: Vec::new(),
            scroll_targets: Vec::new(),
            last_focus_reveal: None,
            scroll_tokens,
            scroll_drag: None,
            overlays,
            overlay_anchors: BTreeMap::new(),
            pointer_shift: false,
            overlay_trigger_focus: BTreeMap::new(),
            toast_focus_targets: Vec::new(),
            toast_hover: None,
            toast_pressed: None,
            toast_layers: BTreeMap::new(),
            overlay_announcements: Vec::new(),
            semantic_announcements: Vec::new(),
            pending_expand: None,
            virtual_typeahead: TypeaheadBuffer::default(),
            open_overlays_snapshot: BTreeSet::new(),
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

    /// 浮层接线只读访问（测试与几何读回）。
    #[allow(dead_code)]
    pub(crate) fn overlays(&self) -> &OverlayWiring<M> {
        &self.overlays
    }

    /// 浮层接线与焦点模型的联合可变访问（适配层做同步/tick/打开/关闭时用；两个字段互不重叠）。
    pub(crate) fn overlays_and_focus(&mut self) -> (&mut OverlayWiring<M>, &mut FocusModel) {
        (&mut self.overlays, &mut self.focus)
    }

    /// 取出当前根元素（一帧内适配层做浮层内容查找时需要临时移出；结束必须归还）。
    pub(crate) fn take_current(&mut self) -> Option<Element<M>> {
        self.current.take()
    }

    /// 归还当前根元素。
    pub(crate) fn restore_current(&mut self, element: Element<M>) {
        self.current = Some(element);
    }

    /// 最近一次布局记录的浮层锚点（声明键 → 窗口坐标 dp）。
    #[must_use]
    pub(crate) fn overlay_anchors(&self) -> &BTreeMap<OverlayKey, Rect> {
        &self.overlay_anchors
    }

    /// 设置有效 UI 缩放（`ViewRoot` 开窗时按系统 DPI 与应用缩放传入；变更会让语义 bounds 失效）。
    pub(crate) fn set_ui_scale(&mut self, ui_scale: UiScale) {
        if self.ui_scale != ui_scale {
            self.ui_scale = ui_scale;
            self.semantics_dirty = true;
        }
    }

    /// 设置当前视口尺寸（dp；文本根没有布局帧，由适配层提供语义根 Window 的 bounds 来源）。
    pub(crate) fn set_viewport_dp(&mut self, viewport_dp: Size) {
        if self.viewport_dp != viewport_dp {
            self.viewport_dp = viewport_dp;
            self.semantics_dirty = true;
        }
    }

    /// 适配层在浮层打开/焦点提示写入/Toast 焦点目标同步之后调用：立即把焦点/悬停变化对账进状态层，使
    /// 焦点环与状态过渡从本帧时钟开始计时（否则冻结时钟下要等下一帧才启动过渡，环会延迟可见）。
    pub(crate) fn reconcile_after_overlay(&mut self, now: Duration) {
        self.sync_toast_layers(now);
        self.sync_overlay_transitions();
        let _ = self.reconcile_layers();
    }

    /// 浮层打开/关闭转变时清空键盘与虚拟列表的 typeahead 缓冲（listbox.md §5：列表关闭与再次打开都清空）。
    /// 以宿主里处于 Opening/Open 的浮层键集合为转变依据（页面写回 `open` 或接线 dismiss 都会在宿主状态体现）。
    pub(crate) fn sync_overlay_transitions(&mut self) {
        let host = self.overlays.host();
        let current: BTreeSet<OverlayKey> = host
            .effective_order()
            .into_iter()
            .filter(|key| matches!(host.state(key), OverlayState::Opening | OverlayState::Open))
            .collect();
        if current != self.open_overlays_snapshot {
            self.open_overlays_snapshot = current;
            self.keys.reset_typeahead();
            self.virtual_typeahead.clear();
        }
    }

    /// 浮层打开时的焦点提示（适配层在 complete_open 前写入接线）：opener = 触发者子树内首个焦点目标
    /// （Popup/Tooltip 触发者；Modal 无触发者时取当前焦点目标——即刚激活打开它的控件）；initial = 内容里
    /// 首个可启用可聚焦目标（按挂载顺序；没有则 None，由 FocusModel 决定首个成员）。内容含虚拟列表时优先取
    /// 该列表当前活动项（Select 列表：选中且启用项优先，否则首个启用项；无启用项时退回首焦点目标/焦点槽）。
    pub(crate) fn overlay_focus_hint(
        &self,
        key: &OverlayKey,
    ) -> crate::overlays_wiring::OverlayFocusHint {
        let prefix = format!("overlay:{}/", key.as_str());
        // 虚拟列表活动项：内核按「选中优先否则首个启用项」解析并作为固定项实现；取它的行根目标作初始焦点。
        let virtual_active = self
            .mount
            .virtual_lists
            .iter()
            .filter_map(|(origin, kernel)| {
                let id = kernel.active_id()?;
                let entry = self.mount.targets.get(&format!("{origin}/@{id}"))?;
                (entry.active
                    && entry.tree.as_ref() == Some(key)
                    && entry.kind == TargetKind::Pressable
                    && entry.focusable
                    && !entry.parent.disabled
                    && !entry.parent.loading)
                    .then(|| (entry.order, entry.focus_id.clone()))
            })
            .min_by_key(|(order, _)| *order);
        // 初始焦点 = 内容里 lowering 顺序最靠前的可聚焦项（Pressable 目标与文本输入共用顺序号；
        // 注册/Tab 顺序仍是 Pressable 先、文本输入后，与基础树同一约定）。
        let first_target = self
            .mount
            .seen_targets
            .iter()
            .filter(|target| target.starts_with(&prefix))
            .filter_map(|target| {
                let entry = self.mount.targets.get(target)?;
                (entry.active
                    && entry.kind == TargetKind::Pressable
                    && entry.focusable
                    && !entry.parent.disabled
                    && !entry.parent.loading)
                    .then(|| (entry.order, entry.focus_id.clone()))
            })
            .min_by_key(|(order, _)| *order);
        let first_input = self
            .mount
            .text_input_places
            .iter()
            .filter(|place| place.key.starts_with(&prefix) && !place.disabled)
            .min_by_key(|place| place.order)
            .map(|place| (place.order, place.focus_id.clone()));
        let initial = match (virtual_active, first_target, first_input) {
            (Some(active), _, _) => Some(active.1),
            (None, Some(a), Some(b)) => Some(if a.0 <= b.0 { a.1 } else { b.1 }),
            (None, Some(a), None) => Some(a.1),
            (None, None, Some(b)) => Some(b.1),
            (None, None, None) => None,
        };
        let opener = self
            .overlay_trigger_focus
            .get(key)
            .cloned()
            .or_else(|| self.focus.focused().cloned());
        crate::overlays_wiring::OverlayFocusHint { opener, initial }
    }

    /// 配置了容器焦点环的 FocusScope（`focus_ring`）：焦点在其作用域内且焦点可见时返回（作用域身份键, 圆角 token）；
    /// 优先取最近的匹配 laid 树的作用域。返回 Some 时焦点目标的自身焦点环不再重复绘制。
    fn focused_scope_ring(&self, tree: Option<&OverlayKey>) -> Option<(String, Token<Length>)> {
        if !self.focus.focus_visible() {
            return None;
        }
        let focused = self.focus.focused()?;
        let target = self.focus.target(focused)?;
        let scope_id = target.scope_id()?;
        for id in self.focus.scope_chain(scope_id) {
            let Some(scope) = self
                .mount
                .scopes
                .values()
                .find(|scope| scope.id == id && scope.active && scope.tree.as_ref() == tree)
            else {
                continue;
            };
            if let Some(radius) = scope.focus_ring {
                return Some((scope.key.clone(), radius));
            }
        }
        None
    }

    /// Toast 动作/关闭按钮的绘制状态（hover/pressed 来自运行时指针跟踪；focused/focus_visible 来自焦点模型）。
    /// 供适配层绘制按钮状态层与窗口级焦点环（焦点暂停计时仍由 sync_toast_focus_targets/set_toast_focused 管）。
    pub(crate) fn toast_paint_state(&self, info: &ToastInfo) -> ToastPaintState {
        let hovered = self.toast_hover;
        let pressed = self.toast_pressed;
        let focused = self.focus.focused();
        let focus_visible = self.focus.focus_visible();
        let state = |hit: ToastHit, focus_id: FocusId| {
            let weights = self
                .toast_layers
                .get(&focus_id)
                .map_or_else(state_layer::StateWeights::default, StateLayer::weights);
            ToastButtonState {
                hovered: hovered == Some(hit),
                pressed: pressed == Some(hit) || self.key_pressed.as_ref() == Some(&focus_id),
                focused: focused == Some(&focus_id),
                focus_visible: focus_visible && focused == Some(&focus_id),
                weights,
            }
        };
        ToastPaintState {
            action: info
                .action_label
                .as_ref()
                .map(|_| state(ToastHit::Action(info.id), toast_action_focus_id(info.id))),
            close: info
                .dismissible
                .then(|| state(ToastHit::Close(info.id), toast_close_focus_id(info.id))),
        }
    }

    /// 同步/推进 Toast 动作与关闭按钮的状态层（按焦点目标 id）：确保每个可见可交互 Toast 的按钮都有状态层，
    /// 移除已消失按钮的层，并按当前指针悬停/按下（含键盘 Space 挂起）、焦点与窗口激活状态下发事件；`now` 用于
    /// 推进 hover/pressed 权重过渡。Toast 按钮没有 disabled/loading 状态入口（模型未提供），始终按启用处理。
    pub(crate) fn sync_toast_layers(&mut self, now: Duration) {
        // 可见条目参与交互；Closing 条目仍绘制 pressed/hover 的淡出，直到宿主移除后才丢弃状态层。
        let visible = match self.overlays.toast_model() {
            Some(model) => {
                let mut ids = model.visible_ids();
                ids.extend(model.closing_ids());
                ids
            }
            None => Vec::new(),
        };
        let mut desired: Vec<(FocusId, ToastHit)> = Vec::new();
        for id in &visible {
            let Some(info) = self.overlays.toast_info(*id) else {
                continue;
            };
            if !info.interactive {
                continue;
            }
            if info.action_label.is_some() {
                desired.push((toast_action_focus_id(*id), ToastHit::Action(*id)));
            }
            if info.dismissible {
                desired.push((toast_close_focus_id(*id), ToastHit::Close(*id)));
            }
        }
        // 移除已消失按钮的状态层（丢弃未拉取的完成事件；按钮重新出现时从静止状态开始）。
        self.toast_layers
            .retain(|id, _| desired.iter().any(|(want, _)| want == id));
        for (focus_id, _) in &desired {
            if !self.toast_layers.contains_key(focus_id) {
                self.toast_layers.insert(
                    focus_id.clone(),
                    StateLayer::new(&self.theme, Arc::clone(&self.clock), self.reduced_motion),
                );
            }
        }
        let focused = self.focus.focused().cloned();
        let focus_visible = self.focus.focus_visible();
        let blurred = self.window_blurred;
        let hover = self.toast_hover;
        let pressed_pointer = self.toast_pressed;
        let key_pressed = self.key_pressed.clone();
        for (focus_id, hit) in desired {
            let Some(layer) = self.toast_layers.get_mut(&focus_id) else {
                continue;
            };
            layer.tick(now);
            if blurred {
                // 窗口失焦：清悬停/按下/可见焦点（逻辑焦点保留），与挂载目标状态层同一规则。
                let _ = layer.apply(InteractionEvent::WindowBlur);
                continue;
            }
            let hovered = hover == Some(hit);
            let pressed = pressed_pointer == Some(hit) || key_pressed.as_ref() == Some(&focus_id);
            let focused_now = focused.as_ref() == Some(&focus_id);
            let _ = layer.apply(if hovered {
                InteractionEvent::PointerEnter
            } else {
                InteractionEvent::PointerLeave
            });
            let _ = layer.apply(if pressed {
                InteractionEvent::PointerPress
            } else {
                InteractionEvent::PointerRelease
            });
            if focused_now {
                let _ = layer.apply(InteractionEvent::FocusGained(if focus_visible {
                    FocusSource::Keyboard
                } else {
                    FocusSource::Pointer
                }));
            } else {
                let _ = layer.apply(InteractionEvent::FocusLost);
            }
        }
    }

    /// 同步 Toast 可交互按钮为焦点目标：每条可见且可交互 Toast 依次登记动作（有动作时）与关闭（可关闭时）
    /// 两个 FocusTarget（role Button、tab_stop；追加在窗口焦点顺序末尾——基础树/浮层内容目标之后）；移除已
    /// 消失/不可交互的 Toast 目标；焦点在这些按钮上时设置模型聚焦（暂停计时）。每帧在 Toast 条目镜像同步后调用。
    pub(crate) fn sync_toast_focus_targets(&mut self) {
        let visible = match self.overlays.toast_model() {
            Some(model) => model.visible_ids(),
            None => Vec::new(),
        };
        let mut desired: Vec<(FocusId, String)> = Vec::new();
        for id in &visible {
            let Some(info) = self.overlays.toast_info(*id) else {
                continue;
            };
            if !info.interactive {
                continue;
            }
            if let Some(label) = info.action_label.as_ref() {
                desired.push((toast_action_focus_id(*id), label.clone()));
            }
            if info.dismissible {
                desired.push((toast_close_focus_id(*id), "关闭通知".to_owned()));
            }
        }
        for (focus_id, label) in &desired {
            let _ = self.focus.register_target(
                FocusTarget::new(focus_id.clone())
                    .role(FocusRole::Button)
                    .label(label.clone())
                    .focusable(true)
                    .tab_stop(true),
            );
        }
        let desired_ids: Vec<FocusId> = desired.into_iter().map(|(id, _)| id).collect();
        let stale: Vec<FocusId> = self
            .toast_focus_targets
            .iter()
            .filter(|id| !desired_ids.contains(id))
            .cloned()
            .collect();
        for id in stale {
            let _ = self.focus.remove_target(&id);
        }
        self.toast_focus_targets = desired_ids;
        let focused = self.focus.focused().cloned();
        for id in &visible {
            let focused_on = focused.as_ref().is_some_and(|focus| {
                *focus == toast_action_focus_id(*id) || *focus == toast_close_focus_id(*id)
            });
            self.overlays.set_toast_focused(*id, focused_on);
        }
    }

    /// 尚未被取走的 Toast 公告（live region：polite/assertive 按 tone；不重复播报由模型 Announce 事件保证）。
    #[allow(dead_code)] // 语义树/live region 接线（m4-uia）消费。
    pub(crate) fn overlay_announcements(&self) -> &[ToastAnnouncement] {
        &self.overlay_announcements
    }

    /// 取走全部暂存的 Toast 公告（语义树/live region 消费一次）。
    #[allow(dead_code)] // 语义树/live region 接线（m4-uia）消费。
    pub(crate) fn take_overlay_announcements(&mut self) -> Vec<ToastAnnouncement> {
        std::mem::take(&mut self.overlay_announcements)
    }

    /// 追加 Toast 公告（适配层每帧把接线 tick 产生的公告转入运行时暂存）。
    pub(crate) fn push_overlay_announcements(&mut self, items: Vec<ToastAnnouncement>) {
        if !items.is_empty() {
            // 公告进入语义树 live region：下一次 refresh_semantics 必须重建（即使布局/焦点未变）。
            self.semantics_dirty = true;
        }
        self.overlay_announcements.extend(items);
    }

    /// 浮层/Toast 的语义可见性与输入资格快照（按宿主有效顺序；供语义树/无障碍桥构建隐藏与 inert 状态：
    /// 被模态遮挡/非语义可见的浮层不可达；后台节点在模态打开时 inert 由宿主判断）。
    #[allow(dead_code)] // 语义树/无障碍桥接线（m4-uia）消费。
    pub(crate) fn overlay_visibility(&self) -> Vec<OverlayVisibility> {
        let mut out = Vec::new();
        for key in self.overlays.host().effective_order() {
            if let Some(info) = self.overlays.host().info(&key) {
                out.push(OverlayVisibility {
                    key,
                    parent: info.parent.clone(),
                    modal: info.modal,
                    semantic_visible: info.semantic_visible,
                    can_receive_input: info.can_receive_input,
                    state: info.state,
                });
            }
        }
        out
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

    /// 本帧按 lowering 顺序收集的 `Text` 叶（适配层据此准备排版测量快照）。
    pub(crate) fn live_texts(&self) -> &[Text] {
        &self.live_texts
    }

    /// 最近一次布局帧的挂载结果（适配层绘制与 `ViewGeometry` 读回）。
    pub(crate) fn frame(&self) -> Option<&FrameScene> {
        self.scene.as_ref()
    }

    /// 当前布局树的克隆（兼容保留；测试扩展 `ViewGeometry` 现使用 `frame_geometry_clone`）。
    #[allow(dead_code)]
    pub(crate) fn frame_laid_clone(&self) -> Option<LaidOutBox> {
        self.scene.as_ref().map(|scene| scene.laid.clone())
    }

    /// 根不是布局节点（Image 独立根）时清掉上一帧的布局场景、文本叶、图像叶与语义挂载记录。
    ///
    /// Image 根不参与 `layout_frame` 的 lowering/交互挂载（与 Text 根一样单独走适配层绘制路径），
    /// 上一帧（例如从 Box 根切换过来时）的 `FrameScene`、文本叶、图像叶与语义记录不能沿用到这一帧。
    pub(crate) fn clear_frame(&mut self) {
        self.scene = None;
        self.motion_active = false;
        self.live_texts.clear();
        self.image_items.clear();
        self.live_text_keys.clear();
        self.mount.semantic_records.clear();
        self.semantics_dirty = true;
        self.mount.icons.clear();
        self.mount.icon_semantic_records.clear();
    }

    /// 当前帧的布局树与元素几何索引克隆（测试扩展 `ViewGeometry` 读回用；同一帧原子快照）。
    pub(crate) fn frame_geometry_clone(&self) -> Option<(LaidOutBox, Vec<GeometryNode>)> {
        self.scene
            .as_ref()
            .map(|scene| (scene.laid.clone(), scene.geometry.clone()))
    }

    /// 每窗口图像阶段报告的来源固有逻辑尺寸（来源 → 逻辑 dp 尺寸）；由适配层在轮询后写入。
    pub(crate) fn set_image_intrinsics(&mut self, intrinsics: HashMap<ImageIntrinsicKey, Size>) {
        self.image_intrinsics = intrinsics;
    }

    /// 每窗口图像阶段报告的 Error 状态图像项（元素身份路径；根图像为 `/`）；由适配层在轮询后写入。
    /// 集合变化时使语义树失效，使失败图像的语义节点带上可读描述「无法加载图片」。
    pub(crate) fn set_image_failures(&mut self, failures: BTreeSet<String>) {
        if self.image_failures != failures {
            self.image_failures = failures;
            self.mark_semantics_dirty();
        }
    }

    /// 最近一次布局帧收集的布局内图像叶（按 lowering 顺序；Adaptive 只含选中方案内的叶）。
    pub(crate) fn image_items(&self) -> &[FrameImageItem<M>] {
        &self.image_items
    }

    /// 最近一帧挂载导出的语义记录（供 `m4-uia` 与单元测试读回）。
    #[allow(dead_code)] // 语义树集成与单元测试读回；运行时内部用 `semantic_frame` 按身份路径取 rect。
    pub(crate) fn semantic_records(&self) -> &[SemanticRecord] {
        &self.mount.semantic_records
    }

    /// 重建语义树缓存（仅在 `semantics_dirty` 或尚无缓存时）：从当前根元素与挂载/布局/焦点状态
    /// 组装 `SemanticFrame`，调用 `runtime_semantics::build_frame`。语义作者错误（重复 id、关系目标缺失、
    /// 焦点/模态映射错误、角色/状态/动作不兼容等）返回可读 `UiError`，由宿主结束并返回（不吞诊断）。
    ///
    /// # Errors
    ///
    /// 语义树构建/校验失败时返回 `UiError`；调用方（`ViewRoot`）应结束宿主并返回该错误。
    pub(crate) fn refresh_semantics(&mut self) -> Result<(), UiError> {
        if !self.semantics_dirty
            && self.semantics.is_some()
            && self.overlay_announcements.is_empty()
        {
            return Ok(());
        }
        // 消费本帧公告队列：作为当前 live region 公告保留到下一次新公告到达（快照/live 节点稳定）。
        let pending_announcements = self.take_overlay_announcements();
        if !pending_announcements.is_empty() {
            self.semantic_announcements = pending_announcements;
        }
        let Some(current) = self.current.as_ref() else {
            self.semantics = None;
            self.semantics_dirty = false;
            return Ok(());
        };
        let frame = self.semantic_frame();
        let built = runtime_semantics::build_frame(current, &frame)?;
        self.semantics = Some(built);
        self.semantics_dirty = false;
        Ok(())
    }

    /// 语义树缓存失效：下一次 `refresh_semantics` 重建（重建/布局/焦点/指针/窗口失焦变化后调用）。
    fn mark_semantics_dirty(&mut self) {
        self.semantics_dirty = true;
    }

    /// 当前语义快照（`refresh_semantics` 之后有效；读回、AccessKit 桥与测试用）。
    pub(crate) fn semantics_snapshot(&self) -> Option<&Snapshot> {
        self.semantics.as_ref().map(BuiltSemantics::snapshot)
    }

    /// 当前元素树里的浮层内容声明映射（声明键 → 元素身份路径/内容 origin；Modal 内容子项下标 0、Popup 为 1）。
    fn overlay_origins(&self) -> Vec<runtime_semantics::OverlayOrigin> {
        let Some(current) = self.current.as_ref() else {
            return Vec::new();
        };
        let semantic_paths = semantic_overlay_paths(current);
        overlay_content_keys(current)
            .into_iter()
            .map(|key| {
                let key_text = key.as_str().to_owned();
                let rest = key_text
                    .strip_prefix("root")
                    .unwrap_or(&key_text)
                    .to_owned();
                let decl_path = if rest.is_empty() {
                    "/".to_owned()
                } else {
                    rest
                };
                let is_modal = element_at_path(current, &decl_path)
                    .is_some_and(|element| element.node().kind() == "modal");
                let origin = runtime_semantics::OverlayOrigin::new(key_text.clone(), is_modal);
                match semantic_paths.get(&key_text) {
                    Some(semantic_path) => origin.with_element_path(semantic_path.clone()),
                    None => origin,
                }
            })
            .collect()
    }

    /// 语义 origin → 运行时记录键（基础树 origin 原样；浮层内容 origin 映射到 `overlay:<key>/…`）。
    fn runtime_key_for_origin(&self, origin: &str) -> Option<String> {
        let keys = self.overlay_origins();
        runtime_semantics::runtime_key_for_semantic_origin(&keys, origin)
    }

    /// 浮层内容内的目标当前是否允许接收输入/辅助技术动作（`OverlayHost::can_receive_input`）。
    fn overlay_can_receive(&self, key: &OverlayKey) -> bool {
        self.overlays
            .host()
            .info(key)
            .is_some_and(|info| info.can_receive_input)
    }

    /// 浮层内容记录的窗口语义几何：记录键映射到元素身份路径；用宿主浮层矩形（+ 表面内边距）与内容 laid 树
    /// 合成窗口 dp 矩形（按内容有效裁剪与视口裁掉）；保持基础树与浮层内容路径不混。
    fn overlay_record_semantic_geometry(
        &self,
        overlay_keys: &[runtime_semantics::OverlayOrigin],
        visible: &impl Fn(&OverlayKey) -> bool,
        record: &SemanticRecord,
    ) -> Option<(String, Rect)> {
        let origin = runtime_semantics::semantic_origin_for_runtime_key(overlay_keys, &record.key)?;
        let entry = overlay_keys
            .iter()
            .filter(|entry| {
                origin == entry.content_origin
                    || origin.starts_with(&format!("{}/", entry.content_origin))
            })
            .max_by_key(|entry| entry.content_origin.len())?;
        let key = OverlayKey::new(entry.key.clone());
        if !visible(&key) {
            return None;
        }
        let scene = self.scene.as_ref()?;
        let overlay_scene = scene.overlay_contents.get(&key)?;
        let host_rect = self.overlays.host().info(&key)?.position.rect;
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let laid_path = if let Some(laid_path) = &record.laid_path {
            laid_path.clone()
        } else {
            let rel = origin
                .strip_prefix(&entry.content_origin)
                .unwrap_or("")
                .trim_start_matches('/');
            let box_path = if matches!(record.kind, SemanticRecordKind::Text { .. }) {
                runtime_semantics::origin_box_path(&format!("/{rel}"))
            } else {
                record.box_path.clone()
            };
            translate_path_in(&box_path, &self.mount.adaptives, Some(&key))?
        };
        let node = laid_node_at(&overlay_scene.laid, &laid_path)?;
        let raw = if matches!(record.kind, SemanticRecordKind::Text { .. }) {
            node.geometry.content_box
        } else {
            node.geometry.border_box
        };
        let local =
            semantic_visible_rect(raw, node.geometry.effective_clip, overlay_scene.inner_size)?;
        let rect = Rect::new(
            local.origin.x + host_rect.origin.x + padding,
            local.origin.y + host_rect.origin.y + padding,
            local.size.width,
            local.size.height,
        );
        Some((origin, rect))
    }

    /// 从运行时的挂载/布局/焦点状态抽取语义构建输入（元素身份路径为键）。
    #[allow(clippy::too_many_lines)] // 目标/作用域/浮层可见性/记录几何/Adaptive/公告与 Toast 按钮按固定顺序展开便于核对。
    fn semantic_frame(&self) -> SemanticFrame {
        let mut frame = SemanticFrame {
            ui_scale: self.ui_scale,
            ..SemanticFrame::default()
        };
        let overlay_keys = self.overlay_origins();
        let visibility: BTreeMap<OverlayKey, OverlayVisibility> = self
            .overlay_visibility()
            .into_iter()
            .map(|visibility| (visibility.key.clone(), visibility))
            .collect();
        let visible = |key: &OverlayKey| {
            visibility
                .get(key)
                .is_some_and(|entry| entry.semantic_visible)
        };
        frame.focus_snapshot = self.focus.snapshot();
        for entry in self.mount.targets.values() {
            if !entry.active {
                continue;
            }
            let TargetKind::Pressable = entry.kind else {
                continue;
            };
            // 焦点目标只映射 Pressable：分隔条的 Separator 在闭集动作表里没有 Focus 动作；
            // 浮层内容目标键 `overlay:<key>/…` 映射回元素身份路径（语义 origin）。
            let Some(origin) =
                runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &entry.key)
            else {
                continue;
            };
            frame
                .focus_origins
                .insert(entry.focus_id.clone(), origin.clone());
            frame.pressable_states.insert(origin, *entry.layer.state());
        }
        for scope in self.mount.scopes.values() {
            if !scope.active {
                continue;
            }
            if let Some(origin) =
                runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &scope.key)
            {
                frame.scope_origins.insert(scope.id.clone(), origin);
            }
        }
        // 浮层宿主焦点作用域 → 语义节点：Modal 的 trap 作用域映射到 Dialog 节点（Modal 元素身份路径），
        // 使 `resolve_focus_state` 的 modal 输入指向 Dialog；Popup 的非模态作用域不参与 modal 映射。
        for entry in &overlay_keys {
            if !entry.is_modal {
                continue;
            }
            let key = OverlayKey::new(entry.key.clone());
            if !visible(&key) {
                continue;
            }
            if let Some(info) = self.overlays.host().info(&key) {
                frame
                    .scope_origins
                    .insert(info.focus_scope.clone(), entry.element_path.clone());
            }
        }
        // 滚动区域：焦点目标（`scroll:<handle>`）→ 语义 origin；滚动范围（竖直：min=0、max=最大偏移、
        // value=当前偏移）经节点级 extras.range 写入 ScrollView 语义节点；水平滚动偏移未建模。
        for scroll in &self.scroll_frames {
            if scroll.key.is_empty() {
                continue;
            }
            let Some(origin) =
                runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &scroll.key)
            else {
                continue;
            };
            frame
                .focus_origins
                .insert(scroll_focus_id(scroll.state.handle_id()), origin.clone());
            let max = scroll.state.max_offset();
            if max.y > 0.0 {
                frame.extras.insert(
                    origin,
                    crate::semantics_runtime::SemanticNodeExtras {
                        range: Some(crate::semantics::RangeValue {
                            value: Some(scroll.state.offset().y),
                            min: 0.0,
                            max: max.y,
                            step: None,
                        }),
                        ..crate::semantics_runtime::SemanticNodeExtras::default()
                    },
                );
            }
        }
        // 记录几何：基础树记录直接取 rect；浮层内容记录由宿主浮层矩形 + 内容 laid 树合成窗口 dp 矩形。
        // 文本输入：焦点目标（与 Pressable 同一 FocusModel，`FocusRole::TextInput`）→ 元素身份路径；
        // 当前值（已提交文本，不含 preedit）经节点级 extras 写入语义节点的 value。
        for place in &self.mount.text_input_places {
            frame
                .focus_origins
                .insert(place.focus_id.clone(), place.key.clone());
            if let Some(described) = self.mount.text_inputs.semantics(place.owner) {
                frame.extras.insert(
                    place.key.clone(),
                    crate::semantics_runtime::SemanticNodeExtras {
                        value: Some(described.value),
                        ..crate::semantics_runtime::SemanticNodeExtras::default()
                    },
                );
            }
        }
        // 图像加载失败：失败项语义节点描述为「无法加载图片」（运行时状态经 extras 覆盖描述）。
        for origin in &self.image_failures {
            frame.extras.entry(origin.clone()).or_default().description =
                Some("无法加载图片".to_owned());
        }
        for record in &self.mount.semantic_records {
            if record.key.starts_with("overlay:") {
                let Some((origin, rect)) =
                    self.overlay_record_semantic_geometry(&overlay_keys, &visible, record)
                else {
                    continue;
                };
                frame.node_rects.insert(origin, rect);
            } else if let Some(rect) = record.rect {
                frame.node_rects.insert(record.key.clone(), rect);
            }
        }
        // 低层图标：信息性图标记录带最终 border box（dp），供语义树 Role::Image 节点的物理 bounds；
        // 装饰性图标不在记录里（也不出现在语义树）。
        for record in &self.mount.icon_semantic_records {
            frame.node_rects.insert(record.key.clone(), record.rect);
        }
        // 虚拟列表集合语义：容器（最近的外层 FocusScope 语义节点，如 List/ListBox）带
        // Collection::container(total)，每个实现项带 Collection::item(total, index)（总数是逻辑项数，
        // 未实现项照常计数）。浮层内容里的虚拟列表键带 `overlay:<key>` 前缀，映射回元素身份路径。
        for kernel in self.mount.virtual_lists.values() {
            for (origin, collection) in kernel.collection_extras() {
                let runtime_key = if collection.index.is_none() {
                    // 容器：VirtualListNode 自身不建语义节点，集合信息落在最近的活动 FocusScope 节点上
                    // （默认自动作用域的 VirtualList 是 List；Select 的 ListBox 是外层 Role::ListBox 作用域）。
                    self.mount
                        .scopes
                        .values()
                        .filter(|scope| {
                            scope.active
                                && (origin == scope.key
                                    || (scope.key.ends_with('/') && origin.starts_with(&scope.key))
                                    || origin
                                        .strip_prefix(&scope.key)
                                        .is_some_and(|rest| rest.starts_with('/')))
                        })
                        .max_by_key(|scope| scope.key.len())
                        .map_or(origin, |scope| scope.key.clone())
                } else {
                    origin
                };
                let Some(semantic) =
                    runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &runtime_key)
                else {
                    continue;
                };
                frame.extras.entry(semantic).or_default().collection = Some(collection);
            }
        }
        if self.viewport_dp.width > 0.0 && self.viewport_dp.height > 0.0 {
            let viewport = Rect::new(0.0, 0.0, self.viewport_dp.width, self.viewport_dp.height);
            frame.root_rect = Some(viewport);
            // Image 根不参与布局帧（`clear_frame` 清掉语义记录）：信息性图像节点占根身份路径 `/`，
            // bounds 取整个视口（图像根按视口绘制）。
            if self.current.as_ref().is_some_and(|element| {
                element.as_image().is_some_and(|image| {
                    !image.decorative
                        && image
                            .alt
                            .as_deref()
                            .is_some_and(|alt| !alt.trim().is_empty())
                })
            }) {
                frame.node_rects.insert("/".to_owned(), viewport);
            }
        }
        // 浮层可见性：非语义可见的浮层内容不进语义树（Modal 整节点隐藏；Popup 只隐藏内容子树，触发者保留）；
        // Modal 打开且可见时 Dialog 节点 bounds 取宿主浮层表面矩形。
        for entry in &overlay_keys {
            let key = OverlayKey::new(entry.key.clone());
            if !visible(&key) {
                let hidden = if entry.is_modal {
                    entry.element_path.clone()
                } else {
                    entry.content_origin.clone()
                };
                frame.hidden_origins.insert(hidden);
                continue;
            }
            if entry.is_modal
                && let Some(info) = self.overlays.host().info(&key)
                && let Some(rect) =
                    semantic_visible_rect(info.position.rect, None, self.viewport_dp)
            {
                frame.node_rects.insert(entry.element_path.clone(), rect);
            }
        }
        // 未选 Adaptive 方案：按其元素身份子路径 `origin/{position}` 隐藏整棵语义子树（基础树与浮层内容树
        // 各自映射到元素身份路径）。
        for adaptive in &self.mount.adaptives {
            let present = adaptive.present.iter().filter(|present| **present).count();
            let base_prefix = match &adaptive.tree {
                None => String::new(),
                Some(key) => {
                    let Some(entry) = overlay_keys.iter().find(|entry| entry.key == key.as_str())
                    else {
                        continue;
                    };
                    entry.content_origin.clone()
                }
            };
            for position in 0..present {
                if Some(position) == adaptive.selected_position {
                    continue;
                }
                let prefix = if adaptive.origin == "/" {
                    base_prefix.clone()
                } else if base_prefix.is_empty() {
                    adaptive.origin.clone()
                } else {
                    format!("{base_prefix}{}", adaptive.origin)
                };
                let origin = if prefix.is_empty() || prefix == "/" {
                    format!("/{position}")
                } else {
                    format!("{prefix}/{position}")
                };
                frame.hidden_origins.insert(origin);
            }
        }
        // live region 公告（Toast 等）：最近一次消费的公告进入语义树 live Text 节点。
        frame.announcements = self
            .semantic_announcements
            .iter()
            .map(|announcement| SemanticAnnouncement {
                id: announcement.id.value(),
                text: announcement.message.clone(),
                live: announcement.live,
            })
            .collect();
        // Toast 可交互按钮（可见且可交互、宿主允许接收输入）：动作按钮在前、关闭按钮在后，与焦点顺序一致。
        // 焦点落在 Toast 动作/关闭按钮上时（Tab 顺序末尾），对应合成语义节点报告 `focused`。
        let focused_toast = frame.focus_snapshot.focused.clone();
        if let Some(model) = self.overlays.toast_model() {
            for id in model.visible_ids() {
                let Some(info) = self.overlays.toast_info(id) else {
                    continue;
                };
                if !info.interactive {
                    continue;
                }
                if !self.overlay_can_receive(&toast_item_key(id)) {
                    continue;
                }
                if let Some(label) = info.action_label.as_ref() {
                    frame.toast_buttons.push(SemanticToastButton {
                        id: id.value(),
                        action: true,
                        name: label.clone(),
                    });
                    if focused_toast.as_ref() == Some(&toast_action_focus_id(id)) {
                        frame.focus_nodes.insert(
                            toast_action_focus_id(id),
                            NodeId::new(format!("window/toast-action-{}", id.value())),
                        );
                    }
                    if let Some(item_rect) = self
                        .overlays
                        .host()
                        .info(&toast_item_key(id))
                        .map(|info| info.position.rect)
                        && let Some(rect) = toast_action_rect(item_rect, &info)
                        && let Some(rect) = semantic_visible_rect(rect, None, self.viewport_dp)
                    {
                        frame.extra_bounds.insert(
                            NodeId::new(format!("window/toast-action-{}", id.value())),
                            rect,
                        );
                    }
                }
                if info.dismissible {
                    frame.toast_buttons.push(SemanticToastButton {
                        id: id.value(),
                        action: false,
                        name: "关闭通知".to_owned(),
                    });
                    if focused_toast.as_ref() == Some(&toast_close_focus_id(id)) {
                        frame.focus_nodes.insert(
                            toast_close_focus_id(id),
                            NodeId::new(format!("window/toast-close-{}", id.value())),
                        );
                    }
                    if let Some(item_rect) = self
                        .overlays
                        .host()
                        .info(&toast_item_key(id))
                        .map(|info| info.position.rect)
                        && let Some(rect) = toast_close_rect(item_rect, &info)
                        && let Some(rect) = semantic_visible_rect(rect, None, self.viewport_dp)
                    {
                        frame.extra_bounds.insert(
                            NodeId::new(format!("window/toast-close-{}", id.value())),
                            rect,
                        );
                    }
                }
            }
        }
        frame
    }

    /// 语义动作入口（AccessKit/UIA 动作与测试）：经 `SemanticsRuntime::dispatch_action` 校验可达/禁用/
    /// 动作/只读后，由命令 sink 走与指针/键盘相同的挂载目标入口（`activate_target_key` / `FocusModel::focus`）。
    /// 返回 `Handled` 表示已接受（激活消息已入队或焦点已变化）；`Rejected` 表示拒绝且无副作用。
    pub(crate) fn dispatch_semantic_action(
        &mut self,
        request: &ActionRequest,
        now: Duration,
    ) -> ActionOutcome {
        let Some(built) = self.semantics.take() else {
            return ActionOutcome::Rejected;
        };
        let node_origins: BTreeMap<NodeId, String> = built
            .runtime()
            .origins()
            .iter()
            .map(|(origin, node)| (node.clone(), origin.clone()))
            .collect();
        let mut sink = RuntimeCommandSink {
            core: self,
            node_origins,
            changed: false,
            now,
        };
        let outcome = built.runtime().dispatch_action(request, &mut sink);
        let changed = sink.changed;
        self.semantics = Some(built);
        if changed {
            self.semantics_dirty = true;
        }
        outcome
    }
    /// 信息性图标的语义记录（角色固定 `Role::Image`、名称来自 `IconGlyph::accessible_name`、带元素身份路径）；
    /// 装饰性图标不在其中。语义树构建（runtime-uia）应把这些记录并入语义树（不可聚焦、无动作）。
    #[allow(dead_code)] // 语义树构建（runtime-uia）随后续任务消费；本任务用单元测试读回。
    pub(crate) fn icon_semantic_records(&self) -> &[IconSemanticRecord] {
        &self.mount.icon_semantic_records
    }

    /// 当前挂载的布局/挂载诊断（例如 SplitPane 最小和溢出）。
    #[allow(dead_code)] // 测试/诊断读回。
    pub(crate) fn diagnostics(&self) -> &[String] {
        &self.mount.diagnostics
    }

    /// 设置下一次指针按下的 Shift 状态（适配层在鼠标按下前调用；Shift+点击扩展文本选区）。
    pub(crate) fn set_pointer_shift(&mut self, shift: bool) {
        self.pointer_shift = shift;
    }

    /// 当前聚焦的文本输入 owner（焦点目标是文本输入时）。
    fn focused_text_input_owner(&self) -> Option<u64> {
        let focused = self.focus.focused()?;
        self.mount
            .text_input_places
            .iter()
            .find(|place| &place.focus_id == focused)
            .map(|place| place.owner)
    }

    /// 按 owner 找当前活动文本输入。
    fn text_input_place(&self, owner: u64) -> Option<&ActiveTextInput> {
        self.mount
            .text_input_places
            .iter()
            .find(|place| place.owner == owner)
    }

    /// 按指针目标 ID 找当前活动文本输入。
    fn text_input_place_by_pointer(&self, target: &PointerTargetId) -> Option<&ActiveTextInput> {
        self.mount
            .text_input_places
            .iter()
            .find(|place| &place.pointer_id == target)
    }

    /// 文本输入内容区原点在窗口坐标的位置：基础树直接用布局结果；浮层内容树按宿主浮层窗口矩形 +
    /// 表面内边距 + 内容局部原点换算（宿主尚未定位时退回局部原点，不用于命中）。
    fn text_input_window_origin(&self, place: &ActiveTextInput) -> Point {
        let Some(key) = place.tree.as_ref() else {
            return place.origin;
        };
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let Some(rect) = self.overlays.host().info(key).and_then(|info| {
            matches!(
                info.state,
                OverlayState::Opening | OverlayState::Open | OverlayState::Closing
            )
            .then_some(info.position.rect)
        }) else {
            return place.origin;
        };
        Point::new(
            rect.origin.x + padding + place.origin.x,
            rect.origin.y + padding + place.origin.y,
        )
    }

    /// 窗口 dp 点换算为文本输入内容坐标（相对内容区原点；浮层内容输入用窗口坐标原点换算）。
    fn text_input_point(&self, place: &ActiveTextInput, position: Point) -> Point {
        let origin = self.text_input_window_origin(place);
        // 内部滚动偏移：指针在可见区域的位置换算回逻辑内容坐标（屏幕上的内容原点随偏移上移）。
        Point::new(
            position.x - origin.x,
            position.y - origin.y + self.text_input_scroll_y(place.owner),
        )
    }

    /// 文本输入内部纵向滚动偏移（dp；无内部滚动/未溢出时为 0）。
    fn text_input_scroll_y(&self, owner: u64) -> f64 {
        self.mount
            .text_input_scroll
            .get(&owner)
            .map_or(0.0, |state| state.offset().y)
    }

    /// 文本输入可见内容原点（窗口坐标）：内容区原点减去内部纵向滚动偏移；绘制文本/光标/选区与 IME 查询用。
    fn text_input_visible_origin(&self, place: &ActiveTextInput) -> Point {
        let origin = self.text_input_window_origin(place);
        Point::new(origin.x, origin.y - self.text_input_scroll_y(place.owner))
    }

    /// 用给定环境（或空宿主）执行一次文本输入操作：按槽位属性构造 `TextInputLayoutHost`/`NullTextInputHost`。
    fn run_text_input<R>(
        &mut self,
        owner: u64,
        now: Duration,
        env: Option<&mut TextInputEnv<'_>>,
        run: impl FnOnce(&mut TextInputRuntime<M>, &mut dyn TextInputHost) -> R,
    ) -> R {
        let theme = &self.theme;
        let width = self.mount.text_input_widths.get(&owner).copied();
        let (role, tone, multiline) = self
            .mount
            .text_inputs
            .slot(owner)
            .map_or((TextRole::Body, TextTone::Primary, false), |slot| {
                (slot.text_role, slot.tone, slot.state.is_multiline())
            });
        if let Some(env) = env {
            // 多行输入的内部纵向滚动句柄交给接线层：按键/文本变化后的光标最小滚入直接用它；
            // 外部注入的 env.scroll（测试/外部容器）在没有内部句柄时回退。
            let internal_scroll = self.mount.text_input_scroll.get(&owner).cloned();
            let scroll = internal_scroll.as_ref().or(env.scroll);
            let mut host = TextInputLayoutHost {
                theme,
                catalog: env.catalog,
                shaper: env.shaper,
                available_width: width,
                role,
                tone,
                multiline,
                now,
                clipboard: env.clipboard,
                scroll,
                page_lines: env.page_lines,
                cache: None,
            };
            return run(&mut self.mount.text_inputs, &mut host);
        }
        let mut host = NullTextInputHost::new(now);
        run(&mut self.mount.text_inputs, &mut host)
    }

    /// 把一次文本输入结果转成消息入队与帧请求：on_change/on_submit（以及焦点消息已由调用方处理）按顺序入队。
    fn dispatch_text_input_outcome(&mut self, outcome: TextInputOutcome<M>) -> bool {
        let mut changed = outcome.apply.consumed
            || outcome.apply.redraw()
            || outcome.apply.needs_relayout
            || outcome.apply.scrolled;
        for message in outcome.messages {
            self.sender.send(message);
            changed = true;
        }
        changed
    }

    /// 焦点变化后按每个活动文本输入的实际焦点状态发 on_focus/on_blur（各至多一次）并提交/取消失焦 preedit。
    ///
    /// 焦点模型是唯一来源：Tab/点击/作用域回退后调用；重建后保留的聚焦标记使 on_focus 不重复。
    fn reconcile_text_input_focus(
        &mut self,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        let focused = self.focus.focused().cloned();
        let places: Vec<(FocusId, u64)> = self
            .mount
            .text_input_places
            .iter()
            .map(|place| (place.focus_id.clone(), place.owner))
            .collect();
        let mut changed = false;
        for (focus_id, owner) in places {
            let focused_now = focused.as_ref() == Some(&focus_id);
            let was = self.mount.text_inputs.is_focused(owner);
            if focused_now && !was {
                let outcome = self.mount.text_inputs.focus_in(owner);
                let _ = self.dispatch_text_input_outcome(outcome);
                changed = true;
            } else if !focused_now && was {
                let outcome =
                    self.run_text_input(owner, now, reborrow_env(&mut env), |runtime, host| {
                        runtime.focus_out(owner, host)
                    });
                let _ = self.dispatch_text_input_outcome(outcome);
                changed = true;
            }
        }
        changed
    }

    /// 同步多行文本输入的内部纵向滚动（按 owner 的 `ScrollState`）：用当帧塑形环境求自然内容高度，把
    /// 「可见视口 = 输入内容盒（固定行数/AutoGrow 上限夹取后的高度）」与「内容高度 = 自然内容高度」写入
    /// `set_metrics`（纵向轴）；输入叶/外框高度由布局的行数范围决定，不随内容增长。文本或宽度变化导致
    /// 指标更新或光标移动且该输入聚焦时，用同一份几何把光标最小滚入内部视口（不居中、已可见不滚）。无塑形环境
    /// （CPU 无环境路径）时保留既有句柄与缓存，不清空也不写错值；卸载的 owner 清理其句柄与缓存。
    #[allow(clippy::too_many_lines)] // 指标测量/缓存/ScrollState 更新/光标跟随即一条内部滚动协议顺序展开。
    fn sync_text_input_scroll(&mut self, now: Duration, env: Option<&mut TextInputEnv<'_>>) {
        struct ScrollInput {
            owner: u64,
            width: f64,
            viewport: f64,
            text: String,
            caret: usize,
            role: TextRole,
            tone: TextTone,
            focused: bool,
        }
        let focused = self.focus.focused().cloned();
        let mut inputs: Vec<ScrollInput> = Vec::new();
        for place in &self.mount.text_input_places {
            let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
                continue;
            };
            if !slot.state.is_multiline() {
                continue;
            }
            let display = slot.state.display();
            inputs.push(ScrollInput {
                owner: place.owner,
                width: place.content_width,
                viewport: place.content.size.height,
                text: display.text,
                caret: display.caret,
                role: slot.text_role,
                tone: slot.tone,
                focused: focused.as_ref() == Some(&place.focus_id),
            });
        }
        let active: Vec<u64> = inputs.iter().map(|input| input.owner).collect();
        self.mount
            .text_input_scroll
            .retain(|owner, _| active.contains(owner));
        self.mount
            .text_input_metrics
            .retain(|owner, _| active.contains(owner));
        let Some(env) = env else {
            return;
        };
        for input in inputs {
            let cached = self.mount.text_input_metrics.get(&input.owner).cloned();
            let need_measure = cached.as_ref().is_none_or(|(text, width, _, _, _)| {
                text != &input.text || (*width - input.width).abs() > 1e-9
            });
            let measure = |env: &mut TextInputEnv<'_>, theme: &Theme| {
                let mut host = TextInputLayoutHost {
                    theme,
                    catalog: env.catalog,
                    shaper: env.shaper,
                    available_width: Some(input.width),
                    role: input.role,
                    tone: input.tone,
                    multiline: true,
                    now,
                    clipboard: env.clipboard,
                    scroll: None,
                    page_lines: env.page_lines,
                    cache: None,
                };
                let shown = if input.text.is_empty() {
                    " ".to_owned()
                } else {
                    input.text.clone()
                };
                host.geometry(&shown)
            };
            let mut geometry = if need_measure {
                match measure(&mut *env, &self.theme) {
                    Some(geometry) => {
                        let natural = geometry.layout().size.height.max(0.0);
                        self.mount.text_input_metrics.insert(
                            input.owner,
                            (
                                input.text.clone(),
                                input.width,
                                natural,
                                input.caret,
                                input.focused,
                            ),
                        );
                        Some(geometry)
                    }
                    None => None,
                }
            } else {
                None
            };
            let Some(natural) = self
                .mount
                .text_input_metrics
                .get(&input.owner)
                .map(|entry| entry.2)
            else {
                continue;
            };
            // 光标移动（文本/宽度未变时 `need_measure` 为假）或聚焦进入（焦点落到已隐藏的光标，如末尾）
            // 也要把光标位置滚入内部视口。
            let caret_changed = cached.as_ref().is_none_or(|entry| entry.3 != input.caret);
            let focus_gained = input.focused && cached.as_ref().is_none_or(|entry| !entry.4);
            if let Some(entry) = self.mount.text_input_metrics.get_mut(&input.owner) {
                entry.3 = input.caret;
                entry.4 = input.focused;
            }
            let state = self
                .mount
                .text_input_scroll
                .entry(input.owner)
                .or_insert_with(|| {
                    let state = ScrollState::new();
                    state.set_axis(crate::scroll::ScrollAxis::Vertical);
                    state
                });
            let viewport_size = Size::new(input.width.max(0.0), input.viewport.max(0.0));
            let content_size =
                Size::new(input.width.max(0.0), natural.max(input.viewport).max(0.0));
            let before_viewport = state.viewport();
            let before_content = state.content_size();
            let metrics_changed = (before_viewport.width - viewport_size.width).abs() > 1e-9
                || (before_viewport.height - viewport_size.height).abs() > 1e-9
                || (before_content.width - content_size.width).abs() > 1e-9
                || (before_content.height - content_size.height).abs() > 1e-9;
            if metrics_changed {
                state.set_metrics(viewport_size, content_size);
            }
            // 文本/宽度变化（指标更新）、光标移动、聚焦进入或视口变化且输入聚焦：把光标最小滚入内部视口。
            if input.focused
                && (metrics_changed || need_measure || caret_changed || focus_gained)
                && natural > input.viewport + 1e-9
            {
                if geometry.is_none() {
                    geometry = measure(&mut *env, &self.theme);
                }
                if let Some(geometry) = geometry.as_ref() {
                    let caret = geometry.caret(input.caret).rect();
                    let _ = state.scroll_rect_into_view(caret);
                }
            }
        }
    }

    /// 聚焦文本输入的光标最小必要滚入（外层 `ScrollArea` 链）。
    ///
    /// 用当帧塑形环境重排聚焦输入，取光标矩形（窗口坐标，按输入内容区裁剪夹取），按「文本输入盒路径位于
    /// 该滚动区域内容（`box_path + [0]`）之下」找祖先滚动链（最内层在前），经 `ScrollRuntime::reveal_rect`
    /// 对每个区域做最小必要滚动（已完全可见不滚、不居中；偏移变化记入滚动运行时以便发 `on_scroll`）。
    /// 返回是否有偏移变化：调用方据此再跑一轮布局，让内容按新偏移重排/重绘。
    ///
    /// 无塑形环境（CPU 测试不注入 `TextInputEnv`）、焦点不在文本输入、目标不在滚动区域内或光标被输入自身
    /// 裁剪（超出 `max_rows` 的内容）时不滚动并返回 false。输入内部滚动（`TextAreaHeight` 超最大行数）由
    /// [sync_text_input_scroll] 维护并按内容/宽度变化做光标跟随时更新；这里只处理外层 `ScrollArea` 的
    /// 焦点/光标滚入。
    #[allow(clippy::too_many_lines)]
    fn reveal_focused_text_input(
        &mut self,
        now: Duration,
        env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        if self.scroll_frames.is_empty() {
            return false;
        }
        let Some(place) = self.focus.focused().and_then(|focused| {
            self.mount
                .text_input_places
                .iter()
                .find(|place| &place.focus_id == focused)
                .cloned()
        }) else {
            return false;
        };
        // 坐标空间：基础树文本输入的 origin/clip 已是窗口坐标；浮层内容输入是内容 laid 树局部坐标，按宿主
        // 表面矩形 + 内边距换算为窗口坐标（宿主未定位/已退场不滚入）。
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let shift = match &place.tree {
            None => Point::new(0.0, 0.0),
            Some(key) => {
                let Some(host_rect) = self.overlays.host().info(key).and_then(|info| {
                    matches!(info.state, OverlayState::Opening | OverlayState::Open)
                        .then_some(info.position.rect)
                }) else {
                    return false;
                };
                Point::new(host_rect.origin.x + padding, host_rect.origin.y + padding)
            }
        };
        let Some(env) = env else {
            return false;
        };
        let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
            return false;
        };
        let display = slot.state.display();
        let (role, tone, multiline) = (slot.text_role, slot.tone, slot.state.is_multiline());
        let width = self.mount.text_input_widths.get(&place.owner).copied();
        let mut host = TextInputLayoutHost {
            theme: &self.theme,
            catalog: env.catalog,
            shaper: env.shaper,
            available_width: width,
            role,
            tone,
            multiline,
            now,
            clipboard: env.clipboard,
            scroll: None,
            page_lines: env.page_lines,
            cache: None,
        };
        let Some(geometry) = host.geometry(&display.text) else {
            return false;
        };
        let caret = geometry.caret(display.caret).rect();
        // 光标矩形（窗口坐标）与输入自身可见区域（内容区 ∩ 有效裁剪）相交；被输入自身裁剪时不可见，不滚。
        let visible_origin = self.text_input_visible_origin(&place);
        let window_caret = Rect::new(
            visible_origin.x + caret.origin.x,
            visible_origin.y + caret.origin.y,
            caret.size.width.max(1.0),
            caret.size.height.max(1.0),
        );
        // 只按输入自身内容盒裁剪（判断光标是否被 `max_rows` 上限裁掉）；祖先滚动视口的裁剪不参与——
        // 滚出视口的输入正是要通过滚入重新可见的。
        let own_content = Rect::new(
            shift.x + place.origin.x,
            shift.y + place.origin.y,
            place.content_width.max(1.0),
            place.content.size.height.max(0.0),
        );
        let visible = clip_rect(window_caret, Some(own_content));
        if visible.size.width <= 0.0 || visible.size.height <= 0.0 {
            return false;
        }
        // 祖先滚动链：同一 laid 树（挂载点 `tree`）下滚动区域内容（`box_path + [0]`）是文本输入盒路径的
        // 前缀；最内层（路径最长）在前。浮层内容输入的 `box_path` 相对内容 laid 树，只匹配该浮层的滚动帧。
        let mut chain: Vec<usize> = self
            .scroll_frames
            .iter()
            .enumerate()
            .filter(|(_, frame)| {
                let handle = frame.state.handle_id();
                let Some(mount) = self
                    .scroll_mounts
                    .iter()
                    .find(|mount| mount.state.handle_id() == handle)
                else {
                    return false;
                };
                if mount.tree != place.tree {
                    return false;
                }
                let mut content = mount.box_path.clone();
                content.push(0);
                place.box_path.len() >= content.len() && place.box_path.starts_with(&content)
            })
            .map(|(index, _)| index)
            .collect();
        chain.sort_by_key(|&index| std::cmp::Reverse(self.scroll_frames[index].box_path.len()));
        if chain.is_empty() {
            return false;
        }
        self.scroll
            .reveal_rect(&self.scroll_frames, &chain, visible, now)
    }

    /// 归一化 IME 事件（组字/提交/取消/失焦）→ 聚焦文本输入的 `apply_ime`（焦点不在文本输入时忽略）。
    ///
    /// 由适配层 `ViewRoot` 的 `EntityInputHandler` 调用；preedit 不写已提交文本，提交一次 on_change。
    pub(crate) fn handle_ime(
        &mut self,
        event: ImeEvent,
        now: Duration,
        env: &mut TextInputEnv<'_>,
    ) -> bool {
        let Some(owner) = self.focused_text_input_owner() else {
            return false;
        };
        let outcome = self.run_text_input(owner, now, Some(env), |runtime, host| {
            runtime.handle_ime(owner, event, host)
        });
        self.dispatch_text_input_outcome(outcome)
    }

    /// 语义 SetValue 动作的运行时入口：按文本输入的身份路径（lowering key）写入值并走 on_change 规则。
    ///
    /// 只读/禁用时拒绝（未消费、不发消息）；相同文本不改变（不发消息）。语义层派发（UIA SetValue）与
    /// 单元测试共用这一入口（`RuntimeCommandSink::SetValueText`）。
    pub(crate) fn set_text_input_value(
        &mut self,
        key: &str,
        value: &str,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        let Some(owner) = self
            .mount
            .text_input_places
            .iter()
            .find(|place| place.key == key)
            .map(|place| place.owner)
        else {
            return false;
        };
        let outcome = self.run_text_input(owner, now, reborrow_env(&mut env), |runtime, host| {
            runtime.handle_set_value(owner, value, host)
        });
        self.dispatch_text_input_outcome(outcome)
    }

    /// 当前活动文本输入的排版/塑形输入（显示文本/占位文字 + 可选可用宽度），适配层据此录制当帧 `RecordedShaper` 快照。
    ///
    /// 同时覆盖「已提交文本/组字显示文本」与「占位文字」两套簇（空文本/切换模式后占位文字首次出现也需要度量）；
    /// 元素树扫描覆盖新挂载/新句柄，`text_input_places` 覆盖 Pressable 内容里的输入并带布局后的内容宽度。
    pub(crate) fn text_input_shape_specs(&self) -> Vec<(Text, Option<f64>)> {
        /// 追加一个输入当前可能显示的两套文本（显示文本与占位文字）。
        fn push_spec(
            specs: &mut Vec<(Text, Option<f64>)>,
            role: TextRole,
            tone: TextTone,
            multiline: bool,
            state: &crate::text_input::TextInputState,
            placeholder: Option<&str>,
            width: Option<f64>,
        ) {
            let wrap = if multiline {
                TextWrap::Word
            } else {
                TextWrap::NoWrap
            };
            let shown = text_input_shown_text(state, placeholder);
            specs.push((text_with_role(role, &shown).tone(tone).wrap(wrap), width));
            if let Some(placeholder) = placeholder.filter(|text| !text.is_empty())
                && shown != placeholder
            {
                specs.push((
                    text_with_role(role, placeholder).tone(tone).wrap(wrap),
                    width,
                ));
            }
        }
        let mut specs = Vec::new();
        if let Some(current) = self.current.as_ref() {
            for sighting in crate::text_input_runtime::scan_mounted_text_inputs(current) {
                push_spec(
                    &mut specs,
                    sighting.text_role,
                    sighting.tone,
                    sighting.state.is_multiline(),
                    &sighting.state,
                    sighting.placeholder.as_deref(),
                    None,
                );
            }
        }
        for place in &self.mount.text_input_places {
            let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
                continue;
            };
            push_spec(
                &mut specs,
                slot.text_role,
                slot.tone,
                slot.state.is_multiline(),
                &slot.state,
                slot.placeholder.as_deref(),
                Some(place.content_width),
            );
        }
        specs
    }

    /// 当前聚焦文本输入的实时快照（IME 查询/候选框定位；显示文本含 preedit）。
    pub(crate) fn focused_text_input(&self) -> Option<FocusedTextInput> {
        let owner = self.focused_text_input_owner()?;
        let place = self.text_input_place(owner)?;
        let slot = self.mount.text_inputs.slot(owner)?;
        let display = slot.state.display();
        let selection = display
            .selection
            .unwrap_or_else(|| crate::text_input::Selection::new(display.caret, display.caret));
        Some(FocusedTextInput {
            display,
            selection,
            read_only: slot.attributes.read_only,
            disabled: slot.attributes.disabled,
            multiline: slot.state.is_multiline(),
            role: slot.text_role,
            tone: slot.tone,
            origin: self.text_input_visible_origin(place),
            content_width: place.content_width,
        })
    }

    /// 下一个截止时间：所有活动状态层过渡运行器 `next_deadline`、滚动区域（滚动条淡出、程序化动画结束、
    /// `on_scroll` 时间窗口）与浮层接线（浮层过渡/Tooltip 延迟/Toast 计时）截止时间的较早者（绝对时刻/注入
    /// 时钟 `Duration` 口径）；没有待办时为 `None`。
    ///
    /// 存在连续动画时（Spinner/不定进度活动指示、状态层权重过渡、浮层过渡、程序化滚动动画）把下一帧压在
    /// `ANIMATION_FRAME_INTERVAL` 内（只预约未来时刻）；纯计时器/等待类截止时间（Toast 超时、Tooltip 延迟、
    /// 滚动条淡出）不触发中间帧，空闲时不返回任何截止时间。
    pub(crate) fn next_deadline(&self, now: Duration) -> Option<Duration> {
        let layers = self
            .mount
            .targets
            .values()
            .filter_map(|entry| entry.layer.next_deadline())
            .chain(
                self.toast_layers
                    .values()
                    .filter_map(StateLayer::next_deadline),
            )
            .min();
        let scroll = self.scroll.next_deadline(
            &self.scroll_frames,
            now,
            &self.scroll_tokens,
            self.reduced_motion,
            None,
        );
        let overlays = self.overlays.next_deadline();
        let layers_scroll = match (layers, scroll) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let raw = match (layers_scroll, overlays) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let animating = self.motion_active
            || self
                .mount
                .targets
                .values()
                .any(|entry| !entry.layer.is_idle())
            || self.toast_layers.values().any(|layer| !layer.is_idle())
            || self.overlays.has_running_transitions()
            || self
                .scroll_frames
                .iter()
                .any(|frame| frame.state.is_animating());
        if !animating {
            return raw;
        }
        // 只预约未来时刻：已到/过期的原始截止时间由当前帧或推进时钟的一侧负责，若用它压住动画帧会让活动
        // 指示/过渡停止调度；连续动画在活动期间始终返回 `now + ANIMATION_FRAME_INTERVAL` 或更早的未来截止。
        let frame = now.saturating_add(ANIMATION_FRAME_INTERVAL);
        Some(match raw {
            Some(deadline) if deadline > now => deadline.min(frame),
            _ => frame,
        })
    }

    /// 推进所有状态层的过渡权重到 `now`（静止状态层无操作）。
    pub(crate) fn tick_layers(&mut self, now: Duration) {
        for entry in self.mount.targets.values_mut() {
            entry.layer.tick(now);
        }
        for layer in self.toast_layers.values_mut() {
            layer.tick(now);
        }
    }

    /// 求值阶段：推进过渡、对账状态层、按需重新求值 `Pressable` 内容闭包，并按 lowering 顺序收集文本叶。
    ///
    /// 只调用组件内容闭包，不调用页面 `view`/`update`；公共状态快照或页面代次未变的 `Pressable` 复用
    /// 已缓存的内容子树。
    pub(crate) fn evaluate_live(&mut self, now: Duration) {
        self.tick_layers(now);
        // 没有 ToastHost（宿主卸载）时清掉按钮状态层与指针候选，避免残留过渡继续预约帧。
        if self.overlays.toast_model().is_none() {
            self.toast_layers.clear();
            self.toast_hover = None;
            self.toast_pressed = None;
        }
        self.reconcile_layers();
        self.live_texts.clear();
        self.live_text_keys.clear();
        self.mount.virtual_error = None;
        // 组合框关闭态 Up/Down 的待展开步进：浮层已打开且焦点在列表里时，在求值实现集合之前移动活动项，
        // 让本轮 `eval_walk` 按新活动项实现/布局（下一帧 `sync_virtual_focus` 把焦点落到新活动项）。
        self.apply_pending_expand();
        let viewport_dp = self.viewport_dp;
        let Self {
            current,
            mount,
            theme,
            clock,
            reduced_motion,
            page_generation,
            live_texts,
            live_text_keys,
            ..
        } = self;
        if let Some(current) = current.as_ref() {
            // 1) 基础树：按基础 lowering 顺序收集文本并求值 Pressable 内容闭包（浮层内容跳过）。
            let mut access = Vec::new();
            eval_walk(
                current,
                "",
                &mut access,
                mount,
                theme,
                clock,
                *reduced_motion,
                *page_generation,
                live_texts,
                live_text_keys,
                viewport_dp,
            );
            // 2) 顶层浮层内容（Popup/Modal）：与 layout_frame 的浮层内容 lowering 同一顺序、身份前缀
            //    overlay:<key>，其文本追加在基础树文本之后（布局时按同一顺序切片）。
            for key in overlay_content_keys(current) {
                let Some(content) = crate::overlays_wiring::overlay_content(current, &key) else {
                    continue;
                };
                let prefix = format!("overlay:{}", key.as_str());
                let mut access = Vec::new();
                eval_walk(
                    content,
                    &prefix,
                    &mut access,
                    mount,
                    theme,
                    clock,
                    *reduced_motion,
                    *page_generation,
                    live_texts,
                    live_text_keys,
                    viewport_dp,
                );
            }
        }
    }

    /// 把各目标状态层与焦点/指针模型、父层属性对账（只下发差异事件；返回是否有状态变化）。
    ///
    /// 事件顺序：父层属性 → hover/pressed → 焦点/焦点可见性；窗口失焦期间只下发一次 `WindowBlur`，
    /// 不再补发 hover/焦点事件（逻辑焦点保留在 `FocusModel`，回到窗口后由下一次输入恢复）。
    fn reconcile_layers(&mut self) -> bool {
        let focused = self.focus.focused().cloned();
        let focus_visible = self.focus.focus_visible();
        let hovered = self.pointer.hovered().cloned();
        let pressed = self.pointer.pressed().cloned();
        let blurred = self.window_blurred;
        let mut changed = false;
        for entry in self.mount.targets.values_mut() {
            if !entry.active {
                continue;
            }
            let parent = entry.parent;
            for event in [
                InteractionEvent::SetDisabled(parent.disabled),
                InteractionEvent::SetLoading(parent.loading),
                InteractionEvent::SetSelected(parent.selected),
                InteractionEvent::SetInvalid(parent.invalid),
            ] {
                if entry.layer.apply(event).changed {
                    changed = true;
                }
            }
            if blurred {
                if !entry.blurred_applied {
                    if entry.layer.apply(InteractionEvent::WindowBlur).changed {
                        changed = true;
                    }
                    entry.blurred_applied = true;
                }
                continue;
            }
            entry.blurred_applied = false;
            let hovered_now = hovered.as_ref() == Some(&entry.pointer_id);
            let pressed_now = pressed.as_ref() == Some(&entry.pointer_id)
                || self.key_pressed.as_ref() == Some(&entry.focus_id);
            for event in [
                if hovered_now {
                    InteractionEvent::PointerEnter
                } else {
                    InteractionEvent::PointerLeave
                },
                if pressed_now {
                    InteractionEvent::PointerPress
                } else {
                    InteractionEvent::PointerRelease
                },
            ] {
                if entry.layer.apply(event).changed {
                    changed = true;
                }
            }
            let focused_now = focused.as_ref() == Some(&entry.focus_id);
            if focused_now {
                let source = if focus_visible {
                    FocusSource::Keyboard
                } else {
                    FocusSource::Pointer
                };
                if entry
                    .layer
                    .apply(InteractionEvent::FocusGained(source))
                    .changed
                {
                    changed = true;
                }
                if focus_visible && entry.layer.apply(InteractionEvent::KeyInput).changed {
                    changed = true;
                }
            } else if entry.layer.apply(InteractionEvent::FocusLost).changed {
                changed = true;
            }
        }
        changed
    }

    /// 把本帧沿身份路径与 lowered 路径定位 `SplitNode` 求几何的闭包（不修改状态）。`tree` 为 None 时从
    /// 当前根定位；Some(key) 时从该浮层声明的内容元素定位（访问路径相对内容树）。
    fn with_split_in<R>(
        &self,
        tree: Option<&OverlayKey>,
        access: &[LowerStep],
        f: impl FnOnce(&SplitNode<M>) -> R,
    ) -> Option<R> {
        let current = self.current.as_ref()?;
        let (root, key_prefix) = match tree {
            Some(key) => (
                overlay_content(current, key)?,
                format!("overlay:{}", key.as_str()),
            ),
            None => (current, String::new()),
        };
        let mut prefix = Vec::new();
        let element = locate_element(root, access, &mut prefix, &key_prefix, &self.mount.targets)?;
        let node = element.node().as_any().downcast_ref::<SplitNode<M>>()?;
        Some(f(node))
    }

    /// 沿身份路径定位 `PressableNode` 的闭包（激活/求值读取节点闭包用）。`tree` 为 `None` 时从当前根定位，
    /// `Some(key)` 时从该浮层声明的内容元素定位（身份键带 `overlay:<key>` 前缀）。
    fn with_pressable<R>(
        &self,
        tree: Option<&OverlayKey>,
        access: &[LowerStep],
        f: impl FnOnce(&PressableNode<M>) -> R,
    ) -> Option<R> {
        let current = self.current.as_ref()?;
        let (root, key_prefix) = match tree {
            Some(key) => (
                overlay_content(current, key)?,
                format!("overlay:{}", key.as_str()),
            ),
            None => (current, String::new()),
        };
        let mut prefix = Vec::new();
        let element = locate_element(root, access, &mut prefix, &key_prefix, &self.mount.targets)?;
        let node = element.node().as_any().downcast_ref::<PressableNode<M>>()?;
        Some(f(node))
    }

    /// 解析本帧活动的文本输入：按 Adaptive 选择过滤 lowering 收集的 sightings（基础树 + 浮层内容树），
    /// 同步句柄绑定/owner 与控制器，并取内容区几何与裁剪（命中/焦点/场景/事件路由共用）。
    ///
    /// 基础树输入的 origin/clip 是窗口坐标；浮层内容输入的 origin/clip 是内容 laid 树局部坐标，
    /// 窗口坐标在 [`Self::text_input_window_origin`] 查询时按宿主浮层矩形 + 表面内边距换算。
    #[allow(clippy::type_complexity)]
    fn resolve_text_inputs(
        &mut self,
        laid: &LaidOutBox,
        overlay_builds: &mut [OverlayContentBuild<M>],
    ) -> Result<(), UiError> {
        struct ActiveInput<M: Clone + 'static> {
            record: InputSighting<M>,
            tree: Option<OverlayKey>,
            laid_path: Vec<usize>,
            origin: Point,
            content_width: f64,
            content: Rect,
            clip: Rect,
        }
        let records = std::mem::take(&mut self.mount.input_sightings);
        let mut active: Vec<ActiveInput<M>> = Vec::new();
        for record in records {
            let Some(laid_path) = translate_path(&record.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(laid, &laid_path) else {
                continue;
            };
            let content = node.geometry.content_box;
            let clip = clip_rect(content, node.geometry.effective_clip);
            active.push(ActiveInput {
                record,
                tree: None,
                laid_path,
                origin: content.origin,
                content_width: content.size.width,
                content,
                clip,
            });
        }
        for build in overlay_builds.iter_mut() {
            let key = build.key.clone();
            for input in std::mem::take(&mut build.inputs) {
                active.push(ActiveInput {
                    record: input.record,
                    tree: Some(key.clone()),
                    laid_path: input.laid_path,
                    origin: input.origin,
                    content_width: input.content_width,
                    content: input.content,
                    clip: input.clip,
                });
            }
        }
        let sightings: Vec<TextInputSighting<M>> = active
            .iter()
            .map(|input| input.record.sighting.clone())
            .collect();
        self.mount.text_inputs.sync(sightings)?;
        let mut places = Vec::with_capacity(active.len());
        for (input, slot) in active
            .into_iter()
            .zip(self.mount.text_inputs.slots().iter())
        {
            let key = input.record.key.clone();
            let focus_id = text_input_focus_id(slot.owner);
            let pointer_id = text_input_pointer_id(&key);
            places.push(ActiveTextInput {
                key,
                box_path: input.record.box_path.clone(),
                laid_path: input.laid_path,
                owner: slot.owner,
                focus_id,
                pointer_id,
                disabled: slot.attributes.disabled,
                parent_focus: input.record.parent_focus.clone(),
                scope: input.record.scope.clone(),
                tree: input.tree,
                order: input.record.order,
                origin: input.origin,
                content_width: input.content_width,
                content: input.content,
                clip: input.clip,
            });
        }
        self.mount.text_input_widths = places
            .iter()
            .map(|place| (place.owner, place.content_width))
            .collect();
        self.mount.text_input_places = places;
        Ok(())
    }

    /// 布局阶段：使用 `text_leaf` 把根元素降成 Box 并布局，同步 Adaptive 选择、焦点/作用域、SplitPane
    /// 几何与状态层，构建绘制/命中场景。返回是否需要再次「求值 → 布局」轮（新挂载目标首次对账后
    /// 公共状态快照发生变化时为真；页面 `view`/`update` 不参与循环）。
    ///
    /// # Errors
    ///
    /// lowering 失败（静态诊断/未知节点/缺少文本工厂）、文本输入双绑定诊断或 SplitPane 最小和溢出诊断
    /// （`SPLIT_OVERFLOW_DIAGNOSTIC`）时返回可读 `UiError`；SplitPane 诊断同时记入 `MountState::diagnostics`。
    #[allow(clippy::too_many_lines)]
    // 一帧的 lowering/Adaptive 选择/焦点同步/对账/场景按顺序完整展开，便于审查帧管线。
    #[allow(dead_code)] // 平台无关的布局入口（无环境）；真实窗口走 layout_frame_with，测试走本包装。
    pub(crate) fn layout_frame(
        &mut self,
        viewport_dp: Size,
        text_leaf: Option<&TextLeafFactory>,
        now: Duration,
    ) -> Result<bool, UiError> {
        self.layout_frame_with(viewport_dp, text_leaf, now, None)
    }

    /// 同 [`Self::layout_frame`]，额外带文本输入环境（真实窗口的塑形快照/剪贴板等；焦点变化触发的失焦
    /// preedit 提交与 on_blur 需要真实几何宿主，无环境时用空宿主）。
    ///
    /// # Errors
    ///
    /// 同 [`Self::layout_frame`]。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn layout_frame_with(
        &mut self,
        viewport_dp: Size,
        text_leaf: Option<&TextLeafFactory>,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> Result<bool, UiError> {
        self.viewport_dp = viewport_dp;
        self.mount.begin_pass();
        // 文本叶测量包装：记录每个 Text 叶测量时实际使用的换行上界，绘制重排复用同一上界。
        let base_recorder = TextWrapRecorder::new(text_leaf.cloned());
        let base_factory = base_recorder.factory();
        let (root_box, content_paths, overlay_probes) = {
            let current = self
                .current
                .as_ref()
                .ok_or_else(|| UiError::new("运行时没有当前挂载元素"))?;
            let overlay_keys = crate::overlays_wiring::base_overlay_keys(current);
            let mut hook = RuntimeHook {
                mount: &mut self.mount,
                theme: &self.theme,
                clock: &self.clock,
                reduced_motion: self.reduced_motion,
                generation: self.page_generation,
                text_leaf: base_factory.clone(),
                pressable_stack: Vec::new(),
                scope_stack: Vec::new(),
                overlay_keys,
                overlay_anchors: BTreeMap::new(),
                image_intrinsics: &self.image_intrinsics,
                overlay_key: None,
                target_prefix: String::new(),
                trigger_focus: BTreeMap::new(),
                viewport_dp,
            };
            let root_box =
                layout::lower_element_at(current, base_factory.as_ref(), &[], &[], &mut hook)?;
            // 锚点探针在布局（arrange）时才写入矩形：把观测槽带出 lowering，布局完成后统一收集。
            let overlay_probes = std::mem::take(&mut hook.overlay_anchors);
            let trigger_focus = std::mem::take(&mut hook.trigger_focus);
            drop(hook);
            self.overlay_trigger_focus = trigger_focus;
            let mut paths = Vec::new();
            collect_content_paths(&root_box, &mut Vec::new(), &mut paths);
            // 文本输入叶不进入通用文本项（由适配层按 TextInputPlacement 单独排版/叠画光标选区）；
            // 过滤后 content_paths 与 live_texts（真实 Text 叶）一一对应。
            let input_paths: BTreeSet<Vec<usize>> = self
                .mount
                .input_sightings
                .iter()
                .map(|sighting| sighting.box_path.clone())
                .collect();
            // 图像叶也带 Box 内容测量回调（`ImageLeafMeasure`），不是文本叶：与文本输入叶一样从
            // 文本路径里剔除，过滤后 `content_paths` 与 lowering 的 Text 叶顺序（文本记录槽顺序）一一对应。
            let image_paths: BTreeSet<Vec<usize>> = self
                .mount
                .images
                .iter()
                .map(|record| record.box_path.clone())
                .collect();
            paths.retain(|path| !input_paths.contains(path) && !image_paths.contains(path));
            (root_box, paths, overlay_probes)
        };
        // 基础树 lowering 刚结束、布局尚未开始：此刻的槽只对应基础树的 Text 叶（文本输入叶的测量
        // 发生在布局期间，之后分配的槽不属于基础树文本项）。
        let base_text_slots = base_recorder.snapshot();
        // evaluate_live 阶段虚拟列表求值诊断（例如重复 key）：以可读 `UiError` 结束宿主，不静默吞掉。
        if let Some(message) = self.mount.virtual_error.take() {
            self.mount.diagnostics.push(message.clone());
            return Err(UiError::new(message));
        }
        // 滚动接线：取本轮 lowering 收集的挂载点；布局前先观察父层/`update` 对共享句柄的偏移修改
        // （程序化 `scroll_to*` 等）并推进程序化动画（`advance(now)`），使占位盒 `arrange` 用最新偏移。
        let scroll_mounts = std::mem::take(&mut self.mount.scroll_mounts);
        let scroll_states: Vec<ScrollState> = scroll_mounts
            .iter()
            .map(|mount| mount.state.clone())
            .collect();
        let _ = self.scroll.note_programmatic(&scroll_states, now);
        let _ = self.scroll.advance_animations(&scroll_states, now);
        let laid = root_box.layout(&self.theme, viewport_dp);
        self.overlay_anchors = collect_overlay_anchors(&overlay_probes);
        // 1) Adaptive：按最终内容宽度确定选中方案位置（只把选中方案里的目标/作用域视为活动）。
        // 主题克隆一份本地持有：后面的 resolve_text_inputs 需要可变借用 self（与 Split 闭包共用同一份已预热主题）。
        let theme_owned = self.theme.clone();
        let theme = &theme_owned;
        let records = std::mem::take(&mut self.mount.adaptives);
        let mut resolved: Vec<AdaptiveRecord> = Vec::with_capacity(records.len());
        for mut record in records {
            let laid_path = translate_path(&record.box_path, &resolved);
            let present = record.present;
            record.selected_position = laid_path
                .as_deref()
                .and_then(|path| laid_node_at(&laid, path))
                .map(|node| {
                    let width = node.geometry.content_box.size.width;
                    let class_index = match layout::select_size_class(theme, width) {
                        layout::SizeClass::Compact => 0,
                        layout::SizeClass::Medium => 1,
                        layout::SizeClass::Expanded => 2,
                    };
                    present
                        .iter()
                        .take(class_index)
                        .filter(|present| **present)
                        .count()
                });
            record.laid_path = laid_path;
            resolved.push(record);
        }
        self.mount.adaptives = resolved;
        // 1.5) 图像叶：把 lowering 记录按 Adaptive 路径翻译为 laid 路径，取最终 border box 与有效裁剪。
        // 未选中方案内的图像叶 `translate_path` 返回 None（不收集、不挂载、不交付回调）。
        let mut image_items = Vec::new();
        for record in std::mem::take(&mut self.mount.images) {
            let Some(laid_path) = translate_path(&record.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(laid_node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            image_items.push(FrameImageItem {
                key: record.key,
                node: record.node,
                border_box: laid_node.geometry.border_box,
                clip: laid_node.geometry.effective_clip,
            });
        }
        self.image_items = image_items;
        // 2) 目标与作用域的 lowered 路径翻译成 laid 路径；未选中方案里的不活动。
        let seen_targets = self.mount.seen_targets.clone();
        for key in &seen_targets {
            let Some(entry) = self.mount.targets.get(key) else {
                continue;
            };
            if entry.kind == TargetKind::SplitDivider {
                continue;
            }
            let box_path = entry.box_path.clone();
            let laid_path = translate_path(&box_path, &self.mount.adaptives);
            let exists = laid_path
                .as_deref()
                .is_some_and(|path| laid_node_at(&laid, path).is_some());
            if let Some(entry) = self.mount.targets.get_mut(key) {
                entry.active = exists;
                entry.laid_path = if exists { laid_path } else { None };
            }
        }
        let seen_scopes = self.mount.seen_scopes.clone();
        for key in &seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            let box_path = scope.box_path.clone();
            let exists = translate_path(&box_path, &self.mount.adaptives)
                .as_deref()
                .is_some_and(|path| laid_node_at(&laid, path).is_some());
            if let Some(scope) = self.mount.scopes.get_mut(key) {
                scope.active = exists;
            }
        }
        // 2.5) 文本输入延后到浮层内容布局之后统一解析（基础树 + 浮层内容树合并为一次 sync）。
        // 3) SplitPane：布局后求几何、锚定第一窗格尺寸、登记分隔条目标，并报告最小和溢出诊断。
        let candidates = std::mem::take(&mut self.mount.split_candidates);
        let mut splits = Vec::new();
        for candidate in candidates {
            if candidate.tree.is_some() {
                // 浮层内容内的 SplitPane 候选由内容布局（`layout_overlay_contents`）按内容 laid 树处理。
                continue;
            }
            let Some(laid_path) = translate_path(&candidate.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(laid_node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            let content_box = laid_node.geometry.content_box;
            let split_key = candidate.split_key.clone();
            let Some(geometry) = self.with_split_in(None, &candidate.access, |node| {
                node.geometry(theme, content_box)
            }) else {
                continue;
            };
            if let Some(diagnostic) = geometry.diagnostic {
                let message = format!("{diagnostic}（SplitPane 身份路径 {split_key}）");
                self.mount.diagnostics.push(message.clone());
                return Err(UiError::new(message));
            }
            let _ = self.with_split_in(None, &candidate.access, |node| {
                node.anchor_layout(&geometry);
            });
            let target_key = divider_key(&split_key);
            // 分隔条命中矩形继承 SplitPane 的有效裁剪（被祖先裁剪的部分不命中）。
            let divider_hit = clip_rect(geometry.divider_hit, laid_node.geometry.effective_clip);
            if candidate.draggable
                && let Some(entry) = self.mount.targets.get_mut(&target_key)
            {
                entry.active = true;
                entry.parent_focus.clone_from(&candidate.parent_focus);
                entry.scope.clone_from(&candidate.parent_scope);
                entry.focusable = true;
                entry.role = FocusRole::Other;
                entry.name.clone_from(&candidate.divider_name);
                entry.split_key = Some(split_key.clone());
            }
            splits.push(SplitRuntime {
                key: split_key,
                target_key,
                access: candidate.access,
                geometry,
                divider_hit,
                local_divider_hit: divider_hit,
                draggable: candidate.draggable,
                tree: None,
            });
        }
        // 4) 滚动区域帧与滚动条绘制数据：挂载点的 lowered 路径经 Adaptive 选择翻译成 laid 路径取占位盒
        //    （未选中方案里的挂载点跳过）；视口 = 占位盒 border box，有效可见区域 = 占位盒 `effective_clip`
        //    （祖先裁剪 ∩ 自身 clip）；视口/内容已由占位盒 `arrange` 写回共享句柄。布局夹取后同步 on_scroll
        //    pending/基线（纯布局收敛不触发通知）。
        let (scroll_frames, scroll_bars) = resolve_scroll_frames(
            &scroll_mounts,
            &laid,
            &self.mount.adaptives,
            None,
            &self.theme,
            &self.scroll_tokens,
            self.reduced_motion,
            now,
        );
        self.scroll_frames = scroll_frames;
        self.scroll_bars = scroll_bars;
        self.scroll_mounts = scroll_mounts;
        self.scroll.sync_areas(&self.scroll_frames);
        // 4.5) 浮层内容（基础树顶层 Popup/Modal content）：用同一个 RuntimeHook lowering/布局（前缀
        //      overlay:<key>、目标作用域 = overlay:<key>），产出逐浮层内容场景与命中映射；其文本追加在
        //      基础树文本之后（evaluate_live 同序收集）。
        let base_text_count = content_paths.len();
        let OverlayContentLayout {
            builds: mut overlay_builds,
            sizes: overlay_content_sizes,
            nested_anchors: overlay_nested_anchors,
            icon_semantics,
            virtual_reeval: overlay_virtual_reeval,
        } = self.layout_overlay_contents(viewport_dp, text_leaf, base_text_count, now)?;
        // 浮层内容内 SplitPane 的运行记录并入场景分隔条表（带 tree 标记：基础树命中/几何按 tree 过滤，
        // 浮层内容分隔条由内容命中路径与场景统一查找）；基础树记录在前、内容记录按声明顺序在后。
        splits.extend(
            overlay_builds
                .iter()
                .flat_map(|build| build.splits.iter().cloned()),
        );
        // 4.6) 虚拟列表：布局后按占位盒实测回填视口与每个实现项的实测高度（前缀偏移/锚定/待修正由
        //      `VirtualListState` 处理），总高度/偏移/视口变化或待修正请求完成时再跑一轮求值→布局。
        //      浮层内容里的虚拟列表不在本帧回填范围（lowering 已拒绝浮层内 VirtualList）。
        let mut virtual_reeval = false;
        let virtual_origins = self.mount.seen_virtual.clone();
        for origin in &virtual_origins {
            if origin.starts_with("overlay:") {
                continue;
            }
            let Some(kernel) = self.mount.virtual_lists.get_mut(origin) else {
                continue;
            };
            let Some(box_path) = kernel.box_path() else {
                continue;
            };
            let Some(laid_path) = translate_path(&box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            let viewport = Size::new(
                node.geometry.border_box.size.width.max(0.0),
                node.geometry.border_box.size.height.max(0.0),
            );
            // laid 子项 = 本帧实现项（按实现升序），与内核 current 一一对应；高度取实际排布后的 border box。
            let heights: Vec<(usize, f64)> = kernel
                .current_ids()
                .into_iter()
                .zip(node.children.iter())
                .map(|(id, child)| (id, child.geometry.border_box.size.height.max(0.0)))
                .collect();
            if kernel.finish_layout(viewport, &heights) {
                virtual_reeval = true;
            }
        }
        // 清理本帧不再挂载的虚拟列表内核（卸载后重新挂载是新内核，活动/选中按父层状态重建）。
        self.mount
            .virtual_lists
            .retain(|origin, _| virtual_origins.iter().any(|seen| seen == origin));
        // 4.6b) 活动文本输入：基础树 + 浮层内容树合并为一次 sync（owner/焦点目标顺序 = 基础树在前、
        //      内容在后）；内容输入的 origin/clip 是内容局部坐标，窗口坐标查询时按宿主矩形换算。
        self.resolve_text_inputs(&laid, &mut overlay_builds)?;
        // 4.7) 浮层内容内图像叶的 Stage 项：仅当宿主已定位（Opening/Open/Closing）时按宿主矩形 + 内边距
        //      换算成窗口坐标并入本帧 image_items（解码/回调/绘制在适配层 ImageStage；绘制时按内容键集合
        //      过滤，随浮层层序绘制）；裁剪已与内容内矩形相交。
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let mut overlay_stage_images: Vec<FrameImageItem<M>> = Vec::new();
        for build in &overlay_builds {
            if build.images.is_empty() {
                continue;
            }
            let host_rect = self.overlays.host().info(&build.key).and_then(|info| {
                matches!(
                    info.state,
                    OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                )
                .then_some(info.position.rect)
            });
            let Some(host_rect) = host_rect else {
                continue;
            };
            let shift = Point::new(host_rect.origin.x + padding, host_rect.origin.y + padding);
            for image in &build.images {
                overlay_stage_images.push(FrameImageItem {
                    key: image.key.clone(),
                    node: image.node.clone(),
                    border_box: Rect::new(
                        shift.x + image.rect.origin.x,
                        shift.y + image.rect.origin.y,
                        image.rect.size.width,
                        image.rect.size.height,
                    ),
                    clip: image.clip.map(|clip| {
                        Rect::new(
                            shift.x + clip.origin.x,
                            shift.y + clip.origin.y,
                            clip.size.width,
                            clip.size.height,
                        )
                    }),
                });
            }
        }
        self.image_items.extend(overlay_stage_images);
        // 4.8) 浮层内容内 ScrollArea：宿主已定位（Opening/Open/Closing）时把局部滚动帧/挂载换算为窗口
        //      坐标并入本帧滚动帧表（预序排在基础树之后 → 滚轮/指针链最内层优先）；宿主未定位时本帧不
        //      挂载（打开后下一帧挂上）。滚动条绘制数据随内容场景在浮层层序里绘制。
        let mut content_scroll_frames: Vec<ScrollAreaFrame> = Vec::new();
        let mut content_scroll_mounts: Vec<ScrollMount<M>> = Vec::new();
        for build in &mut overlay_builds {
            if build.scroll_frames.is_empty() && build.scroll_mounts.is_empty() {
                continue;
            }
            let host_rect = self.overlays.host().info(&build.key).and_then(|info| {
                matches!(
                    info.state,
                    OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                )
                .then_some(info.position.rect)
            });
            let Some(host_rect) = host_rect else {
                build.scroll_frames.clear();
                build.scroll_bars_local.clear();
                build.scroll_mounts.clear();
                continue;
            };
            let shift = Point::new(host_rect.origin.x + padding, host_rect.origin.y + padding);
            for frame in std::mem::take(&mut build.scroll_frames) {
                content_scroll_frames.push(shift_scroll_frame(&frame, shift));
            }
            content_scroll_mounts.extend(std::mem::take(&mut build.scroll_mounts));
        }
        if !content_scroll_frames.is_empty() {
            self.scroll_frames.extend(content_scroll_frames);
            self.scroll_mounts.extend(content_scroll_mounts);
            self.scroll.sync_areas(&self.scroll_frames);
        }
        // 5) 焦点/作用域同步、清理失效目标、语义记录（含浮层内容内目标/作用域）。
        let all_targets = self.mount.seen_targets.clone();
        let all_scopes = self.mount.seen_scopes.clone();
        self.sync_focus(&all_targets, &all_scopes, &laid, &splits);
        let virtual_focus_changed = self.sync_virtual_focus();
        // 通用焦点最小滚入：焦点目标变化时按 reveal_rect 协议把目标滚入所在滚动链（需再跑一轮布局收敛偏移）。
        let focus_revealed = self.reveal_focused_target(&laid, now, &overlay_builds);
        // 5.5) 文本输入焦点：按焦点模型实际状态发 on_focus/on_blur（各至多一次）并提交/取消失焦 preedit。
        let focus_changed = self.reconcile_text_input_focus(now, reborrow_env(&mut env));
        // 5.55) 多行文本输入内部滚动：把自然内容高度/可见视口同步到按 owner 的纵向 `ScrollState`，并在
        //       文本/宽度变化、光标移动或聚焦进入时把光标最小滚入内部视口（固定行数/AutoGrow 超上限后的滚动）。
        self.sync_text_input_scroll(now, reborrow_env(&mut env));
        // 5.6) 聚焦文本输入的光标滚入外层滚动链（最小必要；偏移变化时请求再跑一轮布局，让内容按新偏移重排）。
        let reveal_changed = self.reveal_focused_text_input(now, reborrow_env(&mut env));
        // 6) 状态层对账（父层属性/悬停/按下/焦点/焦点可见性）；有变化或虚拟列表需收敛时请求再跑一轮求值。
        let needs_reeval = self.reconcile_layers()
            || focus_changed
            || reveal_changed
            || virtual_reeval
            || overlay_virtual_reeval
            || focus_revealed
            || virtual_focus_changed;
        // 6.5) 浮层内容场景（状态层叠画/焦点环/命中映射）按对账后的最新权重构建。
        let motion_period = progress_period(&self.scroll_tokens);
        let motion_phase = progress_phase(&self.scroll_tokens, now, self.reduced_motion);
        let overlay_contents: BTreeMap<OverlayKey, OverlayContentScene> = overlay_builds
            .into_iter()
            .map(|build| {
                let key = build.key.clone();
                (key, self.build_overlay_scene(build, motion_phase))
            })
            .collect();
        // 6.6) 低层图标：布局后取最终 border box/有效裁剪与 tone 颜色，生成绘制项与信息性图标语义记录。
        let (icon_items, mut icon_semantic_records) = self.resolve_icons(&laid);
        icon_semantic_records.extend(icon_semantics);
        self.mount.icon_semantic_records = icon_semantic_records;
        // 7) 场景（状态层叠画、焦点环、图标项、文本项、命中映射、分隔条运行记录与滚动条绘制数据）。
        let scene = self.build_scene(
            laid,
            &content_paths,
            &base_text_slots,
            motion_phase,
            viewport_dp,
            splits,
            icon_items,
            overlay_contents,
            overlay_content_sizes,
            overlay_nested_anchors,
        );
        self.scene = Some(scene);
        // 活动指示是否请求连续帧：存在 Spinner/不定进度声明、周期有效且未开启减少动态效果；空闲/减少时不请求。
        let motion_present = self.scene.as_ref().is_some_and(|scene| {
            !scene.motion_items.is_empty()
                || scene
                    .overlay_contents
                    .values()
                    .any(|content| !content.motion_items.is_empty())
        });
        self.motion_active =
            motion_present && motion_period.is_some() && !self.reduced_motion.is_reduced();
        let scroll_bars = std::mem::take(&mut self.scroll_bars);
        if let Some(scene) = self.scene.as_mut() {
            scene.scroll_bars = scroll_bars;
        }
        // 布局/焦点/状态快照变化：语义树缓存失效，由适配层在本帧末尾（或 CPU 测试显式）重建。
        self.semantics_dirty = true;
        Ok(needs_reeval)
    }

    /// 布局本帧的浮层内容（基础树顶层的 Popup/Modal content）：使用与基础树同一个 RuntimeHook lowering
    /// （身份键前缀 overlay:<key>、内容内交互目标/作用域归属 overlay:<key> 焦点作用域），按安全区约束测量
    /// 自然尺寸并布局；解析内容内 Adaptive/目标/作用域的 laid 路径，产出逐浮层内容场景（状态层/焦点环/
    /// 文本项/命中映射）与总尺寸（含表面内边距，供 position_for）。
    #[allow(clippy::too_many_lines)]
    fn layout_overlay_contents(
        &mut self,
        viewport_dp: Size,
        text_leaf: Option<&TextLeafFactory>,
        base_text_count: usize,
        now: Duration,
    ) -> Result<OverlayContentLayout<M>, UiError> {
        let mut builds: Vec<OverlayContentBuild<M>> = Vec::new();
        let mut sizes: BTreeMap<OverlayKey, Size> = BTreeMap::new();
        let mut nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)> = BTreeMap::new();
        let mut nested_triggers: Vec<(OverlayKey, FocusId)> = Vec::new();
        let mut icon_semantics: Vec<IconSemanticRecord> = Vec::new();
        let mut virtual_reeval = false;
        let keys = match self.current.as_ref() {
            Some(current) => overlay_content_keys(current),
            None => Vec::new(),
        };
        // 当前元素树声明里的 open 值（本帧刚重建后的新值；接线槽里的 declared_open 要到本帧更晚的
        // sync_declarations 才更新）：内容内交互目标按它提前激活，打开首帧即可注册目标并计算 initial。
        // 同时记录各浮层的内容子项下标（Popup 内容为 children[1]、Modal 内容为 children[0]），用于把内容树
        // 里的嵌套浮层键换算成整棵元素树的声明键。
        let mut declared: BTreeMap<OverlayKey, bool> = BTreeMap::new();
        let mut content_index: BTreeMap<OverlayKey, usize> = BTreeMap::new();
        if let Some(current) = self.current.as_ref() {
            for declaration in collect_overlay_declarations(current) {
                match declaration.kind {
                    OverlayKind::Popup { open, .. } => {
                        declared.insert(declaration.key.clone(), open);
                        content_index.insert(declaration.key, 1);
                    }
                    OverlayKind::Modal { open, .. } => {
                        declared.insert(declaration.key.clone(), open);
                        content_index.insert(declaration.key, 0);
                    }
                    _ => {}
                }
            }
        }
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let safe = self.overlays.safe_size(viewport_dp);
        let inner_max = Size::new(
            (safe.width - padding * 2.0).max(0.0),
            (safe.height - padding * 2.0).max(0.0),
        );
        let mut next_text = base_text_count;
        for key in keys {
            // 已关闭且不在浮层宿主里的声明不 lowering 内容：未打开（或退场已结束）的浮层不绘制、不建交互目标/语义记录，
            // 因此内容子树里尚未支持的节点（如浮层内容内 ScrollArea——Select 的选项列表在所有状态下都声明着）不应让
            // 整个视图挂载失败；声明已打开 / 宿主处于 Opening/Open/Closing 时仍照常布局（含进场/退场首帧）。
            let content_live = declared.get(&key).copied().unwrap_or(false)
                || self.overlays.declaration_open(&key)
                || self.overlays.host().state(&key) != OverlayState::Closed;
            if !content_live {
                continue;
            }
            let target_start = self.mount.seen_targets.len();
            let scope_start = self.mount.seen_scopes.len();
            let adaptive_start = self.mount.adaptives.len();
            let image_start = self.mount.images.len();
            let icon_start = self.mount.icons.len();
            let input_start = self.mount.input_sightings.len();
            let scroll_start = self.mount.scroll_mounts.len();
            let split_start = self.mount.split_candidates.len();
            let virtual_start = self.mount.seen_virtual.len();
            let mut scroll_frames: Vec<ScrollAreaFrame> = Vec::new();
            let mut scroll_bars_local: Vec<ScrollBarLayer> = Vec::new();
            let mut scroll_mounts: Vec<ScrollMount<M>> = Vec::new();
            // 每个浮层内容树单独包装文本工厂：记录本树 Text 叶的换行上界（不留到下一棵浮层内容树）。
            let overlay_recorder = TextWrapRecorder::new(text_leaf.cloned());
            let overlay_factory = overlay_recorder.factory();

            let prefix = format!("overlay:{}", key.as_str());
            let scope_id = overlay_scope_id(&key);
            let (root_box, local_probes, nested_focus) = {
                let Some(current) = self.current.as_ref() else {
                    continue;
                };
                let Some(content) = overlay_content(current, &key) else {
                    continue;
                };
                // 内容树里嵌套的浮层（Popup/Tooltip/Modal/ToastHost）按整棵元素树的声明键入队：
                // Popup/Tooltip 触发者由内容 lowering 内联降低并用 AnchorProbe 记录内容局部锚点，
                // 同时记录触发者焦点目标作嵌套浮层打开时的 opener。
                let nested_keys = nested_overlay_keys(
                    &key,
                    content_index.get(&key).copied().unwrap_or(0),
                    content,
                );
                let mut hook = RuntimeHook {
                    mount: &mut self.mount,
                    theme: &self.theme,
                    clock: &self.clock,
                    reduced_motion: self.reduced_motion,
                    generation: self.page_generation,
                    text_leaf: overlay_factory.clone(),
                    pressable_stack: Vec::new(),
                    scope_stack: vec![scope_id],
                    overlay_keys: nested_keys,
                    overlay_anchors: BTreeMap::new(),
                    overlay_key: Some(key.clone()),
                    target_prefix: prefix.clone(),
                    trigger_focus: BTreeMap::new(),
                    image_intrinsics: &self.image_intrinsics,
                    viewport_dp,
                };
                let lowered = layout::lower_element_at(
                    content,
                    overlay_factory.as_ref(),
                    &[],
                    &[],
                    &mut hook,
                )?;
                let probes = std::mem::take(&mut hook.overlay_anchors);
                let focus = std::mem::take(&mut hook.trigger_focus);
                (lowered, probes, focus)
            };
            // 本浮层内容树 lowering 刚结束：此刻的槽只对应本树的 Text 叶。
            let overlay_text_slots = overlay_recorder.snapshot();
            let mut root_box = root_box;
            if root_box.width.is_none() {
                root_box.width = Some(SizeRule::Hug);
            }
            if root_box.height.is_none() {
                root_box.height = Some(SizeRule::Hug);
            }
            let theme = &self.theme;
            let constraints = crate::box_model::Constraints {
                min_width: 0.0,
                max_width: inner_max.width,
                min_height: 0.0,
                max_height: inner_max.height,
                available_width: inner_max.width,
                available_height: inner_max.height,
            };
            let measured = crate::box_model::measure_box(
                &root_box,
                constraints,
                &LayoutContext::new(theme, inner_max),
            );
            let inner_size = Size::new(
                measured.size.width.min(inner_max.width),
                measured.size.height.min(inner_max.height),
            );
            let total = Size::new(
                (measured.size.width + padding * 2.0).min(safe.width),
                (measured.size.height + padding * 2.0).min(safe.height),
            );
            let laid = crate::box_model::layout(&root_box, &LayoutContext::new(theme, inner_size));
            // 浮层内容里的虚拟列表：布局后按占位盒实测回填视口与每个实现项的实测高度（与基础树同一口径；
            // 占位盒的 laid 子项 = 本帧实现项，高度取实际排布后的 border box）。
            let content_virtual: Vec<String> = self.mount.seen_virtual[virtual_start..].to_vec();
            for origin in &content_virtual {
                let Some(box_path) = self
                    .mount
                    .virtual_lists
                    .get(origin)
                    .and_then(|kernel| kernel.box_path())
                else {
                    continue;
                };
                let Some(laid_path) =
                    translate_path_overlay(&box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let viewport = Size::new(
                    node.geometry.border_box.size.width.max(0.0),
                    node.geometry.border_box.size.height.max(0.0),
                );
                let Some(kernel) = self.mount.virtual_lists.get_mut(origin) else {
                    continue;
                };
                let heights: Vec<(usize, f64)> = kernel
                    .current_ids()
                    .into_iter()
                    .zip(node.children.iter())
                    .map(|(id, child)| (id, child.geometry.border_box.size.height.max(0.0)))
                    .collect();
                if kernel.finish_layout(viewport, &heights) {
                    virtual_reeval = true;
                }
            }
            // 嵌套浮层的触发者局部锚点（内容局部坐标；适配层按父浮层矩形 + 内边距换算成窗口坐标）。
            for (nested_key, rect) in collect_overlay_anchors(&local_probes) {
                nested_anchors.insert(nested_key, (key.clone(), rect));
            }
            nested_triggers.extend(nested_focus);
            // 内容树里的 Adaptive 记录：按选中方案改写 laid 路径（只处理本轮该浮层内容 lowering 产生的记录）。
            let raw_records: Vec<AdaptiveRecord> =
                self.mount.adaptives.drain(adaptive_start..).collect();
            let mut resolved: Vec<AdaptiveRecord> = Vec::new();
            for mut record in raw_records {
                let laid_path = translate_path_overlay(&record.box_path, &resolved, &key);
                let present = record.present;
                record.selected_position = laid_path
                    .as_deref()
                    .and_then(|path| laid_node_at(&laid, path))
                    .map(|node| {
                        let width = node.geometry.content_box.size.width;
                        let class_index = match layout::select_size_class(theme, width) {
                            layout::SizeClass::Compact => 0,
                            layout::SizeClass::Medium => 1,
                            layout::SizeClass::Expanded => 2,
                        };
                        present
                            .iter()
                            .take(class_index)
                            .filter(|present| **present)
                            .count()
                    });
                record.laid_path = laid_path;
                resolved.push(record);
            }
            self.mount.adaptives.extend(resolved);
            // 浮层内容内的交互目标/输入只在父层声明打开或宿主条目处于 Opening/Open 时激活（未打开的浮层
            // 内容不进入焦点顺序/命中/状态层；Closing 或关闭后由 close_scope 归还焦点，不再交互）。
            let live = declared.get(&key).copied().unwrap_or(false)
                || self.overlays.declaration_open(&key)
                || matches!(
                    self.overlays.host().state(&key),
                    OverlayState::Opening | OverlayState::Open
                );
            // 内容内矩形（浮层表面内区）：内容内图像/图标/输入的裁剪先与它相交，避免越出表面内边距绘制。
            let inner_bounds = Rect::new(0.0, 0.0, inner_size.width, inner_size.height);
            // 浮层内容内 SplitPane：本轮 lowering 收集的分隔条候选按内容 laid 树求几何、锚定第一窗格并登记
            // 分隔条目标（窗口坐标供命中/拖拽；内容局部命中矩形留给内容场景焦点环）。
            let split_candidates: Vec<SplitCandidate> =
                self.mount.split_candidates.drain(split_start..).collect();
            let host_shift = self.overlays.host().info(&key).and_then(|info| {
                matches!(
                    info.state,
                    OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                )
                .then(|| {
                    Point::new(
                        info.position.rect.origin.x + padding,
                        info.position.rect.origin.y + padding,
                    )
                })
            });
            let mut splits: Vec<SplitRuntime> = Vec::new();
            for candidate in split_candidates {
                let Some(laid_path) =
                    translate_path_overlay(&candidate.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(laid_node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let content_box = laid_node.geometry.content_box;
                let split_key = candidate.split_key.clone();
                let Some(geometry) = self.with_split_in(Some(&key), &candidate.access, |node| {
                    node.geometry(theme, content_box)
                }) else {
                    continue;
                };
                if let Some(diagnostic) = geometry.diagnostic {
                    let message = format!("{diagnostic}（SplitPane 身份路径 {split_key}）");
                    self.mount.diagnostics.push(message.clone());
                    return Err(UiError::new(message));
                }
                let _ = self.with_split_in(Some(&key), &candidate.access, |node| {
                    node.anchor_layout(&geometry);
                });
                let effective = clip_rect(
                    clip_rect(
                        laid_node.geometry.effective_clip.unwrap_or(inner_bounds),
                        Some(inner_bounds),
                    ),
                    Some(inner_bounds),
                );
                let local_divider_hit = clip_rect(geometry.divider_hit, Some(effective));
                let target_key = divider_key(&split_key);
                if candidate.draggable
                    && let Some(entry) = self.mount.targets.get_mut(&target_key)
                {
                    entry.active = live;
                    entry.tree = Some(key.clone());
                    entry.parent_focus.clone_from(&candidate.parent_focus);
                    entry.scope.clone_from(&candidate.parent_scope);
                    entry.focusable = true;
                    entry.role = FocusRole::Other;
                    entry.name.clone_from(&candidate.divider_name);
                    entry.split_key = Some(split_key.clone());
                }
                let (window_geometry, window_hit) = match host_shift {
                    Some(shift) => (
                        shift_split_geometry(&geometry, shift),
                        shift_rect(local_divider_hit, shift),
                    ),
                    None => (geometry, local_divider_hit),
                };
                splits.push(SplitRuntime {
                    key: split_key,
                    target_key,
                    access: candidate.access,
                    geometry: window_geometry,
                    divider_hit: window_hit,
                    local_divider_hit,
                    draggable: candidate.draggable,
                    tree: Some(key.clone()),
                });
            }
            // 内容内 ScrollArea：本轮 lowering 收集的滚动挂载点按内容 laid 树解析为局部滚动帧/滚动条
            // （布局已由占位盒的 ScrollViewportLayout 完成：内容按偏移排布并裁到视口）；窗口坐标在布局帧
            // 宿主已定位时换算并并入全局滚动帧（滚轮/滚动条/键盘/on_scroll 共用同一滚动运行时）。
            let content_scroll_mounts: Vec<ScrollMount<M>> =
                self.mount.scroll_mounts.drain(scroll_start..).collect();
            if !content_scroll_mounts.is_empty() {
                let (frames_local, bars_local) = resolve_scroll_frames(
                    &content_scroll_mounts,
                    &laid,
                    &self.mount.adaptives,
                    Some(&key),
                    theme,
                    &self.scroll_tokens,
                    self.reduced_motion,
                    now,
                );
                let resolved_mounts: Vec<ScrollMount<M>> = content_scroll_mounts
                    .into_iter()
                    .filter(|mount| {
                        translate_path_in(&mount.box_path, &self.mount.adaptives, Some(&key))
                            .and_then(|path| laid_node_at(&laid, &path).map(|_| ()))
                            .is_some()
                    })
                    .collect();
                scroll_frames = frames_local;
                scroll_bars_local = bars_local;
                scroll_mounts = resolved_mounts;
            }
            // 文本输入叶与图像叶不是文本项：在 drain 之前按本轮记录取下其 Box 路径集合，供 content_paths
            // 剔除（过滤后内容文本路径与 live_texts / overlay_text_slots 下标对齐）。
            let overlay_input_paths: BTreeSet<Vec<usize>> = self.mount.input_sightings
                [input_start..]
                .iter()
                .map(|sighting| sighting.box_path.clone())
                .collect();
            let overlay_image_paths: BTreeSet<Vec<usize>> = self.mount.images[image_start..]
                .iter()
                .map(|record| record.box_path.clone())
                .collect();
            // 浮层内容里的图像叶：只收集本轮该内容 lowering 产生的记录，按内容 laid 树翻译（未选中方案
            // 跳过）；裁剪 = 有效裁剪 ∩ 内容内矩形。
            let raw_images: Vec<ImageLeafRecord<M>> =
                self.mount.images.drain(image_start..).collect();
            let mut images = Vec::new();
            for record in raw_images {
                let Some(laid_path) =
                    translate_path_overlay(&record.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let clip = clip_rect(
                    node.geometry.effective_clip.unwrap_or(inner_bounds),
                    Some(inner_bounds),
                );
                images.push(OverlayContentImage {
                    key: record.key,
                    node: record.node,
                    rect: node.geometry.border_box,
                    clip: Some(clip),
                });
            }
            // 浮层内容里的低层图标：解析为绘制项（内容局部坐标/裁剪；随 Pressable 状态闭包重求值后的 tone）
            // 与信息性图标语义记录（键带 overlay 前缀、box/laid 路径相对内容 laid 树、rect 为内容局部坐标；
            // 映射进语义树由 runtime-uia 侧完成）。
            let raw_icons: Vec<IconRecord> = self.mount.icons.drain(icon_start..).collect();
            let snapshot = self.theme.snapshot();
            let mut icons = Vec::new();
            for record in raw_icons {
                let Some(laid_path) =
                    translate_path_overlay(&record.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let rect = node.geometry.border_box;
                if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
                    continue;
                }
                let clip = clip_rect(
                    node.geometry.effective_clip.unwrap_or(inner_bounds),
                    Some(inner_bounds),
                );
                icons.push(IconPaintItem {
                    key: record.key.clone(),
                    icon: record.icon,
                    rect,
                    color: crate::color::resolve(snapshot, record.tone.color_token()),
                    clip: Some(clip),
                });
                if !record.decorative
                    && let Some(name) = &record.name
                {
                    icon_semantics.push(IconSemanticRecord {
                        key: record.key.clone(),
                        role: Role::Image,
                        name: name.clone(),
                        attrs: record.attrs.clone(),
                        box_path: record.box_path.clone(),
                        laid_path: Some(laid_path),
                        rect,
                    });
                }
            }
            // 浮层内容里的文本输入：只在浮层内容激活（live）时解析为活动记录（相对内容 laid 树的路径 +
            // 内容局部内容区/裁剪）；owner/句柄同步、焦点目标与场景项由 resolve_text_inputs 统一处理。
            let raw_inputs: Vec<InputSighting<M>> =
                self.mount.input_sightings.drain(input_start..).collect();
            let mut inputs = Vec::new();
            if live {
                for record in raw_inputs {
                    let Some(laid_path) =
                        translate_path_overlay(&record.box_path, &self.mount.adaptives, &key)
                    else {
                        continue;
                    };
                    let Some(node) = laid_node_at(&laid, &laid_path) else {
                        continue;
                    };
                    let content = node.geometry.content_box;
                    let clip = clip_rect(
                        clip_rect(content, node.geometry.effective_clip),
                        Some(inner_bounds),
                    );
                    inputs.push(OverlayInputRecord {
                        record,
                        laid_path,
                        origin: content.origin,
                        content_width: content.size.width,
                        content,
                        clip,
                    });
                }
            }
            let new_targets: Vec<String> = self.mount.seen_targets[target_start..].to_vec();
            for target_key in &new_targets {
                let Some(entry) = self.mount.targets.get(target_key) else {
                    continue;
                };
                if entry.kind == TargetKind::SplitDivider {
                    continue;
                }
                let box_path = entry.box_path.clone();
                let laid_path = translate_path_overlay(&box_path, &self.mount.adaptives, &key);
                let exists = laid_path
                    .as_deref()
                    .is_some_and(|path| laid_node_at(&laid, path).is_some());
                if let Some(entry) = self.mount.targets.get_mut(target_key) {
                    entry.tree = Some(key.clone());
                    entry.active = exists && live;
                    entry.laid_path = if exists { laid_path } else { None };
                }
            }
            let new_scopes: Vec<String> = self.mount.seen_scopes[scope_start..].to_vec();
            for scope_key in &new_scopes {
                let Some(scope_entry) = self.mount.scopes.get(scope_key) else {
                    continue;
                };
                let box_path = scope_entry.box_path.clone();
                let exists = translate_path_overlay(&box_path, &self.mount.adaptives, &key)
                    .as_deref()
                    .is_some_and(|path| laid_node_at(&laid, path).is_some());
                if let Some(scope_entry) = self.mount.scopes.get_mut(scope_key) {
                    scope_entry.tree = Some(key.clone());
                    scope_entry.active = exists;
                }
            }
            // 文本项：与 evaluate_live 同序切出本内容树的文本（内容路径先序 = 文本顺序）。
            let mut content_paths = Vec::new();
            collect_content_paths(&root_box, &mut Vec::new(), &mut content_paths);
            // 文本输入叶与图像叶不是文本项：与基础树一样剔除（集合已在 drain 前取下），过滤后路径与
            // 文本记录槽/文本顺序对齐。
            content_paths.retain(|path| {
                !overlay_input_paths.contains(path) && !overlay_image_paths.contains(path)
            });
            let mut text_items = Vec::new();
            for (index, path) in content_paths.iter().enumerate() {
                let Some(text) = self.live_texts.get(next_text + index) else {
                    continue;
                };
                let Some(laid_path) = translate_path_overlay(path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let content_box = node.geometry.content_box;
                // 绘制重排使用测量时的换行上界（与布局一致）；未记录时回退到内容宽。
                let max_width = match overlay_text_slots
                    .get(index)
                    .and_then(TextWrapSlot::recorded)
                {
                    Some(recorded) => recorded.max_width,
                    None => Some(content_box.size.width),
                };
                text_items.push(TextSceneItem {
                    text: text.clone(),
                    origin: content_box.origin,
                    max_width,
                    clip: node.geometry.effective_clip,
                });
            }
            // 内容几何读回（供 ViewGeometry.overlays 内容元素身份路径/几何）：元素树身份路径与
            // runtime_semantics 的 origin 编码一致（浮层内容子项下标：Popup=1、Modal=0）；矩形为内容局部坐标。
            let mut geometry: Vec<(String, Rect)> = Vec::new();
            let element_path = overlay_element_path(&key);
            let content_path = if element_path == "/" {
                format!("/{}", content_index.get(&key).copied().unwrap_or(0))
            } else {
                format!(
                    "{}/{}",
                    element_path,
                    content_index.get(&key).copied().unwrap_or(0)
                )
            };
            let content_prefix = format!("overlay:{}", key.as_str());
            let inner_element_path = |identity: &str| -> Option<String> {
                let inner = identity.strip_prefix(&content_prefix)?;
                if inner.is_empty() {
                    None
                } else if inner == "/" {
                    Some(content_path.clone())
                } else {
                    Some(format!("{content_path}{inner}"))
                }
            };
            let mut push_geometry = |path: String, rect: Rect| {
                if rect.size.width > 0.0
                    && rect.size.height > 0.0
                    && !geometry.iter().any(|(existing, _)| existing == &path)
                {
                    geometry.push((path, rect));
                }
            };
            push_geometry(content_path.clone(), laid.geometry.border_box);
            for target_key in &new_targets {
                let Some(entry) = self.mount.targets.get(target_key) else {
                    continue;
                };
                if !entry.active || entry.kind != TargetKind::Pressable {
                    continue;
                }
                let Some(inner) = inner_element_path(&entry.key) else {
                    continue;
                };
                let Some(laid_path) = &entry.laid_path else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, laid_path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            for scope_key in &new_scopes {
                let Some(scope) = self.mount.scopes.get(scope_key) else {
                    continue;
                };
                if !scope.active {
                    continue;
                }
                let Some(inner) = inner_element_path(&scope.key) else {
                    continue;
                };
                let Some(path) =
                    translate_path_overlay(&scope.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            for input in &inputs {
                let Some(inner) = inner_element_path(&input.record.key) else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &input.laid_path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            for icon in &icons {
                let Some(inner) = inner_element_path(&icon.key) else {
                    continue;
                };
                push_geometry(inner, icon.rect);
            }
            for image in &images {
                let Some(inner) = inner_element_path(&image.key) else {
                    continue;
                };
                push_geometry(inner, image.rect);
            }
            // 内容内 SplitPane 分隔条几何（<SplitPane 元素路径>#divider，与基础树分隔条路径同一编码；内容局部
            // 命中矩形）。
            for split in &splits {
                let Some(inner) = inner_element_path(&split.key) else {
                    continue;
                };
                push_geometry(format!("{inner}#divider"), split.local_divider_hit);
            }
            for (mount, frame) in scroll_mounts.iter().zip(scroll_frames.iter()) {
                let Some(inner) = inner_element_path(&mount.key) else {
                    continue;
                };
                push_geometry(inner, frame.geometry.viewport);
            }
            for (index, text_path) in content_paths.iter().enumerate() {
                let Some(text_key) = self.live_text_keys.get(next_text + index) else {
                    continue;
                };
                let Some(inner) = inner_element_path(text_key) else {
                    continue;
                };
                let Some(laid_path) =
                    translate_path_overlay(text_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            next_text += content_paths.len();
            // 命中映射只含本浮层内容树里活动的 Pressable 目标（状态层叠画/焦点环在 reconcile_layers
            // 之后由 build_overlay_scene 按最新状态层权重构建，避免一帧滞后）。
            let mut hit_targets = HashMap::new();
            for target_key in &new_targets {
                let Some(entry) = self.mount.targets.get(target_key) else {
                    continue;
                };
                if !entry.active || entry.kind != TargetKind::Pressable {
                    continue;
                }
                if let Some(laid_path) = &entry.laid_path {
                    hit_targets.insert(laid_path.clone(), entry.pointer_id.clone());
                }
            }
            // 文本输入在命中映射里同样可命中（指针按下聚焦/定位光标；禁用时返回 disabled）。
            for input in &inputs {
                hit_targets.insert(
                    input.laid_path.clone(),
                    text_input_pointer_id(&input.record.key),
                );
            }
            builds.push(OverlayContentBuild {
                key: key.clone(),
                laid,
                targets: new_targets,
                text_items,
                hit_targets,
                inner_size,
                images,
                icons,
                inputs,
                geometry,
                scroll_frames,
                scroll_bars_local,
                scroll_mounts,
                splits,
            });
            sizes.insert(key, total);
        }
        self.overlay_trigger_focus.extend(nested_triggers);
        Ok(OverlayContentLayout {
            builds,
            sizes,
            nested_anchors,
            icon_semantics,
            virtual_reeval,
        })
    }

    /// 由布局中间结果构建单个浮层内容场景：按当前状态层权重生成状态层叠画、焦点环与命中映射
    /// （在 sync_focus/reconcile_layers 之后调用，内容内目标获得焦点时本帧即可绘制焦点环）。
    #[allow(clippy::too_many_lines)] // 场景由状态层叠画/焦点环/文本输入/滚动条/空几何按固定顺序完整展开。
    fn build_overlay_scene(
        &self,
        build: OverlayContentBuild<M>,
        motion_phase: f64,
    ) -> OverlayContentScene {
        let OverlayContentBuild {
            key,
            laid,
            targets,
            text_items,
            hit_targets,
            inner_size,
            images,
            icons,
            inputs: _inputs,
            geometry,
            scroll_frames: _scroll_frames,
            scroll_bars_local,
            scroll_mounts: _scroll_mounts,
            splits,
        } = build;
        let ctx = LayoutContext::new(&self.theme, inner_size);
        let snapshot = self.theme.snapshot();
        let mut overlays = Vec::new();
        let mut focus_ring = None;
        let ring_scope = self.focused_scope_ring(Some(&key));
        let focused_now = self.focus.focused().cloned();
        for target_key in &targets {
            let Some(entry) = self.mount.targets.get(target_key) else {
                continue;
            };
            if !entry.active || entry.kind != TargetKind::Pressable {
                continue;
            }
            let Some(laid_path) = &entry.laid_path else {
                continue;
            };
            let weights = entry.layer.weights();
            let surface =
                entry
                    .background
                    .map_or(StateSurface::Neutral(tokens::BG_SURFACE), |background| {
                        if background == tokens::ACCENT_DEFAULT {
                            StateSurface::Accent
                        } else if background == tokens::DANGER_DEFAULT {
                            StateSurface::Danger
                        } else {
                            StateSurface::Neutral(background)
                        }
                    });
            let paint = state_layer::paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            let Some(node) = laid_node_at(&laid, laid_path) else {
                continue;
            };
            if entry.background.is_some()
                && (weights.hover > 0.0
                    || weights.pressed > 0.0
                    || weights.selected > 0.0
                    || weights.disabled > 0.0)
            {
                let rect = node.geometry.hit_rect;
                if rect.size.width > 0.0 && rect.size.height > 0.0 {
                    let radius_dp = entry.radius.map_or(0.0, |token| ctx.length_dp(token));
                    overlays.push(StateOverlay {
                        rect,
                        radius_dp,
                        color: paint.background,
                    });
                }
            }
            if let Some(color) = paint.focus_ring {
                if ring_scope.is_some() && focused_now.as_ref() == Some(&entry.focus_id) {
                    continue;
                }
                let radius_dp = entry
                    .focus_radius
                    .or(entry.radius)
                    .map_or(0.0, |token| ctx.length_dp(token));
                focus_ring = Some(FocusRingPaint {
                    rect: node.geometry.border_box,
                    radius_dp,
                    color,
                    width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                    gap_dp: ctx.length_dp(FOCUS_RING_GAP),
                });
            }
        }
        // 内容内 SplitPane 分隔条焦点环（内容局部命中矩形；半径 0 与基础树分隔条同一口径）。
        for split in &splits {
            let Some(entry) = self.mount.targets.get(&split.target_key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
            let weights = entry.layer.weights();
            if weights.focus_visible <= 0.0 {
                continue;
            }
            let paint = state_layer::paint_state(
                weights,
                StateSurface::Neutral(tokens::BG_SURFACE),
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            if let Some(color) = paint.focus_ring {
                focus_ring = Some(FocusRingPaint {
                    rect: split.local_divider_hit,
                    radius_dp: 0.0,
                    color,
                    width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                    gap_dp: ctx.length_dp(FOCUS_RING_GAP),
                });
            }
        }
        // 内容内配置了容器焦点环的 FocusScope（如 Select 的 Listbox）：环画在容器边缘（内容局部坐标，
        // 适配层按表面内边距平移后于窗口级绘制，不被滚动裁剪吞掉）。
        if let Some((scope_key, radius)) = &ring_scope
            && let Some(scope) = self.mount.scopes.get(scope_key)
            && let Some(laid_path) =
                translate_path_overlay(&scope.box_path, &self.mount.adaptives, &key)
            && let Some(node) = laid_node_at(&laid, &laid_path)
        {
            focus_ring = Some(FocusRingPaint {
                rect: node.geometry.border_box,
                radius_dp: ctx.length_dp(*radius),
                color: crate::color::resolve(snapshot, tokens::FOCUS_RING),
                width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                gap_dp: ctx.length_dp(FOCUS_RING_GAP),
            });
        }
        // 内容内文本输入场景项（局部坐标；适配层按浮层内矩形平移后排版文本/叠画光标选区）。
        let mut text_inputs = Vec::new();
        for place in &self.mount.text_input_places {
            if place.tree.as_ref() != Some(&key) {
                continue;
            }
            let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
                continue;
            };
            let scroll_y = self.text_input_scroll_y(place.owner);
            text_inputs.push(TextInputPlacement {
                // 内容原点减去内部纵向滚动偏移：文本/占位/光标/选区都随滚动上移，裁剪仍为可见内容盒。
                origin: Point::new(place.origin.x, place.origin.y - scroll_y),
                content_width: place.content_width,
                clip: place.clip,
                role: slot.text_role,
                tone: slot.tone,
                multiline: slot.state.is_multiline(),
                placeholder: slot.placeholder.clone(),
                display: slot.state.display(),
                committed_empty: slot.state.text().is_empty(),
                focused: self.mount.text_inputs.is_focused(place.owner) && !place.disabled,
                disabled: place.disabled,
            });
        }
        OverlayContentScene {
            motion_items: collect_motion_items(&laid, motion_phase, &self.theme),
            laid,
            overlays,
            focus_ring,
            text_items,
            hit_targets,
            icons,
            image_keys: images.into_iter().map(|image| image.key).collect(),
            text_inputs,
            geometry,
            scroll_bars: content_scroll_bars(
                &self.theme,
                self.overlays.host().info(&key),
                &scroll_bars_local,
            ),
            inner_size,
        }
    }

    /// 同步焦点模型（作用域注册/打开/关闭、目标注册/移除）与语义记录。
    #[allow(clippy::too_many_lines)] // 关闭/移除/注册/打开作用域与目标按固定顺序展开，显式顺序是正确性的一部分。
    fn sync_focus(
        &mut self,
        seen_targets: &[String],
        seen_scopes: &[String],
        laid: &LaidOutBox,
        splits: &[SplitRuntime],
    ) {
        // 关闭不再活动的 trap 作用域（归还打开者；随后移除）。
        let closing: Vec<String> = self
            .mount
            .scopes
            .iter()
            .filter(|(_, scope)| !scope.active && scope.trap_open)
            .map(|(key, _)| key.clone())
            .collect();
        for key in closing {
            if let Some(scope) = self.mount.scopes.get_mut(&key) {
                let _ = self.focus.close_scope(&scope.id);
                scope.trap_open = false;
            }
        }
        // trap 配置在重建中变为 false 时同样关闭原模态作用域。
        let untrap: Vec<String> = self
            .mount
            .scopes
            .iter()
            .filter(|(_, scope)| scope.active && scope.trap_open && !scope.trap)
            .map(|(key, _)| key.clone())
            .collect();
        for key in untrap {
            if let Some(scope) = self.mount.scopes.get_mut(&key) {
                let _ = self.focus.close_scope(&scope.id);
                scope.trap_open = false;
            }
        }
        // 移除本帧不再活动的目标（卸载：清状态层、指针失效、焦点回退）。
        let stale: Vec<String> = self
            .mount
            .targets
            .iter()
            .filter(|(_, entry)| !entry.active)
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            if let Some(mut entry) = self.mount.targets.remove(&key) {
                let _ = self.focus.remove_target(&entry.focus_id);
                let _ = self.pointer.invalidate_target(&entry.pointer_id);
                let _ = entry.layer.apply(InteractionEvent::Unmount);
                if self
                    .mount
                    .split_drag
                    .as_ref()
                    .is_some_and(|drag| drag.pointer_id == entry.pointer_id)
                {
                    self.mount.split_drag = None;
                }
                if let Some(split_key) = &entry.split_key
                    && self
                        .mount
                        .last_divider_press
                        .as_ref()
                        .is_some_and(|(key, _, _)| key == split_key)
                {
                    self.mount.last_divider_press = None;
                }
            }
        }
        self.mount.scopes.retain(|_, scope| scope.active);
        // 注册/更新作用域：非 trap 与已打开的 trap 先登记，新 trap 在目标注册后打开。
        for key in seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            if !scope.active {
                continue;
            }
            if scope.trap && !scope.trap_open {
                continue;
            }
            let id = scope.id.clone();
            let existing = self.focus.scope(&id).cloned();
            let mut model = crate::focus::FocusScope::new(id).trap(scope.trap);
            if let Some(roving) = scope.roving {
                model = model.roving(roving);
            }
            if let Some(parent) = &scope.parent {
                model = model.parent(parent.clone());
            }
            if let Some(existing) = existing {
                if let Some(opener) = existing.opener_id() {
                    model = model.opener(opener.clone());
                }
                if let Some(initial) = existing.initial_id() {
                    model = model.initial(initial.clone());
                }
            }
            self.focus.register_scope(model);
        }
        // 注册/更新焦点目标（逻辑顺序 = lowering 的 seen_targets 过滤活动目标）。
        // 每帧按 lowering（逻辑阅读）顺序重排焦点模型里的目标：虚拟列表回收重建或条件分支让目标卸载后
        // 重新挂载时，注册表会把它追加到末尾；不重排会让 Tab 顺序随回收漂移（如列表行跑到工具栏按钮之后）。
        let mut logical_order: Vec<crate::focus::FocusId> = Vec::new();
        for key in seen_targets {
            let Some(entry) = self.mount.targets.get(key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
            // 虚拟列表项：活动项/选中项所在行的根 `Pressable` 标为 selected，让 roving 组的 Tab 落点优先停在
            // 选中/活动行（行根目标键 = 列表身份路径 + `/@id`；行内更深的目标不改 selected）。
            let mut selected = entry.parent.selected;
            if let Some((origin, id)) = virtual_item_at_key(&self.mount.virtual_lists, key)
                && key == &format!("{origin}/@{id}")
                && self
                    .mount
                    .virtual_lists
                    .get(&origin)
                    .is_some_and(|kernel| kernel.is_active_or_selected_id(id))
            {
                selected = true;
            }
            let mut target = FocusTarget::new(entry.focus_id.clone())
                .role(entry.role)
                .label(entry.name.clone())
                .enabled(!entry.parent.disabled)
                .focusable(entry.focusable)
                .tab_stop(entry.focusable)
                .selected(selected);
            if let Some(parent) = &entry.parent_focus {
                target = target.parent(parent.clone());
            }
            if let Some(scope) = &entry.scope {
                target = target.scope(scope.clone());
            }
            logical_order.push(entry.focus_id.clone());
            let _ = self.focus.register_target(target);
        }
        // 注册/更新文本输入的焦点目标（按 lowering 顺序注册在 Pressable 之后，作为 Tab 停靠点；禁用不可聚焦）。
        let active_input_ids: Vec<FocusId> = self
            .mount
            .text_input_places
            .iter()
            .map(|place| place.focus_id.clone())
            .collect();
        let stale_inputs: Vec<FocusId> = self
            .mount
            .text_input_focus_ids
            .iter()
            .filter(|id| !active_input_ids.contains(id))
            .cloned()
            .collect();
        for id in stale_inputs {
            let _ = self.focus.remove_target(&id);
        }
        for place in &self.mount.text_input_places {
            let enabled = !place.disabled;
            logical_order.push(place.focus_id.clone());
            let mut target = FocusTarget::new(place.focus_id.clone())
                .role(FocusRole::TextInput)
                .enabled(enabled)
                .focusable(enabled)
                .tab_stop(enabled);
            if let Some(parent) = &place.parent_focus {
                target = target.parent(parent.clone());
            }
            if let Some(scope) = &place.scope {
                target = target.scope(scope.clone());
            }
            let _ = self.focus.register_target(target);
        }
        self.mount.text_input_focus_ids = active_input_ids;
        // 打开新挂载的 trap 作用域（模态）：记录打开者，初始焦点由 open_scope 的首个合法成员决定。
        for key in seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            if !scope.active || !scope.trap || scope.trap_open {
                continue;
            }
            let id = scope.id.clone();
            let existing = self.focus.scope(&id).cloned();
            let opener = self
                .focus
                .focused()
                .filter(|focused| {
                    self.focus
                        .target(focused)
                        .and_then(|target| target.scope_id())
                        != Some(&id)
                })
                .cloned();
            let mut model = crate::focus::FocusScope::new(id).trap(true);
            if let Some(roving) = scope.roving {
                model = model.roving(roving);
            }
            if let Some(parent) = &scope.parent {
                model = model.parent(parent.clone());
            }
            if let Some(existing) = &existing
                && let Some(initial) = existing.initial_id()
            {
                model = model.initial(initial.clone());
            }
            if let Some(opener) = opener {
                model = model.opener(opener);
            }
            let _ = self.focus.open_scope(model);
            if let Some(scope) = self.mount.scopes.get_mut(key) {
                scope.trap_open = true;
            }
        }
        // 滚动区域焦点目标（稳定 id `scroll:<handle>`，可滚动上下文：方向键/Home/End/PageUp/PageDown 由
        // `KeyDispatcher` 交为 `KeyCommand::Scroll`）：按布局帧预序注册（Tab 顺序 = 外层在前、内层在后），
        // 回收已卸载的滚动目标（移除当前焦点目标时焦点按回退规则转移）。浮层内容内的滚动目标带所在
        // 浮层/组作用域与可聚焦祖先：模态陷阱的 Tab 循环因此包含它，非模态浮层内随浮层作用域规则离开。
        let mut scroll_ids: Vec<FocusId> = Vec::with_capacity(self.scroll_frames.len());
        for index in 0..self.scroll_frames.len() {
            let handle = self.scroll_frames[index].state.handle_id();
            let id = scroll_focus_id(handle);
            let mut target = FocusTarget::new(id.clone())
                .label("滚动区域")
                .scrollable(true);
            if let Some(mount) = self
                .scroll_mounts
                .iter()
                .find(|mount| mount.state.handle_id() == handle)
                && mount.tree.is_some()
            {
                if let Some(scope) = &mount.scope {
                    target = target.scope(scope.clone());
                }
                if let Some(parent) = &mount.parent_focus {
                    target = target.parent(parent.clone());
                }
            }
            logical_order.push(id.clone());
            let _ = self.focus.register_target(target);
            scroll_ids.push(id);
        }
        let stale_scroll: Vec<FocusId> = self
            .scroll_targets
            .iter()
            .filter(|id| !scroll_ids.contains(id))
            .cloned()
            .collect();
        for id in stale_scroll {
            let _ = self.focus.remove_target(&id);
        }
        self.scroll_targets = scroll_ids;
        self.focus.reorder_targets(&logical_order);
        self.rebuild_semantic_records(laid, splits);
    }

    /// 通用焦点最小必要滚入（`ScrollRuntime::reveal_rect` 协议）：焦点目标变化时，若它是某个滚动区域内容里的
    /// 交互目标（`Pressable` 等内容目标），沿包含它的滚动链（最内层在前）把目标当前 `border_box` 滚入可见；
    /// 已完全可见不滚、不居中。返回是否改变了任何滚动偏移（需要再跑一轮布局收敛）。
    ///
    /// 覆盖键盘/roving 焦点目标（`Pressable`/`FocusScope` roving、Tabs、ListRow、VirtualList 行、SplitPane 分隔条）。
    /// 浮层内容树里的目标按所属内容 laid 树取盒（内容局部矩形 + 宿主表面矩形 + 内边距换算为窗口坐标），滚动链
    /// 只匹配同一 laid 树的滚动帧（按挂载点 `tree` 区分）。文本输入焦点滚入由文本输入接线自行处理（焦点目标
    /// 不在 `mount.targets` 里时这里跳过）。只在焦点目标变化的那一帧触发一次。
    #[allow(clippy::too_many_lines)]
    fn reveal_focused_target(
        &mut self,
        laid: &LaidOutBox,
        now: Duration,
        overlay_builds: &[OverlayContentBuild<M>],
    ) -> bool {
        let focused = self.focus.focused().cloned();
        if focused == self.last_focus_reveal {
            return false;
        }
        self.last_focus_reveal.clone_from(&focused);
        let Some(focused) = focused else {
            return false;
        };
        let Some(entry) = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.focus_id == focused)
        else {
            return false;
        };
        let Some(laid_path) = entry.laid_path.as_deref() else {
            return false;
        };
        let target_box_path = entry.box_path.clone();
        let tree = entry.tree.clone();
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        // 目标矩形（窗口坐标）：基础树直接取 laid 盒；浮层内容树取内容 laid 局部盒 + 宿主表面矩形 + 内边距
        // （宿主须已定位且处于 Opening/Open——Closing 不再交互、不滚入）。
        let rect = match &tree {
            None => {
                let Some(node) = laid_node_at(laid, laid_path) else {
                    return false;
                };
                node.geometry.border_box
            }
            Some(key) => {
                let Some(host_rect) = self.overlays.host().info(key).and_then(|info| {
                    matches!(info.state, OverlayState::Opening | OverlayState::Open)
                        .then_some(info.position.rect)
                }) else {
                    return false;
                };
                let Some(build) = overlay_builds.iter().find(|build| &build.key == key) else {
                    return false;
                };
                let Some(node) = laid_node_at(&build.laid, laid_path) else {
                    return false;
                };
                let local = node.geometry.border_box;
                Rect::new(
                    host_rect.origin.x + padding + local.origin.x,
                    host_rect.origin.y + padding + local.origin.y,
                    local.size.width,
                    local.size.height,
                )
            }
        };
        if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
            return false;
        }
        // 包含目标的滚动区域：按共享句柄把滚动帧对回挂载点（拿到占位盒 box_path），占位盒路径是目标路径前缀的
        // 才是包含它的滚动区域；同时按挂载点所属 laid 树过滤（浮层内容帧与基础树帧路径空间独立）；
        // 链按最内层在前（box_path 更长优先）。
        let mut chain: Vec<(usize, usize)> = self
            .scroll_frames
            .iter()
            .enumerate()
            .filter_map(|(index, frame)| {
                let handle = frame.state.handle_id();
                let mount = self
                    .scroll_mounts
                    .iter()
                    .find(|mount| mount.state.handle_id() == handle)?;
                if mount.tree != tree {
                    return None;
                }
                target_box_path
                    .starts_with(&mount.box_path)
                    .then_some((index, mount.box_path.len()))
            })
            .collect();
        chain.sort_by_key(|(_, depth)| std::cmp::Reverse(*depth));
        let chain: Vec<usize> = chain.into_iter().map(|(index, _)| index).collect();
        if chain.is_empty() {
            return false;
        }
        if self
            .scroll
            .reveal_rect(&self.scroll_frames, &chain, rect, now)
        {
            self.semantics_dirty = true;
            return true;
        }
        false
    }

    /// 虚拟列表：布局后待落焦点与「焦点 → 活动项」同步。返回是否改变了焦点。
    ///
    /// 1) 键盘移动活动项后内核置了待落焦点：按活动项的稳定 id 找到行根 `Pressable` 目标（键 = 列表身份
    ///    路径 + `/@id`）并聚焦它（`Keyboard` 原因，焦点可见）；活动项始终是实现集合的固定项，所以目标
    ///    本帧必在（行本身可聚焦时）。找不到行根目标（活动行是纯静态项）时清除请求、不移动焦点。
    /// 2) 指针点击行/行内子元素或 Tab 让 roving 落到某行后：把活动项同步到焦点所在项的逻辑索引。
    fn sync_virtual_focus(&mut self) -> bool {
        let mut changed = false;
        let mut unresolved: Vec<String> = Vec::new();
        let origins: Vec<String> = self.mount.virtual_lists.keys().cloned().collect();
        for origin in &origins {
            let Some(kernel) = self.mount.virtual_lists.get_mut(origin) else {
                continue;
            };
            let Some(id) = kernel.take_pending_focus() else {
                continue;
            };
            let item_origin = format!("{origin}/@{id}");
            let focus_id = self
                .mount
                .targets
                .iter()
                .find(|(key, entry)| {
                    entry.active
                        && (key.as_str() == item_origin.as_str()
                            || key.starts_with(&format!("{item_origin}/")))
                })
                .map(|(_, entry)| entry.focus_id.clone());
            if let Some(focus_id) = focus_id {
                if self
                    .focus
                    .focus(&focus_id, FocusCause::Keyboard)
                    .ok()
                    .flatten()
                    .is_some()
                {
                    changed = true;
                } else {
                    // 目标被禁用/不可聚焦（焦点没动）：不清退活动项，只跳过本帧「焦点 → 活动项」回写。
                    unresolved.push(origin.clone());
                }
            } else {
                unresolved.push(origin.clone());
            }
        }
        if self.sync_virtual_active_from_focus_excluding(&unresolved) {
            changed = true;
        }
        changed
    }

    /// 焦点 → 活动项：焦点目标若属于某个虚拟列表实现项（行根 `Pressable` 或行内可交互子元素），把该列表活动项
    /// 同步到焦点所在项的逻辑索引（按稳定 id 映射）；返回是否改变。`exclude` 里的列表跳过（待落焦点未解析
    /// 到目标时不用旧焦点回退活动项）。
    fn sync_virtual_active_from_focus_excluding(&mut self, exclude: &[String]) -> bool {
        let Some(focused) = self.focus.focused().cloned() else {
            return false;
        };
        let Some((origin, id)) = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.focus_id == focused)
            .and_then(|entry| virtual_item_at_key(&self.mount.virtual_lists, &entry.key))
        else {
            return false;
        };
        if exclude.iter().any(|skipped| skipped == &origin) {
            return false;
        }
        self.mount
            .virtual_lists
            .get_mut(&origin)
            .is_some_and(|kernel| kernel.set_active_from_id(id))
    }

    /// 焦点 → 活动项（全部列表）。
    fn sync_virtual_active_from_focus(&mut self) -> bool {
        self.sync_virtual_active_from_focus_excluding(&[])
    }

    /// 指针悬停把活动项设为悬停项（只对 `Role::ListBox` roving 作用域内的启用成员）：焦点移到悬停项
    /// （`Keyboard` 来源，指针移出后焦点/活动项保留，不重置）；禁用项、列表留白与滚动条不改变活动项。
    fn sync_listbox_hover_active(&mut self) -> bool {
        let Some(hovered) = self.pointer.hovered().cloned() else {
            return false;
        };
        let Some(entry) = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.pointer_id == hovered)
        else {
            return false;
        };
        if !entry.focusable || entry.parent.disabled || entry.parent.loading {
            return false;
        }
        let in_listbox = entry.scope.as_ref().is_some_and(|scope_id| {
            self.mount
                .scopes
                .values()
                .any(|scope| &scope.id == scope_id && scope.role == Some(Role::ListBox))
        });
        if !in_listbox {
            return false;
        }
        let focus_id = entry.focus_id.clone();
        if self.focus.focused() == Some(&focus_id) {
            return false;
        }
        self.focus
            .focus(&focus_id, FocusCause::Keyboard)
            .ok()
            .flatten()
            .is_some()
    }

    /// 虚拟列表键盘：焦点在某个实现项内时按方向键/Home/End/PageUp/PageDown 移动活动项（默认 clamp 首尾、
    /// Page 按可见行数、跳过当前实现窗口内禁用的行根目标；`Role::ListBox` 作用域内：PageUp/PageDown 不绑定
    /// 活动项移动、按 roving 配置环绕、带惰性标签来源时跨全量逻辑项跳过禁用项）、最小滚入视野并请求下一帧
    /// 把焦点落到新活动行；返回 `Some(是否改变)`（`None` 表示焦点不在任何虚拟列表项内、不拦截）。只改活动项，不发消息。
    #[allow(clippy::too_many_lines)] // 方向键/Home/End/Page 与 Listbox 环绕/跨全量跳过禁用项的分支完整展开便于对照契约。
    fn handle_virtual_list_key(&mut self, key: Key) -> Option<bool> {
        let focused = self.focus.focused().cloned()?;
        let (origin, is_listbox, wrap) = {
            let entry = self
                .mount
                .targets
                .values()
                .find(|entry| entry.active && entry.focus_id == focused)?;
            let (origin, _id) = virtual_item_at_key(&self.mount.virtual_lists, &entry.key)?;
            let scope = entry.scope.as_ref().and_then(|scope_id| {
                self.mount
                    .scopes
                    .values()
                    .find(|scope| &scope.id == scope_id)
            });
            (
                origin,
                scope.is_some_and(|scope| scope.role == Some(Role::ListBox)),
                scope.is_some_and(|scope| scope.roving.is_some_and(|roving| roving.wraps())),
            )
        };
        // Listbox 契约：PageUp/PageDown 在 v0 不绑定为活动项移动键（翻页由滚轮/滚动条/程序化滚动承担）。
        if is_listbox && matches!(key, Key::PageUp | Key::PageDown) {
            return None;
        }
        let (count, active, rows) = {
            let kernel = self.mount.virtual_lists.get(&origin)?;
            (
                kernel.item_count(),
                kernel.active_index(),
                kernel.visible_rows(),
            )
        };
        if count == 0 {
            return Some(false);
        }
        let last = count - 1;
        // 焦点所在项就是活动项（指针/Tab 已同步）；活动项缺失时从首项开始。
        let current = active.map_or(0, |index| index.min(last));
        // 可进入活动项的判定：带标签来源的列表按标签（None = 禁用/不参与）跨全量逻辑项跳过；否则沿用
        // 当前实现窗口内禁用行根目标的检查（未实现的行按启用处理）。
        let selectable = |core: &Self, index: usize| -> bool {
            let Some(kernel) = core.mount.virtual_lists.get(&origin) else {
                return false;
            };
            if kernel.has_labels() {
                return kernel.label_at(index).is_some();
            }
            let Some(id) = kernel.id_for_index(index) else {
                return true;
            };
            let item_origin = format!("{origin}/@{id}");
            !core
                .mount
                .targets
                .get(&item_origin)
                .is_some_and(|entry| entry.active && entry.parent.disabled)
        };
        let step_once = |position: usize, forward: bool| -> Option<usize> {
            if forward {
                if position + 1 < count {
                    Some(position + 1)
                } else if wrap {
                    Some(0)
                } else {
                    None
                }
            } else if position > 0 {
                Some(position - 1)
            } else if wrap {
                Some(last)
            } else {
                None
            }
        };
        let mut chosen = None;
        match key {
            Key::Home => {
                chosen = (0..count).find(|index| selectable(self, *index));
            }
            Key::End => {
                chosen = (0..count).rev().find(|index| selectable(self, *index));
            }
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                let forward = matches!(key, Key::ArrowDown | Key::PageDown);
                let magnitude = match key {
                    Key::PageUp | Key::PageDown => rows.max(1),
                    _ => 1,
                };
                let mut candidate = current;
                for _ in 0..count {
                    for _ in 0..magnitude {
                        match step_once(candidate, forward) {
                            Some(next) => candidate = next,
                            // 非环绕到边界：停在该端（与旧 clamp 语义一致，Page 也会落到首/尾项）。
                            None => break,
                        }
                    }
                    if selectable(self, candidate) {
                        chosen = Some(candidate);
                        break;
                    }
                }
            }
            _ => return None,
        }
        let Some(target) = chosen else {
            return Some(false);
        };
        if target == current {
            return Some(false);
        }
        let Some(kernel) = self.mount.virtual_lists.get_mut(&origin) else {
            return Some(false);
        };
        if !kernel.set_active_index(target) {
            return Some(false);
        }
        kernel.reveal_active();
        kernel.request_focus();
        Some(true)
    }

    /// 虚拟列表 typeahead：焦点在带惰性标签来源的列表项内时，字符进入共享缓冲（1 秒窗口、忽略大小写前缀、
    /// 同字符循环、禁用/无标签项跳过、环绕），只移动活动项并最小滚入、请求下一帧落焦点；返回
    /// `Some(是否改变)`（`None` 表示当前焦点不在带标签来源的虚拟列表项内，不拦截）。
    fn handle_virtual_list_typeahead(&mut self, ch: char, now: Duration) -> Option<bool> {
        let focused = self.focus.focused().cloned()?;
        let origin = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.focus_id == focused)
            .and_then(|entry| virtual_item_at_key(&self.mount.virtual_lists, &entry.key))
            .map(|(origin, _id)| origin)?;
        let current_index = {
            let kernel = self.mount.virtual_lists.get(&origin)?;
            if !kernel.has_labels() {
                return None;
            }
            kernel.active_index()
        };
        self.virtual_typeahead.push(ch, now, TYPEAHEAD_WINDOW);
        let buffer = self.virtual_typeahead.text().to_owned();
        let next = self
            .mount
            .virtual_lists
            .get(&origin)
            .and_then(|kernel| kernel.typeahead_match(&buffer, current_index));
        let mut changed = false;
        if let Some(target) = next
            && Some(target) != current_index
            && let Some(kernel) = self.mount.virtual_lists.get_mut(&origin)
            && kernel.set_active_index(target)
        {
            kernel.reveal_active();
            kernel.request_focus();
            changed = true;
        }
        Some(changed)
    }

    /// 应用组合框关闭态 Up/Down 的待展开步进：浮层已打开（宿主 Opening/Open）且焦点已进入内容后，在
    /// 该浮层内容的虚拟列表里按方向步进一个可进入项（跳过禁用项、按作用域 roving 的环绕配置），
    /// 最小滚入并请求落焦点；随后清掉待展开记录。浮层尚未打开时保留到下一帧。
    #[allow(clippy::too_many_lines)] // 触发者匹配/浮层状态/内核活动项步进按顺序完整展开便于审查。
    fn apply_pending_expand(&mut self) {
        let Some((trigger, step)) = self.pending_expand.clone() else {
            return;
        };
        let Some(current) = self.current.as_ref() else {
            return;
        };
        let keys = overlay_content_keys(current);
        let mut chosen: Option<(OverlayKey, String)> = None;
        for key in keys {
            if self.overlay_trigger_focus.get(&key) != Some(&trigger) {
                continue;
            }
            if !matches!(
                self.overlays.host().state(&key),
                OverlayState::Opening | OverlayState::Open
            ) {
                continue;
            }
            let prefix = format!("overlay:{}", key.as_str());
            let origin = self
                .mount
                .virtual_lists
                .iter()
                .find_map(|(origin, kernel)| {
                    if !origin.starts_with(&prefix) || !kernel.has_labels() {
                        return None;
                    }
                    let id = kernel.active_id()?;
                    let entry = self.mount.targets.get(&format!("{origin}/@{id}"))?;
                    (entry.tree.as_ref() == Some(&key)).then(|| origin.clone())
                });
            if let Some(origin) = origin {
                chosen = Some((key.clone(), origin));
                break;
            }
        }
        let Some((key, origin)) = chosen else {
            return;
        };
        self.pending_expand = None;
        self.virtual_typeahead.clear();
        let wrap = self.mount.scopes.values().any(|scope| {
            scope.active
                && scope.tree.as_ref() == Some(&key)
                && scope.roving.is_some_and(|roving| roving.wraps())
        });
        let forward = step == ExpandStep::Next;
        let target = {
            let Some(kernel) = self.mount.virtual_lists.get(&origin) else {
                return;
            };
            let count = kernel.item_count();
            if count == 0 {
                return;
            }
            let Some(current) = kernel.active_index() else {
                return;
            };
            let mut candidate = current;
            let mut found = None;
            for _ in 0..count {
                if forward {
                    if candidate + 1 < count {
                        candidate += 1;
                    } else if wrap {
                        candidate = 0;
                    } else {
                        break;
                    }
                } else if candidate > 0 {
                    candidate -= 1;
                } else if wrap {
                    candidate = count - 1;
                } else {
                    break;
                }
                if kernel.label_at(candidate).is_some() {
                    found = Some(candidate);
                    break;
                }
            }
            match found {
                Some(target) if target != current => target,
                _ => return,
            }
        };
        if let Some(kernel) = self.mount.virtual_lists.get_mut(&origin)
            && kernel.set_active_index(target)
        {
            kernel.reveal_active();
            kernel.request_focus();
        }
    }

    /// 元素身份路径 → lowered Box 路径（含虚拟列表 `/@id` 段按本帧实现位置还原）。
    fn virtual_box_path(&self, origin: &str) -> Vec<usize> {
        origin_box_path_with_virtual(origin, &self.mount.virtual_positions)
    }

    /// 从当前活动目标/作用域、`Text` 叶与语义附着重新导出语义记录；每条记录带最终布局几何（dp，
    /// 已按有效裁剪与视口裁掉）。供语义树集成与单元测试读回。
    #[allow(clippy::too_many_lines)] // 文本/目标/作用域/附着四类记录按固定顺序展开，几何规则一致便于核对。
    fn rebuild_semantic_records(&mut self, laid: &LaidOutBox, splits: &[SplitRuntime]) {
        let mut records = Vec::new();
        let viewport = self.viewport_dp;
        // 1) Text 静态节点（按 lowering 顺序；空/仅空白文本不建语义节点，不记录）。
        for (index, key) in self.live_text_keys.iter().enumerate() {
            let Some(text) = self.live_texts.get(index) else {
                continue;
            };
            let content = text.content();
            if content.trim().is_empty() {
                continue;
            }
            let role = if text.role() == crate::typography::TextRole::Heading {
                Role::Heading
            } else {
                Role::Text
            };
            // 浮层内容里的文本键带 `overlay:` 前缀、路径相对内容 laid 树：这里不按基础树查几何
            // （避免误配到基础树同路径节点）；其几何由浮层内容场景自行绘制，语义几何待语义接点扩展。
            let overlay_text = key.starts_with("overlay:");
            let box_path = if overlay_text {
                Vec::new()
            } else {
                self.virtual_box_path(key)
            };
            let laid_path = if overlay_text {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = laid_path
                .as_deref()
                .and_then(|path| laid_node_at(laid, path))
                .and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.content_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                });
            records.push(SemanticRecord {
                key: key.clone(),
                kind: SemanticRecordKind::Text {
                    role,
                    name: content.to_owned(),
                },
                attrs: self.mount.semantics.get(key).cloned().unwrap_or_default(),
                box_path,
                laid_path,
                rect,
            });
        }
        // 2) 交互目标：Pressable 语义节点与分隔条。
        for key in &self.mount.seen_targets {
            let Some(entry) = self.mount.targets.get(key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
            let kind = match entry.kind {
                TargetKind::Pressable => match &entry.semantics {
                    Some(semantics) => SemanticRecordKind::Pressable(semantics.clone()),
                    None => continue,
                },
                TargetKind::SplitDivider => SemanticRecordKind::Divider(entry.name.clone()),
            };
            // 浮层内容目标：laid_path 相对内容 laid 树，不能拿基础 laid 树查矩形（会误配同路径节点）。
            let overlay_target = entry.tree.is_some();
            let rect = match entry.kind {
                TargetKind::Pressable | TargetKind::SplitDivider if overlay_target => None,
                TargetKind::Pressable => entry
                    .laid_path
                    .as_deref()
                    .and_then(|path| laid_node_at(laid, path))
                    .and_then(|node| {
                        semantic_visible_rect(
                            node.geometry.border_box,
                            node.geometry.effective_clip,
                            viewport,
                        )
                    }),
                // 基础树分隔条：按基础 laid 树记录的命中矩形合成可见语义矩形。
                TargetKind::SplitDivider => splits
                    .iter()
                    .find(|split| split.target_key == *key)
                    .and_then(|split| semantic_visible_rect(split.divider_hit, None, viewport)),
            };
            records.push(SemanticRecord {
                key: entry.key.clone(),
                kind,
                attrs: entry.attrs.clone(),
                box_path: entry.box_path.clone(),
                laid_path: entry.laid_path.clone(),
                rect,
            });
        }
        // 3) 焦点作用域组节点。
        for key in &self.mount.seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            if !scope.active {
                continue;
            }
            let box_path = scope.box_path.clone();
            // 浮层内容作用域同理：路径相对内容 laid 树，不按基础树翻译。
            let laid_path = if scope.tree.is_some() {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = laid_path
                .as_deref()
                .and_then(|path| laid_node_at(laid, path))
                .and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.border_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                });
            records.push(SemanticRecord {
                key: scope.key.clone(),
                kind: SemanticRecordKind::Scope(scope.semantics.clone()),
                attrs: scope.attrs.clone(),
                box_path,
                laid_path,
                rect,
            });
        }
        // 3.5) 布局内 Image 叶：alt/装饰性与最终布局几何（border box 按有效裁剪与视口裁掉）。
        for item in &self.image_items {
            // 浮层内容里的图像叶：键带 overlay 前缀、border box 是窗口坐标（按宿主位置换算）；
            // 不按基础树 origin 映射几何（语义树侧按 overlay 前缀与键约定映射），这里只保留记录。
            let overlay_image = item.key.starts_with("overlay:");
            let box_path = if overlay_image {
                Vec::new()
            } else {
                self.virtual_box_path(&item.key)
            };
            let laid_path = if overlay_image {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = if overlay_image {
                None
            } else {
                semantic_visible_rect(item.border_box, item.clip, viewport)
            };
            records.push(SemanticRecord {
                key: item.key.clone(),
                kind: SemanticRecordKind::Image {
                    name: item.node.alt.clone().filter(|alt| !alt.trim().is_empty()),
                    decorative: item.node.decorative,
                },
                attrs: self
                    .mount
                    .semantics
                    .get(&item.key)
                    .cloned()
                    .unwrap_or_default(),
                box_path,
                laid_path,
                rect,
            });
        }

        // 文本输入：role/value/选区/只读/禁用/无效/SetValue 可用性写入语义记录（供语义树/UIA 消费）。
        for place in &self.mount.text_input_places {
            let Some(semantics) = self.mount.text_inputs.semantics(place.owner) else {
                continue;
            };
            let attrs = self
                .mount
                .semantics
                .get(&place.key)
                .cloned()
                .or_else(|| {
                    self.mount
                        .text_inputs
                        .slot(place.owner)
                        .map(|slot| slot.semantic_attrs.clone())
                })
                .unwrap_or_default();
            // 浮层内容里的文本输入：laid_path 相对内容 laid 树，不能拿基础 laid 树查矩形；
            // 保留带 overlay 前缀的记录与相对路径，几何（窗口坐标）由语义树侧按 overlay 前缀映射。
            let rect = if place.tree.is_some() {
                None
            } else {
                laid_node_at(laid, &place.laid_path).and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.border_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                })
            };
            records.push(SemanticRecord {
                key: place.key.clone(),
                kind: SemanticRecordKind::TextInput(semantics),
                attrs,
                box_path: place.box_path.clone(),
                laid_path: Some(place.laid_path.clone()),
                rect,
            });
        }
        // 4) 只带语义附着的元素（无交互角色）：几何取 lowered Box 路径的最终布局。
        for (key, attrs) in &self.mount.semantics {
            // 低层图标：语义由独立的 `icon_semantic_records` 承载（信息性 → Image + 名称；装饰性不进语义），
            // 这里不再另生成 `Attrs` 记录，避免同一身份在语义输入里出现两条。
            if self.mount.icons.iter().any(|icon| &icon.key == key) {
                continue;
            }
            if records.iter().any(|record| &record.key == key) {
                continue;
            }
            let box_path = self
                .mount
                .semantic_paths
                .get(key)
                .cloned()
                .unwrap_or_default();
            // 浮层内容里的语义附着键带 `overlay:` 前缀、路径相对内容 laid 树：不按基础树翻译几何。
            let laid_path = if key.starts_with("overlay:") {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = laid_path
                .as_deref()
                .and_then(|path| laid_node_at(laid, path))
                .and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.border_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                });
            records.push(SemanticRecord {
                key: key.clone(),
                kind: SemanticRecordKind::Attrs,
                attrs: attrs.clone(),
                box_path,
                laid_path,
                rect,
            });
        }
        self.mount.semantic_records = records;
    }

    /// 布局后解析低层图标：laid 路径 → 最终 border box/有效裁剪/tone 颜色（`TextTone → color.text.*`）。
    /// 信息性图标（非装饰性且有可访问名称）同时生成独立 `IconSemanticRecord`（Role::Image）；装饰性图标
    /// 不产生语义记录。图标路径经 Adaptive 选中方案翻译；未选中方案里的图标自然跳过。
    fn resolve_icons(&self, laid: &LaidOutBox) -> (Vec<IconPaintItem>, Vec<IconSemanticRecord>) {
        let snapshot = self.theme.snapshot();
        let mut items = Vec::with_capacity(self.mount.icons.len());
        let mut semantics = Vec::new();
        for record in &self.mount.icons {
            // 浮层内容树里的图标：盒路径相对内容 laid 树，不能按基础树翻译/绘制（否则可能误配到基础树
            // 同路径节点）。内容内 IconGlyph 的矢量绘制与信息性语义记录待接点扩展。
            if record.key.starts_with("overlay:") {
                continue;
            }
            let Some(laid_path) = translate_path(&record.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(laid, &laid_path) else {
                continue;
            };
            let rect = node.geometry.border_box;
            if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
                continue;
            }
            let color = crate::color::resolve(snapshot, record.tone.color_token());
            items.push(IconPaintItem {
                key: record.key.clone(),
                icon: record.icon,
                rect,
                color,
                clip: node.geometry.effective_clip,
            });
            if !record.decorative
                && let Some(name) = &record.name
            {
                semantics.push(IconSemanticRecord {
                    key: record.key.clone(),
                    role: Role::Image,
                    name: name.clone(),
                    attrs: record.attrs.clone(),
                    box_path: record.box_path.clone(),
                    laid_path: Some(laid_path),
                    rect,
                });
            }
        }
        (items, semantics)
    }

    /// 构建一帧的挂载结果：命中映射、状态层叠画、窗口级焦点环、图标项与文本项。
    #[allow(clippy::too_many_lines, clippy::too_many_arguments)] // 场景由命中映射、叠画、焦点环、图标与文本项多段组成，顺序完整展开便于审查绘制层；输入（laid/文本路径/视口/分隔条/图标/浮层内容场景与尺寸/嵌套锚点）都来自布局帧局部。
    fn build_scene(
        &self,
        laid: LaidOutBox,
        content_paths: &[Vec<usize>],
        text_wrap_slots: &[TextWrapSlot],
        motion_phase: f64,
        viewport_dp: Size,
        splits: Vec<SplitRuntime>,
        icon_items: Vec<IconPaintItem>,
        overlay_contents: BTreeMap<OverlayKey, OverlayContentScene>,
        overlay_content_sizes: BTreeMap<OverlayKey, Size>,
        overlay_nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)>,
    ) -> FrameScene {
        let ctx = LayoutContext::new(&self.theme, viewport_dp);
        let snapshot = self.theme.snapshot();
        let mut hit_targets = HashMap::new();
        let mut overlays = Vec::new();
        let mut focus_ring = None;
        let ring_scope = self.focused_scope_ring(None);
        let focused_now = self.focus.focused().cloned();
        for entry in self.mount.targets.values() {
            if !entry.active || entry.kind != TargetKind::Pressable || entry.tree.is_some() {
                continue;
            }
            let Some(laid_path) = &entry.laid_path else {
                continue;
            };
            hit_targets.insert(laid_path.clone(), entry.pointer_id.clone());
            let weights = entry.layer.weights();
            let surface =
                entry
                    .background
                    .map_or(StateSurface::Neutral(tokens::BG_SURFACE), |background| {
                        if background == tokens::ACCENT_DEFAULT {
                            StateSurface::Accent
                        } else if background == tokens::DANGER_DEFAULT {
                            StateSurface::Danger
                        } else {
                            StateSurface::Neutral(background)
                        }
                    });
            let paint = state_layer::paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            let Some(node) = laid_node_at(&laid, laid_path) else {
                continue;
            };
            if entry.background.is_some()
                && (weights.hover > 0.0
                    || weights.pressed > 0.0
                    || weights.selected > 0.0
                    || weights.disabled > 0.0)
            {
                let rect = node.geometry.hit_rect;
                if rect.size.width > 0.0 && rect.size.height > 0.0 {
                    let radius_dp = entry.radius.map_or(0.0, |token| ctx.length_dp(token));
                    overlays.push(StateOverlay {
                        rect,
                        radius_dp,
                        color: paint.background,
                    });
                }
            }
            if let Some(color) = paint.focus_ring {
                // 覆盖式容器焦点环（`FocusScope::focus_ring`）生效时，聚焦成员自身不再画环（环在容器边缘）。
                if ring_scope.is_some() && focused_now.as_ref() == Some(&entry.focus_id) {
                    continue;
                }
                let radius_dp = entry
                    .focus_radius
                    .or(entry.radius)
                    .map_or(0.0, |token| ctx.length_dp(token));
                focus_ring = Some(FocusRingPaint {
                    rect: node.geometry.border_box,
                    radius_dp,
                    color,
                    width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                    gap_dp: ctx.length_dp(FOCUS_RING_GAP),
                });
            }
        }
        for entry in self.mount.targets.values() {
            if !entry.active || entry.kind != TargetKind::SplitDivider || entry.tree.is_some() {
                continue;
            }
            let Some(split) = splits.iter().find(|split| split.target_key == entry.key) else {
                continue;
            };
            let weights = entry.layer.weights();
            if weights.focus_visible <= 0.0 {
                continue;
            }
            let paint = state_layer::paint_state(
                weights,
                StateSurface::Neutral(tokens::BG_SURFACE),
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            if let Some(color) = paint.focus_ring {
                focus_ring = Some(FocusRingPaint {
                    rect: split.divider_hit,
                    radius_dp: 0.0,
                    color,
                    width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                    gap_dp: ctx.length_dp(FOCUS_RING_GAP),
                });
            }
        }
        if let Some((scope_key, radius)) = &ring_scope
            && let Some(scope) = self.mount.scopes.get(scope_key)
            && let Some(laid_path) = translate_path(&scope.box_path, &self.mount.adaptives)
            && let Some(node) = laid_node_at(&laid, &laid_path)
        {
            focus_ring = Some(FocusRingPaint {
                rect: node.geometry.border_box,
                radius_dp: ctx.length_dp(*radius),
                color: crate::color::resolve(snapshot, tokens::FOCUS_RING),
                width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                gap_dp: ctx.length_dp(FOCUS_RING_GAP),
            });
        }
        let mut text_items = Vec::new();
        for (index, path) in content_paths.iter().enumerate() {
            let Some(text) = self.live_texts.get(index) else {
                continue;
            };
            let Some(laid_path) = translate_path(path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            let content = node.geometry.content_box;
            // 绘制重排使用测量时的同一换行上界：单行自然宽盒不再把盒宽当上界而多折一行；窄盒折行、
            // 省略号与 max_lines 截断位置与测量一致。未记录时回退到布局内容宽。
            let max_width = match text_wrap_slots.get(index).and_then(TextWrapSlot::recorded) {
                Some(recorded) => recorded.max_width,
                None => Some(content.size.width),
            };
            text_items.push(TextSceneItem {
                text: text.clone(),
                origin: content.origin,
                max_width,
                clip: node.geometry.effective_clip,
            });
        }
        let geometry = self.current.as_ref().map_or_else(Vec::new, |current| {
            collect_geometry_nodes(current, &self.mount, &splits)
        });
        // 文本输入：命中目标（laid 路径 → 指针目标）与场景项（显示文本快照、内容几何、裁剪、焦点/只读/禁用）。
        let mut text_inputs = Vec::new();
        for place in &self.mount.text_input_places {
            // 浮层内容里的文本输入在各自内容场景里（OverlayContentScene::text_inputs）；基础场景只含基础树。
            if place.tree.is_some() {
                continue;
            }
            hit_targets.insert(place.laid_path.clone(), place.pointer_id.clone());
            let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
                continue;
            };
            let scroll_y = self.text_input_scroll_y(place.owner);
            text_inputs.push(TextInputPlacement {
                // 内容原点减去内部纵向滚动偏移：文本/占位/光标/选区都随滚动上移，裁剪仍为可见内容盒。
                origin: Point::new(place.origin.x, place.origin.y - scroll_y),
                content_width: place.content_width,
                clip: place.clip,
                role: slot.text_role,
                tone: slot.tone,
                multiline: slot.state.is_multiline(),
                placeholder: slot.placeholder.clone(),
                display: slot.state.display(),
                committed_empty: slot.state.text().is_empty(),
                focused: self.mount.text_inputs.is_focused(place.owner) && !place.disabled,
                disabled: place.disabled,
            });
        }
        FrameScene {
            motion_items: collect_motion_items(&laid, motion_phase, &self.theme),
            laid,
            overlays,
            focus_ring,
            icon_items,
            text_items,
            geometry,
            text_inputs,
            hit_targets,
            splits,
            scroll_bars: Vec::new(),
            overlay_contents,
            overlay_content_sizes,
            overlay_nested_anchors,
        }
    }

    /// 清理本帧尚未入队的 `on_resize` 消息并投递（每帧每个分隔条至多一条，下一帧开头调用）。
    pub(crate) fn flush_outgoing(&mut self) {
        let messages: Vec<M> = std::mem::take(&mut self.pending_resize)
            .into_values()
            .collect();
        for message in messages {
            self.sender.send(message);
        }
    }

    /// 指针位置的真实命中：先查活动分隔条的 `divider_hit`（命中区优先于窗格内容），再按最终布局
    /// `hit_rect`/裁剪切出命中路径，并沿路径向上找最近的交互目标。禁用/加载中的目标返回
    /// `PointerHit::disabled`（模型按未命中处理，不悬停/按下/激活）。
    #[allow(clippy::too_many_lines)] // 浮层内容命中 + 分隔条 + 基础树命中三段按输入优先级完整展开。
    pub(crate) fn pointer_hit_at(&self, point: Point) -> Option<PointerHit> {
        let scene = self.scene.as_ref()?;
        // 浮层内容命中：按宿主有效顺序自上而下，在浮层内容 laid 树内做与基础树同一 hit_path 判定；命中
        // 浮层内容里的活动 Pressable 目标即返回（先于后台基础树与模态 inert 守卫）。
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        for key in self.overlays.host().effective_order().into_iter().rev() {
            if self.overlays.host().pointer_target(point).as_ref() != Some(&key) {
                continue;
            }
            let Some(content) = scene.overlay_contents.get(&key) else {
                continue;
            };
            let Some(info) = self.overlays.host().info(&key) else {
                continue;
            };
            let inner_origin = Point::new(
                info.position.rect.origin.x + padding,
                info.position.rect.origin.y + padding,
            );
            let local = Point::new(point.x - inner_origin.x, point.y - inner_origin.y);
            // 内容内 SplitPane 分隔条命中优先于窗格内容（divider_hit 已换算为窗口坐标；只命中活动可拖拽项）。
            for split in scene.splits.iter().rev() {
                if split.tree.as_ref() != Some(&key)
                    || !split.draggable
                    || !split.divider_hit.contains(point)
                {
                    continue;
                }
                let Some(entry) = self.mount.targets.get(&split.target_key) else {
                    continue;
                };
                if !entry.active {
                    continue;
                }
                return Some(PointerHit {
                    target: entry.pointer_id.clone(),
                    accepts_pointer: true,
                    focusable: entry.focusable,
                    style: PointerStyle::Clickable,
                    draggable: true,
                    activation: false,
                });
            }
            let Some(path) = hit_path(&content.laid, local) else {
                continue;
            };
            for len in (0..=path.len()).rev() {
                let Some(pointer_id) = content.hit_targets.get(&path[..len]) else {
                    continue;
                };
                // 浮层内容里的文本输入：按下聚焦并定位光标（只读允许选择/复制；禁用按未命中处理）。
                if let Some(place) = self.text_input_place_by_pointer(pointer_id) {
                    let target = pointer_id.clone();
                    if place.disabled {
                        return Some(PointerHit::disabled(target));
                    }
                    return Some(PointerHit {
                        target,
                        accepts_pointer: true,
                        focusable: true,
                        style: PointerStyle::TextInput,
                        draggable: false,
                        activation: false,
                    });
                }
                let Some(entry) = self
                    .mount
                    .targets
                    .values()
                    .find(|entry| entry.active && &entry.pointer_id == pointer_id)
                else {
                    continue;
                };
                if entry.kind != TargetKind::Pressable {
                    continue;
                }
                if entry.parent.disabled || entry.parent.loading {
                    return Some(PointerHit::disabled(entry.pointer_id.clone()));
                }
                return Some(PointerHit {
                    target: entry.pointer_id.clone(),
                    accepts_pointer: true,
                    focusable: entry.focusable && !entry.parent.disabled,
                    style: PointerStyle::Clickable,
                    draggable: false,
                    activation: true,
                });
            }
        }
        // 模态打开时后台 inert（不接受基础树命中）；指针落在可接收输入的浮层（弹层内容/Toast 表面）内
        // 也不穿透到其下的基础目标。
        if self.overlays.host().background_inert()
            || self.overlays.host().pointer_target(point).is_some()
        {
            return None;
        }
        for split in scene.splits.iter().rev() {
            if split.tree.is_some() || !split.draggable || !split.divider_hit.contains(point) {
                continue;
            }
            let Some(entry) = self.mount.targets.get(&split.target_key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
            return Some(PointerHit {
                target: entry.pointer_id.clone(),
                accepts_pointer: true,
                focusable: entry.focusable,
                style: PointerStyle::Clickable,
                draggable: true,
                activation: false,
            });
        }
        let path = hit_path(&scene.laid, point)?;
        for len in (0..=path.len()).rev() {
            let prefix = &path[..len];
            let Some(pointer_id) = scene.hit_targets.get(prefix) else {
                continue;
            };
            // 文本输入：按下聚焦并定位光标（只读允许选择/复制；禁用按未命中处理）。
            if let Some(place) = self.text_input_place_by_pointer(pointer_id) {
                let target = pointer_id.clone();
                if place.disabled {
                    return Some(PointerHit::disabled(target));
                }
                return Some(PointerHit {
                    target,
                    accepts_pointer: true,
                    focusable: true,
                    style: PointerStyle::TextInput,
                    draggable: false,
                    activation: false,
                });
            }
            let Some(entry) = self
                .mount
                .targets
                .values()
                .find(|entry| entry.active && &entry.pointer_id == pointer_id)
            else {
                continue;
            };
            if entry.kind != TargetKind::Pressable {
                continue;
            }
            if entry.parent.disabled || entry.parent.loading {
                return Some(PointerHit::disabled(entry.pointer_id.clone()));
            }
            return Some(PointerHit {
                target: entry.pointer_id.clone(),
                accepts_pointer: true,
                focusable: entry.focusable && !entry.parent.disabled,
                style: PointerStyle::Clickable,
                draggable: false,
                activation: true,
            });
        }
        None
    }

    /// 记录尚未接线的键盘命令（文本输入/滚动/浮层关闭/快捷键：后续批次消费）。
    fn record_deferred_command(&mut self, command: KeyCommand) {
        if self.deferred_commands.len() >= 16 {
            self.deferred_commands.remove(0);
        }
        self.deferred_commands.push(command);
    }

    /// 焦点目标激活：Toast 动作/关闭按钮（追加在窗口焦点顺序末尾的焦点目标）先分派到接线
    /// （activate_toast_action / dismiss_toast，动作消息先于 Removed、关闭按 Dismissed）；其余为
    /// `PressableNode::activate` → 消息入队（disabled/loading 拒绝且不调用闭包）。
    fn activate_focus_target(&mut self, focus_id: &FocusId, now: Duration) -> bool {
        if let Some((id, is_action)) = parse_toast_focus_id(focus_id) {
            let messages = if is_action {
                self.overlays.activate_toast_action(id, now)
            } else {
                self.overlays.dismiss_toast(id, now)
            };
            for message in messages {
                self.sender.send(message);
            }
            return true;
        }
        let Some(key) = self
            .mount
            .targets
            .values()
            .find(|entry| {
                entry.active && entry.kind == TargetKind::Pressable && &entry.focus_id == focus_id
            })
            .map(|entry| entry.key.clone())
        else {
            return false;
        };
        self.activate_target_key(&key)
    }

    /// 指针目标激活（`PointerOutcome::Activate`）。
    fn activate_pointer_target(&mut self, pointer_id: &PointerTargetId) -> bool {
        let Some(key) = self
            .mount
            .targets
            .values()
            .find(|entry| {
                entry.active
                    && entry.kind == TargetKind::Pressable
                    && &entry.pointer_id == pointer_id
            })
            .map(|entry| entry.key.clone())
        else {
            return false;
        };
        self.activate_target_key(&key)
    }

    /// 共用激活入口：键盘激活、roving 选中/确认、指针内部释放与后续语义动作都经这里。
    fn activate_target_key(&mut self, key: &str) -> bool {
        let Some((tree, access)) = self
            .mount
            .targets
            .get(key)
            .filter(|entry| entry.active)
            .map(|entry| (entry.tree.clone(), entry.access.clone()))
        else {
            return false;
        };
        let Some((activation, focus_request, focus_next)) =
            self.with_pressable(tree.as_ref(), &access, |node| {
                (
                    node.activate(),
                    node.focus_text_input().cloned(),
                    node.focus_next(),
                )
            })
        else {
            return false;
        };
        if let Some(entry) = self.mount.targets.get_mut(key) {
            let _ = entry.layer.apply(InteractionEvent::Activate);
        }
        if activation.accepted {
            if let Some(message) = activation.message {
                self.sender.send(message);
            }
            // 标签点击等只移交焦点的激活：按文本输入句柄身份找活动控件并聚焦（on_focus 由下一次布局帧的
            // reconcile 流程发出；不产生 on_change，不改文本）。
            if let Some(state) = focus_request
                && let Some(owner) = self
                    .mount
                    .text_inputs
                    .find_by_state(&state)
                    .map(|slot| slot.owner)
            {
                let focus_id = text_input_focus_id(owner);
                if self
                    .focus
                    .focus(&focus_id, FocusCause::Pointer)
                    .ok()
                    .flatten()
                    .is_some()
                {
                    let _ = self.reconcile_layers();
                }
            }
            // 字段标签点击聚焦非文本控件（Select 触发控件）：把焦点移到同一容器内之后的下一个启用可聚焦目标。
            if focus_next && self.focus_next_in_container(key) {
                let _ = self.reconcile_layers();
            }
            true
        } else {
            false
        }
    }

    /// 把焦点移到同一容器（身份路径的父前缀）内、当前目标之后的下一个启用可聚焦目标（标签点击聚焦控件）；
    /// 不跨容器、不产生消息、不改变业务值。返回是否移动了焦点。
    fn focus_next_in_container(&mut self, key: &str) -> bool {
        let parent = key.rfind('/').map_or("", |position| &key[..position]);
        let Some(entry) = self.mount.targets.get(key) else {
            return false;
        };
        let tree = entry.tree.clone();
        let Some(position) = self
            .mount
            .seen_targets
            .iter()
            .position(|candidate| candidate == key)
        else {
            return false;
        };
        let next = self.mount.seen_targets[position + 1..]
            .iter()
            .find_map(|candidate| {
                if !candidate.starts_with(parent) || !candidate[parent.len()..].starts_with('/') {
                    return None;
                }
                let entry = self.mount.targets.get(candidate)?;
                (entry.active
                    && entry.kind == TargetKind::Pressable
                    && entry.focusable
                    && !entry.parent.disabled
                    && !entry.parent.loading
                    && entry.tree == tree)
                    .then(|| entry.focus_id.clone())
            });
        let Some(focus_id) = next else {
            return false;
        };
        self.focus
            .focus(&focus_id, FocusCause::Pointer)
            .ok()
            .flatten()
            .is_some()
    }

    /// 查找活动分隔条目标对应的运行记录。
    fn split_for_target(&self, target: &PointerTargetId) -> Option<SplitRuntime> {
        let scene = self.scene.as_ref()?;
        scene
            .splits
            .iter()
            .find(|split| {
                self.mount
                    .targets
                    .get(&split.target_key)
                    .is_some_and(|entry| entry.active && &entry.pointer_id == target)
            })
            .cloned()
    }

    /// 分隔条按下（或双击复位）：记录抓取偏移；同一分隔条在双击间隔/距离内再次按下 → `apply_reset`
    /// 并发送一次 `on_reset`。
    fn press_split_divider(
        &mut self,
        target: &PointerTargetId,
        position: Point,
        now: Duration,
    ) -> bool {
        let Some(split) = self.split_for_target(target) else {
            return false;
        };
        let double_click =
            self.mount
                .last_divider_press
                .as_ref()
                .is_some_and(|(key, last, last_position)| {
                    key == &split.key
                        && now.saturating_sub(*last) <= DOUBLE_CLICK_INTERVAL
                        && distance_squared(*last_position, position)
                            <= DOUBLE_CLICK_DISTANCE * DOUBLE_CLICK_DISTANCE
                });
        if double_click {
            self.mount.last_divider_press = None;
            self.mount.split_drag = None;
            let Some(update) = self.with_split_in(split.tree.as_ref(), &split.access, |node| {
                node.apply_reset(&split.geometry)
            }) else {
                return false;
            };
            if let Some(message) = update.reset_message {
                self.sender.send(message);
            }
            return true;
        }
        self.mount.last_divider_press = Some((split.key.clone(), now, position));
        let grab_offset = inline_coord(split.geometry.direction, position)
            - divider_inline_start(split.geometry.direction, split.geometry.divider);
        self.mount.split_drag = Some(SplitDrag {
            split_key: split.key.clone(),
            pointer_id: target.clone(),
            access: split.access.clone(),
            grab_offset,
            tree: split.tree.clone(),
        });
        false
    }

    /// 是否正在拖拽该指针目标。
    fn is_split_drag(&self, target: &PointerTargetId) -> bool {
        self.mount
            .split_drag
            .as_ref()
            .is_some_and(|drag| &drag.pointer_id == target)
    }

    /// 拖拽超过阈值开始：若按下阶段未记录（例如脚本直接拖拽）则按起点补算抓取偏移。
    fn begin_split_drag(&mut self, target: &PointerTargetId, origin: Point) -> bool {
        if self.is_split_drag(target) {
            return true;
        }
        let Some(split) = self.split_for_target(target) else {
            return false;
        };
        let grab_offset = inline_coord(split.geometry.direction, origin)
            - divider_inline_start(split.geometry.direction, split.geometry.divider);
        self.mount.split_drag = Some(SplitDrag {
            split_key: split.key.clone(),
            pointer_id: target.clone(),
            access: split.access.clone(),
            grab_offset,
            tree: split.tree.clone(),
        });
        true
    }

    /// 释放/取消时结束拖拽记录（捕获由 `PointerModel` 释放）。
    fn clear_split_drag(&mut self, target: &PointerTargetId) {
        if self.is_split_drag(target) {
            self.mount.split_drag = None;
        }
    }

    /// 拖拽移动/结束：用最后布局几何调用 `SplitNode::apply_drag`，实际变化时把 `on_resize` 记入
    /// 本帧待入队表（每帧每个分隔条至多一条）。
    fn apply_split_drag(&mut self, target: &PointerTargetId, position: Point) -> bool {
        let Some(drag) = self
            .mount
            .split_drag
            .as_ref()
            .filter(|drag| &drag.pointer_id == target)
            .cloned()
        else {
            return false;
        };
        let Some(split) = self
            .scene
            .as_ref()
            .and_then(|scene| {
                scene
                    .splits
                    .iter()
                    .find(|split| split.key == drag.split_key)
            })
            .cloned()
        else {
            return false;
        };
        let pointer_inline = inline_coord(split.geometry.direction, position);
        let Some(update) = self.with_split_in(drag.tree.as_ref(), &drag.access, |node| {
            node.apply_drag(&split.geometry, pointer_inline, drag.grab_offset)
        }) else {
            return false;
        };
        if update.changed {
            if let Some(message) = update.resize_message {
                self.pending_resize.insert(drag.split_key.clone(), message);
            }
            true
        } else {
            false
        }
    }

    /// 焦点在分隔条上时的本地键（`FocusRole::Other` 不绑定激活键，方向键/Home/End 由运行时映射）。
    fn handle_split_key(&mut self, event: KeyEvent) -> bool {
        if event.modifiers.primary() || event.modifiers.alt() {
            return false;
        }
        let Some(focused) = self.focus.focused().cloned() else {
            return false;
        };
        let Some(split_key) = self
            .mount
            .targets
            .values()
            .find(|entry| {
                entry.active && entry.kind == TargetKind::SplitDivider && entry.focus_id == focused
            })
            .and_then(|entry| entry.split_key.clone())
        else {
            return false;
        };
        let Some(split) = self
            .scene
            .as_ref()
            .and_then(|scene| scene.splits.iter().find(|split| split.key == split_key))
            .cloned()
        else {
            return false;
        };
        let key = match (split.geometry.direction, event.key) {
            (SplitDirection::Horizontal, Key::ArrowLeft)
            | (SplitDirection::Vertical, Key::ArrowUp) => SplitKey::Decrease,
            (SplitDirection::Horizontal, Key::ArrowRight)
            | (SplitDirection::Vertical, Key::ArrowDown) => SplitKey::Increase,
            (_, Key::Home) => SplitKey::Home,
            (_, Key::End) => SplitKey::End,
            _ => return false,
        };
        let Some(update) = self.with_split_in(split.tree.as_ref(), &split.access, |node| {
            node.apply_key(&split.geometry, key)
        }) else {
            return false;
        };
        if let Some(message) = update.resize_message {
            self.sender.send(message);
        }
        update.changed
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
        self.page_generation = self.page_generation.wrapping_add(1);
        self.semantics_dirty = true;
        Ok(())
    }

    /// 键盘事件入口（归一化后的平台无关按键）：经 `KeyDispatcher` 分发到焦点/键盘模型，再消费
    /// `KeyCommand`：`Activate`/`RovingSelect`/`RovingConfirm` 走同一激活入口（`PressableNode::activate`
    /// →消息入队）；文本输入/滚动/浮层关闭/快捷键命令记录到待接线表（后续批次消费）。
    ///
    /// 焦点在分隔条上时，方向键/Home/End 由运行时映射为 `SplitNode::apply_key` 并发送 `on_resize`。
    /// 返回是否需要新的一帧（焦点变化、命令消费、分隔条调整或状态层变化）。
    #[allow(clippy::too_many_lines)]
    // 键盘分发/命令消费（滚动/浮层/键盘与语义 dirty）与 Esc 三层兜底按固定顺序展开，显式顺序是正确性的一部分。
    #[allow(dead_code)] // 平台无关的键盘入口（无环境）；真实窗口走 handle_key_with，测试走本包装。
    pub(crate) fn handle_key(&mut self, event: KeyEvent, now: Duration) -> bool {
        self.handle_key_with(event, now, None)
    }

    /// 同 [`Self::handle_key`]，带文本输入环境（真实窗口的塑形快照/剪贴板等；无环境用空宿主）。
    ///
    /// `KeyCommand::TextInput(event)` 分发给当前聚焦的文本输入（`apply_key`）：单行 Enter 提交 on_submit、
    /// 多行换行、字符/删除/移动/选区/复制粘贴按接线层规则；组字中方向键/Enter 先按模型规则确认组字。
    /// 焦点变化（Tab 进入/离开文本输入）后对账 on_focus/on_blur 与失焦 preedit 提交。
    #[allow(clippy::too_many_lines)] // 命令消费（含滚动/浮层/文本输入/键盘与语义 dirty）顺序展开。
    pub(crate) fn handle_key_with(
        &mut self,
        event: KeyEvent,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        self.window_blurred = false;
        if event.phase == KeyPhase::Press {
            // 任何按键都作废上一次尚未消费的待展开步进（新的 Up/Down 会在命令处理里重新登记）；
            // 非字符键清空虚拟列表 typeahead 缓冲（listbox.md §5：方向键/Home/End/Enter/Space/Esc/Tab 清空）。
            self.pending_expand = None;
            if !matches!(event.key, Key::Character(_)) {
                self.virtual_typeahead.clear();
            }
        }
        // 虚拟列表 typeahead（带惰性标签来源的列表项聚焦时）：字符键先于焦点模型分派被拦截，只移动活动项。
        if event.phase == KeyPhase::Press
            && !event.modifiers.primary()
            && !event.modifiers.alt()
            && let Key::Character(ch) = event.key
            && let Some(changed) = self.handle_virtual_list_typeahead(ch, now)
        {
            if changed {
                self.mark_semantics_dirty();
            }
            return changed;
        }
        // 虚拟列表：方向键/Home/End/PageUp/PageDown 先于焦点模型分派被拦截——只移动列表内部的活动项（稳定 key
        // 记录在 `VirtualListState`、clamp 首尾、Page 按可见行数、跳过实现窗口内禁用行、最小滚入视野、不发消息），
        // 可跨越只实现的窗口；Enter/Space 仍交 `FocusModel` 的 `RovingConfirm` 调焦点行自己的 `on_press`。
        if event.phase == KeyPhase::Press
            && !event.modifiers.primary()
            && !event.modifiers.alt()
            && matches!(
                event.key,
                Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown
            )
            && let Some(changed) = self.handle_virtual_list_key(event.key)
        {
            if changed {
                self.mark_semantics_dirty();
            }
            return changed;
        }
        let space_press = event.phase == KeyPhase::Press
            && event.key == Key::Space
            && !event.modifiers.primary()
            && !event.modifiers.alt();
        let space_release = event.phase == KeyPhase::Release && event.key == Key::Space;
        if event.phase == KeyPhase::Press && event.key != Key::Space {
            self.key_pressed = None;
        }
        let escape_press = event.phase == KeyPhase::Press && event.key == Key::Escape;
        // 组字中：输入法未消费的键继续正常分发（`Composing`，不抢快捷键）；由接线层按组字规则确认/取消。
        let ime = if self.focused_text_input_composing() {
            ImeDisposition::Composing
        } else {
            ImeDisposition::Inactive
        };
        let key_env = KeyEnvironment::new(ime, now);
        let outcome = self.keys.dispatch(&mut self.focus, event, &key_env);
        let had_command = outcome.command.is_some();
        let mut changed = outcome.focus_change.is_some() || outcome.command.is_some();
        if space_press
            && outcome.consumed
            && outcome.command.is_none()
            && outcome.focus_change.is_none()
        {
            // Space 按下挂起：给焦点目标显示 pressed 视觉（释放时由激活命令清除）。
            self.key_pressed = self.focus.focused().cloned();
        }
        if space_release {
            self.key_pressed = None;
        }
        if let Some(command) = outcome.command.clone() {
            match command {
                KeyCommand::Activate { target, .. }
                | KeyCommand::RovingSelect { target, .. }
                | KeyCommand::RovingConfirm { target, .. } => {
                    if self.activate_focus_target(&target, now) {
                        changed = true;
                    }
                }
                KeyCommand::Scroll(command) => {
                    // 滚动接线：焦点在可滚动目标上时沿该目标所在滚动链只让第一个能改变偏移的容器消费；
                    // 偏移没有变化（到边界/轴不活动）时不请求帧；焦点不在滚动目标上时仍记为待接线命令。
                    if let Some(scrolled) = self.scroll_key_command(command, now) {
                        changed = scrolled || outcome.focus_change.is_some();
                    } else {
                        self.record_deferred_command(KeyCommand::Scroll(command));
                        changed = true;
                    }
                }
                KeyCommand::DismissOverlay { scope } => {
                    // Esc 关闭当前焦点所在浮层/顶层模态；非模态 Tab 离开也走 DismissOverlay（Programmatic）。
                    let reason = if escape_press {
                        DismissReason::Escape
                    } else {
                        DismissReason::Programmatic
                    };
                    let messages =
                        self.overlays
                            .dismiss_scope(&scope, reason, &mut self.focus, now);
                    for message in messages {
                        self.sender.send(message);
                    }
                    changed = true;
                }
                KeyCommand::Expand { target, step } => {
                    // 组合框关闭态 Up/Down：激活触发控件（发打开请求消息），并登记打开后前进一步的待办。
                    if self.activate_focus_target(&target, now) {
                        self.pending_expand = Some((target, step));
                    }
                    changed = true;
                }
                KeyCommand::TextInput(key_event) => {
                    if let Some(owner) = self.focused_text_input_owner() {
                        let outcome = self.run_text_input(
                            owner,
                            now,
                            reborrow_env(&mut env),
                            |runtime, host| runtime.handle_key(owner, key_event, host),
                        );
                        if self.dispatch_text_input_outcome(outcome) {
                            changed = true;
                        }
                    }
                }
                other @ KeyCommand::Shortcut { .. } => {
                    self.record_deferred_command(other);
                    changed = true;
                }
            }
        }
        // 多行文本输入的显式提交：主修饰键（Windows Ctrl）+Enter → on_submit 一次、不插入换行；
        // 单行 Enter 的提交在接线层 apply_key（KeyCommand::TextInput），普通 Enter 在多行插入换行。
        if event.phase == KeyPhase::Press
            && event.key == Key::Enter
            && event.modifiers.primary()
            && !event.modifiers.alt()
            && !self.focused_text_input_composing()
            && let Some(owner) = self.focused_text_input_owner()
            && let Some(slot) = self.mount.text_inputs.slot(owner)
            && slot.state.is_multiline()
            && let Some(message) = slot.on_submit.clone()
        {
            self.sender.send(message);
            changed = true;
        }
        if event.phase == KeyPhase::Press && self.handle_split_key(event) {
            changed = true;
        }
        if escape_press && !had_command {
            // 兜底 1：焦点在 Toast 动作/关闭按钮上 → Esc 按 Dismissed 关闭该条（toast.md：焦点在 Toast 内按 Esc）。
            // 兜底 2：焦点不在浮层作用域内时，Esc 关闭最上层模态（仅当其策略允许 Esc 关闭；不允许时陷阱吞掉）。
            // 兜底 3：没有模态时，Esc 隐藏当前悬停/聚焦的 Tooltip（立即隐藏，不产生消息）。
            let toast_focus = self
                .focus
                .focused()
                .cloned()
                .and_then(|id| parse_toast_focus_id(&id));
            let mut handled = false;
            if let Some((id, _is_action)) = toast_focus {
                handled = true;
                let messages = self.overlays.dismiss_toast(id, now);
                for message in messages {
                    self.sender.send(message);
                }
                changed = true;
            }
            if !handled {
                let modal_scope = self.overlays.host().topmost_modal().map(|key| {
                    let allow = self
                        .overlays
                        .host()
                        .info(&key)
                        .is_some_and(|info| info.dismiss_on_escape);
                    (self.overlays.host().scope_for(&key), allow)
                });
                if let Some((Some(scope), allow)) = modal_scope {
                    handled = true;
                    if allow {
                        let messages = self.overlays.dismiss_scope(
                            &scope,
                            DismissReason::Escape,
                            &mut self.focus,
                            now,
                        );
                        for message in messages {
                            self.sender.send(message);
                        }
                        changed = true;
                    }
                }
            }
            if !handled && self.overlays.escape_tooltip(&mut self.focus) {
                changed = true;
            }
        }
        if self.key_pressed.is_some() && self.focus.focused() != self.key_pressed.as_ref() {
            self.key_pressed = None;
        }
        // 焦点 → 虚拟列表活动项：Tab 进入列表或 roving 焦点变化后把活动项同步到焦点所在项。
        if self.sync_virtual_active_from_focus() {
            changed = true;
        }
        if self.reconcile_text_input_focus(now, reborrow_env(&mut env)) {
            changed = true;
        }
        if self.reconcile_layers() {
            changed = true;
        }
        self.sync_overlay_transitions();
        if changed {
            self.mark_semantics_dirty();
        }
        changed
    }

    /// 当前聚焦的文本输入是否处于活动组字会话（决定键盘分发的 `ImeDisposition`）。
    fn focused_text_input_composing(&self) -> bool {
        self.focused_text_input_owner()
            .and_then(|owner| self.mount.text_inputs.slot(owner))
            .is_some_and(|slot| slot.state.display().is_composing())
    }

    /// 指针事件入口（命中已由适配层按最终布局与有效裁剪求成 `PointerHit`）：交给 `PointerModel`，
    /// 再消费输出事件：`FocusRequest` → `FocusModel::focus(Pointer)`；`Activate` → 激活入口；
    /// 分隔条按下/拖拽/释放 → `SplitNode::apply_drag`（实际变化才入队 `on_resize`，每帧至多一条）；
    /// 双击分隔条 → `apply_reset` + `on_reset`。
    #[allow(dead_code)] // 平台无关的指针入口（无环境）；真实窗口走 handle_pointer_with，测试走本包装。
    pub(crate) fn handle_pointer(&mut self, event: PointerEvent, now: Duration) -> bool {
        self.handle_pointer_with(event, now, None)
    }

    /// 同 [`Self::handle_pointer`]，带文本输入环境（真实窗口的塑形快照/剪贴板等；无环境用空宿主）。
    ///
    /// 文本输入目标：按下 → 聚焦 + 光标定位/Shift 扩展（`pointer_down`），按下后指针移动 → 拖动扩展选区
    /// （`pointer_move`；不要求超过拖拽阈值，拖出控件仍按内容坐标夹取），释放/取消 → 结束拖动
    /// （`pointer_up`）。只读允许定位/选择；禁用目标不可命中（`PointerHit::disabled`）。
    #[allow(clippy::too_many_lines)] // 指针输出事件与文本输入（按下/拖动/释放/聚焦）顺序展开，便于对照模型事件。
    pub(crate) fn handle_pointer_with(
        &mut self,
        event: PointerEvent,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        self.window_blurred = false;
        if matches!(event, PointerEvent::Down { .. }) {
            self.key_pressed = None;
            self.virtual_typeahead.clear();
            self.pending_expand = None;
        }
        let position = match &event {
            PointerEvent::Move { position, .. }
            | PointerEvent::Down { position, .. }
            | PointerEvent::Up { position, .. } => Some(*position),
            _ => None,
        };
        let is_move = matches!(event, PointerEvent::Move { .. });
        let is_up = matches!(event, PointerEvent::Up { .. });
        let outcome = self.pointer.handle(event);
        let mut changed = !outcome.events.is_empty();
        for output in outcome.events {
            match output {
                PointerEventOut::Press { target, .. } => {
                    if let Some(position) = position {
                        if self.press_split_divider(&target, position, now) {
                            changed = true;
                        }
                        // 文本输入按下：定位光标/Shift 扩展/确认组字，并记录拖动选区。
                        if let Some(place) = self.text_input_place_by_pointer(&target).cloned() {
                            let point = self.text_input_point(&place, position);
                            let shift = self.pointer_shift;
                            let owner = place.owner;
                            let outcome = self.run_text_input(
                                owner,
                                now,
                                reborrow_env(&mut env),
                                |runtime, host| runtime.pointer_down(owner, point, shift, host),
                            );
                            let _ = self.dispatch_text_input_outcome(outcome);
                            self.mount.text_input_drag = Some(owner);
                            changed = true;
                        }
                    }
                }
                PointerEventOut::Activate { target, .. } => {
                    if self.activate_pointer_target(&target) {
                        changed = true;
                    }
                }
                PointerEventOut::FocusRequest { target } => {
                    let focus_id = self
                        .mount
                        .targets
                        .values()
                        .find(|entry| entry.active && entry.pointer_id == target)
                        .map(|entry| entry.focus_id.clone())
                        .or_else(|| {
                            self.text_input_place_by_pointer(&target)
                                .map(|place| place.focus_id.clone())
                        });
                    let cause = focus_id
                        .as_ref()
                        .map(|focus_id| pointer_focus_cause(&self.mount, focus_id));
                    if let Some(focus_id) = focus_id
                        && let Some(cause) = cause
                        && self.focus.focus(&focus_id, cause).ok().flatten().is_some()
                    {
                        changed = true;
                    }
                }
                PointerEventOut::DragStart {
                    target,
                    origin,
                    position: start,
                } => {
                    if self.begin_split_drag(&target, origin) {
                        let _ = self.apply_split_drag(&target, start);
                        changed = true;
                    }
                }
                PointerEventOut::DragMove {
                    target,
                    position: moved,
                    ..
                } => {
                    if self.is_split_drag(&target) {
                        self.apply_split_drag(&target, moved);
                        changed = true;
                    }
                }
                PointerEventOut::DragEnd {
                    target,
                    position: end,
                    cancelled,
                    ..
                } => {
                    if self.is_split_drag(&target) {
                        if !cancelled {
                            self.apply_split_drag(&target, end);
                        }
                        self.clear_split_drag(&target);
                        changed = true;
                    }
                }
                PointerEventOut::Release { target, .. }
                | PointerEventOut::CancelInteraction { target, .. }
                | PointerEventOut::CaptureReleased { target, .. } => {
                    self.clear_split_drag(&target);
                    if let Some(owner) = self.mount.text_input_drag.take() {
                        let _ = self.mount.text_inputs.pointer_up(owner);
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        // 文本输入拖动选区：按下后的每次指针移动（不论是否超过拖拽阈值）按内容坐标扩展选区。
        if is_move
            && let Some(position) = position
            && let Some(owner) = self.mount.text_input_drag
            && let Some(place) = self.text_input_place(owner).cloned()
        {
            let point = self.text_input_point(&place, position);
            let outcome =
                self.run_text_input(owner, now, reborrow_env(&mut env), |runtime, host| {
                    runtime.pointer_move(owner, point, host)
                });
            let _ = self.dispatch_text_input_outcome(outcome);
            changed = true;
        }
        if is_up && let Some(owner) = self.mount.text_input_drag.take() {
            let _ = self.mount.text_inputs.pointer_up(owner);
        }
        if self.sync_listbox_hover_active() {
            changed = true;
        }
        // 指针点击列表行（或行内可交互子元素）后，把活动项同步到焦点所在行的逻辑索引。
        if self.sync_virtual_active_from_focus() {
            changed = true;
        }
        if self.reconcile_text_input_focus(now, reborrow_env(&mut env)) {
            changed = true;
        }
        if self.reconcile_layers() {
            changed = true;
        }
        self.sync_overlay_transitions();
        if changed {
            self.mark_semantics_dirty();
        }
        changed
    }

    /// 窗口激活/失活：先按旧状态把浮层计时结清到 `now`，再切换窗口激活（失活暂停 Toast 计时，恢复继续）；
    /// 失活同时清指针 hover/pressed/capture 并标记窗口失焦。返回是否需要重绘/帧。
    pub(crate) fn handle_window_activation(&mut self, active: bool, now: Duration) -> bool {
        let was_active = self.overlays.window_active();
        let messages = {
            let (wiring, focus) = (&mut self.overlays, &mut self.focus);
            wiring.set_window_active_at(active, now, focus)
        };
        for message in messages {
            self.sender.send(message);
        }
        let mut changed = was_active != active;
        if !active {
            changed |= self.handle_window_blur();
        }
        changed
    }

    /// 指针按下先经浮层接线路由：外部点击/锚点切换/遮罩（返回唯一关闭消息并消费）、Toast 按钮（动作/关闭）、
    /// 浮层内容（交还运行时按内容子树路由，本阶段不做基础树命中）、模态遮挡（后台不接收），否则交回基础树。
    ///
    /// Toast 按钮按下只记录 pressed 视觉与命中候选（不激活）；激活发生在按钮命中区内的释放
    /// （[`handle_overlay_pointer_up`](Self::handle_overlay_pointer_up)），按钮外释放或拖出即取消。
    pub(crate) fn handle_overlay_pointer_down(
        &mut self,
        point: Point,
        press_sequence: u64,
        now: Duration,
    ) -> OverlayPointerDown {
        // Toast 按钮的按下视觉：按下命中按钮时记录 pressed（松开/离开/失焦清除）；命中的按钮同时作为悬停。
        let hit = self.overlays.toast_hit(point);
        self.toast_hover = match hit {
            Some(button @ (ToastHit::Action(_) | ToastHit::Close(_))) => Some(button),
            _ => None,
        };
        self.toast_pressed = match hit {
            Some(button @ (ToastHit::Action(_) | ToastHit::Close(_))) => Some(button),
            _ => None,
        };
        let route = {
            let (wiring, focus) = (&mut self.overlays, &mut self.focus);
            wiring.outside_press(point, press_sequence, focus, now)
        };
        let control = if route.consumed {
            for message in route.messages {
                self.sender.send(message);
            }
            OverlayPointerDown::Consumed
        } else if self.overlays.host().pointer_target(point).is_some() {
            // Toast 按钮/表面按下：不激活（释放时按命中区判定），只把控制权留作浮层消费。
            OverlayPointerDown::Overlay
        } else if self.overlays.host().background_inert() {
            OverlayPointerDown::Background
        } else {
            OverlayPointerDown::Free
        };
        if control != OverlayPointerDown::Free {
            // 外部点击/关闭意图可能让 close_scope 归还焦点：立即把焦点变化对账进状态层，使焦点环
            // 过渡从本事件时钟开始计时（冻结时钟的测试推进后即可见，不依赖下一帧先启动过渡）。
            let _ = self.reconcile_layers();
        }
        control
    }

    /// 指针移动/离开：先在旧悬停状态下把浮层计时结清到 `now`，再更新 Tooltip 悬停与 Toast 悬停（暂停计时）；
    /// 返回是否需要重绘/帧。
    pub(crate) fn handle_overlay_pointer_move(
        &mut self,
        point: Option<Point>,
        now: Duration,
    ) -> bool {
        // 指针移动先把 Toast 按钮悬停状态结清到事件时刻，再交接线（表面悬停计时/锚点切换）。
        let hover = point.and_then(|point| self.overlays.toast_hit(point));
        let button_hover = match hover {
            Some(button @ (ToastHit::Action(_) | ToastHit::Close(_))) => Some(button),
            _ => None,
        };
        let hover_changed = self.toast_hover != button_hover;
        self.toast_hover = button_hover;
        // 拖出取消：按下候选离开自己的按钮命中区（移到表面/其它按钮/窗口外）即清 pressed，回到按钮也不恢复
        // （需要重新按下），与 Checkbox/RadioGroup 指针按下-命中区内释放-拖出取消的语义一致。
        if self
            .toast_pressed
            .is_some_and(|pressed| Some(pressed) != hover)
        {
            self.toast_pressed = None;
        }
        let (changed, messages) = {
            let (wiring, focus) = (&mut self.overlays, &mut self.focus);
            wiring.pointer_hover_at(now, point, focus)
        };
        for message in messages {
            self.sender.send(message);
        }
        changed || hover_changed
    }

    /// 指针释放：Toast 按钮在命中区内释放才激活一次（动作消息 / Dismissed），按钮外释放或拖出取消不激活；
    /// 无论是否激活都清除 pressed 视觉。返回是否重绘。`position` 为释放点窗口坐标（离开窗口时为 None）。
    pub(crate) fn handle_overlay_pointer_up(
        &mut self,
        position: Option<Point>,
        now: Duration,
    ) -> bool {
        let Some(pressed) = self.toast_pressed.take() else {
            return false;
        };
        let inside = position.is_some_and(|point| self.overlays.toast_hit(point) == Some(pressed));
        if !inside {
            return true;
        }
        let messages = match pressed {
            ToastHit::Action(id) => self.overlays.activate_toast_action(id, now),
            ToastHit::Close(id) => self.overlays.dismiss_toast(id, now),
            ToastHit::Surface(_) => Vec::new(),
        };
        for message in messages {
            self.sender.send(message);
        }
        true
    }

    /// 窗口失焦：清指针 hover/pressed/capture（`PointerModel::WindowBlur`）并返回是否请求帧。
    pub(crate) fn handle_window_blur(&mut self) -> bool {
        self.window_blurred = true;
        self.key_pressed = None;
        let toast_changed =
            self.toast_hover.take().is_some() || self.toast_pressed.take().is_some();
        self.mount.split_drag = None;
        self.mount.last_divider_press = None;
        // 滚动接线：清悬停状态并结束滚动条拖动（窗口内离开轨道/窗口失焦都释放捕获）。
        let now = self.clock.now();
        let scroll_changed = self.scroll_blur(now);
        if let Some(owner) = self.mount.text_input_drag.take() {
            let _ = self.mount.text_inputs.pointer_up(owner);
        }
        let outcome = self.pointer.handle(PointerEvent::WindowBlur);
        let layer_changed = self.reconcile_layers();
        let changed =
            !outcome.events.is_empty() || layer_changed || scroll_changed || toast_changed;
        if changed {
            self.mark_semantics_dirty();
        }
        changed
    }

    /// 指针离开窗口：清 hover（`PointerEvent::Leave`）。
    #[allow(dead_code)] // 运行时接口：测试读回/后续子系统消费。
    pub(crate) fn handle_pointer_leave(&mut self) -> bool {
        let now = self.clock.now();
        let scroll_changed = self.scroll_blur(now);
        let toast_changed =
            self.toast_hover.take().is_some() || self.toast_pressed.take().is_some();
        let outcome = self.pointer.handle(PointerEvent::Leave);
        let layer_changed = self.reconcile_layers();
        let changed =
            !outcome.events.is_empty() || layer_changed || scroll_changed || toast_changed;
        if changed {
            self.mark_semantics_dirty();
        }
        changed
    }

    // ==== 滚动接线（scroll wiring，B 部分）：最小调用块；协议实现全部在 runtime_scroll ====

    /// 滚轮/触控板输入（逻辑像素，平台无关）：按指针下滚动链逐层消费；返回是否有偏移改变（请求帧）。
    pub(crate) fn scroll_wheel(
        &mut self,
        point: Point,
        logical_pixels: Point,
        app_scale: f32,
        now: Duration,
    ) -> bool {
        let mut changed = false;
        let mut remaining = logical_pixels;
        // 多行文本输入内部滚动优先于外层滚动区域：指针命中文本输入且它持有内部 `ScrollState` 时先滚内部，
        // 到边界/不溢出时的剩余量沿原逻辑像素继续交给外层滚动链（与嵌套 ScrollArea 同一「边界传外层」）。
        let text_input = self.pointer_hit_at(point).and_then(|hit| {
            self.text_input_place_by_pointer(&hit.target)
                .filter(|place| !place.disabled)
                .map(|place| place.owner)
        });
        if let Some(owner) = text_input
            && let Some(state) = self.mount.text_input_scroll.get(&owner).cloned()
        {
            let before = state.offset();
            let leftover_dp =
                state.scroll_by(crate::scroll_wiring::wheel_delta_dp(remaining, app_scale));
            if state.offset() != before {
                changed = true;
            }
            let scale = if app_scale.is_finite() && app_scale > 0.0 {
                f64::from(app_scale)
            } else {
                1.0
            };
            remaining = Point::new(leftover_dp.x * scale, leftover_dp.y * scale);
        }
        let before: Vec<Point> = self
            .scroll_frames
            .iter()
            .map(|frame| frame.state.offset())
            .collect();
        let _ = self
            .scroll
            .wheel_at(&self.scroll_frames, point, remaining, app_scale, now);
        changed
            || self
                .scroll_frames
                .iter()
                .zip(before)
                .any(|(frame, before)| frame.state.offset() != before)
    }

    /// 滚动条指针按下（适配层在左键按下时先调用）：命中滚动条时消费指针并返回 `true`（内容不接收此
    /// 次按下）；thumb → 开始拖动（后续由 `scroll_pointer_move`/`scroll_pointer_up` 继续/释放），
    /// 轨道 → 按页滚动；锁定 → `Ignored`（消费指针、不滚动）；未命中任何滚动条返回 `false`。
    pub(crate) fn scroll_pointer_down(&mut self, point: Point, now: Duration) -> bool {
        let tokens = self.scroll_tokens.clone();
        let press = self.scroll.press_at(
            &self.scroll_frames,
            point,
            now,
            &tokens,
            self.reduced_motion,
        );
        match press.outcome {
            ScrollBarPressOutcome::ThumbDragStarted => {
                self.scroll_drag = press.area;
                true
            }
            ScrollBarPressOutcome::TrackPage { .. } | ScrollBarPressOutcome::Ignored => true,
            ScrollBarPressOutcome::Outside => false,
        }
    }

    /// 拖动中移动指针（指针已捕获在按下时命中的滚动区域；离开轨道/窗口仍追踪并夹到两端）；
    /// 返回偏移是否改变。没有拖动时返回 `false`。
    pub(crate) fn scroll_pointer_move(&mut self, point: Point, now: Duration) -> bool {
        let Some(area) = self.scroll_drag else {
            return false;
        };
        self.scroll
            .drag_pointer(&self.scroll_frames, area, point, now)
    }

    /// 松开指针：结束滚动条拖动（未在拖动时返回 `false`）。
    pub(crate) fn scroll_pointer_up(&mut self, now: Duration) -> bool {
        let Some(area) = self.scroll_drag.take() else {
            return false;
        };
        let _ = ScrollRuntime::release_pointer(&self.scroll_frames, area, now);
        true
    }

    /// 是否正在拖动滚动条 thumb（指针捕获中）。
    #[must_use]
    pub(crate) fn scroll_drag_active(&self) -> bool {
        self.scroll_drag.is_some()
    }

    /// 指针在非拖动状态下移动：悬停滚动条（靠近时 `Auto` 滚动条显示）；返回是否有变化。
    pub(crate) fn scroll_hover(&mut self, point: Point, now: Duration) -> bool {
        self.scroll.hover_pointer(&self.scroll_frames, point, now)
    }

    /// 窗口失焦/指针离开窗口：清除悬停状态、结束拖动；返回是否有变化。
    pub(crate) fn scroll_blur(&mut self, now: Duration) -> bool {
        let mut changed = self.scroll.clear_hover(&self.scroll_frames, now);
        if let Some(area) = self.scroll_drag.take() {
            let _ = ScrollRuntime::release_pointer(&self.scroll_frames, area, now);
            changed = true;
        }
        changed
    }

    /// 帧末：对每个滚动区域 `flush` 一帧至多一条 `on_scroll` 通知，按挂载点的 `on_scroll` 模板克隆消息
    /// 返回（适配层在 `end_frame()` 之后经 `MessageSender` 入队，触发唤醒/下一帧批处理）。
    #[must_use]
    pub(crate) fn take_scroll_messages(&mut self, now: Duration) -> Vec<M> {
        let notifications = self.scroll.flush_frame(&self.scroll_frames, now, None);
        let mut out = Vec::new();
        for (index, _notification) in notifications {
            if let Some(message) = self
                .scroll_mounts
                .get(index)
                .and_then(|mount| mount.on_scroll.as_ref())
            {
                out.push(message.clone());
            }
        }
        out
    }

    /// 焦点在滚动区域目标上时把 `KeyCommand::Scroll` 交给该目标的滚动链；返回 `None` 表示焦点不在
    /// 滚动目标上（不是滚动命令的消费者，按原逻辑处理）；`Some(bool)` 为是否消费（偏移有改变）。
    fn scroll_key_command(
        &mut self,
        command: crate::focus::ScrollCommand,
        now: Duration,
    ) -> Option<bool> {
        let focused = self.focus.focused()?.clone();
        let index = self.scroll_targets.iter().position(|id| *id == focused)?;
        let chain = scroll_chain_for_area(&self.scroll_frames, index);
        let line_step = scroll_line_step_dp(&self.theme);
        let consumed =
            self.scroll
                .key_scroll_in_chain(&self.scroll_frames, &chain, command, line_step, now);
        Some(consumed.is_some())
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

/// 语义命令 sink：把 `SemanticCommand` 接到运行时已有的挂载目标入口（不另写业务逻辑）。
///
/// - `Activate`（Invoke/Toggle/Select/Expand/Collapse 共用）→ `activate_target_key`（`PressableNode::activate`
///   → 消息入队；语义层已校验可达/禁用/动作）；
/// - `Focus` → `FocusModel::focus(FocusId, FocusCause::AssistiveTech)` 并同步状态层；
/// - `Dismiss` → 语义节点所在的浮层声明（沿元素身份路径的祖先匹配 `OverlayKey::new("root…")`）→
///   `OverlayWiring::dismiss_scope(scope, DismissReason::Escape, &mut focus, now)`（与键盘 Esc 同一路径）；
///   独立 `FocusScope` trap 对话框（不经浮层宿主）或关闭无消息时返回 `Rejected`；
/// - `SetValueText` → 文本输入 `set_text_input_value`（按元素身份路径；走 `apply_set_value`：只读/禁用拒绝，
///   相同值不改变不发消息，文本变化发一次 `on_change`）；
/// - `SetValueNumber` / `Increment` / `Decrement`：滑块接线尚未合入本运行时，返回 `Rejected` 且无副作用。
struct RuntimeCommandSink<'a, S: 'static, M: Clone + 'static> {
    core: &'a mut RuntimeCore<S, M>,
    /// 语义节点 → 元素身份路径（与挂载目标键同一编码）。
    node_origins: BTreeMap<NodeId, String>,
    /// 本次派发是否产生了需要重建语义树/请求帧的状态变化。
    changed: bool,
    /// 派发时刻（注入时钟口径；浮层退场过渡/关闭路径用）。
    now: Duration,
}

impl<S: 'static, M: Clone + 'static> SemanticCommandSink for RuntimeCommandSink<'_, S, M> {
    #[allow(clippy::too_many_lines)] // 闭集命令逐项显式列出，未接线项统一拒绝并注明接线归属。
    fn dispatch(&mut self, command: SemanticCommand) -> ActionOutcome {
        match command {
            SemanticCommand::Activate { node } => {
                // Toast 动作/关闭按钮（语义树合成 Button 节点）：走与焦点/指针相同的 Toast 模型入口。
                if let Some((id, action)) = parse_toast_semantic_node(&node) {
                    if !self.core.overlay_can_receive(&toast_item_key(id)) {
                        return ActionOutcome::Rejected;
                    }
                    let messages = if action {
                        self.core.overlays.activate_toast_action(id, self.now)
                    } else {
                        self.core.overlays.dismiss_toast(id, self.now)
                    };
                    if messages.is_empty() {
                        return ActionOutcome::Rejected;
                    }
                    for message in messages {
                        self.core.sender.send(message);
                    }
                    let _ = self.core.reconcile_layers();
                    self.changed = true;
                    return ActionOutcome::Handled;
                }
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                // 语义节点只来自有角色的 Pressable（或分隔条）；浮层内容 origin 需映射回运行时目标键
                // `overlay:<key>/…`（基础树 origin 即目标键）。
                let Some(runtime_key) = self.core.runtime_key_for_origin(&origin) else {
                    return ActionOutcome::Rejected;
                };
                let Some(entry) = self.core.mount.targets.get(&runtime_key) else {
                    return ActionOutcome::Rejected;
                };
                if !entry.active || entry.kind != TargetKind::Pressable {
                    return ActionOutcome::Rejected;
                }
                // overlay_visibility 资格：被遮挡/不可接收输入的浮层内容目标拒绝语义动作。
                if let Some(tree) = entry.tree.clone()
                    && !self.core.overlay_can_receive(&tree)
                {
                    return ActionOutcome::Rejected;
                }
                // 与指针释放/键盘激活同一入口：PressableNode::activate → 消息入队（disabled/loading 拒绝）。
                if self.core.activate_target_key(&runtime_key) {
                    self.changed = true;
                    ActionOutcome::Handled
                } else {
                    ActionOutcome::Rejected
                }
            }
            SemanticCommand::Focus { node } => {
                // Toast 动作/关闭按钮：焦点目标是 Toast 模型的 FocusTarget（键盘/辅助技术同一 FocusModel）。
                if let Some((id, action)) = parse_toast_semantic_node(&node) {
                    if !self.core.overlay_can_receive(&toast_item_key(id)) {
                        return ActionOutcome::Rejected;
                    }
                    let focus_id = if action {
                        toast_action_focus_id(id)
                    } else {
                        toast_close_focus_id(id)
                    };
                    return match self.core.focus.focus(&focus_id, FocusCause::AssistiveTech) {
                        Ok(change) => {
                            if change.is_some() {
                                let _ = self.core.reconcile_layers();
                                self.changed = true;
                            }
                            ActionOutcome::Handled
                        }
                        Err(_) => ActionOutcome::Rejected,
                    };
                }
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                let Some(runtime_key) = self.core.runtime_key_for_origin(&origin) else {
                    return ActionOutcome::Rejected;
                };
                // 焦点目标既可能是 Pressable，也可能是文本输入（同一 FocusModel 注册的 FocusRole::TextInput）。
                let focus_id = self
                    .core
                    .mount
                    .targets
                    .values()
                    .find(|entry| {
                        entry.active
                            && entry.kind == TargetKind::Pressable
                            && entry.key == runtime_key
                    })
                    .map(|entry| entry.focus_id.clone())
                    .or_else(|| {
                        self.core
                            .mount
                            .text_input_places
                            .iter()
                            .find(|place| place.key == origin)
                            .map(|place| place.focus_id.clone())
                    });
                let Some(focus_id) = focus_id else {
                    return ActionOutcome::Rejected;
                };
                if let Some(entry) = self
                    .core
                    .mount
                    .targets
                    .values()
                    .find(|entry| entry.active && entry.key == runtime_key)
                    && let Some(tree) = entry.tree.clone()
                    && !self.core.overlay_can_receive(&tree)
                {
                    return ActionOutcome::Rejected;
                }
                match self.core.focus.focus(&focus_id, FocusCause::AssistiveTech) {
                    Ok(change) => {
                        if change.is_some() {
                            // 焦点变化要同步状态层（焦点环/焦点可见性）、文本输入 on_focus/on_blur，
                            // 并在下一帧重建语义树。
                            let _ = self.core.reconcile_layers();
                            let _ = self.core.reconcile_text_input_focus(self.now, None);
                            self.changed = true;
                        }
                        ActionOutcome::Handled
                    }
                    Err(_) => ActionOutcome::Rejected,
                }
            }
            SemanticCommand::Dismiss { node } => {
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                // 浮层声明的键是元素身份路径加 `root` 前缀（`overlay_key = "root" + origin`）。
                // 语义 Dialog/Menu/ListBox 节点通常位于浮层内容内部，因此沿身份路径逐级向上找拥有
                // 打开浮层的那个祖先（含根 `root`）。
                let path = origin.strip_suffix("#divider").unwrap_or(&origin);
                let segments: Vec<&str> = path
                    .split('/')
                    .filter(|segment| !segment.is_empty() && *segment != "c")
                    .collect();
                for len in (0..=segments.len()).rev() {
                    let key_text = if len == 0 {
                        "root".to_owned()
                    } else {
                        format!("root/{}", segments[..len].join("/"))
                    };
                    let key = OverlayKey::new(key_text);
                    let Some(scope) = self.core.overlays.host().scope_for(&key) else {
                        continue;
                    };
                    let messages = self.core.overlays.dismiss_scope(
                        &scope,
                        DismissReason::Escape,
                        &mut self.core.focus,
                        self.now,
                    );
                    if messages.is_empty() {
                        continue;
                    }
                    for message in messages {
                        self.core.sender.send(message);
                    }
                    let _ = self.core.reconcile_layers();
                    self.changed = true;
                    return ActionOutcome::Handled;
                }
                // 独立 FocusScope trap（未挂到浮层宿主）或浮层不可关闭：语义动作拒绝且无副作用。
                ActionOutcome::Rejected
            }
            // 文本输入 SetValue：按元素身份路径找活动输入，经 set_text_input_value 走 apply_set_value
            // （只读/禁用/找不到目标拒绝且无副作用；相同文本不改变、不发 on_change；文本变化发一次 on_change）。
            SemanticCommand::SetValueText { node, value } => {
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                let Some(runtime_key) = self.core.runtime_key_for_origin(&origin) else {
                    return ActionOutcome::Rejected;
                };
                let is_text_input = self
                    .core
                    .mount
                    .text_input_places
                    .iter()
                    .any(|place| place.key == runtime_key);
                if !is_text_input {
                    return ActionOutcome::Rejected;
                }
                if self
                    .core
                    .set_text_input_value(&runtime_key, &value, self.now, None)
                {
                    self.changed = true;
                    ActionOutcome::Handled
                } else {
                    ActionOutcome::Rejected
                }
            }
            // 滑块数值/步进命令：对应节点/接线尚未合入运行时，按待接线拒绝。
            SemanticCommand::SetValueNumber { .. }
            | SemanticCommand::Increment { .. }
            | SemanticCommand::Decrement { .. } => ActionOutcome::Rejected,
        }
    }
}

/// 检查根元素是否属于当前已接入挂载的节点类别（`Box`/`Text`/`Image` 根、布局原语、交互原语与
/// `ScrollArea`）；其它节点类别报可读错误。
///
/// 用探针叶工厂与探针 hook 试降一次（`Pressable` 按默认/父层状态的公共快照求值内容、`ScrollArea` 递归
/// 验证内容）：能降成 Box 即说明类别已挂载；文本输入/浮层等未接入类别返回含节点 kind 的可读错误，
/// 不静默跳过、不画空白界面。
pub(crate) fn check_mountable<M: Clone + 'static>(element: &Element<M>) -> Result<(), UiError> {
    // 文本输入的双绑定是挂载期诊断：在开窗前/替换旧树前用纯扫描报同一文案（不在失败路径上改绑定）。
    crate::text_input_runtime::check_mount_bindings(element)?;
    if element.as_box().is_some() || element.as_text().is_some() || element.as_image().is_some() {
        return Ok(());
    }
    let factory: TextLeafFactory =
        Arc::new(|_text: crate::typography::Text| -> Result<Arc<dyn crate::box_model::LeafMeasure>, UiError> {
            Ok(Arc::new(ProbeLeaf))
        });
    let mut hook = MountCheckHook {
        factory: Arc::clone(&factory),
    };
    match layout::lower_element_with_hook(element, Some(&factory), &mut hook) {
        Ok(_) => Ok(()),
        Err(error) => Err(UiError::new(format!(
            "运行时尚未接入元素节点类别 `{}`：当前可挂载 Box、Text、Image 根、布局原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane）、交互原语（Pressable/FocusScope/语义包装）、ScrollArea、VirtualList、浮层节点（Popup/Modal/Tooltip/ToastHost）与文本输入（TextInput）；{}",
            element.node().kind(),
            error.message()
        ))),
    }
}

/// 挂载前检查用 hook：接管语义包装、`FocusScope` 与 `Pressable`（默认/父层状态求值内容）并递归 lowering。
struct MountCheckHook {
    factory: TextLeafFactory,
}

impl<M: Clone + 'static> LowerHook<M> for MountCheckHook {
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<GelvBox>, UiError> {
        let any = element.node().as_any();
        let factory = Arc::clone(&self.factory);
        if any.downcast_ref::<ImageNode<M>>().is_some() {
            // 图像叶的可挂载性只判类别；盒子解析（SizeRule/固有尺寸/缓存元数据）在真正 layout_frame 的
            // lowering 里进行并以可读 UiError 结束宿主（与根图像首帧 resolve_box 失败同一时机）。
            return Ok(Some(GelvBox::new()));
        }
        if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
            let lowered =
                layout::lower_element_at(wrapper.inner(), Some(&factory), box_path, access, self)?;
            return Ok(Some(lowered));
        }
        if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered = layout::lower_element_at(
                scope.content(),
                Some(&factory),
                box_path,
                &child_access,
                self,
            )?;
            return Ok(Some(lowered));
        }
        if let Some(pressable) = any.downcast_ref::<PressableNode<M>>() {
            let resting = state_layer::InteractionState::new();
            let state = pressable.target_state(&resting);
            let content = pressable.evaluate(&state);
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered =
                layout::lower_element_at(&content, Some(&factory), box_path, &child_access, self)?;
            return Ok(Some(lowered));
        }
        if let Some(ops) = element.node().as_virtual_list() {
            // 虚拟列表：只判类别可挂载（同 `ScrollArea` 占位盒规则，不构建项、不调用 item 闭包、不排布）。
            return Ok(Some(
                GelvBox::new()
                    .width(ops.width())
                    .height(ops.height())
                    .clip(true),
            ));
        }
        if let Some(node) = element.as_scroll() {
            // 滚动区域：与运行时 lowering 同一占位盒/内容递归路径（探针只验证可挂载，不排布）。
            let content = match node.content() {
                Some(content) => {
                    let mut child_box_path = box_path.to_vec();
                    child_box_path.push(0);
                    let mut child_access = access.to_vec();
                    child_access.push(LowerStep::Child(0));
                    let lowered = layout::lower_element_at(
                        content,
                        Some(&factory),
                        &child_box_path,
                        &child_access,
                        self,
                    )?;
                    Some(lowered)
                }
                None => None,
            };
            return Ok(Some(scroll_placeholder(node, content)));
        }
        // 浮层节点：Popup/Tooltip 降为其触发者；Modal/ToastHost 为零尺寸出流占位。
        if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered = layout::lower_element_at(
                node.trigger(),
                Some(&factory),
                box_path,
                &child_access,
                self,
            )?;
            return Ok(Some(lowered));
        }
        if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered = layout::lower_element_at(
                node.trigger(),
                Some(&factory),
                box_path,
                &child_access,
                self,
            )?;
            return Ok(Some(lowered));
        }
        if any.downcast_ref::<ModalNode<M>>().is_some()
            || any.downcast_ref::<ToastHostNode<M>>().is_some()
        {
            return Ok(Some(overlay_placeholder_box()));
        }
        if any.downcast_ref::<TextInputNode<M>>().is_some() {
            // 文本输入按「宽 Fill、高 Hug、叶测量为当前显示文本」的 Box 挂载；探针只判类别能否 lower。
            let mut block = GelvBox::new();
            block.width = Some(SizeRule::fill(FillWeight::ONE));
            block.height = Some(SizeRule::Hug);
            block.content = Some(Arc::new(ProbeLeaf));
            return Ok(Some(block));
        }
        Ok(None)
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

/// 滚动区域的焦点目标稳定 id（按共享句柄身份；跨重建不变）。
fn scroll_focus_id(handle: usize) -> FocusId {
    FocusId::new(format!("scroll:{handle}"))
}

/// 布局完成后由挂载元数据与最终 laid 树解析滚动区域帧与滚动条绘制数据（预序：外层在前、内层在后）。
///
/// 挂载点的 lowered 占位盒路径（含 Adaptive 方案位）经 [`translate_path`] 翻译成 laid 路径取占位盒
/// （未选中方案里的挂载点没有 laid 节点，跳过）；视口 = 占位盒 `border_box`，有效可见区域 = 占位盒
/// `effective_clip`（祖先裁剪 ∩ 自身 clip，缺省取视口）；几何由 `geometry_for_state` 从共享句柄与视口
/// 矩形算出（视口/内容已由占位盒 `ScrollViewportLayout` 在排布时写回），presence 按注入时钟/主题 token/
/// 减少动态效果计算。
/// 把内容局部坐标的滚动几何平移为窗口坐标（宿主浮层矩形 + 表面内边距）。
fn shift_scroll_rect(rect: Rect, shift: Point) -> Rect {
    Rect::new(
        rect.origin.x + shift.x,
        rect.origin.y + shift.y,
        rect.size.width,
        rect.size.height,
    )
}

/// 平移矩形到窗口坐标（内容 laid 局部坐标 + 宿主浮层矩形 + 表面内边距）。
fn shift_rect(rect: Rect, shift: Point) -> Rect {
    shift_scroll_rect(rect, shift)
}

/// 平移浮层内容内 SplitPane 几何到窗口坐标（窗格/分隔条/命中矩形与内联原点都平移；尺寸与约束不变，
/// 因此拖动/键盘调整用同一份 `SplitNode` 纯模型，指针窗口坐标与 `inline_origin` 同口径）。
fn shift_split_geometry(geometry: &SplitGeometry, shift: Point) -> SplitGeometry {
    SplitGeometry {
        first: shift_rect(geometry.first, shift),
        second: shift_rect(geometry.second, shift),
        divider: shift_rect(geometry.divider, shift),
        divider_hit: shift_rect(geometry.divider_hit, shift),
        inline_origin: geometry.inline_origin
            + if geometry.direction == SplitDirection::Horizontal {
                shift.x
            } else {
                shift.y
            },
        ..*geometry
    }
}

/// 平移滚动几何（视口/边框/滚动条轨道与 thumb；内容尺寸与偏移不变）。
fn shift_scroll_geometry(geometry: &ScrollGeometry, shift: Point) -> ScrollGeometry {
    let shift_bar = |bar: Option<ScrollBarGeometry>| {
        bar.map(|bar| ScrollBarGeometry {
            track: shift_scroll_rect(bar.track, shift),
            thumb: shift_scroll_rect(bar.thumb, shift),
            ..bar
        })
    };
    ScrollGeometry {
        border_box: shift_scroll_rect(geometry.border_box, shift),
        viewport: shift_scroll_rect(geometry.viewport, shift),
        vertical_bar: shift_bar(geometry.vertical_bar),
        horizontal_bar: shift_bar(geometry.horizontal_bar),
        ..geometry.clone()
    }
}

/// 平移一个内容内 ScrollArea 帧到窗口坐标（有效可见区域 = 与内容内矩形相交后的本地可见区域平移）。
fn shift_scroll_frame(frame: &ScrollAreaFrame, shift: Point) -> ScrollAreaFrame {
    ScrollAreaFrame::new(
        frame.state.clone(),
        shift_scroll_geometry(&frame.geometry, shift),
        frame.visibility,
    )
    .with_visible_rect(shift_scroll_rect(frame.visible_rect, shift))
    .with_box_path(frame.box_path.clone())
    .with_overlay(frame.overlay)
}

/// 内容内滚动条层：宿主已定位（Opening/Open/Closing）时平移到窗口坐标；否则本帧不绘制。
fn content_scroll_bars(
    theme: &Theme,
    host: Option<OverlayInfo>,
    bars: &[ScrollBarLayer],
) -> Vec<ScrollBarLayer> {
    let Some(rect) = host
        .filter(|info| {
            matches!(
                info.state,
                OverlayState::Opening | OverlayState::Open | OverlayState::Closing
            )
        })
        .map(|info| info.position.rect)
    else {
        return Vec::new();
    };
    let padding = theme.snapshot().get(tokens::SPACE_4).dp();
    let shift = Point::new(rect.origin.x + padding, rect.origin.y + padding);
    bars.iter()
        .map(|bar| ScrollBarLayer {
            key: bar.key.clone(),
            clip_rect: shift_scroll_rect(bar.clip_rect, shift),
            geometry: shift_scroll_geometry(&bar.geometry, shift),
            presence: bar.presence,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn resolve_scroll_frames<M: Clone + 'static>(
    mounts: &[ScrollMount<M>],
    laid: &LaidOutBox,
    adaptives: &[AdaptiveRecord],
    tree: Option<&OverlayKey>,
    theme: &Theme,
    tokens: &TransitionTokens,
    reduced_motion: ReducedMotion,
    now: Duration,
) -> (Vec<ScrollAreaFrame>, Vec<ScrollBarLayer>) {
    let overlay = ScrollBarOverlaySpec::from_theme(theme);
    let mut frames = Vec::with_capacity(mounts.len());
    let mut bars = Vec::with_capacity(mounts.len());
    for mount in mounts {
        let Some(laid_path) = translate_path_in(&mount.box_path, adaptives, tree) else {
            continue;
        };
        let Some(node) = laid_node_at(laid, &laid_path) else {
            continue;
        };
        let viewport_rect = sanitize_viewport(node.geometry.border_box);
        let clip_rect = sanitize_viewport(node.geometry.effective_clip.unwrap_or(viewport_rect));
        let geometry = geometry_for_state(&mount.state, viewport_rect, &overlay);
        let frame = ScrollAreaFrame::new(mount.state.clone(), geometry.clone(), mount.scrollbar)
            .with_visible_rect(clip_rect)
            .with_box_path(mount.box_path.clone())
            .with_key(&mount.key)
            .with_overlay(tree.is_some());
        let presence = frame.presence(now, tokens, reduced_motion);
        frames.push(frame);
        bars.push(ScrollBarLayer {
            key: mount.key.clone(),
            clip_rect,
            geometry,
            presence,
        });
    }
    (frames, bars)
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
    #![allow(
        clippy::assert_is_empty,
        clippy::items_after_statements,
        clippy::struct_excessive_bools
    )]

    use std::any::Any;

    use super::*;
    use crate::box_model::Box as GelvBox;
    use crate::element::ElementNode;
    use crate::focus::{FocusTarget, Key, KeyEvent, PointerHit};
    use crate::geometry::Point;
    use crate::geometry::Size as GeometrySize;
    use crate::interaction::Pressable;
    use crate::motion::ReducedMotion;
    use crate::time::SystemClock;
    use crate::typography::Text;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// 驱动一帧：求值 → 布局，直到不需要再求值（至多 [`MAX_MOUNT_PASSES`] 轮）。
    fn drive_frame<S: 'static, M: Clone + 'static>(core: &mut RuntimeCore<S, M>, now: Duration) {
        for _ in 0..MAX_MOUNT_PASSES {
            core.evaluate_live(now);
            let needs = core
                .layout_frame(GeometrySize::new(400.0, 300.0), None, now)
                .expect("布局帧成功");
            if !needs {
                return;
            }
        }
    }

    /// 铺满根槽位的实心内容盒（用于 Pressable 内容）。
    fn fill_box() -> GelvBox {
        GelvBox::new()
            .width(crate::box_model::SizeRule::fill(
                crate::box_model::FillWeight::ONE,
            ))
            .height(crate::box_model::SizeRule::fill(
                crate::box_model::FillWeight::ONE,
            ))
            .background(crate::tokens::BG_SURFACE)
    }

    /// 固定 48×32dp 的按钮内容盒。
    fn small_box() -> GelvBox {
        GelvBox::new()
            .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
            .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_7))
            .background(crate::tokens::BG_SURFACE)
    }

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
            !core.handle_pointer(
                PointerEvent::Move {
                    position,
                    hit: None,
                },
                Duration::ZERO,
            ),
            "没有命中目标时移动不请求帧"
        );
        assert!(
            core.handle_pointer(
                PointerEvent::Move {
                    position,
                    hit: Some(PointerHit::new("target-a")),
                },
                Duration::ZERO,
            ),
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

    #[test]
    #[allow(clippy::too_many_lines)]
    fn pressable_pointer_hover_press_activate_rebuilds_and_keeps_focus() {
        let states: Rc<RefCell<Vec<InteractionState>>> = Rc::new(RefCell::new(Vec::new()));
        let states_for_view = Rc::clone(&states);
        let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
        let log_for_update = Rc::clone(&log);
        let (mut core, sender) = core_with(
            0_usize,
            move |_state: &usize| -> Element<usize> {
                let states = Rc::clone(&states_for_view);
                Element::from(
                    crate::interaction::Pressable::new(move |interaction| {
                        states.borrow_mut().push(interaction);
                        Element::from(fill_box())
                    })
                    .role(crate::semantics::Role::Button)
                    .name("inc")
                    .on_press(1_usize),
                )
            },
            move |state, message, _| {
                *state += message;
                log_for_update.borrow_mut().push(message);
            },
        );
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model().targets().len(),
            1,
            "Pressable 注册一个焦点目标"
        );
        let hit = core
            .pointer_hit_at(Point::new(20.0, 20.0))
            .expect("根 Pressable 命中");
        assert!(hit.accepts_pointer && hit.activation && hit.focusable);
        assert_eq!(hit.target.as_str(), "pointer:/");
        assert_eq!(hit.style, PointerStyle::Clickable);
        // hover：内容闭包按 hovered 快照重新求值。
        let position = Point::new(20.0, 20.0);
        assert!(core.handle_pointer(
            PointerEvent::Move {
                position,
                hit: Some(hit.clone()),
            },
            Duration::ZERO,
        ));
        drive_frame(&mut core, Duration::ZERO);
        assert!(
            states
                .borrow()
                .iter()
                .any(|state| state.hovered() && !state.pressed()),
            "hover 快照应交给内容闭包"
        );
        // 按下：pressed 快照、指针聚焦（不显示焦点环）。
        core.handle_pointer(
            PointerEvent::Down {
                position,
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit.clone()),
            },
            Duration::ZERO,
        );
        drive_frame(&mut core, Duration::ZERO);
        assert!(
            states
                .borrow()
                .iter()
                .any(|state| state.pressed() && state.hovered() && !state.focus_visible()),
            "pressed 快照应交给内容闭包且指针焦点不显示焦点环"
        );
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/".to_owned()),
            "指针按下请求焦点"
        );
        assert!(!core.focus_model().focus_visible(), "指针来源不显示焦点环");
        assert_eq!(
            core.pointer_model()
                .pressed()
                .map(|t| t.as_str().to_owned()),
            Some("pointer:/".to_owned())
        );
        // 释放：激活一次 → 一条消息 → update/rebuild → 焦点保持。
        core.handle_pointer(
            PointerEvent::Up {
                position,
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit),
            },
            Duration::ZERO,
        );
        assert_eq!(sender.pending(), 1, "释放激活产生一条消息");
        let frame_stats = core.step(Duration::ZERO).expect("消息批次");
        assert_eq!(frame_stats.messages, 1);
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(*core.state().expect("状态存在"), 1);
        assert_eq!(*log.borrow(), vec![1]);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/".to_owned()),
            "重建保持焦点"
        );
        // 重建后内容闭包以新节点重新求值（页面代次变化），指针仍悬停。
        assert!(states.borrow().iter().any(InteractionState::hovered));
        let _ = core.handle_pointer_leave();
        drive_frame(&mut core, Duration::ZERO);
        assert!(
            states.borrow().last().is_some_and(|state| !state.hovered()),
            "离开后重新求值为非 hover"
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn disabled_and_loading_pressables_are_not_hit_and_never_run_on_press_with() {
        let presses = Rc::new(Cell::new(0_u32));
        let presses_for_view = Rc::clone(&presses);
        let (mut core, sender) = core_with(
            0_u32,
            move |_state: &u32| -> Element<u32> {
                let presses = Rc::clone(&presses_for_view);
                Element::from(
                    crate::interaction::Pressable::new(|_| Element::from(fill_box()))
                        .role(crate::semantics::Role::Button)
                        .disabled(true)
                        .on_press_with(move || {
                            presses.set(presses.get() + 1);
                            1
                        }),
                )
            },
            |_state, _message, _| {},
        );
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(core.focus_model().targets().len(), 1);
        assert!(
            !core.focus_model().targets()[0].is_enabled(),
            "disabled 目标不可聚焦"
        );
        let position = Point::new(10.0, 10.0);
        let hit = core.pointer_hit_at(position);
        assert!(
            hit.as_ref().is_none_or(|hit| !hit.accepts_pointer),
            "disabled 不产生可接受指针的命中"
        );
        if let Some(hit) = hit {
            assert_eq!(hit.style, PointerStyle::Disabled);
            assert!(!hit.activation);
        }
        core.handle_pointer(
            PointerEvent::Move {
                position,
                hit: None,
            },
            Duration::ZERO,
        );
        core.handle_pointer(
            PointerEvent::Down {
                position,
                button: crate::focus::PointerButton::Primary,
                hit: None,
            },
            Duration::ZERO,
        );
        core.handle_pointer(
            PointerEvent::Up {
                position,
                button: crate::focus::PointerButton::Primary,
                hit: None,
            },
            Duration::ZERO,
        );
        assert_eq!(sender.pending(), 0);
        assert_eq!(presses.get(), 0, "disabled 不调用 on_press_with 闭包");
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        assert_eq!(
            core.focus_model().focused(),
            None,
            "disabled 不进入 Tab 顺序"
        );
        core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
        assert_eq!(sender.pending(), 0);
        assert_eq!(presses.get(), 0);

        // loading：指针不可命中，但 Tab 可聚焦；Enter 被拒绝且不调用闭包。
        let loading_presses = Rc::new(Cell::new(0_u32));
        let loading_for_view = Rc::clone(&loading_presses);
        let (mut core, sender) = core_with(
            0_u32,
            move |_state: &u32| -> Element<u32> {
                let presses = Rc::clone(&loading_for_view);
                Element::from(
                    crate::interaction::Pressable::new(|_| Element::from(fill_box()))
                        .role(crate::semantics::Role::Button)
                        .loading(true)
                        .on_press_with(move || {
                            presses.set(presses.get() + 1);
                            1
                        }),
                )
            },
            |_state, _message, _| {},
        );
        drive_frame(&mut core, Duration::ZERO);
        let hit = core.pointer_hit_at(position).expect("loading 仍有命中表达");
        assert!(!hit.accepts_pointer, "loading 不接收指针");
        core.handle_pointer(
            PointerEvent::Down {
                position,
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit),
            },
            Duration::ZERO,
        );
        core.handle_pointer(
            PointerEvent::Up {
                position,
                button: crate::focus::PointerButton::Primary,
                hit: None,
            },
            Duration::ZERO,
        );
        assert_eq!(sender.pending(), 0);
        assert_eq!(loading_presses.get(), 0);
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/".to_owned()),
            "loading 仍可聚焦（忙态不夺走键盘焦点）"
        );
        core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
        assert_eq!(sender.pending(), 0, "loading 拒绝激活");
        assert_eq!(
            loading_presses.get(),
            0,
            "loading 不调用 on_press_with 闭包"
        );
    }

    #[test]
    fn keyboard_tab_order_enter_and_space_activate_pressables() {
        let record: Rc<RefCell<Vec<(usize, InteractionState)>>> = Rc::new(RefCell::new(Vec::new()));
        let record_for_view = Rc::clone(&record);
        let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
        let log_for_update = Rc::clone(&log);
        let (mut core, sender) = core_with(
            0_usize,
            move |_state: &usize| -> Element<usize> {
                let make = |label: usize, message: usize| -> Element<usize> {
                    let record = Rc::clone(&record_for_view);
                    Element::from(
                        crate::interaction::Pressable::new(move |interaction| {
                            record.borrow_mut().push((label, interaction));
                            Element::from(small_box())
                        })
                        .role(crate::semantics::Role::Button)
                        .name(format!("button-{label}"))
                        .on_press(message),
                    )
                };
                Element::from(
                    crate::layout::HStack::new()
                        .child(make(0, 1))
                        .child(make(1, 2)),
                )
            },
            move |state, message, _| {
                *state += message;
                log_for_update.borrow_mut().push(message);
            },
        );
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .tab_stops()
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect::<Vec<_>>(),
            vec!["focus:/0".to_owned(), "focus:/1".to_owned()],
            "Tab 顺序 = 声明顺序"
        );
        // Tab → 第一个按钮；焦点环来源为键盘。
        assert!(core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO));
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/0".to_owned())
        );
        assert!(
            record
                .borrow()
                .iter()
                .any(|(label, state)| *label == 0 && state.focus_visible() && !state.selected()),
            "键盘焦点把 focus_visible=true 交给内容闭包"
        );
        // Enter 立即激活。
        core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
        assert_eq!(sender.pending(), 1, "Enter 激活产生一条消息");
        core.step(Duration::ZERO).expect("批次");
        drive_frame(&mut core, Duration::ZERO);
        // Space 按下挂起、释放激活。
        assert!(core.handle_key(KeyEvent::press(Key::Space), Duration::ZERO));
        assert_eq!(sender.pending(), 0, "Space 按下不激活");
        drive_frame(&mut core, Duration::ZERO);
        assert!(core.handle_key(KeyEvent::release(Key::Space), Duration::ZERO));
        assert_eq!(sender.pending(), 1, "Space 释放激活一次");
        core.step(Duration::ZERO).expect("批次");
        drive_frame(&mut core, Duration::ZERO);
        // Tab → 第二个按钮；Enter 激活它。
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/1".to_owned())
        );
        core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
        core.step(Duration::ZERO).expect("批次");
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(*log.borrow(), vec![1, 1, 2], "消息按激活顺序入队");
        assert_eq!(*core.state().expect("状态存在"), 4);
        assert!(
            record
                .borrow()
                .iter()
                .any(|(label, state)| *label == 1 && state.focus_visible()),
            "Tab 切换后焦点环移到第二个按钮"
        );
    }

    #[derive(Clone, Default)]
    struct RovingState {
        selected: usize,
        log: Vec<usize>,
    }

    fn roving_core(
        activation: crate::focus::RovingActivation,
        axis: crate::focus::RovingAxis,
        role: crate::semantics::Role,
    ) -> (RuntimeCore<RovingState, usize>, MessageSender<usize>) {
        let record: Rc<RefCell<Vec<(usize, InteractionState)>>> = Rc::new(RefCell::new(Vec::new()));
        let record_for_view = Rc::clone(&record);
        core_with(
            RovingState::default(),
            move |state: &RovingState| -> Element<usize> {
                let make = |index: usize| -> Element<usize> {
                    let record = Rc::clone(&record_for_view);
                    Element::from(
                        crate::interaction::Pressable::new(move |interaction| {
                            record.borrow_mut().push((index, interaction));
                            Element::from(small_box())
                        })
                        .role(role)
                        .name(format!("item-{index}"))
                        .selected(state.selected == index)
                        .on_press(10 + index),
                    )
                };
                Element::from(
                    crate::interaction::FocusScope::new(
                        crate::layout::HStack::new()
                            .child(make(0))
                            .child(make(1))
                            .child(make(2)),
                    )
                    .roving(crate::focus::RovingFocus::new(axis, activation))
                    .role(crate::semantics::Role::RadioGroup),
                )
            },
            |state, message, _| {
                state.selected = message - 10;
                state.log.push(message);
            },
        )
    }

    #[test]
    fn focus_scope_roving_follow_focus_selects_and_on_confirm_confirms() {
        // FollowFocus：方向键移动焦点同时激活（RovingSelect → 激活入口 → 消息）。
        let (mut core, sender) = roving_core(
            crate::focus::RovingActivation::FollowFocus,
            crate::focus::RovingAxis::Horizontal,
            crate::semantics::Role::RadioButton,
        );
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .tab_stops()
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect::<Vec<_>>(),
            vec!["focus:/c/0".to_owned()],
            "roving 组只有一个 Tab 停靠点（优先当前选中项）"
        );
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/c/0".to_owned())
        );
        assert!(core.handle_key(KeyEvent::press(Key::ArrowRight), Duration::ZERO));
        assert_eq!(sender.pending(), 1, "FollowFocus 移动同时产生选中激活消息");
        core.step(Duration::ZERO).expect("批次");
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(core.state().expect("状态存在").selected, 1);
        assert_eq!(core.state().expect("状态存在").log, vec![11]);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/c/1".to_owned())
        );
        // OnConfirm：方向键只移动焦点，不激活；Enter 产生 RovingConfirm 后才激活。
        let (mut core, sender) = roving_core(
            crate::focus::RovingActivation::OnConfirm,
            crate::focus::RovingAxis::Vertical,
            crate::semantics::Role::MenuItem,
        );
        drive_frame(&mut core, Duration::ZERO);
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_frame(&mut core, Duration::ZERO);
        core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO);
        assert_eq!(sender.pending(), 0, "OnConfirm 移动不激活");
        assert_eq!(core.state().expect("状态存在").selected, 0);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/c/1".to_owned())
        );
        core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
        assert_eq!(sender.pending(), 1, "OnConfirm 的 Enter 才激活当前项");
        core.step(Duration::ZERO).expect("批次");
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(core.state().expect("状态存在").selected, 1);
        assert_eq!(core.state().expect("状态存在").log, vec![11]);
    }

    #[derive(Clone, Default)]
    struct TrapState {
        modal: bool,
        log: Vec<usize>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum TrapMsg {
        Open,
        Close,
        Press(usize),
    }

    #[test]
    fn trap_scope_opens_takes_focus_cycles_tab_and_restores_opener_on_close() {
        let (mut core, sender) = core_with(
            TrapState::default(),
            |state: &TrapState| -> Element<TrapMsg> {
                let make = |label: usize| -> Element<TrapMsg> {
                    Element::from(
                        crate::interaction::Pressable::new(|_| Element::from(small_box()))
                            .role(crate::semantics::Role::Button)
                            .name(format!("button-{label}"))
                            .on_press(TrapMsg::Press(label)),
                    )
                };
                let mut stack = crate::layout::HStack::new().child(make(0));
                if state.modal {
                    stack = stack.child(
                        crate::interaction::FocusScope::new(
                            crate::layout::HStack::new().child(make(1)).child(make(2)),
                        )
                        .trap(true)
                        .role(crate::semantics::Role::Dialog)
                        .name("modal"),
                    );
                }
                Element::from(stack)
            },
            |state, message, _| match message {
                TrapMsg::Open => state.modal = true,
                TrapMsg::Close => state.modal = false,
                TrapMsg::Press(label) => state.log.push(label),
            },
        );
        drive_frame(&mut core, Duration::ZERO);
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/0".to_owned()),
            "初始焦点在背景按钮"
        );
        // 打开模态：新建 trap 作用域被 open_scope 打开，焦点移入首个成员。
        sender.send(TrapMsg::Open);
        core.step(Duration::ZERO).expect("打开模态重建");
        drive_frame(&mut core, Duration::ZERO);
        let modal_scope = core
            .focus_model()
            .top_modal()
            .cloned()
            .expect("trap 作用域成为模态");
        assert_eq!(modal_scope.as_str(), "scope:/1");
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/1/c/0".to_owned()),
            "模态首个成员获得焦点"
        );
        // Tab 只在模态内循环：第二项 → 回到第一项；背景按钮 inert。
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/1/c/1".to_owned())
        );
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/1/c/0".to_owned()),
            "模态内 Tab 首尾循环"
        );
        // Enter 激活模态内按钮。
        core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
        core.step(Duration::ZERO).expect("激活消息批次");
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(core.state().expect("状态存在").log, vec![1]);
        // 关闭模态：close_scope 归还打开者（背景按钮），目标移除不改变焦点。
        sender.send(TrapMsg::Close);
        core.step(Duration::ZERO).expect("关闭模态重建");
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(core.focus_model().top_modal(), None);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/0".to_owned()),
            "关闭模态归还打开者"
        );
    }

    #[test]
    fn adaptive_only_mounts_selected_plan_targets_and_hits() {
        let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
        let log_for_update = Rc::clone(&log);
        let plan = |message: usize| -> Element<usize> {
            Element::from(
                crate::interaction::Pressable::new(|_| Element::from(small_box()))
                    .role(crate::semantics::Role::Button)
                    .name(format!("plan-{message}"))
                    .on_press(message),
            )
        };
        let (mut core, sender) = core_with(
            0_usize,
            move |_state: &usize| -> Element<usize> {
                Element::from(
                    crate::layout::HStack::new()
                        .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                        .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_7))
                        .child(
                            crate::layout::Adaptive::new()
                                .compact(plan(1))
                                .medium(plan(2))
                                .expanded(plan(3)),
                        ),
                )
            },
            move |_state, message, _| log_for_update.borrow_mut().push(message),
        );
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.mount.targets.len(),
            1,
            "只有选中方案（96dp 容器 → Compact）的目标进入身份表"
        );
        assert_eq!(
            core.focus_model()
                .targets()
                .iter()
                .map(|target| target.label_text().to_owned())
                .collect::<Vec<_>>(),
            vec!["plan-1".to_owned()]
        );
        let hit = core
            .pointer_hit_at(Point::new(10.0, 10.0))
            .expect("选中方案命中");
        assert_eq!(hit.target.as_str(), "pointer:/0/0");
        core.handle_pointer(
            PointerEvent::Move {
                position: Point::new(10.0, 10.0),
                hit: Some(hit.clone()),
            },
            Duration::ZERO,
        );
        core.handle_pointer(
            PointerEvent::Down {
                position: Point::new(10.0, 10.0),
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit.clone()),
            },
            Duration::ZERO,
        );
        core.handle_pointer(
            PointerEvent::Up {
                position: Point::new(10.0, 10.0),
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit),
            },
            Duration::ZERO,
        );
        core.step(Duration::ZERO).expect("激活消息批次");
        assert_eq!(*log.borrow(), vec![1], "点击命中 Compact 方案按钮");
        assert_eq!(sender.pending(), 0);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn split_pane_drag_keyboard_reset_and_readonly_in_core() {
        use crate::layout::{SplitDirection, SplitPane, SplitRatio, SplitState};
        let split_state = SplitState::new(SplitRatio::HALF);
        let state_for_view = split_state.clone();
        let log: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
        let log_for_update = Rc::clone(&log);
        let (mut core, sender) = core_with(
            0_usize,
            move |_state: &usize| -> Element<&'static str> {
                Element::from(
                    SplitPane::new(SplitDirection::Horizontal, state_for_view.clone())
                        .first(GelvBox::new().background(crate::tokens::DANGER_DEFAULT))
                        .second(GelvBox::new().background(crate::tokens::ACCENT_DEFAULT))
                        .on_resize("resize")
                        .on_reset("reset")
                        .divider_name("divider"),
                )
            },
            move |_state, message, _| log_for_update.borrow_mut().push(message),
        );
        drive_frame(&mut core, Duration::ZERO);
        // 400dp 宽：usable=399，50% → 第一窗格 199.5，分隔条 1dp 起点 199.5，命中区 [195.5, 203.5)。
        let divider_point = Point::new(200.0, 150.0);
        let hit = core
            .pointer_hit_at(divider_point)
            .expect("分隔条命中优先于窗格");
        assert!(hit.draggable && !hit.activation && hit.focusable);
        assert!(hit.target.as_str().starts_with("split:"));
        assert_eq!(core.focus_model().targets().len(), 1, "分隔条注册焦点目标");
        assert_eq!(core.focus_model().targets()[0].label_text(), "divider");
        // 拖拽：按下捕获 → 移动到 250dp → 释放；先超过阈值产生 DragStart/DragMove。
        core.handle_pointer(
            PointerEvent::Down {
                position: divider_point,
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit.clone()),
            },
            Duration::ZERO,
        );
        let moved = Point::new(250.0, 150.0);
        core.handle_pointer(
            PointerEvent::Move {
                position: moved,
                hit: core.pointer_hit_at(moved),
            },
            Duration::ZERO,
        );
        assert!(
            (split_state.first_fraction() - 0.625).abs() < 0.01,
            "第一窗格比例跟随指针（{}）",
            split_state.first_fraction()
        );
        assert_eq!(
            sender.pending(),
            0,
            "on_resize 每帧至多一条，等待帧末 flush"
        );
        core.flush_outgoing();
        assert_eq!(sender.pending(), 1, "拖拽变化后入队一条 on_resize");
        core.step(Duration::ZERO).expect("resize 消息批次");
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(*log.borrow(), vec!["resize"]);
        // 同一个拖拽里再移动两次（同帧）只保留一条待入队消息；最终值准确。
        core.handle_pointer(
            PointerEvent::Move {
                position: Point::new(300.0, 150.0),
                hit: None,
            },
            Duration::ZERO,
        );
        core.handle_pointer(
            PointerEvent::Move {
                position: Point::new(320.0, 150.0),
                hit: None,
            },
            Duration::ZERO,
        );
        core.flush_outgoing();
        assert_eq!(sender.pending(), 1, "同帧多次拖动变化只入队一条 on_resize");
        core.step(Duration::ZERO).expect("resize 消息批次");
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(log.borrow().len(), 2);
        assert!(
            (split_state.first_fraction() - 0.8).abs() < 0.01,
            "最终值以 SplitState 为准（{}）",
            split_state.first_fraction()
        );
        core.handle_pointer(
            PointerEvent::Up {
                position: Point::new(320.0, 150.0),
                button: crate::focus::PointerButton::Primary,
                hit: None,
            },
            Duration::ZERO,
        );
        drive_frame(&mut core, Duration::ZERO);
        // 键盘：Tab 聚焦分隔条；→ 步进 +16dp；Home 到最小；End 到最大可行。
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_frame(&mut core, Duration::ZERO);
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("divider:/#divider".to_owned())
        );
        assert!((split_state.first_fraction() - 0.8).abs() < 0.01);
        core.handle_key(KeyEvent::press(Key::ArrowRight), Duration::ZERO);
        core.flush_outgoing();
        core.step(Duration::ZERO).expect("resize 消息批次");
        drive_frame(&mut core, Duration::ZERO);
        assert!(
            (split_state.first_fraction() - (320.0 + 16.0) / 399.0).abs() < 0.01,
            "→ 增加一个步长（{}）",
            split_state.first_fraction()
        );
        core.handle_key(KeyEvent::press(Key::Home), Duration::ZERO);
        core.step(Duration::ZERO).expect("resize 消息批次");
        drive_frame(&mut core, Duration::ZERO);
        assert!(
            (split_state.first_fraction() - 32.0 / 399.0).abs() < 0.001,
            "Home 到 min_first（{}）",
            split_state.first_fraction()
        );
        // 双击复位：同一位置两次按下（注入时钟未前进，间隔 0ms、距离 0dp）。
        let log_before = log.borrow().len();
        core.handle_key(KeyEvent::press(Key::End), Duration::ZERO);
        core.step(Duration::ZERO).expect("resize 消息批次");
        drive_frame(&mut core, Duration::ZERO);
        assert!(
            split_state.first_fraction() > 0.9,
            "End 到最大可行（{}）",
            split_state.first_fraction()
        );
        let divider_point = Point::new(367.0, 150.0);
        let hit = core
            .pointer_hit_at(divider_point)
            .expect("End 后分隔条命中");
        for _ in 0..2 {
            core.handle_pointer(
                PointerEvent::Down {
                    position: divider_point,
                    button: crate::focus::PointerButton::Primary,
                    hit: Some(hit.clone()),
                },
                Duration::ZERO,
            );
            core.handle_pointer(
                PointerEvent::Up {
                    position: divider_point,
                    button: crate::focus::PointerButton::Primary,
                    hit: Some(hit.clone()),
                },
                Duration::ZERO,
            );
            core.flush_outgoing();
            if let Ok(stats) = core.step(Duration::ZERO) {
                let _ = stats;
            }
            drive_frame(&mut core, Duration::ZERO);
        }
        assert!(
            log.borrow()[log_before..].contains(&"reset"),
            "双击复位产生 on_reset（{:?}）",
            log.borrow()
        );
        assert!(
            (split_state.first_fraction() - 0.5).abs() < 0.01,
            "复位回到初始比例（{}）",
            split_state.first_fraction()
        );

        // draggable=false：无命中、不可聚焦、不存在分隔条目标。
        let readonly_state = SplitState::new(SplitRatio::HALF);
        let readonly_view = readonly_state.clone();
        let (mut core, sender) = core_with(
            0_usize,
            move |_state: &usize| -> Element<&'static str> {
                Element::from(
                    SplitPane::new(SplitDirection::Horizontal, readonly_view.clone())
                        .first(GelvBox::new())
                        .second(GelvBox::new())
                        .draggable(false)
                        .on_reset("reset"),
                )
            },
            |_state, _message, _| {},
        );
        drive_frame(&mut core, Duration::ZERO);
        assert!(
            core.pointer_hit_at(Point::new(200.0, 150.0)).is_none(),
            "只读分隔条不命中"
        );
        assert_eq!(
            core.focus_model().targets().len(),
            0,
            "只读分隔条不注册焦点目标"
        );
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        assert_eq!(core.focus_model().focused(), None);
        assert_eq!(sender.pending(), 0);

        // 最小和溢出：SPLIT_OVERFLOW_DIAGNOSTIC 作为布局诊断返回 UiError（不静默）。
        let (mut core, _sender) = core_with(
            0_usize,
            |_state: &usize| -> Element<&'static str> {
                Element::from(
                    crate::layout::HStack::new()
                        .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_5))
                        .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_7))
                        .child(
                            SplitPane::new(
                                SplitDirection::Horizontal,
                                SplitState::new(SplitRatio::HALF),
                            )
                            .first(GelvBox::new())
                            .second(GelvBox::new()),
                        ),
                )
            },
            |_state, _message, _| {},
        );
        core.evaluate_live(Duration::ZERO);
        let error = core
            .layout_frame(GeometrySize::new(400.0, 300.0), None, Duration::ZERO)
            .expect_err("最小和溢出必须返回诊断");
        assert!(
            error
                .message()
                .contains("SplitPane 溢出：min_first + min_second > 可用宽度"),
            "{}",
            error.message()
        );
        assert!(!core.diagnostics().is_empty(), "诊断同时记录在运行时可读表");
    }

    /// 构造一个带已解码位图的来源（可选声明逻辑尺寸）。
    fn image_source_for_tests(
        id: &str,
        w: u32,
        h: u32,
        logical: Option<(f64, f64)>,
    ) -> crate::image::ImageSource {
        let bitmap =
            crate::image::ImageBitmap::from_rgba8(w, h, vec![255_u8; (w * h * 4) as usize])
                .expect("合法位图");
        let source = crate::image::ImageSource::from_decoded(id, 1, bitmap, 1.0).expect("合法来源");
        match logical {
            Some((lw, lh)) => source
                .with_logical_size(GeometrySize::new(lw, lh))
                .expect("合法逻辑尺寸"),
            None => source,
        }
    }

    /// 把公开低层原语转成 crate 内 ImageNode（与其 Element 节点同一份数据）。
    fn image_node_of(view: crate::image::ImageView<()>) -> ImageNode<()> {
        let element = Element::<()>::from(view);
        element.as_image().cloned().expect("ImageView 即 ImageNode")
    }

    /// 图像叶 lowering 的盒子规则（纯 CPU）：Hug/Fixed/Fill 与固有逻辑尺寸/显式规则/缓存元数据；
    /// 盒子在 lowering 时确定，像素不参与；缺失或有歧义时返回统一可读错误。
    #[test]
    #[allow(clippy::too_many_lines)] // 盒子规则矩阵（Hug/Fixed/Fill × 固有/缓存/缺失）逐条展开便于对照。
    fn image_leaf_box_rules_resolve_before_pixels_and_reject_missing_size() {
        use crate::box_model::{FillWeight, SizeRule};
        use crate::image::{ImageView, image_intrinsic_key, image_leaf_box};
        let theme = test_theme();
        let declared = image_source_for_tests("leaf-unit-80x40", 80, 40, Some((80.0, 40.0)));
        let intrinsic_of = |node: &ImageNode<()>| -> GeometrySize {
            let leaf = image_leaf_box(node, &theme, &HashMap::new()).expect("盒子可确定");
            leaf.layout(&theme, GeometrySize::new(400.0, 300.0))
                .geometry
                .border_box
                .size
        };
        let assert_size = |size: GeometrySize, w: f64, h: f64, what: &str| {
            assert!(
                (size.width - w).abs() < 0.001 && (size.height - h).abs() < 0.001,
                "{what}：期望 {w}×{h}，实际 {}×{}",
                size.width,
                size.height
            );
        };
        // 默认 Hug/Hug：固有逻辑尺寸 80×40。
        let hug = image_node_of(ImageView::decorative(declared.clone()));
        assert_size(intrinsic_of(&hug), 80.0, 40.0, "Hug/Hug 用固有逻辑尺寸");
        // Fixed 宽 + Hug 高：高按纵横比补齐（48dp 宽 → 24dp 高）。
        let fixed_width = image_node_of(
            ImageView::decorative(declared.clone()).width(SizeRule::fixed(crate::tokens::SPACE_8)),
        );
        assert_size(
            intrinsic_of(&fixed_width),
            48.0,
            24.0,
            "Fixed 宽 + Hug 高按纵横比",
        );
        // Hug 宽 + Fixed 高：宽按纵横比补齐（48dp 高 → 96dp 宽）。
        let fixed_height = image_node_of(
            ImageView::decorative(declared.clone()).height(SizeRule::fixed(crate::tokens::SPACE_8)),
        );
        assert_size(
            intrinsic_of(&fixed_height),
            96.0,
            48.0,
            "Hug 宽 + Fixed 高按纵横比",
        );
        // Fixed 两侧：按规则尺寸，不强制纵横比。
        let fixed_both = image_node_of(
            ImageView::decorative(declared.clone())
                .width(SizeRule::fixed(crate::tokens::SPACE_8))
                .height(SizeRule::fixed(crate::tokens::SPACE_7)),
        );
        assert_size(
            intrinsic_of(&fixed_both),
            48.0,
            32.0,
            "Fixed/Fixed 按规则尺寸",
        );
        // Fill 宽 + Hug 高：在有界父约束内填充宽度，高度按实际宽度与纵横比（400 × 200）。
        let fill_width = image_node_of(
            ImageView::decorative(declared.clone()).width(SizeRule::fill(FillWeight::ONE)),
        );
        assert_size(
            intrinsic_of(&fill_width),
            400.0,
            200.0,
            "Fill 宽 + Hug 高按纵横比",
        );
        // Hug 宽 + Fill 高：宽度取固有宽 80dp，高度填充 300dp。
        let fill_height = image_node_of(
            ImageView::decorative(declared.clone()).height(SizeRule::fill(FillWeight::ONE)),
        );
        assert_size(intrinsic_of(&fill_height), 80.0, 300.0, "Hug 宽 + Fill 高");
        // Fill/Fill：两轴都由父约束分配（400×300）。
        let fill_both = image_node_of(
            ImageView::decorative(declared.clone())
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE)),
        );
        assert_size(
            intrinsic_of(&fill_both),
            400.0,
            300.0,
            "Fill/Fill 填充父约束",
        );
        // 无固有尺寸：Fixed/Fixed 仍可确定盒；Hug 任一侧需要纵横比或固有尺寸 → 统一错误原文。
        let unknown = image_source_for_tests("leaf-unit-unknown", 16, 16, None);
        let unknown_fixed = image_node_of(
            ImageView::decorative(unknown.clone())
                .width(SizeRule::fixed(crate::tokens::SPACE_8))
                .height(SizeRule::fixed(crate::tokens::SPACE_7)),
        );
        assert_size(
            intrinsic_of(&unknown_fixed),
            48.0,
            32.0,
            "无固有尺寸时 Fixed/Fixed 可确定",
        );
        let missing = "Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源";
        let unknown_hug = image_node_of(ImageView::decorative(unknown.clone()));
        let error = image_leaf_box(&unknown_hug, &theme, &HashMap::new()).expect_err("缺固有尺寸");
        assert_eq!(error.message(), missing);
        let unknown_ratio = image_node_of(
            ImageView::decorative(unknown.clone()).width(SizeRule::fixed(crate::tokens::SPACE_8)),
        );
        let error = image_leaf_box(&unknown_ratio, &theme, &HashMap::new()).expect_err("缺纵横比");
        assert_eq!(error.message(), missing);
        // 已缓存元数据（每窗口图像阶段报告的固有尺寸）参与 Hug：即使来源未声明逻辑尺寸也能确定 64×32。
        let cached_source = image_source_for_tests("leaf-unit-cached", 64, 32, None);
        let cached = image_node_of(ImageView::decorative(cached_source.clone()));
        let mut intrinsics = HashMap::new();
        intrinsics.insert(
            image_intrinsic_key(&cached_source),
            GeometrySize::new(64.0, 32.0),
        );
        let leaf = image_leaf_box(&cached, &theme, &intrinsics).expect("缓存元数据可确定盒");
        let size = leaf
            .layout(&theme, GeometrySize::new(400.0, 300.0))
            .geometry
            .border_box
            .size;
        assert_size(size, 64.0, 32.0, "Hug/Hug 用缓存元数据逻辑尺寸");
    }

    /// 根图像（独立根路径）：ImageView 的 SizeRule 按主题/视口换算为显式 dp 后交给 resolve_box。
    #[test]
    fn image_root_node_converts_size_rules_to_dp_for_resolve_box() {
        use crate::box_model::{FillWeight, SizeRule};
        use crate::image::{ImageView, image_root_node};
        let theme = test_theme();
        let source = image_source_for_tests("leaf-root-80x40", 80, 40, Some((80.0, 40.0)));
        let viewport = GeometrySize::new(400.0, 300.0);
        // Fixed 宽（48dp）+ 默认 Hug 高 → 高按纵横比 24dp。
        let node = image_node_of(
            ImageView::decorative(source.clone()).width(SizeRule::Fixed(crate::tokens::SPACE_8)),
        );
        let resolved = image_root_node(&node, &theme, viewport);
        let size = resolved.resolve_box(None).expect("根规则换算后可解析盒");
        assert!(
            (size.width - 48.0).abs() < 0.001 && (size.height - 24.0).abs() < 0.001,
            "根 Fixed 宽 + Hug 高按纵横比：{}×{}",
            size.width,
            size.height
        );
        // Fill 宽 → 视口 dp 宽 400，高按纵横比 200。
        let node = image_node_of(
            ImageView::decorative(source.clone()).width(SizeRule::fill(FillWeight::ONE)),
        );
        let resolved = image_root_node(&node, &theme, viewport);
        let size = resolved.resolve_box(None).expect("Fill 根规则可解析盒");
        assert!(
            (size.width - 400.0).abs() < 0.001 && (size.height - 200.0).abs() < 0.001,
            "根 Fill 宽按视口宽与纵横比：{}×{}",
            size.width,
            size.height
        );
        // 默认 Hug/Hug 仍是固有逻辑尺寸；规则换算后节点不再保留规则。
        let node = image_node_of(ImageView::decorative(source));
        let resolved = image_root_node(&node, &theme, viewport);
        let size = resolved.resolve_box(None).expect("根 Hug 用固有尺寸");
        assert!(
            (size.width - 80.0).abs() < 0.001 && (size.height - 40.0).abs() < 0.001,
            "根 Hug/Hug 用固有尺寸：{}×{}",
            size.width,
            size.height
        );
    }

    /// 固定 20×10dp 的测试文本叶（CPU 语义测试用；真实排版走 `TextMeasure`）。
    struct FixedLeaf;

    impl crate::box_model::LeafMeasure for FixedLeaf {
        fn measure(
            &self,
            _constraints: crate::box_model::Constraints,
        ) -> crate::box_model::MeasureResult {
            crate::box_model::MeasureResult {
                size: GeometrySize::new(20.0, 10.0),
                baseline: 8.0,
                has_baseline: true,
                intrinsic: crate::box_model::IntrinsicSize::default(),
                overflow: crate::box_model::Overflow::default(),
            }
        }
    }

    /// 测试文本工厂：所有 `Text` 都量成 20×10dp。
    fn fixed_text_factory() -> TextLeafFactory {
        Arc::new(
            |_text: Text| -> Result<Arc<dyn crate::box_model::LeafMeasure>, UiError> {
                Ok(Arc::new(FixedLeaf))
            },
        )
    }

    /// 驱动一帧（带文本工厂）并重建语义树；返回语义快照。
    fn drive_semantics<S: 'static, M: Clone + 'static>(
        core: &mut RuntimeCore<S, M>,
        viewport: GeometrySize,
        now: Duration,
    ) -> Snapshot {
        let factory = fixed_text_factory();
        for _ in 0..MAX_MOUNT_PASSES {
            core.evaluate_live(now);
            let needs = core
                .layout_frame(viewport, Some(&factory), now)
                .expect("布局帧成功");
            if !needs {
                break;
            }
        }
        core.refresh_semantics().expect("语义树构建成功");
        core.semantics_snapshot().expect("语义快照已构建").clone()
    }

    /// 语义动作请求：`ActionRequest::new(node, action)`。
    fn action(node: &str, kind: crate::semantics::Action) -> ActionRequest {
        ActionRequest::new(NodeId::new(node), kind)
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 语义树读回、动作回写与拒绝三类断言在同一挂载场景里顺序展开。
    fn semantics_build_snapshot_actions_focus_and_rejections_use_shared_entries() {
        let (mut core, sender) = core_with(
            0_u32,
            |_state: &u32| -> Element<usize> {
                let stack = crate::layout::VStack::new()
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .child(Element::<usize>::from(Text::heading("设置")))
                    .child(Element::<usize>::from(Text::body("说明文本")))
                    .child(Element::<usize>::from(
                        crate::interaction::Pressable::new(|_| Element::from(small_box()))
                            .role(Role::Button)
                            .name("增加")
                            .semantic_id("inc")
                            .on_press(1_usize),
                    ))
                    .child(Element::<usize>::from(
                        crate::interaction::Pressable::new(|_| Element::from(small_box()))
                            .role(Role::CheckBox)
                            .name("启用")
                            .semantic_id("toggle")
                            .on_press(2_usize),
                    ))
                    .child(Element::<usize>::from(
                        crate::interaction::Pressable::new(|_| Element::from(small_box()))
                            .role(Role::Button)
                            .name("禁用")
                            .semantic_id("disabled")
                            .disabled(true)
                            .on_press(3_usize),
                    ));
                Element::from(stack)
            },
            |state, message, _| *state += message as u32,
        );
        let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
        assert_eq!(snapshot.root().map(NodeId::as_str), Some("window"));
        let window = snapshot.node("window").expect("Window 根");
        assert_eq!(window.role, Role::Window);
        assert_eq!(
            window.name.as_deref(),
            Some(crate::runtime_semantics::ROOT_ACCESSIBLE_NAME)
        );
        assert_eq!(
            window.bounds,
            Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
            "Window 根 bounds 取视口物理像素"
        );
        let heading = snapshot.node("window/heading-1").expect("Heading 节点");
        assert_eq!(heading.role, Role::Heading);
        assert_eq!(heading.name.as_deref(), Some("设置"));
        let body = snapshot.node("window/text-1").expect("Text 节点");
        assert_eq!(body.role, Role::Text);
        assert_eq!(body.name.as_deref(), Some("说明文本"));
        let inc = snapshot.node("window/inc").expect("按钮节点");
        assert_eq!(inc.role, Role::Button);
        assert_eq!(inc.name.as_deref(), Some("增加"));
        assert_eq!(
            inc.actions,
            vec![
                crate::semantics::Action::Invoke,
                crate::semantics::Action::Focus
            ]
        );
        let bounds = inc.bounds.expect("按钮有最终布局 bounds");
        assert!((bounds.width - 48.0).abs() < f64::EPSILON);
        assert!((bounds.height - 32.0).abs() < f64::EPSILON);
        let toggle = snapshot.node("window/toggle").expect("复选框节点");
        assert_eq!(toggle.role, Role::CheckBox);
        assert_eq!(toggle.states.checked, Some(ToggleState::Off));
        assert_eq!(
            toggle.actions,
            vec![
                crate::semantics::Action::Toggle,
                crate::semantics::Action::Focus
            ]
        );
        let disabled = snapshot.node("window/disabled").expect("禁用按钮节点");
        assert!(disabled.states.disabled);
        assert_eq!(snapshot.focus(), None);

        // 语义 Invoke：与指针/键盘同一激活入口 → PressableNode::activate → 消息入队 → update/重建。
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/inc", crate::semantics::Action::Invoke),
                Duration::ZERO
            ),
            ActionOutcome::Handled
        );
        assert_eq!(sender.pending(), 1, "语义激活产生一条消息");
        core.step(Duration::ZERO).expect("消息批次");
        assert_eq!(core.state(), Some(&1_u32));
        // 语义 Focus：FocusCause::AssistiveTech（显示焦点环），快照 states.focused 由树级焦点派生。
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/toggle", crate::semantics::Action::Focus),
                Duration::ZERO
            ),
            ActionOutcome::Handled
        );
        assert_eq!(
            core.focus_model()
                .focused()
                .map(|id| id.as_str().to_owned()),
            Some("focus:/3".to_owned())
        );
        let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
        assert_eq!(snapshot.focus().map(NodeId::as_str), Some("window/toggle"));
        assert!(
            snapshot
                .node("window/toggle")
                .expect("焦点节点")
                .states
                .focused
        );
        // 禁用/缺失/未声明动作：Rejected 且不产生消息。
        let pending_before = sender.pending();
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/disabled", crate::semantics::Action::Invoke),
                Duration::ZERO
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/missing", crate::semantics::Action::Invoke),
                Duration::ZERO
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/inc", crate::semantics::Action::Toggle),
                Duration::ZERO
            ),
            ActionOutcome::Rejected,
            "Button 未声明 Toggle"
        );
        assert_eq!(sender.pending(), pending_before, "拒绝不产生消息");
    }

    #[test]
    fn semantic_modal_marks_dialog_inert_background_and_rejects_background_actions() {
        #[derive(Clone)]
        struct ModalState {
            modal: bool,
            background_presses: u32,
        }
        let (mut core, sender) = core_with(
            ModalState {
                modal: true,
                background_presses: 0,
            },
            |state: &ModalState| -> Element<usize> {
                let background = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                    .role(Role::Button)
                    .name("后台")
                    .semantic_id("bg")
                    .on_press(10_usize);
                let mut stack = crate::layout::VStack::new()
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .child(Element::<usize>::from(background));
                if state.modal {
                    let close = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                        .role(Role::Button)
                        .name("关闭")
                        .semantic_id("close")
                        .on_press(1_usize);
                    let dialog = crate::interaction::FocusScope::new(
                        crate::layout::VStack::new().child(Element::<usize>::from(close)),
                    )
                    .trap(true)
                    .role(Role::Dialog)
                    .name("对话框")
                    .semantic_id("dialog");
                    stack = stack.child(Element::<usize>::from(dialog));
                }
                Element::from(stack)
            },
            |state, message, _| {
                if message == 1 {
                    state.modal = false;
                } else {
                    state.background_presses += 1;
                }
            },
        );
        let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
        let dialog = snapshot.node("window/dialog").expect("Dialog 节点");
        assert_eq!(dialog.role, Role::Dialog);
        assert!(dialog.states.modal);
        assert_eq!(snapshot.modal().map(NodeId::as_str), Some("window/dialog"));
        assert_eq!(snapshot.focus().map(NodeId::as_str), Some("window/close"));
        let background = snapshot.node("window/bg").expect("后台按钮");
        assert!(!background.accessible, "模态后台对辅助技术不可达");
        // 后台语义动作在语义层拒绝（不可达），不产生消息。
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/bg", crate::semantics::Action::Invoke),
                Duration::ZERO
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(sender.pending(), 0);
        // Dismiss：Dialog 声明了 Dismiss；这里是独立 FocusScope trap（不经浮层宿主），没有可关闭的浮层声明，
        // sink 拒绝且无副作用（overlay 托管的 Dialog 会经 OverlayWiring::dismiss_scope 关闭）。
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/dialog", crate::semantics::Action::Dismiss),
                Duration::ZERO
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(sender.pending(), 0);
        // 关闭按钮 Invoke → 消息 → 重建移除对话框 → 后台恢复可达。
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/close", crate::semantics::Action::Invoke),
                Duration::ZERO
            ),
            ActionOutcome::Handled
        );
        core.step(Duration::ZERO).expect("消息批次");
        let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
        assert!(
            snapshot.node("window/dialog").is_none(),
            "关闭后对话框节点移除"
        );
        assert_eq!(snapshot.modal(), None);
        assert!(snapshot.node("window/bg").expect("后台按钮").accessible);
        assert_eq!(
            core.dispatch_semantic_action(
                &action("window/bg", crate::semantics::Action::Invoke),
                Duration::ZERO
            ),
            ActionOutcome::Handled
        );
        core.step(Duration::ZERO).expect("消息批次");
        assert_eq!(core.state().expect("状态").background_presses, 1);
    }

    #[test]
    fn semantic_adaptive_hides_unselected_plans_by_origin() {
        let make_button = |name: &str, id: &str| -> Element<usize> {
            Element::from(
                crate::interaction::Pressable::new(|_| Element::from(small_box()))
                    .role(Role::Button)
                    .name(name)
                    .semantic_id(id)
                    .on_press(1_usize),
            )
        };
        let (mut core, _sender) = core_with(
            0_usize,
            move |_state: &usize| -> Element<usize> {
                Element::from(
                    crate::layout::Adaptive::new()
                        .compact(make_button("紧凑", "compact"))
                        .medium(make_button("中屏", "medium"))
                        .expanded(make_button("宽屏", "wide")),
                )
            },
            |_state, _message, _| {},
        );
        // 400dp 内容宽度 → Compact：只保留 Compact 方案的语义子树。
        let compact = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
        let ids: Vec<&str> = compact
            .nodes()
            .iter()
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(ids, vec!["window", "window/compact"]);
        assert!(
            compact
                .node("window/compact")
                .expect("紧凑节点")
                .bounds
                .is_some(),
            "选中方案节点有 bounds"
        );
        // 1200dp → Expanded：隐藏 Compact/Medium 方案，只保留 Expanded。
        let wide = drive_semantics(&mut core, GeometrySize::new(1200.0, 300.0), Duration::ZERO);
        let ids: Vec<&str> = wide.nodes().iter().map(|node| node.id.as_str()).collect();
        assert_eq!(ids, vec!["window", "window/wide"]);
    }

    #[test]
    fn semantic_split_divider_exposes_separator_and_semantic_errors_reach_caller() {
        let split_state = crate::layout::SplitState::new(crate::layout::SplitRatio::HALF);
        let state_for_view = split_state.clone();
        let (mut core, _sender) = core_with(
            0_usize,
            move |_state: &usize| -> Element<usize> {
                Element::from(
                    crate::layout::SplitPane::new(
                        crate::layout::SplitDirection::Horizontal,
                        state_for_view.clone(),
                    )
                    .divider_name("调整侧栏宽度")
                    .first(Element::<usize>::from(small_box()))
                    .second(Element::<usize>::from(small_box())),
                )
            },
            |_state, _message, _| {},
        );
        let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
        let separator = snapshot
            .nodes()
            .iter()
            .find(|node| node.role == Role::Separator)
            .expect("分隔条 Separator 节点");
        assert_eq!(separator.name.as_deref(), Some("调整侧栏宽度"));
        assert_eq!(separator.id.as_str(), "window/separator-1");
        let bounds = separator.bounds.expect("分隔条有最终布局 bounds");
        assert!(
            bounds.width >= 8.0,
            "分隔条命中区至少 8dp（{}）",
            bounds.width
        );
        assert!(
            core.dispatch_semantic_action(
                &action("window/separator-1", crate::semantics::Action::Focus),
                Duration::ZERO
            ) == ActionOutcome::Rejected,
            "Separator 在闭集动作表里没有 Focus 动作"
        );
        // 语义作者错误不以日志吞掉：`refresh_semantics` 返回可读 UiError。
        let (mut bad, _sender) = core_with(
            0_usize,
            |_state: &usize| -> Element<usize> {
                let a = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                    .role(Role::Button)
                    .name("一")
                    .semantic_id("dup");
                let b = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                    .role(Role::Button)
                    .name("二")
                    .semantic_id("dup");
                Element::from(
                    crate::layout::VStack::new()
                        .child(Element::from(a))
                        .child(Element::from(b)),
                )
            },
            |_state, _message, _| {},
        );
        let factory = fixed_text_factory();
        bad.evaluate_live(Duration::ZERO);
        bad.layout_frame(
            GeometrySize::new(400.0, 300.0),
            Some(&factory),
            Duration::ZERO,
        )
        .expect("布局成功");
        let error = bad.refresh_semantics().expect_err("重复语义 id 是作者错误");
        assert!(
            error.message().contains("语义节点 id 重复"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn semantic_image_root_alt_or_decorative_and_text_root_keep_window_bounds() {
        // 信息性图像根：Role::Image + alt 名称 + 视口 bounds；Window 根仍持有视口 bounds。
        let (mut core, _sender) = core_with(
            0_usize,
            |_state: &usize| -> Element<usize> {
                Element::from(crate::image::ImageNode::<usize>::empty().alt("示意图"))
            },
            |_state, _message, _| {},
        );
        core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
        core.refresh_semantics().expect("图像根语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let ids: Vec<&str> = snapshot
            .nodes()
            .iter()
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(ids, vec!["window", "window/image-1"]);
        assert_eq!(
            snapshot.node("window").expect("Window 根").bounds,
            Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
        );
        let image = snapshot.node("window/image-1").expect("图像语义节点");
        assert_eq!(image.role, Role::Image);
        assert_eq!(image.name.as_deref(), Some("示意图"));
        assert_eq!(
            image.bounds,
            Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
            "信息性图像根 bounds 取视口"
        );
        // 装饰性图像根不产生语义节点（只有 Window 根）。
        let (mut core, _sender) = core_with(
            0_usize,
            |_state: &usize| -> Element<usize> {
                Element::from(crate::image::ImageNode::<usize>::empty().decorative())
            },
            |_state, _message, _| {},
        );
        core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
        core.refresh_semantics().expect("装饰性图像根语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let ids: Vec<&str> = snapshot
            .nodes()
            .iter()
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(ids, vec!["window"]);
        // Text 根：Window 根 bounds 取视口，文本节点占根元素身份路径 `/` 但不偷走 Window bounds。
        let (mut core, _sender) = core_with(
            0_usize,
            |_state: &usize| -> Element<usize> { Element::from(Text::heading("标题")) },
            |_state, _message, _| {},
        );
        core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
        core.refresh_semantics().expect("Text 根语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        assert_eq!(
            snapshot.node("window").expect("Window 根").bounds,
            Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
            "Text 根不覆盖 Window 根 bounds"
        );
        let text = snapshot.node("window/heading-1").expect("Heading 节点");
        assert_eq!(text.name.as_deref(), Some("标题"));
        assert_eq!(text.bounds, None, "Text 根没有布局帧，不写文本 bounds");
    }

    /// 图像加载失败的可读描述：适配层报告失败项（根图像身份路径 `/`）后，信息性图像语义节点
    /// 带描述「无法加载图片」且名称（alt）保留；失败项清除后描述消失。装饰性图像仍不建节点。
    #[test]
    fn semantic_image_failure_sets_readable_description_and_clears() {
        let (mut core, _sender) = core_with(
            0_usize,
            |_state: &usize| -> Element<usize> {
                Element::from(crate::image::ImageNode::<usize>::empty().alt("示意图"))
            },
            |_state, _message, _| {},
        );
        core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
        core.set_image_failures(BTreeSet::from(["/".to_owned()]));
        core.refresh_semantics().expect("失败图像语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let image = snapshot.node("window/image-1").expect("图像语义节点");
        assert_eq!(
            image.name.as_deref(),
            Some("示意图"),
            "加载失败仍保留 alt 名称"
        );
        assert_eq!(
            image.description.as_deref(),
            Some("无法加载图片"),
            "加载失败给出可读描述（不只靠占位图形）"
        );
        core.set_image_failures(BTreeSet::new());
        core.refresh_semantics().expect("失败清除后语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let image = snapshot.node("window/image-1").expect("图像语义节点");
        assert_eq!(image.description, None, "失败清除后描述消失");
    }

    /// 闭合浮层内容不 lowering、打开后才 lowering：声明关闭且不在浮层宿主的 Popup 内容即使含 VirtualList
    /// 也不建立内容场景/虚拟列表内核（未打开视图不因内容子树失败）；声明打开后同一内容进入 lowering 管线
    /// （内容内 VirtualList 已受支持：以 `overlay:` 前缀接入同一内核表并产出内容场景）。
    #[test]
    fn closed_overlay_content_is_not_lowered_until_open() {
        let view = move |open: bool| -> Element<usize> {
            let state: crate::scroll::VirtualListState<u32> =
                crate::scroll::VirtualListState::new();
            let calls = Rc::new(Cell::new(0));
            let key_calls = Rc::new(Cell::new(0));
            let content: Element<usize> = virtual_list_view(&state, &calls, &key_calls, None);
            let trigger = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                .role(Role::Button)
                .name("打开")
                .semantic_id("trigger");
            let popup: Element<usize> = crate::overlays::Popup::new(trigger)
                .open(open)
                .content(content)
                .into();
            Element::from(crate::layout::VStack::new().child(popup))
        };
        let factory = fixed_text_factory();
        let viewport = GeometrySize::new(400.0, 300.0);
        let (mut closed, _sender) = core_with(
            0_usize,
            move |_state: &usize| view(false),
            |_state, _message, _sender| {},
        );
        closed.evaluate_live(Duration::ZERO);
        closed
            .layout_frame(viewport, Some(&factory), Duration::ZERO)
            .expect("闭合浮层内容不 lowering，不因内容子树失败");
        let closed_scene = closed.frame().expect("闭合浮层已布局一帧");
        assert!(
            closed_scene.overlay_contents.is_empty(),
            "闭合浮层不建立内容场景：{:?}",
            closed_scene.overlay_contents.keys().collect::<Vec<_>>()
        );
        assert!(
            !closed
                .mount
                .seen_virtual
                .iter()
                .any(|origin| origin.starts_with("overlay:")),
            "闭合浮层内容里的 VirtualList 不进入挂载表：{:?}",
            closed.mount.seen_virtual
        );
        let (mut opened, _sender) = core_with(
            0_usize,
            move |_state: &usize| view(true),
            |_state, _message, _sender| {},
        );
        opened.evaluate_live(Duration::ZERO);
        opened
            .layout_frame(viewport, Some(&factory), Duration::ZERO)
            .expect("打开的浮层内容 lowering 成功（内容内 VirtualList 已受支持）");
        let opened_scene = opened.frame().expect("打开浮层已布局一帧");
        assert_eq!(
            opened_scene.overlay_contents.len(),
            1,
            "打开后浮层内容 lowering 并产出内容场景"
        );
        assert!(
            opened
                .mount
                .seen_virtual
                .iter()
                .any(|origin| origin.starts_with("overlay:")),
            "打开后浮层内容里的 VirtualList 以 overlay 前缀接入同一内核表：{:?}",
            opened.mount.seen_virtual
        );
    }
    /// 低层图标（`IconGlyph`）在运行时：四 profile 下 lowering 捕获 → 布局后解析出绘制项
    /// （尺寸/位置/tone 颜色/裁剪）与信息性图标的独立语义记录（Role::Image + 名称 + 附着属性 + 路径）；
    /// 装饰性图标不进语义记录，图标不注册 Pressable/Scope 目标；语义树中信息性图标为无动作、不可聚焦的
    /// Role::Image 节点（名称、外层 semantic_id、bounds = 最终 border box 的物理像素），装饰性图标不入树。
    #[test]
    #[allow(clippy::too_many_lines)] // 四 profile 循环内完整展开场景构造、绘制项与语义记录断言。
    fn icon_glyph_records_paint_items_and_image_semantics() {
        /// 测试用空 update：忽略状态与消息（图标场景不产生激活消息）。
        fn ignore_update(_state: &mut (), _message: usize, _sender: &MessageSender<usize>) {}
        use crate::icons::{IconGlyph, IconSize};
        use crate::layout::Frame;
        use crate::typography::TextTone;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
        let bundle = gelv_theme::ThemeBundle::from_theme_dir(dir, &adapter);
        for profile in gelv_theme::ThemeProfile::ALL {
            let theme = Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备");
            let text_primary = crate::color::resolve(theme.snapshot(), crate::tokens::TEXT_PRIMARY);
            let text_danger = crate::color::resolve(theme.snapshot(), crate::tokens::TEXT_DANGER);
            let text_muted = crate::color::resolve(theme.snapshot(), crate::tokens::TEXT_MUTED);
            let view = |_state: &()| -> Element<usize> {
                Element::from(
                    Frame::<usize>::column()
                        .width(crate::box_model::SizeRule::fill(
                            crate::box_model::FillWeight::ONE,
                        ))
                        .height(crate::box_model::SizeRule::fill(
                            crate::box_model::FillWeight::ONE,
                        ))
                        .background(crate::tokens::BG_CANVAS)
                        .child(
                            IconGlyph::new(Icon::Info)
                                .size(IconSize::Lg)
                                .tone(TextTone::Primary),
                        )
                        .child(
                            IconGlyph::new(Icon::Check)
                                .size(IconSize::Md)
                                .tone(TextTone::Danger),
                        )
                        .child(
                            Element::<usize>::from(
                                IconGlyph::new(Icon::Warning)
                                    .size(IconSize::Sm)
                                    .tone(TextTone::Muted)
                                    .accessible_name("警告提示"),
                            )
                            .semantic_id("warn"),
                        ),
                )
            };
            let sender = MessageSender::new();
            let initial = view(&());
            initial.validate().expect("测试初始视图必须有效");
            check_mountable(&initial).expect("图标根必须可挂载");
            let parts = ViewHostParts {
                theme,
                state: (),
                view: Box::new(view),
                update: Box::new(ignore_update),
                app_scale: 1.0,
                reduced_motion: ReducedMotion::Full,
                clock: Arc::new(SystemClock::new()),
                initial,
                sender,
            };
            let mut core = RuntimeCore::new(parts);
            drive_frame(&mut core, Duration::ZERO);
            let scene = core.frame().expect("已布局一帧");
            assert_eq!(
                scene.icon_items.len(),
                3,
                "{profile:?} 三个图标都应产出绘制项"
            );
            let expected = [
                (Icon::Info, Rect::new(0.0, 0.0, 24.0, 24.0), text_primary),
                (Icon::Check, Rect::new(0.0, 24.0, 20.0, 20.0), text_danger),
                (Icon::Warning, Rect::new(0.0, 44.0, 16.0, 16.0), text_muted),
            ];
            for (item, (icon, rect, color)) in scene.icon_items.iter().zip(expected) {
                assert_eq!(item.icon, icon, "{profile:?}");
                assert_eq!(
                    item.rect, rect,
                    "{profile:?} 图标槽最终 border box 由 size.icon.* 与列布局决定"
                );
                assert_eq!(
                    item.color, color,
                    "{profile:?} tone 与文字同口径解析 color.text.*"
                );
                assert!(item.clip.is_none(), "{profile:?} 无裁剪祖先时 clip 为空");
            }
            let records = core.icon_semantic_records();
            assert_eq!(records.len(), 1, "{profile:?} 仅信息性图标产出语义记录");
            let record = &records[0];
            assert_eq!(record.role, Role::Image);
            assert_eq!(record.name, "警告提示");
            assert_eq!(record.key, "/2");
            assert_eq!(record.box_path, vec![2]);
            assert_eq!(record.rect, Rect::new(0.0, 44.0, 16.0, 16.0));
            assert_eq!(
                record
                    .attrs
                    .id
                    .as_ref()
                    .map(crate::semantics::SemanticId::as_str),
                Some("warn"),
                "外层 Element::semantic_id 附着到图标语义记录"
            );
            assert!(record.laid_path.is_some(), "记录布局后的 laid 路径");
            assert!(
                core.semantic_records().is_empty(),
                "{profile:?} 图标不注册 Pressable/Scope 目标，也不另生成 Attrs 记录"
            );
            // 语义树（runtime-uia 已接）：信息性图标作为不可聚焦、无动作的 Role::Image 节点进入语义树
            //（名称取可访问名称、id 来自外层 semantic_id、bounds 取最终 border box 的物理像素）；
            // 两枚装饰性图标不产生语义节点。
            core.refresh_semantics().expect("图标语义树构建成功");
            let snapshot = core.semantics_snapshot().expect("语义快照已构建");
            let images: Vec<&crate::semantics::NodeSnapshot> = snapshot
                .nodes()
                .iter()
                .filter(|node| node.role == Role::Image)
                .collect();
            assert_eq!(
                images.len(),
                1,
                "{profile:?} 仅信息性图标进入语义树（装饰性图标不存在）"
            );
            let image = images[0];
            assert_eq!(image.name.as_deref(), Some("警告提示"));
            assert_eq!(
                image.id.as_str(),
                "window/warn",
                "{profile:?} 图标语义 id 来自外层 semantic_id"
            );
            assert!(image.actions.is_empty(), "{profile:?} 信息性图标无动作");
            assert!(
                !image.states.disabled && !image.states.focused,
                "{profile:?} 信息性图标不可聚焦且非禁用"
            );
            assert_eq!(
                image.bounds,
                Some(crate::semantics::PixelBounds::new(0.0, 44.0, 16.0, 16.0)),
                "{profile:?} 图标语义 bounds 取最终 border box 的物理像素"
            );
        }
    }

    /// 布局内图像叶进入 `semantic_records`（alt/装饰性；`m4-uia` 语义树消费：信息性 → `Role::Image` +
    /// alt 名称，装饰性 → 标记隐藏）。根图像的语义由 `m4-uia` 从根元素读取（不在 `image_items` 表）。
    #[test]
    fn image_leaves_export_semantic_records_with_alt_and_decorative_flag() {
        use crate::image::{ImageSource, ImageView};
        let source: ImageSource =
            image_source_for_tests("semantic-image", 32, 32, Some((32.0, 32.0)));
        let view_source = source.clone();
        let view = move |_state: &()| -> Element<()> {
            Element::from(
                crate::layout::HStack::<()>::new()
                    .child(ImageView::new(view_source.clone(), "收件人头像"))
                    .child(ImageView::<()>::decorative(view_source.clone())),
            )
        };
        let (mut core, _sender) = core_with((), view, |_state, _message, _sender| {});
        drive_frame(&mut core, Duration::ZERO);
        let records = core.semantic_records();
        let find = |key: &str| -> &SemanticRecord {
            records
                .iter()
                .find(|record| record.key == key)
                .unwrap_or_else(|| {
                    panic!(
                        "应存在图像语义记录 {key}；现有记录键 {:?}",
                        records
                            .iter()
                            .map(|record| record.key.as_str())
                            .collect::<Vec<_>>()
                    )
                })
        };
        let informational = find("/0");
        match &informational.kind {
            SemanticRecordKind::Image { name, decorative } => {
                assert_eq!(
                    name.as_deref(),
                    Some("收件人头像"),
                    "信息性图像记录带 alt 名称"
                );
                assert!(!decorative, "信息性图像不标记装饰性");
            }
            other => panic!("信息性图像记录应为 Image，实际 {other:?}"),
        }
        assert_eq!(informational.box_path, vec![0]);
        assert_eq!(informational.laid_path, Some(vec![0]));
        let decorative = find("/1");
        match &decorative.kind {
            SemanticRecordKind::Image { name, decorative } => {
                assert_eq!(name.as_deref(), None, "装饰性图像不带 alt 名称");
                assert!(
                    *decorative,
                    "装饰性图像记录带 decorative 标志（语义树据此隐藏）"
                );
            }
            other => panic!("装饰性图像记录应为 Image，实际 {other:?}"),
        }
        let _ = source;
    }

    // ===== 文本输入运行时挂接 CPU 测试（挂载/布局/IME 模拟/焦点/语义/SetValue/双绑定） =====

    use crate::focus::PointerButton;
    use crate::text_input::{TextInput, TextInputState};
    use crate::text_input_wiring::{ImeEvent, MemoryClipboard};
    use crate::typography::{FontCatalog, MeasureShaper, ShapeRequest, ShapeResult};

    #[derive(Clone)]
    struct InputApp {
        input: TextInputState,
        second: Option<TextInputState>,
        read_only: bool,
        disabled: bool,
        duplicate: bool,
        /// 语义视图是否处于错误态（invalid + error_message 关系 + 错误文本节点）。
        error: bool,
        log: Vec<&'static str>,
    }

    impl InputApp {
        fn single(text: &str) -> Self {
            let input = TextInputState::single_line();
            input.set_text(text);
            Self {
                input,
                second: None,
                read_only: false,
                disabled: false,
                duplicate: false,
                error: false,
                log: Vec::new(),
            }
        }
    }

    fn input_node(
        input: &TextInputState,
        read_only: bool,
        disabled: bool,
    ) -> Element<&'static str> {
        TextInput::new(input.clone())
            .placeholder("输入")
            .read_only(read_only)
            .disabled(disabled)
            .on_change("change")
            .on_submit("submit")
            .on_focus("focus")
            .on_blur("blur")
            .into()
    }

    fn input_view(state: &InputApp) -> Element<&'static str> {
        let mut stack = crate::layout::VStack::<&'static str>::new().child(input_node(
            &state.input,
            state.read_only,
            state.disabled,
        ));
        if let Some(second) = &state.second {
            stack = stack.child(input_node(second, false, false));
        }
        if state.duplicate {
            stack = stack.child(input_node(&state.input, state.read_only, state.disabled));
        }
        stack.into()
    }

    fn input_update(
        state: &mut InputApp,
        message: &'static str,
        _sender: &MessageSender<&'static str>,
    ) {
        state.log.push(message);
    }

    /// 带语义附着（label/description/error 关系、required/invalid）的文本输入视图：
    /// 字段框架产出的语义形状（顶层作用域 `window` 下相对 id：label/input/description/error）。
    fn semantic_input_view(state: &InputApp) -> Element<&'static str> {
        let mut input = TextInput::<&'static str>::new(state.input.clone())
            .required(true)
            .read_only(state.read_only)
            .disabled(state.disabled)
            .semantic_id("input")
            .labelled_by("label")
            .described_by("description")
            .on_change("change")
            .on_focus("focus")
            .on_blur("blur");
        if state.error {
            input = input.invalid(true).error_message("error");
        }
        let mut stack = crate::layout::VStack::<&'static str>::new()
            .child(Element::from(Text::label("收件人")).semantic_id("label"))
            .child(input)
            .child(Element::from(Text::caption("请填写")).semantic_id("description"));
        if state.error {
            stack = stack.child(
                Element::from(Text::caption("不能为空"))
                    .semantic_id("error")
                    .semantic_live(crate::semantics::Live::Polite),
            );
        }
        stack.into()
    }

    /// 固定规则 mock 塑形：ASCII/标点 8dp、空格 4dp、非 ASCII 16dp；行盒 20 高 / 15 基线。
    struct MockShaper;

    impl MeasureShaper for MockShaper {
        fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
            let width: f64 = request
                .text
                .chars()
                .map(|ch| match ch {
                    ' ' => 4.0,
                    c if c.is_ascii() => 8.0,
                    _ => 16.0,
                })
                .sum();
            ShapeResult {
                width,
                height: 20.0,
                baseline: 15.0,
            }
        }
    }

    struct InputIo {
        catalog: Arc<FontCatalog>,
        shaper: MockShaper,
        clipboard: MemoryClipboard,
    }

    impl InputIo {
        fn new() -> Self {
            let catalog = FontCatalog::from_bundled_dir(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
            )
            .expect("打包字体目录");
            Self {
                catalog: Arc::new(catalog),
                shaper: MockShaper,
                clipboard: MemoryClipboard::with_text("粘贴"),
            }
        }

        fn factory(&self, theme: &Theme) -> TextLeafFactory {
            layout::typography_text_factory(
                Arc::clone(&self.catalog),
                theme.clone(),
                Arc::new(MockShaper),
            )
        }

        fn env(&mut self) -> TextInputEnv<'_> {
            TextInputEnv {
                shaper: &self.shaper,
                catalog: self.catalog.as_ref(),
                clipboard: &mut self.clipboard,
                scroll: None,
                page_lines: 3,
            }
        }
    }

    /// 驱动一帧文本输入布局（求值 → 录制/工厂 → layout_frame_with 带环境），直到不再请求重排。
    fn drive_input_frame<S: Clone + 'static>(
        core: &mut RuntimeCore<S, &'static str>,
        io: &mut InputIo,
        now: Duration,
    ) {
        for _ in 0..MAX_MOUNT_PASSES {
            core.evaluate_live(now);
            let theme = core.theme.clone();
            let factory = io.factory(&theme);
            let mut env = io.env();
            let needs = core
                .layout_frame_with(
                    GeometrySize::new(400.0, 300.0),
                    Some(&factory),
                    now,
                    Some(&mut env),
                )
                .expect("文本输入布局帧成功");
            if !needs {
                return;
            }
        }
    }

    /// 布局 + 处理所有入队消息（update → rebuild），直到没有待处理消息。
    fn settle_input<S: Clone + 'static>(
        core: &mut RuntimeCore<S, &'static str>,
        io: &mut InputIo,
        now: Duration,
    ) {
        for _ in 0..8 {
            drive_input_frame(core, io, now);
            let stats = core.step(now).expect("消息批处理成功");
            if stats.messages == 0 {
                return;
            }
        }
    }

    /// 按下并释放指针（左键）于给定窗口 dp 点。
    fn click_input<S: Clone + 'static>(
        core: &mut RuntimeCore<S, &'static str>,
        io: &mut InputIo,
        position: Point,
        now: Duration,
    ) {
        let hit = core.pointer_hit_at(position);
        let mut env = io.env();
        core.handle_pointer_with(
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
                hit,
            },
            now,
            Some(&mut env),
        );
        let hit = core.pointer_hit_at(position);
        let mut env = io.env();
        core.handle_pointer_with(
            PointerEvent::Up {
                position,
                button: PointerButton::Primary,
                hit,
            },
            now,
            Some(&mut env),
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 挂载/首帧场景/聚焦/IME 组字/提交/取消的顺序场景展开。
    fn text_input_cpu_mount_layout_ime_commit_cancel_and_scene() {
        let now = Duration::ZERO;
        let theme = test_theme();
        let (mut core, _sender) = core_with(InputApp::single(""), input_view, input_update);
        let mut io = InputIo::new();
        settle_input(&mut core, &mut io, now);
        let scene = core.frame().expect("布局后场景");
        assert_eq!(scene.text_inputs.len(), 1, "TextInput 节点已挂载");
        let placement = &scene.text_inputs[0];
        assert_eq!(placement.role, TextRole::Body);
        assert_eq!(placement.placeholder.as_deref(), Some("输入"));
        assert!(!placement.focused, "初始未聚焦");
        assert!(
            scene.text_items.is_empty(),
            "文本输入叶不进通用文本项（避免重复绘制）"
        );
        // 文本输入文本只出现在通用场景之外（适配层按 placement 单独排版）；语义记录包含 TextInput。
        let records = core.semantic_records();
        let sem = records
            .iter()
            .find_map(|record| match &record.kind {
                SemanticRecordKind::TextInput(sem) => Some(sem),
                _ => None,
            })
            .expect("语义记录含 TextInput");
        assert_eq!(sem.role, crate::semantics::Role::TextInput);
        assert_eq!(sem.value, "");
        assert!(sem.accepts_set_value);
        // 首次点击聚焦：on_focus 消息、场景焦点状态。
        click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").log, vec!["focus"]);
        let scene = core.frame().expect("聚焦后场景");
        assert!(scene.text_inputs[0].focused);
        // IME：preedit 更新不写已提交文本、不发 on_change。
        {
            let mut env = io.env();
            assert!(core.handle_ime(
                ImeEvent::Start {
                    preedit: "ni".to_owned(),
                    caret: None
                },
                now,
                &mut env
            ));
            let mut env = io.env();
            let _ = core.handle_ime(
                ImeEvent::Update {
                    preedit: "nihao".to_owned(),
                    caret: Some(2),
                },
                now,
                &mut env,
            );
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(
            core.state().expect("状态").input.text(),
            "",
            "preedit 不写已提交文本"
        );
        assert_eq!(
            core.state().expect("状态").log,
            vec!["focus"],
            "组字不发 on_change"
        );
        let scene = core.frame().expect("组字场景");
        assert_eq!(scene.text_inputs[0].display.text, "nihao");
        assert!(
            scene.text_inputs[0].display.composition.is_some(),
            "显示快照带组字区间"
        );
        // 提交：一次 on_change、文本写入；语义 record 的 value 是已提交文本（不含 preedit）。
        {
            let mut env = io.env();
            assert!(core.handle_ime(
                ImeEvent::Commit {
                    text: Some("你".to_owned())
                },
                now,
                &mut env
            ));
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").input.text(), "你");
        assert_eq!(core.state().expect("状态").log, vec!["focus", "change"]);
        let records = core.semantic_records();
        let sem = records
            .iter()
            .find_map(|record| match &record.kind {
                SemanticRecordKind::TextInput(sem) => Some(sem),
                _ => None,
            })
            .expect("语义记录");
        assert_eq!(sem.value, "你");
        assert_eq!(sem.selection.range(), 3..3, "提交后光标在文本末尾");
        // 取消组字：不改文本、不发 on_change。
        {
            let mut env = io.env();
            let _ = core.handle_ime(
                ImeEvent::Start {
                    preedit: "hao".to_owned(),
                    caret: None,
                },
                now,
                &mut env,
            );
            let mut env = io.env();
            let _ = core.handle_ime(ImeEvent::Cancel, now, &mut env);
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(
            core.state().expect("状态").input.text(),
            "你",
            "取消组字丢弃 preedit"
        );
        assert_eq!(core.state().expect("状态").log, vec!["focus", "change"]);
        let _ = theme;
    }

    #[test]
    fn text_input_cpu_tab_blur_commits_preedit_and_set_value_rules() {
        let now = Duration::ZERO;
        let mut app = InputApp::single("ab");
        let second = TextInputState::single_line();
        second.set_text("cd");
        app.second = Some(second.clone());
        let (mut core, _sender) = core_with(app, input_view, input_update);
        let mut io = InputIo::new();
        settle_input(&mut core, &mut io, now);
        // 点击第一个输入：行高 20dp（MockShaper），两输入在 VStack 中上下排列（y=0..20、y=20..40）。
        click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").log, vec!["focus"]);
        // 组字中 Tab：失焦提交 preedit（先 on_change 再 on_blur），焦点进入第二个输入（on_focus）。
        {
            let mut env = io.env();
            let _ = core.handle_ime(
                ImeEvent::Start {
                    preedit: "ni".to_owned(),
                    caret: None,
                },
                now,
                &mut env,
            );
            let mut env = io.env();
            assert!(core.handle_key_with(KeyEvent::press(Key::Tab), now, Some(&mut env)));
        }
        settle_input(&mut core, &mut io, now);
        let state = core.state().expect("状态");
        assert_eq!(
            state.input.text(),
            "anib",
            "失焦提交 preedit 到已提交文本（光标在 a 后、b 前）"
        );
        assert_eq!(state.log, vec!["focus", "change", "blur", "focus"]);
        let records = core.semantic_records();
        let values: Vec<String> = records
            .iter()
            .filter_map(|record| match &record.kind {
                SemanticRecordKind::TextInput(sem) => Some(sem.value.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(values, vec!["anib".to_owned(), "cd".to_owned()]);
        // SetValue 语义动作：按身份路径 /0（第一个输入）写入，只发一次 on_change；相同值不发；只读/禁用拒绝。
        {
            let mut env = io.env();
            assert!(core.set_text_input_value("/0", "新的", now, Some(&mut env)));
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").input.text(), "新的");
        let log_len = core.state().expect("状态").log.len();
        {
            let mut env = io.env();
            // 相同值：已处理（consumed）但不改文本、不发消息（on_change 仅在文本变化时）。
            let _ = core.set_text_input_value("/0", "新的", now, Some(&mut env));
            let mut env = io.env();
            assert!(
                !core.set_text_input_value("/9", "x", now, Some(&mut env)),
                "未知身份路径无效果"
            );
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").input.text(), "新的");
        assert_eq!(
            core.state().expect("状态").log.len(),
            log_len,
            "相同值不发消息"
        );
        // 只读：拒绝 SetValue、拒绝键入；语义 read_only 且不接受 SetValue。
        let mut ro = InputApp::single("abc");
        ro.read_only = true;
        let (mut core_ro, _s) = core_with(ro, input_view, input_update);
        settle_input(&mut core_ro, &mut io, now);
        click_input(&mut core_ro, &mut io, Point::new(10.0, 10.0), now);
        settle_input(&mut core_ro, &mut io, now);
        assert_eq!(
            core_ro.state().expect("状态").log,
            vec!["focus"],
            "只读可聚焦"
        );
        {
            let mut env = io.env();
            assert!(!core_ro.set_text_input_value("/0", "x", now, Some(&mut env)));
            let mut env = io.env();
            let _ =
                core_ro.handle_key_with(KeyEvent::press(Key::Character('x')), now, Some(&mut env));
        }
        settle_input(&mut core_ro, &mut io, now);
        assert_eq!(
            core_ro.state().expect("状态").input.text(),
            "abc",
            "只读不改文本"
        );
        let sem = core_ro
            .semantic_records()
            .iter()
            .find_map(|record| match &record.kind {
                SemanticRecordKind::TextInput(sem) => Some(sem.clone()),
                _ => None,
            })
            .expect("只读语义");
        assert!(sem.read_only && !sem.accepts_set_value);
        let _ = second;
    }

    #[test]
    fn text_input_cpu_disabled_semantics_and_duplicate_binding_diagnostic() {
        let now = Duration::ZERO;
        let mut app = InputApp::single("abc");
        app.disabled = true;
        let (mut core, _sender) = core_with(app, input_view, input_update);
        let mut io = InputIo::new();
        settle_input(&mut core, &mut io, now);
        assert!(
            core.pointer_hit_at(Point::new(10.0, 10.0))
                .is_some_and(|hit| !hit.accepts_pointer),
            "禁用文本输入命中但不可交互"
        );
        click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
        settle_input(&mut core, &mut io, now);
        assert!(
            core.state().expect("状态").log.is_empty(),
            "禁用不聚焦不发消息"
        );
        let sem = core
            .semantic_records()
            .iter()
            .find_map(|record| match &record.kind {
                SemanticRecordKind::TextInput(sem) => Some(sem.clone()),
                _ => None,
            })
            .expect("禁用语义");
        assert!(sem.disabled && !sem.accepts_set_value);
        // 双绑定诊断：初始视图的重复绑定在 check_mountable 阶段报告（开窗前/重建前）。
        let shared = TextInputState::single_line();
        let one: Element<&'static str> = input_node(&shared, false, false);
        let two: Element<&'static str> = input_node(&shared, false, false);
        let tree: Element<&'static str> = crate::layout::VStack::<&'static str>::new()
            .child(one)
            .child(two)
            .into();
        let error = check_mountable(&tree).expect_err("双绑定必须报错");
        assert!(
            error.message().contains("TextInputState 同时被")
                && error.message().contains("一个缓冲区只能有一个可编辑控件"),
            "{}",
            error.message()
        );
        // 运行中重建出现双绑定：rebuild 失败、旧树保留。
        if let Some(state) = core.state.as_mut() {
            state.duplicate = true;
        }
        let error = core.rebuild().expect_err("重建双绑定必须报错");
        assert!(
            error.message().contains("一个缓冲区只能有一个可编辑控件"),
            "{}",
            error.message()
        );
        assert!(core.current().is_some(), "失败重建不替换当前树");
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 语义树读回 → SetValue → Focus → 只读拒绝的顺序场景展开。
    fn text_input_cpu_semantics_tree_setvalue_focus_and_required_relations() {
        use crate::semantics::{Action, ActionOutcome, ActionRequest, ActionValue, NodeId, Role};
        let now = Duration::ZERO;
        let mut app = InputApp::single("初始");
        app.error = true;
        let (mut core, _sender) = core_with(app, semantic_input_view, input_update);
        let mut io = InputIo::new();
        settle_input(&mut core, &mut io, now);
        core.refresh_semantics().expect("文本输入语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let node = snapshot.node("window/input").expect("文本输入语义节点");
        assert_eq!(node.role, Role::TextInput);
        assert_eq!(node.value.as_deref(), Some("初始"));
        assert_eq!(node.actions, vec![Action::SetValue, Action::Focus]);
        assert!(
            node.states.required && node.states.invalid,
            "required/invalid 状态来自 TextInput 节点属性"
        );
        assert!(!node.states.read_only && !node.states.disabled);
        assert_eq!(node.labelled_by, Some(NodeId::new("window/label")));
        assert!(
            node.described_by
                .contains(&NodeId::new("window/description"))
        );
        assert_eq!(node.error_message, Some(NodeId::new("window/error")));
        assert_eq!(
            snapshot
                .node("window/label")
                .expect("标签文本节点")
                .name
                .as_deref(),
            Some("收件人")
        );
        assert_eq!(
            snapshot
                .node("window/error")
                .expect("错误文本节点")
                .states
                .live,
            crate::semantics::Live::Polite
        );
        // 1) 语义 SetValue（UIA ValuePattern）：写值、走 apply_set_value → 一次 on_change、语义值刷新。
        let request = ActionRequest::new("window/input", Action::SetValue)
            .with_value(ActionValue::Text("新值".to_owned()));
        assert_eq!(
            core.dispatch_semantic_action(&request, now),
            ActionOutcome::Handled
        );
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").input.text(), "新值");
        assert_eq!(core.state().expect("状态").log, vec!["change"]);
        core.refresh_semantics().expect("SetValue 后重建语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        assert_eq!(
            snapshot
                .node("window/input")
                .expect("输入节点")
                .value
                .as_deref(),
            Some("新值"),
            "值变化后语义快照刷新"
        );
        // 2) 相同值：已处理但不改文本、不发 on_change。
        let log_len = core.state().expect("状态").log.len();
        assert_eq!(
            core.dispatch_semantic_action(&request, now),
            ActionOutcome::Handled
        );
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").input.text(), "新值");
        assert_eq!(
            core.state().expect("状态").log.len(),
            log_len,
            "相同值不发 on_change"
        );
        // 3) 语义 Focus：焦点进入文本输入（同一 FocusModel），下一次键入直接进入该输入。
        let focus = ActionRequest::new("window/input", Action::Focus);
        assert_eq!(
            core.dispatch_semantic_action(&focus, now),
            ActionOutcome::Handled
        );
        settle_input(&mut core, &mut io, now);
        assert_eq!(
            core.state().expect("状态").log.last().copied(),
            Some("focus")
        );
        core.refresh_semantics().expect("Focus 后重建语义树");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        assert!(
            snapshot
                .node("window/input")
                .expect("输入节点")
                .states
                .focused,
            "语义 Focus 后节点聚焦"
        );
        {
            let mut env = io.env();
            let _ = core.handle_key_with(KeyEvent::press(Key::Character('a')), now, Some(&mut env));
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(
            core.state().expect("状态").input.text(),
            "新值a",
            "语义 Focus 的焦点目标与键盘编辑共用同一 FocusModel"
        );
        // 4) 只读 + 禁用 + 无效：语义状态与 SetValue 拒绝（无副作用、不发消息）；多行 → MultilineTextInput。
        let mut ro = InputApp::single("abc");
        ro.read_only = true;
        let (mut core_ro, _s) = core_with(ro, semantic_input_view, input_update);
        settle_input(&mut core_ro, &mut io, now);
        core_ro.refresh_semantics().expect("只读语义树");
        let snapshot_ro = core_ro.semantics_snapshot().expect("只读语义快照").clone();
        let node_ro = snapshot_ro.node("window/input").expect("只读输入节点");
        assert!(node_ro.states.read_only && !node_ro.states.disabled);
        assert_eq!(
            core_ro.dispatch_semantic_action(&request, now),
            ActionOutcome::Rejected,
            "只读拒绝 SetValue"
        );
        settle_input(&mut core_ro, &mut io, now);
        assert_eq!(core_ro.state().expect("状态").input.text(), "abc");
        assert!(core_ro.state().expect("状态").log.is_empty());
        // 禁用：节点不可达（语义树保留节点但 accessible=false），SetValue 拒绝。
        let mut disabled = InputApp::single("abc");
        disabled.disabled = true;
        let (mut core_disabled, _s2) = core_with(disabled, semantic_input_view, input_update);
        settle_input(&mut core_disabled, &mut io, now);
        core_disabled.refresh_semantics().expect("禁用语义树");
        let snapshot_disabled = core_disabled
            .semantics_snapshot()
            .expect("禁用语义快照")
            .clone();
        let node_disabled = snapshot_disabled
            .node("window/input")
            .expect("禁用输入节点");
        assert!(
            node_disabled.states.disabled,
            "禁用状态进入语义节点（accessible 只表达可达性）"
        );
        assert_eq!(
            core_disabled.dispatch_semantic_action(&request, now),
            ActionOutcome::Rejected,
            "禁用拒绝 SetValue"
        );
        assert!(core_disabled.state().expect("状态").log.is_empty());
        // 多行输入 → Role::MultilineTextInput，动作仍为 SetValue/Focus。
        let multi = TextInputState::multiline();
        multi.set_text("行1\n行2");
        struct MultiApp(TextInputState);
        fn multi_view(app: &MultiApp) -> Element<&'static str> {
            crate::layout::VStack::<&'static str>::new()
                .child(Element::from(Text::label("正文")).semantic_id("label"))
                .child(
                    TextInput::<&'static str>::new(app.0.clone())
                        .semantic_id("input")
                        .labelled_by("label"),
                )
                .into()
        }
        fn multi_update(
            _state: &mut MultiApp,
            _message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
        }
        let (mut core_multi, _s3) = core_with(MultiApp(multi), multi_view, multi_update);
        for _ in 0..MAX_MOUNT_PASSES {
            core_multi.evaluate_live(now);
            let theme = core_multi.theme.clone();
            let factory = io.factory(&theme);
            let mut env = io.env();
            let needs = core_multi
                .layout_frame_with(
                    GeometrySize::new(400.0, 300.0),
                    Some(&factory),
                    now,
                    Some(&mut env),
                )
                .expect("多行布局");
            if !needs {
                break;
            }
        }
        core_multi.refresh_semantics().expect("多行语义树");
        let snapshot_multi = core_multi
            .semantics_snapshot()
            .expect("多行语义快照")
            .clone();
        let node_multi = snapshot_multi.node("window/input").expect("多行输入节点");
        assert_eq!(node_multi.role, Role::MultilineTextInput);
        assert_eq!(node_multi.value.as_deref(), Some("行1\n行2"));
        assert_eq!(node_multi.actions, vec![Action::SetValue, Action::Focus]);
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 行数高度（固定/自动增高/无约束）与滚动区域内焦点滚入的顺序场景。
    fn text_input_cpu_rows_height_and_focus_reveal_in_scroll_area() {
        let now = Duration::ZERO;
        let theme = test_theme();
        let line_height =
            crate::typography::resolve_text_style(&theme, TextRole::Body, TextTone::Primary)
                .line_height;
        assert!(line_height > 0.0, "真实主题正文行高必须可解析");
        let mut io = InputIo::new();
        // 1) TextAreaHeight → TextInput::min_rows/max_rows：高度 = 行数 × 主题行高（组件层不读裸像素）。
        #[derive(Clone)]
        struct RowsApp {
            state: TextInputState,
            min: Option<u8>,
            max: Option<u8>,
        }
        fn rows_view(app: &RowsApp) -> Element<&'static str> {
            let mut input = TextInput::<&'static str>::new(app.state.clone());
            if let Some(min) = app.min {
                input = input.min_rows(min);
            }
            if let Some(max) = app.max {
                input = input.max_rows(max);
            }
            input.into()
        }
        fn rows_update(
            _state: &mut RowsApp,
            _message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
        }
        fn rows_height(app: RowsApp, io: &mut InputIo) -> f64 {
            let now = Duration::ZERO;
            let (mut core, _sender) = core_with(app, rows_view, rows_update);
            for _ in 0..MAX_MOUNT_PASSES {
                core.evaluate_live(now);
                let theme = core.theme.clone();
                let factory = io.factory(&theme);
                let mut env = io.env();
                let needs = core
                    .layout_frame_with(
                        GeometrySize::new(400.0, 300.0),
                        Some(&factory),
                        now,
                        Some(&mut env),
                    )
                    .expect("行数布局");
                if !needs {
                    break;
                }
            }
            core.frame()
                .expect("场景")
                .laid
                .geometry
                .border_box
                .size
                .height
        }
        let text = |lines: &[&str]| {
            let state = TextInputState::multiline();
            state.set_text(lines.join("\n"));
            state
        };
        let fixed = rows_height(
            RowsApp {
                state: text(&["一", "二"]),
                min: Some(3),
                max: Some(3),
            },
            &mut io,
        );
        assert!(
            (fixed - 3.0 * line_height).abs() < 1e-6,
            "固定 3 行高度 = 3×行高（{line_height}）：{fixed}"
        );
        let min_clamped = rows_height(
            RowsApp {
                state: text(&["一", "二"]),
                min: Some(2),
                max: Some(4),
            },
            &mut io,
        );
        assert!(
            (min_clamped - 2.0 * line_height).abs() < 1e-6,
            "自动增高 2..4 行、2 行内容 = 2×行高：{min_clamped}"
        );
        let max_clamped = rows_height(
            RowsApp {
                state: text(&["一", "二", "三", "四", "五"]),
                min: Some(2),
                max: Some(4),
            },
            &mut io,
        );
        assert!(
            (max_clamped - 4.0 * line_height).abs() < 1e-6,
            "自动增高 2..4 行、5 行内容 = 4×行高（超出裁到上限）：{max_clamped}"
        );
        let hug = rows_height(
            RowsApp {
                state: text(&["一", "二"]),
                min: None,
                max: None,
            },
            &mut io,
        );
        assert!(
            (hug - 2.0 * line_height).abs() < 1e-6,
            "未设行数范围保持按内容行数：{hug}"
        );
        // 2) 焦点滚入：ScrollArea（视口 40×64dp）内 5 个单行输入；键盘焦点进入最末输入 → 祖先滚动链
        //    最小必要下滚使其光标可见；回到第一个输入后滚回使光标可见（不居中）。
        #[derive(Clone)]
        struct ScrollApp {
            scroll: crate::scroll::ScrollState,
            inputs: Vec<TextInputState>,
            log: Vec<&'static str>,
        }
        fn scroll_view(app: &ScrollApp) -> Element<&'static str> {
            let mut content = crate::layout::VStack::<&'static str>::new().width(
                crate::box_model::SizeRule::fill(crate::box_model::FillWeight::ONE),
            );
            for input in &app.inputs {
                content =
                    content.child(TextInput::<&'static str>::new(input.clone()).on_focus("focus"));
            }
            crate::scroll::ScrollArea::<&'static str>::new(app.scroll.clone())
                .axis(crate::scroll::ScrollAxis::Vertical)
                .width(crate::box_model::SizeRule::fixed(tokens::SPACE_10))
                .height(crate::box_model::SizeRule::fixed(tokens::SPACE_9))
                .child(content)
                .into()
        }
        fn scroll_update(
            state: &mut ScrollApp,
            message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
            state.log.push(message);
        }
        let inputs: Vec<TextInputState> = (0..5)
            .map(|index| {
                let state = TextInputState::single_line();
                state.set_text(format!("输入{index}"));
                state
            })
            .collect();
        let (mut core, _sender) = core_with(
            ScrollApp {
                scroll: crate::scroll::ScrollState::new(),
                inputs,
                log: Vec::new(),
            },
            scroll_view,
            scroll_update,
        );
        settle_input(&mut core, &mut io, now);
        let viewport_height = core
            .scroll_frames
            .first()
            .expect("滚动区域挂载")
            .geometry
            .viewport
            .size
            .height;
        assert!(viewport_height > 0.0 && viewport_height < 5.0 * line_height);
        assert_eq!(core.state().expect("状态").scroll.offset().y, 0.0);
        let owners: Vec<u64> = core
            .mount
            .text_inputs
            .slots()
            .iter()
            .map(|slot| slot.owner)
            .collect();
        assert_eq!(owners.len(), 5);
        let last = text_input_focus_id(owners[4]);
        assert!(core.focus_for_tests(&last, crate::focus::FocusCause::Keyboard));
        settle_input(&mut core, &mut io, now);
        let offset = core.state().expect("状态").scroll.offset().y;
        assert!(
            offset > 0.0,
            "焦点进入滚动区域底部的文本输入后滚入（offset={offset}）"
        );
        let expected_max = 5.0 * line_height - viewport_height;
        assert!(
            (offset - expected_max).abs() < 1.0,
            "最小必要滚入到最末输入的光标（offset={offset}，上限约 {expected_max}）"
        );
        assert_eq!(core.state().expect("状态").log, vec!["focus"]);
        // 焦点回到第一个输入：滚回使其光标可见（最小必要，不居中）。
        let first = text_input_focus_id(owners[0]);
        assert!(core.focus_for_tests(&first, crate::focus::FocusCause::Keyboard));
        settle_input(&mut core, &mut io, now);
        let offset = core.state().expect("状态").scroll.offset().y;
        assert!(
            offset.abs() < 1.0,
            "回到顶部输入后滚回顶部（offset={offset}）"
        );
        let _ = theme;
    }

    #[test]
    fn text_input_cpu_multiline_primary_enter_submits_once_without_newline() {
        use crate::focus::Modifiers;
        let now = Duration::ZERO;
        let state = TextInputState::multiline();
        state.set_text("正文");
        #[derive(Clone)]
        struct SubmitApp {
            state: TextInputState,
            log: Vec<&'static str>,
        }
        fn submit_view(app: &SubmitApp) -> Element<&'static str> {
            crate::layout::VStack::<&'static str>::new()
                .child(Element::from(Text::label("正文")).semantic_id("label"))
                .child(
                    TextInput::<&'static str>::new(app.state.clone())
                        .semantic_id("input")
                        .labelled_by("label")
                        .on_change("change")
                        .on_submit("submit")
                        .on_focus("focus")
                        .on_blur("blur"),
                )
                .into()
        }
        fn submit_update(
            state: &mut SubmitApp,
            message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
            state.log.push(message);
        }
        let (mut core, _sender) = core_with(
            SubmitApp {
                state: state.clone(),
                log: Vec::new(),
            },
            submit_view,
            submit_update,
        );
        let mut io = InputIo::new();
        settle_input(&mut core, &mut io, now);
        let owner = core.mount.text_inputs.slots()[0].owner;
        assert!(core.focus_for_tests(
            &text_input_focus_id(owner),
            crate::focus::FocusCause::Keyboard
        ));
        settle_input(&mut core, &mut io, now);
        // 普通 Enter：多行插入换行，不提交。
        {
            let mut env = io.env();
            let _ = core.handle_key_with(KeyEvent::press(Key::Enter), now, Some(&mut env));
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(state.text(), "正文\n");
        assert_eq!(
            core.state().expect("状态").log,
            vec!["focus", "change"],
            "多行普通 Enter 只发 on_change"
        );
        // 主修饰键+Enter：on_submit 一次，不插入换行、不改文本、不发 on_change。
        {
            let mut env = io.env();
            let _ = core.handle_key_with(
                KeyEvent::press(Key::Enter).with_modifiers(Modifiers::PRIMARY),
                now,
                Some(&mut env),
            );
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(state.text(), "正文\n", "Ctrl+Enter 不插入换行");
        assert_eq!(
            core.state().expect("状态").log,
            vec!["focus", "change", "submit"],
            "Ctrl+Enter 显式提交一次"
        );
        let _ = core;
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 高度/最大偏移/光标跟随/滚轮/内容收敛按一条场景顺序展开。
    fn text_input_cpu_text_area_internal_scroll_follows_caret_and_wheel() {
        use crate::focus::Modifiers;
        let now = Duration::ZERO;
        let theme = test_theme();
        let line_height =
            crate::typography::resolve_text_style(&theme, TextRole::Body, TextTone::Primary)
                .line_height;
        assert!(line_height > 0.0);
        let state = TextInputState::multiline();
        state.set_text("一\n二\n三\n四\n五\n六");
        #[derive(Clone)]
        struct AreaApp {
            state: TextInputState,
        }
        fn area_view(app: &AreaApp) -> Element<&'static str> {
            TextInput::<&'static str>::new(app.state.clone())
                .min_rows(2)
                .max_rows(3)
                .into()
        }
        fn area_update(
            _state: &mut AreaApp,
            _message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
        }
        let mut io = InputIo::new();
        let (mut core, _sender) = core_with(
            AreaApp {
                state: state.clone(),
            },
            area_view,
            area_update,
        );
        settle_input(&mut core, &mut io, now);
        let owner = core.mount.text_inputs.slots()[0].owner;
        let clip = core.frame().expect("场景").text_inputs[0].clip;
        assert!(
            (clip.size.height - 3.0 * line_height).abs() < 1e-6,
            "固定 3 行上限时输入内容盒高 = 3×行高：{}",
            clip.size.height
        );
        let scroll = core
            .mount
            .text_input_scroll
            .get(&owner)
            .expect("多行输入内部滚动句柄")
            .clone();
        assert_eq!(scroll.axis(), crate::scroll::ScrollAxis::Vertical);
        assert!(
            (scroll.max_offset().y - 3.0 * line_height).abs() < 1e-6,
            "6 行内容在 3 行视口内最大内部偏移 = 3×行高：{}",
            scroll.max_offset().y
        );
        assert!(scroll.offset().y.abs() < 1e-9, "未聚焦不自动滚动");
        assert!(
            (scroll.viewport().height - 3.0 * line_height).abs() < 1e-6,
            "内部滚动视口高 = 可见内容盒高"
        );
        // 聚焦后 Ctrl+End 到文末：光标跟随，内部偏移滚到底（最小必要，不居中）。
        assert!(core.focus_for_tests(
            &text_input_focus_id(owner),
            crate::focus::FocusCause::Keyboard
        ));
        settle_input(&mut core, &mut io, now);
        {
            let mut env = io.env();
            let _ = core.handle_key_with(
                KeyEvent::press(Key::End).with_modifiers(Modifiers::PRIMARY),
                now,
                Some(&mut env),
            );
        }
        settle_input(&mut core, &mut io, now);
        let bottom = scroll.offset().y;
        assert!(
            (bottom - scroll.max_offset().y).abs() < 1.0,
            "Ctrl+End 后内部偏移滚到底：{bottom} / {}",
            scroll.max_offset().y
        );
        let placement = core.frame().expect("场景").text_inputs[0].clone();
        let place_origin = core.mount.text_input_places[0].origin;
        assert!(
            (placement.origin.y - (place_origin.y - bottom)).abs() < 1e-9,
            "文本放置原点减去内部滚动偏移：{} vs {}",
            placement.origin.y,
            place_origin.y - bottom
        );
        // 滚轮向上两行：内部偏移减少 2×行高（指针在输入内容区内）。
        let point = Point::new(
            place_origin.x + core.mount.text_input_places[0].content_width / 2.0,
            place_origin.y + clip.size.height / 2.0,
        );
        let changed = core.scroll_wheel(point, Point::new(0.0, -2.0 * line_height), 1.0, now);
        assert!(changed, "滚轮滚动内部文本输入改变偏移");
        assert!(
            (scroll.offset().y - (bottom - 2.0 * line_height)).abs() < 1.0,
            "滚轮向上两行：{} -> {}",
            bottom,
            scroll.offset().y
        );
        // 继续滚到顶后夹在 0（无外层滚动区域时不产生负偏移）。
        let _ = core.scroll_wheel(point, Point::new(0.0, -1000.0), 1.0, now);
        assert!(scroll.offset().y.abs() < 1e-9, "滚到顶后偏移夹在 0");
        // 内容缩短到不足 3 行：指标收敛、偏移夹回 0（外框高度不随内容增长）。
        state.set_text("一\n二");
        settle_input(&mut core, &mut io, now);
        assert!(scroll.offset().y.abs() < 1e-9, "内容缩短后偏移夹回 0");
        assert!(
            scroll.max_offset().y.abs() < 1e-9,
            "2 行内容不足视口时无内部可滚量：{}",
            scroll.max_offset().y
        );
        assert!(
            (core.frame().expect("场景").text_inputs[0].clip.size.height - 2.0 * line_height).abs()
                < 1e-6,
            "AutoGrow 内容减少后回落到最小 2 行（外框随之收缩）"
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 全动效/空闲/减少动态效果三种核心与断言顺序展开。
    fn activity_motion_phase_drives_frames_and_reduced_motion_stays_static() {
        let theme = test_theme();
        let tokens = crate::motion::TransitionTokens::from_theme(&theme);
        let slow = tokens.duration(
            crate::motion::StandardTransition::ProgressLoop
                .timing()
                .duration(),
        );
        assert_eq!(
            slow,
            Duration::from_millis(240),
            "ProgressLoop 周期取 slow token"
        );
        #[allow(clippy::trivially_copy_pass_by_ref)] // 视图回调统一签名 fn(&S) -> Element<M>（ViewFn），空状态测试沿用。
        fn spinner_view(_state: &()) -> Element<()> {
            Element::from(
                GelvBox::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(
                        GelvBox::new()
                            .width(SizeRule::fixed(tokens::SPACE_5))
                            .height(SizeRule::fixed(tokens::SPACE_5))
                            .border(tokens::BORDER_SUBTLE, tokens::BORDER_2)
                            .activity(Activity::Spinner {
                                color: tokens::ACCENT_DEFAULT,
                            }),
                    )
                    .child(
                        GelvBox::new()
                            .width(SizeRule::fixed(tokens::SPACE_9))
                            .height(SizeRule::fixed(tokens::SPACE_2))
                            .background(tokens::BG_SUBTLE)
                            .activity(Activity::Indeterminate {
                                fill: tokens::ACCENT_DEFAULT,
                            }),
                    ),
            )
        }
        #[allow(clippy::trivially_copy_pass_by_ref)] // 视图回调统一签名 fn(&S) -> Element<M>（ViewFn），空状态测试沿用。
        fn idle_view(_state: &()) -> Element<()> {
            Element::from(GelvBox::new().width(SizeRule::fill(FillWeight::ONE)))
        }
        fn make_core(
            theme: Theme,
            clock: Arc<crate::time::ManualClock>,
            reduced_motion: ReducedMotion,
            view: fn(&()) -> Element<()>,
        ) -> RuntimeCore<(), ()> {
            let sender = MessageSender::new();
            let initial = view(&());
            RuntimeCore::new(ViewHostParts {
                theme,
                state: (),
                view: Box::new(view),
                update: Box::new(|_state, _message, _sender| {}),
                app_scale: 1.0,
                reduced_motion,
                clock,
                initial,
                sender,
            })
        }
        let clock = Arc::new(crate::time::ManualClock::new());
        let mut core = make_core(
            theme.clone(),
            Arc::clone(&clock),
            ReducedMotion::Full,
            spinner_view,
        );
        drive_frame(&mut core, Duration::ZERO);
        assert!(core.motion_active, "活动指示存在时请求连续帧");
        let scene = core.frame().expect("场景");
        assert_eq!(scene.motion_items.len(), 2);
        assert_eq!(scene.motion_items[0].kind, MotionPaintKind::Spinner);
        assert_eq!(scene.motion_items[1].kind, MotionPaintKind::Indeterminate);
        assert!(scene.motion_items[0].phase.abs() < 1e-9);
        assert!(scene.motion_items[1].phase.abs() < 1e-9);
        assert!(
            scene.motion_items[1].track.is_some(),
            "不定进度轨道底色取盒子背景"
        );
        assert_eq!(
            core.next_deadline(Duration::ZERO),
            Some(ANIMATION_FRAME_INTERVAL),
            "活动指示期间 next_deadline 预约未来帧"
        );
        let clocked = Duration::from_millis(60);
        clock.advance(clocked);
        drive_frame(&mut core, clocked);
        let quarter = core.frame().expect("场景").motion_items[0].phase;
        assert!(
            (quarter - 0.25).abs() < 1e-9,
            "60ms / 240ms = 相位 0.25：{quarter}"
        );
        assert_eq!(
            core.next_deadline(clocked),
            Some(clocked + ANIMATION_FRAME_INTERVAL)
        );
        // 空闲：没有活动指示时下一帧不再预约。
        let idle_clock = Arc::new(crate::time::ManualClock::new());
        let mut idle = make_core(theme.clone(), idle_clock, ReducedMotion::Full, idle_view);
        drive_frame(&mut idle, Duration::ZERO);
        assert!(!idle.motion_active);
        assert!(idle.frame().expect("场景").motion_items.is_empty());
        assert_eq!(idle.next_deadline(Duration::ZERO), None, "空闲不持续渲染");
        // 减少动态效果：相位固定为 0、不请求帧；时钟推进后仍保持静态。
        let reduced_clock = Arc::new(crate::time::ManualClock::new());
        let mut reduced = make_core(
            theme,
            Arc::clone(&reduced_clock),
            ReducedMotion::Reduced,
            spinner_view,
        );
        drive_frame(&mut reduced, Duration::ZERO);
        assert!(!reduced.motion_active);
        let static_scene = reduced.frame().expect("场景");
        assert_eq!(
            static_scene.motion_items.len(),
            2,
            "减少动态效果仍有静态忙碌表达"
        );
        assert!(static_scene.motion_items[0].phase.abs() < 1e-9);
        assert!(static_scene.motion_items[1].phase.abs() < 1e-9);
        assert_eq!(
            reduced.next_deadline(Duration::ZERO),
            None,
            "减少动态效果不请求帧"
        );
        reduced_clock.advance(Duration::from_millis(60));
        drive_frame(&mut reduced, Duration::from_millis(60));
        assert!(reduced.frame().expect("场景").motion_items[0].phase.abs() < 1e-9);
        assert_eq!(reduced.next_deadline(Duration::from_millis(60)), None);
    }

    #[test]
    fn text_input_cpu_new_handle_after_mode_switch_refocuses_on_click() {
        let now = Duration::ZERO;
        let (mut core, sender) = core_with(InputApp::single(""), input_view, input_update);
        let mut io = InputIo::new();
        settle_input(&mut core, &mut io, now);
        click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
        settle_input(&mut core, &mut io, now);
        assert!(core.frame().expect("场景").text_inputs[0].focused);
        // 切换成新的多行句柄（等价于 UI 的 Mode 切换触发 rebuild）：旧焦点目标移除、新输入不继承焦点。
        if let Some(state) = core.state.as_mut() {
            state.input = TextInputState::multiline();
        }
        sender.send("rebuild");
        settle_input(&mut core, &mut io, now);
        let scene = core.frame().expect("切换后场景");
        assert_eq!(scene.text_inputs.len(), 1);
        assert!(!scene.text_inputs[0].focused, "新句柄不继承旧焦点");
        assert_eq!(
            core.focus_model().focused(),
            None,
            "旧焦点目标移除后焦点回退为空"
        );
        // 再次点击聚焦新输入并键入。
        click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
        settle_input(&mut core, &mut io, now);
        assert!(
            core.frame().expect("场景").text_inputs[0].focused,
            "点击重新聚焦"
        );
        {
            let mut env = io.env();
            let _ = core.handle_key_with(KeyEvent::press(Key::Character('a')), now, Some(&mut env));
            let mut env = io.env();
            let _ = core.handle_key_with(KeyEvent::press(Key::Enter), now, Some(&mut env));
        }
        settle_input(&mut core, &mut io, now);
        assert_eq!(core.state().expect("状态").input.text(), "a\n", "多行换行");
    }

    // ===== 虚拟列表（M5 批 3b）：惰性实现/回收、稳定身份段、roving 键盘、集合语义与运行时诊断 =====

    /// 虚拟列表 CPU 测试行：`Pressable`（role ListItem、名称 `行 N`）包裹一个宽 Fill、高 `tokens::SPACE_10`
    /// 的盒（行高 = 默认估计高度 96dp，估计与实测一致时首轮即收敛）。
    fn virtual_row(index: usize) -> Element<usize> {
        crate::interaction::Pressable::new(move |_| {
            Element::from(
                GelvBox::new()
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10)),
            )
        })
        .role(Role::ListItem)
        .name(format!("行 {index}"))
        .on_press(index)
        .into()
    }

    /// 10,000 项虚拟列表视图（按需 key = 索引；item 闭包对每个实现索引调用一次，计数用于惰性断言）。
    fn virtual_list_view(
        state: &crate::scroll::VirtualListState<u32>,
        calls: &Rc<Cell<usize>>,
        key_calls: &Rc<Cell<usize>>,
        selected: Option<u32>,
    ) -> Element<usize> {
        let item_calls = Rc::clone(calls);
        let key_counter = Rc::clone(key_calls);
        crate::virtual_list::VirtualList::<u32, usize>::new(10_000, move |index| {
            key_counter.set(key_counter.get() + 1);
            index as u32
        })
        .item(move |index| {
            item_calls.set(item_calls.get() + 1);
            virtual_row(index)
        })
        .state(state.clone())
        .selected_key(selected)
        .into()
    }

    /// 驱动一帧（`evaluate_live` + `layout_frame` 直到收敛）；返回是否跑了多轮。与适配层顺序一致：先写视口。
    fn drive_virtual<S: 'static, M: Clone + 'static>(
        core: &mut RuntimeCore<S, M>,
        viewport: GeometrySize,
        now: Duration,
    ) -> bool {
        let factory = fixed_text_factory();
        let mut rounds = 0;
        for _ in 0..MAX_MOUNT_PASSES {
            core.set_viewport_dp(viewport);
            core.evaluate_live(now);
            rounds += 1;
            let needs = core
                .layout_frame(viewport, Some(&factory), now)
                .expect("布局帧成功");
            if !needs {
                break;
            }
        }
        rounds > 1
    }

    /// 当前焦点所在的交互目标键（身份路径；测试读回用）。
    fn focused_target_key<S: 'static, M: Clone + 'static>(
        core: &RuntimeCore<S, M>,
    ) -> Option<String> {
        let focused = core.focus_model().focused()?;
        core.mount
            .targets
            .values()
            .find(|entry| entry.active && entry.focus_id == *focused)
            .map(|entry| entry.key.clone())
    }

    /// 当前几何索引里的元素身份路径集合。
    fn geometry_paths<S: 'static, M: Clone + 'static>(core: &RuntimeCore<S, M>) -> Vec<String> {
        core.frame_geometry_clone()
            .map_or_else(Vec::new, |(_, nodes)| {
                nodes.into_iter().map(|node| node.path).collect()
            })
    }

    /// 几何路径是否是某个实现项的根（`/c/@<id>`，不含项内更深的内容槽/子项）。
    fn is_item_root(path: &str) -> bool {
        path.strip_prefix("/c/@")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
    }

    #[test]
    fn virtual_list_realizes_only_visible_window_and_recycles_with_stable_ids() {
        use crate::scroll::VirtualListState;
        let state: VirtualListState<u32> = VirtualListState::new();
        let calls = Rc::new(Cell::new(0));
        let key_calls = Rc::new(Cell::new(0));
        let state_view = state.clone();
        let calls_view = Rc::clone(&calls);
        let keys_view = Rc::clone(&key_calls);
        let (mut core, _sender) = core_with(
            0_u8,
            move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, None),
            |_state, _message, _| {},
        );
        let viewport = GeometrySize::new(400.0, 320.0);
        drive_virtual(&mut core, viewport, Duration::ZERO);
        let first_calls = calls.get();
        assert!(first_calls > 0, "首帧必须实现可见项");
        assert!(
            first_calls <= 32,
            "10,000 项首帧只实现可见±overscan：item 调用 {first_calls}（上限 32）"
        );
        assert!(
            key_calls.get() <= 48,
            "key_at 只对实现索引/需要解析的 key 调用（{}）",
            key_calls.get()
        );
        assert_eq!(
            state.item_count(),
            10_000,
            "lazy 模式只记逻辑项数，不物化 10k key"
        );
        assert_eq!(
            state.realized().range(),
            0..8,
            "首帧实现窗口 = 可见±overscan"
        );
        assert_eq!(
            state.realized().fixed().len(),
            0,
            "首帧无固定项（活动项 0 在可见窗口内）"
        );
        let paths = geometry_paths(&core);
        assert!(
            paths.iter().any(|path| path == "/c"),
            "列表占位盒几何存在：{paths:?}"
        );
        let item_paths: Vec<&String> = paths.iter().filter(|path| is_item_root(path)).collect();
        assert!(
            item_paths.len() >= 8 && item_paths.len() < 32,
            "几何只含实现项（{}）",
            item_paths.len()
        );
        for index in 0..8usize {
            assert!(
                paths.iter().any(|path| path == &format!("/c/@{index}")),
                "实现项身份路径含稳定段（index {index} → /c/@{index}）：{paths:?}"
            );
        }
        // 滚到第 500 项附近：旧窗口回收、新窗口实现（item 闭包再次调用），ids 保留不复用。
        let calls_before = calls.get();
        state
            .scroll_state()
            .scroll_to(Point::new(0.0, 96.0 * 500.0));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        let calls_after_scroll = calls.get();
        let scrolled_calls = calls_after_scroll - calls_before;
        assert!(
            (4..=64).contains(&scrolled_calls),
            "滚动一帧只实现新窗口（item 调用 {scrolled_calls}）"
        );
        let realized = state.realized();
        assert!(
            realized.range().start <= 500 && realized.range().end >= 504,
            "滚动后实现窗口覆盖可见区：{:?}",
            realized.range()
        );
        let paths = geometry_paths(&core);
        assert!(
            !paths.iter().any(|path| path == "/c/@0"),
            "滚出窗口的项被回收（几何里没有 /c/@0）：{paths:?}"
        );
        let visible_item_paths: Vec<&String> =
            paths.iter().filter(|path| is_item_root(path)).collect();
        assert_eq!(
            visible_item_paths.len(),
            realized.range().len(),
            "几何项数 = 实现窗口大小"
        );
        // 再滚回顶部：重建原窗口，稳定 id 复用（同一索引 + 同一 key 的身份路径不变）。
        let calls_before_back = calls.get();
        state.scroll_state().scroll_to(Point::new(0.0, 0.0));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert!(calls.get() > calls_before_back, "滚回时重建被回收的项");
        let paths = geometry_paths(&core);
        for index in 0..8usize {
            assert!(
                paths.iter().any(|path| path == &format!("/c/@{index}")),
                "滚回后恢复原身份路径 /c/@{index}：{paths:?}"
            );
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 键盘移动/Home/End/Enter/活动项保留按一条交互叙述顺序展开。
    fn virtual_list_roving_keys_move_active_item_and_enter_activates_row() {
        use crate::scroll::VirtualListState;
        let state: VirtualListState<u32> = VirtualListState::new();
        let calls = Rc::new(Cell::new(0));
        let key_calls = Rc::new(Cell::new(0));
        let state_view = state.clone();
        let calls_view = Rc::clone(&calls);
        let keys_view = Rc::clone(&key_calls);
        let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
        let log_for_update = Rc::clone(&log);
        let (mut core, sender) = core_with(
            0_u8,
            move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, None),
            move |_state, message, _| log_for_update.borrow_mut().push(message),
        );
        let viewport = GeometrySize::new(400.0, 320.0);
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(focused_target_key(&core), None, "首帧无焦点");
        // Tab 进入列表：roving 单停靠点落在实现行上；活动项同步到该行。
        assert!(core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        let first_key = focused_target_key(&core).expect("Tab 后焦点在列表行");
        assert!(
            first_key.starts_with("/c/@"),
            "焦点目标是行根 Pressable：{first_key}"
        );
        assert_eq!(state.active_index(), Some(0), "Tab 落点同步为活动项");
        // ↓ 移动活动项：下一帧焦点落到新的活动行，发出消息为 0（只移动，不发消息）。
        assert!(core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(1));
        assert_eq!(state.active_key(), Some(1));
        let second_key = focused_target_key(&core).expect("活动行有焦点目标");
        assert_ne!(second_key, first_key, "焦点落到新的活动行");
        assert!(log.borrow().is_empty(), "方向键不发消息");
        // ↑ 回到首项；首项再 ↑ 停住不环绕（不改变活动项、不移动焦点）。
        assert!(core.handle_key(KeyEvent::press(Key::ArrowUp), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(0));
        assert!(!core.handle_key(KeyEvent::press(Key::ArrowUp), Duration::ZERO));
        assert_eq!(state.active_index(), Some(0), "首项 ↑ clamp 不环绕");
        // End 跳到第 9999 项：最少滚动把目标滚入视野并实现它（只实现窗口附近项），焦点落到该行。
        assert!(core.handle_key(KeyEvent::press(Key::End), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(9999));
        let end_key = focused_target_key(&core).expect("End 后焦点在末项行");
        let paths = geometry_paths(&core);
        assert!(
            paths.iter().any(|path| path == &end_key),
            "末项行已实现：{end_key}"
        );
        assert_eq!(state.realized().range().end, 10_000, "滚动到末尾窗口贴底");
        assert!(
            calls.get() < 400,
            "End 滚动只实现边界窗口（item 调用 {}）",
            calls.get()
        );
        // ↑ → 9998；Enter 激活该行自己的 on_press（一次消息：9998）。
        assert!(core.handle_key(KeyEvent::press(Key::ArrowUp), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(9998));
        assert!(core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO));
        assert_eq!(sender.pending(), 1, "Enter 激活行的 on_press：消息入队");
        assert!(
            log.borrow().is_empty(),
            "消息在下一帧 update 处理前还没写入状态"
        );
        core.step(Duration::ZERO).expect("消息批次处理成功");
        assert_eq!(
            *log.borrow(),
            vec![9998],
            "Enter 调行自身 on_press（不是列表级事件）"
        );
        drive_virtual(&mut core, viewport, Duration::ZERO);
        // Home 回到首项：滚回顶部并重建原窗口（稳定身份路径复用）。
        assert!(core.handle_key(KeyEvent::press(Key::Home), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(0));
        let home_key = focused_target_key(&core).expect("Home 后焦点在首项行");
        assert_eq!(home_key, first_key, "首项身份路径稳定复用");
        // 活动项滚出视口：手动滚动到中段，活动项作为固定项仍实现、焦点不丢。
        assert!(core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(1));
        let active_key = focused_target_key(&core).expect("活动行有焦点目标");
        state
            .scroll_state()
            .scroll_to(Point::new(0.0, 96.0 * 500.0));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(1), "手动滚动不丢活动项");
        assert!(
            state.realized().fixed().contains(&1),
            "滚出可见区的活动项是固定实现项：{:?}",
            state.realized().fixed()
        );
        let paths = geometry_paths(&core);
        assert!(
            paths.iter().any(|path| path == &active_key),
            "活动行保持实现（{active_key}）：{paths:?}"
        );
        let focused = core.focus_model().focused().cloned().expect("焦点保留");
        assert!(
            core.mount
                .targets
                .values()
                .any(|entry| entry.active && entry.focus_id == focused && entry.key == active_key),
            "手动滚动不丢焦点"
        );
        // ↓ 从活动项 1 继续移动到 2（不在当前可见窗口，下一帧作为固定项实现并落焦点）。
        assert!(core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO));
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(state.active_index(), Some(2));
        let next_key = focused_target_key(&core).expect("新活动行有焦点");
        let paths = geometry_paths(&core);
        assert!(
            paths.iter().any(|path| path == &next_key),
            "新活动行被实现（{next_key}）"
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)] // selected 落点/集合语义/重复 key 诊断三段独立断言按顺序展开。
    fn virtual_list_selected_key_collection_semantics_and_duplicate_key_diagnostic() {
        use crate::scroll::VirtualListState;
        let state: VirtualListState<u32> = VirtualListState::new();
        let calls = Rc::new(Cell::new(0));
        let key_calls = Rc::new(Cell::new(0));
        let state_view = state.clone();
        let calls_view = Rc::clone(&calls);
        let keys_view = Rc::clone(&key_calls);
        let (mut core, _sender) = core_with(
            0_u8,
            move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, Some(5000)),
            |_state, _message, _| {},
        );
        let viewport = GeometrySize::new(400.0, 320.0);
        let snapshot = drive_semantics(&mut core, viewport, Duration::ZERO);
        assert!(
            calls.get() <= 32,
            "有 selected_key 时 item 闭包仍只对实现索引调用（{}）",
            calls.get()
        );
        assert_eq!(
            state.selected_index(),
            Some(5000),
            "selected_key 解析为逻辑索引（变化时一次按需 key_at 扫描）"
        );
        assert_eq!(
            state.active_index(),
            Some(5000),
            "无活动项时以 selected_key 作为 roving 初始落点"
        );
        assert!(
            state.realized().fixed().contains(&5000),
            "活动/选中项作为固定项实现：{:?}",
            state.realized().fixed()
        );
        let list_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.role == Role::List)
            .expect("List 容器语义节点");
        assert_eq!(
            list_node.collection,
            Some(crate::semantics::Collection::container(10_000)),
            "List 容器集合信息：总数是逻辑项数（未实现项照常计数）"
        );
        let items: Vec<_> = snapshot
            .nodes()
            .iter()
            .filter(|node| node.role == Role::ListItem)
            .collect();
        assert!(
            items.len() >= 8 && items.len() < 64,
            "只实现窗口内的 ListItem（{}）",
            items.len()
        );
        for node in &items {
            let name = node.name.as_deref().expect("ListItem 有名称");
            let index: usize = name
                .trim_start_matches("行 ")
                .parse()
                .unwrap_or_else(|_| panic!("ListItem 名称应含逻辑索引：{name}"));
            assert_eq!(
                node.collection,
                Some(crate::semantics::Collection::item(10_000, index)),
                "实现项 {index} 的 Collection 总数为 10,000、索引为逻辑索引"
            );
        }
        assert!(
            items
                .iter()
                .any(|node| node.name.as_deref() == Some("行 5000")),
            "selected 初始落点项被实现并进入语义树"
        );
        // 重复 key：只在实现窗口内诊断（12 项全部落入窗口：index 0 与 index 6 同为 key 0）。
        let dup_state: VirtualListState<u32> = VirtualListState::new();
        let dup_view = dup_state.clone();
        let factory = fixed_text_factory();
        let (mut dup_core, _dup_sender) = core_with(
            0_u8,
            move |_state: &u8| -> Element<usize> {
                crate::virtual_list::VirtualList::<u32, usize>::new(12, |index| (index % 6) as u32)
                    .item(virtual_row)
                    .state(dup_view.clone())
                    .into()
            },
            |_state, _message, _| {},
        );
        dup_core.evaluate_live(Duration::ZERO);
        let error = dup_core
            .layout_frame(viewport, Some(&factory), Duration::ZERO)
            .expect_err("重复 key 是运行时诊断");
        assert_eq!(
            error.message(),
            "VirtualList key 重复：index 0 与 index 6",
            "重复 key 诊断含两个索引（K 无 Debug，不含 key 值）"
        );
    }

    #[test]
    fn focus_change_reveals_target_minimally_inside_scroll_area() {
        use crate::interaction::Pressable;
        use crate::scroll::{ScrollArea, ScrollState};
        let scroll_state = ScrollState::new();
        let state_for_view = scroll_state.clone();
        let (mut core, _sender) = core_with(
            0_u8,
            move |_state: &u8| -> Element<usize> {
                let mut column = crate::layout::VStack::<usize>::new().width(
                    crate::box_model::SizeRule::fill(crate::box_model::FillWeight::ONE),
                );
                for index in 0..8usize {
                    column = column.child(Element::from(
                        Pressable::new(move |_| {
                            Element::from(
                                GelvBox::new()
                                    .width(crate::box_model::SizeRule::fill(
                                        crate::box_model::FillWeight::ONE,
                                    ))
                                    .height(crate::box_model::SizeRule::fixed(
                                        crate::tokens::SPACE_9,
                                    )),
                            )
                        })
                        .role(Role::Button)
                        .name(format!("项 {index}"))
                        .on_press(index),
                    ));
                }
                Element::from(
                    ScrollArea::new(state_for_view.clone())
                        .width(crate::box_model::SizeRule::fill(
                            crate::box_model::FillWeight::ONE,
                        ))
                        .height(crate::box_model::SizeRule::fill(
                            crate::box_model::FillWeight::ONE,
                        ))
                        .child(column),
                )
            },
            |_state, _message, _| {},
        );
        let viewport = GeometrySize::new(400.0, 320.0);
        drive_virtual(&mut core, viewport, Duration::ZERO);
        assert_eq!(scroll_state.offset().y, 0.0, "初始顶部无滚动");
        // 逐次 Tab 直到焦点落到第 8 项（行高 64dp × 8 = 512dp > 视口 320dp，末项在视口外）。
        let mut focused_last = false;
        for _ in 0..12 {
            let _ = core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
            drive_virtual(&mut core, viewport, Duration::ZERO);
            if let Some(key) = focused_target_key(&core)
                && key.ends_with("/0/7")
            {
                focused_last = true;
                break;
            }
            if let Some(key) = focused_target_key(&core) {
                let index: usize = key
                    .rsplit('/')
                    .next()
                    .and_then(|tail| tail.parse().ok())
                    .unwrap_or(999);
                if index < 8 {
                    let top = index as f64 * 64.0;
                    let bottom = top + 64.0;
                    let offset = scroll_state.offset().y;
                    assert!(
                        top >= offset - 0.01 && bottom <= offset + 320.0 + 0.01,
                        "焦点项 {index} 必须在视口内（offset {offset}）"
                    );
                    let minimal = (bottom - 320.0).max(0.0);
                    assert!(
                        (offset - minimal).abs() < 0.01,
                        "最小必要滚入（焦点项 {index}）：offset {offset} 期望 {minimal}"
                    );
                }
            }
        }
        assert!(
            focused_last,
            "Tab 应能走到第 8 项；焦点键：{:?}",
            focused_target_key(&core)
        );
        assert!(
            (scroll_state.offset().y - (512.0 - 320.0)).abs() < 0.01,
            "末项滚入：offset = {} 期望 192（最小必要，底边贴视口底）",
            scroll_state.offset().y
        );
        let paths = geometry_paths(&core);
        assert!(
            paths.iter().any(|path| path == "/0/7"),
            "末项几何存在：{paths:?}"
        );
    }

    /// 浮层内容收尾 CPU 测试：内容内 TextInput / IconGlyph / ImageView / ScrollArea 经同一 RuntimeHook 解析；
    /// 宿主定位后图像 Stage 项与滚动帧换算成窗口坐标、滚动条进入内容场景；焦点提示按 lowering 顺序取首个
    /// 可聚焦项（内容文本输入）；内容文本输入可点击命中/键入并产生 on_change 消息；内容几何读回与带
    /// overlay 前缀的语义记录（图标 laid 路径、文本输入/图像记录不按基础树误配几何）齐备。
    #[test]
    #[allow(clippy::too_many_lines)] // 内容媒体/输入/滚动/几何/语义在同一打开场景里顺序断言。
    fn overlay_content_cpu_resolves_media_input_scroll_geometry_and_semantics() {
        use crate::icons::{IconGlyph, IconSize};
        use crate::image::ImageView;
        use crate::layout::VStack;
        use crate::overlays::{Modal, OpenTrigger};
        use crate::scroll::{ScrollArea, ScrollAxis, ScrollState};
        use crate::typography::TextTone;

        #[derive(Clone)]
        struct PageState {
            input: TextInputState,
            scroll: ScrollState,
            log: Vec<&'static str>,
        }
        fn view(app: &PageState) -> Element<&'static str> {
            let input: Element<&'static str> = TextInput::new(app.input.clone())
                .placeholder("输入")
                .on_change("change")
                .on_submit("submit")
                .on_focus("focus")
                .on_blur("blur")
                .into();
            let icon: Element<&'static str> = Element::from(
                IconGlyph::new(Icon::Info)
                    .size(IconSize::Md)
                    .tone(TextTone::Primary)
                    .accessible_name("提示"),
            );
            let image: Element<&'static str> = Element::from(
                ImageView::new(
                    image_source_for_tests("overlay-cpu-20", 8, 8, Some((20.0, 20.0))),
                    "示例图",
                )
                .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6))
                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6)),
            );
            let scroll_content = VStack::<&'static str>::new()
                .child(
                    GelvBox::new()
                        .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                        .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8)),
                )
                .child(
                    GelvBox::new()
                        .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                        .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8)),
                );
            let scroll: Element<&'static str> = ScrollArea::new(app.scroll.clone())
                .axis(ScrollAxis::Vertical)
                .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
                .child(scroll_content)
                .into();
            let content = VStack::<&'static str>::new()
                .child(input)
                .child(icon)
                .child(image)
                .child(scroll);
            let modal = Modal::<&'static str>::new("标题", content)
                .open(true)
                .dismiss_on_escape(true)
                .dismiss_on_outside_press(false)
                .on_open_change(|_| "open")
                .on_dismiss(|_| "dismiss");
            Element::from(
                crate::layout::Frame::<&'static str>::column()
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .background(crate::tokens::BG_CANVAS)
                    .child(modal),
            )
        }
        fn update(
            app: &mut PageState,
            message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
            app.log.push(message);
        }
        let scroll = ScrollState::new();
        let scroll_id = scroll.handle_id();
        let app = PageState {
            input: TextInputState::single_line(),
            scroll: scroll.clone(),
            log: Vec::new(),
        };
        let sender = MessageSender::new();
        let initial = view(&app);
        initial.validate().expect("初始视图合法");
        check_mountable(&initial).expect("根可挂载");
        let parts = ViewHostParts {
            theme: test_theme(),
            state: app,
            view: Box::new(view),
            update: Box::new(update),
            app_scale: 1.0,
            reduced_motion: ReducedMotion::Full,
            clock: Arc::new(SystemClock::new()),
            initial,
            sender,
        };
        let mut core = RuntimeCore::new(parts);
        let mut io = InputIo::new();
        let now = Duration::ZERO;
        let viewport = GeometrySize::new(400.0, 300.0);
        let drive = |core: &mut RuntimeCore<PageState, &'static str>, io: &mut InputIo| {
            for _ in 0..MAX_MOUNT_PASSES {
                core.evaluate_live(now);
                let theme = core.theme.clone();
                let factory = io.factory(&theme);
                let mut env = io.env();
                let needs = core
                    .layout_frame_with(viewport, Some(&factory), now, Some(&mut env))
                    .expect("布局帧成功");
                if !needs {
                    break;
                }
            }
        };
        drive(&mut core, &mut io);
        // 打开 Modal（与适配层同一顺序：声明同步 → 打开请求测量/定位/焦点提示/complete_open → 对账）。
        let declarations = {
            let current = core.current().expect("当前根");
            crate::overlays_wiring::collect_overlay_declarations(current)
        };
        let anchors = core.overlay_anchors.clone();
        let messages = {
            let (wiring, focus) = (&mut core.overlays, &mut core.focus);
            wiring.sync_declarations(declarations, &anchors, focus)
        };
        for message in messages {
            core.sender.send(message);
        }
        let open_requests = core.overlays.open_requests();
        assert_eq!(open_requests.len(), 1, "未打开的 Modal 发出打开请求");
        let key = open_requests[0].clone();
        let size = core
            .frame()
            .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
            .expect("内容尺寸已测");
        let position = core
            .overlays
            .position_for(&key, size, viewport)
            .expect("Modal 安全区居中可定位");
        let hint = core.overlay_focus_hint(&key);
        assert!(
            hint.initial.is_some(),
            "内容首个可聚焦项（文本输入）作为初始焦点"
        );
        core.overlays.set_focus_hint(&key, hint);
        {
            let (wiring, focus) = (&mut core.overlays, &mut core.focus);
            assert!(wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now));
        }
        core.reconcile_after_overlay(Duration::ZERO);
        drive(&mut core, &mut io);

        let host_rect = core
            .overlays
            .host()
            .info(&key)
            .expect("Modal 条目已登记")
            .position
            .rect;
        let padding = core.theme.snapshot().get(tokens::SPACE_4).dp();
        let scene = core.frame().expect("场景");
        let content = scene.overlay_contents.get(&key).expect("内容场景已构建");
        assert_eq!(content.text_inputs.len(), 1, "内容文本输入场景项");
        assert_eq!(content.icons.len(), 1, "内容图标绘制项已解析");
        assert_eq!(content.image_keys.len(), 1, "内容图像键已收集");
        assert_eq!(
            content.scroll_bars.len(),
            1,
            "内容滚动条层（宿主定位后平移）"
        );
        assert!(
            content.scroll_bars[0].geometry.viewport.origin.x > host_rect.origin.x,
            "滚动条几何按宿主矩形 + 表面内边距换算为窗口坐标"
        );
        let icon_key = format!("overlay:{}/1", key.as_str());
        assert_eq!(content.icons[0].key, icon_key, "内容图标键带 overlay 前缀");
        assert_eq!(
            content.icons[0].color,
            crate::color::resolve(core.theme.snapshot(), tokens::TEXT_PRIMARY),
            "图标 tone 与文字同口径解析"
        );
        let content_root_path = "/0/0";
        let icon_path = "/0/0/1";
        assert!(
            content
                .geometry
                .iter()
                .any(|(path, _)| path == content_root_path),
            "内容根几何读回：{:?}",
            content.geometry
        );
        assert!(
            content.geometry.iter().any(|(path, _)| path == icon_path),
            "内容内图标元素身份路径几何：{:?}",
            content.geometry
        );
        assert!(
            content
                .hit_targets
                .values()
                .any(|id| format!("{id:?}").contains("input-pointer:overlay:")),
            "内容命中映射包含文本输入指针目标"
        );
        // 初始焦点 = 内容里 lowering 顺序最靠前的可聚焦项（文本输入先于 Pressable）。
        let place = core
            .mount
            .text_input_places
            .iter()
            .find(|place| place.tree.as_ref() == Some(&key))
            .cloned()
            .expect("内容文本输入已成为活动挂载");
        assert_eq!(place.key, format!("overlay:{}/0", key.as_str()));
        assert_eq!(
            core.focus_model().focused(),
            Some(&place.focus_id),
            "Modal 打开后初始焦点进入内容文本输入"
        );
        assert!(
            core.frame().expect("场景").text_inputs.is_empty(),
            "基础场景不含内容输入"
        );
        // 内容文本输入的窗口几何 = 宿主矩形 + 表面内边距 + 内容局部原点。
        let local = content.text_inputs[0].origin;
        let window_origin = Point::new(
            host_rect.origin.x + padding + local.x,
            host_rect.origin.y + padding + local.y,
        );
        let focused_input = core.focused_text_input().expect("聚焦输入快照");
        assert!((focused_input.origin.x - window_origin.x).abs() < 0.001);
        assert!((focused_input.origin.y - window_origin.y).abs() < 0.001);
        // 点击内容文本输入 → 命中 TextInput；键入字符 → on_change 消息 → update 记录。
        let click_at = Point::new(window_origin.x + 6.0, window_origin.y + 10.0);
        let down_hit = core.pointer_hit_at(click_at).expect("内容文本输入命中");
        assert_eq!(down_hit.style, PointerStyle::TextInput);
        let mut env = io.env();
        let _ = core.handle_pointer_with(
            PointerEvent::Down {
                position: click_at,
                button: PointerButton::Primary,
                hit: Some(down_hit),
            },
            now,
            Some(&mut env),
        );
        let up_hit = core.pointer_hit_at(click_at);
        let mut env = io.env();
        let _ = core.handle_pointer_with(
            PointerEvent::Up {
                position: click_at,
                button: PointerButton::Primary,
                hit: up_hit,
            },
            now,
            Some(&mut env),
        );
        drive(&mut core, &mut io);
        {
            let mut env = io.env();
            let _ = core.handle_key_with(KeyEvent::press(Key::Character('a')), now, Some(&mut env));
        }
        let _ = core.step(now).expect("消息批处理成功");
        drive(&mut core, &mut io);
        assert_eq!(core.state().expect("状态").input.text(), "a");
        assert!(
            core.state().expect("状态").log.contains(&"change"),
            "on_change 消息入队并由 update 记录：{:?}",
            core.state().expect("状态").log
        );
        // 内容内图像叶已换成窗口坐标的 Stage 项（宿主定位后）。
        let stage_image = core
            .image_items()
            .iter()
            .find(|item| item.key.starts_with("overlay:"))
            .expect("内容图像 Stage 项");
        assert_eq!(stage_image.key, format!("overlay:{}/2", key.as_str()));
        assert!(
            stage_image.border_box.origin.x >= host_rect.origin.x + padding,
            "内容图像盒按宿主矩形 + 内边距换算为窗口坐标"
        );
        // 内容滚动帧并入全局滚动帧（排在基础树之后），滚轮在该区域滚动。
        let frame = core
            .scroll_frames
            .iter()
            .find(|frame| frame.state.handle_id() == scroll_id)
            .expect("内容滚动帧");
        let wheel_point = Point::new(
            frame.visible_rect.origin.x + frame.visible_rect.size.width / 2.0,
            frame.visible_rect.origin.y + frame.visible_rect.size.height / 2.0,
        );
        assert!(
            core.scroll_wheel(wheel_point, Point::new(0.0, 40.0), 1.0, now),
            "内容滚动区域消费滚轮"
        );
        assert!(
            scroll.offset().y > 0.0,
            "内容滚动偏移更新：{:?}",
            scroll.offset()
        );
        // 语义记录：内容文本输入/图像带 overlay 前缀且不按基础树误配几何；内容图标记录带相对 laid 路径。
        let records = core.semantic_records();
        let input_record = records
            .iter()
            .find(|record| {
                matches!(record.kind, SemanticRecordKind::TextInput(_))
                    && record.key.starts_with("overlay:")
            })
            .expect("内容文本输入语义记录");
        assert!(
            input_record.rect.is_none(),
            "内容文本输入几何由语义树侧映射"
        );
        assert_eq!(input_record.key, format!("overlay:{}/0", key.as_str()));
        let image_record = records
            .iter()
            .find(|record| {
                matches!(record.kind, SemanticRecordKind::Image { .. })
                    && record.key.starts_with("overlay:")
            })
            .expect("内容图像语义记录");
        assert!(image_record.rect.is_none());
        let icon_records = core.icon_semantic_records();
        let icon_record = icon_records
            .iter()
            .find(|record| record.key.starts_with("overlay:"))
            .expect("内容信息性图标语义记录");
        assert_eq!(icon_record.key, icon_key);
        assert_eq!(icon_record.name, "提示");
        assert!(
            icon_record.laid_path.is_some(),
            "记录布局后的相对 laid 路径"
        );
        assert!(icon_record.rect.size.width > 0.0);
    }
    /// 浮层内容内 ScrollArea 焦点目标：带浮层作用域、参与 Modal 陷阱 Tab 循环与顺序；内容内 Pressable 焦点变化
    /// 按 reveal_rect 最小滚入；宿主首帧定位后的单次布局即挂载内容图像窗口项与内容滚动帧/目标。
    #[test]
    #[allow(clippy::too_many_lines)]
    fn overlay_content_scroll_target_scope_trap_reveal_and_first_layout_mount() {
        use crate::image::ImageView;
        use crate::layout::{Frame, VStack};
        use crate::overlays::{Modal, OpenTrigger};
        use crate::scroll::{ScrollArea, ScrollAxis, ScrollState};

        #[derive(Clone)]
        struct PageState {
            scroll: ScrollState,
        }
        fn view(app: &PageState) -> Element<&'static str> {
            let mut column = VStack::<&'static str>::new();
            for index in 0..4 {
                column = column.child(
                    Pressable::new(move |_state: InteractionState| -> Element<&'static str> {
                        Element::from(
                            GelvBox::new()
                                .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_9))
                                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6))
                                .background(crate::tokens::BG_RAISED),
                        )
                    })
                    .name(format!("按钮 {index}"))
                    .role(Role::Button)
                    .on_press("press"),
                );
            }
            let scroll: Element<&'static str> = ScrollArea::new(app.scroll.clone())
                .axis(ScrollAxis::Vertical)
                .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
                .child(column)
                .into();
            let image: Element<&'static str> = Element::from(
                ImageView::new(
                    image_source_for_tests("overlay-scroll-cpu-image", 8, 8, Some((20.0, 20.0))),
                    "示例图",
                )
                .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6))
                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6)),
            );
            let content = VStack::<&'static str>::new().child(scroll).child(image);
            let modal = Modal::<&'static str>::new("标题", content)
                .open(true)
                .dismiss_on_escape(true)
                .dismiss_on_outside_press(false)
                .on_open_change(|_| "open")
                .on_dismiss(|_| "dismiss");
            Element::from(
                Frame::<&'static str>::column()
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .background(crate::tokens::BG_CANVAS)
                    .child(modal),
            )
        }
        fn update(
            _app: &mut PageState,
            _message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
        }
        let scroll = ScrollState::new();
        let scroll_id = scroll.handle_id();
        let state = PageState {
            scroll: scroll.clone(),
        };
        let (mut core, _sender) = core_with(state, view, update);
        let now = Duration::ZERO;
        let viewport = GeometrySize::new(400.0, 300.0);
        let drive = |core: &mut RuntimeCore<PageState, &'static str>| {
            for _ in 0..MAX_MOUNT_PASSES {
                core.evaluate_live(now);
                let needs = core.layout_frame(viewport, None, now).expect("布局帧成功");
                if !needs {
                    break;
                }
            }
        };
        drive(&mut core);
        assert!(
            core.image_items()
                .iter()
                .all(|item| !item.key.starts_with("overlay:")),
            "宿主未定位时首轮布局不挂载内容图像"
        );
        // 打开 Modal（与适配层同一顺序：声明同步 → 打开请求测量/定位/焦点提示/complete_open → 对账）。
        let declarations = {
            let current = core.current().expect("当前根");
            crate::overlays_wiring::collect_overlay_declarations(current)
        };
        let anchors = core.overlay_anchors.clone();
        let messages = {
            let (wiring, focus) = (&mut core.overlays, &mut core.focus);
            wiring.sync_declarations(declarations, &anchors, focus)
        };
        for message in messages {
            core.sender.send(message);
        }
        let open_requests = core.overlays.open_requests();
        assert_eq!(open_requests.len(), 1, "未打开的 Modal 发出打开请求");
        let key = open_requests[0].clone();
        let size = core
            .frame()
            .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
            .expect("内容尺寸已测");
        let position = core
            .overlays
            .position_for(&key, size, viewport)
            .expect("Modal 安全区居中可定位");
        let hint = core.overlay_focus_hint(&key);
        assert!(hint.initial.is_some(), "内容首个可聚焦目标作为初始焦点");
        core.overlays.set_focus_hint(&key, hint);
        {
            let (wiring, focus) = (&mut core.overlays, &mut core.focus);
            assert!(wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now));
        }
        core.reconcile_after_overlay(now);
        // 首帧路径：宿主定位后只补跑一次布局（适配层 render 的补跑轮），内容图像/滚动帧/滚动目标即挂载。
        core.evaluate_live(now);
        core.layout_frame(viewport, None, now)
            .expect("首帧补跑布局成功");
        let content_prefix = format!("overlay:{}", key.as_str());
        assert!(
            core.image_items()
                .iter()
                .any(|item| item.key.starts_with(&content_prefix)),
            "首帧补跑布局后内容图像项已以窗口坐标挂载"
        );
        assert!(
            core.scroll_frames
                .iter()
                .any(|frame| frame.state.handle_id() == scroll_id && frame.overlay),
            "首帧补跑布局后内容滚动帧并入全局"
        );
        let scope = overlay_scope_id(&key);
        let scroll_target = core
            .focus_model()
            .target(&scroll_focus_id(scroll_id))
            .expect("滚动目标已注册");
        assert_eq!(
            scroll_target.scope_id(),
            Some(&scope),
            "滚动目标带浮层作用域"
        );
        assert!(scroll_target.is_tab_stop(), "滚动目标是 Tab 停靠点");
        drive(&mut core);
        // 陷阱 Tab 顺序：内容 Pressable（声明顺序）→ 滚动目标；从首个按钮出发逐次 Tab 观察最小滚入。
        let pressables: Vec<String> = core
            .mount
            .seen_targets
            .iter()
            .filter(|target| {
                target.starts_with(&format!("{content_prefix}/"))
                    && core
                        .mount
                        .targets
                        .get(*target)
                        .is_some_and(|entry| entry.kind == TargetKind::Pressable)
            })
            .cloned()
            .collect();
        assert_eq!(pressables.len(), 4, "内容内四个按钮目标：{pressables:?}");
        let focus_id_of = |core: &RuntimeCore<PageState, &'static str>, target: &str| {
            core.mount
                .targets
                .get(target)
                .expect("目标存在")
                .focus_id
                .clone()
        };
        assert_eq!(
            core.focus_model().focused(),
            Some(&focus_id_of(&core, &pressables[0])),
            "初始焦点=内容首个按钮"
        );
        let tab = |core: &mut RuntimeCore<PageState, &'static str>| {
            let _ = core.handle_key(KeyEvent::press(Key::Tab), now);
            drive(core);
        };
        tab(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&focus_id_of(&core, &pressables[1])),
            "Tab 1 → 按钮 1"
        );
        assert!(
            scroll.offset().y.abs() < 0.01,
            "按钮 1 已可见不滚动：{}",
            scroll.offset().y
        );
        tab(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&focus_id_of(&core, &pressables[2]))
        );
        assert!(
            (scroll.offset().y - 24.0).abs() < 0.01,
            "按钮 2 最小滚入 offset=24：{}",
            scroll.offset().y
        );
        tab(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&focus_id_of(&core, &pressables[3]))
        );
        assert!(
            (scroll.offset().y - 48.0).abs() < 0.01,
            "按钮 3 最小滚入 offset=48：{}",
            scroll.offset().y
        );
        tab(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&scroll_focus_id(scroll_id)),
            "Tab 进入内容滚动区域目标"
        );
        assert!(
            (scroll.offset().y - 48.0).abs() < 0.01,
            "滚动目标获得焦点不改变偏移"
        );
        // 焦点在滚动目标上：方向键交给滚动运行时（ArrowUp 上滚）。
        let _ = core.handle_key(KeyEvent::press(Key::ArrowUp), now);
        assert!(
            scroll.offset().y < 48.0 - 0.01,
            "滚动目标上的方向键滚动内容：{}",
            scroll.offset().y
        );
        drive(&mut core);
        // 陷阱内从滚动目标 Tab 回到首个按钮，且滚入把按钮 0 带回视口（offset → 0）。
        tab(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&focus_id_of(&core, &pressables[0])),
            "Tab 在模态陷阱内回到首个按钮"
        );
        assert!(
            scroll.offset().y.abs() < 0.01,
            "回到按钮 0 时最小滚入回到顶部：{}",
            scroll.offset().y
        );
        // 陷阱内从首个按钮 Shift+Tab 逆序到最后一个停靠点（滚动目标）。
        let _ = core.handle_key(
            KeyEvent::press(Key::Tab).with_modifiers(crate::focus::Modifiers::SHIFT),
            now,
        );
        drive(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&scroll_focus_id(scroll_id)),
            "Shift+Tab 逆序回到滚动目标"
        );
    }

    /// 浮层内容内 SplitPane：几何/锚定/焦点目标（带浮层作用域）/键盘调整与指针命中拖拽都按内容 laid 树工作；
    /// 分隔条几何读回 <SplitPane 路径>#divider（内容局部），键盘/拖拽调整改变共享比例并产生 on_resize。
    #[test]
    #[allow(clippy::too_many_lines)]
    fn overlay_content_split_pane_keyboard_and_pointer_drag() {
        use crate::layout::{Frame, SplitDirection, SplitPane, SplitRatio, SplitState};
        use crate::overlays::{Modal, OpenTrigger};

        #[derive(Clone)]
        struct PageState {
            split: SplitState,
            log: Vec<&'static str>,
        }
        fn pane_button(label: &str) -> Element<&'static str> {
            Element::from(
                Pressable::new(|_state: InteractionState| -> Element<&'static str> {
                    Element::from(
                        GelvBox::new()
                            .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_5))
                            .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_5))
                            .background(crate::tokens::BG_RAISED),
                    )
                })
                .name(label.to_owned())
                .role(Role::Button)
                .on_press("press"),
            )
        }
        fn view(app: &PageState) -> Element<&'static str> {
            // 默认最小窗格是 SPACE_7（32dp）：内容区 96dp、usable 95dp 时第一窗格上限只有 63dp，
            // 键盘右移一步（47.5 → 63.5 被夹到上限 63）就已饱和，后续右拖不可能再增大。把最小窗格设为
            // SPACE_3（8dp），使本场景按注释的 50% → 63.5/95 展开并保留继续右拖增大的空间。
            let split: Element<&'static str> = Element::from(
                SplitPane::new(SplitDirection::Horizontal, app.split.clone())
                    .first(pane_button("甲"))
                    .second(pane_button("乙"))
                    .min_first(crate::tokens::SPACE_3)
                    .min_second(crate::tokens::SPACE_3)
                    .on_resize("resize")
                    .on_reset("reset")
                    .divider_name("调整分栏"),
            );
            let content: Element<&'static str> = Element::from(
                Frame::<&'static str>::column()
                    .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                    .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
                    .child(split),
            );
            let modal = Modal::<&'static str>::new("分栏", content)
                .open(true)
                .dismiss_on_escape(true)
                .dismiss_on_outside_press(false)
                .on_open_change(|_| "open")
                .on_dismiss(|_| "dismiss");
            Element::from(
                Frame::<&'static str>::column()
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .background(crate::tokens::BG_CANVAS)
                    .child(modal),
            )
        }
        fn update(
            app: &mut PageState,
            message: &'static str,
            _sender: &MessageSender<&'static str>,
        ) {
            app.log.push(message);
        }
        let split = SplitState::new(SplitRatio::HALF);
        let state = PageState {
            split: split.clone(),
            log: Vec::new(),
        };
        let (mut core, _sender) = core_with(state, view, update);
        let now = Duration::ZERO;
        let viewport = GeometrySize::new(400.0, 300.0);
        let drive = |core: &mut RuntimeCore<PageState, &'static str>| {
            for _ in 0..MAX_MOUNT_PASSES {
                core.evaluate_live(now);
                let needs = core.layout_frame(viewport, None, now).expect("布局帧成功");
                if !needs {
                    break;
                }
            }
        };
        drive(&mut core);
        let declarations = {
            let current = core.current().expect("当前根");
            crate::overlays_wiring::collect_overlay_declarations(current)
        };
        let anchors = core.overlay_anchors.clone();
        let messages = {
            let (wiring, focus) = (&mut core.overlays, &mut core.focus);
            wiring.sync_declarations(declarations, &anchors, focus)
        };
        for message in messages {
            core.sender.send(message);
        }
        let open_requests = core.overlays.open_requests();
        assert_eq!(open_requests.len(), 1);
        let key = open_requests[0].clone();
        let size = core
            .frame()
            .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
            .expect("内容尺寸已测");
        let position = core
            .overlays
            .position_for(&key, size, viewport)
            .expect("Modal 定位");
        let hint = core.overlay_focus_hint(&key);
        core.overlays.set_focus_hint(&key, hint);
        {
            let (wiring, focus) = (&mut core.overlays, &mut core.focus);
            assert!(wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now));
        }
        core.reconcile_after_overlay(now);
        drive(&mut core);
        let content_prefix = format!("overlay:{}", key.as_str());
        let host_rect = core
            .overlays
            .host()
            .info(&key)
            .expect("Modal 条目已登记")
            .position
            .rect;
        let padding = core.theme.snapshot().get(tokens::SPACE_4).dp();
        let scene = core.frame().expect("场景");
        let content = scene.overlay_contents.get(&key).expect("内容场景已构建");
        let divider_geometry = content
            .geometry
            .iter()
            .find(|(path, _)| path == "/0/0/0#divider")
            .map(|(_, rect)| *rect)
            .expect("内容内分隔条几何读回 /0/0/0#divider");
        assert!(
            divider_geometry.size.height > 0.0,
            "分隔条几何有效：{divider_geometry:?}"
        );
        // 分隔条目标：活动、带浮层作用域与所属内容树，注册到焦点模型（陷阱内的分隔条 Tab 停靠点）。
        let (divider_focus_id, divider_pointer_id, divider_active, divider_tree, divider_scope) =
            core.mount
                .targets
                .values()
                .find(|entry| {
                    entry.kind == TargetKind::SplitDivider && entry.key.starts_with(&content_prefix)
                })
                .map(|entry| {
                    (
                        entry.focus_id.clone(),
                        entry.pointer_id.clone(),
                        entry.active,
                        entry.tree.clone(),
                        entry.scope.clone(),
                    )
                })
                .expect("内容内分隔条目标已登记");
        assert!(divider_active, "内容内分隔条目标活动");
        assert_eq!(divider_tree.as_ref(), Some(&key), "分隔条目标带所属内容树");
        assert_eq!(
            divider_scope.as_ref(),
            Some(&overlay_scope_id(&key)),
            "分隔条目标带浮层作用域"
        );
        let pressables: Vec<String> = core
            .mount
            .seen_targets
            .iter()
            .filter(|target| {
                target.starts_with(&format!("{content_prefix}/"))
                    && core
                        .mount
                        .targets
                        .get(*target)
                        .is_some_and(|entry| entry.kind == TargetKind::Pressable)
            })
            .cloned()
            .collect();
        assert_eq!(
            pressables.len(),
            2,
            "两个窗格各一个按钮目标：{pressables:?}"
        );
        let focus_id_of = |core: &RuntimeCore<PageState, &'static str>, target: &str| {
            core.mount
                .targets
                .get(target)
                .expect("目标存在")
                .focus_id
                .clone()
        };
        assert_eq!(
            core.focus_model().focused(),
            Some(&focus_id_of(&core, &pressables[0])),
            "初始焦点 = 内容里 lowering 顺序最靠前的可聚焦 Pressable（甲）"
        );
        // Tab：甲 → 乙 → 陷阱回绕到分隔条（分隔条在 lowering 中先于窗格子项登记）。
        let _ = core.handle_key(KeyEvent::press(Key::Tab), now);
        drive(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&focus_id_of(&core, &pressables[1])),
            "Tab → 乙"
        );
        let _ = core.handle_key(KeyEvent::press(Key::Tab), now);
        drive(&mut core);
        assert_eq!(
            core.focus_model().focused(),
            Some(&divider_focus_id),
            "Tab 在陷阱内回绕到内容分隔条"
        );
        // 键盘调整：ArrowRight 步进 +16dp（内容区 96dp、usable 95dp；50% → 63.5/95）。
        let before = split.first_fraction();
        let _ = core.handle_key(KeyEvent::press(Key::ArrowRight), now);
        core.step(now).expect("on_resize 消息批次");
        drive(&mut core);
        assert!(
            (split.first_fraction() - (47.5 + 16.0) / 95.0).abs() < 0.01,
            "ArrowRight 调整内容内 SplitPane：{}",
            split.first_fraction()
        );
        assert!(
            core.state().expect("状态").log.contains(&"resize"),
            "on_resize 消息经 update"
        );
        let after_key = split.first_fraction();
        assert!(after_key > before);
        // 重建后场景的分隔条几何随比例移动（内容局部坐标）。
        let scene = core.frame().expect("场景");
        let moved_geometry = scene
            .overlay_contents
            .get(&key)
            .expect("内容场景")
            .geometry
            .iter()
            .find(|(path, _)| path == "/0/0/0#divider")
            .map(|(_, rect)| *rect)
            .expect("分隔条几何");
        assert!(
            moved_geometry.origin.x > divider_geometry.origin.x + 1.0,
            "分隔条几何随键盘调整右移：{divider_geometry:?} → {moved_geometry:?}"
        );
        // 指针命中：窗口坐标 = 宿主矩形 + 表面内边距 + 内容局部命中矩形；命中给出可拖拽分隔条目标。
        let divider_point = Point::new(
            host_rect.origin.x
                + padding
                + moved_geometry.origin.x
                + moved_geometry.size.width / 2.0,
            host_rect.origin.y
                + padding
                + moved_geometry.origin.y
                + moved_geometry.size.height / 2.0,
        );
        let divider_hit = core
            .pointer_hit_at(divider_point)
            .expect("内容内分隔条命中");
        assert!(
            divider_hit.draggable && !divider_hit.activation,
            "分隔条命中可拖拽不计激活"
        );
        assert_eq!(
            divider_hit.target, divider_pointer_id,
            "命中目标 = 内容分隔条指针 ID"
        );
        // 拖拽：按下捕获 → 右移 8dp → 比例增加 → 帧末 flush 后入队 on_resize。
        core.handle_pointer(
            PointerEvent::Down {
                position: divider_point,
                button: PointerButton::Primary,
                hit: Some(divider_hit),
            },
            now,
        );
        let moved = Point::new(divider_point.x + 8.0, divider_point.y);
        core.handle_pointer(
            PointerEvent::Move {
                position: moved,
                hit: core.pointer_hit_at(moved),
            },
            now,
        );
        assert!(
            split.first_fraction() > after_key + 0.05,
            "拖动内容内分隔条改变比例：{}",
            split.first_fraction()
        );
        core.flush_outgoing();
        core.step(now).expect("on_resize 消息批次");
        core.handle_pointer(
            PointerEvent::Up {
                position: moved,
                button: PointerButton::Primary,
                hit: None,
            },
            now,
        );
        drive(&mut core);
        assert!(
            core.state()
                .expect("状态")
                .log
                .iter()
                .filter(|line| **line == "resize")
                .count()
                >= 2,
            "键盘与拖拽各产生 on_resize：{:?}",
            core.state().expect("状态").log
        );
    }

    /// 滚动语义/UIA（c）：ScrollArea 建 `Role::ScrollView` 节点（名称「滚动区域」、动作 `Focus`）；
    /// 运行时经 extras.range 给竖直滚动范围与当前偏移（随滚动更新）；滚动区域焦点目标映射到该节点。
    #[test]
    fn scroll_area_semantics_expose_scroll_range_offset_and_focus() {
        use crate::box_model::{Box as LayoutBox, FillWeight, SizeRule};
        use crate::scroll::{ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState};
        use crate::semantics::{Action, RangeValue, Role};
        let now = Duration::ZERO;
        let scroll = ScrollState::new();
        let scroll_view = scroll.clone();
        let row = || {
            LayoutBox::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_6))
        };
        let view = move |_state: &u8| -> Element<u8> {
            let content: Element<u8> = crate::layout::VStack::<u8>::new()
                .child(row())
                .child(row())
                .child(row())
                .child(row())
                .into();
            ScrollArea::new(scroll_view.clone())
                .axis(ScrollAxis::Vertical)
                .scrollbar(ScrollBarVisibility::Always)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .child(content)
                .into()
        };
        let (mut core, _sender) = core_with(0_u8, view, |_state, _message, _sender| {});
        let viewport = GeometrySize::new(400.0, 320.0);
        let drive = |core: &mut RuntimeCore<u8, u8>| {
            for _ in 0..MAX_MOUNT_PASSES {
                core.set_viewport_dp(viewport);
                core.evaluate_live(now);
                let needs = core.layout_frame(viewport, None, now).expect("布局帧成功");
                if !needs {
                    break;
                }
            }
            core.refresh_semantics().expect("语义树");
        };
        drive(&mut core);
        let max = scroll.max_offset().y;
        assert!(max > 0.0, "4×24dp 内容高于 64dp 视口（max={max}）");
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let scroll_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.role == Role::ScrollView)
            .expect("ScrollArea 的 ScrollView 语义节点");
        assert_eq!(scroll_node.name.as_deref(), Some("滚动区域"));
        assert_eq!(scroll_node.actions, vec![Action::Focus]);
        assert_eq!(
            scroll_node.range,
            Some(RangeValue {
                value: Some(0.0),
                min: 0.0,
                max,
                step: None,
            }),
            "初始偏移 0、范围 [0, max]"
        );
        // 滚动后语义刷新：range.value 跟随当前偏移。
        scroll.scroll_to(Point::new(0.0, 12.0));
        drive(&mut core);
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let scroll_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.role == Role::ScrollView)
            .expect("ScrollView 语义节点");
        assert_eq!(
            scroll_node.range.expect("range").value,
            Some(12.0),
            "range.value 跟随当前滚动偏移"
        );
        // 滚动区域焦点目标（scroll:<handle>）映射到 ScrollView 节点。
        assert!(core.focus_for_tests(
            &scroll_focus_id(scroll.handle_id()),
            crate::focus::FocusCause::Keyboard
        ));
        drive(&mut core);
        let snapshot = core.semantics_snapshot().expect("语义快照").clone();
        let scroll_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.role == Role::ScrollView)
            .expect("ScrollView 语义节点");
        assert!(
            scroll_node.states.focused,
            "滚动区域焦点映射到 ScrollView 节点"
        );
        assert!(snapshot.node(scroll_node.id.as_str()).is_some());
    }

    /// 虚拟列表的滚动区域语义：`VirtualList` 自带滚动区域建 `ScrollView` 节点并带竖直滚动范围；
    /// `List` 容器与实现项的 `Collection` 语义不受影响。
    #[test]
    fn virtual_list_scroll_area_semantics_expose_scroll_range() {
        use crate::scroll::VirtualListState;
        use crate::semantics::{Collection, Role};
        let state: VirtualListState<u32> = VirtualListState::new();
        let calls = Rc::new(Cell::new(0));
        let key_calls = Rc::new(Cell::new(0));
        let state_view = state.clone();
        let calls_view = Rc::clone(&calls);
        let keys_view = Rc::clone(&key_calls);
        let (mut core, _sender) = core_with(
            0_u8,
            move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, Some(5000)),
            |_state, _message, _sender| {},
        );
        let viewport = GeometrySize::new(400.0, 320.0);
        let snapshot = drive_semantics(&mut core, viewport, Duration::ZERO);
        let scroll_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.role == Role::ScrollView)
            .expect("VirtualList 滚动区域的 ScrollView 节点");
        assert_eq!(scroll_node.name.as_deref(), Some("滚动区域"));
        let range = scroll_node.range.expect("虚拟列表滚动范围");
        assert!(range.max > 0.0 && range.min == 0.0 && range.value.is_some());
        assert!(
            range
                .value
                .is_some_and(|value| value >= 0.0 && value <= range.max),
            "当前偏移落在 [min,max] 内：{range:?}"
        );
        assert!(
            snapshot.nodes().iter().any(|node| node.role == Role::List
                && node.collection == Some(Collection::container(10_000))),
            "List 容器集合语义保留"
        );
    }
}
