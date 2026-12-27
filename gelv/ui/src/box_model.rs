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

/// 长度来源：公开入口只接受 token；布局层计算出的长度走 crate 内构造。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum LengthValue {
    /// 缺省值 0。
    #[default]
    Zero,
    /// 来自主题的长度 token。
    Token(Token<Length>),
    /// 布局层计算出的非负长度（dp）。
    Computed(f64),
}

impl LengthValue {
    /// 在布局上下文里解析成非负 dp（布局原语复用同一解析规则）。
    pub(crate) fn resolved(self, ctx: &LayoutContext<'_>) -> f64 {
        match self {
            Self::Zero => 0.0,
            Self::Token(token) => finite_len(ctx.length_dp(token)),
            Self::Computed(dp) => sanitize_length(dp),
        }
    }
}

/// 四边外边距：每边来自间距 token（缺省 0，v0 不允许负值）。
///
/// margin 参与父布局的空间计算，但不在盒内绘制背景，也不被命中测试当作盒内区域；
/// 同层 margin 不合并（见 box-model.md §2.3）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margin {
    top: LengthValue,
    right: LengthValue,
    bottom: LengthValue,
    left: LengthValue,
}

impl Margin {
    /// 四边等宽外边距。
    #[must_use]
    pub const fn all(space: Token<Length>) -> Self {
        Self {
            top: LengthValue::Token(space),
            right: LengthValue::Token(space),
            bottom: LengthValue::Token(space),
            left: LengthValue::Token(space),
        }
    }

    /// 水平（左、右）与垂直（上、下）外边距。
    #[must_use]
    pub const fn xy(horizontal: Token<Length>, vertical: Token<Length>) -> Self {
        Self {
            top: LengthValue::Token(vertical),
            right: LengthValue::Token(horizontal),
            bottom: LengthValue::Token(vertical),
            left: LengthValue::Token(horizontal),
        }
    }

    /// 上、右、下、左四边外边距。
    #[must_use]
    pub const fn new(
        top: Token<Length>,
        right: Token<Length>,
        bottom: Token<Length>,
        left: Token<Length>,
    ) -> Self {
        Self {
            top: LengthValue::Token(top),
            right: LengthValue::Token(right),
            bottom: LengthValue::Token(bottom),
            left: LengthValue::Token(left),
        }
    }

    /// 解析成四边 dp（非负；布局原语复用同一解析规则）。
    pub(crate) fn resolve(self, ctx: &LayoutContext<'_>) -> Edges {
        Edges {
            top: self.top.resolved(ctx),
            right: self.right.resolved(ctx),
            bottom: self.bottom.resolved(ctx),
            left: self.left.resolved(ctx),
        }
    }
}

/// 解析后的四边长度（dp，非负）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Edges {
    /// 上边。
    pub(crate) top: f64,
    /// 右边。
    pub(crate) right: f64,
    /// 下边。
    pub(crate) bottom: f64,
    /// 左边。
    pub(crate) left: f64,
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
    fn merge(self, other: Self) -> Self {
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

/// 格律的 Box 原语（构造器；不是 `std::boxed::Box`）。
///
/// 构造说“它是什么”，链式方法说“它怎样”；所有视觉与几何参数都来自 token 句柄或闭集类型：
///
/// ```
/// use gelv_ui::box_model::{FillWeight, Margin};
/// use gelv_ui::{Box, SizeRule, tokens};
///
/// let card = Box::new()
///     .width(SizeRule::fill(FillWeight::ONE))
///     .height(SizeRule::hug())
///     .min_width(tokens::SPACE_8)
///     .max_width(tokens::SPACE_10)
///     .margin(Margin::xy(tokens::SPACE_3, tokens::SPACE_0))
///     .padding(tokens::SPACE_4)
///     .background(tokens::BG_SURFACE)
///     .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
///     .radius(tokens::RADIUS_5)
///     .clip(true)
///     .child(Box::new().background(tokens::ACCENT_DEFAULT));
/// let _ = card;
/// ```
///
/// 几何约定：border box 从父布局给的 `(x, y)` 起算；padding box 是 border box 四边内缩边框宽度；
/// content box 再四边内缩 padding。流内子项以父项 content box 原点加 margin 左上定位；`.offset` 相对
/// 父项 content box 原点，`.out_of_flow` 相对父项 padding box 原点，二者都是出流子项。根盒子在
/// [`Box::layout`] 里未指定宽高时铺满视口（有效 dp 尺寸）；其余盒子未指定宽高时为 0。
#[derive(Clone, Default)]
pub struct Box {
    pub(crate) width: Option<SizeRule>,
    pub(crate) height: Option<SizeRule>,
    pub(crate) min_width: LengthValue,
    pub(crate) max_width: Option<LengthValue>,
    pub(crate) min_height: LengthValue,
    pub(crate) max_height: Option<LengthValue>,
    pub(crate) margin: Margin,
    pub(crate) padding: Option<Token<Length>>,
    pub(crate) background: Option<Token<Color>>,
    pub(crate) border_color: Option<Token<Color>>,
    pub(crate) elevation: Option<Token<Elevation>>,
    pub(crate) border_width: Option<Token<Length>>,
    pub(crate) radius: Option<Token<Length>>,
    pub(crate) clip: bool,
    pub(crate) offset: Option<(Token<Length>, Token<Length>)>,
    pub(crate) out_of_flow: Option<(Token<Length>, Token<Length>)>,
    pub(crate) content: Option<Arc<dyn LeafMeasure>>,
    pub(crate) layout: Option<Arc<dyn ChildLayout>>,
    pub(crate) activity: Option<Activity>,
    pub(crate) children: Vec<Box>,
}

/// 手写 Debug：叶内容与子项排列钩子只报告是否存在（它们不要求 `Debug`）。
impl fmt::Debug for Box {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Box")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("min_width", &self.min_width)
            .field("max_width", &self.max_width)
            .field("min_height", &self.min_height)
            .field("max_height", &self.max_height)
            .field("margin", &self.margin)
            .field("padding", &self.padding)
            .field("background", &self.background)
            .field("border_color", &self.border_color)
            .field("elevation", &self.elevation)
            .field("border_width", &self.border_width)
            .field("radius", &self.radius)
            .field("clip", &self.clip)
            .field("offset", &self.offset)
            .field("out_of_flow", &self.out_of_flow)
            .field("content", &self.content.is_some())
            .field("layout", &self.layout.is_some())
            .field("activity", &self.activity)
            .field("children", &self.children)
            .finish()
    }
}

