//! 浮层与 Toast 的 GPUI 绘制（窗口级浮层宿主层）。
//!
//! 设计依据：overlays.md（`3 层级、`4 定位、`8 视口/裁剪）、color-surfaces.md（scrim 与浮层表面角色）、
//! elevation.md（overlay/modal 阴影与配对表面/边框）、motion.md（OverlayEnter/Exit、TooltipEnter/Hide、
//! ToastEnter/Exit）。本文件只做绘制与测量辅助：排序/可见性/输入资格由 [`crate::overlays_wiring::OverlayWiring`]
//! 与 [`crate::overlays::OverlayHost`] 决定，运行时按 `effective_order` 逐项组装 [`OverlayPaintItem`] 交给
//! [`paint_overlay_layer`]。
//!
//! 规则：
//! - scrim 用 `color.bg.scrim` 覆盖全视口（绘制在对应模态内容之下）；指针拦截由运行时按 `background_inert`
//!   与 `pointer_target` 路由，不依赖 GPUI 命中；
//! - 弹出层按定位结果 `rect` 绝对定位到窗口坐标（不受普通祖先裁剪），表面用 elevation 配对（overlay 用于
//!   Popup/Tooltip/Toast、modal 用于 Modal）：配对背景、边框（`border.1` 线宽）、圆角（Popup/Modal/Toast 取
//!   `radius.5` 12dp、Tooltip 取 `radius.3` 6dp）与外阴影都走 [`crate::elevation::resolve`] 与既有物理像素
//!   口径；内容子树 lowering 后按 `paint_scene` 绘制（不被普通祖先 clip），内容自身 clip/滚动按内容容器；
//! - 进场/退场进度 `progress`（0..=1，来自接线的 TransitionRuntime；减少动态效果恒为 1）驱动 wrapper 整体
//!   透明度与向下位移（进度 0 时下移 `offset`），除减少动态效果或槽位用尽外立即完成；Closing 期间仍绘制但
//!   运行时不会把输入路由给它；
//! - Toast 项：表面 elevation.overlay + 消息文本（纯文本、完整换行不省略）+ 可选动作标签与关闭按钮「×」；
//!   按钮命中矩形由 [`crate::overlays_wiring::toast_action_rect`]/[`toast_close_rect`] 给出（与绘制同一口径）；
//! - 文本全部经 `render_text_scene` 逐簇塑形/绘制（与公开 Text 场景同一管线）；本模块不新造字体/颜色值。

mod content;
mod layer;
mod surface;

#[allow(clippy::wildcard_imports)]
pub(crate) use content::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use layer::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use surface::*;

use crate::geometry::{Point, Rect};
use crate::overlays::ToastInfo;
use crate::runtime::{OverlayContentScene, ToastPaintState};

/// Tooltip 文本的最大宽度（dp；超出换行；完整显示不省略）。
pub(crate) const TOOLTIP_MAX_WIDTH_DP: f64 = 320.0;
/// 浮层表面圆角（radius.5 = 12dp，dp 数值）。
const SURFACE_RADIUS_DP: f64 = 12.0;
/// Tooltip 表面圆角（radius.3 = 6dp，dp 数值）。
const TOOLTIP_RADIUS_DP: f64 = 6.0;

/// 浮层表面外观等级。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlaySurface {
    /// 非模态浮层/Tooltip 使用 `elevation.overlay`（Tooltip 在绘制时改用更小圆角）。
    Overlay,
    /// 模态使用 `elevation.modal`。
    Modal,
}

/// 浮层内容种类（绘制项）。
pub(crate) enum OverlayPaintKind<'a> {
    /// Popup/Modal 的内容场景（运行时 RuntimeHook 挂载管线已 lowering/布局：laid 树、状态层、文本项、焦点环）。
    Content {
        /// 运行时产出的该浮层内容 laid 场景（按声明键；内容内交互目标与状态层/焦点环与基础树同一管线）。
        scene: &'a OverlayContentScene,
    },
    /// Tooltip 的纯文本。
    Tooltip {
        /// 提示文本。
        text: &'a str,
    },
    /// 单条 Toast（表面 + 消息 + 可选动作/关闭按钮；按钮状态层与焦点环）。
    Toast {
        /// Toast 快照（消息/tone/动作标签/关闭按钮）。
        info: ToastInfo,
        /// 动作/关闭按钮的 hover/pressed/focus 绘制状态（运行时按指针与焦点模型给出）。
        state: ToastPaintState,
    },
}

/// 一项要绘制的浮层层内容（由运行时按 `OverlayHost::effective_order` 组装）。
pub(crate) struct OverlayPaintItem<'a> {
    /// 声明键（诊断用；绘制不消费，保留给失败产物/后续调试）。
    #[allow(dead_code)]
    pub key: crate::overlays::OverlayKey,
    /// 最终窗口矩形（dp；Toast 项为堆叠布局矩形）。
    pub rect: Rect,
    /// 过渡进度 0..=1（0 完全透明并下移 offset，1 完全显示）。
    pub progress: f32,
    /// 未完成时的位移（dp，向下为正）。
    pub offset: Point,
    /// 是否在该项之下绘制模态 scrim（Modal 条目为 true）。
    pub scrim: bool,
    /// 表面等级。
    pub surface: OverlaySurface,
    /// 内容种类。
    pub kind: OverlayPaintKind<'a>,
}
