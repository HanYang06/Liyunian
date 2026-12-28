# 2026-12-27 · M4 验收记录与人工门禁清单（m4-fixtures-final，task-80）

> 过程与证据记录，2026-12-27。任务板 task-80（队列 Q3，m4-fixtures-final），owner `theme-base`。分支 `task/m4-fixtures-final`，worktree `D:/Project/Liyunian-worktrees/m4-fixtures-final`，从 integrate 切出并 rebase 到 `dbe00cf`（含 dev-infra 脚本、gallery、M6 样例 form/workspace/confirm/editor、docs guard 等）。写作用域：新增 `gelv/ui/tests/fixtures_runtime.rs`、追加 `gelv/ui/tests/fixtures_surface.rs` 用例、更新 `gelv/ui/README.md` 的 fixtures 条目与命令、本记录。未改 `gelv/ui/src`、根 Cargo、AGENTS/roadmap/todo 与其它 lane 文件。另：受 lead 委托在同队列内修 scripts/dev 退出码缺陷，独立分支 `fix/dev-exit-code` 已合入 integrate（merge `dbe00cf`，记录见 `docs/notes/2026-12-27/2026-12-27-dev-infra.md`）。

本记录整理 M4 的自动化证据索引与人工门禁清单，对照 [engineering-foundation.md](../../design/liyunian-gelv/engineering-foundation.md) `4（测试层次）与 `7（组件完成定义），并把已有人工门禁条款合并成一张清单（`5）。它不替代 lead 在 integrate 上统一运行的完整标准检查、独立验收与人工门禁；凡标「待统一验证」的自动项与「Pending」的人工项，在对应执行前都不算完成。M5 完成定义验收由 task-82（in_progress）逐组件核验，语义/无障碍收尾由 task-87（in_progress）推进，本记录只给快照与索引，不下 M5 验收结论。

## 1. 交付

- `gelv/ui/tests/fixtures_runtime.rs`（新增，真实窗口 ViewSession 单个会话）：M4 运行时验收样例——同一页面组合 Text（标题/标签/说明/错误）、IconGlyph（信息性 + 装饰性）、ImageView（信息性 + 装饰性 + 异步 on_load）、TextInput（字段语义关系/校验/SetValue）、ScrollArea（滚轮 + on_scroll）、Pressable（保存/出错/开对话框）、Popup（Menu 内容）、Modal（Dialog 内容）、Tooltip、ToastHost（成功/危险 Toast + 动作/关闭按钮）。单个测试函数按阶段断言语义快照、语义动作、真实输入、滚动偏移、浮层几何与语义确定性（覆盖内容见 `2）。
- `gelv/ui/tests/fixtures_surface.rs`（追加 2 个纯 CPU 用例，共 11 个）：`icon_glyph_and_image_view_public_shapes_and_diagnostics`（IconGlyph 装饰/信息性形状与缺名诊断；ImageView 信息性/装饰性形状与 alt 约束）、`full_acceptance_page_composes_public_primitives`（Text/IconGlyph/ImageView/TextInput 字段语义关系/ScrollArea/Pressable/Popup/Modal/Tooltip/ToastHost 同一棵树 validate 通过）。
- `gelv/ui/README.md`：fixtures 交付条目、命令速查与挂载边界说明补充 `fixtures_runtime` 与新增 CPU 用例。
- 本记录：`4 测试层次矩阵、`5 完成定义对照、`6 人工门禁清单、`7 证据索引与命令、`8 缺口。

## 2. fixtures_runtime.rs 覆盖（真实窗口，一个 ViewSession）

页面结构（根 VStack 子项路径）：`/0` 标题 Text；`/1` 图标/图像行（`/1/0` 信息性 IconGlyph「提示」、`/1/1` 装饰性 IconGlyph、`/1/2` 信息性 ImageView「示例图像」、`/1/3` 装饰性 ImageView、`/1/4` 说明 Text）；`/2` 字段 VStack（标签 `semantic_id("name-label")`、TextInput `semantic_id("name-input")`、说明 `name-hint`、错误 `name-error` 仅在 invalid 时存在）；`/3` 操作 HStack（保存/出错/打开对话框）；`/4` ScrollArea（8 行 × 24dp，视口 96×64dp）；`/5` Popup（触发者 Pressable「菜单」+ FocusScope Role::Menu「操作菜单」两个菜单项）；`/6` Tooltip（触发者「帮助」）；`/7` ToastHost；`/8` Modal（标题「删除文件？」、description「不可恢复」、内容确认/取消）。

| 阶段 | 操作 | 断言（公开可观察结果） |
| --- | --- | --- |
| 1 初始帧 | 捕获 | 几何路径含 `/`、`/0`、`/1`、`/2`、`/2/1`、`/4`、`/5`、`/5/c`、`/6`、`/6/c`、`/8`；文本输入/滚动视口/图像叶有正面积；Window 根名称「格律应用」；标题、信息性图标/图像各为 Role::Image（全树恰 2 个，装饰性不入树）、有 bounds；TextInput 节点 role=TextInput、value 空串、actions=[SetValue, Focus]、required+invalid、labelled_by/described_by/error_message 关系指向 label/hint/error；错误文本 live=Polite；Tooltip 文本是「帮助」触发者 description 且无独立节点；关闭的 Popup/Modal 内容不在树（无 Menu/Dialog 节点、无 Toast 公告/动作节点） |
| 2 图像加载 | 循环捕获直到 `on_load` 送达（最长 10s） | loaded=true、failed=false；加载后信息性图像语义仍在；图像叶几何不变 |
| 3 真实输入 | 按 `/2/1` 几何中心点击（真实指针）→ 键盘键入 `l`、`i` | 焦点映射到 `window/name-input`（states.focused、on_focus 消息送达）；`TextInputState.text()=="li"`；on_change 触发校验清除错误；语义 value="li"、invalid=false、无 error_message、错误文本节点出树 |
| 4 语义 SetValue | `ActionRequest::SetValue` 写「张三」再写空串 | 两次均 Handled；text 与语义 value 同步；清空后 on_change 触发错误：invalid=true、error_message 恢复、错误文本节点 live=Polite |
| 5 滚动 | 在 `/4` 几何中心滚轮 +24dp | 共享 ScrollState 偏移=24；on_scroll 消息送达并读回最终偏移；画面变化；视口几何不变 |
| 6 Popup/Menu | 语义 Invoke 菜单触发者 → 打开；Invoke 菜单项 → 选择 | 触发者激活消息打开菜单；Menu 节点 role=Menu、名称「操作菜单」、actions=[Focus, Dismiss]；菜单项「弹层甲」role=Button 且 bounds 原点=宿主浮层矩形「root/5」+12dp；非模态下背景 `window/save` 仍 accessible；Invoke 菜单项 Handled → update 记录 `menu:menu-a` 并关闭；关闭后 Menu/MenuItem 出树、触发者仍可达 |
| 7 Modal/Dialog | 语义 Invoke「打开对话框」；再 Invoke 确认；再次打开后对 Dialog 派发 Dismiss | Dialog 节点：名称「删除文件？」、description「不可恢复」、states.modal、actions=[Dismiss]、modal()==该 id、bounds=宿主浮层矩形「root/8」；初始焦点 `window/modal-ok`；背景 `window/save` accessible=false 且 Invoke 被 Rejected、不产生消息（saved 不变）；Invoke 确认 Handled → 记录 `modal-ok`、Dialog 出树、背景恢复可达；再次打开后 Dismiss Handled → 记录 `modal-dismiss:*`、Dialog 出树 |
| 8 Toast | Invoke 保存；Invoke Toast 动作按钮；Invoke 出错 | saved=1；成功 Toast「已保存」为 Text + live=Polite，「撤销」「关闭通知」为 Button 且有 bounds、动作含 Invoke/Focus；Invoke 动作按钮 Handled → 记录 `toast-action`；危险 Toast「保存失败」live=Assertive；无变化两次捕获的语义快照 JSON 逐字节一致 |

fixtures 不只验证「没崩」：语义快照来自运行时每帧构建的 `ViewCapture.semantics`，几何来自 `ViewGeometry`（含 `overlays()` 的 `root/5`、`root/8` 浮层矩形），动作走与真实 UIA/键盘/指针相同的运行时入口。M5 组件的 Menu/Dialog/Toast 视觉与键盘路径在 `gelv/components/tests/` 与 `gelv/samples/tests/confirm.rs` 等覆盖，本 fixture 覆盖它们依赖的 gelv_ui 原语运行时。

## 3. Worker 侧运行结果（本任务提交前）

命令走 `scripts/dev` 包装器（修复退出码后；见 `9）；真实窗口测试单次串行运行。

