# 文本输入与编辑

相关文档：[typography.md](typography.md) · [component-api.md](component-api.md) · [kernel-components.md](kernel-components.md) · [accessibility.md](accessibility.md)

## 1. 范围与分层

文本输入子系统是 TextField、TextArea 以及以后任何可编辑文本表面共享的编辑内核。它负责编辑会话里的文本、光标、选区与输入法组字，编辑命令（输入、删除、移动、选择、粘贴），撤销与重做历史，剪贴板的文本侧语义，以及与键盘、指针、输入法、焦点和绘制层的接口。

字体、断行、字形运行与最终排版归排版层（见 [typography.md](typography.md)）；控件外观、标签、错误边框、提交按钮与字段框架归组件层（见 [kernel-components.md](kernel-components.md)）；业务校验、保存、搜索与网络请求归应用；富文本、Markdown 渲染与 HTML 编辑不在这个子系统的范围内。

子系统分成几层，每一层只解决一类问题：

- `TextInputModel` 是纯值编辑内核，以 `&mut self` 保存一个缓冲区的文本、选区、版本号、撤销与重做栈、显式事务和输入法组字会话；它不依赖 GPUI，不调用系统剪贴板，不接收窗口或输入法事件，也不绘制。
- `TextInputState` 是父层与组件持有的共享句柄，包装一个 `TextInputModel`，记录当前绑定到该缓冲区的控件标识；克隆共享同一缓冲区，`&self` 内部可变，并可在 `Arc<Mutex<…>>` 之后跨线程持有。
- `TextInput<M>` 是原语节点，绑定共享句柄，携带排版角色、tone、占位文字、只读、禁用、无效、必填、显式名称、行数范围、无载荷消息回调与语义附着属性。
- crate 私有的接线与运行时胶水（`text_input_wiring`、`text_input_runtime`）把焦点层、键盘事件、输入法事件、指针与排版几何接到句柄上：每帧扫描并绑定挂载的输入控件，维护每个控件的短暂控制器、内部滚动与行布局缓存，把操作结果转成消息与重排请求，并对账焦点进出。
- 适配层负责平台键位与输入法的归一化、系统剪贴板、`EntityInputHandler` 回调、光标、选区与组字下划线的绘制，以及候选框定位所需的几何换算。
- `TextField` 与 `TextArea` 在字段框架里组合原语与字段结构，负责标签、说明、错误、必填、尺寸、图标、清除动作与高度策略。

## 2. 数据模型

### 2.1 文本、偏移与规范化

编辑缓冲区的文本永远是合法的 UTF-8 纯文本，换行统一为 LF（U+000A）。进入缓冲区的文本（输入、粘贴、组字提交、程序写入）先经过规范化：CRLF 与单独的 CR 都变成 LF；单行会话再把 LF 与制表符转成空格，多行会话保留制表符。单行的 `InsertNewline` 命令不生效。文本在缓冲区里因此不含 CR；单行会话不含换行与制表符。

所有公开位置是 UTF-8 字节偏移。用户可见的插入、删除、移动、选区端点、组合区间端点与 preedit 光标都落在扩展 grapheme cluster（Unicode UAX #29，由 `unicode-segmentation` 计算）边界上。模型接收任意原始偏移时把它夹到文本范围并吸附到最近的 grapheme 边界，距离相同时取较早的边界；插入或替换后光标折叠到替换文本末尾并再次吸附到边界。组合音标、代理对对应的字符、ZWJ 序列、肤色修饰符与 keycap 序列因此不会被拆开。

词移动与词删除使用 UAX #29 的词边界（`split_word_bounds` 的分段终点，吸附到 grapheme 边界并排序去重，始终包含 0 与文本长度），不是按空格猜测。逻辑行以 LF 分隔：`LineStart` 与 `LineEnd` 到当前 LF 行首或下一个 LF 之前，`DocumentStart` 与 `DocumentEnd` 到全文首尾。可视行（软换行后的行）由排版行盒提供，行首、行尾与上下行移动通过排版几何计算，见 §4.2 与 §8。

### 2.2 Selection

`Selection { anchor, focus }` 是选区值：`anchor` 是固定端，`focus` 是活动端，两者相等时是插入光标；方向由两端关系决定，反向选区保留方向。`Selection::new`、`anchor()`、`focus()`、`is_collapsed()` 与 `range()`（返回有序的起止范围）构成它的全部访问面。模型持有的选区端点总是 grapheme 边界，光标定义为 `focus`。v0 只有单光标与单选区，没有多光标或多选区。

所有编辑命令都作用在当前选区：有选区时插入与粘贴替换选区、删除类命令删除选区内容、剪切复制取选区内容；选区为空时按光标处理。拖动选区等操作先把坐标映射到最近的合法边界，再把端点交给模型归一化。

### 2.3 编辑会话与共享句柄

`TextInputModel` 是编辑会话的纯值形态。`new()` 创建多行会话，`single_line()` 创建单行会话，两者默认撤销上限都是 `DEFAULT_UNDO_LIMIT = 100`；`with_undo_limit(limit)` 设置组上限并立即裁剪历史，`0` 关闭历史。只读访问器包括 `is_multiline`、`undo_limit`、`undo_depth`、`redo_depth`、`text`、`len`、`is_empty`、`selection`、`caret`、`selected_text`、`version`、`selection_version`、`is_composing`、`composition` 与 `in_transaction`。

`TextInputState` 是父层或组件持有的编辑会话句柄：`TextInputState::single_line()` 与 `TextInputState::multiline()` 分别包装单行与多行模型，`is_multiline()` 区分两种模式，`text()` 返回已提交文本的快照（不含 preedit），`set_text(impl AsRef<str>)` 做程序初始化，`replace_text_with_history(impl AsRef<str>)` 做一次可撤销的程序替换。句柄内部用 `Arc<Mutex<…>>` 保存模型与当前绑定者：互斥锁中毒时取回内部值继续使用；锁只包住一次内核调用，不跨回调持有，也不会嵌套加锁。`TextInputState` 是 `Send + Sync`，只做内存操作，不读主题、文件、时间或剪贴板。内核自己的编辑方法（`apply`、组字方法、事务方法）由接线层调用，`TextInputState` 的公共方法只暴露构造、模式判断与程序读写文本所需的入口。

