# 元素树基础 `Element<M>` 记录（M4 运行时契约第 1 个实现切片）

- 日期：2026-12-27
- 任务板：`task-39`「M4 元素树 Element<M> 基础：不透明元素、节点协议、Box/Text 转换、校验与守卫」；Timeline `tree-d6410adbbe657be9 / m4-element`
- 分支 / worktree：`task/m4-element`（`D:/Project/Liyunian-worktrees/m4-element`），从 main `e36a1df`（含 component-runtime.md 与运行时契约记录）切出；实现期间 main 合入 elevation（`e0a7803`）与 state（`289746b`）到 `c50b3b4`，随后按 lead 新规以 `git rebase main` 同步（不再 `git merge main`；rebase 到 `3ba563d`，历史线性、无中途 merge 提交）。
- 性质：M4 元素树与组件运行时的**第一个切片**——只做 `Element<M>` 基础（不透明元素、私有节点协议、`From<Box>`/`From<Text>`、静态校验/诊断、`UiError::new` 公开）与对应守卫/文档。布局原语、交互原语（`Pressable`/`FocusScope`）、文本输入接线、滚动、浮层、`ViewHost` 运行时、`SemanticId` 与元素语义附着按运行时契约 §5 拆分留给后续任务；它们在同一条私有节点协议上追加节点，不改变 `Element` 的公开形状。
- 依据：[component-runtime.md](../../design/liyunian-gelv/component-runtime.md) §1–§2/§7、[2026-12-27-element-runtime-contract.md](2026-12-27-element-runtime-contract.md)（尤其 lead 裁定 §6.1）、[2026-12-26-component-api-contract.md](../2026-12-26/2026-12-26-component-api-contract.md) §3、§5.6，以及 main 的 `gelv/ui` README/lib/error/box_model/typography/api_surface/compile_fail。

## 1. 交付了什么

- 新增 `gelv/ui/src/element.rs`（公开 `pub mod element` + 根重导出 `Element`）：
  - `pub struct Element<M: Clone + 'static>`：不透明、拥有型、无生命周期参数、不实现 `Clone`；内部是 `Rc<dyn ElementNode<M>>`，没有公开字段/变体/节点构造器；
  - `Element::validate(&self) -> Result<(), UiError>`：纯函数，前序（节点自身诊断 → 按声明顺序递归子元素）深度优先返回第一条可读诊断；
  - `Element::diagnostic(message: impl Into<String>) -> Self`：只携带一条校验诊断、不绘制不挂载的诊断节点；
  - `From<Box> for Element<M>`：无消息子树（`Box` 子盒仍是 `Box` 结构，不参与元素级诊断）；
  - `From<Text> for Element<M>`：原样持有 `typography::Text`，保留角色/tone/对齐/换行/行数/溢出与全部 `Text` 语义信息供运行时与排版集成消费；不在此塑形/绘制；
  - crate 内私有节点协议 `pub(crate) trait ElementNode<M: Clone + 'static>: 'static`：`diagnostic() -> Option<String>`（默认 None）、`children() -> &[Element<M>]`（默认空）、`as_any() -> &dyn Any`、`kind() -> &'static str`；内部节点 `BoxNode`/`TextNode`/`DiagnosticNode`；crate 内构造 `Element::from_node` 与访问点 `node()`/`as_box()`/`as_text()`（供后续布局/交互/运行时/适配层）。
