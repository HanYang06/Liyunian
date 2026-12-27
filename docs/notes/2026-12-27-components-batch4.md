# 2026-12-27 M5 批 4 浮层与反馈（task-67 / m5-batch4）过程记录

> 过程与决策记录，2026-12-27。Timeline `tree=tree-d6410adbbe657be9`；任务板 `m5-batch4`（task-67），owner `theme-base`。worktree `D:/Project/Liyunian-worktrees/m5-batch4`，分支 `task/m5-batch4`，从 main `5264392`（M5 批 2 合并后）切出；任务期间 rebase 到 `integrate`（含批 3、runtime-uia、icon wiring、Image 组件、text wiring 等合并；最终基点为 `094b67f`）。任务期间流程改为 lead 管控集成分支 `integrate`：同步只 `git rebase integrate`、不 merge；回报前只跑基本检查（fmt + cargo check 或本 crate clippy），全套测试/trybuild/真实窗口全量/workspace 由 lead 收口统一跑；worker 不合并、不 commit 到 integrate/main。写作用域：`gelv/components/src/{tooltip.rs,popover.rs,menu.rs,dialog.rs,toast.rs,spinner.rs,progress.rs,lib.rs}`、`gelv/components/tests/*`（component_api_samples/component_tokens/api_surface/compile_fail/新 component_behavior_batch4 与 ui 样例）、`gelv/components/README.md`、本记录。未改 `gelv/ui/src`、运行时/adapter/testing、其它 lane 文件、根 Cargo/AGENTS/roadmap/todo、既有基线；未新增依赖。

## 1. 交付

