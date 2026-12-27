# 焦点、键盘与交互

相关文档：[accessibility.md](accessibility.md) · [component-api.md](component-api.md) · [overlays.md](overlays.md) · [text-input.md](text-input.md)

## 1. 它是什么

焦点、键盘与交互是格律里“用户操作如何落到控件上”的基础规则。它属于原语层和运行契约，被所有交互组件复用。

它定义：

- 谁可以获得焦点，焦点如何移动、保存、归还、陷阱；
- 键盘如何激活按钮、切换选项、操作列表与菜单；
- 指针按下/释放/拖拽/捕获的公共语义；
- 快捷键如何按上下文分发，何时不能抢输入法或文本编辑的键；
- 焦点可见性的绘制要求与无障碍映射入口。

它不定义具体业务命令（例如“发送邮件”是什么），也不规定各控件的完整外观。组件级键盘行为在 [kernel-components.md](kernel-components.md) 中列明。

## 2. 焦点模型

### 2.1 基本对象

- 每个窗口同一时刻至多有一个当前焦点控件。焦点是窗口级状态，不放在某个组件的私有全局里。
- 一个控件可以有焦点，但不一定是 Tab 停靠点（例如通过指针/脚本获得焦点的区域）。
- 只有启用且可交互的控件可获得焦点；disabled 不可聚焦。只读文本输入可聚焦、可选择、可复制，但不可编辑。
- 焦点改变沿焦点作用域进行；没有页面自定义的 tabindex 整数入口。
- 实现：焦点状态由窗口级 `FocusModel` 持有，公开对象为 `FocusId`/`ScopeId`/`FocusTarget`/`FocusRole`/`FocusCause`/`FocusScope`/`RovingFocus`（`RovingAxis`/`RovingActivation`）/`FocusSnapshot`；`FocusTarget` 记录角色、名称、父子、所属作用域、`tab_stop`（默认 true）、`enabled`/`focusable`、`selected`、`scrollable`。运行时为每个 `Pressable`、`FocusScope`、分隔条、`TextInput` 与滚动区域（`scroll:<handle>`）注册稳定目标；`Tab` 顺序按已挂载树的逻辑顺序，`FocusModel::tab_stops`/`move_focus` 计算停靠点，`FocusCause` 决定是否显示焦点环（仅键盘/辅助技术等 `shows_focus_ring()` 的来源）。

### 2.2 焦点顺序

- Tab / Shift+Tab 按逻辑阅读顺序在停靠点之间移动。默认与视觉阅读顺序一致，不按绝对 z 坐标排序。
- 复合控件是一个焦点作用域：例如 Tabs、Radio 组、Menu、List 等，Tab 进入该组时只停在一个项上，组内用方向键切换（roving focus）。具体键位见组件文档。`FocusScope` 的 roving 配置（轴、激活方式 `FollowFocus`/`OnConfirm`、`wrap`、`home_end`、`typeahead`）由原语声明；roving 组的实际焦点停在组容器/托管目标上，活动项作为活动后代暴露；`FocusModel::move_roving`/`move_roving_to` 与 `KeyDispatcher` 的 typeahead（1 秒缓冲 `TYPEAHEAD_WINDOW`，可用 `reset_typeahead` 清空）实现移动与激活。`FocusModel::open_scope` 接受声明 `initial` 指向本作用域直接成员或位于其内嵌套非模态作用域（按作用域祖先链判断归属）的合法目标；没有显式 `initial` 时取首个启用可聚焦成员。`FocusRole::ComboBox` 的 Enter/Space 仍为普通激活，关闭态 Up/Down 产生 `KeyCommand::Expand`（打开并前进一步）；`FocusScope::focus_ring` 让焦点环绘制在容器边缘（域内成员不再重复画环），`Pressable::focus_next` 让标签点击把焦点移到同一容器内之后的下一个启用可聚焦目标。滚动区域目标 `scroll:<handle>` 默认参与 Tab 顺序（标签「滚动区域」，`scrollable(true)`），可消费 `KeyCommand::Scroll`。
- 焦点不能逃出模态层：模态打开时，后台控件对键盘和辅助技术变为不可达。
- 当焦点控件被移除、禁用或所在分支被卸载时，焦点不能无声掉到根：应回到最近的合法祖先，或浮层的打开者；找不到时交回窗口定义的默认焦点位置。非模态浮层关闭时，焦点回打开它的控件。

