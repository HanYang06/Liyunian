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

mod focus_source;
#[allow(unused_imports)]
pub(crate) use focus_source::EventBlocked;
#[allow(unused_imports)]
pub(crate) use focus_source::EventOutcome;
#[allow(unused_imports)]
pub(crate) use focus_source::FocusSource;
#[allow(unused_imports)]
pub(crate) use focus_source::InteractionEvent;
#[allow(unused_imports)]
pub(crate) use focus_source::InteractionState;
#[allow(unused_imports)]
pub(crate) use focus_source::StateLayer;
#[allow(unused_imports)]
pub(crate) use focus_source::StatePaint;
#[allow(unused_imports)]
pub(crate) use focus_source::StateSurface;
#[allow(unused_imports)]
pub(crate) use focus_source::StateWeights;
#[allow(unused_imports)]
pub(crate) use focus_source::paint_state;
