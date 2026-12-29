//! state 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 焦点来源：决定聚焦是否立即可见（focus-visible）。
///
/// 指针点击带来的焦点不显示焦点环；键盘（Tab、快捷键、辅助技术）带来的焦点显示焦点环，
/// 已聚焦后发生键盘输入也会提升为可见（见 [focus-keyboard.md](../../../docs/design/liyunian-gelv/focus-keyboard.md)）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusSource {
    /// 指针点击/命中带来的焦点：`focused = true`，`focus_visible = false`。
    Pointer,
    /// 键盘或辅助技术带来的焦点：`focused = true`，`focus_visible = true`。
    Keyboard,
}

/// 进入状态机的输入事件。
///
/// 事件由焦点/指针子系统与父层组件产生：它们决定哪个控件接收事件、焦点如何遍历、命中如何裁剪，
/// 状态机只负责把一个控件收到的事件映射到状态，不反向驱动焦点或命中。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InteractionEvent {
    /// 指针进入控件命中区。
    PointerEnter,
    /// 指针离开控件命中区：同时清 hovered 与 pressed。
    PointerLeave,
    /// 指针在控件上按下：设 pressed（不隐含 hovered）。
    PointerPress,
    /// 指针在控件上松开：清 pressed；是否触发动作由 `Activate` 单独表达。
    PointerRelease,
    /// 指针交互被取消（捕获丢失、手势中断）：清 pressed，不触发动作。
    PointerCancel,
    /// 获得焦点，附带来源（指针或键盘/辅助技术）。
    FocusGained(FocusSource),
    /// 失去焦点：清 focused 与 focus_visible，不动 pressed。
    FocusLost,
    /// 已聚焦控件上发生键盘输入：把 focus_visible 提升为 `true`；未聚焦时无效果。
    KeyInput,
    /// 激活（点击松开、Enter/Space、可访问性动作）：控件可用且不忙时 `activated = true`。
    Activate,
    /// 父层设置持久选中属性（选中与 hover/pressed 可同时存在，禁用期间也保持）。
    SetSelected(bool),
    /// 父层设置禁用属性；`true` 会清掉悬停/按下/焦点，`false` 不恢复任何旧状态。
    SetDisabled(bool),
    /// 父层设置加载中属性；`true` 只清 pressed，焦点与悬停保持；`false` 不恢复旧状态。
    SetLoading(bool),
    /// 父层设置校验失败属性（视觉由组件用危险色/文字/图标表达，状态机不额外拦事件）。
    SetInvalid(bool),
    /// 窗口失焦：清 hovered / pressed / focus_visible，保留逻辑焦点 focused。
    WindowBlur,
    /// 控件卸载：清空全部标志并拒绝之后的一切事件。
    Unmount,
}

/// 事件被拒绝的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventBlocked {
    /// 控件已卸载：任何事件都不再被接受。
    Unmounted,
    /// 控件已禁用：不接收悬停、按下、聚焦与激活。
    Disabled,
    /// 控件正在加载：不接收新的按下与激活，但焦点/悬停事件照常。
    Loading,
}

/// 一次 `InteractionState::apply` 的结果。
///
/// 字段都是纯值：调用方据此决定是否派发动作（`activated`）、是否记录/忽略（`accepted`）与刷新绘制
/// （`changed` 为真时权重目标可能变化）。它不携带颜色、几何或回调。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EventOutcome {
    /// 事件是否被控件接受。`false` 表示被卸载/禁用/加载中拒绝（见 `blocked`），状态未变。
    pub(crate) accepted: bool,
    /// 这次事件是否改变了任一状态标志。
    pub(crate) changed: bool,
    /// `Activate` 是否通过检查、应派发动作；其它事件恒为 `false`。
    pub(crate) activated: bool,
    /// 被拒绝时的原因；被接受时为 `None`。
    pub(crate) blocked: Option<EventBlocked>,
}

