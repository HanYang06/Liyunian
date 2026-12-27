



# gelv-samples

格律 M6 的五个薄集成样例（engineering-foundation.md §4.5）：当前 crate 已合入 `form`/`editor`/`workspace`/`confirm`/`mail` 五个。

| 样例 | 模块 | 状态 | 验证 |
| --- | --- | --- | --- |
| 邮箱式多栏 + 10k 虚拟列表 | `samples::mail` | 已交付 | 10k 虚拟滚动、选中、键盘（方向键/End/Home）、Menu/Toast |
| 工作区三栏与面板 | `samples::workspace` | 已交付 | SplitPane/Adaptive 三栏、面板切换（ListRow/Tabs）、ScrollArea/Button/IconButton、四主题与 100–200% 缩放 |
| 设置/表单页 | `samples::form` | 已交付 | 输入、校验、加载与提交（TextField/TextArea/Select/RadioGroup/Checkbox/Switch/Button + 错误/加载/Toast；真实窗口 `tests/form.rs`） |
| 删除确认模态流 | `samples::confirm` | 已交付 | 焦点陷阱、归还与危险操作 |
| 大文本与中文编辑 | `samples::editor` | 已交付 | IME、排版与缩放 |

样例只验证原语组合与公开 API 成立，不引入业务存储、网络或真实邮件协议。

统一验收对照（五样例 × §4.5 验证意图、当前状态、测试名、依赖清理与已知缺口）见 [docs/notes/2026-12-27-m6-accept.md](../../docs/notes/2026-12-27-m6-accept.md)。

## samples::form（设置/表单页，2026-12-27 交付）

- 状态/消息：`FormState`（名称/备注 `TextInputState`、`digest: Option<Digest>` + `digest_open`、`plan: Option<Plan>`、`notifications`/`sound`、`saving`、三处字段错误、`submitted`、`last_toast_end`）与 `Msg`（NameChanged/NotesChanged/DigestChanged/DigestOpenChanged/PlanChanged/NotificationsChanged/SoundChanged/Save/Saved/SaveFailed/Undo/Reset/ToastRemoved）；`update` 是纯状态机（异步完成由页面投递 `Saved`/`SaveFailed`）。
- 校验：显示名称去空白后必填且 ≤32 字符（`显示名称不能为空`/`显示名称最多 32 个字符`）；备注 ≤120 字符（`备注最多 120 个字符`）；摘要频率必选（`请选择摘要频率`）；首错由「保存」产生，之后字段变化即时重校验；错误非空即 invalid 并取代说明。
- 保存：校验失败时字段错误 + 危险 Toast；通过后记录保存前快照、进入加载（全部字段 disabled、保存按钮 loading、重复 Save 忽略）、名称去首尾空白；`Saved` → 计数并弹成功 Toast（动作「撤销」+ 关闭）；`SaveFailed` → 结束加载并弹危险 Toast；「撤销」恢复保存前快照（含未去空白名称、digest/plan/开关）；「恢复默认」清空值/错误/加载并保留保存次数。
- 实现：`src/samples/form.rs`；测试 `tests/form.rs`（CPU 状态机 + 真实窗口 `ViewSession` 1 项：键盘输入/校验/加载/Enter 提交/成功与失败 Toast/撤销动作/关闭按钮/重置）。
- 缺口：Select 展开列表的真实窗口交互依赖 `m4-overlays-content`（现已合入 integrate）；本样例真实窗口测试仍用 `Msg::DigestChanged` 模拟已选，Select 展开菜单的指针/键盘选择由组件测试覆盖；详情见 `docs/notes/2026-12-27-samples-form.md`。

## samples::editor（大文本与中文编辑）

