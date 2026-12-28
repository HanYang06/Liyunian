# 删除确认模态流样例记录（m6-sample-confirm）

- 日期：2026-12-27；任务板 task-83（m6-sample-confirm）；owner iced-scout。
- 分支 / worktree：`task/m6-sample-confirm`（`D:/Project/Liyunian-worktrees/m6-sample-confirm`），从 integrate `1fb36ca` 切出。
- 写作用域：`gelv/samples/src/samples/mod.rs`（登记 `pub mod confirm;`）、`gelv/samples/src/samples/confirm.rs`（新）、`gelv/samples/tests/confirm.rs`（新）、`gelv/samples/README.md`、本记录；另含运行时配套修复 `gelv/ui/src/focus.rs`（`open_scope` 初始焦点接受嵌套非模态作用域成员，见 §3）。未改 root manifest、AGENTS/roadmap/todo、components。

## 1. 交付

- **样例模块 `samples::confirm`**（薄页面，只用 `gelv_components`/`gelv_ui` 公开 API，不新增节点/GPUI 类型/存储/网络）：
  - `ConfirmState { popover_open, menu_open, dialog_open, deleted, log }` + `new()/default()/record_title()`；`ConfirmState: Clone + Send`，可直接作为 `ViewSession` 状态。
  - `ConfirmAction { Rename, CopyLink, Archive, Export, SaveAs }`、`ConfirmMsg`（Popover/Menu/Dialog 开关/关闭协议、菜单选择、打开/取消/确认删除、Toast 撤销、Toast 移除）。
  - `view(&ConfirmState) -> Element<ConfirmMsg>`：`Surface::flat` 页面 → 标题 → 记录卡片（`Surface::raised`，标题随 `deleted` 变「已删除：季度报告.pdf」/「季度报告.pdf」）→ 动作行 HStack：`详情`（Popover 触发器）→ `操作`（Menu 触发器）→ `删除…`（danger 触发器，破坏性动作最后）；悬浮层按组件映射挂到页面树：Popover（`focus_content(true)`、内容含「关闭详情」按钮）、Menu（`focus_content(true)` + roving 纵向；条目 重命名 / 复制链接 / 导出(disabled) / 归档 / 分隔条 / 另存为）、Dialog（`DialogSize::Md`、description 随 deleted 变、`show_close_button(false)`、`dismiss_on_escape(true)`、`dismiss_on_outside_press(false)`、actions `[取消, 删除(danger)]`）、ToastHost。
  - `update`：Popover 打开/关闭（`dismiss_on_outside_press(true)`，`on_dismiss` 记录 `popover:dismiss:{escape|outside-press}`）；Menu 打开/选择（选择后关闭菜单并弹 Toast：归档→"已归档「季度报告.pdf」"等）；`OpenDialog`/取消/`DialogDismiss`/`ConfirmDelete`/`UndoDelete`/`ToastRemoved`；确认删除 → `deleted=true`、`dialog_open=false`、`log "dialog:confirm"`、推危险语气 Toast「已删除「季度报告.pdf」」`.action("撤销", UndoDelete).dismissible(true)`（推前 `Toast::validate()`）；撤销 → `deleted=false`、`log "toast:undo"`、推成功 Toast「已恢复「季度报告.pdf」」；`ToastRemoved` 记录 `toast:removed:<id>:<reason>`。
  - Toast 宿主句柄：`ToastHostState<M>` 含 `Rc` 非 `Send`，而 `ViewSession` 状态要求 `Send`；与组件测试一致放线程本地：`confirm::toast_host()`（首次创建/克隆）与 `confirm::reset_toasts()`，`ConfirmState` 不直接持有宿主（`view` 用 `ToastHost::new(toast_host()).on_remove(...)`）。
- **真实窗口测试 `gelv/samples/tests/confirm.rs`**（1 个 `#[test]`，一次会话，`ReducedMotion::Reduced` + `ManualClock`）：键盘-only 全链路见 §2。
- **文档**：`gelv/samples/README.md` 增「删除确认模态流（samples::confirm）」段（API/焦点策略/键盘流/运行命令/焦点修复说明）。

## 2. 验收（本轮实际执行）

`cargo test -p gelv-samples --test confirm -j 4 -- --test-threads=1` → **1 passed**（单测约 33.7s；此前失败均为样例/测试自身问题已修正：菜单项重复 key、Dialog 未挂接到页面树、箭头键名用 `down`、Menu 初始焦点被嵌套作用域拒绝需 §3 修复）。测试脚本与断言顺序：

