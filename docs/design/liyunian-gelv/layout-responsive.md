# 布局与响应式

相关文档：[box-model.md](box-model.md) · [theme-metrics.md](theme-metrics.md) · [scrolling.md](scrolling.md) · [overlays.md](overlays.md) · [typography.md](typography.md)

## 1. 它是什么

布局与响应式定义格律里多个 Box 如何被排列成界面，以及界面如何在可用空间变化时保持可用。它属于原语层，上游是 [box-model.md](box-model.md) 的单个盒子尺寸、内边距、边框、测量与排布协议；原语把多个盒子排在一起，组件与页面组合这些原语来构成界面，页面不自行计算绝对坐标。

布局与响应式不负责滚动（[scrolling.md](scrolling.md)）、浮层锚定（[overlays.md](overlays.md)）、控件语义（[kernel-components.md](kernel-components.md)）或视觉样式。滚动容器在布局意义上是一个带矩形裁剪与滚动偏移的盒子；浮层的层与位置由浮层引擎管理，布局只提供触发者的最终 border box。

## 2. 布局原语与公开面

| 原语 | 职责 |
| --- | --- |
| `HStack` | 横向线性排列，主轴为 x |
| `VStack` | 纵向线性排列，主轴为 y |
| `Grid` | 显式列轨道的二维排布，自动行 |
| `Spacer` | 零内容的 Fill 项，消费剩余空间 |
| `SplitPane` | 两个窗格加可拖拽分隔条 |
| `Adaptive` | 按容器可用内联宽度在三个完整方案之间选择 |
| `Frame` | 供组件展开的带样式行/列容器（不产生语义节点） |

`HStack`、`VStack`、`Grid`、`Spacer`、`Adaptive`、`SplitPane`、`Frame` 都是 `Element<M>`（`M: Clone + 'static`）原语；锚位接收 `impl Into<Element<M>>`，`gelv_ui` 内部类型对 `Element<M>` 实现 `From`，`gelv_components` 的组件实现 `Into<Element<M>>`。`Box` 保持非泛型与 `child(Box)` 语义，经 `From<Box>` 作为无消息子树嵌入；需要容纳组件子树的容器由布局原语、`Frame`、`Surface`、`ScrollArea`、`SplitPane` 与 `Adaptive` 等元素节点承担。`HStack`/`VStack`/`Grid` 的子元素按声明顺序保存；`Adaptive` 按 Compact、Medium、Expanded 固定顺序保存全部已设置方案，重复设置同一尺寸类时替换原方案；`SplitPane` 按第一、第二固定顺序保存窗格，重复设置时替换；`Spacer` 没有子元素。

`Frame<M>` 是组件构造面的低层带样式容器，`Frame::row()` 与 `Frame::column()` 与 HStack/VStack 共用同一套 Stack 求解器与默认值：无 gap、主轴 Start、交叉轴 Start、宽高 Hug、无样式、不裁剪，`Default` 为行容器。链式方法包括 `gap`、`justify`、`align`、`width`、`height`、`min_width`、`min_height`、`padding`、`padding_x`、`padding_y`、`background`、`border`、`radius`、`elevation`、`clip`、`activity`、`child`、`children`。`padding` 清除 `padding_x` 与 `padding_y`；`padding_x`/`padding_y` 清除四边等宽的 `padding`，两者可以组合使用。四边等宽的 `padding` 进入 Box 的 padding 字段并体现在 padding box/content box 几何里；`padding_x`/`padding_y` 通过布局内缩实现，只影响子项区域与 Hug 尺寸，不改变 Box 自身的 `content_box` 字段。`Frame` 的元素节点种类为 `frame`，不产生语义节点，在语义构建中透明穿过，子元素按逻辑顺序参与校验与 lowering；`Frame` 没有静态诊断，列容器使用 `CrossAxis::Baseline` 时按 Start 处理。

`GridTrack` 是列轨道闭枚举，带 `Fixed(Token<Length>)`、`Fraction(u16)`、`Auto` 三个变体与 `GridTrack::fixed`、`fraction`、`auto` 构造器；`fraction(0)` 归一为 `Fraction(1)`。`MainAxis` 的取值为 Start、Center、End、SpaceBetween；`CrossAxis` 的取值为 Start、Center、End、Baseline；`SizeClass` 的取值为 Compact、Medium、Expanded；`SplitDirection` 的取值为 Horizontal、Vertical。`Grid` 的 `columns` 接收 `GridTrack` 的迭代器，`column_gap`/`row_gap` 接 `Token<Length>`；`Adaptive` 的 `compact`/`medium`/`expanded` 各接一个完整方案。

布局原语的静态校验错误文本是冻结的公开诊断：

