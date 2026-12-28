# 2026-12-27 M6 工作区样例：三栏/面板切换/主题与缩放的 `samples::workspace`

相关：[engineering-foundation.md](../../design/liyunian-gelv/engineering-foundation.md) §4.5 集成样例、[roadmap](../../roadmap.md) M6、[gelv/samples README](../../../gelv/samples/README.md)、[component-api 契约](../2026-12-26/2026-12-26-component-api-contract.md)、[gelv/components README](../../../gelv/components/README.md)、[2026-12-27-element-runtime-contract.md](2026-12-27-element-runtime-contract.md)、[2026-12-27-perf-budget.md](2026-12-27-perf-budget.md)。

本文记录 `m6-sample-workspace`（task-81）的交付：在 `gelv/samples` 骨架中新增工作区三栏与面板样例（`samples::workspace`）及真实窗口测试，验证 `SplitPane`/`Adaptive` 三栏、面板切换、`Tabs`/`ListRow`/`Button`/`IconButton`/`ScrollArea`/`Surface`/`Badge`/`Divider` 组合、主题与 100–200% 缩放。

## 起点与范围

- 从 integrate 切出 `task/m6-sample-workspace` worktree。`gelv/samples` 骨架已有 `Cargo.toml`、`src/lib.rs`（`pub mod samples;`）、`src/samples/mod.rs`（仅注释占位）；`gelv_components` 已导出全部 M5 组件，`gelv_ui` 已含运行时（SplitPane 交互、ScrollArea、Tabs/ListRow 组件等）。
- 交付：`gelv/samples/src/samples/workspace.rs`（样例模块：状态/消息/更新/视图/三方案）、`src/samples/mod.rs` 注册 `pub mod workspace;`、`tests/workspace.rs`（Light@1.0 真实窗口 Expanded 交互 + 四主题×四缩放静态校验）、`tests/workspace_scale.rs`（Dark@2.0 真实窗口 Medium 两栏 + 200% 像素）、`tests/workspace_compact.rs`（Light@3.0 测试专用缩放 → Compact 单栏 Tabs）、`gelv/samples/README.md` 更新、本记录。

## 实现

- **状态与消息**：`WorkspaceState { panel, selected_mail, done, sidebar_split: SplitState, detail_split: SplitState, inbox_scroll: ScrollState, log: Vec<WorkspaceEvent> }`；`Default` 为 收件箱 / 第 0 封 / 未完成 / 导航 22% / 内容-详情 58% / 新滚动句柄 / 空日志。`WorkspaceMsg::{Panel(WorkspacePanel), SelectMail(usize), ToggleDone, Reply, Forward, Refresh, NewTodo, Resize, Reset}`；`update(state, message)` 只改父层状态与事件日志（越界邮件索引忽略；选中新邮件时完成标记复位；`Reset` 同时 `reset()` 两个 `SplitState`）。更新函数不依赖消息发送句柄（测试里再包一层 `MessageSender`）。
- **数据**：`MAILS: [MailItem; 10]`（标题/发件人/摘要/时间/正文段落，全部静态演示文本）；`REMINDERS: 4`、`TODOS: 3` 静态数组。没有业务存储/网络/协议字段。
- **自适应三方案**：`workspace_adaptive(state) -> Adaptive<WorkspaceMsg>`（`.compact/.medium/.expanded` + 宽高 `Fill(ONE)`）与 `view(state)`（`VStack` 填满视口的画布根 + 自适应节点）。
  - **Compact（<640dp）**：`Tabs::new(state.panel, [TabItem::new(panel, panel.label()).icon(panel.icon()).panel(panel_content(state, panel)); 3]).label("工作区面板").size(ControlSize::Sm).on_change(WorkspaceMsg::Panel)`；只挂载选中标签的面板；无导航栏、无详情栏。
  - **Medium（640–1024dp）**：`SplitPane(Horizontal, state.sidebar_split.clone())` 两栏：`first(sidebar)`、`second(panel_content)`，`min_first(SPACE_9)/min_second(SPACE_10)`、`divider_name("调整导航栏宽度")`、`on_resize(Msg::Resize)`、`on_reset(Msg::Reset)`、宽高 Fill。
  - **Expanded（≥1024dp）**：外层 `SplitPane`（导航 + 内层）+ 内层 `SplitPane`（`detail_split`，面板内容 + 详情栏，`divider_name("调整详情栏宽度")`、min SPACE_10/SPACE_10）。