### 2.3 焦点可见性

- focus-visible 表示“键盘/辅助技术用户现在需要看到焦点在哪”。指针点击普通按钮可以聚焦但不显示焦点环；用键盘移动到按钮上必须显示。
- 文本输入框总要有可见的光标或焦点表达；键盘进入时显示完整焦点环，指针进入时至少保持光标明显。
- 焦点环：

  - 用 `color.focus.ring` 与 `color.focus.ringoffset`；与周围区域至少 3:1 对比；实现取 `border.2` 宽度与 `space.1` 间隔，形状取 `Pressable::focus_radius` 或内容 Box 圆角，在窗口级焦点层绘制；
  - 外形跟随控件圆角，绘制在控件边界外或内缩位置均可，但不得改变布局尺寸；
  - 必须完整可见：不得被滚动容器、圆角裁剪或相邻表面吞掉。可绘制在窗口级焦点层；若在布局内画，必须通过预留空间保证不被裁剪；
  - 不能只靠颜色：轮廓/粗细变化也可帮助辨识；高对比主题下要更醒目。

- 不能用“蓝色文字”代替焦点环，也不能只有 hover 才看得出焦点。焦点环不是 hover 状态。

### 2.4 焦点与无障碍

焦点与无障碍树的 focused 状态、键盘操作保持一致。每个可聚焦节点必须有语义角色、名称与可执行动作，见 [accessibility.md](accessibility.md)。焦点由指针引起还是键盘引起，适当暴露 focus-visible 状态，避免辅助技术误报。

## 3. 键盘激活与导航

通用原则：

- 可执行的控件必须可键盘到达与操作。Enter 或 Space 是标准激活键，具体哪个由组件角色决定。
- 按钮：Enter 立即激活；Space 按下显示 pressed，释放且指针/焦点仍在按钮内时激活。按住不会重复触发。
- 复选框：Space 切换；开关：Space 切换；单选组：方向键移动并选中，Space 也可选中当前项。
- Tabs：左右方向键在标签间移动（默认自动激活），Home/End 到首尾；Tab 移入/移出整组。是否支持手动激活在组件文档里写死，不混用。
- Menu：上下方向键移动，Enter/Space 激活，Esc 关闭并把焦点归还触发者；按首字符 typeahead；跳过 disabled 项。
- Select（Listbox 契约）：关闭态 Enter/Space/指针激活触发控件打开并聚焦选项（`focus_content(true)`）；关闭态 Up/Down 经 `FocusRole::ComboBox` 的 `KeyCommand::Expand` 打开并在列表打开后从初始活动项前进一步/后退一步；打开态方向键/Home/End/typeahead 移动活动项不提交，Enter/Space 或点击启用项提交并关闭，Esc 取消，Tab/Shift+Tab 离开关闭并继续到下一个/上一个 Tab 停靠点；提交/取消/外部关闭的焦点归还规则见 overlays（实现见 listbox.md §11）。
- 列表/虚拟列表：一个焦点作用域内用上下方向键移动活动项，不移动真实焦点到每个已绘制行；焦点隐藏到屏幕外时保持逻辑焦点，并将其滚入视野。
- TextField/TextArea：按 [text-input.md](text-input.md) 的编辑命令；Enter 的提交/换行差异由组件决定。
- Tooltip：不可聚焦、不可交互；只能由 hover 或焦点触发展示描述信息。

键盘行为的通用限制：

