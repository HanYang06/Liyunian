# 2026-12-28 文档治理评审记录

## 范围与方法

本次评审是文档治理的独立只读核对（Timeline：`tree-b37c2c07398c9f0c`，任务 `docs-verify`；工作树 `D:/Project/Liyunian-worktrees/docs-verify`，分支 `task/docs-verify`，基线 `integrate` 的 `93d243a`）。评审期间不修改被评审文件；只在评审结束后新增本记录并在 `docs/notes/README.md` 登记。

评审对象：根 `README.md`；`docs/design/liyunian-gelv/` 全部 25 份设计文档与入口 README；`docs/guides/` 全部 7 篇教程与 `docs/guides/README.md`；`docs/README.md`、设计/教程/过程记录三个入口 README、`docs/roadmap.md`、`docs/todo.md` 的分工与链接；`gelv/{theme,ui,components,gallery,samples}/README.md`、`scripts/uia/README.md`、`assets/{fonts,icons}/README.md`、`gelv/ui/tests/baselines/**/README.md`、`scripts/dev/README.md`；`AGENTS.md` 的 Current state；文档守卫 `scripts/dev/check-docs.ps1`。

方法分四层：（1）通读必读文档与入口索引，对设计文档与教程逐份抽样细读关键章节（tokens/theme、box/layout、runtime、kernel-components、engineering-foundation 及 7 篇教程的开头、机制段、参数/默认值表与命令）；（2）自动扫描：禁用状态/过程语、反引号标识符与源码存在性、被引用的仓库路径存在性、文档间 `§` 章节引用、`GELV_*` 环境变量、`--test`/`-p` 目标与脚本路径、数字断言与源码常量/测试断言对照、`docs/guides` 与设计文档的 30 字符 n-gram 重叠率、提交号/标签与基线清单核对；（3）在仓库外的临时完整副本上对 `check-docs.ps1` 做 8 个变异探针，验证其检测能力、逻辑漏洞与覆盖范围（不触碰工作树）；（4）按要求不运行 cargo 全量测试与真实窗口测试，行为一致性依据源码、现有测试断言与记录。

## 结论摘要

文档体系整体达到可交付质量。根 README 是叙事总览而非教程、API 手册或 changelog，静态徽章对应可核对事实且没有 CI/许可证徽章；25 份设计文档已改为叙事/陈述体（无第二人称、无版本/状态/日期头、无 what-changed 段），并在多处补全了公开 API、默认值、错误文本、测试/守卫与实现结构，抽查的关键数字、常量与行为与源码及测试一致；7 篇教程从真实问题出发、先给心智模型再操作，解释原因并链接设计与源码，覆盖快速入门、API 导览、参数、参考、样例、进阶用法与排障，与设计文档的逐字重叠很低（30 字符片段覆盖率约 3%–13%，以共享事实与链接为主）；三个索引、文档地图与 README 家族链接完整；`check-docs.ps1` 确实检查设计文档/索引/链接/入口，当前文档不是靠漏洞通过的。

同时发现必须修正的文档事实错误与文档间自相矛盾，集中在“跨显示器 DPI 重算/整窗重建”和“减少动态效果默认读取系统设置”两条被写成现在时、而实现与 `docs/todo.md` 都确认尚未接入的能力上；另有 1 处教程参数说明错误、2 处过时引用、1 处不存在的测试名、1 处现状文件引用了尚不存在的记录、1 处守卫示例计数会因新增记录而过期，以及守卫的两项逻辑弱点（`space.1` 之类前缀 key 可被子串满足；引用式链接不检查）与覆盖范围缺口。详见下表。

## 已核对的关键事实（证据）

