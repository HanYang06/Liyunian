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

**不包含（后续批/缺口）：** `Image`/`ImageSource`/`ImageFit`（Image 节点与适配绘制、加载/失败占位未接）；`Select`/`SelectOption`（批 4）；组织与集合（`ListRow`/`Tabs`/`VirtualList`）；浮层与反馈（`Tooltip`/`Popover`/`Menu`/`Dialog`/`Toast`/`Spinner`/`Progress`/`StatusTone`）。批 1 的 `Text` 与批 2 的 `TextInputState` 已重导出；`ScrollArea`/`SplitPane` 等页面名字后续批按需重导出。

## 批 2 输入组件（TextField/TextArea/Checkbox/Switch/RadioGroup + 字段框架）

| 组件 / 名字 | 位置 | 状态与说明 |
| --- | --- | --- |
| 字段框架（`src/field.rs`，crate 内） | 新 | 固定纵向结构 label → gap `space.2` → 控件 → gap `space.2` → 消息区；`error` 非空（去空白后）即 invalid 且取代 description；禁用时抑制错误（说明仍可读）；消息区常驻并用空格 caption 预留 `type.caption` 一行行高（错误/说明按宽度换行不截断）；标签 `Text::label` + `semantic_id("label")`，必填为标签后 4dp Box 圆点（图形标记、不进入名称）；错误行 = 装饰 `IconGlyph::Error` + `Text::caption` danger + `semantic_id("error")` + `semantic_live(Polite)`；字段根 `.semantic_scope()`，控件 `.labelled_by("label")`、说明存在 `.described_by("description")`、错误存在 `.error_message("error")` |
| `TextField<M>` | 新 | `new(label, state: TextInputState)`（必须 `single_line()`；多行是静态诊断 `TextField 需要 TextInputState::single_line()，收到多行状态`）+ `description` + `error(impl Into<Option<String>>)` + `placeholder` + `required(bool)` + `read_only(bool)` + `disabled(bool)` + `size(ControlSize)` + `show_label(bool)` + `leading_icon(IconName)` + `trailing_icon(IconName)` + `clearable(bool)` + `on_change(M)` + `on_submit(M)` + `on_focus(M)` + `on_blur(M)`；默认宽 Fill；空标签诊断 `TextField 缺少标签（可访问名称来源）`；回调/placeholder/disabled/read_only/invalid/tone 转发内部 `TextInput`；控件外框高度 `size.control.*`、水平内边距随档位（sm `space.2`/md `space.3`/lg `space.4`）、圆角 `radius.3`、背景 `bg.surface`/border `border.default`（invalid `danger.default`；禁用 `bg.disabled`/`border.subtle`、不加粗）；清除按钮（名称「清除输入」）仅当 `clearable && !disabled && !read_only && 文本非空 && on_change 已设` 时显示，`Pressable` 点击 `state.replace_text_with_history("")` 并返回一次 on_change |
| `TextArea<M>` | 新 | `new(label, state: TextInputState)`（必须 `multiline()`；单行诊断 `TextArea 需要 TextInputState::multiline()，收到单行状态`）+ `description` + `error` + `placeholder` + `height(TextAreaHeight)`（默认 `rows(3)`）+ `required` + `read_only` + `disabled` + `size` + `show_label` + `on_change` + `on_submit`（多行主修饰键+Enter 显式提交；默认无）+ `on_focus` + `on_blur`；空标签诊断 `TextArea 缺少标签（可访问名称来源）`；多行外框 `Frame::column`、上下内边距 `space.2`；Enter 插入换行由多行句柄/TextInput 接线负责 |
| `TextAreaHeight` | 新（`#[non_exhaustive]`） | `FixedRows(u8)` / `AutoGrow { min_rows, max_rows }`；`rows(n)`（0→1）、`auto_grow(min, max)`（min≥1、max≥min 夹取）；行高公式 = 行数 × `type.body` 行高 + 上下 `space.2`（crate helper/单测核对；实际布局高度待 TextInput 原语 height/rows 接入，见限制） |
| `Checkbox<M>` | 新 | `new(label)`（可见标签+可访问名称；空标签 `Checkbox 缺少标签（可访问名称来源）`）+ `checked(bool)`（默认 false）+ `indeterminate(bool)`（呈现/`Mixed` 语义；激活约定 `on_change(true)`）+ `disabled(bool)` + `invalid(bool)` + `size(ControlSize)` + `on_change(impl Fn(bool) -> M + 'static)`；`Pressable`（`Role::CheckBox`、`checked` On/Off/Mixed、invalid/disabled、`focus_radius = radius.3`）；内容 `Frame` 行（命中带 min-height `size.control.*`、gap `space.3`）：指示器边长 `size.icon.*`（radius.2；未选 `bg.surface`+`border.default`，选中/混合 `accent.*`；hover/pressed 选语义色；invalid 边框 `danger.default`；禁用 `bg.disabled`/`border.subtle`）+ 选中圆点/混合横条（Box 图形，非颜色线索）+ `Text::body` 标签；Space/点击标签或控件切换；无 on_change 时激活不发消息 |
| `Switch<M>` | 新 | `new(label)`（空标签 `Switch 缺少标签（可访问名称来源）`）+ `checked(bool)` + `disabled(bool)` + `invalid(bool)` + `size(ControlSize)` + `on_change(impl Fn(bool) -> M + 'static)`；`Pressable`（`Role::Switch`、`checked` On/Off）；内容 `Frame` 行（min-height `size.control.*`、gap `space.3`）：轨道宽 Sm=`space.7`、Md/Lg=`space.8`，高 `size.icon.*`，圆角 full，选中 accent（hover/pressed 语义色）、未选 `bg.subtle`/`state.*`，invalid 边框 `danger.default`，禁用 `bg.disabled`/`border.subtle`；滑块边长 Sm=`space.4`、Md/Lg=`space.5`，选中居右（`text.onaccent`）/未选居左（`bg.surface`）；标签 `Text::body`；Space/点击标签或轨道切换 `!checked` |
| `RadioOption<V>` / `RadioGroup<V, M>` / `RadioGroupDirection` | 新 | `RadioOption::new(value, label)` + `disabled(bool)`；`RadioGroup::new(label, value: Option<V>, options)` + `description` + `error` + `required` + `disabled` + `direction(RadioGroupDirection::{Vertical,Horizontal})`（默认 Vertical；项间距 `space.3`；Horizontal `space.5` 且不折行）+ `size` + `on_change(impl Fn(V) -> M + 'static)`；`V: Clone + PartialEq + 'static`；组标签/消息走字段框架（空标签 `RadioGroup 缺少标签（可访问名称来源）`、缺选项 `RadioGroup 缺少选项`、空选项标签 `RadioGroup 选项标签不能为空（可访问名称来源）`、重复值 `RadioGroup 选项值重复：第 i 项与第 j 项`）；选项容器在 `FocusScope`（`Role::RadioGroup`、名称=标签、`roving(RovingFocus::new(RovingAxis::Both, RovingActivation::FollowFocus).wrap(true).home_end(false).typeahead(false))`、`trap(false)`）内；每项 `Pressable`（`Role::RadioButton`、名称=选项标签、`checked`/`selected` 按受控 value、disabled 组/项、`focusable(false)` 当禁用）；选中已选项不发 on_change/不取消；value=None 或不在选项集合显示无选中 |

