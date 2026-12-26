# 内核组件

相关文档：[component-api.md](component-api.md) · [foundation-scope.md](foundation-scope.md) · 各子系统设计文档

## 1. 它是什么

内核组件是格律公开的基本组件词汇。它们由原语和 token 构成，产品无关，跨页面复用；页面只用它们与布局原语组合出具体界面。

不属于内核组件：邮件列表/阅读器、项目看板、时间线、命令面板、日历、数据表格、富文本编辑器、图表、设置页布局等。那些是产品组件或上层组合。

本文覆盖 v0 内核组件全集。新增内核组件要更新本文档与系列索引；页面不能自造与它们重复的基础控件。

## 2. 共同契约

### 2.1 API 形状

所有组件遵守 [component-api.md](component-api.md)：

- 构造函数表达“它是什么”；链式方法表达“怎样”和“发生什么”；槽位表达“里面有什么”。
- 变体、尺寸、语义状态用闭枚举/语义构造器；不接收裸颜色、裸字号、裸宽度、裸阴影。
- 事件按动作命名：on_press、on_change、on_submit、on_select、on_dismiss、on_open_change。组件发类型化事件，不执行异步业务。浮层的关闭请求遵循 [overlays.md](overlays.md) §6.2：组件设置了 on_dismiss 时只发 on_dismiss(reason)，否则发 on_open_change(false)；打开请求只走 on_open_change(true)。
- 父层控制业务状态（value、selected、disabled、loading、error）；组件只保留短暂表现状态和显式交互句柄（TextInputState、ScrollState、浮层打开状态等）。

### 2.2 尺寸

- 控件尺寸使用 ControlSize：sm、md、lg，对应 size.control.sm/md/lg 的高度 token。
- 图标尺寸使用 size.icon.sm/md/lg。
- 任何可点击目标不得小于 size.hit.min；视觉图形可以更小，命中区不能小。
- 组件不得自带未登记的固定宽度；宽度由父布局的 Fill/Hug、约束与属性决定。输入类默认可在表单中 Fill，按钮默认 Hug。

### 2.3 标签、帮助与错误

- TextField、TextArea、Select 等输入组件带统一的字段框架：可见标签、可选说明、错误文字。标签、说明、错误必须与其控件建立无障碍语义关联。
- 如果调用方选择不显示标签，仍必须提供可访问名称；placeholder 不能代替标签。
- 错误用颜色之外还提供文字与语义（aria-invalid/描述）；字段布局在错误出现时尽量不使相邻控件大幅跳动。
- IconButton 与无可见文本的控件必须传入可访问名称。

### 2.4 状态

每个交互组件完整覆盖其适用状态：

~~~text
default / hover / pressed / focus-visible / disabled / selected / loading / invalid
~~~

状态值与绘制来自 token；不靠页面来补 hover 色。loading 与 disabled 要阻止重复激活。焦点环完整可见，见 [focus-keyboard.md](focus-keyboard.md)。所有事件在 disabled 下不触发。

### 2.5 语义

每个组件生成正确的无障碍角色、名称、状态与动作，见 [accessibility.md](accessibility.md)。视觉文本与语义名称一致；装饰图标隐藏；信息图标提供名称或替代文字。

## 3. 展示组件

### Text

- 作用：展示静态纯文本；由排版层排版。
- 变体：heading、title、body、bodystrong、label、caption、code，对应 type.* 角色。
- 可调：tone（primary、secondary、muted、disabled、onAccent、danger 等语义色；tone `onAccent` 取 `color.text.onaccent`）、align、wrap、max_lines、overflow（Clip/Ellipsis）。
- 事件：无；不可聚焦；不接受编辑输入。需要可编辑用文本输入组件，需要可点击用 Button。
- 无障碍：静态文本语义；装饰性文字可显式隐藏。Tone 不改变语义角色，disabled tone 不能替代真正禁用控件。

### Icon

