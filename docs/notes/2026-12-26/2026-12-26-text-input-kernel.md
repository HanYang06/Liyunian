# M4 文本输入编辑内核：决定与接口

> 过程记录，2026-12-26。任务板 task-27（Timeline tree-d6410adbbe657be9 / m4-text-input）；分支 task/m4-text-input，worktree D:/Project/Liyunian-worktrees/m4-text-input，从 main 868556c 切出。
> 关联设计：[text-input.md](../../design/liyunian-gelv/text-input.md)、[typography.md](../../design/liyunian-gelv/typography.md)、[engineering-foundation.md §3–§4](../../design/liyunian-gelv/engineering-foundation.md)。
> 交付范围：roadmap M4 第 6 步前半，纯逻辑编辑内核；接线留待焦点/颜色/滚动/无障碍就绪后由后续任务完成。

## 1. 范围与结论

`gelv/ui/src/text_input.rs` 实现 `TextInputModel` 及其配套值类型，不依赖 GPUI，不调用 OS 剪贴板，不接收窗口/IME 事件，不做绘制。键盘/指针/IME 事件到 `EditCommand` 或组字方法的映射、剪贴板 IPC、排版层行盒、指针坐标映射、候选框定位、自动滚动、绘制与无障碍语义均不在本任务范围内。公开 API 经 `lib.rs` 导出 `pub mod text_input`，同步更新 `tests/api_surface.rs` 的公开文件清单与导出模块快照，README §1/§3/§9/§10 更新。

## 2. 关键决定

### 2.1 位置单位与文本规范化

- 所有公开位置是 UTF-8 字节偏移，并且用户可见的光标、选区端点、组合区间端点都落在 extended grapheme cluster（Unicode UAX #29，`unicode-segmentation = 1.14.0`，与 Cargo.lock 既有版本一致）边界上；`set_caret`/`set_selection` 把任意原始偏移夹到文本范围并吸附到最近 grapheme 边界（等距取较早边界）。
- 文本换行统一为 LF（CRLF 与单独 CR 输入时归一化）；单行会话把输入、粘贴、组字提交中的 LF 与制表符转成空格，且 `InsertNewline` 不生效。多行保留制表符（键盘 Tab 不用于插入制表符由接线层保证）。
- 插入/删除/替换后折叠光标到替换文本末尾（删除时即删除起点），并再次吸附到 grapheme 边界，保证组合序列与 ZWJ/键帽不被拆开。
- 词移动/词删除使用 UAX #29 `split_word_bounds` 边界（逐词边界段，不按空白猜词）；行移动使用 LF 分隔的逻辑行（LineStart/LineEnd），文档首尾单独有 DocumentStart/End。

### 2.2 选区与移动

- `Selection { anchor, focus }`：anchor 固定端、focus 活动端；反向选区保留方向，`range()` 返回有序区间；`caret()` 定义为 focus。
- `Move { motion, extend }`：`extend=true` 时 anchor 不动、focus 移动（可收缩并可翻转方向）；`extend=false` 且已有选区时按运动方向折叠到 range.start（前移类）或 range.end（后移类），不额外多走一步。仅当选区实际改变时才断开连续键入合并。
- `SelectAll` 把选区设为 0..len；纯选区操作不改变文本版本号，只递增 selection_version。
- 稳定的选区/光标坐标由字节偏移 + grapheme 边界不变量保证；随机序列测试每步检查选区端点与组合区间都落在 grapheme 边界。

### 2.3 编辑命令与纯数据剪贴板

