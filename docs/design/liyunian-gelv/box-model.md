# Box 模型

相关文档：[layout-responsive.md](layout-responsive.md) · [theme-metrics.md](theme-metrics.md) · [typography.md](typography.md) · [elevation.md](elevation.md) · [scrolling.md](scrolling.md)

## 1. 它是什么

Box 模型是格律里唯一的一等几何单位。每个参与布局的矩形都是一个 Box；布局原语和组件通过 Box 的测量与排布协议占据空间，组件展开后的几何仍由 `Box`、`Frame` 与布局原语共同产生。`Box` 只描述单盒的边界、内距、裁剪、叶内容测量与子盒排列，多个盒子如何排在一起由 [layout-responsive.md](layout-responsive.md) 定义。

Box 属于原语层，是布局与绘制的共同地基。它不定义行、列、网格等子项排列规则，不定义颜色、字体、边框颜色与阴影的外观，不定义控件语义或交互行为，也不存在一个与 Box 并列的 Surface 几何类型；Surface 组件在 Box 的几何与样式之上增加绘制角色。几何与绘制消费同一份排布结果，页面和组件没有另一套坐标或尺寸计算入口。

## 2. 一个盒子的构成

从内到外，一个盒子的几何结构如下：

~~~text
content 区域
  + padding   内边距
  + border    边框厚度
  = border box（对外报告的主矩形）
  + margin    外边距（不绘制、不属于命中区域，只占布局空间）
~~~

原点在左上角，x 向右，y 向下，坐标是逻辑单位 dp。width/height 的尺寸规则、对外报告的尺寸、命中测试与默认的裁剪边界都以 border box 为基准；padding 属于盒子的内部，子项从 content box 的原点起排。背景绘制到 border box，边框画在 border box 的内部边缘，margin 不参与背景、裁剪或命中。

圆角作用在盒子的背景、边框与阴影上，内层内容若要在圆角内呈现，由内容按减去 border 与 padding 后的内圆角自行绘制或裁剪；Box 的 clip 只沿 padding box 的矩形边界生效，不切圆角。圆角半径在排布时夹到 `min(width, height) / 2`，`radius.full` 因此是完全圆。

### 2.1 几何字段与构建入口

`Box::new()` 产生一个空白盒子：没有背景、边框、内距与圆角，外边距为 0，不裁剪，所有尺寸规则未指定。几何与表面参数由链式方法设置，全部来自 token 句柄或闭集类型：

| 入口 | 含义 |
| --- | --- |
| `width(SizeRule)` / `height(SizeRule)` | 尺寸规则 `Fixed` / `Hug` / `Fill`；未指定时非根盒子尺寸为 0，根盒子在 `Box::layout` 里铺满视口 |
| `min_width` / `max_width` / `min_height` / `max_height` | 最小宽度、最大宽度、最小高度、最大高度的 `Token<Length>`；最小缺省为 0，最大缺省为无限 |
| `padding(Token<Length>)` | 四边等宽内边距，来自间距 token |
| `border(Token<Color>, Token<Length>)` | 背景边框的颜色与线宽，四边等宽；一次给出颜色与线宽，不存在只有颜色的半状态 |
| `margin(Margin)` | 四边外边距，每边来自间距 token；`Margin::all`、`Margin::xy`、`Margin::new(top, right, bottom, left)` 与 `Default` 提供构造，缺省为 0 |
| `radius(Token<Length>)` | 四角半径，排布时夹到 `min(width, height) / 2` |
| `clip(bool)` | 是否把子项绘制与命中裁到 padding box 矩形；默认不裁剪 |
| `offset(Token<Length>, Token<Length>)` / `out_of_flow(Token<Length>, Token<Length>)` | 两个出流定位入口，在默认显式定位模式下分别相对父项 content box 原点与 padding box 原点；同时设置时 `out_of_flow` 优先；排列容器内的基准见第 6 节 |
| `content(Arc<dyn LeafMeasure>)` | 叶内容测量回调，文本、图片、文本输入等内容通过它进入 Box 协议 |
| `elevation(Token<Elevation>)` | 按语义抬升等级统一应用配对表面、可选边界与外阴影；详见 [elevation.md](elevation.md) |
| `activity(Activity)` | 声明运行时驱动的活动指示动画；只增加矩形内的动画绘制项，不改变布局、命中、语义或滚动范围 |
| `child(Box)` / `children(impl IntoIterator<Item = Box>)` | 子盒按加入顺序排列、绘制与命中；`Box` 的子项类型是 `Box`，不直接包含 `Element` |

