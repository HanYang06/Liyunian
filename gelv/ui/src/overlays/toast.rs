//! Toast 宿主模型：规格、配置、投递句柄、计时/模态/等待队列与事件。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use crate::semantics::Live;

/// Toast 可以显示的最大条数（toast.md `2/`4：可见堆叠至多 3 条，其余等待）。
pub const TOAST_MAX_VISIBLE: usize = 3;
/// 等待队列容量（toast.md `4：FIFO 16 条，包含模态期间新投递而暂缓显示的可交互 Toast）。
pub const TOAST_WAITING_CAPACITY: usize = 16;
/// 模态暂缓区容量（toast.md `4：可见的可交互 Toast 暂缓，≤3 条；不占 16 条等待队列）。
pub const TOAST_MAX_DEFERRED: usize = 3;
/// Toast 关闭按钮的固定可访问名称（toast.md `7）。
pub const TOAST_CLOSE_LABEL: &str = "关闭通知";

/// Toast 结束原因（toast.md `5；Toast 宿主按此向 `ToastHost::on_remove` 映射消息）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastEndReason {
    /// 自动超时（4s / 带动作 8s）。
    Timeout,
    /// 用户关闭（关闭按钮、或焦点在 Toast 内按 Esc）。
    Dismissed,
    /// 动作激活（先发一次动作事件，再按此原因结束；不再另发用户关闭事件）。
    ActionTriggered,
    /// 宿主清理（state.clear()）或等待队列满被丢弃的最早等待项（不显示、不播报、不触发动作）。
    HostCleared,
}

impl ToastEndReason {
    /// 全部四个结束原因。
    pub const ALL: [Self; 4] = [
        Self::Timeout,
        Self::Dismissed,
        Self::ActionTriggered,
        Self::HostCleared,
    ];

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Dismissed => "dismissed",
            Self::ActionTriggered => "action-triggered",
            Self::HostCleared => "host-cleared",
        }
    }
}

impl fmt::Display for ToastEndReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Toast 身份：由宿主为每条投递分配（单调递增、同窗口唯一；页面不能自行指定或复用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ToastId(u64);

impl ToastId {
    /// 用原始值构造（宿主用；测试与组件可用来对照宿主给出的 id）。
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// 原始值。
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ToastId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "toast#{}", self.0)
    }
}

/// Toast 语气：唯一决定播报等级（info/success/warning -> polite，danger -> assertive）与状态图标，不改变排队顺序。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastTone {
    /// 普通信息。
    Info,
    /// 成功结果。
    Success,
    /// 警告。
    Warning,
    /// 严重错误（assertive 播报；不靠颜色单独表达）。
    Danger,
}

impl ToastTone {
    /// 全部四种语气。
    pub const ALL: [Self; 4] = [Self::Info, Self::Success, Self::Warning, Self::Danger];

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }

    /// tone 唯一决定的 live 播报等级（toast.md `7：info/success/warning -> polite，danger -> assertive）。
    #[must_use]
    pub const fn live(self) -> Live {
        match self {
            Self::Info | Self::Success | Self::Warning => Live::Polite,
            Self::Danger => Live::Assertive,
        }
    }
}

impl fmt::Display for ToastTone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Toast 可选的单个动作：可见标签 + 激活时发出的语义消息（动作只触发一次）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction<M> {
    /// 可见标签（短动词或动词加对象；也是按钮的可访问名称）。
    label: String,
    /// 激活动作时发给应用的消息。
    message: M,
}

impl<M> ToastAction<M> {
    /// 构造动作。
    #[must_use]
    pub fn new(label: impl Into<String>, message: M) -> Self {
        Self {
            label: label.into(),
            message,
        }
    }

    /// 可见标签。
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// 动作消息。
    #[must_use]
    pub fn message(&self) -> &M {
        &self.message
    }
}

/// 一条 Toast 的内容规格：纯文本消息、tone、可选单动作、可选关闭按钮。
///
/// 页面不能指定任意时长、位置、层级或队列优先级；身份与生命周期由宿主拥有；内容不做原地更新（消息变化是
/// 新 Toast，重复文案是独立 Toast）。M5 的 `Toast<M>` 是对应的组件壳：它把同一组内容转成 `ToastSpec<M>`
/// （`ToastSpec::info(...).action(label, message).dismissible(true)` 或实现本地 trait
/// [`IntoToastSpec`] 后直接 `state.push(toast)`）。`M` 是动作消息类型，与元素树的消息类型一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastSpec<M> {
    /// 语气。
    tone: ToastTone,
    /// 纯文本消息（自足可读，不依赖颜色/图标）。
    message: String,
    /// 可选单动作。
    action: Option<ToastAction<M>>,
    /// 是否带关闭按钮（默认 false；只影响交互性与按钮，不延长 4s 默认时长）。
    dismissible: bool,
}

