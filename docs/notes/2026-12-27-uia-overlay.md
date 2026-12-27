# 浮层内容语义/UIA 映射收尾记录（m4-uia-overlay，2026-12-27）

任务板 task-74（Timeline tree-d6410adbbe657be9 / tasks=m4-uia-overlay）；owner runtime-uia。分支 `task/m4-uia-overlay`，
工作树 `D:/Project/Liyunian-worktrees/m4-uia-overlay`，从 integrate `ebf5493` 切出（含 overlays-content 浮层内容子树、
文本接线、IconGlyph/Image 组件、M5 批 1-4）。同步只 `git rebase integrate`；回报前只跑基本检查（fmt + cargo check /
限定 crate clippy）与便宜定向单测（真实窗口测试按资源治理留给 lead 统一验证）。写作用域：`gelv/ui/src/semantics_runtime.rs`、
`gelv/ui/src/runtime_semantics.rs`、`gelv/ui/src/runtime.rs`、`gelv/ui/src/adapter/view.rs`、`gelv/ui/tests/uia_overlay.rs`、
`gelv/ui/README.md` §20、本记录。未改 `adapter/a11y.rs`（现有 live/description/Dialog 映射已足够）、未改公开 API、未改其它 lane
独立文件与根文件；无新依赖。

## 1. 交付

- **`semantics_runtime.rs`**：
  - 新增 `SemanticAnnouncement { id, text, live }` 与 `SemanticBuildInput::announcements`：每条非空且非 `Live::Off` 的公告
    作为 Window 根下的 `Role::Text` 节点进入语义树（稳定 id `window/live-announcement-{id}`，名称=公告文本、
    `states.live`=Polite/Assertive；与作者显式 id 冲突时追加 `-{n}`）。
  - 新增 `SemanticToastButton { id, action, name }` 与 `SemanticBuildInput::toast_buttons`：Toast 动作/关闭按钮合成
    `Role::Button` 节点（稳定 id `window/toast-action-{id}` / `window/toast-close-{id}`，动作 `Invoke`/`Focus`）。
  - 浮层节点遍历：`popup`（触发者走运行时 `/c` 槽位、内容按元素树子项 `/1`）、`tooltip`（**不建节点、不进焦点顺序**；
    文本作为触发者子树首个语义节点的 `description`，已有描述以 `；` 合并；未消费不泄漏给后续兄弟）、`modal`（暴露
    `Role::Dialog` 节点：名称=可见标题、描述=Modal description、`states.modal=true`、动作 `Dismiss`；内容子树挂在该 Dialog
    下按 `/0` 遍历）；带语义标记的浮层元素可合成 `Group`（`overlay_parent`）；`hidden`/`hidden_origins` 仍先生效。
- **`runtime_semantics.rs`**：新增 `OverlayOrigin { key, element_path, content_origin, is_modal }` 与
  `semantic_origin_for_runtime_key` / `runtime_key_for_semantic_origin`（基础树键/路径原样；浮层内容键 `overlay:<key>/…`
  ↔ 元素身份路径；嵌套浮层按最长声明键/最长内容前缀匹配）；`SemanticFrame` 新增 `announcements`、`toast_buttons`、
  `extra_bounds`（合成节点直接 bounds）并传入 `SemanticBuildInput`。