impl EventOutcome {
    /// 构造一个被拒绝的结果：未接受、未变更、未激活，并带原因。
    pub(super) const fn rejected(blocked: EventBlocked) -> Self {
        Self {
            accepted: false,
            changed: false,
            activated: false,
            blocked: Some(blocked),
        }
    }
}

/// 一个控件的交互状态。
///
/// 纯值、无时间、无颜色：构造后处于已挂载的静止态（全部标志为 `false`）。所有变化都经 `apply`，
/// 语义立即成立；视觉权重与过渡由 `StateLayer` 从状态导出。
///
/// 九个布尔标志是设计列出的独立状态（color-surfaces §5），不是可以合并的位标志集合：每个都能单独成立、
/// 分别对应不同的权重与合成规则，所以这里保留具名字段而不是位集。
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InteractionState {
    // 指针悬停在命中区内。
    pub(super) hovered: bool,
    // 正在按下（与 hovered 独立）。
    pub(super) pressed: bool,
    // 逻辑焦点（窗口失焦后仍保留，直到 FocusLost / 禁用 / 卸载）。
    pub(super) focused: bool,
    // 焦点可见（键盘/辅助技术来源，或聚焦后的键盘输入）。
    pub(super) focus_visible: bool,
    // 父层属性：持久选中。
    pub(super) selected: bool,
    // 父层属性：禁用。
    pub(super) disabled: bool,
    // 父层属性：加载中。
    pub(super) loading: bool,
    // 父层属性：校验失败。
    pub(super) invalid: bool,
    // 是否仍挂载；卸载后不可恢复。
    pub(super) mounted: bool,
}

