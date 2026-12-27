# M5 批 1 组件与低层图标/带样式容器原语过程记录（2026-12-27）

任务：task-60（tree=tree-d6410adbbe657be9，tasks=m5-batch1）。分支 `task/m5-batch1`，从 main `ec7c5db` 切出。当前事实以 `gelv/components/README.md`、`gelv/ui/README.md` §11/§16/§23 与源码文档为准。

## 1. 依据与关键发现

- 依据：`docs/notes/2026-12-26-component-api-contract.md` §3/§4/§5.1/§5.2/§5.6/§5.7/§7/§8；`kernel-components.md`、`icon-set.md` §6/§7、`color-surfaces.md` §3/§5/§6、`theme-metrics.md`、`typography.md`、`component-runtime.md` §3.1/§3.2/§5/§7。
- **缺口**：main 上只有 `Box`（样式齐全但 `child(Box)`，不能装 `Text`/`IconGlyph`/`Pressable` 等 `Element`）与 `HStack`/`VStack`/`Grid`（能装 `Element` 子树但没有背景/边框/圆角/阴影/padding/裁剪/min 尺寸）。契约的 `Surface.child(impl Into<Element<M>>)`、`Button`/`IconButton`/`Badge` 的表面 + 子元素因此没有公开原语可用；`gelv_components` 不能实现 crate 私有 `ElementNode<M>`。核对全部分支确认无现成带样式 Element 容器。
- **必要新增**：`gelv_ui::layout::Frame<M>`（公开低层，根重导出 `Frame`）——带表面样式的行/列容器。与 HStack/VStack 共用 Stack 求解与默认值，额外携带 `background`/`border`/`radius`/`elevation`/`clip`/`min_width`/`min_height`/`padding`（四边等宽走 Box padding）或 `padding_x`/`padding_y`（单轴内缩走 `FrameLayout`；与 `padding` 互斥、后调用者生效）/`child`/`children`。节点 `kind = frame`，不产生语义节点（语义构建器透明遍历子元素）；`layout::lower_element` 已加 `FrameNode` 分支，降为带样式 Box + StackLayout/FrameLayout，子项递归 lowered。只追加代码与 lowering 分支，不改 HStack/VStack/Box 既有语义；`lib.rs` 根导出、`tests/api_surface.rs` 导出快照、README 同步。这是本任务写作用域外的必要小改，原因如上。
- **`IconGlyph`**（`gelv_ui::icons` 公开低层图标元素）：`new(Icon)`（默认 Md/Primary/装饰性/无名称）、`size(IconSize)`、`tone(TextTone)`、`decorative(bool)`、`accessible_name(impl Into<AccessibleName>)`（置非装饰性）→ `From<IconGlyph> for Element<M>`（crate 私有节点 `kind = icon-glyph`，子元素空）。默认装饰隐藏；`decorative(false)` 而未给名称是静态诊断「IconGlyph 声明为信息性图标，必须提供可访问名称（accessible_name）」；信息性按 Image 角色 + 显式名称暴露（名称不从登记名推断），语义树由运行时/UIA 接。节点只存属性，crate 内 `icon_glyph_of` 及 `icon()/glyph_size()/glyph_tone()/is_decorative()/name()` 读取（`#[allow(dead_code)]` 待接线）。颜色不在 glyph（`TextTone` 由组件/适配层映射 `color.text.*`）；绘制仍走 `adapter::icon`。守卫：icons 守卫扩展、`pass_icon_glyph_public_api.rs` + `fail_icon_glyph_raw_style.rs`、单元测试 `icon_glyph_element_keeps_semantic_attributes`。

## 2. `gelv/components` 决定