- **`src/tooltip.rs`**：`Tooltip<M>` — `new(trigger, text)`；`Into<Element<M>>` 映射 `gelv_ui::Tooltip`（可见性瞬态、hover 延迟/键盘焦点/Esc/离开失焦隐藏/不抢焦点/不可交互由原语与运行时）；空文本静态诊断来自原语「Tooltip 提示文本不能为空」。
- **`src/popover.rs`**：`Popover<M>` — `new(trigger)` + `open(bool)`（默认 false）+ `content(impl Into<Element<M>>)`（必填；缺 content 静态诊断「Popover 缺少内容」）+ `placement(OverlayPlacement)` + `dismiss_on_outside_press(bool)`（默认 true）+ `focus_content(bool)`（默认 false）+ `on_open_change` + `on_dismiss`；`Into` 映射 `Popup` 并透传各参数。
- **`src/menu.rs`**：`MenuItem<K>`（`new(key,label)`/`icon(IconName)`/`shortcut(impl Into<String>)`/`disabled(bool)`）、`MenuEntry<K>`（`#[non_exhaustive]`：`Item`/`Separator` + `item`/`separator` + `From<MenuItem<K>>`）、`Menu<K, M: Clone + 'static>`（`K: Clone + Eq + 'static`；`new(trigger)`/`open`/`items`/`placement`/`on_select`/`on_open_change`/`on_dismiss`）。诊断常量：`Menu 缺少菜单项`、`MenuItem 缺少标签（可访问名称来源）`、`Menu 菜单项 key 不能为空`（仅 `&'static str`/`String` 经 `Any` 判定）、`Menu 菜单项 key 重复：第 i 项与第 j 项`（按 Item 序号，K 无 Debug 约束）。面板 `FocusScope`（`Role::Menu`、`roving(RovingFocus::new(Vertical, OnConfirm).wrap(true).home_end(true).typeahead(true))`、`trap(false)`、`semantic_id("menu")`）；项 `Pressable`（`Role::MenuItem`、名称=标签、`disabled`、`focusable(!disabled)`、`on_press_with` 仅启用且设 `on_select` 时发一次 `on_select(key.clone())`）；`Separator` 为 1dp 装饰线（宽 `space.8`、色 `border.subtle`、不聚焦）；项内容 Frame 行（min-height `size.control.*`、gap `space.3`、padding_x `space.2`、radius `radius.3`、hover/pressed 用语义 state 色、可选装饰 `IconGlyph` Sm Secondary/Disabled、`Text::body` 标签、可选 `Text::caption` 快捷键 Muted）。
- **`src/dialog.rs`**：`DialogSize`（`#[non_exhaustive]`，`Sm`/`Md`(默认)/`Lg`；宽度 = 3/4/5 × `space.10` = 288/384/480dp，受安全区约束；无专用 `dialog.width` token，见决定）+ `Dialog<M>`（`new(title)`/`open`/`description`/`body`/`actions(impl IntoIterator<Item = impl Into<Element<M>>>)`/`size`/`show_close_button`/`dismiss_on_escape`/`dismiss_on_outside_press`/`on_open_change`/`on_dismiss`）。空标题诊断「Dialog 标题不能为空（可访问名称来源）」。内容 `Frame::column` gap `space.3` + 零高宽度标尺（cells × `space.10` 的 `Box` 行）+ 标题行（`Text::title` + 可选关闭 `Pressable`：名称「关闭」、`HIT_MIN` 方形、`IconGlyph::Close` Sm Secondary、radius `radius.3`、`semantic_id("close")`）+ 可选 `description`（`Text::body` Secondary wrap Word）+ 可选 body + 可选 actions 行（`HStack` gap `space.2` align Center，Hug）。`Into` 映射 `Modal::new(title, content)` 并转发选项；关闭按钮点击消息在 `Into` 内按关闭协议解析（`on_dismiss(CloseButton)` 优先否则 `on_open_change(false)`）。
- **`src/toast.rs`**：`Toast<M>` — `info/success/warning/danger(message)` → `ToastTone::{Info,Success,Warning,Danger}`；`action(label, message)` 单槽位（后设覆盖先设）；`dismissible(bool)`（默认 false）；`validate() -> Result<(), UiError>`（「Toast 消息不能为空」「Toast 动作标签不能为空（可访问名称来源）」）；本地 `impl<M: Clone + 'static> IntoToastSpec<M> for Toast<M>` 映射 `ToastSpec::new(tone, message).action(...).dismissible(...)`。`ToastHost<M>` — `new(state: ToastHostState<M>)` + `on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)` 包装 `gelv_ui::ToastHost`。
- **`src/spinner.rs`**：`StatusTone`（`#[non_exhaustive]`：Neutral/Accent(默认)/Success/Warning/Danger）+ crate 内 `tone_color` → `text.secondary/accent.default/success.default/warning.default/danger.default`；`Spinner` — `new(name: impl Into<AccessibleName>)`（空/空白按 AccessibleName 规则 panic）+ `size(ControlSize)`（默认 Md；直径 = `size.icon.*` 16/20/24dp）+ `tone(StatusTone)`；`FocusScope`（`Role::Progress`、名称、`trap(false)`）包裹圆环 `Frame`（固定边长、居中、`radius.full`、`border(tone, border.2)`）+ 中心点 `Box`（`space.2` 4dp 圆点、语气色）。
- **`src/progress.rs`**：`Progress` — `new(name: impl Into<AccessibleName>)` + `value(f64)`（`0.0..=1.0` 归一化，NaN→0、越界夹取）+ `indeterminate(bool)` + `label(impl Into<String>)`（可见 `Text::label` Secondary，同时覆盖可访问名称）+ `size(ControlSize)`（轨道厚 Sm/Md/Lg = `space.1/space.2/space.3` = 2/4/8dp）+ `tone(StatusTone)`；`FocusScope`（`Role::Progress`、名称、`trap(false)`）包裹 `Frame::column` gap `space.1`：可选标签 + 轨道 `Frame` 行（宽 `FillWeight::ONE`、高尺寸 token、`radius.full`、`bg.subtle`）+ 段 `Box`（水平 `FillWeight` 权重、高 `FillWeight::ONE`、`radius.full`；填充段语气色）。确定模式：0 无填充段、≥100 单段 (1)、其它 (filled, 100-filled)；不定模式静态 (1, true)/(2, false) 两段。
- **`src/lib.rs`**：新增 7 个私有模块与根重导出 `Tooltip`/`Popover`/`Menu`/`MenuItem`/`MenuEntry`/`Dialog`/`DialogSize`/`Toast`/`ToastHost`/`Spinner`/`Progress`/`StatusTone`；从 `gelv_ui` 重导出页面共享类型 `DismissReason`/`OverlayPlacement`/`OverlaySide`/`OverlayAlign`/`ToastEndReason`/`ToastId`/`ToastHostState`/`ToastTone`；不重导出 `gelv_ui` 的 `Tooltip`/`Popup`/`Modal`/`ToastHost` 原语名（与组件同名，避免遮蔽/歧义）。
- **测试**：`tests/component_api_samples.rs` 增批 4 样例（组合视图 + 契约样例三删除确认框：`Dialog::new("删除这封邮件？").open(...).size(DialogSize::Sm).dismiss_on_outside_press(false).body(Text::body("删除后无法恢复。")).actions([取消/删除 loading+disabled]).on_open_change(...).on_dismiss(...)`）与错误表（Tooltip 空文本、Popover 缺内容、Menu 缺项/仅分隔线/空标签/空 `&'static str` 与 `String` key/重复 key、Dialog 空/空白标题、Toast 空消息/空白消息/空动作标签、Spinner/Progress 空名称 panic）以及全属性合法组合；`tests/component_tokens.rs` 增 `batch4_components_construct_and_validate_in_every_profile`（四主题下 `space.10`=96dp、Spinner/Progress 语气/轨道 token 可解析、全位置/尺寸/语气/属性构造 + `validate()`、`DialogSize::default()==Md`、`Toast::validate()`）；`tests/api_surface.rs` 扩 `PUBLIC_FILES`(21)/`STYLE_SURFACE_FILES`(18)/导出快照(63 名字)/白名单；`tests/compile_fail.rs` 增 `fail_batch4_raw_style.rs`（26 条：Dialog/Tooltip/Popover/Menu/MenuEntry/MenuItem/Toast/ToastHost/Spinner/Progress 的裸背景/裸尺寸/裸 gap/字符串 tone/错误类型/不存在入口）与 `pass_batch4_public_api.rs`（批 4 调用形状 + 样例三）；新 `tests/component_behavior_batch4.rs`（真实窗口，1 项）。
- **文档**：`gelv/components/README.md` 增批 4 组件表/决定/守卫测试/限制与待接；本记录。