- **`runtime.rs`**：
  - `semantic_frame`：构造当前帧 `OverlayOrigin` 列表与 `overlay_visibility` 快照；`focus_origins`/`scope_origins`/
    `pressable_states`/记录几何全部经 `OverlayOrigin` 映射到语义 origin；浮层内容记录的窗口语义几何由宿主浮层表面矩形 +
    12dp 表面内边距 + 内容 laid 树局部 border box（Text 取 content box、按内容 `effective_clip` 与 `inner_size` 裁剪）合成；
    Modal 可见时 Dialog 节点 bounds 取宿主表面矩形，并把宿主焦点作用域（`OverlayInfo::focus_scope`）映射到 Dialog 节点
    （`resolve_focus_state` 的 modal 输入）；`overlay_visibility.semantic_visible` 决定隐藏：未可见 Modal 隐藏整节点、未可见
    Popup 只隐藏内容子树（触发者保留）；浮层内容内未选 `Adaptive` 按内容 origin 隐藏；Toast 公告与可交互按钮（仅可见、
    可交互且 `can_receive_input` 的条目）写入语义帧；Toast 动作/关闭按钮 bounds 由 `toast_action_rect`/`toast_close_rect`
    按 `toast-item:<id>` 宿主矩形计算。
  - 公告：新增 `semantic_announcements` 保存最近一批被消费公告；`push_overlay_announcements` 置 `semantics_dirty`；
    `refresh_semantics` 在新公告到达时消费 `overlay_announcements` 并保留最近一批（空帧不丢 live 节点）；
  - 动作 sink：`Activate`/`Focus` 先把语义 origin 映射回运行时目标键（浮层内容），并校验 `OverlayHost::can_receive_input`
    （遮挡/不可接收输入的浮层内容目标 `Rejected` 无副作用）；Toast 动作/关闭按钮节点经 Toast 模型入口
    （`activate_toast_action`/`dismiss_toast` 与 Toast FocusTarget）派发；`Dismiss` 继续沿元素身份路径向上匹配浮层声明键
    → `OverlayWiring::dismiss_scope(Escape)`（Modal Dialog 节点 origin 即声明路径，Popup 内 Menu 节点 origin 向上匹配 Popup）。
- **`adapter/view.rs`**：`refresh_semantics` 从挂载循环后移到浮层宿主同步/公告消费之后（仅 a11y 根与行动监听之前），使本帧的
  浮层可见性、宿主定位矩形与 live 公告在语义快照中即为最终值；原有 `overlay_opened` 仍预约下一帧刷新焦点环/状态层。
- **测试**：`semantics_runtime.rs` 新增浮层语义 CPU 测试（Popup 触发者 `/c`、Menu/MenuItem、Modal Dialog 标题/描述/模态/
  Dismiss、Tooltip description 且不建节点、Polite/Assertive 公告与空/Off 跳过、Toast 按钮 Invoke/Focus、`hidden_origins`
  隐藏 Modal 子树）；`runtime_semantics.rs` 新增浮层 origin ↔ 运行时记录键双向映射与嵌套最长匹配测试；新增真实窗口
  `tests/uia_overlay.rs`（初始隐藏/Tooltip description；Popup 打开后 Menu/MenuItem bounds 在宿主矩形 + 12dp 内；语义 Invoke
  弹层按钮；Modal 打开后 Dialog 名称/描述/模态/bounds/背景不可达与拒绝/Dismiss 关闭；Popup 的 Menu Dismiss；Toast 公告
  Polite/Assertive live、动作/关闭按钮及语义 Invoke、两次捕获确定性）。
- **文档**：`gelv/ui/README.md` §20 新增浮层语义/UIA 段落与限制、更新手动门禁步骤（含浮层与中文 IME 步骤）、测试计数；
  本记录。

## 2. 关键决定

- **两套路径的显式映射**：元素树身份路径（语义 origin，如 `/3/1/0`）与运行时浮层内容目标键（`overlay:root/3/0`）通过
  `OverlayOrigin` 显式互转；内容根运行时键为 `overlay:<key>/`（末尾 `/`），语义 origin 为声明节点路径 + 内容子项下标
  （Modal=0、Popup=1）。嵌套浮层按最长匹配避免父内容前缀误配。
- **Modal Dialog 由 Modal 节点合成**：M5 Dialog 组件以 `Modal::new(title, content)` 暴露标题/描述，内容通常无
  `FocusScope` trap Dialog；语义构建直接为 Modal 输出 `Role::Dialog`（名称/描述/`states.modal`/`Dismiss`），使模态可达性
  （TreeBuilder 模态范围）、Dialog 语义与浮层宿主焦点陷阱一致。Popup 内容中的 Menu 由 FocusScope 的 `ScopeSemantics` 产生
  （Menu/MenuItem 角色/动作/名称来自 M5 Menu 组件）。