| 触发条件 | 诊断文本 |
| --- | --- |
| VStack 使用 `CrossAxis::Baseline` | `VStack 不支持基线对齐（只有 HStack 支持）` |
| Grid 未设置列轨道或列轨道为空 | `Grid 缺少列轨道` |
| Adaptive 缺少某个尺寸类方案，按 Compact → Medium → Expanded 报告第一条 | `Adaptive 缺少 Compact 方案`、`Adaptive 缺少 Medium 方案`、`Adaptive 缺少 Expanded 方案` |
| SplitPane 缺少第一窗格 | `SplitPane 缺少第一窗格` |
| SplitPane 缺少第二窗格 | `SplitPane 缺少第二窗格` |
| 布局阶段两窗格最小尺寸之和超过可用内联空间 | `SplitPane 溢出：min_first + min_second > 可用宽度` |

`Element::validate()` 以前序深度优先遍历元素树：节点自身的诊断先于子元素诊断，子元素按逻辑声明顺序检查；HStack/VStack/Grid 按设置顺序检查子项，Adaptive 按 Compact、Medium、Expanded 检查方案并同样先报节点自身的缺方案诊断，SplitPane 先报节点自身的缺窗格诊断再检查第一、第二窗格，因此缺第二窗格的诊断先于第一窗格内部的子诊断。通过 `Element::diagnostic(message)` 附加的诊断节点参与同一遍历。

## 3. 共同约束

所有原语都只消费 Box 协议：父层给约束，子项报尺寸，父层再安排子矩形。原语不绕过测量直接设置子项坐标；HStack、VStack、Grid、Frame 的子项排列实现为 `ChildLayout`，SplitPane 与 Adaptive 也用同一协议，子项测量经 `measure_box`、排布经 `arrange_box`，Fill 主轴分配经 `allocate_fill`。

所有 gap、padding、最小/最大尺寸、固定尺寸与圆角来自度量 token 或布局层算出的结果，公开入口不接收裸数字：gap、padding、min、fixed 长度与 min/max 约束使用 `Token<Length>`，宽高使用 `SizeRule`，颜色使用 `Token<Color>`，阴影等级使用 `Token<Elevation>`。布局不读主题明暗，不读业务数据，不做网络或 IO；它只读取 `LayoutContext` 里的主题长度 token、传入的约束与元素结构。

子项沿一个轴 Fill 时，只有该轴具有确定的可用空间才有意义。无界轴上的 Fill 不会猜一个长度：Box 协议记录 `Overflow.unbounded_fill` 并回退到内容 Hug；在 Stack 的无界主轴上，Fill 子项按内容测量并置 `unbounded_fill`；Grid 的无界宽度下，Fraction 列记录 `unbounded_fill` 并改用该列内容的固有宽度；SplitPane 的无界内联轴记录 `unbounded_fill` 并按两窗格的自然内容尺寸测量。滚动内容里的纵向 Fill 属于无界轴用法，产生的诊断可供上层检查。

出流子项（`.offset`/`.out_of_flow`）不参与 Stack 与 Grid 的流内测量、主轴总量、交叉轴 extent、gap 计数、行优先放格与固有宽度；它们仍按声明顺序出现在排布结果的子项列表里，以子项区域原点加自身左上 margin 定位。页面级布局不以绝对坐标为主；出流定位只作原语或浮层机制。

## 4. HStack / VStack

### 4.1 参数与默认值

`HStack::new()` 与 `VStack::new()` 的默认值相同：无 gap（0dp）、主轴 `MainAxis::Start`、交叉轴 `CrossAxis::Start`、宽高均为 `SizeRule::Hug`；`Default` 等价于 `new()`。链式方法为 `gap(Token<Length>)`、`justify(MainAxis)`、`align(CrossAxis)`、`width(SizeRule)`、`height(SizeRule)`、`child(impl Into<Element<M>>)`、`children(impl IntoIterator<Item = impl Into<Element<M>>>)`。gap 只在相邻流内子项之间生效，流内子项数为 n 时计 n-1 个间隔，首尾不加，出流子项不参与计数。

主轴对齐的取值为 Start、Center、End、SpaceBetween。剩余主轴空间为负（内容溢出）时，四种对齐都退化为 Start，间隙保持非负，不产生负尺寸；剩余为正时 Center 在起点前留一半剩余、End 把内容推到终点、SpaceBetween 把剩余均分到相邻项之间（只有一个流内子项时 SpaceBetween 等同 Start）。交叉轴对齐的取值为 Start、Center、End、Baseline：Center 与 End 在交叉轴自由空间不大于 0 时退化为 Start；Baseline 只对 HStack 有效，VStack 使用它触发静态诊断。交叉轴撑满没有隐式 stretch 开关：子项把该轴尺寸设为 Fill 就填满父布局提供的交叉轴可用空间，子项尺寸规则为 Hug 或 Fixed 时按自身尺寸加 margin 摆放。

### 4.2 主轴分配算法

线性布局先求解流内子项，再按对齐摆放：