**批 2 守卫与测试：** `api_surface` 的 `PUBLIC_FILES`/`STYLE_SURFACE_FILES`/导出快照/白名单已扩展（新增 9 个根名字：`TextField`/`TextArea`/`TextAreaHeight`/`Checkbox`/`Switch`/`RadioGroup`/`RadioOption`/`RadioGroupDirection`/`TextInputState`）；`component_api_samples` 增批 2 样例与错误表；`component_tokens` 增 `TextAreaHeight` 规范化/行高公式与四主题构造校验；`compile_fail` 增批 2 裸样式拒绝与调用形状 pass；新增真实窗口 `component_behavior_batch2`（Checkbox/Switch 点击与像素、indeterminate、disabled/invalid、RadioGroup 方向键 FollowFocus/跳过禁用/环绕、Space 选中不取消、点击选择/已选不取消、禁用组/项）。命令见下方。

## 语义色与状态（决定，详见过程记录）

- **变体色只在语义 token 里选**（color-surfaces §5）：不混色、不做亮度变换、不读主题模式。
  - 有底色的变体（`primary`/`danger`/`secondary`）内容闭包只选**基础表面**与文字 tone；hover/pressed/disabled 的**背景**由运行时 Pressable 状态层叠画：`primary` 基础 `accent.default`（强调表面：hover `accent.hover`、pressed `accent.pressed`、disabled `bg.disabled`）；`danger` 基础 `danger.default`（hover/pressed/disabled 用危险组角色与 `bg.disabled`）；`secondary` 基础 `bg.surface` + 边框 `border.default`/`border.1`（中性表面：hover/pressed/disabled 叠 `state.hover`/`state.pressed`/`state.disabled`；disabled 边框 `border.subtle`）。内容闭包不再把背景换成 hover/pressed token，避免与状态层重复叠色（状态层是唯一状态着色路径）。
  - `quiet`：无默认背景/边框，运行时不叠状态层；内容闭包直接按 `InteractionState` 选 `color.state.hover`/`color.state.pressed`（pressed 优先于 hover；disabled/loading 无背景）。
  - 文字/图标 tone：`primary`/`danger` 用 `OnAccent`（`color.text.onaccent`）；`secondary`/`quiet` 用 `Primary`；disabled 一律 `TextTone::Disabled`（`color.text.disabled`）。图标 tone 与标签一致。
  - 状态优先级：disabled 常驻（运行时不绘制 hover/pressed）；loading 阻止激活、保持基础表面（不绘制 hover/pressed；忙态由静态圆点表达）；pressed 优先于 hover。焦点环由运行时焦点层按 `Pressable::focus_radius(radius.3)` 绘制，不进内容闭包。
