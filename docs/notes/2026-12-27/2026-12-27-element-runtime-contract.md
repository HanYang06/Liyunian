
# M4 元素树与组件运行时契约：Element<M>、视图宿主、消息分发与实现拆分

> 过程/决策记录，2026-12-27。任务板 `task-35`；Timeline `tree-d6410adbbe657be9 / m4-element-runtime`。分支 `task/m4-runtime-contract`，worktree `D:/Project/Liyunian-worktrees/m4-runtime-contract`，从 main `5e05563` 切出；撰写时 `git merge main` 到 `e796e98`（文本适配层与 roadmap M4 第 11 步）；lead 审查后按指示再次 `git merge main` 到 `6b6b05a`（排版层合入）并完成裁定修订（§6）。本记录只改文档（`docs/notes/` 与 `docs/design/liyunian-gelv/`：新增 `component-runtime.md`、更新其 `README.md` 索引与 `component-api.md` 链接，并修正 `2026-12-26-component-api-contract.md` 的 `From`/`Into` 与 `Text` 调项表述），不改代码、Cargo 与主题；无需跑 cargo。
>
> 2026-12-27 API 审计（[2026-12-27-api-audit.md](2026-12-27-api-audit.md)）对照 `integrate` 实现追加 §8「实现落地核对与已裁定偏差」，记录落地后的公开形状与新增原语；与 §1–§7 冲突处以 §8 为准。
>
> 关联设计：新增 [component-runtime.md](../../design/liyunian-gelv/component-runtime.md)；[component-api.md](../../design/liyunian-gelv/component-api.md)、[ui-foundation.md](../../design/liyunian-gelv/ui-foundation.md)、[engineering-foundation.md](../../design/liyunian-gelv/engineering-foundation.md)、[kernel-components.md](../../design/liyunian-gelv/kernel-components.md)、[focus-keyboard.md](../../design/liyunian-gelv/focus-keyboard.md)、[accessibility.md](../../design/liyunian-gelv/accessibility.md)、[overlays.md](../../design/liyunian-gelv/overlays.md)、[scrolling.md](../../design/liyunian-gelv/scrolling.md)、[text-input.md](../../design/liyunian-gelv/text-input.md)、[typography.md](../../design/liyunian-gelv/typography.md)、[box-model.md](../../design/liyunian-gelv/box-model.md)、[layout-responsive.md](../../design/liyunian-gelv/layout-responsive.md)、[motion.md](../../design/liyunian-gelv/motion.md)、[color-surfaces.md](../../design/liyunian-gelv/color-surfaces.md)、[toast.md](../../design/liyunian-gelv/toast.md)、[field-framework.md](../../design/liyunian-gelv/field-framework.md)；前置契约：[2026-12-26-component-api-contract.md](../2026-12-26/2026-12-26-component-api-contract.md)；M4 交接：[2026-12-26-base-selection.md](../2026-12-26/2026-12-26-base-selection.md) §6。

## 1. 结论摘要

本任务冻结组件运行时的设计契约，并把条款落到新的设计文档 [component-runtime.md](../../design/liyunian-gelv/component-runtime.md)：`Element<M>` 的公开形状与私有节点模型、M5 组件如何用 `gelv_ui` 公开原语构造交互节点、事件 → 消息 → 更新 → 重建流程、`ViewHost<S, M>` / `MessageSender<M>` 入口、帧调度、渲染与子系统接线、实现任务拆分。核心决定：

1. **`Element<M>` 是不透明的拥有型元素描述**（`M: Clone + 'static`、无生命周期），节点种类是 `gelv_ui` 私有实现；M4 原语各贡献节点类别，**M5 组件不新增节点种类**，而是把自身展开为 `gelv_ui` 公开原语的组合，并在组件自己的 `Into<Element<M>>` 里完成校验与语义属性。
2. **交互原语公开给组件层**：`Pressable<M>`（命中/悬停/按下/焦点可见/禁用/加载/激活/语义 + 由 `InteractionState` 驱动的视觉闭包）、`FocusScope<M>` + `RovingFocus`（焦点组/roving/陷阱/归还/组语义）、`TextInput<M>`（文本输入接线，`TextArea`/`TextField` 在其外包字段框架）、浮层原语、布局/滚动/分隔/`Adaptive`/`Text`/图像原语；语义 id、作用域与关系可在任意 `Element<M>` 上附着（相对 `SemanticId`，运行时按作用域路径加前缀）。
3. **事件 → 消息 → 更新 → 重建**：回调同步返回 `M` 入队；一批消息按 FIFO 交给 `update(&mut S, M, &MessageSender<M>)`；每批结束调用一次 `view(&S)`、校验并挂载；一帧内可处理多批但只布局绘制一次；`update` 内新投递的消息进入下一批；每帧消息处理有上限。异步由应用通过克隆的 `MessageSender<M>` 回投，运行时没有执行器、没有命令类型。
4. **入口**：保留 `Host::new(theme, Box)` 的静态 Box 场景宿主；新增 `ViewHost<S, M>::new(theme, state, view, update)` + `with_app_scale/with_reduced_motion/with_clock/run`。主题在创建宿主时固定；`UiScale` 由系统 DPI × 应用缩放求出，DPI 变化用 `UiScale::recompute` 整窗重建；第一版单窗口。
5. **帧调度**：空闲不请求帧；只有输入/消息/活动过渡/计时器/尺寸或 DPI 变化/解码完成/异步唤醒才请求帧；过渡与计时器都用注入 `Clock`，`TransitionRuntime` 的 `is_idle`/`next_deadline` 接入调度。
6. **重建保持**：父层句柄（`TextInputState`/`ScrollState`/`VirtualListState`/`SplitState`/`ToastHostState`）按句柄身份、虚拟列表项按稳定 key、其余按路径身份对齐短暂状态与焦点；`Adaptive`/`Tabs` 只挂选中分支；未选分支与回收项不绑定、不布局、不命中、不进语义；失效回调不送达；虚拟列表只对被实现索引调用项构建闭包并固定活动/焦点/组字项。
7. **修正既有契约的一处措辞**：组件契约 §3.2 写“所有组件实现 `From<X> for Element<M>`”，在跨 crate 的 `gelv_components` 里不成立（孤儿规则）；冻结为 `gelv_ui` 内部用 `From`、`gelv_components` 用 `Into<Element<M>>`，槽位只约束 `impl Into<Element<M>>`，页面写法不变。已修 component-api-contract 记录（§3.2、§5、§7.3、§3.8、§10）。

## 2. 现状核对

### 2.1 main 上的事实（`5e05563` 切出，`e796e98` 合并后）