1. 对齐求解前，先把所有流内子项的 margin 解析成四边长度，并计算 gap 总量；出流子项被排除在流外。
2. 主轴可用有限时，非 Fill 项先测量：每项以可用尺寸减去自身 margin 后的空间作为 `available_*`，用上界无限的自由约束测量，因此 Fixed 可以按 token 溢出、Hug 在可用约束内收窄（文本换行或子布局收窄）。主轴可用无限时，主轴为 Fill 的子项也按这一轮测量，同时置 `unbounded_fill`。每个非 Fill 项的主轴尺寸加上它在主轴两侧的 margin 累加进已用总量，初始值包含 gap 总量。
3. 扣除 gap、margin 与已定尺寸后得到可分配剩余空间 `max(可用主轴 - 已用总量, 0)`。每个 Fill 子项形成一条分配请求：权重来自 `Fill(weight)`（权重至少为 1），最小值为自身 min 加主轴两侧 margin，最大值为自身 max 加主轴两侧 margin。`allocate_fill` 按权重分配，把越出 min/max 的项夹到边界并把被夹掉的余量在仍需空间的项之间按权重重新分配，直到没有项被夹取或所有项都触到边界；最小尺寸之和超过可用空间时保留各项最小值并返回溢出量。
4. 每个 Fill 子项以分配值减去主轴两侧 margin 得到自身主轴尺寸，再以该尺寸作为主轴可用尺寸、以扣减 margin 后的交叉轴可用尺寸测量；测量后的尺寸与溢出进入槽位。
5. 汇总总主轴长度为 gap 总量加每个流内子项的主轴尺寸与主轴 margin；交叉轴 extent 为各流内子项交叉轴尺寸加交叉轴 margin 的最大值。主轴溢出为 `max(总主轴 - 可用主轴, 0)`（可用无限时为 0），交叉轴溢出为 `max(交叉轴 extent - 可用交叉轴, 0)`（可用无限时为 0），与子项测量报告或内容测量报告的溢出按方向取最大值合并。
6. 按主轴与交叉轴对齐求每个流内子项的 border box 左上角：主轴游标从主轴起点偏移开始，每个子项位置加上主轴起始侧 margin，游标推进自身主轴尺寸、结束侧 margin、gap 与 SpaceBetween 均分出的额外间隙；交叉轴位置在 Start/Center/End 下加上起始侧 margin，Center/End 只在自由空间为正时偏移，Baseline 的交叉轴位置见 4.3。

Stack 自身的 Hug 尺寸是自然内容尺寸：HStack 的宽为总主轴、高为交叉轴 extent；VStack 的高为总主轴、宽为交叉轴 extent。固有宽度方面，HStack 的 `min_width`/`max_width` 是各流内子项固有宽度加水平 margin 与 gap 后的和，VStack 的是各流内子项固有宽度加水平 margin 后的最大值；两者都按非负有限值清洗并保证 `max_width >= min_width`。

Hug 子项不参与剩余空间的分享；随空间伸缩的区域由子项显式声明 Fill 与权重。权重是相对数，不是像素或百分比；在无界主轴、未进入 `allocate_fill` 的 Fill 子项按 Hug 规则测量。

### 4.3 基线与交叉轴

HStack 的 `CrossAxis::Baseline` 使用每个流内子项的 `MeasureResult.baseline`（没有内容基线的盒子由 Box 协议回退到 border box 底边）。基线偏移取所有流内子项 `margin.top + baseline` 的最大值，每个子项的 border 顶位置为该偏移减去自身基线；交叉轴 extent 按实际下移后的底边 `baseline_offset - baseline + height + margin.bottom` 计算，因此 Hug 高度不会裁掉被下移的子项。

Stack 自身在测量阶段给出的基线是：按自然内容尺寸（总主轴与交叉轴 extent）用同一套 `justify`/`align`/`gap` 模拟排布，取第一个有内容基线的流内子项的 border 顶加其相对基线。VStack 不使用基线对齐，但它的基线仍按这一规则传播给外层 HStack 的基线对齐；当 Stack 自身使用显式固定尺寸并配合非 Start 对齐时，该基线按自然尺寸假设给出。Grid 与 SplitPane 的 `ChildMeasure` 不提供内容基线，其 Box 基线按 Box 协议退到 border box 底边；Adaptive 在选中方案有内容基线时传播 `margin.top + baseline`，否则同样回退。

### 4.4 最小宽度与截断

文本、输入等有最小内容宽度约束，父级不假设子项都能缩到 0。空间不足时，界面显式选择文字换行、限制行数并省略、裁切、把区域放入 ScrollArea，或用 Adaptive 更换布局结构；布局引擎不做隐式压缩来掩盖不足。逻辑上不可折行的内容（长单词、URL、代码片段）的断行或省略由文本策略参数（`TextWrap` 与 `TextOverflow`）决定，布局不统一硬切。

## 5. Grid

Grid 是受控的二维布局，提供显式列轨道与自动行：

- 列轨道取 `Fixed(Token<Length>)`、`Fraction(u16)` 或 `Auto` 三种之一，列数固定，`columns` 未设置或为空是静态错误 `Grid 缺少列轨道`。
- 行没有显式轨道，行高由该行流内子项测量高度的最大值（加垂直 margin）决定；子项按行优先自动放入单元，第 i 个流内子项占用列 `i % 列数`、行 `i / 列数`，行数为流内子项数除以列数向上取整。
- 没有跨列（span）、dense packing、命名区域、单元格对齐属性或 Grid 级对齐参数，也没有隐式 CSS Grid 语义；需要跨列或复杂版面时用嵌套 HStack/VStack 或 SplitPane。

