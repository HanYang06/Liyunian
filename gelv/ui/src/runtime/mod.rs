//! 视图宿主与运行时核心：`ViewHost<S, M>`、`MessageSender<M>`、消息批处理、帧步进与身份/事件接口。
//!
//! 设计依据：[component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §4/§5/§6
//! 与 [2026-12-27-element-runtime-contract.md](../../../docs/notes/2026-12-27/2026-12-27-element-runtime-contract.md)。
//! 本模块是平台无关的公开入口：GPUI 只出现在 `adapter` 私有层（`adapter::view`），本模块不引用 GPUI。
//!
//! # 结构与状态
//!
//! - 公开入口：`ViewHost`（固定主题、单窗口，初始视图在开窗前校验）、`MessageSender`（线程安全队列、
//!   关闭后 no-op、入队即唤醒）与 FIFO 批处理（每批更新后一次 `view` + `validate` + 挂载，批内新投递
//!   进入下一批，每帧最多 [`MAX_MESSAGES_PER_FRAME`] 条、超出留到下一帧）。
//! - 运行时核心 `RuntimeCore` 持有 `FocusModel`/`KeyDispatcher`/`PointerModel`、状态层、页面元素树、
//!   挂载身份表、布局帧场景、滚动/浮层/文本输入/图像/图标/语义接线；每帧经 `evaluate_live → layout_frame`
//!   至多 [`MAX_MOUNT_PASSES`] 轮收敛，输出 `FrameScene` 供适配层绘制。
//! - 可挂载节点类别：`Box`/`Text`/`Image` 根、布局原语（含 `Frame`）、`Pressable`/`FocusScope`/语义包装、
//!   `ScrollArea`、`VirtualList`、浮层节点（`Popup`/`Modal`/`Tooltip`/`ToastHost`，含内容子树）与
//!   `TextInput`；未知类别由 `check_mountable` 以可读 `UiError` 结束，不静默跳过。
//! - 帧调度：`next_deadline` 汇总状态层过渡、滚动、浮层/Tooltip/Toast 计时与活动指示的截止时间；
//!   连续动画按 [`ANIMATION_FRAME_INTERVAL`]（16ms）预约，纯等待计时器不请求中间帧，空闲不请求帧。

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

/// 运行时核心（平台无关，crate 私有）：状态、视图/更新回调、消息邮箱、焦点/键盘/指针模型与
/// 当前挂载树的根元素。适配层的根视图持有一个 `Rc<RefCell<RuntimeCore>>`，在每帧开头调用
/// [`step`](Self::step) 处理消息与重建，再读取 [`current`](Self::current) 布局与绘制。
///
/// 设计决定：核心与适配层之间只通过 `Element<M>` 交换视图描述；`Box`/`Text` 的布局与绘制复用
/// 现有 Box 与排版/绘制路径（不在核心内重复一份几何）。运行时在 `mount` 阶段按
/// `ElementNode::as_any().downcast_ref` 识别节点类别，并按 `MountedNode` 的接口挂到同一帧管线上。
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
    /// 未被当前焦点/路由消费的键盘命令记录（诊断读回；不重试）。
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

mod core;
mod focus;
mod keyboard;
mod layout_frame;
mod lowering;
mod lowering_support;
mod overlay_layout;
mod overlays;
mod pointer;
mod scene;
mod semantics;
mod split;
mod state;
mod text_input;
mod virtual_list;

#[allow(clippy::wildcard_imports)]
pub(crate) use core::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use focus::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use keyboard::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use layout_frame::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use lowering::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use lowering_support::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use overlay_layout::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use overlays::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use pointer::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use scene::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use semantics::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use split::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use state::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use text_input::*;
#[allow(unused_imports)] // 子模块经 use super::* 使用这些名字，编译器不计入本模块的使用
#[allow(clippy::wildcard_imports)]
use virtual_list::*;

#[cfg(test)]
mod tests;