句柄的克隆共享同一个缓冲区，而不是产生第二个所有者；一个缓冲区同一时间只能绑定一个已挂载的编辑控件。运行时按缓冲区身份（`Arc` 指针）为控件分配稳定 owner，并在挂载、重建与卸载时维护绑定：初始视图在窗口打开之前做绑定预检，重建时在替换旧树之前预检；同一句柄在活动 lowering 集合中出现两次，或句柄已被其它 owner 占用时，运行时返回可读的挂载期 `UiError`：

`TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件`

错误按控件 owner 编号定位而不是按组件标签定位；失败时回滚本次新绑定、不改动已有挂载。`Adaptive` 只 lower 选中的方案，未选中的面板与未挂载的视图不绑定句柄；卸载的句柄解绑，之后可以绑定到别的控件。同一 owner 在重建后保留焦点标记与短暂控制器，不重复发 `on_focus`。

句柄不承载只读、禁用、无效、必填、名称、占位与行数范围，这些是控件节点属性。光标/选区定位、指针命中、垂直移动的目标列、内部滚动与行布局缓存属于运行时按 owner 持有的短暂状态，不进入共享句柄：每帧用当帧塑形快照与字体目录重排显示文本，单行与多行的换行、几何与内部滚动各按自己的规则计算。编辑状态本身不读业务数据。

## 3. 编辑命令、事务与结果

### 3.1 命令与移动目标

`EditCommand` 是编辑内核可执行的纯数据命令：`InsertText(String)`、`InsertNewline`、`Backspace`、`Delete`、`BackspaceWord`、`DeleteWord`、`Move { motion, extend }`、`SelectAll`、`Copy`、`Cut`、`Paste(String)`、`Undo`、`Redo`。`Motion` 的取值是 `PrevGrapheme`、`NextGrapheme`、`PrevWord`、`NextWord`、`LineStart`、`LineEnd`、`DocumentStart`、`DocumentEnd`。

各命令的语义：

- `InsertText(text)` 在选区（或折叠光标）处替换；文本先规范化，规范化后为空则无操作；选区折叠且文本不含 LF 时按连续键入处理，否则是独立编辑组。
- `InsertNewline` 仅在多行会话且不在组字时插入一个 LF。
- `Backspace` 与 `Delete` 在有选区时删除选区，否则分别删除光标前、后一个 grapheme；`BackspaceWord` 与 `DeleteWord` 同样先处理选区，折叠时按词边界删除前、后一个词边界区间。
- `Move { motion, extend }`：`extend` 为真时保持 anchor 不动、移动 focus，可扩展也可收缩或翻转方向；`extend` 为假且已有选区时，按运动方向折叠到 `range.start`（`PrevGrapheme`、`PrevWord`、`LineStart`、`DocumentStart`）或 `range.end`（`NextGrapheme`、`NextWord`、`LineEnd`、`DocumentEnd`），不额外多走一步；选区折叠时移动到目标偏移。组字中的移动先提交当前组字，再从提交后的选区移动。
- `SelectAll` 把选区设为 0 到文本长度，组字中先提交当前组字。
- `Copy` 在不组字且选区非空时把选中文本放进结果里的纯文本剪贴板字段，不改状态；`Cut` 在同样条件下返回选中文本并删除选区；折叠选区与组字期间不产生剪贴板数据。
- `Paste(text)` 在不组字时把文本规范化后替换选区，规范化结果为空时不改变选区，即使当前有选区也不删除；粘贴是独立编辑组，不参与连续键入合并。
- `Undo` 与 `Redo` 在组字期间与显式事务期间被忽略。

组字期间的 `InsertText`、`InsertNewline`、`Backspace`、`Delete`、`BackspaceWord`、`DeleteWord`、`Paste`、`Cut`、`Copy`、`Undo`、`Redo` 都被忽略，等待组字提交或取消；`Move`、`SelectAll`、`set_selection` 与 `set_caret` 先提交当前组字（preedit 非空时成为一次编辑）再执行。显式事务期间的编辑命令照常修改缓冲区，以便事务中的后续命令看到最新文本，但不各自建立撤销组；`Undo`、`Redo`、`set_text` 与 `replace_text_with_history` 在事务期间被忽略。

### 3.2 结果与版本号

每个命令或编辑方法返回 `EditOutcome`：`text_changed()` 表示已提交文本是否改变，`selection_changed()` 表示选区或光标是否改变，`composition_changed()` 表示 preedit 或组字会话是否改变，`version()` 是执行后的文本版本号，`selection()` 是执行后的选区，`clipboard()` 在复制或剪切时给出纯文本数据。命令只通过这个结果上报变化，不直接发消息或读系统状态。

`version` 在已提交文本每次改变时递增；`selection_version` 在选区实际改变时递增（文本替换导致的选区折叠也计入）。preedit 更新不改变两者。撤销、重做、事务提交与事务放弃导致的文本或选区恢复都让相应版本号继续单调递增，不回退。每次文本变化各递增一次版本号，合并不吞掉版本号。

### 3.3 修改路径、事务与程序写入

内核的文本替换都走同一条路径：先在目标范围替换文本并递增文本版本，把选区折叠到替换文本末尾并吸附到 grapheme 边界；若替换文本与原范围文本相同，则只把选区折叠到范围终点，不递增文本版本、不写历史。正常替换之后，若处于显式事务中则立即返回，由事务提交统一记录；否则清空重做栈；撤销上限为 0 时直接结束；连续键入满足合并条件时延长最近撤销组的 `after` 快照，否则压入新的 before/after 快照组并裁掉最旧的组。替换前的文本与选区保存在组内，撤销或重做时能精确恢复选区的方向。

连续键入的合并条件同时成立时才合并：命令是 `InsertText`、规范化文本非空且不含 LF；不在事务中；撤销上限大于 0；撤销栈非空；替换前选区折叠且替换点是光标；上次可合并键入的终点等于本次插入点；当前时钟减去上次时间小于 `UNDO_MERGE_INTERVAL`（500ms）。时间倒退时不做合并。停顿达到 500ms、光标或选区改变、换行、粘贴、替换选区、删除、IME 提交、失焦、开始组字或任何非键入编辑都会断开合并。

