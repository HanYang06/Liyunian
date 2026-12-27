# 布局与响应式

相关文档：[box-model.md](box-model.md) · [theme-metrics.md](theme-metrics.md) · [scrolling.md](scrolling.md)

## 1. 它是什么

布局与响应式定义格律里多个 Box 如何被排列成界面，以及界面如何在可用空间变化时保持可用。它属于原语层。

- 上游：[box-model.md](box-model.md) 负责单个盒子的尺寸、内边距、边框、测量与排布协议。
- 本文负责把多个盒子排在一起的原语与规则：HStack、VStack、Grid、Spacer、SplitPane、Adaptive。
- 下游：所有组件与页面。页面只组合这些原语，不自己算绝对坐标。

它**不**负责滚动（[scrolling.md](scrolling.md)）、浮层锚定（[overlays.md](overlays.md)）、控件语义（[kernel-components.md](kernel-components.md)）或视觉样式。

## 2. 布局原语总表

| 原语 | 用途 |
| --- | --- |
| HStack | 横向排列，主轴为 x |
| VStack | 纵向排列，主轴为 y |
| Grid | 显式列轨道的二维排布 |
| Spacer | 消费剩余空间，把后续内容推开 |
| SplitPane | 两个窗格加可拖拽分隔条 |
| Adaptive | 根据可用宽度在完整的布局方案间选择 |
| Frame<M> | 供 `Surface`/`Button`/`IconButton`/`Badge`/字段/浮层组件展开的低层带样式容器（不产生语义节点） |

四边间距由 Box 的 padding/margin 负责；原语只提供一个主轴方向的 gap token。ScrollArea 由滚动子系统实现，但在布局意义上是一个可滚动的盒子。`HStack`/`VStack`/`Grid`/`Spacer`/`Adaptive`/`SplitPane` 都是 `Element<M>` 原语，接受 `impl Into<Element<M>>` 子项（`Box` 仍是自己的几何子树）；`Frame<M>` 是组件构造面的带样式容器：`Frame::row()`/`Frame::column()` + `gap`/`justify`/`align`/`width`/`height`/`min_width`/`min_height`/`padding`/`padding_x`/`padding_y`/`background`/`border`/`radius`/`elevation`/`clip`/`child`/`children`，降为带样式 Box 加 Stack/FrameLayout 子项，不产生语义节点。页面通常使用布局原语与内核组件而非直接 `Frame`。

## 3. 共同约束

- 全部原语只消费 Box 协议：父给约束，子报尺寸，父再安排子矩形。原语不能绕过测量直接设子项坐标。
- 所有 gap、padding、最小/最大尺寸、固定尺寸来自度量 token 或布局层算出的结果，不写裸数字。
- 始终从父传给子：可用宽度、可用高度、min/max。布局不知道窗口以外的东西，也不读当前主题。
- 子项沿一个轴 Fill 时，该轴必须有确定的可用空间。例如在高度无限的滚动内容里要求纵向 Fill 是没有意义的；这种用法产生布局诊断，不静默猜一个高度。
- 页面级布局不以绝对坐标为主。出流定位只作原语/浮层机制，见 box-model 第 6 节。

## 4. HStack / VStack

### 4.1 参数

- 主轴对齐：`MainAxis` 的 Start、Center、End、SpaceBetween；剩余为负时都退化为 Start 且间隙不为负。
- 交叉轴对齐：`CrossAxis` 的 Start、Center、End；`Baseline` 只对 `HStack` 有效，`VStack` 使用 `Baseline` 是静态校验错误。
- gap：来自间距 token；相邻两项之间生效，首尾不加。
- 交叉轴“撑满”不靠一个隐式 stretch 开关：子项把该轴尺寸设为 Fill 就填满可用交叉空间。

