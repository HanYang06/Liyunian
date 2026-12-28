# M4 组件 API 精确契约：签名、句柄归属与五段调用样例

> 过程/决策记录，2026-12-26。任务板 `task-31`；Timeline `tree-d6410adbbe657be9 / m4-api-contract`。分支 `task/m4-api-contract`，worktree `D:/Project/Liyunian-worktrees/m4-api-contract`，从 main `12ab31b` 切出。本记录只改文档（`docs/notes/` 与 `docs/design/liyunian-gelv/` 中 `component-api.md`、`kernel-components.md`、`overlays.md`），不改代码、Cargo 与主题。修订 2026-12-27：按 lead 审查裁定完成最后一轮修订（§1/§2/§3/§7/§8/§9/§10/§11 与相关设计文档措辞同步）；修订时 main 已前进到 `8033b3b`（motion 合入），本分支已 `git merge main`（无冲突）。
>
> 关联设计：[component-api.md](../../design/liyunian-gelv/component-api.md)（§8 五段样例、§9 冻结契约）、[kernel-components.md](../../design/liyunian-gelv/kernel-components.md)、[field-framework.md](../../design/liyunian-gelv/field-framework.md)、[listbox.md](../../design/liyunian-gelv/listbox.md)、[toast.md](../../design/liyunian-gelv/toast.md)、[radio-group.md](../../design/liyunian-gelv/radio-group.md)、[icon-set.md](../../design/liyunian-gelv/icon-set.md)、[image-assets.md](../../design/liyunian-gelv/image-assets.md)、[text-input.md](../../design/liyunian-gelv/text-input.md)、[typography.md](../../design/liyunian-gelv/typography.md)、[scrolling.md](../../design/liyunian-gelv/scrolling.md)、[overlays.md](../../design/liyunian-gelv/overlays.md)、[layout-responsive.md](../../design/liyunian-gelv/layout-responsive.md)、[accessibility.md](../../design/liyunian-gelv/accessibility.md)、[focus-keyboard.md](../../design/liyunian-gelv/focus-keyboard.md)、[engineering-foundation.md](../../design/liyunian-gelv/engineering-foundation.md)。
> M4 交接事实：[base-selection.md §6](2026-12-26-base-selection.md)、[gelv/ui README §10](../../../gelv/ui/README.md)。
> 2026-12-27 API 审计（[2026-12-27-api-audit.md](../2026-12-27/2026-12-27-api-audit.md)）在本记录末尾追加 §12「实现落地后的已裁定偏差与新增公开原语」；§1–§11 保留冻结与当时裁定时的历史表述，凡与 §12 冲突处以 §12 为准。

## 1. 结论摘要

本记录冻结 M5 内核组件的公开 API 形状，给出可编译形态的 Rust 签名与五段样例最终调用代码，并列出当前 `main` 上尚不存在的符号及其提供者。冻结的是**页面可见契约**：模块路径、构造函数、链式方法、闭枚举、回调与消息边界、槽位与子元素类型、状态句柄归属、无障碍名称来源与错误规则；内部节点表示、GPUI 接线与绘制不在本契约内，但不得漏到公开名字里。

关键决定：

1. **一个页面元素类型，消息类型泛型。** 所有布局原语与组件都转换成 `gelv_ui::Element<M>`（`gelv_components` 重导出）；`M` 是页面自定义的消息枚举，约束为 `M: Clone + 'static`。`Element<M>` 是不透明值，页面不能 match；**`Element<M>` 实现 `Clone`（2026-12-27 lead 裁定，M5 批 3）：克隆共享同一份不可变 `Rc` 节点（廉价、非深拷贝），供组件把 `Element` 槽位捕获进 `Fn` 内容闭包（`Pressable` 内容闭包随交互状态重复求值）；页面仍不能在节点层操作**。回调只返回 `M`，不返回执行结果、命令或 Future。
2. **子元素与槽位用泛型，不用公共 trait object。** 容器与单槽位接收 `impl Into<Element<M>>`；列表槽位接收 `impl IntoIterator<Item = impl Into<Element<M>>>`。组件种类在 `Element<M>` 内部擦除，公开签名没有 `Box<dyn ...>`，也没有新的页面 trait。
3. **回调两种形式，按是否有载荷区分。** 无载荷动作直接传消息值：`on_press(Msg::Save)`、`on_submit(Msg::Send)`、`on_focus/on_blur(...)`、`on_resize/on_reset/on_scroll/on_load/on_error(message)`；带载荷动作传映射函数：`on_change(impl Fn(bool/值/键) -> M)`、`on_select(impl Fn(K) -> M)`、`on_dismiss(impl Fn(DismissReason) -> M)`、`on_open_change(impl Fn(bool) -> M)`、`on_remove(impl Fn(ToastId, ToastEndReason) -> M)`。枚举元组变体构造器（如 `Msg::DigestChanged`）可直接当映射函数传。文本输入的 `on_change` 无载荷：已提交文本在父层持有的 `TextInputState` 里，应用在读消息时取 `state.text()`。
4. **句柄归属。** 文本缓冲 `TextInputState`（包装内核值类型 `TextInputModel` 的父层共享句柄，由 M4 文本输入接线交付）、滚动 `ScrollState` / `VirtualListState<K>`、可拖拽分隔 `SplitState`、Toast 队列与计时 `ToastHostState<M>` 由父层持有并传入可克隆句柄；浮层打开状态是父层的 `bool` 属性（`.open(bool)`）；业务选择（`checked`、`value`、`selected`、`selected_key`）是父层属性。焦点、hover/pressed/focus-visible、roving 活动项、拖拽过程、浮层退场动画、Toast 可见计时属于组件上下文或运行时内部，不暴露句柄或消息。
5. **无障碍名称是类型。** 无可见文本的控件（`IconButton`、信息性 `Icon`、`Image` 的 alt、`Spinner`、`Progress`、分隔条名称、`Tabs` 组名、`Tooltip` 文本）接收 `AccessibleName`（非空，构造可失败）；有可见文本的控件以可见文本为名称来源，空标签是校验错误。错误统一用 `UiError`，文本为中文可读诊断。
6. **组件归属分工。** 布局原语（`HStack`、`VStack`、`Grid`、`Spacer`、`Adaptive`）、`Element<M>`、`Text`、`ScrollArea`、`ScrollState`、`VirtualListState<K>`、`SplitPane` 由 M4 在 `gelv_ui` 交付；`gelv_components` 在 M5 定义 26 个组件（其中 `Text`、`ScrollArea`、`SplitPane` 及布局原语是重导出，不造第二套壳），并重导出页面可用的 `gelv_ui` 名字与 `tokens`。
7. **编译验证在 M5。** 五段样例最终写入 `gelv/components/tests/component_api_samples.rs`，逐批启用；M4 不造空组件壳伪装通过。

## 2. 现状核对（基线 main `12ab31b`；修订时 main `8033b3b`）

`main` 上 `gelv/ui` 的公开 API（`gelv/ui/README.md` §10 与 `src/lib.rs` 核对）：

- `Box`（`new/width/height/padding/background/border/radius/clip/offset/child/children`）、`SizeRule`（仅 `Fixed`，`non_exhaustive`）；
- `tokens`（106 个类型化句柄：颜色 42、space 11、size 7、radius 7、border 3、opacity 7、duration 5、easing 4、layer 4、breakpoint 2、font 3、type 7、elevation 4）；
- `Theme`、`Host`（`Host::new(theme, Box)`、`with_app_scale`、`run`）、`UiScale`、`geometry::{Point, Size, Rect}`、`time::{Clock, SystemClock, ManualClock}`、`UiError`（有 `message()`/`Display`，构造器还是 `pub(crate)`）、`testing`（仅 `test-support`）。

`main` 上**没有**：`gelv/components` crate；`Element<M>`；`HStack/VStack/Grid/Spacer/Adaptive`；`Text` 与排版枚举；`SizeRule::hug/fill`；`TextInputState`；`ScrollState`/`VirtualListState`/`ScrollArea`；`SplitPane`/`SplitState`；`DismissReason`/`OverlayPlacement`/浮层宿主；`AccessibleName`；任何 26 个内核组件；`Element::validate`；`UiError` 的公开构造；焦点/键盘/指针/滚动/浮层/语义模型的公开页面入口。

M4 并行任务进度（核对截至 2026-12-27；`task-30` 动效运行时已在修订前合入 main）：

| 任务 | 子系统 | 与本契约相关的产出 |
| --- | --- | --- |
| `task-25` | 度量与颜色值 | 颜色值、source-over、取整/度量 helper（页面不直接使用） |
| `task-26` | Box 核心 | `SizeRule::hug()`、`SizeRule::fill(weight)`、约束/测量/排布/命中/基线、`Box` 扩展 |
| `task-27` | 文本输入内核 | `text_input.rs` 的纯逻辑内核值类型 `TextInputModel`（纯值/`&mut self` 语义；lead 已裁定命名）；页面可见的共享句柄 `TextInputState` 由 M4 文本输入接线任务包装它交付（§10.1 第 1 条） |
| `task-28` | 排版核心 | 公开 `Text` 构建器与 `TextTone/TextAlign/TextWrap/TextOverflow` |
| `task-29` | 适配层文本切片 | `Node::Text` 塑形/测量/绘制（内部） |
| `task-30` | 动效运行时 | 过渡运行时与标准过渡目录（内部）；已在修订前合入 main `8033b3b` |
| `task-32` | 无障碍语义模型 | 平台无关语义树、角色/状态/动作、虚拟列表语义（内部；`AccessibleName` 可随之落位） |

路线图上属于 M4、在修订时**尚未在任务板登记**的子系统：布局原语（第 4 步）、焦点/键盘/指针（第 5 步）、浮层（第 9 步）、滚动与虚拟化（第 10 步）、文本输入接线（第 6 步后半）、组件运行时/消息宿主（lead 已确认列为 M4 后续任务，入口名待运行时契约冻结，§10.1 第 10 条）。图像资源/解码/缓存由 lead 登记为 `m4-image` 前置任务（§10.1 第 11 条）。M5 四批组件任务也都尚未登记。

## 3. 全局 API 形状与约定

### 3.1 crate 与模块路径

- `gelv_ui`（M4 原语）继续持有原语与平台无关的值类型。页面相关的公开名字：`tokens`、`Element<M>`、`AccessibleName`、`UiError`、`Box`、`SizeRule`、`HStack`、`VStack`、`Grid`、`GridTrack`、`Spacer`、`Adaptive`、`MainAxis`、`CrossAxis`、`SizeClass`、`Text`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`、`TextInputState`、`ScrollState`、`ScrollAlign`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollArea`、`VirtualListState<K>`、`VirtualItemHeight`、`SplitPane`、`SplitState`、`SplitRatio`、`SplitDirection`、`DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`geometry::{Point, Size, Rect}`、`Theme`、`Host`、`UiScale`。
- `gelv_components`（M5 内核组件）是**页面唯一需要依赖的组件入口**：定义其余组件与组件级枚举（`ControlSize`、`IconName`、`IconSize`、`Button`、`IconButton`、`Surface`、`Divider`、`Badge`、`Image`、`ImageSource`、`ImageFit`、`TextField`、`TextArea`、`TextAreaHeight`、`Checkbox`、`RadioGroup`、`RadioOption`、`RadioGroupDirection`、`Switch`、`Select`、`SelectOption`、`Tabs`、`TabItem`、`ListRow`、`VirtualList`、`Dialog`、`DialogSize`、`Toast`、`ToastHost`、`ToastHostState`、`ToastId`、`ToastEndReason`、`Tooltip`、`Menu`、`MenuItem`、`MenuEntry`、`Popover`、`Spinner`、`Progress`、`StatusTone`、`Icon` 等），并重导出 `gelv_ui` 中页面可用的名字、`Element<M>`、`AccessibleName`、`UiError` 与 `tokens`。页面写 `use gelv_components::{tokens, Button, Element, ...}` 即可；`gelv_ui::{...}` 的路径同样有效，因为重导出的是同一个类型。
- 页面的每个视图函数形如 `fn view(state: &State) -> Element<Msg>`；页面状态与 `enum Msg` 由页面自定义。
- 组件名与类型名一致（`Button` 既是构造入口前缀也是类型），同一组件族只保留一种组合方式。

### 3.2 `Element<M>`、子元素与槽位

```rust
// gelv_ui（gelv_components 重导出）
pub struct Element<M: Clone + 'static> { /* 私有节点表示；页面不能 match，也不构造 */ }

