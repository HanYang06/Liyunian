# 邮箱式多栏 + 10k 虚拟列表示例记录（m6-sample-mail / task-78）

- 日期：2026-12-27；任务板 task-78（样例：邮箱式多栏布局 + 虚拟列表（mail））；初版 owner iced-scout，收尾 finisher-mail。
- 分支 / worktree：`task/m6-sample-mail`（`D:/Project/Liyunian-worktrees/m6-sample-mail`），从 integrate `033f6c9` 切出、rebase 到 `dbe00cf`；初版提交 `8328bf6`，收尾在分支上追加提交后以 `--no-ff` 合入 integrate。
- 写作用域：`gelv/samples/src/samples/mod.rs`（登记 `pub mod mail;`）、`gelv/samples/src/samples/mail.rs`（新）、`gelv/samples/tests/mail.rs`（新）、`gelv/samples/README.md`、本记录。未改 root manifest、AGENTS/roadmap/todo、components/ui。

## 1. 交付

- `samples::mail`（薄样例，只用 `gelv_components`/`gelv_ui` 公开 API）：
  - 三栏：文件夹导航（收件箱 10,000 / 已发送 12 / 归档 24，`ListRow` 选中/未读计数/`on_press`）、10k 虚拟邮件列表（`VirtualList<u32, MailMsg>` 固定行高 `space.10` 96dp、`overscan(4)`、稳定 key = 索引、`selected_key` 同步、行 `ListRow` 标题/发件人+摘要/时间/未读 Badge/选中/`on_press`）、阅读栏（主题/未读 Badge/发件人/时间/分隔线/正文/未选提示 + 工具栏「回复」Button 与「更多操作」Menu）。根 `Surface::flat` + HStack 权重 2/3 + `ToastHost`。
  - 状态/消息：`MailFolder`、`mail_count`（10,000 / 12 / 24）、`MailRecord`、`mail_record(folder,index)`（确定性生成；主题按全局 serial 编号，同文件夹唯一）、`MailAction { MarkUnread, Archive, Delete }`、`MailMsg`、`MailState { folder, selected, unread: BTreeSet<u32>, list: VirtualListState<u32>, menu_open, log }`、`new/default/unread_count/selected_mail`、`view`、`update(state, message)`（不接收 `MessageSender`；真实窗口会话在闭包中包一层）、`toast_host`/`reset_toasts`。
  - 未读键：`MailFolder::mail_key` = 文件夹基址 + 索引，基址 0 / 10,000 / 20,000。初版 60 封时基址 0/1000/2000 在 10k 收件箱下会让收件箱第 1,000 封与已发送第 0 封碰撞；收尾改为 10,000 间隔并由 CPU 测试断言跨文件夹唯一。
  - 状态机：切换文件夹重置选中/selected_key/滚动偏移到顶；选择邮件标已读（越界忽略不记日志）；回复仅选中时记日志并推 info Toast；菜单 标为未读（重新入未读集合）/归档（success Toast）/删除（danger Toast 可关闭）；关闭协议（`menu:dismiss:<reason>`）；ToastRemoved 日志。`ToastHostState` 非 Send（Rc）放线程本地，`MailState` 保持 Clone+Send 供 `ViewSession`。
  - 浮层：Menu `focus_content(true)`，其面板是 Popup 内容根下的 roving `FocusScope`——依赖已合入的 `FocusModel::open_scope` 嵌套非模态初始焦点修复；选择/关闭后焦点归还「更多操作」触发器。
- 测试：`src/samples/mail.rs` CPU 测试 `mail_state_machine_folders_selection_actions_and_views_validate`（10k 初始未读 10,000、未读键跨文件夹唯一、10,000 个主题唯一、末项 Select(9_999)/越界 Select(10_000)、文件夹切换、归档选择/回复/菜单/关闭协议、ToastRemoved、各状态视图静态校验）；`tests/mail.rs` 真实窗口测试 `mail_sample_three_columns_virtual_list_scroll_selection_keyboard_and_menu_overlay`（单测；10k 首帧惰性实现、Collection 10_000、点击选中、键盘 ↓/Enter、滚轮、End/Home 跨 10k 跳转与语义索引、Menu 浮层/Toast/焦点归还、归档切换）。
- 文档：`gelv/samples/README.md` 新增 `samples::mail` 段；`samples/mod.rs` 登记 `pub mod mail;`。

## 2. 验收（收尾实跑）

- `cargo fmt --all -- --check`：通过（收尾时在 worktree 本地运行，exit 0）。
- `cargo clippy -p gelv-samples --all-targets --all-features --locked -- -D warnings`（经 `scripts/dev/gelv-cargo.ps1`，本次运行 exit 101）：11 条诊断全部在 `gelv/samples/src/samples/workspace.rs`（该文件不是本 lane 写作用域；本分支基线与 integrate HEAD 的 blob 均为 `65c9f7d`，为既有问题），`mail.rs`/`tests/mail.rs` 无任何诊断。按收尾指令未修改 workspace 样例、未重复运行。
- CPU 单测 `cargo test -p gelv-samples --lib --locked mail` 与真实窗口 `cargo test -p gelv-samples --test mail --locked -- --test-threads=1`：未运行。原因：构建锁先后被 gate（runtime-core task-88，test-workspace）与其他 lane 持有；随后收到 lead 紧急停止指令（禁止启动新的构建/测试）。测试代码与断言已随提交保留，待 lead 解除暂停后由 lead/gate 统一验证。
- 收尾期未再启动后台任务；用 `Get-CimInstance Win32_Process` 核对无本 worktree 残留 cargo/测试进程。

## 3. 决策/限制

- 虚拟列表行高固定 `space.10` 与 `VirtualItemHeight::Estimated(space.10)` 一致，避免估计高度与实测不一致的首帧修正；行 = `ListRow::fixed_height(space.10)`，实现窗口稳定为可见 ± overscan（10k 首帧与 End 后仅十余项）。
- 选择用 `selected_key` + 行 `selected`；活动项由 roving 维护（`selected_key` 仅初始落点/固定项）；指针点击行会聚焦该行，随后方向键/Home/End 移动活动项，Enter/Space 激活行自身 `on_press`。
- 10k 规模用于收件箱（`Collection::container(10_000)`）；已发送 12 / 归档 24 保留小文件夹便于切换验证。未读键基址 0 / 10,000 / 20,000 保证跨文件夹不碰撞。
- 样例薄演示：归档/删除只记日志并弹 Toast，不从列表移除（不引入业务存储/状态迁移矩阵）；真实窗口测试覆盖收件箱（点击/键盘 ↓/Enter/End/Home/滚轮/菜单）与归档切换，未单独覆盖 Sent 的真实窗口切换与四主题×缩放矩阵；真实窗口测试按资源治理单次串行运行。
- 测试中 Tab 序列假设焦点在邮件列表活动行：点击第 1 封后指针聚焦该行（roving 组焦点），滚轮与 Home 不改焦点；Tab 两次预期依次到「回复」「更多操作」触发器（Toast 动作/关闭追加在窗口焦点顺序末尾；归档 Toast 无动作/不可关闭，不增加停靠点）。
- 收尾整理：`update` 去掉未使用的 `MessageSender` 参数（与 workspace/confirm 样例口径一致）、`view`/`update` 补 clippy 允许注释、rustfmt 统一；`tests/mail.rs` 通过闭包适配 `ViewSession` 回调。