- `EditCommand`：`InsertText(String)`、`InsertNewline`、`Backspace`、`Delete`、`BackspaceWord`、`DeleteWord`、`Move { motion, extend }`、`SelectAll`、`Copy`、`Cut`、`Paste(String)`、`Undo`、`Redo`。
- 有选区时 Backspace/Delete/BackspaceWord/DeleteWord/Cut 都删除选区本身；折叠选区时按 grapheme 或词边界删除。
- 空文本插入/粘贴是无操作；空粘贴即使有选区也不删除选区（接线层不应把空剪贴板当删除）；空组字提交等同取消。
- Copy/Cut 通过 `EditOutcome::clipboard()` 返回纯文本，不调用平台剪贴板；折叠选区上的 Copy/Cut 无剪贴板数据且不产生编辑；粘贴通过 `Paste(String)` 由接线层送回。
- `replace_text_with_history` 把整段文本替换记录为一个撤销组并可被撤销/重做；`set_text` 作为程序初始化替换，规范文本、取消组字、清空撤销/重做历史并把光标放到末尾。

### 2.4 撤销/重做与分组

- 历史以 `UndoGroup { before, after }` 快照组保存文本与选区；`before`/`after` 的选区可精确恢复方向。
- 连续键入的合并条件：命令为 `InsertText`、规范化文本非空且不含 LF、插入前是折叠光标且插入点等于光标、上一个历史组仍是最近一次可合并键入、`now >= last.at` 且 `now - last.at < UNDO_MERGE_INTERVAL`（500ms）。停顿达到 500ms、时间倒退、光标/选区改变、换行、粘贴、替换选区、删除、IME 提交、失焦或新编辑都会断开合并。
- 粘贴、替换选区、删除选区、换行、IME 一次提交各自是独立组；新文本编辑清空重做栈；纯光标移动、仅选区变化、Copy 与 preedit 更新不清空重做栈。
- 撤销/重做恢复 before/after 的文本与选区，并把撤销/重做组在两侧栈间移动；重做顺序为最近撤销的组先重做。
- `with_undo_limit(limit)` 设置组上限（默认 `DEFAULT_UNDO_LIMIT = 100`），超限丢弃最旧组；`limit = 0` 关闭历史。上限按组数计（快照式历史的内存随文本大小增长；v0 接受这一成本，本记录保留为后续可改进点）。
- 版本号：`version` 在已提交文本每次改变时单调递增；`selection_version` 在选区实际改变时递增；撤销/重做、事务放弃恢复文本都保持单调递增不回退；preedit 更新不改变两者。

### 2.5 显式事务

- `begin_transaction() -> bool`（已有事务时返回 false，不嵌套）；`commit_transaction()` 把事务开始到当前的净文本变化记录为一个撤销组并清空重做栈（仅选区变化时不建组、不清重做）；`abort_transaction()` 恢复事务开始前的文本、选区、撤销/重做栈、组字会话与键入合并状态。
- 事务期间文本编辑命令照常修改缓冲区以便事务中后续命令看到最新文本，但不各自建组；撤销/重做、`set_text`、`replace_text_with_history` 在事务期间被忽略。
- 放弃时版本号保持单调：恢复导致文本或选区改变时相应版本号递增，历史栈恢复到开始前；因此被放弃的中间编辑不会留下历史或选区半改。

### 2.6 输入法组字会话

- `Composition { preedit, caret, range }`：preedit 不写入已提交缓冲区，不改变版本号、选区、文本或历史；`range` 是开始组字时当前选区的有序范围（也可由 IME 更新时的当前选区自动开始），`caret` 是 preedit 内的字节偏移并吸附到 grapheme 边界（`None` 取 preedit 末尾）。
- `begin_composition` 开始会话并断开连续键入合并；`update_preedit` 可在无活动会话时自动以当前选区为组合区间开始；相同 preedit/caret 不产生变更。
- `commit_composition`：把 preedit 用与输入相同的规范化规则替换组合区间，作为一次整体编辑（一个撤销组、一次文本改变，重新清空合并边界）；preedit 为空时等同取消；提交后选区折叠到插入文本末尾并清理会话。preedit 与选区文本相同导致文本不变时只折叠选区、不建历史组。
- `cancel_composition`：丢弃 preedit，文本、选区、版本与历史不变。
- 组字期间的命令语义：`Move`、`SelectAll`、`set_caret`、`set_selection` 先提交当前组字（如非空）再执行选区/光标操作，从而支持点击/移动光标时保留已组字内容；`InsertText`、`InsertNewline`、`Backspace`、`Delete`、`BackspaceWord`、`DeleteWord`、`Paste`、`Cut`、`Copy`、`Undo`、`Redo` 在组字期间被忽略（接线层应先把 IME 事件交给提交/取消，或在 IME 未消费按键时先结束组字再派发命令）。
- `blur(commit_preedit: bool)`：组字期间按平台惯例提交或取消并清理会话；无组字时只断开连续键入合并（接线层在失去焦点时调用）。