impl<M> ToastSpec<M> {
    /// 用 tone 与消息构造（无动作、无关闭按钮）。
    #[must_use]
    pub fn new(tone: ToastTone, message: impl Into<String>) -> Self {
        Self {
            tone,
            message: message.into(),
            action: None,
            dismissible: false,
        }
    }

    /// info 语气。
    #[must_use]
    pub fn info(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Info, message)
    }

    /// success 语气。
    #[must_use]
    pub fn success(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Success, message)
    }

    /// warning 语气。
    #[must_use]
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Warning, message)
    }

    /// danger 语气（assertive 播报）。
    #[must_use]
    pub fn danger(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Danger, message)
    }

    /// 设置单个动作（单槽位，后设覆盖先设）；激活后发一次动作消息并按 ActionTriggered 结束。
    #[must_use]
    pub fn action(mut self, label: impl Into<String>, message: M) -> Self {
        self.action = Some(ToastAction::new(label, message));
        self
    }

    /// 设置是否带关闭按钮（默认 false）。
    #[must_use]
    pub const fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// 语气。
    #[must_use]
    pub const fn tone(&self) -> ToastTone {
        self.tone
    }

    /// 消息文本。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 动作（标签 + 消息）的只读引用。
    #[must_use]
    pub fn action_spec(&self) -> Option<&ToastAction<M>> {
        self.action.as_ref()
    }

    /// 动作的可见标签（没有动作为 None）。
    #[must_use]
    pub fn action_label(&self) -> Option<&str> {
        self.action.as_ref().map(ToastAction::label)
    }

    /// 是否带关闭按钮。
    #[must_use]
    pub const fn is_dismissible(&self) -> bool {
        self.dismissible
    }

    /// 是否是可交互 Toast：带动作或带关闭按钮（两者都使控件可被焦点到达；模态期间不显示）。
    #[must_use]
    pub const fn is_interactive(&self) -> bool {
        self.action.is_some() || self.dismissible
    }
}

/// 投递适配 trait：让 M5 的 `Toast<M>`（本地类型）无需违反孤儿规则即可传给
/// [`ToastHostState::push`]。
///
/// `gelv_ui` 为 [`ToastSpec`] 提供恒等实现；`gelv_components` 在自己的 crate 里为 `Toast<M>` 实现
/// [`IntoToastSpec`]（本地类型作 `Self`，合法），或者组件壳内部转成 `ToastSpec` 再投递。
pub trait IntoToastSpec<M> {
    /// 转成宿主使用的 Toast 规格。
    fn into_toast_spec(self) -> ToastSpec<M>;
}

impl<M> IntoToastSpec<M> for ToastSpec<M> {
    fn into_toast_spec(self) -> ToastSpec<M> {
        self
    }
}

/// 投递句柄的内部队列操作（按调用顺序保存，在宿主下一次 [`ToastHostModel::tick`] 里消费）。
enum InboxOp<M> {
    /// 投递一条 Toast。
    Push(ToastSpec<M>),
    /// 宿主清理：移除当前所有条目。
    Clear,
}

/// 投递句柄的内部可变状态（同窗口的父层与宿主共享）。
struct ToastInbox<M> {
    /// 尚未被宿主消费的操作（FIFO）。
    ops: Vec<InboxOp<M>>,
}

/// 父层持有的 Toast 投递句柄（可克隆、共享同一窗口队列；队列/可见/计时由 [`ToastHostModel`] 拥有）。
///
/// 页面用它投递通知与请求宿主清理；不能指定位置、层级、时长或优先级。重复投递同一文案是各自独立的 Toast。
/// [`ToastHostState::push`] 与 [`ToastHostState::clear`] 只入队操作，宿主在下一次 [`ToastHostModel::tick`]
/// 按调用顺序处理（让状态变化与时间推进保持确定性、可测试）；[`ToastHostModel::next_deadline`] 在有等待
/// 操作时返回当前时刻，运行时应立即调度一次 tick。
#[derive(Debug)]
pub struct ToastHostState<M> {
    /// 共享的待处理操作队列。
    inbox: Rc<RefCell<ToastInbox<M>>>,
}

