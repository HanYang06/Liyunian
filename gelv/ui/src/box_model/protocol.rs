//! Box 测量与排布协议：尺寸规则、约束与结果值对象、叶测量扩展点、子项排列钩子与 Fill 分配。

use super::{Box, LaidOutBox, LayoutContext, Length, Rect, Size, Token, finite_len};

/// 宽度/高度规则。
///
/// 枚举标 `non_exhaustive`，后续只增变体不改既有变体含义。
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum SizeRule {
    /// 固定逻辑长度，来自长度 token（如 `SPACE_10`、`CONTROL_LG`）。
    Fixed(Token<Length>),
    /// 按内容固有尺寸收缩；有限宽度下内容可换行或由子布局自行收窄。
    Hug,
    /// 沿父布局对应轴争取剩余空间；权重是正整数相对比例，不是长度。
    Fill(FillWeight),
}

impl SizeRule {
    /// 用长度 token 构造固定尺寸规则。
    #[must_use]
    pub const fn fixed(length: Token<Length>) -> Self {
        Self::Fixed(length)
    }

    /// 构造 Hug 规则：按内容固有尺寸收缩。
    #[must_use]
    pub const fn hug() -> Self {
        Self::Hug
    }

    /// 构造 Fill 规则：按权重参与父布局剩余空间分配。
    #[must_use]
    pub const fn fill(weight: FillWeight) -> Self {
        Self::Fill(weight)
    }
}

/// Fill 权重：正整数相对比例。
///
/// 权重只表示同一容器内 Fill 子项之间的相对比例，不是像素、百分比或长度；0 归一为 1。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FillWeight(u32);

impl FillWeight {
    /// 权重 1。
    pub const ONE: Self = Self(1);
    /// 权重 2。
    pub const TWO: Self = Self(2);
    /// 权重 3。
    pub const THREE: Self = Self(3);

    /// 用正整数构造权重；0 归一为 1（权重至少为 1）。
    #[must_use]
    pub const fn new(weight: u32) -> Self {
        if weight == 0 { Self(1) } else { Self(weight) }
    }

    /// 权重数值（>= 1）。
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl Default for FillWeight {
    fn default() -> Self {
        Self::ONE
    }
}

/// 测量约束（dp）：下界、上界与父布局当前可提供的可用尺寸。
///
/// `min_*` 是有限非负数；`max_*` 可无限（如滚动内容的无约束轴）；`available_*` 是父布局当前实际
/// 可提供的空间（有限或无限），Hug 内容换行以 `min(max_*, available_*)` 为界。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraints {
    /// 最小宽度下界（dp，>= 0）。
    pub min_width: f64,
    /// 最大宽度上界（dp，>= min_width；可为 `f64::INFINITY` 表示无上界）。
    pub max_width: f64,
    /// 最小高度下界（dp，>= 0）。
    pub min_height: f64,
    /// 最大高度上界（dp，>= min_height；可为 `f64::INFINITY` 表示无上界）。
    pub max_height: f64,
    /// 父布局当前可提供的宽度（dp，>= 0，可无限）。
    pub available_width: f64,
    /// 父布局当前可提供的高度（dp，>= 0，可无限）。
    pub available_height: f64,
}

/// 固有宽度信息（dp）：内容自然宽度与不可断行时的最小宽度。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IntrinsicSize {
    /// 最小内容宽度（min-content：不可断行的最宽片段），dp。
    pub min_width: f64,
    /// 最大内容宽度（max-content：单行/不换行时的自然宽度），dp。
    pub max_width: f64,
}

/// 溢出与布局诊断：超出约束上限或可用空间的量（dp，>= 0）与无界 Fill 诊断。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Overflow {
    /// 水平方向超出约束上限或可用空间的量（dp，>= 0）。
    pub width: f64,
    /// 垂直方向超出约束上限或可用空间的量（dp，>= 0）。
    pub height: f64,
    /// 是否在无确定可用空间的轴上请求了 Fill（布局诊断；此时不猜尺寸，按内容 Hug 回退）。
    pub unbounded_fill: bool,
}

impl Overflow {
    /// 合并两份诊断，取各方向的最大溢出量并保留无界 Fill 标记。
    pub(super) fn merge(self, other: Self) -> Self {
        Self {
            width: self.width.max(other.width),
            height: self.height.max(other.height),
            unbounded_fill: self.unbounded_fill || other.unbounded_fill,
        }
    }
}

/// 测量阶段的结果：border box 尺寸、基线、固有宽度与溢出（dp）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureResult {
    /// 对外报告的 border box 尺寸。
    pub size: Size,
    /// 基线相对 border box 顶边的距离（dp）；没有内容基线时为 `size.height`（border box 底边）。
    pub baseline: f64,
    /// `baseline` 是否来自内容；`false` 表示只是 border box 底边的回退基线。
    pub has_baseline: bool,
    /// 固有宽度信息（border box 坐标）。
    pub intrinsic: IntrinsicSize,
    /// 溢出与布局诊断。
    pub overflow: Overflow,
}