- `gelv/ui` 公开 API（README §10 与 `src/lib.rs`）：`Box`/`SizeRule`/`FillWeight`/`Margin`/`LeafMeasure`/`Constraints`/`MeasureResult`/`IntrinsicSize`/`Overflow`/`BoxGeometry`/`LaidOutBox`（`hit_test`）、`tokens`（106 个）、`Theme`、`Host`（`Host::new(theme, Box)`、`with_app_scale`、`run`）、`UiScale`（含 `recompute`）、`geometry::{Point, Size, Rect}`、`time::{Clock, SystemClock, ManualClock}`、`motion::*`（`TransitionRuntime`、`is_idle`、`next_deadline`、`ReducedMotion`、`StandardTransition` 等）、`UiError`（有 `message()`/`Display`，构造器仍为 `pub(crate)`）、`testing`（`render_cases`、`render_text_cases`、`run_input_script`、`run_hold`、`InputScript`/`InputStep`、`CapturedImage`、`GeometryReport` 等）；排版层已合入（`6b6b05a`）：公开 `Text`、`TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`（按 lead 裁定命名，§6.1 第 2 条；`Text` 构造器 `impl Into<String>`、不提供装饰性隐藏；`Text → Element<M>` 由 `m4-element` 提供）。
- `e796e98` 合入的文本适配层：`contract::Node` 现有 `Box(Box<LaidOutBox>)` 与 `Text(TextNode)` 两个变体（`TextNode` 持 `ShapeRequest`/位置/裁剪）；`adapter/text.rs` 按显式字体族/字重/字号塑形测量；`UiRoot` 目前是“`RootState { theme, ui_scale, scene }` + 独立 `text` 通道”，`render` 里只画 Box/Text；`testing::render_text_cases` 是独立文本通道的测试入口。`Node::Text` 目前不参与 Box 子项排布（待排版层接入）。
- 内部契约 `contract/mod.rs`：`RenderContext`/`LayoutContext`/`Node`/`Response`（最小占位）。`Node` 当前没有元素树、交互、焦点、语义、浮层等节点类别。
- `api_surface` 守卫：导出清单快照写死公开模块/根重导出；`FORBIDDEN_BASE_IDENTIFIERS` 含 `Element`、`App`、`Context`、`Render`、`Window`、`FocusHandle`、`MouseButton`、`Keystroke` 等 34 个标识符，按标识符精确匹配扫描公共文件——**公开 `Element` 类型会触发该守卫**，实现 `m4-element` 时按 lead 裁定处理（§6.1 第 1 条：为本地的 `Element` 豁免裸标识符检查/从禁止清单移除，保留 `gpui`/`gpui_platform`/`IntoElement`/`AnyElement`/`Styled`/`Stateful`/`ElementId` 等底座类型禁令与导出快照/私有模块检查，并加测试）；`PUBLIC_FILES` / `STYLE_SURFACE_FILES` / 根重导出快照都要随新公开模块更新。
- 任务板已合入 main：`task-23` 适配层首段、`task-25` 颜色/度量、`task-26` Box 核心、`task-30` 动效、`task-31` 组件 API 契约、`task-27` 文本输入内核（记录标注未接线）、`task-29` 文本适配层、`task-28` 排版核心（`6b6b05a`，命名对齐按 lead 裁定 §6.1 第 2 条）；`task-32` 语义模型（名字冻结，分支按 lead 安排合入 main）；`task-33`/`task-34` 进行中。
- roadmap `e796e98` 已增加 M4 第 11 步“元素树与组件运行时”，指向 `docs/notes/` 的运行时记录与对应设计条款；`docs/todo.md` 也已有“元素树与组件运行时”待办（运行时契约先行）。设计文档共 25 份，新增 `component-runtime.md` 后应为 26 份，需 lead 同步 `AGENTS.md`/`roadmap.md` 的计数。

### 2.2 未合入分支的 WIP（撰写时读到；仅供对齐，以合入时为准）

| 分支 / 任务 | 撰写时 HEAD | 读到的公开名字/情况 | 与本契约的对齐点 |
| --- | --- | --- | --- |
| `m4-typography`（`task-28`） | 已合入 main `6b6b05a` | `typography.rs`：`Text`、`TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`、`FontCatalog`/`TextLayout` 等；命名对齐（`TextWrap`、构造器 `impl Into<String>`）按 lead 裁定（§6.1 第 2 条） | `TextRole` 保留并公开；`Text` 不提供装饰性隐藏（那是 Image/Icon 的语义）；`Text → Element<M>` 的转换由 `m4-element` 提供 |
| `m4-text-input`（`task-27`） | `3f8fb23` | `text_input.rs`：`TextInputModel`（纯值/`&mut self`）已改名完成；`EditCommand`/`EditOutcome`/`Selection`/`Composition` 等；**尚无共享句柄 `TextInputState` 与 `TextInput` 原语** | 契约：`TextInputModel` 内核、`TextInputState` 共享句柄包装它、`TextInput` 交互原语——由 `m4-text-wiring` 接线任务交付 |
| `m4-semantics`（`task-32`） | 分支 `1abc06d`（名字已冻结；按 lead 安排合入 main） | `semantics.rs`：`NodeId`、`Role`、`Action`、`ToggleState`、`Live`、`States`、`Relation`、`PixelBounds`、`Collection`、`RangeValue`、`Node`、`TreeBuilder`（`add`/`focus`/`inert`/`build`）、`SemanticTree`（`snapshot`/`dispatch`）、`Snapshot`、`ActionRequest`/`ActionValue`/`ActionOutcome`/`ActionHandler`、`SemanticError` | 名字确认冻结、无需改名（§6.1 第 3 条）；`m4-element`/`m4-uia`/`m4-host-runtime` 直接按这些名字引用 |
| `m4-text-adapter`（`task-29`） | `68d3358`（已合入 main `e796e98`） | `contract::Node::Text`、`adapter/text.rs`、`TextShaper`、`testing::render_text_cases` | 元素树的文本节点将复用该塑形/绘制路径；文本通道需接入 Box 测量/排布 |
| `m4-state`（`task-33`） | `9da6251`（worktree 未见 `state.rs` 改动） | 交互状态层任务进行中 | `InteractionState` 与本契约对接；状态层颜色/过渡由该任务提供 |
| `m4-image`（`task-34`） | `9da6251`（worktree 未见 `image.rs` 改动） | `ImageSource`/解码/缓存进行中 | `Image` 节点与 `ImageSource` 由图像子系统交付；加载/失败消息仅在仍挂载且来源匹配时交付 |

## 3. 关键决定（含备选与理由）

### 3.1 `Element<M>` 的形状与节点模型

- **决定**：`Element<M>` 是 `gelv_ui` 的不透明拥有型值，`M: Clone + 'static`；公开只有 `validate()`、`diagnostic(message)` 与作为子元素的转换/槽位；节点种类（容器、文本、图像、`Pressable`、`FocusScope`、`TextInput`、`Scroll`、`Split`、`Adaptive`、`Overlay`、`Diagnostic`）是 `gelv_ui` 私有实现。详见 component-runtime.md §2。
- **备选与拒绝**：
  - 公开节点枚举（页面可 `match`/直接构造）：会破坏封口与完整性校验，也给 M5 之外开第二套构造入口；拒绝。
  - 通用“`Element::on_press(closure)` 的事件绑定包装器”挂在任意元素上：行为会把焦点、命中、禁用、加载、语义角色与状态分散到页面/任意节点上，无法统一保证 disabled/loading 不激活、焦点环、语义动作同源；拒绝。代替方案是行为原语 `Pressable`/`FocusScope`/`TextInput` 等，只由组件层组合。
  - 以公共 trait object（`Box<dyn Component<M>>`）让 `gelv_components` 注册节点：公共签名出现 trait object，封口与类型安全弱化；拒绝。`gelv_components` 只把组件展开为 `gelv_ui` 原语的组合，原语节点内部可用私有装箱。