impl InteractionState {
    /// 新建一个已挂载、全部标志为 `false` 的状态。
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            hovered: false,
            pressed: false,
            focused: false,
            focus_visible: false,
            selected: false,
            disabled: false,
            loading: false,
            invalid: false,
            mounted: true,
        }
    }

    /// 指针当前是否悬停在命中区内。
    #[must_use]
    pub(crate) const fn hovered(&self) -> bool {
        self.hovered
    }

    /// 当前是否处于按下状态（与 hovered 独立）。
    #[must_use]
    pub(crate) const fn pressed(&self) -> bool {
        self.pressed
    }

    /// 父层设置的持久选中属性。
    #[must_use]
    pub(crate) const fn selected(&self) -> bool {
        self.selected
    }

    /// 焦点是否可见（键盘/辅助技术来源或聚焦后的键盘输入）。
    #[must_use]
    pub(crate) const fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    /// 是否持有逻辑焦点（与 `focus_visible` 独立；窗口失焦保留它）。
    #[must_use]
    pub(crate) const fn focused(&self) -> bool {
        self.focused
    }

    /// 父层设置的禁用属性。
    #[must_use]
    pub(crate) const fn disabled(&self) -> bool {
        self.disabled
    }

    /// 父层设置的加载中属性。
    #[must_use]
    pub(crate) const fn loading(&self) -> bool {
        self.loading
    }

    /// 父层设置的校验失败属性。
    #[must_use]
    pub(crate) const fn invalid(&self) -> bool {
        self.invalid
    }

    /// 是否仍挂载（`Unmount` 之后为 `false`，之后所有事件都会被拒绝）。
    #[must_use]
    pub(crate) const fn is_mounted(&self) -> bool {
        self.mounted
    }

    /// 应用一个事件并返回结果；拒绝的事件不改状态，`changed` 只在标志确实变化时为真。
    ///
    /// 语义规则见模块文档；所有属性设置（`SetSelected` / `SetDisabled` / `SetLoading` / `SetInvalid`）
    /// 在已挂载时总是被接受，重复设置同一值不产生变化。
    // 状态转移表保持一个完整 match，便于逐条对照设计条款；拆成多个辅助函数反而会打散规则。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn apply(&mut self, event: InteractionEvent) -> EventOutcome {
        if !self.mounted {
            return EventOutcome::rejected(EventBlocked::Unmounted);
        }
        let before = *self;
        let mut activated = false;
        match event {
            InteractionEvent::PointerEnter => {
                if self.disabled {
                    return EventOutcome::rejected(EventBlocked::Disabled);
                }
                // loading 仍允许悬停：忙碌反馈由组件自己的进度/静态忙碌表达负责。
                self.hovered = true;
            }
            InteractionEvent::PointerLeave => {
                self.hovered = false;
                self.pressed = false;
            }
            InteractionEvent::PointerPress => {
                if self.disabled {
                    return EventOutcome::rejected(EventBlocked::Disabled);
                }
                if self.loading {
                    return EventOutcome::rejected(EventBlocked::Loading);
                }
                // 按下不隐含悬停：pressed 是独立标志，合成时才按 pressed 覆盖 hover。
                self.pressed = true;
            }
            // 松开与取消都只清 pressed，不触发动作；激活由 Activate 单独表达。
            InteractionEvent::PointerRelease | InteractionEvent::PointerCancel => {
                self.pressed = false;
            }
            InteractionEvent::FocusGained(source) => {
                if self.disabled {
                    return EventOutcome::rejected(EventBlocked::Disabled);
                }
                // loading 不清焦点，也可以获得焦点；忙态不该把键盘用户赶走。
                self.focused = true;
                self.focus_visible = source == FocusSource::Keyboard;
            }
            InteractionEvent::FocusLost => {
                self.focused = false;
                self.focus_visible = false;
            }
            InteractionEvent::KeyInput => {
                if self.focused {
                    self.focus_visible = true;
                }
            }
            InteractionEvent::Activate => {
                if self.disabled {
                    return EventOutcome::rejected(EventBlocked::Disabled);
                }
                if self.loading {
                    return EventOutcome::rejected(EventBlocked::Loading);
                }
                activated = true;
            }
            InteractionEvent::SetSelected(value) => {
                self.selected = value;
            }
            InteractionEvent::SetDisabled(value) => {
                if value {
                    // 禁用：不接收命中与激活，清掉全部短暂表现状态；持久属性保持不变。
                    self.disabled = true;
                    self.hovered = false;
                    self.pressed = false;
                    self.focused = false;
                    self.focus_visible = false;
                } else {
                    // 解除禁用不恢复任何旧状态：下一次进入/聚焦/按下重新开始。
                    self.disabled = false;
                }
            }
            InteractionEvent::SetLoading(value) => {
                if value {
                    // 加载中：只清 pressed（正在按下的动作被忙态接管），焦点、焦点环与悬停保持。
                    self.loading = true;
                    self.pressed = false;
                } else {
                    self.loading = false;
                }
            }
            InteractionEvent::SetInvalid(value) => {
                self.invalid = value;
            }
            InteractionEvent::WindowBlur => {
                // 窗口失焦：清掉指针与可见焦点；逻辑焦点保留，回到窗口后键盘输入可恢复焦点环。
                self.hovered = false;
                self.pressed = false;
                self.focus_visible = false;
            }
            InteractionEvent::Unmount => {
                // 卸载：清空全部标志（含父层属性），之后不再接受任何事件。
                self.mounted = false;
                self.hovered = false;
                self.pressed = false;
                self.focused = false;
                self.focus_visible = false;
                self.selected = false;
                self.disabled = false;
                self.loading = false;
                self.invalid = false;
            }
        }
        let changed = *self != before;
        EventOutcome {
            accepted: true,
            changed,
            activated,
            blocked: None,
        }
    }
}

impl Default for InteractionState {
    fn default() -> Self {
        Self::new()
    }
}

/// 五个状态权重（`0.0..=1.0`）：状态层着色与过渡运行器之间的纯数值契约。
///
/// 权重来自 `TransitionRuntime<f64>` 的五个 track（或 `from_state` 的 0/1 目标）；
/// `hover` 是悬停层权重，按下时在 `paint_state` 里再乘 `1 - pressed` 以体现 pressed 覆盖 hover，
/// 因此这里的 `hover` 本身不因 pressed 清零。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct StateWeights {
    /// 悬停层权重（`color.state.hover` 或语义组 hover 角色）。
    pub(crate) hover: f64,
    /// 按下层权重（`color.state.pressed` 或语义组 pressed 角色）。
    pub(crate) pressed: f64,
    /// 持久选中层权重（`color.state.selected`）。
    pub(crate) selected: f64,
    /// 禁用层权重（中性表面为 `color.state.disabled`，强调/危险表面为 `color.bg.disabled`）；同时驱动前景向 `color.text.disabled` 交叉淡出。
    pub(crate) disabled: f64,
    /// 焦点环权重（`color.focus.ring` 的 alpha 乘数）；焦点环独立于背景层。
    pub(crate) focus_visible: f64,
}

