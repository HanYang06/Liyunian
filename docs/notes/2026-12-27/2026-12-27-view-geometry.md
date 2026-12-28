# 2026-12-27 ViewGeometry/ViewSession 扩展（task-61 / m4-view-geometry）过程记录

> 过程与决策记录，2026-12-27。Timeline `tree=tree-d6410adbbe657be9`；任务板 `m4-view-geometry`（task-61），owner `theme-base`。worktree `D:/Project/Liyunian-worktrees/m4-view-geometry`，分支 `task/m4-view-geometry`，从 main `3757d1c`（运行时交互闭环已合入）切出。任务期间 main 前进到 `9bd3b9c`（image-runtime 图像运行时接线，改 runtime.rs/adapter/view.rs）；本分支先 `git rebase main` 到 `9bd3b9c`（冲突 `runtime.rs` 访问器区、`view_session.rs` 根分支、README §17 ViewSession 段按保留双方解决：Image 根的 `clear_frame`/`root_image`/允许截图逻辑保留，本任务的 `frame_geometry_clone`/几何索引/元素身份路径捕获同时生效），随后 main 前进到 `dc98ba9`（M5 批 1 组件 + `Frame`/`IconGlyph` 低层原语），再次 `git rebase main` 干净落在 `dc98ba9`；最终自测在该基线上重跑，结果见 §5。写作用域：`src/adapter/view_session.rs`、`src/testing.rs`、新增 `tests/view_geometry_layout.rs`/`view_geometry_interaction.rs`、扩展 `tests/fixtures_app.rs`/`fixtures_app_layout.rs`、`README.md`、本记录；`src/runtime.rs` 仅加最小 crate 内只读几何索引与访问器（见下）。未改 `adapter/view.rs`、公开 API 语义、其它 lane 独立文件、根 Cargo/AGENTS/roadmap/todo、既有基线、依赖。

## 1. 交付