- 修改 `gelv/ui/src/error.rs`：`UiError::new(impl Into<String>) -> Self` 从 `pub(crate)` 改为公开（`#[must_use]`）；`message()`/`Display`/`Error`/`Clone`/`PartialEq`/`Eq` 行为不变；文档明确 `UiError` 是统一错误类型（适配层失败、元素树静态/运行时诊断、组件作者错误校验共用；业务错误不进此通道）。
- 修改 `gelv/ui/src/lib.rs`：`pub mod element;`、`pub use element::Element;` 与模块文档条目；`pub use` 其余不变。
- 修改 `gelv/ui/tests/api_surface.rs`：`PUBLIC_FILES` 加入 `element.rs`（15 项，合并 text_input.rs 后修正数组长度）；导出模块快照加入 `element`；根重导出快照加入 `pub use element::Element;`；底座禁词表移除裸 `Element`、加入 `ElementId`；新增两条守卫测试（见 §4）。
- 新增测试：`gelv/ui/tests/element.rs`（6 个，纯 CPU）；`element.rs` 内 `#[cfg(test)]` 单元测试（4 个：节点负载与 `kind`、自定义节点协议的遍历/下转型、前序诊断选择、空消息兜底）。
- 新增 trybuild 样例：`tests/ui/pass_element_public_api.rs`（pass）、`fail_element_private_node.rs`、`fail_element_private_protocol.rs`、`fail_element_non_clone_message.rs`（fail + 手审后的 `.stderr`），已接入 `tests/compile_fail.rs`。
- 文档：`gelv/ui/README.md`（§1 已交付/还没做、§3 模块地图与计划清单、§4 新增元素节点、§10 已知限制、§11 公开 API、§12 命令）；本记录。
- 未改：`gelv/ui/src/adapter/`、`contract/`、`paint`、`box_model.rs`、`typography.rs` 等其它 lane 的文件；未改 `Cargo.toml`/`Cargo.lock`（无新依赖）；未改根文件、`docs/design`、任何截图/文本/几何基线（16 Box + 5 文本 + 16 抬升基线全部未动）。

## 2. 模型与节点协议

### 2.1 公开形状

`Element<M: Clone + 'static>` 的公开面与 component-runtime.md §2.1 一致：只有 `validate()` 与 `diagnostic(impl Into<String>)` 两个方法与 `From<Box>`/`From<Text>` 转换。`Element` 不实现 `Clone`、`Debug` 或任何节点访问 trait；没有公开字段/变体/节点构造器；页面不能 `match`、不能访问 `node`、不能构造内部节点（由 trybuild 私有性样例与 `api_surface` 守卫验证）。`M` 不是 `Send/Sync/Copy/Debug` 也能用（集成测试用带 `Rc` 负载的消息类型验证）；`M: Clone + 'static` 是硬约束（非 Clone 消息由 trybuild 拒绝）。

### 2.2 私有节点协议与扩展方式（给 m4-layout / 运行时 / 适配层）

