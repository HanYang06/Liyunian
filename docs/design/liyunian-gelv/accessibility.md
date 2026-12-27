# 无障碍契约

相关文档：[focus-keyboard.md](focus-keyboard.md) · [color-surfaces.md](color-surfaces.md) · [typography.md](typography.md) · [overlays.md](overlays.md)

## 1. 它是什么

无障碍契约是格律对所有原语与组件的语义要求：界面必须向辅助技术、键盘用户以及不同视觉能力的用户提供可理解、可操作的信息。

它不是美化后的可选项，也不是最后“补 ARIA”。它从原语层的角色、名称、状态、动作和结构开始，由组件的语义树与平台适配器完成暴露。

范围：

- 键盘可达与焦点（细节见 focus 文档）；
- 语义树：角色、名称、描述、值、状态、动作与关系；
- 对比度、非颜色依赖、缩放与减少动态效果；
- 播报与 virtual list 的语义结构。

不承诺：

- HTML 邮件正文的无障碍（它是上层独立渲染面，需另行验证）；
- 所有屏幕阅读器组合的完整认证；v0 以 Windows UI Automation 的语义树与代表性读屏冒烟为验收；
- 富文本编辑器的完整无障碍（以后随富文本组件做）。

## 2. 语义树模型

每个绘制出的 UI 元素如果对用户有意义，必须能产生一个语义节点；抽象容器不必都有节点。

~~~text
SemanticNode
  role               角色
  name               名称
  description        可选描述
  value              值（文本、数字、范围等）
  states             状态集合
  actions            可执行动作集合
  bounds             屏幕/窗口坐标矩形（供辅助技术定位）
  children           逻辑子节点
~~~

- 角色用受控词汇，按行为而不是外观选择：Button、TextInput、Checkbox、RadioButton、Switch、TabList、Tab、TabPanel、List、ListItem、Menu、MenuItem、Dialog、Tooltip、Progress、Slider、Separator、Image、Text（静态内容可合并）等。
- 角色集合向标准无障碍词汇（ARIA 语义、Windows UI Automation 控制模式）对齐；映射由适配层负责。优先使用 AccessKit 作为语义桥；若候选底座不提供对应暴露，适配层必须自行接入，不能把这个缺口留给页面。
- 树结构是逻辑阅读顺序，不是绘制顺序的简单转录。装饰性容器、视觉分组不产生噪声节点；真正分组用有语义的组。
- 树在布局、数据与焦点变化后保持一致；模态浮层打开时后台语义子树对辅助技术不可达（inert/隐藏）。

## 3. 名称、描述与值

- 名称应来自可见文本或显式标签；图标按钮、图像按钮、无可见文字的控件必须提供可访问名称。缺失名称是组件实现的错误，不是页面记得补就行。
- 输入控件必须有标签关联。标签、帮助文字、错误信息通过 aria 风格的 label/description/error 关系指向输入；不要把提示放进 placeholder 作为唯一标签。
- 装饰性图标、插图不暴露语义；信息性图像提供替代文本。纯图片文本也要有 alt。
- 静态文本自然读出；不因为视觉分行拆成多个语义噪声节点。
- 可编辑值暴露当前值、选区（能暴露时）、只读与无效状态。密码类以后单独设计，不在此泄漏明文。
- 数值/进度控件暴露值、最小/最大、是否不确定态；不能只“看到一个圈在转”。

## 4. 状态与动作

- 状态：focused、disabled、checked/mixed、expanded、selected、pressed、readOnly、invalid、busy。状态必须和视觉、实际行为三者一致。
- 动作：只对可执行节点暴露；动作的行为必须和键盘/指针一致。例如 Button 的激活动作对应 Enter/Space；Dialog 的关闭动作对应 Esc。
- 禁用：状态为不可用，不接收焦点、指针或激活动作。
- 加载：暴露 busy 状态；加载期间是否还能操作由组件规则决定。不要因为视觉上出现 spinner 就隐藏节点名称。
- 列表/虚拟列表：暴露总项数、当前索引（setsize/posinset 类信息）；虚拟化不可见的项仍应在逻辑树中被计数，不因未实现就假装不存在。
- Modal：语义上标明模态，并限制可访问范围到模态子树；返回焦点由焦点层同步处理。