- 作用：展示矢量图标。
- 变体：由图标名标识；尺寸用 icon size；颜色继承当前文字语义 tone，或显式语义 tone。
- 事件：无；不可聚焦。可点击图标必须用 IconButton。
- 无障碍：默认装饰性（对辅助技术隐藏）；独立信息图标或图标按钮必须提供名称。图标不是按钮。
- 约束：一套统一的网格、描边与光学对齐规则；不得把 emoji 当系统图标使用。图标集可以按需扩充，但大小、对齐与语义命名统一。

### Image

- 作用：显示位图或矢量图像，支持头像、插图、附件预览等。
- 属性：来源、适合模式（Cover/Contain/原尺寸的受限模式）、尺寸/纵横比、圆角裁剪、alt（信息性图像必填，装饰性可空）。加载中/失败有占位或回退；布局预留尺寸，避免加载后跳动。
- 状态：loading、loaded、error、empty（无图）。
- 事件：无业务事件；可带 on_load/on_error 供上层处理。不可聚焦。
- 约束：解码异步、不阻塞 UI；卸载取消；大图/远程图策略在上层（如邮件隐私保护）。图像只接受语义色/样式，不因主题改变内容。

### Surface

- 作用：统一背景、边界、圆角与抬升的容器，是所有面板/卡片/浮层表面的基础。
- 变体：按 elevation 等级选择（flat、raised、overlay、modal），同时应用配对 surface 与 border token；不单独拼背景色与阴影。
- 子项：任意内容；可按圆角裁剪。
- 事件：无交互事件；不可点击。需要点击的卡片由上层组合交互元素或提供明确的 on_press 包裹组件（以后另立组件）。
- 无障碍：无独立角色，除非带语义标题成为 Group；不因有背景就成为按钮。

### Divider

- 作用：分隔视觉区域。
- 属性：水平/垂直、线宽/颜色语义角色、可选 inset。
- 无障碍：有分隔语义时暴露 Separator；纯装饰可隐藏。不可聚焦，不承载文字（带标签的分隔不是 v0 内核）。

## 4. 操作组件

### Button

- 作用：触发一次动作。
- 变体：primary、secondary、quiet、danger。尺寸：sm、md、lg。
- 解剖：文本 label；可选前置/后置图标槽；loading 时保持稳定尺寸并显示忙碌状态。
- 状态：default、hover、pressed、focus-visible、disabled、loading。
- 事件：on_press。loading 或 disabled 时不重复触发；按下时焦点不丢失。
- 键盘：Tab 可聚焦；Enter 立即激活；Space 按下显示 pressed，在按钮内释放才激活。不用键盘重复触发破坏性动作。
- 约束：标签是文本，不接受任意 UI 子树；需要复杂内容用布局组合或上层产品组件。没有 toggle 语义（切换按钮以后另设）。
- 无障碍：role button；名称来自 label；loading 时暴露 busy；图标装饰隐藏。

### IconButton

- 作用：无文本的图标动作按钮。
- 变体：与 Button 同类变体与尺寸；图标尺寸按 icon size；可带工具提示（不是可访问名称的替代）。
- 事件、键盘、状态：与 Button 相同。
- 约束：必须提供名称；命中区不小于 size.hit.min；没有可见名称时禁止静默发布。
- 无障碍：role button；可访问名称显式给出；图标本身隐藏。

## 5. 输入组件

所有输入组件共用字段框架与 TextInputState/受控值模型，遵守 [text-input.md](text-input.md)。

### TextField

- 作用：单行纯文本输入。
- 属性：TextInputState、可选值/初始值、label、description、error、placeholder、前置/后置图标槽、清除动作、只读、禁用、尺寸。
- 状态：default、hover、focus-visible、disabled、readOnly、invalid；loaded? 不适用。
- 事件：on_change（已提交文本变化）、on_submit（Enter）、on_focus、on_blur。
- 键盘：按文本输入规则；Enter 提交，Tab 离开，不清除文本；剪贴板换行归约为空格。
- 无障碍：textbox 角色；label 关联；invalid/readOnly 状态和描述暴露。清除按钮有名称并可通过键盘访问。

### TextArea

- 作用：多行纯文本输入。
- 属性：TextInputState、label/description/error、placeholder、只读、禁用、高度策略（固定可见行数或自动增高）、最大可见高度、尺寸。
- 行为：Enter 插入换行；自动增高到最大高度后内部滚动；v0 不提供手工拖拽改大小；Tab 走焦点顺序。
- 事件：on_change、on_submit（若启用显式提交键或外部动作）、on_focus、on_blur。
- 无障碍：多行 textbox；其余同 TextField。