- **Badge**：neutral = `bg.subtle` + Secondary；accent/success/warning/danger = 对应 `*.default` 表面 + OnAccent 文字；状态点与文本同色、4dp、装饰隐藏。
- **Surface**：只选 `elevation.*` 等级；配对背景/边框/阴影由 `Base::elevation`（`gelv_ui::elevation`）解析，不单独拼背景色与阴影。
- **Divider**：线宽 `border.1`、颜色 `border.default`；默认 Separator 语义（`FocusScope` + `Role::Separator`，不参与焦点、无动作），`decorative(true)` 不建语义节点。

## 公开 API 守卫与测试

- `tests/api_surface.rs`：根导出名字快照（43 个名字；所有模块私有，只经 `pub use` 暴露）；公共源码禁 GPUI/底座标识符；公共签名禁裸值类型与裸数值（`Color`/`Length`/`Elevation`/`f32`/`f64`/`u32`…）；`STYLE_SURFACE_FILES` 签名白名单（token 句柄/闭集/结构布尔/文本内容/子 Element）；组件 crate 不依赖 gpui；README 清单同步。
- `tests/component_api_samples.rs`：纯 CPU 的批 2 调用形状（写邮件表单 + 设置项：TextField/TextArea/Checkbox/Switch/RadioGroup 全部属性与回调、四主题外全部尺寸/方向/变体、`validate()`）与错误表（空标签、TextField 多行/TextArea 单行、空选项标签、缺选项、重复值、空白 error 视为无错误）；以及批 1 调用形状（`Surface` + 布局 + `Text`/`Icon`/`Divider`/`Badge`/`Button`/`IconButton` 构造并 `Element::validate()`）；错误表：Button 空标签（契约原文）、`AccessibleName` 空/空白拒绝、`IconButton` 空名称字面量构造期 panic、Badge 空文本诊断、Surface 空表面合法、IconGlyph 信息性缺名诊断。
- `tests/component_tokens.rs`：`ControlSize`/`IconSize` → 真实主题 token（`size.control.sm/md/lg` 28/32/40dp、`size.icon.sm/md/lg` 16/20/24dp、`size.hit.min` 24dp；四 profile）与全部变体在四主题下静态校验。
- `tests/compile_fail.rs` + `tests/ui/*`（trybuild）：`fail_batch1_raw_style.rs`（裸颜色/裸尺寸/裸 padding/裸圆角/不存在样式入口/字符串 tone）、`fail_icon_button_missing_name.rs`（缺可访问名称）、`pass_batch1_public_api.rs`。
- 单元测试（`src/lib.rs`）：palette 语义组 token/状态优先级/disabled/loading；`ControlSize`→`size.control.*`/`size.icon.*` 与按钮度量（height=control token、padding_x=space.4、gap=space.2、radius=radius.3、hit_min=size.hit.min）；Surface 四等级→`elevation.*`；Badge 五变体；Icon 14 关联常量与 `IconName` 变体一一对应；错误表。
- 行为测试（`tests/component_behavior_batch2.rs`，真实窗口 `ViewSession`，1 项，约 28s）：Checkbox/Switch 点击切换（on_change(next) 消息→update→重建、标记/轨道像素、画面变化）、indeterminate 场景 Mixed 视觉与激活→true、disabled 场景点击/键盘无消息且画面不变、invalid 场景错误行取代说明且 invalid Checkbox 仍可交互、RadioGroup 点击已选项不取消/不发消息、点击其它项发一次并移动内点、禁用项不响应、方向键 Right/Left/Down FollowFocus 移动即选中（跳过禁用项、首尾环绕、每次一次 on_change）；几何用 `ViewGeometry` 元素身份路径取按钮/指示器坐标。
- 行为测试（`tests/component_behavior.rs`，真实窗口 `ViewSession`，1 项，约 13s）：`Button`/`IconButton` 的指针点击激活（各自恰好一次）、IconButton 命中区（Md 32dp 正方形：左缘内 3dp 命中、右缘外 2dp 不命中）、disabled/loading 点击不激活、`primary` 悬停像素 = `accent.hover`、按下像素 = `accent.pressed`、disabled 危险按钮 = `bg.disabled`、loading secondary 保持 `bg.surface`、键盘 Tab→Enter 激活 Button 与 IconButton（名称不参与激活）、激活重建后继续可激活。`InputScript::key` 走 GPUI `dispatch_keystroke`（无独立按下/释放事件步骤），Pressable 的 Space「内部释放才激活」由运行时键层与 `gelv_ui` 的交互/焦点模型测试覆盖，未在本文件重复。`IconGlyph` 目前在运行时 lowering 中是图标槽尺寸的空白盒（见限制），行为测试不核对图标像素。