- crate：package `gelv-components`（edition 2024，`[lints] workspace = true`）；依赖 `gelv-ui`、`gelv-token`；dev-deps `gelv-ui`（test-support）、`gelv-theme`、`trybuild`。根 Cargo.toml 的 `gelv/*` 通配自动纳入；`Cargo.lock` 仅新增本 crate 包条目（无新外部包/版本）。
- 公开名字 34 个（模块全私有，只经根 `pub use`）：重导出 `tokens`、`box_model`、`AccessibleName`、`Adaptive`、`Box`、`CrossAxis`、`Element`、`Grid`、`GridTrack`、`HStack`、`IconSize`、`MainAxis`、`SizeClass`、`SizeRule`、`Spacer`、`SplitDirection`、`SplitPane`、`SplitRatio`、`SplitState`、`Text`、`TextAlign`、`TextOverflow`、`TextRole`、`TextTone`、`TextWrap`、`UiError`、`VStack`；组件级 `Badge`、`Button`、`ControlSize`、`Divider`、`Icon`、`IconButton`、`IconName`、`Surface`。
- `IconName` = `gelv_ui::Icon`（同一闭集 14 个 PascalCase 变体；顺序为词表/registry 顺序，非契约笔记的字母序；变体名一致，顺序不构成语义）；`IconSize` 重导出 `gelv_ui::IconSize`；`Icon` 的 14 个关联常量 `Icon::Close: IconName` 等一一映射（单测核对）。
- `ControlSize::{Sm,Md,Lg}`：`token()`→`size.control.sm/md/lg`；`icon_size()`→`size.icon.sm/md/lg`；不提供公开 `dp()`（测试用真实主题快照解析 28/32/40dp、16/20/24dp、hit.min 24dp）。
- `Icon`：`new/size/tone/accessible_name`，非泛型，`Into<Element<M>>` 展开为 `IconGlyph`（有名称走 `accessible_name`，否则 `decorative(true)`）；无事件、不可聚焦。
- `Surface<M>`：`flat/raised/overlay/modal` → `ELEVATION_FLAT/RAISED/OVERLAY/MODAL`；展开为 `Frame::column().elevation(token)` + 可选 `padding`（默认无）/`clip`（默认 false）/`width/height`（默认 Hug）/子元素（缺省空表面）；**配对表面/边界/阴影由 `Box::elevation` 解析**，不单独设背景/边框。
- `Divider`：水平 `width=Fill(1), height=BORDER_1`、垂直相反，`background=BORDER_DEFAULT`；`inset` 用 `Margin::xy(inset, SPACE_0)`（水平）/`Margin::xy(SPACE_0, inset)`（垂直）；默认非装饰外包 `FocusScope::new(line).role(Role::Separator)`（语义运行时为 `focus_scope` 发射 Separator，无动作/状态、不参与焦点）；`decorative(true)` 直接输出线盒不建语义节点。
- `Badge`：空/仅空白文本 → `Element::diagnostic(「Badge 文本不能为空（含义由文本表达）」)`（按设计由文本承担含义；契约错误表未列，本任务决定为静态诊断）。neutral = `BG_SUBTLE` + `TextTone::Secondary`；accent/success/warning/danger = `ACCENT/SUCCESS/WARNING/DANGER_DEFAULT` + `TextTone::OnAccent`；展开为 `Frame::row().gap(space.1).align(Center).padding_x(space.3).padding_y(space.1).radius(RADIUS_FULL).background(bg)` + 可选装饰点 `Box(space.2 方形, RADIUS_FULL, background=tone.color_token())` + `Text::caption(text).tone(tone)`。
- 控件 palette（`palette.rs`，四变体共用）：primary = accent.default/hover/pressed，文字/图标 OnAccent；danger = danger.default/hover/pressed，文字/图标 OnAccent；secondary = bg.surface + border.default/1dp，hover/pressed 用共享状态层 token `state.hover`/`state.pressed`；quiet = 无默认背景/边框，hover/pressed 用 `state.hover`/`state.pressed`；disabled：primary/danger `bg.disabled`（无边框）、secondary `bg.disabled` + `border.subtle`、quiet 无背景，文字/图标 `TextTone::Disabled`。状态优先级：disabled 常驻；loading 阻止激活并保持默认色（不绘制 hover/pressed，忙态用静态圆点）；pressed 优先于 hover。不混色/不改亮度/不读主题模式；焦点环由运行时焦点层按 `Pressable::focus_radius(RADIUS_3)` 绘制，不进内容闭包。secondary/quiet 的 hover/pressed 作为单层背景（Frame/Box 只有单层背景，不能在 surface 上叠状态层）是语义近似，待状态层绘制接入后改进。
- `Button<M>`：`primary/secondary/quiet/danger(label)` + `size`（默认 Md）/`disabled`/`loading`/`leading_icon`/`trailing_icon(IconName)`/`width`（默认 Hug）/`on_press(M)`。空/空白标签 → `Element::diagnostic(「Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton」)`；否则 `Pressable::new(|state| button_content).role(Role::Button).name(label).disabled(disabled).loading(loading).focus_radius(RADIUS_3)` + `on_press`。内容：`Frame::row().height(fixed(control token)).padding_x(space.4).gap(space.2).align(Center).justify(Start).radius(radius.3)` + palette + 前置图标（或 loading 静态忙态圆点：图标槽大小的居中 8dp 圆点，装饰隐藏）+ `Text::label(label).tone(palette.text)` + 非 loading 时后置图标。loading 不显示原前置/后置图标（忙态替代、保持高度不跳动）。
- `IconButton<M>`：`new(icon, name)`（等价 quiet）/`primary`/`secondary`/`quiet`/`danger(icon, name: impl Into<AccessibleName>)` + `size`/`disabled`/`loading`/`tooltip`/`width`/`on_press`；名称由 `AccessibleName` 强制非空。内容：`Frame::row().width(默认 fixed(control side)；`width(rule)` 的 Hug 也归一为 fixed(control side)，Fill/Fixed 原样).height(fixed(control side)).min_width(HIT_MIN).min_height(HIT_MIN).justify(Center).align(Center).radius(radius.3)` + palette + 居中装饰 `IconGlyph`（或 loading 忙态圆点）。默认 Hug 为 `size.control.*` 正方形且 ≥ `size.hit.min`（28/32/40 ≥ 24）；`width(Fill)` 可更宽（高度仍 control token）。`tooltip` 只存 `Option<String>`（crate 内 `tooltip_text()`，`#[allow(dead_code)]` 待批 4 Tooltip），不替代名称。
- 图标尺寸统一 `ControlSize::icon_size()`；图标 tone 随状态（OnAccent/Primary/Disabled）；图标装饰隐藏。`Button`/`IconButton` 实现 `Into<Element<M>>`（不实现 `From`，孤儿规则）。