impl<M> ToastHostState<M> {
    /// 新建空投递句柄（每窗口一个；不同窗口的宿主互不共享）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inbox: Rc::new(RefCell::new(ToastInbox { ops: Vec::new() })),
        }
    }

    /// 向宿主投递一条 Toast（入队；在下一次 tick 按顺序处理）。
    pub fn push(&self, toast: impl IntoToastSpec<M>) {
        self.inbox
            .borrow_mut()
            .ops
            .push(InboxOp::Push(toast.into_toast_spec()));
    }

    /// 请求宿主清理：移除当前所有可见、等待、暂缓与退场中的 Toast（已结束的按原原因、其余按 HostCleared），
    /// 不再播报、不触发动作；在之后投递的新 Toast 正常处理。
    pub fn clear(&self) {
        self.inbox.borrow_mut().ops.push(InboxOp::Clear);
    }

    /// 取出全部待处理操作（宿主独占消费）。
    fn take_ops(&self) -> Vec<InboxOp<M>> {
        std::mem::take(&mut self.inbox.borrow_mut().ops)
    }

    /// 是否有待宿主处理的操作（用于 [`ToastHostModel::next_deadline`]）。
    fn has_pending(&self) -> bool {
        !self.inbox.borrow().ops.is_empty()
    }
}

impl<M> Clone for ToastHostState<M> {
    fn clone(&self) -> Self {
        Self {
            inbox: Rc::clone(&self.inbox),
        }
    }
}

impl<M> Default for ToastHostState<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> fmt::Debug for ToastInbox<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ToastInbox")
            .field("ops", &self.ops.len())
            .finish()
    }
}

/// Toast 宿主配置：默认时长（4s）、带动作时长（8s）、退场时长与减少动态效果。
///
/// 时长是宿主的闭集规则，调用方不能传任意时长。退场时长缺省 90ms（base.css motion.duration.fast；
/// motion.md 规定 Toast 退场用 fast），运行时可用主题解析值覆盖；减少动态效果下 [`Self::effective_exit`]
/// 为 0（退场立即不可交互且立即从宿主移除），计时规则不变。主题的 `ToastEnter`/`ToastExit` 过渡由运行时
/// 用 `StandardTransition` 驱动，本配置只决定移除时点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToastHostConfig {
    /// 无动作 Toast 的显示时长（缺省 4s）。
    default_timeout: Duration,
    /// 带动作 Toast 的显示时长（缺省 8s；只有关闭按钮不延长）。
    action_timeout: Duration,
    /// 退场时长（缺省 90ms = motion.duration.fast）。
    exit: Duration,
    /// 是否减少动态效果（不改计时与暂停；退场立即结束）。
    reduced_motion: bool,
}

impl ToastHostConfig {
    /// 无动作 Toast 的缺省时长（4 秒，toast.md `5）。
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(4);
    /// 带动作 Toast 的缺省时长（8 秒，toast.md `5）。
    pub const ACTION_TIMEOUT: Duration = Duration::from_secs(8);
    /// 缺省退场时长（90ms = base.css motion.duration.fast；motion.md：Toast 退场用 fast）。
    pub const DEFAULT_EXIT: Duration = Duration::from_millis(90);

    /// 缺省配置（4s/8s/90ms、未开启减少动态效果）。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            default_timeout: Self::DEFAULT_TIMEOUT,
            action_timeout: Self::ACTION_TIMEOUT,
            exit: Self::DEFAULT_EXIT,
            reduced_motion: false,
        }
    }

    /// 覆盖无动作 Toast 的显示时长。
    #[must_use]
    pub const fn with_default_timeout(mut self, timeout: Duration) -> Self {
        self.default_timeout = timeout;
        self
    }

    /// 覆盖带动作 Toast 的显示时长。
    #[must_use]
    pub const fn with_action_timeout(mut self, timeout: Duration) -> Self {
        self.action_timeout = timeout;
        self
    }

    /// 覆盖退场时长（运行时传主题解析出的 ToastExit/ToastHide 时长）。
    #[must_use]
    pub const fn with_exit_duration(mut self, exit: Duration) -> Self {
        self.exit = exit;
        self
    }

    /// 设置是否减少动态效果。
    #[must_use]
    pub const fn with_reduced_motion(mut self, reduced_motion: bool) -> Self {
        self.reduced_motion = reduced_motion;
        self
    }

    /// 无动作 Toast 的显示时长。
    #[must_use]
    pub const fn default_timeout(&self) -> Duration {
        self.default_timeout
    }

    /// 带动作 Toast 的显示时长。
    #[must_use]
    pub const fn action_timeout(&self) -> Duration {
        self.action_timeout
    }

    /// 配置的退场时长。
    #[must_use]
    pub const fn exit_duration(&self) -> Duration {
        self.exit
    }

    /// 是否开启减少动态效果。
    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// 实际退场时长：减少动态效果时为 0，否则为配置的退场时长。
    #[must_use]
    pub const fn effective_exit(&self) -> Duration {
        if self.reduced_motion {
            Duration::ZERO
        } else {
            self.exit
        }
    }
}

impl Default for ToastHostConfig {
    fn default() -> Self {
        Self::new()
    }
}

