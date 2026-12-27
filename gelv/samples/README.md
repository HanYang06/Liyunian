# gelv-samples

格律 M6 的五个薄集成样例（engineering-foundation.md §4.5）：

| 样例 | 模块 | 验证 |
| --- | --- | --- |
| 邮箱式多栏 + 虚拟列表 | `samples::mail` | 滚动、选中、键盘、浮层 |
| 工作区三栏与面板 | `samples::workspace` | SplitPane、Adaptive、主题 |
| 设置/表单页 | `samples::form` | 输入、校验、加载与提交（已交付：TextField/TextArea/Select/RadioGroup/Checkbox/Switch/Button + 错误/加载/Toast；真实窗口 `tests/form.rs`） |
| 删除确认模态流 | `samples::confirm` | 焦点陷阱、归还与危险操作 |
| 大文本与中文编辑 | `samples::editor` | IME、排版与缩放 |

样例只验证原语组合与公开 API 成立，不引入业务存储、网络或真实邮件协议。

## samples::form（设置/表单页，2026-12-27 交付）

- 状态/消息：`FormState`（名称/备注 `TextInputState`、`digest: Option<Digest>` + `digest_open`、`plan: Option<Plan>`、`notifications`/`sound`、`saving`、三处字段错误、`submitted`、`last_toast_end`）与 `Msg`（NameChanged/NotesChanged/DigestChanged/DigestOpenChanged/PlanChanged/NotificationsChanged/SoundChanged/Save/Saved/SaveFailed/Undo/Reset/ToastRemoved）；`update` 是纯状态机（异步完成由页面投递 `Saved`/`SaveFailed`）。
- 校验：显示名称去空白后必填且 ≤32 字符（`显示名称不能为空`/`显示名称最多 32 个字符`）；备注 ≤120 字符（`备注最多 120 个字符`）；摘要频率必选（`请选择摘要频率`）；首错由「保存」产生，之后字段变化即时重校验；错误非空即 invalid 并取代说明。
- 保存：校验失败时字段错误 + 危险 Toast；通过后记录保存前快照、进入加载（全部字段 disabled、保存按钮 loading、重复 Save 忽略）、名称去首尾空白；`Saved` → 计数并弹成功 Toast（动作「撤销」+ 关闭）；`SaveFailed` → 结束加载并弹危险 Toast；「撤销」恢复保存前快照（含未去空白名称、digest/plan/开关）；「恢复默认」清空值/错误/加载并保留保存次数。
- 实现：`src/samples/form.rs`；测试 `tests/form.rs`（CPU 状态机 + 真实窗口 `ViewSession` 1 项：键盘输入/校验/加载/Enter 提交/成功与失败 Toast/撤销动作/关闭按钮/重置）。
- 缺口：Select 展开列表的真实窗口交互依赖尚未合入的 m4-overlays-content（测试用 `Msg::DigestChanged` 模拟已选）；详情见 `docs/notes/2026-12-27-samples-form.md`。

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

