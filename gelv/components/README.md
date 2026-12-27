# 格律内核组件（`gelv-components`，M5）

本 crate 是页面唯一需要依赖的组件入口（设计依据：`docs/notes/2026-12-26-component-api-contract.md`、`docs/design/liyunian-gelv/kernel-components.md`、`icon-set.md`、`color-surfaces.md`、`theme-metrics.md`、`typography.md`、`component-runtime.md`）。它重导出 `gelv_ui` 中页面可用的原语与值类型，并提供组件级名字。组件只通过 `gelv_ui` 的公开原语构造 `Element<M>` 并实现 `Into<Element<M>>`：不扩展节点种类、不接触 GPUI 类型、不接受裸颜色/裸尺寸/裸圆角/裸 padding；颜色、尺寸、间距、圆角、阴影只来自语义 token 或闭集。

## 本批交付（M5 批 1 展示与操作的前半）

| 组件 / 名字 | 位置 | 状态与说明 |
| --- | --- | --- |
| `Text`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`、`TextRole` | 重导出 `gelv_ui`（M4 排版） | 同一类型；`Text` 不提供装饰性隐藏；`max_lines(0)` 的静态校验缺口在 `gelv_ui`（见限制） |
| `tokens`、`box_model`（含 `FillWeight`/`Margin`）、`Element`、`AccessibleName`、`UiError`、`Box`、`SizeRule`、`HStack`/`VStack`/`Grid`/`GridTrack`/`Spacer`/`Adaptive`/`SplitPane`/`SplitState`/`SplitRatio`/`SplitDirection`、`MainAxis`/`CrossAxis`/`SizeClass` | 重导出 `gelv_ui` | 页面写 `use gelv_components::{tokens, Button, Element, ...}` 即可；`gelv_ui::{...}` 路径同样有效（同一类型） |
| `IconName` | `= gelv_ui::Icon`（闭集 14 个 PascalCase 变体，与 `assets/icons/registry.json` 一致） | `Check`/`ChevronDown`/`ChevronLeft`/`ChevronRight`/`ChevronUp`/`Close`/`Error`/`Info`/`Minus`/`MoreHorizontal`/`Plus`/`Search`/`Success`/`Warning`；`name()` 给连字符名 |
| `IconSize` | 重导出 `gelv_ui::IconSize` | `Sm`/`Md`/`Lg` 只映射 `size.icon.sm/md/lg` token（`token()`） |
| `ControlSize` | 新（组件级闭集） | `Sm`/`Md`/`Lg`；`token() -> Token<Length>` 映射 `size.control.sm/md/lg`；`icon_size() -> IconSize` 映射 `size.icon.sm/md/lg`；`ALL` |
| `Icon` | 新（非泛型展示组件） | `Icon::Close` 等 14 个关联常量（`IconName` 值）+ `new(IconName)` + `size(IconSize)`（默认 Md）+ `tone(TextTone)`（默认 Primary）+ `accessible_name(impl Into<AccessibleName>)`；对任意 `M` 实现 `Into<Element<M>>`，展开为 `gelv_ui::icons::IconGlyph`；默认装饰性，`accessible_name` 后成为信息性（Image 角色 + 名称，语义树由运行时/UIA 接线消费） |
| `Surface<M>` | 新 | `flat()`/`raised()`/`overlay()`/`modal()`（映射 `elevation.flat/raised/overlay/modal`，配对表面/可选边界/外阴影由 `Box::elevation` 解析）；`padding(Token<Length>)`（四边等宽，默认无）、`clip(bool)`（默认 false）、`width(SizeRule)`、`height(SizeRule)`（默认 Hug）、`child(impl Into<Element<M>>)`（可缺省空表面）；展开为纵向 `gelv_ui::Frame`；无独立语义角色 |
| `Divider` | 新（非泛型） | `horizontal()`/`vertical()` + `inset(Token<Length>)`（两端内缩：水平线左右/垂直线上下）+ `decorative(bool)`（默认 false）；线宽 `border.1`、颜色 `color.border.default`；默认用 `FocusScope` + `Role::Separator` 暴露分隔语义，`decorative(true)` 隐藏；不可聚焦、不承载文字 |
| `Badge` | 新（非泛型） | `neutral/accent/success/warning/danger(text: impl Into<String>)` + `dot(bool)`；全圆角胶囊（`radius.full`）、`Text::caption`；neutral 用 `bg.subtle` + Secondary，其余用 `accent/success/warning/danger.default` 表面 + OnAccent 文字；`dot` 是 4dp 装饰圆点（语义隐藏）；空/仅空白文本是静态诊断（含义由文本表达，颜色不是唯一线索） |
| `Button<M>` | 新 | `primary/secondary/quiet/danger(label: impl Into<String>)` + `size(ControlSize)`（默认 Md）+ `disabled(bool)` + `loading(bool)` + `leading_icon(IconName)` + `trailing_icon(IconName)` + `width(SizeRule)`（默认 Hug）+ `on_press(M)`；标签纯文本=可访问名称，空标签是静态校验错误（`Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton`）；`Pressable`（`Role::Button`、名称、disabled/loading、on_press、`focus_radius` = radius.3）；高度 `size.control.*`、水平内边距 `space.4`、图标-标签间距 `space.2`、圆角 `radius.3`；图标尺寸 `ControlSize::icon_size()`、tone 随状态、装饰隐藏；loading 显示静态忙态圆点（`Spinner` 属批 4）、保持尺寸、阻止激活、不旋转图标 |
| `IconButton<M>` | 新 | `new/primary/secondary/quiet/danger(icon: IconName, name: impl Into<AccessibleName>)`（`new` 等价 quiet）+ `size(ControlSize)` + `disabled(bool)` + `loading(bool)` + `tooltip(impl Into<String>)`（只记录，Tooltip 原语在批 4/浮层接线）+ `width(SizeRule)` + `on_press(M)`；名称必填非空（`AccessibleName`）；命中区为 `size.control.*` 正方形（Hug 时）并声明 `min_width/min_height = size.hit.min`；图标装饰隐藏、tone 随状态；loading 用静态忙态圆点替换图标；键盘/状态/阻止重复激活与 `Button` 相同 |

**不包含（后续批/缺口）：** `Image`/`ImageSource`/`ImageFit`（Image 节点与适配绘制、加载/失败占位未接）；输入组件（`TextField`/`TextArea`/`Checkbox`/`RadioGroup`/`Switch`/`Select`）；组织与集合（`ListRow`/`Tabs`/`VirtualList`）；浮层与反馈（`Tooltip`/`Popover`/`Menu`/`Dialog`/`Toast`/`Spinner`/`Progress`/`StatusTone`）。批 1 的 `Text` 已重导出；`ScrollArea`/`SplitPane` 等页面名字后续批按需重导出。

## 语义色与状态（决定，详见过程记录）

- **变体色只在语义 token 里选**（color-surfaces §5）：不混色、不做亮度变换、不读主题模式。
  - `primary`：`accent.default` → hover `accent.hover` → pressed `accent.pressed`；文字/图标 `OnAccent`（`color.text.onaccent`）；disabled：`bg.disabled` + `text.disabled`，无边框。
  - `danger`：`danger.default` → `danger.hover` → `danger.pressed`；文字/图标 `OnAccent`；disabled 同上。
  - `secondary`：默认 `bg.surface` + `border.default`（1dp）；hover/pressed 用共享状态层 token `color.state.hover` / `color.state.pressed`；文字 `Primary`；disabled：`bg.disabled` + `border.subtle` + `text.disabled`。
  - `quiet`：默认无背景/无边框；hover/pressed 用 `color.state.hover` / `color.state.pressed`；disabled：无背景 + `text.disabled`。
  - 状态优先级：disabled 常驻（不绘制 hover/pressed）；loading 阻止激活并保持默认色（忙态由静态圆点表达，不绘制 hover/pressed）；pressed 优先于 hover。焦点环由运行时焦点层按 `Pressable::focus_radius(radius.3)` 绘制，不进内容闭包。
- **Badge**：neutral = `bg.subtle` + Secondary；accent/success/warning/danger = 对应 `*.default` 表面 + OnAccent 文字；状态点与文本同色、4dp、装饰隐藏。
- **Surface**：只选 `elevation.*` 等级；配对背景/边框/阴影由 `Base::elevation`（`gelv_ui::elevation`）解析，不单独拼背景色与阴影。
- **Divider**：线宽 `border.1`、颜色 `border.default`；默认 Separator 语义（`FocusScope` + `Role::Separator`，不参与焦点、无动作），`decorative(true)` 不建语义节点。

## 公开 API 守卫与测试

- `tests/api_surface.rs`：根导出名字快照（34 个名字；所有模块私有，只经 `pub use` 暴露）；公共源码禁 GPUI/底座标识符；公共签名禁裸值类型与裸数值（`Color`/`Length`/`Elevation`/`f32`/`f64`/`u32`…）；`STYLE_SURFACE_FILES` 签名白名单（token 句柄/闭集/结构布尔/文本内容/子 Element）；组件 crate 不依赖 gpui；README 清单同步。
- `tests/component_api_samples.rs`：纯 CPU 的批 1 调用形状（`Surface` + 布局 + `Text`/`Icon`/`Divider`/`Badge`/`Button`/`IconButton` 构造并 `Element::validate()`）；错误表：Button 空标签（契约原文）、`AccessibleName` 空/空白拒绝、`IconButton` 空名称字面量构造期 panic、Badge 空文本诊断、Surface 空表面合法、IconGlyph 信息性缺名诊断。
- `tests/component_tokens.rs`：`ControlSize`/`IconSize` → 真实主题 token（`size.control.sm/md/lg` 28/32/40dp、`size.icon.sm/md/lg` 16/20/24dp、`size.hit.min` 24dp；四 profile）与全部变体在四主题下静态校验。
- `tests/compile_fail.rs` + `tests/ui/*`（trybuild）：`fail_batch1_raw_style.rs`（裸颜色/裸尺寸/裸 padding/裸圆角/不存在样式入口/字符串 tone）、`fail_icon_button_missing_name.rs`（缺可访问名称）、`pass_batch1_public_api.rs`。
- 单元测试（`src/lib.rs`）：palette 语义组 token/状态优先级/disabled/loading；`ControlSize`→`size.control.*`/`size.icon.*` 与按钮度量（height=control token、padding_x=space.4、gap=space.2、radius=radius.3、hit_min=size.hit.min）；Surface 四等级→`elevation.*`；Badge 五变体；Icon 14 关联常量与 `IconName` 变体一一对应；错误表。
- 行为测试（真实窗口：点击/Enter/Space 激活、disabled/loading 不激活、IconButton 命中区尺寸、hover/pressed 像素）**待运行时 interaction 挂载（`Pressable` 消费 / LowerHook）合入后补**：当前 main 的运行时尚未挂载 `Pressable`/`Frame` 交互；组件已按契约产出 `Pressable` + 语义属性，待接线任务完成后用 `ViewSession`/`ViewHost` 覆盖。`Frame`（`gelv_ui::layout` 新增带样式行/列容器）已接入 `layout::lower_element`，可被后续运行时 lowering 直接降为带样式的 Box + Stack 布局。

## 命令（worktree 根目录）

```powershell
cargo test -p gelv-components --lib                    # palette/度量/错误表单元测试
cargo test -p gelv-components --test component_api_samples
cargo test -p gelv-components --test component_tokens
cargo test -p gelv-components --test api_surface
cargo test -p gelv-components --test compile_fail
cargo clippy -p gelv-components --all-targets --all-features --locked -- -D warnings
cargo fmt --all -- --check
```

## 限制与后续接点

- **运行时交互未接**：`Button`/`IconButton` 已生成 `Pressable`（role Button、名称、disabled/loading、on_press、focus_radius）与内容闭包；点击/键盘激活、disabled/loading 阻断、重复触发阻止、焦点环绘制、语义树输出（含 busy/disabled 状态）由运行时 interaction/语义接线消费 `Pressable` 完成；本批不阻塞。
- **IconGlyph 语义**：`IconGlyph` 节点（`gelv_ui::icons`，`kind = "icon-glyph"`）当前只存图标/尺寸/tone/装饰性/可访问名称，crate 内 `icon_glyph_of` 可读；装饰性图标语义隐藏（节点无固有语义），信息性图标按 Image 角色 + 名称暴露需语义运行时新增分支（UIA/运行时接线任务）；信息性缺名是静态诊断。
- **Frame 语义/兼容**：`gelv_ui::layout::Frame` 不产生语义节点（语义构建器透明穿过），已接入 `layout::lower_element`；运行时 LowerHook 在交互接线批次接入 `Pressable`/`FocusScope` 时需同时识别 `Frame` 与 `IconGlyph` 节点（`kind = "frame"` / `"icon-glyph"`）。
- **loading 表达**：批 4 `Spinner` 之前用静态 8dp 圆点（图标槽大小、居中、装饰隐藏）；不旋转图标本体、不改变按钮尺寸。
- **Tooltip**：`IconButton::tooltip` 只记录文本（crate 内 `tooltip_text()`）；Tooltip 原语在批 4/浮层接线，不作为可访问名称的替代。
- **Text 的 max_lines(0)**：契约错误表要求静态校验 `Text 的 max_lines 必须 ≥ 1`，当前 `gelv_ui` 的 `Text` 节点尚未实现该诊断（排版算法把 0 夹到 1）；属 M4 排版/元素原语缺口，本批不重复造壳，随 `gelv_ui` 修正后组件自动获得。
- **Image 组件缺口**：`Image`/`ImageSource`/`ImageFit` 不在本批（M4 图像节点与适配绘制存在但 Image 组件壳未交付），页面暂不能经 `gelv_components` 使用 `Image`；按 lead 计划在后续批/任务补。
- **语义色叠层限制**：`Frame`/`Box` 只有单层背景，secondary/quiet 的 hover/pressed 用共享状态层 token（`color.state.hover/pressed`，带 alpha 的覆盖色）直接作为背景，而不是在 `bg.surface` 上叠一层状态色；这是当前原语能力下的语义近似，待运行时状态层绘制（`state`/绘制层）接入后可改为在组件表面之上叠状态层。
- **布局原语重导出范围**：本批重导出 `HStack`/`VStack`/`Grid`/`GridTrack`/`Spacer`/`Adaptive`/`SplitPane` 与相关闭集、`Text` 家族、`Box`/`SizeRule`/`tokens`/`Element`/`AccessibleName`/`UiError` 与 `box_model`；`ScrollArea`/`ScrollState` 等其余页面名字随后续批补齐。