## 5. 播报与实时变化

- Toast、异步成功/失败、字段校验结果、加载完成等需要播报时使用 live-region 语义：一般信息 polite，紧急且可能打断用户的信息 assertive。
- 不是每个变更都播报。连续输入、滚动、悬停、每个 loading 帧都不应制造无限通知。
- 同一事件不要被多个层级重复播报；页面与组件明确谁负责播报。
- 视觉出现不一定等于播报发生；验证用语义树变化测试而不仅是截图。
- 实现：闭集角色表没有独立的 LiveRegion/Status/Alert 角色，播报用 `Role::Text` + `States.live`（AccessKit `set_live`）表达；字段错误消息用 `semantic_live(Polite)`，Toast 公告由 `ToastTone::live()` 决定 Polite/Assertive（info/success/warning → Polite，danger → Assertive）。语义树构建把公告作为 Window 根下 `Role::Text` 节点（稳定 id `window/live-announcement-{id}`）保留最近一批，直到新公告到达；同一事件只由字段或 Toast 宿主之一播报，页面不重复包 live 区域。方向键、悬停、滚动、每次 loading 帧不写 live 区域。

## 6. 视觉与缩放

- 文本与必要图形的对比度按 [color-surfaces.md](color-surfaces.md) 的标准；高对比主题是正式 profile。
- 不只用颜色表达状态：焦点、选中、错误、必填、禁用要有形状、文本、图标或语义线索。
- 支持至少 100%–200% 的统一 UI 缩放；缩放后文字可读、内容可滚动到、无重叠与裁切导致的不可达。独立字号缩放不在 v0。
- 最小命中区按 theme-metrics 的 size.hit.min；视觉图标可以更小，交互目标不能。
- 减少动态效果：遵守宿主设置，按 [motion.md](motion.md) 减少位移/缩放/闪烁。不能把重要状态信息仅放在动画结束之后。
- 颜色不是焦点/选中的唯一线索；不允许闪烁干扰。

## 7. 键盘、焦点、阅读顺序

- 所有可完成的任务必须可只用键盘完成；详见 [focus-keyboard.md](focus-keyboard.md)。
- 无键盘陷阱；模态的焦点循环是例外，并且 Esc 应可退出（除非明确禁用且有无障碍替代）。
- 顺序按逻辑阅读顺序；不要用视觉坐标数字决定 Tab 顺序。
- 只有可交互内容参与 Tab 序列；复合控件采用 roving focus，不把每一个 Tab 都做成独立停靠点。
- 打开模态：焦点进入并显示；关闭：回到触发者（触发者丢失时按焦点规则回退）。
- 文本/代码的时间与状态信息按可理解的顺序提供，而不依赖视觉位置。

## 8. 实现机制

