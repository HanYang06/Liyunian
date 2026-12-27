# Box 模型

相关文档：[box-model.md](box-model.md) · [layout-responsive.md](layout-responsive.md) · [theme-metrics.md](theme-metrics.md) · [elevation.md](elevation.md)

## 1. 它是什么

Box 模型是格律里唯一的一等几何单位。每个参与布局的矩形都是一个 Box；布局原语和组件都只能通过 Box 的测量与排布协议来占位置，不允许绕开它直接写坐标。

它属于原语层，是布局与绘制的共同地基。它**不**定义：

- 行、列、网格等如何排列子项（见 [layout-responsive.md](layout-responsive.md)）；
- 颜色、字体、阴影长什么样（分别见颜色、排版、抬升文档）；
- 控件语义或交互行为；
- 一个叫 Surface 的组件；Surface 是 Box 加绘制角色的组件，不是 Box 本身。

## 2. 一个盒子的构成

从内到外：

~~~text
content 区域
  + padding   内边距
  + border    边框厚度
  = border box（对外报告的主矩形）
  + margin    外边距（不绘制、不属于命中区域，只占布局空间）
~~~

- 原点在左上角；x 向右，y 向下；坐标是逻辑单位 dp。
- 布局几何与命中测试以 **border box** 为准。width/height 的尺寸规则也指 border box 尺寸。
- padding 属于盒子的内部；子项从 content 原点开始排。
- 背景绘制到 border box；border 画在 border box 的边缘；margin 不参与背景、裁剪或命中。
- 圆角作用在盒子的背景、边框与阴影上。内层内容若需要在圆角内呈现，由内容自己按减去 border 与 padding 后的内圆角绘制或裁剪；Box 的 clip 只沿 padding box 的矩形边界生效，不切圆角。

### 2.1 几何字段

一个 Box 的几何信息由以下组成，所有数值必须来自度量 token 或布局层算出的长度：

| 字段 | 说明 |
| --- | --- |
| width / height | 尺寸规则：Hug / Fill / Fixed（见 2.2） |
| min_width / max_width / min_height / max_height | 约束，缺省为 0 / 无限 |
| padding | 上右下左四边，来自 spacing token |
| border | 四边厚度；v0 只支持四边等宽，非对称线用 Divider 组件 |
| margin | 上右下左四边，缺省 0；不允许负值 |
| radius | 四角半径 token；会被夹到几何允许的最大值 |
| clip | 子项绘制是否裁剪到 padding box（默认不裁剪） |
| layout | 子项排列模式（Stack / Grid / 无），由布局原语设置 |

颜色、边框颜色、字体、背景、阴影都不属于几何字段；它们由 Surface、Text 等组件在绘制阶段处理。

### 2.2 尺寸规则

- **Hug**：盒子按内容固有尺寸收缩。文本的 Hug 是受约束的文本测量结果；有限宽度下文字可换行再得到高度。
- **Fill(weight)**：沿父布局的对应轴争取剩余空间，按权重分配；权重只表示相对比例，不是像素值。需要消费剩余空间时才用。
- **Fixed(length)**：固定逻辑长度；页面代码中只能由长度 token 或布局层计算出的长度给出。

min/max 与所有规则同时生效：先得到提议尺寸，再夹进区间。Fill 分配必须在夹取 min/max 后重新分配剩余，直至稳定；若所有子项都达到最小尺寸后仍放不下，则保留最小尺寸并产生可检测的溢出，由父级的 ScrollArea 或 Clip 处理，不静默压扁文字。

### 2.3 margin 与 gap 的规则

- 不做 CSS 的 margin collapse；相邻 margin 不合并。
- 不用 auto margin 实现推挤或居中；用布局对齐与 Spacer。
- 不允许负 margin 参与 v0 布局。
- 同层间距优先用布局容器的 gap；margin 主要用于单个盒子的隔离修正。
- margin 参与父布局的空间计算，但不会画出背景，也不被命中测试当作盒内区域。

## 3. 测量与排布协议

布局分两个逻辑阶段：

### 3.1 measure：给约束，报尺寸

