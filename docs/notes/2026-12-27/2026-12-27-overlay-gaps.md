# 浮层内容剩余缺口收尾记录（m4-overlay-gaps，2026-12-27）

- 任务：浮层内容剩余缺口（整块）：内容内 ScrollArea 焦点作用域/Modal 陷阱 Tab、内容内焦点最小滚入、内容内 SplitPane、
  Popup 触发者 expanded/controls 语义注入、首帧定位挂载内容图像/滚动帧、嵌套浮层/Toast 与模态 trap 回归、真实窗口测试、
  文档同步；另附 verifier 稳定失败 `component_behavior_batch4` 触发者几何路径修复。
- 分支 / worktree：`task/m4-overlay-gaps`（`D:/Project/Liyunian-worktrees/m4-overlay-gaps`），从 `integrate` `dbe00cf` 切出
  （含 scripts/dev 退出码修复）。
- 写作用域：`gelv/ui/src/runtime.rs`、`runtime_scroll.rs`、`semantics_runtime.rs`、`adapter/view.rs`、
  `gelv/ui/tests/overlays_wiring_content_gaps.rs`（新增）、`gelv/components/tests/component_behavior_batch4.rs`、
  `gelv/ui/README.md` §22、`docs/design/liyunian-gelv/{overlays,component-runtime,layout-responsive,focus-keyboard,kernel-components}.md`、
  `docs/notes/2026-12-27/2026-12-27-docs-guard.md`、本记录。未改公开 API 签名/导出、`Cargo.lock`、根文件、`components/src` 组件源码、
  其它 lane 独立文件。

## 1. 交付

### 1.1 内容内 ScrollArea 焦点目标：浮层作用域与 Modal 陷阱 Tab

- `runtime_scroll.rs` 的 `ScrollMount` 增 `tree: Option<OverlayKey>`、`scope: Option<ScopeId>`、`parent_focus: Option<FocusId>`
  与链式构造（`with_tree`/`with_scope`/`with_parent_focus`）。`RuntimeHook` 的 ScrollArea lowering 在浮层内容内记录
  当前 laid 树、最近的非 roving 作用域（`scroll_target_scope`：roving 组只贡献一个 Tab 停靠点，滚动区域不作 roving 成员，
  向上找浮层根作用域 `overlay:<key>` 或外层非 roving 组）与最近可聚焦祖先（Pressable 栈）；基础树滚动挂载保持空（不改变
  既有基础树注册）。
- `RuntimeCore::sync_focus` 注册滚动焦点目标 `scroll:<handle>` 时按句柄对回挂载点：浮层内容内目标设置 `.scope(...)`/
  `.parent(...)`；它们因此出现在 `FocusModel::tab_stops` 的模态陷阱循环（注册顺序：内容 Pressable → 文本输入 → 滚动目标），
  在非模态浮层中随浮层作用域被 `in_non_modal_overlay` 排除并走既有 Tab 离开关闭并继续；Closing 作用域已 `close_scope` 后
  不在停靠点序列。

### 1.2 内容内焦点最小滚入（reveal_rect 路径）

- `reveal_focused_target` 增 `overlay_builds` 输入：内容目标取内容 laid 树的 `border_box`，按宿主表面矩形 + `space.4` 内边距
  换算为窗口坐标（宿主须 Opening/Open）；滚动链按挂载点 `tree` 只匹配同一 laid 树的滚动帧、按 `box_path` 前缀找祖先链、
  最内层在前，调用 `ScrollRuntime::reveal_rect` 最小必要滚入。仍只在 `last_focus_reveal` 焦点目标变化的帧触发一次。
- `reveal_focused_text_input` 同样支持浮层内容内 `TextInput` 的光标/选区滚入：内容局部 origin 按宿主矩形 + 内边距平移为
  窗口坐标，祖先链只匹配同一 laid 树的滚动帧（`mount.tree == place.tree`、`box_path + [0]` 前缀）。

### 1.3 内容内 SplitPane（受支持）

- 移除内容 lowering 对 `SplitNode` 的 `UiError`；`SplitCandidate` 增 `split_key`（带 `overlay:<key>/` 前缀）与 `tree`，
  `layout_node` 为内容内分隔条登记 `TargetKind::SplitDivider` 目标（`tree`/非 roving scope/可聚焦祖先/`seen_targets`）。
