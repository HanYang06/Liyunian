# 文本输入与编辑

相关文档：[typography.md](typography.md) · [component-api.md](component-api.md) · [kernel-components.md](kernel-components.md)

## 1. 它是什么

文本输入子系统是 TextField、TextArea 以及以后任何可编辑文本表面共享的编辑内核。它负责：

- 编辑会话的文本、光标、选区、输入法组字；
- 编辑命令（输入、删除、移动、选择、粘贴）；
- 撤销/重做历史；
- 剪贴板的文本侧语义；
- 与键盘、指针、输入法、焦点和绘制层的接口。

它属于原语层。它**不负责**：

- 字体、断行、字形运行与最终排版（见 [typography.md](typography.md)）；
- 控件外观、标签、错误边框、提交按钮（见内核组件）；
- 业务校验、保存、搜索、网络请求；
- 富文本（多段样式、图片、嵌入对象）、Markdown 渲染、HTML 编辑。

## 2. 数据模型

### 2.1 文本与位置

- 缓冲区是合法的 UTF-8 纯文本；换行规范化为 LF（U+000A）。粘贴的 CRLF 进入时归一化。
- 对外记录的位置是文本偏移。所有用户可见的插入、删除、移动、选区端点都**只能落在用户感知字符边界**（extended grapheme cluster，Unicode UAX #29）。
- 内部存储可以是字节索引，但不能把“第几个字节”当作可以直接移动一格的用户位置，更不能拆开组合音标、代理对、ZWJ 序列或变异选择符。
- 词移动、词删除按 Unicode 词边界；行移动按排版层的行盒；不是简单按空格切。

### 2.2 Selection

~~~text
Selection { anchor, focus }
~~~

- anchor 是选区起点，focus 是当前活动端，两者可相等（插入光标）；方向由 anchor 与 focus 的关系确定。
- 选区是连续范围；v0 不支持多光标/多选区。
- 所有编辑命令都作用在当前选区：有选区时插入会替换选区，删除会删除选区内容。
- 选区端点必须落在 grapheme 边界；拖动鼠标经过的坐标先映射到最近的合法边界。

### 2.3 TextInputState：编辑会话句柄

每个输入控件有一个显式持有的 TextInputState（值对象/实体句柄，具体形式由底座适配层决定），不是全局状态。它包含：

- 当前文本与选区；
- 输入法组字会话（preedit）；
- 撤销栈、重做栈；
- 必要的滚动/行布局缓存，用来保证光标可见与候选框位置；
- 明确的只读/启用属性不一定在这里，也可由组件属性传入；编辑状态本身不读业务数据。

父层或组件上下文持有这个句柄。一个缓冲区同一时间只有一个所有者；不允许两个句柄隐式共享同一可编辑文本。实现上 `TextInputState` 是 `Clone` 的共享句柄（内部共享一个 `TextInputModel`，`&self` 读取/写入、内部可变），`TextInputState::single_line()`/`multiline()` 创建单行/多行句柄，`text()`/`set_text()`/`replace_text_with_history()` 提供程序化访问；多个克隆是同一缓冲区的共享，不是两个所有者：同一个 `TextInputState` 被两个已挂载输入控件绑定时运行时给出挂载期诊断（可读 `UiError`），未挂载的 Adaptive 方案与未选中的 Tabs 面板不绑定句柄。`set_text` 用于程序初始化、清空用户历史，`replace_text_with_history` 作为一次可撤销事务改写文本（清除按钮、程序化替换用户可见文本用）。

## 3. 编辑流程

~~~text
键盘/指针/IME 事件
 -> 适配层归一化
 -> 编辑命令（插入、删除、移动、选择、粘贴……）
 -> 事务（修改文本 + 调整选区 + 历史记录）
 -> 发 on_change（已提交的文本变化）
 -> 排版与重绘
~~~

- 任何用户修改都经过事务：要么完整生效，要么因约束失败不生效；不留下半改的选区和历史。
- 文本输入缓冲区的变化与选区变化是两件事。只移动光标不发 on_change，但会更新光标/选择事件（如组件需要）。
- 组件把用户意图映射为消息；编辑引擎不执行业务动作，也不校验业务格式。

## 4. 输入法（IME）与中文

这是该子系统最硬的验收面。

- 组合（composition）开始、更新、提交、取消由适配层/底座提供；用户正在拼写的拼音/注音等 preedit 文本不写入已提交缓冲区，不进入撤销历史。
- preedit 在界面中以带下划线的组合显示，光标位置按组字会话规则处理；提交时作为一个整体事务写入缓冲区与历史，并发一次 on_change。
- 取消组字丢弃 preedit，不改已提交文本与历史。
- 输入法候选窗口的定位锚定在组合起点的光标屏幕矩形上；光标不可见时先滚动让其可见。
- 组字期间，方向键、Enter、Esc 等键优先给输入法；应用快捷键不能被抢触发。只有输入法未消费的键才进入编辑命令。
- 组合期间失去焦点：按平台惯例提交或取消；无论哪种，结果必须一致地写入/丢弃并清理会话，不能留下悬挂 preedit。
- 不能只测英文键入；必须用真实中文输入法测组字、候选切换、退格删拼音、取消、提交和选区替换。