- 校验守卫：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1 -RepoRoot D:/Project/Liyunian-worktrees/docs-verify` 在评审时输出 `[check-docs] checked 26 design docs, 106 token keys, 79 gelv_ui exports, 80 gelv_components exports, 26 kernel components, 1524 local links in 138 link-checked docs, 7 guides, 99 notes` 与 `[check-docs] PASS`（退出码 0）。加入本记录并登记索引后重新运行的结果见文末。
- 规模与计数：`docs/design/liyunian-gelv/` 26 份（25 设计文档 + README）；`docs/guides/` 7 篇 + README；`docs/notes/` 评审前 99 篇 + README；26 个内核组件；106 个必需角色（`gelv/theme/src/role.rs` 的 `STANDARD_ROLES` 解析 106，颜色 42、space 11、size 7、radius 7、border 3、opacity 7、duration 5、easing 4、layer 4、breakpoint 2、font 3、type 7、elevation 4）；`gelv/ui` 79 个根导出与 20 个 `pub mod`；`gelv_components` 80 个根导出；14 个图标；7 族 13 个 TTF；`themes/base.css` 64 条声明；陈列室 11 个分节、16 个矩阵用例 + 11 个分节用例 = 27 个基线用例（`manifest.json` 与 27 张 PNG）；Box/抬升各 16 张、文本 5 张；字体资产 23 个计入合计的文件 + 本 README 与生成脚本（共 25 个文件）。
- 主题与 token：`gelv/theme/src/lib.rs` 的 prepare 顺序（读取合并 → 角色清单 → 改名残留 → 挂载/预热 → 语义 → 清单 → 对比度）与 `theme-metrics.md` 及 `gelv/theme/README.md` 一致；`gelv/theme` 测试断言 265 项对比度检查、13 项豁免（`tests/m2_acceptance_contrast.rs:268-269`）与 24 条语义规则（`tests/m2_acceptance_manifest.rs:528`）；`TokenStore::prepare(self)` 消耗式签名、`Token<T>` 的 `Clone/Copy/PartialEq/Eq`、`RawValue::summary()` 160 字符截断、CSS 方言拒绝 `calc`/`var()` 回退/重复声明与文档一致。
- 运行时与组件：`MAX_MESSAGES_PER_FRAME = 256`、`ANIMATION_FRAME_INTERVAL = 16ms`（`gelv/ui/src/runtime.rs:95,100`）；`StandardTransition::ALL` 15 项（`motion.rs:379`）；`TOOLTIP_SHOW_DELAY = 400ms`、Toast 默认 4s / 带动作 8s / 退场 90ms（`overlays.rs:1970,2483-2487`）；`VIRTUAL_LIST_DEFAULT_OVERSCAN = 4`、默认 `Estimated(space.10)`；`DialogSize` 3/4/5 格 `space.10`（`components/src/dialog.rs:40-44`）；`PublicFiles/STYLE_SURFACE_FILES/FORBIDDEN_*` 25/5/35/10 与 26/22/27/19 与设计文档一致；trybuild 文件数 30+11 与 7+6 一致。
- 工程与现状：`Cargo.toml` 的 `Liyunian` 入口包、edition 2024、`rust-version = 1.99`、工作区 lint、`rust-toolchain.toml` 1.101.0 组件、`deny.toml` 策略与 `engineering-foundation.md:183` 一致；`gelv/ui/perf/baseline.json` 为 `schema_version: 2`、`budget.status = frozen`、42 项指标、13 项硬约束、`measured_commit = 038f545`、snapshot 记录 `integrate = 7418aae`；`gate/m4-m5-m6` 指向 `cff2bbf`、`gate/p99-base` 指向 `ac30594`，`2026-12-28-gate-p99.md` 记录与 `AGENTS.md`/`roadmap.md` 的说法一致；`gelv-devtools/p99` 只有最小可执行入口，`src/main.rs` 仍是占位。
- 设计文档中的反引号标识符与源码对照：除明确作为 GPUI 类型/负面示例/配置键/示意名出现的少数项（`FocusedElement`、`ContentMask`、`VisualTestAppContext`、`PrimaryButton`、`DangerButton`、`lead_icon`、`gray600`、`Deref`、`property`、`deprecated`、`toolchain` 等）外，均能在源码/测试/脚本中找到；设计文档与教程引用的仓库文件路径均存在（`gelv/X.md` 形式是链接目标的一部分，不是缺失文件）；跨文档与文内的 `§` 章节号全部可解析。

## 问题清单

### 必须修复（当前时态不实或事实错误）

1. **跨显示器 DPI 重算与整窗重建被写成已接入。** `component-runtime.md:321`、`component-runtime.md:393` 与 `theme-metrics.md:86` 写“系统 DPI 变化用 `UiScale::recompute(...)` 重算并整窗重建约束与布局”；`docs/guides/examples.md:68` 写“系统 DPI 变化时适配层重新计算并整窗重建布局”，`examples.md:1150` 写“系统 DPI 在窗口移动或显示设置变化时由适配层重算并整窗重建布局”，`parameters.md:118` 写“适配层在窗口 DPI 变化后用 `UiScale::recompute(...)` 算出新值并整窗重建布局”，`troubleshooting.md:614` 写“窗口跨显示器 DPI 变化时适配层用 `recompute(...)` 重算并整窗重建布局约束”；`gelv/ui/README.md:38` 同段写“宿主拿到新值后整窗重建布局约束”（同一文件的 `:309` 又说明未接 `WM_DPICHANGED`，建议一并注明尚未接入）；`examples.md:1137` 的“真实页面要补上的部分”也把“系统 DPI 变化交给运行时重算”当作可依赖的运行时行为。**实际：** `UiScale::recompute` 只在 `gelv/ui/src/metrics.rs` 的单元测试中被调用，窗口/适配层没有调用点；`ViewRoot` 使用创建时捕获的 `self.ui_scale`（`adapter/view.rs:147-154,682-687`），没有监听 `WM_DPICHANGED`。`engineering-foundation.md:72` 与 `:104`、`theme-metrics.md:70`、`gelv/ui/README.md:309` 均说明该重算不在窗口路径中；`docs/todo.md:46` 已把它登记为“`UiScale::recompute` 与整窗重建未接到窗口事件（仅创建时求值）”。**建议：** 设计文档与三篇教程统一改为“`recompute` 是纯数值重算；当前窗口路径只在创建时读取系统 DPI，跨显示器 DPI 变化的重算与整窗重建尚未接入（待办已列）”，或按“设计条款 + 已知缺口”明确标注；不要把尚未接线写成现在时。**阻塞交付：是**（文档当前含错误陈述；属小改，可由 lead 或所属 lane 直接修正）。
2. **“减少动态效果默认读取系统设置”与实现相反，且文档互相矛盾。** `component-runtime.md:361`（`ViewHost::new` 的示例文档注释）写“减少动态效果取宿主对系统设置的读取”，`:395` 写“默认取宿主对系统‘减少动态效果’设置的读取”；`examples.md:68` 写“不调用时宿主读取系统设置”。**实际：** `ViewHost::run` 用 `self.reduced_motion.unwrap_or(ReducedMotion::Full)`（`runtime.rs:388`），默认 `Full`，没有读取系统设置；`motion.md:112` 与 `:160` 明确默认 `Full`、运行器与组件不查询系统设置；`api-tour.md:321` 与 `parameters.md:494` 写默认 `Full`（正确）；`gelv/ui/README.md:305,310` 与 `docs/todo.md:45` 说明读取尚未接入。**建议：** 修正 `component-runtime.md` 两处与 `examples.md:68`，统一为“默认 `Full`，显式 `with_reduced_motion` 覆盖；系统设置读取尚未接入”。**阻塞交付：是**（同第 1 条，属事实性错误与文档间自相矛盾）。
3. **`docs/guides/parameters.md:373` 对 `RadioGroup` 的 `required` 说明错误。** 该行写“`TextField`/`TextArea`/`Select` 同时把 `required` 写入语义状态；`RadioGroup` 的 `required` 只影响标签后的标记”。**实际：** `gelv/components/src/radio_group.rs:357-366` 在组的 `FocusScope`（`Role::RadioGroup`）上调用 `.required(props.required)`，组级语义状态包含 `required`；`radio-group.md:69` 与 `gelv/components/README.md:33` 也明确“组作用域带 `required`、`invalid`、`disabled` 状态”。**建议：** 改为“`TextField`/`TextArea`/`Select`/`RadioGroup` 都把 `required` 写入语义状态；`RadioGroup` 写入的是组节点”。**阻塞交付：是**（教程参数表给出错误行为）。

### 必须修复（过时引用、计数漂移与缺失记录）

4. **`docs/guides/reference.md:230` 的“浮层内容里出现不支持的 `VirtualList`”已过时。** 运行时已支持浮层内容内的 `VirtualList`：`runtime.rs:11426-11496` 的测试 `closed_overlay_content_is_not_lowered_until_open` 明确断言“打开的浮层内容 lowering 成功（内容内 VirtualList 已受支持）”，内容内虚拟列表以 `overlay:` 前缀接入虚拟列表内核并在 `runtime.rs:5642-5678` 回填高度；`component-runtime.md:279` 把 `VirtualList` 列进浮层内容支持的节点，`component-runtime.md:542` 与 `kernel-components.md:207` 也说明浮层内容内的虚拟列表走同一管线；`Select` 的展开列表本身就使用 `VirtualList`。**附带的源码旧注释：** `runtime.rs:5304` 仍写“lowering 已拒绝浮层内 VirtualList”（该处只是跳过基础树的重复回填，浮层内容另有回填循环），属于过时源码注释，不在本 lane 的修改范围，建议后续清理。**建议：** 删除 `reference.md:230` 这一条或换成实际存在的挂载期诊断。**阻塞交付：是**（读者按图索骥会找不存在的错误）。
5. **`docs/guides/reference.md:236` 引用了不存在的设计文档小节名。** 该行写 `component-runtime.md` 的“校验与诊断”“诊断、错误与验收”两节；实际小节是 `### 2.3 校验与诊断`（`component-runtime.md:70`）与 `### 6.8 诊断、错误与守卫`（`component-runtime.md:600`），没有“诊断、错误与验收”。**建议：** 改为“6.8 诊断、错误与守卫”。**阻塞交付：是**（小改）。
6. **`docs/design/liyunian-gelv/focus-keyboard.md:119` 引用了不存在的测试名。** 文中列的真实窗口测试有 `overlays_wiring_content*` 与 `overlays_wiring_content_toast_visual`；仓库中没有该名字的文件或用例。实际存在 `overlays_wiring_content.rs`、`overlays_wiring_content_toast.rs`（用例 `toast_buttons_are_keyboard_focus_targets_and_pause_timer`）、`overlays_wiring_content_nested.rs`、`overlays_wiring_content_media.rs`、`overlays_wiring_content_gaps.rs`。**建议：** 改为 `overlays_wiring_content_toast`。**阻塞交付：是**（小改）。
7. **`AGENTS.md:42` 引用的过程记录尚不存在，且路线图的 2026-12-28 记录只有闸门条目。** `AGENTS.md:42` 写“最终文档闸门与并入 `main` 记录在 `docs/notes/2026-12-28/2026-12-28-docs-governance.md`”，但当前 `integrate`（`93d243a`）的 `docs/notes/` 中没有该文件；`docs/notes/README.md` 的 `2026-12-28` 段当时只有 `2026-12-28-gate-p99.md`（本评审记录加入后多一条评审记录）。`docs/roadmap.md:20` 也只泛称“`docs/notes/` 的 2026-12-28 记录”。**建议：** lead 在最终文档闸门与并入 `main` 后补写 `docs/notes/2026-12-28/2026-12-28-docs-governance.md` 并在 notes 索引登记（或先改 `AGENTS.md` 的引用）；否则现状文件有悬空引用。**阻塞交付：是**（现状文件必须与文件集合一致；若该记录按计划在交付前落盘则届时消除）。
8. **`scripts/dev/README.md:234` 与 `:237` 的硬编码计数会随本评审记录加入而过期。** `:234` 写“`docs/notes/README.md` 必须相对链接全部 99 份过程记录”，`:237` 的示例输出写“1524 local links in 138 link-checked docs … 99 notes”。本记录加入并在 notes 索引登记后，notes 变为 100 篇、参与链接检查的文档变为 139 份、本地链接数增加；不改该 README 就会与实测输出不一致。**建议：** 更新这两处数字（或把“99 份”“138/1524/99”换成不写死数量的表述）。本 lane 按任务范围未修改该文件。**阻塞交付：是**（交付前需由 lead 更新，否则 README 与实际输出不符）。

