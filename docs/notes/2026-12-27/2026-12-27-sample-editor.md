# m6-sample-editor：大文本与中文编辑样例（`samples::editor`）

> 过程与决策记录，2026-12-27。任务板 task-85，owner `theme-font`。分支 `task/m6-sample-editor`，基线 `integrate`（含 M4 文本输入收尾 `m4-text-followup` 与 M5 组件全部批次）。结果文档以 `gelv/samples/README.md` 的 `samples::editor` 段与 `src/samples/editor.rs` 模块注释为准；本记录保留决定、测试与缺口。

## 1. 交付范围

- `gelv/samples/src/samples/mod.rs`：登记 `pub mod editor;`。
- `gelv/samples/src/samples/editor.rs`：样例模块（公开 `EditorState`/`EditorMsg`/`EDITOR_*` 常量/`MAX_EDITOR_CHARS`/`validate_body`/`body_chars`/`body_lines`/`update`/`view` 与 3 项纯 CPU 单测）。视图组合：根纵向 `ScrollArea`（填满视口）→ `VStack`：`Text::heading`、说明、`TextField` 标题（required/placeholder/description/on_change）、`TextArea` 正文（required、description、placeholder、error、`auto_grow(6,14)`、on_change、on_submit）、按钮行（载入长文/清空/提交）、计数 `Text::caption`、`semantic_live(Polite)` 状态 `Text`、只读预览 `TextArea`（read_only、rows(12)、description）、禁用草稿 `TextArea`（disabled + 被抑制的 error + description、rows(3)）、底部 `TextField` 备注（description/placeholder/on_change）。
- `gelv/samples/tests/editor.rs`：真实窗口 `ViewSession` 1 项（约 59s），覆盖语义快照/TextAreaHeight 像素/标签聚焦/键入与中文/多字符 IME 提交/选区与系统剪贴板/撤销/Enter 与 Ctrl+Enter/只读/禁用/错误校验/超上限/载入长文/外层滚动/焦点滚入/确定性快照。
- `gelv/samples/tests/editor_zoom.rs`：150% 缩放真实窗口 1 项（约 28s），验证缩放换算、dp 布局不变、物理 bounds 放大、编辑/IME 提交/错误/滚动/焦点滚入在 150% 下成立与画面变化。
- `gelv/samples/README.md`：新增 `samples::editor` 段（场景、API、验证、限制）。

## 2. 关键决定