列宽解析按以下次序进行：

1. 先对每个流内子项在可用宽度扣自身水平 margin、高度无限的自由约束下测一次固有尺寸。每个 Auto 列的宽度取该列流内子项中 `horizontal_margins + intrinsic.max_width` 的最大值（不是最小内容宽度）；Fixed 列取 token 值并按非负有限清洗；同时记录每列 Auto 的 `min_width` 贡献供 Grid 自身固有宽度使用。
2. 列间距总量为 `column_gap * (列数 - 1)`。若存在 Fraction 列且可用宽度有限，可分配剩余为 `max(可用宽度 - Fixed 列宽 - Auto 列宽 - 列间距总量, 0)`；Fraction 列按权重（至少 1）经 `allocate_fill` 分享该剩余，每列最小 0、最大无限。
3. 可用宽度无界时，Fraction 列记录 `unbounded_fill` 并改用该列的 Auto 最大固有宽度（含水平 margin）。
4. 总宽度为所有列宽加列间距总量。随后每个流内子项在最终列宽减去水平 margin、高度无限的自由约束下重新测量；垂直 Fill 在自动行里没有确定高度，因此按无界测量回退到内容高度并报告 `unbounded_fill`。行高取该行流内子项 `margin.top + measured.height + margin.bottom` 的最大值，行间距总量为 `row_gap * (行数 - 1)`，总高度为行高之和加行间距总量。
5. 放置时，子项 border box 原点在 content box 原点加列前缀宽、列间距、行前缀高、行间距与自身左上 margin；子项尺寸就是重新测量得到的尺寸，因此默认从单元格左上角摆放，列宽方向设为 Fill 的子项填满列宽，行高方向没有填充行高。

Grid 的空 Grid 宽度仍包含列轨道与列间距（Fixed 与 Auto 列宽之和，Auto 为 0），高度为 0；没有列宽可用时（列轨道为空，静态校验前）求解结果为零。Grid 的固有宽度 `min_width`/`max_width` 为 column_gap 总量加 Fixed 列宽与 Auto 列的 `min_width`/`max_width` 贡献，Fraction 列不计入固有宽度。Grid 溢出为子项测量溢出与 `max(总宽 - 可用宽度, 0)`、`max(总高 - 可用高度, 0)` 按方向取最大值。Grid 的 `ChildMeasure.baseline` 为 `None`，自身 Box 基线回退到 border box 底边。

## 6. Spacer

`Spacer` 是零内容的 Fill 项，非泛型、单元素类型，`Spacer::new()` 是 const 构造器，`Default` 等价于 `new()`，对任意 `M: Clone + 'static` 实现 `From<Spacer> for Element<M>`。它不画背景、不接收输入、不产生语义节点。

Spacer 的填充轴由它在父布局中的位置决定：在 HStack 中沿宽度 Fill、高度 Hug 为 0（只吃主轴剩余空间，不拉伸交叉轴）；在 VStack 中沿高度 Fill、宽度 Hug 为 0；在 Grid 单元中沿宽度 Fill、高度 Hug 为 0（填满列宽，行高按 0 贡献）；作为根元素或 SplitPane 窗格时宽高都为 Fill，填满可用空间；Adaptive 方案沿用 Adaptive 所在位置的填充轴提示，根位置的 Adaptive 方案两轴 Fill，栈内的 Adaptive 方案随栈的主轴。一个 Stack 中多个 Spacer 都以权重 1 参与分配，等分剩余主轴空间。`SpaceBetween` 已在项间等距分布，Spacer 与它表达同一件事时属于重复结构；固定宽度占位由带固定尺寸的空 Box 或调整对齐方式承担，margin 不承担推挤职责。

## 7. Adaptive

Adaptive 按所在容器的可用内联宽度在 Compact、Medium、Expanded 三个完整方案之间选择。断点来自主题的长度 token：`layout.breakpoint.compact`（640dp）与 `layout.breakpoint.expanded`（1024dp）。比较对象是容器可供内容使用的内联宽度：宽度小于 compact 为 Compact，大于等于 expanded 为 Expanded，其余为 Medium；NaN 或负宽度按 0 处理，因此 640dp 落在 Medium、1024dp 落在 Expanded。窗口级断点可选由应用外壳自己处理，普通组件的 Adaptive 只看自己的容器，避免窗口够宽而侧栏很窄时仍按桌面方案排布。

`Adaptive::new()` 默认宽高均为 `SizeRule::fill(FillWeight::ONE)`；`width`/`height` 可改为其他 `SizeRule`。`compact`、`medium`、`expanded` 各接收一个完整 `impl Into<Element<M>>` 方案，设置顺序任意，重复设置替换原方案，`validate` 要求三个方案都存在（按 Compact → Medium → Expanded 报告第一条缺失）。选用哪个方案在布局的 `measure`/`arrange` 内按内容可用宽度完成，不在 lowering 时提前固定；运行时在布局后取 Adaptive 节点最终 `content_box` 的宽度，用同一判定函数计算 `SizeClass`，确定活动方案并只激活该方案里的目标、作用域、文本、图像与语义。