`gelv_samples::samples::editor` 是第五个样例的落地：根为填满视口的纵向 `ScrollArea`，内容纵向排列
`TextField` 标题（必填/placeholder）、`TextArea` 正文（必填、`TextAreaHeight::auto_grow(6, 14)`、多行/长中文、
`on_change` 与主修饰键+Enter `on_submit`、`error` 校验）、操作按钮（`Button::secondary/primary`：载入长文/清空/提交）、
字数/行数/修改/提交计数与 `semantic_live(Polite)` 状态文本、`TextArea` 只读预览（`read_only(true)`，12 行）与
禁用草稿（`disabled(true)` + 被抑制的 `error` + 说明）、底部单行 `TextField` 备注（验证滚动区域内焦点滚入）。
样例只组合 `gelv_components` / `gelv_ui` 公开 API；状态是父层 `EditorState`（`title`/`body`/`preview`/`disabled_note`/`note`
五个 `TextInputState` 句柄 + `scroll: ScrollState` + `body_error`/`edits`/`submitted`/`status`/`log`），消息是
`EditorMsg::{TitleChanged, BodyChanged, BodySubmitted, LoadLong, Clear, Submit, NoteChanged}`。常量：
`EDITOR_TITLE`、`EDITOR_INITIAL_TEXT`、`EDITOR_LONG_TEXT`、`EDITOR_DISABLED_NOTE`、`EDITOR_NOTE_TEXT`、`MAX_EDITOR_CHARS`（1200）。

**行为与验证。** `src/samples/editor.rs` 3 项纯 CPU 单测：初始状态一致且在上限内、校验（空/仅空白必填、超上限含实际字数、长文样例在限内）、行数计数（末尾换行/空行）。真实窗口 `tests/editor.rs`（1 项，约 59s）：初始语义快照（`TextField`/`TextArea` 角色、`name(label)` 名称、`labelled_by`/`described_by` 关系、required/read_only/disabled/invalid/live、值同步）；TextAreaHeight 像素高度（正文 6 行叶 132dp/外框 142dp、只读 12 行、禁用 3 行，实际主题 `type.body` 行高 22dp + 上下 padding/border 10dp）；标签点击聚焦；键入 ASCII、单字符中文与多字符中文 IME 提交（`dispatch_keystroke` 多字符经 `EntityInputHandler::replace_text_in_range` → `ImeEvent::Commit` → `apply_ime` 路径，一次 `on_change`）；系统剪贴板全选复制粘贴与 Ctrl+Z 撤销；Enter 换行、Ctrl+Enter 提交；只读预览可聚焦但不改文本/不发 `on_change`；禁用草稿不编辑不产生消息；清空→提交报必填（错误关系/invalid/live、错误取代说明、字段高度不跳动）→键入即时清除；超上限错误（含实际字数）；载入长文（预览同步、正文夹到 14 行、外层滚动 max>0、滚轮滚动）；Tab 焦点顺序（Pressable 先，文本输入按 lowering 顺序）到页面底部「备注」输入触发外层滚动链焦点滚入（offset>0，bounds 可见）。`tests/editor_zoom.rs`（1 项，约 28s，`UiScale::new(1.5)`）：150% 下窗口逻辑视口 1280×800 → dp 视口 1280×system/1.5、根 ScrollArea 填满 dp 视口；dp 盒高不随缩放改变；语义物理 bounds = dp×1.5（正文 6 行 198px、长文 14 行）、编辑/多字符 IME 提交/错误校验/载入长文/滚轮/焦点滚入在 150% 下成立，编辑改变捕获画面。

**限制（与 `docs/notes/2026-12-27-sample-editor.md` 一致）：** 真实微软拼音的组字 preedit、候选窗口定位、退格删拼音、Esc 取消与失焦人工门禁未做（自动化覆盖 `apply_ime` 的 Commit 路径与 UI 文本输入接线；`apply_ime` 的 Start/Update/Cancel/Blur 由 `gelv/ui` 的 CPU 单测与 `text_wiring_window` 覆盖）；AutoGrow 超过 14 行的输入内容由内容盒裁剪（内部滚动未接，样例用外层 `ScrollArea` 滚动页面）；只读预览超过 12 行同样裁剪；播放真实窗口测试受资源治理约束（单次串行运行，由 lead 统一验证复跑）。