### 已知缺口与设计条款（实现与设计仍有差异，但 todo 已登记；不计为文档写错，建议统一标注）

以下各项经源码与现有文档比对确认，均为“设计条款/说明被保留，实现尚未接入或受限”，`docs/todo.md` 已登记；除第 1、2 条另按必须修复处理外，其余不阻塞本次文档交付，但部分文档用现在时描述，读者与 `todo` 对照时需要知道是缺口：

- **DPI 重算与减少动态效果默认值**：即上面第 1、2 条对应的能力缺口（`todo.md:45,46`）。本次把它列为必须修复，是因为文档把它写成了当前行为并与 `engineering-foundation.md:72,104`、`theme-metrics.md:70`、`gelv/ui/README.md:305,309,310` 及源码互相矛盾；若 lead 选择保留设计条款，请至少改写成“设计条款 + 尚未接入（链接 todo）”。
- **文本输入焦点环**：`field-framework.md:65` 写“焦点环属于控件并完整可见”、`:71` 写字段框架“负责标签点击聚焦、焦点环与消息区的呈现”；`kernel-components.md:23` 把“输入字段”列入焦点环圆角与控件同源的控件。实际 `TextField`/`TextArea` 的文本输入只有光标/选区，不绘制控件焦点环，渲染层没有输入焦点环绘制；`focus-keyboard.md:123` 已明确写出该边界，`todo.md:47` 已登记。建议在 `field-framework.md` 与 `kernel-components.md` 同处补一句边界或加链接，避免读者只读字段框架时误解。
- **Toast 状态图标**：`toast.md:25` 写“状态图标由 tone 唯一决定……作为装饰性图标展示”，`docs/guides/parameters.md:404` 写“`ToastTone` 决定状态图标与播报等级”。实际 `gelv/ui/src/adapter/overlays.rs` 只绘制 Toast 表面、消息、动作与关闭按钮，没有 tone 状态图标；`gelv/components/README.md:62` 与 `todo.md:59` 已登记“Toast tone 状态图标未绘制”。建议设计条款与参数表注明当前未绘制，或把图标改为待实现项。
- **排版诊断调试打印**：`typography.md:194` 写诊断“随 `TextLayout.diagnostics` 与 `TextRunPlan.diagnostics` 返回……调试构建展示一次、发布构建静默由适配层负责”。实际 `typography.rs` 只收集并返回诊断，适配层没有打印（无 `eprintln!`/`TypographyDiagnostic` 消费输出）；`todo.md:73` 已登记“排版诊断只在布局结果中、不在调试构建打印”。建议改写成当前只在布局结果中返回。
- **已在文档正文明确声明边界的缺口（抽查核对一致）**：`focus-keyboard.md:123`（应用快捷键只到模型层、`ViewHost` 无公开注册入口、`set_window_default`/`clear_focus` 未用、Tab 分段注册在混合页面不等于逻辑阅读顺序、非模态 Tab 关闭浮层）；`accessibility.md:113`（滑块只在模型、文本输入语义无选区字段、Heading 级别可写但运行时不写、SplitPane 分隔条无 Focus 动作、ScrollView 只建模竖直范围、静态 ListRow 不建 ListItem、Tooltip 无独立节点等）；`scrolling.md:123`（固定项自动仅活动项，焦点/IME/浮层锚点需调用方 `pin_key`）；`scrolling.md:145`（惰性 key 模式 `scroll_to_key`、`invalidate_measured_heights` 不自动等）；`color-surfaces.md:192`（`color.selection.text` 受检但选区文字保持节点 tone）；`motion.md:160`（`LayoutResize` 无使用点、Tooltip 隐藏直接移除等）；`engineering-foundation.md:142-148`（冻结基线与当前 harness 口径差异、性能诊断边界）与 `:72/:104`（跨 DPI 未接）；`gelv/components/README.md` 的“限制与已知问题”、`gelv/ui/README.md` §10 与 `todo.md` 基本一致。
- **框架/诊断边界与 todo 的口径不一致**：`component-api.md:152`、`:174` 与 `kernel-components.md:17` 把“`Tabs` 没有空 key 诊断”“`Frame` 只从 `gelv_ui` 使用”“`VirtualList` 无单独 trybuild pass”写成当前设计边界；`todo.md:63`（及 `:64`）又把 `Tabs` 空 key 诊断与 `Frame<M>` 未从 `gelv_components` 根重导出列为待修缺口。两边不是事实错误，但对“这是设计边界还是待修缺口”口径不一致，建议统一（在 todo 注明为刻意边界，或把设计文档改标为已知缺口）。