## 2. 决定

- **打开消息与触发器归属**：`on_open_change(true)` 一律由页面在触发器 `on_press`/状态更新中发出并把 `open` 写回；组件不代发、不改触发者。Popover/Menu 的 trigger 为页面提供的元素（Menu 要求带自身 `on_press` 的按钮）；Dialog 的打开由页面触发者驱动；关闭请求由浮层运行时按唯一消息协议发出，组件只转发 `on_open_change`/`on_dismiss`。`on_dismiss` 设了只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`（Popover/Dialog 由原语/运行时保证；Dialog 关闭按钮在组件 `Into` 内按同一协议算好消息）。
- **Dialog 宽度档**：106 个 token 无 `dialog.width` 角色；`DialogSize` 宽度用 `space.10`（96dp）的 3/4/5 倍（Sm 288 / Md 384 / Lg 480dp）。真实窗口 overlay rect 实测宽度 = 档宽 + 浮层内边距 24dp（Sm 312 / Md 408 / Lg 504dp），安全区居中。若后续主题新增宽度角色再切换并更新测试/README。
- **Dialog 布局**：内容 `Frame::column` Hug + 零高宽度标尺撑开宽度；actions 行 Hug 左对齐（不加 `Fill`，避免 Hug 容器把 Fill 当安全区全宽）；关闭按钮由组件壳渲染 `Pressable` 并同时把 `show_close_button` 透传给 `UiModal`（原语保留该字段；当前原语不自行渲染按钮）。
- **Menu**：面板 roving 采用 `(Vertical, OnConfirm) + wrap(true) + home_end(true) + typeahead(true)`、`trap(false)`；项 `Pressable(Role::MenuItem)` 名称=标签（可见 `Text::body` 另绘，语义去重待 runtime-uia/语义树接线核对）；禁用项 `focusable(false)`、不注册 `on_press_with`；空 key 仅字符串类型可静态判定，其它 K 由数据侧保证；重复 key 诊断按 Item 序号（K 无 Debug 约束）。触发器 expanded/controls 语义未注入（原语无语义状态入口）。
- **Toast→ToastSpec**：在本地 crate 对本地 `Toast<M>` 实现 `gelv_ui::overlays::IntoToastSpec<M>`（无孤儿规则问题；`ToastSpec` 为 `gelv_ui` 类型、trait 也在 `gelv_ui`，实现类型是本地 `Toast<M>`），内部调用 `ToastSpec::new(tone, message)` + `.action` + `.dismissible`；页面也可直接传 `ToastSpec`。`Toast` 不是元素节点、`ToastHostState` 无内容读取，空消息无法进 `Element::validate()`，故提供 `Toast::validate()` 由页面投递前调用（不改 `gelv_ui`）。
- **Spinner/Progress 静态视觉**：不建全局计时器/不改运行时；Spinner 静态圆环+中心点（减少动态效果下可辨）；Progress 不定模式静态 1:2 两段（约 1/3 强调段）。动画（Spinner 旋转、Progress 不定循环与确定值过渡）待动效运行时/受控帧接点（`MotionContext` 或运行时状态层类似机制）。尺寸用既有 token：Spinner 直径 `size.icon.*`、Progress 轨道厚 `space.1/2/3`（2/4/8dp）；中心点 `space.2`=4dp。
- **重导出/守卫**：新增 20 个根名字（`Tooltip`/`Popover`/`Menu`/`MenuItem`/`MenuEntry`/`Dialog`/`DialogSize`/`Toast`/`ToastHost`/`ToastHostState`/`ToastId`/`ToastEndReason`/`ToastTone`/`Spinner`/`Progress`/`StatusTone`/`DismissReason`/`OverlayPlacement`/`OverlaySide`/`OverlayAlign`），快照 43→63；`STYLE_SURFACE_FILES` 白名单新增 `K`/`OverlayPlacement`/`DismissReason`/`DialogSize`/`StatusTone`/`MenuEntry`/`MenuItem`/`ToastHostState`/`ToastId`/`ToastEndReason`/`Toast`/`Result`/`UiError` 与 `f64`；`public_signatures_never_expose_bare_style_values` 对 `progress.rs::value` 的 `f64` 显式豁免并注明（归一化进度值域是数据语义，非样式量）。组件不依赖 gpui。
- **组件不重复表面壳**：Popup/Modal/Tooltip/Toast 的基本外观（`elevation.modal` 配对 `bg.modal` / `elevation.overlay` 配对 `bg.overlay`、圆角、内边距、遮罩、阴影）由运行时适配层绘制；组件只提供触发者/内容/标题/描述等槽位，避免双层表面。

## 3. 测试与自测（记录）

- 组件相关测试（在本地 worktree 运行，供 lead 收口复核；新流程下回报前只保留 fmt + clippy 基本检查；以下含此前按旧流程跑过的全套组件测试记录与最终 rebase 后的定向复跑）：
  - 最终基点：`integrate` `094b67f`（含批 3、runtime-uia、icon wiring、Image 组件、text wiring 等合并；batch4 分支在其上线性重放）。
  - 最终 `cargo fmt --all -- --check`：通过（最终提交前已重新 fmt 并复核）。
  - 最终 `cargo clippy -p gelv-components -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过。
  - 最终 `cargo test -p gelv-components --test api_surface --test component_tokens --test component_api_samples --locked`：通过（component_api_samples 11 passed；component_tokens 8 passed；api_surface 5 passed）。
  - 最终 `cargo test -p gelv-ui --test api_surface --locked`：20 passed（含 interaction.rs 公开面/守卫，FocusScope 新方法未破坏守卫）。
  - 最终 `cargo test -p gelv-components --test component_behavior_batch2 --locked`：1 passed（约 28s；此前在 integrate 上因 RadioGroup error_message 缺 invalid 失败，见 §4b，修复后通过）。
  - 最终 `cargo test -p gelv-components --test component_behavior_batch4 --locked`：1 passed（约 53.5s）。
  - `cargo test -p gelv-components --test compile_fail --locked`（在更早基点上以 `TRYBUILD=overwrite` 生成 `fail_batch4_raw_style.stderr` 后复跑）：1 passed（7 个样例全通过）；**最终 rebase 后未复跑 trybuild**（按新流程由 lead 收口统一跑；`compile_fail.rs` 合并了解析后的批 3/Image/批 4 样例清单，`fail_batch4_raw_style.stderr` 由当前组件代码生成，本批源码在其后未变）。
  - `gelv-ui` 语义单测定向过滤 `cargo test -p gelv-ui --lib semantics_runtime --locked`：16 passed（在 9bc6859 基点；最终基点未复跑）。