父层向子 Box 传约束 Constraints：

~~~text
min_width, max_width
min_height, max_height
（以及父布局当前能提供的可用尺寸）
~~~

子 Box 返回它在该约束下的尺寸、基线与可选的固有尺寸信息。

- 测量不能读最终坐标，不能读取兄弟已经画在哪，不能有副作用。
- Hug 的测量是约束感知的：先按内容愿意占据的宽度测，超过可用宽度时允许文字换行或子布局收窄，再得出高度。
- 文本测量由排版层提供，必须能给出至少单行宽度、可换行后的高度、首行基线。
- 同一输入（内容、样式、约束、缩放）必须得到同一个结果；布局不随机、不依赖时间。

### 3.2 arrange：给矩形，排子项

父层把最终的 border box 矩形与内容区交给子 Box；子 Box 依据自己的 padding、border 与布局模式安排子项，并递归下去。

- 子项的最终位置只能在 arrange 阶段确定。
- 不能出现“父等子、子等父”的循环尺寸依赖。Fill 与 Hug 的组合由父布局按先决条件分轮分配。
- 最终矩形使用逻辑坐标的浮点数；只在实际绘制边缘对齐时按设备像素取整。
- 命中测试必须使用同一份最终矩形；不得另算一套更宽松或更紧缩的盒子。

### 3.3 重排触发条件

可用约束变化、内容尺寸或文本变化、token 中的尺寸/排版值变化、UI 缩放变化，都使受影响子树重新测量与排布。重排不重新读取 token 文件；它改变的是已解析主题值参与后的几何输入。

## 4. 基线与对齐

- 文本的原生基线由文本排版给出。
- 一个 Box 的基线取第一个有基线子项的首行基线；没有则退到其 border box 底边。
- 横向布局的基线对齐用 Box 的基线；纵向布局一般不对基线对齐。
- 基线由测量阶段给出，不能在 arrange 时临时猜测。

## 5. 裁剪、圆角与绘制范围

- 默认 clip 为不裁剪，子项可以溢出父 Box。开启 clip 时，绘制与命中都裁到 padding box 的矩形边界；clip 本身不切圆角。
- ScrollArea 的 viewport 必须开启裁剪；裁剪同时影响绘制与命中测试。滚动视口的外层圆角不改变这个矩形裁剪：圆角滚动容器由内容自己按同一内圆角绘制或裁剪，或由外层遮罩把四角覆盖成圆角；视口不依赖父级圆角裁剪。
- 圆角半径被夹到 min(width, height)/2；radius.full 按完全圆处理。命中测试仍以 Box 的矩形边界与 clip 结果为准，圆角不缩小命中范围。
- 背景、border、圆角与阴影共用同一个几何结果，不各画各的圆角。圆角父 Box 不裁剪子内容：填充或贴边的子内容若会伸到圆角外，必须自担与父级同心的内圆角，或用上层遮罩裁出圆角。
- 阴影、焦点环等可以超出 border box；它们不影响布局尺寸与命中范围，但是否被祖先裁剪必须由绘制层按最终 clip 统一处理。需要完整阴影或焦点环的表面，应由父布局留出空间或放到浮层层级。

## 6. 特殊位置：出流子项

为了让浮层、装饰性覆盖与某些原语能工作，Box 允许出流（out-of-flow）子项：它们不参与兄弟的测量和排布，以包含盒的 padding box 为基准定位。

限制：

- 出流是原语/浮层机制，不是页面布局的常用入口。
- 页面级布局只用 HStack、VStack、Grid、Spacer、SplitPane；不在页面里用绝对坐标凑布局。
- 出流子项仍要有确定的绘制顺序与裁剪规则；层级由 overlays 文档管理，不在 Box 里随便加 z 数字。

## 7. 与其它子系统的关系