`set_text` 是程序初始化：在事务中调用被忽略；它规范化文本、取消活动组字；文本不同时更新文本并递增版本；无论文本是否改变都清空撤销与重做历史、把光标放到文本末尾并断开连续键入合并；不写入用户历史，本身不发消息。`replace_text_with_history` 是面向用户的程序替换（如清除按钮与语义 `SetValue`）：在事务中调用被忽略；它取消活动组字而不提交 preedit，规范化文本，把整段文本替换记录为一个独立撤销组（文本不同才建组，文本相同只折叠选区并保留历史）并沿用整段替换的选区折叠与重做清空规则；光标放到文本末尾。两个方法本身都不发消息，消息由调用它们运行时入口或组件动作产生。

显式事务把多条命令合并成一个原子组：`begin_transaction()` 在已有事务时返回 `false` 且不嵌套，否则保存文本、选区、撤销栈、重做栈、组字会话与键入合并状态并返回 `true`，同时断开连续键入合并；`commit_transaction()` 计算事务开始到当前的净文本、选区与组字变化，净文本改变且撤销上限大于 0 时压入一个 before 为事务开始快照、after 为当前状态的撤销组并裁到上限；净文本改变时清空重做栈，并返回净变化标志；`abort_transaction()` 恢复事务开始前的文本、选区、撤销栈、重做栈、组字会话与键入合并状态，恢复导致文本或选区变化时让相应版本号递增并上报，因此被放弃的中间编辑不留下历史、选区或组字残留。没有活动事务时提交与放弃不改变状态。

### 3.4 撤销、重做与分组

撤销栈与重做栈保存 `UndoGroup { before, after }` 形式的文本与选区快照；`Undo` 弹出最近组、压入重做栈并恢复该组的 before，`Redo` 弹出最近重做组、压回撤销栈并恢复 after；两个方向都按上限裁剪栈，并断开连续键入合并。新的用户编辑清空重做栈；纯光标移动、仅选区变化、复制、组字 preedit 更新不清空重做栈；事务中只发生选区变化时提交不建组也不清重做。上限按组数计（默认 100，`0` 关闭历史），快照保存整段文本，历史内存随文本大小增长。

### 3.5 输入法组字会话

`Composition { preedit, caret, range }` 描述活动的组字会话：`preedit()` 是尚未提交的文本；`caret()` 是 preedit 内的字节偏移，总是落在 preedit 的 grapheme 边界上；`range()` 是提交时将被替换的已提交文本区间，端点落在 grapheme 边界上。preedit 不写入已提交缓冲区，也不改变文本、选区、版本号与历史。

- `begin_composition()` 在没有活动会话时开始一个会话：组合区间取当前选区范围，preedit 为空，preedit 光标为 0，并断开连续键入合并；已有会话时不改变状态。
- `update_preedit(preedit, caret)` 更新 preedit 文本与 preedit 内光标（`None` 取 preedit 末尾，任意偏移吸附到 preedit 的 grapheme 边界）；没有活动会话时以当前选区为组合区间自动开始一个会话；与当前会话相同时不产生变化。
- `commit_composition()` 取出活动会话，把规范化后的 preedit 作为一次整体编辑替换组合区间：替换产生一个独立撤销组与一次文本变化，把光标折叠到插入文本末尾并清空组字状态，同时断开后续键入合并；preedit 为空或规范化后为空时等同取消，不改文本、选区或历史；preedit 与组合区间原文相同时只折叠选区，不建历史组。
- `cancel_composition()` 丢弃 preedit 并结束会话，不改文本、选区、版本号与历史。
- `blur(commit_preedit)` 在组字期间按参数提交或取消并清理会话，组字结束时同样断开连续键入合并；无论哪种选择都不留下悬挂 preedit。

### 3.6 编辑流程

~~~text
键盘 / 指针 / IME 事件
 -> 适配层归一化
 -> 编辑命令 / 内核方法
 -> EditOutcome（文本变化、选区变化、组字变化、版本、剪贴板数据）
 -> 接线层 TextInputApply（是否消费、是否提交、是否重排、是否写剪贴板、是否滚入）
 -> 事务与历史规则生效
 -> on_change / on_submit / on_focus / on_blur 消息与重排、重绘
~~~

任何用户修改都经过内核的替换路径：要么完整生效，要么因只读、组字、事务或规范化规则不生效，不留下半改的选区和历史。文本变化与选区变化是两件事：只移动光标不发 `on_change`，选区变化触发重绘或选区相关事件；`on_change` 只在已提交文本改变的操作为真时发出一次。`TextField` 的单行 Enter 与 `TextArea` 的主修饰键+Enter 由运行时映射为 `on_submit`；多行 Enter 是换行。组件把用户意图映射为消息；编辑引擎不执行业务动作，也不校验业务格式。

## 4. 输入法、键盘、指针与剪贴板

### 4.1 输入法（IME）与组字显示

输入法事件由适配层归一化为 `ImeEvent`：`Start { preedit, caret }`、`Update { preedit, caret }`、`Commit { text }`、`Cancel` 与 `Blur`。接线层的 `apply_ime` 把它们送到模型：

- `Start` 在没有活动会话时调用 `begin_composition`，可带初始 preedit 与 preedit 内光标；`Update` 调用 `update_preedit`，没有活动会话时自动开始；两者只改变组字状态，`text_changed` 为假，只上报 `composition_changed`，preedit 不写缓冲区、不进撤销历史、不改变版本号。
- `Commit { text }` 在平台给出最终结果串时先用结果串更新 preedit 再提交当前组字，否则直接提交当前 preedit；提交作为一个整体事务写入缓冲区与历史，文本改变时上报一次 `text_changed`（对应一次 `on_change`），选区折叠到插入文本末尾。
- `Cancel` 丢弃 preedit，不改已提交文本、选区、历史与版本。
- `Blur` 在失去焦点时提交活动组字（只读控件改为取消），同时清理会话并断开连续键入合并；禁用控件只做清理。
- 只读控件不接受组字（`Start`/`Update`/`Commit` 不生效，`Cancel`/`Blur` 清理）；需要绘制或滚入时用当前显示快照的光标几何求位置。