### 可选改进（体裁、措辞与一致性）

- **过程语残留（轻微）**：`component-api.md:196` 末尾“在里程碑 gate 统一决定”是过程语，建议改为“在公开名字兼容性规则下统一决定”；`icon-set.md:106`“这些若将来需要”可改为“v0 之外的扩展属于图标集规格的扩充”；`foundation-scope.md:48`“属于里程碑的人工门禁”与 `ui-foundation.md:175` 等提到过程记录属交叉引用，可接受。
- **“交接”标题**：`overlays.md:198`、`scrolling.md:181`、`text-input.md:287`、`typography.md:254` 用 `## N. 交接` 承载相关文档链接，其余同类文档用“相关文档/相关契约”；建议标题统一为“相关文档”（`overlays.md` 的第 12 节位于测试与公开原语 API 之间，也可移到末尾）。
- **component-runtime.md 开头空行**：文件第 1 行为空行再出现标题（其它文档无此格式），可顺手删去。
- **教程命名对齐**：`docs/roadmap.md:20` 与 `docs/todo.md:11` 用“基础参考、实例代码参考、高阶用法”，`docs/guides/README.md` 与实际文件用“格律参考、读懂样例、进阶用法”；建议在两处括注对应关系或统一名称。
- **AGENTS.md:41 的 `assets/fonts/` 描述**：“bundled OFL fonts”不精确：6 个字体族为 OFL-1.1，Twemoji Mozilla 的字体构建代码为 Apache-2.0、Twemoji 图形为 CC-BY-4.0（`assets/fonts/README.md:5,94-97`）；建议改为“bundled fonts (OFL plus Twemoji Mozilla)”或“bundled fonts”。
- **README 家族的过程记录**：`gelv/ui/README.md` 多处带日期/M 批次/实测记录（如 `:115` 基线冻结日期、commit 与 snapshot，`:205` 截图结果日期，`:171,177` M3 实测，`:150` M4 等）；`scripts/dev/README.md` §7（`:199-217`）与 §9（`:255`）带 2026-12-27 日期与分支名自测记录。作为验证证据可以接受，但按 `liyunian-docs` 的体裁严格说属于过程，可考虑把细节留在 notes（README 保留结果与链接）。
- **其他 README 事实**：`gelv/gallery/README.md` 的默认值（`--reduced-motion` 默认 `reduced`、`--profile`/`--scale`/`--section` 默认值）与 `gelv/gallery/src/cli.rs` 一致；11 个分节、16 矩阵 + 11 分节 = 27 基线、应用入口“格律 · 组件陈列室”页头与源码一致；`gelv/components/README.md` 的 80 个根导出、`PUBLIC_FILES`/`STYLE_SURFACE_FILES` 计数与 `api_surface` 一致；`gelv/theme/README.md` 的角色清单、265/13/0 与 24 条规则、`themes/` 64 条声明与测试一致；字体与图标资产的计数、许可证与哈希表与目录一致；`gelv/ui/tests/baselines/**` 的 16+16+5 张基线计数与目录一致。
- **守卫逻辑改进**（见下节）：token key 改为精确边界匹配；支持引用式链接定义与引用；把 `gelv/*/README.md`、`assets/**/README.md`、`scripts/**/README.md`、`AGENTS.md` 纳入链接检查（或另设第二遍）；行内代码中的假 Markdown 链接应先剥除或标注白名单，避免误报。