- `Element<M>` 内部是 `Rc<dyn ElementNode<M>>`。`ElementNode<M>` 是 `pub(crate)` trait：`diagnostic()`（节点自身静态诊断，默认 `None`）、`children()`（逻辑子元素切片，默认空）、`as_any()`（类型擦除下转型）、`kind()`（类别短名，失败产物/调试用）。
- 新节点类别在自己的子系统文件里定义 `pub(crate)` 节点类型并实现 `ElementNode<M>`，用 `Element::from_node(node)` 构造元素——不需要改 `Element` 的公开 API，也不需要改 `element.rs`。节点把子元素按逻辑/挂载顺序放在 `children()` 返回的切片里；`Element::validate` 对节点先调用 `diagnostic()`，再按 `children()` 顺序递归。
- 运行时/适配层通过 `element.node()` 拿到 `&dyn ElementNode<M>`（`kind()`、`children()`、`as_any().downcast_ref::<具体节点>()`）；当前三类节点可直接用 `element.as_box()`/`element.as_text()` 拿到 `&Box`/`&Text`。这些访问点与 `from_node` 均为 `pub(crate)`，带 `#[allow(dead_code)]`（运行时/适配层随后续任务使用，当前切片只有 `validate` 路径消费协议）。
- 扩展示例（单元测试 `custom_nodes_extend_protocol_for_traversal_and_downcast` 已用测试分组节点验证）：布局原语可定义 `LayoutNode { children: Vec<Element<M>>, ... }`，实现 `diagnostic()`（缺方案/缺列等作者错误）与 `children()`，用 `from_node` 包成 `Element<M>`；运行时用 `as_any().downcast_ref::<LayoutNode<M>>()` 进入布局。节点可以在自己的文件里给 `Element` 增加构造器（例如 `HStack::into_element`）或实现 `From<HStack<M>> for Element<M>`，只要保持 `Element` 的公开面不变。
- 语义附着（`semantic_id`/`semantic_scope`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live`，component-runtime.md §6.6）本任务**未实现**（lead 说明可由后续交互/语义任务加）：协议已为之留好路径——后续以包装节点（持有内部 `Element<M>` + 相对 `SemanticId` 与关系，`children()` 返回 `slice::from_ref(&self.inner)`，`diagnostic()` 透传）实现，不改 `Element` 公开方法集合。`SemanticId` 命名已由 lead 裁定冻结（§6.1 第 5 条），但本任务不定义它，避免与交互/语义任务冲突。
- 本任务不定义布局节点（`HStack`/`VStack`/`Grid`/`Spacer`/`Adaptive` 留给 m4-layout）、交互节点（`Pressable`/`FocusScope`）、`TextInput`、`Scroll`/`Split`、`Overlay`、`ViewHost` 运行时。

### 2.3 转换与信息保留

- `From<Box> for Element<M>`：`Box` 原样移入 `BoxNode`；不产生消息、不产生诊断；`Box` 的嵌套子盒仍在 `Box` 结构内，`children()` 为空（元素级校验不进入 `Box` 子树；`Box` 自身没有静态诊断）。后续布局/绘制通过 `as_box()` 取回原 `Box`（仍可调用其 `measure/layout/hit_test` 等）。
- `From<Text> for Element<M>`：`typography::Text` 原样移入 `TextNode`；单元测试用 `as_text()` 与原始 `Text` 做 `PartialEq`（角色/tone/对齐/换行/行数/溢出全部字段）并验证 `kind() == "text"`；未接入 GPUI 塑形/断行/绘制（排版集成任务在本节点上消费 `Text::request/plan/layout`）。
- 两个 `From` 对任意 `M: Clone + 'static` 成立（集成测试用 `()`、`u8`、带 `Rc` 的消息类型各验证过）；`From<Box>` 是无消息子树的唯一入口，`Box` 仍是非泛型几何原语。

### 2.4 校验、诊断与错误

- `Element::validate()` 是纯函数（不读窗口/主题/全局状态，不改变元素，可重复调用得到同一结果）：前序深度优先——先看节点自身 `diagnostic()`，再按 `children()` 声明顺序逐个递归，返回第一条诊断的 `UiError`；没有诊断返回 `Ok(())`。节点自身诊断先于其子元素；兄弟按声明顺序（`dfs_prefers_node_diagnostic_then_children_in_declared_order` 覆盖父先于子、深层子树先于兄弟、兄弟第一条）。
- 诊断消息由 `Element::diagnostic(message)` 携带；`validate()` 用 `UiError::new` 包装，`message()`/`Display` 原样给出作者消息（含换行与全角标点），`source()` 为 `None`，保留 `Clone/PartialEq/Eq`。
- 空/纯空白诊断消息仍算一条诊断（不会被当作无诊断静默通过），`validate()` 用可读兜底文本「元素校验失败：诊断消息为空」（`EMPTY_DIAGNOSTIC`）；这避免了空 `message()` 的不可读 `UiError`。`UiError::new("")` 本身保持原样透传空字符串（构造器不做改写）。
- `UiError::new(impl Into<String>)` 现公开（`#[must_use]`）；组件 `Into<Element<M>>` 的本地校验、运行时挂载诊断与 M5 编译样例共用这一构造与 `UiError`，不新增第二套错误枚举（契约要求）。
- `Box` 子树与 `Text` 节点不产生诊断；`Element::diagnostic` 节点本身是一条诊断且不绘制/不挂载。

## 3. API 守卫与编译期封口（lead 裁定 §6.1 第 1 条）

