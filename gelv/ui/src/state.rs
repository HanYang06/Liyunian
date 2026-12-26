//! 交互状态模型与状态层着色（crate 私有）。
//!
//! 本模块把「状态语义」与「视觉过渡」分开，遵循
//! [color-surfaces.md](../../../docs/design/liyunian-gelv/color-surfaces.md) §5、§5.2 与
//! [motion.md](../../../docs/design/liyunian-gelv/motion.md)：
//!
//! - `InteractionState` 是纯状态机：输入事件（悬停进入/离开、按下/松开、焦点/失焦、属性变化、窗口失焦、
//!   卸载）→ 新状态与 `EventOutcome`。状态语义在事件被接受的那一刻立即成立，动画只影响绘制值。
//! - `StateLayer` 在状态机之上持有 `TransitionRuntime<f64>`，把 hover / pressed / selected / disabled /
//!   focus-visible 五个状态权重按 `StandardTransition::{Hover, Pressed, Selected, Disabled, FocusRing}`
//!   过渡；减少动态效果沿用运行时已定的立即切换。
//! - `paint_state` 把权重与表面类型合成为可绘制的 `StatePaint`（背景、前景、焦点环颜色）：
//!   中性表面用共享的 `color.state.*` 层做 source-over，强调/危险表面用各自语义组的 hover/pressed 实色角色；
//!   disabled 用 `color.state.disabled` / `color.bg.disabled` 与 `color.text.disabled`，不对整个控件乘 opacity；
//!   焦点环独立输出，不并入 hover。
//!
//! 模块保持 crate 私有：页面不直接持有状态机或裸颜色，`Box` / 组件 / 焦点与指针子系统在 crate 内消费这里的
//! 结果。本模块本身不做命中测试、焦点遍历、GPUI 绘制或像素取整（由 `adapter` / `contract` 与后续消费者负责），
//! 输出里没有任何长度、字体或布局信息——状态层不改变布局、字体形状与选中内容的位置。
//!
//! # 状态规则摘要
//!
//! - `pressed` 是独立标志，不等于 hover；指针离开、取消与松开都清 pressed。
//! - `disabled` 不接收命中与激活：进入 disabled 时清 hovered / pressed / focused / focus_visible，
//!   被拒绝的事件带 `EventBlocked::Disabled`；selected / loading / invalid 保持不变。
//! - `loading` 阻止按下与激活（`EventBlocked::Loading`），但不清焦点、不清 hover；进入时只清 pressed。
//! - `focus_visible` 区分来源：指针焦点为 `false`，键盘/辅助技术焦点为 `true`；已聚焦时的键盘输入把它提升为 `true`。
//! - `selected` 与 `invalid` 是父层属性（`SetSelected` / `SetInvalid`），与短暂表现状态独立。
//! - 窗口失焦清 hovered / pressed / focus_visible，但保留逻辑焦点 `focused`。
//! - 卸载清空全部标志并拒绝之后的所有事件（`EventBlocked::Unmounted`）。

// 状态层还没有生产调用点：焦点/指针接线与 Box/组件消费在后续任务接入；在那之前由模块统一放行 dead_code，
// 避免每个公开给 crate 内消费者的类型与辅助上散落 allow（与 color.rs 同一约定）。
#![allow(dead_code)]

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use gelv_token::{Color, ThemeSnapshot, Token};