- `component_behavior_batch4` 覆盖（真实窗口 `ViewSession` + 运行时浮层接线 B；`ReducedMotion::Full`、`UiScale::ONE`、`ManualClock`、`repository_theme(Light)`）：
  - 根 HStack：background/spacer/Tooltip(按钮触发)/Popover(按钮触发)/Dialog/ToastHost/Spinner/Progress，几何路径 `/2/0`、`/3/0`、`/6/c`、`/6/c/0`、`/7/c/0`、`/7/c/0/0..1`；浮层键 `root/2`、`root/3`、`root/4`、`toast-item:N`。
  - Spinner Md：环 20dp（边框 2dp 强调色、中心点 4dp 强调色、环内画布）；Progress Md：轨道 4dp、Fill 剩余宽度、0.5 值等宽两段、25% 强调填充/75% `bg.subtle`。
  - Tooltip：悬停 399ms 未显示、+1ms 登记、+150ms 表面 `bg.overlay` 与文本墨迹、位于触发者下方 4dp 且底部居中对齐；Esc 立即隐藏且不产生消息；离开后重新悬停再显示、离开立即隐藏（每次尝试核对延迟；真实桌面指针事件可能清掉合成悬停时最多重试 6 次）。
  - Popover：打开首帧不可见 → 150ms 表面/矩形（Bottom/Start 定位 (112,36)）→ 外部点击发唯一 `popover-dismiss:outside-press`（父层 open=false、Closing 仍绘制、100ms 后移除、恢复画布）；切换无 `on_dismiss` 后重开 → 外部点击发 `popover-open:false`（不额外发 `popover-dismiss`）。
  - Dialog：Sm 宽度 312dp 且安全区居中、表面 `bg.modal`、遮罩 sRGB source-over；Esc → `dialog-dismiss:escape` 唯一消息、Closing 仍绘制、100ms 移除、无浮层；无 `on_dismiss` 时 Esc → `dialog-open:false`；Md 408dp：`dismiss_on_outside_press=false` 时遮罩点击无消息且保持打开、Esc 关闭；关闭后改为允许并重开 → 遮罩点击 `dialog-dismiss:outside-press`；Lg 504dp 且宽度档递增、Esc 关闭；全部移除后无浮层。
  - ToastHost：push 动作+关闭 Toast（id 1）150ms 进场、bottom-end 安全区 16dp、表面 `bg.overlay` 与墨迹；点动作中心（左 12+64×28 区域）→ 立即 `toast-action:undo`、退场 150ms 后 `toast-removed:1:action-triggered` 且动作消息在前；可关闭 Toast（id 2）点关闭中心（右上 24×24）→ 150ms 后 `toast-removed:2:dismissed`、不触发动作消息；普通 Toast（id 3）150ms 进场 → 再 3.8s 仍可见、+100ms 退场仍绘制、+150ms `toast-removed:3:timeout`；`clear()`（id 4）立即 `toast-removed:4:host-cleared` 且无浮层、恢复画布。