## workspace 样例（`samples::workspace`，task-81）

- **模块 API**：`WorkspaceState`（面板、选中邮件、完成标记、两个 `SplitState` 分隔句柄、`ScrollState`、事件日志）、`WorkspacePanel::{Inbox, Reminders, Todos}`、`WorkspaceMsg`、`WorkspaceEvent`、`update(state, message)`、`view(state) -> Element<WorkspaceMsg>`、`workspace_adaptive(state) -> Adaptive<WorkspaceMsg>`（三方案齐全，可放进给定宽度的容器验证 Compact/Medium）。只使用 `gelv_components` 的公开组件/原语与 `gelv_ui` 的重导出；不新增节点、不碰 GPUI 类型、不用裸样式。
- **布局**：`Adaptive` 按可用内联宽度与主题断点（<640dp Compact / 640–1024dp Medium / ≥1024dp Expanded）只挂载选中方案：Compact = 单栏顶部 `Tabs`（收件箱/提醒/待办，只挂载选中标签面板）；Medium = `SplitPane` 两栏（`ListRow` 导航 + 面板内容）；Expanded = `SplitPane` 嵌套三栏（+ 详情栏；两条分隔条带名称、可拖拽/键盘调整/双击复位，`on_resize`/`on_reset` 消息进入事件日志）。
- **内容组合**：收件箱 `ScrollArea` + 10 个邮件 `ListRow`（leading 头像色块、description 发件人+摘要、meta 时间、selected、on_press 选中）；详情栏 `Surface::raised`（头像/发件人/`Badge` 已完成或待处理/标题/`Divider`/正文段落/`Button` 回复·转发/`IconButton` 标记完成）；提醒面板静态 `ListRow`（无 on_press 的静态行）；待办面板 `Surface::raised` 卡片 + `Button`（新建待办）+ `IconButton`（搜索待办）；导航栏 `Surface::flat` + `ListRow`（selected 由父层传入）+ 重置分栏 `Button`。
- **交互与状态**：点击导航/邮件/动作/标签 → `WorkspaceMsg` → `update` 改父层状态与事件日志；分隔比例句柄由父层持有后传入视图；完成标记随选中邮件切换而复位。
- **CPU 状态机测试**：`src/samples/workspace.rs` 的 `workspace_state_machine_and_views_validate_cpu`（不启动 GPUI：面板切换、邮件选择与越界忽略、完成标记与复位、动作/分隔/复位日志、各状态 `view`/`workspace_adaptive` 静态校验）；四主题 × 四缩放静态校验在 `tests/workspace.rs` 同测试内完成。
- **测试与验收证据**（三个真实窗口测试二进制各启动一次 GPUI 应用；按顺序单次运行）：
  - `cargo test -p gelv-samples --test workspace`（Light + 有效 UiScale 1.0，视口 1600dp → Expanded）：初始语义/几何：导航 `ListItem` 收件箱 selected=true、提醒 selected=false、待办存在；`Separator`「调整导航栏宽度」「调整详情栏宽度」；`Text`（`Text::title`）「收件箱」「周报与下周计划」；三栏横向顺序 导航行 < 导航分隔条 ≤ 主标题 < 详情分隔条 ≤ 详情标题且详情 x > 700dp；`Button` 回复/转发/标记完成存在；回复按钮内取样像素 = Light `accent.default`（容差 3）、按钮高度 20–40 物理像素。点击导航「提醒」→ `panel == Reminders`、日志 `[Panel(Reminders)]`、画面变化、`Text`「团队站会」「周报截止」存在、邮件 `ListItem` 不挂载、提醒导航 selected=true；点击「待办」→ `Text`「今日待办」、静态行标题 `Text`「复核组件守卫」、`Button`「新建待办」「搜索待办」存在，点击分别记录 `NewTodo`/`Refresh`。回「收件箱」→ 点击邮件行「发布检查清单」→ `selected_mail == 2`、日志 `SelectMail(2)`、画面变化、详情 `Text`「发布检查清单」、该行 selected=true；点击「回复」→日志含 `Reply`；点击「标记完成」→ `done == true`、日志末项 `ToggleDone`、`Text`「已完成」、按钮名变「取消完成」且「标记完成」消失。滚动收件箱（在首封邮件中心 scroll dy=200dp）→ `inbox_scroll.offset().y > 0`、画面变化。四主题（`ThemeProfile::ALL`）× 有效缩放 [1.0, 1.25, 1.5, 2.0]：`view`、`workspace_adaptive`、三面板视图各自 `validate()` 通过（纯 CPU）。
  - `cargo test -p gelv-samples --test workspace_scale`（Dark + 有效 UiScale 2.0，800dp → Medium）：`geometry.ui_scale() == 2.0`；导航 `ListItem` 收件箱 selected、导航在内容左侧、主标题 x 在 340–560 物理像素、导航分隔条 x 在 300–420（22%×800dp×2≈352px）；无详情分隔条、无回复/转发按钮；截图宽 1600 物理像素；点击「待办」导航（坐标 = 语义 bounds 物理像素 ÷ 2）→ `panel == Todos`、日志 `[Panel(Todos)]`、画面变化；`Button`「新建待办」高度 ≈56 物理像素（Sm 28dp×2）、表面取样像素 = Dark `accent.default`（容差 3）；点击「新建待办」→日志末项 `NewTodo`。
  - `cargo test -p gelv-samples --test workspace_compact`（Light + 有效 UiScale 3.0 测试专用缩放，可用宽约 533dp、高约 333dp → Compact）：无导航 `ListItem`、无两条分隔条、无回复/转发按钮；`TabList`「工作区面板」存在，`Tab` 收件箱 selected=true、提醒 selected=false、待办存在；选中收件箱面板的 `Text`「收件箱」与邮件 `ListItem` 挂载，标签条在面板标题上方；点击「提醒」标签 → `panel == Reminders`、日志 `[Panel(Reminders)]`、画面变化、`Tab` 提醒 selected=true、收件箱 selected=false、`Text`「团队站会」「提醒」存在、邮件 `ListItem` 不挂载（只挂选中标签面板）；点击「待办」标签 → `Text`「今日待办」、`Button`「新建待办」「搜索待办」存在（3.0 缩放下视口只有 ~333dp 高，底部动作行溢出到视口外、语义存在但无 bounds，不在此测试点击）；点击面板头 `Button`「刷新」→ 日志末项 `Refresh`、仍选中待办标签。
  - 基本检查：`cargo fmt --all -- --check`、`cargo check -j 4 -p gelv-samples --all-targets --locked` 通过；无根 Cargo/lock 改动。