适配层的 `EntityInputHandler` 把平台文本服务接到这些事件：`text_for_range` 按 UTF-16 范围读取显示文本（含 preedit 的显示快照）；`selected_text_range` 返回当前选区的 UTF-16 范围与方向，只读、禁用或没有聚焦输入时返回 `None`；`marked_text_range` 返回活动 preedit 在显示文本中的 UTF-16 范围；`unmark_text` 映射为取消；`replace_text_in_range` 忽略只含控制字符的替换，非组字状态下的单个非控制字符按 `InsertText` 走键盘字符路径（从而与连续键入共享撤销合并），其余文本（多字符结果串、IME 提交）映射为带结果串的 `Commit`；`replace_and_mark_text_in_range` 映射为 `Update`，空串且未组字时映射为 `Cancel`；`accepts_text_input` 只在聚焦输入可编辑（非只读、非禁用）时为真。平台回调改变状态后适配层通知窗口文本输入已变化并请求重绘。

组字在显示文本里用 preedit 替换组合区间：显示快照的 `text` 是替换后的字符串，`caret` 是 preedit 内光标换算到显示文本的偏移，`selection` 在组字时为 `None`，`composition` 记下 preedit 在显示文本中的起止与光标。preedit 以逐行下划线显示，光标按组字会话规则绘制；显示文本的排版、指针映射、选区矩形与候选框锚定都针对这份显示快照，而不是已提交文本。组字时点击或移动光标/Enter 会先确认或提交组字，再从提交后的文本定位。

IME 候选窗口的定位来自 `bounds_for_range`：适配层用当帧聚焦输入的显示文本、角色、tone、换行策略（多行 `Word`、单行 `NoWrap`）与内容宽度重排一次几何，把查询的 UTF-16 范围换算成显示文本字节范围，取该范围起止的光标矩形，加上聚焦输入的窗口坐标原点（内容区原点减去内部滚动偏移），按应用缩放换算成窗口逻辑像素返回。`character_index_for_point` 走同一份几何把窗口坐标换算为内容坐标，按最近簇边界取文本偏移；叠加结构 `TextInputOverlay.candidate` 记录光标底部的候选锚定矩形（向下偏移 2 物理像素、宽 2 物理像素、高为行高）；平台候选窗口的实际定位经 `bounds_for_range` 取得。

### 4.2 键盘映射与键位语义

适配层把按键归一化为 `KeyEvent`（键、修饰键、按下或释放、重复标志），焦点层在文本输入焦点上把编辑键交给 `KeyCommand::TextInput(event)`，接线层的 `map_key_event` 把它映射为文本输入意图：

| 按键（无 Alt） | 意图 |
| --- | --- |
| 释放阶段、Tab、Escape、未识别组合 | 不归文本输入 |
| 字符键（非控制字符）与空格 | 插入该字符或空格 |
| Backspace / Delete | 删前/后一个 grapheme，有选区时删选区 |
| Enter | 组字中确认组字；单行提交；多行插入换行 |
| 左右方向键（Shift 可扩展选区） | 前/后一个 grapheme 移动 |
| 上下方向键（Shift 可扩展选区） | 按排版可视行上/下移动，保持目标列 |
| Home / End（Shift 可扩展选区） | 当前可视行行首 / 行尾 |
| PageUp / PageDown（Shift 可扩展选区） | 按一屏可见行数上/下移动，保持目标列 |

| 主修饰键组合（不带 Alt） | 意图 |
| --- | --- |
| A / C / X / V | 全选 / 复制 / 剪切 / 粘贴 |
| Z / Shift+Z 或 Y | 撤销 / 重做 |
| Backspace / Delete | 按词删除前/后一个词 |
| 左右方向键（Shift 可扩展选区） | 按词移动到前/后词边界 |
| 上下方向键（Shift 可扩展选区） | 按 LF 分隔的逻辑段落跳到上一段/下一段开头（文首/文末为界） |
| Home / End（Shift 可扩展选区） | 文本开头 / 结尾 |

带 Alt 的组合与其它主修饰键组合不归文本输入；带主修饰键的 A/C/V/X 同时按 Shift 时不映射。Tab 默认走焦点顺序，Escape 归浮层或快捷键，正文不插入制表符。键位映射是平台无关的语义，适配层负责系统惯例下的修饰键含义；字符内容已由适配层按当前布局与 Shift 归一化，中文标点与 emoji 文本由 IME 事件进入。

焦点层在组字期间通过 `ImeDisposition` 决定按键归属：被输入法消费的键以 `KeySource::Ime` 立即结束分发，不产生编辑命令也不触发快捷键；输入法未消费的键（`Composing`）继续按焦点层顺序分发，文本输入编辑键进入接线层，其中移动、全选与 Enter 按模型规则先确认组字，插入、删除、剪贴板与撤销重做在组字中被内核忽略，主修饰键快捷键在输入法未消费时仍可触发。输入法消费的键不改变键盘焦点可见性。

Enter 的语义按模式区分：组字期间的 Enter 只确认组字，不提交也不插入换行；单行输入在非组字时产生一次 `submitted`（运行时发 `on_submit`，不插入换行、不改文本，只读单行同样可以提交）；多行输入在非组字时执行 `InsertNewline`，只读时忽略。`TextArea` 在设置了 `on_submit` 时由运行时的多行显式提交规则处理主修饰键+Enter：焦点在多行输入、非组字、设置了 `on_submit` 时发出一次该消息，不插入换行、不改文本、不发 `on_change`；没有设置 `on_submit` 时该组合无效果。`TextInput` 原语本身不映射主修饰键+Enter。

只读控件允许移动、全选与复制，拒绝一切会改文本或历史的命令并保持历史不变；禁用控件不接收焦点、指针与编辑，也不消费事件。上下行与翻页的步长来自接线宿主的 `page_lines()`（0 按 1 处理），真实窗口环境传入 3；Home/End 到排版可视行的行首或行尾，主修饰键+Home/End 到文档首尾。连续上下移动保存目标列 x（上/下到首末行不动时保留目标列），其它编辑、移动、指针操作、失焦与控制器重置会清除目标列。

### 4.3 指针与选区

指针按下先确认组字，再把内容坐标点映射到最近的 grapheme 边界并设置光标；按住 Shift 时保留当前 anchor 并扩展选区。按下同时开始拖动：拖动移动把选区焦点扩展到当前位置最近的 grapheme 边界并保持按下时的 anchor，抬起或指针捕获丢失结束拖动而不改选区。拖出控件后在视口内的移动仍继续扩展选区（运行时的拖动归属独立于命中目标）；越界坐标夹到首行/末行与行首/行尾，点击行尾空白或行内上方/下方空白都映射到最近边界。