- **孤儿规则修正**：`gelv_components` 是独立 crate，`Element<M>` 是外来类型，`impl<M> From<Button<M>> for Element<M>` 不合法；组件实现 `Into<Element<M>>`（Self 为本地类型，合法）。`gelv_ui` 内部类型对 `Element<M>` 实现 `From`。槽位只写 `impl Into<Element<M>>`，所以页面与组件写法不变。此条已修入 component-api-contract 记录。
- **校验**：`Element::diagnostic(message)` 携带诊断且不绘制；组件在 `Into` 转换时把作者错误变成诊断节点；`Element::validate()` 纯函数、不依赖窗口/主题；`UiError::new` 公开。`Audio` 不适用；运行时挂载期诊断（重复句柄绑定、重复 key、Image 盒子、SplitPane 溢出）以同一错误类型报告，校验失败是挂载事务边界，不放非法树进树。

### 3.2 M5 组件如何构造交互节点

- **决定**：`gelv_ui` 公开行为原语，组件层组合：
  - `Pressable<M>`：`new(impl Fn(InteractionState) -> Element<M> + 'static)` 内容闭包；`role(Role)`、`name/description`、`disabled/loading/selected/invalid/checked/focusable/focus_radius`、`on_press(M)`、`on_press_with(impl Fn() -> M + 'static)`、语义 id/关系转发；激活键由角色决定；disabled/loading 不激活、不发消息、不移动焦点。
  - `FocusScope<M>` + `RovingFocus`（轴、`FollowFocus`/`OnConfirm`、wrap、Home/End、typeahead 的闭集配置）：RadioGroup/Tabs 用 `FollowFocus`，Menu/Listbox 用 `OnConfirm`；模态 `trap(true)`、关闭归还；组语义与 roving 焦点在容器上，选项不是 Tab 停靠点。
  - `TextInput<M>`：`new(TextInputState)`、`text_role/tone/placeholder/disabled/read_only/invalid/on_change/on_submit/on_focus/on_blur` 与字段关系；负责编辑/IME/光标选区/滚入/textbox 语义与动作；字段框架、清除按钮（`Pressable` + `on_press_with` 写回 `set_text("")`）、前后图标由 `TextField`/`TextArea` 组件组合。
  - 浮层原语（精确 builder 名由 `m4-overlays` 冻结）：接收锚点/触发者、`open`、内容、位置/避让、模态/inert/焦点陷阱/归还、`on_dismiss(reason)` 关闭请求；Toast 区域与 live region；组件把属性与“唯一关闭回调”映射进去。
  - 布局/滚动/分隔/`Adaptive`/`Text`/图像原语沿用组件契约与 M4 子系统任务；元素级语义附着（`semantic_id`/`semantic_scope`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live`）可在任意 `Element<M>` 上调用。
- **为什么内容闭包接收 `InteractionState`**：`accent`/`danger` 等表面需要状态专用 token（`ACCENT_HOVER`、`ACCENT_PRESSED`、`DANGER_HOVER`…），只画通用 `color.state.*` 状态层不够；把短暂状态交给组件闭包选语义句柄，既让组件保持状态无关的构建器，又不需要页面重建。闭包只在状态变化/重建时重新求值，不调用页面 `view`/`update`；闭包只读状态与捕获数据，不产生消息。
- **为什么需要 `on_press_with`**：清除输入（`TextField::clearable`）要先改父层 `TextInputState`（`set_text("")`）再发 `on_change` 消息；`on_press(M)` 只有消息值无法先写句柄。`on_press_with` 是原语层的同步动作闭包（返回 `M`），只允许改交互句柄/短暂状态，不执行异步、不读业务数据；页面的 `on_*` 回调仍是消息值/映射函数。
- **备选与拒绝**：只提供状态层叠加、组件闭包拿不到 hover/pressed（无法选 accent hover token）；把 Button/TextField 等组件作为专门节点放进 `gelv_ui`（把 M5 组件库搬进基座、破坏 M4/M5 分工）；让页面直接给 `Element` 绑事件（偏离组件词汇与封口）。
- **`Pressable` 的焦点环**：焦点子系统在窗口级焦点层绘制，组件用 `focus_radius`（token）或内容圆角声明形状；不被滚动/圆角容器吞掉。

### 3.3 事件、消息、更新与重建

- **决定**：`view: impl Fn(&S) -> Element<M> + 'static`（纯函数，`&S`）；`update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static`（UI 线程，同步）；`S: 'static`、`M: Clone + 'static`，不要求 `Send/Sync`。回调同步返回 `M` 入同一队列；一批消息按 FIFO 逐条 `update`；每批结束一次 `view`+校验+挂载；一帧内多批消息只布局绘制一次；`update` 期间新投递的消息进入下一批；每帧消息处理设上限（建议 256 条）防止应用自激饿死渲染；一批内多条消息合并为一次重建。
- **异步**：运行时没有执行器与命令类型；应用在 `update` 中克隆 `MessageSender<M>` 启动自己的异步工作，完成后 `send(M)`；`MessageSender` 在 `M: Send` 时自动 `Send + Sync`，可在任意线程投递；宿主结束后 `send` 是无操作。
- **备选与拒绝**：`update(&mut S, M) -> Vec<Command<M>>`（运行时持有命令词汇/执行器；设计文档里命令属于应用，且不同应用命令类型不同）；回调直接调用 `update`（重入与批处理失控）；把异步执行器放进 `gelv_ui`（范围膨胀、引入运行时不属基座的职责）。
- **保持规则**：身份 = 稳定 key（虚拟列表）/句柄（绑定父层句柄的控件）/父身份+声明顺序路径；父层句柄不重置；焦点/短暂状态按身份保留或按 focus-keyboard 回退；`Adaptive`/`Tabs` 只挂选中分支；虚拟列表被实现集合 = 可见+overscan+固定项（活动/焦点/IME 组字/浮层锚点）；回收释放元素/回调/短暂状态/过渡，取消图像解码；失效回调不送达。详见 component-runtime.md §4.4。
- **备选与拒绝**：只按位置路径做身份（Adaptive 切换或列表插入会丢焦点/状态；虚拟列表必须按 key）；把焦点/悬停状态放进页面状态（违背 component-api 的短暂表现状态归属）；重建时重置句柄（丢草稿/滚动/组字）。

### 3.4 视图宿主与帧调度

- **决定**：新增 `ViewHost<S, M>`，保留 `Host`；`ViewHost::new(theme, state, view, update)` + `with_app_scale(f32)` + `with_reduced_motion(ReducedMotion)` + `with_clock(Arc<dyn Clock + Send + Sync>)` + `run() -> Result<(), UiError>`。主题在创建时固定；`UiScale` = 系统 DPI × 应用缩放，DPI 变化用 `UiScale::recompute` 整窗重建；第一版单窗口、初始 1280×800 逻辑视口、可调整大小；窗口关闭后 `run` 返回 `Ok(())` 并释放树/队列/过渡/计时器。
- **备选与拒绝**：把 view/update 加进 `Host`（静态 Box 场景与消息页面混在一个类型，现有 `Host::new(theme, Box)` 语义变复杂）；运行时主题切换（第一版固定主题，陈列室四主题用分场会话或后续入口）；多窗口第一版做（单窗口先闭环，每窗口独立主题/队列/浮层/Toast 留作扩展）；把 `ReducedMotion`/`Clock` 读全局（必须注入，测试手动时钟）。
- **帧调度**：空闲不请求帧；输入/消息/活动过渡（`!is_idle()` → `next_deadline()`）/计时器到期/尺寸或 DPI 变化/图像解码完成/异步唤醒才请求；每帧按 `clock.now()` 推进过渡与计时、处理到期、按 §4.3 处理消息批、重建、布局、绘制、计算下一截止时间；减少动态效果下状态立即成立、无过渡帧、不改变 Toast 计时。验收：空闲窗口 0 帧、单次输入/过渡按截止时间出帧后回到空闲、无忙轮询、虚拟列表每帧工作量由可见+overscan 决定。
- **测试环境**：`testing::ViewSession<S, M>` 候选（真实窗口、固定 1280×800、显式主题/UiScale/`ReducedMotion`/`ManualClock`、`sender/state/run_script/advance_clock/capture`）；同一运行时与真实输入路径；`ViewGeometry` 按元素身份/稳定 key 报告（新增，不改既有 Box `GeometryReport`/16 基线）；语义快照来自语义构造层；一个测试二进制一次应用运行。精确签名由测试环境任务冻结。

