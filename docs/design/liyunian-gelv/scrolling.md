# 滚动与虚拟化

相关文档：[layout-responsive.md](layout-responsive.md) · [box-model.md](box-model.md) · [focus-keyboard.md](focus-keyboard.md) · [accessibility.md](accessibility.md)

## 1. 它是什么

滚动与虚拟化子系统负责大内容在有限视口里的浏览：滚动容器、滚动条、滚动定位、滚动锚定，以及把大列表里真正需要绘制的项控制在视口附近的虚拟化契约。

它属于原语层和运行契约。它不负责：

- 页面级滚动布局（页面把内容放进 ScrollArea）；
- 表格/树/看板等复杂组件的业务行为（它们以后复用本契约）；
- 富文本或 HTML 渲染内部排版。

## 2. ScrollArea

ScrollArea 是一个可滚动视口：

- 同一时间可沿纵向、横向或两个方向滚动；应用中最常见的是纵向。
- 视口 Box 开启裁剪（见 box-model）；内容沿滚动轴使用无界或足够大的可用空间测量，所以内容可以比视口大。
- 内容尺寸与视口尺寸比较得到最大偏移；状态中的偏移始终被夹在 0 到最大偏移之间。内容缩短导致当前偏移越界时，按新的最大值收敛。
- 滚动条属于 ScrollArea，不拥有独立布局行；绘制滚动条不能引起内容重排或横向抖动。
- 每个实例有显式 ScrollState 句柄：偏移、方向、最大范围、是否正在拖动等；不是全局滚动状态。