三个方案都降为子 Box 并作为逻辑子元素列表保存供静态校验；`AdaptiveLayout` 的 `measure`/`arrange` 只对选中方案的子 Box 调用 `measure_box`/`arrange_box`，未选方案不测量、不排布、不命中、不绑定状态句柄、不进入焦点顺序与语义树；方案全部缺失或选中位置不存在时返回零尺寸或无子项的排布结果。选中方案的 margin 计入 Adaptive 的尺寸、固有宽度与基线传播：子项尺寸加 margin，固有宽度加水平 margin，子项有内容基线时基线为 `margin.top + baseline`，排布时子项 border box 在 content box 原点加 margin 左上放置。

Adaptive 的选择是受控的局部判定，不是 CSS 媒体查询字符串，也不是全局可变值。三套方案可以引用同一组父层句柄（滚动偏移、输入缓冲、分隔状态等由父层持有），断点变化时句柄与业务状态不重建；焦点与短暂状态按身份路径对齐，身份消失的目标按焦点模型回退。

## 8. SplitPane

### 8.1 参数与公开契约

`SplitPane<M>` 把一个矩形沿水平或垂直方向切成两个窗格，中间是可拖拽分隔条。`SplitPane::new(direction, state)` 接收 `SplitDirection` 与父层持有的 `SplitState` 共享句柄：`SplitDirection::Horizontal` 产生左右两窗格与竖直分隔条，按宽度分割；`SplitDirection::Vertical` 产生上下两窗格与水平分隔条，按高度分割。链式方法为 `first`、`second`、`min_first`、`min_second`、`draggable`、`divider_name`、`width`、`height`、`on_resize`、`on_reset`；第一、第二窗格必填（缺少时分别报 `SplitPane 缺少第一窗格`、`SplitPane 缺少第二窗格`），多次设置同一窗格以最后一次替换。

最小尺寸默认都是 `space.7`（32dp），可分别用 `min_first`/`min_second` 的 `Token<Length>` 覆盖；`draggable` 默认 `true`；`divider_name` 默认 `AccessibleName::from("调整窗格大小")`；宽高默认 `SizeRule::fill(FillWeight::ONE)`；`on_resize`/`on_reset` 缺省无消息。分隔条视觉宽度取 `border.1`（1dp），可命中区域至少为 `space.3`（8dp），键盘步长取 `space.5`（16dp）。

`SplitRatio` 以 1..=99 的百分比表达第一窗格的初始比例：`SplitRatio::percent(u8)` 把 0 归一为 1、≥100 归一为 99，`first_percent()` 返回夹取后的百分比，`HALF` 为 50%。`SplitState::new(initial)` 创建共享状态，初始时没有尺寸锚点，首次布局按比例分配；`first_fraction()` 返回名义占比（0..=1）的快照；`reset()` 回到初始比例并清除锚点；`Clone` 共享同一份内部可变状态（`Arc<Mutex<_>>`），任一克隆上的调整与复位对所有克隆立即可见。页面直接调用 `SplitState::reset()` 不发出 `on_reset` 消息；需要消息的复位走运行时的 `SplitNode::apply_reset` 路径。

### 8.2 几何与排布

SplitPane 的内容尺寸在内联轴上为可用分割长度，在交叉轴上为可用交叉长度。内联可用尺寸有限时，求解结果为：分隔条取 `border.1` 的解析值；`usable = max(内联可用 - 分隔条, 0)`；当 `min_first + min_second > usable` 时，第一窗格保留 `min_first`、第二窗格保留 `min_second`、分隔条位于两者之间，溢出量为 `min_first + min_second + 分隔条 - 内联可用`，并标记诊断 `Some("SplitPane 溢出：min_first + min_second > 可用宽度")`；其他情况下最大第一窗格尺寸为 `max(usable - min_second, min_first)`，第一窗格尺寸取有限锚点值或按名义比例乘 usable，再夹进 `[min_first, max_first]`，第二窗格取 `usable - 第一窗格`，两者都非负。

两个窗格矩形沿交叉轴铺满内容区，分隔条矩形位于第一窗格之后、第二窗格之前并沿交叉轴铺满；排布结果按顺序包含第一窗格、第二窗格与一个合成视觉分隔条子项。分隔条子项以默认边框色 token（`color.border.default`）为背景，横向分割时宽度固定为 `border.1`、高度 Fill，纵向分割时高度固定为 `border.1`、宽度 Fill，在绘制顺序上晚于两个窗格。窗格内容按窗格矩形减去自身 margin 后的尺寸用自由约束测量：窗格内联尺寸作为可用内联，交叉轴可用同理；子项尺寸规则为 Fill 时填满对应轴，为 Hug 或 Fixed 时从窗格左上角加 margin 摆放。

内联可用尺寸无界时，测量记录 `unbounded_fill`，两窗格按自然内容尺寸测量，总内联取分隔条加两窗格自然尺寸；交叉轴无界时不计算交叉溢出并保持无界可用。可读诊断文本即使纵向分割也沿用 `可用宽度` 的固定原文。`SplitLayout` 只读共享状态快照，不在测量或排布中写状态，因此布局保持纯函数。