### 3.5 语义 id、作用域与关系

- **决定**：语义 id 是相对字符串（`SemanticId`），组件在自身根容器声明 `semantic_scope`，内部节点（字段标签/说明/错误、面板、列表项等）设置相对 id 与关系；运行时把作用域路径前缀成全局唯一 `NodeId`（虚拟列表项加稳定 key 段）。关系（`labelled_by`/`described_by`/`error_message`/`controls`）在同一作用域内解析，目标缺失或不自指是挂载期诊断。页面不传语义 id。
- **备选与拒绝**：页面传全局 id（违背封口与组件自主性）；组件自动生成全局自增 id（需要全局可变状态/顺序不稳定，测试与焦点身份漂移）；不用作用域而用全树绝对 id（嵌套同类字段会冲突）。
- **与 `m4-semantics` 模型对接**：`NodeId::child(segment)` 可直接做路径前缀；`Role`/`States`/`ToggleState`/`Collection`/`Live`/`Action`/`TreeBuilder`/`SemanticTree::dispatch`/`ActionHandler` 沿用其 WIP 名字；运行时实现 `ActionHandler`，把语义动作派发到与指针/键盘相同的命令。

### 3.6 渲染与子系统边界

- **决定**：管线 = `view` → `validate` → 挂载（分支解析、句柄绑定、虚拟列表实现、浮层登记、短暂状态对齐、`Pressable` 内容闭包求值、焦点图与语义骨架）→ 布局（Box 协议 + 排版测量 + 滚动/分隔/Adaptive + 浮层定位）→ 绘制场景（基础层、窗口级焦点环层、滚动条、浮层宿主按层与父链、Toast 区域）→ 适配层 GPUI。内部 `contract::Node` 增加元素节点类别与挂载/布局/绘制钩子；GPUI 类型只在 `adapter`。
- **子系统边界**：见 component-runtime.md §6.7 表——布局/Box（theme-base）、排版与文本适配（theme-font + gpui-scout）、焦点/键盘/指针（gpui-scout）、状态层（theme-tools）、滚动与虚拟化（theme-base 建议）、浮层与 Toast（gpui-scout 建议）、语义模型/UIA（iced-scout + gpui-scout 桥）、文本输入接线（token-core + gpui-scout 适配 IME）、动效（已交付）、图像（theme-color，task-34）、运行时宿主/适配层与测试（gpui-scout）、M5 组件与陈列室（各组件任务）。
- **明确不做（留给后续）**：多窗口/多顶层、运行时主题切换、页面级 autofocus/程序化聚焦（沿用 §10.2 暂缓）、带错误界面的运行时失败（第一版以 `UiError` 结束宿主）、跨进程/远程渲染、富 HTML 等。

## 4. 五段样例与 M5 组件如何受运行时影响

- **编译样例（`gelv/components/tests/component_api_samples.rs`）**：五段样例的 `#[test]` 只调用视图函数得到 `Element<Msg>` 并调用 `validate()`，不打开窗口、不挂载；它们依赖 `m4-element` 的 `Element<M>`、`validate()`、`diagnostic` 与 `UiError::new`，以及组件 `Into<Element<M>>` 展开时调用的公开原语（`Pressable`、`FocusScope`、`TextInput`、布局/滚动/浮层原语）存在且可编译。它们**不依赖** `ViewHost`/窗口/焦点/浮层的运行时行为即可编译并通过；但组件 `Into` 展开所调用的原语（如 `Pressable`、`TextInput`、`ScrollArea`、`Adaptive`）必须在 M5 对应批次前存在——这是编译样例的硬依赖，也是下面任务拆分的来源。
- **行为样例、陈列室、截图回归**：依赖 `m4-host-runtime` + `m4-testing-extension`（`ViewSession`）与焦点/滚动/浮层/语义/文本接线等子系统。`ViewHost::new(theme, state, view, update)` 可直接挂载五段样例的 `view`/`update`（`Msg: Clone + 'static`；若用后台线程回投需 `Msg: Send`）。组件级行为测试（状态、键盘、语义快照、截图）统一走 `ViewSession`，不绕过公开 API 开测试暗门（engineering-foundation §7）。
- **样例二（写邮件）**：`TextField`/`TextArea` 展开为 `TextInput` 原语 + 字段框架；`TextInputState` 由 `m4-text-wiring` 交付；清除动作由组件用 `Pressable::on_press_with` 写回 `set_text("")` 并发 `on_change`；`on_change` 无载荷，`update` 读 `state.text()`；发送中 `disabled/loading` 由原语阻止激活，重建保留焦点与输入句柄。
- **样例一 / 四（列表、工作台）**：`VirtualList` 的 M5 壳把 `count/key_at/item/item_height/state` 交给 M4 虚拟化机制；item/key 闭包只对被实现索引求值，活动/焦点/组字项被固定不回收。`Adaptive` 三套方案共享父层 `VirtualListState`/`ScrollState`/`SplitState`，但**未选方案不挂载、不绑定句柄**，否则同一个句柄会在未选分支里重复绑定——这是“只挂选中分支”必须写进契约的直接原因。断点切换或跨重建时，父层句柄与业务状态（选中、文件夹、打开的邮件）保留；焦点按句柄/路径身份保留或按回退规则处理。`SplitPane`、`ScrollArea` 的公开类型在 `gelv_ui`，M5 只重导出。
- **样例三（删除确认）**：`Dialog` 展开为模态浮层原语 + `FocusScope::trap(true)` + actions 的 `Pressable`；关闭协议（设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`）由组件组合时确定唯一关闭回调，原语只调用一次；`DismissReason` 由浮层原语产生；打开者由运行时记录，关闭并在退场结束后归还焦点；遮罩点击不关闭由 `.dismiss_on_outside_press(false)` 映射。
- **样例五（设置页）**：`Switch/Checkbox/Select` 的 `checked/value/open` 是父层状态；`Pressable` 激活把“下一次值”在组件转换时映射为消息，`FocusScope` 负责组内 roving（RadioGroup/Tabs 用 `FollowFocus`，Menu/Listbox 用 `OnConfirm`）；`Select` 的 Listbox 内部活动项、typeahead 与虚拟化由浮层/列表/滚动原语提供；`update` 写回状态，下一帧重建。
- **校验**：组件 `Into` 中本地校验返回 `Element::diagnostic(可读消息)`；`validate()` 在 M5 编译样例的 `#[test]` 中直接断言，不需要运行时；挂载期诊断（同一 `TextInputState` 双重绑定、虚拟列表重复 key、Image 盒子、SplitPane 溢出）在 `ViewSession`/`ViewHost` 行为测试中断言可读 `UiError`。
- **异步回投**：样例应用的 `update` 可以克隆 `MessageSender<Msg>` 启动发送/删除等命令，完成后 `send(Msg::Sent(id))`；运行时不等待、不拦截、不重试。样例的状态机仍是页面自己的 `update`，运行时只是把消息送进去。