/// 叶内容（文本、图片等）的测量回调，由排版层或资源层实现。
///
/// 这是原语层扩展点，不是页面样式入口。`constraints` 描述**内容区**的约束（已扣掉本盒的 border 与
/// padding，坐标与尺寸都是逻辑单位 dp）。回调必须是纯函数：同一内容、约束、样式与字体资产下返回
/// 同一结果；不读最终坐标或兄弟，不产生副作用，不做 IO，不依赖时间或全局状态。
///
/// 返回值约定：`size` 是内容尺寸（不含本盒 border/padding）；`baseline` 相对内容区顶边，
/// `has_baseline` 为 `false` 表示没有内容基线（Box 会退到 border box 底边）；`intrinsic` 是内容
/// 固有宽度（Hug 与 Grid Auto 列消费）；`overflow` 报告内容自身无法满足约束时的溢出量。
/// 回调必须返回有限、非负的尺寸；Box 会把非有限值夹为 0 后再参与布局。
pub trait LeafMeasure: Send + Sync {
    /// 在给定内容区约束下测量内容。
    fn measure(&self, constraints: Constraints) -> MeasureResult;
}

/// 子项排列协议的测量结果（内容区坐标，不含本盒 padding/border）。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ChildMeasure {
    /// 子项整体占据的内容区尺寸。
    pub(crate) size: Size,
    /// 相对内容区顶边的基线；`None` 表示没有内容基线。
    pub(crate) baseline: Option<f64>,
    /// 内容区固有宽度。
    pub(crate) intrinsic: IntrinsicSize,
    /// 内容区溢出与诊断。
    pub(crate) overflow: Overflow,
}

/// 子项排列协议钩子：由布局原语（下一任务的 HStack / VStack / Grid）实现并挂到 [`Box`] 上。
///
/// 没有钩子时 Box 使用默认的显式定位模式（子项按 `.offset` / `.out_of_flow` 或 content 原点放置）。
/// `measure` 在给定内容区约束下测量整组子项；`arrange` 在最终内容区矩形内排布并按绘制顺序返回
/// 全部子项（含出流子项，出流子项可用 `arrange_positioned_child` 复用协议定位）。两个方法都必须是
/// 纯函数：不读坐标/兄弟、不产生副作用、同输入同结果；子项测量经 `measure_box`，最终排布经
/// `arrange_box`，Fill 主轴分配经 `allocate_fill`。
pub(crate) trait ChildLayout: Send + Sync {
    /// 在内容区约束下测量整组子项。
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure;
    /// 在最终内容区矩形内排布子项；`inherited_clip` 是本盒的有效裁剪（已含本盒 clip）。
    fn arrange(
        &self,
        children: &[Box],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox>;
}

/// Fill 主轴分配请求（crate 内协议）：一个 Fill 子项的权重与 min/max 边界。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FillRequest {
    /// 相对权重（>= 1；0 归一为 1）。
    pub(crate) weight: u32,
    /// 最小长度（dp，非负）。
    pub(crate) min: f64,
    /// 最大长度（dp，>= min；可无限）。
    pub(crate) max: f64,
}

/// Fill 主轴分配结果：每个请求的最终长度与溢出量。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FillAllocation {
    /// 与请求一一对应的最终长度（dp）。
    pub(crate) sizes: Vec<f64>,
    /// 所有最小尺寸之和超出可用空间的量（dp，>= 0）。
    pub(crate) overflow: f64,
}

/// 按权重分配 Fill 子项的主轴剩余空间：夹进 min/max 后把被夹掉的余量重新分给仍需空间的项，
/// 直到稳定；已有分配不低于最小值的项不再参与后续轮次；所有项都到最小仍放不下时保留最小
/// 并返回可检测的溢出量（见 layout-responsive.md §4.2）。
///
/// `available` 必须有限（无界轴上不要请求 Fill，否则调用方应先报 `unbounded_fill` 诊断）；
/// 非有限或负的 `available` 按 0 处理。请求的 `min` 清洗为非负有限值，`max` 至少等于 `min`。
pub(crate) fn allocate_fill(available: f64, requests: &[FillRequest]) -> FillAllocation {
    let available = if available.is_finite() && available > 0.0 {
        available
    } else {
        0.0
    };
    let requests: Vec<FillRequest> = requests
        .iter()
        .map(|request| {
            let min = finite_len(request.min);
            let max = if request.max.is_nan() {
                min
            } else {
                request.max.max(min)
            };
            FillRequest {
                weight: request.weight.max(1),
                min,
                max,
            }
        })
        .collect();
    let mut sizes = vec![0.0_f64; requests.len()];
    let mut active: Vec<usize> = (0..requests.len()).collect();
    let mut remaining = available;
    while !active.is_empty() {
        let total_weight: u64 = active
            .iter()
            .map(|&index| u64::from(requests[index].weight))
            .sum();
        if total_weight == 0 {
            break;
        }
        let total_weight_f64 = total_weight as f64;
        let mut clamped: Vec<usize> = Vec::new();
        for &index in &active {
            let request = requests[index];
            let share = remaining * f64::from(request.weight) / total_weight_f64;
            if share < request.min {
                sizes[index] = request.min;
                clamped.push(index);
            } else if share > request.max {
                sizes[index] = request.max;
                clamped.push(index);
            } else {
                sizes[index] = share;
            }
        }
        if clamped.is_empty() {
            break;
        }
        for index in clamped {
            remaining -= sizes[index];
            active.retain(|&other| other != index);
        }
        if remaining < 0.0 {
            remaining = 0.0;
        }
    }
    let total: f64 = sizes.iter().sum();
    let overflow = (total - available).max(0.0);
    FillAllocation {
        sizes: sizes.into_iter().map(finite_len).collect(),
        overflow: finite_len(overflow),
    }
}