impl Box {
    /// 创建一个空白盒子（无背景、无边框、无内距、外边距 0、不裁剪、子项为空）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置宽度规则（`Fixed` / `Hug` / `Fill`）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = Some(rule);
        self
    }

    /// 设置高度规则（`Fixed` / `Hug` / `Fill`）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = Some(rule);
        self
    }

    /// 设置最小宽度约束（来自长度 token；与所有尺寸规则同时生效）。
    #[must_use]
    pub fn min_width(mut self, length: Token<Length>) -> Self {
        self.min_width = LengthValue::Token(length);
        self
    }

    /// 设置最大宽度约束（来自长度 token；与所有尺寸规则同时生效）。
    #[must_use]
    pub fn max_width(mut self, length: Token<Length>) -> Self {
        self.max_width = Some(LengthValue::Token(length));
        self
    }

    /// 设置最小高度约束（来自长度 token；与所有尺寸规则同时生效）。
    #[must_use]
    pub fn min_height(mut self, length: Token<Length>) -> Self {
        self.min_height = LengthValue::Token(length);
        self
    }

    /// 设置最大高度约束（来自长度 token；与所有尺寸规则同时生效）。
    #[must_use]
    pub fn max_height(mut self, length: Token<Length>) -> Self {
        self.max_height = Some(LengthValue::Token(length));
        self
    }

    /// 设置布局层计算出的最小宽度（dp，非负；不经过 token，供布局原语使用）。
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn min_width_dp(mut self, dp: f64) -> Self {
        self.min_width = LengthValue::Computed(sanitize_length(dp));
        self
    }

    /// 设置布局层计算出的最大宽度（dp，非负；不经过 token，供布局原语使用）。
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn max_width_dp(mut self, dp: f64) -> Self {
        self.max_width = Some(LengthValue::Computed(sanitize_length(dp)));
        self
    }

    /// 设置布局层计算出的最小高度（dp，非负；不经过 token，供布局原语使用）。
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn min_height_dp(mut self, dp: f64) -> Self {
        self.min_height = LengthValue::Computed(sanitize_length(dp));
        self
    }

    /// 设置布局层计算出的最大高度（dp，非负；不经过 token，供布局原语使用）。
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn max_height_dp(mut self, dp: f64) -> Self {
        self.max_height = Some(LengthValue::Computed(sanitize_length(dp)));
        self
    }

    /// 设置四边等宽的内边距（来自间距 token）。
    #[must_use]
    pub fn padding(mut self, space: Token<Length>) -> Self {
        self.padding = Some(space);
        self
    }

    /// 设置四边外边距（每边来自间距 token；缺省 0，v0 不允许负值）。
    #[must_use]
    pub fn margin(mut self, margin: Margin) -> Self {
        self.margin = margin;
        self
    }

    /// 设置背景色（来自语义颜色 token，如 `tokens::BG_SURFACE`）。
    #[must_use]
    pub fn background(mut self, color: Token<Color>) -> Self {
        self.background = Some(color);
        self
    }

    /// 设置边框：颜色与线宽都必须是 token 句柄（线宽如 `tokens::BORDER_1`）。
    ///
    /// v0 只支持四边等宽；一次给出颜色与线宽，避免“只有颜色没线宽”或反之的半状态。
    #[must_use]
    pub fn border(mut self, color: Token<Color>, width: Token<Length>) -> Self {
        self.border_color = Some(color);
        self.border_width = Some(width);
        self
    }

    /// 按语义抬升等级统一应用配对表面、可选边界与外阴影（`elevation.flat/raised/overlay/modal`）。
    ///
    /// - 背景与边框颜色来自等级 token 的配对角色（`color.bg.*` 与可选 `color.border.*`），不再使用
    ///   `.background` / `.border` 的颜色；组件不能把 `elevation.modal` 的阴影与别的表面背景乱配。
    /// - 等级带边界时，边框线宽按 Box 的 border token 规则取：优先用 `.border(color, width)` 里的
    ///   线宽 token，未配置时取 `border.1`（1dp）；等级不带边界（flat）时不画边框、线宽为 0。
    /// - 阴影画在 border box 之外，遵守本盒圆角；不被本盒 `clip` 裁掉，但会被祖先的矩形 clip 裁掉。
    /// - 不改变 border box 尺寸、位置、命中矩形、滚动范围与绘制顺序；外层布局尺寸与未加 elevation 时
    ///   相同。配对边框按 Box 盒模型规则参与内容内缩（与 `.border` 一致），因此内容区会按边框宽度收窄；
    ///   Hug 尺寸也按 Box 规则包含边框。
    /// - 同一盒多次调用时最后一次生效；边界的省略不改变本盒的 `radius`。
    #[must_use]
    pub fn elevation(mut self, elevation: Token<Elevation>) -> Self {
        self.elevation = Some(elevation);
        self
    }

    /// 设置圆角半径 token；绘制前夹到 `min(宽, 高) / 2`，`RADIUS_FULL` 因此是完全圆。
    ///
    /// 圆角只作用在本盒的背景、边框与阴影上，不改变矩形裁剪与命中范围。
    #[must_use]
    pub fn radius(mut self, radius: Token<Length>) -> Self {
        self.radius = Some(radius);
        self
    }

    /// 是否把子项裁剪到本盒的 padding box 矩形边界（同时影响绘制与命中）。
    ///
    /// 裁剪是矩形的：不切圆角，也不改变布局尺寸或本盒自己的命中范围（见 box-model §5）。
    #[must_use]
    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// 显式偏移（两个长度 token），保留首段语义：相对父项 **content box 原点**，作为出流子项定位。
    ///
    /// 带 `offset` 的子项不参与兄弟测量/排布，不进入父盒 Hug 尺寸与基线；它在绘制顺序中的位置不变。
    /// 需要 box-model §6 的 padding box 基准时用 [`Box::out_of_flow`]。
    #[must_use]
    pub fn offset(mut self, x: Token<Length>, y: Token<Length>) -> Self {
        self.offset = Some((x, y));
        self
    }

    /// box-model §6 的出流子项入口：相对包含盒 **padding box 原点** 偏移（两个长度 token）。
    ///
    /// 出流子项不参与兄弟测量/排布，不进入父盒 Hug 尺寸、固有宽度与基线；仍按加入顺序绘制，
    /// 命中与裁剪遵循同一份最终矩形。浮层、装饰性覆盖与 §6 场景用它；同时设置时优先于 `offset`。
    #[must_use]
    pub fn out_of_flow(mut self, x: Token<Length>, y: Token<Length>) -> Self {
        self.out_of_flow = Some((x, y));
        self
    }

    /// 给盒子挂上叶内容测量回调（文本等内容的测量由排版层提供，布局只消费结果）。
    ///
    /// 回调是原语层扩展点（见 [`LeafMeasure`]），不是样式入口；它要求 `Send + Sync + 'static`，
    /// 以便盒子可跨线程持有与克隆。
    #[must_use]
    pub fn content(mut self, content: Arc<dyn LeafMeasure>) -> Self {
        self.content = Some(content);
        self
    }

    /// 声明运行时驱动的活动指示动画（[`Activity`]）：盒子在布局后成为一个动画绘制项，相位由运行时按注入
    /// 时钟与 `ProgressLoop` token 计算，适配层据此在盒子矩形内叠加绘制；不改变布局、命中、语义或滚动范围。
    ///
    /// 减少动态效果下相位固定为 0（静态忙碌表达），且不请求动画帧；空闲（没有活动指示）时也不产生帧。
    #[must_use]
    pub fn activity(mut self, activity: Activity) -> Self {
        self.activity = Some(activity);
        self
    }

    /// 追加一个子盒（绘制顺序：先父项背景/边框，再按加入顺序绘制子项；命中按逆序取最上层）。
    #[must_use]
    pub fn child(mut self, child: Box) -> Self {
        self.children.push(child);
        self
    }

    /// 追加一组子盒。
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Box>) -> Self {
        self.children.extend(children);
        self
    }

    /// 在给定约束下做纯测量：不读坐标、不读兄弟、不产生副作用；同一输入同一结果。
    ///
    /// 把主题与约束显式交进来（没有全局主题）。未指定宽高的非根盒子按 0 测量；根语境的默认铺满视口
    /// 由 [`Box::layout`] 处理。
    #[must_use]
    pub fn measure(&self, theme: &Theme, constraints: Constraints) -> MeasureResult {
        let ctx = LayoutContext::new(theme, Size::default());
        measure_box(self, constraints, &ctx)
    }

    /// 用主题与有效 dp 视口对场景求一次完整的纯几何排布（不依赖 GPUI、不读文件）。
    ///
    /// 根盒子从 `(0, 0)` 起；未指定宽高时铺满视口；根盒子的 `margin` 不参与定位。其余规则与
    /// [`Box::measure`] 一致；排布结果供绘制与命中测试共用。
    #[must_use]
    pub fn layout(&self, theme: &Theme, viewport: Size) -> LaidOutBox {
        let viewport = Size::new(
            sanitize_available(viewport.width),
            sanitize_available(viewport.height),
        );
        let ctx = LayoutContext::new(theme, viewport);
        layout(self, &ctx)
    }

    /// 本盒是否是出流子项（`.offset` 或 `.out_of_flow` 任一存在）。
    pub(crate) fn is_out_of_flow(&self) -> bool {
        self.offset.is_some() || self.out_of_flow.is_some()
    }
}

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