## 5. 实现任务拆分与依赖（建议）

以下任务名/写作用域是建议，需 lead 登记到 roadmap/todo 并分派；写作用域按 main 现有路径（`gelv/ui` 为 `gelv/ui/`）给出且互不重叠为原则；共享编辑点（`src/lib.rs`、`tests/api_surface.rs`、`README.md`、`src/contract/mod.rs`、`src/adapter/paint.rs`、`Cargo.toml`/`Cargo.lock`）由各任务在提交前声明并处理冲突。

| 建议任务 | 建议 owner | 写作用域（建议） | 依赖 | 验收点 |
| --- | --- | --- | --- | --- |
| `m4-element` | theme-base（Box/布局 lane；api-contract 支持契约） | `src/element.rs`（新）、`src/lib.rs`、`src/error.rs`（`UiError::new`）、`tests/element*.rs`、`tests/api_surface.rs`、`README.md` | main `6b6b05a`（Box/文本适配/排版已合入）；`Text → Element<M>` 由本任务提供 | `Element<M>` 公开不透明、`From<Box>`/`Into<Element<M>>` 约定、`diagnostic`/`validate`、`UiError::new`、`SemanticId` 与元素语义附着骨架、节点枚举私有且无 GPUI 泄漏；**`api_surface` 按 lead 裁定调整**：为本地的 `Element` 豁免裸标识符检查/从底座禁止清单移除，保留 `gpui`/`gpui_platform`/`IntoElement`/`AnyElement`/`Styled`/`Stateful`/`ElementId` 等底座类型禁令与导出快照/私有模块检查，更新 `PUBLIC_FILES`/`STYLE_SURFACE_FILES` 并加守卫测试；`Text → Element<M>` 由本任务提供；trybuild：页面不能 `match`/构造节点；既有 16 张 Box 基线不回归 |
| `m4-typography`（`task-28`，已合入 main `6b6b05a`） | theme-font | 已有任务写作用域 | — | 按 lead 裁定完成 `TextWrap`/`impl Into<String>` 命名对齐（§6.1 第 2 条）；`TextRole` 公开；`Text` 不提供装饰性隐藏；`Text → Element<M>` 随 `m4-element`；排版测量接回 Box（`LeafMeasure`） |
| `m4-layout` | theme-base | `src/layout.rs`（新）、`tests/layout*.rs`、`src/lib.rs`、`tests/api_surface.rs`、`README.md` | `m4-element`、`task-26`（已合入） | HStack/VStack/Grid/Spacer/Adaptive/SplitPane 返回 `Element<M>`；`Adaptive` 只挂选中方案的挂载钩子；几何与 Box 基线一致；SplitPane 的指针/键盘交互依赖 `m4-focus` |
| `m4-focus` | gpui-scout（适配层/输入） | `src/focus.rs`（新）、`src/adapter/` 输入/命中部分、`tests/focus*.rs`、`src/lib.rs`、`tests/api_surface.rs`、`README.md` | `m4-element`、`m4-layout`（命中几何） | 焦点模型、Tab 顺序、焦点可见性、焦点作用域、`FocusScope`+`RovingFocus`、陷阱/归还、激活键、指针捕获与命中、键盘分发与 IME 上下文钩子、窗口级焦点环；真实输入脚本与语义 focused 状态一致 |
| `m4-interaction` | theme-tools（状态 lane；可与 `task-33` 合并派发） | `src/interaction.rs`（新）、`tests/interaction*.rs`、`src/lib.rs`、`tests/api_surface.rs`、`README.md` | `m4-element`、`m4-focus`、`task-33`（状态层）、`task-32`（语义模型合入） | `Pressable<M>` + `InteractionState`、`on_press`/`on_press_with`、按角色激活键、disabled/loading 不激活、状态闭包只在状态/重建时求值（不调用页面 view）、`focus_radius`、语义角色/状态/动作；元素语义 id/作用域/关系存储 |
| `m4-text-wiring` | token-core（文本输入 lane）+ gpui-scout（IME 适配） | `src/text_input.rs`（共享句柄 `TextInputState` + `TextInput` 原语；内核已完成）、`src/adapter/` IME/输入部分、`tests/text_wiring*.rs`、`src/lib.rs`、`tests/api_surface.rs`、`README.md` | `m4-focus`、`m4-interaction`、`m4-typography`、`m4-scroll`（滚入）、`task-32`、`task-33` | 共享句柄 `TextInputState` 包装 `TextInputModel`、单/多行、IME 组字/提交/取消、光标/选区绘制与滚入、textbox 语义与 SetValue、失焦提交/取消、`TextInput` 原语可通过字段框架组合成 TextField/TextArea 的底座 |
| `m4-scroll` | theme-base（或按 lead 分派） | `src/scroll.rs`（新）、`tests/scroll*.rs`、`src/lib.rs`、`tests/api_surface.rs`、`README.md` | `m4-element`、`m4-layout`、`m4-focus`、`task-30`（动效）、`task-33` | `ScrollState`/`ScrollArea`/`VirtualListState<K>`/`VirtualItemHeight`、滚轮/键盘/滚动条/指针捕获、滚动链与边界夹取、滚动锚定、虚拟化被实现集合/固定项/回收/焦点保持/语义 Collection、10k 项性能、滚动条淡出与 `next_deadline` 集成 |
| `m4-overlays` | gpui-scout（或按 lead 分派） | `src/overlays.rs`（新）、`src/adapter/` 浮层绘制/事件部分、`tests/overlays*.rs`、`src/lib.rs`、`tests/api_surface.rs`、`README.md` | `m4-element`、`m4-focus`、`m4-interaction`、`task-30`、`task-32`、`task-33`、`m4-scroll`（浮层内滚动）、`ToastHost` 宿主 | 浮层宿主、锚定/避让/翻转/平移/层级/父链、模态 scrim/inert、焦点陷阱/初始焦点/归还、`DismissReason`、Closing 退场后卸载、`Popup`/`Modal`/Tooltip 锚点/Toast 区域与 live region、计时接入 Clock；边缘/小窗口/嵌套/缩放/高对比测试 |
| `m4-uia`（lead 将登记） | iced-scout（语义）+ gpui-scout（桥） | `src/adapter/a11y*.rs`（新）、`src/semantics.rs`（如需补相对 id/运行时构建接口）、`tests/uia*.rs`、`README.md` | `task-32`（语义模型合入）、`m4-element`、`m4-focus`、`m4-host-runtime`（语义构建与 ActionHandler 挂载） | 从挂载元素与最终 bounds 构建语义树、快照确定、`ActionHandler` 派发到同一命令；真实 AccessKit/UIA 映射、Dialog 顶层窗口、静态文本节点、动作回写与 Narrator 人工门禁另列（lead 裁定 §6.1 第 7 条）；虚拟列表总数/索引；真实窗口 UIA 冒烟 |
| `m4-host-runtime` | gpui-scout（适配层/运行时）+ api-contract 支持 | `src/runtime.rs`（新：`ViewHost`、`MessageSender`、消息队列、挂载/对齐/调度核心）、`src/host.rs`（保持 `Host`；共用窗口设施）、`src/adapter/app.rs`/`adapter/root.rs`、`tests/runtime*.rs`、`src/lib.rs`、`tests/api_surface.rs`、`README.md` | `m4-element`、`m4-focus`、`m4-interaction`、`m4-text-wiring`、`m4-scroll`、`m4-overlays`、`m4-typography`、`m4-uia`（可分批接入：先 Box/Text/Pressable/焦点，其余随子系统就绪） | `ViewHost<S,M>`/`MessageSender<M>` 公开入口、`Host` 不回归、消息批处理/FIFO/帧合并/上限、身份对齐与状态保持、`Adaptive`/`Tabs` 分支、虚拟列表实现/固定/回收、焦点/IME/滚动/浮层/Toast 集成、帧调度（空闲 0 帧、`is_idle`/`next_deadline`、Clock、ReducedMotion、DPI recompute）、`validate`/挂载/运行时错误返回 `UiError`、单窗口边界、真实窗口集成测试 |
| `m4-testing-extension` | gpui-scout | `src/testing.rs`、`src/adapter/test_support.rs`、`tests/view_session*.rs`、`README.md` | `m4-host-runtime` | `ViewSession`（真实窗口、显式主题/UiScale/ReducedMotion/ManualClock）、`run_script`/`advance_clock`/`capture`/`sender`/`state`、**新增 `ViewGeometry`/`ViewCapture`**（按元素身份/稳定 key 报告；不破坏既有 Box `GeometryReport`/16 基线，lead 裁定 §6.1 第 8 条）、语义快照、图像/差分/失败产物、`InputStep` 扩展（指针移动、IME）、一测试二进制一次应用运行 |
| `m4-image`（`task-34`，进行中） | theme-color | 已有任务写作用域 + `Image` 节点绘制接入（与 `m4-element`/`m4-host-runtime` 协调） | `m4-element` 的节点钩子；其余按 `image-assets.md` | `ImageSource` 不透明句柄、元数据/异步解码/取消/缓存/失败记录/拟合几何、`Image` 节点与 `on_load`/`on_error` 仅在仍挂载且来源匹配时交付、语义 alt/装饰、盒先于像素 |
| `m5-runtime`（M5 组件层与后续） | 各组件 lane（M5 四批）+ gpui-scout 运行时支持 | 新 crate `gelv/components`、`gelv/gallery`、`tests/component_api_samples.rs`、组件 API 守卫 | `m4-element`、`m4-interaction`、`m4-focus`、`m4-text-wiring`、`m4-scroll`、`m4-overlays`、`m4-layout`、`m4-host-runtime`、`m4-testing-extension` 与 M4 各子系统 | 26 组件按四批用公开原语构造并实现 `Into<Element<M>>`；组件 API 守卫/compile-fail；五段样例分批并入并通过；组件行为/语义/截图测试走 `ViewSession`；陈列室用 `ViewHost`/`ViewSession`；M6 集成样例与业务页面 |