- `FORBIDDEN_BASE_IDENTIFIERS`（35 项）移除裸 `"Element"`，加入 `"ElementId"`；保留 `gpui`、`gpui_platform`、`accesskit`、`accesskit_windows`、`AnyElement`、`IntoElement`、`Styled`、`Stateful`、`AnyWindowHandle`、`FocusHandle`、`Context`、`Entity`、`App`、`Render` 等全部底座/绘制/桥名字；`Window` 仍按上一任务裁定不单列（`Role::Window` 冲突，由 `gpui`/`gpui_platform` 路径与导出快照/私有模块断言覆盖）。
- 新守卫测试 `element_is_exempt_from_backend_identifier_ban_but_gpui_types_stay_forbidden`：断言 `Element` 不在禁词表、上述底座名字仍在；对合成的本地 `Element` 代码扫描不命中；对合成的 `gpui::Window`+`IntoElement`+`Styled`+`ElementId` 泄漏代码扫描必须命中全部四个名字。
- 新守卫测试 `element_module_exports_only_element_and_keeps_node_protocol_crate_private`：`element.rs` 顶层 `pub` 项只有 `pub struct Element<M: Clone + 'static> {`；没有 `pub trait/enum/type/const/static/mod/use`；`pub(crate) trait ElementNode<M: Clone + 'static>: 'static` 与 `BoxNode`/`TextNode`/`DiagnosticNode` 存在；`pub(crate) fn node/as_box/as_text/from_node` 存在且没有公开同名函数。
- trybuild 样例（已接入 `tests/compile_fail.rs`，`.stderr` 由 `TRYBUILD=overwrite` 生成后逐条审阅）：
  - `fail_element_private_node.rs`：外部访问 `element.node` 字段、调用 `element.node()`、`match`/解构 `Element { node: _ }` 均报私有字段/方法错误（引用 `src/element.rs` 的私有字段/方法定义处）。
  - `fail_element_private_protocol.rs`：导入 `gelv_ui::element::{ElementNode, TextNode}` 报私有类型错误（节点协议与具体节点不导出）。
  - `fail_element_non_clone_message.rs`：`struct NotClone;` 构造 `Element<NotClone>` 报 `NotClone: Clone` 不满足（`M: Clone + 'static` 约束）。
  - `pass_element_public_api.rs`：`diagnostic`/`validate`/`From<Box>`/`From<Text>`/`UiError::new` 的公开调用形状可编译运行。
  - 既有 GPUI 泄漏/私有 adapter/裸样式/裸抬升/文本裸样式等样例全部保留并通过。
- 导出快照：公开模块加入 `element`；根重导出加入 `pub use element::Element;`；`PUBLIC_FILES` 加入 `element.rs`（与 text_input.rs、typography.rs 等合并后为 15 项，数组长度已修正）；`STYLE_SURFACE_FILES` 仍为 `["box_model.rs", "typography.rs"]`（`element.rs` 不是样式构造面——只有 `validate`/`diagnostic` 与 `From`，没有 token/样式入口）。

## 4. 与相邻子系统的接口

- **m4-layout**：在 `src/layout.rs` 定义 `HStack/VStack/Grid/Spacer/Adaptive` 的 `pub(crate)` 节点类型并实现 `ElementNode<M>`（`diagnostic()` 报缺失方案/列数等作者错误，`children()` 按逻辑顺序返回子元素），用 `Element::from_node` 构造并实现 `From<HStack<M>> for Element<M>`（或等价 Into 约定）；不需要改 `Element` 的公开 API。`Adaptive` 的“只挂选中方案”在运行时挂载阶段做，静态 `children()` 可先返回空或按当前选择；静态诊断仍走 `diagnostic()`。
- **m4-focus / interaction / text-wiring / scroll / overlays / host-runtime**：用 `element.node()`/`as_box()`/`as_text()` 分派；`Element::validate` 已可被 M5 编译样例直接调用；挂载/布局/绘制/焦点/语义尚未接；`Element<M>` 不要求 `Clone`，运行时若需在内部共享可自行保存 `Element` 所有权或后续在 crate 内加 `pub(crate)` 共享手段（不改公开面）。
- **语义附着（后续交互/语义任务）**：相对 `SemanticId`、包装节点（`children()` 返回内部元素）与 `UserHost`/`ActionHandler` 的连接由 `m4-uia`/`m4-interaction`/`m4-host-runtime` 做；本任务不改 `semantics.rs`。
- **文本排版集成 / 适配层**：`TextNode` 持原 `Text`；集成任务用 `as_text()` 取回后调用 `Text::request/plan/layout`，再经适配层 `Node::Text` 绘制。本任务不碰 `adapter/`、`contract/`、`typography.rs`、`box_model.rs`。