/// 盒子绘制参数（dp 与 token 句柄）：绘制阶段统一由几何结果与它生成背景、边框、圆角与裁剪。
#[derive(Clone, Debug, Default)]
pub(crate) struct BoxPaint {
    /// 背景色 token。
    pub(crate) background: Option<Token<Color>>,
    /// 边框色 token。
    pub(crate) border_color: Option<Token<Color>>,
    /// 边框线宽（dp）。
    pub(crate) border_width: f64,
    /// 内边距（dp）。
    pub(crate) padding: f64,
    /// 夹取后的圆角（dp）。
    pub(crate) radius: f64,
    /// 解析后的语义抬升（配对表面、可选边界与阴影层）；`None` 表示未设置 elevation。
    pub(crate) elevation: Option<elevation::ResolvedElevation>,
    /// 运行时驱动的活动指示动画声明；`None` 表示静态盒子。
    pub(crate) activity: Option<Activity>,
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

impl LaidOutBox {
    /// 在最终几何上做命中测试：返回最上层（最后绘制）且包含该点的最深层盒子；没有命中返回 `None`。
    ///
    /// 命中与绘制共用同一份矩形：本盒命中矩形是 border box 与祖先有效裁剪的交集；子项若被父盒
    /// clip 裁掉，其命中矩形也已裁到父 padding box；未被裁剪的溢出子项即使在父 border box 之外
    /// 也可以命中（与绘制一致）。margin、阴影与父级圆角都不改变命中范围。
    #[must_use]
    pub fn hit_test(&self, point: Point) -> Option<&LaidOutBox> {
        // 先深入子项：未裁剪父盒的溢出子项可以画在父 border box 之外，命中必须与绘制一致。
        // 子项的 hit_rect 已包含祖先有效裁剪，因此被 clip 裁掉的部分不会命中。
        for child in self.children.iter().rev() {
            if let Some(hit) = child.hit_test(point) {
                return Some(hit);
            }
        }
        if self.geometry.hit_rect.contains(point) {
            Some(self)
        } else {
            None
        }
    }
}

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

/// 解析后的外层约束（border box 坐标，dp）。
#[derive(Clone, Copy, Debug)]
struct OuterBounds {
    /// 有效最小宽度（父下界与自身下界取大）。
    min_w: f64,
    /// 有效最大宽度（至少等于 `min_w`）。
    max_w: f64,
    /// 夹取前的请求上界（`min(父上界, 自身上界)`），用于溢出量。
    requested_max_w: f64,
    /// 有效最小高度。
    min_h: f64,
    /// 有效最大高度（至少等于 `min_h`）。
    max_h: f64,
    /// 夹取前的请求上界（高度）。
    requested_max_h: f64,
    /// 自身最小宽度（不受父约束影响，供固有宽度）。
    own_min_w: f64,
    /// 自身最大宽度（不受父约束影响，供固有宽度）。
    own_max_w: f64,
    /// 父布局可提供的宽度。
    avail_w: f64,
    /// 父布局可提供的高度。
    avail_h: f64,
}

impl OuterBounds {
    /// 合并父约束与盒子自身的 min/max；最小优先：请求上界小于下界时上界抬到下界并留下溢出量。
    fn resolve(node: &Box, constraints: Constraints, ctx: &LayoutContext<'_>) -> Self {
        let own_min_w = node.min_width.resolved(ctx);
        let own_max_w = node
            .max_width
            .map_or(f64::INFINITY, |value| value.resolved(ctx));
        let own_min_h = node.min_height.resolved(ctx);
        let own_max_h = node
            .max_height
            .map_or(f64::INFINITY, |value| value.resolved(ctx));
        let parent_min_w = if constraints.min_width.is_finite() {
            constraints.min_width.max(0.0)
        } else {
            0.0
        };
        let parent_min_h = if constraints.min_height.is_finite() {
            constraints.min_height.max(0.0)
        } else {
            0.0
        };
        let parent_max_w = if constraints.max_width.is_nan() || constraints.max_width < 0.0 {
            0.0
        } else {
            constraints.max_width
        };
        let parent_max_h = if constraints.max_height.is_nan() || constraints.max_height < 0.0 {
            0.0
        } else {
            constraints.max_height
        };
        let min_w = parent_min_w.max(own_min_w);
        let min_h = parent_min_h.max(own_min_h);
        let requested_max_w = parent_max_w.min(own_max_w);
        let requested_max_h = parent_max_h.min(own_max_h);
        Self {
            min_w,
            max_w: requested_max_w.max(min_w),
            requested_max_w,
            min_h,
            max_h: requested_max_h.max(min_h),
            requested_max_h,
            own_min_w,
            own_max_w,
            avail_w: sanitize_available(constraints.available_width),
            avail_h: sanitize_available(constraints.available_height),
        }
    }
}

/// 内容区可用尺寸（扣掉两倍 inset）；外层可用或上界无界时按同样规则推导。
fn hug_available(available: f64, max: f64, inset: f64) -> f64 {
    if available.is_infinite() && max.is_infinite() {
        f64::INFINITY
    } else {
        (available.min(max) - 2.0 * inset).max(0.0)
    }
}

/// 由外层边界推导内容区边界（扣掉两倍 border+padding）。
fn content_bounds(outer: &OuterBounds, inset: f64) -> (f64, f64, f64, f64) {
    let min_w = (outer.min_w - 2.0 * inset).max(0.0);
    let max_w = if outer.max_w.is_finite() {
        (outer.max_w - 2.0 * inset).max(min_w)
    } else {
        f64::INFINITY
    };
    let min_h = (outer.min_h - 2.0 * inset).max(0.0);
    let max_h = if outer.max_h.is_finite() {
        (outer.max_h - 2.0 * inset).max(min_h)
    } else {
        f64::INFINITY
    };
    (min_w, max_w, min_h, max_h)
}

/// 构造内容区约束（边框盒边界扣除 inset 后的 min/max，加上给定的内容可用尺寸）。
fn content_constraints(
    outer: &OuterBounds,
    inset: f64,
    available_width: f64,
    available_height: f64,
) -> Constraints {
    let (min_width, max_width, min_height, max_height) = content_bounds(outer, inset);
    Constraints {
        min_width,
        max_width,
        min_height,
        max_height,
        available_width: sanitize_available(available_width),
        available_height: sanitize_available(available_height),
    }
}

/// 流内子项与显式定位子项的自由约束：下界 0、上界无限、可提供尺寸固定为给定值。
///
/// 上界保持无限，让 Fixed 子项可以按 token 溢出父盒（由父盒报告可检测的溢出），
/// Hug 子项用 `available_*` 换行，Fill 子项用 `available_*` 填满。
pub(crate) fn free_child_constraints(available: Size) -> Constraints {
    Constraints {
        min_width: 0.0,
        max_width: f64::INFINITY,
        min_height: 0.0,
        max_height: f64::INFINITY,
        available_width: sanitize_available(available.width),
        available_height: sanitize_available(available.height),
    }
}

/// 根语境下未指定尺寸规则视作 Fill（保留“根铺满视口”的首段语义）；非根为 0。
fn effective_rule(rule: Option<SizeRule>, root: bool) -> Option<SizeRule> {
    match rule {
        None if root => Some(SizeRule::Fill(FillWeight::ONE)),
        other => other,
    }
}

/// 内容区测量结果（内容区坐标，不含本盒 border/padding）。
#[derive(Clone, Copy, Debug, Default)]
struct ContentMeasurement {
    /// 内容占据的尺寸（Hug 用）。
    extent: Size,
    /// 相对内容区顶边的基线；`None` 表示没有内容基线。
    baseline: Option<f64>,
    /// 内容固有宽度。
    intrinsic: IntrinsicSize,
    /// 内容级溢出与诊断。
    overflow: Overflow,
}

/// 测量一个盒子的内容区：叶内容回调、流内子项与子项排列钩子。
///
/// 出流子项（`.offset` / `.out_of_flow`）不在这里测量，也不计入内容区尺寸、固有宽度、基线与溢出。
fn measure_content(
    node: &Box,
    content: Constraints,
    ctx: &LayoutContext<'_>,
) -> ContentMeasurement {
    if let Some(layout) = &node.layout {
        let child = layout.measure(&node.children, content, ctx);
        let intrinsic_min = finite_len(child.intrinsic.min_width);
        let intrinsic_max = finite_len(child.intrinsic.max_width).max(intrinsic_min);
        return ContentMeasurement {
            extent: sanitize_size(child.size),
            baseline: child
                .baseline
                .filter(|value| value.is_finite())
                .map(|value| value.max(0.0)),
            intrinsic: IntrinsicSize {
                min_width: intrinsic_min,
                max_width: intrinsic_max,
            },
            overflow: sanitize_overflow(child.overflow),
        };
    }
    let mut extent = Size::default();
    let mut intrinsic_min = 0.0_f64;
    let mut intrinsic_max = 0.0_f64;
    let mut baseline: Option<f64> = None;
    let mut overflow = Overflow::default();
    if let Some(leaf) = &node.content {
        let measured = leaf.measure(content);
        let size = sanitize_size(measured.size);
        extent.width = extent.width.max(size.width);
        extent.height = extent.height.max(size.height);
        intrinsic_min = intrinsic_min.max(finite_len(measured.intrinsic.min_width));
        intrinsic_max = intrinsic_max.max(finite_len(measured.intrinsic.max_width));
        if measured.has_baseline && measured.baseline.is_finite() {
            baseline = Some(measured.baseline.max(0.0));
        }
        overflow = overflow.merge(sanitize_overflow(measured.overflow));
    }
    let child_constraints =
        free_child_constraints(Size::new(content.available_width, content.available_height));
    for child in node.children.iter().filter(|child| !child.is_out_of_flow()) {
        let measured = measure_box(child, child_constraints, ctx);
        let margins = child.margin.resolve(ctx);
        extent.width = extent
            .width
            .max(margins.left + measured.size.width + margins.right);
        extent.height = extent
            .height
            .max(margins.top + measured.size.height + margins.bottom);
        intrinsic_min =
            intrinsic_min.max(margins.left + measured.intrinsic.min_width + margins.right);
        intrinsic_max =
            intrinsic_max.max(margins.left + measured.intrinsic.max_width + margins.right);
        if baseline.is_none() && measured.has_baseline {
            baseline = Some(margins.top + measured.baseline);
        }
        overflow = overflow.merge(measured.overflow);
    }
    let intrinsic_max = intrinsic_max.max(intrinsic_min);
    ContentMeasurement {
        extent: sanitize_size(extent),
        baseline,
        intrinsic: IntrinsicSize {
            min_width: finite_len(intrinsic_min),
            max_width: finite_len(intrinsic_max),
        },
        overflow: sanitize_overflow(overflow),
    }
}

/// 盒子的固有宽度（border box，忽略父约束、遵守自身 min/max）。
fn intrinsic_width(
    width_rule: Option<SizeRule>,
    outer: &OuterBounds,
    content: &ContentMeasurement,
    inset: f64,
    ctx: &LayoutContext<'_>,
) -> IntrinsicSize {
    let (min_width, max_width) = match width_rule {
        Some(SizeRule::Fixed(token)) => {
            let fixed = clamp_to(
                finite_len(ctx.length_dp(token)),
                outer.own_min_w,
                outer.own_max_w,
            );
            (fixed, fixed)
        }
        None => {
            let zero = clamp_to(0.0, outer.own_min_w, outer.own_max_w);
            (zero, zero)
        }
        Some(SizeRule::Hug | SizeRule::Fill(_)) => {
            let content_min = content.intrinsic.min_width + 2.0 * inset;
            let content_max = (content.intrinsic.max_width + 2.0 * inset).max(content_min);
            (
                clamp_to(content_min, outer.own_min_w, outer.own_max_w),
                clamp_to(content_max, outer.own_min_w, outer.own_max_w),
            )
        }
    };
    let min_width = finite_len(min_width);
    IntrinsicSize {
        min_width,
        max_width: finite_len(max_width).max(min_width),
    }
}

/// 盒子的纯测量实现；`root` 只影响“未指定宽高”的默认规则（根铺满视口）。
#[allow(clippy::too_many_lines)]
fn measure_box_inner(
    node: &Box,
    constraints: Constraints,
    ctx: &LayoutContext<'_>,
    root: bool,
) -> MeasureResult {
    let resolved_elevation = node
        .elevation
        .map(|token| elevation::resolve(ctx.theme().snapshot(), token));
    let border_width = effective_border_width(node, resolved_elevation.as_ref(), ctx);
    let padding = finite_len(node.padding.map_or(0.0, |token| ctx.length_dp(token)));
    let inset = border_width + padding;
    let outer = OuterBounds::resolve(node, constraints, ctx);
    let mut overflow = Overflow::default();

    let width_rule = effective_rule(node.width, root);
    let width = match width_rule {
        None => clamp_to(0.0, outer.min_w, outer.max_w),
        Some(SizeRule::Fixed(token)) => {
            clamp_to(finite_len(ctx.length_dp(token)), outer.min_w, outer.max_w)
        }
        Some(SizeRule::Hug) => {
            let content = measure_content(
                node,
                content_constraints(
                    &outer,
                    inset,
                    hug_available(outer.avail_w, outer.max_w, inset),
                    hug_available(outer.avail_h, outer.max_h, inset),
                ),
                ctx,
            );
            overflow = overflow.merge(content.overflow);
            clamp_to(content.extent.width + 2.0 * inset, outer.min_w, outer.max_w)
        }
        Some(SizeRule::Fill(_)) => {
            if outer.avail_w.is_finite() {
                clamp_to(outer.avail_w, outer.min_w, outer.max_w)
            } else if outer.max_w.is_finite() {
                clamp_to(outer.max_w, outer.min_w, outer.max_w)
            } else {
                overflow.unbounded_fill = true;
                let content = measure_content(
                    node,
                    content_constraints(
                        &outer,
                        inset,
                        hug_available(outer.avail_w, outer.max_w, inset),
                        hug_available(outer.avail_h, outer.max_h, inset),
                    ),
                    ctx,
                );
                overflow = overflow.merge(content.overflow);
                clamp_to(content.extent.width + 2.0 * inset, outer.min_w, outer.max_w)
            }
        }
    };
    let width = finite_len(width);
    let content_width = (width - 2.0 * inset).max(0.0);

    let height_rule = effective_rule(node.height, root);
    let height = match height_rule {
        None => clamp_to(0.0, outer.min_h, outer.max_h),
        Some(SizeRule::Fixed(token)) => {
            clamp_to(finite_len(ctx.length_dp(token)), outer.min_h, outer.max_h)
        }
        Some(SizeRule::Hug) => {
            let content = measure_content(
                node,
                content_constraints(
                    &outer,
                    inset,
                    content_width,
                    hug_available(outer.avail_h, outer.max_h, inset),
                ),
                ctx,
            );
            overflow = overflow.merge(content.overflow);
            clamp_to(
                content.extent.height + 2.0 * inset,
                outer.min_h,
                outer.max_h,
            )
        }
        Some(SizeRule::Fill(_)) => {
            if outer.avail_h.is_finite() {
                clamp_to(outer.avail_h, outer.min_h, outer.max_h)
            } else if outer.max_h.is_finite() {
                clamp_to(outer.max_h, outer.min_h, outer.max_h)
            } else {
                overflow.unbounded_fill = true;
                let content = measure_content(
                    node,
                    content_constraints(
                        &outer,
                        inset,
                        content_width,
                        hug_available(outer.avail_h, outer.max_h, inset),
                    ),
                    ctx,
                );
                overflow = overflow.merge(content.overflow);
                clamp_to(
                    content.extent.height + 2.0 * inset,
                    outer.min_h,
                    outer.max_h,
                )
            }
        }
    };
    let height = finite_len(height);
    let content_height = (height - 2.0 * inset).max(0.0);

    let content = measure_content(
        node,
        content_constraints(&outer, inset, content_width, content_height),
        ctx,
    );
    overflow = overflow.merge(content.overflow);

    let baseline = match content.baseline {
        Some(value) => inset + value,
        None => height,
    };
    let intrinsic = intrinsic_width(width_rule, &outer, &content, inset, ctx);

    let limit_w = outer.avail_w.min(outer.requested_max_w);
    let limit_h = outer.avail_h.min(outer.requested_max_h);
    let own_overflow_w = if limit_w.is_finite() {
        (width - limit_w).max(0.0)
    } else {
        0.0
    };
    let own_overflow_h = if limit_h.is_finite() {
        (height - limit_h).max(0.0)
    } else {
        0.0
    };
    let extent_overflow_w = (content.extent.width - content_width).max(0.0);
    let extent_overflow_h = (content.extent.height - content_height).max(0.0);
    overflow.width = overflow.width.max(own_overflow_w).max(extent_overflow_w);
    overflow.height = overflow.height.max(own_overflow_h).max(extent_overflow_h);

    MeasureResult {
        size: Size::new(width, height),
        baseline,
        has_baseline: content.baseline.is_some(),
        intrinsic,
        overflow: sanitize_overflow(overflow),
    }
}

/// 纯测量一个盒子（crate 内入口，供子项排列钩子与布局原语复用）。
pub(crate) fn measure_box(
    node: &Box,
    constraints: Constraints,
    ctx: &LayoutContext<'_>,
) -> MeasureResult {
    measure_box_inner(node, constraints, ctx, false)
}

/// 对场景求几何（dp）：根从 `(0, 0)` 起，未指定宽高时铺满视口有效 dp。
pub(crate) fn layout(root: &Box, ctx: &LayoutContext<'_>) -> LaidOutBox {
    let viewport = ctx.viewport_dp();
    let viewport_width = finite_len(viewport.width);
    let viewport_height = finite_len(viewport.height);
    let constraints = Constraints {
        min_width: 0.0,
        max_width: viewport_width,
        min_height: 0.0,
        max_height: viewport_height,
        available_width: viewport_width,
        available_height: viewport_height,
    };
    let measured = measure_box_inner(root, constraints, ctx, true);
    let border_box = Rect::new(0.0, 0.0, measured.size.width, measured.size.height);
    arrange_box(root, border_box, &measured, None, ctx)
}

/// 祖先裁剪与本盒 clip 的合并：两个矩形都裁剪时取交集；无重叠时退化为零尺寸矩形。
fn combine_clips(ancestor: Option<Rect>, own: Option<Rect>) -> Option<Rect> {
    match (ancestor, own) {
        (Some(ancestor), Some(own)) => Some(
            ancestor
                .intersect(&own)
                .unwrap_or_else(|| Rect::new(ancestor.origin.x, ancestor.origin.y, 0.0, 0.0)),
        ),
        (Some(ancestor), None) => Some(ancestor),
        (None, Some(own)) => Some(own),
        (None, None) => None,
    }
}

/// 排布后的命中矩形：border box 与祖先有效裁剪的交集（不含本盒自己的 clip 与圆角）。
fn hit_rect_for(border_box: Rect, inherited_clip: Option<Rect>) -> Rect {
    match inherited_clip {
        Some(clip) => clip
            .intersect(&border_box)
            .unwrap_or_else(|| Rect::new(border_box.origin.x, border_box.origin.y, 0.0, 0.0)),
        None => border_box,
    }
}

/// 子项在父盒里的定位基准、可用尺寸与偏移：
/// - `.out_of_flow` 相对 padding box 原点，Fill 填 padding box；
/// - `.offset` 相对 content box 原点，Fill 填 content box（首段语义）；
/// - 流内子项相对 content box 原点，偏移 0。
fn child_placement(
    child: &Box,
    content_box: Rect,
    padding_box: Rect,
    ctx: &LayoutContext<'_>,
) -> (Point, Size, (f64, f64)) {
    if let Some((x, y)) = child.out_of_flow {
        (
            padding_box.origin,
            padding_box.size,
            (finite_len(ctx.length_dp(x)), finite_len(ctx.length_dp(y))),
        )
    } else if let Some((x, y)) = child.offset {
        (
            content_box.origin,
            content_box.size,
            (finite_len(ctx.length_dp(x)), finite_len(ctx.length_dp(y))),
        )
    } else {
        (content_box.origin, content_box.size, (0.0, 0.0))
    }
}

/// 把单个子项按显式定位（出流或流内默认位置）测量并排布；供子项排列钩子复用出流子项定位。
pub(crate) fn arrange_positioned_child(
    child: &Box,
    content_box: Rect,
    padding_box: Rect,
    inherited_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
) -> LaidOutBox {
    let margins = child.margin.resolve(ctx);
    let (anchor, available, (offset_x, offset_y)) =
        child_placement(child, content_box, padding_box, ctx);
    let measured = measure_box(child, free_child_constraints(available), ctx);
    let border_box = Rect::new(
        anchor.x + offset_x + margins.left,
        anchor.y + offset_y + margins.top,
        measured.size.width,
        measured.size.height,
    );
    arrange_box(child, border_box, &measured, inherited_clip, ctx)
}

/// 默认显式定位模式的子项排布：每个子项独立测量、按 `.out_of_flow` / `.offset` / content 原点定位。
fn arrange_explicit_children(
    node: &Box,
    content_box: Rect,
    padding_box: Rect,
    inherited_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
) -> Vec<LaidOutBox> {
    node.children
        .iter()
        .map(|child| arrange_positioned_child(child, content_box, padding_box, inherited_clip, ctx))
        .collect()
}

/// elevation 下的有效边框线宽（dp）。
///
/// 设置 elevation 时，背景与边框颜色只来自等级配对；边框线宽用 Box 的 border token 规则：
/// 等级带边框时取 `.border` 配置的线宽 token，未配置时取 `border.1`（1dp）；等级没有边框（flat）
/// 时线宽为 0，避免把不配对的 `.border` 带进几何。未设置 elevation 时按原来的 `.border` 线宽。
fn effective_border_width(
    node: &Box,
    resolved_elevation: Option<&elevation::ResolvedElevation>,
    ctx: &LayoutContext<'_>,
) -> f64 {
    match resolved_elevation {
        Some(resolved) => {
            if resolved.border.is_some() {
                finite_len(node.border_width.map_or_else(
                    || ctx.length_dp(crate::tokens::BORDER_1),
                    |token| ctx.length_dp(token),
                ))
            } else {
                0.0
            }
        }
        None => finite_len(node.border_width.map_or(0.0, |token| ctx.length_dp(token))),
    }
}

/// 按给定最终 border box 排布一个盒子及其子树；子项排列钩子存在时交给钩子，否则用显式定位。
pub(crate) fn arrange_box(
    node: &Box,
    border_box: Rect,
    measured: &MeasureResult,
    inherited_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
) -> LaidOutBox {
    let width = finite_len(border_box.size.width);
    let height = finite_len(border_box.size.height);
    let origin_x = if border_box.origin.x.is_finite() {
        border_box.origin.x
    } else {
        0.0
    };
    let origin_y = if border_box.origin.y.is_finite() {
        border_box.origin.y
    } else {
        0.0
    };
    let border_box = Rect::new(origin_x, origin_y, width, height);
    let resolved_elevation = node
        .elevation
        .map(|token| elevation::resolve(ctx.theme().snapshot(), token));
    let border_width = effective_border_width(node, resolved_elevation.as_ref(), ctx);
    let padding = finite_len(node.padding.map_or(0.0, |token| ctx.length_dp(token)));
    let padding_box = border_box.inset(border_width);
    let content_box = padding_box.inset(padding);
    let clip_rect = node.clip.then_some(padding_box);
    let effective_clip = combine_clips(inherited_clip, clip_rect);
    let hit_rect = hit_rect_for(border_box, inherited_clip);
    let raw_radius = finite_len(node.radius.map_or(0.0, |token| ctx.length_dp(token)));
    let radius = raw_radius.clamp(0.0, width.min(height) / 2.0);
    let (background, border_color) = if resolved_elevation.is_some() {
        (None, None)
    } else {
        (node.background, node.border_color)
    };
    let paint = BoxPaint {
        background,
        border_color,
        border_width,
        padding,
        radius,
        elevation: resolved_elevation,
        activity: node.activity,
    };
    let children = if let Some(child_layout) = &node.layout {
        child_layout.arrange(&node.children, content_box, effective_clip, ctx)
    } else {
        arrange_explicit_children(node, content_box, padding_box, effective_clip, ctx)
    };
    LaidOutBox {
        geometry: BoxGeometry {
            border_box,
            padding_box,
            content_box,
            clip_rect,
            effective_clip,
            hit_rect,
            baseline: border_box.origin.y + measured.baseline,
            has_baseline: measured.has_baseline,
            overflow: measured.overflow,
        },
        children,
        paint,
    }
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
#[allow(dead_code)]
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

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::contract::RenderContext;
    use crate::metrics::UiScale;
    use crate::theme::Theme;
    use crate::tokens;

    /// 近似比较（dp 浮点断言统一走它，避免精确相等）。
    fn approx(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 1e-6
    }

    fn light_theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    fn render_for(theme: &Theme, scale: f32) -> RenderContext<'_> {
        RenderContext::new(
            theme,
            UiScale::new(scale).expect("valid scale"),
            1.25,
            Size::new(1280.0, 800.0),
        )
    }

