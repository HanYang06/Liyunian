# 2026-12-27 测试扩展（task-49 / m4-testing-extension）过程记录

> 过程/决策记录，2026-12-27。Timeline `tree=tree-d6410adbbe657be9; tasks=m4-testing-extension`，任务板 `task-49`，owner `theme-base`。worktree `D:/Project/Liyunian-worktrees/m4-testing-extension`，分支 `task/m4-testing-extension`，从 main `399502a`（含 runtime 最小闭环与 layout `75f5fe2`）切出。写作用域：`gelv/ui/src/testing.rs`、`gelv/ui/src/adapter/test_support.rs`、新增 `gelv/ui/src/adapter/view_session.rs`（并在 `adapter/mod.rs` 登记）、`tests/view_session*.rs`、`gelv/ui/README.md`、本记录；不改 `runtime.rs`/`adapter/view.rs`（gpui-scout 并行改动）、不改既有基线与生产入口。

## 1. 交付

- `testing::ViewSession<S, M>`（仅 test-support）：真实窗口、固定 1280×800 逻辑视口、显式 `Theme`/`UiScale`/`ReducedMotion`/`Arc<ManualClock>`；`new`/`sender`/`state`/`event_log`/`run_script`/`advance_clock`/`capture`。一个测试二进制一个会话；多次脚本/捕获复用同一窗口与运行时。
- `ViewCapture { image, geometry, semantics }`、`ViewGeometry`/`ViewNodeGeometry`/`ViewNodeKind`/`ViewOverlayGeometry`、`ViewScriptReport`/`ViewStepReport`；`ViewCapture::write_failure_artifacts(dir, expected, log)` 写 `actual.png`/`diff.png`/`geometry.json`/`semantics.json`/`report.txt`。
- `InputStep` 扩展：`MoveTo`/`Hover`（真实 MouseMove，hover 为同路径可读别名）、`PointerDown`/`PointerUp`（真实左键事件）、`ImeSetComposition`/`ImeCommit`/`ImeCancel`（纯输入表示；当前显式 no-op，`handled=false`）；`InputScript` 增加对应 builder 方法。既有 `Key`/`Click`/`Scroll` 序列与 `input_script` 严格事件数语义不变。
- 测试：`tests/view_session.rs`（Box 根）与 `tests/view_session_text.rs`（Text 根），真实窗口。

## 2. 关键决定

1. **独立 UI 线程**：`application().run` 不重入，而测试线程需要多次调用 `run_script`/`advance_clock`/`capture`，因此 `ViewSessionRaw` 在线程 `gelv-view-session` 上持有真实窗口与 `RuntimeCore`，测试线程经 futures 无界通道发命令、经 std mpsc 收响应。UI 线程复用 `RuntimeCore`/`ViewRoot::new`/`MessageSender` 唤醒泵，不修改两者。
2. **测试专用 Send 约束（lead 已裁定接受）**：`ViewSession<S: Clone + Send + 'static, M: Clone + Send + 'static>`，`view`/`update` 闭包要求 `Send + 'static`；`state()` 返回会话内克隆快照。原因：状态/消息/闭包需跨测试线程与 UI 线程移动。生产 `ViewHost`/`MessageSender` 约束保持契约（`S: 'static`、`M: Clone + 'static`、不要求 Send）；非 Send 页面走 `ViewHost` 并自行在同线程驱动。此限制写入 `ViewSession` 文档、README `10/`17 与本记录。
3. **几何在 capture 时重算**：不修改 `runtime.rs`/`adapter/view.rs`。UI 线程从 `RuntimeCore::current()` 取当前根元素（`as_box`/`as_text`），以 `RenderContext::new(theme, ui_scale, system_scale, viewport_logical)` 重算：Box 根走 `render.layout` 并按先序路径 `/`、`/0`、`/0/0`… 收集 border/padding/content box、基线、clip/effective_clip、overflow；Text 根复用 `render_text_scene` 取 `TextLayout.size` 与首行基线（border/padding/content 同尺寸，clip 为 None，overflow 默认 0）。这与 `ViewRoot::render` 的布局/绘制输入同源，不另造布局。语义快照暂 `None`（待运行时语义层/`m4-uia` 接入），`overlays` 暂空。既有 Box `GeometryReport` 与 16 张基线未改。
4. **capture 先 settle**：捕获前等待消息队列清空且帧计数稳定，确保后台 `sender` 投递、脚本/时钟后的重建与绘制已被观察到；再 `window.render_to_image()` 截图并重算几何。`advance_clock` 推进 `ManualClock` 并在 `needs_frame()` 或 `next_deadline(now).is_some()` 时刷新/等待；当前最小运行时 `next_deadline` 恒 `None`，空闲时不产生帧（README 已说明；运行时接入过渡/计时器后同一路径生效）。
5. **失败产物**：`ViewCapture::write_failure_artifacts` 统一写同名文件，`semantics` 不可得时写 `null` 并在 `report.txt` 记 `semantics: unavailable`；`log` 由调用方传入（`ViewSession::event_log` 记录命令/步骤；`sender` 投递本身不经包装，调用方可把消息日志一并传入）。目录约定由调用方给（测试用 `target/gelv-ui-failures/<case>`）。
6. **view 合并**：`ViewRoot::new` 的 `view` 是一次性的初始校验 + 运行时 `RuntimeCore` 内重建；`ViewSessionRaw::new` 先 `view(&state)` 做 `validate()`/`check_mountable`，失败在开窗前返回可读 `UiError`（UI 线程退出，不泄漏窗口）。窗口仍在首帧/稳定后回 `Ready`，会话构造阻塞到此时。
7. **InputStep 兼容**：新增步骤全部走 `test_support::dispatch_step`（与 `run_input_script` 共用真实事件派发）；IME 步骤只刷新帧并返回 `handled=false`，不假装已消费。`input_script` 既有测试的 `Key/Click/Scroll` 行为与严格事件数断言不变。