- `with_split` 泛化为 `with_split_in(tree, access, f)`（浮层内容从 `overlay_content` 定位）；`layout_overlay_contents` 在本内容
  树 laid 上处理分栏候选：`SplitNode::geometry` 求窗格/分隔条/命中矩形并 `anchor_layout`；命中矩形与内容内矩形/有效裁剪求交；
  宿主已定位时把几何（`first`/`second`/`divider`/`divider_hit`/`inline_origin`）平移为窗口坐标用于命中/拖拽/键盘，保留
  `local_divider_hit` 供内容场景焦点环绘制；分隔条溢出诊断与基础树同一可读 `SplitPane 溢出...（SplitPane 身份路径 …）`。
- `SplitRuntime` 增 `tree`/`local_divider_hit`，`SplitDrag` 增 `tree`；`press_split_divider`/`begin_split_drag`/`apply_split_drag`/
  `handle_split_key` 经 `with_split_in` 在所属树定位 `SplitNode`；`pointer_hit_at` 在内容 laid 树内先判内容分隔条
  `divider_hit`（窗口坐标，优先于窗格内容）再走 Pressable/文本输入命中；基础树分隔条循环与几何收集按 `tree.is_none()` 过滤，
  避免与内容候选混淆。
- 内容场景：`build_overlay_scene` 按分隔条目标状态层权重生成内容局部焦点环（半径 0 与基础树同一口径）；
  `OverlayContentBuild.splits` 并入 `FrameScene.splits`；内容几何读回追加 `<SplitPane 元素路径>#divider`（内容局部命中矩形）；
  内容分隔条语义记录 `rect: None`（按 overlay 前缀由语义树侧合成，不误配基础 laid 树）。内容内 SplitPane 的焦点目标与
  其余浮层内容目标同属 `overlay:<key>` 作用域并参与 Modal 陷阱 Tab 循环（场景中按 lowering 顺序在窗格内容之前登记）。

### 1.4 Popup 触发者 expanded / controls 语义注入

- 不新增公开 API：语义构建（`semantics_runtime.rs`）在 `emit_popup` 注入。触发者子树首个支持 `expanded` 的语义节点
  （`Button`/`ComboBox`/`Menu`/`ListBox`）经 `pending_expanded`（由 `PopupNode.open` 给出，与 Tooltip description 同一
  「触发者子树首个节点消费」机制，未消费不泄漏到内容/兄弟）写入 `states.expanded`；`Pressable` 与 `FocusScope` 均消费。
- `controls`：在触发者走完后记录首个语义节点为触发者节点、内容走完后查 `origins[内容根路径]`；仅当内容根自身的语义节点
  存在且角色不是 `Text`/`Heading` 时把其相对 id 追加到触发者 `attrs.controls`（不重复；内容被运行时 `hidden_origins` 隐藏或
  内容根只有静态文本时不注入，避免关系目标不存在/类型不符诊断）。`Menu` 的 `FocusScope(Role::Menu, semantic_id("menu"))` 与
  `Select` 的 `Role::ListBox(semantic_id("listbox"))` 因此自动得到 `controls` 关系；`Popover` 纯文本内容只注入 `expanded`。
  语义构建结果随 `Popup.open` 每帧重建，打开/关闭同步；`Dialog`/`Modal` 无触发者槽位，`opener` 取打开瞬间当前焦点目标，
  无需（也不）注入触发者关系。

### 1.5 宿主首帧定位即挂载内容图像/滚动帧（适配层 render 重排）

- `adapter/view.rs` 拆出 `ViewRoot::run_layout_passes`（「求值 → lowering → 布局 → 对账」多轮收敛循环）与覆盖层
  `sync_overlay_host_for_frame`（声明同步/tick/测量定位/complete_open/Toast 镜像/焦点对账，内部构造同口径 `RenderContext`）与
  `paint_overlay_elements_for_frame`（按最终场景组装绘制项、绘制并转交公告）。
- `ViewRoot::render` 顺序调整为：首轮布局 → 准备 catalog → **覆盖层宿主同步/打开** → 若本帧打开了浮层则在同一次 render 内
  补跑一轮 `run_layout_passes` → `sync_layout_images`（此时运行时 `image_items` 已含宿主已定位的内容图像窗口项）→ 基础层绘制
  → 覆盖层绘制（使用最终帧内容场景、`ImageStage` 与 Toast 模型）→ 语义刷新。新定位宿主的内容图像 Stage 项、内容滚动帧/
  滚动条、内容焦点状态与内容目标注册因此在打开首帧即就绪；图像像素仍按 `ImageStage` 异步解码在后续帧出现。

### 1.6 `component_behavior_batch4` 稳定失败：根因与修复

- 现象：`gelv-components --test component_behavior_batch4` 的 `batch4_overlays_and_feedback_behave_over_real_window` 初始捕获
  panic `缺少几何路径 /2/0`（该测试 helper `node_rect`）。
