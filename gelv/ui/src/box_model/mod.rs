//! Box：格律唯一的一等几何单位与公开测量/排布协议。
//!
//! 公开 API 只接受类型化 token 句柄（`Token<Color>` / `Token<Length>`）、闭集尺寸规则 [`SizeRule`]、
//! 闭集四边外边距 [`Margin`]、公开协议值对象与叶内容测量扩展点 [`LeafMeasure`]；不接受裸颜色、
//! 裸 padding、裸圆角、裸坐标或任何裸数字（样式入口传错在编译期失败，见 `tests/ui/`）。
//!
//! 本模块包含：
//! - 测量/排布协议：[`Constraints`]、[`MeasureResult`]、[`IntrinsicSize`]、[`Overflow`]；
//! - 叶内容测量扩展点 [`LeafMeasure`]（文本等内容的测量由排版层提供，Box 只消费结果）；
//! - 排布结果 [`LaidOutBox`] 与 [`BoxGeometry`]（border/padding/content box、clip、有效裁剪、命中矩形、
//!   基线与溢出）；
//! - 几何入口 [`Box::measure`]（纯测量）、[`Box::layout`]（从视口开始排布，不依赖 GPUI）与
//!   [`LaidOutBox::hit_test`]（用同一份最终矩形做命中测试）；
//! - 子项排列协议钩子 `ChildLayout`（crate 私有）与 Fill 主轴分配 `allocate_fill`（crate 私有），
//!   供下一任务的 HStack / VStack / Grid 原语只依赖本协议实现。
//!
//! 尺寸规则：`Fixed(token)` 固定长度；`Hug` 按内容固有尺寸收缩，有限宽度下由内容（文本换行或子布局）
//! 自行收窄；`Fill(weight)` 沿父布局对应轴争取剩余空间，权重只是正整数相对比例。min/max 与所有规则
//! 同时生效，先得到提议尺寸再夹进区间；夹取后仍放不下最小尺寸时保留最小并报告 [`Overflow`]。
//! 未指定宽高的盒子在非根位置为 0，根盒子在 [`Box::layout`] 里铺满有效 dp 视口（保留首段语义）。
//!
//! 几何约定：border box 从 `(x, y)` 起算；padding box 是 border box 四边内缩边框宽度；content box
//! 再四边内缩 padding。`padding` 与 `border` 四边等宽；`margin` 四边可不同、不参与背景/裁剪/命中，
//! 只参与父布局空间与子项定位。`.offset(x, y)` 保留首段语义：相对父项 **content box 原点** 的显式
//! 出流定位；`.out_of_flow(x, y)` 是 box-model §6 的出流入口，相对包含盒 **padding box 原点** 定位。
//! 两者都不参与兄弟测量/排布、不进入父盒 Hug 尺寸与基线；区别与适用场合见 `gelv/ui/README.md` §5/§9。
//! 圆角只作用在盒子自己的背景与边框上，不改变矩形裁剪与命中范围（见 box-model.md §2、§5）。
//! `.elevation(Token<Elevation>)` 按 elevation.md §2–§5 统一应用语义等级的配对表面、可选边界与
//! 外阴影：边框颜色与背景色由等级配对决定（不允许组件把 modal 阴影与别的 surface 乱配），阴影
//! 由适配层画在 border box 之外，不进入布局、命中、滚动范围或绘制顺序。

use std::fmt;
use std::sync::Arc;

use gelv_token::{Color, Elevation, Length, Token};

use crate::contract::LayoutContext;
use crate::elevation;
use crate::geometry::{Point, Rect, Size};
use crate::motion::Activity;
use crate::theme::Theme;

mod arrange;
mod box_primitive;
mod elevation_paint;
mod geometry;
mod hit_test;
mod margin;
mod measure;
mod protocol;
#[cfg(test)]
mod tests;

pub(crate) use arrange::{arrange_box, arrange_positioned_child};
pub use box_primitive::Box;
pub(crate) use elevation_paint::BoxPaint;
pub use geometry::{BoxGeometry, LaidOutBox};
pub use margin::Margin;
pub(crate) use margin::{Edges, LengthValue};
pub(crate) use measure::{free_child_constraints, layout, measure_box};
pub(crate) use protocol::{ChildLayout, ChildMeasure, FillRequest, allocate_fill};
pub use protocol::{
    Constraints, FillWeight, IntrinsicSize, LeafMeasure, MeasureResult, Overflow, SizeRule,
};

/// 非负有限长度；非有限或负值夹到 0（布局层计算出的长度与测量回调的返回值）。
fn sanitize_length(dp: f64) -> f64 {
    if dp.is_finite() { dp.max(0.0) } else { 0.0 }
}

/// 已解析的可用尺寸：NaN 与负值归 0，保留正无穷表示无界。
fn sanitize_available(value: f64) -> f64 {
    if value.is_nan() || value < 0.0 {
        0.0
    } else {
        value
    }
}

/// 把有限测量结果夹成非负有限值。
fn finite_len(value: f64) -> f64 {
    sanitize_length(value)
}

/// 把值夹进 `[min, max]`；非有限提议值按 `min` 处理；要求 `min <= max` 且 `min` 有限。
fn clamp_to(value: f64, min: f64, max: f64) -> f64 {
    let value = if value.is_nan() { min } else { value };
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// 测量回调返回的尺寸/溢出清洗：非有限与负值归 0。
fn sanitize_size(size: Size) -> Size {
    Size::new(finite_len(size.width), finite_len(size.height))
}

/// 清洗测量回调返回的溢出诊断。
fn sanitize_overflow(overflow: Overflow) -> Overflow {
    Overflow {
        width: finite_len(overflow.width),
        height: finite_len(overflow.height),
        unbounded_fill: overflow.unbounded_fill,
    }
}