默认：主轴 Start，交叉轴 Start，gap 由使用场景决定。默认不偷偷拉伸按钮、输入框或文本。构造：`HStack::new()`/`VStack::new()` 链式 `.gap(Token<Length>)`、`.justify(MainAxis)`、`.align(CrossAxis)`、`.width(SizeRule)`/`.height(SizeRule)`、`.child(impl Into<Element<M>>)`/`.children(impl IntoIterator<Item = impl Into<Element<M>>>)`；`Spacer` 是零内容 Fill 项。`Grid` 用 `.columns(impl IntoIterator<Item = GridTrack>)`（`GridTrack::fixed(Token<Length>)`/`fraction(u16)`/`auto()`）、`.column_gap`/`.row_gap`、`.width`/`.height`、`.child`/`.children`。

### 4.2 主轴分配算法

1. 对每个子项做带余量（margin）的测量，先确定非 Fill 项（Hug、Fixed）的尺寸；Hug 在可用约束内收窄，例如文本换行。
2. 扣除 gap、margin 与已定尺寸，得到可分配剩余空间，最小为 0。
3. Fill 子项按权重分剩余空间；分配后夹进各自 min/max。被夹掉的余量再在仍需空间的 Fill 项之间重新按权重分配，直到稳定。
4. 若最小尺寸相加已经超过可用空间，保留每项的最小尺寸并报告可检测的溢出；由滚动或裁剪层处理，不挤压到负尺寸，不自动缩字体。
5. 按主轴对齐放置。SpaceBetween 把剩余空隙均分到项之间；剩余为负时退化为 Start，间隙不为负。
6. 交叉轴按子项自身尺寸与对齐规则摆放；子项交叉轴设为 Fill 时填满父项可用交叉空间。

Hug 项不参与剩余空间的分享；需要随空间伸缩的区域必须声明 Fill 与权重。权重是相对数，不是像素或百分比。

### 4.3 最小宽度与截断

- 文本、输入等有 min-content 约束；父级不能假设“都能缩到 0”。
- 空间不足时，显式选：文字换行、限制行数并省略、裁切、把区域放入 ScrollArea、或用 Adaptive 换布局。不要靠隐式压缩掩盖。
- 逻辑上不可折行的内容（长单词、URL、代码片段）的断行/省略由文本策略参数决定，不由布局 engine 统一硬切。

## 5. Grid

Grid 是受控的二维布局，不是 CSS Grid 的复刻。v0 只支持明确的列与自动行：

- 列轨道：Fixed(长度 token)、Fraction(权重)、Auto。
- 行默认 Auto：由该行子项测出的最大高度决定；不提供显式行轨道。
- 列数固定；子项按行优先自动放入单元；超出则换下一行。
- 不提供 span、dense packing、命名区域。需要跨列或复杂版面时用嵌套的 HStack/VStack 组合，或 SplitPane。
- 行列 gap 各取间距 token；单元格内用对齐属性定位，或让子项尺寸 Fill 填满单元格。

列宽解析顺序：

1. Fixed 列取固定值，Auto 列先按该列内容的固有宽度需求确定；
2. 扣除固定列、Auto 列与列间距；剩余给 Fraction 列按权重分配；
3. 内容在最终列宽下再测量换行与高度；
4. 行高取该行子项的最大高度。

空间不足时遵守子项 min/max 并报告溢出。Grid 不自动隐藏、不自动重新排序；重排由 Adaptive 负责。

## 6. Spacer

Spacer 是一个零内容的 Fill 项，用于把剩余空间吃掉，例如把一组操作推到行尾。它不制造视觉元素，不画背景，不接收输入。

- 一个 Stack 中多个 Spacer 按权重分配剩余空间。
- 不要把 Spacer 当 margin 或固定宽度占位；固定宽度用空 Box 加 token，或更好：改变对齐方式/布局。
- SpaceBetween 已经能解决等距分布，不要用两个 Spacer 重复表达同一件事。

## 7. SplitPane

SplitPane 把一个矩形沿水平或垂直方向切成两个窗格，中间是可拖拽的分隔条。它是三栏工作台、列表/详情等结构的基础。

### 7.1 契约