指针命中输入区域会请求把焦点移到该输入；只读控件允许定位光标与选择（用于复制），禁用控件按未命中处理。输入区域的指针样式是文本输入光标（`IBeam`）。拖动到边缘时：多行输入的内部纵向滚动在选区变化后会把光标最小滚入内部视口；外层 `ScrollArea` 在拖动选区过程中不跟随滚动，外层滚动只由焦点进入时的光标最小滚入触发（见 §9）。双击选词、三击选整行没有作为核心语义实现，接线只提供按下置光标、拖动扩展与 Shift+点击扩展。

### 4.4 剪贴板

剪贴板只要求纯文本。接线层通过 `Clipboard` 抽象（`read_text` 返回可选文本、`write_text` 写入）访问剪贴板；适配层用 GPUI 剪贴板实现该抽象（没有文本条目时读出 `None`），测试用内存剪贴板。`Copy` 与 `Cut` 通过 `EditOutcome::clipboard()` 返回纯文本，运行时再写入剪贴板；`Ctrl+V` 从剪贴板读取文本并作为 `Paste(String)` 送回模型，空剪贴板不改变选区与文本。粘贴文本进入模型时按 §2.1 的规范化规则处理：换行统一为 LF，单行把换行与制表符转为空格；多行保留换行。富文本剪贴板不在支持范围内，以后加入时回退到纯文本。

## 5. TextInputState 与 TextInput 原语

`TextInput<M>` 是元素树里的文本输入原语节点，`TextInput::new(state)` 用共享句柄创建，默认 `TextRole::Body`、`TextTone::Primary`、可编辑、非只读、非无效、非必填、无占位文字、无行数约束与无回调。`TextInput` 的方法面由公开构建器守卫限定为下列集合，签名只接受闭集语义类型：

| 方法 | 默认 | 作用 |
| --- | --- | --- |
| `text_role(TextRole)` | `Body` | 文本排版角色（字号/行高/字体栈 token） |
| `tone(TextTone)` | `Primary` | 文本语义颜色（映射到 `color.text.*`） |
| `placeholder(impl Into<String>)` | 无 | 文本为空且未组字时显示的格式提示；不进入值、不影响 `on_change` 与语义值 |
| `disabled(bool)` | `false` | 不接收焦点、指针与编辑；不画光标；语义 `disabled` |
| `read_only(bool)` | `false` | 可聚焦、可选择、可复制，不能改文本与历史；语义 `read_only` |
| `invalid(bool)` | `false` | 只影响语义与视觉，不改文本也不拦截下一次输入 |
| `required(bool)` | `false` | 语义 `required`，不改变编辑行为与文本 |
| `name(impl Into<String>)` | 无 | 显式可访问名称，覆盖按 `labelled_by` 标签文本派生的名称；`show_label(false)` 隐藏可见标签时仍保留 |
| `min_rows(u8)` / `max_rows(u8)` | 无 | 多行可见行数范围；0 归一为 1，运行时把最大行数夹到不小于最小行数；单行忽略 |
| `on_change(M)` / `on_submit(M)` / `on_focus(M)` / `on_blur(M)` | 无 | 无载荷消息值回调，应用收到消息后读共享句柄 |
| `semantic_id` / `labelled_by` / `described_by` / `error_message` | 无 | 写入节点的 `SemanticAttrs`；`described_by` 按调用顺序累积去重；外层 `Element` 语义附着按“外层覆盖 id、labelled_by、error_message、live、name、collection、range，追加 described_by、controls，scope 取或”合并 |

原语在元素树中降为 `text-input` 节点：内容区宽度 Fill、高度 Hug；多行输入按 `min_rows`/`max_rows` 与角色行高设置内容盒的最小/最大高度（`min_rows × line_height` 与 `max_rows × line_height`，行高来自 `resolve_text_style(theme, text_role, tone).line_height`），单行忽略行数范围。输入叶的测量把显示文本（为空时用占位文字，占位也为空时用单个空格）按单行 `NoWrap` 或多行 `Word` 交给同一个 `TextMeasure` 工厂排版，再把测量高度夹到行数范围。

运行时为挂载的输入按缓冲区身份维护 owner。焦点进入时（非禁用、此前未聚焦）把 `focused` 置位并发一次 `on_focus`；焦点离开时若此前聚焦，按 `ImeEvent::Blur` 的规则提交或取消组字（文本改变时先产生 `on_change`），随后发一次 `on_blur`，并重置短暂控制器。重建时保留同一 owner 的 `focused` 标记，所以重建不重复发 `on_focus`，未聚焦的控件不产生 `on_blur`。操作结果的消息顺序是：`text_changed` 且设置了 `on_change` 时发 `on_change`，`submitted` 且设置了 `on_submit` 时发 `on_submit`；焦点离开时追加 `on_blur`。

原语不负责字段标签、说明、错误布局、清除按钮或业务校验；这些由字段组件或应用组合。

## 6. 组件：TextField 与 TextArea

### 6.1 字段框架

TextField、TextArea 与 Select 共用字段框架：纵向结构为“标签行 → 间距 `space.2` → 控件 → 间距 `space.2` → 消息区”，根是宽 Fill、纵向间距 `space.2` 的堆栈并开启语义作用域（相对 id 为 `label`、`input`、`description`、`error`）。标签是 `Text::label`，禁用时用 `TextTone::Disabled`，常规用 `TextTone::Primary`；必填时标签后加一个 4dp 圆点（用无文字的 `Box` 而不是 `*` 文本，圆点不进入可访问名称或文本节点；禁用时圆点用 `color.border.subtle`，否则用 `color.danger.default`）。必填状态由输入节点的 `required` 语义表达。

消息区始终存在并预留一行 `type.caption` 行高：有有效错误时显示错误行（装饰性错误图标 `Icon::Error` 加 `Text::caption` 的 `TextTone::Danger`、可折行、`semantic_id("error")`、`Live::Polite`），否则有说明时显示说明（`Text::caption`、`TextTone::Secondary`、`TextWrap::Word`、`semantic_id("description")`），两者都没有时显示一个空格的 `Text::caption` 以保留行高、避免布局跳动。`error` 经 `None`、空串或仅空白视为无错误；有效错误非空即 invalid 并取代说明；禁用字段抑制错误（不显示错误、不暴露 invalid，说明回到消息区）。