运行时为 SplitPane 求得的 `SplitGeometry` 保存 `direction`、`first`、`second`、`divider`、`divider_hit`、`inline_origin`、`inline_available`、`usable`、`min_first`、`min_second`、`step`、`overflow` 与 `diagnostic`。`divider_hit` 从视觉分隔条向两侧居中度扩展到至少 `space.3`（8dp）：横向分割时宽度取 `max(分隔条宽, 8dp)` 并左右等量外扩，纵向分割时高度同样外扩；命中区继承 SplitPane 的有效裁剪，并在运行时先于窗格内容命中。`ViewGeometry` 以 `<SplitPane 元素路径>#divider` 报告合成分隔条的几何，节点种类为 divider，窗格使用各自元素路径。

### 8.3 容器 resize 与锚定

`SplitState` 保存初始比例、名义比例与可选的第一窗格尺寸锚点（dp）。初始与复位后没有锚点，布局按名义比例分配；拖拽或键盘调整后，实际第一窗格尺寸被写入锚点，名义比例同步更新为实际占比。运行时的 `SplitNode::anchor_layout` 在每次布局后（诊断存在或 usable 不大于 0 时跳过）把第一窗格的实际尺寸记入锚点并更新比例，因此首次布局之后容器 resize 先保持第一窗格尺寸：第一窗格在 `[min_first, usable - min_second]` 内保持锚定值，超过上限时压到 `usable - min_second` 让第二窗格保持最小尺寸，小于下限时夹到 `min_first`；容器放大时第一窗格保持锚定尺寸，新增空间归第二窗格。纯布局在没有锚定时按比例分配。空间不足到两窗格最小尺寸之和仍放不下时，保留最小尺寸并报告上述溢出诊断；是否折叠成单栏由上层 Adaptive 决定，SplitPane 不擅自让窗格消失。

溢出诊断在布局/挂载阶段以 `UiError` 报告给宿主，消息在固定诊断文本后附带 `（SplitPane 身份路径 <split_key>）`，同时记入挂载诊断列表，宿主以该错误结束，不把非法布局静默挂载。

### 8.4 拖拽、键盘与复位

指针按下分隔条的可命中区开始一次拖拽时，运行时记录抓取偏移 `grab_offset = pointer_inline - divider_inline_start`，由 `PointerModel` 捕获指针；从按下到松开，指针离开分隔条或离开窗口仍由同一次拖拽追踪，松开结束；拖拽取消不应用终点位置，释放、取消或捕获释放都会清除拖拽记录。拖拽移动与结束调用 `apply_drag`：目标第一窗格尺寸为 `pointer_inline - inline_origin - grab_offset`，夹进 `[min_first, max(usable - min_second, min_first)]`；与实际第一窗格尺寸之差超过 1e-9 时才视为变化，变化时写入共享状态并在 `on_resize` 存在时给出消息；`draggable(false)` 或溢出诊断存在时拖拽是无操作。拖拽期间布局几何按最终 `SplitState` 重新计算，视觉结果与状态一致。

分隔条在焦点模型中是可拖拽时的独立 Tab 停靠目标，角色为 `FocusRole::Other`，名称来自 `divider_name`；语义树中的节点角色为 `Role::Separator`、名称相同。语义动作表中 `Role::Separator` 没有 Focus 动作，因此语义快照不把焦点标在该节点上，而键盘焦点模型仍把它纳入 Tab 顺序。焦点在分隔条上时，方向键与 Home/End 由运行时映射（带主修饰键或 Alt 时不处理）：Horizontal 的 ← 与 Vertical 的 ↑ 为 `Decrease`，Horizontal 的 → 与 Vertical 的 ↓ 为 `Increase`，步长 `space.5`（16dp）；Home 到 `min_first`，End 到 `usable - min_second`；目标尺寸再夹进 `[min_first, max(usable - min_second, min_first)]`，变化超过 1e-9 时写入状态并发送 `on_resize`；`draggable(false)` 或诊断存在时为无操作。

同一分隔条在 500ms 内且按下位置距离不超过 4dp 的第二次按下被识别为双击，调用 `apply_reset`：清除锚点、把比例恢复为初始比例并发送一次 `on_reset`；复位动作每次都给出 `on_reset`（即使状态已经处于初始值），`changed` 标志只在锚点存在或比例与初始值相差超过 `f32::EPSILON` 时为真。双击复位只对可拖拽的活动分隔条生效。`on_resize` 在拖动期间按帧节流：运行时以分隔条身份为键暂存每条至多一条 `on_resize`，在下一帧开头统一入队，最终值以共享 `SplitState` 为准；`on_reset` 在双击动作中立即入队。`draggable(false)` 的分隔条没有指针命中、没有焦点目标，拖拽、键盘调整与双击均无操作；模型层面的 `apply_reset` 与公开的 `SplitState::reset()` 仍可显式调用。