## 3. 测试与守卫

- `gelv/components/tests/component_api_samples.rs`（4）：批 1 组合视图 + `validate()`；14 常量/IconName/重导出同一类型（`tokens::SPACE_4.key()` 与原始一致）；IconGlyph 语义；错误表（Button 空/空白标签契约原文、AccessibleName 空/空白 Err 与字面量 panic、Badge 空文本诊断、Surface 空表面、Divider）。
- `component_tokens.rs`（3）：四 profile 真实主题下 ControlSize/IconSize token dp（28/32/40、16/20/24、hit.min 24）、control ≥ hit.min；全部变体/尺寸/状态构造并 validate；IconName 14 变体。
- `api_surface.rs`（5）：根导出名字快照 34 名字（无 `pub mod`）；公共源码禁 GPUI/底座标识符（27 个）；公共签名禁裸值类型/裸数值（19 个）；样式面签名白名单（badge/button/divider/icon/icon_button/surface）；不依赖 gpui（Cargo.toml）且 README 列全公开名字。
- `compile_fail.rs`（trybuild）：`fail_batch1_raw_style.rs`（Button padding/background/round/on_click，Icon tone 字符串/size 16.0，Surface padding 8.0/radius，Divider inset 4.0，Badge background，Text tone 字符串）、`fail_icon_button_missing_name.rs`、`pass_batch1_public_api.rs`；`.stderr` 已生成审阅。
- 单元测试（`src/lib.rs`，6）：四 profile 的 ControlSize/IconSize→token dp 与控件度量（height=control、padding_x=space.4、gap=space.2、radius=radius.3、hit_min）；Surface 四等级→elevation.* 与空/带内容校验；Button 四变体 × hover/pressed/loading/disabled 的 token 选择（pressed 优先、loading 不绘制、disabled 常驻）；Badge 五变体 palette；组件构造/错误表；14 常量映射。
- `gelv/ui`：导出快照加 `Frame`（`pub use layout::{Adaptive, CrossAxis, Frame, Grid, GridTrack, HStack, MainAxis};`）；icons 守卫扩展（IconGlyph 构造器/无裸颜色/节点 kind）；`pass_icon_glyph_public_api.rs` + `fail_icon_glyph_raw_style.rs`；`icons.rs` 单元测试 +1。