- 平台无关语义模型在 `gelv_ui::semantics`：`NodeId`、`SemanticId`、闭集 `Role`（28 个：Window、Dialog、Pane、Group、Button、CheckBox、RadioButton、RadioGroup、Switch、ComboBox、TextInput、MultilineTextInput、List、ListItem、ListBox、ListBoxOption、Menu、MenuItem、TabList、Tab、TabPanel、Tooltip、Progress、Slider、Separator、Image、Text、Heading）、闭集 `Action`（10 个：Invoke、Toggle、Select、Expand、Collapse、SetValue、Increment、Decrement、Focus、Dismiss）、`States`（focused、disabled、selected、checked、pressed、expanded、required、invalid、modal、read_only、busy、multiselectable、live）、`Relation`（labelled_by/described_by/error_message/controls）、`Collection`、`RangeValue`、`PixelBounds`、`Live`、`ToggleState`。`TreeBuilder` 在构建时校验角色允许的动作、必须有名称的角色、关系目标存在且不自指（`error_message` 目标须 invalid）、模态范围与 inert；`SemanticTree::dispatch` 校验后调用 `ActionHandler`，`Snapshot` 是确定性导出（`SNAPSHOT_SCHEMA = "gelv-ui.semantics.v1"`，含 `root`/`focus`/`modal`/`nodes`/accessible 过滤和 JSON 输出）。
- 语义节点来源分两类：元素树上的语义属性/交互原语（`Pressable`/`FocusScope`/`TextInput`/`ImageView`/`IconGlyph`/语义包装）由运行时 `semantics_runtime` 的 walker 建树；运行时额外提供 `SemanticNodeExtras`（value/help/collection/range/level）与 `hidden`/`focus`/浮层可见性输入。`Text` 静态文本由运行时显式建为 `Text`/`Heading`；字段的 label/description/error 以相对关系指向节点；`TextInput` 名称为显式 `name`（`TextField`/`TextArea` 把 label 写入并在可见标签时设 `labelled_by`），值为已提交文本（不含 preedit），状态含 read_only/disabled/invalid/required，动作为 `SetValue` + `Focus`；`ImageView` 信息性为 `Role::Image` + alt，装饰性隐藏；信息性 `IconGlyph` 为 `Role::Image` + 显式名称，装饰性隐藏；`Progress` 当前只有 `Role::Progress` + 名称（Spinner 另写 `states.busy`；值/范围 `value/min/max/now` 尚未写入 `RangeValue`，是不完整项）；`SplitPane` 分隔条暴露 `Role::Separator`（名称来自 `divider_name`），但 `Role::Separator` 允许动作表为空、没有 `Focus` 动作（焦点在该分隔条时语义快照 `focus` 为 `None`，UIA 不把焦点报告在分隔条上）；`ScrollArea` 的焦点目标 `scroll:<handle>` 尚未建立语义节点与可滚动范围/偏移信息。
- 浮层与集合语义：`overlay_visibility` 决定浮层内容可见/可达与背景 inert；`Modal` 合成 `Role::Dialog`（名称=标题、描述=description、`states.modal=true`、动作 `Dismiss`、bounds=宿主表面矩形）；`Popup` 内容内 `Menu`/`ListBox`/`MenuItem`/`ListBoxOption` 等来自内容内 `FocusScope`/`Pressable` 角色，bounds 在浮层表面内；`Tooltip` 不建独立节点，文本并入触发者 `description`；`Toast` 公告以 `Role::Text` + `states.live` 进入语义树（保留最近一批，直到新公告到达），可交互 Toast 按钮合成 `Role::Button`（`Invoke`/`Focus`，名称=动作标签/「关闭通知」，bounds 取 Toast 条目内命中矩形）；`VirtualList` 的 `List` 容器与实现项带 `Collection`（总数为逻辑项数，未实现项不建节点但计数不丢）；内容内未选 `Adaptive` 方案、关闭或不可见浮层不进入语义树。`OverlayOrigin` 把运行时 `overlay:<key>/…` 记录键映射为元素树语义 origin，浮层内容几何由宿主表面矩形 + 表面内边距 + 内容 laid 盒合成。
- 动作桥：`RuntimeCommandSink`（`ActionHandler`）把语义动作派发到与指针/键盘同一路径：`Invoke`/`Select`/`Toggle`/`Expand`/`Collapse` → 对应挂载目标激活/展开入口（Toast 按钮走 Toast 模型，浮层内容目标校验 `can_receive_input`）；`Focus` → `FocusModel`（`FocusCause::AssistiveTech`，文本输入同步 `on_focus`）；`SetValue` → 文本输入 `apply_set_value`（只读/禁用拒绝，值实际变化才发一次 `on_change`）；`Dismiss` → 浮层 `dismiss_scope(Escape)`；模态作用域与 inert 内节点的动作在语义校验/入口被拒。
- 平台桥在适配层 `adapter/a11y.rs`（AccessKit）：角色映射到 AccessKit 角色（`Dialog`→Dialog、`Separator`→Splitter、`Text`→Label、`Progress`→ProgressIndicator 等），动作映射（`Invoke`/`Toggle`/`Select`→`Click`、`Expand`/`Collapse`→`Expand`/`Collapse`、`SetValue`→`SetValue`、`Focus`→`Focus`、`Increment`/`Decrement`→`Increment`/`Decrement`、`Dismiss`→无独立动作），状态映射到 checked/toggled/disabled/selected/expanded/read_only/invalid/required/busy/live 等，bounds 为物理像素（`PixelBounds::from_dp`，与绘制同一取整）。GPUI 0.3.0 的平台限制：AccessKit/UIA 树只在 `window.is_a11y_active()`（有 UIA 客户端或读屏连接）时构建并发送；`TreeUpdate.focus` 只跟随 GPUI 根节点，经合成子节点挂入的语义节点不能成为 GPUI 的 `FocusedElement`（UIA `SetFocus` 会回调格律焦点监听并更新 `FocusModel`/快照，但 UIA 读回的 `HasKeyboardFocus` 不保证指向合成按钮）；UIA 侧 `Dismiss`/`Increment`/`Decrement` 无独立模式动作（由键盘/关闭按钮走同一命令）；`Dialog` 经 `accesskit_windows` 映射后在 UIA 中表现为顶层 Window。
- 没有暴露语义的绘制内容默认视为装饰；每次布局/输入/语义状态变化后语义帧重建，快照由格律自己的语义构造层导出，不依赖 GPUI 测试平台（GPUI 的测试平台不暴露 UIA 树更新回调）。
- 人工门禁：`scripts/uia/uia_readback.ps1` 可按进程 id 读回真实 UIA 树并执行 Focus/Invoke/Toggle/SetValue；`gelv/ui/tests/uia_gate.rs` 是 `#[ignore]` 的真实窗口 UIA 冒烟。自动化脚手架已交付且可编译，但端到端真实 UIA 运行尚未在工人环境完成；Narrator/UIA 与中文输入法人工门禁清单、步骤和记录模板在 `docs/notes/2026-12-27-a11y-gate.md` 与 `docs/notes/2026-12-27-uia-overlay.md`，当前全部为 Pending/未完成状态，因此本文 §10 的 UIA/Narrator 与中文输入法人工验收项保持未完成，不得标为已通过。