- **限制与说明**：
  - Compact 真实窗口用 UiScale 3.0（`UiScale::new` 只拒绝非正/非有限值，允许测试显式指定；3.0 不是产品缩放档）：系统窗口逻辑视口固定 1280×800，有效缩放 100–200% 对应可用宽 1600–800dp，只落 Expanded/Medium；Compact（<640dp）需 >2.5 的缩放，故单列 `tests/workspace_compact.rs` 以 3.0 覆盖（约 533×333dp，视口较矮，待办卡片底部动作行会溢出到视口外，故 Compact 只点击标签与面板头按钮）。`workspace_adaptive` 暴露三方案齐全的自适应节点供静态校验/嵌入方使用。
  - 四主题覆盖：真实窗口为 Light@1.0（Expanded）、Dark@2.0（Medium）、Light@3.0（Compact）；四主题 × 四缩放（100–200%）的视图/自适应/三面板静态 `validate` 在 `tests/workspace.rs` 纯 CPU 完成（主题准备 + `validate()`）；未做 16 个真实窗口会话的四主题像素矩阵（资源治理要求避免真实窗口批量测试；主题对比度/角色解析已有 `gelv/ui`/`gelv/theme` 既有测试）。
  - 语义角色约定：`ListRow` 有 `on_press` 为 `ListItem`（名称=标题、selected），静态行标题为 `Text`；`Tabs` 为 `TabList`/`Tab`；分隔条为 `Separator`（名称来自 `divider_name`）；`Button`/`IconButton` 为 `Button`；`Badge` 文案与 `Text::title` 均为 `Text` 角色（`Text::heading` 才是 `Heading`）。组件语义角色调整时需同步更新样例测试。
  - 样例不引入浮层、虚拟列表或远程内容（分别由 confirm / mail / editor 样例或后续任务覆盖）；`IconName` 只取闭集 14 个中的 Search/Info/Check/Warning/Success/Plus（无星标/日历专用图标，面板图标为近似语义）。
  - 真实窗口测试会启动 GPUI 应用（约 8–30s 各二进制）；按单次、顺序运行；并发负载下可能受时序影响（与既有真实窗口测试同性质）。详见 [docs/notes/2026-12-27-m6-sample-workspace.md](../../docs/notes/2026-12-27-m6-sample-workspace.md)。