- 两个窗格各自必须有最小尺寸（`SplitPane` 默认 `min_first`/`min_second` = `space.7` = 32dp，可链式覆盖）；初始比例由 `SplitState`（`SplitRatio` 以百分比表示，`HALF` 为 50%）给出，状态句柄显式持有当前比例，链式 `.first`/`.second`/`.min_first`/`.min_second`/`.draggable`/`.divider_name`/`.width`/`.height`/`.on_resize`/`.on_reset`。
- 分隔条视觉宽度来自 token（实现为 `border.1` = 1dp）；可命中区域至少 8dp（`space.3`），命中区域可在视觉线两侧扩展，不能压到窗格内可点击控件的核心区域。`divider_name` 缺省为 `AccessibleName::from("调整窗格大小")`；`draggable(false)` 时不响应拖拽/键盘调整。
- 拖拽使用指针捕获：从按下到松开，指针离开分隔条甚至离开窗口仍由同一次拖拽追踪；松开结束。拖拽期间指针样式为对应方向的调整光标。
- 调整时实时尊重两个窗格的 min 尺寸和剩余最大尺寸；不能用负宽度或重叠。
- 容器 resize 时：先尽量保持窗格尺寸；空间不足时按 min 约束压缩可收缩的一侧，仍不足则报告溢出。是否折叠成单栏由上层 Adaptive 决定，SplitPane 不擅自让窗格消失。
- 双击分隔条回到初始比例；键盘左/右或上/下按步长调整；Home/End 走到的位置仍受 min 约束；这些快捷键在焦点位于分隔条时生效。
- 尺寸调整通过事件通知上层；拖动期间事件有节流，但最终值必须准确。上层可选择持久化这个状态。不要在拖拽中反复触发整窗重建。
- 实现：`SplitNode` 计算窗格与分隔条几何（命中优先于窗格内容）、`apply_drag`/`apply_key`/`apply_reset`/`anchor_layout`；指针按下/拖动/释放经 `PointerModel` 捕获并写入共享 `SplitState`，`on_resize` 只在比例实际变化时入队，`on_reset` 在双击复位时入队；两窗格 `min_first + min_second` 超过可用内联尺寸时保留最小尺寸并报告可读诊断 `SplitPane 溢出：min_first + min_second > 可用宽度`（不产生负尺寸），运行时将其作为布局/挂载诊断；分隔条有独立焦点目标（`Role::Separator`、名称来自 `divider_name`、`tab_stop`），方向键/Home/End 调整受 min 约束。`SplitPane` 也可放在浮层内容中：窗格/分隔条/命中矩形按内容 laid 树求解，命中与拖拽用宿主表面矩形 + `space.4` 内边距换算为窗口坐标，分隔条目标以 `overlay:<key>/…` 身份键带浮层作用域登记（参与模态陷阱 Tab 循环），内容内分隔条几何读回 `<SplitPane 元素路径>#divider`。

### 7.2 与滚动的关系

两个窗格各自可以包含独立 ScrollArea；分隔条不属于任何一侧的滚动内容。滚动区域必须有明确的最小宽度，否则会在拖拽时抖动。

## 8. 响应式

### 8.1 原则

- 响应式是对 **可用空间** 的反应，不是对“设备类型”猜谜。
- 主要手段是内在可伸缩：Fill、Hug、min/max、文字换行、gap。窗口变大变小不需要专门的分支就一直成立。
- 当结构需要更换（如三栏变单栏）时，用 Adaptive 在完整、始终合法的布局方案之间选一个。不要在组件内部堆一组零散 if 判断宽度。
- 断点以所在容器可用内联尺寸为准，而不是永远看窗口宽度。应用外壳可选窗口级断点；普通组件看自己的容器，避免“窗口够宽但侧栏很窄”时还按桌面版排。

### 8.2 尺寸类

以 token 文件里的断点为源，初值：

~~~text
layout.breakpoint.compact = 640dp
layout.breakpoint.expanded = 1024dp
~~~