/// Toast 在宿主中的阶段（toast.md `4/`5；Waiting/Deferred 不显示、不计时；Closing 立即不可交互、退场结束移除）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastStatus {
    /// 等待队列中（FIFO，≤16；不计时、不播报）。
    Waiting,
    /// 模态暂缓区中（从可见退下，冻结剩余时长；模态全关后优先于等待队列恢复，不重播）。
    Deferred,
    /// 可见堆叠中（≤3；首次进入时播报一次并开始计时）。
    Visible,
    /// 退场中（不再接受指针/键盘激活；退场结束才从宿主与语义树移除）。
    Closing,
}

impl ToastStatus {
    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Deferred => "deferred",
            Self::Visible => "visible",
            Self::Closing => "closing",
        }
    }
}

impl fmt::Display for ToastStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Toast 的只读快照（测试、调试与运行时渲染用）。
#[allow(clippy::struct_excessive_bools)] // 只读快照如实携带可关闭/暂停/已播报/可交互等独立事实。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastInfo {
    /// 宿主分配的身份。
    pub id: ToastId,
    /// 语气。
    pub tone: ToastTone,
    /// 消息文本。
    pub message: String,
    /// 动作标签（没有动作或动作已触发后为 None）。
    pub action_label: Option<String>,
    /// 是否带关闭按钮。
    pub dismissible: bool,
    /// 当前阶段。
    pub status: ToastStatus,
    /// 可见时的剩余时长（等待时是完整时长；暂缓时是冻结的剩余时长；Closing 为 0）。
    pub remaining: Duration,
    /// 当前是否因悬停/焦点/窗口失活暂停（仅 Visible 可能为 true）。
    pub paused: bool,
    /// 是否已播报过（首次进入可见堆叠时播报一次；重新显示不再播报）。
    pub announced: bool,
    /// 是否是可交互 Toast（带动作或关闭按钮）。
    pub interactive: bool,
}

/// Toast 宿主向运行时报告的事件（纯值；运行时把它们映射为消息/语义树/live region 操作）。
///
/// - [`ToastHostEvent::Announce`]：某条 Toast 首次进入可见堆叠（消息文本作为对应 live region 的子节点插入
///   播报一次；等待/暂缓/重显/丢弃/移除都不产生该事件）；
/// - [`ToastHostEvent::Action`]：动作被激活一次（消息交给应用；随后该条按 ActionTriggered 结束）；
/// - [`ToastHostEvent::Removed`]：条目真正从宿主移除（退场结束、等待项溢出被丢弃、宿主清理；带原因）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastHostEvent<M> {
    /// 首次进入可见堆叠：播报一次。`live` 由 `tone` 唯一决定（`ToastTone::live`）。
    Announce {
        /// 条目身份。
        id: ToastId,
        /// 语气。
        tone: ToastTone,
        /// 对应 live region 等级（Polite/Assertive）。
        live: Live,
        /// 完整消息文本（live region 唯一插入的文本）。
        message: String,
    },
    /// 动作被激活（只发一次）：动作消息。
    Action {
        /// 条目身份。
        id: ToastId,
        /// 动作消息（由 `ToastSpec::action` 提供）。
        message: M,
    },
    /// 条目已从宿主移除。
    Removed {
        /// 条目身份。
        id: ToastId,
        /// 结束原因。
        reason: ToastEndReason,
    },
}

/// 宿主内部的 Toast 条目（规格 + 阶段 + 计时 + 暂停标记）。
#[derive(Clone, Debug)]
struct ToastEntry<M> {
    /// 宿主分配的身份。
    id: ToastId,
    /// 到达序号（可见堆叠的视觉/焦点顺序按它自早到晚）。
    seq: u64,
    /// 内容规格。
    spec: ToastSpec<M>,
    /// 当前阶段。
    status: ToastStatus,
    /// 剩余显示时长（仅 Visible 递减；Waiting/Deferred 冻结；Closing 不用）。
    remaining: Duration,
    /// 是否已播报过。
    announced: bool,
    /// 指针是否在该 Toast 表面内（暂停条件之一）。
    hovered: bool,
    /// 键盘焦点是否在该 Toast 的控件内（暂停条件之一）。
    focused: bool,
    /// 结束原因（进入 Closing 时写入）。
    end_reason: Option<ToastEndReason>,
    /// 退场剩余时长（Closing 时递减）。
    exit_remaining: Duration,
}