## 删除确认模态流（`samples::confirm`）

`src/samples/confirm.rs` 是一个只组合公开 API 的薄页面：记录卡片 + 动作行（`详情` Popover 触发器 → `操作`
Menu 触发器 → `删除…` Dialog 触发器，**破坏性动作放最后**）+ 中置 Dialog + ToastHost。事件日志
`ConfirmState::log` 供验收断言；`ToastHostState` 非 `Send`，按组件测试同一做法放线程本地
（`confirm::toast_host()` / `confirm::reset_toasts()`），`ConfirmState` 只含可发送标记与日志。

- **公开 API：** `ConfirmState`（`new`/`default`、`popover_open`/`menu_open`/`dialog_open`/`deleted`/`log`、
  `record_title()`）、`ConfirmAction`（`Rename`/`CopyLink`/`Archive`/`Export`/`SaveAs`）、`ConfirmMsg`
  （Popover/Menu/Dialog 开关与关闭协议、菜单选择、删除确认/取消、Toast 撤销、Toast 移除）、`view(&ConfirmState)`、
  `update(&mut ConfirmState, ConfirmMsg)`、`toast_host()`、`reset_toasts()`。
- **焦点/模态策略：** Dialog `DialogSize::Md`、`description`、`show_close_button(false)`（初始焦点安全落在
  动作行首个「取消」，而不是关闭按钮）、`dismiss_on_escape(true)`、`dismiss_on_outside_press(false)`（遮罩
  点击不关闭）、动作 `[取消, 删除(danger)]`（危险动作最后）；Popover `focus_content(true)`（打开即聚焦内容
  「关闭详情」按钮，Esc/外部点击关闭并归还「详情」触发器）；Menu `focus_content(true)` + roving 纵向
  （方向键跳过禁用「导出」与分隔条，Enter 选择；选择后关闭并归还「操作」触发器）；Toast 危险语气带
  「撤销」动作与关闭按钮（运行时焦点目标，Tab 可达、焦点暂停计时）。
- **键盘-only 验收：** `tests/confirm.rs`（真实窗口，单测 `confirm_modal_flow_keyboard_only_focus_trap_restore_and_undo`）：
  Tab→详情 Enter 开 Popover→Esc 关（`on_dismiss(Escape)`、焦点归还触发器）→Enter 再开→外部点击关
  （`OutsidePress`）→Enter 再开→Esc 关→Tab→操作 Enter 开 Menu→↓↓ 跳过禁用「导出」落到「归档」→Enter
  归档弹 Toast→Tab→删除… Enter 开 Dialog→初始焦点「取消」Enter 取消（安全，未删除）→Enter 重开（证明焦点
  归还打开它的触发器）→Tab/Shift+Tab 在陷阱内循环→遮罩点击不关闭且无消息→Tab 到「删除」Enter 确认→记录
  已删除 + 危险 Toast→Tab 到 Toast「撤销」Enter 恢复→断言 Toast 栈（归档 Toast 保留、删除 Toast 按
  ActionTriggered 移除、恢复 Toast 出现）与最终只剩 Toast 条目。