- **`src/runtime.rs`（最小 crate 内增量，已记录）**：新增 `pub(crate) GeometryNode { path, kind, laid_path }` 与 `GeometryNodeKind::{Box, Text, Divider}`；`FrameScene.geometry: Vec<GeometryNode>` 保存当前帧的元素身份几何索引；`collect_geometry_nodes`/`geometry_element`/`geometry_box_tree` 在 `build_scene` 时按当前元素树 + Pressable 缓存内容 + Adaptive/Split 运行记录生成索引；新增只读访问器 `RuntimeCore::frame_geometry_clone() -> Option<(LaidOutBox, Vec<GeometryNode>)>`（同一帧原子快照）。既有 `frame_laid_clone` 保留（`#[allow(dead_code)]`）以减小对并行 lane 的影响；未改 `adapter/view.rs`、未改任何公开根导出/运行时行为/布局结果。
- **`src/adapter/view_session.rs`**：`capture_on_ui` 的布局/交互根分支改读 `frame_geometry_clone()`，用 `collect_core_geometry` 按索引把 `laid_path` 映射到 `LaidOutBox` 最终几何（`laid_node_at` 与运行时同一口径）；Box 根/Text 根既有分支保持不变（Box 根仍按 `RenderContext` 重算 Box 树；Text 根仍用 `render_text_scene` 的 `TextLayout.size`/首行基线，保持 `view_session`/`view_session_text` 既有断言）。`semantics` 仍为 `None` 并写明 runtime-uia 快照接点；`overlays` 仍为空并写明浮层 B 接点。
- **`src/testing.rs`**：`ViewNodeKind` 增加 `Divider`（枚举仍 `#[non_exhaustive]`；Box 归入 Box/布局/交互节点，Text 为 Text 根/布局 Text 叶，Divider 为 SplitPane 合成视觉分隔条）；JSON `kind` 增 `"divider"`；`ViewNodeGeometry`/`ViewGeometry` 文档写明元素身份路径约定、Text 叶与分隔条语义、dp/物理像素口径。未改其它公开签名。
- **`tests/view_geometry_layout.rs`（真实窗口，1 个测试）**：VStack[HStack(Text/Spacer/Text/裁剪 Box 子盒), Grid, Adaptive, SplitPane] 布局根；断言元素身份路径/顺序、Box 与 Text 叶（`has_baseline`、内容框/基线/无自身 clip）、HStack/Grid 列位置、裁剪 Box 的 `clip_rect`/`effective_clip` 与子盒继承、Adaptive 宽视口只报告 `/4/2`（Expanded）且未选 `/4/0`/`/4/1` 不出现、SplitPane `/5/0`、`/5/1` 与 `/5#divider`（`Divider`）首尾相接且 40% 首窗格更窄、JSON 含 `text`/`divider`；`Msg::Narrow` 后 Adaptive 自身宽度 fixed `space.9`=64dp（< compact 640dp）只报告 Compact `/4/0`、旧 `/4/2` 消失、SplitPane 几何不变；消息重建后截图变化/布局几何保持；失败产物（actual/diff/geometry/semantics/report）可写且 `geometry.json` 含 `/4/0`、`/5#divider`、`"kind": "divider"`，`semantics.json` 为 `null`。
- **`tests/view_geometry_interaction.rs`（真实窗口，1 个测试）**：根 `FocusScope(role=Group)` → 内容 VStack → Text 标题/正文 + HStack（前置占位 Box、主 Pressable、disabled Pressable、嵌套 `FocusScope` 包裹的 Pressable）+ 语义包装 Box；断言完整身份路径（`/`、`/c`、`/c/0`、`/c/2/1/c/0`、`/c/2/3/c/0/c/1` 等）、交互父与内容根共几何、指示点/按钮尺寸、嵌套组排布、语义包装透明（无 `/c/3/c`、子盒 `/c/3/0`）；按几何中心 Tab/Enter 激活主按钮与嵌套按钮并断言焦点环像素（外环 `origin.x-3dp` = `color.focus.ring`、`origin.x-1dp` = `color.focus.ringoffset`、旧环消失）；按几何中心点击主按钮/嵌套按钮 → update/重建/状态 log/画面变化/几何保持；移指针到空白再点击 disabled 按钮中心 → `blocked=0`、状态不变、画面不变；最终捕获路径集合稳定、JSON 含嵌套 Text 路径；语义快照当前断言 `None`（接点未接）。
- **`tests/fixtures_app.rs`（重写为布局+交互真实窗口表单）**：VStack[Text 标题, Text 计数正文, HStack(占位 Box, 保存 Pressable, disabled Pressable, 提示 Text)]；保存按钮内容 HStack 指示点按 `InteractionState` 选 `ACCENT_DEFAULT`/`ACCENT_HOVER`/`DANGER_PRESSED`；断言完整身份路径与 Text 叶/交互父与内容共几何/指示点 8×8/按钮 96×48/禁用按钮位置；初始捕获、注入时钟不变、后台线程 sender → update/截图变化、悬停/按下/释放像素选色与释放激活、空白移动 + 点击禁用按钮不激活/画面不变、Tab 焦点环像素、Enter 激活、最终几何稳定与 JSON 含 `/2/1/c/1`。
- **`tests/fixtures_app_layout.rs`（扩展 capture 几何）**：既有布局根 VStack/HStack/Grid/Adaptive/SplitPane + Text 挂载/首帧/消息重建基础上，增加 `capture()` 断言（布局根不再报「运行时没有当前挂载元素」）：路径与 Text 叶/Spacer/Adaptive 选中方案 `/4/2`/SplitPane 窗格与 `/5#divider`、根铺满 dp 视口、窗格/分隔条相邻关系、JSON kind；消息重建后截图变化、根/分隔条几何保持；注入时钟/再次消息计数 2；最终捕获 Adaptive 方案几何稳定。SplitPane 两窗格使用双轴 `Fill`（否则窗格内容尺寸为 0）。
- **README**：§4 验收 fixtures 说明、§8 新增「ViewSession 真实输入与 ViewGeometry 读回」段（路径约定/类别/单位）、§10 更新测试环境与 fixtures/挂载边界（运行时交互闭环与 ViewGeometry 能力、接点与限制）、§12 增加 `view_geometry_layout`/`view_geometry_interaction` 命令并更新 fixtures 注释、§17 ViewSession 段更新 capture/几何/限制/测试/记录链接。