`background` 与 `border` 的颜色只接受 `Token<Color>`，边框线宽与各类长度只接受 `Token<Length>`；`padding` 四边等宽，非对称线由 Divider 组件承担。颜色、边框颜色、字体、背景与阴影不属于几何字段，它们由 Surface、Text 等组件在绘制阶段处理。`Box::elevation` 是一个例外性的配对入口：等级决定背景与边框颜色，并在等级带边界时参与几何内缩——边框线宽取 `.border` 已配置的线宽 token，未配置时取 `border.1`；`elevation.flat` 不带边界，线宽为 0。阴影画在 border box 之外，遵守本盒圆角，不被本盒 clip 裁掉，但会被祖先的矩形 clip 裁掉，不改变布局尺寸、位置、命中矩形、滚动范围与绘制顺序。

### 2.2 尺寸规则

`SizeRule` 是闭枚举，带 `Fixed(Token<Length>)`、`Hug`、`Fill(FillWeight)` 三个变体与 `SizeRule::fixed`、`SizeRule::hug`、`SizeRule::fill` 构造器。`FillWeight` 是权重值类型：`FillWeight::ONE`、`TWO`、`THREE` 为常用常量，`FillWeight::new(u32)` 把 0 归一为 1，`value()` 返回不小于 1 的权重数值，`Default` 为 `ONE`。权重只表示同一容器内 Fill 项之间的相对比例，不是像素、百分比或长度。

- **Hug**：盒子按内容固有尺寸收缩。文本的 Hug 是受约束的文本测量结果；有限宽度下内容按 `min(max_width, available_width)` 换行或收窄后再得到高度。子布局的 Hug 由子项在可用约束内排列后的总尺寸给出。
- **Fill(weight)**：沿父布局对应轴争取剩余空间。可用尺寸有限时取可用尺寸；可用尺寸无限而上界有限时取上界；两者都无限时在 `Overflow.unbounded_fill` 记录诊断，并按 Hug 的内容尺寸回退，不猜一个尺寸。权重只在 HStack 与 VStack 的 Fill 主轴分配中经 `allocate_fill` 生效；Grid 的 Fraction 列另按列权重分享剩余宽度，SplitPane 按分割状态决定窗格尺寸；没有排列钩子、使用默认显式定位的 Box 里，每个 Fill 子项各自填满可供使用的内容尺寸，权重不改变结果。
- **Fixed(length)**：固定逻辑长度，来自长度 token；排布时先取 token 值，再夹进 min/max 区间。页面与组件的公开入口只接受 token，布局层计算出的长度只在 crate 内部使用。

min/max 与所有规则同时生效。盒子的有效下界取父约束下界与自身下界中的较大者，请求上界取父约束上界与自身上界中的较小者；请求上界小于有效下界时，有效上界抬到下界，保留最小尺寸并记录溢出量 `size - min(available, requested_max)`。内容超出内容区、流内子项自身溢出与尺寸溢出在各方向取最大值合并进 `Overflow`，不会产生负尺寸。Fill 分配在夹取 min/max 后重新分配剩余，直到稳定；最小尺寸之和超过可用空间时保留各项最小尺寸并产生可检测的溢出，由父级的 ScrollArea 或裁剪处理，文字不会被静默压扁。

### 2.3 margin 与 gap 的规则

margin 参与父布局的空间计算，但不会画出背景，也不被命中测试当作盒内区域。margin 不做 CSS 式的合并：相邻子项的 margin 各自完整计入间距，父布局计算 Hug 尺寸时也按每项的完整 margin 相加。margin 没有负值入口，父布局里 margin 之和只增不减；auto margin 不承担推挤或居中职责，空余空间的分配由布局对齐与 Spacer 负责。同层间距主要由布局容器的 gap 表达，margin 用于单个盒子的隔离修正。根盒子没有父布局，其 margin 不参与根定位。