可用内联宽度小于 compact 值为 Compact；大于等于 expanded 为 Expanded；两者之间为 Medium。这里的比较对象是可供内容使用的内联尺寸。

Adaptive 原语持有当前可用内联尺寸，选出该尺寸类对应的完整方案。它是受控选择，不是 CSS 媒体查询字符串，也不是全局可变值。公开构造：`Adaptive::new()` + `.compact(plan)`/`.medium(plan)`/`.expanded(plan)`（方案是完整 `Element<M>`）+ `.width(SizeRule)`/`.height(SizeRule)`；按父约束可用内联宽度在布局前选 `SizeClass`（`< compact` 为 Compact、`>= expanded` 为 Expanded、其余 Medium；断点来自 `layout.breakpoint.compact` = 640dp、`layout.breakpoint.expanded` = 1024dp）。只挂载选中方案：未选方案不绑定句柄、不布局、不命中、不进语义树；尺寸变化时重选并重建，共享句柄与焦点按身份保留。`Adaptive` 在浮层内容内按内容树单独解析选中方案。

### 8.3 使用方式

- 先试自然布局：HStack 换 VStack、降低间距、隐藏非关键内容并用菜单收纳，这些要通过清楚的参数与组件结构表达，不是悄悄自动发生。
- 再试 Adaptive：Compact 时显示完整替代结构（例如导航变成抽屉入口、列表和详情只显示一个）；Medium 时可保留两栏；Expanded 时三栏。
- 断点变化要连续地保持滚动位置、焦点与输入状态；不要因为换布局就重建业务状态。
- 不把具体页面的三栏/两栏方案藏进格律。格律提供 Adaptive、断点与 SplitPane；具体方案是产品页面的事。

### 8.4 重排的稳定性

- 窗口拖动期间，尽量只重排受影响子树；可复用的文本测量按“样式 + 可用宽度 + 缩放”缓存。
- 每帧都重新测量是可以接受的实现方式，但不能每帧新建业务状态、丢失焦点、重置滚动或反复加载图片。
- 可用尺寸不变时不重复产生重排。

## 9. 与其它子系统的边界

- **滚动**：ScrollArea 给内容无约束或大可用高度；在其中使用 Fill 高度没有意义，见 [scrolling.md](scrolling.md)。
- **浮层**：锚点位置用最终 border box 计算；浮层层不参与父布局，见 [overlays.md](overlays.md)。
- **排版**：文本换行与固有尺寸由 [typography.md](typography.md) 提供；布局只消费结果。
- **动效**：拖拽分隔条改变的是真实布局尺寸；若视觉上做平滑过渡，只能在 [motion.md](motion.md) 的规则下，并保证最终值正确。

## 10. 不变量

- 布局不读主题明暗，不读业务数据，不做网络/IO。
- 所有子项在父可用约束内排布；无法满足时给出溢出，不产生负尺寸或重叠。
- 同一内容、约束、token 值与缩放下，每次结果相同。
- 默认不拉伸；撑满必须由子项 Fill 明确声明。
- 页面布局不靠绝对坐标；出流只用于浮层和原语。
- 窗口和容器尺寸变化不丢失输入状态、焦点与滚动锚点。

## 11. 验收

- 在 320–1600dp 窗口宽度、100%–200% 缩放下，所有基本 HStack/VStack 页面不出现重叠、负尺寸或文字被非预期压扁。
- Fill 权重按比例分配；min/max 的夹取与二次分配稳定；不可分时通过溢出测试。
- Grid 的 Fixed/Fraction/Auto 列与自动行、gap、单元格对齐正确；无 span 时也不隐式引用 CSS 语义。
- SplitPane 拖到极限、窗口缩小、双击复位、键盘调整、焦点与滚动保持都正确。
- 改用 Adaptive 的 Compact/Medium/Expanded 方案后，滚动位置与输入状态保留。
- 可用宽度连续的缩小过程中不会因布局重排产生抖动或循环。