- 不设置键盘陷阱；唯一例外是模态浮层内部的焦点循环，且 Esc 必须能退出（除非退出动作被明确禁用并有无障碍替代）。
- 任何快捷键都不能在输入法组字期间抢先消费按键；输入法未消费的键才进入编辑命令或快捷键分发。
- 方向键、Home/End、PageUp/PageDown 在有可滚动父子上下文时，由当前焦点控件优先处理，不得让页面同时滚动到两处。
- 按住方向键的重复可移动/滚动；破坏性命令不得因按键重复多次执行。

## 4. 快捷键分发

- 快捷键由应用注册为“上下文 + 键组合 + 动作”。格律只提供分发、冲突检测和焦点上下文，不内置业务快捷键。
- 组合键以平台无关的主修饰符表达（Windows/Linux 为 Ctrl，macOS 为 Cmd）；事件进入格律前由适配层归一化。
- 分发优先级从高到低：

  1. 输入法组字会话消费的键；
  2. 最顶层模态/浮层的局部键（Esc、Tab 循环）；
  3. 当前有焦点控件的编辑/本地键；
  4. 最近的祖先键盘作用域（例如一个面板）；
  5. 窗口/应用全局快捷键。

- 已被更高层消费的键不得继续冒泡触发全局动作；模态层打开时，后台快捷键全部失效。
- 同一作用域内注册冲突的快捷键在调试阶段报错或警告；不能靠注册顺序碰运气。
- 开发者不得用硬编码全局热键绕过焦点上下文。
- 默认不占用系统保留键（Alt+F4、Win 键等）。
- 实现：`ShortcutRegistry`/`ShortcutScope`/`KeyChord`/`ActionId`/`ShortcutConflict` 提供应用注册、冲突检测与焦点作用域；`KeyDispatcher::push_context`/`pop_context` 维护作用域上下文栈，`dispatch` 按 IME 处置（`ImeDisposition`）、模态/浮层作用域、当前焦点控件本地键、上下文作用域、全局快捷键的优先级产生 `KeyCommand`（Activate、FocusRequest、DismissOverlay、Scroll、文本输入命令等）。`KeyEvent` 带阶段（press/release）与 repeat 标记，`Space` 的释放激活由 `FocusRole::space_activates` 与按阶段分发实现；输入法组字期间（`ImeDisposition` 为 consumed）不把键交给快捷键或编辑命令。

## 5. 指针与指针捕获

- 命中测试使用最终布局矩形与裁剪结果，和绘制一致；阴影、焦点环不参与命中。
- hover 只在指针确实位于有效目标上时存在；窗口失焦、指针离开、控件禁用或卸载时会清除。pressed 不等于 hover。
- 指针按下后的 drag 属于同一交互事务：通常要指针捕获。捕获后即使指针离开控件或窗口，仍把 move/up 送给原目标；release 或 cancel 必须释放捕获。捕获丢失时按取消处理，不补发激活。
- 按钮通常在指针于控件内释放时激活；在外部释放取消。拖动阈值与拖拽语义由原语使用（如 SplitPane、滚动条）；跨区域拖放是上层能力，不在 v0 基础。
- 指针样式由控件角色决定（可点击、文本输入、拖动条、禁用等）；指针样式不是唯一可交互信号。
- 只读文本可选；禁用控件不接收指针事件，也不得被命中。
- 鼠标不能作为触发 hover-only 关键信息的唯一途径；tooltip 也应由焦点触发。
- 实现：`PointerModel` 以 `PointerHit`（目标、`accepts_pointer`、可聚焦、样式、可拖拽、激活信息）与 `PointerEvent`（Move/Down/Up/Leave/WindowBlur 等）驱动 hover/pressed/捕获，`PointerOutcome` 输出事件（Activate、FocusRequest、Hover/Leave 等）；指针捕获记录目标与拖拽状态，`drag_threshold` 默认 4dp；窗口失焦/指针离开/控件禁用或卸载会清 hover/pressed/capture 或按取消处理；指针样式由 `PointerStyle` 决定（可点击、文本输入、拖动条、禁用等）。运行时把命中目标（`Pressable`、`FocusScope`、`SplitPane` 分隔条、`TextInput`、滚动条、Toast 按钮）映射到同一组命令。