1. 初始无浮层；Tab 到「详情」Enter 打开 Popover（`focus_content(true)` 焦点进入内容「关闭详情」按钮；`ViewGeometry::overlays` 出现 `root/` 宿主条目）→ Esc：焦点在 Popover 作用域内 → `KeyDispatcher` DismissOverlay(Escape) → `on_dismiss(Escape)`（`popover:dismiss:escape`）→ 焦点归还「详情」触发器；Enter 再开 → 外部点击（右下角空白）→ `on_dismiss(OutsidePress)`（`popover:dismiss:outside-press`）→ Enter 再开（证明外部点击关闭后焦点仍归还触发器）→ Esc 关闭。
2. Tab 到「操作」Enter 打开 Menu（`menu:open`）；roving 初始焦点「重命名」，↓↓：重命名→复制链接→跳过禁用「导出」→归档；Enter 选择（`menu:select:archive`、菜单关闭、弹 Toast「已归档…」）；焦点归还「操作」触发器 → Tab 到「删除…」Enter 打开 Dialog（`dialog:open`）。
3. Dialog 初始焦点 = 「取消」（安全动作）：Enter 立即 `dialog:cancel`（未删除、关闭 Dialog）；按 Enter 重开（证明取消/关闭后焦点归还打开它的「删除…」触发器）。
4. 焦点陷阱：Tab → 「删除」，Tab 环绕回「取消」，Shift+Tab 反向回「删除」，Shift+Tab → 「取消」；遮罩点击（`dismiss_on_outside_press(false)`）Dialog 保持打开、日志不变。
5. Tab 到「删除」（动作行最后）Enter 确认：`dialog:confirm`、`deleted=true`、Dialog 关闭、标题变「已删除：季度报告.pdf」；焦点归还「删除…」触发器 → Tab 到 Toast「撤销」动作（Toast 按钮追加在窗口焦点顺序末尾）Enter → `toast:undo`、`deleted=false`、标题恢复。
6. Toast 栈（推进 20ms 捕获）：`toast-item:1`（归档 Toast）仍在；`toast-item:2`（删除 Toast）已按 ActionTriggered 移除（`toast:removed:2:*` 在日志）；`toast-item:3`（恢复 Toast）出现；最终 `ViewGeometry::overlays` 只剩 Toast 条目（Popover/Menu/Dialog 全关）。

## 3. 运行时配套修复（相邻缺口，一并合入）

- **问题：** Menu 组件把面板放在 Popup 内容根下的 `FocusScope`（`Role::Menu`、roving）里并 `focus_content(true)`；`FocusModel::open_scope` 原先只接受「`initial` 目标直接属于被打开的作用域（`t.scope == Some(scope_id)`）」，否则回退到该作用域直接成员/roving/陷阱成员。Menu 项目标属于**嵌套的非模态 FocusScope**，因此初始焦点被丢弃、Popup 打开后焦点留在触发器（真实窗口表现为：Enter 打开菜单后再按 Enter 又触发触发器 → `menu:open` 两次；箭头键无效）。
- **修复（`gelv/ui/src/focus.rs` `open_scope`）：** 初始焦点目标合法且其作用域是被打开作用域本身或其**后代**（`scope_descends_from` 祖先链）即接受为 `next`；其余回退顺序（roving 入口/直接成员/陷阱成员）不变。影响面：浮层内容里带嵌套非模态 FocusScope（Menu/Select/Tab 面板等）的 `move_focus(true)` 初始焦点；模态初始焦点（目标直接属 trap 作用域）与既有行为一致。
- **验证：** 样例真实窗口测试（Menu 键盘流 + 焦点归还）通过；`cargo test -p gelv-ui --lib focus`（纯焦点模型单测）与 `cargo test -p gelv-ui --lib`（341+）本轮在 Q1 合并前通过；本任务提交前复跑 `--lib focus`（见回报）。全量/真实窗口统一验证由 lead 收口。

## 4. 已知限制与遗留

1. 样例是薄演示：记录只有一项（静态文件名/元数据），删除/撤销只改页面标记与 Toast；重新打开页面不保留状态；不实现重命名/复制链接/另存为/导出的真实动作（仅日志 + Toast 反馈）。
2. 「导出」禁用项仅用于验证 roving 跳过禁用项与分隔条；未测 typeahead 首字符定位（Menu 已启用 `.typeahead(true)`，由组件/运行时测试另覆盖）。
3. Popover 内容按钮「关闭详情」走 `PopoverDismiss(CloseButton)` 的指针/键盘激活未在样例测试中单独断言（样例测试走 Esc / 外部点击两条关闭路径；内容焦点由 Esc 关闭路径间接证明）。
4. Toast 计时在 `ManualClock` + `ReducedMotion::Reduced` 下不自动过期；样例测试用时钟推进 20ms 观察栈，不覆盖超时自动移除（由 toast 接线既有测试覆盖）。
5. 对话框取消/确认按钮直接改页面 `dialog_open`（非 `on_open_change(false)` 关闭协议）；运行时按声明 `open=false` 关闭并归还焦点。Dialog 关闭按钮未启用（`show_close_button(false)`，保证初始焦点在「取消」）。

## 5. M6 验收期补齐（task-91 / m6-accept）

- 审计发现 confirm 只有真实窗口测试、缺独立的状态机 CPU 测试。为让 CPU 测试不构造 `MessageSender`（`MessageSender::new()` 是 `pub(crate)`），将 `confirm::update` 从 `(&mut ConfirmState, ConfirmMsg, &MessageSender<ConfirmMsg>)` 收敛为两参 `update(&mut ConfirmState, ConfirmMsg)`（函数体本就不使用 sender；与 form/workspace 样例一致）；`tests/confirm.rs` 的 `ViewSession::new` 回调改为闭包适配三参签名。
- 新增 `src/samples/confirm.rs` `#[cfg(test)] mod tests` 的 `confirm_state_machine_and_views_validate_cpu`：初始状态、Popover/Menu/Dialog 开关与关闭协议日志、取消/确认/撤销/ToastRemoved 日志、`view(&state).validate()` 各状态静态校验（不启动 GPUI）。`gelv/samples/README.md` 的签名同步更新；五样例统一验收见 `docs/notes/2026-12-27/2026-12-27-m6-accept.md`。
