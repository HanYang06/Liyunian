# 文档守卫与遗留缺口核对记录（docs-guard，2026-12-27）

任务：把 docs-sync 的一次性交叉核对固化为可重复运行的守卫；核对最新 `integrate` 上仍开放的实现缺口并对照在途/已完成队列；产出本记录。基线 `integrate` `a4c1edf`，分支 `task/m4-docs-guard`，worktree `D:/Project/Liyunian-worktrees/m4-docs-guard`。

## 1. 交付

- 新增 `scripts/dev/check-docs.ps1`（只读、不构建、不取构建锁；ASCII 输出、退出码 0/1），把 `engineering-foundation.md` §6 的交叉核对固化。
- `scripts/dev/README.md` 增补工具表行与 §8 用法/检查项/失败处理说明；`docs/design/liyunian-gelv/engineering-foundation.md` §6 改为引用该可重复守卫与本次记录。
- 修正设计文档一处未以反引号出现的公开导出名：`component-runtime.md` §5.1 时钟段落补出 `SystemClock`（默认）与 `Clock` 注入措辞；守卫修复后全部导出名均以反引号标识符出现。
- 本记录：守卫运行方式与结果、最新 integrate 代码核对、仍开放缺口与责任 lane/任务、已关闭项。

## 2. 守卫运行方式与结果

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1
# 指定其它 worktree / 仓库根：
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1 -RepoRoot D:/Project/Liyunian-worktrees/<name>
```

检查内容：

1. **必需 token key（106）**：从 `gelv/theme/src/role.rs` 的 `STANDARD_ROLES` 解析全部 key（脚本断言恰为 106），与 `gelv/ui/src/tokens.rs` 的 106 个句柄 key 集合双向相等，并要求每个 key 以完整字符串出现在 `docs/design/liyunian-gelv/*.md`。
2. **根导出名**：解析 `gelv/ui/src/lib.rs` 与 `gelv/components/src/lib.rs` 的根 `pub use`（含多行分组、`as` 别名），要求每个导出名出现在全部设计文档的“反引号标识符集合”中。脚本内 `$ExportAliases`（导出名 → 文档别名）与 `$ExportAllowMissing` 为显式逃生口，当前均为空；新增公开导出或改名时应先补文档（含反引号），再按需加别名。
3. **26 个内核组件**：`Text`、`Icon`、`Image`、`Surface`、`Divider`、`Button`、`IconButton`、`TextField`、`TextArea`、`Checkbox`、`RadioGroup`、`Switch`、`Select`、`Tabs`、`ListRow`、`ScrollArea`、`VirtualList`、`SplitPane`、`Tooltip`、`Menu`、`Popover`、`Dialog`、`Toast`、`Spinner`、`Progress`、`Badge`：每个都必须是 `gelv_ui`/`gelv_components` 根导出、在 `kernel-components.md` 有对应 `### <name>` 小节并以反引号出现在文档；出现额外 `### <name>` 组件标题也失败。
4. **链接**：全部设计文档（含 README）内的相对 Markdown 链接解析后必须存在；`README.md` 索引必须链接全部设计文档。

本次实跑输出：

```text
[check-docs] checked 26 design docs, 106 token keys, 78 gelv_ui exports, 80 gelv_components exports, 26 kernel components, 270 links
[check-docs] PASS
```

说明：脚本不运行 Cargo/测试，不修改任何文件；任何失败都会逐条打印 `[check-docs] FAIL: ...` 并以 1 退出。守卫只做名称/链接存在性核对，不替代语义快照、UIA 与人工门禁验收。

## 3. 最新 integrate 的缺口核对（`a4c1edf` 代码为准）

### 3.1 已关闭 / 已确认落地

- **ScrollArea 焦点最小滚入**：`runtime.rs` 的 `last_focus_reveal`/`reveal_focused_target`/`reveal_focused_text_input` 已接 `ScrollRuntime::reveal_rect`，仅在焦点目标变化时对由内到外的滚动链做最小必要滚入并触发一轮布局收敛；基础树 `Pressable`/roving/分隔条与文本输入光标滚入均已接（原 docs-sync 遗留第 2/3 类中的“焦点滚入”关闭）。
- **浮层内容子树**：`RuntimeHook` 以 `overlay:<key>` 前缀 lowering 内容，`TextInput`/`ImageView`/`IconGlyph`/`ScrollArea`/嵌套浮层在内容内可聚焦、解析、绘制、命中与入语义；内容 `ScrollArea` 滚动帧与 `on_scroll` 并入全局滚动运行时；`SplitPane` 内容内仍返回 `UiError`（保留为开放项，见下）。
- **浮层内容剩余缺口（m4-overlay-gaps，2026-12-27 已关闭）**：内容内 `ScrollArea` 的 `scroll:<handle>` 焦点目标带浮层/非 roving 组作用域与可聚焦祖先，进入 Modal 焦点陷阱 Tab 循环；内容内目标与 `TextInput` 光标/选区按所属内容 laid 树走 `reveal_rect` 最小滚入；`SplitPane` 在浮层内容内受支持（窗口坐标几何、键盘/拖拽/复位、内容几何读回 `<路径>#divider`、`on_resize`/`on_reset`）；`Popup` 触发者由运行时语义注入 `expanded`（按 `open`）与 `controls`（内容根非静态文本语义节点时）；浮层宿主首帧定位在同一 render 内补跑运行时布局并挂载内容图像/滚动帧/滚动条/焦点状态；`Menu`/`Popover`/`Select` 触发者语义与内容内分栏、内容内滚动/滚入由 CPU 与真实窗口测试覆盖（见 `docs/notes/2026-12-27/2026-12-27-overlay-gaps.md`）。内容内 `VirtualList` 仍返回可读 `UiError`。
- **浮层/Toast 视觉与语义**：Toast 按钮 hover/pressed 二值状态层与窗口级焦点环（`adapter/overlays.rs::toast_focus_ring`）、嵌套浮层锚点/父链层序/关闭连带、`OverlayOrigin` 语义映射、`Dialog`/Tooltip/Toast 公告节点、`ViewGeometry::overlays` 内容几何均已落地。
- **Image 错误占位 chrome**：`adapter/image.rs` 的 `error_chrome_geometry`/`error_chrome` 依据盒子阈值绘制 `error` 图标与空间允许时的「无法加载图片」短文案，盒子不变；`ImageView`/`Image` 的 alt/装饰语义记录与 `Role::Image` 节点已接。
- **Dialog / Focus**：`DialogSize` 为 `space.10` 的 3/4/5 倍、actions 为 Hug 左对齐 `HStack`、关闭按钮成为 `show_close_button(true)` 时的初始焦点、`FocusModel::open_scope` 允许初始目标位于嵌套非模态作用域（`94cba25`，按作用域祖先链判断）均已落地。
- **M5 原语与公开形状**：`Element` Clone、`Frame<M>`、`IconGlyph`、`ImageView<M>`、`VirtualList<K, M>`/`VirtualListState`/`VirtualItemHeight`、Select/Toast/RadioGroup 的公开 API 与诊断、`Text::max_lines(0)` 已由 task-86 改为静态校验诊断「Text 的 max_lines 必须 ≥ 1」（直接排版按 1 行夹取；typography.md/kernel-components.md 已同步）、运行时测量/绘制共享换行上界（`TextWrapRecorder` + f64 `app_scale`）均已存在并在设计文档中如实描述。
- **样例与工程**：`samples::form`/`editor`/`workspace`/`confirm` 已合入（`samples::mail` 在途）；`gelv-gallery` 陈列室、静默测试窗口、`scripts/dev` 构建锁/合并锁/日志/进程治理已落地（`79ea033`/`5714b8a`）；`gelv/ui/perf/baseline.json` 的 `budget.status = "frozen"`（42 指标 + 13 硬约束，`perf-baseline.ps1 -Check`）；`open_scope` 嵌套初始焦点修复已随 `m6-sample-confirm` 合入。
- **本次守卫**：106 token key、`gelv_ui` 78 个根导出、`gelv_components` 80 个根导出、26 个内核组件与 270 条链接全部通过；`SystemClock` 文档反引号已补。
- **Select/Listbox 收尾（select-polish，2026-12-27）**：初始活动项=选中且启用项否则首个启用项（`overlay_focus_hint` 优先虚拟列表活动项、打开前最小滚入）；关闭态 Up/Down 经 `FocusRole::ComboBox` + `KeyCommand::Expand` 打开并前进一步；`Role::ListBox` roving 作用域内悬停把启用项设为活动项并保留；typeahead 缓冲在浮层开关/非字符键/指针按下清空；选项列接 `VirtualList`（含浮层内容内支持、`auto_scope(false)`、`typeahead` 标签来源、`reveal_initial_active`、`height(Hug)`）验证 10,000 项只实现可见 ± overscan；`FocusScope::focus_ring` 容器焦点环；`controls("listbox")`（展开时）与 `Collection` 集合语义；`Select` 标签点击 `Pressable::focus_next` 聚焦触发控件；`VirtualListState` 每次构建重建的重置策略记录在 listbox.md §11；文档同步 kernel-components/listbox/field-framework/focus-keyboard/overlays/scrolling/component-runtime 与 components/README。见 [2026-12-27-select-polish.md](2026-12-27-select-polish.md)。

### 3.2 仍开放缺口与责任 lane/任务

按 docs-sync 记录的 9 类对照（“最新 integrate 仍未看到实现”的项保留在文档“当前边界”，不擅自改设计）：

| # | 缺口（docs-sync 分类） | 最新 integrate 证据 | 责任 lane / 任务 |
| --- | --- | --- | --- |
| 1 | **Select/Listbox**（**已关闭**，见 §3.1 select-polish） | `components/src/select.rs` 选项列为 `VirtualList`（10k 惰性实现）、初始活动项=选中且启用项否则首个启用项并滚入、关闭态 Up/Down `KeyCommand::Expand`、悬停活动项持久、typeahead 关闭/重开清空、列表容器 `FocusScope::focus_ring`、`controls("listbox")`（展开时）、集合 `Collection`（ListBox/Option）、标签点击 `focus_next`；真实窗口测试 `component_behavior_select`/`component_behavior_select_virtual` | **已关闭**：select-polish（[2026-12-27-select-polish.md](2026-12-27-select-polish.md)）；保留边界见 listbox.md §11（单消息提交、全禁用焦点槽无语义焦点、容器环像素级断言待统一验收） |
| 2 | **浮层内容**（**已关闭 2026-12-27，m4-overlay-gaps + m5-select-polish**）：`SplitPane` 内容内支持、内容 `ScrollArea` 焦点目标作用域/陷阱 Tab、内容内目标/文本输入最小滚入、首帧内容图像/滚动帧挂载、`Popup` 触发者 `expanded`/`controls` 语义注入、内容内 `VirtualList`（与基础树同一惰性实现/回收/滚入/集合语义，m5-select-polish 接入；含虚拟列表的浮层初始焦点优先取活动项行根） | 见本记录 §3.1 新增条目、`docs/notes/2026-12-27/2026-12-27-overlay-gaps.md` 与 `docs/notes/2026-12-27/2026-12-27-select-polish.md`；`SplitPane` lowering 不再报错；`runtime.rs`/`runtime_scroll.rs`/`adapter/view.rs`/`semantics_runtime.rs` 落地并以 CPU/真实窗口测试覆盖 | 已关闭；Select/Listbox 其它项见第 1 行 |
| 3 | **ScrollArea 语义 / UIA**（滚动语义/UIA 与滚动收尾已关闭，m4-scroll-polish2）：`Role::ScrollView` 节点 + 竖直范围/偏移经 `extras.range` 写入并映射 AccessKit `scroll_x/y`、滚动区域焦点目标映射到语义节点；滚动条四主题×四缩放像素矩阵、出窗指针捕获、`VirtualList` 锚点按 key 重定位已交付；VirtualList 仍仅纵向、无滚动条 builder、无列表级事件、重复 key 仅实现窗口诊断、禁用行跳过仅已实现行、`selected_key` 变化一次 O(n)、惰性 key 线程本地（v0 限制） | `semantics_runtime.rs` 滚动节点/虚拟列表分支、`adapter/a11y.rs` scroll 属性、`runtime.rs` 语义范围填充；`scroll.rs` 锚点修复；`tests/scroll_bar_<profile>_<scale>.rs` 16 入口与 `tests/scroll_pointer_capture.rs` | 真实 UIA 读回/Narrator 人工门禁由 lead/人工执行；水平滚动语义/UIA 暴露为已知边界（`range`/`scroll_y` 只建模竖直轴） |
| 4 | **Image**：error 态非 live「加载失败」描述已关闭（`m4-uia-semantics`：`ImageStage::failed_keys()` → `RuntimeCore::set_image_failures` → 语义节点 `description="无法加载图片"`，真实窗口 `component_semantics` 覆盖）；其余：`Image` 无空来源构造；错误 chrome 只在 `ViewHost` 路径（`UiRoot` 图像脚本无 chrome）；`ImageSource` 无 `Hash` | `semantics_runtime.rs::emit_image` 接失败描述；`components/src/image.rs` 只有 `new`/`decorative`；`image.rs` 无 `Hash` | 其余为记录在文档的组件/测试边界（随 M5 收口 task-82/91 核对）；真实 UIA/Narrator 人工门禁未做 |
| 5 | **Progress/Spinner**（**已关闭 2026-12-27，m4-uia-semantics + m5-motion-feedback**）：`RangeValue` 语义经 `FocusScope::range` 写入 Progress/Spinner（Progress 归一化 value/min/max；indeterminate 用 `RangeValue::indeterminate`；Spinner `range=indeterminate(0..1)` + `busy`）；动画由 `Activity` + `ProgressLoop` 驱动（Spinner 旋转弧/Progress 不定滑动段/ReducedMotion 静态/空闲不请求帧） | `components/src/{spinner,progress}.rs` 声明 `Activity` 与 `range`/`busy`；`motion.rs`/`runtime.rs`/`adapter/paint.rs` 驱动；`components/tests/component_semantics.rs`、`component_motion_feedback*.rs` 覆盖 | 已关闭；真实 UIA/Narrator 人工门禁未做 |
| 6 | **TextArea/TextInput**：`TextArea` 超最大行数内部滚动已关闭（`task/m5-motion-feedback`：按 owner 纵向 `ScrollState`，滚轮/光标跟随/reveal/偏移应用绘制与指针，外框高度不增长）；`Select` 标签点击聚焦触发控件已关闭（`m5-select-polish`）；语义模型无选区字段（UIA TextPattern 选区读回未做）；`InputStep` IME 步骤在统一派发中为 no-op；清除按钮点击把焦点移到按钮 | `runtime.rs` 内部滚动/`component_motion_feedback`；`adapter/test_support.rs` IME 分支仍 no-op；`component_behavior_select` 标签聚焦 | 选区/IME 语义与门禁 **runtime-uia task-87** + 人工门禁；清除按钮焦点随组件收尾 |
| 7 | **Toast**：按钮指针释放激活/命中区外释放与拖出取消、hover/pressed 状态层过渡（含键盘 Space 挂起）已关闭（`task/m5-motion-feedback`）；`ToastHost` 元素非 `Send` 限制 `ViewSession` 路径；`Toast::validate()` 需显式调用；按钮无 disabled/loading 入口（模型未提供） | `runtime.rs` `sync_toast_layers`/`handle_overlay_pointer_up`、`adapter/overlays.rs` 按 `weights` 着色、`components/tests/component_motion_feedback.rs`；`SemanticToastButton` 仍只含 id/action/name | Toast 语义状态 **runtime-uia task-87**；Host Send/静态校验为记录项 |
| 8 | **无障碍门禁**：`uia_gate`（`#[ignore]`）真实 UIA 端到端尚未在工人环境完成；Narrator/UIA 与中文输入法人工门禁全部 Pending；`SplitPane` 分隔条 `Role::Separator` 无 `Focus` 动作（快照焦点 None）；Toast 按钮语义状态固定；`RadioGroup` 选项位置/总数 `Collection` 已由 `m4-uia-semantics` 接线 | `tests/uia_gate.rs` 仍是 ignored 脚手架；无人工门禁记录；`semantics.rs` `Role::Separator` 动作表为空；`radio_group.rs` 已写 `Collection`（`component_semantics` 覆盖） | **runtime-uia task-87**（uia_gate 真实端到端、组件语义覆盖/Collection）；人工门禁由 lead/人工执行（清单见 `2026-12-27-a11y-gate.md`、`uia-overlay.md`） |
| 9 | **工程在途**：`samples::mail` 未落地；`gelv-gallery` 待补分节（ToastHost 非 Send、真实 UIA/读屏门禁、键盘覆盖边界）；`scripts/dev` 退出码修复（`fix/dev-exit-code` 分支，theme-base）；性能预算后续 VirtualList 并入 10k 场景重测；M5 完成定义验收与 M6 收尾未完成 | `gelv/samples/src/samples` 只有 confirm/editor/form/workspace；`scripts/dev` 退出码问题由 lead 通知修复中；`gelv/ui/perf/baseline.json` frozen 但 task-90 未做；`gallery/README.md` 待补 | **iced-scout task-78**（mail）、**task-91**（M6 验收收尾）；**theme-color task-90**（性能预算收尾，pending）；**theme-base**（`fix/dev-exit-code`，按 lead 通知）；**theme-tools task-82**（M5 验收）；**theme-base task-80**（fixtures 收口） |

### 3.3 其他在途任务（不直接对应缺口但影响文档事实）

- **runtime-core task-88**：最新 `integrate` 上完整四项验证 + trybuild/clippy 稳定失败修复。
- **gpui-scout task-86**：PointerStyle→系统光标、ReducedMotion 定时帧真实窗口用例、`Text::max_lines(0)` 既有缺口、ViewGeometry 覆盖 overlay/scroll/text/image 节点与运行时 polish；完成后 `Text::max_lines(0)` 若从「归一为 1」改为静态诊断，需同步 `typography.md`/`kernel-components.md`/`docs-sync` 记录。
- **runtime-uia task-87**：组件级语义快照覆盖、Collection/RangeValue/Image Error/Toast 状态、uia_gate 真实端到端；完成后需同步 `accessibility.md`、`image-assets.md`、`kernel-components.md`（Progress/Spinner/Toast/RadioGroup/Select）与本节缺口状态。
- **token-core task-77 / theme-font task-89**：滚动收尾（指针出窗捕获、滚动语义/UIA Collection、滚动条高对比与 100–200% 缩放像素验证、测试/文档）。
- **iced-scout task-78**：`samples::mail`（邮箱式多栏 + 10k VirtualList）；落地后更新 `engineering-foundation.md` §4.5 样例现状与 `docs-sync` 记录。
- **theme-tools task-82**：M5 完成定义验收（逐组件对照 §7 与设计文档）；发现的设计/实现偏差应回到文档与缺口清单。
- **iced-scout task-91**：M6 五样例统一验收、文档/导出同步、收口记录。

## 4. 后续维护约定

- 新增/改名公开导出或 token 角色时：先改设计文档（组件名/方法名用反引号，token 写完整 key），再运行 `scripts/dev/check-docs.ps1`；确需别名或暂缓登记时在脚本顶部 `$ExportAliases` / `$ExportAllowMissing` 以注释说明原因。
- 修复本记录的任一缺口后，在该任务里同步更新设计文档对应“当前边界”段落，并把本记录 §3.2 对应行标记为已关闭（或移入 §3.1），同时复核 `check-docs.ps1`。
- 设计文档的「当前边界」与实现缺口清单是结果文档的当前事实；本记录保留核对过程与责任分工。