依赖顺序（最小推进路径）：

1. `m4-element`（可并行 `m4-focus` 的纯模型部分）→ `m4-layout`（含 `Adaptive` 的分支钩子）→ `m4-focus` → `m4-interaction` → `m4-text-wiring`；同时 `m4-typography`/`m4-text-adapter` 把 `Text` 转成节点并接回 Box 测量。
2. `m4-scroll`、`m4-overlays`、`m4-uia` 可分别与 `m4-interaction`/`m4-focus` 并行推进，但各自在接入运行时时需要 `m4-host-runtime` 的挂载/身份/命令钩子；`m4-host-runtime` 可先在 Box+Text+Pressable+焦点上跑通，再随子系统接入。
3. `m4-testing-extension` 紧跟 `m4-host-runtime` 最小可用版本。
4. M5 批 1（Text/Icon/Image/Surface/Divider/Badge/Button/IconButton）需要 `m4-element`+`m4-layout`+`m4-interaction`+状态层/语义/焦点（真实行为）与图像（Image）；批 2 需要 `m4-text-wiring`；批 3 需要 `m4-scroll`、`m4-layout`（SplitPane/Adaptive）；批 4 需要 `m4-overlays` 与 Listbox/虚拟化。五段编译样例按组件契约 §6.6 的批次启用；行为测试与陈列室需 `m4-host-runtime`+`m4-testing-extension`。
5. 上述任务由 lead 按拆分派发（lead 已同步 roadmap/todo/AGENTS 的 25→26 设计文档计数、M4 第 11 步与任务拆分，§6.1 第 9 条；`m4-uia` 由 lead 登记）；`m4-typography`/`m4-text-adapter` 已合入，`m4-image`/`m4-state` 已在板或进行中。verifier 在 `m4-element` + `m4-host-runtime` 最小闭环与 M4 收口时做独立验收。

## 6. 已裁定事项与遗留

2026-12-27 lead 审查运行时契约后对 9 项意见逐条裁定如下；均已接受或按裁定写入本记录与相关设计文档（[component-runtime.md](../../design/liyunian-gelv/component-runtime.md)、[component-api.md](../../design/liyunian-gelv/component-api.md)、[2026-12-26-component-api-contract.md](../2026-12-26/2026-12-26-component-api-contract.md)）。原“未决/待确认”清单已由本节取代。

### 6.1 已裁定（lead 审查，2026-12-27）

1. **`api_surface` 守卫与 `Element`**：可为本地的 `Element`（`Element<M>`）豁免裸标识符检查/从禁止清单移除，但必须保留 `gpui`、`gpui_platform`、`IntoElement`、`AnyElement`、`Styled`、`Stateful`、`ElementId` 等底座类型禁令与导出快照/私有模块检查；在 `m4-element` 任务里写清并加测试（验收见 §5 的 `m4-element` 行）。公开运行时名字继续避开名单中的其他标识符（`ViewHost`/`MessageSender`/`ViewSession` 等已避开）。
2. **排版命名**：lead 决定 typography 将 wrap 枚举改名 `TextWrap`、`Text` 构造器接受 `impl Into<String>`；`TextRole` 保留公开（作为语义角色枚举）；`Text → Element<M>` 的转换由 `m4-element` 提供；`Text` 不提供装饰性隐藏（那是 `Image`/`Icon` 的语义）。本记录、`component-runtime.md` 与组件契约记录按这些名字书写，不留旧名。
3. **语义模型**：`task-32` 的 `NodeId`/`Role`/`States`/`ToggleState`/`Action`/`ActionRequest`/`ActionHandler`/`SemanticTree`/`Snapshot`/`Collection`/`Live` 名字确认冻结，分支马上合入 main；无需改名；运行时按这些名字实现。
4. **`Pressable::on_press_with`**：接受（原语层同步动作闭包；页面回调仍只返回 `M`）。
5. **命名冻结**：`ViewHost`/`MessageSender`/`ViewSession`/`Pressable`/`InteractionState`/`FocusScope`/`RovingFocus`/`TextInput`/`SemanticId` 接受并冻结；实现如遇必须改名，先回契约评审。
6. **第一版范围**：固定主题、单窗口、无运行时主题切换/多窗口；作者错误/挂载诊断以 `run() -> Err(UiError)` 结束宿主、不做错误界面；每帧消息上限 256 条，接受。
7. **`m4-uia` 与循环动效**：`m4-uia` 任务由 lead 登记（平台无关语义模型已合；真实 AccessKit/UIA 映射、Dialog 顶层窗口、静态文本、动作回写与 Narrator 人工门禁另列）；Spinner/Progress 循环动效所需的受控动画/`MotionContext` 内部接口在 M5 批 4 前由 state/motion/runtime 任务安排，当前不冻结原语名。
8. **测试环境**：测试几何报告新增 `ViewGeometry`/`ViewCapture`（不破坏既有 Box `GeometryReport`/16 个基线）；`InputStep` 扩展指针移动/IME 步骤，接受。
9. **计划文档**：lead 已同步 roadmap/todo/AGENTS 的 25→26 设计文档计数与 M4 第 11 步/任务拆分；本任务只把裁定记录进记录与设计文档。