### Checkbox

- 作用：选择一个或多个独立选项。
- 属性：checked、indeterminate（只影响选择状态，不改变 onChange 值）、label、禁用、invalid、尺寸。
- 事件：on_change(next: bool)。indeterminate 时点击是明确选中/取消选择，结果值由控件约定并文档化。
- 键盘：Space 切换；点击标签也可切换。
- 无障碍：role checkbox；名称来自 label；checked/mixed 状态准确。
- 约束：不是即时开关；用于可提交的表单选择。

### Radio

- 作用：一组互斥选项中选择一个。
- 形态：由 RadioGroup 管理当前 value 与变更事件，内部提供多个 Radio 项；每项有 label、可选禁用。组有可访问名称。
- 事件：on_change(value)，仅用户选择时触发。
- 键盘：Tab 进入组时停在选中项（无选中则首项）；方向键移动焦点并选中；Space 选中当前焦点项。
- 无障碍：radio 角色与组语义；checked 状态、组名称、方向键行为齐全。取消选中只能选择组内另一个值；不允许通过再点当前项取消（除非上层单独处理）。

### Switch

- 作用：立即生效的布尔设置。
- 属性：checked、label、禁用、invalid、尺寸。
- 事件：on_change(next: bool)；点击标签/控件切换，Space 切换。
- 无障碍：role switch；checked 状态准确；有名称。
- 约束：用于立即生效的设置；需要提交的表单选择用 Checkbox。

### Select

- 作用：从一组选项选一个值。
- 属性：value、选项集合（value、label、可选 disabled）、placeholder、label/description/error、禁用、invalid、尺寸。
- 行为：闭合状态显示当前标签或占位；打开使用浮层 Menu/Listbox 契约；单选用方向键、typeahead（按可见标签）、Enter 确认、Esc 取消；关闭后焦点回触发按钮。支持滚动与虚拟列表（大选项集）。
- 事件：on_change(value)、on_open_change；打开/关闭由浮层生命周期提供。
- 无障碍：combobox 角色，expanded/controls 关系，选项 listbox/option 角色；当前选中项可读。
- 约束：v0 只做单选；不提供异步搜索/分组/多选，以后另加组件或协议，不偷塞 switch 参数。

## 6. 组织与集合组件

### Tabs

- 作用：在同一上下文切换并列内容视图。Tabs 组件包含标签列表与面板关联。
- 属性：当前 selected key（受控）、tab 项（key、label、可选图标、禁用）、对应面板；尺寸/变体统一。
- 行为：同一时刻一个选中项；Tab 键进入选中标签，左右方向键在标签间移动并自动激活，Home/End 到首尾；Tab 移出到面板/下一焦点。内容面板按 selected 显示，未选面板不占布局；面板内容状态由页面决定是否保留。
- 事件：on_change(key)。
- 无障碍：tablist/tab/tabpanel 角色；selected 状态；标签与面板关联名称；无鼠标专属操作。
- 约束：标签只放短文本与可选小图标；超多标签时水平滚动，不能挤成多行失去 tab 语义。复杂路由导航不是 Tabs。

### ListRow

- 作用：列表/集合中的一行，用来排版条目内容并表达选中、激活。
- 解剖：leading、trailing 是命名槽位，放头像、图标或行内动作；title、description、meta 是纯文本字段，title 必需且是行名称来源，description 与 meta 默认单行省略；高度随内容或固定 token；选中状态由父层传入。
- 状态：default、hover、selected、focus-visible、disabled。
- 事件：on_press；行被激活（Enter/Space 或指针单击）时发出，选择与激活语义由应用映射为消息；是否可点、是否正在编辑由父层决定。在托管列表中行本身不重复建立 Tab 停靠点，由列表使用 roving focus。
- 无障碍：单独可交互时是 button/listitem 等价语义；在列表内是 listitem，带选中状态；不允许没有动作的行显示可按压反馈。
- 约束：这不是产品邮件行/项目行；业务行由它加 leading/trailing 内容或加产品行组合（若确需新槽，先证明是通用语义）。