字段控件外框的颜色：禁用为 `color.bg.disabled` 与 `color.border.subtle`，invalid 为 `color.bg.surface` 与 `color.danger.default`，常规为 `color.bg.surface` 与 `color.border.default`；边框宽 `border.1`。invalid 不加粗边框、不改变内边距，错误表达在消息区。字段内图标槽的 tone 由禁用状态决定（禁用 `TextTone::Disabled`，否则 `TextTone::Secondary`），图标记为装饰性。控件水平内边距按尺寸档：`Sm` 用 `space.2`、`Md` 用 `space.3`、`Lg` 用 `space.4`。标签点击把焦点交给绑定的文本输入：标签行包成无角色、`focusable(false)` 的 `Pressable`，激活只按句柄身份移交焦点，不进入 Tab 顺序、不产生语义节点、不产生消息；标签外观不随 hover 或按下改变。

`show_label(false)` 省略可见标签行，但输入节点仍以 `label` 作为显式名称；此时不建立 `labelled_by("label")` 关系，避免悬空引用。`show_label(true)` 时输入节点同时带 `name(label)` 与 `labelled_by("label")`。错误与说明的关系按有效状态设置：有有效说明时 `described_by("description")`，invalid 时 `error_message("error")`。

### 6.2 TextField

`TextField<M>::new(label, state)` 创建单行输入字段：`label` 是可见标签与可访问名称来源，`state` 只接受单行句柄。链式方法包括 `description`、`error`、`placeholder`、`required`、`read_only`、`disabled`、`size`（默认 `Md`）、`show_label`（默认 `true`）、`leading_icon`、`trailing_icon`、`clearable`（默认 `false`）、`on_change`、`on_submit`、`on_focus`、`on_blur`。标签为空或仅空白时展开为只带静态诊断的元素；句柄为多行时展开为状态不匹配的静态诊断元素（见 §6.4）。

控件行是宽 Fill、固定高度 `size.control.sm/md/lg`（默认 Md 为 32dp）的横向容器：水平内边距按尺寸档、间距 `space.2`、纵向居中对齐、圆角 `radius.3`、背景与边框按字段颜色规则。前置与后置图标由 `IconName` 给出，尺寸取 `size.icon.sm/md/lg`，标记为装饰性。输入节点宽 Fill、内容文本用 `TextRole::Body`；禁用时输入 tone 取 `TextTone::Disabled`，否则 `Primary`。`clearable` 在未禁用、未只读、当前文本非空且设置了 `on_change` 时显示清除按钮：按钮是 `Role::Button`、名称“清除输入”、`semantic_id("clear")` 的可聚焦 `Pressable`，命中区 `size.hit.min` × `size.hit.min`，图标是 `IconSize::Sm`、`TextTone::Secondary`、装饰性的 `Icon::Close`；激活时调用 `state.replace_text_with_history("")` 把清空记为一次可撤销替换，并把配置的 `on_change` 消息作为该次激活的返回值发出一次，不重复发消息。清除按钮可聚焦，点击清除会把焦点从输入移到按钮，因此输入的 `on_blur` 发一次（重新点击输入恢复焦点）。

单行 Enter 在非组字时映射为 `on_submit`（若设置）；Enter 不插入换行；Tab 离开走焦点顺序且不清除文本；粘贴的换行与制表符由单行规范化归约为空格。只读字段可聚焦、选择、复制，不改文本、不发 `on_change`，仍可显示错误；禁用字段不聚焦、不编辑、不产生消息、不显示错误。

### 6.3 TextArea

`TextArea<M>::new(label, state)` 创建多行输入字段，`state` 只接受多行句柄。链式方法包括 `description`、`error`、`placeholder`、`height(TextAreaHeight)`（默认 `TextAreaHeight::rows(3)`）、`required`、`read_only`、`disabled`、`size`（默认 `Md`）、`show_label`、`on_change`、`on_submit`、`on_focus`、`on_blur`。控件外层是宽 Fill 的纵向容器：水平内边距按尺寸档、上下内边距 `space.2`、间距 `space.2`、交叉轴起始对齐、圆角 `radius.3`、背景与边框按字段颜色规则。

`TextAreaHeight` 是闭集：`FixedRows(u8)` 表示固定可见行数，`rows(n)` 把 0 归一为 1；`AutoGrow { min_rows, max_rows }` 表示自动增高，`auto_grow(min, max)` 把最小行数夹到至少 1、最大行数夹到不小于最小行数。组件把高度策略翻译为 `TextInput::min_rows` 与 `max_rows`，运行时按真实主题 `type.body` 的行高（22dp）换算成输入叶的最小/最大高度：固定行数的最小与最大都等于行数乘行高；自动增高的最小为 `min_rows × 行高`、最大为 `max_rows × 行高`，内容行数在两者之间由测量决定。外框高度是输入叶高度加上下 `space.2` 与上下 `border.1`（默认 3 行对应 66dp 输入叶与 76dp 外框）。输入叶与外框高度始终由行数范围决定，不随内容继续增长；内容超过可见高度时由输入内部纵向 `ScrollState` 承载（见 §9），v0 不提供手工拖拽改变大小。

Enter 插入换行；设置了 `on_submit` 时主修饰键（Windows 为 Ctrl）+Enter 在非组字时发一次 `on_submit`，不插入换行、不改文本、不发 `on_change`；普通 Enter 不提交。单行句柄绑定到 TextArea 或空标签展开为静态诊断元素。标签点击同样聚焦绑定输入；只读、禁用、错误、必填与 `show_label` 语义同 TextField。

### 6.4 诊断与业务校验

组件展开阶段与运行时挂载阶段的诊断文本：

| 条件 | 阶段 | 错误文本 |
| --- | --- | --- |
| TextField 标签为空或仅空白 | 静态校验 | `TextField 缺少标签（可访问名称来源）` |
| TextField 绑定多行句柄 | 静态校验 | `TextField 需要 TextInputState::single_line()，收到多行状态` |
| TextArea 标签为空或仅空白 | 静态校验 | `TextArea 缺少标签（可访问名称来源）` |
| TextArea 绑定单行句柄 | 静态校验 | `TextArea 需要 TextInputState::multiline()，收到单行状态` |
| 同一个 `TextInputState` 被两个已挂载输入控件绑定 | 运行时挂载诊断 | `TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件` |