- **组件组合**：导航栏 `Surface::flat().padding(SPACE_3)` + 标题/`Badge::accent("三栏")` + 3 个 `ListRow`（`leading(Icon)`、`description`、`selected`、`fixed_height(SPACE_10)`、`on_press(Panel)`）+ `Divider::horizontal().decorative(true)` + 说明 caption + `Button::quiet("重置分栏").size(Sm).on_press(Reset)`；面板头 `HStack`（`Text::title(panel.label())` + caption + `Spacer` + `Button::secondary("刷新")`）；收件箱 `ScrollArea`（共享 `ScrollState`）内 `VStack` + 10 个邮件 `ListRow`（leading 28dp 圆形头像色块 accent/info 交替、description `发件人：摘要`、meta 时间、`selected`、`fixed_height(SPACE_10)`、`on_press(SelectMail)`）；提醒静态 `ListRow`（无 on_press）；待办 `Surface::raised` 卡片（标题/`Badge::warning("3 项")`/3 个静态 `ListRow`/`Divider`/`Button::primary("新建待办").leading_icon(Plus)` + `IconButton::quiet(Search, "搜索待办")`）；详情 `Surface::raised` 卡片（圆形头像 48dp、发件人/时间、`Badge::success("已完成")`/`Badge::neutral("待处理")`、`Text::title(subject)`、`Divider`、正文段落、`Spacer`、`Button::primary("回复")`、`Button::secondary("转发")`、`IconButton::quiet(Check, 标记完成/取消完成)`、caption「详情」）。全部颜色/尺寸/间距/圆角来自 `tokens`，图标来自闭集 `IconName`（收件箱 Search / 提醒 Info / 待办 Check / 警告 Warning / 成功 Success / 加号 Plus）。

## 测试证据（实跑）

- `cargo test -p gelv-samples --test workspace`（真实窗口 `ViewSession`，Light + UiScale 1.0；系统缩放 125% → dp 1600×1000，Expanded；实测 29.8s 通过）：
  - 初始 Expanded：语义树 Window 根；导航 `ListItem` 收件箱 selected=true、提醒 selected=false、待办存在；`Separator`「调整导航栏宽度」与「调整详情栏宽度」；`Text`（`Text::title`）「收件箱」与「周报与下周计划」；三栏横向顺序 导航行 < 导航分隔条 ≤ 主标题 < 详情分隔条 ≤ 详情标题，详情 x > 700dp；邮件行 `ListItem` 与详情 `Text` 同名各一；`Button` 回复/转发/标记完成存在；回复按钮内取样像素 = Light `accent.default`（容差 3）；按钮高度 20–40 物理像素（Sm 控件）。
  - 点击导航「提醒」→ `panel == Reminders`、日志 `[Panel(Reminders)]`、画面变化；`Text`「提醒」「团队站会」「周报截止」、无邮件 `ListItem`、提醒导航 selected=true。点击「待办」→ `panel == Todos`、`Text`「今日待办」、静态行标题 `Text`「复核组件守卫」、`Button`「新建待办」「搜索待办」存在；点击「新建待办」→日志含 `NewTodo`；点击「搜索待办」→日志末项 `Refresh`。
  - 回「收件箱」→ 点击邮件行「发布检查清单」→ `selected_mail == 2`、日志末项 `SelectMail(2)`、画面变化、详情 `Text`「发布检查清单」、该行 selected=true；点击「回复」→日志含 `Reply`；点击「标记完成」→ `done == true`、日志末项 `ToggleDone`、`Text`「已完成」、按钮名变「取消完成」且「标记完成」消失。
  - 滚动收件箱（首封邮件行中心 scroll dy=200dp）→ `inbox_scroll.offset().y > 0`、画面变化。
  - 四主题（Light/Dark/HighLight/DarkHigh）× 有效缩放 [1.0,1.25,1.5,2.0]：`workspace::view`、`workspace_adaptive` 及三面板视图各自 `validate()` 全通过（纯 CPU）。
- `cargo test -p gelv-samples --test workspace_scale`（真实窗口，Dark + UiScale 2.0；800×500dp → Medium；实测 9.1s 通过）：`geometry.ui_scale() == 2.0`；导航 `ListItem` 收件箱 selected、导航在内容左侧、主标题 x 在 340–560 物理像素、导航分隔条 x 在 300–420（22%×800dp×2≈352px）；无详情分隔条、无回复/转发按钮；截图宽 1600 物理像素；点击「待办」导航（坐标 = 语义 bounds 物理像素 ÷ 2）→ `panel == Todos`、日志 `[Panel(Todos)]`、画面变化；`Button`「新建待办」高度 ≈56 物理像素（Sm 28dp×2）、表面取样像素 = Dark `accent.default`（容差 3）；点击「新建待办」→日志末项 `NewTodo`。
- `cargo test -p gelv-samples --test workspace_compact`（真实窗口，Light + UiScale 3.0 测试专用缩放；约 533×333dp → Compact；实测 8.1s 通过）：无导航 `ListItem`、无两条分隔条、无回复/转发按钮；`TabList`「工作区面板」存在，`Tab` 收件箱 selected=true、提醒 selected=false、待办存在；`Text`「收件箱」与邮件 `ListItem` 挂载、标签条在面板标题上方；点击「提醒」标签 → `panel == Reminders`、日志 `[Panel(Reminders)]`、画面变化、`Tab` 提醒 selected=true、收件箱 selected=false、`Text`「团队站会」「提醒」存在、邮件 `ListItem` 不挂载；点击「待办」标签 → `Text`「今日待办」、`Button`「新建待办」「搜索待办」存在（3.0 缩放下视口仅约 333dp 高，底部动作行溢出到视口外、语义存在但无 bounds，不在此测试点击）；点击面板头 `Button`「刷新」→ 日志末项 `Refresh`、仍选中待办标签。
- 基本检查：`cargo fmt --all -- --check`、`cargo check -j 4 -p gelv-samples --all-targets --locked` 通过；无根 Cargo/lock 改动。
## 决定