## 3. 测量与排布协议

布局分 measure 与 arrange 两个逻辑阶段，都只依赖显式传入的主题与约束，不依赖 GPUI、窗口、全局主题或文件。同一内容、样式、约束、主题 token 值与缩放输入得到同一个测量与几何结果；布局不随机，不依赖时间。

### 3.1 measure：给约束，报尺寸

公开测量入口是 `Box::measure(&self, theme: &Theme, constraints: Constraints) -> MeasureResult`。`Constraints` 的六个公开字段描述外层约束（dp）：`min_width`、`max_width`、`min_height`、`max_height`、`available_width`、`available_height`。其中最小值为有限非负数，最大上界可为 `f64::INFINITY` 表示无上界，可用尺寸是父布局能提供的空间，也可为无限。`max_*` 表示允许的上界，`available_*` 表示父布局实际提供的空间；Hug 的内容换行以两者的较小值为界。

`MeasureResult` 包含 border box 的 `size`、相对 border box 顶边的 `baseline`、`has_baseline`、`IntrinsicSize` 形式的 `intrinsic` 与 `overflow`。`IntrinsicSize` 的 `min_width` 是最小内容宽度（不可断行的最宽片段），`max_width` 是最大内容宽度（单行或不换行时的自然宽度）；两者按 border box 坐标报告。盒子的固有宽度对 Fixed 取固定长度并夹到自身 min/max，对未指定宽高取 0，对 Hug 与 Fill 取内容固有宽度加两侧 inset 后夹到自身 min/max，并保证 `max_width >= min_width`。`Overflow` 的 `width`、`height` 是超出约束上限或可用空间的量（dp，非负），`unbounded_fill` 标记在无确定可用空间的轴上请求了 Fill。

测量遵循以下次序与性质：

1. 解析边框宽度、padding 与自身 min/max，得到扣除 `2 * (border + padding)` 后的内容区约束；父约束中的 NaN 或负值按 0 处理，测量回调返回的非有限或负尺寸按 0 清洗。
2. 宽度先于高度求值：Fixed 取 token 并夹取，Hug 在内容区约束下测量内容尺寸再加两侧 inset 后夹取，Fill 按上一条规则取可用尺寸、有限上界或回退 Hug。
3. 高度按同样的规则求值，已知的内容宽度参与高度测量中的内容约束；最终宽度和高度确定后，再以最终的 content box 约束测量一次内容，合并内容溢出。
4. 盒子自身尺寸超出 `min(available, requested_max)` 的部分、内容 extent 超出 content box 的部分与测量回调报告的溢出合并成最终的 `Overflow`。

测量不读最终坐标，不读兄弟已经画在哪，不产生副作用。`Box::layout` 从根盒开始递归测量整棵树；根盒未指定宽高时按 `Fill(1)` 铺满传入的有效 dp 视口，根盒从 `(0, 0)` 起，根盒的 margin 不参与定位。非根盒子未指定宽高时按 0 测量。`Box::layout(&self, theme: &Theme, viewport: Size) -> LaidOutBox` 是公开的排布入口，`viewport` 无效值按 0 清洗。

### 3.2 叶内容测量：LeafMeasure 与 TextMeasure

`LeafMeasure` 是原语层的叶内容测量扩展点，也是公开 trait：实现要求 `Send + Sync`，唯一方法为 `fn measure(&self, constraints: Constraints) -> MeasureResult`。传入的 `constraints` 描述内容区（已扣除本盒的 border 与 padding），返回值约定为：`size` 是内容尺寸（不含本盒 border/padding），`baseline` 相对内容区顶边，`has_baseline == false` 表示没有内容基线，`intrinsic` 是内容固有宽度（供 Hug 与 Grid 的 Auto 列消费），`overflow` 是内容自身无法满足约束时的溢出量。回调是纯函数：同一内容、约束、样式与字体资产返回同一结果，不读坐标或兄弟，不做 IO，不依赖时间或全局状态。`Box::content(Arc<dyn LeafMeasure>)` 是挂接入口；它是原语扩展点，不是页面样式入口。

