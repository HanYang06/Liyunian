# 2026-12-27 M6 集成样例：设置/表单页（task-79 / m6-sample-form）过程记录

> 过程与决策记录，2026-12-27。任务队列 Q2（task-79 `m6-sample-form`），owner `theme-base`。worktree `D:/Project/Liyunian-worktrees/m6-sample-form`，分支 `task/m6-sample-form`，从 integrate 切出；任务期间 integrate 多次前进（`c09a114` m4-uia-overlay 上曾出现关闭 Popup 渲染卡住，rebase 到 `0ba0830` 含 m4-dev-infra 离屏静默窗口、m4-overlay-followup 浮层内容收尾二、m4-text-followup、m4-perf-budget 后真实窗口恢复正常），最终 rebase 到最新 integrate 后自测通过。写作用域：`gelv/samples/src/samples/mod.rs`（登记 `pub mod form`）、`gelv/samples/src/samples/form.rs`、`gelv/samples/tests/form.rs`、`gelv/samples/README.md`、本记录。未改 root Cargo/AGENTS/roadmap/todo、未改 gelv_ui/components（本任务只用既有公开 API）。

## 1. 交付

- `gelv/samples/src/samples/form.rs`（设置/表单页薄样例，engineering-foundation `4.5「输入、校验、加载与提交」）：
  - 值/消息：`Digest`（Immediately/Daily/Weekly）供 `Select`，`Plan`（All/Mentions/None）供 `RadioGroup`；`Msg`（NameChanged/NotesChanged/DigestChanged/DigestOpenChanged/PlanChanged/NotificationsChanged/SoundChanged/Save/Saved/SaveFailed/Undo/Reset/ToastRemoved）。
  - `FormState`（父层持有、Clone + Send；`TextInputState` 单行/多行句柄 + Select `digest`/`digest_open` + RadioGroup `plan` + Switch `notifications` + Checkbox `sound` + `saving` + `name_error`/`notes_error`/`digest_error` + `submitted` + `last_toast_end` + 私有保存前快照）；`Default` 给出默认设置。`FormState::default()` 之外外部可用公开字段；备份私有以防绕过 `Save`。
  - `update(state, Msg)` 纯状态机（不执行异步；真实应用在异步保存完成后经同一消息通道投递 `Saved`/`SaveFailed`，样例由页面/测试投递）：
    - 校验：`validate_name`（去首尾空白后必填且 ≤ `NAME_MAX_CHARS`=32 个字符，错误文本 `显示名称不能为空` / `显示名称最多 32 个字符`）；`validate_notes`（≤ `NOTES_MAX_CHARS`=120 个字符，`备注最多 120 个字符`）；`validate_digest`（未选 → `请选择摘要频率`）。错误常量公开：`NAME_REQUIRED`/`DIGEST_REQUIRED`，Toast 文本 `INVALID_TOAST`/`SAVED_TOAST`/`SAVE_FAILED_TOAST`。
    - 输入中：仅当字段已有错误时才即时重校验（首错由「保存」产生，避免过早报错）；修改字段清除对应错误的方式按字段：名称/备注重校验；`DigestChanged` 写回值并清错；`DigestOpenChanged` 写回 `digest_open`（页面/组件打开请求协议）。
    - `Save`：`saving` 时忽略重复提交；校验任一失败 → 写三处错误并 push `Toast::danger(INVALID_TOAST).dismissible(true)`、不进入加载、不计数；通过 → 记录保存前快照（未去空白的名称、备注、digest/plan/开关），`saving = true`，显示名称去首尾空白并写回（`TextInputState::set_text`；备份保留原值供撤销）。
    - `Saved`：仅当 `saving` → 结束加载、`submitted += 1`、push `Toast::success(SAVED_TOAST).action("撤销", Msg::Undo).dismissible(true)`（动作激活先发动作消息，再以 ActionTriggered 结束）。
    - `SaveFailed`：仅当 `saving` → 结束加载、不计数、push `Toast::danger(SAVE_FAILED_TOAST).dismissible(true)`。
    - `Undo`（成功 Toast 的「撤销」动作）：恢复保存前快照（含未去空白的名称、备注、digest、plan、两个开关），清错误/加载、关闭下拉、`backup = None`；不改变 `submitted`。
    - `Reset`（恢复默认）：名称/备注清空、digest=None、digest_open=false、plan=Some(All)、notifications=true、sound=false、saving=false、错误清空、backup=None；保留 `submitted` 与 `last_toast_end`。
    - `ToastRemoved(id, reason)`：写 `last_toast_end`（供测试/页面观察 on_remove 原因）。
  - `form_page(&FormState) -> Element<Msg>`：`Surface::raised`（宽/高 Fill、padding `space.6`）内 `VStack`（gap `space.4`）[标题 `Text::title` + 说明 `Text::body` Secondary → `TextField`「显示名称」（description/error/placeholder/required/disabled/on_change）→ `TextArea`「备注」（auto_grow(2,5)/description/error/placeholder/disabled/on_change）→ `Select`「摘要频率」（placeholder/description/error/required/disabled/open/on_change/on_open_change）→ `RadioGroup`「提醒方式」（description/required/Vertical/on_change）→ 通知偏好 `Surface::flat`（`Switch`「新邮件通知」+ `Checkbox`「播放提示音」）→ 操作行 `HStack`（Spacer + `Button::secondary` 恢复默认 + `Button::primary` 保存 loading/disabled）→ `ToastHost`（on_remove）]。保存中全部字段/按钮 disabled，保存按钮 loading。
  - `toast_state() -> ToastHostState<Msg>`：UI 线程 `thread_local` 持有 Toast 句柄。原因：`ToastHostState` 基于 `Rc` 非 `Send`，而 `ViewSession` 要求页面状态 `S: Send`；样例的 `FormState` 保持 `Send` 以便真实窗口测试直接持有状态；`toast_state` 只在 UI 线程的 view/update 中调用（文档注明真实应用也可由页面持有句柄，只要不经 ViewSession 跨线程驱动）。
- `gelv/samples/src/samples/mod.rs`：登记 `pub mod form;`。
- `gelv/samples/tests/form.rs`：
  - CPU 测试 `form_state_machine_and_view_validate`：校验函数边界（空/空白/最大长度/超长、digest 必选）；默认视图 `validate()`；校验失败不加载不计数；改字段即时重校验；`DigestChanged` 关闭下拉；备注超长失败→改短清除；保存去空白 + 加载 + 保存中重复 Save 忽略；`Saved` 计数；`Undo` 恢复保存前快照（未经去空白名称、digest/plan/开关）；`SaveFailed` 结束加载不计数；`Reset` 恢复默认并保留计数；带错误/重置后视图 `validate()`；`ToastRemoved` 记录。
  - 真实窗口测试 `form_page_real_window_input_validation_loading_submit_and_toast`（`ViewSession`，1 个会话）：初始渲染/语义树（标题/字段标签/无错误文本、无浮层）；点击空白激活窗口；`Msg::Save` 校验失败 → 字段错误 + 语义树错误文本 + 危险 Toast（id 1）4s 超时退场 → `on_remove(Timeout)`；Tab 到显示名称并真实键入 `liyunian`（TextField on_change → 名称错误文本清除）；`Msg::DigestChanged(Daily)` 模拟已选择（展开列表待浮层内容 hook）；再 Tab 7 次到「保存」+ Enter → 进入加载（语义树保存按钮 `busy`）、保存中再次 `Save` 被忽略；`Msg::Saved` → 结束加载/计数 1/成功 Toast id 2（文案进语义树 live 公告）→ 改变开关（NotificationsChanged(false)）后点击 Toast 动作「撤销」（左下 64×28 中心）→ 开关恢复保存前值、Toast 以 `ActionTriggered` 移除；第二次 `Save`/`Saved` → 成功 Toast id 3 → 点关闭按钮（右上 24×24）→ `Dismissed` 移除；`Save` → `SaveFailed` → 结束加载不计数 + 危险 Toast id 4；`Reset` → 值/错误/加载恢复默认、语义树可构建。
- `gelv/samples/README.md`：样例表 form 行标注已交付与验证内容；新增 form 节（状态/消息/校验/Toast/测试/缺口）。
- 本记录。

## 2. 决定

- 异步提交模拟：样例不引入定时器/线程/网络；`Save` 同步校验并进入加载，保存结果由页面/测试再投递 `Saved`/`SaveFailed`（与真实应用「update 启动异步，完成/失败以新消息回到同一通道」的契约一致）。
- 校验时机：首错由「保存」产生；之后对应字段变化才即时重校验，避免输入中过早报警；错误非空即 invalid 并取代说明（组件字段框架）。
- 显示名称规范化：保存成功前先记快照再把名称去首尾空白写回；「撤销」恢复未规范化原值，使撤销有可观察效果。
- 保存中防重复：`Save` 在 `saving` 时忽略；页面同时给全部字段/按钮 `disabled`、保存按钮 `loading`（Enter/点击都不会再激活）。
- 校验失败与 Toast：校验失败用危险 Toast「请检查表单中的错误」（dismissible），成功用「设置已保存」（动作「撤销」+ dismissible），失败用「保存失败，请重试」（dismissible）；Toast 移除回调用 `last_toast_end` 记录，不改业务状态。
- Select：父层持有 `digest` 与 `digest_open`；`DigestChanged` 写回值并关闭下拉（与 Select 组件「提交不同值只发 on_change、页面 update 同时置 open=false」的取舍一致）；`DigestOpenChanged` 只写回打开请求。展开后的 Listbox 实机行为依赖 m4-overlays-content（见缺口），样例测试通过消息模拟已选定。
- `FormState` 不持有 `ToastHostState`（非 Send）以保持 ViewSession 可驱动；UI 线程 thread_local 持有样例的 Toast 句柄（文档注明）。

## 3. 验证（本地基本检查/定向单测）

- `cargo fmt --all -- --check` 通过；`cargo clippy -j 4 -p gelv-samples --all-targets --all-features --locked -- -D warnings` 通过（见回报）。
- CPU 测试：`cargo test -j 4 -p gelv-samples --test form form_state_machine_and_view_validate --locked` 通过。
- 真实窗口测试：`cargo test -j 4 -p gelv-samples --test form form_page_real_window_input_validation_loading_submit_and_toast --locked` 通过（1 项，约 51s；在 rebase 后的 integrate 0ba0830 上运行，离屏静默窗口）。
- 未运行 workspace 全量；由 lead 统一验证。真实窗口测试按资源治理要求仅单次运行。

## 4. 运行观察（真实窗口自测发现，供 lead/运行时 lane 参考）

- **Tab 顺序：Pressable 目标先于 TextInput 目标注册**：运行时焦点目标注册顺序是「Pressable 全部注册完，再注册 TextInput 目标」（runtime.rs sync_focus 文本输入目标在 Pressable 之后注册，Tab 停靠点按 FocusModel 注册顺序）。表单页视觉/逻辑顺序是 [显示名称 TextField, 备注 TextArea, Select, RadioGroup, Switch, Checkbox, 恢复默认, 保存]，但真实窗口 Tab 顺序为 [Select 触发控件, RadioGroup, Switch, Checkbox, 恢复默认, 保存, 显示名称, 备注]。样例测试因此用「Tab 7 次到显示名称，再 Shift+Tab 回保存」完成键盘路径，并记录为运行时焦点顺序缺口（宜按元素树逻辑顺序：文本输入目标随 lowering 顺序与 Pressable 交错注册，或 Tab 停靠点按 access 路径排序）。修复后样例可改为自然 Tab 顺序；样例代码本身不依赖此顺序（仅测试用 7 次 Tab / Shift+Tab）。
- **关闭 Popup 卡住（已随 integrate 前进消失）**：在 c09a114（m4-uia-overlay）上，关闭的 Select（Popup 内容含 FocusScope/ScrollArea/Pressable）用 ViewSession 打开时首帧挂起（view 返回但 ViewSession::new 不返回）；rebase 到 0ba0830（含 m4-dev-infra 离屏静默窗口与 m4-overlay-followup）后同一表单页（含关闭 Select）正常渲染与捕获。未在最终代码中复现，记录现象供参考；如再出现请查 uia-overlay 的浮层语义/隐藏路径与布局首帧。
- **真实窗口测试耗时**：本样例真实窗口测试约 51s（离屏静默窗口；含 4 条 Toast 的进场/超时/退场、多次重建与语义构建）。

## 5. 缺口与接点

- **Select 展开列表**：m4-overlays-content（浮层内容交互挂载）未合入；真实窗口中 Select 只能渲染触发控件，展开/Listbox 键盘/指针/typeahead 不展开；样例测试用 `Msg::DigestChanged` 模拟选择。待合入后可加：点击/键盘打开 Select、方向键/typeahead/Enter 提交、Esc/外部关闭。
- **TextArea auto_grow / IME**：样例使用 `TextAreaHeight::auto_grow(2,5)` 与多行输入；真实窗口只键入单行显示名称；多行增长/中文 IME 由 m4-text-followup/gallery 覆盖，样例不重复。
- **无真实异步/持久化**：样例只验证组件组合与公开消息边界，不引入存储/网络；`Saved`/`SaveFailed` 由外部投递。
- **Toast 句柄 thread_local**：样例为保持 `FormState: Send` 采用 UI 线程 thread_local；真实应用可直接把 `ToastHostState` 放页面状态（非 ViewSession 驱动时）。
- **未做导航/多页/主题切换**：样例页固定浅色主题驱动（真实窗口测试 Light）；四主题/缩放/高对比由 gallery 与组件测试覆盖。