## 5. 测试与检查

- `cargo test -p gelv-ui --lib element`：4/4 通过（`box_and_text_nodes_keep_payloads_and_report_kind`、`custom_nodes_extend_protocol_for_traversal_and_downcast`、`dfs_prefers_node_diagnostic_then_children_in_declared_order`、`empty_diagnostic_message_still_fails_with_readable_fallback`）。
- `cargo test -p gelv-ui --test element`：6/6 通过（`box_and_text_convert_for_any_message_type_and_validate`、`element_accepts_non_copy_non_send_message_types`、`diagnostic_returns_readable_ui_error`、`empty_or_whitespace_diagnostic_message_still_fails_with_readable_fallback`、`ui_error_new_is_public_and_keeps_message_display_and_error_behavior`、`newly_constructed_elements_do_not_share_or_retain_window_state`），纯 CPU、毫秒级、不依赖 GPUI/test-support/窗口。
- `cargo test -p gelv-ui --test api_surface`：合并后 11/11 通过（含新增 `element_is_exempt_from_backend_identifier_ban_but_gpui_types_stay_forbidden` 与 `element_module_exports_only_element_and_keeps_node_protocol_crate_private`，以及 elevation/state 等既有守卫）。
- `cargo test -p gelv-ui --test compile_fail`：全部样例通过（18 个 compile-fail + 3 个 pass，含 3 个新 fail 与 1 个新 pass；`.stderr` 已审阅）。
- `cargo fmt --all -- --check`：在最终树（rebase 后）复跑通过。
- 全量标准检查（rebase 清理历史后的最终树上复跑，worktree 根目录）：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过（把 `tests/element.rs` 里两处 `assert!(!…is_empty())` 改为 `assert_ne!(…, "")` 以通过 `clippy::assert_is_empty`，只改断言风格、行为不变）；`cargo test --workspace --locked` 全部通过（exit 0，无 FAILED；gelv-ui：element 6、semantics 19、semantics_snapshot 5、api_surface 11、compile_fail 驱动 21 个样例、elevation/state/text_input/motion/typography 等既有测试全过；全 workspace 共 30+ 组 test result: ok）；`cargo deny check` 通过（advisories/bans/licenses/sources ok）。
- 合并同步与历史：main 从 `e36a1df` 前进到 `c50b3b4`（elevation/state 合入）再前进到 `3ba563d`（rebase 规则文档）。按新规用 `git rebase main` 同步，自动无冲突（git 自动合并了共享编辑点）；分支历史线性：`3ba563d`（main）→ `8472a98`（重放的 WIP 检查点）→ `af93af7`（README/记录/PUBLIC_FILES 修正）→ 记录检查结果的 docs 提交；`git log --merges main..HEAD` 为空，无中途 merge 提交。保留 elevation/state 与 element 全部模块/守卫/文档；`PUBLIC_FILES` 合并后为 15 项并修正数组长度。未动任何基线（16 Box + 5 文本 + 16 抬升全部未变）。

## 6. 未验证项、遗留与观察