    /// 测试用叶内容：等宽的按字换行文本，模拟排版层提供的测量回调。
    struct WrapText {
        chars: usize,
        char_width: f64,
        line_height: f64,
        baseline: f64,
        nowrap: bool,
    }

    impl WrapText {
        fn new(chars: usize) -> Self {
            Self {
                chars,
                char_width: 8.0,
                line_height: 20.0,
                baseline: 15.0,
                nowrap: false,
            }
        }
    }

    impl LeafMeasure for WrapText {
        fn measure(&self, constraints: Constraints) -> MeasureResult {
            let natural = self.chars as f64 * self.char_width;
            let limit = constraints.max_width.min(constraints.available_width);
            let width = if self.nowrap || limit.is_infinite() {
                natural
            } else {
                natural.min(limit)
            };
            let lines = if self.nowrap || width <= 0.0 {
                1.0
            } else {
                (natural / width).ceil().max(1.0)
            };
            MeasureResult {
                size: Size::new(width, lines * self.line_height),
                baseline: self.baseline,
                has_baseline: true,
                intrinsic: IntrinsicSize {
                    min_width: self.char_width,
                    max_width: natural,
                },
                overflow: Overflow::default(),
            }
        }
    }

    /// 测试用子项排列钩子：纵向堆叠，子项间按各自 margin 相加（不合并），验证协议可被布局原语消费。
    struct ColumnStack;