- `cargo fmt --all -- --check`：通过。
- `cargo check -p gelv-ui --all-targets --all-features --locked`：通过（真实退出码 0；fixtures_runtime 编译错误修正后复跑）。
- `cargo test -p gelv-ui --test fixtures_surface --locked`：11 passed（原 9 + 新增 2 个用例）。
- `cargo test -p gelv-ui --test fixtures_runtime --locked`：1 passed（真实窗口，21.88s，单次运行；在 rebase 到 `dbe00cf` 的工作树上）。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：在合并前实跑，报 `fixtures_runtime.rs` 两处 lint（`struct_excessive_bools`：State 布尔字段较多；`manual_assert_eq`：一处自比较断言），已在提交前修复（加 allow 列表项、删除该多余断言）；随后按 lead「构建锁让位 gate」通知未再启动新构建复跑，待 lead 通知后补跑或由 gate 统一验证。其余目标（含 `fixtures_surface.rs` 新用例）当时未报 clippy 错误。
- 未重跑 workspace 全量、真实窗口全集、uia_gate 与 perf -Check（按规则由 lead 在闸门统一验证）。

## 4. engineering-foundation `4 测试层次对照（integrate 快照 dbe00cf）

| 条款 | 要求 | 自动化证据（文件/命令） | 状态与缺口 |
| --- | --- | --- | --- |
| 4.1 单元与不变量 | token adapter/引用/类型/缓存/快照；Box/布局测量排布；排版断行/测量/基线；文本输入 grapheme/选区/历史/IME；颜色/抬升/动效 | `gelv/token/tests`、`gelv/theme/tests`、`gelv/ui/src` 模块内单测与 `tests/`：`box_core.rs`、`layout_api.rs`、`layout_accessible_name.rs`、`typography*.rs`、`text_*.rs`、`text_input*.rs`、`focus*.rs`、`color_blending.rs`、`elevation.rs`、`motion.rs`、`scroll.rs`/`scroll_list.rs`/`scroll_stress.rs`、`semantics.rs`、`semantics_snapshot.rs`、`image_source.rs`/`image_svg.rs`、`icons_geometry.rs`/`icons_source.rs`；`cargo test --workspace --locked` | 自动用例齐备；本轮 worker 未重跑全量，待 lead 统一验证 |
| 4.2 组件契约 | 每组件状态/事件恰一次/键鼠同结果/焦点/无障碍/长内容窄容器 200%/无裸样式 | `gelv/components/tests/`：`component_behavior.rs`、`component_behavior_batch2/3/4.rs`、`component_behavior_select_closed.rs`、`component_icon_behavior.rs`、`component_text_behavior.rs`、`image_behavior.rs`、`virtual_list_behavior.rs`、`component_api_samples.rs`、`component_tokens.rs`、`api_surface.rs`、`compile_fail.rs`；`gelv/gallery/tests/`（`matrix_*` 4×4、`sections_light_100.rs`、`keyboard_light_100.rs`、`contrast.rs`、`gallery_structure.rs`） | 组件行为用例齐备；逐组件对照 `7 的 M5 完成定义验收由 task-82 在途；组件级语义快照覆盖由 task-87 在途；Select 展开列表真实窗口行为待复核（批 4b 记录，overlays-content 已合入） |
| 4.3 截图与几何回归 | 全状态矩阵截图、几何快照、四主题四缩放 100–200%、浮层边缘/嵌套/模态定位、固定时间点动画 | `gelv/ui/tests/baselines/{screenshots,geometry,text,elevation,manifest.json}` + `screenshots.rs`（4 profile × 4 有效 UiScale）、`elevation.rs`、`icons_render.rs`、`image_paint*.rs`、`runtime_image*.rs`、`runtime_icon*.rs`（四入口）、`overlays_position.rs`、`overlays_host.rs`、`overlays_wiring_content_nested.rs`、`view_geometry_layout.rs`/`view_geometry_interaction.rs`、`fixtures_app.rs`/`fixtures_app_layout.rs`/`fixtures_runtime.rs`（几何断言）；`gelv/gallery/tests/baselines/{screenshots,geometry,semantics}` + `gelv/gallery/tests/matrix_*`（4×4 场景 + 11 分节）；`motion.rs` 固定时间点、`scroll_wiring.rs` 滚动条淡出、`overlays_wiring_reduced.rs` | 截图/几何基线覆盖 UI 原语、组件与陈列室场景；跨显示器 DPI 拖动与跨机复现是人工门禁（G-07/G-08） |
| 4.4 无障碍测试 | 每组件每状态语义树快照；键盘-only 脚本；对比度自动检查；减少动态效果；Windows UIA/Narrator 冒烟 | 语义：`tests/semantics.rs`、`semantics_snapshot.rs`、`uia_runtime.rs`、`uia_overlay.rs`、`uia_gate.rs`（#[ignore] 脚手架）、`src/semantics_runtime.rs`/`runtime_semantics.rs`/`adapter/a11y.rs` 单测、`fixtures_app.rs`、`fixtures_runtime.rs`（本任务）、`gelv/gallery/tests/baselines/semantics`；键盘：`runtime_interaction.rs`、`overlays_wiring*.rs`、`text_wiring_window*.rs`、`component_behavior*.rs`、`gelv/gallery/tests/keyboard_light_100.rs`、`gelv/samples/tests/editor.rs`/`confirm.rs`（键盘-only 流程）；对比度：`gelv/theme` 测试 + `gelv/gallery/tests/contrast.rs`；减少动态效果：`motion.rs`、`overlays_wiring_reduced.rs`、`scroll_wiring_reduced` | 自动语义快照与键盘/对比度用例存在；组件级逐状态语义快照由 task-87 在途；真实 UIA 端到端与 Narrator/中文 IME 为人工门禁（G-01/G-02/G-04，Pending） |
| 4.5 集成样例 | 至少五个薄样例（邮件多栏+虚拟列表、工作区三栏、设置/表单、删除确认、大文本中文编辑） | `gelv/samples/`：`samples::form`（task-79）、`samples::workspace`（task-81）、`samples::confirm`（task-83）、`samples::editor`（task-85）已合入 integrate；`samples::mail` 由 task-78 在途；各 `tests/<name>.rs` + `gelv/samples/README.md` | 4/5 样例已合入，mail 在途；M6 验收与收尾由后续队列项统一收口，`4.5` 尚不算整体完成 |

## 5. engineering-foundation `7 组件完成定义对照（M5 关卡，快照 dbe00cf）