编辑引擎不判断邮箱格式、必填等业务规则。组件属性提供 `error` 或 invalid 状态时，只改变可访问性语义与视觉表现，不改文本，也不拦截下一次输入；校验发生在 `on_change` 或 `on_submit` 的应用消息处理里，结果回到下一次渲染的属性。`on_change` 只在已提交文本改变时发；preedit 更新、纯移动光标、仅改变窗口大小不发。提交时机由页面定义，例如 Enter、按钮或失焦；组件提供的事件是 `on_submit`，单行 Enter 与多行主修饰键+Enter 触发它，失焦产生 `on_blur` 而不自动产生 `on_submit`。

## 7. 视觉与无障碍

光标、选区与 preedit 叠加在排版结果之上，不改变原文内容。颜色全部来自语义 token：正文使用输入节点的 tone（字段禁用时取 `TextTone::Disabled`，否则 `Primary`）；光标竖线与正文同色（`color.text.primary`）；选区背景取 `color.selection.background`，画在文字之下并按行裁剪；preedit 文本使用正文色，组字下划线取 `color.selection.background`；占位文字使用 `color.text.disabled`，字段禁用时输入文本的 tone 取 `TextTone::Disabled`；无效强调取 `color.danger.default`（字段框架与语义表达 invalid，不只靠颜色）。光标是 1 物理像素竖线，行顶与行底分别按物理像素取整，高度至少 1 物理像素，只在聚焦且未禁用时绘制；选区按行给出矩形，左右边与行顶/行底按物理像素取整，空行或行尾选区至少 1 物理像素宽；组字下划线每行沿底部画至少 1 物理像素高的一笔。颜色选择集中在适配层的文本输入颜色集合里，页面与组件不传裸颜色。状态与选中态不只靠颜色表达：只读、禁用、无效、必填进入语义状态；选区属于输入视觉，语义模型没有选区字段，选区读回只留在平台桥接点。

输入区要求的命中高度是度量 token 规定的最小命中区；视觉边框可以细，命中区不能小。运行时把文本输入节点作为指针目标登记时，命中区域是输入叶自身的盒子；字段控件外框的内边距不在输入指针目标之内（见 §9 的边界说明）。多行输入的选区或光标贴近可见区边缘时，输入自身滚入内部视口，外层滚动区域在聚焦进入时做最小必要滚入；滚动策略见 [scrolling.md](scrolling.md)。

文本输入节点暴露 textbox 语义：单行是 `Role::TextInput`，多行是 `Role::MultilineTextInput`；名称优先取显式 `name`，没有时由语义构建按 `labelled_by` 指向的静态标签文本派生；值为已提交文本（不含 preedit），每次布局或输入后刷新；状态包括 `read_only`、`disabled`、`invalid`、`required` 与外层 live；动作包括 `SetValue` 与 `Focus`。`SetValue` 在禁用或只读时拒绝，值与当前提交文本相同时不产生消息，文本实际改变时调用 `replace_text_with_history` 把替换记为一个可撤销编辑并发一次 `on_change`（组字中的 SetValue 先取消组字再替换）；`Focus` 走 `FocusModel` 的同一焦点目标并以 `FocusCause::AssistiveTech` 聚焦，随后按焦点对账发 `on_focus`。每次击键不向辅助技术发 live 播报，值的改变按输入控件语义暴露即可。语义模型没有选区字段：选区作为一个平台桥接点（`TextInputSemantics.selection`）暴露，供 UIA TextPattern 选区读回之类的平台扩展使用，不进入语义树快照。标签、帮助文字与错误信息由输入组件通过 `labelled_by`、`described_by`、`error_message` 显式关联，错误关系只在 invalid 且错误未被禁用抑制时写入。

## 8. 与排版层的关系

排版层提供行盒、字形运行、断行、基线与逐簇推进宽度；编辑层不重算字体度量。文本输入的布局几何由 `TextInputGeometry` 承担：它用与排版和绘制同一份 `MeasureShaper` 快照（真实窗口是 `RecordedShaper`，测试用 mock）对显示文本排版，按行盒与每簇推进宽度（`簇宽 + 字距`，与 `layout_text` 和适配层逐簇绘制同规则，宽度非有限或为负的簇按 0 宽）建立每个簇的起止偏移与 x 位置，从而给出：

- 光标几何 `caret(offset)`：所在可视行、行内 x（含对齐偏移，省略号行取含省略号的行宽）、行顶、行高与行基线；没有行盒时为零矩形。
- 选区逐行矩形 `selection_rects(selection)`：每行取选区与保留原文的交集；选区越过行尾（含换行）时延伸到行宽末端；空行被选中时给出零宽矩形供绘制层补至少 1 物理像素。组字下划线用同一选区矩形对组合区间求值。
- 指针映射 `offset_at(point)`：y 取所在可视行（首行之上取首行、末行之下取末行），x 按簇中点取较近边界；行尾之外取行尾（省略号行取被省略的原文末尾），空行取行首；结果落在显示文本的 grapheme 边界。
- 行操作：`line_of` 把偏移映射到可视行（软换行边界优先归下一行开头，硬换行前的偏移归上一行行尾，空行归自身）；`line_edge` 给可视行行首或行尾；`move_vertical(offset, delta, goal_x)` 按可视行移动并尽量保持目标列，首末行不动时保留原偏移与目标列。

文本输入按模式决定排版请求：单行用 `TextWrap::NoWrap`、多行用 `TextWrap::Word`，宽度约束取内容区宽度，对齐保持 Start；空文本用占位文字或一个空格建立行盒，保证空输入仍有行高与可定位的光标。文本或宽度变化后运行时重新取几何，把光标与选区映射到新的行盒，不按字符数估算宽度。显示文本（组字时是替换了 preedit 的字符串）参与排版、指针映射与绘制；已提交文本参与值语义。