impl<M: Clone + 'static> Element<M> {
    /// 静态校验整棵视图树，按深度优先顺序返回第一条可读诊断。
    pub fn validate(&self) -> Result<(), UiError>;
}
```

- 所有容器与槽位：`fn child(self, child: impl Into<Element<M>>) -> Self`、`fn children(self, children: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self`、命名槽位如 `fn body(self, content: impl Into<Element<M>>) -> Self`、`fn actions(self, actions: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self`。
- 每个布局原语、组件与展示值都能转换成 `Element<M>`：`gelv_ui` 自己的原语与值类型对 `Element<M>` 实现 `From`；`gelv_components` 的组件构建器实现 `Into<Element<M>>`（`impl<M: Clone + 'static> Into<Element<M>> for Button<M>`）——组件类型在 `gelv_components` 本地而 `Element` 在 `gelv_ui`，孤儿规则下 `impl<M> From<Button<M>> for Element<M>` 不成立，直接实现 `Into` 合法（见 [2026-12-27-element-runtime-contract.md](../2026-12-27/2026-12-27-element-runtime-contract.md) §3.1）；无消息参数的展示值（`Text`、`Icon`、`Divider`、`Badge`、`Spinner`、`Progress`、`Spacer`、`Box`）对任意 `M: Clone + 'static` 可转换。槽位只约束 `impl Into<Element<M>>`，两种转换对页面写法无差别。
- 页面写 `.child(...)` 链或 `.children(iter.map(...))`，不需要 `.into()`；`children` 的数组元素必须是同一类型（Rust 数组约束），异构元素用 `.child(...)` 逐个追加。`component-api.md` §3.1 的 `.children([Text..., Button...])` 示意已按此同步为 `.child()` 链。
- `Element<M>` 没有生命周期参数：回调、item 构建器与计划子树都是 `'static`，页面把需要的数据以 `Arc`/克隆值移入闭包（样例中清单数据用 `Arc<[Mail]>` 克隆进 item 构建器，标量消息载荷用复制值）。
- `Box`（原语几何节点）保持非泛型与 `child(Box)` 语义，作为布局协议与 M4 夹具；页面要放组件子树用布局原语（`HStack`/`VStack`/`Grid`/`Adaptive`）或 `Surface`，`Box` 自身只通过 `Into<Element<M>>` 作为无消息子树嵌入（`gelv_ui` 内部实现 `From<Box> for Element<M>`）。
- 只挂载被选中的分支：`Adaptive` 只挂载当前尺寸类的方案，`Tabs` 只挂载当前选中标签的面板；未选分支不参与布局、不绑定状态句柄、不参与运行时诊断。

### 3.3 消息类型与回调签名

- `M` 是页面自定义消息（通常是枚举），约束 `M: Clone + 'static`；不需要 `Send`/`Sync`（回调在 UI 线程同步调用）。`M: Clone` 是为了让无载荷动作的消息值可重复派发（按钮可被多次按下）。没有消息的静态视图可以用 `Element<()>`。
- 回调存储为 `Fn`（不是 `FnMut`），可能被调用多次；闭包捕获的数据需要可复制、可克隆或共享（`Move`/`Arc`）。
- 回调只做“把用户动作变成消息”。组件不执行异步、不读文件/网络、不改业务数据。异步由应用的 `update` 在收到消息后启动，完成/失败再以新消息回到同一消息通道，下一次渲染的属性反映 loading/error/disabled。
- 同一用户动作只产生一条消息，除非事件定义明确说明两条（Toast 动作触发 → 动作消息 + `on_remove(…, ActionTriggered)`）。disabled/loading 下不激活、不发消息。
- 浮层关闭请求协议：`.open(bool)` 是父层属性；`on_open_change(bool)` 报告打开状态请求（`true` 打开、`false` 关闭）；`on_dismiss(DismissReason)` 报告带原因的关闭请求。**同一次关闭请求只发一个关闭事件**：组件同时设置了 `on_dismiss` 时只发 `on_dismiss(reason)`（父层据此把 `open` 置为 `false`），否则发 `on_open_change(false)`；打开请求只走 `on_open_change(true)`。`Select` 不提供 `on_dismiss`，一律走 `on_open_change`。
- 回调方法签名统一为：`pub fn on_xxx(self, ...) -> Self`（消费并返回构建器），不返回 `Result`；回调本身不失败。作者错误由构造期（`AccessibleName`）或 `Element::validate()` / 运行时诊断报告。

### 3.4 状态与句柄归属

| 状态 | 归属 | 类型/属性 | 理由 |
| --- | --- | --- | --- |
| 文本缓冲、选区、IME 组字、撤销重做 | 父层持有；控件绑定克隆句柄 | `TextInputState`（`Clone`、内部可变；`single_line()`/`multiline()`；包装内核值类型 `TextInputModel`） | 草稿是业务数据，需要程序读取/初始化与跨重挂存活；一个缓冲区同一时间只能被一个可编辑控件绑定（运行时诊断） |
| 滚动偏移、目标偏移、拖动滚动条 | 父层持有；控件绑定克隆句柄 | `ScrollState` | 程序化滚动（发送后回顶）、读取偏移、持久化；用户滚动与程序滚动走同一份状态 |
| 虚拟列表按 key/index 定位 | 父层持有；内含同一份 `ScrollState` | `VirtualListState<K>` | “滚动到某封邮件”需要按稳定 key 定位；列表每帧重建而请求要跨帧保留 |
| 分隔条比例 | 父层持有；分隔条拖动写入同一句柄 | `SplitState`（`SplitRatio` 初始比例） | 页面可持久化与复位；键盘、双击、拖拽共用一条更新路径 |
| 浮层打开状态（Dialog/Select/Menu/Popover） | 父层 `bool` 属性 | `.open(bool)` + `on_open_change`/`on_dismiss` | 打开常由业务条件决定、可能与其他浮层协调；打开意图与关闭原因必须显式回到应用 |
| 弹窗/下拉/提示的定位、退场动画、焦点陷阱与归还、背景 inert | 运行时/组件上下文 | 内部状态；关闭原因经 `DismissReason` 传出 | 生命周期与焦点是表现与运行时职责，不交给页面 |
| 业务选择 | 父层 | `checked`、`value`（`Option<V>`）、`selected`、`selected_key`、`Tabs::selected` | 表单与列表选择是业务数据，校验与提交由应用负责 |
| 输入字段的标签、说明、错误、required、readOnly、disabled | 父层 | `label`（构造参数）+ `description`/`error`/`required`/`read_only`/`disabled` | 校验时机与错误文案属于应用；字段只呈现 |
| 焦点、hover、pressed、focus-visible、roving 活动项、选中高亮焦点环 | 组件上下文/运行时 | 不暴露句柄；不产生消息（文本框的聚焦/失焦另有 `on_focus`/`on_blur`） | 短暂表现状态由原语管理；虚拟化回收后按稳定 key 保留逻辑焦点 |
| 拖拽过程（分隔条、滚动条、指针捕获） | 组件上下文/运行时 | 内部 | 同一次拖拽事务，松手结束；最终值写回父层句柄 |
| Toast 可见堆叠、等待队列、计时、live region | Toast 宿主（运行时）；父层持投递句柄 | `ToastHostState<M>`、`ToastHost<M>` 节点、`ToastId`、`ToastEndReason` | toast.md 规定宿主拥有位置、队列、计时与播报；页面只投递与接收事件 |
| Tooltip 可见性 | 组件上下文（例外） | 无 `.open`、无回调；由 hover/焦点驱动 | 纯短暂表现，无业务含义；不作为父层状态 |
| 焦点句柄、GPUI `Entity`/视图重建 | 适配层内部 | 不导出 | M3 交接与 component-api §9：不泄漏给页面 |

### 3.5 无障碍名称与错误

```rust
// gelv_ui（gelv_components 重导出）
/// 非空可访问名称。空或仅空白在构造时失败，消息为「可访问名称不能为空或仅空白」。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibleName(/* 私有 */);

impl AccessibleName {
    pub fn new(text: impl Into<String>) -> Result<Self, UiError>;
    pub fn as_str(&self) -> &str;
}
impl From<&str> for AccessibleName { /* 空 → panic（#[track_caller]，消息同上）；字面量便捷入口 */ }
impl From<String> for AccessibleName { /* 同上 */ }
impl std::fmt::Display for AccessibleName { /* ... */ }
```

- 无可见文本的控件用 `impl Into<AccessibleName>`：`IconButton::new(Icon::Close, "关闭")` 走 `From<&str>`；动态文本用 `AccessibleName::new(text)?` 得到可读的 `UiError`。
- 有可见文本的控件（`Button`、`TextField/TextArea/Select/RadioGroup` 的 label、`Dialog` 的 title、`ListRow` 的 title、`Tabs` 标签、`Menu` 项标签、`Toast` 消息）以可见文本为名称来源；空文本是 `Element::validate()` 的校验错误。placeholder 从不充当名称。
- `UiError`（`gelv_ui`）是唯一错误类型：`Display` 与 `message()` 给出中文诊断；组件层校验与运行时诊断都用它。需要 M4 给 `UiError` 增加公开构造（如 `UiError::new(impl Into<String>)`），见 §7。

### 3.6 数值参数边界

设计值只能来自 token 句柄或闭枚举/语义构造器：颜色、字号/行高/字重、间距、尺寸、圆角、边框、阴影、动效时长与缓动、层级、z 层、字体族。允许的普通数值只表达**内容或状态**，不是样式：列表项数/索引、`overscan`（缓冲项数）、`SizeRule::fill(weight)` 权重、`SplitRatio::percent` 初始百分比、`TextAreaHeight` 行数、`Progress::value`（0..=1）、`Global` 布局列权重 `GridTrack::fraction(weight)`、`Text::max_lines` 行数。

布局原语的间距/尺寸只接收 `Token<Length>`（`.gap(tokens::SPACE_3)`、`.padding(tokens::SPACE_5)`、`.width(SizeRule::fixed(tokens::SPACE_9))`）；组件不接受 padding/margin/颜色/圆角/阴影/字体/动画参数。`SizeRule` 由 M4 Box 核心提供，取值 `fixed(Token<Length>)`、`hug()`、`fill(weight: u16)`（`0` 按 `1` 处理）。

### 3.7 泛型参数与约束

- 页面消息：`M: Clone + 'static`（所有组件构建器与 `Element<M>` 的隐含约束）。
- 选择值 `V`（`Select<V, M>`、`RadioGroup<V, M>`、`RadioOption<V>`、`SelectOption<V>`）：`V: Clone + PartialEq + 'static`。同一组件内选项值必须互不相同（静态校验）。
- 键 `K`（`Tabs<K, M>`、`TabItem<K, M>`、`Menu<K, M>`、`MenuItem<K>`、`MenuEntry<K>`、`VirtualList<K, M>`、`VirtualListState<K>`）：`K: Clone + Eq + 'static`。同一集合内 key 必须唯一（静态校验或运行时诊断）。
- 回调映射：`impl Fn(载荷) -> M + 'static`；`Fn` 可多次调用、捕获 `'static`。
- 展示值（`Text`、`Icon`、`Surface<M>` 等）在各自签名中列出；`Surface`、`Dialog`、`Tooltip`、`Popover`、`ToastHost` 等只有 `M` 一个泛型参数。

### 3.8 与 M4 原语 API 的衔接

- **Box / SizeRule**：`Box` 仍是单盒几何与绘制原语；Box 核心任务（`task-26`）扩展 `SizeRule::Hug/Fill`、min/max、margin、测量/排布、命中和基线。布局原语（M4 第 4 步）在 Box 协议之上实现方向、对齐、按 fill 权重分配与溢出报告；公开构造器只接 token/闭集。
- **布局原语**：`HStack<M>`、`VStack<M>`、`Grid<M>`、`Spacer`、`Adaptive<M>` 直接产出 `Element<M>`；`gap`/`column_gap`/`row_gap` 接 `Token<Length>`，`justify(MainAxis)`、`align(CrossAxis)`、`width/height(SizeRule)`。`Adaptive` 依据可用内联宽度与 `layout.breakpoint.compact/expanded` 选 `SizeClass`，只挂载选中方案。
- **Text**：由排版任务（`task-28`）在 `gelv_ui` 交付；`Text::heading/title/body/bodystrong/label/caption/code(impl Into<String>)` + `.tone(TextTone)`、`.align(TextAlign)`、`.wrap(TextWrap)`、`.max_lines(usize)`、`.overflow(TextOverflow)`；`TextRole` 作为语义角色枚举公开；`Text` 不提供装饰性隐藏（那是 `Image`/`Icon` 的语义）。`Text → Element<M>` 的转换由 `m4-element` 提供；`gelv_components` 原样重导出。
- **焦点**：焦点模型、Tab 顺序、焦点陷阱与归还是 M4 焦点子系统与运行时的内部职责；页面不接收焦点句柄，也不传 tabindex。Dialog 关闭后焦点归还打开者、虚拟列表 roving 焦点按 key 保留，都由组件与运行时实现。
- **文本输入**：编辑内核（`task-27`）的纯值类型是 `TextInputModel`（`&mut self`，负责 grapheme/选区/命令/历史/IME 会话）；页面可见的 `TextInputState` 是 M4 文本输入接线任务交付的父层持有的可克隆共享句柄（`&self`、内部可变），包装一个 `TextInputModel`，`TextField::new(label, state.clone())`、`TextArea::new(label, state.clone())`。接线（焦点、IME、光标/选区绘制与滚入、无障碍 textbox）同样由该接线任务完成。`TextField` 要求单行句柄，`TextArea` 要求多行句柄，不匹配是校验错误。
- **滚动**：`ScrollState`、`ScrollAlign`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollArea<M>`、`VirtualListState<K>`、`VirtualItemHeight` 由 M4 滚动与虚拟化子系统提供；`ScrollArea::new(state)` 是公开组件（M5 `gelv_components` 重导出）；`VirtualList<K, M>` 是 M5 壳，底下用同一套虚拟化机制与 `VirtualListState<K>`。
- **浮层**：`DismissReason`、`OverlayPlacement` 与每窗口唯一浮层宿主由 M4 浮层子系统提供；`Dialog`、`Popover`、`Menu`、`Select`、`ToastHost`、`Tooltip` 把节点挂到浮层宿主；页面不构造宿主、不传层级或坐标。`ToastHost` 节点出现在视图树中，由运行时提升到 `layer.toast` 的宿主区域，不占普通布局。
- **语义与无障碍**：M4 语义模型（`task-32`）提供语义节点、角色/状态/动作与快照；组件只填角色、名称、状态、值、动作与关系；`AccessibleName` 可随语义模型或适配层落位。
- **宿主与消息接线**：`Host::new(theme, Box)` 仍服务原语场景；带消息的组件树由[元素与运行时契约](../2026-12-27/2026-12-27-element-runtime-contract.md)（设计条款 [component-runtime.md](../../design/liyunian-gelv/component-runtime.md)）冻结：入口是 `ViewHost<S, M>::new(theme, state, view, update)` + `with_app_scale`/`with_reduced_motion`/`with_clock`/`run`，`update` 签名 `FnMut(&mut S, M, &MessageSender<M>)`，异步完成由应用克隆 `MessageSender<M>` 回投消息；`view: Fn(&S) -> Element<M>` 是纯函数；消息队列/批处理/同帧合并/重建保持/帧调度按该契约。本契约的组件侧边界（回调同步返回 `M`、消息入队、状态更新后重建视图、异步完成回投消息）与运行时一致。

### 3.9 布局原语签名（M4 布局任务交付，页面经 `gelv_components` 使用）

§§§rust
pub struct HStack<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> HStack<M> {
    pub fn new() -> Self;
    pub fn gap(self, gap: Token<Length>) -> Self;             // 相邻两项之间；默认不设间距
    pub fn justify(self, justify: MainAxis) -> Self;          // 主轴对齐；默认 Start
    pub fn align(self, align: CrossAxis) -> Self;             // 交叉轴对齐；默认 Start
    pub fn width(self, rule: SizeRule) -> Self;               // 默认 Hug
    pub fn height(self, rule: SizeRule) -> Self;              // 默认 Hug
    pub fn child(self, child: impl Into<Element<M>>) -> Self;
    pub fn children(self, children: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self;
}
// VStack<M> 方法同名；align 不接受 CrossAxis::Baseline（传入是校验错误），其余默认值同上。
pub struct Grid<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Grid<M> {
    pub fn new() -> Self;
    pub fn columns(self, tracks: impl IntoIterator<Item = GridTrack>) -> Self; // 必填；缺列是校验错误
    pub fn column_gap(self, gap: Token<Length>) -> Self;
    pub fn row_gap(self, gap: Token<Length>) -> Self;
    pub fn width(self, rule: SizeRule) -> Self;               // 默认 Hug
    pub fn height(self, rule: SizeRule) -> Self;              // 默认 Hug
    pub fn child(self, child: impl Into<Element<M>>) -> Self; // 子项按行优先自动放格
    pub fn children(self, children: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self;
}
pub struct Spacer;                                            // Spacer::new()；不泛型；对任意 M 实现 Into<Element<M>>
pub struct Adaptive<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Adaptive<M> {
    pub fn new() -> Self;
    pub fn compact(self, plan: impl Into<Element<M>>) -> Self;  // 必填
    pub fn medium(self, plan: impl Into<Element<M>>) -> Self;   // 必填
    pub fn expanded(self, plan: impl Into<Element<M>>) -> Self; // 必填
    pub fn width(self, rule: SizeRule) -> Self;               // 默认 Fill(1)
    pub fn height(self, rule: SizeRule) -> Self;              // 默认 Fill(1)
}
§§§

§Adaptive§ 按可用内联宽度与断点 token 选 §SizeClass§，只挂载选中方案；页面的三个方案各自是完整合法的布局，共享父层句柄。§HStack§/§VStack§/§Grid§ 不默认拉伸；需要填满的轴显式声明 §SizeRule::fill(1)§。§Box§ 仍是 §gelv_ui§ 的几何原语（§child(Box)§），进 §Element<M>§ 时作为无消息子树。

## 4. 共享类型（闭枚举、错误、句柄）

以下共享类型由 `gelv_ui` 定义并由 `gelv_components` 重导出，除注明外页面只构造与读取。所有闭枚举标 `#[non_exhaustive]`：页面主要构造变体；需要 `match` 的 `DismissReason`、`ToastEndReason` 也保留 `_` 分支以容许以后扩展。

```rust
// ==== gelv_ui::geometry（main 已有）====
pub struct Point { pub x: f64, pub y: f64 }      // 逻辑单位 dp；ScrollState::offset() 返回
pub struct Size { pub width: f64, pub height: f64 }
pub struct Rect { pub origin: Point, pub size: Size }

// ==== 文本风格（gelv_ui，task-28 排版核心）====
#[non_exhaustive] pub enum TextTone { Primary, Secondary, Muted, Disabled, OnAccent, Danger }
#[non_exhaustive] pub enum TextAlign { Start, Center, End }
#[non_exhaustive] pub enum TextWrap { NoWrap, Word, Anywhere }
#[non_exhaustive] pub enum TextOverflow { Clip, Ellipsis }

// ==== 布局（gelv_ui；SizeRule 由 task-26 Box 核心扩展，其余为 M4 布局原语任务）====
#[non_exhaustive]
pub enum SizeRule { Fixed(Token<Length>), Hug, Fill(u16) }
impl SizeRule {
    pub const fn fixed(length: Token<Length>) -> Self;
    pub const fn hug() -> Self;
    pub const fn fill(weight: u16) -> Self;       // 0 按 1
}
#[non_exhaustive] pub enum MainAxis { Start, Center, End, SpaceBetween }
#[non_exhaustive] pub enum CrossAxis { Start, Center, End, Baseline } // Baseline 仅 HStack 有效；VStack 使用是校验错误
#[non_exhaustive] pub enum SizeClass { Compact, Medium, Expanded }
#[non_exhaustive] pub enum GridTrack { Fixed(Token<Length>), Fraction(u16), Auto }
impl GridTrack {
    pub const fn fixed(length: Token<Length>) -> Self;
    pub const fn fraction(weight: u16) -> Self;   // 0 按 1
    pub const fn auto() -> Self;
}

// ==== 控件 / 图标尺寸（gelv_components）====
#[non_exhaustive] pub enum ControlSize { Sm, Md, Lg } // 高度取 size.control.sm/md/lg；图标槽对应 size.icon.sm/md/lg
#[non_exhaustive] pub enum IconSize { Sm, Md, Lg }

// ==== 文本输入（gelv_ui；M4 文本输入接线任务）====
#[derive(Clone)]
pub struct TextInputState { /* 父层共享句柄：克隆共享同一缓冲区，内部可变；包装内核值类型 TextInputModel（task-27，纯值/&mut self） */ }
impl TextInputState {
    pub fn single_line() -> Self;                    // TextField 用；换行/制表符归一化为空格；Enter 提交
    pub fn multiline() -> Self;                      // TextArea 用；Enter 插入换行
    pub fn is_multiline(&self) -> bool;
    pub fn text(&self) -> String;                    // 已提交文本快照（不含 preedit）
    pub fn set_text(&self, text: impl AsRef<str>);   // 程序设置初始文本：清空撤销/重做历史
    pub fn replace_text_with_history(&self, text: impl AsRef<str>); // 面向用户的程序替换：记一个事务
}

// ==== 滚动与虚拟化（gelv_ui；M4 滚动与虚拟化任务）====
#[derive(Clone)]
pub struct ScrollState { /* 内部可变 */ }
impl ScrollState {
    pub fn new() -> Self;
    pub fn offset(&self) -> Point;                   // 当前偏移（dp）
    pub fn scroll_to(&self, target: Point);          // 程序化滚动；与用户滚动同一路径
    pub fn scroll_to_top(&self);
    pub fn scroll_to_bottom(&self);
}
#[non_exhaustive] pub enum ScrollAxis { Vertical, Horizontal, Both }
#[non_exhaustive] pub enum ScrollBarVisibility { Auto, Always, Hidden } // Hidden 仍可用滚轮/键盘/辅助技术滚动
#[non_exhaustive] pub enum ScrollAlign { Start, Center, End, Nearest }
#[non_exhaustive] pub enum VirtualItemHeight { Fixed(Token<Length>), Estimated(Token<Length>) }
impl VirtualItemHeight {
    pub const fn fixed(height: Token<Length>) -> Self;
    pub const fn estimated(height: Token<Length>) -> Self;
}
pub struct VirtualListState<K> { /* 内含一份 ScrollState；Clone */ }
impl<K: Clone + Eq + 'static> VirtualListState<K> {
    pub fn new() -> Self;
    pub fn scroll_state(&self) -> ScrollState;       // 同一份内部 ScrollState，不另建滚动实例
    pub fn offset(&self) -> Point;
    pub fn scroll_to_key(&self, key: K);             // 目标已被删除时请求取消，不误滚到别的项
    pub fn scroll_to_index(&self, index: usize, align: ScrollAlign);
}

// ==== 分隔（gelv_ui；M4 布局原语）====
#[non_exhaustive] pub enum SplitDirection { Horizontal, Vertical } // Horizontal=左右两窗格、分隔条竖直；Vertical=上下两窗格
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitRatio(u8);
impl SplitRatio {
    pub const fn percent(first_percent: u8) -> Self; // 1..=99；0→1，≥100→99
    pub const fn first_percent(self) -> u8;
    pub const HALF: Self = Self(50);
}
#[derive(Clone)]
pub struct SplitState { /* 内部可变 */ }
impl SplitState {
    pub fn new(initial: SplitRatio) -> Self;
    pub fn first_fraction(&self) -> f32;             // 当前第一窗格占比 0..=1，只读快照
    pub fn reset(&self);                             // 回到初始比例（等价双击分隔条）
}

// ==== 浮层（gelv_ui；M4 浮层任务）====
#[non_exhaustive]
pub enum DismissReason { Escape, OutsidePress, TriggerActivated, AnchorLost, CloseButton, Programmatic }
#[non_exhaustive] pub enum OverlaySide { Top, Bottom, Left, Right }
#[non_exhaustive] pub enum OverlayAlign { Start, Center, End }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayPlacement { /* 私有 */ }
impl OverlayPlacement {
    pub const fn new(side: OverlaySide, align: OverlayAlign) -> Self;
}

// ==== 组件级类型（gelv_components）====
#[non_exhaustive] pub enum RadioGroupDirection { Vertical, Horizontal }
#[non_exhaustive] pub enum ImageFit { Cover, Contain, Original }
#[non_exhaustive] pub enum DialogSize { Sm, Md, Lg }
#[non_exhaustive] pub enum StatusTone { Neutral, Accent, Success, Warning, Danger }
#[non_exhaustive] pub enum ToastEndReason { Timeout, Dismissed, ActionTriggered, HostCleared }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(/* 私有 */);
#[non_exhaustive]
pub enum TextAreaHeight { FixedRows(u8), AutoGrow { min_rows: u8, max_rows: u8 } }
impl TextAreaHeight {
    pub const fn rows(rows: u8) -> Self;             // 固定可见行数；0 按 1
    pub const fn auto_grow(min_rows: u8, max_rows: u8) -> Self; // min≥1，max≥min（夹取）
}
```

## 5. 逐组件精确签名

每个组件列出：模块路径（均为 `gelv_components` 根重导出，`Text` 等 `gelv_ui` 名字为同一类型的重导出）、构造函数、链式方法、闭枚举、回调、槽位、状态归属与无障碍名称。所有组件都可用 `Into<Element<M>>` 转换（`gelv_ui` 原语用 `From`，`gelv_components` 组件实现 `Into`）；泛型约束见 §3.7。`tokens` 为 `gelv_ui::tokens` 重导出。

### 5.1 展示组件

```rust
// gelv_ui（task-28）；gelv_components 重导出。无 M 参数；Text → Element<M> 的转换由 m4-element 提供（对任意 M 可转换）。
pub struct Text { /* 私有 */ }
impl Text {
    pub fn heading(text: impl Into<String>) -> Self;      // type.heading
    pub fn title(text: impl Into<String>) -> Self;        // type.title
    pub fn body(text: impl Into<String>) -> Self;         // type.body
    pub fn bodystrong(text: impl Into<String>) -> Self;   // type.bodystrong
    pub fn label(text: impl Into<String>) -> Self;        // type.label
    pub fn caption(text: impl Into<String>) -> Self;      // type.caption
    pub fn code(text: impl Into<String>) -> Self;         // type.code
    pub fn tone(self, tone: TextTone) -> Self;            // 默认 Primary
    pub fn align(self, align: TextAlign) -> Self;         // 默认 Start
    pub fn wrap(self, wrap: TextWrap) -> Self;            // 默认 Word
    pub fn max_lines(self, lines: usize) -> Self;         // 默认 None；0 是校验错误
    pub fn overflow(self, overflow: TextOverflow) -> Self; // 默认 Clip；省略号用 Ellipsis
}
// 无事件、不可聚焦。名称来自文本；Text 不提供装饰性隐藏（那属于 Image/Icon 的语义）。

// ---
pub struct Icon { /* 私有 */ }        // 展示组件；不泛型；对任意 M 实现 Into<Element<M>>
#[non_exhaustive]
pub enum IconName {
    Check, ChevronDown, ChevronLeft, ChevronRight, ChevronUp, Close, Error, Info,
    Minus, MoreHorizontal, Plus, Search, Success, Warning,
}   // 与 assets/icons/registry.json 的 14 个 v0 名字一一对应；PascalCase 为 Rust 名字
impl Icon {
    // 图标名的环境：页面写 Icon::Close（不是 enum 变体，而是关联常量）。
    #[allow(non_upper_case_globals)] pub const Close: IconName; // 其余 13 个同名常量略
    pub fn new(name: IconName) -> Self;                   // 展示用构造
    pub fn size(self, size: IconSize) -> Self;            // 默认 Md
    pub fn tone(self, tone: TextTone) -> Self;            // 缺省继承所在控件；独立使用时默认 Primary
    pub fn accessible_name(self, name: impl Into<AccessibleName>) -> Self; // 信息性图标；默认装饰性（隐藏）
}
// Icon::Close 是 IconName 值：IconButton::new(Icon::Close, "关闭")、Button::primary("发送").leading_icon(Icon::Check)
// 都能按文档写法编译；Icon::new(Icon::Close) 得到展示组件。Icon 无事件、不可聚焦。

// ---
pub struct ImageSource { /* 不透明来源句柄；Clone；由图像资源子系统提供，见 §10 */ }
pub struct Image<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Image<M> {
    pub fn new(source: ImageSource, alt: impl Into<AccessibleName>) -> Self; // 信息性图像
    pub fn decorative(source: ImageSource) -> Self;      // 装饰性图像（语义隐藏）
    pub fn fit(self, fit: ImageFit) -> Self;             // 默认 Cover
    pub fn radius(self, radius: Token<Length>) -> Self;  // 默认 tokens::RADIUS_3
    pub fn width(self, rule: SizeRule) -> Self;
    pub fn height(self, rule: SizeRule) -> Self;
    pub fn on_load(self, message: M) -> Self;            // 每个来源请求至多一次
    pub fn on_error(self, message: M) -> Self;           // 每个来源请求至多一次
}
// 不可聚焦、无点击。加载/失败占位不改变盒子；alt 在全部状态保留；装饰性在全部状态隐藏。

// ---
pub struct Surface<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Surface<M> {
    pub fn flat() -> Self;                               // elevation.flat，无抬升外观
    pub fn raised() -> Self;                             // elevation.raised
    pub fn overlay() -> Self;                            // elevation.overlay
    pub fn modal() -> Self;                              // elevation.modal
    pub fn padding(self, space: Token<Length>) -> Self;  // 四边等宽；默认 0
    pub fn clip(self, clip: bool) -> Self;               // 矩形裁剪（padding box）；圆角内内容自担内圆角（box-model）
    pub fn width(self, rule: SizeRule) -> Self;
    pub fn height(self, rule: SizeRule) -> Self;
    pub fn child(self, child: impl Into<Element<M>>) -> Self; // 内容槽，可缺省（空表面）
}
// 无事件、不可点击；语义无独立角色，除非带语义标题成为 Group（由上层组合）。

// ---
pub struct Divider { /* 私有 */ }     // 不泛型
impl Divider {
    pub fn horizontal() -> Self;
    pub fn vertical() -> Self;
    pub fn inset(self, inset: Token<Length>) -> Self;    // 可选两端内缩；默认无
    pub fn decorative(self, decorative: bool) -> Self;   // 默认 false（暴露 Separator）；true 隐藏
}
// 不可聚焦；不承载文字。

// ---
pub struct Badge { /* 私有 */ }       // 不泛型
impl Badge {
    pub fn neutral(text: impl Into<String>) -> Self;
    pub fn accent(text: impl Into<String>) -> Self;
    pub fn success(text: impl Into<String>) -> Self;
    pub fn warning(text: impl Into<String>) -> Self;
    pub fn danger(text: impl Into<String>) -> Self;
    pub fn dot(self, dot: bool) -> Self;                 // 可选状态点；默认 false；点本身装饰隐藏
}
// 无事件、不可聚焦；计数/状态点含义由文本表达（如「3 个未读」），颜色不是唯一线索。
```

### 5.2 操作组件

```rust
pub struct Button<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Button<M> {
    pub fn primary(label: impl Into<String>) -> Self;
    pub fn secondary(label: impl Into<String>) -> Self;
    pub fn quiet(label: impl Into<String>) -> Self;
    pub fn danger(label: impl Into<String>) -> Self;
    pub fn size(self, size: ControlSize) -> Self;        // 默认 Md
    pub fn disabled(self, disabled: bool) -> Self;       // 默认 false
    pub fn loading(self, loading: bool) -> Self;         // 默认 false；保持尺寸、暴露 busy、阻止激活
    pub fn leading_icon(self, icon: IconName) -> Self;   // 图标尺寸与 tone 由按钮尺寸/状态决定，不接受 Element
    pub fn trailing_icon(self, icon: IconName) -> Self;
    pub fn width(self, rule: SizeRule) -> Self;          // 默认 Hug
    pub fn on_press(self, message: M) -> Self;           // 每次激活恰好一次；disabled/loading 不发
}
// 标签是纯文本，也是可访问名称；空标签是校验错误。Enter 立即激活；Space 按下并在内部释放激活；
// loading 时焦点不丢失、不重复触发；按住不重复触发。

// ---
pub struct IconButton<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> IconButton<M> {
    pub fn new(icon: IconName, name: impl Into<AccessibleName>) -> Self; // 等价 quiet（图标动作按钮的默认外观）
    pub fn primary(icon: IconName, name: impl Into<AccessibleName>) -> Self;
    pub fn secondary(icon: IconName, name: impl Into<AccessibleName>) -> Self;
    pub fn quiet(icon: IconName, name: impl Into<AccessibleName>) -> Self;
    pub fn danger(icon: IconName, name: impl Into<AccessibleName>) -> Self;
    pub fn size(self, size: ControlSize) -> Self;        // 默认 Md；命中区为对应 size.control.* 正方形且不小于 size.hit.min
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn loading(self, loading: bool) -> Self;
    pub fn tooltip(self, text: impl Into<String>) -> Self; // 补充提示；不是可访问名称的替代
    pub fn width(self, rule: SizeRule) -> Self;          // 默认 Hug
    pub fn on_press(self, message: M) -> Self;
}
// 名称必填且非空（AccessibleName）；图标装饰隐藏；键盘/状态/阻止重复激活与 Button 相同。
```

### 5.3 输入组件与字段框架

`TextField`、`TextArea`、`Select` 共用字段框架的同一组外围属性与固定纵向结构（label → gap space.2 → 控件 → gap space.2 → 消息区）；`error` 非空即 invalid 且错误取代说明，空串按无错误处理；标签点击只聚焦控件。三者都接收 `label`（构造函数必填，同时是可见标签与可访问名称来源）并可用 `.show_label(false)` 只隐藏可见标签、保留可访问名称。

```rust
pub struct TextField<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> TextField<M> {
    pub fn new(label: impl Into<String>, state: TextInputState) -> Self; // 必须绑定 TextInputState::single_line()
    pub fn description(self, text: impl Into<String>) -> Self;          // 可选说明（纯文本）
    pub fn error(self, error: impl Into<Option<String>>) -> Self;       // 示例：.error(state.to_error.clone())、.error(Some("收件人不能为空".to_owned()))
    pub fn placeholder(self, text: impl Into<String>) -> Self;          // 格式提示，不充当名称
    pub fn required(self, required: bool) -> Self;                      // 默认 false；标签后显示必填标记；语义 required
    pub fn read_only(self, read_only: bool) -> Self;                    // 默认 false；可聚焦/选择/复制，不改文本、不发 on_change
    pub fn disabled(self, disabled: bool) -> Self;                      // 默认 false；不聚焦、不编辑、不产生事件、不显示错误
    pub fn size(self, size: ControlSize) -> Self;                       // 默认 Md
    pub fn show_label(self, show: bool) -> Self;                        // 默认 true
    pub fn leading_icon(self, icon: IconName) -> Self;
    pub fn trailing_icon(self, icon: IconName) -> Self;
    pub fn clearable(self, clearable: bool) -> Self;                    // 默认 false；有文本时显示清除动作（名称「清除输入」），清空文本并发 on_change
    pub fn on_change(self, message: M) -> Self;                         // 已提交文本变化；无载荷，应用读 state.text()
    pub fn on_submit(self, message: M) -> Self;                         // Enter（未按修饰键）；不插入换行
    pub fn on_focus(self, message: M) -> Self;
    pub fn on_blur(self, message: M) -> Self;
}
// 默认宽度 Fill（在表单中随父宽度）。Tab 离开不清除文本；粘贴换行归约为空格。

// ---
pub struct TextArea<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> TextArea<M> {
    pub fn new(label: impl Into<String>, state: TextInputState) -> Self; // 必须绑定 TextInputState::multiline()
    pub fn description(self, text: impl Into<String>) -> Self;
    pub fn error(self, error: impl Into<Option<String>>) -> Self;
    pub fn placeholder(self, text: impl Into<String>) -> Self;
    pub fn height(self, height: TextAreaHeight) -> Self;                // 默认 TextAreaHeight::rows(3)
    pub fn required(self, required: bool) -> Self;
    pub fn read_only(self, read_only: bool) -> Self;
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn size(self, size: ControlSize) -> Self;                       // 默认 Md
    pub fn show_label(self, show: bool) -> Self;
    pub fn on_change(self, message: M) -> Self;                         // 已提交文本变化；无载荷
    pub fn on_submit(self, message: M) -> Self;                         // 设置后启用主修饰符+Enter（Windows 为 Ctrl+Enter）显式提交；默认无
    pub fn on_focus(self, message: M) -> Self;
    pub fn on_blur(self, message: M) -> Self;
}
// Enter 插入换行；自动增高到最大可见行数后内部滚动；v0 无手工拖拽改大小；Tab 走焦点顺序。

// ---
pub struct Checkbox<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Checkbox<M> {
    pub fn new(label: impl Into<String>) -> Self;                       // 可见标签与可访问名称
    pub fn checked(self, checked: bool) -> Self;                        // 默认 false（业务状态，父层持有）
    pub fn indeterminate(self, indeterminate: bool) -> Self;           // 默认 false；只改呈现与 mixed 语义；激活时约定 on_change(true)（选中）
    pub fn disabled(self, disabled: bool) -> Self;                      // 默认 false
    pub fn invalid(self, invalid: bool) -> Self;                        // 默认 false；页面在控件旁给出错误文字，不只靠颜色
    pub fn size(self, size: ControlSize) -> Self;                       // 默认 Md
    pub fn on_change(self, map: impl Fn(bool) -> M + 'static) -> Self;   // 下一次的 checked 值；Space/点击标签切换
}

// ---
pub struct Switch<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Switch<M> {
    pub fn new(label: impl Into<String>) -> Self;
    pub fn checked(self, checked: bool) -> Self;                        // 默认 false
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn invalid(self, invalid: bool) -> Self;
    pub fn size(self, size: ControlSize) -> Self;
    pub fn on_change(self, map: impl Fn(bool) -> M + 'static) -> Self;   // 下一次的 checked 值；Space/点击标签或控件切换
}

// ---
pub struct RadioOption<V> { /* 私有 */ }
impl<V: Clone + PartialEq + 'static> RadioOption<V> {
    pub fn new(value: V, label: impl Into<String>) -> Self;
    pub fn disabled(self, disabled: bool) -> Self;
}
pub struct RadioGroup<V, M: Clone + 'static> where V: Clone + PartialEq + 'static { /* 私有 */ }
impl<V: Clone + PartialEq + 'static, M: Clone + 'static> RadioGroup<V, M> {
    pub fn new(label: impl Into<String>, value: Option<V>, options: impl IntoIterator<Item = RadioOption<V>>) -> Self;
    pub fn description(self, text: impl Into<String>) -> Self;
    pub fn error(self, error: impl Into<Option<String>>) -> Self;       // 组级错误；非空即组 invalid
    pub fn required(self, required: bool) -> Self;
    pub fn disabled(self, disabled: bool) -> Self;                      // 整组禁用
    pub fn direction(self, direction: RadioGroupDirection) -> Self;     // 默认 Vertical；Horizontal 不自动折行
    pub fn size(self, size: ControlSize) -> Self;                       // 默认 Md；只影响指示器与命中带
    pub fn on_change(self, map: impl Fn(V) -> M + 'static) -> Self;      // 仅用户选到不同值时一次；不取消选中
}
// 公开构造入口是组；Radio 项只作为 RadioOption 存在。value=None 表示无选中；当前值不在选项中显示无选中。
// roving 焦点是组内部短暂状态，不发表单事件；组不发送 on_focus/on_blur。

// ---
pub struct SelectOption<V> { /* 私有 */ }
impl<V: Clone + PartialEq + 'static> SelectOption<V> {
    pub fn new(value: V, label: impl Into<String>) -> Self;
    pub fn disabled(self, disabled: bool) -> Self;
}
pub struct Select<V, M: Clone + 'static> where V: Clone + PartialEq + 'static { /* 私有 */ }
impl<V: Clone + PartialEq + 'static, M: Clone + 'static> Select<V, M> {
    pub fn new(label: impl Into<String>, value: Option<V>, options: impl IntoIterator<Item = SelectOption<V>>) -> Self;
    pub fn placeholder(self, text: impl Into<String>) -> Self;          // value=None 时显示
    pub fn description(self, text: impl Into<String>) -> Self;
    pub fn error(self, error: impl Into<Option<String>>) -> Self;
    pub fn required(self, required: bool) -> Self;
    pub fn read_only(self, read_only: bool) -> Self;                    // 可聚焦、不可打开/改变
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn size(self, size: ControlSize) -> Self;                       // 默认 Md
    pub fn show_label(self, show: bool) -> Self;
    pub fn open(self, open: bool) -> Self;                              // 父层持有的打开状态；默认 false
    pub fn on_change(self, map: impl Fn(V) -> M + 'static) -> Self;      // 提交了与当前值不同的选项时一次
    pub fn on_open_change(self, map: impl Fn(bool) -> M + 'static) -> Self; // 打开/关闭请求；Esc/外部点击/Tab 离开为 false
}
// 展开使用浮层 Listbox（listbox.md）：活动项不提交；方向键移动、Enter/Space 提交、Esc 取消、typeahead；
// 关闭后焦点回到触发控件；大选项集在列表内部滚动/虚拟化，页面不传参数。
```

### 5.4 组织与集合组件

```rust
// --- Tabs（M5）---
pub struct TabItem<K, M: Clone + 'static> { /* 私有 */ }
impl<K: Clone + Eq + 'static, M: Clone + 'static> TabItem<K, M> {
    pub fn new(key: K, label: impl Into<String>) -> Self;                // label 为可见文本与可访问名称
    pub fn icon(self, icon: IconName) -> Self;                          // 可选小图标（装饰隐藏）
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn panel(self, panel: impl Into<Element<M>>) -> Self;            // 与该标签关联的面板内容
}
pub struct Tabs<K, M: Clone + 'static> { /* 私有 */ }
impl<K: Clone + Eq + 'static, M: Clone + 'static> Tabs<K, M> {
    pub fn new(selected: K, tabs: impl IntoIterator<Item = TabItem<K, M>>) -> Self; // selected 由父层持有
    pub fn label(self, name: impl Into<AccessibleName>) -> Self;        // tablist 可访问名称；可选
    pub fn size(self, size: ControlSize) -> Self;                       // 默认 Md
    pub fn width(self, rule: SizeRule) -> Self;                         // 默认 Fill(1)
    pub fn height(self, rule: SizeRule) -> Self;                        // 默认 Fill(1)
    pub fn on_change(self, map: impl Fn(K) -> M + 'static) -> Self;      // 激活另一个启用标签时一次
}
// 同一时刻一个选中项；Tab 进入选中标签、左右方向键移动并自动激活、Home/End；只挂载选中标签的面板；
// 未选面板不占布局、不绑定句柄；标签只放短文本与可选小图标。selected key 不在集合中是校验错误。

// --- ListRow（M5；行本身不建立 Tab 停靠点：在 VirtualList 里由列表 roving 托管；独立放在普通容器时由行自己作为停靠点）---
pub struct ListRow<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> ListRow<M> {
    pub fn new(title: impl Into<String>) -> Self;                        // 标题：纯文本、也是可访问名称来源；空标题是校验错误
    pub fn leading(self, content: impl Into<Element<M>>) -> Self;        // leading 槽位：头像/图标/选择控件
    pub fn description(self, text: impl Into<String>) -> Self;          // 摘要：纯文本，type.caption 语义，单行省略
    pub fn meta(self, text: impl Into<String>) -> Self;                 // 元信息：纯文本（如时间），单行省略
    pub fn trailing(self, content: impl Into<Element<M>>) -> Self;       // trailing 槽位：行内动作（如 IconButton）
    pub fn selected(self, selected: bool) -> Self;                      // 默认 false；由父层传入
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn fixed_height(self, height: Token<Length>) -> Self;           // 默认随内容高度
    pub fn on_press(self, message: M) -> Self;                          // 激活：Enter/Space（焦点在该行时）或指针单击；disabled 不发
}
// title/description/meta 是字段而不是任意内容槽：纯文本直接传；需要徽章等复杂内容时用 leading/trailing 或产品行。
// 行内 IconButton 的点击不触发行激活；可交互行在列表内是 listitem 语义并带 selected；不显示可按压反馈的行不允许 on_press。

// --- ScrollArea（gelv_ui；M4 滚动子系统交付，gelv_components 重导出）---
pub struct ScrollArea<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> ScrollArea<M> {
    pub fn new(state: ScrollState) -> Self;                             // 父层持有的滚动句柄
    pub fn axis(self, axis: ScrollAxis) -> Self;                        // 默认 Vertical
    pub fn scrollbar(self, visibility: ScrollBarVisibility) -> Self;    // 默认 Auto
    pub fn width(self, rule: SizeRule) -> Self;                         // 默认 Fill(1)；父轴无确定空间时按布局诊断报告
    pub fn height(self, rule: SizeRule) -> Self;                        // 默认 Fill(1)
    pub fn on_scroll(self, message: M) -> Self;                         // 可节流；最后一次触发后 state.offset() 等于最终偏移
    pub fn child(self, child: impl Into<Element<M>>) -> Self;           // 内容槽，必填（缺失是校验错误）
}
// 滚动条属于 ScrollArea、不改内容布局；滚轮/触控板/拖动/键盘/程序化滚动共用 ScrollState；默认在边界夹住不反弹。

// --- VirtualList（M5 组件壳；机制在 M4 滚动与虚拟化）---
pub struct VirtualList<K, M: Clone + 'static> { /* 私有 */ }
impl<K: Clone + Eq + 'static, M: Clone + 'static> VirtualList<K, M> {
    pub fn new(count: usize, key_at: impl Fn(usize) -> K + 'static) -> Self; // 逻辑项数 + 稳定 key；key 必须唯一
    pub fn item(self, build: impl Fn(usize) -> Element<M> + 'static) -> Self; // 按需构建项；闭包返回 Element<M>（返回 ListRow 等构建器时末尾 .into()）；必填
    pub fn state(self, state: VirtualListState<K>) -> Self;              // 必填（缺失是校验错误）；同一份 ScrollState
    pub fn item_height(self, height: VirtualItemHeight) -> Self;         // 默认 Estimated(tokens::SPACE_10)
    pub fn selected_key(self, selected: Option<K>) -> Self;              // 父层业务选择；只用于 roving 焦点落点与集合语义，不发消息
    pub fn overscan(self, overscan: usize) -> Self;                      // 默认 4
    pub fn width(self, rule: SizeRule) -> Self;                         // 默认 Fill(1)
    pub fn height(self, rule: SizeRule) -> Self;                        // 默认 Fill(1)
}
// 方向键/Home/End 只移动列表内部的活动项（按稳定 key 记录、滚入视野、回收后保留），不发消息；
// Enter/Space 或指针单击调用该行自己的 on_press。列表中每行的 Tab 停靠点被抑制，列表只有一个 roving 焦点作用域。
// 活动项属于组件上下文短暂状态（见 §3.4）；选中属于父层 selected_key 与行的 selected。重复 key 是运行时诊断。

// --- SplitPane（gelv_ui；M4 布局原语交付，gelv_components 重导出）---
pub struct SplitPane<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> SplitPane<M> {
    pub fn new(direction: SplitDirection, state: SplitState) -> Self;
    pub fn first(self, content: impl Into<Element<M>>) -> Self;          // 第一窗格（必填）
    pub fn second(self, content: impl Into<Element<M>>) -> Self;         // 第二窗格（必填）
    pub fn min_first(self, min: Token<Length>) -> Self;                  // 默认 tokens::SPACE_7
    pub fn min_second(self, min: Token<Length>) -> Self;                 // 默认 tokens::SPACE_7
    pub fn draggable(self, draggable: bool) -> Self;                     // 默认 true；false 时只读分隔
    pub fn divider_name(self, name: impl Into<AccessibleName>) -> Self;  // 分隔条可访问名称；默认「调整窗格大小」
    pub fn width(self, rule: SizeRule) -> Self;                         // 默认 Fill(1)
    pub fn height(self, rule: SizeRule) -> Self;                        // 默认 Fill(1)
    pub fn on_resize(self, message: M) -> Self;                          // 拖动/键盘调整时节流；最终值以 SplitState 为准
    pub fn on_reset(self, message: M) -> Self;                           // 双击或程序复位后一次
}
// 分隔条命中区至少 8dp、视觉宽度来自 token；拖拽用指针捕获；焦点在分隔条时方向键调整、Home/End 到约束边界、双击复位；
// 容器 resize 先保持窗格尺寸再按 min 压缩；是否折叠/重排由上层 Adaptive 决定，SplitPane 不擅自隐藏窗格。
```

### 5.5 浮层与反馈组件

```rust
// --- Tooltip（M5）---
pub struct Tooltip<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Tooltip<M> {
    pub fn new(trigger: impl Into<Element<M>>, text: impl Into<String>) -> Self; // 短文本；触发器必须有名称
}
// 仅 hover 延迟/键盘焦点出现；Esc/离开/失焦立即隐藏；不抢焦点、不可交互；可见性是组件瞬态，无 open 属性与回调。
// IconButton::tooltip(text) 是同一契约的便捷入口。

// --- Popover（M5；浮层机制在 M4）---
pub struct Popover<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Popover<M> {
    pub fn new(trigger: impl Into<Element<M>>) -> Self;
    pub fn open(self, open: bool) -> Self;                               // 默认 false；父层持有
    pub fn content(self, content: impl Into<Element<M>>) -> Self;        // 必填
    pub fn placement(self, placement: OverlayPlacement) -> Self;         // 首选位置；自动避让/翻转/平移
    pub fn dismiss_on_outside_press(self, allow: bool) -> Self;          // 默认 true
    pub fn focus_content(self, focus: bool) -> Self;                     // 默认 false；是否把初始焦点移入内容
    pub fn on_open_change(self, map: impl Fn(bool) -> M + 'static) -> Self;
    pub fn on_dismiss(self, map: impl Fn(DismissReason) -> M + 'static) -> Self;
}
// 非模态、无遮罩、无焦点陷阱；Esc 或外部点击关闭；关闭后焦点回到触发者。

// --- Menu（M5；浮层机制在 M4）---
pub struct MenuItem<K> { /* 私有 */ }
impl<K> MenuItem<K> {
    pub fn new(key: K, label: impl Into<String>) -> Self;
    pub fn icon(self, icon: IconName) -> Self;
    pub fn shortcut(self, shortcut: impl Into<String>) -> Self;          // 快捷键提示文本（不代替键处理）
    pub fn disabled(self, disabled: bool) -> Self;
}
#[non_exhaustive]
pub enum MenuEntry<K> { Item(MenuItem<K>), Separator }
impl<K> MenuEntry<K> {
    pub fn item(item: MenuItem<K>) -> Self;
    pub fn separator() -> Self;
}
impl<K> From<MenuItem<K>> for MenuEntry<K> { /* ... */ }
pub struct Menu<K, M: Clone + 'static> { /* 私有 */ }
impl<K: Clone + Eq + 'static, M: Clone + 'static> Menu<K, M> {
    pub fn new(trigger: impl Into<Element<M>>) -> Self;                  // 触发器：带自身 on_press 的按钮（页面负责切换 open）
    pub fn open(self, open: bool) -> Self;                               // 默认 false；父层持有
    pub fn items(self, items: impl IntoIterator<Item = MenuEntry<K>>) -> Self;
    pub fn placement(self, placement: OverlayPlacement) -> Self;
    pub fn on_select(self, map: impl Fn(K) -> M + 'static) -> Self;       // 激活启用项一次；动作由应用执行
    pub fn on_open_change(self, map: impl Fn(bool) -> M + 'static) -> Self;
    pub fn on_dismiss(self, map: impl Fn(DismissReason) -> M + 'static) -> Self;
}
// 单层菜单；上下键移动、Enter/Space 激活、Esc 关闭并归还、首字符 typeahead、跳过禁用项；
// 激活禁用项、空键、重复 key 是校验/运行诊断错误；触发器 expanded 语义由 Menu 注入。

// --- Dialog（M5；模态/焦点陷阱/归还在 M4 浮层）---
pub struct Dialog<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Dialog<M> {
    pub fn new(title: impl Into<String>) -> Self;                        // 可见标题兼可访问名称；空标题是校验错误
    pub fn open(self, open: bool) -> Self;                               // 父层持有的打开状态；默认 false
    pub fn description(self, text: impl Into<String>) -> Self;           // 可选可访问描述（纯文本）
    pub fn body(self, content: impl Into<Element<M>>) -> Self;           // 内容槽；可缺省
    pub fn actions(self, actions: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self; // 操作槽；通常为 Button；可缺省
    pub fn size(self, size: DialogSize) -> Self;                         // 默认 Md；宽度受视口约束，长内容滚动
    pub fn show_close_button(self, show: bool) -> Self;                  // 默认 false；显示时名称为「关闭」
    pub fn dismiss_on_escape(self, allow: bool) -> Self;                 // 默认 true
    pub fn dismiss_on_outside_press(self, allow: bool) -> Self;          // 默认 true；危险确认建议设 false
    pub fn on_open_change(self, map: impl Fn(bool) -> M + 'static) -> Self;
    pub fn on_dismiss(self, map: impl Fn(DismissReason) -> M + 'static) -> Self;
}
// 模态：遮罩、焦点陷阱、背景 inert、Esc 可关（按配置）、初始焦点为第一个可交互项（actions 顺序决定，破坏性动作放最后）、
// 关闭后焦点归还打开者；actions 中按钮自行发 on_press，Dialog 不拦截、不重复发消息。

// --- Toast（M5；队列/计时/live region 在宿主）---
pub struct Toast<M: Clone + 'static> { /* 私有 */ }
impl<M: Clone + 'static> Toast<M> {
    pub fn info(message: impl Into<String>) -> Self;                     // 纯文本消息，自足可读
    pub fn success(message: impl Into<String>) -> Self;
    pub fn warning(message: impl Into<String>) -> Self;
    pub fn danger(message: impl Into<String>) -> Self;
    pub fn action(self, label: impl Into<String>, message: M) -> Self;   // 可选的单个动作（单槽位，后设覆盖先设）；激活后发一次并按 ActionTriggered 结束
    pub fn dismissible(self, dismissible: bool) -> Self;                 // 可选关闭按钮；默认 false；关闭按钮名称「关闭通知」
}
#[derive(Clone)]
pub struct ToastHostState<M: Clone + 'static> { /* 投递句柄；队列/可见/计时由宿主拥有 */ }
impl<M: Clone + 'static> ToastHostState<M> {
    pub fn new() -> Self;
    pub fn push(&self, toast: Toast<M>);                                 // 页面向宿主投递；重复文案是独立 Toast
    pub fn clear(&self);                                                 // 宿主清理：全部以 HostCleared 结束
}
pub struct ToastHost<M: Clone + 'static> { /* 视图树中的宿主挂载点；运行时提升到 layer.toast 区域 */ }
impl<M: Clone + 'static> ToastHost<M> {
    pub fn new(state: ToastHostState<M>) -> Self;
    pub fn on_remove(self, map: impl Fn(ToastId, ToastEndReason) -> M + 'static) -> Self; // 每条结束时一次（含动作触发）
}
// 页面不把 Toast 放入普通布局，也不传位置/层级/时长；宿主决定堆叠（≤3）、等待队列（≤16）、模态暂缓与计时；
// 动作激活先发动作消息，再发 on_remove(…, ActionTriggered)；超时=Timeout，关闭按钮/Dismissed，宿主清理=HostCleared。

// --- Spinner / Progress（M5）---
pub struct Spinner { /* 私有 */ }     // 不泛型
impl Spinner {
    pub fn new(name: impl Into<AccessibleName>) -> Self;                 // 名称表达「加载中」
    pub fn size(self, size: ControlSize) -> Self;
    pub fn tone(self, tone: StatusTone) -> Self;                         // 默认 Accent
}
// 不抢焦点、不响应点击；减少动态效果下停转但保留可见加载语义（文本/静态图形）。
pub struct Progress { /* 私有 */ }    // 不泛型
impl Progress {
    pub fn new(name: impl Into<AccessibleName>) -> Self;
    pub fn value(self, value: f64) -> Self;                              // 0.0..=1.0，越界夹取；确定性进度
    pub fn indeterminate(self, indeterminate: bool) -> Self;             // 默认 false；true 时不伪造百分比
    pub fn label(self, label: impl Into<String>) -> Self;                // 可选可见标签
    pub fn size(self, size: ControlSize) -> Self;
    pub fn tone(self, tone: StatusTone) -> Self;                         // 默认 Accent
}
// progressbar 角色，min/max/now 准确；不自动回退到 0；可见标签与可访问名称一致（名称由 label 提供，label 缺省用 name 来源）。
```

### 5.6 校验与诊断（错误可读）

`Element::validate()` 做组件本地的静态校验，按视图树深度优先返回第一条 `UiError`；运行时在挂载/实现项/布局阶段报告动态诊断。错误文本包含组件名与字段，示例：

| 检查 | 阶段 | 错误文本示例 |
| --- | --- | --- |
| `AccessibleName::new("")` / 仅空白 | 构造期 `Err(UiError)` | `可访问名称不能为空或仅空白` |
| `From<&str>` 空名称 | 构造期 panic（`#[track_caller]`） | 同上（字面量作者错误） |
| `Button` 空标签 | 静态校验 | `Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton` |
| `IconButton::new` 空名称 | 构造期 | 不可构造：`AccessibleName` 拒绝 |
| `TextField/TextArea/Select/RadioGroup` 空 label | 静态校验 | `TextField 缺少标签（可访问名称来源）` |
| `Dialog` 空标题 | 静态校验 | `Dialog 标题不能为空（可访问名称来源）` |
| `Text::max_lines(0)` | 静态校验 | `Text 的 max_lines 必须 ≥ 1` |
| `Select`/`RadioGroup` 选项值重复 | 静态校验 | `Select 选项值重复：<value 的 Debug 摘要>` |
| `Tabs` 重复 key / selected 不在标签集合 | 静态校验 | `Tabs 标签 key 重复：…` / `Tabs 选中 key 不在标签集合：…` |
| `Tabs`/`Menu`/`Select` 空 key 或不可比较数据 | 静态校验 | `Tabs 标签 key 为空` 等 |
| `TextField` 绑定多行 `TextInputState`（或 `TextArea` 绑定单行） | 静态校验 | `TextField 需要 TextInputState::single_line()，收到多行状态` |
| `VirtualList` 缺 `item` / 缺 `state` | 静态校验 | `VirtualList 缺少 item 构建器` / `VirtualList 缺少 VirtualListState` |
| `ScrollArea` 缺子内容 | 静态校验 | `ScrollArea 缺少内容` |
| `SplitPane` 缺 first / second 窗格 | 静态校验 | `SplitPane 缺少第一窗格` |
| `Adaptive` 缺任一尺寸类方案 | 静态校验 | `Adaptive 缺少 Compact 方案` |
| `VStack` 使用 `CrossAxis::Baseline` | 静态校验 | `VStack 不支持基线对齐（只有 HStack 支持）` |
| 同一个 `TextInputState` 被已挂载的两个输入控件绑定 | 运行时挂载诊断 | `TextInputState 同时被 TextField（收件人）与 TextArea（正文）绑定；一个缓冲区只能有一个可编辑控件` |
| `VirtualList` 重复/缺失 key | 运行时实现项诊断 | `VirtualList key 重复：index 3 与 index 7 同为 <key>` |
| `Image` 无法确定盒子（无尺寸且来源无元数据） | 运行时开发诊断 | `Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源` |
| `SplitPane` 两窗格 min 之和超过可用宽度 | 布局溢出报告 | `SplitPane 溢出：min_first + min_second > 可用宽度`（保留最小尺寸并报告，不产生负尺寸） |

动态诊断只用于真正的作者/数据错误；不是加载状态，也不作为业务错误展示。业务校验错误走 `error` 属性，由字段框架呈现与播报。

### 5.7 26 个内核组件清单对照

| # | 组件 | 位置 | 构造入口 | 状态归属要点 | 主要事件 |
| --- | --- | --- | --- | --- | --- |
| 1 | Text | `gelv_ui`（重导出） | `Text::heading/title/body/bodystrong/label/caption/code` | 无状态 | 无 |
| 2 | Icon | `gelv_components` | `Icon::new(IconName)`；名字 `Icon::Close` | 无状态 | 无 |
| 3 | Image | `gelv_components` | `Image::new(source, alt)` / `decorative(source)` | 解码/缓存由资源子系统；加载态内部 | `on_load`、`on_error` |
| 4 | Surface | `gelv_components` | `Surface::flat/raised/overlay/modal` | 无状态 | 无 |
| 5 | Divider | `gelv_components` | `Divider::horizontal/vertical` | 无状态 | 无 |
| 6 | Button | `gelv_components` | `Button::primary/secondary/quiet/danger` | `disabled`/`loading` 父层属性 | `on_press` |
| 7 | IconButton | `gelv_components` | `IconButton::new/primary/secondary/quiet/danger(icon, name)` | 同上；名称构造必填 | `on_press` |
| 8 | TextField | `gelv_components` | `TextField::new(label, state)` | `TextInputState` 父层句柄；错误/只读/禁用父层 | `on_change`、`on_submit`、`on_focus`、`on_blur` |
| 9 | TextArea | `gelv_components` | `TextArea::new(label, state)` | 同上；高度 `TextAreaHeight` | 同上 |
| 10 | Checkbox | `gelv_components` | `Checkbox::new(label)` | `checked`/`indeterminate` 父层 | `on_change(bool)` |
| 11 | Radio（RadioGroup + RadioOption） | `gelv_components` | `RadioGroup::new(label, value, options)` | `value` 父层；roving 内部 | `on_change(V)` |
| 12 | Switch | `gelv_components` | `Switch::new(label)` | `checked` 父层 | `on_change(bool)` |
| 13 | Select | `gelv_components` | `Select::new(label, value, options)` | `value`、`open` 父层；Listbox 内部活动项 | `on_change(V)`、`on_open_change(bool)` |
| 14 | Tabs | `gelv_components` | `Tabs::new(selected, tabs)` + `TabItem` | `selected` 父层；面板内容内部焦点 | `on_change(K)` |
| 15 | ListRow | `gelv_components` | `ListRow::new(title)` | `selected` 父层；roving 属于宿主列表 | `on_press` |
| 16 | ScrollArea | `gelv_ui`（重导出） | `ScrollArea::new(state)` | `ScrollState` 父层句柄 | `on_scroll` |
| 17 | VirtualList | `gelv_components`（机制 M4） | `VirtualList::new(count, key_at)` | `VirtualListState<K>` 父层句柄；活动项内部 | 行 `on_press`（无列表级事件） |
| 18 | SplitPane | `gelv_ui`（重导出） | `SplitPane::new(direction, state)` | `SplitState` 父层句柄 | `on_resize`、`on_reset` |
| 19 | Tooltip | `gelv_components` | `Tooltip::new(trigger, text)` | 可见性内部瞬态 | 无 |
| 20 | Menu | `gelv_components` | `Menu::new(trigger)` + `MenuItem/MenuEntry` | `open` 父层；活动项内部 | `on_select(K)`、`on_open_change`、`on_dismiss` |
| 21 | Popover | `gelv_components` | `Popover::new(trigger)` | `open` 父层 | `on_open_change`、`on_dismiss` |
| 22 | Dialog | `gelv_components` | `Dialog::new(title)` | `open` 父层；焦点陷阱/归还内部 | `on_open_change`、`on_dismiss(reason)`；actions 按钮各自 `on_press` |
| 23 | Toast（Toast + ToastHost） | `gelv_components`（宿主在 M4 浮层） | `Toast::info/success/warning/danger`；`ToastHost::new(state)` | `ToastHostState<M>` 父层投递句柄；队列/计时宿主 | 动作消息、`on_remove(id, reason)` |
| 24 | Spinner | `gelv_components` | `Spinner::new(name)` | 无状态 | 无 |
| 25 | Progress | `gelv_components` | `Progress::new(name)` | `value`/`indeterminate` 父层 | 无 |
| 26 | Badge | `gelv_components` | `Badge::neutral/accent/success/warning/danger` | 无状态 | 无 |

组件边界：`Radio` 不是独立构造入口（`RadioGroup` + `RadioOption`）；`Listbox` 是 Select 内部契约不是页面组件；`Toast` 不在普通布局里（由 `ToastHost` 宿主挂载点提升）；`Text`、`ScrollArea`、`SplitPane` 与布局原语由 M4 `gelv_ui` 交付、`gelv_components` 重导出，不重复造壳。

## 6. 五段样例的精确调用代码

以下五段是 component-api §8 验收样例的最终调用形态，按模块写成可直接放进 `gelv/components/tests/component_api_samples.rs` 的 `#[test]`（不需要 GPUI 窗口：只构造视图并调用 `Element::validate()`；交互、焦点、视觉、无障碍行为由各组件任务的行为测试覆盖）。每段自带 `use`；页面状态与 `Msg` 是页面自己的类型。

编译期约定：`gelv_components` 已按 §3.1 重导出 `tokens`、`Element<M>`、`SizeRule`、布局原语与 `Text`；`validate()` 是 `Element<M>` 的方法（§3.2）。

### 6.1 样例一：邮件列表行（VirtualList + 业务行 + 选中 + 键盘/指针激活）

```rust
mod sample_mail_list {
    use std::sync::Arc;

    use gelv_components::{
        tokens, Element, Icon, IconButton, ListRow, SizeRule, Surface, TextTone, VirtualItemHeight,
        VirtualList, VirtualListState,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct MailId(pub u64);

    pub struct Mail {
        pub id: MailId,
        pub subject: String,
        pub snippet: String,
        pub time: String,
        pub flagged: bool,
    }

    #[derive(Clone)]
    pub enum Msg {
        Open(MailId),
        More(MailId),
    }

    pub struct MailListState {
        pub mails: Arc<[Mail]>,
        pub selected: Option<MailId>,
        pub list: VirtualListState<MailId>,
    }

    /// 邮件列表：虚拟列表 + 业务行（ListRow 组合）。
    pub fn mail_list(state: &MailListState) -> Element<Msg> {
        let selected = state.selected;
        let keys = state.mails.clone();
        let items = state.mails.clone();
        Surface::flat()
            .width(SizeRule::fill(1))
            .height(SizeRule::fill(1))
            .child(
                VirtualList::new(state.mails.len(), move |index| keys[index].id)
                    .state(state.list.clone())
                    .item_height(VirtualItemHeight::fixed(tokens::SPACE_9))
                    .overscan(4)
                    .selected_key(selected)
                    .item(move |index| {
                        let mail = &items[index];
                        let row = ListRow::new(mail.subject.clone())
                            .description(mail.snippet.clone())
                            .meta(mail.time.clone())
                            .trailing(
                                IconButton::new(Icon::MoreHorizontal, "更多操作")
                                    .on_press(Msg::More(mail.id)),
                            )
                            .fixed_height(tokens::SPACE_9)
                            .selected(selected == Some(mail.id))
                            .on_press(Msg::Open(mail.id));
                        let row = if mail.flagged {
                            row.leading(
                                Icon::new(Icon::Warning)
                                    .tone(TextTone::Danger)
                                    .accessible_name("已标记"),
                            )
                        } else {
                            row
                        };
                        row.into()
                    }),
            )
    }

    #[test]
    fn mail_list_sample_compiles_and_validates() {
        let state = MailListState {
            mails: Arc::from(vec![Mail {
                id: MailId(1),
                subject: "项目周报".to_owned(),
                snippet: "本周完成三栏工作台与虚拟列表。".to_owned(),
                time: "09:30".to_owned(),
                flagged: false,
            }]),
            selected: Some(MailId(1)),
            list: VirtualListState::new(),
        };
        mail_list(&state).validate().expect("邮件列表样例必须通过组件校验");
    }
}
```

要点：选中是父层 `selected` 与行 `selected(bool)`；列表的 roving 活动项按 `MailId` key 记录，`Enter`/`Space`/单击调用行的 `on_press`（应用把它映射成 `Open`/`Select` 消息后由父层更新 `selected`）；行内 `IconButton` 的点击不触发行激活；行构建器与 key 闭包是 `'static`，清单数据以 `Arc<[Mail]>` 克隆移入。

符号依赖（除页面自有 `MailId/Mail/Msg/MailListState` 与 `tokens`、`SizeRule::fill`）：`Surface`（M5 批 1）、`VirtualList`/`VirtualListState`（M5 批 3 壳 + M4 滚动与虚拟化机制）、`VirtualItemHeight`（M4 滚动与虚拟化）、`ListRow`（M5 批 3）、`Icon`/`IconName`/`IconButton`（M5 批 1，`IconName` 由图标登记生成）、`AccessibleName`（M4 语义/适配层）、`TextTone`（M4 `task-28`）、`Element<M>` 与布局（M4 布局任务）、`SizeRule::fill`（M4 `task-26`）。

### 6.2 样例二：写邮件表单（TextField/TextArea、错误、字数、发送 loading、发送与取消）

```rust
mod sample_compose_form {
    use gelv_components::{
        tokens, Button, Element, HStack, SizeRule, Spacer, Surface, Text, TextArea, TextAreaHeight,
        TextField, TextInputState, TextTone, VStack,
    };

    #[derive(Clone)]
    pub enum Msg {
        DraftChanged,
        Send,
        Cancel,
    }

    pub struct ComposeState {
        pub to: TextInputState,
        pub subject: TextInputState,
        pub body: TextInputState,
        pub to_error: Option<String>,
        pub subject_error: Option<String>,
        pub sending: bool,
    }

    impl ComposeState {
        fn can_send(&self) -> bool {
            !self.sending
                && self.to_error.is_none()
                && self.subject_error.is_none()
                && !self.to.text().trim().is_empty()
        }
    }

    /// 写邮件表单：字段框架 + 字数 + 发送/取消操作区。
    pub fn compose_form(state: &ComposeState) -> Element<Msg> {
        let body_chars = state.body.text().chars().count();
        Surface::raised()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(1))
            .child(
                VStack::new()
                    .gap(tokens::SPACE_4)
                    .width(SizeRule::fill(1))
                    .child(Text::title("写邮件"))
                    .child(
                        TextField::new("收件人", state.to.clone())
                            .description("多个地址用逗号分隔")
                            .error(state.to_error.clone())
                            .required(true)
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged)
                            .on_submit(Msg::Send),
                    )
                    .child(
                        TextField::new("主题", state.subject.clone())
                            .error(state.subject_error.clone())
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged),
                    )
                    .child(
                        TextArea::new("正文", state.body.clone())
                            .height(TextAreaHeight::auto_grow(6, 14))
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged),
                    )
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_2)
                            .width(SizeRule::fill(1))
                            .child(Text::caption(format!("{body_chars} 字")).tone(TextTone::Muted))
                            .child(Spacer::new())
                            .child(
                                Button::secondary("取消")
                                    .disabled(state.sending)
                                    .on_press(Msg::Cancel),
                            )
                            .child(
                                Button::primary("发送")
                                    .disabled(!state.can_send())
                                    .loading(state.sending)
                                    .on_press(Msg::Send),
                            ),
                    ),
            )
    }

    #[test]
    fn compose_form_sample_compiles_and_validates() {
        let state = ComposeState {
            to: TextInputState::single_line(),
            subject: TextInputState::single_line(),
            body: TextInputState::multiline(),
            to_error: None,
            subject_error: Some("主题不能为空".to_owned()),
            sending: false,
        };
        state.to.set_text("friend@example.com");
        compose_form(&state).validate().expect("写邮件样例必须通过组件校验");
    }
}
```

要点：三个输入控件各自绑定一个父层持有的 `TextInputState`（单行/多行匹配）；`on_change` 无载荷，应用在处理 `Msg::DraftChanged` 时读 `state.to.text()` 等做校验并把错误写回 `error`；错误非空即 invalid、错误取代说明且字段高度稳定；字数统计属于页面，放在字段外（字段框架不负责）；发送中 `disabled` 字段与按钮、`loading` 发送按钮保持尺寸与焦点；取消在发送中也可用或按页面策略禁用（样例按页面状态决定）。

符号依赖：`TextField`/`TextArea`/`TextAreaHeight`（M5 批 2 + M4 字段框架/输入接线）、`TextInputState`（M4 文本输入接线）、`Button`（M5 批 1）、`Surface`/`Text`（M5 批 1 / M4 `task-28`）、`HStack`/`VStack`/`Spacer`/`SizeRule::fill`（M4 布局与 Box 核心）、`TextTone`（M4 `task-28`）。

### 6.3 样例三：删除确认框（Dialog、body/actions、危险按钮、焦点陷阱与关闭后归还）

```rust
mod sample_delete_dialog {
    use gelv_components::{
        tokens, Button, Dialog, DialogSize, DismissReason, Element, HStack, Text,
    };

    #[derive(Clone)]
    pub enum Msg {
        RequestDelete,
        CancelDelete,
        ConfirmDelete,
        DismissDelete(DismissReason),
    }

    pub struct MailScreenState {
        pub confirm_open: bool,
        pub deleting: bool,
    }

    /// 邮件阅读区操作条：触发按钮；点它把 confirm_open 置为 true。
    pub fn reader_actions() -> Element<Msg> {
        HStack::new()
            .gap(tokens::SPACE_2)
            .child(Button::danger("删除").on_press(Msg::RequestDelete))
    }

    /// 删除确认框：危险动作放最后，初始焦点落在第一个可交互项（取消）。
    pub fn delete_confirm(state: &MailScreenState) -> Element<Msg> {
        Dialog::new("删除这封邮件？")
            .open(state.confirm_open)
            .size(DialogSize::Sm)
            .dismiss_on_outside_press(false)
            .body(Text::body("删除后无法恢复。"))
            .actions([
                Button::secondary("取消").on_press(Msg::CancelDelete),
                Button::danger("删除")
                    .loading(state.deleting)
                    .disabled(state.deleting)
                    .on_press(Msg::ConfirmDelete),
            ])
            .on_dismiss(Msg::DismissDelete)
    }

    #[test]
    fn delete_dialog_sample_compiles_and_validates() {
        let state = MailScreenState { confirm_open: true, deleting: false };
        reader_actions().validate().expect("触发按钮必须通过组件校验");
        delete_confirm(&state).validate().expect("删除确认框必须通过组件校验");
    }
}
```

要点：`Dialog::new` 的标题是必需的可见标题与可访问名称；`body`、`actions` 是命名槽位，actions 中的按钮自行发 `on_press`（`Msg::CancelDelete`/`Msg::ConfirmDelete` 各自把 `confirm_open` 置 false）；Esc/关闭按钮/允许的遮罩点击走 `on_dismiss(DismissReason)`（样例把原因带进消息）；第一次 `RequestDelete` 打开时运行时记录触发者，`open` 变回 false 且退场结束后焦点归还给「删除」按钮；危险确认关闭遮罩误点；加载中按钮不重复提交且不销毁焦点。

符号依赖：`Dialog`/`DialogSize`（M5 批 4 + M4 浮层宿主/模态/焦点陷阱与归还）、`DismissReason`（M4 浮层）、`Button`（M5 批 1）、`Text`（M4 `task-28`）、`HStack`（M4 布局）。

### 6.4 样例四：三栏工作台（SplitPane 拖拽、Adaptive 折叠/重排、独立 ScrollArea、窄屏 Tabs）

```rust
mod sample_workbench {
    use std::sync::Arc;

    use gelv_components::{
        tokens, Adaptive, Element, ListRow, ScrollArea, ScrollAxis, ScrollState, SizeRule,
        SplitDirection, SplitPane, SplitRatio, SplitState, Surface, TabItem, Tabs, Text, TextTone,
        VStack, VirtualItemHeight, VirtualList, VirtualListState,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct MailId(pub u64);

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Folder {
        Inbox,
        Drafts,
        Sent,
    }

    impl Folder {
        fn label(self) -> &'static str {
            match self {
                Folder::Inbox => "收件箱",
                Folder::Drafts => "草稿",
                Folder::Sent => "已发送",
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Pane {
        List,
        Detail,
    }

    pub struct Mail {
        pub id: MailId,
        pub subject: String,
        pub snippet: String,
        pub time: String,
        pub body: String,
    }

    #[derive(Clone)]
    pub enum Msg {
        OpenFolder(Folder),
        OpenMail(MailId),
        PaneChanged(Pane),
        SplitResized,
    }

    pub struct WorkbenchState {
        pub folder: Folder,
        pub mails: Arc<[Mail]>,
        pub selected: Option<MailId>,
        pub pane: Pane,
        pub sidebar_scroll: ScrollState,
        pub list_scroll: VirtualListState<MailId>,
        pub detail_scroll: ScrollState,
        pub outer_split: SplitState,
        pub inner_split: SplitState,
    }

    fn sidebar(state: &WorkbenchState) -> Element<Msg> {
        let folder = state.folder;
        let folders = [Folder::Inbox, Folder::Drafts, Folder::Sent];
        Surface::flat()
            .padding(tokens::SPACE_2)
            .width(SizeRule::fill(1))
            .height(SizeRule::fill(1))
            .child(
                ScrollArea::new(state.sidebar_scroll.clone())
                    .axis(ScrollAxis::Vertical)
                    .width(SizeRule::fill(1))
                    .height(SizeRule::fill(1))
                    .child(
                        VStack::new()
                            .gap(tokens::SPACE_1)
                            .width(SizeRule::fill(1))
                            .children(folders.into_iter().map(move |candidate| {
                                ListRow::new(candidate.label())
                                    .selected(folder == candidate)
                                    .on_press(Msg::OpenFolder(candidate))
                            })),
                    ),
            )
    }

    fn mail_list(state: &WorkbenchState) -> Element<Msg> {
        let selected = state.selected;
        let keys = state.mails.clone();
        let items = state.mails.clone();
        Surface::flat()
            .width(SizeRule::fill(1))
            .height(SizeRule::fill(1))
            .child(
                VirtualList::new(state.mails.len(), move |index| keys[index].id)
                    .state(state.list_scroll.clone())
                    .item_height(VirtualItemHeight::fixed(tokens::SPACE_9))
                    .selected_key(selected)
                    .item(move |index| {
                        let mail = &items[index];
                        ListRow::new(mail.subject.clone())
                            .description(mail.snippet.clone())
                            .meta(mail.time.clone())
                            .fixed_height(tokens::SPACE_9)
                            .selected(selected == Some(mail.id))
                            .on_press(Msg::OpenMail(mail.id))
                            .into()
                    }),
            )
    }

    fn reading_pane(state: &WorkbenchState) -> Element<Msg> {
        let content: Element<Msg> = match state
            .selected
            .and_then(|id| state.mails.iter().find(|mail| mail.id == id))
        {
            Some(mail) => VStack::new()
                .gap(tokens::SPACE_3)
                .width(SizeRule::fill(1))
                .child(Text::title(mail.subject.clone()))
                .child(Text::caption(mail.time.clone()).tone(TextTone::Muted))
                .child(Text::body(mail.body.clone()))
                .into(),
            None => VStack::new()
                .gap(tokens::SPACE_3)
                .width(SizeRule::fill(1))
                .child(Text::body("选择一封邮件开始阅读。"))
                .into(),
        };
        Surface::flat()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(1))
            .height(SizeRule::fill(1))
            .child(
                ScrollArea::new(state.detail_scroll.clone())
                    .axis(ScrollAxis::Vertical)
                    .width(SizeRule::fill(1))
                    .height(SizeRule::fill(1))
                    .child(content),
            )
    }

    fn plan_compact(state: &WorkbenchState) -> Element<Msg> {
        Tabs::new(
            state.pane,
            [
                TabItem::new(Pane::List, "邮件").panel(mail_list(state)),
                TabItem::new(Pane::Detail, "阅读").panel(reading_pane(state)),
            ],
        )
        .label("工作台面板")
        .on_change(Msg::PaneChanged)
        .into()
    }

    fn plan_two_column(state: &WorkbenchState) -> Element<Msg> {
        SplitPane::new(SplitDirection::Horizontal, state.inner_split.clone())
            .min_first(tokens::SPACE_10)
            .min_second(tokens::SPACE_10)
            .divider_name("调整列表宽度")
            .on_resize(Msg::SplitResized)
            .first(mail_list(state))
            .second(reading_pane(state))
            .into()
    }

    fn plan_three_column(state: &WorkbenchState) -> Element<Msg> {
        SplitPane::new(SplitDirection::Horizontal, state.outer_split.clone())
            .min_first(tokens::SPACE_9)
            .min_second(tokens::SPACE_10)
            .divider_name("调整侧栏宽度")
            .on_resize(Msg::SplitResized)
            .first(sidebar(state))
            .second(
                SplitPane::new(SplitDirection::Horizontal, state.inner_split.clone())
                    .min_first(tokens::SPACE_10)
                    .min_second(tokens::SPACE_10)
                    .divider_name("调整列表宽度")
                    .on_resize(Msg::SplitResized)
                    .first(mail_list(state))
                    .second(reading_pane(state)),
            )
            .into()
    }

    /// 工作台：Expanded 三栏（嵌套 SplitPane）、Medium 两栏、Compact 单栏 Tabs。
    /// 三套方案引用同一组父层句柄，断点切换保留滚动、焦点与选中；Adaptive 只挂载当前方案。
    pub fn workbench(state: &WorkbenchState) -> Element<Msg> {
        Surface::flat()
            .width(SizeRule::fill(1))
            .height(SizeRule::fill(1))
            .child(
                Adaptive::new()
                    .compact(plan_compact(state))
                    .medium(plan_two_column(state))
                    .expanded(plan_three_column(state)),
            )
    }

    #[test]
    fn workbench_sample_compiles_and_validates() {
        let state = WorkbenchState {
            folder: Folder::Inbox,
            mails: Arc::from(vec![Mail {
                id: MailId(1),
                subject: "项目周报".to_owned(),
                snippet: "本周进展".to_owned(),
                time: "09:30".to_owned(),
                body: "正文……".to_owned(),
            }]),
            selected: Some(MailId(1)),
            pane: Pane::List,
            sidebar_scroll: ScrollState::new(),
            list_scroll: VirtualListState::new(),
            detail_scroll: ScrollState::new(),
            outer_split: SplitState::new(SplitRatio::percent(20)),
            inner_split: SplitState::new(SplitRatio::HALF),
        };
        workbench(&state).validate().expect("工作台样例必须通过组件校验");
    }
}
```

要点：嵌套 `SplitPane` 得到三栏，分隔条可拖拽、键盘调整、双击复位，`on_resize` 节流且最终值在 `SplitState`；三个窗格各有独立的滚动状态（侧栏与阅读区用 `ScrollArea` + `ScrollState`，列表用 `VirtualList` + `VirtualListState<MailId>`）；`Adaptive` 的 Compact 方案用 `Tabs` 折叠成单栏、Medium 两栏、Expanded 三栏，只挂载选中方案；`SplitRatio::percent(20)` 是初始比例（页面状态，不是样式值）；`tokens::SPACE_9/10` 表达最小尺寸。

符号依赖：`Adaptive`/`SizeClass`（M4 布局任务）、`SplitPane`/`SplitState`/`SplitRatio`/`SplitDirection`（M4 布局任务；M5 不重建壳）、`ScrollArea`/`ScrollState`/`ScrollAxis`（M4 滚动与虚拟化；M5 重导出壳）、`VirtualList`/`VirtualListState`/`VirtualItemHeight`/`ListRow`/`Tabs`/`TabItem`（M5 批 3 + M4 机制）、`Surface`（M5 批 1）、`Text`/`TextTone`（M4 `task-28`）、`SizeRule::fill`（M4 `task-26`）、`Element<M>` 与布局（M4 布局）。

### 6.5 样例五：设置页（Switch、Checkbox、Select 的一致状态）

```rust
mod sample_settings {
    use gelv_components::{
        tokens, Button, Checkbox, Element, HStack, Select, SelectOption, SizeRule, Spacer, Surface,
        Switch, Text, TextTone, VStack,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Digest {
        Immediately,
        Daily,
        Weekly,
    }

    #[derive(Clone)]
    pub enum Msg {
        NotificationsChanged(bool),
        SoundChanged(bool),
        AutoReplyChanged(bool),
        DigestChanged(Digest),
        DigestOpenChanged(bool),
        Save,
        Reset,
    }

    pub struct SettingsState {
        pub notifications: bool,
        pub sound: bool,
        pub auto_reply: bool,
        pub digest: Digest,
        pub digest_open: bool,
        pub saving: bool,
    }

    /// 设置页：所有控件都是父层受控状态，事件带出“下一次的值”。
    pub fn settings(state: &SettingsState) -> Element<Msg> {
        Surface::raised()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(1))
            .child(
                VStack::new()
                    .gap(tokens::SPACE_4)
                    .width(SizeRule::fill(1))
                    .child(Text::title("通知设置"))
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_3)
                            .width(SizeRule::fill(1))
                            .child(
                                Switch::new("新邮件通知")
                                    .checked(state.notifications)
                                    .on_change(Msg::NotificationsChanged),
                            )
                            .child(Spacer::new())
                            .child(
                                Text::caption(if state.notifications { "已开启" } else { "已关闭" })
                                    .tone(TextTone::Muted),
                            ),
                    )
                    .child(
                        Checkbox::new("播放提示音")
                            .checked(state.sound)
                            .disabled(state.saving)
                            .on_change(Msg::SoundChanged),
                    )
                    .child(
                        Checkbox::new("自动回复")
                            .checked(state.auto_reply)
                            .disabled(state.saving)
                            .on_change(Msg::AutoReplyChanged),
                    )
                    .child(
                        Select::new(
                            "摘要频率",
                            Some(state.digest),
                            [
                                SelectOption::new(Digest::Immediately, "立即发送"),
                                SelectOption::new(Digest::Daily, "每日汇总"),
                                SelectOption::new(Digest::Weekly, "每周汇总"),
                            ],
                        )
                        .open(state.digest_open)
                        .disabled(state.saving)
                        .on_change(Msg::DigestChanged)
                        .on_open_change(Msg::DigestOpenChanged),
                    )
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_2)
                            .width(SizeRule::fill(1))
                            .child(Spacer::new())
                            .child(
                                Button::secondary("恢复默认")
                                    .disabled(state.saving)
                                    .on_press(Msg::Reset),
                            )
                            .child(
                                Button::primary("保存")
                                    .disabled(state.saving)
                                    .loading(state.saving)
                                    .on_press(Msg::Save),
                            ),
                    ),
            )
    }

    #[test]
    fn settings_sample_compiles_and_validates() {
        let state = SettingsState {
            notifications: true,
            sound: false,
            auto_reply: true,
            digest: Digest::Daily,
            digest_open: false,
            saving: false,
        };
        settings(&state).validate().expect("设置页样例必须通过组件校验");
    }
}
```

要点：`Switch`/`Checkbox` 的 `on_change` 直接传枚举元组变体构造器（`Msg::NotificationsChanged: fn(bool) -> Msg`），状态由父层写回 `.checked`；`Select` 的 `value` 是父层 `Option<Digest>`，打开状态 `open` 也是父层属性，`on_open_change` 只报告请求（`Msg::DigestOpenChanged: fn(bool) -> Msg`），应用在 update 中把 `digest_open` 写成请求值；`on_change` 只在提交了不同选项时发一次；保存中禁用控件并让保存按钮 loading。

符号依赖：`Switch`/`Checkbox`（M5 批 2）、`Select`/`SelectOption`（M5 批 4；依赖 M4 浮层 + Listbox + typeahead + 虚拟化）、`Button`（M5 批 1）、`Surface`（M5 批 1）、`Text`/`TextTone`（M4 `task-28`）、`HStack`/`VStack`/`Spacer`/`SizeRule::fill`（M4 布局与 Box 核心）。

### 6.6 样例与 M5 批次的启用顺序

| 样例 | 最早可编译时点 | 依赖 |
| --- | --- | --- |
| 样例二（写邮件） | M5 批 2 完成 + M4 文本输入接线 | TextField/TextArea/Button/Surface/Text/布局/TextInputState |
| 样例一（邮件列表） | M5 批 3 完成 + M4 滚动与虚拟化 | ListRow/VirtualList/VirtualListState/IconButton/Icon/Text/布局 |
| 样例四（工作台） | M5 批 3 完成 + M4 布局/ScrollArea/SplitPane/虚拟化 | Adaptive/SplitPane/ScrollArea/Tabs/ListRow/VirtualList/Surface |
| 样例三（删除确认） | M5 批 4（Dialog）完成 + M4 浮层 | Dialog/DismissReason/Button/Text/布局 |
| 样例五（设置页） | M5 批 4（Select）完成 | Switch/Checkbox/Select/Button/Surface/Text/布局 |

批 1 完成时先加一段只覆盖批 1 符号（`Surface`、`Text`、`Icon`、`IconButton`、`Button`、`Divider`、`Badge`、`Image` 可构造部分）的编译样例，验证 `Element<M>`、`Into` 转换、`on_press`、`AccessibleName` 与布局衔接；其后每批把对应样例模块并入 `component_api_samples.rs`；五段全部通过是该契约的验收时点。

## 7. 当前 main 缺失的符号与提供者

### 7.1 基线 main `12ab31b` 已有（修订时 `8033b3b` 另已合入 `task-30` 动效运行时）

`tokens`（106 个句柄）、`Theme`、`Host`、`UiScale`、`geometry::{Point, Size, Rect}`、`Clock`/`SystemClock`/`ManualClock`、`UiError`（无公开构造）、`testing`（仅 `test-support`）、`Box` 与 `SizeRule::fixed`（固定/偏移/矩形裁剪切片）。这些都不需要为组件 API 改名。

### 7.2 已在任务板（修订时进度）

| 契约符号 | 提供者 | 说明 |
| --- | --- | --- |
| `SizeRule::hug()`、`SizeRule::fill(weight)`、`SizeRule::fixed`、Box 测量/排布/命中/基线 | `task-26` Box 核心 | 契约只用 `SizeRule::hug/fill/fixed` 三个构造器；`fill(0)` 按 1 |
| `Text`、`TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow` | `task-28` 排版核心（已合入 main） | 公开 `Text` 构建器；名字与 §3.8/§5.1 一致（lead 裁定：`TextWrap`、构造器 `impl Into<String>`、公开 `TextRole`；`Text` 不提供装饰性隐藏）；`Text → Element<M>` 由 `m4-element` 提供；`Node::Text` 与绘制由 `task-29` 接入（已合入） |
| `TextInputModel`（内核编辑值类型） | `task-27` 文本输入内核 | 纯值、`&mut self` 语义的内核；命名已由 lead 裁定（§10.1 第 1 条） |
| `TextInputState`（父层共享句柄） | M4 文本输入接线任务 | 可克隆、`&self`、内部可变，包装 `TextInputModel`；`TextField`/`TextArea` 绑定它（§10.1 第 1 条） |
| `UiError::new`（公开构造） | M4 元素/运行时任务（lead 裁定 §10.1 第 13 条） | `gelv_components` 校验需要构造 `UiError`；当前 `UiError::new` 是 `pub(crate)`；由 M4 元素/运行任务提供公开构造 |
| 语义节点/角色/状态/动作/快照内部接口 | `task-32` 无障碍语义模型 | 组件挂语义的内部接口；`AccessibleName` 可随之或随适配层落位 |
| 颜色值/合成/度量 helper、动效运行时 | `task-25`、`task-30`（已合入 main `8033b3b`） | 页面不直接使用；状态层/焦点环/浮层进退/Toast 计时依赖它们 |

### 7.3 尚未在任务板登记、必须先补的 M4 子系统

| M4 子系统（路线图步骤） | 契约符号/能力 | 阻塞 |
| --- | --- | --- |
| 布局原语（第 4 步） | `Element<M>` 与各 `Into<Element<M>>`/`From` 转换、`HStack<M>`、`VStack<M>`、`Grid<M>`、`GridTrack`、`Spacer`、`Adaptive<M>`（`.compact/.medium/.expanded(Element)`，只挂选中分支）、`MainAxis`、`CrossAxis`、`SizeClass`；`SplitPane<M>`、`SplitState`、`SplitRatio`、`SplitDirection` | M5 批 1 起全部组件；`Element<M>` 与基础布局应最先落地；SplitPane 归布局原语（lead 裁定 §10.1 第 2 条）；Adaptive 形状按 lead 裁定 §10.1 第 12 条实现 |
| 焦点、键盘与指针（第 5 步） | 无页面符号；焦点顺序、焦点可见性、键盘激活、指针捕获与命中、焦点滚入 | 所有交互组件的键盘/指针；Dialog 的焦点陷阱与归还；SplitPane 拖拽与键盘调整 |
| 文本输入接线（第 6 步后半） | 公开共享 `TextInputState` 句柄（`Clone`、`&self`、包装 `TextInputModel`、`single_line/multiline/text/set_text/replace_text_with_history`）、IME、光标/选区绘制与滚入、textbox 语义 | 样例二；`TextField`、`TextArea` |
| 浮层（第 9 步） | 每窗口浮层宿主、锚定/避让/翻转/平移/视口约束、模态 scrim/inert、焦点陷阱/初始焦点/归还、`DismissReason`、`OverlayPlacement`/`OverlaySide`/`OverlayAlign`、Toast 区域与 live region、退场动效 | `Dialog`、`Popover`、`Menu`、`Select`、`Tooltip`、`ToastHost`；样例三、五 |
| 滚动与虚拟化（第 10 步） | `ScrollState`、`ScrollAlign`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollArea<M>`、`VirtualListState<K>`、`VirtualItemHeight`；滚动条、滚动锚定、稳定 key、可变高度测量、逻辑焦点保持、回收 | 样例一、四；`VirtualList`、`Select` 大选项集、`ScrollArea` |
| 组件运行时与消息宿主（M4 后续任务；入口已由运行时契约冻结） | `Element<M>` 的挂载与 `Element<M>::validate()` 挂点、`UiError` 公开构造；`ViewHost<S, M>`、`MessageSender<M>`、`view/update` 驱动、消息队列/批处理/同帧合并/帧调度；`Adaptive`/`Tabs` 只挂选中分支；把 `Dialog`/`Popover`/`Menu`/`Select`/`ToastHost` 提升到浮层宿主；运行时诊断（重复句柄绑定、重复 key、Image 盒子）；交互原语 `Pressable`/`FocusScope`/`TextInput` 由 `m4-element`/`m4-interaction`/`m4-focus`/`m4-text-wiring` 交付 | 所有交互组件的真实运行、陈列室，以及五段样例在 M5 的编译验证（`validate()` 挂点、组件 `Into` 展开所需的公开原语）与行为测试都依赖它（运行时契约：[2026-12-27-element-runtime-contract.md](../2026-12-27/2026-12-27-element-runtime-contract.md) 与 [component-runtime.md](../../design/liyunian-gelv/component-runtime.md)） |
| 图像资源/解码/缓存（lead 将登记 `m4-image` M4→M5 前置任务） | `ImageSource` 不透明句柄、后台解码、取消、按窗口内存缓存、失败记录、盒度量与元数据 | `Image`（M5 批 1） |
| 字段框架（M4 输入/语义/焦点之上的内部节点；M5 批 2 组件内） | 无新增页面符号；字段纵向结构、消息区、错误让位、标签点击聚焦、无障碍关联与错误播报 | `TextField`、`TextArea`、`Select`、`RadioGroup` 的呈现与语义 |

### 7.4 M5 组件（任务尚未登记）

| 批次 | 组件与页面符号 | 依赖的 M4 子系统 |
| --- | --- | --- |
| 批 1 展示与操作 | `Text`（重导出）、`Icon`/`IconName`、`Image`/`ImageSource`/`ImageFit`、`Surface`、`Divider`、`Badge`、`Button`、`IconButton`、`ControlSize`、`IconSize`、`AccessibleName`（重导出） | `Element<M>`/布局、排版、颜色、状态层与动效、图像资源、焦点/指针 |
| 批 2 输入（不含 Select） | `TextField`、`TextArea`、`TextAreaHeight`、`Checkbox`、`RadioGroup`/`RadioOption`/`RadioGroupDirection`、`Switch`、`TextInputState`（重导出）、字段框架 | 文本输入接线、焦点/键盘、语义、状态层、颜色、滚动（TextArea 内部滚动） |
| 批 3 组织与集合 | `ListRow`、`Tabs`/`TabItem`、`ScrollArea`（重导出）、`SplitPane`（重导出）、`VirtualList`/`VirtualItemHeight` | 布局（Adaptive/SplitPane）、滚动与虚拟化、焦点、语义、状态层 |
| 批 4 浮层与反馈 | `Tooltip`、`Popover`、`Menu`/`MenuItem`/`MenuEntry`、`Dialog`/`DialogSize`、`Toast`/`ToastHost`/`ToastHostState`/`ToastId`/`ToastEndReason`、`Spinner`、`Progress`、`StatusTone`；最后 `Select`/`SelectOption` | 浮层宿主与模态、焦点陷阱/归还、Listbox/typeahead、虚拟化、动效、语义、状态层 |

## 8. 编译验证计划

### 8.1 文件位置与结构

- 最终位置：`gelv/components/tests/component_api_samples.rs`（M5 的 `gelv-components` 集成测试）。内容就是 §6 的五个 `mod`（含各自的 `#[test]`），按 §6.6 的启用顺序逐步并入：批 1 先加只覆盖批 1 符号的编译样例（`Element<M>`、`Into`、`Surface`/`Text`/`Icon`/`IconButton`/`Button` 及布局衔接），批 2 并入样例二，批 3 并入样例一与样例四，批 4 并入样例三与样例五。全部并入即完成本契约的编译验收。
- 测试不启动 GPUI 应用、不开窗口：它在普通测试进程里调用视图函数并断言 `validate().is_ok()`；需要真实窗口的行为/截图/语义测试属于各组件任务与陈列室，不放在本文件。这样五个样例可在一个测试二进制里共存。
- 每个样例的 `#[test]` 只证明公开形状成立且静态校验通过；事件/键盘/焦点/无障碍/视觉由 M5 各组件任务按 engineering-foundation §7 的完成定义交付。
- 编译样例（`#[test]` 里的 `validate().expect(...)` 与返回 `Element<Msg>` 的视图函数）依赖 M4 元素/运行时任务交付的 `Element<M>`、`Element::validate()` 挂点与 `UiError` 公开构造；样例本身不引用未定的宿主入口名。该任务与 `Host`/组件宿主入口是 M5 编译验证的前置（§8.5 第 6 条）。
- M5 若最终把 crate 命名或目录定为等价结构，文件名保持 `component_api_samples.rs`，内容不变；样例代码不应改写以迁就实现。

### 8.2 编译面守卫（M5 的 `gelv-components` 与 `gelv-ui` 同法）

- `gelv/components/tests/api_surface.rs`：公开导出清单快照（模块与名字）、公共源码扫描禁 GPUI 标识符（`gpui`、`Window`、`App`、`Entity`、`Styled` 等）、公共签名扫描裸值类型（`f32/f64/u32/i32/usize` 只允许出现在白名单的计数/权重/比例/进度位置，`&str`/`String` 只允许文本内容/标签/名称参数，不接受 `Color`/`Length` 值）、`STYLE_SURFACE_FILES` 登记组件构造器文件、README 公开 API 清单同步；`gelv/ui` 现有 `tests/api_surface.rs` 的 `PUBLIC_FILES`/`STYLE_SURFACE_FILES` 继续覆盖新增的 M4 公开文件。
- `gelv/components/tests/compile_fail.rs` + `tests/ui/*.rs`（trybuild）：反面用例至少包括——裸颜色/裸 padding/裸字号/裸圆角/裸尺寸作为链式参数（`.background("#fff")`、`.padding(8.0)`、`.size(14.0)`、`.radius(4.0)`）；不存在的样式入口（`.blue()`、`.rounded()`、`.on_click(...)`、`.tabindex(0)`）；把 `&str`/`String` 当 `Element<M>` 或当槽位传；`IconButton::new(Icon::Close)` 缺可访问名称；`Image::new(source)` 缺 alt；`Select::new` 缺 label；页面 crate 不依赖 `gpui`，任何 GPUI 类型不能出现在公开签名或页面调用里。预期 `.stderr` 逐条审阅。
- 行为层面的负向/边界测试（disabled/loading 不激活、重复触发、空名称、空标签、重复选项值、重复 key、同一 `TextInputState` 双重绑定、`Adaptive`/`Tabs` 未选分支不挂载）归属各组件与运行时任务；本契约的校验表（§5.6）是它们的输入。

### 8.3 验证命令（M5 起，worktree 根目录，Rust 1.101.0）

```powershell
cargo test -p gelv-components --test component_api_samples
cargo test -p gelv-components --test api_surface
cargo test -p gelv-components --test compile_fail
cargo test -p gelv-components --test component_api_samples -- --nocapture   # 需要看样例失败信息时
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
```

### 8.4 不在 M4 造空组件壳

M4 不创建 `gelv/components` 的占位实现、空 `Element` 包装、假 `Button`/`TextField` 类型或可让样例误过的 stub；M4 只交付 §7.3 的原语与机制。语法形状可以在 M4 原语自己的 pass 样例/trybuild 里验证（`Element<M>`、`.child()`、`Into<Element<M>>`、`SizeRule`、`tokens`、`AccessibleName`），这些测试属于原语 crate，不改写组件契约。五段样例在符号真实存在前保持“未编译”，作为 M5 的验收输入而不是 M4 的假绿。

### 8.5 任务依赖（从本契约看）

1. `task-26`（`SizeRule::hug/fill`）+ `task-28`（`Text`/枚举）+ `task-29`（文本绘制）先于任何含文字的组件；
2. M4 布局任务给出 `Element<M>`、`From` 转换与 `HStack/VStack/Grid/Spacer/Adaptive`，是 M5 批 1 的硬前置；`SplitPane` 同在这条线；`Element<M>::validate()` 挂点、`UiError` 公开构造与组件宿主入口由 M4 元素/运行时任务提供（入口名待运行时契约冻结）；
3. M4 焦点/键盘/指针、颜色/状态层、动效、语义模型、文本输入接线分别被批 1（Button/IconButton/Text/Image）、批 2（字段）、批 3（列表/滚动/分隔）、批 4（浮层/反馈）依赖；
4. M4 浮层是 `Dialog`/`Popover`/`Menu`/`Tooltip`/`ToastHost` 与 `Select` 的硬前置；M4 滚动与虚拟化是 `ScrollArea`/`VirtualList`/`Select` 大选项集的硬前置；
5. M4 图像资源/解码/缓存是 `Image` 的硬前置（lead 将登记 `m4-image`）；
6. 组件运行时/消息宿主是真实交互、陈列室运行以及五段样例在 M5 的编译验证（`Element::validate()` 挂点、`Host`/组件宿主入口）与行为测试的硬前置；入口名待运行时契约冻结（lead 裁定 §10.1 第 10、13 条）；
7. M5 批 1 → 批 2 → 批 3 → 批 4 的样例并入顺序见 §6.6；全部并入并通过即本契约验收。

## 9. 设计文档同步

本轮修订同步了以下结果文档（结果文档只写当前成立的设计）：

1. `component-api.md`：
   - §3.1：删除“以上是语法示意，不是最终函数签名”，改为指向本契约记录；把 `.children([Text..., Button...])` 的异构数组示意改为 `.child(...)` 链——冻结 API 的 `children` 只接受同类型/迭代器（Rust 数组约束），异构子元素用 `child`；Dialog 的 `actions([Button..., Button...])` 与 Button 的调用形状保留不变。
   - §8 末段：把“在 M4 适配层边界任务中验证并写入契约”的过程表述改为当前事实：五段样例是验收样例，冻结的精确签名、句柄归属、事件与消息边界、槽位类型与符号依赖记录在本契约记录中；样例在 M5 组件壳落地后成为编译验收测试。
   - §9：由“底座确定后冻结的细节”改为“冻结的 API 契约”，去掉“等底座拍板”语境，写明页面元素与消息泛型、回调两种形式与浮层关闭协议、子元素/槽位类型、句柄归属、无障碍名称与封口，并指向本记录；回调条补充浮层关闭请求协议。
2. `kernel-components.md`：
   - §2.1 事件条：补充浮层关闭请求协议（组件设置了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；打开请求只走 `on_open_change(true)`），并指向 `overlays.md` §6.2；Menu、Popover、Dialog 的事件条注明该协议。
   - ListRow：`leading`/`trailing` 是命名槽位，放头像、图标或行内动作；`title`/`description`/`meta` 是纯文本字段（`title` 必需且为名称来源，`description` 与 `meta` 默认单行省略）；事件统一为 `on_press`，行激活（Enter/Space 或指针单击）时发出；约束条相应改为由 leading/trailing 内容或产品行组合。
   - VirtualList：属性中的“活动/选中 key”改为父层受控的选中 key（`selected_key`，用于 roving 焦点落点与集合语义）；活动项（roving 焦点）是按稳定 key 保留的组件内部短暂状态，不是父层属性也不产生事件；行为条写明方向键/Home/End 只移动活动项，Enter/Space 或指针单击调用行的 `on_press`。
3. `overlays.md`：
   - §6.2 关闭原因：变体集合加入 `CloseButton`；补充关闭请求事件协议（同一关闭请求只发一个关闭事件：组件设置了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；打开请求只走 `on_open_change(true)`）。

未由本记录修改：`docs/roadmap.md`、`docs/todo.md`（SplitPane/ScrollArea/Text 与 M5 批 3 的措辞由 lead 同步）；`field-framework.md`、`listbox.md`、`toast.md`、`radio-group.md`、`icon-set.md`、`image-assets.md`、`scrolling.md`、`layout-responsive.md`、`text-input.md`、`typography.md` 与本契约一致或只涉及由对应任务负责的细节。`text-input.md` §2.3 的 `TextInputState` 指父层句柄，与裁定一致；内核值类型 `TextInputModel` 的命名可在文本输入任务更新该文档时补记（本记录不改该文档）。

## 10. 已裁定事项与遗留

2026-12-27 lead 审查后对原 16 项逐条裁定如下；除注明遗留外，均已按裁定写入本记录与相关设计文档（见 §9）。

### 10.1 已裁定（2026-12-27）

1. **文本输入命名（已解决）。** 内核值类型是 `TextInputModel`（纯值、`&mut self` 语义，`task-27`）；页面可见的 `TextInputState` 是 M4 文本输入接线任务交付的父层共享句柄，包装 `TextInputModel`（`Clone`、`&self`、内部可变）。`TextField`/`TextArea` 接收 `TextInputState`。
2. **SplitPane / ScrollArea / Text 归属。** 单一公开类型放 `gelv_ui`（M4 布局 / 滚动与虚拟化 / 排版交付），`gelv_components` 在 M5 重导出；M5 批 3 不再造第二套壳。`docs/roadmap.md`、`docs/todo.md` 中对应措辞由 lead 同步。
3. **VirtualList 的活动项与事件。** `selected_key` 是父层受控属性；roving 活动项是组件上下文按稳定 key 保留的内部短暂状态，不发消息；方向键/Home/End 只移动活动项并滚入视野，Enter/Space/指针单击调用行自己的 `on_press` 完成选择与激活；当前不加 `on_select`。`kernel-components.md` 的 VirtualList 措辞已同步。
4. **ListRow 内容模型。** `title`/`description`/`meta` 是纯文本字段（`title` 必需且为名称来源；`description`/`meta` 默认单行省略），`leading`/`trailing` 是 `Element` 槽位；`kernel-components.md` 的 ListRow 措辞已同步。
5. **子元素写法。** 页面用 `.child(...)` 链追加异构子元素；`.children(...)` 接受同类型数组或迭代器；`component-api.md` §3.1 已按此同步。
6. **Checkbox/Switch 的 invalid。** 保留 `.invalid(bool)`，错误文字由页面旁置（不只靠颜色）。
7. **IconButton::new 默认变体。** `IconButton::new` 等价 `quiet`；`primary`/`secondary`/`quiet`/`danger` 构造器保留。
8. **浮层关闭协议。** 同一次关闭请求只发一个关闭事件：设置了 `on_dismiss` 的组件只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；打开请求只走 `on_open_change(true)`。`overlays.md` §6.2 与 `kernel-components.md` §2.1 及 Menu/Popover/Dialog 事件条已同步。
9. **DismissReason。** 变体集合为 Escape、OutsidePress、AnchorLost、TriggerActivated、CloseButton、Programmatic；`overlays.md` §6.2 已同步加入 `CloseButton`。
10. **组件运行时/消息宿主。** lead 已确认需要 M4 后续任务：`Element<M>` 的 `view/update` 挂载与 `Host`/组件宿主入口（候选入口是 `gelv_ui` 的 `Element` + 运行时宿主；具体 API 在布局/焦点接口就绪后由 lead 与 gpui-scout 冻结）。契约不冻结未定的入口名；五段样例在 M5 的编译验证（`validate()` 挂点、宿主入口）与行为测试依赖它（§7.3、§8.5）。
11. **图像资源/解码/缓存。** lead 将登记 `m4-image` 作为 M4→M5 前置任务；`ImageSource` 保持不透明来源句柄（§7.2/§7.3 已改写）。
12. **Adaptive。** 冻结 `Adaptive::new().compact/medium/expanded(Element)`；只挂载选中方案；三个方案共享父层句柄以在断点切换时保留状态；布局任务按此形状实现。
13. **validate() 与 UiError 公开构造。** 接受 `Element<M>::validate()` 与 `UiError` 公开构造；由 M4 元素/运行任务提供，记为后续任务依赖（§7.3、§8.5）。
14. **页面级 autofocus/程序化聚焦。** 暂缓，不阻断 M5/M6；记入 §10.2 遗留，不再作为待确认项。
15. **文本输入 on_change。** `TextField`/`TextArea` 的 `on_change` 无载荷；`TextInputState` 是已提交文本的唯一数据源，应用读 `state.text()`。
16. **Toast 宿主。** `ToastHost` 作为视图树挂载点（运行时提升到 `layer.toast`），不改为自动挂载。

### 10.2 遗留（不阻断本契约）

- **页面级 autofocus/程序化聚焦**：焦点句柄不泄漏给页面；M6 若需要“打开写邮件时聚焦收件人”，由焦点子系统给出不暴露句柄的公开命令（如 `TextField::autofocus(bool)` 或组件宿主命令）时再补；当前不阻断 M5/M6。
- **组件运行时/消息宿主**：入口已由[2026-12-27-element-runtime-contract.md](../2026-12-27/2026-12-27-element-runtime-contract.md)（设计条款 [component-runtime.md](../../design/liyunian-gelv/component-runtime.md)）冻结为 `ViewHost<S, M>` / `MessageSender<M>`；实现任务（`m4-element`、`m4-interaction`、`m4-host-runtime` 等）待 lead 登记，不影响 M5 编译样例（纯 `validate()`）。
- **图像资源/解码/缓存任务**：`m4-image` 待 lead 登记；`ImageSource` 不透明句柄与 `Image` 形状已冻结。
- **文档同步**：`docs/roadmap.md`、`docs/todo.md` 中 SplitPane/ScrollArea/Text 与 M5 批 3 的措辞由 lead 同步；`text-input.md` §2.3 的 `TextInputState` 与裁定一致，内核值类型 `TextInputModel` 的命名可在文本输入任务更新该文档时补记。

## 11. 参考与核对来源

- 设计：[component-api.md](../../design/liyunian-gelv/component-api.md)、[kernel-components.md](../../design/liyunian-gelv/kernel-components.md)、[field-framework.md](../../design/liyunian-gelv/field-framework.md)、[listbox.md](../../design/liyunian-gelv/listbox.md)、[toast.md](../../design/liyunian-gelv/toast.md)、[radio-group.md](../../design/liyunian-gelv/radio-group.md)、[icon-set.md](../../design/liyunian-gelv/icon-set.md)、[image-assets.md](../../design/liyunian-gelv/image-assets.md)、[text-input.md](../../design/liyunian-gelv/text-input.md)、[typography.md](../../design/liyunian-gelv/typography.md)、[scrolling.md](../../design/liyunian-gelv/scrolling.md)、[overlays.md](../../design/liyunian-gelv/overlays.md)、[layout-responsive.md](../../design/liyunian-gelv/layout-responsive.md)、[focus-keyboard.md](../../design/liyunian-gelv/focus-keyboard.md)、[accessibility.md](../../design/liyunian-gelv/accessibility.md)、[engineering-foundation.md](../../design/liyunian-gelv/engineering-foundation.md)、[ui-foundation.md](../../design/liyunian-gelv/ui-foundation.md)（§7 邮件正文）、[theme-metrics.md](../../design/liyunian-gelv/theme-metrics.md)（§5 度量刻度）。
- 现状与交接：[base-selection.md](2026-12-26-base-selection.md) §6（M4 交接事实、组件 API 与句柄归属、邮件正文）、[gelv/ui README](../../../gelv/ui/README.md) §3/§10 与 `gelv/ui/src` 公开 API（`Box`、`SizeRule`、`tokens`、`Host`、`UiError`、`geometry`、`time`）；`gelv/ui/tests/ui/pass_box_public_api.rs`、`gelv/ui/tests/api_surface.rs`（守卫做法）。
- 任务板：`task-25`–`task-32`（M4 并行子系统）与 `task-31`（本任务）；`docs/roadmap.md` M4 步骤 1–10、M5 四批；`docs/todo.md` M4 条目。lead 将登记 `m4-image`（图像资源/解码/缓存）与组件运行时/消息宿主任务（§10.1 第 10、11 条）。
- 核对过的 WIP：`task-26`（Box 核心，未写完）、`task-27`（`text_input.rs` 的 `TextInputModel` 值类型，按裁定重命名进行中；页面 `TextInputState` 共享句柄由 M4 文本输入接线任务交付）、`task-28`（排版核心，尚为干净）、`task-30`（`motion.rs`，已合入 main `8033b3b`）、`task-32`（语义模型，尚为干净）。
- lead 审查裁定（2026-12-27）：见 §10.1；本轮修订同步了 `component-api.md`、`kernel-components.md`、`overlays.md`，并 `git merge main`（`8033b3b`，无冲突）。
- 运行时契约扩展（2026-12-27，本记录之后）：[2026-12-27-element-runtime-contract.md](../2026-12-27/2026-12-27-element-runtime-contract.md) 与 [component-runtime.md](../../design/liyunian-gelv/component-runtime.md)；本记录 §3.2/§3.8/§5/§7.3/§10.2 的 `From`→`Into` 修正与 `ViewHost` 入口指向来自该任务。
- lead 运行时审查裁定（2026-12-27，见运行时契约记录 §6.1）：排版按 `TextWrap`/`impl Into<String>`/公开 `TextRole` 对齐，`Text → Element<M>` 由 `m4-element` 提供，`Text` 不提供装饰性隐藏；本记录 §3.8/§5.1/§7.2 的 `Text` 调项已按此更新。


## 12. 实现落地后的已裁定偏差与新增公开原语（2026-12-27 API 审计）

> 本节由 2026-12-27 API 契约与导出核对任务（[2026-12-27-api-audit.md](../2026-12-27/2026-12-27-api-audit.md)）对照 `integrate` 实现（`62ae425`，含全部 M4 运行时与 M5 组件）追加；§1–§11 保留冻结与当时裁定时的表述，凡与本节冲突处以本节为准。以下条目均为已落地并冻结的公开契约（已裁定）。

### 12.1 全局与新增公开原语

- **`Element<M>: Clone`**（lead 已裁定，M5 批 3）：克隆共享同一不可变 `Rc` 节点（非深拷贝）；`Element<M>` 公开 `validate() -> Result<(), UiError>`、`diagnostic(impl Into<String>) -> Self` 与语义附着方法 `semantic_id`/`semantic_scope()`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live`（`semantic_scope` 无参数）；`From<Box>`、`From<Text>`、`From<VirtualList<K, M>>` 等由 `gelv_ui` 实现。
- **`Frame<M>`**（已裁定）：`gelv_ui::layout::Frame`（`gelv_ui` 根重导出 `Frame`），带样式的行/列容器原语：`row()/column()/gap/justify/align/width/height/min_width/min_height/padding/padding_x/padding_y/background/border/radius/elevation/clip/child/children`；供 `Surface`/`Button`/`Switch`/`Tabs` 等组件展开，`gelv/gallery` 与 `gelv/samples` 也直接 `use gelv_ui::Frame` 做页面级容器。**`gelv_components` 不重导出 `Frame`**（当前导出缺口；页面经 `gelv_ui` 使用）。
- **`ImageView<M>` / `ImageSource` / `ImageFit`**（已裁定）：低层原语 `gelv_ui::image::ImageView<M>`：`new(source, alt: impl Into<AccessibleName>)`、`decorative(source)`、`fit(ImageFit)`、`radius(Token<Length>)`、`width(SizeRule)`、`height(SizeRule)`、`on_load(M)`、`on_error(M)`；默认 `Cover` / `tokens::RADIUS_3` / `Hug`。`gelv_components::Image<M>` 转发 `ImageView<M>` 并重导出 `ImageSource`、`ImageFit`。
- **`IconGlyph` / `IconName` / `IconSize`**（已裁定）：`IconName = gelv_ui::Icon`（14 个 v0 名的闭集；`name()` 给连字符名）；组件 `Icon` 提供 14 个关联常量 `Icon::Check` 等（值为 `IconName`）、`new(IconName)`、`size(IconSize)`（默认 `Md`）、`tone(TextTone)`（默认 `Primary`）、`accessible_name(impl Into<AccessibleName>)`；`IconSize` 重导出 `gelv_ui::IconSize`（`Sm`/`Md`/`Lg`，`token()`/`dp(&Theme)`）。组件 `Icon` 展开为 `gelv_ui::icons::IconGlyph`（`new`/`size`/`tone`/`decorative`/`accessible_name`，`From<IconGlyph> for Element<M>`），默认装饰性；`accessible_name` 后成为信息性（`Role::Image` + 名称）。
- **`VirtualList<K, M>` / `VirtualListState<K>` / `VirtualItemHeight`**（已裁定）：`VirtualList<K, M>` 定义在 `gelv_ui` 的私有模块 `virtual_list`（公开路径 `gelv_ui::VirtualList`；`K: Clone + Eq + 'static`、`M: Clone + 'static`）：`new(count, key_at: impl Fn(usize) -> K + 'static)`、`item(impl Fn(usize) -> Element<M> + 'static)`、`state(VirtualListState<K>)`、`item_height(VirtualItemHeight)`、`selected_key(Option<K>)`、`overscan(usize)`、`width/height(SizeRule)`；`From<VirtualList<K, M>> for Element<M>`。`gelv_components::VirtualList` 只是 `pub use gelv_ui::VirtualList`（**不是** M5 独立壳）。`VirtualListState<K>`、`VirtualItemHeight::{Fixed, Estimated}`（`fixed`/`estimated`）由 `gelv_ui::scroll` 提供并在 `gelv_components` 重导出。默认 `item_height = Estimated(tokens::SPACE_10)`、`overscan = 4`、宽高 `Fill(1)`。
- **`Select` / `SelectOption` / Listbox 内部契约**（已裁定）：`Select<V, M>::new(label, value: Option<V>, options: impl IntoIterator<Item = SelectOption<V>>)`；`SelectOption<V>::new(value, label)` + `disabled(bool)`；`V: Clone + PartialEq + 'static`。`Listbox` 不是公开组件：它是 `Select` 的 `Popup` 内容里的内部组合（`FocusScope(Role::ListBox)` + `ScrollArea` + `Pressable(Role::ListBoxOption)` 选项），由 `Select` 触发控件（`Pressable(Role::ComboBox)`，带 `expanded`/`required`/`read_only`/`value` 语义）持有；契约 §5.7 的「Listbox 是 Select 内部契约」按此落地。
- **`Pressable<M>` 的已裁定新增**（已裁定）：除契约原有构造外，新增 `required(bool)`、`read_only(bool)`、`value(impl Into<String>)`、`expanded(bool)`（语义 `states`/`value`，`Select` 触发控件使用）与 `focus_text_input(TextInputState)`（激活只把焦点交给绑定输入、不产生消息）；另有语义方法 `semantic_id`/`name`/`description`/`role`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live` 等。`InteractionState` 访问器：`hovered`/`pressed`/`focus_visible`/`disabled`/`loading`/`selected`/`invalid`/`checked() -> ToggleState`/`expanded`。
- **`FocusScope<M>` 的已裁定新增**（已裁定）：`new(content)`、`roving(RovingFocus)`、`trap(bool)`、`required(bool)`、`invalid(bool)`、`disabled(bool)`、`role`/`name`/`description` 与语义附着方法（RadioGroup 组级使用）。
- **`ToastHost` / 浮层类型重导出与同名消歧**（已裁定）：`gelv_components` 重导出 `DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`ToastEndReason`、`ToastId`、`ToastHostState`、`ToastTone`；**不重导出** `Popup`/`Modal`/`Tooltip`/`gelv_ui::overlays::ToastHost`（避免与 `gelv_components::Tooltip`/`ToastHost` 组件同名冲突；页面经 `gelv_ui` 用低层原语）。`gelv_components::ToastHost<M>` 是 M5 包装组件：`new(ToastHostState<M>)`、`on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)`；`gelv_ui::overlays::ToastHost` 是低层原语。`ToastTone` 定义在 `gelv_ui::overlays`（`Info`/`Success`/`Warning`/`Danger`；`Toast::info/success/warning/danger` 映射）。
- **`Toast::validate()`**（已裁定）：`Toast` 不是元素节点，`ToastHostState` 是 `gelv_ui` 共享句柄，空消息/空动作标签无法进入 `Element::validate()`；因此 `Toast<M>` 提供 `pub fn validate(&self) -> Result<(), UiError>`（`Toast 消息不能为空`、`Toast 动作标签不能为空（可访问名称来源）`），并实现本地 trait `IntoToastSpec<M>` 供 `ToastHostState::push`（`ToastSpec::new(tone, message)` + `.action` + `.dismissible`）。
- **`ControlSize`**：`Sm`/`Md`/`Lg`；`token() -> Token<Length>`（`size.control.sm/md/lg`）、`icon_size() -> IconSize`（`size.icon.sm/md/lg`）、`ALL`。
- **`RadioGroup` / `RadioOption` / `RadioGroupDirection`**：`RadioGroup::new(label, value: Option<V>, options: impl IntoIterator<Item = RadioOption<V>>)`，`RadioOption::new(value, label)` + `disabled(bool)`；`RadioGroupDirection::{Vertical, Horizontal}`；`V: Clone + PartialEq + 'static`。
- **`DialogSize`**：`Sm`/`Md`（默认）/`Lg`（3/4/5 × `space.10`）。
- **`Menu` / `MenuItem` / `MenuEntry`**：`MenuEntry<K>`（`#[non_exhaustive]`）为 `Item(MenuItem<K>)`/`Separator`；`MenuItem::new(key, label)` + `icon`/`shortcut`/`disabled`。
- **`SizeRule::fill(FillWeight)`（不是 `u16`）**（已裁定）：`FillWeight(u32)` 在 `gelv_ui::box_model`（`ONE`/`TWO`/`THREE`/`new(u32)`/`value()`），经 `gelv_components::box_model::FillWeight` 使用（`gelv_components` 根只重导出 `box_model` 模块，不直接导出 `FillWeight`）。本记录 §3.6/§3.9/§4 与 §6 样例里 `SizeRule::fill(1)` 的写法一律按 `SizeRule::fill(FillWeight::ONE)` 理解。

### 12.2 错误文本与诊断的落地口径（对照 §5.6）

以下为实际实现（`gelv/components/src`、`gelv/ui/src`）与本记录 §5.6 表的差异或补充：

- `Select`/`RadioGroup` 重复值：`Select 选项值重复：第 i 项与第 j 项`、`RadioGroup 选项值重复：第 i 项与第 j 项`（用序号，不是 `<value 的 Debug 摘要>`；`V` 无 `Debug` 约束）。`Select` 另有 `Select 选项标签重复：第 i 项与第 j 项（标签）`（去空白后比较）。
- `Tabs`：`Tabs 标签 key 重复`、`Tabs 选中 key 不在标签集合`、`Tabs 选中标签缺少面板`、`Tabs 至少需要一个标签`、`TabItem 标签不能为空（可访问名称来源）`；**`Tabs 标签 key 为空` 未实现**（`K: Clone + Eq` 无 `Display`/`AsRef<str>`，记录为缺口）。`Menu` 的空 key 仅 `&'static str`/`String` 可判定：`Menu 菜单项 key 不能为空`。
- `Text::max_lines(0)`：`Text::max_lines` 做 `lines.max(1)` 夹取，**不产生** `Text 的 max_lines 必须 ≥ 1` 静态诊断（§5.6 该行未实现）。
- 重复绑定诊断（运行时）：实际文本是 `TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件`（按控件 owner id 定位，不是组件标签/名称）；运行时与测试断言前缀 `TextInputState 同时被` 与 `一个缓冲区只能有一个可编辑控件`。
- 组件内其余实际错误文本（§5.6 未列全，已由 `component_api_samples` 的错误表覆盖）：`Badge 文本不能为空（含义由文本表达）`、`Checkbox 缺少标签（可访问名称来源）`、`Switch 缺少标签（可访问名称来源）`、`ListRow 标题不能为空（可访问名称来源）`、`Tooltip 提示文本不能为空`、`Popover 缺少内容`、`Menu 缺少菜单项`、`MenuItem 缺少标签（可访问名称来源）`、`Menu 菜单项 key 重复：第 i 项与第 j 项`、`Select 缺少选项`、`Select 选项标签不能为空（可访问名称来源）`、`RadioGroup 缺少选项`、`RadioGroup 选项标签不能为空（可访问名称来源）`、`Toast 消息不能为空`、`Toast 动作标签不能为空（可访问名称来源）`。
- 布局/滚动/虚拟列表诊断（`gelv_ui`，与 §5.6 一致并补充）：`VStack 不支持基线对齐（只有 HStack 支持）`、`Grid 缺少列轨道`、`Adaptive 缺少 Compact/Medium/Expanded 方案`、`SplitPane 缺少第一窗格`、`SplitPane 缺少第二窗格`、`SplitPane 溢出：min_first + min_second > 可用宽度`、`ScrollArea 缺少内容`、`VirtualList 缺少 item 构建器`、`VirtualList 缺少 VirtualListState`、`VirtualList key 重复：index 3 与 index 7`。

### 12.3 五段样例的落地

- 五段样例已按当前实际 API 写入 `gelv/components/tests/component_api_samples.rs` 的 `sample_mail_list`、`sample_compose_form`、`sample_delete_dialog`、`sample_workbench`、`sample_settings` 模块（纯 CPU 构造 + `Element::validate()`）；与 §6 文本的 API 差异有两处：`SizeRule::fill(1)` 改为 `SizeRule::fill(FillWeight::ONE)`（并 `use gelv_components::box_model::FillWeight`）；返回 `Element<Msg>` 的样例函数在尾部补 `.into()`（组件只实现 `Into<Element<M>>`，Rust 不在返回位置做隐式转换，§6 样例代码省略了 `.into()`）。其余调用形状（`VirtualList::new(count, key_at)`、`Tabs::new(selected, tabs)`、`SplitPane::new(direction, state)`、`SplitRatio::percent/HALF`、`Select::new(label, value, options)`、回调解构器直接作映射函数等）与 §6 一致。
- 样例四的 `Adaptive` 三方案共享父层句柄；`VirtualList` 的 `K` 需 `Clone + Eq + 'static`、`M: Clone`。

### 12.4 守卫与 README 修正（2026-12-27）

- `gelv_components` 根导出 80 个名字（含 `box_model`、`tokens`）；`gelv/components/tests/api_surface.rs` 的冻结快照与实现一致。README 名单守卫原先手写 63 个名字（漏 18 个导出名、重复 `Checkbox`），现改为**遍历 `lib.rs` 真实根导出集合**（断言 80 个）并要求 README 以行内代码列出每个名字；`gelv/components/README.md` 中过期的根导出计数（57/74/77/78/79）与 `VirtualList` 自相矛盾表述已更正为 80 与已交付。
- `gelv/ui/README.md` §11 根重导出清单原先漏 `TextInput`、`TextInputState`、`VirtualList` 三个名字；已补全，并在 `gelv/ui/tests/api_surface.rs` 新增 `readme_root_export_list_matches_lib_exports`（README 清单 ↔ `lib.rs` 双向一致守卫）。
- `gelv/components/README.md` 的限制/后续接点中「浮层内容 hook 未合入」「`OverlayLowerHook::permissive` 不挂载交互内容」等表述已更新（`m4-overlays-content` 与 `m4-overlay-followup` 已合入；Select 展开列表缺少专门真实窗口测试、Dialog actions/Menu 项激活缺少本 crate 真实窗口测试仍是覆盖缺口，见审计记录）。
- 已知缺口（不在本契约记录范围、留给对应 lane/lead）：`Frame` 未从 `gelv_components` 重导出（gallery/samples 直接依赖 `gelv_ui::Frame`）；`Tabs 标签 key 为空` 未实现；Select 展开列表（Listbox）无专门真实窗口测试；`Text::max_lines(0)` 无静态诊断；`Image` error 状态的「加载失败」描述未进语义；`SplitPane` 在浮层内容内仍返回可读 `UiError`。详见 [2026-12-27-api-audit.md](../2026-12-27/2026-12-27-api-audit.md)。