    impl ChildLayout for ColumnStack {
        fn measure(
            &self,
            children: &[Box],
            content: Constraints,
            ctx: &LayoutContext<'_>,
        ) -> ChildMeasure {
            let child_constraints = free_child_constraints(Size::new(
                content.available_width,
                content.available_height,
            ));
            let mut height = 0.0_f64;
            let mut width = 0.0_f64;
            let mut baseline = None;
            for child in children {
                if child.is_out_of_flow() {
                    continue;
                }
                let margins = child.margin.resolve(ctx);
                let measured = measure_box(child, child_constraints, ctx);
                width = width.max(margins.left + measured.size.width + margins.right);
                if baseline.is_none() && measured.has_baseline {
                    baseline = Some(height + margins.top + measured.baseline);
                }
                height += margins.top + measured.size.height + margins.bottom;
            }
            ChildMeasure {
                size: Size::new(width, height),
                baseline,
                intrinsic: IntrinsicSize {
                    min_width: width,
                    max_width: width,
                },
                overflow: Overflow::default(),
            }
        }

        fn arrange(
            &self,
            children: &[Box],
            content_box: Rect,
            inherited_clip: Option<Rect>,
            ctx: &LayoutContext<'_>,
        ) -> Vec<LaidOutBox> {
            let mut out = Vec::new();
            let mut cursor = content_box.origin.y;
            for child in children {
                if child.is_out_of_flow() {
                    continue;
                }
                let margins = child.margin.resolve(ctx);
                cursor += margins.top;
                let measured = measure_box(child, free_child_constraints(content_box.size), ctx);
                let border_box = Rect::new(
                    content_box.origin.x + margins.left,
                    cursor,
                    measured.size.width,
                    measured.size.height,
                );
                out.push(arrange_box(
                    child,
                    border_box,
                    &measured,
                    inherited_clip,
                    ctx,
                ));
                cursor += measured.size.height + margins.bottom;
            }
            out
        }
    }