光标、选区与 preedit 是叠加绘制：文本本身由 `TextLayout` 经 `Node::Text` 逐簇绘制，选区背景带在文字之下，光标竖线与组字下划线在文字之上；叠加矩形按 `text_input_bands` 从显示文本的排版报告与同一份录制的塑形留痕重建几何，再按物理像素取整。内部纵向滚动的偏移同时作用于文本绘制原点、占位、光标、选区、IME 候选锚定与指针坐标换算：窗口坐标 = 内容坐标减内部滚动偏移，指针窗口坐标加回偏移得到内容坐标；外层滚动区域的焦点滚入按可见光标矩形（已减内部偏移）计算。文本输入的测量与绘制使用同一录制塑形口径与同一内容宽度上界，多行输入与占位文字的测量行数与绘制行数一致。

## 9. 真实窗口接线与边界

真实窗口里，适配层的 `ViewRoot` 把事件接入运行时：可打印字符键（无 Ctrl、平台键或 Alt，且焦点输入可编辑）不经过应用的按键映射，而由 GPUI 的文本输入路径进入 `EntityInputHandler::replace_text_in_range`，单个非控制字符再走编辑命令的 `InsertText`（从而与连续键入共享撤销合并），多字符结果串按 `ImeEvent::Commit` 走一次整体事务；其余按键经 `map_key` 变成 `KeyEvent` 进入运行时的 `handle_key_with`，由焦点层分派为 `KeyCommand::TextInput`。指针按下、移动、抬起与滚轮经适配层换算为 dp 后交给运行时的指针与滚动模型；文本输入的命中、聚焦、定位光标、拖动选区与滚轮内部滚动在同一路径上处理。每次文本输入操作前，适配层用当帧的输入文本录制 `RecordedShaper` 快照并包装系统剪贴板构成 `TextInputEnv`；字体目录不可用时以空环境执行，只剩无几何、无剪贴板的降级路径。输入状态变化后适配层请求重绘并通知窗口文本输入已变化。

真实窗口接线的边界按设计行为记录如下：

- 统一输入脚本的 IME 步骤（`ImeSetComposition`、`ImeCommit`、`ImeCancel`）是显式 no-op（不消费事件）；真实组字经平台输入法的 `EntityInputHandler` 回调进入同一组 `apply_ime` 路径。
- 语义模型没有选区字段，选区只作为平台桥接点存在；UIA TextPattern 的选区读回不在语义快照与平台桥里。
- 多行输入在内容超过可见行上限时持有按 owner 的纵向 `ScrollState`（视口为输入内容盒高度、内容为自然内容高度），经 `TextInputHost::scroll_state()` 接到接线层；滚轮在输入内容区内先滚内部，到边界或不溢出时剩余量沿原逻辑像素交给外层滚动链；键盘、编辑与指针移动导致选区/光标变化或聚焦进入时，把光标最小滚入内部视口，不居中、已可见不滚，内容被用户滚出可见区时不强制回滚。外层 `ScrollArea` 的焦点与光标滚入用可见光标矩形，按输入盒路径位于滚动区域内容路径之下的祖先链做最小必要滚动；被输入自身行数上限裁剪的光标不触发外层滚动。文本、占位、光标、选区与 IME 坐标按内部偏移平移（窗口坐标 = 内容坐标减偏移），指针与拖选按偏移映射回内容坐标。
- 文本输入内部滚动只覆盖多行纵向。单行输入没有内部横向滚动状态：长文本超出内容宽度时由内容盒裁剪，光标随文本移动但不触发横向滚入。
- 拖动选区时多行输入的内部滚动会跟随选区光标；外层 `ScrollArea` 在拖动过程中不自动滚动，滚动只在焦点进入时的最小滚入与输入内部光标跟随时发生。
- 文本输入的指针命中区域是输入叶自身的盒子（宽度 Fill、高度由行高与行数范围决定），字段控件外框的内边距不在输入指针目标内；因此命中高度由排版行高决定，不保证等于字段控件整体高度。例如 `type.body` 行高 22dp 的输入叶位于 32dp 高的 `Md` 字段控件内时，命中高度是 22dp，小于 `size.hit.min` 的 24dp。
- 清除按钮是可聚焦按钮，点击清除会把焦点从输入移到按钮并触发一次 `on_blur`；重新点击输入恢复焦点。
- `PageUp`/`PageDown` 的步长来自宿主的一屏可见行数，真实窗口环境传入 3；`InputStep` 脚本的按键与指针步骤走真实事件路径，IME 步骤保持 no-op。
- 双击选词与三击选行不是核心语义，未接入指针接线；Shift+点击与拖动扩展已接入。

## 10. 不变量

- 一个文本缓冲区只有一个挂载中的可编辑控件所有者；克隆共享同一缓冲区而不是产生两个所有者，没有全局“当前输入框”。
- 提交文本永远是合法 UTF-8 并以 LF 规范换行；单行不含换行与制表符；任何用户操作不会把文本停在半次组字或半个 grapheme 上。
- 光标、选区端点、组合区间端点与 preedit 光标始终落在 grapheme 边界；替换与删除不会撕开用户感知字符。
- 文本改变必经事务路径并按历史策略记账；单纯移动光标不清空重做栈，事务放弃不留下部分选区、历史或文本。
- 输入法消费的键不触发应用快捷键；组字 preedit 不进入已提交文本、版本号、历史与语义值，组字状态不泄漏到别的控件；失焦清理会话，不留下悬挂 preedit。
- 编辑引擎不做网络、IO、业务校验与绘制；只产出文本、选区、版本、剪贴板数据与变化结果；剪贴板只交换纯文本。
- 文本、光标、选区与组字下划线的颜色只取语义 token（`color.text.*`、`color.selection.*`、`color.danger.default`），输入控件与页面不传裸颜色。
- 输入、选区与组字在测量、绘制、指针映射与 IME 锚定中使用同一份显示文本排版几何与同一内容宽度上界。

## 11. 相关文档

- 排版、字体与测量：[typography.md](typography.md)
- 控件 API 与字段框架：[component-api.md](component-api.md) · [field-framework.md](field-framework.md)
- 组件行为与视觉规格：[kernel-components.md](kernel-components.md)
- 焦点、键盘与指针模型：[focus-keyboard.md](focus-keyboard.md)
- 滚动与最小滚入：[scrolling.md](scrolling.md)
- 文本输入的语义与无障碍：[accessibility.md](accessibility.md)