## 3. 与 runtime / uia 的接点

- `runtime.rs`：沿用现有 `RuntimeCore::{state,current,needs_frame,next_deadline}` 与 `MessageSender::pending`；未改访问器。运行时接入布局/交互/滚动/文本输入/浮层/语义节点后，`RuntimeCore::current()` 可能不再是裸 Box/Text，`ViewGeometry` 需要在 `collect_view_geometry`/Text 分支旁扩展对应节点几何与身份 key；`semantics` 从 `None` 改为运行时语义快照（`Snapshot`）；`next_deadline` 接通后 `advance_clock` 的刷新分支自动生效。`check_mountable` 仍决定可会话挂载的根类别；初始/重建诊断错误会经 `ViewSessionRaw` 以 `UiError` 返回。
- `adapter/view.rs`：未修改；`ViewSession` 复用 `ViewRoot::new` 与 `ViewRoot::render` 的绘制/输入归一化路径；若后续需要从 `ViewRoot` 直接读回布局（避免 capture 重算），可在 `ViewRoot` 增加 crate 内只读几何访问器，本任务不依赖。
- `m4-uia`/`m4-testing-extension` 后续：`ViewOverlayGeometry` 在浮层节点接入后填；语义快照与按稳定 key 的列表项路径预留。

## 4. 自测（结果导向）

- `cargo fmt --all -- --check`。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` 通过。
- `cargo test -p gelv-ui --test view_session --locked`：1 passed（Box 根：主题/UiScale/时钟注入、初始/重复/消息后捕获、后台线程 sender、Box 路径几何 border/padding/content/基线/clip/effective_clip、脚本 10 步含 move/hover/down/up/IME、advance_clock、失败产物 5 文件）。
- `cargo test -p gelv-ui --test view_session_text --locked`：1 passed（Text 根：排版框宽度/高度/首行基线、消息改文案后截图差异与状态读回）。
- `cargo test -p gelv-ui --test api_surface --locked`、`cargo test -p gelv-ui --test input_script --locked` 通过（见提交前输出；input_script 若因环境鼠标偶发多事件按 lead 规则不阻塞，本任务未改其严格断言）。
- 未重跑全量 workspace（按 lead 新节奏由 lead 成批合并后统一跑）；未改任何基线、未设 `GELV_UPDATE_*`。

## 5. 遗留

- `ViewGeometry` 仅 Box/Text 根（+Box 子路径）；布局/交互/滚动/文本输入/浮层/语义节点接入后需扩展（接点见 `3）；`overlays` 空、`semantics` None。
- 最小运行时无到期过渡/计时器，`advance_clock` 无法验证"到期帧"，仅验证时钟前进、状态保持与条件刷新路径；接入 `next_deadline` 后补到期帧测试。
- `sender` 投递日志未在 `ViewSession` 内拦截（`MessageSender` 为契约类型）；失败产物调用方传入 `log`（可用 `event_log` + 自己的消息日志）。
- `ViewSession` 的 Send 约束为测试专用；非 Send 页面不在其覆盖范围（按 lead 裁定走 `ViewHost`）。
- IME 步骤为显式 no-op，待 `TextInput`/IME 归一化接线后接入真实组字提交/取消。
- 独立 UI 线程在 GPUI 下已由本机真实窗口测试验证（两项 ViewSession 测试通过）；跨机器/驱动仍按既有真实窗口依赖。