/// Toast 宿主模型：拥有可见堆叠（≤3）、等待队列（FIFO ≤16）、模态暂缓区（≤3）、计时/暂停、关闭与事件。
///
/// 时间只来自 [`ToastHostModel::tick`] 传入的单调时刻；本模型不读系统时钟、不创建线程/定时器。运行时每帧
/// 先调 `tick(now)` 推进时间，再调用状态变化方法（悬停/焦点/窗口失活/模态/投递），并用
/// [`ToastHostModel::next_deadline`] 参与调度。减少动态效果不改计时与暂停，只让退场立即完成。
///
/// 事件顺序（同一 tick 内确定）：先处理上一 tick 已进入 Closing 的退场（到点则 Removed）→ 再处理可见条目的
/// 超时（进入 Closing；退场为 0 时同 tick Removed）→ 按调用顺序消费投递句柄的 Push/Clear（Clear 按到达顺序
/// 对其余条目发 Removed，不播报、不动作；Push 满 16 等待时丢弃最早等待项并 Removed{HostCleared}）→ 最后补位
/// （暂缓项优先，再等待队列里第一个当前可显示项；进入可见时首次播报 Announce，多条按到达顺序）。
///
/// 方法返回的事件由运行时负责分发（语义树/live region、动作消息、`on_remove` 消息）；本模型不调用闭包。
#[derive(Debug)]
pub struct ToastHostModel<M> {
    /// 共享投递句柄。
    state: ToastHostState<M>,
    /// 配置（时长/退场/减少动态效果）。
    config: ToastHostConfig,
    /// 全部活动条目（到达顺序；移除即删）。
    entries: Vec<ToastEntry<M>>,
    /// 可见堆叠（按到达序号自早到晚：视觉自上而下、焦点顺序）。
    visible: Vec<ToastId>,
    /// 等待队列（FIFO）。
    waiting: VecDeque<ToastId>,
    /// 模态暂缓区（按到达序号自早到晚；不占 16 队列）。
    deferred: Vec<ToastId>,
    /// 当前是否有模态打开（任一）。
    modal_open: bool,
    /// 窗口是否激活（失活/最小化时暂停所有可见条目计时）。
    window_active: bool,
    /// 上一次 tick 的时刻（其他方法不推进时间）。
    last_now: Duration,
    /// 下一条 Toast 的身份。
    next_id: u64,
    /// 下一个到达序号。
    next_seq: u64,
}

impl<M: Clone> ToastHostModel<M> {
    /// 新建 Toast 宿主模型（绑定一个窗口的投递句柄与配置；首次 tick 前时间视为 0）。
    #[must_use]
    pub fn new(state: ToastHostState<M>, config: ToastHostConfig) -> Self {
        Self {
            state,
            config,
            entries: Vec::new(),
            visible: Vec::new(),
            waiting: VecDeque::new(),
            deferred: Vec::new(),
            modal_open: false,
            window_active: true,
            last_now: Duration::ZERO,
            next_id: 1,
            next_seq: 0,
        }
    }

    /// 当前配置。
    #[must_use]
    pub fn config(&self) -> ToastHostConfig {
        self.config
    }

    /// 当前是否有模态打开（由 [`ToastHostModel::set_modal_open`] 设置）。
    #[must_use]
    pub const fn is_modal_open(&self) -> bool {
        self.modal_open
    }