- **可见性而非视觉树**：语义树对关闭/Opening/Closing/被模态遮挡的浮层内容不暴露（`OverlayHost::semantic_visible`）；
  非模态 Popup 不影响背景可达性；Modal 的 Dialog `states.modal` 让 TreeBuilder 自动限制背景可达，背景语义动作在校验层
  即 `Rejected`。对 `semantic_visible=true` 但 `can_receive_input=false` 的浮层内容目标，sink 在动作/焦点入口再次拒绝
  （覆盖遮挡/非顶层输入链）。
- **Tooltip 关系**：不建可聚焦或独立 Tooltip 节点（`accessibility.md`：Tooltip 不抢焦点）；文本并入触发者 description；
  触发者若自身有 description 以 `；` 追加，避免丢弃显式描述。
- **live 公告**：闭集角色表不改，公告用 `Role::Text` + `states.live` 表达（AccessKit 映射 `set_live`）；保留最近一批公告
  直到新公告到达（快照/live 节点稳定），Toast 超时不主动清空（下次播报自然替换）；Toast 动作/关闭按钮补 `Role::Button`
  与 `Invoke`/`Focus`，把 Toast 的可键盘操作内容纳入同一语义动作与 FocusModel 路径。
- **刷新顺序**：语义构建放在浮层同步之后，使宿主定位/可见性与公告在首次打开的同一帧生效；这修正了之前浮层打开
  首帧快照读到上一帧可见性的窗口。
- **不破坏基础树路径**：浮层内容记录不参与基础树几何查询（原 `rebuild_semantic_records` 的 `overlay:` 占位逻辑保留），
  语义几何在 `semantic_frame` 用浮层内容场景单独合成，基础树与浮层内容不混。

## 3. 语义快照要点（`tests/uia_overlay.rs` 期望）

- 关闭时：只有基础树节点（`window/open-popup`、`window/tail`、`window/help-trigger` 等）；Popup/Menu/Modal 内容不出现；
  `window/help-trigger.description == Some("显示帮助")`，且无名为「显示帮助」的独立节点。
- Popup 打开（非模态）：`window/menu`（Menu，动作 `[Focus, Dismiss]`）与 `window/popup-a`/`window/popup-b`（Button）出现；
  `popup-a.bounds` 原点 = `root/2` 宿主矩形原点 + 12dp、尺寸为内容 laid 按钮盒；背景 `window/tail` 仍 `accessible=true`。
- Modal 打开：存在 `Role::Dialog` 节点（名称「删除文件？」、描述「不可恢复」、`states.modal=true`、动作 `[Dismiss]`、
  `bounds` = `root/4` 宿主表面矩形）；`snapshot.modal()` = 该 Dialog；`snapshot.focus()` = `window/modal-ok` 且
  `states.focused`；背景 `window/tail` 与 `window/open-popup` `accessible=false` 且 Invoke 被拒；Popup 内容隐藏出树。
- Dialog Dismiss / Menu Dismiss：分别经 `OverlayWiring::dismiss_scope` 触发 `on_dismiss` 消息并关闭；Modal 关闭后背景恢复
  可达、Popup 内容重新出现。
- Toast：公告节点 `Role::Text`、`states.live` = Polite（info）/ Assertive（danger）、名称=消息文本；动作/关闭按钮
  `Role::Button` 名称「撤销」/「关闭通知」、动作 `[Invoke, Focus]`、bounds 取 Toast 条目内命中矩形；语义 Invoke 动作按钮
  产生 `toast-action` 消息（并随后 Removed）。

## 4. 验证（工作树内实跑）