- **CPU 状态机测试：** `src/samples/confirm.rs` 的 `confirm_state_machine_and_views_validate_cpu`（不启动 GPUI：初始状态、Popover/Menu/Dialog 开关与关闭协议日志、取消/确认/撤销/ToastRemoved 日志、各状态视图静态校验）。
- **运行时配套修复：** 样例 Menu 面板是 Popup 内容根下的 `FocusScope`（roving），原先
  `FocusModel::open_scope` 只接受「初始焦点目标直接属于被打开作用域」，导致 `focus_content(true)` 的初始
  焦点在嵌套非模态作用域时被丢弃、Menu 打开后焦点留在触发器；本任务把初始焦点接受条件放宽为「目标所属
  作用域是被打开作用域本身或其后代」（`gelv/ui/src/focus.rs`），Menu/Popover 内容里的嵌套 FocusScope 都
  随之可用。既有焦点纯模型单测见 `cargo test -p gelv-ui --lib focus`。
- **运行：** `cargo test -p gelv-samples --test confirm -j 4 -- --test-threads=1`（真实窗口；单测约 34s，仅
  必要定向验证时单跑）。过程记录见 [docs/notes/2026-12-27-sample-confirm.md](../../docs/notes/2026-12-27-sample-confirm.md)。

## samples::mail（邮箱式多栏 + 10k 虚拟列表，task-78）

`src/samples/mail.rs` 是邮箱/收件箱式三栏薄页面（只组合公开组件/原语；不引入业务存储、网络或邮件协议）：

- **布局与内容：** 根 `Surface::flat` → 纵向标题/三栏 HStack（`gap space.4`）→ `ToastHost`；左栏文件夹导航
  `Surface::raised` 固定 `space.10` 宽（96dp），`ListRow` 收件箱(10,000 封)/已发送(12 封)/归档(24 封)，显示未读数、
  选中态与 `on_press`；中栏 `Surface::raised` 权重 2，内含 `VirtualList<u32, MailMsg>`（10,000 项、固定行高
  `space.10` = 96dp、`overscan(4)`、稳定 key = 索引、`selected_key` 同步选中行、行 = `ListRow` 标题/发件人+摘要/
  时间/未读 `Badge::accent("未读")`/选中态/`on_press(MailMsg::Select(index))`）；右栏 `Surface::raised` 权重 3
  阅读栏（主题、未读 Badge、发件人、时间、分隔线、正文；未选提示），工具栏「回复」`Button` 与「更多操作」
  `Menu`（`focus_content(true)`，roving 面板嵌套在 Popup 内容根 FocusScope；条目 标为未读 / 归档 / 分隔条 /
  删除（危险动作最后）；`Bottom/End`，Esc/外部点击关闭并归还触发器）。
- **状态/消息（可发送 Clone 状态，`ToastHostState` 放线程本地）：** `MailFolder::{Inbox,Sent,Archive}`、
  `mail_count`（10,000 / 12 / 24）、`mail_record(folder, index) -> MailRecord`（确定性生成，同文件夹主题唯一；
  未读键基址按 0 / 10,000 / 20,000 分配，10k 收件箱索引不会与已发送/归档碰撞）、
  `MailAction::{MarkUnread,Archive,Delete}`、`MailMsg::{Folder,Select,Reply,MenuOpen,MenuDismiss,MenuSelected,ToastRemoved}`、
  `MailState { folder, selected, unread: BTreeSet<u32>, list: VirtualListState<u32>, menu_open, log }`、
  `MailState::new()/default()/unread_count(folder)/selected_mail()`、`view(&MailState)`、`update(&mut MailState, MailMsg)`、
  `toast_host()`/`reset_toasts()`。`update` 纯状态机：切文件夹重置选中/活动键/滚动到顶部；选择邮件标记已读
  （越界忽略）；回复/菜单动作（标为未读重新入未读集合、归档成功 Toast、删除危险 Toast 可关闭）与关闭协议日志
  （`folder:*`/`select:*`/`reply`/`menu:open`/`menu:dismiss:*`/`menu:<action>:<index>`/`toast:removed:<id>:<reason>`）。