`7 逐组件核验由 task-82（in_progress，owner theme-tools）与 task-87（in_progress，owner runtime-uia）负责；本节只列当前证据与已知缺口，不替代它们的核验结论。

| 条款 | 当前证据 | 状态 |
| --- | --- | --- |
| 1 设计文档有对应小节（职责/解剖/变体/状态/事件/键盘/约束） | 26 份设计文档（`docs/design/liyunian-gelv/`），含 `kernel-components.md`、`field-framework.md`、`listbox.md`、`toast.md`、`component-api.md`、`component-runtime.md` 等；`docs/notes/2026-12-27/2026-12-27-docs-sync.md` 记录与实现同步 | 文档齐备；逐组件核对以 task-82 为准 |
| 2 仅用公开 token/原语，无裸样式 | `gelv/ui/tests/compile_fail.rs`、`gelv/components/tests/compile_fail.rs`（裸颜色/padding/时长/导出守卫）、`api_surface.rs`、`component_tokens.rs`；源码扫描守卫 | 自动守卫齐备（待统一验证） |
| 3 全状态/尺寸/主题/缩放都在陈列室出现；截图与几何基线存在 | `gelv/gallery`（task-70 完成：11 分节、4×4 主题缩放场景、截图/几何/语义基线、`gallery_structure.rs`/`keyboard_light_100.rs`/`contrast.rs`、`docs/notes/2026-12-27/2026-12-27-gallery.md`）；`gelv/ui/tests/baselines` | 陈列室与基线已交付；逐组件「全状态」判定以 task-82 为准 |
| 4 键鼠/焦点/浮层/滚动行为按子系统测试通过；无键盘陷阱 | `gelv/components/tests/component_behavior*.rs`、`runtime_interaction.rs`、`overlays_wiring*.rs`、`scroll_wiring*.rs`、`text_wiring_window*.rs`、`gelv/gallery/tests/keyboard_light_100.rs`、`gelv/samples` 样例键盘流程；已知缺口：Select 展开列表真实窗口行为（批 4b 记录）、AutoGrow 内部滚动未接（editor 样例限制）、SplitPane Separator 无语义 Focus 动作（`docs/notes/2026-12-27/2026-12-27-a11y-gate.md` `7.4） | 部分；缺口在 task-86/task-87 在途 |
| 5 无障碍语义树测试与对比度检查通过；必要名称/值/状态/动作齐全 | `semantics*.rs`、`uia_runtime.rs`、`uia_overlay.rs`、`fixtures_app*.rs`、`fixtures_runtime.rs`（本任务）、`gelv/gallery/tests/baselines/semantics`、`gelv/theme` 对比度测试、`gelv/gallery/tests/contrast.rs`；缺口：组件级逐状态语义快照（task-87）、Progress/Slider 范围值、Image Error 描述、Toast 状态（a11y-gate `7.5–7.10） | 部分；task-87 在途；真实 UIA/Narrator 人工门禁 Pending |
| 6 事件测试覆盖正常/禁用/加载/错误/重复触发；无泄漏/重复回调/残留状态 | `component_behavior*.rs`、`component_behavior_select_closed.rs`、`component_api_samples.rs`、`gelv/samples/tests/*`；缺口见 a11y-gate `7 与各组件 README 的批限制 | 部分；逐组件判定以 task-82 为准 |
| 7 无绕过公开 API 的测试暗门；性能符合预算 | `api_surface.rs`/`compile_fail.rs`（公共 API 封口与裸样式拒绝）；`gelv/ui/perf/baseline.json`：`budget.status = "frozen"`、42 指标 + 13 硬约束（`docs/notes/2026-12-27/2026-12-27-perf-budget.md`）；`gelv/ui/scripts/perf-baseline.ps1 -Check` 回归；`gelv/ui/tests/public_api.rs` | 守卫与冻结预算已存在；`-Check` 由 lead 在闸门运行（G-11） |
| 8 文档索引与示例更新；评审可追踪 | `docs/design/liyunian-gelv/README.md` 索引、`gelv/ui/README.md`、`gelv/components/README.md`、`gelv/gallery/README.md`、`gelv/samples/README.md`、`docs/notes/` 过程记录；`docs/notes/2026-12-27/2026-12-27-docs-guard.md` 的 `scripts/check-docs.ps1` 交叉守卫 | 已更新；docs guard 由 lead 统一跑 |

结论：`7` 的最终逐组件结论不在本记录内；在 task-82 完成并通过 lead 统一验证前，M5 完成定义不算满足（`docs/todo.md` 的 M5 完成定义验收条目仍未勾选）。

## 6. 人工门禁清单（合并 a11y-gate `4/`5 与 base-selection `8；状态全部 Pending，除注明）

模板与详表见 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md` `4.1–4.3（Narrator/UIA：环境记录 + N-01..N-18 + 结论模板）与 `5.1–5.2（中文输入法：环境记录 + I-01..I-09）；条款来源见 `docs/notes/2026-12-26/2026-12-26-base-selection.md` `8 与 `docs/design/liyunian-gelv/theme-metrics.md` `7.5。每项完成后在该记录留下命令、结果、commit、环境与证据路径；在其完成前对应验收项保持未完成。

| ID | 门禁项 | 自动化现状与边界 | 步骤/证据入口 | 状态 |
| --- | --- | --- | --- | --- |
| G-01 | 真实 Windows UIA 读回（Invoke/Toggle/SetValue/Focus、树节点/名称/角色/IsEnabled/bounds） | 脚手架 `gelv/ui/tests/uia_gate.rs`（#[ignore]）+ `scripts/uia/uia_readback.ps1` 已编译/语法通过；真实 UIA 运行与端到端由 task-87 在途；AccessKit 只有客户端连接且渲染一帧后才有合成树（a11y-gate `2） | `cargo test -p gelv-ui --test uia_gate --features test-support --locked -j 4 -- --ignored --nocapture`；产物 `target/gelv-ui-gate/uia-report.json`、`uia-smoke-summary.txt` | Pending |
| G-02 | Narrator 人工读屏（静态文本/标题、Tab 顺序与焦点环、Invoke/Toggle、禁用、字段关系、Modal/Dialog、Menu、Tooltip、Toast 公告/按钮、SplitPane Separator、Select/Listbox、高对比/缩放/减少动态效果） | 自动语义快照与键盘脚本覆盖主要交互；真实读屏行为不可自动替代（GPUI 0.3.0 限制：合成节点不成为平台焦点；Dismiss 无 AccessKit 动作） | 按 a11y-gate `4.1–4.3 逐项填 N-01..N-18 与证据路径 | Pending |
| G-03 | 平台桥已知限制的人工核对（UIA 焦点差异、Dismiss 无 AccessKit 动作、读屏连接时序） | 记录于 a11y-gate `2/`7.11；不是缺陷修复项，但需人工确认体验可接受 | a11y-gate `2；人工记录 | Pending |
| G-04 | 微软拼音人工门禁（组字 preedit/候选窗/空选/取消/组字中按键/多行/失焦/只读禁用/浮层内容内输入/语义 SetValue+Focus） | 内核与接线自动覆盖：`text_input*.rs`、`text_wiring_window*.rs`、`gelv/ui/src/runtime.rs` 文本输入 CPU 测试、`gelv/samples/tests/editor.rs` 的多字符 IME Commit 路径；人工候选窗/时序不可自动替代 | 按 a11y-gate `5.1–5.2 填 I-01..I-09；样例 `gelv/samples/tests/editor.rs` 与 `src/samples/editor.rs` 可作操作对象 | Pending |
| G-05 | 真实 Win32 剪贴板与鼠标拖选 | 自动用 `MemoryClipboard` + 合成指针（`text_input_history.rs`、`text_wiring_window.rs`、`gelv/samples/tests/editor.rs` 的系统剪贴板路径）；真实剪贴板/拖选交互待人工 | base-selection `8；人工记录 | Pending |
| G-06 | 真实硬件输入延迟 | release `perf_baseline` 的 typing/typing_view/switch/overlay 等指标是事件→帧/更新耗时，不是硬件延迟；无硬件测量 | base-selection `8；人工记录（器具/环境/数字） | Pending |
| G-07 | 跨机器/GPU/驱动的截图与基线复现容差 | 基线为单机（Windows、D3D11、1280×800 逻辑视口）生成；`-Check` 与容差规则见 `docs/notes/2026-12-27/2026-12-27-perf-budget.md` 与 `gelv/ui/README.md` `7；跨机未验证 | base-selection `8；在另一台机器跑截图/几何基线并记录差异 | Pending |
| G-08 | 跨显示器 DPI 拖动与重建、真实窗口 200% | 4 profile × 4 有效 UiScale 基线与真实窗口 125% 等静态缩放已覆盖（`screenshots.rs`、`runtime_icon*.rs`、`gelv/gallery`）；跨显示器拖动未实测 | base-selection `8；theme-metrics `7.5 渲染依赖部分随 M4 | Pending |
| G-09 | 可变高度虚拟列表真实首测（GPUI 0.3.0 list/ListDelegate 首测） | VirtualList 组件壳与惰性运行时已合入（dcd9911、`virtual_list_behavior.rs`）；可变高度真实窗口首测/长列表压力由 task-86/task-87 或 lead 闸门复核 | base-selection `8；`gelv/components/tests/virtual_list_behavior.rs` | Pending |
| G-10 | GPUI 0.3.0 版本漂移评估 | 当前锁定 `=0.3.0`（`Cargo.toml`、`docs/notes/2026-12-26/2026-12-26-base-selection.md`）；升级前需重跑真实窗口/截图/UIA 门禁 | base-selection `8；人工评估记录 | Pending |
| G-11 | release 性能预算 `-Check` 回归（自动闸门项，非人工） | 预算已冻结（`gelv/ui/perf/baseline.json` `budget.status="frozen"`，42 指标 + 13 硬约束）；`docs/notes/2026-12-27/2026-12-27-perf-budget.md`；本轮 worker 未跑（release 与并发负载） | `pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 -SkipBuild -Check`（默认 3 遍取中位数；机器空闲时由 lead 统一跑） | 待 lead 统一验证 |

## 7. 自动化证据索引与命令

包装器（`scripts/dev`；退出码已修复，见 `9）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane theme-base -GelvTask task-80 <cargo args>
```

本任务新增/改动的 fixtures 命令（worktree 根）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane theme-base -GelvTask task-80 test -p gelv-ui --test fixtures_surface --locked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane theme-base -GelvTask task-80 test -p gelv-ui --test fixtures_runtime --locked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane theme-base -GelvTask task-80 test -p gelv-ui --test fixtures_app --locked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane theme-base -GelvTask task-80 test -p gelv-ui --test fixtures_app_layout --locked
```

运行时子系统的真实窗口证据（单二进制单会话，按资源治理一次只跑一个）：`uia_runtime`、`uia_overlay`、`runtime_interaction`、`overlays_wiring`、`overlays_wiring_content`、`overlays_wiring_content_text`、`overlays_wiring_content_nested`、`overlays_wiring_content_media`、`overlays_wiring_content_toast`、`overlays_wiring_content_toast_visual`、`overlays_wiring_reduced`、`text_wiring_window`、`text_wiring_window_binding`、`scroll_wiring`、`scroll_wiring_interaction`、`scroll_wiring_nested`、`scroll_wiring_pointer`、`runtime_image`、`runtime_image_frames`、`runtime_image_gate`、`runtime_image_scale`、`runtime_icon`/`runtime_icon_dark`/`runtime_icon_light_high`/`runtime_icon_dark_high`、`view_geometry_layout`、`view_geometry_interaction`、`view_session*`。

CPU 证据：`cargo test -p gelv-ui --lib --locked`（含 `semantics_runtime`/`runtime_semantics`/`adapter::a11y`/`runtime::tests` 等单测）、`--test semantics`/`semantics_snapshot`/`api_surface`/`public_api`/`fixtures_surface`、`cargo test -p gelv-components --locked`、`cargo test -p gelv-theme --locked`、`cargo test -p gelv-token --locked`、`cargo test -p gelv-gallery --locked`（矩阵/结构/对比度；按用例真实窗口成本由 lead 分批）。

闸门标准检查（lead 统一验证）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`；性能 `-Check` 与 `uia_gate --ignored` 见 G-11/G-01。

## 8. 缺口与交接

- 本任务覆盖的自动范围：gelv_ui 公开原语与合并后的运行时（Text/IconGlyph/ImageView/TextInput/ScrollArea/Pressable/Popup-Menu/Modal-Dialog/Tooltip/ToastHost）在真实窗口中的语义、动作、输入、滚动、浮层、Toast 与几何；fixtures_surface 的公开形状与静态错误表。未覆盖：Tooltip 悬停显示视觉（只验语义 description）、真实 UIA 读回与 Narrator、真实中文输入法候选窗/时序、真实 Win32 剪贴板/拖选、跨显示器 DPI 拖动、硬件延迟、跨机基线（均列 `6）。
- M5 组件级 Menu/Dialog/Toast 的视觉/键盘与逐状态语义快照不在本 fixture：行为在 `gelv/components/tests/` 与 `gelv/samples/tests/confirm.rs`；组件级语义快照覆盖由 task-87 在途。
- Select 展开列表：`docs/notes/2026-12-27/2026-12-27-components-select.md` 记录的真实窗口展开行为缺口在 overlays-content（已合入）后需复核；本任务未展开 Select（组件层，不属 gelv_ui fixtures）。
- 待 lead：在 integrate（含本任务 merge）上跑标准检查、真实窗口全集、`uia_gate --ignored`、`perf-baseline.ps1 -SkipBuild -Check`；按 `6 清单组织人工门禁；task-82/87/86 仍在途的条目以其回报为准。
- 相关过程记录：`docs/notes/2026-12-27/2026-12-27-fixtures.md`（task-56 初版 fixtures 与缺口）、`docs/notes/2026-12-27/2026-12-27-a11y-gate.md`、`docs/notes/2026-12-27/2026-12-27-uia-overlay.md`、`docs/notes/2026-12-27/2026-12-27-perf-budget.md`、`docs/notes/2026-12-27/2026-12-27-dev-infra.md`、`docs/notes/2026-12-27/2026-12-27-gallery.md`。

## 9. 附：dev-infra 退出码修复（同队列，独立分支 fix/dev-exit-code）

- 现象：用 Windows PowerShell 5.1 调用 `scripts/dev` 包装器（README 示例的 `powershell -NoProfile -File` 形式）时，失败命令也被报告 `exit=0`（`gelv-common.ps1` 的 `Start-Process -PassThru` 未等待时 `$proc.ExitCode` 为 `$null`，`[int]$null` 成 0）；本次 `cargo check` 报错但 wrapper 显示 `OK exit=0`。PowerShell 7 调用时不复现，故原自测未暴露。
- 修复（merge `dbe00cf`，commit `1e86e9f`）：生成的 `command.ps1` 在 `exit` 前把最终 `$LASTEXITCODE` 写入 `runs/<run_id>/exit_code.txt`，wrapper 优先读该 marker；无 marker 时 `WaitForExit()`/`Refresh()` 后读 `Process.ExitCode`，仍为 `$null` 按失败 `1` 并打印警告；超时仍 124、锁等待 75、`-Unlock` 4、参数 64 不变。同步更新 `scripts/dev/README.md` 与 `docs/notes/2026-12-27/2026-12-27-dev-infra.md`（实测：PS 7.7.1 与 5.1 下 `cmd /c exit 5` 返回 5、`exit 0` 返回 0、真实失败 cargo check 返回 101、成功 cargo check 返回 0、`-TimeoutSec` 超时 124、`-Failures` 识别失败）。