### 6.2 遗留（按任务推进，不阻断本契约）

- **排版改名**：`m4-typography` 的公开 API 按裁定书写为 `TextWrap`/`impl Into<String>`/公开 `TextRole`（改名落地由 lead/theme-font 放行）；`Text` 不提供装饰性隐藏；`Text → Element<M>` 随 `m4-element` 落地。
- **语义模型合入**：`m4-semantics` 分支合入 main 后，`m4-element`/`m4-uia`/`m4-host-runtime` 直接引用冻结名字，不再更名。
- **实现任务派发**：`m4-element`、`m4-layout`、`m4-focus`、`m4-interaction`、`m4-text-wiring`、`m4-scroll`、`m4-overlays`、`m4-uia`、`m4-host-runtime`、`m4-testing-extension` 按 §5 拆分由 lead 分派；owner 负载、写作用域与共享编辑点（`lib.rs`/`api_surface.rs`/`README.md`/`contract/mod.rs`/`adapter/paint.rs`）由 lead 在派发时确认。
- **页面级 autofocus/程序化聚焦**：沿用组件契约 §10.2 的暂缓决定，不阻断 M5/M6；若 M6 需要，由焦点子系统给不暴露句柄的公开命令。
- **Spinner/Progress 的受控动画/`MotionContext` 接口**：在 M5 批 4 前由 state/motion/runtime 任务安排，本契约不冻结原语名。
- **`ToastHostState` 的计时与帧调度**：按 component-runtime.md §6.4（注入 `Clock`、参与下一帧截止时间、`ToastHost` 由运行时提升到 `layer.toast`）由 `m4-overlays` 实现，不再单独待确认。

## 7. 参考与核对来源

- 设计：[component-runtime.md](../../design/liyunian-gelv/component-runtime.md)（新增，26 份设计文档）、[component-api.md](../../design/liyunian-gelv/component-api.md)、[ui-foundation.md](../../design/liyunian-gelv/ui-foundation.md)、[engineering-foundation.md](../../design/liyunian-gelv/engineering-foundation.md)、[kernel-components.md](../../design/liyunian-gelv/kernel-components.md)、[focus-keyboard.md](../../design/liyunian-gelv/focus-keyboard.md)、[accessibility.md](../../design/liyunian-gelv/accessibility.md)、[overlays.md](../../design/liyunian-gelv/overlays.md)、[scrolling.md](../../design/liyunian-gelv/scrolling.md)、[text-input.md](../../design/liyunian-gelv/text-input.md)、[typography.md](../../design/liyunian-gelv/typography.md)、[box-model.md](../../design/liyunian-gelv/box-model.md)、[layout-responsive.md](../../design/liyunian-gelv/layout-responsive.md)、[motion.md](../../design/liyunian-gelv/motion.md)、[color-surfaces.md](../../design/liyunian-gelv/color-surfaces.md)、[toast.md](../../design/liyunian-gelv/toast.md)、[field-framework.md](../../design/liyunian-gelv/field-framework.md)。
- 前置契约与记录：[component-api-contract.md](../2026-12-26/2026-12-26-component-api-contract.md)、[base-selection.md](../2026-12-26/2026-12-26-base-selection.md) §6、[text-adapter.md](../2026-12-26/2026-12-26-text-adapter.md)。
- 代码核对（main `6b6b05a`，含排版层合入；`typography.rs` 的 `Text`/`TextRole`/`TextWrap` 等按 lead 裁定命名）：`gelv/ui/README.md`（§1/§3/§5/§9/§10）、`gelv/ui/src/lib.rs`（公开模块/重导出）、`gelv/ui/src/host.rs`（`Host`）、`gelv/ui/src/error.rs`（`UiError`）、`gelv/ui/src/box_model.rs`（`Box`/`SizeRule`/`LeafMeasure`/命中）、`gelv/ui/src/contract/mod.rs`（`RenderContext`/`LayoutContext`/`Node`/`Response`）、`gelv/ui/src/adapter/app.rs`（`UiRoot`/窗口入口）、`gelv/ui/src/testing.rs`（`InputScript`/`run_input_script`/`render_text_cases` 等）、`gelv/ui/tests/api_surface.rs`（导出快照/`FORBIDDEN_BASE_IDENTIFIERS`/`PUBLIC_FILES`/`STYLE_SURFACE_FILES`）、`gelv/ui/src/motion.rs`、`gelv/ui/src/text_input.rs`（`TextInputModel`）。
- 未合入 WIP：`m4-text-input` `3f8fb23`、`m4-semantics` `1abc06d`（名字冻结，按 lead 安排合入 main）、`m4-state`/`m4-image`（`9da6251`，未见新文件）；`m4-typography` 已合入 main `6b6b05a`、`m4-text-adapter` 已合入 `e796e98`。
- 任务板：`task-35`（本任务）、`task-23`/`24`/`25`/`26`/`27`/`28`/`29`/`30`/`31`/`32`/`33`/`34`（M4 各子系统）；roadmap M4 第 1–11 步、M5 四批、M6；todo M4 条目。
- 自检：本次只改文档；未跑 cargo（无代码/Cargo/主题改动）；文档内代码围栏成对、正文行内反引号配对检查通过；按 main `e796e98` 撰写，修订时 `git merge main` 到 `6b6b05a`（含排版层）并复核；若合并前 main 再前进，按最新合并并在合并报告中说明。
- lead 运行时审查裁定（2026-12-27）：见 §6.1（9 项全部接受/裁定）；据此更新了本记录的 §2/§5/§6/§7、`component-runtime.md`（`Text` 调项/`ViewGeometry` 等）与 `2026-12-26-component-api-contract.md`（`Text` 调项）。


## 8. 实现落地核对与已裁定偏差（2026-12-27 API 审计）

> 2026-12-27 API 契约与导出核对任务对照 `integrate`（`62ae425`，含全部 M4 运行时与 M5 组件）沉淀本节；§1–§7 保留冻结时的设计意图，落地后的公开形状以本节为准，均为已裁定/已落地事实。