- **CPU 测试：** `src/samples/mail.rs` 的 `#[cfg(test)] mod tests`：`mail_state_machine_folders_selection_actions_and_views_validate`
  （10k 收件箱初始未读 10,000、未读键跨文件夹唯一、10,000 个主题互不重复、末项 `Select(9_999)` 标已读与
  `selected_key` 同步、越界 `Select(10_000)` 忽略、文件夹切换重置、归档选择/回复/菜单动作/关闭协议、未选中忽略、
  三文件夹视图静态校验、ToastRemoved 日志）。
- **真实窗口测试：** `tests/mail.rs` 单测 `mail_sample_three_columns_virtual_list_scroll_selection_keyboard_and_menu_overlay`
  （Light + UiScale::ONE + ReducedMotion::Reduced + ManualClock；单次会话）：初始三栏语义（侧栏三个 `ListItem`、
  `List` 容器 `Collection::container(10_000)`、`item_count() == 10_000`、首帧只实现可见窗口 ± overscan 且语义
  `ListItem` 恰为侧栏 3 个 + 实现窗口、阅读栏提示）、三栏几何（列表列在侧栏右、标题在侧栏内）；
  点击第 1 封 → 选中/已读（未读 9,999）/`selected_key`/阅读栏主题/`selected=true`；键盘 ↓ 移动活动项到第 2 行 → Enter 打开
  （选中 2、未读 9,998）；滚轮 300dp → `list.scroll_state().offset().y` 前进、仅实现可见窗口（实现区间长度 < 60）、
  选中行仍固定实现；键盘 End → 活动项 9,999、实现窗口贴底 `.end == 10_000` 且起点 > 9,000、末项 `ListItem` 语义集合 =
  `Collection::item(10_000, 9_999)` → Enter 打开末项（选中 9,999、未读 9,997、阅读栏主题）→ Home 回顶（活动项 0、
  偏移 0、实现窗口从 0 起）→ Enter 打开首项（未读 9,996）→ ↓↓ Enter 回到第 2 封；Tab 到「更多操作」Enter 开 Menu
  （`ViewGeometry::overlays` 出现宿主条目）→ ↓ 落「归档」Enter（`menu:archive:2`、Toast `toast-item:1`、焦点归还触发器）→
  Enter 再开 → Esc 关（`menu:dismiss:escape`）；点击侧栏「归档」切换（`Collection::container(24)`、选中清空、`folder:归档`）→
  点击归档第 0 封（选中 0、未读 23、阅读栏主题、Toast 仍在栈）。
- **限制：** 样例是薄演示（确定性生成邮件、不发真实网络/存储；归档/删除只记日志并弹 Toast，不实际从列表移除；
  10k 规模只用于收件箱，已发送 12 / 归档 24 保留小文件夹便于切换验证；真实窗口测试覆盖收件箱（点击/键盘/End/Home/
  滚轮/菜单）与归档切换，未单独覆盖 Sent 的真实窗口切换与四主题×缩放矩阵（workspace/editor 覆盖）；真实窗口测试
  受资源治理约束按单次串行运行，由 lead 收口复跑）。过程记录见
  [docs/notes/2026-12-27-sample-mail.md](../../docs/notes/2026-12-27-sample-mail.md)。