## 4. 缺口与接点（待 m4-overlays-content / 图标 / 语义树合入后验收）

- **浮层内容交互 hook（m4-overlays-content 未合入）**：`OverlayLowerHook::permissive` 目前只把 Popup/Tooltip 降为触发者、Modal/ToastHost 降为零占位盒；浮层内容子树含 `Pressable`/`FocusScope`/`TextInput`/`Scroll` 时 lowering 报「未知节点类别」。故当前真实窗口**未覆盖**：
  1. **Dialog**：actions 按钮点击（取消/删除 → 各自 `on_press`，loading/disabled 不重复提交且不销毁焦点）、关闭按钮（`Pressable` 名称「关闭」→ `on_dismiss(CloseButton)` 或 `on_open_change(false)` 唯一消息）、初始焦点（第一个可交互项，如「取消」）、Tab 焦点陷阱循环、关闭后归还触发者、长内容滚动（`ScrollArea` 包 body）。
  2. **Menu**：打开（触发者点击由页面切 `open`）→ 面板项渲染；项点击/Enter/Space → `on_select(key)` 一次（禁用项跳过）；上下键 roving（wrap、Home/End）、首字符 typeahead；Esc/外部点击关闭协议与焦点归还；触发器 expanded/controls 语义。
  3. **Popover**：`focus_content(true)` 初始焦点进入内容、内容内交互、Esc/外部点击关闭后焦点归还触发者；触发器 expanded/controls 语义。
  4. **Toast**：动作/关闭按钮指针命中已由运行时覆盖并有行为测试；Toast 内焦点/Tab 顺序（先动作后关闭通知）、Toast 内 Esc → Dismissed、悬停/焦点/失活暂停已由运行时测试覆盖；无障碍 live 等级（danger assertive）与文案播报待语义/UIA 验收。
  5. **语义树**：Tooltip 文本作为触发者 description（原语/运行时语义层补；组件不做）；Menu/menuitem 名称与角色去重；Dialog role/dialog/modal、名称=标题、描述关系；Progress role 名称/value/min/max/now（`FocusScope` 目前无值/范围语义入口）；Toast live。
  6. **IconGlyph 绘制**：integrate 现已合入 icon-wiring（`755c17b`：IconGlyph 运行时矢量绘制与信息性图标语义）与 Image 组件；Menu 项前置图标与 Dialog 关闭图标由运行时真实绘制，本批行为测试不核对图标像素（只核对组件几何、表面与文本墨迹）。