## 文档守卫实测

1. 基线运行（评审时）：`[check-docs] PASS`，汇总行见“已核对的关键事实”。加入本记录并登记 notes 索引后复跑见文末。
2. 变异探针（在完整仓库临时副本上运行同一脚本，不改工作树；括号内为结果）：

| 探针 | 改动 | 结果 | 判定 |
| --- | --- | --- | --- |
| A | 移除 `docs/notes/README.md` 中对 `2026-12-27-gate-runbook.md` 的链接 | `FAIL: docs/notes/README.md index does not link note 2026-12-27-gate-runbook.md`，退出码 1 | 有效检查 notes 索引 |
| B | 把根 `README.md` 中 `docs/roadmap.md` 全部替换为不存在路径 | `FAIL: broken link in README.md` 与 `FAIL: README.md does not link entry docs/roadmap.md`，退出码 1 | 有效检查入口与链接 |
| C | 在设计文档中把所有精确 `space.1`（19 处，不误伤 `space.10`）替换为 `space.1x`，保留 `space.10` | 仍 `PASS`，汇总行 `106 token keys` | **逻辑漏洞（假通过）**：token key 检查是 `$allDocs.Contains($key)` 子串匹配；`space.1` 被 `space.10` 满足。同类可被子串满足的 key 还有 `type.body`（被 `type.bodystrong`）、`color.focus.ring`（被 `color.focus.ringoffset`） |
| D | 在 `docs/guides/quick-start.md` 追加引用式坏链接 `[坏链接][bad-ref]` 与 `[bad-ref]: ./does-not-exist.md` | 仍 `PASS` | **未检查**引用式链接（只匹配内联 Markdown 链接） |
| E | 在 `gelv/ui/README.md` 追加一条指向 `docs/missing-guide.md` 的内联链接 | 仍 `PASS` | **覆盖范围缺口**：README 家族、脚本/资产 README、`AGENTS.md`、`.agents/skills`、`experiments/**` 的链接不在检查范围 |
| F | 新建未登记的 `docs/notes/2099-01-01-probe.md` | `FAIL: docs/notes/README.md index does not link note 2099-01-01-probe.md`，退出码 1 | 有效检查新增笔记必须登记 |
| G | 在 `docs/guides/quick-start.md` 追加 `./api-tour.md#no-such-heading` | 仍 `PASS`（本地链接数 +1） | `#fragment` 按设计剥除不检查（README 已说明，属已知限制） |
| H | 在 `docs/guides/quick-start.md` 追加一段行内代码，内容为指向 `not-a-real-target.md` 的 Markdown 链接 | `FAIL: broken link in docs/guides/quick-start.md: not-a-real-target.md`，退出码 1 | 只忽略代码围栏、不忽略行内代码，会把示例当坏链接（易用性问题，可改进） |