### 2.7 修改结果与版本号

- 每个命令/编辑方法返回 `EditOutcome { text_changed, selection_changed, composition_changed, version, selection, clipboard }`：`text_changed` 对应未来 on_change 的触发条件；纯选区/光标变化、preedit 更新、复制、被忽略的命令均为 false。
- 接线层可在命令返回后按 `text_changed` 调 on_change、按 `selection_changed`/`composition_changed` 请求重绘；事务中的命令各自返回净变化，接线层应在 `commit_transaction`/`abort_transaction` 后统一决定是否发 on_change，避免对已放弃的中间编辑发事件。

### 2.8 命名：内核值类型 `TextInputModel` 与后续共享句柄 `TextInputState`

- 内核纯值类型命名为 `TextInputModel`（`&mut self` 值语义，按值持有/移动）。原名 `TextInputState` 与设计 [text-input.md §2.3](../../design/liyunian-gelv/text-input.md) 已冻结的组件 API 契约撞名：设计里的 `TextInputState` 是父层或组件持有的**编辑会话句柄**（一个缓冲区同一时间只有一个所有者，最终共享句柄形态），由后续 M4 文本输入接线任务落地。
- 后续接线任务的 `TextInputState`（父层共享句柄）将包装 `TextInputModel`：句柄负责与 GPUI 事件、焦点、剪贴板、排版行盒和重绘的接线，`TextInputModel` 继续承担纯逻辑的文本缓冲、选区、编辑命令、撤销/重做、事务与 IME 组字会话状态。本任务不改动设计文档，也不预先实现该句柄。
- 改名只涉及类型名及其构造/方法的调用点、文档与测试；行为、公开 API 语义与测试断言不变。`Selection`、`Composition`、`Motion`、`EditCommand`、`EditOutcome` 等名称不变。

## 3. 接口清单

公开模块 `gelv_ui::text_input`：

- `TextInputModel`：`new`（多行）、`single_line`、`with_undo_limit`、`apply(EditCommand, Duration)`、`set_caret`、`set_selection`、`begin_composition`、`update_preedit`、`commit_composition`、`cancel_composition`、`blur`、`set_text`、`replace_text_with_history`、`begin_transaction`、`commit_transaction`、`abort_transaction`；只读 `text`、`len`、`is_empty`、`selection`、`caret`、`selected_text`、`version`、`selection_version`、`is_composing`、`composition`、`in_transaction`、`undo_depth`、`redo_depth`、`undo_limit`、`is_multiline`。
- `Selection`：`new`、`anchor`、`focus`、`range`、`is_collapsed`。
- `Composition`：`preedit`、`caret`、`range`。
- `Motion`：`PrevGrapheme`、`NextGrapheme`、`PrevWord`、`NextWord`、`LineStart`、`LineEnd`、`DocumentStart`、`DocumentEnd`。
- `EditCommand`：上述 13 个命令；`EditOutcome`：`text_changed`、`selection_changed`、`composition_changed`、`version`、`selection`、`clipboard`。
- 常量 `UNDO_MERGE_INTERVAL`（500ms）、`DEFAULT_UNDO_LIMIT`（100）。

依赖：`gelv/ui/Cargo.toml` 增加直接依赖 `unicode-segmentation = 1.14.0`（Cargo.lock 中已有该版本，未引入新的传递依赖）；`Cargo.lock` 随本任务提交更新。

## 4. 测试与验证