- **布局原语**决定多个 Box 怎么排列；Box 只负责自己的内层结构、尺寸和测量。见 [layout-responsive.md](layout-responsive.md)。
- **排版**给 Box 提供文本固有尺寸与基线。见 [typography.md](typography.md)。
- **颜色/表面**只决定 Box 画什么；不改变几何。
- **阴影**是绘制范围扩展，不改 Box 的布局矩形；圆角裁剪与绘制范围见 [elevation.md](elevation.md)。
- **滚动**使用带 clip 的 viewport Box；滚动内容本身可以比 viewport 大。
- **浮层**由 overlay 引擎创建自己的层，不依赖普通 Box 的裁剪上下文。

## 8. 不变量

- 只有一个盒模型；没有文本自带的一套 padding 规则或按钮自带的一套 margin 规则。
- 所有可见元素都落在 Box 树上；不允许“这个控件不参与布局”这种例外。
- 任意嵌套下，border box = content + padding + border；margin 在外。
- 同输入同结果；测量无副作用；坐标只在 arrange 后成立。
- 裁剪不改布局尺寸；阴影不改布局尺寸；主题切换不改几何。
- 裁剪沿矩形边界进行；圆角只属于背景、边框、阴影与自担圆角的内容，不改变裁剪形状与命中范围。

## 9. 验收

- 嵌套 padding/border/margin 后 border box 与 content 原点的数值正确。
- Hug、Fill、Fixed 与 min/max 组合在约束内分配稳定，不出现负尺寸或无限循环。
- 基线对齐在英文、中文、数字与图标混排时符合首行基线约定。
- 同层 margin 不合并；换用 gap 间距一致。
- Clip 内外绘制与命中一致；父级圆角不改变矩形裁剪，需要圆角的内层内容由自担内圆角或遮罩呈现，方形角不从未加遮罩的圆角父容器漏出；阴影不被误算进布局。
- 100%、125%、150%、200% 缩放下几何取整不产生模糊的 1dp 双线或漂移。
- 父级约束收紧时，溢出可检测且由滚动/裁剪处理，不偷改字体或图片宽高比。

## 10. 实现形态与当前边界

- 实现：`gelv_ui::box_model` 提供公开 `Box`（几何/表面样式构建器与 `Box::child(Box)` 子盒）、`SizeRule::{Hug, Fill(weight), Fixed(length)}`、`LeafMeasure` 叶测量扩展点、`ChildLayout` 子项布局扩展点、`Constraints`/`Overflow`/`LaidOutBox` 等；布局分 measure/arrange 两阶段并支持多轮收敛（子布局、Fill 分配夹取、min/max、滚动占位盒、网格与 Stack 排布）。`Box::elevation(Token<Elevation>)` 解析配对的 `surface`/`border`/阴影层，背景与边框只接受 `Token<Color>`；`Layout` 模式由布局原语设置（Stack/Grid/无），`Box::content` 用于文本/图像/文本输入等叶的测量内容盒。
- 几何与命中：`LaidOutBox` 记录 border/padding/content box、基线、clip、overflow 与子项布局结果；命中测试与绘制共用这一份最终几何与有效裁剪（`clip` 沿 padding box 矩形，不切圆角；圆角只作用于背景/边框/阴影与自担内圆角内容），阴影与焦点环不参与布局与命中。`Overflow { width, height, unbounded_fill }` 报告主轴/交叉轴溢出与无界轴 Fill 诊断；`Fill` 在无界轴上是布局诊断，不静默猜尺寸。
- 元素层：`Box` 作为 `Element<M>` 的无消息子树经 `From<Box>` 嵌入，`Box` 的子项仍是 `Box`（不直接包含 `Element` 子项）；需要容纳组件子树的容器由布局原语、`Frame<M>`、`Surface`/`ScrollArea`/`SplitPane`/`Adaptive` 等承担。`Text` 叶经 `TextMeasure`（实现 `LeafMeasure`）测量并按 `typography.md` 的换行上界记录；`ImageView` 叶、`IconGlyph` 槽与文本输入叶也以叶/占位形式参与同一 Box 协议。
- 当前边界：圆角不裁剪子项（与设计一致）；Box 的 clip 只做矩形裁剪；内容溢出的具体处理由父级 `ScrollArea`/裁剪/布局策略决定；布局结果由运行时 `ViewGeometry`/既有 `GeometryReport` 只读导出（既有 16 张 Box 基线不变）。