## 命令（worktree 根目录）

```powershell
cargo test -p gelv-components --lib                    # palette/度量/错误表单元测试
cargo test -p gelv-components --test component_api_samples
cargo test -p gelv-components --test component_tokens
cargo test -p gelv-components --test api_surface
cargo test -p gelv-components --test compile_fail
cargo test -p gelv-components --test component_behavior   # 真实窗口行为（ViewSession，批 1）
cargo test -p gelv-components --test component_behavior_batch2 # 真实窗口行为（Checkbox/Switch/RadioGroup）
cargo clippy -p gelv-components --all-targets --all-features --locked -- -D warnings
cargo fmt --all -- --check
```

## 限制与后续接点

- **批 2 文本输入行为依赖文本运行时接线（当前未合入）**：`TextInput` 节点（kind `text-input`）不在 `runtime::check_mountable` 已挂载集合，故 `TextField`/`TextArea` 目前只能在 CPU 构造并 `validate()`；键入/粘贴、Enter submit、TextArea 换行/主修饰键+Enter、focus/blur 消息、只读/禁用无编辑、清除动作发一次 on_change（且 TextInput 不重复）、IME、命中/焦点顺序等真实窗口行为待文本接线合入后补（过程记录 §4 列出了验收清单）。`on_change`/`on_submit`/`on_focus`/`on_blur`/`placeholder`/`disabled`/`read_only`/`invalid`/tone/语义关系已转发到内部 `TextInput`，清除动作用 `Pressable` 调 `replace_text_with_history("")` 返回一次 on_change（需要 `on_change` 且文本非空、非只读/禁用才显示）；`TextInput` 的 on_change 只来自自身输入命令，程序化清空不重复（文本接线后需实测核对）。
- **TextAreaHeight 像素高度尚未应用**：`TextInput` 原语无 `height`/`rows`，组件 `Into` 拿不到 Theme 解析 `type.body` 行高；`TextAreaHeight::{FixedRows,AutoGrow}` 的规范化与高度公式（行数×22dp + 上下 `space.2`=8dp）已在 crate helper/单测核对，但 Element 布局高度仍由 TextInput 决定。AutoGrow 超过 max 的内部滚动还依赖滚动容器接线。
- **required/invalid/disabled 的语义状态缺口**：`TextInput` 无 `.required`/显式 name，`FocusScope` 无 required/invalid/disabled 状态入口，`Element` 语义附着只有 id/关系/live；当前 required 只显示标签后 4dp Box 圆点（不进入名称），RadioGroup 的 invalid/required/disabled 体现在视觉/字段消息/选项禁用上，组级语义状态未暴露。错误文本有 `semantic_id("error")` + `Polite` live，说明/错误关系挂在 TextInput/FocusScope 上；语义快照当前为 `None`（runtime-uia 未接），行为测试未断言语义树。
- **标签点击聚焦与 `show_label(false)`**：当前公开原语没有 focus 请求入口，标签点击聚焦控件未实现（标签为纯 Text + `semantic_id("label")`，不伪造 Pressable 以免抢焦点/成为按钮）；`show_label(false)` 省略可见标签行但控件仍 `.labelled_by("label")`，可访问名称来源需输入原语增加显式 name 或允许视觉隐藏标签节点。`label` 为空/仅空白始终是静态错误（即使隐藏标签）。
- **Space 切换自动化边界**：`InputScript::key` 只派发 key down（无 key up 步骤）；Checkbox/Switch/RadioButton 的 Space 释放激活由 `gelv_ui` 焦点模型（`FocusRole::space_activates` 含三类角色、Space press/release 路径）覆盖，本批行为测试覆盖点击与方向键；与批 1 记录一致。
- **IconGlyph 绘制未接**：错误图标只占 `size.icon.*` 空白槽（布局/尺寸正确、无像素）；Checkbox/Switch/Radio 指示器用 Box/Frame 几何（圆点/横条/内点）自绘，不依赖图标绘制。
- **RadioGroup 重复值诊断**：`V` 无 `Debug` 约束（契约 §3.7 仅 Clone+PartialEq），`RadioGroup 选项值重复：第 i 项与第 j 项` 用序号定位而非 `<value Debug 摘要>`；如需完全按契约表示先修订约束/错误表。选项标签为 `Text::body` 可见文本，与 Pressable 的 name 并存；runtime-uia 语义构建合入后需确认不产生重复可读节点。