impl StateWeights {
    /// 从状态取目标权重：每个已成立的状态是 `1.0`，否则 `0.0`；未挂载时全部为 `0.0`。
    #[must_use]
    pub(crate) fn from_state(state: &InteractionState) -> Self {
        if !state.is_mounted() {
            return Self::default();
        }
        Self {
            hover: unit(state.hovered()),
            pressed: unit(state.pressed()),
            selected: unit(state.selected()),
            disabled: unit(state.disabled()),
            focus_visible: unit(state.focus_visible()),
        }
    }

    /// 把五个权重夹到 `0.0..=1.0`；非有限值按 `0.0` 处理，越界值夹到端点。
    #[must_use]
    pub(super) fn clamped(self) -> Self {
        Self {
            hover: clamp_unit(self.hover),
            pressed: clamp_unit(self.pressed),
            selected: clamp_unit(self.selected),
            disabled: clamp_unit(self.disabled),
            focus_visible: clamp_unit(self.focus_visible),
        }
    }
}

/// 状态层作用的表面类型：决定覆盖色来自共享 `color.state.*` 还是语义组自身的 hover/pressed 角色。
///
/// 取舍依据 color-surfaces §5.1：中性表面可用共享状态层；强调色/危险色等需要更高对比度的表面
/// 在 token 文件里定义了语义组的 hover/pressed 角色，用它们各自的实色角色而不是通用半透明覆盖。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StateSurface {
    /// 中性表面：以给定中性底色 token（如 `BG_SURFACE`、`BG_RAISED`）为底，叠共享状态层；
    /// disabled 也用共享的 `color.state.disabled` 层（与 `tests/color_blending.rs` 的 `surface + state.disabled` 探针一致）。
    Neutral(Token<Color>),
    /// 强调色表面：底色 `ACCENT_DEFAULT`；hover/pressed 用 `ACCENT_HOVER` / `ACCENT_PRESSED` 实色角色，
    /// 禁用时按权重交叉淡出到 `BG_DISABLED`；selected 仍用共享 `STATE_SELECTED` 层。
    Accent,
    /// 危险色表面：底色 `DANGER_DEFAULT`；hover/pressed 用 `DANGER_HOVER` / `DANGER_PRESSED` 实色角色，
    /// 禁用时按权重交叉淡出到 `BG_DISABLED`；selected 仍用共享 `STATE_SELECTED` 层。
    Danger,
}

/// 状态层合成出的可绘制颜色：只有颜色，没有几何、字体或布局信息。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StatePaint {
    /// 背景填充色（按 selected → hover → pressed → disabled 从下到上合成；可能带 alpha，
    /// 最终 flatten 到实际底色由绘制层按 sRGB 编码值 source-over 完成）。
    pub(crate) background: Srgb,
    /// 前景（文字/图标）颜色；disabled 时按权重从正常前景交叉淡出到 `color.text.disabled`，
    /// 不做整控件乘 opacity（文字与图标不会因此被虚化）。
    pub(crate) foreground: Srgb,
    /// 焦点环颜色；`focus_visible` 权重为 0 时是 `None`。与 hover/pressed 填充相互独立，
    /// 不并进背景层。焦点环的几何、偏移环（`color.focus.ringoffset`）与裁剪由焦点/绘制子系统负责。
    pub(crate) focus_ring: Option<Srgb>,
}