## 2. 路径约定（元素身份路径）

与运行时 `FocusId`/`PointerTargetId`/`ScopeId`/`SemanticRecord.key` 使用同一身份规则（`LowerStep::{Child(i), Content}`；`access_key`）：

| 元素/位置 | `ViewNodeGeometry.path` | 说明 |
| --- | --- | --- |
| 根 | `/` | 任意根（Box/Text/布局/交互）；根 FocusScope/Pressable 也是 `/` |
| 布局/Box 子项 | `/i`（嵌套 `/0/1`） | Box 子项树同样按子项声明序号递归（既有 `/0/0` 保持） |
| `Pressable`/`FocusScope` 的内容 | `<节点路径>/c` | 交互节点与其内容根共用同一 laid 几何（新增两个节点条目）；内容子项继续 `/c/0`… |
| `SemanticWrapper`（`Element::semantic_id`/`semantic_scope` 等） | 不增加段 | 透明；被包装元素占用同一路径（不产生 `/c`）；语义关系在当前 `SemanticRecord` 侧另有记录 |
| `Adaptive` 方案 | `<Adaptive 路径>/i` | 只报告选中方案；`i` 是该方案在 Adaptive 已设方案中的声明序号（Compact=0/Medium=1/Expanded=2 按存在顺序），未选方案不出现 |
| `SplitPane` 两窗格 | `<SplitPane 路径>/0`、`/1` | 第一/第二窗格，laid 子项 0/1 |
| `SplitPane` 视觉分隔条 | `<SplitPane 路径>#divider`（如 `/5#divider`） | 合成节点（laid 子项 2），与运行时身份表/语义记录的分隔条键 `divider_key` 一致；`ViewNodeKind::Divider` |
| 布局内 `Text` 叶 | 同其他元素（如 `/0`、`/c/2/1/c/1`） | `kind=Text`；几何取自 lowering 后 laid Text 叶（`TextMeasure` 测量）：border/padding/content box、baseline/has_baseline、clip/effective_clip、overflow |
| Text 根 | `/` | 既有行为：按 `TextLayout.size` 与首行基线；单节点 |

顺序为先序（根 → 子项声明顺序）：交互父节点后紧接其 `/c` 内容子树；SplitPane 为父节点 → 两窗格 → 合成分隔条；Adaptive 为父节点 → 选中方案子树。路径在几何索引内唯一（同一路径一个节点；语义包装透明不重复）。

## 3. 决定与原因