## 5. 编辑命令与键盘

### 5.1 基本命令

- 插入文本、替换选区；
- 删除前一个 grapheme（Backspace）与后一个 grapheme（Delete）；
- 按词左/右移动、删除前/后一个词；
- 行首/行尾、文本首/尾移动；
- 上下行移动：尽量保持“目标列”，跨行时按排版结果映射；
- 左右移动并清除/扩展选区；
- 全选、剪切、复制、粘贴；
- 撤销、重做。

具体按键映射按系统惯例由适配层提供；可移植的语义是“主修饰键 + 某键”。在 TextField 中 Enter 触发 on_submit（若调用方监听），不插入换行；在 TextArea 中 Enter 插入换行，提交由明确的其他动作或配置决定。

- Tab 不用于向正文插入制表符，默认走焦点顺序；代码编辑等特殊场景以后用专门组件。
- 当控件禁用时不接收焦点与编辑；只读时可聚焦、可选择、可复制，但不能修改。
- 粘贴内容进入前后都归一化换行；单行 TextField 把换行与制表符转为空格。TextArea 保留换行。
- 剪贴板只要求纯文本。富文本剪贴板以后再加，且必须回退到纯文本。

### 5.2 鼠标/指针

- 指针按下：把最近的 grapheme 边界设为光标；拖动扩展选区；拖出控件后在视口内继续追踪。
- Shift + 点击扩展选区；双击选词、三击选整行为可选增强，不属于核心 v0 验收。
- 通过点击使控件获得焦点；点击空白文本区将光标放到最近位置。不可编辑时仍允许选择与复制（只读）。
- 选区拖到边缘时滚动容器让内容进入视野。

### 5.3 撤销与重做

- 撤销栈记录事务，不记录单纯光标移动。
- 连续键入按“输入类型、时间间隔、是否跨行/停顿”合并为一个组；组边界可预测，默认在停顿约 500ms、光标移动、换行、失去焦点或切换输入法会话时断开。
- 粘贴、替换选区、删除选区各是一个独立组；IME 一次提交是一个组。
- 重做栈在新的用户编辑发生时清空。历史有容量/内存上限，超限丢最旧组并保持栈一致。
- 程序的初始化文本不进入用户历史；由程序发起的、面向用户的 set_text 可以作为一个事务记录或明确清空历史，选择由调用方在调用点说明。

## 6. 提交、校验与反馈

- 编辑引擎不判断邮箱格式、必填等业务规则。
- 组件属性提供 error/invalid 等状态时，只改变可访问性语义与视觉表现，不改文本，也不拦截下一次输入。
- 校验发生在 on_change / on_submit 的应用消息处理里；结果回到下一次渲染的属性。
- on_change 只在已提交文本改变时发；preedit 更新、纯移动光标、仅改变窗口大小不发。
- 提交不是引擎行为：on_submit 由页面在合适时机发出，例如 Enter、按钮或失焦；组件只负责提供事件。实现上 `TextField` 的单行 Enter 与 `TextArea` 的主修饰键+Enter 在运行时映射为 `on_submit` 消息（`on_change` 无载荷，应用读 `TextInputState::text()`）；失焦时按平台/组件规则提交或取消组字并清理会话。

## 7. 视觉与无障碍

- 光标、选区、preedit 用下划线或选区背景显示，颜色来自 color.selection.* 与正文语义色；不能仅靠颜色表达选中态。
- 选区/光标贴边时自动滚动，滚动策略见 [scrolling.md](scrolling.md)。
- 文本输入暴露 textbox 语义：名称、描述、值、只读/禁用/无效状态、选区信息。标签、帮助文字、错误信息由输入组件通过显式关联提供。
- 每次击键不向辅助技术狂发播报；值的改变按输入控件语义暴露即可。
- 输入区的可点击高度不小于度量 token 规定的命中区；视觉边框可以细，命中区不能小。

## 8. 与排版层的关系

- 排版层提供行盒、字形运行、断行、基线与命中位置；编辑层不重算字体度量。
- 可用宽度或字号变化时，编辑层要重新查询排版结果，并把光标/选区映射到新行盒；不能简单按字符数估算宽度。
- 选区高亮、preedit 下划线、光标形状是绘制层在原文字形运行上的叠加，不改原文内容。

## 9. 不变量