/// 把状态权重与表面类型合成为可绘制颜色。
///
/// 规则（color-surfaces §5.1、§5.2）：
/// - 层顺序从下到上：selected → hover → pressed → disabled；中性表面的层色是 `color.state.*`，
///   强调/危险表面的 hover/pressed 是语义组实色角色；disabled 在中性表面用 `color.state.disabled`，
///   在强调/危险表面用 `color.bg.disabled`。
/// - pressed 覆盖 hover：悬停层的有效权重是 `hover × (1 - pressed)`，按下时不再叠加完整悬停层；
///   松开后 pressed 权重降回 0，悬停层随之恢复。
/// - disabled 权重为 1 时，中性表面落入 `color.state.disabled` 叠在（可能已选中的）底色上的结果，
///   强调/危险表面落入 `color.bg.disabled`，前景落入 `color.text.disabled`；不修改任何布局或字体。
/// - 焦点环只由 `focus_visible` 权重决定，单独输出，不被 hover/pressed 背景覆盖。
/// - `invalid` 与 `loading` 没有共享状态层 token：校验失败由组件用危险语义色/图标/文字表达，
///   加载中由确定的进度指示或静态忙碌表达；它们不进入本函数的颜色合成。
/// - 权重先夹到 `0.0..=1.0`；层色按 `alpha × 权重` 缩放后做 sRGB 编码值 source-over。
#[must_use]
pub(crate) fn paint_state(
    weights: StateWeights,
    surface: StateSurface,
    foreground: Token<Color>,
    snapshot: &ThemeSnapshot,
) -> StatePaint {
    let weights = weights.clamped();
    // pressed 覆盖 hover：按下时悬停层随 pressed 权重淡出，松开后再淡入。
    let hover = weights.hover * (1.0 - weights.pressed);
    let (base_token, hover_token, pressed_token, disabled_token) = match surface {
        StateSurface::Neutral(base) => (base, None, None, tokens::STATE_DISABLED),
        StateSurface::Accent => (
            tokens::ACCENT_DEFAULT,
            Some(tokens::ACCENT_HOVER),
            Some(tokens::ACCENT_PRESSED),
            tokens::BG_DISABLED,
        ),
        StateSurface::Danger => (
            tokens::DANGER_DEFAULT,
            Some(tokens::DANGER_HOVER),
            Some(tokens::DANGER_PRESSED),
            tokens::BG_DISABLED,
        ),
    };
    let base = resolve(snapshot, base_token);
    // 只放入权重大于 0 的层：权重为 0 时不执行多余的 source-over，静止态与底色精确相等。
    let selected_layer = (weights.selected > 0.0)
        .then(|| weighted(snapshot, tokens::STATE_SELECTED, weights.selected));
    let hover_layer = (hover > 0.0)
        .then(|| weighted(snapshot, hover_token.unwrap_or(tokens::STATE_HOVER), hover));
    let pressed_layer = (weights.pressed > 0.0).then(|| {
        weighted(
            snapshot,
            pressed_token.unwrap_or(tokens::STATE_PRESSED),
            weights.pressed,
        )
    });
    let disabled_layer =
        (weights.disabled > 0.0).then(|| weighted(snapshot, disabled_token, weights.disabled));
    let background = Srgb::over_layers(
        base,
        [selected_layer, hover_layer, pressed_layer, disabled_layer]
            .into_iter()
            .flatten(),
    );
    // 前景：正常前景之上按 disabled 权重叠 color.text.disabled（1.0 时精确落在该角色上）。
    let foreground_color = weighted(snapshot, tokens::TEXT_DISABLED, weights.disabled)
        .over(resolve(snapshot, foreground));
    let focus_ring = (weights.focus_visible > 0.0)
        .then(|| weighted(snapshot, tokens::FOCUS_RING, weights.focus_visible));
    StatePaint {
        background,
        foreground: foreground_color,
        focus_ring,
    }
}