1. **几何索引由运行时生成，而非测试层重新 lowering。** `Pressable` 当前求值内容闭包只存在于运行时身份表（`TargetEntry.content`），`Adaptive` 选中方案与 `SplitPane` 合成视觉分隔条只有布局后才知道；`LowerStep` 身份与 `box_path`/laid 路径的翻译也由运行时维护。测试层重新 lowering 会重复一套交互/布局语义并与运行时分叉。因此在 `layout_frame`/`build_scene` 的同一帧上下文里生成 `GeometryNode` 索引，`ViewSession::capture()` 只按索引读 `LaidOutBox` 最终几何。
2. **最小运行时改动。** 只增加 crate 内类型/字段/访问器与纯读收集函数，不改运行时行为、命中、焦点、绘制或布局结果；`adapter/view.rs` 未改。`runtime.rs` 是并行 lane（runtime-uia 与 B 接线）热点：如 rebase 冲突保留双方并复跑本任务测试；后续新节点（滚动/文本输入/浮层/图像）需在 `geometry_element` 的 kind 分派中按身份/laid 路径补条目，否则会落入 `_` 通用分支（当作 Box 并遍历子项），需要接线任务核对。
3. **保留 Box 根/Text 根既有分支。** 纯 Box 根继续用 `RenderContext::layout`（输出路径/几何与运行时索引一致，避免影响既有 `view_session` 断言）；Text 根继续走 `render_text_scene` 的 `TextLayout.size`/首行基线（`view_session_text` 依赖）。布局/交互/语义包装根统一走运行时索引。
4. **`ViewNodeKind` 只增 `Divider`。** 布局与交互原语统一 `Box`（它们在几何上就是 Box 槽位；具体节点类型由路径与身份规则区分）；Text 根/Text 叶 `Text`；SplitPane 合成视觉分隔条为 `Divider`（它没有对应元素子项，路径带 `#divider` 后缀）。枚举 `#[non_exhaustive]`，后续滚动/虚拟项可继续追加。
5. **Adaptive 验证方式。** `ViewSession` 固定 1280×800 逻辑视口、没有窗口 resize 步骤；测试通过 `Adaptive` 自身 `SizeRule::fixed(tokens::SPACE_9)`（64dp < compact 640dp）与 `Fill(1)`（根内容宽度 > expanded 1024dp）切换选中方案，验证「只报告选中方案路径、未选方案不出现、旧方案不残留」。这是布局宽度驱动的同一判定（`layout::select_size_class`/`AdaptiveLayout`），并非真实窗口缩放测试；若后续 ViewSession 增加 resize 能力可补窗口级用例。
6. **语义快照保持 `None`。** `runtime-uia` 的语义树运行时消费/`RuntimeCore` 快照读回尚未合入本基线；当前运行时只有 `semantic_records()`（Pressable/Scope/divider/Attrs 记录与路径），不足以按契约构造带最终 bounds/焦点/动作的 `Snapshot`。不伪造快照：`ViewCapture.semantics = None` 并在 `adapter/view_session.rs` 留接点注释；新测试在当前基线上断言 `None`，runtime-uia 合入后改为 `Some` 并验证名称/角色/焦点/actions/bounds。
7. **浮层位置保持空。** 浮层 A 只有 crate 私有纯逻辑/绘制模块，运行时未挂接；`ViewGeometry.overlays` 继续为空并在 capture 留接点注释；浮层 B 接入后用同一路径索引/几何或 `OverlayHost` 信息填充。
8. **单位口径不变。** `ViewGeometry` 仍为逻辑 dp；捕获图像为物理像素（`image_size`）；`UiScale::ONE` 时 dp 与捕获像素一一对应（测试坐标/像素探针据此）。物理像素换算沿用 `UiScale`/系统 DPI 既有口径，未引入第二套换算。
9. **测试顺序决定。** 交互几何测试先做键盘焦点（Tab/Enter）再按几何中心点击；多控件场景下指针点击会改变焦点来源/悬停态（`runtime_interaction` 既有行为），先键盘可稳定断言初始 Tab 焦点环。点击 disabled 前先移到根空白清掉悬停，避免把悬停消失误判为激活。

## 4. 接点与遗留（交接）