- **元素与语义附着**：`Element<M>: Clone`（`Rc::clone` 共享同一不可变节点）；`semantic_scope(self)` **无 bool 参数**；`Element<M>` 的语义方法为 `semantic_id`/`semantic_scope`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live`；`From<Box>`、`From<Text>`、`From<VirtualList<K, M>>` 由 `gelv_ui` 实现；文本节点与图像节点等在 `ElementNode` 私有协议下内部化，节点种类不公开。
- **`Pressable<M>`**：实际构造/链式方法 `new(impl Fn(InteractionState) -> Element<M> + 'static)`、`role`、`name`、`description`、`disabled`/`loading`/`selected`/`invalid`/`checked`/`focusable`、`focus_radius(Token<Length>)`、`on_press(M)`、`on_press_with(impl Fn() -> M + 'static)`（已接受并落地）、**`required(bool)`/`read_only(bool)`/`value(impl Into<String>)`/`expanded(bool)`**（已裁定新增，Select 触发控件使用）、**`focus_text_input(TextInputState)`**（已裁定新增，标签点击聚焦输入）、以及语义方法 `semantic_id`/`semantic_scope`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live`。`InteractionState` 访问器：`hovered`/`pressed`/`focus_visible`/`disabled`/`loading`/`selected`/`invalid`/`checked() -> ToggleState`/`expanded`。
- **`FocusScope<M>`**：`new(content)`、`roving(RovingFocus)`、`trap(bool)`、**`required(bool)`/`invalid(bool)`/`disabled(bool)`**（已裁定新增，RadioGroup 组级使用）、`role`/`name`/`description` 与语义附着方法。`RovingFocus`/`RovingAxis`/`RovingActivation` 重导出。
- **`Frame<M>`**（已裁定新增的公开布局原语）：`gelv_ui::layout::Frame`，`gelv_ui` 根重导出；`row()/column()` + `gap`/`justify`/`align`/`width`/`height`/`min_width`/`min_height`/`padding`/`padding_x`/`padding_y`/`background`/`border`/`radius`/`elevation`/`clip`/`child`/`children`；`From<Frame<M>> for Element<M>`（kind `frame`）。组件用它展开；**`gelv_components` 不重导出 `Frame`**（导出缺口），`gelv/gallery` 与 `gelv/samples` 直接 `use gelv_ui::Frame`。
- **`ViewHost<S, M>` / `MessageSender<M>`**：`ViewHost::new(theme, state, view, update)`、`with_app_scale(f32)`、`with_reduced_motion(ReducedMotion)`、`with_clock(Arc<dyn Clock + Send + Sync>)`、`run() -> Result<(), UiError>`；`MessageSender<M>: Clone`，`send(&self, M)`；`ViewHost` 的 `S: 'static`、`M: Clone + 'static`，不要求 `Send`（与 §3.4 一致）。
- **`testing::ViewSession<S, M>`（实际签名）**：`S: Clone + Send + 'static`、`M: Clone + Send + 'static`（测试专用：状态/消息跨 UI 线程与测试线程）；`new(theme: Theme, ui_scale: UiScale, reduced_motion: ReducedMotion, clock: Arc<ManualClock>, state: S, view: impl Fn(&S) -> Element<M> + Send + 'static, update: impl FnMut(&mut S, M, &MessageSender<M>) + Send + 'static) -> Result<Self, UiError>`；方法 `sender()`、`state() -> &S`、`event_log() -> &[String]`、`run_script(&InputScript) -> Result<ViewScriptReport, UiError>`（返回 `ViewScriptReport { steps: Vec<ViewStepReport>, frames: u64 }`，不是 `InputReport`）、`advance_clock(Duration) -> Result<(), UiError>`、`capture() -> Result<ViewCapture, UiError>`、**`dispatch_action(&ActionRequest) -> Result<ActionOutcome, UiError>`**（新增）；模块级 `run_view_script`/`run_view_perf`。
- **`ViewCapture`/`ViewGeometry`**：`ViewCapture { pub image: CapturedImage, pub geometry: ViewGeometry, pub semantics: Option<Snapshot> }`；`ViewGeometry` 字段私有，访问器 `profile() -> &str`、`ui_scale() -> f32`、`system_scale() -> f32`、`viewport_logical() -> Size`、`image_size() -> (u32, u32)`、`nodes() -> &[ViewNodeGeometry]`、`node(path) -> Option<&ViewNodeGeometry>`、`overlays() -> &[ViewOverlayGeometry]`、`to_json() -> serde_json::Value`；既有 Box `GeometryReport` 与 16 基线不变。
- **`InputStep` 扩展**：指针移动/悬停/按下/释放与 IME 步骤已扩；IME 步骤当前为显式 no-op（`handled=false`，待文本输入接线在测试会话内落地）。
- **`TextInputState` / `TextInput<M>`**：`TextInputState::{single_line, multiline, is_multiline, text() -> String, set_text(impl AsRef<str>), replace_text_with_history(impl AsRef<str>)}`；`TextInput<M>::new(state)`、`text_role`、`tone`、`placeholder`、`disabled`、`read_only`、`invalid`、`on_change`/`on_submit`/`on_focus`/`on_blur`、语义方法。
- **`VirtualList<K, M>`**：定义在 `gelv_ui` 的私有模块 `virtual_list`（公开路径 `gelv_ui::VirtualList`；非 M5 壳），`gelv_components::VirtualList` 只是 `pub use gelv_ui::VirtualList`；`From<VirtualList<K, M>> for Element<M>`；构造 `new(count, key_at)`、`item`、`state`、`item_height`、`selected_key`、`overscan`、`width`/`height`（`K: Clone + Eq + 'static`）。
- **`ImageView<M>`**：`gelv_ui::image::ImageView<M>`（不在 `gelv_ui` 根；`gelv_components::Image` 转发并重导出 `ImageSource`/`ImageFit`），`new(source, alt)`、`decorative`、`fit`、`radius`、`width`/`height`、`on_load`/`on_error`；默认 Cover/RADIUS_3/Hug。
- **`IconGlyph`/`IconName`/`IconSize`**：`IconName = gelv_ui::Icon`（14 变体闭集），组件 `Icon` 14 个关联常量（`Icon::Check` 等，类型 `IconName`）、`new(IconName)`、`size(IconSize)`、`tone(TextTone)`、`accessible_name`；`IconGlyph` 在 `gelv_ui::icons`（`new`/`size`/`tone`/`decorative`/`accessible_name`、`From<IconGlyph> for Element<M>`）。
- **`overlays` 公开面与重导出边界**：公开共享闭集 `DismissReason`/`OverlaySide`/`OverlayAlign`/`OverlayPlacement`/`OverlayInsets`、`PositionRequest`/`PositionResult`/`place_overlay`、`OverlayLayer`/`LayerValues`、`OverlayKey`/`OverlayState`、`Popup`/`Modal`/`Tooltip`、`ToastSpec`/`ToastHost`/`ToastHostState`/`ToastId`/`ToastEndReason`/`ToastTone` 等；`gelv_ui` 根重导出 `DismissReason`、`Modal`、`OverlayAlign`、`OverlayPlacement`、`OverlaySide`、`Popup`、`ToastEndReason`、`ToastHost`、`ToastHostState`、`ToastId`、`ToastSpec`、`ToastTone`、`Tooltip`（`place_overlay` 等在模块路径）。`gelv_components` 只重导出共享类型（`DismissReason`/`OverlayPlacement`/`OverlaySide`/`OverlayAlign`/`ToastEndReason`/`ToastId`/`ToastHostState`/`ToastTone`），不重导出 `Popup`/`Modal`/`Tooltip`/`gelv_ui::overlays::ToastHost`（与组件同名消歧；`gelv_components::ToastHost` 是 M5 包装组件）。
- **`Text` 调项落地**：`TextWrap`、`impl Into<String>` 构造器、公开 `TextRole`、无装饰性隐藏；`Text::max_lines(0)` 被夹到 1（`lines.max(1)`），不产生静态诊断。
- **语义模型**：`NodeId`/`Role`/`States`/`ToggleState`/`Action`/`ActionRequest`/`ActionHandler`/`SemanticTree`/`Snapshot`/`Collection`/`Live` 等名字按 §6.1 冻结并合入；`ViewCapture.semantics` 由运行时构建。
- **实现落地但未在契约中命名的已知限制**：`SplitPane` 在浮层内容内返回可读 `UiError`（内容内 `ScrollArea` 已支持）；Select 展开列表无专门真实窗口测试；`Tabs 标签 key 为空` 未实现。详见 [2026-12-27-api-audit.md](2026-12-27-api-audit.md)。

