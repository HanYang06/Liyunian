//! Box 原语本体：公开构建器、Debug 实现与 measure/layout 入口。

use super::{
    Activity, Arc, ChildLayout, Color, Constraints, Elevation, LaidOutBox, LayoutContext,
    LeafMeasure, Length, LengthValue, Margin, MeasureResult, Size, SizeRule, Theme, Token, fmt,
    layout, measure_box, sanitize_available, sanitize_length,
};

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

    /// 设置布局层计算出的最小高度（dp，非负；不经过 token，供布局原语使用）。
    #[must_use]
    pub(crate) fn min_height_dp(mut self, dp: f64) -> Self {
        self.min_height = LengthValue::Computed(sanitize_length(dp));
        self
    }

    /// 设置布局层计算出的最大高度（dp，非负；不经过 token，供布局原语使用）。
    #[must_use]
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