1. **样例是编辑器页而非单控件**：根 `ScrollArea` 使长文内容可滚动、焦点可滚入；页面内部字段全部用 `TextField`/`TextArea` 公开组件（不新增原语/节点）。正文 `auto_grow(6,14)` 展示行数范围与最大行裁剪，外层滚动承载页面级滚动。
2. **状态与消息**：父层 `EditorState` 持有 5 个 `TextInputState` 句柄（标题/正文/只读预览/禁用草稿/备注）+ 1 个 `ScrollState`；`update` 只改父层状态与共享句柄：`BodyChanged` 同步预览、`edits += 1`、错误已显示时实时复验；`LoadLong` 用 `set_text` 写长文并同步预览、`Clear` 用 `replace_text_with_history("")`（可撤销）、`Submit`/`BodySubmitted` 校验（空/仅空白必填；`char` 数 > `MAX_EDITOR_CHARS`=1200 超上限）并写 `body_error`/`submitted`/`status`。`NoteChanged` 只记日志。
3. **IME 自动化路径**：真实窗口 `InputScript::key("你好")` 的多字符 key 经 GPUI `dispatch_keystroke` 的字符回退进入 `EntityInputHandler::replace_text_in_range(None, "你好")` → 适配层多字符分支 `ime_replace_event` → `ImeEvent::Commit` → `RuntimeCore::handle_ime` → `apply_ime` 整体提交（一次事务、一次 `on_change`）；单字符中文（如「！」「新」「缩放」首字）经单字符分支走 `apply_key(InsertText)`（保留连续键入合并撤销组）。`apply_ime` 的 Start/Update/Cancel/Blur 由 `gelv/ui` CPU 单测与 `text_wiring_window` 覆盖；真实微软拼音组字/候选窗口/退格删拼音/Esc 取消/失焦人工门禁仍未做（见 `gelv/ui/README` §17 与 `docs/notes/2026-12-27/2026-12-27-text-wiring-view2.md`）。
4. **只读预览 12 行、底部备注单行**：预览 12 行（长文加载后其内容超过 12 行由内容盒裁剪，值仍完整读回）；底部备注短文本在长文加载后位于偏移 0 的视口下方，供 Tab 聚焦触发外层 `reveal_rect` 焦点滚入（预览长文的光标在自身裁剪之外，按设计不触发外层滚动，因此不作为滚入目标）。
5. **缩放测试用 150% `UiScale::new(1.5)`**：窗口逻辑视口恒为 1280×800；`ViewGeometry` 的 dp 视口 = 逻辑视口 × 系统缩放 / 有效缩放（实测系统 1.25 → dp 1066.67×666.67）；语义 `PixelBounds` 为物理像素 = dp × 有效缩放；脚本点击坐标为 dp（几何 dp 中心）。150% 下断言 dp 盒高（6 行叶 132dp/外框 142dp、12 行、14 行 308dp/318dp）不变、物理 bounds 放大 1.5 倍、编辑/IME/错误/滚动/焦点滚入成立。
6. **测试捕获次数控制**：`ViewSession::capture()` 会渲染截图，逐 Tab 捕获代价高；焦点顺序已知（Pressable 先：载入长文/清空/提交；文本输入按 lowering：标题/正文/只读预览/备注；最后滚动区域目标），用一次脚本派发 Tab×3（标题→正文→只读预览→备注）后单次捕获，减少约 3 倍用例时间。

## 3. 自测

- `cargo test -j 4 -p gelv-samples --lib`：3 passed（初始状态/校验/行数计数；CPU）。
- `cargo test -j 4 -p gelv-samples --test editor`：1 passed（约 59s，真实窗口，单次串行运行）。
- `cargo test -j 4 -p gelv-samples --test editor_zoom`：1 passed（约 28s，真实窗口 150%，单次串行运行）。
- `cargo fmt --all -- --check`、`cargo clippy -j 4 -p gelv-samples --all-targets --all-features --locked -- -D warnings` 通过（见收尾检查）。
- 未运行全量 workspace、trybuild、真实窗口全量（按资源治理与统一验证要求由 lead 复跑）；真实微软拼音人工门禁未做。

## 4. 缺口与交接

- **真实中文输入法人工门禁**：微软拼音组字 preedit 显示/候选框定位/候选选择/退格删拼音/Esc 取消/失焦提交/选区替换需在真实窗口人工按 `gelv/ui/README` §17 步骤执行；本样例的 `tests/editor.rs` 覆盖 IME 提交路径（`ImeEvent::Commit` → `apply_ime`）与单字符键入，不替代人工门禁。
- **AutoGrow 超最大行内部滚动未接**（继承 `m4-text-followup` 记录）：正文 14 行/预览 12 行之后内容由输入内容盒裁剪，样例用外层 `ScrollArea` 滚动页面而非在 TextArea 内滚动长文。
- **只读预览内容同步**：`update` 里用 `preview.set_text(body.text())` 程序化替换（清空其撤销历史、光标放末尾、不发 on_change）；只读预览的选区/撤销不保留跨次同步。
- **样例不是产品页**：不引入存储、网络、真实邮件/文档协议；计数/状态文案与布局为薄展示，供 M6 集成验证公开 API 与原语组合。
- **真实窗口测试耗时**：`tests/editor.rs` 约 59s（多字段/滚动/校验/捕获），由 lead 统一验证批量运行时注意资源治理（单进程串行、`-j 4`）。