/// 带过渡的交互状态层：一个控件一个实例，持有状态机、五个权重 track 与注入时钟。
///
/// `apply(event)` 先让状态机立即成立，再把五个权重目标交给 `TransitionRuntime<f64>`：
/// hover / pressed / selected / disabled 用 `StandardTransition` 的 fast + standard，
/// focus-visible 用 `FocusRing`（instant，立即显示/消失）。过渡在途时再次变化会从当前权重
/// `retarget` 到新目标，不跳回起点；减少动态效果开启时运行时立即到达目标（无需 tick）。
///
/// 运行器没有全局状态：时钟由调用方注入（生产 `SystemClock`，测试 `ManualClock`），同一进程可以有多个
/// 互不影响的 `StateLayer`。完成事件在内部拉取并丢弃（状态语义已经成立，权重只朝目标收敛，
/// 消费者不需要逐段回调），避免事件队列无限增长。消费方每帧 `tick(now)`，用 `is_idle()` /
/// `next_deadline()` 决定是否继续请求帧；`weights()` 给出最近一次推进后的权重供 `paint` 使用。
pub(crate) struct StateLayer {
    // 纯状态机：语义真值。
    pub(super) state: InteractionState,
    // 与运行器共享的注入时钟；用于在同步目标前把权重推进到当前时间，判断是否已等于目标。
    pub(super) clock: Arc<dyn Clock + Send + Sync>,
    // 五个权重 track 的过渡运行器（f64 权重）。
    pub(super) runtime: TransitionRuntime<f64>,
    // 上一次同步时各 track 的目标权重；用于跳过目标未变的 track。
    pub(super) targets: StateWeights,
}

impl StateLayer {
    /// 用已预热主题、注入时钟与减少动态效果开关创建一个静止的状态层。
    ///
    /// 主题只用于解析 `StandardTransition` 的时长与缓动 token（通过运行器）；运行器创建后不随主题切换变化，
    /// 主题切换时按宿主约定重建状态层/运行器。
    #[must_use]
    pub(crate) fn new(
        theme: &Theme,
        clock: Arc<dyn Clock + Send + Sync>,
        reduced_motion: ReducedMotion,
    ) -> Self {
        let runtime = TransitionRuntime::new(theme, clock.clone(), reduced_motion);
        Self {
            state: InteractionState::new(),
            clock,
            runtime,
            targets: StateWeights::default(),
        }
    }

    /// 当前状态（只读）：语义以它为准。
    #[must_use]
    pub(crate) const fn state(&self) -> &InteractionState {
        &self.state
    }

    /// 应用一个事件：状态语义立即更新，并把权重目标同步到运行器；返回事件结果。
    ///
    /// 被拒绝的事件（禁用/加载中/已卸载）不改状态也不启动过渡。无论结果如何都会清掉运行器里
    /// 已入队的完成事件。
    pub(crate) fn apply(&mut self, event: InteractionEvent) -> EventOutcome {
        let outcome = self.state.apply(event);
        if outcome.changed {
            self.sync_transitions();
        }
        // 状态层不消费完成事件；拉取后丢弃，防止待取事件累积。
        let _ = self.runtime.poll_completed();
        outcome
    }

    /// 以 `now` 推进全部权重过渡；静止后不需要继续调用。
    pub(crate) fn tick(&mut self, now: Duration) {
        self.runtime.tick(now);
        let _ = self.runtime.poll_completed();
    }

    /// 最近一次推进后的五个权重（夹到 `0.0..=1.0`）；没有条目的 track 记 `0.0`。
    ///
    /// 本方法不读时钟、不推进过渡：先 `tick(now)`（或 `apply`）再读取，得到的是一帧内一致的绘制权重。
    #[must_use]
    pub(crate) fn weights(&self) -> StateWeights {
        let weight = |track: Track| self.runtime.value(track).copied().map_or(0.0, clamp_unit);
        StateWeights {
            hover: weight(HOVER_TRACK),
            pressed: weight(PRESSED_TRACK),
            selected: weight(SELECTED_TRACK),
            disabled: weight(DISABLED_TRACK),
            focus_visible: weight(FOCUS_VISIBLE_TRACK),
        }
    }