3. 当前文档是否真实通过：我独立复核了 106 个 token key——它们都在设计文档中以完整独立 key 且带反引号出现（边界正则无缺项），所以探针 C 的漏洞当前没有被触发；1524 条本地链接全部可解析；三个索引覆盖全部 26/7/99 份文档；根 README 与 `docs/README.md` 的入口链接齐全。另对守卫未覆盖的 31 个仓库 Markdown（含 `gelv/*/README.md`、`scripts/**/README.md`、`assets/**/README.md`、`experiments/**/README.md`、`AGENTS.md` 等）做了同样的本地链接扫描（194 条），当前没有断链，因此覆盖缺口当前未造成假通过，但未来改这些 README 不会被拦截。
4. 其余实现细节：导出名只解析 `pub use`（不核对 20 个 `pub mod` 模块名与 glob 重导出；当前 `lib.rs` 无 glob）；`$ExportAliases`/`$ExportAllowMissing` 为空；脚本只读文本、不构建、不取锁，行为与 `scripts/dev/README.md` §8、`engineering-foundation.md` §10 的描述一致（仅计数随本记录变化，见第 8 条）。

## 各评审对象结论

- **根 README**：结构从项目是什么 → 设计取向 → 建设现状 → 仓库地图 → 文档 → 开发与验证 → 项目性质，连贯；无逐步教程、无完整 API 手册、无 changelog/版本/状态日期段；4 个静态 shields.io 徽章分别对应 `rust-toolchain.toml` 的 1.101.0、Windows 优先、GPUI 0.3.0 与 `docs/README.md`，仓库没有 `.github` 工作流，也没有 CI/许可证徽章；指向的 26 份设计文档/7 篇教程/notes 索引/各 crate README 链接存在；计数（106、26、14、11、16 个矩阵用例 + 11 个分节用例、5 个样例、7 族 13 个字体文件、64 条声明等）与仓库核对一致。**结论：通过。**
- **设计文档（25 份）**：均为第三人称现在时叙事/陈述体，无“你/我们/本文档/本节/版本/日期/状态头/what-changed/TODO/待办”正文；机制补全到方法、默认值、错误文本、渲染/布局层序、语义映射与测试/守卫层面（例如 `component-runtime.md` 的挂载/消息/帧/渲染顺序、`tokens.md` 的 key/引用/复合值/错误模型、`kernel-components.md` 逐组件规格、`engineering-foundation.md` 的守卫/闸门/基础设施）；`docs/design` 索引按分组列出 25 篇并链接；抽查的常量、计数、错误文本、测试名（除第 6 条一处）与源码一致。**结论：通过，但第 1、2、4 条与“已知缺口”中列出的现在时表述需修正。**
- **教程（7 篇）**：每篇从真实问题/目的开头，均先给心智模型/关口地图再给操作；讲解 why 与机制并链接设计文档与源码；覆盖快速入门（quick-start）、开发 API 导览（api-tour）、参数详解（parameters）、基础参考（reference）、实例代码参考（examples）、进阶用法（advanced-usage）与排障（troubleshooting）；步骤命令、`-p` 包名、`--test` 目标、脚本路径、`GELV_*` 环境变量均可在仓库中解析；默认值/常量抽查（`ViewHost` 默认 `Full`、256 条消息、16ms、400ms、4s/8s、90ms、`UiScale` 默认 1.0、`ControlSize`/`IconSize`、`VirtualList` overscan 4、`DialogSize` 288/384/480、`SizeRule` 行高等）与源码一致（除第 3–5 条与“已知缺口”所列）；与设计文档的 30 字符 n-gram 覆盖率约 3%–13%，没有大段照抄，重复主要是共享事实、心智模型与链接；指南索引 `docs/guides/README.md` 完整索引 7 篇并给出推荐阅读顺序、按目标跳转表。**结论：通过，但需修正第 1、2、3、4、5 条与“已知缺口”中教程的现在时表述。**
- **导航与索引**：`docs/README.md` 按读者目标分“第一次来/准备开发/查设计原因/查历史决策/参与维护”并给出入口；`docs/design/.../README.md`、`docs/guides/README.md`、`docs/notes/README.md` 分别完整链接 25/7/99 份文档（notes 索引覆盖 2026-12-26、12-27、12-28 的 gate-p99；本评审记录加入后为 100）；无失效链接、无重复条目遗漏；`docs/README.md`/根 README 的入口链接由守卫保证。**结论：通过；notes 索引需按本记录要求补一条（已在本 lane 完成）。**
- **README 家族**：`gelv/{theme,ui,components,gallery,samples}`、`scripts/{dev,uia}`、`assets/{fonts,icons}`、`gelv/ui/tests/baselines/**` 的 README 均存在、相互链接、含当前计数/限制；没有过期的测试名/API 名（反引号标识符均能在源码/脚本找到）；明显的日期/M 批次/自测记录见“可选改进”。**结论：通过；`scripts/dev/README.md` 两处硬编码计数与 `gelv/ui/README.md:38` 措辞需更新（见第 8 条与可选改进）。**
- **现状文件**：`AGENTS.md` Current state 对设计基线、代码规模、文档治理成果、gate 标签与记录、p99 最小包、人工门禁延后、已知缺口、下一步顺序的描述与仓库事实一致（gate 标签与 notes 核对）；`docs/roadmap.md` 的“现在在哪/接下来/已完成里程碑/怎么推进”与 `todo.md` 一致（M1.5–M6 完成、文档治理勾选、devtools/热重载/种子页/人工验收延后、缺口清单）；无空泛承诺或夸大。**结论：通过；需处理 `AGENTS.md:42` 的缺失记录引用（第 7 条）与 `AGENTS.md:41` 的字体措辞。**
- **文档守卫**：`check-docs.ps1` 实际执行了 token key、根导出、26 内核组件、设计/教程/notes 索引、入口链接与本地链接检查，不是假通过；有明确可复现的逻辑弱点（token 子串匹配、引用式链接未查、行内代码误报）与覆盖缺口（README 家族/脚本/资产/`AGENTS.md`），见“文档守卫实测”。**结论：有效但需补强；当前文档 PASS 成立。**