1. **三方案各自完整**：Compact 用 `Tabs` 切换面板而不是缩窄导航栏（窄屏单栏最自然、也覆盖 Tabs 组件组合）；Medium 保留导航两栏；Expanded 加详情三栏（`SplitPane` 嵌套）。`Adaptive` 只挂载选中方案由运行时保证，语义断言（未选方案节点/分隔条不存在）直接验证这一点。
2. **状态句柄由父层持有**：`SplitState`/`ScrollState` 放在 `WorkspaceState`（Clone 共享句柄），视图每次重建 clone 进组件；事件日志 `WorkspaceEvent` 作为纯展示读回（测试/演示用），不引入业务日志。
3. **测试如何覆盖 Compact/Medium**：系统窗口逻辑视口固定 1280×800，有效缩放 100–200% 对应可用宽 1600–800dp，只落 Expanded/Medium；Medium 由 `workspace_scale.rs` 以真实 800dp（Dark@2.0）覆盖；Compact（<640dp）需要 >2.5 的缩放，`UiScale::new` 只拒绝非正/非有限值，故 `workspace_compact.rs` 以测试专用 UiScale 3.0（约 533×333dp）在真实窗口覆盖单栏 Tabs（同时注意该测试视口较矮，待办卡片底部动作行溢出到视口外，故 Compact 只点击标签与面板头按钮）。最初试过把 `workspace_adaptive` 放进 `HStack` Fill 权重包装（1:1/2:1）以压窄可用宽，但 `Adaptive` 的 `Fill(ONE)` 宽度仍按视口解析（Spacer 800 + 自适应 1600 → 溢出且选中 Expanded），包装不可靠，故改为独立的测试缩放二进制。
4. **四主题覆盖口径**：真实窗口一个会话固定主题/缩放（GPUI 应用一进程一次，ViewSession 主题构造时固定），所以真实像素/布局用 Light@1.0 与 Dark@2.0；四主题 × 四缩放的视图/自适应/三面板静态 `validate` 在 `tests/workspace.rs` 同测试内纯 CPU 完成。若要四主题真实像素矩阵，需要 16 个真实窗口会话（开销大、且当前资源治理要求避免真实窗口批量测试），本任务不做；主题对比度/角色解析已有 `gelv/ui`/`gelv/theme` 的既有测试覆盖。
5. **不引入浮层/虚拟列表/表单**：工作区样例专注三栏/面板/主题缩放；浮层（删除确认）、虚拟列表（邮箱多栏）、大文本中文编辑分别由 confirm/mail/editor 样例覆盖（其它 lane）。

## 已知限制与后续

- Compact 真实窗口测试用测试专用 UiScale 3.0（约 533×333dp）而非产品缩放档；视口较矮使待办卡片底部动作行溢出（语义存在、无 bounds），Compact 只点击标签与「刷新」。若未来 `ViewSession` 支持可调窗口尺寸/断点注入，可换成产品范围内的真实窗口宽度/高度断言。
- 语义断言依赖组件当前角色约定：`ListRow` 有 `on_press` 为 `ListItem`（名称=标题、selected），静态行标题为 `Text`；`Tabs` 为 `TabList`/`Tab`；分隔条为 `Separator`（名称来自 `divider_name`）；`Button`/`IconButton` 为 `Button`；`Badge`/`Text::title` 角色按 `Text`/`Text`（`Text::title`）。若组件语义角色调整需同步更新样例测试。
- 样例的 `IconName` 只取闭集 14 个中的 Search/Info/Check/Warning/Success/Plus；没有「星标/日历/笔记」专用图标，面板图标为近似语义。
- 真实窗口测试有窗口弹出/耗时（两个测试二进制各启动一次 GPUI 应用）；在资源治理要求下按单次、顺序运行；lead 统一验证时若机器并发高可能受时序影响（与既有真实窗口测试同性质）。
- todo 第 128 行 `workspace（task-81）` 由 lead 更新为已完成；`docs/notes` 索引按需由 lead 维护。

## 改动文件

- 新增：`gelv/samples/src/samples/workspace.rs`、`gelv/samples/tests/workspace.rs`、`gelv/samples/tests/workspace_scale.rs`、`gelv/samples/tests/workspace_compact.rs`、`docs/notes/2026-12-27/2026-12-27-m6-sample-workspace.md`
- 修改：`gelv/samples/src/samples/mod.rs`（`pub mod workspace;`）、`gelv/samples/README.md`
- 不改：根 Cargo/lock、AGENTS/roadmap/todo、`gelv/components`/`gelv/ui`（样例只用现有公开 API；无公共语义改动）。