- 一个文本缓冲区只有一个所有者；没有全局“当前输入框”。
- 提交文本永远合法；任何用户操作不会把文本停在半次组字或半个 grapheme 上。
- 光标与选区始终落在 grapheme 边界；替换/删除不会撕开用户感知字符。
- 文本改变必有事务与历史策略；单纯移动光标不清空重做栈。
- 输入法组字未被消费的键不能触发应用快捷键；组字状态不能泄漏到别的控件。
- 编辑引擎不做网络、IO、业务校验；只产出文本、选区与事件。

## 10. 验收

- 用微软拼音等真实中文输入法完成组字、候选切换、退格删拼音、取消、整段提交、组字中移动光标/选区；提交只做一次 on_change。
- 输入含组合音标、emoji、ZWJ 家庭序列、中文标点、换行的文本；光标移动与删除不拆字符；单行/多行粘贴规则正确。
- 输入法组字期间快捷键不误触发；失去焦点和切回后无悬挂状态、无重复文本。
- 所有基本编辑命令、选区替换、剪贴板、撤销/重做与重做清空规则通过；历史分组可预测。
- 字号缩放、窗口宽度变化、内部滚动后，光标仍能在正确位置显示与滚动到视野内。
- 只读、禁用、错误、加载态下的焦点/选择/编辑行为正确；无障碍树暴露名称、值、选区和状态。

## 11. 实现形态与当前边界

- 纯内核：`gelv_ui::text_input` 的 `TextInputModel` 是值对象（`&mut self`），提供 `Selection`、`EditCommand`（插入/删除/按词/行首尾/上下行/选区/全选/剪切复制粘贴/撤销重做等）、`Composition`（preedit、caret/range）、`EditOutcome`（text/selection/composition 变化标记、`version`、`selection_version`、clipboard 侧输出）、`Motion` 与历史配置 `UNDO_MERGE_INTERVAL = 500ms`、`DEFAULT_UNDO_LIMIT = 100`；`TextInputModel::new`/`single_line`/`with_undo_limit`、`apply`/`set_selection`/`set_caret`/`begin_composition`/`update_preedit`/`commit_composition`/`cancel_composition`/`blur`/`set_text`/`replace_text_with_history`/事务入口（`begin_transaction`/`commit_transaction`/`abort_transaction`）。grapheme 边界、CRLF→LF 归一化、事务、历史分组与撤销重做清空规则由模型单元测试覆盖。
- 原语与运行时：`TextInput<M>`（`new(state)`、`text_role`、`tone`、`placeholder`、`disabled`、`read_only`、`invalid`、`required`、`name`、`min_rows`、`max_rows`、`on_change`/`on_submit`/`on_focus`/`on_blur`、语义关系）经运行时 lowering 为 `text-input` 节点；`text_input_runtime`/`text_input_wiring`（crate 私有）把焦点、键盘、IME、指针选区、剪贴板与滚动接进同一个模型：`apply_ime` 处理组字开始/更新/提交/取消，提交作为一个事务写缓冲区并发一次 `on_change`，preedit 不写已提交缓冲；光标/选区/preedit 由适配层绘制（`color.selection.*`、`color.text.*`），IME 候选框/光标矩形取自聚焦输入的窗口坐标快照；多行 `TextAreaHeight` 经 `min_rows`/`max_rows` 映射为输入叶 min/max 高度（真实主题 `type.body` 行高），`on_submit` 仅由单行 Enter 或主修饰键+Enter 触发。
- 语义：`TextInput` 节点暴露 `Role::TextInput`/`Role::MultilineTextInput`、显式名称（`name`，字段组件写入 label；`show_label(false)` 仍保留）、已提交文本值（不含 preedit）、`read_only`/`disabled`/`invalid`/`required` 状态与 `SetValue`/`Focus` 动作；`SetValue` 对只读/禁用拒绝，相同值不发消息，文本实际改变时发一次 `on_change`；`Focus` 语义动作走 `FocusModel`（`FocusCause::AssistiveTech`）并同步 `on_focus`。选区目前只作平台桥接点，语义模型没有选区字段（UIA TextPattern 选区读回未做）。
- 当前边界：`TextArea` 自动增高超过最大行数后由输入内容盒裁剪，内部滚动（按句柄的纵向 `ScrollState` 接 `TextInputHost::scroll_state()`）尚未接；真实微软拼音等中文输入法人工门禁未完成（自动化覆盖 `apply_ime` 的组字/提交路径与 `EntityInputHandler` 路径）；`InputStep` 的 IME 步骤在统一测试派发中当前是显式 no-op，文本自动化覆盖走模型/平台路径；焦点最小滚入已覆盖聚焦输入的祖先 `ScrollArea` 链（`reveal_rect`），输入自身被 `max_rows` 裁剪的光标不触发外层滚动且内部滚动未接；清除按钮可聚焦，点击清除会把焦点从输入移到按钮（`on_blur` 一次）。