分隔条的指针反馈由运行时指针样式闭集决定：命中分隔条时为可点击手型（`PointerStyle::Clickable`，映射到系统指向手型），拖拽期间为抓取手型（`PointerStyle::Drag`，映射到系统闭合手型）。系统光标映射没有独立的水平或垂直调整光标枚举。

### 8.5 与滚动及浮层的关系

两个窗格各自可以包含独立的 ScrollArea；分隔条不属于任何一侧的滚动内容。滚动区域有明确的最小宽度，拖拽时窗格宽度变化不会让内容宽度解算抖动。

SplitPane 也可以放在浮层内容中：窗格、分隔条与命中矩形按内容 laid 树求解，命中与拖拽把宿主表面矩形加 `space.4` 内边距换算为窗口坐标；分隔条目标以 `overlay:<key>/…` 身份键带浮层作用域登记，参与模态焦点陷阱的 Tab 循环；内容内分隔条几何读回 `<SplitPane 元素路径>#divider`。

## 9. AccessibleName

`AccessibleName` 是无可见文本控件的名称类型，由 crate 根重导出，`gelv_ui::accessible_name` 模块本身保持私有。`AccessibleName::new(impl Into<String>) -> Result<Self, UiError>` 在文本为空或只含空白字符时返回 `UiError`，消息为 `可访问名称不能为空或仅空白`；字面量入口 `From<&str>` 与 `From<String>` 对同一错误直接 panic（带 `#[track_caller]`），panic 文本就是该消息，动态文本走 `new` 得到可读错误。构造成功后名称保留原文（包括首尾空白），`as_str()` 与 `Display` 输出同一文本，类型实现 `Clone`、`Debug`、`PartialEq`、`Eq`。

分隔条的 `divider_name`、图标按钮的名称、信息性图标与图像的 alt、Spinner 与 Progress 的名称、Tabs 组名与 Tooltip 文本等都以 `AccessibleName` 为来源；有可见文本的控件以可见文本作为名称来源。`AccessibleName` 不属于样式面文件，构造器签名只接受文本而不是颜色或尺寸。

## 10. 响应式与尺寸类

### 10.1 尺寸类

以 token 文件里的断点为源，初值：

~~~text
layout.breakpoint.compact = 640dp
layout.breakpoint.expanded = 1024dp
~~~

响应式是对可用空间作出反应，不猜测设备类型。主要手段是内在可伸缩：Fill、Hug、min/max、文字换行与 gap；窗口或容器变大变小，内在可伸缩的布局无需额外分支即可成立。结构需要更换（例如三栏变单栏）时，Adaptive 在三个完整、始终合法的布局方案之间选择；组件内部不堆叠零散的宽度 if 判断。

断点以所在容器的可用内联尺寸为准，不固定看窗口宽度。应用外壳可以自己提供窗口级断点；普通组件以自身容器的内容宽度为输入，例如放进 96dp 宽 HStack 的 Adaptive 按 96dp 落在 Compact，即使窗口宽到足以落在 Expanded。尺寸类只有三个取值：`SizeClass::Compact`、`Medium`、`Expanded`，判定由 `layout.breakpoint.compact` 与 `layout.breakpoint.expanded` 两个主题 token 决定。

布局每帧从元素树、主题与可用尺寸确定性求解几何；同一内容、约束、token 值与缩放输入得到相同几何。界面空闲时不请求帧；尺寸、DPI、输入、消息、过渡或计时器变化才引起新一轮布局与绘制。重排不重建业务状态与父层共享句柄，不丢失焦点、滚动偏移或输入缓冲区；焦点与短暂状态按身份对齐，身份消失时按焦点模型回退。文本测量使用共享的塑形度量快照与同一换行上界，绘制与测量使用同一上界重排，避免换行差异。页面级的栏数与折叠方案（例如 Compact 单栏 Tabs、Medium 两栏、Expanded 三栏）由产品页面用 Adaptive 与 SplitPane 组合，格律只提供原语、断点与尺寸类。

## 11. 与其它子系统的边界

- **滚动**：ScrollArea 给内容无约束或大可用高度；在其中使用 Fill 高度没有确定可用空间，产生 `unbounded_fill` 诊断。见 [scrolling.md](scrolling.md)。
- **浮层**：浮层锚点位置用触发者的最终 border box 计算；浮层层不参与父布局。见 [overlays.md](overlays.md)。
- **排版**：文本换行、固有尺寸与基线由 [typography.md](typography.md) 与 `TextMeasure` 提供；布局只消费 `LeafMeasure` 的结果。
- **动效**：拖拽分隔条改变的是真实布局尺寸；视觉平滑过渡只在 [motion.md](motion.md) 的规则下发生，最终几何值以共享状态与最终布局为准。
- **主题**：布局读取长度 token 与断点 token，不读取颜色主题的明暗分支；颜色主题切换不改变几何。

## 12. 不变量