`ScrollArea<M>` 的公开构造：`ScrollArea::new(state: ScrollState)`、`.axis(ScrollAxis)`（默认 `Vertical`；`ScrollAxis` 为 `Vertical`/`Horizontal`/`Both`）、`.scrollbar(ScrollBarVisibility)`（默认 `Auto`；`Auto`/`Always`/`Hidden`）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`）、`.on_scroll(M)`、`.child(impl Into<Element<M>>)`（内容槽必填；缺失时 `validate()` 返回「ScrollArea 缺少内容」）。`ScrollArea` 是一个 `Element<M>` 节点（`kind = "scroll"`），运行时把它降为开启 `clip` 的滚动占位盒：占位盒用 `ChildLayout` 钩子（`ScrollLayout`）排版，内容沿滚动轴在无界或足够的可用空间测量，视口/内容尺寸与夹取偏移写回共享 `ScrollState`；滚动条作为 overlay 层由适配层绘制，不进入内容布局。在无界轴声明 Fill 的用法报告布局溢出诊断（`Overflow.unbounded_fill`），不静默猜尺寸。

### 2.1 偏移与滚动状态

- ScrollState 记录当前偏移、目标偏移，以及组件需要的滚动锁定；读取方据此决定滚动条位置、粘性标题与可视范围。
- 内容尺寸、视口尺寸变化时重新计算边界并夹取。
- 滚动事件可以由上层监听；事件在连续滚动期间可节流，但最终偏移必须准确。
- 程序化滚动与用户滚动走同一条状态更新路径，不各自维护一份偏移。
- 模型与公开句柄位于 `gelv_ui::scroll`：`ScrollState` 提供偏移/目标/边界夹取、滚动条几何与 hover/拖动/活动记录、滚动锚定、`scroll_to*`、滚动请求状态（`PendingCorrection`/`Cancelled*`/`Completed` 等）与 `note_scrollbar_activity`；`VirtualListState<K>` 通过 `scroll_state()` 共用同一 `ScrollState`，不另建滚动实例。
- 滚动锚定以稳定 key 或可测锚点为锚：`VirtualListState` 维护当前锚点与 `anchor_index` 缓存，顶部插入/删除、高度回填、贴底追加与上翻阅读都按锚定规则保持阅读位置；锚点删除时选最近存活可见项，不跳顶。
- `on_scroll` 由运行时按每个区域一个 `ScrollNotifier` 节流：滚动输入、程序化滚动、焦点滚入或动画步进导致偏移实际变化后调用 `note_change`，每帧末 `flush` 成至多一条消息克隆入队（可叠加时间窗；`next_deadline` 返回等待到期时刻），最终 `offset()` 准确；纯布局夹取导致的偏移收敛不触发 `on_scroll`。

## 3. 输入与滚动链

- 鼠标滚轮、触控板、拖动滚动条、键盘（方向键、PageUp/PageDown、Home/End 视上下文）以及程序化滚动都能驱动同一个偏移。
- 一个方向的滚轮先给最内层可滚动容器；当它已到达该方向的边界仍有剩余时，剩余量传给外层可滚动容器，这就是默认的滚动链。
- 横向与纵向分别判断；一个轴不能滚不妨碍另一个轴。外部明确设置为锁定/不参与链的容器例外，但必须是原语选项，不让页面私自截断。
- 默认在边界处夹住，不反弹、不发散。v0 不做弹性回弹。
- 当焦点进入遮挡的控件或键盘移动活动项时，让该控件/项以最小必要滚动进入视野；已完全可见时不滚。不要无条件居中导致页面跳动。
- 在嵌套滚动里，方向键等键优先由当前焦点控件消费；未被消费的键才沿焦点/祖先关系交给滚动。不能一次操作同时滚两个父容器。

运行时接线：滚轮/触控板增量由适配层换算为 dp 后进入滚动链（`ScrollState::scroll_chain`：最内层先、边界余量传外层、轴独立、不反弹）；键盘滚动命令经焦点目标 `scroll:<handle>`（`FocusTarget` 标签「滚动区域」、`scrollable(true)`，默认参与 Tab 顺序）由 `KeyDispatcher` 产生 `KeyCommand::Scroll`；滚动条 thumb 拖动/轨道按页经指针捕获与滚动条模型处理，指针离开轨道或窗口仍继续、松开释放。焦点变化的最小必要滚入：运行时只在焦点目标变化的那一帧，沿包含该目标的滚动链（最内层在前）调用 `ScrollRuntime::reveal_rect`，已完全可见不滚、不居中，偏移改变时同一帧再收敛一轮布局；文本输入的光标/选区滚入由文本输入运行时按同一 `reveal_rect` 协议处理。浮层内容内的焦点目标与内容内 `ScrollArea` 的焦点滚入当前未接。

## 4. 滚动条

- 用 overlay 式滚动条：占位时不压进内容布局，不在出现/消失时改变内容宽度。
- 颜色、轨道、圆角、粗细来自语义 token；高对比主题下仍可辨识；thumb 与轨道要有足够对比度。
- 最小 thumb 尺寸保证可拖动；轨道点击按页滚动；拖动 thumb 使用指针捕获，滚出轨道仍继续，松开释放。
- 自动显示规则：滚动或指针靠近时出现；空闲后按动效 token 淡出。键盘用户不依赖临时出现的视觉滚动条，可用键盘滚动与无障碍动作。
- 滚动条可以视觉隐藏，但不能让鼠标用户无法发现内容可滚动；必要时保持轻微可见。
- 滚动条 thumb 的拖拽不会触发内容选择或文本选中。

实现：滚动条由适配层（`adapter/scroll.rs`）按滚动条几何 overlay 绘制，轨道/thumb 颜色来自语义 token；`Auto` 在滚动输入或指针靠近时出现并空闲后按 `ScrollbarFade` 淡出，淡出截止时间参与帧调度；滚动条区域命中优先于内容，按下/拖动消费指针且不触发内容选择/点击；`Hidden` 仍可滚轮、键盘与程序化滚动，`Always` 恒显示。滚动条视觉只改绘制层，不进入内容布局或命中内容区。

## 5. 滚动锚定

滚动锚定解决“阅读中内容在视口上方变化导致跳动”的问题。

- 内容在可见区域上方插入/删除/改变高度时，优先保持当前第一个可见项的屏幕位置不变，通过调整偏移抵消变化。
- 以稳定 key 的可见项或可测锚点作为锚点；没有 key 的普通容器可用测量的边界矩形作锚点。不得仅用“现在滚动条在多少”作为锚点。
- 用户正在主动滚动时，不强制套用锚定；程序化滚动（如滚动到某条消息）应压过锚定，直到该操作完成。
- 锚点项被删除时，选最近的仍存活可见项作为新锚点；不跳到顶部。
- 如果用户本来贴底（在底部容差内）且新内容追加，应继续贴底；用户已经向上读旧内容时，追加不改变阅读位置。
- 锚定不应为每个项目都做额外全量测量；只需要可见附近的信息。

## 6. 虚拟化

### 6.1 职责

虚拟化让一个包含大量逻辑项的列表只实际测量、绘制、绑定事件视口附近的项目。它属于基础能力：邮件列表、消息列表、搜索结果、长文档索引都会使用。

VirtualList 的输入契约：

- 逻辑项数量和每项稳定 key；
- 每项内容构建方式；
- 固定高度或估计高度；可变高度时由实际测量回填；
- overscan（视口外额外实现几项缓冲）；
- 滚动位置查询与滚动到 index/key；
- 选择、焦点、活动项按 key 记录。

### 6.2 内容与测量

- 可见项与 overscan 项被实现（realize）；其余只保留逻辑元数据与估计尺寸。总滚动高度由已测尺寸与未测估计综合得出，并随测量修正。
- 可变高度：越界项先使用估计高度；测量后修正总高度。修正必须保持读取位置稳定（滚动锚定），避免列表反复跳。
- 可用宽度、字体、样式、UI 缩放改变时，已测高度失效并重新测量；保留滚动锚点和焦点。
- 稳定 key 必须唯一；重复或缺失 key 是错误。选择、焦点、展开状态绑定 key，不是临时数组下标。
- 插入/删除/重排后，逻辑数据先变，虚拟化层根据 key 重新定位：已滚动到 key 的请求仍指向同一项；正在阅读的位置按锚定规则保持。
- 正在读取或编辑的项不应被回收掉而丢输入状态。虚拟化只回收真正不必要且无状态依附的绘制单元。

### 6.3 焦点

- 列表有一个逻辑焦点作用域。方向键移动活动项时，该项必须被实现并滚入视野。
- 用户手动滚动使活动项滚出视口时：保留逻辑焦点与活动项；可用于无障碍的集合信息仍准确。若焦点元素被回收，适配层要维护“虚拟化的焦点”并把焦点在重新实现时恢复，不能把焦点丢回根。
- 焦点滚入使用最小必要滚动，不用动画或以 motion 规则执行。
- 打开浮层后焦点由浮层接管；关闭后回到同一逻辑项（可能先滚回视野）。

### 6.4 滚动到目标

- 支持按 key/index 滚动到可见：对齐方式 Start/Center/End/Nearest；未知高度时先按估计，测量后再修正一次，不允许反复抖动。
- 请求作用于列表的 ScrollState；不创建独立滚动实例。
- 目标在数据更新后被删除时，请求明确失败或被取消，不错误滚到别的项。

### 6.5 VirtualList 组件与运行时实现

`VirtualList<K, M>`（定义在 `gelv_ui::virtual_list`，`gelv_components` 根重导出）的公开构造：`VirtualList::new(count, key_at: impl Fn(usize) -> K + 'static)`、`.item(build: impl Fn(usize) -> Element<M> + 'static)`、`.state(VirtualListState<K>)`、`.item_height(VirtualItemHeight)`（默认 `Estimated(tokens::SPACE_10)` = 96dp）、`.selected_key(Option<K>)`、`.overscan(usize)`（默认 4）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`；`height(Hug)` 取内容总高度并夹到可用高度）、`.auto_scope(bool)`（默认 true：自动包 `FocusScope(Role::List)`；false 时不包、由调用方自带作用域，如 Select 的 ListBox）、`.typeahead(impl Fn(usize) -> Option<String> + 'static)`（惰性可见标签来源：`Some` 可匹配/跳转、`None` 禁用/跳过）、`.reveal_initial_active(bool)`（默认 false：`selected_key` 作初始活动项时首帧滚入视野）。静态校验按 item → state 顺序报「VirtualList 缺少 item 构建器」「VirtualList 缺少 VirtualListState」。默认元素树形状是 `FocusScope`（`Role::List`，roving 纵向 `OnConfirm`、`wrap=false`、`home_end=false`、`typeahead=false`）包 `VirtualListNode`（`kind = "virtual_list"`，`children()` 为空；实现项是运行时产物）；`auto_scope(false)` 时直接是 `VirtualListNode`。