- 根因：测试期望滞后于元素身份规则。自 `m4-overlays-content` 起浮层触发者占用浮层节点同一 Box 槽位的 `LowerStep::Content`
  段，几何索引与运行时身份一致，Popup/Tooltip 触发者路径为 `/N/c`（`overlays_wiring.rs`/`overlays_wiring_reduced.rs` 已同步为
  `/2/c`、`/3/c`），`component_behavior_batch4` 未同步仍断言 `/2/0`（Tooltip 触发者）与 `/3/0`（Popover 触发者）。
  并非运行时几何导出缺子路径：触发者的内容是 `/N/c/c`，其几何在 `/N/c`；`/N/0` 是 Box 子项声明下标，不用于浮层触发者槽位。
- 修复：更新 `component_behavior_batch4.rs` 两处期望为 `/2/c`、`/3/c`（加注释说明 `/c` 槽位约定），未改运行时/组件实现。

### 1.7 文档

- 设计文档同步当前事实：`overlays.md` §9/§13.7（触发者注入、内容内 ScrollArea 作用域/陷阱/滚入、SplitPane 支持、首帧挂载、
  限制）；`component-runtime.md` §3.4/§6.2/§6.4/§6.5/§6.8；`layout-responsive.md` SplitPane 实现段；`focus-keyboard.md` 实现边界；
  `kernel-components.md` Menu/Popover/Dialog 触发者语义。
- `gelv/ui/README.md` §22 追加本任务段落；`docs/notes/2026-12-27/2026-12-27-docs-guard.md` §3.1/§3.2 更新缺口状态。

## 2. 检查与测试状态

- `cargo fmt --all -- --check`：通过（worktree 内实跑，`cargo fmt --all` 后复验 0 差异）。
- `scripts/dev/check-docs.ps1 -RepoRoot <worktree>`：通过（26 设计文档、106 token key、78/80 根导出、26 组件、270 链接）。
- `cargo check -p gelv-ui --lib --locked -j 4`：通过（4.08s，仅既有 dead_code warnings）。
- `cargo check -p gelv-ui --lib --tests --features test-support --locked -j 4`：通过（24.60s；lib 单测含新增
  `overlay_content_scroll_target_scope_trap_reveal_and_first_layout_mount`、`overlay_content_split_pane_keyboard_and_pointer_drag`、
  `semantics_runtime` 触发者注入测试，新真实窗口测试 `tests/overlays_wiring_content_gaps.rs` 均编译通过）。
- **未在 worker 侧运行**（lead 成本控制收尾模式 + 构建锁由 runtime-core gate 持有，按要求不排队）：
  `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`、
  `cargo test -p gelv-ui --lib --features test-support`（CPU 单测）、`cargo test -p gelv-ui --test overlays_wiring_content_gaps --features test-support`
  （真实窗口）、`cargo test -p gelv-components --test component_behavior_batch4 --locked`（真实窗口）、
  `overlays_wiring_content_{nested,toast}` 回归；这些由 lead/verifier 统一验证或后续 lane 补跑。
- 合并：直接 `git merge --no-ff task/m4-overlay-gaps` 到 `integrate`（未例行 rebase；merge commit 见 integrate 日志）。

## 3. 已知限制

- 浮层内容内 `VirtualList` 仍返回可读 `UiError`（未在本任务接入）；`ViewGeometry::nodes` 仍不报告内容内通用 Box/布局节点
  （内容几何在 `overlays()`，本任务新增内容内分隔条 `<路径>#divider`）。
- 内容内 `SplitPane` 分隔条语义节点 `Role::Separator` 仍无 `Focus` 动作（与基础树同一闭集限制）；其语义 bounds 按 SplitPane
  布局盒（内容 laid 树）合成，而非分隔条命中矩形（未改语义树侧几何合成规则）。
- 内容内滚动目标的 Tab 顺序固定为内容 Pressable → 文本输入 → 滚动目标（与基础树滚动目标注册约定一致），不是按元素声明
  位置交错；内容内滚动目标无可视焦点环（`scroll:<handle>` 非 Pressable，无状态层/焦点环，与基础树一致）。
- 浮层内容图像在首帧已挂载 Stage 项/解码请求，但像素在后台解码完成后才出现；`on_load`/`on_error` 仍至多一次。
- `Popup` 触发者 `controls` 依赖内容根自身产生非静态文本语义节点；内容根为纯静态文本或无标记容器时省略（关系目标类型
  规则要求）。`Select` 的 `controls` 自动化依据运行时通用注入，组件侧若另行显式设置同一关系会被去重（不重复）。
- 真实 UIA/Narrator 人工门禁与全量 workspace 测试仍由 lead 统一验证。