- **Tooltip 触发器名称**：`Tooltip::new(trigger, text)` 只包装通用 `Element<M>`，组件无法读取触发者可访问名称，也无法在 `validate()` 要求「触发器必须有名称」；需在语义树/验收核对。
- **Dialog 打开期间改关闭策略**：`dismiss_on_escape`/`dismiss_on_outside_press` 在浮层打开时由运行时捕获（`complete_open`），打开期间只更新声明、宿主条目策略不变；需关闭重开后生效（行为测试 D3/D3b 按先关后改验证）。组件属性仍由父层传回；若运行时后续支持热更新，可在验收时加一条。
- **Menu 空 key 判定**：仅 `&'static str`/`String` 可静态判定为空；其它 K 类型由数据侧保证（不要求 Debug/Display）。重复 key 用 Item 序号定位。
- **Toast 空消息静态校验**：`Toast` 非元素节点、`ToastHostState` 无待处理内容读取，`Element::validate()` 无法覆盖；本批以 `Toast::validate()` 供页面投递前调用；若需静态校验进 `gelv_ui` 的 `ToastSpec`/`push`，由 gelv_ui 侧补。
- **Spinner/Progress 动画与语义值**：动画未接（静态视觉 + 减少动态效果可辨）；`Role::Progress` 当前只挂 role + 名称；value/min/max/valuenow（progressbar 语义）待 `FocusScope` 能力或语义桥接。Spinner 名称来自 `AccessibleName`；Progress `label` 文本同时作为可访问名称。
- **真实窗口悬停测试环境波动**：见 §3；批 4 行为测试内置重试，每次重试仍完整核对 399/400/150ms 时序，不改变组件代码。
- **未运行全套/workspace**：按新流程，最终仅 fmt + clippy 基本检查回报；完整 `cargo test`/trybuild/真实窗口由 lead 收口统一运行。