- `cargo fmt --all -- --check` → 0；`cargo check -p gelv-ui --all-targets --all-features --locked -j 4` → 通过。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -j 4 -- -D warnings` → 0。
- 便宜定向 CPU 单测：`cargo test -p gelv-ui --lib semantics_runtime --features test-support --locked -j 4` → 17 passed；
  `runtime_semantics` → 2 passed；`runtime::tests` 过滤（`runtime::tests` 30 + `semantics_runtime` 17 + `text_input_runtime` 6）→ 53 passed。
- 新增 `tests/uia_overlay.rs` 按资源治理单独运行一次：`cargo test -p gelv-ui --test uia_overlay --features test-support --locked -j 4` → 1 passed（10.17s）。
  既有真实窗口测试（overlays_wiring*/uia_runtime/view_session*/view_geometry* 等）未在 worker 侧重跑，回归项由 lead 统一验证。

## 5. 未完成 / 限制 / 交接

- **真实 UIA 读回与 Narrator 人工门禁未完成**：GPUI 0.3.0 只在 `window.is_a11y_active()` 时有 AccessKit 树、不公开强制激活
  或自持 TreeUpdate 注入；合成节点无法成为 GPUI 焦点（`TreeUpdate.focus` 只跟随根 div），UIA 焦点报告不等同于格律
  `Snapshot.focus`。真实 UIA 自动化需要外部 UIAutomation 客户端/平台注入，本任务按人工门禁记录（§6）。
- **浮层内容内 TextInput/Image/IconGlyph**：`m4-overlays-content` 记录其 lowering 可布局但内容 laid 树内的解析/绘制/输入/
  语义未接；并行 `m4-overlay-followup` 负责运行时 lowering/resolve/输入，`m4-text-followup` 负责主树 TextInput 语义消费/
  SetValue/Focus。本任务的 `OverlayOrigin` 映射与浮层几何合成对 `overlay:` 前缀记录通用：当内容内 TextInput 记录写入
  `SemanticRecordKind::TextInput`（含相对 `laid_path`/`box_path`）或 Image/Icon 记录带 overlay 键时，映射与窗口偏移将
  自动生效；两 lane 合入后按 rebase 保留双方并补覆盖测试。
- **Toast 可交互按钮**：语义合成 Button 节点带 bounds/动作/焦点，但状态固定为默认（Toast 在模态下不可交互或已触发动作时
  节点不出现）；Toast 自身无独立 Text/列表容器节点，消息文本由 live 公告节点承载。Toast 的 `Removed`/退场时间线与公告
  保留策略独立：公告保留最近一批直到新公告到达。
- **live region 表达**：闭集角色无 LiveRegion/Status/Alert；公告用 `Role::Text` + `states.live`（AccessKit `set_live`），
  UIA/读屏的播报行为依赖平台对 live 节点的属性变化事件（真实门禁核对）。
- **Menu/Select 扩展**：当前 Menu 由 M5 `Menu` 组件的 FocusScope Role::Menu + MenuItem Pressable 产生；Select/ListBox/
  Option/ComboBox 由 theme-base 的 `m5-select` 及后续组件通过既有 FocusScope/Pressable 语义（Role/名称/状态/动作）自动
  进入同一管线；浮层内容 bounds 与动作映射对它们通用，无需改语义运行时（新增角色/动作时按 `semantics.rs` 闭集表扩展并
  更新 `adapter/a11y.rs` 映射与测试）。
- **Modal Dialog 动作表限制**：`Role::Dialog` 闭集动作只有 `Dismiss`，没有 `Focus`；焦点在内容首个可交互项（由其 Pressable
  的 Focus 动作表达）。Dialog 节点名称要求非空（Modal 标题校验保证）；描述取 Modal description。
- **Popup 触发者路径修正**：Popup/Tooltip 触发者语义 origin 改为运行时同一 `/c` 槽位（此前元素树默认子项 `/0` 与运行时
  目标键不一致，导致触发者焦点/bounds 映射缺失）；现有测试未断言旧 origin。
- **既有 `runtime-uia` 限制仍在**：Separator 无 Focus 动作（分隔条焦点快照为 None）、SetValue/Increment/Decrement 待
  文本输入/滑块接线、`extras`（value/readOnly/collection/range/level）由对应接线任务填写、真实 UIA/Narrator 人工门禁。
- **真实窗口覆盖边界**：新增 `tests/uia_overlay.rs` 已单次实跑通过；既有真实窗口回归（overlays_wiring*/uia_runtime/view_session*/
  view_geometry*/runtime_interaction 等）未在 worker 侧重跑，按资源治理留给 lead 统一验证。

## 6. 人工门禁清单（Narrator / UIA / 中文 IME，未完成）

### 6.1 通用 UIA/Narrator

1) 在 Windows 桌面运行使用 `ViewHost` 的页面（或 `ViewSession` 夹具）；启动讲述人（Win+Ctrl+Enter）或 UIA 客户端
   （Inspect.exe/Accessibility Insights 均可）。
2) 根窗口：名称为「格律应用」的 Window；静态 Text/Heading 节点名称完整；Button/CheckBox 等名称/角色/状态与界面一致。
3) 焦点：Tab/Shift+Tab 顺序与语义树一致；UIA Focus/Invoke/Toggle 与键盘 Enter/Space 效果相同；焦点在禁用目标上不可进入。
4) 关系：labelled_by/described_by/error_message/controls 指向的节点存在且名称正确；Tooltip 文本出现在触发者 description 中。
5) 模态：背景节点带不可达语义，后台 Invoke 被拒；Dialog 名称为标题、描述可读、Dismiss 等价 Esc，关闭后焦点归还触发者。
6) 集合/范围/值（已接线组件）：List/VirtualList 总项数与序号（UIA 1 起）、Slider 值/最小/最大/步长、TextInput 值/只读/无效。
7) 关闭读屏后窗口无残留焦点环/状态。

### 6.2 浮层专项（本任务）

- Popup（Menu/MenuItem）：打开后朗读菜单名与菜单项名；菜单项 bounds 落在浮层表面矩形内（宿主矩形 + 12dp 内边距）；
  背景按钮仍可达；按 Esc 或 UIA 对 Menu 发 Dismiss 关闭 Popup；关闭后菜单项从树消失而触发者按钮仍在。
- Modal（Dialog）：打开后 Dialog 名称=标题、描述=description、状态为模态；背景节点不可达且 UIA Invoke 被拒；
  初始焦点在内容首个可交互项；UIA Dismiss/Invoke 关闭按钮/Esc 关闭后背景恢复可达、焦点归还触发者。
- Tooltip：悬停/聚焦触发者在 UI 中显示提示文本；讲述人应在触发者 description 中朗读该文本；Tooltip 本身不出现在 Tab
  顺序，也不作为独立节点被朗读。
- Toast：`ToastSpec::info/success/warning` 公告按 polite、`danger` 按 assertive 播报，文本=消息正文；带动作/关闭按钮时
  `/` 可 Tab 到「动作标签」与「关闭通知」，UIA Invoke 与键盘 Enter 均触发同一消息/移除路径；连续新 Toast 只播报新公告。

### 6.3 中文输入法（中文 IME，人工）

| 场景 | 步骤 | 期望 |
| --- | --- | --- |
| 主树单行输入 | 聚焦单行 `TextInput`，切换系统中文输入法，输入拼音并选词提交 | 组合期间显示 preedit，不触发快捷键；提交后 `TextInputState.text()` 为中文，语义 `value` 更新；on_change 提交后发一条 |
| 主树多行输入 | 聚焦多行输入，输入中文并按 Enter 换行、再提交 | 换行保留；Enter 不触发 on_submit（多行规则）；`value` 含换行 |
| 只读/无效 | 将输入设为 read_only/invalid | 语义 `states.read_only`/`invalid` 正确；SetValue 对只读被拒；错误消息关联 error_message |
| 浮层内容内输入（待 m4-overlay-followup） | 在 Popup/Modal 内容中聚焦 TextInput 输入中文 | 文本可见且可提交；语义 value/描述与焦点映射正确；Esc 先结束组合再关浮层（按焦点/IME 规则） |
| SetValue/Focus 语义动作 | 对 TextInput 节点发 UIA SetValue/Focus | 值与选区更新、焦点进入；disabled/只读拒绝且不产生消息 |
| 取消组字 | 组合中按 Esc | 取消 preedit，不提交文本、不移交业务消息 |

（主树 TextInput 语义消费/SetValue/Focus 由 `m4-text-followup` 负责；浮层内容内输入由 `m4-overlay-followup` 负责；本表为
手动验收的统一记录模板。）