- **语义快照**：等 `m4-runtime-uia` 的运行时接线提供 `RuntimeCore` 语义快照（Name/Role/Focus/Actions/bounds）；在 `capture_on_ui` 填入 `Some`，扩展 `view_geometry_interaction`（或新增用例）断言名称/角色/焦点/actions，并审视 `ViewNodeGeometry` 路径与语义节点身份/前缀的对齐。当前 `semantics.json` 失败产物仍写 `null`。
- **浮层**：浮层 B 接线后，`ViewGeometry.overlays` 填充窗口内矩形（Popup/Modal/Tooltip/Toast 区域）；叶/浮层内容子树几何按运行时身份索引扩展；`ViewGeometry.overlays` 的路径约定（元素身份/`#divider` 类似）届时冻结。
- **滚动/虚拟列表**：`ScrollArea`/虚拟项运行时挂载后，需为滚动视口/内容/滚动条/列表项产出 `GeometryNode`（列表项稳定 key 段待定，需与语义/焦点身份一致）；当前未挂载，不在几何中。
- **文本输入/图像节点**：B 接线后新增 `TextInput`/`ImageNode` 等 lowered 节点的几何条目与 kind 映射（当前会落入 `_` 通用分支或未挂载）；`TextInput` 光标/选区/preedit 叠加几何可能另由组件测试读取。
- **运行时几何索引维护**：`geometry_element` 按 `element.node().kind()` 分派；新增节点类别（scroll/text_input/image/overlay 等）需补分支（尤其确保 `box_path`/`access` 与 `LowerStep` 规则一致）。`split` 合成分隔条依赖 laid 子项 2、`Adaptive` 依赖 `AdaptiveRecord.selected_position`；这些是运行时内部约定，修改布局 lowering/arrange 时需同步。
- **M5 批 1 新原语（`Frame`/`IconGlyph`）**：`dc98ba9` 合入的 `Frame`（`kind = "frame"`，带样式容器）与 `IconGlyph`（`kind = "icon-glyph"`，叶）目前落入 `geometry_element` 的 `_` 通用分支：报告为 Box，Frame 子项按 `Child(i)` 继续、IconGlyph 无子项。M5 组件行为测试开始使用 `ViewGeometry` 时应核对它们的身份/laid 路径与 `Frame` 子项 lowering 顺序；如需区分图标/容器类别可再扩 `ViewNodeKind` 或在测试中按路径断言。
- **窗口 resize**：`ViewSession` 无 resize API；Adaptive 只通过布局宽度切换验证（见决定 5）。
- **既有测试**：`view_session`/`view_session_text`/`fixtures_surface`/`runtime_interaction`/`runtime_layout`/`api_surface` 均保持通过（见 §5）；未改 `view_session*` 测试自身。`api_surface` 在新 main 上已含 icons/UIA 等 lane 的守卫（19 项）。

## 5. 自测结果

在 worktree 根目录（`D:/Project/Liyunian-worktrees/m4-view-geometry`），最终基于 main `dc98ba9`（`9bd3b9c`/`3757d1c` 上同样通过）：

```
cargo fmt --all -- --check
cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings
cargo test -p gelv-ui --test view_geometry_layout --test view_geometry_interaction --test fixtures_app --test fixtures_app_layout --locked
cargo test -p gelv-ui --test view_session --test view_session_text --test fixtures_surface --test runtime_interaction --test runtime_layout --test api_surface --locked
```

- `cargo fmt --all -- --check` 通过。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` 通过（修正测试 `assert_is_empty` 允许项后）。
- `view_geometry_layout` 1 passed（真实窗口，约 3.3s）；`view_geometry_interaction` 1 passed（真实窗口，约 10–14s）；`fixtures_app` 1 passed（真实窗口，约 12.8s）；`fixtures_app_layout` 1 passed（真实窗口，约 4.5s）。
- 回归：`view_session` 1 passed、`view_session_text` 1 passed、`fixtures_surface` 9 passed、`runtime_interaction` 1 passed、`runtime_layout` 1 passed、`api_surface` 19 passed。
- `runtime_interaction` 在 `dc98ba9` 上复跑 1 passed（`9bd3b9c` 首次组合运行曾在「模态内 Tab 首尾循环回第一个按钮」焦点环像素断言偶发失败，单独重跑 1 passed；本任务只新增只读几何索引，未改焦点/绘制/事件路径）。
- 未跑全量 workspace（按 lead 节奏由 lead 批量检查）；真实窗口测试依赖 Windows 交互桌面与本机 DPI。`runtime_interaction` 耗时较长（约 45s）且历史上受真实窗口时序/鼠标干扰偶发波动，按 lead 建议必要时单独重跑。