文本叶由排版层的 `TextMeasure` 实现 `LeafMeasure`。`TextMeasure::new(text: Text, catalog: Arc<FontCatalog>, theme: Theme, shaper: Arc<dyn MeasureShaper>)` 由公开 `Text`、字体目录 `FontCatalog`、`Theme` 与可共享的测量 `MeasureShaper` 构造，`text()` 返回被测量的文本原语；`layout_for(constraints: Constraints) -> Result<TextLayout, TypographyError>` 在内容区约束下执行 `layout_text` 并返回可读的排版错误，`LeafMeasure::measure` 在排版错误时按 0×0、无基线的内容返回。文本换行上界是 `min(constraints.max_width, constraints.available_width)`（有限且不小于 0），`TextWrap::NoWrap` 不按宽度换行；`Text` 的换行、对齐、行数上限与省略策略沿用 [typography.md](typography.md) 的定义。测量结果中，`size` 来自排版结果的 `content_width` 与总高度，`baseline` 取首行基线（无首行基线时退到内容高度），固有宽度的 `max_width` 来自不换行、不截断、裁剪到左对齐的自然排版，`min_width` 来自按任意字符断行且宽度上限为 0 的排版；`overflow` 按内容宽高相对可用宽高的超出量计算。

运行时在为 `Text` 节点生成叶测量器时经 `TextLeafFactory` 构造 `TextMeasure`；主题、缩放或字体变化时重建测量快照与工厂。未提供工厂时，含 `Text` 的 lowering 返回 `UiError`，消息为 `Text 节点需要 TextLeafFactory 提供 LeafMeasure（排版集成接点：typography::TextMeasure）`。测量侧记录的换行上界同时被绘制侧复用，使文本绘制以与测量相同的宽度重排；文本布局的缩放换算使用同一份 f64 应用缩放口径，避免测量与绘制之间的舍入差把末字折到下一行。其他叶内容同样通过 `Box::content` 接入：图像视图的叶测量负责固有尺寸与 fit 几何，文本输入叶负责占位与输入内容的测量，图标槽以固定 `size.icon.*` 方形盒子参与布局。

### 3.3 arrange：给矩形，排子项

`Box::layout` 完成测量后调用排布：每个盒子得到最终的 border box 矩形，再依据自身的 padding、border 与排列模式得到 padding box、content box 与子项矩形，并递归下去。排布结果 `LaidOutBox` 由 `geometry: BoxGeometry` 与按加入顺序排列的 `children: Vec<LaidOutBox>` 组成；绘制参数留在 crate 内部，绘制与命中共享同一份最终几何。

`BoxGeometry` 的公开字段为：`border_box`（对外主矩形）、`padding_box`（border box 内缩边框宽度）、`content_box`（再内缩 padding）、`clip_rect`（本盒 `clip(true)` 时等于 padding box，否则为 `None`）、`effective_clip`（祖先裁剪与本盒裁剪的交集）、`hit_rect`（本盒 border box 与祖先有效裁剪的交集，不含本盒自己的 clip）、`baseline`（相对窗口原点的绝对 y）、`has_baseline` 与 `overflow`。

子项排列由 crate 私有的 `ChildLayout` 协议承载：`measure(children, content, ctx) -> ChildMeasure` 与 `arrange(children, content_box, inherited_clip, ctx) -> Vec<LaidOutBox>`。没有排列钩子的 Box 使用默认的显式定位模式：子项在 content box 原点加自身 margin 左上角处放置，`.offset` 以 content box 原点为基准，`.out_of_flow` 以 padding box 原点为基准；子项用自由约束测量，上界无限、可用尺寸等于基准矩形尺寸，因此 Fixed 子项可以按 token 溢出，流内 Fixed 子项的溢出进入父盒的报告，出流子项的几何溢出记在其自身结果中；Fill 子项填满基准矩形，Hug 子项按可用尺寸收窄。带有排列协议的容器由 HStack、VStack、Grid、Frame、Adaptive、SplitPane 设置，细节见 [layout-responsive.md](layout-responsive.md)。