## 9. 不变量

- 每个交互控件有角色、名称、当前状态与可执行动作；不可交互的装饰不污染语义树。
- 语义树的可访问范围跟随模态/浮层状态，不把后台暴露给辅助技术。
- 所有键盘可达的可操作内容都可由语义动作完成，反之亦然。
- 视觉状态、真实行为和语义状态三者一致。
- 对比度、高对比、缩放与减少动态效果是基座验收的一部分，不能被“美观”覆盖。

## 10. 验收

自动化覆盖与当前状态：语义快照由 `ViewSession::capture().semantics`（真实窗口）与 `gelv/ui` 的 CPU 语义测试导出，覆盖静态文本/标题、`Pressable`、焦点作用域、`TextInput` 值/状态/`SetValue`/`Focus`、字段关系与错误播报、`Image`/信息性图标 `Role::Image`、`VirtualList` 的 `Collection`、浮层可见性/`Dialog`/Tooltip description、Toast 公告与按钮动作；`gelv/ui/tests/uia_gate.rs` 的 `#[ignore]` 真实 UIA 冒烟需在门禁批次或人工执行（`cargo test -p gelv-ui --test uia_gate --features test-support --locked -j 4 -- --ignored --nocapture`）；真实 UIA 读回、Narrator 读屏与中文输入法组字/候选/提交/取消目前**尚未人工执行**，`accessibility.md` 的 UIA/Narrator 与中文输入法验收项保持未完成。`Progress` 数值/范围语义、`ScrollArea` 可滚动语义、`SplitPane` 分隔条 `Focus` 动作、`Toast` 按钮在模态/禁用态下的完整语义目前是已记录的实现缺口。

- 语义树快照覆盖每个内核组件的所有状态：角色、名称、状态、动作、值、子节点关系正确。
- Windows UI Automation/Narrator 冒烟通过：定位按钮、读取输入值、切换选项、打开/关闭对话框、获知错误与加载结果。
- 真实窗口的 UIA 树包含静态文本的显式语义节点；Dialog 以带名称的顶层窗口语义可被定位；虚拟列表的总数与当前位置在语义层可读；Narrator 人工冒烟通过。
- 只用键盘完成表单、菜单选择、Tabs、列表、Dialog 与跨浮层焦点归还；无陷阱。
- 语义树里没有匿名按钮；图标按钮、图片、进度、错误消息都有必需的名称/描述。
- 亮/暗/高对比、100%/200% 缩放下的对比度与可读性自动检查通过；颜色之外还有状态线索。
- 减少动态效果开启后，状态仍然立刻可见，且无持续位移/缩放动画。
- 模态打开时后台语义节点不可达；关闭后恢复且焦点归还。