## 6. 状态变化与焦点保持

- 禁用当前焦点控件前，先确定要转移到哪里；不能留下指向已禁用控件的焦点。
- 重新布局、主题切换、DPI 改变、虚拟滚动不应无故丢失逻辑焦点。
- 浮层打开时，焦点按组件规则进入其内；关闭时回到打开者。触发者已被移除时，按 2.2 的规则回退。
- 异步操作不得偷偷改变焦点；状态更新（loading/error）不改变键盘焦点与选区。
- 指针点击非焦点容器的空白处可按平台惯例清除焦点，但不能误清模态层内必要的焦点。
- 实现边界：焦点身份按元素身份路径（`/0/c` 等）或句柄/稳定 key 推导，虚拟列表项路径带 `/@<id>`；Adaptive 只切换选中方案时同一句柄的控件保持身份，未选方案不绑定句柄；浮层内容目标的身份带 `overlay:<key>` 前缀，模态打开时背景目标在 `FocusModel` 中 inert。`SplitPane` 分隔条有焦点目标与键盘调整（浮层内容内同样如此），但 `Role::Separator` 没有 `Focus` 动作（语义快照焦点为 `None`）；浮层内容内 `ScrollArea` 的 `scroll:<handle>` 焦点目标带所在浮层/非 roving 组作用域，进入模态陷阱的 Tab 循环（注册顺序在内容 `Pressable` 与文本输入之后）；`TextInput` 光标/选区滚入与基础树/浮层内容内 `Pressable` 焦点最小滚入走 `ScrollRuntime::reveal_rect`（浮层内容按所属内容 laid 树与滚动链）。焦点环在窗口级焦点层绘制（`color.focus.ring`/`color.focus.ringoffset`，`border.2` 宽，`space.1` 间隔，圆角取 `focus_radius` 或内容圆角），指针聚焦不显示环（文本输入保持光标），Toast 动作/关闭按钮同样绘制焦点环。

## 7. 不变量

- 同一窗口只有一个活动焦点；焦点始终落在一个启用、存在且语义可见的控件上。
- 可交互就必须可键盘操作；键盘操作路径与无障碍动作一致。
- 键盘焦点可见；模态内焦点不逃逸；关闭浮层后焦点可预期归还。
- 输入法组字优先于编辑键和快捷键；模态层优先于后台快捷键。
- 指针捕获期间事件只归原目标；取消不产生激活。
- 焦点不改变布局、不依赖颜色唯一表达。

## 8. 验收

- 纯键盘完成：打开菜单/选择项/确认、切换标签、操作单选组、选择列表项、关闭对话框并回到原按钮。
- Tab 顺序与视觉阅读顺序一致；模态内外焦点隔离；打开/关闭浮层焦点可预测。
- 输入法组字期间按 Enter/Space/数字/方向键不会被全局快捷键抢走。
- 焦点环在长列表底部、滚动后、圆角容器、暗色与高对比主题下都完整可见，与非焦点态有 3:1 以上对比。
- 控件在聚焦时被禁用、移除、虚拟化滚出再滚回时，焦点状态按规则恢复而非丢失到根。
- 指针拖出按钮后释放不触发激活；SplitPane 拖拽跨出窗格仍正确并释放捕获。
- 快捷键冲突会在调试阶段被发现；模态打开时后台快捷键失效。

## 9. 交接

- 无障碍语义如何表达：[accessibility.md](accessibility.md)
- 浮层的焦点陷阱与归还：[overlays.md](overlays.md)
- 文本输入键位与输入法：[text-input.md](text-input.md)
- 控件逐项键盘行为：[kernel-components.md](kernel-components.md)