- 运行时为每个列表身份路径保留一个类型擦除内核（跨帧保留活动/选中 key 与稳定 id 映射）；每帧只对实现集合 `realized()`（可见项 ± overscan + 固定项：活动项、焦点/持有 IME 的项、打开浮层锚点项）调用 `key_at` 与 `item` 闭包一次并缓存实现元素；未实现项只保留逻辑计数与估计高度。
- 布局把节点降为与 `ScrollArea` 同构的裁剪占位盒（`VirtualListLayout: ChildLayout` + `ScrollMount`，复用列表的 `ScrollState`，滚动条固定 `Auto`）；子项只含本帧实现项，按项前缀顶部 `tops` + 偏移 `offset_y` 平移并裁到占位盒的可见区。布局后按实测 border box 回填项高度（`report_item_height_at`），`Fixed` 模式忽略回填；总高度/偏移/视口变化或 `PendingCorrection` 刚完成时在 `MAX_MOUNT_PASSES` 内再跑一轮“求值→布局”。
- 稳定 key 身份段：每项在身份路径里占 `/@<id>` 段（如 `/0/c/@7`、根列表 `/c/@0`）；id 是单调数字，按“逻辑索引 + 同一 key”复用（滚动回收再回来身份路径不变；同一索引 key 变化或越界清理后分配新 id）。实现项外不构建元素/交互目标/语义节点/几何；活动项（`active_index`）始终是模型实现集合的固定项，滚出视口也不回收，焦点目标保留；选中/活动按稳定 key 记在 `VirtualListState`（惰性模式逻辑索引缓存，不做每帧 key 扫描）；滚回时重建并复用原 id。
- 键盘与焦点：焦点位于列表项内时，运行时在 `KeyDispatcher` 之前拦截 Plain 方向键/Home/End/PageUp/PageDown：只移动活动项（默认首尾夹取、Page 按可见行数、跳过当前实现窗口内已实现且行根目标禁用的行；在 `Role::ListBox` roving 作用域内：PageUp/PageDown 不绑定、按 roving 配置环绕、带 `typeahead` 标签来源时跨全量逻辑项跳过 `None` 项），`reveal_active()` 以 `Nearest` 最小必要滚入（`PendingCorrection` 在目标实测后修正一次）并请求焦点；Enter/Space 仍走 `FocusModel` 的 `RovingConfirm` 激活行自身的 `Pressable`（行的 `on_press`，不是列表级事件）。设置 `typeahead` 标签来源后，焦点在列表项内的字符键先于焦点模型被拦截：1 秒缓冲 `TYPEAHEAD_WINDOW`、忽略大小写前缀、跳过标签开头空白、当前活动项仍为前缀保持、否则从活动项之后环绕、完整缓冲无匹配退回最后字符、只移动不提交（非字符键/指针按下/浮层开关清空缓冲）。`Role::ListBox` roving 作用域内指针悬停把启用项设为活动项（指针移出保留）。指针点击行或行内子元素后活动项同步到焦点所在项。`selected_key` 用于 roving 初始落点（无活动项时以选中项为活动项；`reveal_initial_active(true)` 时首帧滚入视野）与集合语义索引；惰性模式下 `selected_key` 变化时做一次 O(n) `key_at` 扫描（不设置/不变时 0 次，不在每帧/滚动路径）。
- 集合语义：`semantic_frame` 把内核的 `collection_extras()` 填入 `SemanticNodeExtras.collection`：容器信息落在最近的活动 `FocusScope` 语义节点（默认自动作用域是 `List`；`auto_scope(false)` 时是外层作用域，如 Select 的 `ListBox`）`Collection::container(total)`，每个实现项 `{list}/@{id}` `Collection::item(total, index)`；总数是逻辑项数，未实现项照常计数；浮层内容内的虚拟列表键经 overlay origin 映射回元素身份路径；语义 walker 的 `virtual_list` 分支遍历实现项缓存。
- 重复 key 诊断：实现窗口内发现同一 key 两个索引时记 `UiError`「`VirtualList key 重复：index i 与 index j`」（在下一轮布局以可读 `UiError` 结束宿主并记入诊断）；不做 10k 项全量 `key_at` 扫描，只有两个重复项同时落入实现窗口时才被诊断。
- 滚动到目标：`scroll_to_index`/`scroll_to_key` 在模型里以当前/估计高度先落点，目标未实测且为 `Estimated` 时进入 `PendingCorrection`，实测回填后按真实高度修正一次并完成，不反复抖动；目标 key 缺失/越界/用户滚动/新请求替换/取消请求时按 `Cancelled*` 或替换处理。布局使用占位盒 lowering 时的 `tops`/偏移快照；父层直接对共享 `ScrollState` 做程序化动画时占位盒位置下一帧收敛。
- 限制：v0 只支持纵向虚拟化（无横向虚拟化）；没有滚动条 builder（固定 `Auto`），没有列表级 `on_scroll` 或列表级激活事件（行的 `on_press` 是消息来源）；行内/逻辑项 typeahead 只在设置 `typeahead` 标签来源时可用（按逻辑索引惰性取标签，不物化全量元素）；项需自身可聚焦（如带 `on_press` 的 `ListRow`）才能成为活动焦点落点，纯静态项不建焦点目标；未设置标签来源时禁用行跳过只对当前实现窗口内已实现的行生效（窗口外未实现的行按启用处理，移动后下一帧实现，若届时禁用则焦点停留原处、活动项不回退）；`VirtualListState` 保持 `Send`：惰性 key 闭包按线程登记在 `LAZY_KEY_SOURCES` 线程局部表（`LazyVirtual` 只存数字句柄），页面/运行时在 UI 线程配置与解析，跨线程 lazy 解析/drop 不受支持；`Fixed` 模式忽略高度回填；`selected_key` 变化的一次 O(n) 扫描是权衡。