    #[test]
    fn root_fills_effective_dp_viewport() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        assert!((render.app_scale() - 0.8).abs() < 1e-6);
        assert!((render.viewport_dp().width - 1600.0).abs() < 1e-6);
        assert!((render.viewport_dp().height - 1000.0).abs() < 1e-6);
        let layout = render.layout(&Box::new().background(tokens::BG_CANVAS));
        let rect = layout.geometry.border_box;
        assert_eq!(rect, Rect::new(0.0, 0.0, 1600.0, 1000.0));
        assert!(layout.geometry.clip_rect.is_none());
        assert!(layout.geometry.effective_clip.is_none());
        assert_eq!(layout.geometry.hit_rect, rect);
        // 没有内容时基线退到 border box 底边。
        assert!(approx(layout.geometry.baseline, 1000.0));
        assert!(!layout.geometry.has_baseline);
    }

    #[test]
    fn nested_geometry_obeys_border_padding_and_content_origin() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let glass = Box::new()
            .offset(tokens::SPACE_6, tokens::SPACE_6)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .padding(tokens::SPACE_4)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
            .radius(tokens::RADIUS_6)
            .child(
                Box::new()
                    .offset(tokens::SPACE_3, tokens::SPACE_3)
                    .width(SizeRule::fixed(tokens::SPACE_7))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .radius(tokens::RADIUS_FULL),
            );
        let layout = render.layout(&Box::new().child(glass));
        let card = &layout.children[0];
        assert_eq!(card.geometry.border_box, Rect::new(24.0, 24.0, 96.0, 96.0));
        assert_eq!(card.geometry.padding_box, Rect::new(26.0, 26.0, 92.0, 92.0));
        assert_eq!(card.geometry.content_box, Rect::new(38.0, 38.0, 68.0, 68.0));
        // 96dp 见方、16dp 圆角：未触发夹取。
        assert!((card.paint.radius - 16.0).abs() < 1e-9);
        let chip = &card.children[0];
        assert_eq!(chip.geometry.border_box, Rect::new(46.0, 46.0, 32.0, 32.0));
        // RADIUS_FULL 夹到 min(32, 32) / 2。
        assert!((chip.paint.radius - 16.0).abs() < 1e-9);
        // 不变量：border box = content + padding + border（四边等宽）。
        for node in [card, chip] {
            let g = &node.geometry;
            assert!(
                (g.border_box.size.width
                    - g.content_box.size.width
                    - 2.0 * (node.paint.border_width + node.paint.padding))
                    .abs()
                    < 1e-9
            );
            assert!(
                (g.border_box.size.height
                    - g.content_box.size.height
                    - 2.0 * (node.paint.border_width + node.paint.padding))
                    .abs()
                    < 1e-9
            );
        }
    }

    #[test]
    fn clip_is_rectangular_padding_box_and_effect_clip_intersects() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let clipped = Box::new()
            .padding(tokens::SPACE_3)
            .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
            .radius(tokens::RADIUS_6)
            .clip(true)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            );
        let layout = render.layout(&Box::new().child(clipped));
        let outer = &layout.children[0];
        assert_eq!(outer.geometry.clip_rect, Some(outer.geometry.padding_box));
        let inner = &outer.children[0];
        assert_eq!(inner.geometry.clip_rect, None);
        assert_eq!(
            inner.geometry.effective_clip,
            Some(outer.geometry.padding_box)
        );
        // 内层盒子若自己也裁剪，有效裁剪是两个矩形（各自 padding box）的交集。
        let nested_clip = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_9))
            .clip(true)
            .child(Box::new().width(SizeRule::fixed(tokens::SPACE_7)));
        let layout = render.layout(
            &Box::new().child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_10))
                    .clip(true)
                    .child(nested_clip),
            ),
        );
        let mid = &layout.children[0];
        let leaf = &mid.children[0];
        let inner = &leaf.children[0];
        let expected = mid
            .geometry
            .clip_rect
            .expect("mid clips")
            .intersect(&leaf.geometry.clip_rect.expect("leaf clips"))
            .expect("intersection exists");
        assert_eq!(expected, Rect::new(0.0, 0.0, 64.0, 64.0));
        assert_eq!(inner.geometry.effective_clip, Some(expected));
    }

    #[test]
    fn fill_allocation_redistributes_after_clamping() {
        let free = |weight, min, max| FillRequest { weight, min, max };
        let allocation = allocate_fill(
            90.0,
            &[free(1, 0.0, f64::INFINITY), free(2, 0.0, f64::INFINITY)],
        );
        assert!(approx(allocation.sizes[0], 30.0));
        assert!(approx(allocation.sizes[1], 60.0));
        assert!(approx(allocation.overflow, 0.0));
        // 第一项碰到 max=20：余量重分给第二项。
        let allocation = allocate_fill(90.0, &[free(1, 0.0, 20.0), free(2, 0.0, f64::INFINITY)]);
        assert!(approx(allocation.sizes[0], 20.0));
        assert!(approx(allocation.sizes[1], 70.0));
        // 第一项碰到 min=40：余量重分给第二项。
        let allocation = allocate_fill(
            90.0,
            &[free(1, 40.0, f64::INFINITY), free(2, 0.0, f64::INFINITY)],
        );
        assert!(approx(allocation.sizes[0], 40.0));
        assert!(approx(allocation.sizes[1], 50.0));
        // 全部被 max 夹住时不产生溢出，剩余空间留白。
        let allocation = allocate_fill(100.0, &[free(1, 0.0, 10.0), free(1, 0.0, 10.0)]);
        assert!(approx(allocation.sizes[0], 10.0));
        assert!(approx(allocation.sizes[1], 10.0));
        assert!(approx(allocation.overflow, 0.0));
        // 权重 0 归一为 1。
        let allocation = allocate_fill(
            10.0,
            &[free(0, 0.0, f64::INFINITY), free(1, 0.0, f64::INFINITY)],
        );
        assert!(approx(allocation.sizes[0], 5.0));
        assert!(approx(allocation.sizes[1], 5.0));
    }

    #[test]
    fn fill_allocation_reports_minimum_overflow() {
        let allocation = allocate_fill(
            90.0,
            &[
                FillRequest {
                    weight: 1,
                    min: 50.0,
                    max: f64::INFINITY,
                },
                FillRequest {
                    weight: 2,
                    min: 50.0,
                    max: f64::INFINITY,
                },
            ],
        );
        // 保留最小尺寸，不静默压扁；溢出量可检测。
        assert!(approx(allocation.sizes[0], 50.0));
        assert!(approx(allocation.sizes[1], 50.0));
        assert!(approx(allocation.overflow, 10.0));
        // 可用 0 时同样保留最小并报告全部溢出。
        let allocation = allocate_fill(
            0.0,
            &[FillRequest {
                weight: 1,
                min: 10.0,
                max: f64::INFINITY,
            }],
        );
        assert!(approx(allocation.sizes[0], 10.0));
        assert!(approx(allocation.overflow, 10.0));
    }

    #[test]
    fn hug_wraps_content_through_leaf_measure_hook() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        // 20 字 × 8dp = 160dp 自然宽度；父容器 96dp（padding 8×2 → 内容 80dp）下换行成 2 行。
        let text = Box::new()
            .width(SizeRule::hug())
            .height(SizeRule::hug())
            .content(Arc::new(WrapText::new(20)));
        let card = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::hug())
            .padding(tokens::SPACE_3)
            .child(text);
        let layout = render.layout(&Box::new().child(card));
        let card = &layout.children[0];
        // 卡片固定宽 96；Hug 高 = 内容 2 行 × 20 + 2×8 = 56。
        assert_eq!(card.geometry.border_box.size.width, 96.0);
        assert!(approx(card.geometry.border_box.size.height, 56.0));
        let child = &card.children[0];
        assert!(approx(child.geometry.border_box.size.width, 80.0));
        assert!(approx(child.geometry.border_box.size.height, 40.0));
        // 基线来自叶内容：padding 8 + 内容首行基线 15 = 23（相对卡片顶边）。
        assert!(child.geometry.has_baseline);
        assert!(approx(
            child.geometry.baseline - card.geometry.border_box.origin.y,
            8.0 + 15.0
        ));
        // 卡片自身基线来自第一个有基线子项。
        assert!(card.geometry.has_baseline);
        assert!(approx(card.geometry.baseline, 23.0));
    }

    #[test]
    fn hug_shrinks_to_natural_width_and_min_max_clamp_fixed_sizes() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let natural = Box::new()
            .width(SizeRule::hug())
            .height(SizeRule::hug())
            .padding(tokens::SPACE_2)
            .content(Arc::new(WrapText::new(5)));
        let m = natural.measure(
            &theme,
            Constraints {
                min_width: 0.0,
                max_width: 400.0,
                min_height: 0.0,
                max_height: f64::INFINITY,
                available_width: 400.0,
                available_height: 400.0,
            },
        );
        // 5 字 × 8 = 40，加 padding 4×2 = 48；高度 1 行 20 + 8 = 28。
        assert!(approx(m.size.width, 48.0));
        assert!(approx(m.size.height, 28.0));
        assert!(approx(m.intrinsic.min_width, 8.0 + 8.0));
        assert!(approx(m.intrinsic.max_width, 40.0 + 8.0));
        // Fixed + min/max：先提议再夹取。
        let fixed = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .max_width(tokens::SPACE_9)
            .height(SizeRule::fixed(tokens::SPACE_10))
            .min_height(tokens::SPACE_10);
        let layout = render.layout(&Box::new().child(fixed));
        let child = &layout.children[0];
        assert!(approx(child.geometry.border_box.size.width, 64.0));
        assert!(approx(child.geometry.border_box.size.height, 96.0));
        // min 大于可用时保留最小并报告溢出。
        let squeezed = Box::new()
            .width(SizeRule::hug())
            .min_width(tokens::SPACE_10)
            .height(SizeRule::fixed(tokens::SPACE_5));
        let m = squeezed.measure(
            &theme,
            Constraints {
                min_width: 0.0,
                max_width: 32.0,
                min_height: 0.0,
                max_height: 400.0,
                available_width: 32.0,
                available_height: 400.0,
            },
        );
        assert!(approx(m.size.width, 96.0));
        assert!(m.overflow.width >= 64.0 - 1e-6);
    }

    #[test]
    fn fixed_child_may_overflow_free_layout_and_reports_it() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let parent = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            );
        let layout = render.layout(&Box::new().child(parent));
        let parent = &layout.children[0];
        let child = &parent.children[0];
        // 显式定位模式下 Fixed 不被父可用尺寸夹取（保留既有溢出绘制语义）。
        assert!(approx(child.geometry.border_box.size.width, 96.0));
        assert!(parent.geometry.overflow.width >= 32.0 - 1e-6);
        // 同输入同结果：重复测量与排布得到相同几何。
        let scene = || {
            Box::new().child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_9))
                    .height(SizeRule::fixed(tokens::SPACE_10))
                    .child(
                        Box::new()
                            .width(SizeRule::fixed(tokens::SPACE_10))
                            .height(SizeRule::fixed(tokens::SPACE_7)),
                    ),
            )
        };
        let again = render.layout(&scene());
        assert_eq!(parent.geometry, again.children[0].geometry);
    }

    #[test]
    fn legacy_offset_stays_relative_to_content_origin_and_is_out_of_flow() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let parent = Box::new()
            .width(SizeRule::hug())
            .height(SizeRule::hug())
            .padding(tokens::SPACE_3)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
            .child(
                Box::new()
                    .offset(tokens::SPACE_3, tokens::SPACE_4)
                    .width(SizeRule::fixed(tokens::SPACE_7))
                    .height(SizeRule::fixed(tokens::SPACE_6)),
            );
        let layout = render.layout(&Box::new().child(parent));
        let parent = &layout.children[0];
        // Hug 尺寸不含出流子项：仅 border+padding = (1+8)×2 = 18。
        assert!(approx(parent.geometry.border_box.size.width, 18.0));
        assert!(approx(parent.geometry.border_box.size.height, 18.0));
        let child = &parent.children[0];
        // 出流子项：父 content 原点 (9, 9) + offset (8, 12)。
        assert_eq!(child.geometry.border_box.origin, Point::new(17.0, 21.0));
        assert!(!parent.geometry.has_baseline);
        assert!(approx(
            parent.geometry.baseline,
            parent.geometry.border_box.bottom()
        ));
    }

    #[test]
    fn out_of_flow_anchors_to_padding_box_and_excluded_from_hug_baseline() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let leaf = || Arc::new(WrapText::new(4)) as Arc<dyn LeafMeasure>;
        let parent = Box::new()
            .width(SizeRule::hug())
            .height(SizeRule::hug())
            .padding(tokens::SPACE_3)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
            .child(
                Box::new()
                    .out_of_flow(tokens::SPACE_3, tokens::SPACE_3)
                    .width(SizeRule::fixed(tokens::SPACE_7))
                    .height(SizeRule::fixed(tokens::SPACE_6))
                    .margin(Margin::new(
                        tokens::SPACE_1,
                        tokens::SPACE_0,
                        tokens::SPACE_0,
                        tokens::SPACE_2,
                    ))
                    .content(leaf()),
            );
        let layout = render.layout(&Box::new().child(parent));
        let parent = &layout.children[0];
        // Hug 不含出流子项与它的内容基线。
        assert!(approx(parent.geometry.border_box.size.width, 20.0));
        assert!(approx(parent.geometry.border_box.size.height, 20.0));
        assert!(!parent.geometry.has_baseline);
        let child = &parent.children[0];
        // padding box 原点 (2, 2) + offset (8, 8) + margin 左上 (4, 2)。
        assert_eq!(child.geometry.border_box.origin, Point::new(14.0, 12.0));
        // 子项自己仍有基线（来自叶内容）。
        assert!(child.geometry.has_baseline);
    }

    #[test]
    fn in_flow_margins_are_applied_per_child_inside_content_extent() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let parent = Box::new()
            .width(SizeRule::hug())
            .height(SizeRule::hug())
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_6))
                    .height(SizeRule::fixed(tokens::SPACE_6))
                    .margin(Margin::new(
                        tokens::SPACE_1,
                        tokens::SPACE_2,
                        tokens::SPACE_3,
                        tokens::SPACE_2,
                    )),
            )
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_5))
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .margin(Margin::new(
                        tokens::SPACE_3,
                        tokens::SPACE_0,
                        tokens::SPACE_0,
                        tokens::SPACE_0,
                    )),
            );
        let layout = render.layout(&Box::new().child(parent));
        let parent = &layout.children[0];
        // 第一个子项：margin 左 4 右 4、上 2 下 8 → 宽 24+8=32，高 24+10=34。
        // 第二个子项：margin 上 8 → 高 16+8=24，宽 16；两者在 content 原点重叠放置（显式定位模式）。
        // Hug 取最大值：32 × 34（margin 不合并：各自的 margin 都完整计入）。
        assert!(approx(parent.geometry.border_box.size.width, 32.0));
        assert!(approx(parent.geometry.border_box.size.height, 34.0));
        let first = &parent.children[0];
        let second = &parent.children[1];
        assert_eq!(first.geometry.border_box.origin, Point::new(4.0, 2.0));
        assert_eq!(second.geometry.border_box.origin, Point::new(0.0, 8.0));
    }

    #[test]
    fn baseline_uses_first_baseline_child_and_falls_back_to_bottom() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let leaf = || Arc::new(WrapText::new(4)) as Arc<dyn LeafMeasure>;
        let parent = Box::new()
            .width(SizeRule::hug())
            .height(SizeRule::hug())
            .padding(tokens::SPACE_3)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_6))
                    .height(SizeRule::fixed(tokens::SPACE_6)),
            )
            .child(
                Box::new()
                    .width(SizeRule::hug())
                    .height(SizeRule::hug())
                    .content(leaf()),
            )
            .child(
                Box::new()
                    .width(SizeRule::hug())
                    .height(SizeRule::hug())
                    .content(leaf()),
            );
        let layout = render.layout(&Box::new().child(parent));
        let parent = &layout.children[0];
        // 第一个子项没有基线被跳过；第二个子项（内容第 2 个子）基线 = 内容原点 9 + 15 = 24。
        assert!(parent.geometry.has_baseline);
        assert!(approx(parent.geometry.baseline, 24.0));
        // 第一个子项（无内容）退到其 border box 底边。
        assert!(!parent.children[0].geometry.has_baseline);
        assert!(approx(
            parent.children[0].geometry.baseline,
            parent.children[0].geometry.border_box.bottom()
        ));
        // 完全无基线时父盒退到 border box 底边。
        let plain = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_8));
        let m = plain.measure(
            &theme,
            Constraints {
                min_width: 0.0,
                max_width: 400.0,
                min_height: 0.0,
                max_height: 400.0,
                available_width: 400.0,
                available_height: 400.0,
            },
        );
        assert!(!m.has_baseline);
        assert!(approx(m.baseline, 48.0));
    }

    #[test]
    fn child_layout_hook_stacks_children_and_keeps_margins_unmerged() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let mut stack = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::hug())
            .child(
                Box::new()
                    .height(SizeRule::fixed(tokens::SPACE_6))
                    .width(SizeRule::fixed(tokens::SPACE_7))
                    .margin(Margin::new(
                        tokens::SPACE_0,
                        tokens::SPACE_0,
                        tokens::SPACE_3,
                        tokens::SPACE_0,
                    )),
            )
            .child(
                Box::new()
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .width(SizeRule::fixed(tokens::SPACE_6))
                    .margin(Margin::new(
                        tokens::SPACE_3,
                        tokens::SPACE_0,
                        tokens::SPACE_0,
                        tokens::SPACE_0,
                    )),
            );
        stack.layout = Some(Arc::new(ColumnStack));
        let layout = render.layout(&Box::new().child(stack));
        let stack = &layout.children[0];
        let first = &stack.children[0];
        let second = &stack.children[1];
        // 第一项 24 高 + 下 margin 8；第二项上 margin 8 → 间距 16（不合并成 8）。
        assert_eq!(first.geometry.border_box.origin.y, 0.0);
        assert_eq!(second.geometry.border_box.origin.y, 40.0);
        assert!(approx(stack.geometry.border_box.size.height, 56.0));
    }

    #[test]
    fn hit_test_uses_final_rectangles_and_ignores_radius_and_margin() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let parent = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .radius(tokens::RADIUS_FULL)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_7))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .margin(Margin::new(
                        tokens::SPACE_3,
                        tokens::SPACE_0,
                        tokens::SPACE_0,
                        tokens::SPACE_3,
                    )),
            );
        let layout = render.layout(&Box::new().child(parent));
        let parent = &layout.children[0];
        let child = &parent.children[0];
        assert_eq!(parent.geometry.border_box.size.width, 96.0);
        // 子项 margin 左 8 上 8 → border box 在 (8, 8)，尺寸 32×32。
        assert_eq!(child.geometry.border_box, Rect::new(8.0, 8.0, 32.0, 32.0));
        // margin 区域命中父盒而不是子项。
        let hit = layout.hit_test(Point::new(4.0, 4.0)).expect("parent hit");
        assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
        // 子项内部命中子项（最深节点）。
        let hit = layout.hit_test(Point::new(20.0, 20.0)).expect("child hit");
        assert_eq!(hit.geometry.border_box, child.geometry.border_box);
        // 父级圆角不缩小命中范围：border box 左上角仍在父命中矩形内（只是被 margin 区命中父）。
        assert!(parent.geometry.hit_rect.contains(Point::new(0.0, 0.0)));
        // 盒外不命中。
        assert!(parent.hit_test(Point::new(96.0, 96.0)).is_none());
    }

    #[test]
    fn hit_test_respects_padding_box_clip_for_children_but_not_own_surface() {
        let theme = light_theme();
        let render = render_for(&theme, 1.0);
        let clipped = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
            .padding(tokens::SPACE_3)
            .clip(true)
            .child(
                Box::new()
                    .offset(tokens::SPACE_3, tokens::SPACE_3)
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            );
        let layout = render.layout(&Box::new().child(clipped));
        let parent = &layout.children[0];
        let child = &parent.children[0];
        // 父 padding box = border box 内缩 1 → (1,1,94,94)。
        assert_eq!(parent.geometry.padding_box, Rect::new(1.0, 1.0, 94.0, 94.0));
        // 子项 border box 在 (17, 17, 96, 32)；hit_rect 被父 padding box (1..95) 裁剪到右边缘 95。
        assert_eq!(child.geometry.hit_rect, Rect::new(17.0, 17.0, 78.0, 32.0));
        // 子项在父 padding box 外（clip 外）的部分不可命中 → 落在父边框环，命中父盒。
        let hit = layout.hit_test(Point::new(95.5, 20.0)).expect("parent hit");
        assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
        // 父自己的边框环仍可命中自己（本盒 clip 不裁自己的 surface）。
        let hit = layout
            .hit_test(Point::new(0.5, 50.0))
            .expect("parent border hit");
        assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
    }

    #[test]
    fn physical_rounding_does_not_drift_across_scales() {
        let theme = light_theme();
        let scene = Box::new().child(
            Box::new()
                .offset(tokens::SPACE_5, tokens::SPACE_5)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_10))
                .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
                .padding(tokens::SPACE_4)
                .child(
                    Box::new()
                        .offset(tokens::SPACE_3, tokens::SPACE_3)
                        .width(SizeRule::fixed(tokens::SPACE_8))
                        .height(SizeRule::fixed(tokens::SPACE_7)),
                ),
        );
        let reference = scene.layout(&theme, Size::new(1280.0, 800.0));
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let render = render_for(&theme, scale);
            let effective = f64::from(scale);
            let layout = scene.layout(&theme, Size::new(1280.0, 800.0));
            // 布局几何与缩放无关（dp 全程 f64，取整只在绘制边界）。
            assert_eq!(layout.geometry.border_box, reference.geometry.border_box);
            let card = &layout.children[0];
            let chip = &card.children[0];
            for node in [card, chip] {
                let rect = node.geometry.border_box;
                let physical = render.physical_rect(rect);
                let expected_x = (rect.origin.x * effective).round() as i32;
                let expected_y = (rect.origin.y * effective).round() as i32;
                let expected_right = (rect.right() * effective).round() as i32;
                let expected_bottom = (rect.bottom() * effective).round() as i32;
                assert_eq!(physical.x, expected_x);
                assert_eq!(physical.y, expected_y);
                assert_eq!(physical.width, expected_right - expected_x);
                assert_eq!(physical.height, expected_bottom - expected_y);
                assert!(physical.width >= 0 && physical.height >= 0);
            }
            // 1dp 边框在 100%–200% 下至少 1 物理像素且按同一公式取整。
            let border_px = render.physical_len(card.paint.border_width);
            assert_eq!(border_px, (effective).round() as i32);
            assert!(border_px >= 1);
        }
    }
}