## 4. 自测（worktree 根目录）

- `cargo fmt --all -- --check` 通过；
- `cargo clippy -p gelv-components -p gelv-ui --all-targets --all-features --locked -- -D warnings` 通过；
- `cargo test -p gelv-components --lib` 6 passed；`--test component_api_samples` 4；`--test component_tokens` 3；`--test api_surface` 5；`--test compile_fail` 1 passed（2 fail + 1 pass）；
- `cargo test -p gelv-ui --lib` 全部通过（含 `icons::tests` 6 项）；`--test api_surface` 全部通过；`--test compile_fail` 1 passed（新增样例约 67s，既有 `.stderr` 未改写）；
- 未重复跑：`cargo test --workspace --locked`、`cargo deny check`（无新外部依赖；lock 仅新增本 crate 条目）——按新节奏由 lead 统一跑。

## 5. 遗留/未完成（如实报告）

1. **真实窗口行为测试未写（待运行时 interaction 挂载）**：main 运行时尚未挂载 `Pressable`（LowerHook/命中/激活/焦点环/状态层消费在 runtime-core 分支待审）；`Button`/`IconButton` 已按契约生成 `Pressable` + 内容闭包，但点击/Enter/Space 激活、disabled/loading 不激活、重复触发阻止、hover/pressed 像素、IconButton 命中区运行时尺寸、焦点环与 busy/disabled 语义输出需运行时接入后用 `ViewSession`/`ViewHost` 补（lead 已允许）。
2. **Frame/IconGlyph 的运行时 lowering/语义**：`Frame` 已接入 `layout::lower_element`（非交互挂载路径可降）；运行时 `LowerHook` 需在交互接线批次识别 `Frame`（kind=frame）与 `IconGlyph`（kind=icon-glyph；绘制走 `adapter::icon`、语义按装饰性隐藏或 Image+名称）；IconGlyph 的 Image 语义发射与状态层叠层待接。
3. **Image 组件缺口**：`Image`/`ImageSource`/`ImageFit` 不在本批（M4 有图像节点与适配绘制但组件壳未交付）；未重导出 Image 相关名字。
4. **loading 忙态**：静态 8dp 圆点替代图标槽（不旋转图标、保持尺寸）；批 4 `Spinner` 后可替换（`Pressable::loading` 已暴露 busy 状态语义）。
5. **Tooltip**：`IconButton::tooltip` 只记录文本，未接 Tooltip 原语/覆盖层（批 4/浮层接线）；不替代名称。
6. **`Text::max_lines(0)`**：契约错误表要求静态校验，当前 `gelv_ui` 的 `Text`/`TextNode` 未实现（排版算法夹到 1）；属 `gelv_ui` 既有缺口，本批不重复造 Text 壳。
7. **状态层叠层**：secondary/quiet 的 hover/pressed 用 `state.hover/pressed` 作为单层背景（语义近似）；待运行时状态层绘制接入后改为在表面之上叠状态层。
8. **IconName 顺序**：复用 `gelv_ui::Icon`（词表/registry 顺序）而非字母序；变体名与数量一致，顺序不构成 API 语义。
9. **Frame 写作用域说明**：在 `gelv/ui/src/layout.rs` 追加公开 `Frame<M>`（+FrameLayout/FrameNode/lowering 分支）并 `lib.rs` 重导出；为满足 Surface.child(Element)/Button/IconButton/Badge 的带样式容器而必须的低层新增，不改既有 HStack/VStack/Box 语义。
10. **组件范围**：本批只交付批 1 的 Text（重导出）/Icon/IconName/IconSize/Surface/Divider/Badge/Button/IconButton/ControlSize；Image 与后续批（输入/组织/浮层反馈）未做。

## 6. 分支与同步

分支 `task/m5-batch1`，从 main `ec7c5db` 切出；实现/测试/文档提交后按新规 `git rebase main`（不用 merge main），回报 lead 审查放行后 `git merge --no-ff task/m5-batch1` 合入 main、清理 worktree、保留分支、不 push。最终提交/计数以 `git log` 与回报为准。