子项的最终位置只在 arrange 阶段确定，测量阶段不出现“父等子、子等父”的循环依赖；Fill 与 Hug 的组合由父布局按先决条件分轮分配，`allocate_fill` 按权重分配后夹取 min/max，并把被夹掉的余量重分给仍需空间的项，直到稳定。最终矩形使用逻辑坐标的浮点数；取整只发生在绘制边缘：每个物理边缘按 `round(坐标 * 有效缩放)` 独立取整，宽度取右缘减左缘，因此 1dp 边框在 100%–200% 缩放下保持至少 1 物理像素，几何本身不随显示缩放变化。

## 4. 基线与对齐

文本的原生基线由文本排版给出，相对内容区顶边。一个 Box 的基线取第一个有内容基线的来源：叶内容回调给出基线时优先采用；否则取第一个有内容基线的流内子项，其基线为自身相对 border box 顶边的基线加 `margin.top` 与内容区原点偏移。都没有内容基线时，盒子退到 border box 底边并把 `has_baseline` 记为 `false`。出流子项不参与父盒基线。`MeasureResult.baseline` 是相对 border box 顶边的值，`BoxGeometry.baseline` 存最终绝对 y；父盒的基线值等于 `inset + 内容基线`。

横向布局使用 Box 的基线做基线对齐：HStack 的 `CrossAxis::Baseline` 把所有流内子项的基线对齐到最大的 `margin.top + baseline`，每个子项的 border box 顶位置为该最大基线偏移减去自身基线；交叉轴 extent 按实际下移后的底边计算，因此 Hug 高度不会裁掉被下移的子项。纵向布局不使用基线对齐，VStack 使用 `CrossAxis::Baseline` 是静态校验错误。带排列协议的 Stack 在测量自身基线时，按自然内容尺寸模拟一次排布，取第一个有内容基线子项的实际 border 顶加其相对基线；当 Stack 自身使用显式固定尺寸并配合非 Start 对齐时，基线仍取自该自然尺寸假设。

## 5. 裁剪、圆角与绘制范围

默认 `clip(false)` 不裁剪，子项可以溢出父 Box。开启 `clip(true)` 时，本盒的裁剪矩形等于 padding box 的矩形边界，子项与子树的绘制和命中都裁到该矩形；裁剪是矩形的，不切圆角，也不改变布局尺寸或本盒自己的表面命中范围。子项与孙项的有效裁剪是祖先有效裁剪与本盒裁剪的交集；两个矩形不相交时，交集退化为位于祖先原点的零尺寸矩形。本盒的 `hit_rect` 只与祖先有效裁剪求交，因此开启 clip 的父盒自身的边框环与表面仍可命中。

命中测试以 `LaidOutBox::hit_test(Point) -> Option<&LaidOutBox>` 暴露，使用与绘制相同的最终矩形：先按绘制逆序（后加入的子项在上）深入子项，再判断本盒的 `hit_rect`，返回最上层且最深的盒子；没有命中返回 `None`。margin 不属于命中区域，圆角不缩小命中范围，被 clip 裁掉的部分因为子项的命中矩形已经交过祖先裁剪而不可命中；未裁剪父盒的溢出子项在父 border box 之外仍可命中。

圆角只属于背景、边框、阴影与自担内圆角的内容，不改变裁剪形状与命中范围。圆角父盒不裁剪子内容：填充或贴边的子内容伸到圆角之外时，由子内容自担与父级同心的内圆角，或由上层遮罩把四角覆盖成圆角。ScrollArea 的 viewport 开启矩形裁剪，外部圆角容器同样通过内容自担内圆角或遮罩呈现圆角，视口不依赖父级圆角裁剪。阴影、焦点环等可以超出 border box；它们不影响布局尺寸与命中范围，是否被祖先裁剪由绘制层按最终 clip 统一处理。需要完整阴影或焦点环的表面由父布局留出空间，或放到浮层层级。

绘制顺序是父盒背景与边框在先，子项按加入顺序在后；命中顺序与之相反。出流子项在绘制顺序中的位置仍是加入顺序。事件命中与绘制共用 `LaidOutBox` 的 `geometry` 与 `children`，不存在另一套更宽松或更紧缩的盒子。