### ScrollArea

- 作用：滚动视口组件，具体机制见 [scrolling.md](scrolling.md)。
- 属性：滚动轴、ScrollState、滚动条显示策略、离屏内容裁剪；内容可大于视口。
- 事件：on_scroll（可节流），最终值准确。
- 无障碍：可滚动区域语义、键盘与辅助技术滚动动作。

### VirtualList

- 作用：大列表的虚拟化容器，机制见 [scrolling.md](scrolling.md)。
- 属性：count、稳定 key、item builder、固定或估计高度、overscan、父层受控的选中 key（selected_key，用于 roving 焦点落点与集合语义）、滚动状态；支持 scroll_to_key/index。
- 行为：只实现视口附近项；保留逻辑焦点与选中；可变高度测量修正但保持阅读锚点。活动项（roving 焦点）是按稳定 key 保留的组件内部短暂状态，不是父层属性，也不产生事件；方向键/Home/End 只移动活动项并滚入视野，Enter/Space 或指针单击调用行的 on_press 完成选择与激活。
- 无障碍：list/listitem 集合语义、总数与当前索引；未实现项不丢计数。

### SplitPane

- 作用：带可拖拽分隔条的双窗格布局，机制见 [layout-responsive.md](layout-responsive.md)。
- 属性：方向、两个窗格内容、每侧最小尺寸、初始比例/状态、分隔条命中区、是否可拖拽。
- 事件：on_resize（最终值准确，拖动时可节流）；可选 on_reset。
- 键盘：焦点在分隔条上时方向键调整，Home/End 到约束边界；双击复位。分隔条有名称（如“调整侧栏宽度”）。

## 7. 浮层与反馈组件

具体层叠、锚定、模态与关闭原因见 [overlays.md](overlays.md)。

### Tooltip

- 作用：为触发元素提供简短的补充描述。
- 行为：hover 延迟出现、键盘焦点触发可立即出现；Esc/离开/失焦隐藏；不抢焦点、不可交互、不能包含按钮或必需信息。同一时间最多显示一个 Tooltip。
- 无障碍：文本作为触发者 description；触发者本身必须有名称；Tooltip 自身不建立焦点节点。
- 约束：内容只放短文本（不堆复杂排版）；触屏/无 hover 场景不能依赖它存在。

### Menu

- 作用：一组可执行动作的弹出列表。
- 解剖：菜单项（label、可选图标、可选快捷键提示、禁用）、分隔线；点击外部/Esc 关闭；v0 只有单层菜单。
- 事件：on_select(key)、on_open_change、on_dismiss（关闭请求协议见 §2.1 与 [overlays.md](overlays.md) §6.2）；动作由应用处理，Menu 不执行命令。
- 键盘：焦点进入菜单项，上下移动，Enter/Space 激活，Esc 关闭并归还，首字符 typeahead；跳过禁用项。
- 无障碍：menu/menuitem 角色，expanded 状态在触发者；快捷键提示可读但不代替实际键处理。
- 约束：仅动作，不放任意表单/大段内容（用 Popover）；不嵌套子菜单。

### Popover

- 作用：锚定在触发元素旁的非模态浮层容器，承载任意内容。
- 属性：锚点/触发者、内容槽位、首选位置、是否点击外部关闭、是否聚焦内容；没有独立外观变体，使用 Surface + elevation.overlay。
- 行为：Esc 关闭；外部点击按策略；不设遮罩、不做焦点陷阱；关闭后焦点回触发者（若之前在内）。
- 事件：on_open_change、on_dismiss(reason)（关闭请求协议见 §2.1 与 [overlays.md](overlays.md) §6.2）。
- 无障碍：触发者暴露 expanded/controls 关系；内容有语义；不以 Popover 代替必须模态的操作。

### Dialog