## 是否阻塞交付与建议

**结论：建议先完成“必须修复”第 1–8 条，再执行最终文档闸门与并入 `main`；它们都是小范围文字/计数更新或补一份按计划应存在的过程记录，不需要改动实现。** 第 1、2 条若 lead 决定以“有意保留的设计条款 + 已登记缺口”方式交付，也至少要把设计文档之间的自有矛盾（`component-runtime.md`/`theme-metrics.md` 对 `engineering-foundation.md`/`theme-metrics.md:70`/`gelv/ui/README.md`）与三篇教程中的现在时错误改掉，并链接 `docs/todo.md:45,46`。其余“已知缺口”不阻塞本次交付，但建议在对应设计条款旁注明边界，避免它们与 `todo.md` 的“缺口”口径混淆。可选改进不影响交付。

建议顺序：1）修 P1 第 1–3 条与第 4–6 条（文案/引用）；2）lead 补写 `2026-12-28-docs-governance.md` 并登记（第 7 条）；3）更新 `scripts/dev/README.md:234,237` 的计数或改为不写死数字（第 8 条）；4）复跑 `check-docs.ps1`、`git diff --check` 与最终四项闸门；5）按需收可选改进（守卫精确匹配/引用式链接/覆盖范围、文档标题与过程语）。