## 6. 特殊位置：出流子项

为了让浮层、装饰性覆盖与某些原语能工作，Box 提供两种出流（out-of-flow）子项：`.offset(x, y)` 与 `.out_of_flow(x, y)`。两者都不参与兄弟的测量与排布，也不进入父盒的 Hug 尺寸、固有宽度与基线；它们仍按加入顺序绘制与命中，定位时都叠加自身左上 margin。默认显式定位的 Box 中，`.offset` 相对父项 content box 原点，`.out_of_flow` 相对父项 padding box 原点，同时设置时 `out_of_flow` 优先；`.out_of_flow` 的共享尺寸是 padding box，`.offset` 的共享尺寸是 content box，因此出流子项内的 Fill 会填满对应基准矩形。

带排列协议的容器把内容区矩形交给排列，出流子项通过同一套显式定位逻辑放置。HStack、VStack 与 Grid 没有内边距，其内容区原点与 padding box 原点重合；Frame 带 `padding` 或 `padding_x`/`padding_y` 时，子项区域原点相对 padding box 继续内缩，出流子项以该子项区域原点为基准。

出流是原语与浮层机制，不是页面布局的常规入口。页面级布局只使用 HStack、VStack、Grid、Spacer、SplitPane 与 Adaptive，不以绝对坐标凑布局。出流子项有确定的绘制顺序与裁剪规则；层级由浮层引擎管理，Box 不携带 z 数字。

## 7. 与其它子系统的关系

- **布局原语**决定多个 Box 怎么排列；Box 只负责自己的内层结构、尺寸与测量。HStack、VStack、Grid、Spacer、Adaptive、Frame 与 SplitPane 的排列规则见 [layout-responsive.md](layout-responsive.md)。
- **排版**通过 `TextMeasure` 给 Box 提供文本固有尺寸、可换行高度与首行基线；Box 只消费测量结果，不重算断行。见 [typography.md](typography.md)。
- **颜色与表面**决定 Box 画什么颜色、边框与圆角外观，不改变几何。见 [color-surfaces.md](color-surfaces.md)。
- **抬升**通过 `Box::elevation` 解析配对的表面、边界与阴影；阴影是绘制范围扩展，不改变布局矩形，配对边界按盒模型参与内容内缩。见 [elevation.md](elevation.md)。
- **滚动**使用带 clip 的 viewport Box；滚动内容本身可以比 viewport 大，滚动偏移由滚动子系统持有并在内容排布中体现。见 [scrolling.md](scrolling.md)。
- **浮层**由浮层引擎创建自己的层，不依赖普通 Box 的裁剪上下文；浮层锚点使用触发者的最终 border box。见 [overlays.md](overlays.md)。
- **动效**通过 `Box::activity` 把活动指示叠加在盒子的最终矩形内，相位由运行时按注入时钟与动效 token 计算；减少动态效果下相位固定，不改变布局、命中、语义或滚动范围。见 [motion.md](motion.md)。
- **运行时几何读回**通过 `ViewGeometry` 与既有的 `GeometryReport` 以只读方式导出最终盒几何、基线与裁剪继承；它们不参与布局。

## 8. 不变量

- 只有一个盒模型；文本没有自带的 padding 规则，按钮没有自带的 margin 规则。
- 所有可见元素都落在 Box 树上；组件展开为 Box 与布局原语的组合，不存在“这个控件不参与布局”的例外。
- 任意嵌套下 `border_box = content_box + 2 * (padding + border)`，margin 在 border box 之外。
- 同输入同结果；测量无副作用；坐标只在 arrange 后成立。
- 裁剪不改变布局尺寸，圆角不改变裁剪形状与命中范围，阴影与活动动画不改变布局尺寸；颜色主题切换不改变几何，尺寸或排版 token 值的变化进入几何输入并触发重排。
- 溢出不会被静默压扁：最小尺寸保留并记录 `Overflow`，无界轴上的 Fill 记录 `unbounded_fill` 并按内容 Hug 回退。
- 绘制与命中使用同一份 `LaidOutBox` 几何与有效裁剪。

## 9. 公开面与守卫

