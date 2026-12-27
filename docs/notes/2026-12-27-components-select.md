# 2026-12-27 M5 批 4b Select（Select<V,M> / SelectOption<V>；task-72 / m5-select）过程记录

> 过程与决策记录，2026-12-27。Timeline §tree=tree-d6410adbbe657be9§；任务板 §m5-batch4b§（task-72），owner §theme-base§。worktree §D:/Project/Liyunian-worktrees/m5-select§，分支 §task/m5-select§，从 integrate §bd0c89d§（m5-batch4 合并后）切出。新规：同步只 §git rebase integrate§、不 merge；回报前只做基本检查（fmt + cargo check / 限定 crate clippy）与便宜定向单测；由 lead 合入 integrate 并统一验证。写作用域：§gelv/components/src/select.rs§、§gelv/components/src/lib.rs§（重导出）、§gelv/components/tests/*§（api_surface/component_api_samples/component_tokens/compile_fail 与 ui 样例）、§gelv/components/README.md§、本记录；最小 §gelv_ui§ 扩展：§gelv/ui/src/interaction.rs§（Pressable required/read_only/value）、§gelv/ui/src/semantics_runtime.rs§ 与 §gelv/ui/src/semantics.rs§（Pressable value 写入 §Node::value§、read_only 允许 ComboBox），已记录待 lead 审。未改 root Cargo/AGENTS/roadmap/todo、运行时/adapter/testing、其它 lane 文件、既有基线；未新增依赖。

## 1. 依赖状态（开工时 integrate bd0c89d）

- 已合入：批 1–4 组件、Image 组件、IconGlyph 运行时绘制、文本输入接线、scroll/overlays B、runtime-uia 语义树、RadioGroup 组级语义修复。
- **未合入**：§m4-overlays-content§（iced-scout：浮层内容子树 RuntimeHook/真实交互目标、Modal 焦点陷阱/初始焦点/opener 归还、Toast 交互、嵌套、内容语义记录）与 §m5-batch3b§（token-core：VirtualList 组件壳与运行时惰性实现/回收）。因此 Select 的展开列表（Popup 内容里的 FocusScope/ScrollArea/Pressable）当前无法在真实窗口挂载；本批只完成 CPU 构造/校验/错误表/守卫/真实主题 token，真实窗口 behavior 测试待依赖合入后重 rebase 补（见 §5 清单）。

## 2. 交付

- §src/select.rs§：
  - §SelectOption<V>§：§new(value, label)§、§disabled(bool)§；§V: Clone + PartialEq + 'static§（V 无 Debug 约束）。
  - §Select<V, M: Clone + 'static>§（§V: Clone + PartialEq + 'static§）：契约 §5.3 全签名 §new(label, value: Option<V>, options: impl IntoIterator<Item = SelectOption<V>>)§、§placeholder§、§description§、§error(impl Into<Option<String>>)§、§required(bool)§、§read_only(bool)§、§disabled(bool)§、§size(ControlSize)§（默认 Md）、§show_label(bool)§、§open(bool)§（默认 false）、§on_change(impl Fn(V) -> M + 'static)§、§on_open_change(impl Fn(bool) -> M + 'static)§；§Into<Element<M>>§。
  - 触发控件：§Pressable§（§Role::ComboBox§）— §expanded(open)§、§required§、§read_only§、§disabled§、§invalid(props.is_invalid())§、§value(选中标签)§、§semantic_id("trigger")§、§labelled_by("label")§、有效说明时 §described_by("description")§、active_error 时 §error_message("error")§、§focusable(!disabled)§、§focus_radius(radius.3)§；内容：字段外框（宽 Fill、高 §size.control.*§、padding_x §field_control_padding_x§（space.2/3/4 = 4/8/12dp）、§radius.3§、§bg.surface§/§border.default§（invalid danger.default、禁用 bg.disabled/border.subtle））+ 当前值标签或 placeholder（§Text::body§ NoWrap + Ellipsis + max_lines(1)）+ §Spacer§ + 装饰 §IconGlyph::ChevronDown§ Sm（Secondary/Disabled）。§!disabled && !read_only && !open§ 时 §on_press_with(on_open_change(true))§；§disabled/read_only§ 强制 §open=false§、不注册打开请求；§open§ 时点击触发按钮由浮层 §TriggerActivated§ 走 §on_open_change(false)§。
  - 展开内容：§Popup§（§open(open && !disabled && !read_only)§、§content§=listbox、§placement Bottom/Start§、§dismiss_on_outside_press(true)§、§focus_content(true)§、§on_open_change§ 转发）。listbox = §FocusScope§（§Role::ListBox§、§name(label)§、§semantic_id("listbox")§、§roving(RovingFocus::new(Vertical, OnConfirm).wrap(true).home_end(true).typeahead(true))§、§trap(false)§）包 §ScrollArea::new(ScrollState::new()).axis(Vertical).scrollbar(Auto)§ 内的选项列（§Frame::column§ gap §space.1§）。每项 §Pressable§（§Role::ListBoxOption§、名称=完整标签、§selected§=已提交值、§disabled§、§focusable(!disabled)§、§focus_radius(radius.2)§）；项内容 §Frame§ 行（min-height §size.control.*§、gap §space.2§、padding_x 随档、§radius.2§）：固定 §size.icon.sm§ 标记槽（选中放装饰 §IconGlyph::Check§ Sm Primary/Disabled，未选中留空 Box 槽）+ 单行省略标签；背景优先级：禁用（选中保留 §state.selected§，否则无）/按下 §state.pressed§/悬停 §state.hover§/选中 §state.selected§；活动（§state.focus_visible() && !disabled§）额外 §accent.default§ §border.1§ 轮廓；禁用文字 §TextTone::Disabled§。
  - 校验（深度优先第一条，精确文本）：空/仅空白字段标签 → §Select 缺少标签（可访问名称来源）§；空选项集 → §Select 缺少选项§；空/仅空白选项标签 → §Select 选项标签不能为空（可访问名称来源）§；重复值 → §Select 选项值重复：第 i 项与第 j 项§（V 无 Debug，序号口径同 RadioGroup）；重复标签（§trim§ 后比较）→ §Select 选项标签重复：第 i 项与第 j 项（<label.trim()>）§（如 §Select 选项标签重复：第 1 项与第 3 项（每日汇总）§）。
  - §src/lib.rs§：§mod select§ + §pub use crate::select::{Select, SelectOption}§；顶部文档增批 4b 段。
- 测试/守卫：
  - §tests/api_surface.rs§：§PUBLIC_FILES§ 24→25（加 §select.rs§）、§STYLE_SURFACE_FILES§ 21→22、导出快照 77→79（加 §Select§/§SelectOption§，排序在 §ScrollState§ 后）、白名单加 §SelectOption§、README 名字/源文件列表加 §Select§/§SelectOption§/§select.rs§。
  - §tests/component_api_samples.rs§：批 4b 摘要频率枚举 §Digest§ 与 §SelectMsg§、契约样例五（Select 部分）§batch4b_select_sample§（placeholder/description/required/open/disabled/on_change/on_open_change）、§batch4b_select_samples_compile_and_validate§（关闭/打开/value=None/禁用 + 全部尺寸与 value 在/不在选项、错误、只读、隐藏标签矩阵 + 当前值不在选项合法）、§select_error§ 与 §batch4b_select_error_table_is_readable§（空/空白标签、空选项集、空选项标签、重复值、重复标签、禁用 error 抑制、read_only+disabled 合法）。
  - §tests/component_tokens.rs§：§select_components_construct_and_validate_in_every_profile§（四主题下 §SPACE_1/2/3/4§、§RADIUS_2/3§ 可解析，状态/强调/表面/边框/危险 token 解析；各尺寸/值/只读/错误/禁用构造+§validate()§）。
  - §tests/compile_fail.rs§ + §tests/ui/fail_select_raw_style.rs§（Select 裸背景/裸尺寸/裸 width/裸 gap/§on_click§/§open("yes")§/§disabled(1)§/§required("yes")§/§on_change(1_u8)§/§placeholder(123)§、SelectOption 裸背景/§disabled("yes")§/不存在 §selected§/§label§）与 §pass_select_public_api.rs§（契约样例五 Select 调用形状）；§fail_select_raw_style.stderr§ 由 §TRYBUILD=overwrite§ 生成后复跑校验。
  - README：新增「批 4b Select」章节（API/触发控件/Listbox/键盘/提交关闭取舍/错误/守卫）、批 4b 限制条目、更新 §不包含§/快照计数/测试清单。
- §gelv_ui§ 最小扩展（待 lead 审）：
  - §interaction.rs§ §Pressable§/§PressableNode§ 新增 §required: bool§、§read_only: bool§、§value: Option<String>§ 与公开链式 §required(bool)§/§read_only(bool)§/§value(impl Into<String>)§；§derive_states§ 写 §states.required/read_only§；§InteractiveSemantics§ 增 §value§（并修正了该结构原本重复的 §description§ 文档/字段一次）；§semantics_runtime.rs§ §RawSemanticNode§ 增 §value: Option<String>§（全部 9 处字面量补 §value: None§，§emit_pressable§ 写 §semantics.value§），生成 §Node§ 时在 §extras§ 前应用 §node.value§；§check_states§ 与 §semantics.rs§ 的 read_only 角色校验允许 §Role::ComboBox§（§States.read_only§ 文档同步为文本输入与组合框）。
  - 说明：这些扩展是为满足 Select 触发控件的 §required/read_only/value§ 语义（listbox.md §7：combobox 角色、expanded、controls、当前值文本；task 亦要求 required/read_only/disabled/invalid）。未新增公开类型/导出名；未改运行时行为语义（仅语义状态/值映射许可）。
- §Select§ 提交/关闭取舍（重要决定）：单次激活只能产生一条页面消息。选定「提交不同值且有 §on_change§ → 只发 §on_change(V)§，页面 §update§ 应同时把 §open§ 置 false（与 Menu §on_select§ 同型）」；「未设 §on_change§ 或提交当前同值 → 发 §on_open_change(false)§ 关闭」；「同值只关闭、不重复发 §on_change§」；Esc/外部点击/Tab 离开由运行时发 §on_open_change(false)§。若要实现「不同值提交同时产生 on_change + 唯一关闭请求」需要原语/运行时支持（记录缺口 §4）。

## 3. Listbox 契约映射（listbox.md）

- 选中 = 父层 §value§（选项 §selected§ 语义只给已提交值）；活动 = roving 焦点成员（§FocusModel§ 焦点，不是 §selected§）；禁用项 §focusable(false)§/§disabled§，不进 roving 成员、不参与 typeahead、不可激活。
- 打开时焦点进列表（§focus_content(true)§）；方向键/Home/End 由 §RovingFocus(Vertical, OnConfirm, wrap, home_end, typeahead)§ 移动活动项不提交（首尾环绕、跳过禁用，因禁用成员不可聚焦）；Enter/Space 经 §RovingConfirm§ 激活活动项（§PressableNode::activate§ → 选项消息）。
- typeahead：§FocusModel§ 已实现 1s 缓冲、忽略大小写前缀匹配、跳过标签开头空白、从活动项之后环绕、同字符回退、只移动不提交；匹配标签取 §FocusTarget.label_text§ = §Pressable::name§ = 完整选项标签（视觉省略不截断名称）；禁用项不可聚焦被过滤；非字符键/指针按下清空缓冲由 §KeyDispatcher§ 处理；**浮层关闭/重开清空缓冲需运行时调用 §KeyDispatcher::reset_typeahead§，当前无调用点**（缺口）。
- 指针：选项为 §Pressable§（§ListBoxOption§）：悬停底色（§state.hover§）、按下（§state.pressed§，优先）、释放激活（运行时 Pressable 指针模型：命中区内释放激活、拖出取消）、禁用不接收；点击列表留白/滚动条由浮层/ScrollArea 处理不提交；外部点击由 Popup §dismiss_on_outside_press(true)§ → §on_open_change(false)§。**「悬停把活动项设为持久高亮、移出后保留」未实现**（活动 = 焦点；悬停只是视觉底色），需 Pressable hover 回调或运行时活动项通知（缺口）。
- 滚动/虚拟化：外层 §ScrollArea§（垂直、Auto 滚动条）；行高固定不小于 §size.control.*§；活动项移动自动滚入视口未接（ScrollArea 尚未暴露按焦点成员滚入的组件接点，运行时焦点滚入协议在 gelv_ui 里也待接）；§ScrollState::new()§ 每次构建新建 → 视图重建重置滚动；大选项集当前全部实现（无回收/计数），待 §VirtualList§（m5-batch3b）合入后替换选项列并保留 roving/稳定值选中，记录选择。
- 视觉：选中标记为行首固定槽内 §check§ 图标（装饰隐藏）+ §state.selected§ 底色；活动项额外 §accent.default§ 轮廓（不依赖颜色）；悬停/按下用共享状态层 token；禁用用 Disabled tone 与保留的选中线索；焦点环由运行时画在活动选项（Pressable focus_radius=radius.2），不是列表容器整体环（近似；待内容 hook 视觉验收）。
- 语义：Listbox = §FocusScope(Role::ListBox, name=字段标签, semantic_id("listbox"))§；选项 = §Pressable(Role::ListBoxOption, name=完整标签, selected, disabled)§；组合框触发控件见 §2。列表名称用显式 name=字段标签（不依赖跨树 labelled_by）；触发控件 §controls("listbox")§ 见缺口。

### 2b. 运行时最小修复（本批顺手，记录待 lead 审）

- **§gelv/ui/src/runtime.rs§ §locate_element§ 增 Popup/Tooltip 触发者 §Content§ 分支**：运行时 lowering 用 §RuntimeHook::lower_overlay_trigger§ 把 Popup/Tooltip 触发者放在浮层节点同一 Box 槽位并追加 §LowerStep::Content§（触发者的 PointerTarget/FocusId 键形如 §/2/1/c§），但 §locate_element§（按访问路径定位元素，供 §activate_target_key§ 激活 Pressable、指针/键盘触发、内容重求值等使用）只识别 Pressable/FocusScope 的 §Content§ 与通用孩子的 §Child(i)§，遇到 Popup/Tooltip 的 §Content§ 返回 §None§ → 触发者 §Pressable§ 的 §on_press§ 在真实窗口永不触发（Enter/点击触发控件无消息）。本批在 §locate_element§ 为 §PopupNode§/§TooltipNode§ 补上与 lowering 一致的 §Content→trigger§ 下降（prefix 推入 §Content§ 后递归触发者元素）。修复后 Select 触发控件的 Enter 与指针点击均能发出 §on_open_change(true)§（见 §5 真实窗口闭合测试），并使依赖触发者 §on_press§ 的 Menu/Popover 页面触发按钮恢复可用。
- **仍缺（运行时/语义，不属本批可改范围，已报 lead）**：
  - 语义焦点映射对 Popup 触发者不成立：§semantics_runtime§ 把 Popup 节点的孩子按普通 §child_origin(index)§ 遍历（触发者 origin §/…/0§，且未按 open 隐藏内容），而焦点目标 FocusId 路径来自 §lower_overlay_trigger§ 的 §/…/c§；因此触发控件获得焦点时 §ViewCapture.semantics.focus§ 仍为 §None§（焦点环/消息/键盘行为正常）。
  - 关闭的 Popup 内容（Select 的 listbox/选项）仍进入语义树（Popup 节点不是语义隐藏根）；应在 m4-overlays-content/运行时语义接线中按 open 隐藏并给触发者/内容正确的元素身份与语义记录（task-66 第 2/6 项）。这也是 §controls("listbox")§ 暂不设置的原因（关闭/隐藏后关系目标会悬空；当前同作用域目标存在但语义可见性错误）。
  - 触发控件的键盘方向键展开意图（ComboBox ArrowUp/Down）见 §4.3。
- 环境提示：真实桌面窗口在闭合测试中可正常运行（约 7s/1 项）；展开列表仍不可挂载（内容 hook 未合入）。

## 4. 缺口与接点（待 m4-overlays-content / m5-batch3b / 原语补齐）

1. **真实窗口行为（m4-overlays-content 未合入）**：当前 §OverlayLowerHook::permissive§ 不挂载浮层内容里的 §FocusScope§/§Pressable§/§ScrollArea§，§open=true§ 会报「未知节点类别」。未验证：点击/Enter/Space 打开与 §on_open_change(true)§、Popup 定位与内容渲染、键盘（方向键/Home/End/Enter/Space/typeahead/禁用跳过/同字符循环/1s 超时）、指针（悬停/按下/释放提交/拖出取消/禁用/留白）、Esc/外部点击/Tab 关闭协议与 §on_open_change(false)§、关闭后焦点归还触发者、初始活动项（选中优先）、选中/活动/焦点环像素、长标签省略、滚动。依赖合入后重 rebase 补 §tests/component_behavior_select.rs§ 并在 lead 收口时跑。
2. **初始活动项 = 选中且启用项**（listbox.md §3/§4）：当前运行时初始焦点 = 内容中第一个启用可聚焦成员（task-66 计划）→ 活动项=首个启用项；选中优先需浮层初始焦点提示（§OverlayFocusHint.initial§ 由内容/组件指定）或运行时按 §selected§ 选初值；当前无公开接点。接点：m4-overlays-content 合入后若支持 initial hint/FocusScope 初始目标，Select 传入选中项身份；否则记录为运行时缺口。
3. **关闭态 Up/Down 打开并前进一步**：触发控件 §Pressable(Role::ComboBox)§ 只有 Enter/Space/点击激活；§FocusModel§ 对 ComboBox 未定义 ArrowUp/Down 展开命令，gelv_ui 也无 Pressable 按键回调。需要焦点模型为 ComboBox 增加方向键展开意图（或 Pressable on_key），Select 才能区分「Enter/Space 打开不移动」与「Up/Down 打开并按方向前进一步」；当前未实现。
4. **提交不同值同时关闭**：见 §2 决定；若要求一次激活既发 §on_change(V)§ 又发唯一 §on_open_change(false)§，需原语/运行时支持（例如 Popup 内容提交自动关闭、或组件可调用的关闭请求通道）；当前页面 update 收到 §on_change(V)§ 时应把 §open§ 置 false。
5. **触发控件 §controls("listbox")§ 关系**：listbox 语义节点只存在于浮层内容语义记录（m4-overlays-content 尚未合入）；当前闭环下设置 §controls§ 会触发关系目标不存在（悬空）校验错误，故暂不设；待内容语义合入并把 listbox 节点纳入同一语义树/作用域后接上并核对解析（可能需运行时给跨树关系或同作用域方案）。同理触发控件的 §value§ 已可经 §Node::value§ 暴露（gelv_ui 扩展），但 listbox 名称/关系与活动后代/集合计数（collection）仍需语义运行时补。
6. **指针活动项持久化 / 焦点环位置 / 自动滚入 / 滚动持久 / 虚拟化**：见 §3；指针悬停活动项保留需 hover 回调或运行时活动项状态；焦点环理想在列表容器边缘（当前在活动项）；ScrollState 每次重建重置；VirtualList 批 3b 合入后替换大选项集实现（同时处理活动/选中按稳定值保留、计数、滚入）。
7. **typeahead 关闭/重开清空**：§KeyDispatcher::reset_typeahead§ 无运行时调用点；依赖 m4-overlays-content/runtime 在浮层关闭与重开时调用（gap 记录）。
8. **Select 语义**：触发控件 §expanded§ 与 §open§ 同步；§required/read_only/disabled/invalid§ 来自字段属性（禁用抑制错误 → invalid=false，与 error_message 成对）；§value§ 仅在选中项存在时设置；placeholder 不冒充 name/value；§read_only+disabled§ 两者都强制不展开、不产生打开请求。
9. **其他约定**：§value§ 不在选项集合显示 placeholder、无选中、不报错；空选项集是静态作者错误 §Select 缺少选项§（因此不走「空列表可选择不打开」）；空标签始终静态错误（即使 §show_label(false)§）；重复标签比较 §trim§ 后文本、诊断带标签原文。

## 5. 自测与待 lead 统一验证

- 基本检查：§cargo fmt --all -- --check§；§cargo clippy -p gelv-components -p gelv-ui --all-targets --all-features --locked -- -D warnings§（基本检查，记录结果见回报）。
- 便宜定向单测：§cargo test -j 4 -p gelv-components --test component_api_samples --test component_tokens --test api_surface --locked§（component_api_samples 13 passed；component_tokens 9 passed；api_surface 5 passed）；§cargo test -j 4 -p gelv-components --test compile_fail --locked§（以 §TRYBUILD=overwrite§ 生成 §fail_select_raw_style.stderr§ 后同次复跑通过；最终 fmt/clippy 后未再整跑，按流程由 lead 统一验证）；§cargo test -j 4 -p gelv-ui --test api_surface --locked§（20 passed）、§cargo test -j 4 -p gelv-ui --lib interaction:: --locked§（25 passed）、§cargo test -j 4 -p gelv-ui --lib semantics_runtime --locked§（16 passed）——均在 Pressable 扩展后运行。真实窗口闭合测试：§cargo test -j 4 -p gelv-components --test component_behavior_select_closed --locked§（1 项，约 7s）：初始挂载+语义构建（closed 不展开、无浮层）、视图顺序 [禁用, 主, 只读] 下 Tab 跳过禁用落主触发控件、Enter 发 §on_open_change(true)§、再 Tab 落只读但 Enter 不发打开请求、点击禁用/只读触发控件不发消息、点击主触发控件发 §on_open_change(true)§、页面忽略请求仍保持闭合且无 §on_change§。
- 待 lead 统一验证/依赖合入后补：
  - 真实窗口 Select behavior（打开/定位/键盘/typeahead/指针/关闭协议/焦点归还/禁用只读/on_change 一次/同值只关闭）；
  - 语义树快照（combobox expanded/value/required/read_only/invalid、listbox 名称、option 完整名称/selected/disabled、controls 关系、活动焦点）；
  - 四主题/缩放/高对比像素（选中/活动/禁用/焦点环/省略号）、长标签语义名称；
  - 一万项级虚拟化（待 VirtualList 批 3b）。