    /// 用当前权重合成可绘制颜色（等价于 `paint_state(self.weights(), ..)`）。
    ///
    /// 只做颜色合成：不产生任何几何、字体或布局变化；颜色最终如何落到屏幕由 `paint` 消费者决定。
    #[must_use]
    pub(crate) fn paint(
        &self,
        surface: StateSurface,
        foreground: Token<Color>,
        snapshot: &ThemeSnapshot,
    ) -> StatePaint {
        paint_state(self.weights(), surface, foreground, snapshot)
    }

    /// 是否没有任何运行中的权重过渡；为真时宿主无需继续请求帧或 `tick`。
    #[must_use]
    pub(crate) fn is_idle(&self) -> bool {
        self.runtime.is_idle()
    }

    /// 运行中权重过渡最早结束的绝对时钟时间；静止时为 `None`。
    #[must_use]
    pub(crate) fn next_deadline(&self) -> Option<Duration> {
        self.runtime.next_deadline()
    }

    /// 切换减少动态效果开关：切到 `Reduced` 时运行中的权重立即落到各自目标（运行时既有语义），
    /// 切回 `Full` 只影响之后的状态变化。
    pub(crate) fn set_reduced_motion(&mut self, reduced_motion: ReducedMotion) {
        self.runtime.set_reduced_motion(reduced_motion);
        let _ = self.runtime.poll_completed();
    }

    /// 把当前状态的目标权重同步到运行器：只为目标确实变化的 track 建立/重定向过渡。
    pub(super) fn sync_transitions(&mut self) {
        if !self.state.is_mounted() {
            // 卸载：直接移除全部 track，权重立即归零，不残留任何待完成过渡。
            for track in [
                HOVER_TRACK,
                PRESSED_TRACK,
                SELECTED_TRACK,
                DISABLED_TRACK,
                FOCUS_VISIBLE_TRACK,
            ] {
                let _ = self.runtime.remove(track);
            }
            self.targets = StateWeights::default();
            return;
        }
        // 先把在途过渡推进到当前时钟，权重与目标比较才有意义。
        self.runtime.tick(self.clock.now());
        let next = StateWeights::from_state(&self.state);
        self.sync_track(
            HOVER_TRACK,
            StandardTransition::Hover,
            next.hover,
            self.targets.hover,
        );
        self.sync_track(
            PRESSED_TRACK,
            StandardTransition::Pressed,
            next.pressed,
            self.targets.pressed,
        );
        self.sync_track(
            SELECTED_TRACK,
            StandardTransition::Selected,
            next.selected,
            self.targets.selected,
        );
        self.sync_track(
            DISABLED_TRACK,
            StandardTransition::Disabled,
            next.disabled,
            self.targets.disabled,
        );
        self.sync_track(
            FOCUS_VISIBLE_TRACK,
            StandardTransition::FocusRing,
            next.focus_visible,
            self.targets.focus_visible,
        );
        self.targets = next;
    }

    /// 同步单个权重 track：目标没变就什么都不做；已有条目从当前值续接，没有条目则从 `0.0` 开始。
    ///
    /// 当前值已经等于目标（例如 fast 过渡刚开始就切回原状态）时直接取消为静止，避免制造一段
    /// 视觉上零变化的“活动过渡”而让宿主多请求几帧。
    pub(super) fn sync_track(
        &mut self,
        track: Track,
        transition: StandardTransition,
        target: f64,
        previous_target: f64,
    ) {
        if (target - previous_target).abs() <= WEIGHT_EPSILON {
            return;
        }
        let timing = transition.timing();
        match self.runtime.value(track).copied() {
            Some(current) if (current - target).abs() <= WEIGHT_EPSILON => {
                let _ = self.runtime.cancel(track);
            }
            Some(_) => {
                let _ = self.runtime.retarget(track, target, timing);
            }
            None => {
                self.runtime.track(track, 0.0, target, timing);
            }
        }
    }
}

impl fmt::Debug for StateLayer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StateLayer")
            .field("state", &self.state)
            .field("targets", &self.targets)
            .field("runtime", &self.runtime)
            .finish_non_exhaustive()
    }
}