- **运行时交互已接（main `3757d1c`）**：`Button`/`IconButton` 生成的 `Pressable` 由运行时消费，行为测试 `tests/component_behavior.rs` 真实窗口覆盖点击/Enter、disabled/loading、hover/pressed 像素、命中区与重建；Space「内部释放才激活」与重复触发阻止由运行时键层/焦点模型测试覆盖（InputScript 无按键释放步骤）。
- **IconGlyph 运行时接点**：`icon-glyph` 节点已由 `layout::lower_inner` 降为图标槽尺寸（`size.icon.*`）的空白盒，保证含图标的组件树可挂载与命中/布局正确；**图标实际绘制未接**（运行时绘制层需调用 `adapter::icon::paint_icon`/`icon_element`，并在 `adapter/view` 挂载图标切片）；装饰性图标的语义隐藏保持；信息性图标按 Image 角色 + 名称的语义树输出需语义运行时新增分支（`semantics_runtime` 目前只处理 text/pressable/focus_scope）。信息性缺名是静态诊断。
- **Frame 运行时**：`Frame` 已接入 `layout::lower_inner`（在 `LowerHook::lower` 返回 `None` 之后处理），降为带样式 Box + `StackLayout`/`FrameLayout`；运行时的 `LowerHook` 当前只接管 wrap/focus_scope/pressable，`Frame` 走 `lower_inner` 分支，子元素按 `LowerStep::Child(i)` 记身份路径。`Frame`/`IconGlyph` 的语义透明/槽位规则如上。
- **页面与 `Frame` 的关系**：页面经 `gelv_components` 使用（`Surface`/`Button`/`IconButton`/`Badge` 等组件）；`Frame<M>`（`gelv_ui::layout::Frame`，根重导出 `Frame`）是供这些组件展开的低层带样式容器原语，不是页面组件入口——页面应使用组件而非直接 `Frame`。
- **loading 表达**：批 4 `Spinner` 之前用静态 8dp 圆点（图标槽大小、居中、装饰隐藏）；不旋转图标本体、不改变按钮尺寸。
- **Tooltip**：`IconButton::tooltip` 只记录文本（crate 内 `tooltip_text()`）；Tooltip 原语在批 4/浮层接线，不作为可访问名称的替代。
- **Text 的 max_lines(0)**：契约错误表要求静态校验 `Text 的 max_lines 必须 ≥ 1`，当前 `gelv_ui` 的 `Text` 节点尚未实现该诊断（排版算法把 0 夹到 1）；属 M4 排版/元素原语缺口，本批不重复造壳，随 `gelv_ui` 修正后组件自动获得。
- **Image 组件缺口**：`Image`/`ImageSource`/`ImageFit` 不在本批（M4 图像节点与适配绘制存在但 Image 组件壳未交付），页面暂不能经 `gelv_components` 使用 `Image`；按 lead 计划在后续批/任务补。
- **状态着色路径**：hover/pressed/disabled 背景由运行时 Pressable 状态层叠画（`view` 的 `StateOverlay`），组件内容闭包只给基础表面；quiet 无背景故在闭包里直接选 `state.*`。这是当前原语（`Pressable` 状态层 + `Frame`/`Box` 单层背景）下的统一口径；若未来去除运行时状态层，需要把 hover/pressed/disabled 背景选择移回组件内容闭包（palette 单点改动）。
- **布局原语重导出范围**：本批重导出 `HStack`/`VStack`/`Grid`/`GridTrack`/`Spacer`/`Adaptive`/`SplitPane` 与相关闭集、`Text` 家族、`Box`/`SizeRule`/`tokens`/`Element`/`AccessibleName`/`UiError` 与 `box_model`；`ScrollArea`/`ScrollState` 等其余页面名字随后续批补齐。