- 单元测试（`src/text_input.rs`）：`prepare_input`、grapheme 边界（组合音标/ZWJ 家庭/键帽）、偏移归一化与夹取、词边界、逻辑行首尾、选区 range。
- `tests/text_input.rs`：换行/单行规范化、组合音标/ZWJ/键帽/汉字/拉丁的 grapheme 移动与删除、选区归一化与方向、grapheme/word/line 移动与扩展、插入/替换/删除命令、换行/单行规则、粘贴替换与空粘贴、Copy/Cut 纯数据、版本与结果标志、空串与两端光标、grapheme 不拆分。
- `tests/text_input_history.rs`：键入合并与 500ms/时间倒退/光标移动/选区变化断开、换行/粘贴/删除选区独立组、重做栈清空与选择/复制保留、撤销上限与 0 关闭、`set_text` 清历史、`replace_text_with_history`、事务提交成一组的撤销/重做、事务内忽略撤销/重做/程序替换、事务放弃恢复文本/选区/历史/组字、仅选区事务不建组不清重做。
- `tests/text_input_ime.rs`：preedit 不进入文本/历史/版本、提交替换选区与反向选区恢复、空 preedit 提交与取消、匹配文本提交只折叠选区、blur 提交/取消与断开合并、组字中编辑/剪贴板/历史命令被忽略、选区/移动命令先提交再执行、preedit 光标归一化、自动开始组字、单行提交规范化。
- `tests/text_input_properties.rs`（固定种子 xorshift64*）：随机编辑序列（含编辑命令、选区/移动、组字、事务、程序替换）逐步检查 CR 已规范化、单行不含 LF/TAB、选区与组合区间边界合法、版本号单调、历史深度不超上限；随机单步编辑经 Undo/Redo 还原文本与选区；随机非键入多步历史逐组撤销/重做。
- 公开 API 守卫：`tests/api_surface.rs` 的 `PUBLIC_FILES` 加入 `text_input.rs`、导出模块快照加入 `text_input`，公共代码不含底座标识符与裸值类型签名，已通过。

## 5. 接线余项（留给后续任务）

- 落地设计 text-input.md §2.3 的 `TextInputState`（父层持有的编辑会话句柄，最终共享句柄形态）：作为包装本任务纯值内核 `TextInputModel` 的接线层状态句柄，由 M4 文本输入接线任务实现。
- 键盘事件到 `EditCommand`/`Motion` 的映射与快捷键分发；输入法事件到 `begin_composition`/`update_preedit`/`commit_composition`/`cancel_composition`/`blur` 的映射；候选窗口定位与 IME 未消费按键的优先级（组字期间应用快捷键不抢触发，内核已忽略组字中的编辑/历史/剪贴板命令）。
- 系统剪贴板读写（把 `EditOutcome::clipboard()` 写回平台，粘贴时调用 `Paste`）；纯文本与富文本回退策略。
- 排版层行盒映射：视觉行上下移动、目标列保持、指针坐标到字节偏移的最近 grapheme 边界映射、双击选词/三击选行、拖出视口继续追踪；内核已提供归一化的 `set_caret`/`set_selection` 与逻辑行首尾命令。
- 自动滚动让光标可见、选区/preedit 下划线绘制、光标形状与颜色 token、无障碍 textbox 语义（名称、描述、值、选区、只读/禁用/无效状态）。
- 真实中文输入法验收（组字、候选切换、退格删拼音、取消、整段提交、组字中移动光标/选区、失焦/回焦点后无悬挂状态、提交只发一次 on_change）。
- 历史容量目前按组数限制并保存文本快照；后续如需按字节控制内存可改为增量历史或加字节预算，不影响公开接口。

## 6. 未改动的共享文件

未修改根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、设计文档与主题/字体资产；只改 `gelv/ui/src/text_input.rs`（新）、`gelv/ui/tests/text_input*.rs`（新）、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、`gelv/ui/Cargo.toml`、`Cargo.lock` 与本记录。