## 7. 性能与数量边界

- 每帧工作量由“视口可见数 + overscan”决定，而不是逻辑项总数；不得每帧对全量数据做 O(n) 布局/绑定。
- 基准场景至少 10,000 项；100,000 项作为压力测试。滚动帧预算与输入延迟按 engineering 文档要求。
- 高度估计偏差只造成一次修正，不形成重新滚动的循环；快速甩动时不能因测量排队而卡顿。
- 不为不可见项目创建昂贵资源（图片解码、富文本布局、事件对象）；内容构建由实现层按需调用。
- 运行时回归覆盖 10,000 项惰性 CPU 与真实窗口测试（首帧 `item` 调用 ≤ 32/可见+overscan 量级；滚到中段旧项回收、稳定 id 复用）；每帧工作量 = O(可见 + overscan + 固定项)，锚点/高度回填/待修正无全表 key 扫描；重复 key 诊断不做全量扫描。项目高度估计偏差只造成一次修正（`PendingCorrection`），不形成滚动循环。

## 8. 无障碍

- `VirtualList` 暴露 `List` 容器（`FocusScope` 身份路径，`Role::List`）与实现项 `ListItem`（行根 `Pressable`）语义；集合信息 `Collection` 填入容器（总数为逻辑项数）与每个实现项（总数 + 逻辑索引）；未实现项不建语义节点但计数不丢，选中与活动状态按稳定 key 保留，roving 活动项通过行根 `Pressable` 的 `selected`/焦点状态暴露。列表项可被 `Select`（`ListBox`/`ListBoxOption`）或 `ListItem` 动作访问；方向键移动不产生 live 播报；Enter/Space 激活行自身 `on_press` 走与指针相同的入口。
- `ScrollArea` 目前在 `FocusModel` 中注册焦点目标 `scroll:<handle>`（标签「滚动区域」，`scrollable(true)`，默认参与 Tab 顺序，可接收 `KeyCommand::Scroll` 滚动命令），但尚未建立对应语义节点，可滚动范围/当前偏移/`ScrollPattern` 等 UIA 信息未接；辅助技术目前只能通过键盘焦点目标与内容项语义到达可滚动内容。这是当前实现边界，不是页面需要补的业务逻辑。
- 焦点跟随逻辑项（见 §6.3）：活动项滚出视口后被回收仍保留逻辑焦点与焦点目标，重新实现时恢复；焦点环由窗口级焦点层绘制，不被滚动区或圆角裁剪吞掉。滚动条不是唯一可操作性来源；键盘滚动、滚动条拖动、滚轮与程序化滚动驱动同一 `ScrollState`。
- 真实 UIA/Narrator 人工门禁与中文输入法人工验收见 [accessibility.md](accessibility.md) 与 `docs/notes/2026-12-27-a11y-gate.md`，当前未完成。

## 9. 验收

- 嵌套滚动链：内层滚到边缘才传外层；一个轴独立；键盘焦点不被双重滚动；无回弹。
- 滚动条拖动、轨道点击、自动显隐不改变内容布局；高对比与 200% 缩放仍可辨识可拖动。
- 在顶部插入内容时保持当前阅读位置；贴底追加时继续贴底；用户上翻后不被拉到底。
- VirtualList：10,000 项滚动稳定；可变高度、快速滚动、窗口宽度/字体变化后无持续跳动；选中与焦点按 key 保留。
- 长列表中键盘上下移动、PageUp/Down、焦点滚出再滚回不丢失；浮层关闭后焦点回到同一逻辑项。
- 无障碍树里列表总数、当前项与焦点正确；ScrollArea 可被辅助技术操作。

## 10. 交接

- 布局约束与 Fill 在滚动中的限制：[layout-responsive.md](layout-responsive.md)
- 裁剪与 Box：[box-model.md](box-model.md)
- 焦点滚入与键盘上下移动：[focus-keyboard.md](focus-keyboard.md)
- 动效与减少动态效果：[motion.md](motion.md)
- ListRow、ScrollArea、VirtualList 组件： [kernel-components.md](kernel-components.md)

