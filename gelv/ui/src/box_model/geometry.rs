//! 排布几何类型：BoxGeometry 与 LaidOutBox（绘制参数随子树携带）。

use super::{BoxPaint, Overflow, Rect};

/// 排布后的盒子几何（dp）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxGeometry {
    /// 对外报告的主矩形（含边框与内距）。
    pub border_box: Rect,
    /// 边框以内的矩形；裁剪沿它的边界生效。
    pub padding_box: Rect,
    /// 子项排布的原点所在矩形。
    pub content_box: Rect,
    /// 本盒开启裁剪时的裁剪矩形（等于 padding box）；未开启为 `None`。
    pub clip_rect: Option<Rect>,
    /// 本盒及其子树受到的有效裁剪（祖先裁剪与本盒 clip 的交集，dp）；`None` 表示不裁剪。
    pub effective_clip: Option<Rect>,
    /// 本盒自身的命中矩形：border box 与祖先有效裁剪的交集。
    ///
    /// 不含本盒自己的 clip（clip 只裁子项与子树绘制）；圆角不缩小命中范围；margin 不属于命中区域。
    pub hit_rect: Rect,
    /// 基线相对窗口原点的绝对 y 坐标（dp）；没有内容基线时为 border box 底边。
    pub baseline: f64,
    /// 基线是否来自内容（否则是 border box 底边回退）。
    pub has_baseline: bool,
    /// 测量阶段的溢出与布局诊断。
    pub overflow: Overflow,
}

/// 排布后的 Box 子树：几何、绘制参数与子项。
#[derive(Clone, Debug, Default)]
pub struct LaidOutBox {
    /// 本盒的几何（border/padding/content box、clip、有效裁剪、命中矩形、基线与溢出）。
    pub geometry: BoxGeometry,
    /// 子项（按加入顺序；绘制与命中共用这一份最终结果）。
    pub children: Vec<LaidOutBox>,
    /// 本盒的绘制参数（crate 内）。
    pub(crate) paint: BoxPaint,
}