## 4b. 随访修复：RadioGroup 组级 invalid 语义（lead 指派，同一分支）

- **背景**：集成分支合入 runtime-uia（语义树运行时构建/关系校验）后，`component_behavior_batch2` 在干净 worktree 上失败：`语义关系 error_message 要求节点 window/group-1/group 的 invalid 状态为 true（错误消息与 invalid 必须同时成立）`。来源：批 2 的 RadioGroup 组 `FocusScope` 声明了 `error_message("error")` 但 `FocusScope` 没有 invalid 状态入口（`let _ = invalid;` 丢弃了 invalid），此前语义快照为 `None` 未暴露。
- **修复**（按 lead 指示在本分支顺手修，超出原写作用域但经 lead 明确授权）：
  - `gelv/ui/src/interaction.rs`：`FocusScope`/`FocusScopeNode` 新增私有字段 `required/invalid/disabled` 与公开链式方法 `required(bool)`/`invalid(bool)`/`disabled(bool)`（只写入语义状态，不改变焦点/roving/键盘行为；组内各项禁用仍由组件逐项 `Pressable::disabled`/`focusable(false)` 负责）；`FocusScopeNode::semantics()` 把三者写入 `ScopeSemantics.states`（`modal = trap`、`live` 仍来自语义附着）；`ScopeSemantics` 文档同步。未改 `gelv_ui` 其它公开名字/导出快照。
  - `gelv/components/src/radio_group.rs`：组 `FocusScope` 增 `.required(props.required).invalid(invalid).disabled(props.disabled)`；`invalid = props.is_invalid()`（= `effective_error().is_some()`，禁用时 effective_error 为 None → invalid=false），与 `if active_error { group.error_message("error") }` 成对成立；移除 `let _ = invalid;`。
  - `gelv/components/README.md`：更新「required/invalid/disabled 语义状态」限制条目（Pressable/TextInput/FocusScope 各自可用状态；required 目前仅 FocusScope 组级）。
- **验证**（见 §3 末尾记录）：最终 rebase 到 `integrate` `094b67f` 后，`cargo fmt --all -- --check`、`cargo clippy -p gelv-components -p gelv-ui --all-targets --all-features --locked -- -D warnings` 通过；`gelv-ui` `api_surface` 20 passed、`semantics_runtime` 过滤单测 16 passed（更早基点）；`component_behavior_batch2`（此前失败项）1 passed（约 28s）；`component_behavior_batch4` 1 passed（约 53.5s）；`component_api_samples` 11 passed、`component_tokens` 8 passed、`api_surface` 5 passed。
- **测试**：未新增专门断言语义树的组件测试（`ViewSession` 语义快照/组件级语义验收按 lead 收口节奏）；`component_behavior_batch2` 原断言无需修改即可通过（失败发生在挂载/语义构建阶段，修复后不再触发）；如需更细的组级状态断言（required/invalid/disabled 的 `States`）可在 `gelv-ui` 语义单测/后续验收补。

## 5. lead 收口时可复核的命令

```powershell
cargo fmt --all -- --check
cargo clippy -p gelv-components --all-targets --all-features --locked -- -D warnings
cargo test -p gelv-components --lib --test component_api_samples --test component_tokens --test api_surface --test compile_fail --test component_behavior_batch4 --locked
```

（真实窗口测试依赖 Windows 交互桌面；`component_behavior_batch4` 约 54s；若真实指针事件频繁打断 Tooltip 悬停，测试会重试，仍持续失败时单独重跑。）