    /// 内部：按身份取条目。
    fn entry(&self, id: ToastId) -> Option<&ToastEntry<M>> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// 内部：按身份取条目下标。
    fn entry_index(&self, id: ToastId) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }

    /// 内部：某条 Toast 的自动结束时长（只有动作延长到 8s；关闭按钮不延长）。
    fn timeout_for(&self, spec: &ToastSpec<M>) -> Duration {
        if spec.action_spec().is_some() {
            self.config.action_timeout
        } else {
            self.config.default_timeout
        }
    }

    /// 推进到时刻 now 并返回本次产生的事件（时间只在此推进；见类型级文档的事件顺序）。
    pub fn tick(&mut self, now: Duration) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        let elapsed = now.saturating_sub(self.last_now);
        self.last_now = now;

        // 1. 上一 tick 起处于 Closing 的条目：退场计时（退场不受暂停影响）。
        let mut finished: Vec<ToastId> = Vec::new();
        for entry in &mut self.entries {
            if entry.status == ToastStatus::Closing {
                entry.exit_remaining = entry.exit_remaining.saturating_sub(elapsed);
                if entry.exit_remaining.is_zero() {
                    finished.push(entry.id);
                }
            }
        }
        for id in finished {
            self.remove_closing(id, &mut events);
        }

        // 2. 可见且未暂停的条目：显示计时（等待/暂缓/暂停不计时）。
        let window_active = self.window_active;
        let mut timed_out: Vec<ToastId> = Vec::new();
        for entry in &mut self.entries {
            if entry.status == ToastStatus::Visible
                && window_active
                && !entry.hovered
                && !entry.focused
            {
                entry.remaining = entry.remaining.saturating_sub(elapsed);
                if entry.remaining.is_zero() {
                    timed_out.push(entry.id);
                }
            }
        }
        for id in timed_out {
            if self
                .entry(id)
                .is_some_and(|entry| entry.status == ToastStatus::Visible)
            {
                self.close_entry(id, ToastEndReason::Timeout, &mut events);
            }
        }

        // 3. 按调用顺序消费投递句柄的操作。
        let ops = self.state.take_ops();
        for op in ops {
            match op {
                InboxOp::Push(spec) => self.push_entry(spec),
                InboxOp::Clear => self.clear_all(&mut events),
            }
        }

        // 4. 补位：暂缓项优先，再等待队列第一个当前可显示项；补位后仍超过 16 条等待容量才丢弃最早等待项。
        self.refill(&mut events);
        self.enforce_waiting_capacity(&mut events);
        events
    }

    /// 下一次需要调用 [`ToastHostModel::tick`] 的最早时刻（单调时钟读数；没有则为 None）。
    ///
    /// 取可见未暂停条目的剩余时长与 Closing 条目的退场剩余时长中的最早者；存在待处理的投递/清理操作时返回
    /// 当前时刻（`last_now`）要求立即 tick。等待/暂缓/暂停条目不计入。
    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        if self.state.has_pending() {
            return Some(self.last_now);
        }
        let mut deadline: Option<Duration> = None;
        for entry in &self.entries {
            let candidate = match entry.status {
                ToastStatus::Visible => {
                    if !self.window_active || entry.hovered || entry.focused {
                        continue;
                    }
                    self.last_now
                        .checked_add(entry.remaining)
                        .unwrap_or(Duration::MAX)
                }
                ToastStatus::Closing => self
                    .last_now
                    .checked_add(entry.exit_remaining)
                    .unwrap_or(Duration::MAX),
                ToastStatus::Waiting | ToastStatus::Deferred => continue,
            };
            deadline = Some(match deadline {
                Some(current) => current.min(candidate),
                None => candidate,
            });
        }
        deadline
    }

    /// 设置某条 Toast 的指针悬停状态（仅 Visible 生效；返回是否找到并生效）；悬停暂停计时。
    pub fn set_hovered(&mut self, id: ToastId, hovered: bool) -> bool {
        let Some(index) = self.entry_index(id) else {
            return false;
        };
        let entry = &mut self.entries[index];
        if entry.status != ToastStatus::Visible {
            return false;
        }
        entry.hovered = hovered;
        true
    }

    /// 设置某条 Toast 的键盘焦点状态（焦点在其控件内；仅 Visible 生效）；聚焦暂停计时。
    pub fn set_focused(&mut self, id: ToastId, focused: bool) -> bool {
        let Some(index) = self.entry_index(id) else {
            return false;
        };
        let entry = &mut self.entries[index];
        if entry.status != ToastStatus::Visible {
            return false;
        }
        entry.focused = focused;
        true
    }

    /// 设置窗口是否激活（失活/最小化时所有可见条目暂停计时；全部解除后从剩余时长继续）。
    pub fn set_window_active(&mut self, active: bool) {
        self.window_active = active;
    }

    /// 设置是否打开模态（任一），并返回因补位/播报产生的 Announce 事件。
    ///
    /// 打开（true）：可见的可交互 Toast 立即退出可见堆叠、冻结剩余时长按原相对顺序进入暂缓区（≤3，不占
    /// 16 队列；不触发动作、不产生事件），空出的名额从等待队列按规则补入（模态期间只有无动作且无关闭按钮的
    /// 信息型可显示，交互式等待项被跳过不阻塞后面的信息型，保持相对顺序）。关闭（false）：暂缓项优先于等待
    /// 队列重新显示（已播报过不重播），再按到达顺序补入等待项。幂等：状态未变化时返回空事件。
    pub fn set_modal_open(&mut self, modal: bool) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        if self.modal_open == modal {
            return events;
        }
        self.modal_open = modal;
        if modal {
            let interactive: Vec<ToastId> = self
                .visible
                .iter()
                .filter(|id| {
                    self.entry(**id)
                        .is_some_and(|entry| entry.spec.is_interactive())
                })
                .copied()
                .collect();
            for id in interactive {
                self.visible.retain(|candidate| *candidate != id);
                self.deferred.push(id);
                if let Some(index) = self.entry_index(id) {
                    let entry = &mut self.entries[index];
                    entry.status = ToastStatus::Deferred;
                    entry.hovered = false;
                    entry.focused = false;
                }
            }
            let entries = &self.entries;
            self.deferred.sort_by_key(|id| {
                entries
                    .iter()
                    .find(|entry| entry.id == *id)
                    .map_or(u64::MAX, |entry| entry.seq)
            });
        }
        self.refill(&mut events);
        events
    }

    /// 激活某条 Toast 的动作（仅 Visible 且带动作）：返回 Action 事件一次，随后以 ActionTriggered 结束
    /// （若退场时长为 0 则同一返回里再带 Removed；否则在之后的 tick 退场完成时 Removed）。重复激活、无动作、
    /// 已 Closing/已移除都返回空（不会二次触发）。
    pub fn activate_action(&mut self, id: ToastId) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        let Some(index) = self.entry_index(id) else {
            return events;
        };
        if self.entries[index].status != ToastStatus::Visible {
            return events;
        }
        let Some(action) = self.entries[index].spec.action_spec() else {
            return events;
        };
        let message = action.message().clone();
        events.push(ToastHostEvent::Action { id, message });
        self.close_entry(id, ToastEndReason::ActionTriggered, &mut events);
        // 结束立即腾出可见名额：当 tick 可能很远时也要立刻补位（暂缓项优先，再等待队列）。
        self.refill(&mut events);
        events
    }

    /// 用户关闭某条 Toast（关闭按钮，或焦点在 Toast 内按 Esc）：仅 Visible 生效，以 Dismissed 结束（不触发
    /// 动作）；已 Closing/等待/暂缓/不存在返回空。返回的事件：退场为 0 时是 Removed{Dismissed}，否则为空
    /// （Removed 在退场结束的 tick 返回）。
    pub fn dismiss(&mut self, id: ToastId) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        let Some(index) = self.entry_index(id) else {
            return events;
        };
        if self.entries[index].status != ToastStatus::Visible {
            return events;
        }
        self.close_entry(id, ToastEndReason::Dismissed, &mut events);
        self.refill(&mut events);
        events
    }

    /// 可见堆叠的身份列表（视觉自上而下 = 最早到最新 = 焦点顺序）。
    #[must_use]
    pub fn visible_ids(&self) -> Vec<ToastId> {
        self.visible.clone()
    }

    /// 等待队列的身份列表（FIFO 到达顺序）。
    #[must_use]
    pub fn waiting_ids(&self) -> Vec<ToastId> {
        self.waiting.iter().copied().collect()
    }

    /// 模态暂缓区的身份列表（按到达顺序）。
    #[must_use]
    pub fn deferred_ids(&self) -> Vec<ToastId> {
        self.deferred.clone()
    }

    /// 退场中的身份列表（到达顺序）。
    #[must_use]
    pub fn closing_ids(&self) -> Vec<ToastId> {
        self.entries
            .iter()
            .filter(|entry| entry.status == ToastStatus::Closing)
            .map(|entry| entry.id)
            .collect()
    }

    /// 某条 Toast 的只读快照；不存在（或已移除）返回 None。
    #[must_use]
    pub fn toast(&self, id: ToastId) -> Option<ToastInfo> {
        let entry = self.entry(id)?;
        let paused = entry.status == ToastStatus::Visible
            && (!self.window_active || entry.hovered || entry.focused);
        let remaining = if entry.status == ToastStatus::Closing {
            Duration::ZERO
        } else {
            entry.remaining
        };
        Some(ToastInfo {
            id: entry.id,
            tone: entry.spec.tone(),
            message: entry.spec.message().to_owned(),
            action_label: entry.spec.action_label().map(str::to_owned),
            dismissible: entry.spec.is_dismissible(),
            status: entry.status,
            remaining,
            paused,
            announced: entry.announced,
            interactive: entry.spec.is_interactive(),
        })
    }

    /// 某条 Toast 当前是否处于暂停（仅 Visible 可能为真）；不存在返回 false。
    #[must_use]
    pub fn is_paused(&self, id: ToastId) -> bool {
        self.toast(id).is_some_and(|info| info.paused)
    }

    /// 内部：移除一条已到退场终点的 Closing 条目并发 Removed。
    fn remove_closing(&mut self, id: ToastId, events: &mut Vec<ToastHostEvent<M>>) {
        let Some(index) = self.entry_index(id) else {
            return;
        };
        if self.entries[index].status != ToastStatus::Closing {
            return;
        }
        let entry = self.entries.remove(index);
        let reason = entry.end_reason.unwrap_or(ToastEndReason::HostCleared);
        events.push(ToastHostEvent::Removed { id, reason });
    }

    /// 内部：让一条条目以给定原因结束（立即进入 Closing；退场为 0 时立即移除并发 Removed）。
    fn close_entry(
        &mut self,
        id: ToastId,
        reason: ToastEndReason,
        events: &mut Vec<ToastHostEvent<M>>,
    ) {
        let exit = self.config.effective_exit();
        let Some(index) = self.entry_index(id) else {
            return;
        };
        if self.entries[index].status == ToastStatus::Closing {
            return;
        }
        self.visible.retain(|candidate| *candidate != id);
        self.waiting.retain(|candidate| *candidate != id);
        self.deferred.retain(|candidate| *candidate != id);
        if exit.is_zero() {
            self.entries.remove(index);
            events.push(ToastHostEvent::Removed { id, reason });
            return;
        }
        let entry = &mut self.entries[index];
        entry.status = ToastStatus::Closing;
        entry.end_reason = Some(reason);
        entry.exit_remaining = exit;
        entry.hovered = false;
        entry.focused = false;
    }

    /// 内部：宿主清理（Push/Clear 操作按调用顺序；Clear 移除当前全部条目）。
    fn clear_all(&mut self, events: &mut Vec<ToastHostEvent<M>>) {
        let ids: Vec<ToastId> = self.entries.iter().map(|entry| entry.id).collect();
        for id in ids {
            let Some(index) = self.entry_index(id) else {
                continue;
            };
            let entry = self.entries.remove(index);
            let reason = if entry.status == ToastStatus::Closing {
                entry.end_reason.unwrap_or(ToastEndReason::HostCleared)
            } else {
                ToastEndReason::HostCleared
            };
            events.push(ToastHostEvent::Removed { id, reason });
        }
        self.visible.clear();
        self.waiting.clear();
        self.deferred.clear();
    }

    /// 内部：入队一条新 Toast（等待）；容量约束在补位后由 [`Self::enforce_waiting_capacity`] 统一执行。
    fn push_entry(&mut self, spec: ToastSpec<M>) {
        let id = ToastId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let remaining = self.timeout_for(&spec);
        self.entries.push(ToastEntry {
            id,
            seq,
            spec,
            status: ToastStatus::Waiting,
            remaining,
            announced: false,
            hovered: false,
            focused: false,
            end_reason: None,
            exit_remaining: Duration::ZERO,
        });
        self.waiting.push_back(id);
    }

    /// 内部：等待队列超过 16 条容量时丢弃最早的等待项（不显示、不播报、不触发动作，按 HostCleared 结束）。
    ///
    /// 在补位之后调用：同一 tick 内先让可显示项进入可见堆叠，剩下的等待项才受 16 条容量约束。
    fn enforce_waiting_capacity(&mut self, events: &mut Vec<ToastHostEvent<M>>) {
        while self.waiting.len() > TOAST_WAITING_CAPACITY {
            let Some(dropped) = self.waiting.pop_front() else {
                break;
            };
            if let Some(index) = self.entry_index(dropped) {
                self.entries.remove(index);
            }
            events.push(ToastHostEvent::Removed {
                id: dropped,
                reason: ToastEndReason::HostCleared,
            });
        }
    }

    /// 内部：补位。先暂缓项（仅无模态时，已播报过不重播），再等待队列里第一个当前可显示的项
    /// （无模态时全部可显示；有模态时只有无动作且无关闭按钮的信息型可显示，交互式等待项被跳过不阻塞后面的
    /// 信息型并保持相对顺序）。
    fn refill(&mut self, events: &mut Vec<ToastHostEvent<M>>) {
        loop {
            if self.visible.len() >= TOAST_MAX_VISIBLE {
                break;
            }
            if self.modal_open {
                // 模态期间：暂缓项全部是可交互 Toast，不可显示；只从等待队列补信息型。
            } else if !self.deferred.is_empty() {
                let id = self.deferred.remove(0);
                if let Some(index) = self.entry_index(id)
                    && self.entries[index].status == ToastStatus::Deferred
                {
                    let entry = &mut self.entries[index];
                    entry.status = ToastStatus::Visible;
                    entry.hovered = false;
                    entry.focused = false;
                    self.visible.push(id);
                    self.sort_visible();
                    continue;
                }
                continue;
            }
            let mut chosen: Option<usize> = None;
            for (position, id) in self.waiting.iter().enumerate() {
                let displayable = self.entry(*id).is_some_and(|entry| {
                    entry.status == ToastStatus::Waiting
                        && (!self.modal_open || !entry.spec.is_interactive())
                });
                if displayable {
                    chosen = Some(position);
                    break;
                }
            }
            let Some(position) = chosen else {
                break;
            };
            let Some(id) = self.waiting.remove(position) else {
                break;
            };
            if let Some(index) = self.entry_index(id) {
                let entry = &mut self.entries[index];
                entry.status = ToastStatus::Visible;
                entry.hovered = false;
                entry.focused = false;
                if !entry.announced {
                    entry.announced = true;
                    events.push(ToastHostEvent::Announce {
                        id,
                        tone: entry.spec.tone(),
                        live: entry.spec.tone().live(),
                        message: entry.spec.message().to_owned(),
                    });
                }
                self.visible.push(id);
                self.sort_visible();
            }
        }
    }

    /// 内部：可见堆叠按到达序号自早到晚排序（视觉自上而下、焦点顺序）。
    fn sort_visible(&mut self) {
        let entries = &self.entries;
        self.visible.sort_by_key(|id| {
            entries
                .iter()
                .find(|entry| entry.id == *id)
                .map_or(u64::MAX, |entry| entry.seq)
        });
    }
}