- **未做（按契约拆分）**：布局原语及其节点、交互原语（`Pressable`/`FocusScope`）、`TextInput` 接线、`Scroll`/`Split`/`Overlay` 节点、`ViewHost` 运行时、`SemanticId` 与元素语义附着、挂载/布局/绘制/焦点/语义接线。本任务只让后面这些有稳定的地基：`ElementNode` 协议 + `from_node` + 分派访问点 + `validate` 遍历。
- **未验证**：`Element` 的实际挂载/绘制（没有运行时）；`Text` 经元素树进入 GPUI 绘制；布局节点的静态诊断（只有测试分组节点验证了协议）；`parse`/`M: 'static` 以外的消息约束（例如 `M: Send` 只在回投时要求，本切片未涉及）。
- **设计偏差/决定**：
  - 空/纯空白诊断消息用可读兜底文本而不是空消息错误（`Element::diagnostic("")` → `validate()` 返回「元素校验失败：诊断消息为空」）；这是防御性决定，若 lead 希望空消息原样返回需调整。
  - `Element` 不实现 `Clone`/`Debug`（契约“不要求 Clone”、保持不透明）；`validate` 递归实现，深层树可能栈溢出（后续节点嵌套通常有限；如需可改迭代）。
  - `ElementNode` 协议成员与 `from_node`/`node`/`as_box`/`as_text` 暂用 `#[allow(dead_code)]`（运行时/适配层随后续任务消费）；协议里的 `kind`/`as_any` 在当前切片只被单元测试/访问点使用。
  - 目前 `children()` 由节点持有 `Vec<Element<M>>` 提供；未来若节点需要动态/惰性子元素（`Pressable` 内容闭包、`Adaptive` 选中方案、`VirtualList` 已实现项），由该节点的实现决定 `children()` 返回什么（或返回空并用自己的挂载钩子处理）；本切片不约束。
- **观察（需 lead/theme-font 对齐，不在本任务写作用域）**：运行时契约与 lead 裁定写 `TextWrap` 与 `Text` 构造器 `impl Into<String>`，但当前 main（`6b6b05a`/`c50b3b4`）的 `typography.rs` 仍导出 `WrapStrategy`，`Text::heading/title/...` 仍接受 `&str`；本任务的 `From<Text> for Element<M>` 直接持有 `Text`，不依赖枚举名或构造器参数类型，改名后无需修改；仅记录该差异供 lead/theme-font 处理。
- **基线**：未重新生成任何基线；elevation/state 合入带来的基线文件原样保留。

## 7. 复现

在 worktree 根目录：

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check

# 单跑
cargo test -p gelv-ui --lib element
cargo test -p gelv-ui --test element
cargo test -p gelv-ui --test api_surface
cargo test -p gelv-ui --test compile_fail
# 有意修改公开 API/样例后：$env:TRYBUILD='overwrite'; cargo test -p gelv-ui --test compile_fail
```

## 8. 本次变更

- 新增 `gelv/ui/src/element.rs`、`gelv/ui/tests/element.rs`、`gelv/ui/tests/ui/pass_element_public_api.rs`、`gelv/ui/tests/ui/fail_element_private_node.rs`（+ `.stderr`）、`gelv/ui/tests/ui/fail_element_private_protocol.rs`（+ `.stderr`）、`gelv/ui/tests/ui/fail_element_non_clone_message.rs`（+ `.stderr`）、本记录。
- 修改 `gelv/ui/src/error.rs`（`UiError::new` 公开 + 文档）、`gelv/ui/src/lib.rs`（`pub mod element` + `pub use element::Element` + 文档条目）、`gelv/ui/tests/api_surface.rs`（PUBLIC_FILES/导出快照/禁词/两条新守卫）、`gelv/ui/tests/compile_fail.rs`（接入 Element 样例）、`gelv/ui/README.md`（模块地图/§1/§4/§10/§11/§12）。
- 未改根 `Cargo.toml`/`Cargo.lock`、`Cargo.toml`/`gelv/ui/Cargo.toml`/`Cargo.lock`、`gelv/ui/src/adapter/`、`contract/`、`box_model.rs`、`typography.rs`、`semantics.rs`、`text_input.rs`、`elevation.rs`、`state.rs`、`docs/design/`、`docs/roadmap.md`、`docs/todo.md`、`AGENTS.md`、任何基线。