- 作用：模态确认、设置或需要独占上下文的短任务。
- 解剖：可访问标题（必需）、可选描述、内容区、actions 区、可选关闭按钮；尺寸用语义档位。宽度受视口约束，长内容滚动；操作区留在视野内。
- 行为：模态（遮罩、焦点陷阱、背景 inert、Esc 可关闭），初始焦点为声明项或第一个可交互项，关闭后回触发者。点击遮罩是否关闭可配置，危险确认默认不因误点关闭。
- 事件：on_open_change、on_dismiss(reason)（关闭请求协议见 §2.1 与 [overlays.md](overlays.md) §6.2）；actions 中的按钮自行发事件。加载中禁止重复提交但不要销毁焦点。
- 无障碍：dialog 角色与模态语义；名称来自标题，描述来自可选描述；焦点循环正确。
- 约束：不用于简单轻量提示（用 Toast/Tooltip/Menu）；不在 Dialog 里塞完整页面；嵌套模态要谨慎并仍遵守栈规则。

### Toast

- 作用：短暂通知系统级结果或背景消息。
- 解剖：文本信息、可选状态图标、可选单个动作、可选关闭；语义 tone（info/success/warning/danger）。
- 行为：不抢焦点；默认显示约 4 秒，悬停/聚焦可暂停自动消失；可配置手工关闭；最多堆叠 3 条，其余排队，超出时间策略由 toast 规则管理。含需要用户行动的关键错误不能只靠短暂 Toast。
- 无障碍：live region 播报（通常 polite，错误用 assertive）；有可访问名称与值；可交互 Toast 的控件必须能被键盘到达，不能只靠 hover。

### Spinner

- 作用：表示正在进行的非定量等待。
- 属性：尺寸、语义 tone、可访问名称/文本。
- 行为：动画只表达忙碌；减少动态效果下停止旋转但保留可见加载语义（文本或静态图形）。不抢焦点。
- 无障碍：role progressbar 或 status，名称表达“加载中”；不是按钮，不响应点击。

### Progress

- 作用：表示 0–100% 的确定性或不确定性进度。
- 属性：value（0..1）、是否不确定、可见标签、语义 tone、尺寸。
- 行为：不确定进度不伪造百分比；确定性进度值改变通过状态传入；不自动回退到 0。
- 无障碍：progressbar 角色，min/max/now 值准确；可见标签与可访问名称一致。减少动态效果下仍能读出变化。

### Badge

- 作用：展示简短计数、状态或标签。
- 变体：neutral、accent、success、warning、danger；尺寸随文字角色；可选状态点/计数格式由上层数据决定。
- 事件：无；不可聚焦；可放在其他组件 trailing 槽，但不改变它们的行为。
- 无障碍：作为文本/状态的一部分可读；纯装饰点隐藏；计数 badge 给出完整含义（如“3 个未读”）而非孤立读数字。颜色之外还要有文字或图标。

## 8. 组件共同的不变量

- 所有内核组件只使用 token、原语和公开组件；不读业务状态、文件、网络，不执行异步。
- 每个适用状态与无障碍语义都被测试；没有“先实现默认态，其他以后说”。
- 同一语义事件只发出一次；disabled、loading 下不产生激活。
- 所有可交互控件有完整键盘路径与可见焦点；焦点环不被裁剪。
- 图标/图片/纯色不能是唯一状态线索。
- 组件的尺寸不因加载态、错误态或 hover 而意外跳动；需要变化时由布局层明确决定。
- 不在内核组件里塞产品业务规则；产品行为由页面组合这些词实现。

## 9. 验收

- 全组件陈列室覆盖：状态、尺寸、主题 profile、长中文/英文、100%–200% 缩放、弹层定位、键盘操作。
- 每个组件有：API 示例、事件记录、无障碍树快照、截图基线、失败/禁用/加载等负向测试。
- 所有组件没有裸样式参数；从页面无法传入任意颜色、阴影、字体、间距；缺词通过组约定补，不在页面拼。
- 事件无泄漏/重复，焦点与浮层关闭可预测；禁用/加载时不产生激活，业务反馈只来自下一次渲染的属性。
- 基础表单可由 TextField/TextArea/Checkbox/Radio/Switch/Select + Button + Dialog 完整键盘操作完成。
- 长列表/虚拟列表配合下，焦点、选中、滚动锚点与浮层关闭后的光标归还正确。