- 布局不读主题明暗，不读业务数据，不做网络或 IO。
- 所有子项在父可用约束内排布；无法满足时给出溢出诊断，不产生负尺寸。Stack 与 Grid 的流内项按顺序摆放且互不重叠，出流子项与默认显式定位的 Box 子项按各自基准定位。
- 同一内容、约束、token 值与缩放下，每次布局结果相同。
- 默认不拉伸；撑满一个轴由该轴上的 Fill 或 Spacer 的 Fill 声明。
- 页面布局不靠绝对坐标；出流只用于浮层与原语机制。
- 窗口与容器尺寸变化不丢失输入状态、焦点与滚动锚点；共享句柄与业务状态跨重排保留。
- SplitPane 的几何与交互只以共享 `SplitState` 为状态源；溢出时保留两窗格最小尺寸并报告诊断；`draggable(false)` 时不产生调整消息。

## 13. 公开面、守卫与实现形态

`gelv_ui` crate 根重导出 `HStack`、`VStack`、`Grid`、`GridTrack`、`Spacer`、`Adaptive`、`MainAxis`、`CrossAxis`、`SizeClass`、`Frame`、`SplitPane`、`SplitDirection`、`SplitRatio`、`SplitState`、`AccessibleName`（以及 `box-model.md` 所述的 `Box`、`SizeRule`）；`layout` 模块公开，`accessible_name` 模块私有而类型从根重导出。`TextLeafFactory`、`LowerHook`、`LowerStep`、`LayoutNodeKind`、`SplitNode`、`SplitGeometry`、`SplitKey`、`SplitUpdate`、`AdaptiveNode` 与 `lower_element`/`lower_element_with_hook` 保持在 crate 内部。

API 守卫（`gelv/ui/tests/api_surface.rs`）固定根导出快照、公共文件清单与样式面签名白名单：`layout.rs` 属于公共文件与样式面文件，`accessible_name.rs` 只属于公共文件而不属于样式面；`layout` 模块保持公开，`accessible_name` 模块保持私有；`layout.rs` 的公开代码不出现内部 lowering 类型与底座类型。编译失败样例（`gelv/ui/tests/ui/`）固定布局原始数值入口在编译期被拒：`fail_layout_raw_gap.rs` 的 `.gap(8.0)` 期望 `Token<Length>`，`fail_layout_raw_width.rs` 的 `.width(100.0)` 期望 `SizeRule`，`fail_accessible_name_private.rs` 访问私有模块失败；`pass_layout_public_api.rs` 覆盖全部构建器与 `Element::validate()` 调用形状。

`layout.rs` 的单元测试覆盖：HStack/VStack 的 gap、margin、四种 justify 与负剩余、交叉轴 Start/Center/End 与 Fill、Baseline 与 Stack 基线传播、Fill 权重与 min/max 二次分配、最小和溢出、VStack 几何；Grid 的 Fixed/Auto/Fraction 列、自动行、gap、Auto 列含子项 margin、空轨道与缺列、溢出；Spacer 在 Stack/Grid/根中的填充轴；Adaptive 的 639/640/1023/1024 边界、只测量与排布选中方案、未选方案用会 panic 的布局夹具证明不参与、命中忽略未选方案与方案选择辅助；SplitPane 的水平/垂直几何与 1dp 分隔条/8dp 命中区、最小和溢出与诊断、拖拽/键盘/复位的消息与夹取、锚定 resize 保持与最小压缩、只读分隔条无操作；文本叶 lowering 在缺少工厂时报错、经 mock `LeafMeasure` 测量与真实 `TextMeasure` 接线；布局节点的逻辑子元素顺序与重复设置替换；运行时 hook 替换未知节点、递归穿过 Stack/Adaptive/SplitPane 并接收 box 路径、访问路径与布局节点通知。

`gelv/ui/tests/layout_api.rs` 覆盖公开构建器形状、`Element<M>` 对非 `Send` 消息的兼容、静态诊断原文与深度优先顺序、`SplitRatio`/`SplitState` 的夹取与共享语义；`layout_accessible_name.rs` 覆盖 `AccessibleName` 的原文保留、精确错误消息、panic 文本与 trait 实现；`runtime_layout.rs`、`fixtures_app_layout.rs` 与 `view_geometry_layout.rs` 覆盖布局原语在真实窗口中的挂载、Adaptive 只报告选中方案、SplitPane 窗格与合成分隔条路径、几何读回与语义；`runtime_interaction.rs` 覆盖分隔条拖拽跨出命中区、键盘方向键/Home/End、双击 `on_reset`、只读无操作与 Adaptive 命中选中方案。

`SplitState` 的布局只读快照使 `ChildLayout: Send + Sync` 成立；`SplitNode` 的纯模型入口 `geometry`、`anchor_layout`、`apply_drag`、`apply_key`、`apply_reset` 位于 crate 内，运行时在布局后调用 `geometry` 与 `anchor_layout`、在输入事件中调用调整与复位，并把 `on_resize`/`on_reset` 写入消息队列。`Frame` 的 `StackLayout`/`FrameLayout` 与 HStack/VStack 的 `StackLayout` 共用 `solve_stack`/`stack_positions`，`GridLayout` 使用 `solve_grid`，`AdaptiveLayout` 只路由选中方案，`SplitLayout` 只读共享状态并与 `SplitNode::geometry` 共用 `solve_split`，因此布局、交互与几何读回使用同一套数值规则。