`gelv_ui::box_model` 公开 `Box`、`SizeRule`、`FillWeight`、`Margin`、`Constraints`、`IntrinsicSize`、`Overflow`、`MeasureResult`、`LeafMeasure`、`BoxGeometry` 与 `LaidOutBox`；`gelv_ui` crate 根重导出 `Box` 与 `SizeRule`。`ChildLayout`、`ChildMeasure`、`FillRequest`、`allocate_fill`、`measure_box`、`arrange_box`、`arrange_positioned_child`、`free_child_constraints` 与 `LengthValue` 只保留在 crate 内部，供布局原语复用同一协议，不进入页面 API。

公开构造器只接受 token 句柄、闭集枚举、结构布尔、子 Box 与公开协议值对象。API 守卫（`gelv/ui/tests/api_surface.rs`）固定根导出快照、公共文件清单与样式面签名白名单：`box_model.rs` 属于样式面文件，白名单之外的裸数值、裸字符串或底座类型会让守卫失败；公共代码不出现 GPUI 类型。编译失败样例（`gelv/ui/tests/ui/`）固定裸样式入口在编译期被拒：`fail_raw_min_width.rs` 的 `.min_width(48.0)`、`fail_raw_margin.rs` 的 `.margin(8.0)` 与 `fail_raw_fill_weight.rs` 的 `SizeRule::fill(2.0)` 分别期望 `Token<Length>`、`Margin` 与 `FillWeight`；`pass_box_public_api.rs` 覆盖公开调用形状。

几何行为由 `box_model.rs` 的 16 项单元测试与 `gelv/ui/tests/box_core.rs` 的 10 项集成测试覆盖：嵌套 padding/border/margin 的 border box、padding box、content box 原点，Hug 文本换行与多行高度，Fixed/Fill 与 min/max 夹取及溢出，margin 不合并、不可命中，出流 `offset` 与 `out_of_flow` 的基准和排除，裁剪与命中一致，圆角不缩小命中与裁剪矩形，基线与底边回退，子项排列钩子，物理像素取整在 100%、125%、150%、200% 下不漂移，以及根规则与重复布局确定性。`gelv/ui/tests/layout_api.rs`、`layout_accessible_name.rs`、`runtime_layout.rs`、`fixtures_app_layout.rs` 与 `view_geometry_layout.rs` 覆盖布局原语对 Box 协议的消费、运行时几何读回与 Adaptive/SplitPane 路径。

## 10. 实现结构与边界

`Box` 的内部字段持有尺寸规则、min/max、`Margin`、padding、背景与边框 token、`Elevation` token、圆角、裁剪、两个出流偏移、叶内容回调、`ChildLayout` 排列钩子、`Activity` 与子 Box 列表。`Box::layout` 的流程是解析边框/内距与自身约束，测量内容与各轴尺寸，合并溢出与基线，然后按 border box 排布子树；`LaidOutBox` 在几何之外保留 crate 私有的绘制参数（背景/边框 token、解析后的线宽与圆角、抬升解析结果、活动声明），供适配层生成背景、边框、圆角与裁剪。

`Box::elevation` 的配对表面与边框颜色由抬升等级决定，`.background` 与 `.border` 的颜色不覆盖等级配对；等级无边界时即使设置了 `.border` 线宽，有效边框线宽也为 0。`Box::activity` 只声明运行时活动指示，减少动态效果下相位固定，空闲时不请求帧。

布局原语把 `Box` 作为无消息子树经 `From<Box>` 嵌入 `Element<M>`；`Box` 的子项保持为 `Box`，需要容纳组件子树的容器由布局原语、`Frame`、`Surface`、`ScrollArea`、`SplitPane` 与 `Adaptive` 等元素节点承担。`Text` 叶经 `TextMeasure`（实现 `LeafMeasure`）测量并按 `typography.md` 的换行语义返回尺寸、基线与固有宽度；`ImageView` 叶、`IconGlyph` 槽与文本输入叶以叶或占位盒形式参与同一 Box 协议。内容溢出的具体处理由父级 `ScrollArea`、矩形裁剪或布局策略决定；Box 的矩形 clip 不切圆角，圆角内容由内容自担或遮罩呈现。