## 未做与限制

- 按要求未重新运行 cargo 全量测试、trybuild、性能基线或真实窗口测试；也未人工验证 UIA/Narrator/IME。
- 未逐行通读全部设计文档与教程全文（总量约数 MB），采用必读文档完整阅读 + 重点章节抽样 + 自动扫描；因此不排除未抽到段落中仍有局部措辞问题。
- “已知缺口”只抽查了文中列出的若干项（DPI/减少动态效果/文本输入焦点环/Toast 图标/排版诊断/选区色/快捷键/Tab 顺序等），未逐条复验 `todo.md` 的全部缺口与全部设计条款；未运行的测试结论来自测试源码断言与现有记录，不代表重新执行过。
- 本记录只新增本文件并更新 `docs/notes/README.md` 的 2026-12-28 条目；未修改任何被评审文件、代码或脚本。

## 守卫复跑（加入本记录后）

- 执行：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1 -RepoRoot D:/Project/Liyunian-worktrees/docs-verify`
- 输出：`[check-docs] checked 26 design docs, 106 token keys, 79 gelv_ui exports, 80 gelv_components exports, 26 kernel components, 1525 local links in 139 link-checked docs, 7 guides, 100 notes` 与 `[check-docs] PASS`（退出码 0）。
- 相比评审前：notes 99 → 100、参与链接检查的文档 138 → 139、本地链接 1524 → 1525（本记录占 1 篇文档、notes 索引新增 1 条链接、本记录本身不写 Markdown 链接）。`scripts/dev/README.md:234,237` 的硬编码数字需按此更新（见问题清单第 8 条）。
- 附注：本记录初稿正文里曾写出 Markdown 内联链接的字面量示例，被守卫按“行内代码未剥除”的规则报为坏链接（对应上表探针 H 的易用性问题），已改写为不含该字面量的描述；这同时说明守卫会检查 notes 下的全部 `*.md`。