use crate::color::{Srgb, resolve};
use crate::motion::{ReducedMotion, StandardTransition, Track, TransitionRuntime};
use crate::theme::Theme;
use crate::time::Clock;
use crate::tokens;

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
    const fn rejected(blocked: EventBlocked) -> Self {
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
    hovered: bool,
    // 正在按下（与 hovered 独立）。
    pressed: bool,
    // 逻辑焦点（窗口失焦后仍保留，直到 FocusLost / 禁用 / 卸载）。
    focused: bool,
    // 焦点可见（键盘/辅助技术来源，或聚焦后的键盘输入）。
    focus_visible: bool,
    // 父层属性：持久选中。
    selected: bool,
    // 父层属性：禁用。
    disabled: bool,
    // 父层属性：加载中。
    loading: bool,
    // 父层属性：校验失败。
    invalid: bool,
    // 是否仍挂载；卸载后不可恢复。
    mounted: bool,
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
    fn clamped(self) -> Self {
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

/// 把语义角色解析为 `Srgb` 并按权重缩放 alpha（权重已夹到 `0.0..=1.0`）。
fn weighted(snapshot: &ThemeSnapshot, token: Token<Color>, weight: f64) -> Srgb {
    let color = resolve(snapshot, token);
    let alpha = (color.alpha() * weight).clamp(0.0, 1.0);
    Srgb::from_components(color.red(), color.green(), color.blue(), alpha)
        .expect("按权重缩放后的 alpha 仍在 0.0..=1.0 内")
}

/// 布尔状态到 0/1 权重。
fn unit(flag: bool) -> f64 {
    if flag { 1.0 } else { 0.0 }
}

/// 把权重夹到 `0.0..=1.0`；非有限值（NaN、无穷）按 `0.0` 处理。
fn clamp_unit(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// hover track 名（诊断与测试可读）。
const HOVER_TRACK: Track = Track::new("state.hover");
/// pressed track 名。
const PRESSED_TRACK: Track = Track::new("state.pressed");
/// selected track 名。
const SELECTED_TRACK: Track = Track::new("state.selected");
/// disabled track 名。
const DISABLED_TRACK: Track = Track::new("state.disabled");
/// focus-visible track 名。
const FOCUS_VISIBLE_TRACK: Track = Track::new("state.focus-visible");

/// 权重比较的容差：目标权重只有 0/1，浮点误差只可能来自插值读数。
const WEIGHT_EPSILON: f64 = 1e-9;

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
    state: InteractionState,
    // 与运行器共享的注入时钟；用于在同步目标前把权重推进到当前时间，判断是否已等于目标。
    clock: Arc<dyn Clock + Send + Sync>,
    // 五个权重 track 的过渡运行器（f64 权重）。
    runtime: TransitionRuntime<f64>,
    // 上一次同步时各 track 的目标权重；用于跳过目标未变的 track。
    targets: StateWeights,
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
    fn sync_transitions(&mut self) {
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
    fn sync_track(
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

#[cfg(test)]
mod tests {
    #![allow(clippy::too_many_lines, clippy::float_cmp)]

    use std::path::Path;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::motion::{DurationRole, EasingRole, TransitionStatus, TransitionTokens};
    use crate::time::ManualClock;

    /// 四个 profile 的固定顺序（与主题清单一致）。
    const PROFILES: [ThemeProfile; 4] = ThemeProfile::ALL;

    /// 用仓库真实主题准备指定 profile（与 color.rs 单元测试同一路径，不依赖 test-support 特性）。
    fn repository_theme(profile: ThemeProfile) -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备")
    }

    /// 是否为高对比 profile（普通文本 7:1、大字/图形 4.5:1 的阈值来源）。
    fn is_high(profile: ThemeProfile) -> bool {
        matches!(profile, ThemeProfile::LightHigh | ThemeProfile::DarkHigh)
    }

    /// 浮点近似断言（权重采样与颜色合成容差）。
    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "期望 {expected}，实际 {actual}"
        );
    }

    /// 逐分量比较 `Srgb`（颜色值保留 f64，比较用容差）。
    fn assert_color(actual: Srgb, expected: Srgb) {
        close(actual.red(), expected.red());
        close(actual.green(), expected.green());
        close(actual.blue(), expected.blue());
        close(actual.alpha(), expected.alpha());
    }

    /// 测试侧独立地把 token 颜色按权重缩放 alpha（计算期望，不复用被测的 `weighted`）。
    fn scaled(snapshot: &ThemeSnapshot, token: Token<Color>, weight: f64) -> Srgb {
        let color = resolve(snapshot, token);
        Srgb::from_components(
            color.red(),
            color.green(),
            color.blue(),
            color.alpha() * weight,
        )
        .expect("测试权重在 0..=1 内")
    }

    /// 被拒绝的结果：未接受、未变更、未激活并带原因。
    fn rejected(blocked: EventBlocked) -> EventOutcome {
        EventOutcome {
            accepted: false,
            changed: false,
            activated: false,
            blocked: Some(blocked),
        }
    }

    /// 被接受且改变了状态的结果。
    fn accepted_changed() -> EventOutcome {
        EventOutcome {
            accepted: true,
            changed: true,
            activated: false,
            blocked: None,
        }
    }

    /// 被接受但未改变状态的结果。
    fn accepted_unchanged() -> EventOutcome {
        EventOutcome {
            accepted: true,
            changed: false,
            activated: false,
            blocked: None,
        }
    }

    /// 用注入的 `ManualClock` 创建状态层，返回时钟句柄供测试推进。
    fn layer(theme: &Theme, reduced_motion: ReducedMotion) -> (StateLayer, Arc<ManualClock>) {
        let clock = Arc::new(ManualClock::new());
        let layer = StateLayer::new(theme, clock.clone(), reduced_motion);
        (layer, clock)
    }

    /// 把状态层推进到时钟的当前时间。
    fn tick_to_clock(layer: &mut StateLayer, clock: &ManualClock) {
        layer.tick(clock.now());
    }

    #[test]
    fn fresh_state_is_mounted_and_resting() {
        let state = InteractionState::new();
        assert!(state.is_mounted());
        assert!(!state.hovered());
        assert!(!state.pressed());
        assert!(!state.focused());
        assert!(!state.focus_visible());
        assert!(!state.selected());
        assert!(!state.disabled());
        assert!(!state.loading());
        assert!(!state.invalid());
        assert_eq!(state, InteractionState::default());
    }

    #[test]
    fn hover_enter_and_leave_update_hover_and_report_change() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert!(state.hovered());
        assert!(!state.pressed());
        // 重复进入不报告变化（状态层也不会重启过渡）。
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::PointerLeave),
            accepted_changed()
        );
        assert!(!state.hovered());
        // 离开未悬停的控件仍被接受但不改变状态。
        assert_eq!(
            state.apply(InteractionEvent::PointerLeave),
            accepted_unchanged()
        );
    }

    #[test]
    fn pressed_is_independent_of_hover() {
        let mut state = InteractionState::new();
        let press = state.apply(InteractionEvent::PointerPress);
        assert_eq!(press, accepted_changed());
        assert!(state.pressed());
        assert!(!state.hovered(), "按下不隐含悬停");
        let release = state.apply(InteractionEvent::PointerRelease);
        assert_eq!(release, accepted_changed());
        assert!(
            !release.activated,
            "松开不自动激活，激活由 Activate 单独表达"
        );
        assert!(!state.pressed());
        // hover 与 pressed 可同时成立。
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        assert!(state.hovered() && state.pressed());
    }

    #[test]
    fn pointer_leave_and_cancel_clear_pressed_without_activating() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        let leave = state.apply(InteractionEvent::PointerLeave);
        assert_eq!(leave, accepted_changed());
        assert!(!leave.activated);
        assert!(!state.hovered() && !state.pressed());

        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        let cancel = state.apply(InteractionEvent::PointerCancel);
        assert_eq!(cancel, accepted_changed());
        assert!(!cancel.activated);
        assert!(state.hovered(), "取消只清按下，不清悬停");
        assert!(!state.pressed());
        assert_eq!(
            state.apply(InteractionEvent::PointerCancel),
            accepted_unchanged()
        );
    }

    #[test]
    fn disabled_clears_transient_state_and_blocks_interaction() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        state.apply(InteractionEvent::KeyInput);
        assert!(state.hovered() && state.pressed() && state.focused() && state.focus_visible());

        assert_eq!(
            state.apply(InteractionEvent::SetDisabled(true)),
            accepted_changed()
        );
        assert!(state.disabled());
        assert!(!state.hovered());
        assert!(!state.pressed());
        assert!(!state.focused());
        assert!(!state.focus_visible());

        for (event, blocked) in [
            (InteractionEvent::PointerEnter, EventBlocked::Disabled),
            (InteractionEvent::PointerPress, EventBlocked::Disabled),
            (
                InteractionEvent::FocusGained(FocusSource::Keyboard),
                EventBlocked::Disabled,
            ),
            (
                InteractionEvent::FocusGained(FocusSource::Pointer),
                EventBlocked::Disabled,
            ),
            (InteractionEvent::Activate, EventBlocked::Disabled),
        ] {
            let outcome = state.apply(event);
            assert_eq!(outcome, rejected(blocked), "事件 {event:?} 应被禁用拒绝");
            assert!(state.disabled());
            assert!(
                !state.hovered() && !state.pressed() && !state.focused() && !state.focus_visible()
            );
        }
        // 清理类事件仍被接受（无效果）。
        assert_eq!(
            state.apply(InteractionEvent::PointerRelease),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::WindowBlur),
            accepted_unchanged()
        );
        // 解除禁用不恢复任何旧状态。
        assert_eq!(
            state.apply(InteractionEvent::SetDisabled(false)),
            accepted_changed()
        );
        assert!(!state.disabled());
        assert!(!state.hovered() && !state.pressed() && !state.focused() && !state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert!(state.hovered());
        assert!(state.apply(InteractionEvent::Activate).activated);
    }

    #[test]
    fn selected_is_a_parent_attribute_that_persists_through_other_states() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(true)),
            accepted_changed()
        );
        assert!(state.selected());
        // 与 hover/pressed 同时存在。
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        assert!(state.selected() && state.hovered() && state.pressed());
        state.apply(InteractionEvent::SetDisabled(true));
        assert!(state.selected(), "禁用期间选中保持");
        state.apply(InteractionEvent::SetDisabled(false));
        state.apply(InteractionEvent::SetLoading(true));
        assert!(state.selected());
        state.apply(InteractionEvent::SetInvalid(true));
        assert!(state.selected());
        state.apply(InteractionEvent::WindowBlur);
        assert!(state.selected());
        // 重复设置不报告变化。
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(true)),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(false)),
            accepted_changed()
        );
        assert!(!state.selected());
    }

    #[test]
    fn loading_blocks_press_and_activation_but_keeps_focus_and_hover() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(
            state.apply(InteractionEvent::SetLoading(true)),
            accepted_changed()
        );
        assert!(state.loading());
        assert!(!state.pressed(), "进入加载中清掉按下");
        assert!(state.hovered(), "悬停保持");
        assert!(state.focused() && state.focus_visible(), "焦点与焦点环保持");

        for (event, blocked) in [
            (InteractionEvent::PointerPress, EventBlocked::Loading),
            (InteractionEvent::Activate, EventBlocked::Loading),
        ] {
            let outcome = state.apply(event);
            assert_eq!(outcome, rejected(blocked), "事件 {event:?} 应被加载中拒绝");
            assert!(
                state.focused() && state.focus_visible(),
                "被拒绝的按下/激活不清焦点"
            );
            assert!(!state.pressed());
        }
        // 悬停进出、焦点进出、键盘输入与属性更新在加载中照常。
        assert_eq!(
            state.apply(InteractionEvent::PointerLeave),
            accepted_changed()
        );
        assert!(state.apply(InteractionEvent::PointerEnter).changed);
        assert_eq!(state.apply(InteractionEvent::FocusLost), accepted_changed());
        assert!(!state.focused() && !state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard)),
            accepted_changed()
        );
        assert!(state.focused() && state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::KeyInput),
            accepted_unchanged(),
            "focus_visible 已为真"
        );
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(true)),
            accepted_changed()
        );
        assert_eq!(
            state.apply(InteractionEvent::SetLoading(false)),
            accepted_changed()
        );
        assert!(!state.loading());
        assert!(state.apply(InteractionEvent::Activate).activated);
        assert_eq!(
            state.apply(InteractionEvent::PointerPress),
            accepted_changed()
        );
        assert!(state.pressed());
    }

    #[test]
    fn focus_visible_depends_on_focus_source() {
        let mut state = InteractionState::new();
        let pointer = state.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert_eq!(pointer, accepted_changed());
        assert!(state.focused());
        assert!(!state.focus_visible(), "指针焦点不显示焦点环");
        assert_eq!(state.apply(InteractionEvent::FocusLost), accepted_changed());

        let keyboard = state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(keyboard, accepted_changed());
        assert!(state.focused() && state.focus_visible());
        // 指针来源重新聚焦会收起焦点环（focused 保持为真）。
        let again = state.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert_eq!(again, accepted_changed());
        assert!(state.focused() && !state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::FocusGained(FocusSource::Pointer)),
            accepted_unchanged()
        );
        // FocusLost 清两者，且不动 pressed（由指针松开/离开/取消处理）。
        state.apply(InteractionEvent::PointerPress);
        assert_eq!(state.apply(InteractionEvent::FocusLost), accepted_changed());
        assert!(!state.focused() && !state.focus_visible());
        assert!(state.pressed(), "失焦不清按下");
    }

    #[test]
    fn key_input_promotes_focused_control_to_focus_visible() {
        let mut state = InteractionState::new();
        // 未聚焦：键盘输入无效果但仍被接受。
        assert_eq!(
            state.apply(InteractionEvent::KeyInput),
            accepted_unchanged()
        );
        assert!(!state.focus_visible());
        state.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert!(state.focused() && !state.focus_visible());
        assert_eq!(state.apply(InteractionEvent::KeyInput), accepted_changed());
        assert!(state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::KeyInput),
            accepted_unchanged()
        );
    }

    #[test]
    fn window_blur_clears_pointer_and_visible_focus_but_keeps_logical_focus() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert!(state.hovered() && state.pressed() && state.focus_visible() && state.focused());
        assert_eq!(
            state.apply(InteractionEvent::WindowBlur),
            accepted_changed()
        );
        assert!(!state.hovered() && !state.pressed() && !state.focus_visible());
        assert!(state.focused(), "窗口失焦保留逻辑焦点");
        // 回到窗口后键盘输入恢复焦点环；指针进入恢复悬停。
        assert_eq!(state.apply(InteractionEvent::KeyInput), accepted_changed());
        assert!(state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert!(state.hovered());
        // 已在静止状态时窗口失焦不报告变化。
        let mut idle = InteractionState::new();
        assert_eq!(
            idle.apply(InteractionEvent::WindowBlur),
            accepted_unchanged()
        );
    }

    #[test]
    fn invalid_is_an_independent_parent_attribute() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::SetInvalid(true)),
            accepted_changed()
        );
        assert!(state.invalid());
        assert!(!state.disabled() && !state.loading());
        // invalid 不拦悬停/按下/聚焦/激活。
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert_eq!(
            state.apply(InteractionEvent::PointerPress),
            accepted_changed()
        );
        assert!(state.apply(InteractionEvent::Activate).activated);
        assert_eq!(
            state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard)),
            accepted_changed()
        );
        assert!(state.invalid());
        assert_eq!(
            state.apply(InteractionEvent::SetInvalid(true)),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::SetInvalid(false)),
            accepted_changed()
        );
        assert!(!state.invalid());
    }

    #[test]
    fn unmount_clears_everything_and_rejects_later_events() {
        let mut state = InteractionState::new();
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::PointerPress,
            InteractionEvent::FocusGained(FocusSource::Keyboard),
            InteractionEvent::SetSelected(true),
            InteractionEvent::SetLoading(true),
            InteractionEvent::SetInvalid(true),
        ] {
            state.apply(event);
        }
        // SetLoading(true) 清了 pressed，重新按下后再卸载。
        state.apply(InteractionEvent::PointerPress);
        assert_eq!(state.apply(InteractionEvent::Unmount), accepted_changed());
        assert!(!state.is_mounted());
        assert!(!state.hovered() && !state.pressed() && !state.focused() && !state.focus_visible());
        assert!(!state.selected() && !state.disabled() && !state.loading() && !state.invalid());
        let after_unmount = state;
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::PointerPress,
            InteractionEvent::Activate,
            InteractionEvent::FocusGained(FocusSource::Keyboard),
            InteractionEvent::SetSelected(true),
            InteractionEvent::SetDisabled(true),
            InteractionEvent::SetLoading(true),
            InteractionEvent::SetInvalid(true),
            InteractionEvent::WindowBlur,
            InteractionEvent::Unmount,
        ] {
            let outcome = state.apply(event);
            assert_eq!(
                outcome,
                rejected(EventBlocked::Unmounted),
                "卸载后事件 {event:?} 应被拒绝"
            );
            assert_eq!(state, after_unmount, "卸载后事件 {event:?} 不得再改状态");
        }
        assert_eq!(StateWeights::from_state(&state), StateWeights::default());
    }

    #[test]
    fn redundant_attribute_updates_report_no_change() {
        let mut state = InteractionState::new();
        for (set, clear) in [
            (
                InteractionEvent::SetSelected(true),
                InteractionEvent::SetSelected(false),
            ),
            (
                InteractionEvent::SetDisabled(true),
                InteractionEvent::SetDisabled(false),
            ),
            (
                InteractionEvent::SetLoading(true),
                InteractionEvent::SetLoading(false),
            ),
            (
                InteractionEvent::SetInvalid(true),
                InteractionEvent::SetInvalid(false),
            ),
        ] {
            assert_eq!(state.apply(set), accepted_changed(), "设置 {set:?}");
            assert_eq!(state.apply(set), accepted_unchanged(), "重复设置 {set:?}");
            assert_eq!(state.apply(clear), accepted_changed(), "清除 {clear:?}");
            assert_eq!(
                state.apply(clear),
                accepted_unchanged(),
                "重复清除 {clear:?}"
            );
        }
    }

    #[test]
    fn activation_is_reported_only_when_control_accepts_it() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::Activate),
            EventOutcome {
                accepted: true,
                changed: false,
                activated: true,
                blocked: None,
            }
        );
        state.apply(InteractionEvent::SetSelected(true));
        let activate = state.apply(InteractionEvent::Activate);
        assert!(
            activate.activated && !activate.changed,
            "激活是动作不是状态变化"
        );
        state.apply(InteractionEvent::SetLoading(true));
        let blocked = state.apply(InteractionEvent::Activate);
        assert_eq!(blocked, rejected(EventBlocked::Loading));
        assert!(!blocked.activated);
        state.apply(InteractionEvent::SetLoading(false));
        state.apply(InteractionEvent::SetDisabled(true));
        let blocked = state.apply(InteractionEvent::Activate);
        assert_eq!(blocked, rejected(EventBlocked::Disabled));
        assert!(!blocked.activated);
    }

    #[test]
    fn weights_follow_state_and_unmount_zeroes_them() {
        let mut state = InteractionState::new();
        assert_eq!(StateWeights::from_state(&state), StateWeights::default());
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::SetSelected(true));
        state.apply(InteractionEvent::SetInvalid(true));
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(
            StateWeights::from_state(&state),
            StateWeights {
                hover: 1.0,
                pressed: 1.0,
                selected: 1.0,
                disabled: 0.0,
                focus_visible: 1.0,
            }
        );
        state.apply(InteractionEvent::SetLoading(true));
        assert_eq!(
            StateWeights::from_state(&state),
            StateWeights {
                hover: 1.0,
                pressed: 0.0,
                selected: 1.0,
                disabled: 0.0,
                focus_visible: 1.0,
            },
            "loading 与 invalid 不产生权重"
        );
        state.apply(InteractionEvent::SetDisabled(true));
        assert_eq!(
            StateWeights::from_state(&state),
            StateWeights {
                hover: 0.0,
                pressed: 0.0,
                selected: 1.0,
                disabled: 1.0,
                focus_visible: 0.0,
            }
        );
        state.apply(InteractionEvent::Unmount);
        assert_eq!(StateWeights::from_state(&state), StateWeights::default());
    }

    #[test]
    fn neutral_state_layers_compose_with_shared_state_roles() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let primary = tokens::TEXT_PRIMARY;

            // 静止态：底色与前景原样，没有焦点环。
            let resting = paint_state(StateWeights::default(), surface, primary, snapshot);
            assert_eq!(resting.background, base);
            assert_eq!(resting.foreground, resolve(snapshot, tokens::TEXT_PRIMARY));
            assert!(resting.focus_ring.is_none());

            // hover：共享 color.state.hover 一层。
            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            assert_color(
                hovered.background,
                resolve(snapshot, tokens::STATE_HOVER).over(base),
            );
            assert_eq!(hovered.foreground, resting.foreground);
            assert!(hovered.focus_ring.is_none());

            // pressed（单独按下，pressed 不等于 hover）：共享 color.state.pressed 一层。
            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            assert_color(
                pressed.background,
                resolve(snapshot, tokens::STATE_PRESSED).over(base),
            );

            // selected：先叠 color.state.selected。
            let selected = paint_state(
                StateWeights {
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            assert_color(
                selected.background,
                resolve(snapshot, tokens::STATE_SELECTED).over(base),
            );

            // selected + hover：先选中底色，再叠悬停层。
            let both = paint_state(
                StateWeights {
                    hover: 1.0,
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_HOVER)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
            assert_color(both.background, expected);

            // selected + pressed：先选中底色，再叠按下层。
            let both = paint_state(
                StateWeights {
                    pressed: 1.0,
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_PRESSED)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
            assert_color(both.background, expected);
        }
    }

    #[test]
    fn pressed_overrides_hover_instead_of_stacking_layers() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let hover = resolve(snapshot, tokens::STATE_HOVER);
            let pressed = resolve(snapshot, tokens::STATE_PRESSED);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);

            // 按下时 hover 与 pressed 标志可以同时成立，但悬停层有效权重为 hover × (1 - pressed) = 0。
            let weights = StateWeights {
                hover: 1.0,
                pressed: 1.0,
                ..StateWeights::default()
            };
            let paint = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            assert_color(paint.background, pressed.over(base));
            // 不是 hover 再 pressed 的叠加结果（两层都叠会更暗）。
            let stacked = pressed.over(hover.over(base));
            assert!(
                (paint.background.red() - stacked.red()).abs() > 1e-6
                    || (paint.background.green() - stacked.green()).abs() > 1e-6
                    || (paint.background.blue() - stacked.blue()).abs() > 1e-6,
                "{profile}: pressed 应覆盖 hover，而不是叠加"
            );

            // 松开后只剩 hover：回到悬停色。
            let paint = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 0.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            assert_color(paint.background, hover.over(base));
        }
    }

    #[test]
    fn partial_weights_blend_layers_and_foreground() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);

            // hover=1、pressed=0.5：悬停有效权重 0.5，按下层权重 0.5。
            let weights = StateWeights {
                hover: 1.0,
                pressed: 0.5,
                ..StateWeights::default()
            };
            let paint = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            let expected = scaled(snapshot, tokens::STATE_PRESSED, 0.5)
                .over(scaled(snapshot, tokens::STATE_HOVER, 0.5).over(base));
            assert_color(paint.background, expected);

            // disabled=0.5：禁用层半程叠入，前景从正常前景向 text.disabled 交叉淡出。
            let weights = StateWeights {
                disabled: 0.5,
                ..StateWeights::default()
            };
            let paint = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            assert_color(
                paint.background,
                scaled(snapshot, tokens::STATE_DISABLED, 0.5).over(base),
            );
            let expected_foreground = scaled(snapshot, tokens::TEXT_DISABLED, 0.5)
                .over(resolve(snapshot, tokens::TEXT_PRIMARY));
            assert_color(paint.foreground, expected_foreground);
            assert!(paint.foreground.alpha() > 0.0);

            // 越界与非有限权重被夹到 0..=1：NaN 的 hover 记 0，pressed=2 夹到 1，selected=-1 夹到 0；
            // 于是只剩 pressed 层（权重 1）与 disabled 层（权重 1），disabled 在最上面。
            let wild = StateWeights {
                hover: f64::NAN,
                pressed: 2.0,
                selected: -1.0,
                disabled: 1.0,
                focus_visible: 0.0,
            };
            let paint = paint_state(wild, surface, tokens::TEXT_PRIMARY, snapshot);
            assert_color(
                paint.background,
                resolve(snapshot, tokens::STATE_DISABLED)
                    .over(resolve(snapshot, tokens::STATE_PRESSED).over(base)),
            );
            assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
            assert!(paint.focus_ring.is_none());
        }
    }

    #[test]
    fn disabled_uses_disabled_roles_and_never_multiplies_whole_control_opacity() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let neutral = StateSurface::Neutral(tokens::BG_SURFACE);

            // 中性表面：color.state.disabled 层叠在底色上；前景精确等于 color.text.disabled（不透明角色）。
            let paint = paint_state(
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                neutral,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            assert_color(
                paint.background,
                resolve(snapshot, tokens::STATE_DISABLED).over(base),
            );
            assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
            assert_eq!(
                paint.foreground.alpha(),
                1.0,
                "禁用前景是不透明的 color.text.disabled，而不是整控件乘 opacity"
            );

            // 选中 + 禁用：先 selected 再 disabled（禁用层在最上面），selected 保持但被禁用层覆盖。
            let paint = paint_state(
                StateWeights {
                    selected: 1.0,
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                neutral,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_DISABLED)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
            assert_color(paint.background, expected);
            assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));

            // 过渡瞬间若权重里还残留 hover/pressed，层顺序仍然是 selected → hover → pressed → disabled：
            // disabled 在最上面；pressed=1 时 hover 有效权重为 0。
            let paint = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 1.0,
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                neutral,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_DISABLED)
                .over(resolve(snapshot, tokens::STATE_PRESSED).over(base));
            assert_color(paint.background, expected);
        }
    }

    #[test]
    fn accent_surface_uses_group_roles_for_hover_and_pressed() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Accent;
            let on_color = tokens::TEXT_ONACCENT;
            let accent = resolve(snapshot, tokens::ACCENT_DEFAULT);

            let resting = paint_state(StateWeights::default(), surface, on_color, snapshot);
            assert_eq!(resting.background, accent);
            assert_eq!(resting.foreground, resolve(snapshot, tokens::TEXT_ONACCENT));
            assert!(resting.focus_ring.is_none());

            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(hovered.background, resolve(snapshot, tokens::ACCENT_HOVER));

            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                pressed.background,
                resolve(snapshot, tokens::ACCENT_PRESSED)
            );

            // pressed 覆盖 hover：同时按下时用 pressed 角色。
            let both = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(both.background, resolve(snapshot, tokens::ACCENT_PRESSED));

            // selected 用共享状态层（语义组没有 selected 角色）：先选中底色再叠。
            let selected = paint_state(
                StateWeights {
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                selected.background,
                resolve(snapshot, tokens::STATE_SELECTED).over(accent),
            );
            // selected + hover：实色 hover 角色在选中层之上，落回 accent.hover。
            let selected_hover = paint_state(
                StateWeights {
                    selected: 1.0,
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                selected_hover.background,
                resolve(snapshot, tokens::ACCENT_HOVER)
            );

            // disabled：交叉淡出到 color.bg.disabled，前景交叉淡出到 color.text.disabled。
            let disabled = paint_state(
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(disabled.background, resolve(snapshot, tokens::BG_DISABLED));
            assert_eq!(
                disabled.foreground,
                resolve(snapshot, tokens::TEXT_DISABLED)
            );

            // disabled 半程：底色与前景都按权重混合。
            let half = paint_state(
                StateWeights {
                    disabled: 0.5,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                half.background,
                scaled(snapshot, tokens::BG_DISABLED, 0.5).over(accent),
            );
            assert_color(
                half.foreground,
                scaled(snapshot, tokens::TEXT_DISABLED, 0.5)
                    .over(resolve(snapshot, tokens::TEXT_ONACCENT)),
            );
        }
    }

    #[test]
    fn danger_surface_uses_group_roles_for_hover_and_pressed() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Danger;
            let on_color = tokens::DANGER_ON;
            let danger = resolve(snapshot, tokens::DANGER_DEFAULT);

            let resting = paint_state(StateWeights::default(), surface, on_color, snapshot);
            assert_eq!(resting.background, danger);
            assert_eq!(resting.foreground, resolve(snapshot, tokens::DANGER_ON));

            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(hovered.background, resolve(snapshot, tokens::DANGER_HOVER));

            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                pressed.background,
                resolve(snapshot, tokens::DANGER_PRESSED)
            );

            let both = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(both.background, resolve(snapshot, tokens::DANGER_PRESSED));

            let selected = paint_state(
                StateWeights {
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                selected.background,
                resolve(snapshot, tokens::STATE_SELECTED).over(danger),
            );
            let selected_hover = paint_state(
                StateWeights {
                    selected: 1.0,
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                selected_hover.background,
                resolve(snapshot, tokens::DANGER_HOVER)
            );

            let disabled = paint_state(
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(disabled.background, resolve(snapshot, tokens::BG_DISABLED));
            assert_eq!(
                disabled.foreground,
                resolve(snapshot, tokens::TEXT_DISABLED)
            );

            let half = paint_state(
                StateWeights {
                    disabled: 0.5,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                half.background,
                scaled(snapshot, tokens::BG_DISABLED, 0.5).over(danger),
            );
            assert_color(
                half.foreground,
                scaled(snapshot, tokens::TEXT_DISABLED, 0.5)
                    .over(resolve(snapshot, tokens::DANGER_ON)),
            );
        }
    }

    #[test]
    fn focus_ring_is_independent_of_hover_and_pressed() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let resting = paint_state(
                StateWeights::default(),
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            let ring = resolve(snapshot, tokens::FOCUS_RING);

            // focus_visible 单独出现：背景/前景不变，焦点环为 focus.ring。
            let focused = paint_state(
                StateWeights {
                    focus_visible: 1.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_eq!(focused.background, resting.background);
            assert_eq!(focused.foreground, resting.foreground);
            assert_eq!(focused.focus_ring, Some(ring));

            // hover 不会盖掉焦点环，也不改变焦点环颜色。
            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    focus_visible: 1.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_eq!(hovered.focus_ring, Some(ring));
            assert_color(
                hovered.background,
                resolve(snapshot, tokens::STATE_HOVER).over(base),
            );

            // 按下同样独立。
            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    focus_visible: 1.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_eq!(pressed.focus_ring, Some(ring));

            // 权重为 0 时没有焦点环；部分权重按 alpha 缩放。
            assert!(resting.focus_ring.is_none());
            let partial = paint_state(
                StateWeights {
                    focus_visible: 0.5,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_color(
                partial.focus_ring.expect("部分权重仍应返回焦点环"),
                scaled(snapshot, tokens::FOCUS_RING, 0.5),
            );
            // 焦点环不影响填充与前景。
            assert_eq!(partial.background, resting.background);
            assert_eq!(partial.foreground, resting.foreground);
        }
    }

    #[test]
    fn loading_and_invalid_do_not_add_shared_state_layers() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let mut plain = InteractionState::new();
            plain.apply(InteractionEvent::PointerEnter);
            let mut loading = plain;
            loading.apply(InteractionEvent::SetLoading(true));
            let mut invalid = plain;
            invalid.apply(InteractionEvent::SetInvalid(true));
            let mut both = loading;
            both.apply(InteractionEvent::SetInvalid(true));
            let paint_plain = paint_state(
                StateWeights::from_state(&plain),
                surface,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            for state in [loading, invalid, both] {
                assert_eq!(
                    StateWeights::from_state(&state),
                    StateWeights::from_state(&plain),
                    "loading/invalid 不产生共享状态层权重"
                );
                assert_eq!(
                    paint_state(
                        StateWeights::from_state(&state),
                        surface,
                        tokens::TEXT_PRIMARY,
                        snapshot
                    ),
                    paint_plain,
                    "loading/invalid 不改变共享状态层颜色（由组件自己用进度/危险语义表达）"
                );
            }
        }
    }

    #[test]
    fn neutral_state_color_contrast_meets_profile_thresholds() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let text_threshold = if is_high(profile) { 7.0 } else { 4.5 };
            let graphic_threshold = if is_high(profile) { 4.5 } else { 3.0 };

            let combos: [(&str, StateWeights, Token<Color>); 8] = [
                ("default", StateWeights::default(), tokens::TEXT_PRIMARY),
                (
                    "hover",
                    StateWeights {
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "pressed",
                    StateWeights {
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "selected",
                    StateWeights {
                        selected: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "selected+hover",
                    StateWeights {
                        selected: 1.0,
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "selected+pressed",
                    StateWeights {
                        selected: 1.0,
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "muted on selected+hover",
                    StateWeights {
                        selected: 1.0,
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_MUTED,
                ),
                (
                    "muted on selected+pressed",
                    StateWeights {
                        selected: 1.0,
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_MUTED,
                ),
            ];
            for (name, weights, foreground) in combos {
                let paint = paint_state(weights, surface, foreground, snapshot);
                let ratio = Srgb::contrast_ratio(paint.foreground, paint.background);
                assert!(
                    ratio >= text_threshold,
                    "{profile} {name}: 文本对比度 {ratio:.2} 低于 {text_threshold}:1"
                );
            }

            // 焦点环与相邻表面（表面底色与画布）都要可区分。
            for (name, backdrop) in [
                ("surface", resolve(snapshot, tokens::BG_SURFACE)),
                ("canvas", resolve(snapshot, tokens::BG_CANVAS)),
            ] {
                let ratio = Srgb::contrast_ratio(resolve(snapshot, tokens::FOCUS_RING), backdrop);
                assert!(
                    ratio >= graphic_threshold,
                    "{profile} 焦点环对 {name} 对比度 {ratio:.2} 低于 {graphic_threshold}:1"
                );
            }
        }
    }

    #[test]
    fn accent_danger_and_disabled_contrast_meets_profile_thresholds() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let text_threshold = if is_high(profile) { 7.0 } else { 4.5 };
            let disabled_threshold = if is_high(profile) { 4.5 } else { 3.0 };

            for (surface, on_color) in [
                (StateSurface::Accent, tokens::TEXT_ONACCENT),
                (StateSurface::Danger, tokens::DANGER_ON),
            ] {
                for weights in [
                    StateWeights::default(),
                    StateWeights {
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        selected: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        selected: 1.0,
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        selected: 1.0,
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                ] {
                    let paint = paint_state(weights, surface, on_color, snapshot);
                    let ratio = Srgb::contrast_ratio(paint.foreground, paint.background);
                    assert!(
                        ratio >= text_threshold,
                        "{profile} {surface:?} {weights:?}: 前景对比度 {ratio:.2} 低于 {text_threshold}:1"
                    );
                }
                // 禁用：前景 text.disabled 落在 bg.disabled 上。
                let disabled = paint_state(
                    StateWeights {
                        disabled: 1.0,
                        ..StateWeights::default()
                    },
                    surface,
                    on_color,
                    snapshot,
                );
                let ratio = Srgb::contrast_ratio(disabled.foreground, disabled.background);
                assert!(
                    ratio >= disabled_threshold,
                    "{profile} {surface:?} disabled 对比度 {ratio:.2} 低于 {disabled_threshold}:1"
                );
            }

            // 中性表面禁用：text.disabled 落在 state.disabled 叠底色上（含选中 + 禁用），仍要读得清。
            let neutral = StateSurface::Neutral(tokens::BG_SURFACE);
            for weights in [
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                StateWeights {
                    selected: 1.0,
                    disabled: 1.0,
                    ..StateWeights::default()
                },
            ] {
                let paint = paint_state(weights, neutral, tokens::TEXT_PRIMARY, snapshot);
                let ratio = Srgb::contrast_ratio(paint.foreground, paint.background);
                assert!(
                    ratio >= disabled_threshold,
                    "{profile} 中性禁用 {weights:?}: 对比度 {ratio:.2} 低于 {disabled_threshold}:1"
                );
            }
        }
    }

    #[test]
    fn fresh_layer_is_idle_with_zero_weights() {
        let theme = repository_theme(ThemeProfile::Light);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.state(), &InteractionState::new());
        let paint = layer.paint(
            StateSurface::Neutral(tokens::BG_SURFACE),
            tokens::TEXT_PRIMARY,
            theme.snapshot(),
        );
        assert_eq!(
            paint.background,
            resolve(theme.snapshot(), tokens::BG_SURFACE)
        );
        // 推进时钟不会产生任何过渡：静止时不需要 tick。
        clock.advance(Duration::from_millis(500));
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.next_deadline().is_none());
    }

    #[test]
    fn hover_weight_follows_fast_standard_transition_with_a_manual_clock() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);

        let entered = layer.apply(InteractionEvent::PointerEnter);
        assert_eq!(entered, accepted_changed());
        assert!(layer.state().hovered());
        // 状态语义立即成立；权重刚从 0 起步，还没到第一个 tick。
        assert_eq!(layer.weights().hover, 0.0);
        assert!(!layer.is_idle());
        assert_eq!(layer.next_deadline(), Some(fast));

        // 只推进一半：标准缓动在 0.5 进度的采样值。
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        let expected = tokens.sample(EasingRole::Standard, 0.5);
        close(layer.weights().hover, expected);
        assert!(layer.weights().hover > 0.5, "标准缓动前半段应明显推进");
        assert!(!layer.is_idle());
        assert_eq!(layer.next_deadline(), Some(fast));

        // 到点：精确落到 1.0，空闲无 deadline，完成事件已被内部拉取掉。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.runtime.pending_completion_count(), 0);
        assert_eq!(layer.runtime.active_count(), 0);

        // 过渡完成后权重保持在目标；重复进入不重启过渡。
        let repeated = layer.apply(InteractionEvent::PointerEnter);
        assert_eq!(repeated, accepted_unchanged());
        assert!(layer.is_idle());
        close(layer.weights().hover, 1.0);
    }

    #[test]
    fn focus_ring_is_immediate_and_independent_of_hover() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        let focused = layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(focused, accepted_changed());
        // FocusRing 是 instant：不需要 tick，权重立即为 1，且没有活动过渡或 deadline。
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );
        assert_eq!(paint.background, resolve(snapshot, tokens::BG_SURFACE));
        assert_eq!(
            layer.runtime.pending_completion_count(),
            0,
            "FocusRing 的立即完成事件已被内部拉取"
        );

        // 指针焦点不显示焦点环；键盘输入把它提升为可见，同样立即。
        let lost = layer.apply(InteractionEvent::FocusLost);
        assert!(lost.changed);
        assert_eq!(layer.weights().focus_visible, 0.0);
        assert!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring
                .is_none()
        );
        layer.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert!(layer.state().focused());
        assert!(!layer.state().focus_visible());
        assert_eq!(layer.weights().focus_visible, 0.0);
        assert!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring
                .is_none()
        );
        layer.apply(InteractionEvent::KeyInput);
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        assert_eq!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );

        // hover 与焦点可见同时存在：焦点环不被 hover 颜色盖掉，填充是 hover 层。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER).over(resolve(snapshot, tokens::BG_SURFACE)),
        );
    }

    #[test]
    fn press_while_hovered_animates_pressed_and_suppresses_hover_in_paint() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let eased_half = tokens.sample(EasingRole::Standard, 0.5);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());

        // 悬停中按下：pressed 从 0 过渡到 1，hover track 目标不变、权重保持 1。
        let pressed = layer.apply(InteractionEvent::PointerPress);
        assert_eq!(pressed, accepted_changed());
        assert!(layer.state().pressed());
        close(layer.weights().hover, 1.0);
        assert_eq!(layer.weights().pressed, 0.0);
        assert!(!layer.is_idle());

        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        // 按下进行到一半：悬停层在 paint 里的有效权重是 1 - pressed，随 pressed 升起而淡出。
        let pressed_weight = layer.weights().pressed;
        close(pressed_weight, eased_half);
        close(layer.weights().hover, 1.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected = scaled(snapshot, tokens::STATE_PRESSED, pressed_weight)
            .over(scaled(snapshot, tokens::STATE_HOVER, 1.0 - pressed_weight).over(base));
        assert_color(paint.background, expected);

        // 到点：pressed 权重 1，paint 里只剩 pressed 层（hover 有效权重为 0）。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_PRESSED).over(base),
        );
    }

    #[test]
    fn release_retargets_pressed_from_its_current_value_without_jumping() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let eased_half = tokens.sample(EasingRole::Standard, 0.5);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        // 悬停 → 按下 → 走到一半（按下从 t=fast 开始；再走 fast/2）。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        layer.apply(InteractionEvent::PointerPress);
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().pressed, eased_half);

        // 半程松开：pressed 从当前值（eased_half）平滑降到 0，不跳回 1 也不瞬间清零。
        let released = layer.apply(InteractionEvent::PointerRelease);
        assert_eq!(released, accepted_changed());
        assert!(!layer.state().pressed());
        close(layer.weights().pressed, eased_half);
        assert!(!layer.is_idle());

        // 再走一半：从 eased_half 向 0 走标准缓动的 0.5 进度。
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        let expected = eased_half * (1.0 - eased_half);
        close(layer.weights().pressed, expected);
        assert!(layer.weights().pressed > 0.0 && layer.weights().pressed < eased_half);
        // 松开过程中悬停层随 pressed 淡出而恢复。
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected_background = scaled(snapshot, tokens::STATE_PRESSED, expected)
            .over(scaled(snapshot, tokens::STATE_HOVER, 1.0 - expected).over(base));
        assert_color(paint.background, expected_background);

        // 走完：pressed 精确为 0，只剩悬停层，空闲。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().pressed, 0.0);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER).over(base),
        );
    }

    #[test]
    fn selected_transition_persists_and_coexists_with_hover() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        let selected = layer.apply(InteractionEvent::SetSelected(true));
        assert_eq!(selected, accepted_changed());
        assert!(layer.state().selected());
        assert_eq!(layer.weights().selected, 0.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().selected, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_SELECTED).over(base),
        );

        // 选中的行被悬停：selected 保持 1，再过渡出悬停层。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().selected, 1.0);
        close(layer.weights().hover, 1.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base)),
        );
        // 指针离开：只淡出悬停层，选中保持。
        layer.apply(InteractionEvent::PointerLeave);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().hover, 0.0);
        close(layer.weights().selected, 1.0);
        assert!(layer.state().selected());
        // 取消选中：selected 从 1 过渡回 0，同刻不跳变。
        layer.apply(InteractionEvent::SetSelected(false));
        close(layer.weights().selected, 1.0);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().selected, 0.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(paint.background, base);
    }

    #[test]
    fn rapid_enter_leave_at_the_same_instant_stays_idle() {
        let theme = repository_theme(ThemeProfile::Light);
        let (mut layer, _clock) = layer(&theme, ReducedMotion::Full);
        layer.apply(InteractionEvent::PointerEnter);
        assert!(!layer.is_idle());
        // 同一时刻立刻离开：当前值（0）已等于新目标（0），取消为静止，不制造零变化的活动过渡。
        let left = layer.apply(InteractionEvent::PointerLeave);
        assert!(left.changed);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.weights().hover, 0.0);
        assert_eq!(
            layer.runtime.status(HOVER_TRACK),
            Some(TransitionStatus::Cancelled)
        );
        // 之后再进入仍从当前值 0 正常过渡到 1。
        layer.apply(InteractionEvent::PointerEnter);
        assert!(!layer.is_idle());
        assert_eq!(
            layer.runtime.status(HOVER_TRACK),
            Some(TransitionStatus::Running)
        );
    }

    #[test]
    fn disabling_clears_transient_weights_and_paints_disabled_roles() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let eased = tokens.sample(EasingRole::Standard, 0.5);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::SetSelected(true));
        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::PointerPress);
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        close(layer.weights().selected, 1.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().focus_visible, 1.0);

        // 禁用：hover/pressed/focus-visible 目标归 0，selected 保持 1，disabled 升到 1。
        assert_eq!(
            layer.apply(InteractionEvent::SetDisabled(true)),
            accepted_changed()
        );
        assert!(layer.state().disabled());
        assert!(layer.state().selected());
        assert!(
            !layer.state().hovered() && !layer.state().pressed() && !layer.state().focus_visible()
        );
        assert_eq!(layer.weights().disabled, 0.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        assert_eq!(layer.weights().focus_visible, 0.0, "焦点环立即消失");
        assert!(!layer.is_idle());

        // 过渡中途：pressed/hover 从 1 往 0 走，disabled 从 0 往 1 走。
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        let weights = layer.weights();
        close(weights.pressed, 1.0 - eased);
        close(weights.hover, 1.0 - eased);
        close(weights.selected, 1.0);
        close(weights.disabled, eased);
        assert_eq!(weights.focus_visible, 0.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected = scaled(snapshot, tokens::STATE_DISABLED, weights.disabled).over(
            scaled(snapshot, tokens::STATE_PRESSED, weights.pressed).over(
                scaled(
                    snapshot,
                    tokens::STATE_HOVER,
                    weights.hover * (1.0 - weights.pressed),
                )
                .over(scaled(snapshot, tokens::STATE_SELECTED, weights.selected).over(base)),
            ),
        );
        assert_color(paint.background, expected);
        assert!(
            paint.focus_ring.is_none(),
            "禁用清掉 focus_visible，焦点环消失"
        );
        let expected_foreground = scaled(snapshot, tokens::TEXT_DISABLED, weights.disabled)
            .over(resolve(snapshot, tokens::TEXT_PRIMARY));
        assert_color(paint.foreground, expected_foreground);

        // 到点：禁用态完整生效。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        let weights = layer.weights();
        assert_eq!(weights.hover, 0.0);
        assert_eq!(weights.pressed, 0.0);
        close(weights.selected, 1.0);
        assert_eq!(weights.disabled, 1.0);
        assert_eq!(weights.focus_visible, 0.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected = resolve(snapshot, tokens::STATE_DISABLED)
            .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
        assert_color(paint.background, expected);
        assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
        assert!(paint.focus_ring.is_none());
        assert!(layer.is_idle());

        // 被禁用的控件继续收到的事件被拒绝，权重不再变化。
        let blocked = layer.apply(InteractionEvent::PointerPress);
        assert_eq!(blocked, rejected(EventBlocked::Disabled));
        assert_eq!(layer.weights(), weights);
        assert!(layer.next_deadline().is_none());

        // 解除禁用：只让 disabled 过渡回 0；被清的 hover/pressed/focus 不恢复，selected 保持。
        assert_eq!(
            layer.apply(InteractionEvent::SetDisabled(false)),
            accepted_changed()
        );
        close(layer.weights().disabled, 1.0);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        let weights = layer.weights();
        assert_eq!(weights.disabled, 0.0);
        close(weights.selected, 1.0);
        assert_eq!(weights.hover, 0.0);
        assert_eq!(weights.pressed, 0.0);
        assert_eq!(weights.focus_visible, 0.0);
        assert!(layer.state().selected());
        assert!(!layer.state().hovered() && !layer.state().focused());
    }

    #[test]
    fn loading_keeps_focus_and_hover_clears_pressed_and_blocks_activation() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        layer.apply(InteractionEvent::PointerPress);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().focus_visible, 1.0);

        // 进入加载中：pressed 从 1 过渡回 0，hover 与焦点环保持。
        assert_eq!(
            layer.apply(InteractionEvent::SetLoading(true)),
            accepted_changed()
        );
        assert!(layer.state().loading());
        assert!(!layer.state().pressed());
        assert!(
            layer.state().hovered() && layer.state().focused() && layer.state().focus_visible()
        );
        close(layer.weights().hover, 1.0);
        close(layer.weights().focus_visible, 1.0);
        close(layer.weights().pressed, 1.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().pressed, 0.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER).over(resolve(snapshot, tokens::BG_SURFACE)),
        );
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );

        // 加载中按下与激活被拒绝：不开始新的 pressed 过渡，焦点/悬停权重不变。
        let press = layer.apply(InteractionEvent::PointerPress);
        assert_eq!(press, rejected(EventBlocked::Loading));
        let activate = layer.apply(InteractionEvent::Activate);
        assert_eq!(activate, rejected(EventBlocked::Loading));
        assert!(!activate.activated);
        assert_eq!(layer.weights().pressed, 0.0);
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());

        // 加载结束：激活恢复可用，且激活是动作、不启动权重过渡。
        assert_eq!(
            layer.apply(InteractionEvent::SetLoading(false)),
            accepted_changed()
        );
        assert!(layer.apply(InteractionEvent::Activate).activated);
        assert!(layer.is_idle());
    }

    #[test]
    fn reduced_motion_jumps_weights_immediately() {
        let theme = repository_theme(ThemeProfile::Light);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Reduced);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        // 减少动态效果：状态一成立权重立即等于目标，没有活动过渡或 deadline。
        layer.apply(InteractionEvent::PointerEnter);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.runtime.pending_completion_count(), 0);
        assert_color(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .background,
            resolve(snapshot, tokens::STATE_HOVER).over(base),
        );

        layer.apply(InteractionEvent::PointerPress);
        close(layer.weights().pressed, 1.0);
        assert!(layer.is_idle());
        // 不依赖动画：pressed 覆盖 hover 的最终视觉立即成立。
        assert_color(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .background,
            resolve(snapshot, tokens::STATE_PRESSED).over(base),
        );

        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        close(layer.weights().focus_visible, 1.0);
        assert_eq!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING)),
        );

        layer.apply(InteractionEvent::SetSelected(true));
        close(layer.weights().selected, 1.0);
        assert!(layer.is_idle());

        layer.apply(InteractionEvent::SetDisabled(true));
        let weights = layer.weights();
        assert_eq!(weights.hover, 0.0);
        assert_eq!(weights.pressed, 0.0);
        assert_eq!(weights.focus_visible, 0.0);
        close(weights.selected, 1.0);
        close(weights.disabled, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_DISABLED)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base)),
        );
        assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
        assert!(paint.focus_ring.is_none());

        // 时钟推进不改变任何东西：没有过渡在等待 tick。
        clock.advance(Duration::from_secs(10));
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights(), weights);
        assert!(layer.is_idle());
    }

    #[test]
    fn switching_to_reduced_mid_flight_snaps_to_targets_and_back_restores_animation() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        close(
            layer.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert!(!layer.is_idle());

        // 中途切到 Reduced：运行中的过渡立即落到目标，不等待剩余时长。
        layer.set_reduced_motion(ReducedMotion::Reduced);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(
            layer.runtime.pending_completion_count(),
            0,
            "立即完成的完成事件已被内部拉取"
        );
        assert_color(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .background,
            resolve(snapshot, tokens::STATE_HOVER).over(base),
        );

        // 切回 Full：只影响之后的状态变化，新的过渡从当前值正常起步。
        layer.set_reduced_motion(ReducedMotion::Full);
        layer.apply(InteractionEvent::PointerLeave);
        close(layer.weights().hover, 1.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().hover, 0.0);
        assert!(layer.is_idle());

        // Full 下新过渡照常按缓动进行。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        close(
            layer.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert!(!layer.is_idle());
    }

    #[test]
    fn unmount_removes_tracks_and_zeroes_weights_immediately() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::SetSelected(true));
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        assert!(!layer.is_idle());
        // 悬停/选中过渡还在半程。
        assert!(layer.weights().hover > 0.0 && layer.weights().hover < 1.0);
        assert!(layer.weights().selected > 0.0 && layer.weights().selected < 1.0);

        // 卸载：立即移除全部 track（不等待过渡结束），权重归零、空闲、无 deadline。
        let unmounted = layer.apply(InteractionEvent::Unmount);
        assert_eq!(unmounted, accepted_changed());
        assert!(!layer.state().is_mounted());
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.runtime.track_count(), 0, "卸载移除全部 track");
        assert_eq!(layer.runtime.pending_completion_count(), 0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(paint.background, base);
        assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_PRIMARY));
        assert!(paint.focus_ring.is_none());

        // 卸载后的事件被拒绝，权重与绘制保持零。
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::Activate,
            InteractionEvent::SetSelected(true),
        ] {
            let outcome = layer.apply(event);
            assert_eq!(outcome, rejected(EventBlocked::Unmounted), "事件 {event:?}");
        }
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.is_idle());
    }

    #[test]
    fn window_blur_animates_pointer_and_ring_away_but_keeps_logical_focus() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::PointerPress);
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().focus_visible, 1.0);

        assert_eq!(
            layer.apply(InteractionEvent::WindowBlur),
            accepted_changed()
        );
        assert!(layer.state().focused(), "保留逻辑焦点");
        assert!(
            !layer.state().hovered() && !layer.state().pressed() && !layer.state().focus_visible()
        );
        // 焦点环立即消失；悬停/按下权重从 1 过渡回 0。
        assert_eq!(layer.weights().focus_visible, 0.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().hover, 0.0);
        assert_eq!(layer.weights().pressed, 0.0);
        assert!(layer.is_idle());
        assert!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring
                .is_none()
        );

        // 回到窗口：键盘输入立即恢复焦点环，不改变填充；焦点仍属于这个控件。
        assert_eq!(layer.apply(InteractionEvent::KeyInput), accepted_changed());
        assert!(layer.state().focused() && layer.state().focus_visible());
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );
        assert_eq!(paint.background, resolve(snapshot, tokens::BG_SURFACE));
    }

    #[test]
    fn two_layers_keep_independent_state_clocks_and_histories() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut first, first_clock) = layer(&theme, ReducedMotion::Full);
        let (mut second, second_clock) = layer(&theme, ReducedMotion::Full);

        // 同一时刻两个状态层可以有完全不同的状态与过渡。
        first.apply(InteractionEvent::PointerEnter);
        second.apply(InteractionEvent::SetSelected(true));
        first_clock.advance(fast / 2);
        tick_to_clock(&mut first, &first_clock);
        close(
            first.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert_eq!(first.weights().selected, 0.0);
        assert_eq!(
            second.weights(),
            StateWeights::default(),
            "第二个状态层的时钟未动，权重仍在起点"
        );
        assert!(!second.is_idle());

        // 推进第二个的时钟只影响第二个。
        second_clock.advance(fast);
        tick_to_clock(&mut second, &second_clock);
        close(second.weights().selected, 1.0);
        close(
            first.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert_eq!(second.weights().hover, 0.0);
        assert!(second.is_idle());
        assert!(!first.is_idle());

        // 卸载第一个不影响第二个。
        first.apply(InteractionEvent::Unmount);
        assert_eq!(first.weights(), StateWeights::default());
        close(second.weights().selected, 1.0);
        assert!(second.state().selected());
    }

    #[test]
    fn state_outputs_are_pure_colors_without_layout_or_font_inputs() {
        // StatePaint 恰好只有三个颜色字段：背景、前景、焦点环（解构在编译期约束字段集合）。
        // paint_state 的输入只有权重、表面类型、前景 token 与主题快照——没有长度、矩形、字体或文本内容，
        // 所以状态层在结构上不可能改变布局、字体形状或选中内容位置。
        let theme = repository_theme(ThemeProfile::Light);
        let snapshot = theme.snapshot();
        let weights = StateWeights {
            hover: 1.0,
            pressed: 0.25,
            selected: 1.0,
            disabled: 0.0,
            focus_visible: 1.0,
        };
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);
        let first = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
        let second = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(first, second, "相同输入得到逐分量相同的颜色输出（纯函数）");
        let StatePaint {
            background,
            foreground,
            focus_ring,
        } = second;
        assert_eq!(background, first.background);
        assert_eq!(foreground, first.foreground);
        assert_eq!(focus_ring, first.focus_ring);

        // 状态与权重是纯值：只由事件与属性决定，不携带几何或字体数据。
        let mut state = InteractionState::new();
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::PointerPress,
            InteractionEvent::SetSelected(true),
            InteractionEvent::FocusGained(FocusSource::Keyboard),
            InteractionEvent::SetInvalid(true),
        ] {
            state.apply(event);
        }
        assert_eq!(
            StateWeights::from_state(&state),
            StateWeights {
                hover: 1.0,
                pressed: 1.0,
                selected: 1.0,
                disabled: 0.0,
                focus_visible: 1.0,
            }
        );
    }
}
