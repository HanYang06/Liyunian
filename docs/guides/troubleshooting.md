# 排障与常见问题

你给设置页加了一个字段，又把 `themes/light.css` 里的一行颜色改了。`cargo test -p gelv-theme --locked` 立刻停下，报 `[light] 必需配色角色 ... 缺失`；你补上颜色再编译页面，编译器又拒绝 `Box::new().background("#ff0000")`；等你换成 token 句柄，真实窗口测试跑了很久，最后停在 `等待下一帧超时（约 8 秒）`。这三个错误看起来都像“界面没跑起来”，其实分属三道不同的关口，修法也完全不同。

## 1. 先把错误放回它出现的关口

格律尽量把错误挡在它发生的那一层，而不是留到画面上变成一片空白或一种错误颜色：

- **编译期**：公开 API 只接收 token 句柄、闭集枚举、文本与 `Element<M>`。裸颜色、裸尺寸、裸样式方法根本不存在，GPUI 类型也不会出现在公开面。这类错误出现在 `cargo check` / `cargo test` 的编译步骤，见第 3 节。
- **主题准备**：`Theme::prepare` 读取 `themes/base.css` 与 profile 源，检查角色清单、改名残留、类型化预热、语义规则与对比度。任何一项失败都使整份主题不可用，见第 2 节。
- **视图校验与挂载**：`Element::validate()` 不依赖窗口和主题，先检查作者数据错误；挂载时再检查文本输入绑定、虚拟列表 key、图像尺寸与布局溢出。失败时视图树不会以半成品挂载，见第 4、5、7 节。
- **运行时与测试**：浮层的开关、焦点、滚动与消息队列由父层状态和运行时模型共同驱动；真实窗口测试再叠加注入时钟、离屏窗口与截图/几何基线，见第 6–10 节。
- **开发治理**：多个工作树同时构建时，构建锁、合并锁与日志决定你能不能在当前这一刻拿起键盘，见第 11–12 节。

先按你手里的错误决定从哪一节读起：

| 你看到的 | 它发生在哪一步 | 去读 |
| --- | --- | --- |
| `error[E0308]`：expected `Token<Color>`, found `&str`；或 `no method named ...`、`this function takes 2 arguments` | 编译期 | 第 3 节 |
| `ThemeError::Roles`、`References`、`Token`、`Semantics`、`Contrast`，或 `[read]` / `[merge]` / `[prepare]` 开头的 `TokenError` | 主题准备 | 第 2 节 |
| `validate()` 返回 `Button 标签不能为空...`、`Tabs 选中标签缺少面板`、`Popup 缺少内容` | 静态校验 | 第 4 节 |
| `TextInputState 同时被 ... 绑定`；`VirtualList key 重复：index ...`；`VirtualList 缺少 ...` | 文本输入/虚拟列表 | 第 5、7 节 |
| `SplitPane 溢出：min_first + min_second > 可用宽度`；`Image 无法确定布局盒子：...` | 布局或 lowering | 第 4、9 节 |
| 浮层关不掉、焦点不见了、滚动没把目标带入视野、虚拟列表定位异常 | 运行时状态与持有者 | 第 6、7 节 |
| `等待下一帧超时（约 8 秒）`、`等待视图宿主空闲超时（约 8 秒）`、截图/几何/语义基线与基线不一致 | 真实窗口测试环境 | 第 8 节 |
| 125% / 150% / 200% 下尺寸或点击位置对不上 | 缩放换算 | 第 9 节 |
| `unresolved import gelv_ui::testing`、测试函数找不到 `ViewSession` 或报 `Send` 约束 | `test-support` 特性与测试会话 | 第 10 节 |
| `waiting for lock`、`gelv-build.lock` / `integrate.lock`、测试进程残留、想查上一次运行的完整输出 | 开发治理 | 第 11、12 节 |

### 一条消息走完一轮

在动手修之前，先把运行时的心智模型立起来。一个页面由四样东西组成：父层状态、纯视图函数、更新函数与主题快照。

```rust
// 页面状态归父层所有；需要跨重建保留的句柄也放在这里。
#[derive(Clone)]
struct AppState {
    email: TextInputState,      // 一个编辑缓冲区
    scroll: ScrollState,        // 一份滚动偏移
}

fn view(state: &AppState) -> Element<Msg> {
    // 只描述界面：读 state，构造 Element<Msg>；不在这里改 state。
    // ...
}

fn update(state: &mut AppState, message: Msg, sender: &MessageSender<Msg>) {
    // 唯一修改业务状态的地方；由它决定是否 sender.send(...) 继续投递消息。
    // ...
}

let host = ViewHost::new(theme, state, view, update);
host.run()?;
```

一次完整的往返是这样的：输入事件或控件回调产生 `M`，消息进入先进先出队列；运行时逐条调用 `update(&mut S, M, &sender)`；这一批处理完，再调用一次 `view(&S)` 得到新树，校验、挂载、布局、绘制。`update` 运行期间新入队的消息进入下一批，不在当前调用栈里递归触发更新；一帧内可以处理多批消息、多次重建，但只布局和绘制一帧；没有消息、输入、活动过渡或到期计时器时不请求帧。

这个模型解释了几件很容易被当成“组件 bug”的事：

- **状态属于父层**：`TextInputState`、`ScrollState`、`VirtualListState`、`SplitState`、`ToastHostState` 都是父层持有、克隆进视图的共享句柄。每次在 `view` 里新建一个句柄，下一帧就会丢掉上次的输入、偏移或活动项；同一个 `TextInputState` 同时被两个已挂载控件绑定则会触发挂载诊断（第 5 节）。
- **关闭浮层是消息，不是组件偷偷改状态**：`open` 这个 `bool` 归父层；`Popover` / `Menu` / `Dialog` 只发出关闭请求消息，父层在 `update` 里把它改回 `false`，下次渲染传回去，浮层才进入关闭流程（第 6 节）。
- **焦点是窗口级状态**：焦点由窗口级的 `FocusModel` 持有，按元素身份路径或稳定 key 识别控件，不放在某个组件自己的字段里；关闭浮层时焦点按打开者归属归还（第 6 节）。
- **重建不重置句柄，也不保留旧回调**：按句柄身份识别的控件跨重建、跨 `Adaptive` 方案切换仍是同一个控件；未选中的分支不挂载、不绑定。身份规则、消息批处理与重建保持规则见 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) §4–§5 与 [组件 API 形式](../design/liyunian-gelv/component-api.md)。

## 2. 主题准备失败：整份主题，要么成立要么不可用

主题不是“一堆按 key 查的字符串”，而是一份一次性准备完成、之后只读的快照。`TokenStore::prepare` 从需求集合出发解析引用、转换类型并封存；`Theme::prepare` 在它之前检查角色与改名残留，在它之后检查语义规则与对比度。失败时不会返回半套主题，所以宿主不会带着错误的颜色开窗。

```rust
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::Theme;

let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;
```

`from_theme_dir` 按 `themes/` 的约定装配 `base.css`、`light.css`、`dark.css`、`light-high.css`、`dark-high.css`，源标识取文件名（不含扩展名）。挂载顺序是 base → 额外共享源（按添加顺序）→ profile；后挂载的同名 key 覆盖先挂载的。`Theme::prepare` 的检查顺序固定如下，错误属于哪一段，就先看哪一段：

| 顺序 | 阶段 | 做什么 | 返回的错误 | 典型消息开头 |
| --- | --- | --- | --- | --- |
| 1 | 源读取 | 读取并合并 base、额外共享源与 profile 的原始条目 | `ThemeError::MissingProfile` / `ThemeError::Source` | `theme profile ... has no configured source`；`cannot read theme source ...` |
| 2 | 角色清单 | 必需角色是否齐全、配色角色是否在每个 profile 各自声明、是否有未登记角色或保留键 | `ThemeError::Roles(RoleReport)` | `角色检查失败（N 项）` |
| 3 | 改名残留 | 扫描全部引用，语义族命名空间里的目标必须是清单角色 | `ThemeError::References(ReferenceReport)` | `引用残留检查失败（扫描 N 条引用，M 项问题）` |
| 4 | 类型化预热 | `TokenStore::prepare`：解析引用、判环、转换类型、校验复合字段 | `ThemeError::Token(TokenError)` | `token prepare failed: [read]` / `[merge]` / `[prepare]` |
| 5 | 语义规则 | elevation 的配对与层数、`type.*` 的 `font_family` 引用 | `ThemeError::Semantics(SemanticsReport)` | `语义检查失败（评估 N 项规则，M 项问题）` |
| 6 | 对比度 | 按 profile 的对比度档位检查颜色矩阵 | `ThemeError::Contrast(ContrastReport)` | `对比度检查失败：[light] N / M 项未达门槛` |

流程编排在 `gelv/theme/src/prepare.rs`；源读取在 `raw.rs` 与 `source.rs`，角色清单、改名残留、语义规则与对比度分别在 `role.rs`、`reference.rs`、`semantics.rs`、`contrast.rs`；类型化预热的规则在 `gelv/token/src/store.rs` 与 `value.rs`、`composite.rs`。设计依据见 [Token 运行时](../design/liyunian-gelv/tokens.md) §3–§4、[主题与度量](../design/liyunian-gelv/theme-metrics.md) §7 与 [颜色、表面与状态层](../design/liyunian-gelv/color-surfaces.md) §6。

### 缺角色、未登记角色与保留键

角色清单检查一次会报出所有问题，按角色 key 排序，问题分为缺角色、profile 未各自声明、未登记角色与保留键四类：

```text
[light] 必需配色角色 `color.bg.canvas` 在 base 与 profile 合并后仍缺失
[light] 必需共享角色 `space.3` 在 base 与 profile 合并后仍缺失
[light] 配色角色 `color.bg.canvas` 没有在 profile 源里声明（每个 profile 必须各自完整声明全部颜色角色）
[shared:base] 角色 `color.accent.subtle` 不在 `color` 族清单里（未登记角色，或角色改名后的残留）；调色板等原料请放在非语义命名空间（如 `palette.*`）
[profile:light] 角色 `motion.duration.medium` 不在 `motion` 族清单里（未登记角色，或角色改名后的残留）；调色板等原料请放在非语义命名空间（如 `palette.*`）
[shared:base] 键 `border.hairline` 不得写进 KV：border.hairline 是渲染适配层按 1 物理像素解释的保留语义，不写进 KV
```

**缺角色**分两种作用域。共享角色（`space.*`、`size.*`、`radius.*`、`border.*`、`opacity.*`、`motion.*`、`layer.*`、`layout.*`、`font.*`、`type.*`、`elevation.*`）在 base 或 profile 任一处声明即可；颜色角色是 **profile 作用域**：`light.css`、`dark.css`、`light-high.css`、`dark-high.css` 必须各自完整声明全部 `color.*`，不能只写在 `base.css` 里，也不能假定别的 profile 会回退。四种 profile 是各自独立预热的整快照，缺一个颜色就不可用。修法是补齐对应 profile 文件里的声明；如果某个值是多个 profile 共享的度量或排版角色，才放进 `base.css`。

**未登记角色**这类错误只针对“语义族命名空间”：key 的第一段是 `color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、`layout`、`font`、`type`、`elevation` 之一。出现在这些命名空间里却不在角色清单中的 key 一律报错，哪怕没有页面引用它——角色改名后的旧名字往往就长这样（例如把 `color.text.muted` 换成 `color.text.tertiary` 却忘了删旧声明）。修法是把 key 改回清单里的登记名；调色板等主题实现用的原料放到非语义命名空间（如 `palette.*` 或 `palette.brand.500`），它们不属于语义角色，引用它们也不会被当成角色。

**保留键**：`border.hairline` 表示“最细可见线”，由渲染适配层恒按 1 物理像素解释，不是固定 1dp 的普通线宽；它不写进主题文件，写了会报上面的禁止键错误。

角色 key 只允许小写字母、数字与句点，文档里的 camelCase 已落成小写形式（例如 `color.text.onaccent`、`color.focus.ringoffset`、`type.bodystrong`）。`RoleInventory::standard()` 是全部 106 个标准角色；`try_with_extra` 只用于在设计文档里登记过的新角色，并会校验 key 语法、族首段与重复。

### 引用残留、引用缺失与引用环

引用检查分两处做，因为目的不同。

**改名残留**由 `gelv/theme` 的原始层扫描负责：合并后的所有引用（顶层、列表项、复合值字段里）只要目标以语义族开头，就必须是角色清单里的登记角色；没有被 demand 的别名也会被检查，因为别处对旧名字的引用不一定被 demand，却会在改名后残留下来。消息形如：

```text
`palette.alias` 的 `$` 引用了 `color.text.tertiary`，但它不是角色清单里的语义角色（源 base）；可能是角色改名后的残留，或引用了未登记的角色
`elevation.raised` 的 `$.shadow[0].color` 引用了 `color.shadow.renamed`，但它不是角色清单里的语义角色（源 base）；可能是角色改名后的残留，或引用了未登记的角色
```

`$` 表示值本身，`$.shadow[0].color` 表示复合值里的字段路径。引用的合法性与存在性、类型一致性、环检测由 `TokenStore::prepare` 判定：

```text
token prepare failed: [prepare] required token is missing (key: color.bg.canvas) (expected: Color)
token prepare failed: [merge] reference target `color.missing` is missing (reached from `elevation.raised`) (key: elevation.raised) (field: surface) (expected: Elevation) (raw: elevation with 2 field(s)) (source: theme) (at: line 1, column 9)
token prepare failed: [merge] reference cycle: cycle.a -> cycle.b -> cycle.a (key: cycle.a) (expected: Number) (raw: reference "cycle.a") (source: base)
```

这些阶段要分清：

- `[prepare] required token is missing` 表示被需求的 key 根本不存在于合并后的表里（`ThemeBundle` 会把清单里的每个角色都登记为需求）。
- `[merge] reference target ... is missing` 表示 key 存在，但它引用的目标不存在；消息里的 `reached from` 是正在预热的根角色。引用按合并后的整张 key 表解析，前向引用与后向引用等价，所以声明顺序不影响结果。
- `[merge] reference cycle` 是环，消息按顺序列出完整 key 链；复合值或列表里的环还带字段路径。
- 只有被需求的根 key 才会被解析与转换：一个没被 demand 的 `palette.*` 别名即使指向不存在的 key，也不会在预热里报错；它一旦被某个被需求的角色引用，就会沿链被检查。
- 同一份源内重复声明同一个 key 是读取错误（见下节）；**不同源**之间同名 key 是覆盖关系，后挂载的覆盖先挂载的。

引用写法本身的语言规则也有限制：CSS 里只有 `var(--token-name)`，不带第二个回退参数，不能嵌套；`--color-accent-default` 映射到 `color.accent.default`。用错旧名或大小写（例如引用里残留 `color.text.onAccent`）会被当作未登记角色抓住。修法是统一使用角色清单里的 key，并删掉不再存在的旧键。

### CSS 方言与读取失败

`themes/` 里的文件是受限的 CSS 自定义属性方言，不是完整 CSS：文件只允许注释与恰好一个 `:root { ... }` 规则；规则内只允许以 `;` 结尾的 `--token-name: value;` 声明；没有级联、继承、选择器匹配，也没有 `@import`、`@media` 或嵌套规则。读取失败属于 `ThemeError::Source`，消息带源标识与行列位置：

```text
cannot read theme source `base`: the CSS function `calc()` is not supported in this dialect at line 2, column 14
cannot read theme source `light`: duplicate token key `space.3` in the same source at line 1, column 25
```

常见触发点：

- **声明名**只允许小写 ASCII 字母、数字和单个连字符；连字符对应 key 的句点。`--type-body-strong` 映射成的是 `type.body.strong`，不是 `type.bodystrong`；要写 `type.bodystrong`，声明名必须是 `--type-bodystrong`。大写、下划线、点号、连续或首尾连字符都读不过去。
- **字符串**要双引号；字体族名带空格时必须写成 `"Microsoft YaHei UI"`，裸标识符会报 `bare identifier ... is not a value; strings need double quotes`。
- **函数与写法**：`calc()`、`min()`、`max()`、`clamp()`、`env()`、`attr()`、`url()`、`rgb()` / `rgba()` / `hsl()` / `hsla()` / 其他颜色函数、渐变函数、`!important`、算术表达式都不在方言里；颜色只能写十六进制 `#RRGGBB` 或 `#RRGGBBAA`，色值非法在预热阶段报格式错误（`#RGB` 简写能通过词法，但转颜色时会失败）。
- **同源重复 key**：同一个 `:root` 里写两次 `--space-3` 是读取错误；想覆盖请把覆盖放进后挂载的源（如 profile 覆盖 base），不要在同一文件里重复写。
- **词法合法但类型不合法**在预热阶段失败：`--space-3: 14px` 会报长度必须使用 `dp` 单位（示例给出 `8dp`），实际收到 `14px`；普通 `Length` 拒绝负值（错误里带 `(expected: Length)`、原始值摘要与声明位置）。`Duration` 用 `ms` 且非负；`Easing` 是 `cubic-bezier(...)` 四个有限数且两个 x 在 `0..=1`；`Number` 必须有限。

JSON 与 TOML 是兼容源：同样归一化为同一套 key 与原始值。写 JSON/TOML 时，带 `$type` 的对象才是复合值；普通嵌套对象会被展平成点分 key。漏写 `$type` 的复合值会被展平成带下划线的 key（例如 `type.body.font_family`），读取阶段就会因非法 key 失败；`$ref` 对象只能包含 `$ref` 一个键。

### 复合值：字段缺失、路径与类型标签

主题里的三种类型化值函数各有固定字段：

- `text-style(font_family, font_size, font_weight, line_height, tracking)`：`tracking` 也是必填；`font_family` 必须是 `font.*` 角色引用。
- `shadow-layer(offset_x, offset_y, blur, spread, color)`：五个字段都必填；`color` 必须是颜色角色引用。
- `elevation(shadow, surface, border)`：`shadow` 与 `surface` 必填，`border` 可选；`shadow` 是 `shadow-layer` 列表；`surface`、`border` 必须是颜色角色引用。

`surface`、`border`、阴影层 `color`、`font_family` 这些语义角色字段不能用内联字面量顶替：类型转换在解析前要求它们先是引用（`parse_role`），即使内联字面量类型相符也会被拒绝。常见诊断：

```text
token prepare failed: [prepare] missing required field `tracking` (key: type.body) (field: tracking) (expected: TextStyle) (raw: text-style with 4 field(s)) (source: theme) (at: line 3, column 3)
token prepare failed: [prepare] length must not be negative, got `-1dp` (key: elevation.raised) (field: shadow[0].blur) (expected: Elevation) (raw: elevation with 2 field(s)) (source: theme) (at: line 4, column 3)
token prepare failed: [prepare] expected a `text-style` value, got typed value `elevation` (key: type.body) (expected: TextStyle) (raw: elevation with 2 field(s)) (source: theme) (at: line 1, column 37)
```

读法：`key` 是正在预热的根角色；`field` 是相对根的字段路径（列表项写成 `shadow[0]`，嵌套字段写成 `shadow[0].blur`）；`expected` 是根转换器期望的 Rust 类型；`raw` 是根原始值的摘要；`source` 与 `at` 指向提供最终原始值的声明。修好对应字段即可：缺 `tracking` 就补上，`blur` 不能为负，`elevation(...)` 不能填给需要 `text-style` 的角色，`font_family` 要引用 `font.*` 而不是内联列表，字体栈不能为空、不能有条目重复或空白名字。

### 语义规则：类型对不代表角色配对对

类型化预热能保证 `elevation(...)` 字段类型正确，但保证不了“raised 配 raised 的表面”“阴影颜色用的是语义角色”“字体族引用的是 `font.*` 角色”。这些在 `Semantics` 阶段检查，每条问题带角色 key、字段路径与规则名：

| 规则名 | 要求 |
| --- | --- |
| `elevation-surface-pairing` | `elevation.flat` 的 `surface` 引用 `color.bg.canvas`；`elevation.raised` → `color.bg.raised`；`elevation.overlay` → `color.bg.overlay`；`elevation.modal` → `color.bg.modal`。引用沿顶层别名追到最终原始值后仍按字段里的角色判断，所以把 `elevation.modal` 别名成 `elevation.raised` 也会失败。 |
| `elevation-border-role` | `border` 可选；若存在，必须引用一个已登记的 `color.border.*` 角色。 |
| `shadow-color-role` | 每个 `shadow[i].color` 必须引用一个已登记的 `color.*` 角色；`palette.*` 等原料即使色值合法也不算。 |
| `flat-shadow-layers` | `elevation.flat` 的阴影层数必须为 0。 |
| `minimum-shadow-layers` | `raised` / `overlay` / `modal` 至少 2 层阴影（接触层 + 环境层）。 |
| `font-family-role` | 每个 `type.*` 的 `font_family` 必须引用 `font.*` 族里的角色（如 `font.ui`、`font.mono`），不能直接引用非角色字体栈。 |

消息以规则名开头，例如 `[elevation-surface-pairing]` 后接角色 key、字段路径与说明；上面的 surface 错误会告诉你要引用 `color.bg.raised` 而实际引用了 `color.bg.surface`。修法是让 `shadow`、`surface`、`border` 与角色等级对应：`flat` 不加阴影，`raised` / `overlay` / `modal` 各写两层或以上，颜色一律引用语义颜色角色。完整约定在 [抬升](../design/liyunian-gelv/elevation.md) §2–§4 与 [排版](../design/liyunian-gelv/typography.md) §2–§3。

### 对比度：按 profile 档位检查整套矩阵

`Contrast` 阶段在预热成功后评估一整套矩阵，不是只测几个主色对：文本、语义前景、边框、焦点环、状态层合成表面、填充色上的文字、选区文字与高亮、禁用文字都在表里（默认禁用态只测量、不计失败）。门槛来自 profile 的对比度档位：常规档正文 ≥ 4.5:1、大字/必要图形/边框/焦点环 ≥ 3:1；高对比档正文 ≥ 7.0:1、图形 ≥ 4.5:1。颜色带 alpha 时先按 sRGB source-over 叠到已解析的背景上再算；状态层（hover/pressed/selected）与其组合也会作为合成背景参与。

```text
对比度检查失败：[light] N / M 项未达门槛
  - [light/text] color.text.muted (#rrggbbaa) on color.bg.canvas (#rrggbbaa) = 3.42:1，需要 ≥ 4.50:1，fail
```

（行内颜色是实际前景/背景的八位十六进制，这里用占位表示。）失败时报告保留全部检查结果，`ContrastReport::failures()` 能筛出失败项，`exempt_count()` 给出豁免项数量。修法是改颜色值或改它引用的语义角色，而不是放宽门槛；`ThemeBundle::with_contrast_policy` 的用途是在默认 WCAG 之上追加要求（例如给禁用文字设下限），不是把默认矩阵关掉。对比度模型与状态层合成顺序见 [颜色、表面与状态层](../design/liyunian-gelv/color-surfaces.md) §2、§5–§6，阈值表在 `gelv/theme/src/contrast.rs`。

## 3. 编译期守卫：裸样式、名称与底座类型

主题准备好后，页面代码里的下一类错误通常发生在编译期。它们不是“漏了运行时检查”，而是公开 API 故意没有留下那种写法：把错误挡在类型系统里，页面就写不出绕过 token 的颜色或尺寸，也导不进底座私有类型。相关约定见 [组件 API 形式](../design/liyunian-gelv/component-api.md) §2–§5 与 [工程基座](../design/liyunian-gelv/engineering-foundation.md) §6。

### 裸样式：方法收 token 句柄，不收数字和字符串

```rust
use gelv_ui::{Box, HStack, tokens};

// 编译失败：expected `Token<Color>`, found `&str`
// Box::new().background("#ff0000");

// 编译失败：expected `Token<Length>`, found floating-point number
// Box::new().padding(16.0);
// HStack::<()>::new().gap(8.0);

// 编译失败：expected `SizeRule`, found floating-point number
// Box::new().width(96.0);

// 正确：颜色、间距、圆角、边框、抬升都传类型化 token 句柄；尺寸传 SizeRule。
let scene = Box::new()
    .background(tokens::BG_CANVAS)
    .padding(tokens::SPACE_5)
    .radius(tokens::RADIUS_5)
    .width(gelv_ui::SizeRule::fixed(tokens::SPACE_10));
```

为什么不能收数字：页面只决定“用哪个语义角色”，具体数值由当前主题快照在预热时解析；换主题是换一份快照，页面不改。`SizeRule` 是同一条思路的产物：`SizeRule::fixed(token)`、`SizeRule::fill(FillWeight::ONE)`、`SizeRule::hug()` 这些选择本身是布局语义，不是裸像素。

`Text` 同样没有 `font_size`、`font_family`、`text_color`、`font_weight` 这些方法，传了会得到 `error[E0599]: no method named ... found for struct gelv_ui::Text`：

```rust
use gelv_ui::{Text, TextTone};

// 编译失败：Text 没有 font_size / font_family / text_color / font_weight
// Text::body("正文").font_size(14.0);
// Text::body("正文").text_color("#ff0000");

// 正确：排版角色与语义 tone 是闭集。
let title = Text::title("文件操作");
let note = Text::caption("2.4 MB").tone(TextTone::Secondary);
```

组件也不提供 `.padding(...)`、`.background(...)`、`.round()`、`.on_click(...)` 之类的链式样式方法。比如 `Button` 只管变体（`primary` / `secondary` / `quiet` / `danger`）、尺寸档 `ControlSize`、`disabled` / `loading`、图标槽位与 `on_press`；颜色与圆角由组件自己按主题与状态层决定。若你需要一个图片/图标的自定义尺寸，`Icon` 收 `IconSize` 闭集，不接受像素；`Icon::tone` 只收 `TextTone`。错误消息的形式是 `no method named ... found` 或 `expected TextTone, found &str`，修法是查该组件的公开方法，换成语义参数或换一个组件；所谓“这个组件的样式参数”在格律里不存在，需要新外观就先在设计文档里登记新语义，再改实现与守卫。

### 可访问名称：缺参数编译不过，空构造会报错

没有可见文字的控件必须有名称，而且名称不是可选参数。`IconButton::new(Icon::Close)` 少传名称时编译失败：

```text
error[E0061]: this function takes 2 arguments but 1 argument was supplied
  | IconButton::<()>::new(Icon::Close)
  | note: associated function defined here: pub fn new(icon: IconName, name: impl Into<AccessibleName>) -> Self
```

名称类型是 `AccessibleName`，在构造期拒绝空或仅空白文本，错误消息是「可访问名称不能为空或仅空白」。从字面量 `&str` / `String` 转换（`impl Into<AccessibleName>`）走的是 panic 的便捷入口，适合固定的非空字面量；动态文本先用 `AccessibleName::new` 拿结果：

```rust
use gelv_components::{AccessibleName, Icon, IconButton};

let close = IconButton::<Msg>::new(Icon::Close, "关闭");

// 动态名称：先拿到可读的 UiError，再决定向上返回还是使用默认文案。
let name = AccessibleName::new(row.title.clone())?;
let remove = IconButton::<Msg>::quiet(Icon::Close, name);
```

`IconButton`、`Image::new(source, alt)`、`Progress::new(name)`、`Spinner::new(name)`、`Tabs::label(name)` 等都走这套规则；`Icon` 默认是装饰性的，调用 `.accessible_name(...)` 后才变成带 `Role::Image` 的信息性图标；`Image::decorative(source)` 用于纯装饰图片。可访问名称模块本身是私有的，导入要写根重导出的 `gelv_ui::AccessibleName` 或 `gelv_components::AccessibleName`；`gelv_ui::accessible_name::AccessibleName` 会得到 `module accessible_name is private`。名称、值与关系契约见 [无障碍契约](../design/liyunian-gelv/accessibility.md) §3–§4。

### 底座类型与回调形状

公开 API 不导出 GPUI 类型，公共模块里也不允许出现底座标识符。页面如果写：

```rust
let _: Option<gelv_ui::Window> = None;   // cannot find type Window in crate gelv_ui
let _ = gelv_ui::gpui::Window;           // cannot find gpui in gelv_ui
```

修法不是在页面里找回 GPUI 名字，而是留在格律的公开面：用 `Theme`、`ViewHost` / `Host` 的 `run` 管窗口，用 `Element<M>`、`ViewSession`（测试）驱动界面。如果你在改 `gelv-ui` 本身，GPUI 只能留在私有 `adapter` / `contract` 里；`tests/api_surface.rs` 会扫描公共源文件里的底座标识符、公共签名里的裸值类型，并比对根导出快照。

另外三条常见编译错误来自闭包和类型约束：

- `update` 回调只修改状态、返回 `()`；消息通过 `&MessageSender<M>` 的 `send` 入队。写成 `|_: &mut S, _: M, _: &MessageSender<M>| -> bool` 会报 `expected ... to return (), but it returns bool`。
- `Element<M>` 要求消息类型 `M: Clone + 'static`；非 `Clone` 的 `M` 会报 `the trait bound NotClone: Clone is not satisfied`。回调、item 构建器与方案子树都拥有自己的数据，需要共享就捕获 `Arc` 或克隆值。
- 页面自己实现不了 `ElementNode`，也不能匹配或读取 `Element` 的私有节点；`Element` 是拥有型描述值，`Clone` 只共享同一份不可变节点（供组件把槽位捕获进内容闭包），不是深拷贝。

### 守卫测试失败怎么读

若你在仓库里改公开 API 或组件，编译通过后还可能看到守卫测试失败：

- **`gelv-ui` / `gelv-components` 的 `api_surface` 测试**：根导出快照、`PUBLIC_FILES`、`STYLE_SURFACE_FILES` 与裸值类型禁令。新公开模块或导出必须显式更新快照并评审；样式面文件的新构造器只能接 token 句柄、闭集枚举、结构布尔、文本内容与子元素。典型失败消息：`公开模块清单变了：新增/删除公开模块必须同步更新导出快照并评审`、`根重导出清单变了：...`。
- **`compile_fail` 测试**：`tests/ui/fail_*.rs` 配合 `.stderr` 快照，拒绝裸样式、错误入口、缺名称、私有底座类型等；`pass_*` 样例保证只用公开名字的调用能编译。如果是有意修改公开 API，先改样例，再用 `$env:TRYBUILD = "overwrite"; cargo test -p gelv-ui --test compile_fail` 重新生成 `.stderr`，逐条审阅差异；不要删除守卫或用 `pass` 掩盖错误入口。组件侧同样有 `cargo test -p gelv-components --test compile_fail`。
- **文档交叉守卫**：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1` 核对设计文档中的 token key、根导出名、26 个内核组件名，也核对设计文档、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录中的本地链接、三个文档索引的覆盖与根 `README.md`/`docs/README.md` 的入口链接；改了公开名字、token 或文档入口/索引后如果它失败，按它的 `FAIL` 行补设计文档、入口链接或索引，或修正别名表，详见 [scripts/dev 说明](../../scripts/dev/README.md) §8。

这些守卫不是“妨碍你加 API 的检查”，而是 [工程基座](../design/liyunian-gelv/engineering-foundation.md) §6 写明的接口合同：公开面只允许语义入口，破坏合同的编译通过样例本身才是要修的问题。

## 4. 挂载前的静态诊断：`validate()` 与组件错误表

编译通过后，下一道关口是静态校验。组件的 `Into<Element<M>>` 在展开时做完作者错误检查；发现错误就返回 `Element::diagnostic(可读消息)`——只带这一条诊断、不绘制任何内容的元素。`Element::validate()` 对整棵树做前序（节点自身 → 按声明顺序的子节点）深度优先遍历，返回第一条 `UiError`；没有诊断返回 `Ok(())`。它是纯函数，不依赖窗口、主题或运行时，测试里可以直接调用：

```rust
let element: Element<Msg> = /* 页面或组件构造出的元素 */;
element.validate()?;   // 第一条诊断的 UiError::message() 就是可读文本
```

校验是挂载的事务边界：`ViewHost::run()` 在开窗前校验初始视图，`ViewSession::new` 同样；初始视图失败直接返回 `Err(UiError)`，后续重建失败会让宿主以同一错误结束，不会把非法树挂上去，也不会留下“半个界面”。诊断消息即使为空或只有空白也算一条诊断，`validate()` 用兜底文本「元素校验失败：诊断消息为空」报告。规则见 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) §2.3；组件逐项契约见 [内核组件](../design/liyunian-gelv/kernel-components.md)。

### 组件与公开原语的静态诊断表

下表按当前实现列出会出现在 `validate()` 里的消息；空或仅空白文本按空处理。同一组件有多条检查时按表中顺序触发，前面的失败会遮住后面的：

| 组件 / 原语 | 触发条件 | 诊断文本 |
| --- | --- | --- |
| `Badge` | 文本为空/仅空白 | `Badge 文本不能为空（含义由文本表达）` |
| `Button` | 标签为空/仅空白 | `Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton` |
| `Checkbox` | 缺少标签或标签为空/仅空白 | `Checkbox 缺少标签（可访问名称来源）` |
| `Switch` | 缺少标签或标签为空/仅空白 | `Switch 缺少标签（可访问名称来源）` |
| `RadioGroup` | 标签为空/仅空白 | `RadioGroup 缺少标签（可访问名称来源）` |
| `RadioGroup` | 没有选项 | `RadioGroup 缺少选项` |
| `RadioGroup` | 选项标签为空/仅空白 | `RadioGroup 选项标签不能为空（可访问名称来源）` |
| `RadioGroup` | 两个选项值相等 | `RadioGroup 选项值重复：第 i 项与第 j 项` |
| `TextField` | 标签为空/仅空白 | `TextField 缺少标签（可访问名称来源）` |
| `TextField` | 绑定的是多行句柄 | `TextField 需要 TextInputState::single_line()，收到多行状态` |
| `TextArea` | 标签为空/仅空白 | `TextArea 缺少标签（可访问名称来源）` |
| `TextArea` | 绑定的是单行句柄 | `TextArea 需要 TextInputState::multiline()，收到单行状态` |
| `Select` | 标签为空/仅空白 | `Select 缺少标签（可访问名称来源）` |
| `Select` | 没有选项 | `Select 缺少选项` |
| `Select` | 选项标签为空/仅空白 | `Select 选项标签不能为空（可访问名称来源）` |
| `Select` | 两个选项值相等 | `Select 选项值重复：第 i 项与第 j 项` |
| `Select` | 去空白后两个选项标签相同 | `Select 选项标签重复：第 i 项与第 j 项（label）` |
| `Tabs` | 没有任何标签 | `Tabs 至少需要一个标签` |
| `Tabs` | 标签文本为空/仅空白 | `TabItem 标签不能为空（可访问名称来源）` |
| `Tabs` | 两个标签 key 相等 | `Tabs 标签 key 重复` |
| `Tabs` | `selected` 不在标签集合中 | `Tabs 选中 key 不在标签集合` |
| `Tabs` | 选中的标签没有面板 | `Tabs 选中标签缺少面板` |
| `Menu` | 菜单项标签为空/仅空白 | `MenuItem 缺少标签（可访问名称来源）` |
| `Menu` | 字符串 key 为空 | `Menu 菜单项 key 不能为空` |
| `Menu` | 只有分隔线或完全没有菜单项 | `Menu 缺少菜单项` |
| `Menu` | 两个菜单项 key 相等 | `Menu 菜单项 key 重复：第 i 项与第 j 项` |
| `Dialog` | 标题为空/仅空白 | `Dialog 标题不能为空（可访问名称来源）` |
| `Popover` | 没有 `.content(...)` | `Popover 缺少内容` |
| `ListRow` | 标题为空/仅空白 | `ListRow 标题不能为空（可访问名称来源）` |
| `Popup`（公开原语） | 没有 `.content(...)` | `Popup 缺少内容` |
| `Modal`（公开原语） | 标题为空/仅空白 | `Modal 标题不能为空（可访问名称来源）` |
| `Tooltip`（公开原语与组件） | 提示文本为空/仅空白 | `Tooltip 提示文本不能为空` |
| `ScrollArea` | 没有 `.child(...)` | `ScrollArea 缺少内容` |
| `VirtualList` | 没有 `.item(...)` | `VirtualList 缺少 item 构建器` |
| `VirtualList` | 没有 `.state(...)` | `VirtualList 缺少 VirtualListState` |
| `Grid` | 没有列轨道 | `Grid 缺少列轨道` |
| `Adaptive` | 缺少某尺寸类方案（按 Compact → Medium → Expanded 报告第一条） | `Adaptive 缺少 Compact 方案` / `Adaptive 缺少 Medium 方案` / `Adaptive 缺少 Expanded 方案` |
| `SplitPane` | 缺少窗格 | `SplitPane 缺少第一窗格` / `SplitPane 缺少第二窗格` |
| `VStack` | 使用基线对齐 | `VStack 不支持基线对齐（只有 HStack 支持）` |

有几处容易误会：

- `Tabs` 只挂载选中标签的面板，所以**至少选中标签**必须有 `.panel(...)`；未选中标签的面板在本次转换里被丢弃，但选中项没有面板就是作者错误。
- `Menu` 用 `MenuEntry` 表示菜单项与分隔线；只有分隔线也算“缺少菜单项”。`Menu` 的重复 key 消息给的是项序号（按菜单项而非分隔线计数）。
- `RadioGroup` 与 `Select` 的重复值消息里的序号是选项在列表里的 1 起序号；`Select` 的标签唯一性按去空白后比较，值唯一性按 `Eq`。
- `VirtualList` 的静态顺序是 item → state：两个都没给时先报 `VirtualList 缺少 item 构建器`。按 key 的重复检查不在这里（见第 7 节）：`key_at` 只对实现窗口调用，所以重复 key 只有在两个重复项同时进入实现窗口时才会被发现。
- `TextField` 与 `TextArea` 的状态必须匹配：`TextInputState::single_line()` 给 `TextField`，`TextInputState::multiline()` 给 `TextArea`。单行/多行在创建句柄时决定，不是渲染时再切换；把多行句柄传给 `TextField` 会得到上面的“收到多行状态”诊断。
- `Toast` 不是元素节点，不能进入 `Element::validate()`：`Toast::info(...)` 等构造器在投递前由页面调用 `Toast::validate()`，空消息返回 `Toast 消息不能为空`，空动作标签返回 `Toast 动作标签不能为空（可访问名称来源）`。

### 挂载期与布局期诊断

有些错误在 `validate()` 时还看不出来，因为它们依赖挂载后的句柄绑定、实际布局或实现窗口。它们同样以可读 `UiError` 报告，并让当前这次挂载/运行以错误结束：

| 诊断文本 | 触发时机 | 去哪里看 |
| --- | --- | --- |
| `TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件` | 初始视图在开窗前、每次重建在替换旧树前 | 第 5 节 |
| `VirtualList key 重复：index i 与 index j` | 下一轮布局发现两个重复 key 同时处于实现窗口 | 第 7 节 |
| `Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源` | 图像叶 lowering / 布局时 | 下文与第 9 节 |
| `SplitPane 溢出：min_first + min_second > 可用宽度` | 布局时两窗格最小尺寸之和超过可用内联尺寸 | 下文 |

`Image` 的盒子必须能在像素就绪之前确定：显式给 `.width(...)` / `.height(...)`，或使用声明了固有逻辑尺寸的来源（或缓存元数据提供的尺寸）。`ImageSource` 没有固有尺寸、两侧又都是 `Hug` 时就会报上面的错误，不等待解码结果来“撑开”布局；布局先于像素，占位和失败状态不改变盒子。给宽高或给来源补尺寸声明即可。

`SplitPane` 的最小尺寸来自 `.min_first(token)` / `.min_second(token)`；可用宽度小于两者之和时布局诊断直接返回错误，不产生负尺寸，也不偷偷压缩窗格。减少最小尺寸、给父容器更多宽度，或让外层滚动/断点布局容纳它。

## 5. 文本输入：一个缓冲区只归一个已挂载控件

你可能会有一个“标题”单行输入框，又想在另一处同屏显示同一个“正文”内容，于是把同一个 `TextInputState` 传进两个 `TextArea`/`TextField`。这时应用不会打开一个空白窗口：挂在初始视图检查阶段就会得到

```text
TextInputState 同时被 文本输入控件 #1 与 文本输入控件 #2 绑定；一个缓冲区只能有一个可编辑控件
```

（`#1`、`#2` 是运行时按挂载顺序分配的控件序号，不是元素路径；它们只用来在消息里区分两个控件。）

背后的机制是：`TextInputState` 是共享句柄，`Clone` 得到的是同一缓冲区，不是两个所有者；文本、选区、IME 组字与撤销历史都只在该缓冲区里。克隆共享同一模型，但一个已挂载的输入控件对缓冲区持有绑定；同一缓冲区被两个**同时挂载**的控件绑定时运行时报错并回滚这次绑定，不静默共享、不留下半挂载状态。

允许与不允许的边界：

- **允许**：同一个句柄在不同时挂载的分支里出现。`Adaptive` 只挂载选中的方案，`Tabs` 只挂载选中标签的面板；未选分支不绑定句柄，所以把同一个字段放进互斥方案不会触发诊断，切换方案后同一个句柄仍是同一个控件。
- **不允许**：同一棵树里两个同时挂载的控件绑定同一缓冲区，例如同一个视图里的两个 `TextField`、列表行里的编辑框与外层编辑框、或把只读展示也做成同状态的可编辑控件。
- 只读输入（`read_only(true)`）仍是一个已挂载的可编辑控件，它只是拒绝修改，不解决双绑定问题。

正确的拆法是让缓冲区各归各的控件，展示另用无状态文本：

```rust
#[derive(Clone)]
struct FormState {
    name: TextInputState,     // 显示名称独立缓冲区
    notes: TextInputState,    // 备注独立缓冲区
}

fn view(state: &FormState) -> Element<Msg> {
    VStack::<Msg>::new()
        .child(TextField::new("显示名称", state.name.clone()).on_change(Msg::NameChanged))
        .child(TextArea::new("备注", state.notes.clone()).on_change(Msg::NotesChanged))
        // 只读展示用 Text 派生自 state.name.text()，不要为它再建一个绑定同一句柄的 TextField。
        .child(Text::caption(format!("当前名称：{}", state.name.text())))
        .into()
}
```

如果两个可编辑控件确实需要同一份初始值，就把它们建成两个独立的 `TextInputState`，在 `update` 收到某个输入的消息后读 `state.source.text()` 再用 `set_text` 或 `replace_text_with_history` 写另一份；别让它们共享同一个句柄。要让程序替换成为用户可撤销的单次事务用 `replace_text_with_history`；`set_text` 用于初始化/清空，不进用户历史。注意 `on_change` 没有载荷，`update` 里读 `state.name.text()` 才是已提交文本的唯一来源。单行与多行句柄的类型也不同，不能把单行句柄“升级”为多行；模式切换需要另一份句柄并显式搬运文本。

完整规则见 [文本输入与编辑](../design/liyunian-gelv/text-input.md) §2.3 与 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) §3.3、§4.4；挂载实现与诊断在 `gelv/ui/src/text_input_runtime.rs`，真实窗口测试例子在 `gelv/ui/tests/text_wiring_window_binding.rs`。

## 6. 浮层与焦点：谁拥有 `open`，焦点回到哪里

浮层相关的问题几乎都能归结为两句话：`open` 是父层的，组件只发关闭请求；焦点是窗口级模型持有的，关闭时按打开者归还。机制细节见 [浮层、锚定与层级](../design/liyunian-gelv/overlays.md) §6–§7、§13 与 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md) §2–§6。

### 点了外面、按了 Esc 却关不掉

先对照关闭协议：打开时组件把 `on_open_change(true)` 作为消息发给父层；关闭请求由运行时凭 `DismissIntent` 调用节点回调——**设了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则才发 `on_open_change(false)`**。同一次关闭请求只发一个消息；原语不会自己改业务状态，也绝不把 `open` 改成 `false` 再通知你。所以父层必须真的把状态改掉：

```rust
let popover = Popover::new(trigger)
    .open(state.popover_open)
    .content(content)
    .focus_content(true)
    .on_open_change(Msg::PopoverOpen)
    .on_dismiss(Msg::PopoverDismiss);

fn update(state: &mut State, message: Msg) {
    match message {
        Msg::PopoverOpen(true) => state.popover_open = true,
        Msg::PopoverOpen(false) => state.popover_open = false,
        Msg::PopoverDismiss(_reason) => state.popover_open = false,
        // ...
    }
}
```

（上面同时处理了 `on_open_change(false)` 与 `on_dismiss`，实际使用二选一即可：设了 `.on_dismiss(...)` 就不会再收到 `on_open_change(false)`。）最常见的三个原因是：设了 `.on_dismiss(...)` 却只在 `PopoverOpen(false)` 分支里关状态；`on_dismiss` 只记日志忘记把 `open` 置 `false`；或者根本没给关闭请求配消息回调。

再看各组件自己的默认关闭策略：

- `Popover` 默认 `dismiss_on_outside_press(true)`、`focus_content(false)`。点在浮层外会关闭；但焦点仍在触发器上时，Esc 不会被焦点层消费，也就不会产生关闭意图——要让交互内容里的 Esc 关闭，用 `.focus_content(true)` 把初始焦点移入内容（或点击内容让焦点进去），并用 `on_open_change` / `on_dismiss` 处理请求。
- `Dialog` 与 `Modal` 默认 `dismiss_on_escape(true)`、`dismiss_on_outside_press(true)`；危险确认等场景把外部点击关闭设为 `false` 后，点遮罩不会关，这是按配置工作，不是漏事件。`show_close_button(false)` 时不显示标题栏关闭按钮；此时要留一个可操作的取消/关闭动作，否则用户只能用 Esc（若也禁用了 Esc，就必须提供内容内的关闭按钮）。
- `Menu` / `Select` 的打开状态也归父层；`Select` 没有 `on_dismiss`，关闭请求走 `.on_open_change(map)` 的 `false`。
- 属于“防误触”的两种情况是设计行为：打开浮层的那一次 pointer press 的 release 不会被当成外部点击立刻关闭；点击浮层内容、任一可输入浮层或 Toast 表面也不触发外部关闭。嵌套浮层打开时，点击两层的远处只会关闭最上层的那个子浮层（`OutsidePress`），父浮层保持打开，再点一次才关父层。
- 直接使用低层 `OverlayHost::open` 时，模态选项必须与层级、焦点陷阱一致，否则返回 `浮层「...」的模态选项与层级不一致：模态浮层必须使用 layer.modal 层` 或 `... 模态性必须与焦点陷阱一致：模态浮层启用 trap，非模态浮层不启用 trap`。组件已经替你组合好这些选项。

还有一个容易被忽略的“浮层自己关掉/状态重置”：浮层声明键取自元素树路径（根 `root`，子节点 `root/0/1`…）。同一个形状的重建保持键稳定，所以打开状态、焦点作用域、Toast 模型与 Tooltip 状态能跨重建保留；但如果打开期间你在它前面插入/移除了兄弟节点，或把它换到另一层容器里，键就变了，旧键会被当成“声明移除”关闭（默认 `AnchorLost`，Tooltip 直接隐藏），新键重新打开。修法是让浮层节点在打开期间待在树里的稳定位置；需要条件渲染时把条件放在浮层**内部**，而不是在它前面增减兄弟。

### 焦点去了哪里

焦点是窗口级状态，同一时刻至多一个控件持有；每个控件按元素身份路径或句柄身份识别。浮层里的焦点生命周期：

- 模态打开时 `trap=true`：初始焦点取内容里 lowering 顺序最靠前的启用可聚焦目标。`Dialog` 的内容顺序是标题行（可选关闭按钮）、描述、`body`、`actions`，所以 `body` 里若有可交互控件会先于 `actions` 获得初始焦点；没有可交互 `body` 时，把安全动作放在 `actions` 前面、破坏性动作放最后，初始焦点就会落在安全动作上。打开者 `opener` 取触发者子树里首个焦点目标，没有触发者时回退为打开瞬间的当前焦点。模态打开期间背景对键盘与辅助技术不可达。
- 关闭请求发出时通过 `FocusModel::close_scope` 归还焦点：打开者仍存在且可用时回到打开者；打开者已被移除或禁用时按回退规则去最近的合法祖先或窗口默认焦点，不静默掉到根。这就是为什么触发按钮不能和“打开浮层”的同一个状态变化一起被条件卸载掉；要等关闭流程完成后再移除它。
- 非模态 `Popup` 的 `focus_content(true)`（`Menu`、`Select` 使用）打开时把初始焦点移入内容，但不建立陷阱；`focus_content(false)` 只登记作用域、不移动焦点（Esc 需要焦点在作用域内才会产生 `DismissOverlay`，见上节）。非模态浮层里按 Tab 离开时会发出以 `Programmatic` 为原因的关闭请求并继续到下一个 Tab 停靠点。
- 关闭中的浮层不再接受指针/键盘激活；退场结束后从宿主移除。焦点在发出关闭请求时就已归还，但浮层在退场动画期间仍可能绘制到窗口移除，所以在真实窗口测试里立刻断言“它消失了”可能需要推进时钟（第 8 节）。
- 指针点击按钮可以让按钮获得焦点，但只有键盘/辅助技术等来源才显示焦点环；所以点击后看不到环而按 Tab 进来看到环是设计如此，不是焦点丢了。文本输入在指针聚焦时仍保持光标可见。
- 复合控件是一个焦点作用域：`RadioGroup`、`Tabs`、`Menu`、列表等 Tab 只进入组一次，组内用方向键移动（roving focus）。Tab 跳过整组不是丢焦点；对应的键盘约定在 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md) §2.2、§3。

焦点身份、作用域嵌套、归还与回退的纯模型在 `gelv/ui/src/focus.rs`；浮层接线在 `gelv/ui/src/overlays_wiring.rs`；真实窗口回归例子见 `gelv/ui/tests/overlays_wiring_content.rs` 与 `gelv/samples/tests/confirm.rs`。

## 7. 滚动与虚拟列表：焦点与条目为什么没出现在预期位置

滚动有两个独立机制：`ScrollState` 是父层持有的共享偏移句柄；聚焦控件变化时，运行时沿包含它的滚动链做“最小必要滚入”。文字输入的光标/选区滚入由文本输入接线单独处理（同一套最小滚入，但以光标/选区矩形为目标）。设计说明见 [滚动与虚拟化](../design/liyunian-gelv/scrolling.md) §2–§6。

### 焦点进去了，页面却没滚

常见原因按可能性排序：

1. **目标根本不是焦点目标**。只有可聚焦目标才会触发焦点滚入：`Pressable` 生成的控件（带 `on_press` 的 `Button` / `IconButton` / `ListRow` 等）、`TextInput`、可滚动的 `ScrollArea` 自身的滚动目标、`SplitPane` 分隔条等。纯静态的 `Text`、`Box` 或没有 `on_press` 的 `ListRow` 不注册焦点目标，自然也谈不上“焦点进入时滚入”。把需要键盘到达的行做成 `Pressable`（`ListRow::on_press(...)`），或由父层程序化地把 `ScrollState` 滚到目标。
2. **滚动发生在焦点变化的那一帧之后，或焦点没有变化**。通用滚入只在焦点目标变化时触发一次；如果你先设置了焦点，之后内容才变高/窗口变矮把目标挤出视口，不会因为“目标又看不见了”反复自动滚。布局变化或数据更新后需要滚入，请在 `update` 里对共享 `ScrollState` 调程序化滚动（`scroll_to`、`scroll_rect_into_view` 等），不要指望焦点模型再触发一次。
3. **滚动区域本身不可滚**。`ScrollArea` 默认轴是纵向（`ScrollAxis::Vertical`），横向或双向要显式 `.axis(ScrollAxis::Horizontal)` / `.axis(ScrollAxis::Both)`；默认宽高是 `Fill(1)`，放在没有确定可用空间的父轴里会报未约束填充而不是静默给尺寸，给视口一个 `Fixed` 或可确定的 `Fill` 约束；内容不超过视口时最大偏移为 0。`ScrollState` 被锁定（`set_scroll_locked(true)`）或关闭了滚动链（`set_chain_enabled(false)`）时，滚轮/键盘会让剩余量继续传给外层或不动。另外 `ScrollArea` 必须调用 `.child(...)`，否则 `validate()` 报 `ScrollArea 缺少内容`。
4. **嵌套滚动链按“最内层先消费”工作**。指针在哪个滚动区域上，滚轮就先给最内层能消费该轴偏移的容器，剩余量再交给外层；键盘滚动只让第一个真正能改变偏移的容器消费，不会一按就同时滚两层。到边界、轴不活动、被锁定或退出链的容器会被跳过。你看到外层没动，往往只是内层还能滚或指针不在外层上。

`ScrollRuntime::reveal_rect` 只在焦点目标变化时被调用；文本输入在文本、宽度、光标/选区或聚焦状态变化时把光标矩形滚入其所属滚动链。`ScrollState` 的偏移始终夹在 `[0, max]`；程序化滚动（`scroll_to` / `scroll_to_top` / `scroll_to_bottom` / `scroll_to_animated`）与用户输入共用同一份偏移。

### 虚拟列表：初始条目、定位与回收

`VirtualList<K, M>` 每帧只对实现窗口调用 `key_at` 与 `item` 构建闭包；实现窗口 = 可见项 ± overscan + 固定项（活动项、焦点/IME 持有项、打开浮层锚点）。未实现项只保留逻辑计数与估计高度。这决定了下面几类症状：

- **列表首帧没有停在选中项**：`selected_key` 只决定无活动项时的初始活动项与集合语义索引，**默认不滚入**；需要打开时就把选中项滚到可见，设置 `.reveal_initial_active(true)`（`Select` 的展开列表就是这样做的）。或者由父层用共享状态调用 `scroll_to_index`。
- **键盘移动了活动项，但焦点或激活动作不在预期行**：列表的方向键/Home/End/PageUp/PageDown 只移动列表内部的活动项并滚入，不移动“每个绘制行的焦点”；Enter/Space 走该行自己的 `Pressable`（行的 `on_press`）。行若没有 `on_press`（纯静态项），就不会有行根焦点目标，Enter/Space 也激活不了。需要 roving 焦点落点和激活，请给行一个 `on_press`。`auto_scope(false)` 时不自动包 `FocusScope(Role::List)`，调用方得自带作用域（如 `Select` 的 ListBox）。
- **父层 `scroll_to_index` 之后位置不对/没到最终位置**：它的对齐方式是 `ScrollAlign::Start` / `Center` / `End` / `Nearest`。目标项尚未实测高度（默认 `Estimated(tokens::SPACE_10)`，96dp）时请求先按估计落点并进入 `PendingCorrection`，运行时测量该实现项并回填高度后修正一次为 `Completed`，不反复抖动；索引 ≥ 逻辑项数时状态是 `CancelledOutOfRange`；目标 key 不在数据中时是 `CancelledMissingKey`；被新请求或用户滚动替代时是 `Cancelled`。用 `state.scroll_request_status()` 查最近一次请求的状态，`cancel_scroll_request()` 取消尚未完成的修正。挂载中的 `VirtualList` 只配置惰性 key 来源、不物化全量 key，父层驱动定位用 `scroll_to_index(index, align)`；挂载路径不按 key 查索引。
- **“我明明固定了行高，位置还在跳/高度不对”**：`item_height(VirtualItemHeight::Fixed(token))` 表示高度就是该 token 值，布局不再回填真实高度；如果实际内容比固定值高或用了自适应换行，测量结果会被忽略，行内容可能裁切或重叠。`Estimated(token)` 只是初值，布局后按实测高度回填并修正总高；宽度、字体、样式或缩放在运行时改变时，已测高度失效并重新测量（直接持有 `VirtualListState` 的调用方应调用 `invalidate_measured_heights()` 后再让布局回填）。`height(SizeRule::hug())` 取内容总高度并夹到可用高度；默认 `Fill(1)`。
- **滚动或回收后选中/活动状态没了**：选择、活动、展开与锚点按稳定 key 记录，不按临时数组下标；回收项再滚回来时重用稳定 id。若你让 `key_at` 返回随位置变化的值（比如直接用 index 当 key），重排/插入后同一逻辑项就换了身份，状态就“丢”了。稳定 key 必须唯一且稳定，列表内一旦两个实现项返回相同 key，下一轮布局以 `VirtualList key 重复：index i 与 index j` 报错并结束宿主；由于只检查实现窗口，两个重复项相距很远时可能滚到它们附近才被发现，所以不要依赖报错来校验数据，数据源本身应保证唯一。
- **重排、插入、删除时阅读位置跳动**：默认启用滚动锚定，以第一个可见项的稳定 key（和它顶部相对视口的偏移）为锚点；上方内容变化或高度回填时调整偏移保持锚点位置，用户贴底时新内容追加继续贴底。拖动滚动条或外部程序化动画进行时暂不套用锚定；也可以显式调用 `set_anchoring_enabled(false)`，让内容/高度变化只夹取偏移、不按锚点补偿也不贴底，只在确有需要时用。
- **列表状态不保留**：`VirtualListState` 与 `ScrollState` 都是共享句柄，要放在父层状态里、每次渲染克隆同一个句柄；每次 `view` 新建 `VirtualListState::new()` 会让偏移、活动项、实测高度与锚点全部重置。

```rust
// 父层状态里持有句柄；视图里克隆同一个句柄给 VirtualList。
let list_state = VirtualListState::<u64>::new();
let rows = Arc::clone(&state.rows); // item 闭包需要 'static，捕获 Arc 而不是借用
let list: Element<Msg> = VirtualList::new(rows.len(), {
    let rows = Arc::clone(&rows);
    move |index| rows[index].id
})
.item({
    let rows = Arc::clone(&rows);
    move |index| ListRow::new(rows[index].title.clone())
        .on_press(Msg::Open(index))
        .into()
})
.state(list_state.clone())
.selected_key(state.selected)
.reveal_initial_active(true)
.into();

// 父层可以把列表定位到某个逻辑索引（例如搜索结果跳转）。
state.list_state.scroll_to_index(target_index, ScrollAlign::Center);
```

（`list_state` 实际应作为父层状态字段持有，上面用局部变量只展示构造关系；`rows` 的 `Arc` 是为了让闭包拥有数据。）组件壳在 `gelv/ui/src/virtual_list.rs`，纯模型与定位状态机在 `gelv/ui/src/scroll.rs`，运行时接线在 `gelv/ui/src/scroll_wiring.rs` 与 `runtime_scroll.rs`；滚动与虚拟列表的回归测试在 `gelv/ui/tests/scroll_list.rs`、`scroll_wiring.rs` 与 `gelv/samples/tests/mail.rs`。

## 8. 真实窗口测试：窗口、时间、基线

真实窗口测试走的是与生产相同的 GPUI 窗口、布局、绘制与输入路径：测试构建启用 `gelv/ui` 的 `test-support` 特性后，通过 `ViewSession` 打开一个 1280×800 逻辑视口的窗口、读取回图像/几何/语义快照。它需要可用的交互桌面与 D3D11 输出，没有无头渲染器；测试用打包字体、显式注入的 `Theme` / `UiScale` / `ReducedMotion` / `ManualClock`，不读系统字体或当前主题。测试环境约定见 [工程基座](../design/liyunian-gelv/engineering-foundation.md) §3–§4 与 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) §5.3。

### 等待下一帧超时 / 等待空闲超时

`等待下一帧超时（约 8 秒）` 通常不是测试跑得慢，而是窗口不再出帧。GPUI 的 Windows 后端只对 presentable 窗口（可见、未最小化、未被 cloaked）派发帧。`test-support` 的静默窗口之所以能出帧，是因为它**仍然正常创建并显示**，只是在创建后、首帧绘制前用原生窗口调用移到屏幕外（`-32000,-32000`），做成不抢焦点、不占任务栏的工具窗口；它不是 `show: false` 的隐藏窗口，也不是最小化窗口。所以不要为了“让测试安静”去把窗口隐藏或最小化——那会让 `wait_next_frame` 到 8 秒超时；默认行为已经是离屏静默，需要亲眼看时用：

```powershell
$env:GELV_VISIBLE_WINDOWS = "1"
cargo test -p gelv-ui --test runtime_window --locked
```

`GELV_VISIBLE_WINDOWS` 接受 `1/true/yes/on`，恢复可见的正常窗口（居中、可激活、普通窗口类型）；不设置时静默。测试不依赖操作系统的前台焦点：输入脚本直接走 GPUI 的真实输入分发路径，运行时焦点由 `FocusModel` 按脚本驱动；静默窗口的 `focus: false` 只是不让它抢桌面焦点，不是不让运行时处理焦点。

`等待视图宿主空闲超时（约 8 秒）` 来自另一种情形：`run_script` 在除截图与关窗外的每一步之后等待消息队列清空且帧计数连续 30 次轮询不变（约 30ms 稳定窗口）。如果你在 `update` 里不断给自己发消息、或者页面里有永不结束的活动（例如 `ReducedMotion::Full` 下的不定进度循环、持续重绘），帧永远不会稳定，就会超时。确定性测试通常传 `ReducedMotion::Reduced`（状态立即到达、不产生过渡帧）；需要验证完整动效时改用注入时钟逐步推进，并确保每步之后没有未停止的循环活动。等待空闲的帧判定不主动刷新窗口，因此“空闲 0 帧”的断言是可信的；用 `thread::sleep` 不会推进任何格律时间，只会让测试变慢。

### 时间：推进注入的时钟，而不是 sleep

`ViewSession::new` 接收 `Arc<ManualClock>`；过渡、Toast 超时、Tooltip 延迟、浮层退场与滚动条淡出都只看注入时钟。要让 4 秒后自动消失的 Toast 真的消失，或在退场结束（浮层退出使用 `motion.duration.fast` 的时长）后断言浮层已移除，调用 `advance_clock`：

```rust
use std::sync::Arc;
use std::time::Duration;

use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{InputScript, ViewSession};
use gelv_ui::{ManualClock, UiScale};

let clock = Arc::new(ManualClock::new());
let mut session = ViewSession::new(
    theme,
    UiScale::ONE,
    ReducedMotion::Reduced,
    Arc::clone(&clock),
    state,
    view,
    update,
)?;
session.run_script(&InputScript::new().key("tab").key("enter"))?;
session.advance_clock(Duration::from_millis(4000))?;   // Toast 默认 4s 超时
let capture = session.capture()?;
```

`ReducedMotion::Reduced` 把过渡时长按零处理并立即到达目标，但不改变状态语义、焦点、命中区与计时规则：Toast 的 4 秒超时仍需要推进时钟，只是退场时长为 0 时同一时刻就移除。`ReducedMotion::Full` 下浮层关闭会先进入 `Closing` 并保留内容绘制，等退场时长走完才移除；焦点在发出关闭请求时已归还。若你断言的是“关闭后内容立刻消失”，要么使用 `Reduced`，要么推进足够时钟。计时器（Toast 超时、Tooltip 延迟）与过渡在挂载、帧调度中的位置见 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) §5.2 与 [动效](../design/liyunian-gelv/motion.md) §4。

### 输入脚本的坐标与中文

`InputScript` 的 `key`（`Keystroke::parse` 语法，如 `tab`、`ctrl-end`、`enter`）、`click`、`scroll`、`move_to`、`hover`、`pointer_down`、`pointer_up` 步骤走真实输入路径；坐标是 dp。脚本也提供 `ime_set_composition` / `ime_commit` / `ime_cancel`，但运行时的 IME 步骤派发目前是显式 no-op（尚无文本输入消费者）。覆盖中文提交要用多字符 `key("你好")`：它经 GPUI 文本输入回退进入 `ImeEvent::Commit` 的提交路径，在文本输入样例测试里用来覆盖中文提交。

点击坐标最容易踩的坑是尺度：语义快照的 `PixelBounds` 是物理像素，而脚本坐标是 dp。在 100% 有效缩放下两者数值相同；在 125% / 150% / 200% 或非 1.0 应用缩放下，不要直接把语义 bounds 喂给 `click`，要么用 `ViewGeometry::node(path)` 的 dp 盒（`border_box`）中心，要么把物理像素除以有效 `UiScale`（有效缩放可从 `ViewGeometry::ui_scale()` 读取）。`ViewGeometry` 同时给出 `system_scale()`、`viewport_logical()` 与 `image_size()`，用于核对每层坐标。

### 截图、几何与语义基线

界面基线的比较在仓库里有两条路径：

- **`gelv/ui` 的截图与几何回归**：`gelv/ui/tests/screenshots.rs` 用四 profile × 四 `UiScale`（100/125/150/200%）各捕获 16 张图与 16 份几何 JSON，与 `gelv/ui/tests/baselines/` 比较；截图逐像素比较，几何按 JSON 值比较。失败产物写到 `target/gelv-ui-failures/<case>/`（`actual.png`、`diff.png`、`geometry.json`、`report.txt`）；更新用 `GELV_UPDATE_BASELINES`（PowerShell 里 `$env:GELV_UPDATE_BASELINES = "1"`；只要存在该环境变量即更新）。
- **陈列室矩阵与分节基线**：`gelv/gallery/tests/support/gallery_harness.rs` 比较 `gelv/gallery/tests/baselines/{screenshots,geometry,semantics}/` 与 `manifest.json`；失败产物在 `target/gelv-gallery-failures/<case>/`；更新用 `GELV_UPDATE_GALLERY_BASELINES`（如 `$env:GELV_UPDATE_GALLERY_BASELINES = "1"` 后重跑 `cargo test -p gelv-gallery --test sections_light_100 --locked` 或对应矩阵测试）。

截图不匹配先看差异图与配置，再决定是修实现还是更新基线：截图来自真实窗口的 D3D11 输出，依赖机器、GPU 与驱动、显示缩放、ClearType、打包字体、主题 token、逻辑视口、`UiScale` 与窗口尺寸。换机器、显卡驱动或显示缩放后像素不同是预期，不要用临时放宽容差掩盖；在固定配置的 Windows 运行环境复现，或逐项审阅差异后重建基线。几何与语义快照分别覆盖“截图看不出 1px 漂移”和“标签、状态、关系变化”，不能只更新截图。

**CRLF 与基线 JSON**：仓库在 Windows 上启用 `core.autocrlf=true`，全新检出或新工作树里的基线 JSON 可能是 CRLF，而测试生成的 JSON 是 LF。陈列室 harness 在读取和写回前把 CRLF 归一为 LF 再比较；归一化后内容一致时不会写回，保留工作文件原有换行，避免 `git status` 误报 modified；只有内容真的变了才写成归一化文本。`gelv/ui` 的几何基线是按解析后的 JSON 比较，同样不受换行影响。若你看到“几何快照与基线不一致（基线 X 字节，实际 Y 字节）”或“语义快照与基线不一致”，先确认内容差异而不是手工改换行；确认是预期变化后按上面的更新入口重建并审阅 diff。截图基线是 PNG 字节比较，不要用文本工具碰它。

**真实窗口测试卡住或把桌面弄乱**：画图断言 panic 后进程可能不退出；带指针按下/拖动的测试如果挂起，还可能长时间占着输入/窗口状态。跑真实窗口测试时用第 11 节的包装脚本加 `-TimeoutSec` 让到点杀整棵进程树，之后用 `gelv-dev.ps1 -List` 查残留、用 `-CleanStale` 清理超过阈值或父进程已退出的孤儿，不要在其他 lane 正在构建时 `-Clean`。若测试挂起后整个桌面的鼠标点击只在个别窗口生效而键盘正常，先清理残留测试进程；Windows 外壳的输入状态也可用 Win+L 锁屏再解锁重置（这类事故的排查记录收在 [过程记录](../notes/README.md) 里）。正常结束的会话会释放测试期间取得的鼠标捕获；不要绕过会话的收尾步骤。

## 9. 缩放与 DPI：dp、物理像素与逻辑视口

格律的布局、字号、间距、边框与圆角都用逻辑单位 **dp** 计量，布局全程用 f64 不逐步取整，取整只发生在绘制边界。只有一套有效缩放：`UiScale = 系统 DPI × 应用缩放`。于是：

```text
物理像素 = dp × UiScale.effective
窗口逻辑像素 = dp × 应用缩放 = 物理像素 ÷ 系统 DPI
dp 视口 = 窗口逻辑视口 × 系统 DPI ÷ UiScale.effective
```

完整定义与取整职责见 [主题与度量](../design/liyunian-gelv/theme-metrics.md) §4；实现与公开入口在 `gelv/ui/src/metrics.rs`。`UiScale` 的构造与换算：

```rust
use gelv_ui::UiScale;

// 系统 125% × 应用 150% = 187.5%
let scale = UiScale::from_app_scale(1.25, 1.5)?;
// 窗口移到 150% 的显示器：保留原应用缩放，重算有效缩放。
let moved = scale.recompute(1.25, 1.5, None)?;
```

`UiScale::new` 拒绝非有限或非正数（`UiScale 必须是有限正数，收到 ...`）；`from_app_scale` / `recompute` 对系统缩放、应用缩放与变化前值做同样校验（错误消息分别指出 `系统 DPI 缩放`、`应用缩放` 或 `变化前的系统 DPI 缩放`）。`ViewHost::with_app_scale` 的非法值在 `run()` 时报错而不是 panic；系统 DPI 来自窗口，在创建宿主时与 `with_app_scale` 给出的应用缩放合成有效缩放；`recompute(previous_system_dpi, new_system_dpi, None)` 只做纯数值重算，跨显示器 DPI 变化后的重算与整窗重建布局约束（不做局部缩放）尚未接到窗口事件（见[待办](../todo.md)的已知缺口）；应用缩放变化在创建宿主时给出。

测试里最容易困惑的是三个尺寸不是同一个坐标：

- `ViewSession` 固定 1280×800 **窗口逻辑**视口；`ViewGeometry::viewport_logical()` 是窗口逻辑尺寸，`image_size()` 是捕获图像的物理像素尺寸，`ui_scale()` 是有效缩放，`system_scale()` 是窗口 DPI 缩放。
- `ViewGeometry::node(path).border_box` 等几何是 dp；语义快照的 `PixelBounds` 是物理像素；`InputScript` 坐标是 dp。125% 下把物理 bounds 当 dp 点击会落到错误位置，150% 下断言“控件高度没变”要用 dp 盒，而断言语义 bounds 要用 `dp × 有效缩放`。
- 150% 例子：`ViewSession::new(theme, UiScale::new(1.5)?, ...)` 在 100% 系统缩放下，dp 视口变成 1280/1.5 × 800/1.5；`TextArea` 的 6 行内容仍按 dp 行高计算（外观大小不变），而物理像素与语义 bounds 按 1.5 倍放大，捕获图像尺寸是物理像素。真实窗口样例测试 `gelv/samples/tests/editor_zoom.rs` 就同时断言了 dp 盒不变与物理 bounds/图像放大。

其他常见症状：

- **细线在 125% 下粗细“不对”**：边框物理线宽至少 1 物理像素；`border.hairline` 恒为 1 物理像素，不随缩放变成固定 dp；圆角先取整物理像素再夹到 `min(宽, 高) / 2`。这些是绘制边界规则，不是布局错误。
- **不同缩放下截图不一致**：物理像素取整、字体子像素定位与系统 DPI 都会产生差异；截图矩阵本身就是按四档 `UiScale` 分场的，比较要在对应档位和固定显示配置下进行，不要拿 100% 基线比 125% 输出。
- **测试里 `system_scale()` 不是 1.0**：那是运行测试的显示器 DPI（或测试窗口所在环境）的真实值；仓库基线要求在固定配置的 Windows 运行环境生成与比较。显式传入的 `UiScale` 才是这个用例的有效缩放。
- 不存在“只放大字体”的入口：无障碍文本放大通过统一缩放与可重排布局实现，字号不单独乘系数；不要在组件里私自把字号乘一个缩放因子。

## 10. `test-support` 与测试会话

`gelv_ui::testing` 模块、`ViewSession`、`InputScript`、`ViewCapture`、`ViewGeometry` 与图像渲染测试入口都只在 `gelv/ui` 的 `test-support` 特性下编译；生产默认特性不包含它。`test-support` 还打开 GPUI 的测试支持，让真实窗口可以走 `render_to_image` 等确定性路径与静默窗口。

如果你在写测试时看到 `unresolved import gelv_ui::testing` 或 `could not find testing in gelv_ui`，说明当前目标没有启用 `test-support`。仓库里各个 crate 通过开发依赖打开它：

```toml
[dev-dependencies]
gelv-ui = { path = "../ui", features = ["test-support"] }
```

`gelv-ui` 自己用 `gelv-ui = { path = ".", features = ["test-support"] }` 打开，`gelv-components`、`gelv-gallery`、`gelv-samples` 都有各自的开发依赖条目。给新 crate 添加使用 `ViewSession` 的集成测试时，同样把它放进 `[dev-dependencies]` 并带 `features = ["test-support"]`；示例或二进制目标需要使用测试会话时，才在该目标的依赖里显式启用，不要把 `test-support` 加进生产默认特性。`Host` / `ViewHost` 的产品路径不依赖 `testing` 模块。

`ViewSession::new` 对泛型的约束比 `ViewHost::new` 更严：`S: Clone + Send + 'static`、`M: Clone + Send + 'static`，`view` 与 `update` 闭包也要 `Send + 'static`（测试线程会在会话外读状态快照）。捕获 `Rc<RefCell<_>>` 或借用数据的闭包会在这里报 trait bound；把共享数据换成 `Arc`、可克隆的值，把可变状态放进 `&mut S` 或句柄。`ViewSession` 的方法：

- `sender()` 拿 `MessageSender<M>`（从 UI 线程外投递用）；
- `state()` 读最近一次命令后的状态克隆；
- `run_script(&InputScript)` 按步骤走真实输入路径；
- `advance_clock(Duration)` 推进注入的 `ManualClock`；
- `capture()` 取 `ViewCapture { image, geometry, semantics }`；`geometry` 的 `node(path)` 按元素身份路径查 dp 几何，`semantics` 是按无障碍语义构建的确定性快照；
- `dispatch_action(&ActionRequest)` 模拟平台语义动作（例如 `SetValue` / `Invoke`），与 UIA 路径共用语义动作入口。

真实窗口测试的建议结构与取舍：

- 一个测试二进制只启动一次 GPUI 应用；仓库里的真实窗口测试通常把一组相关场景放进同一个会开窗的 `#[test]` 顺序执行（如 `gelv/samples/tests/{mail,editor,confirm}.rs`、`gelv/ui/tests/view_session.rs`；`gelv/samples/tests/form.rs` 还包含不打开窗口的纯状态测试）。需要独立场景时拆成各自的测试文件，不要在一个二进制里放多个各自会开窗的 `#[test]`。
- 确定性测试显式注入 `ReducedMotion` 与 `ManualClock`；不依赖真实网络、系统时间、用户配置。
- 断言 UI 结果时按语义名称/角色或身份路径找节点；身份路径来自元素树与句柄身份，虚拟列表项带 `/@<id>` 稳定段。语义 id 只用于无障碍关系，不决定焦点身份。
- 失败时保存图像差异、几何、语义与事件日志；`ViewCapture::write_failure_artifacts` 写 `actual.png` / `diff.png` / `geometry.json` / `semantics.json` / `report.txt`。

接口与帧调度细节见 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) §5.3 与 [工程基座](../design/liyunian-gelv/engineering-foundation.md) §3–§4；实现入口在 `gelv/ui/src/testing.rs`，窗口/帧等待与静默定位在 `gelv/ui/src/adapter/test_support.rs` 与 `adapter/app.rs`。

## 11. 构建锁、合并锁与日志

仓库在同一工作区外开多个工作树并行开发时，构建与合并都可能互相踩到：同一个 `target/` 的 Cargo 文件锁、同一个 `integrate` 的并发合并、以及无人收尾的残留 cargo/测试进程。`scripts/dev` 的治理脚本只做“锁、进程观察与日志”，实际执行的仍是标准 Cargo 命令；完整说明见 [scripts/dev 说明](../../scripts/dev/README.md) 与 [工程基座](../design/liyunian-gelv/engineering-foundation.md) §8。

### 构建锁 `.git/gelv-build.lock`

`gelv-dev.ps1 -Run "<命令>"` 与 `gelv-cargo.ps1 <cargo 参数>` 默认在执行前原子创建构建锁目录并写入 `owner.txt`（lane、task、pid、locker_pid、time、purpose、token），命令结束（含异常/超时）在 `finally` 里校验 token 后释放。等待中的运行会打印 `waiting for lock ... held by lane=...`；默认等待 900 秒，可用 `-LockTimeoutSec` / `-GelvLockTimeoutSec` 调整，等不到返回退出码 75 且不执行命令。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 `
  -GelvLane guide-docs -GelvTask docs -GelvLabel theme `
  test -p gelv-theme --locked
```

- **急着要做轻命令**（`git status`、`cargo metadata` 之类不编译的）：加 `-NoBuildLock` / `-GelvNoBuildLock` 跳过构建锁；不要给会编译的命令加。
- **默认并发 4**（`CARGO_BUILD_JOBS`，取 `-Jobs` / `GELV_JOBS` / 已有环境值 / 4），子进程默认 `BelowNormal` 优先级（`-NormalPriority` 关闭）；默认每个 worktree 用自己的 `target/`。`-SharedTarget` 或 `GELV_SHARED_TARGET=1` 把 `CARGO_TARGET_DIR` 指向 `.git/gelv-shared-target`，省磁盘与重复编译，但会让分支之间指纹频繁失效，Cargo 自己的 target 锁也会在构建锁之外再阻塞一轮，按需启用。
- **超时**：`-TimeoutSec N` 对子进程超时时用 `taskkill /T /F` 杀整棵进程树并返回 124；包装器默认不设超时。真实窗口测试卡住时这是最直接的兜底。
- **锁等待超时/陈旧**：`-LockStatus` 同时打印合并锁与构建锁的状态；锁的持有者 PID 已消失或锁龄超过阈值（默认 10 分钟，`-StaleMinutes`）可判陈旧，`-CleanStaleLock` 清理（目录原子改名为 `.stale-<随机>` 再删，尽力而为）。不要删除存活持有者的锁；如果对方 lane 正在长构建，等它完成或和持有者协调。
- **退出码**：子进程原样退出码；参数错误 64；锁等待超时 75；运行超时 124。脚本也会把真实退出码写进日志尾部和 `<run_dir>/exit_code.txt`，所以 `-Failures` 与日志尾部不会把失败显示成 0。

### 合并锁 `.git/integrate.lock`

合并锁只包住向 `integrate` 合并的短临界区：确认主工作树干净且在 `integrate`、复核 HEAD、`git merge --no-ff task/<name>`。持锁期间不跑构建/测试，也不在持锁时解冲突。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -LockStatus
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 `
  -Lock -Lane guide-docs -Task docs -Purpose "merge docs" -LockTimeoutSec 60
# 成功后：
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Unlock -Lane guide-docs
```

- 拿不到锁默认等 60 秒后以退出码 75 返回，并打印持有者 lane/task/pid；等待期间不要做别的大动作。
- `-Unlock` 在非同一 lane、非同调用方进程且持有者仍存活时拒绝并返回 4（确认后用 `-Force`）；`-CleanStaleLock` 只清 `stale=True` 的锁（owner 进程退出或锁龄超过 `-StaleMinutes`，默认 10 分钟）；还活着的持有者只报告 `not stale, kept`。
- 合并冲突时在持锁的临界区里 `git -C D:/Project/Liyunian merge --abort`，**立即**释放锁，再回自己的 worktree 解冲突并重试；不要持锁 rebase、解决冲突、构建或测试。
- 脚本方式持锁推荐 dot-source `scripts/dev/gelv-common.ps1` 后用 `Enter-GelvMergeLock` / `Exit-GelvMergeLock` 放在同一个 `try/finally` 里（记录当前脚本进程为持有者；崩溃即陈旧）；跨两条命令行用 `-Lock` 时记录的是调用方父进程的父进程，从极短临时 shell 启动可能立刻陈旧，这种情况改用函数方式或 `-OwnerPid` 指定存活进程。

### 日志、进程治理与闸门脚本

日志根默认 `D:/Project/Liyunian-logs`（可用 `GELV_LOG_DIR` 覆盖，所有 lane 共享，不要手工删除其他 lane 的运行记录）。每次运行生成 `runs/<run_id>/`：`log.txt` 带头（时间/lane/task/cwd/command/jobs/shared_target/priority/build_lock/timeout）、完整输出、尾（exit_code/timed_out/duration/log 路径）与失败尾部；另有分离的 `stdout.out`、`stderr.err`、`meta.json`、`command.ps1` 与 `exit_code.txt`。`index.jsonl` 与 `latest.txt` 汇总运行。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -List -Limit 20
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Failures -Limit 5
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Grep "FAILED" -Lane guide-docs
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -RunId <run_id> -Tail 100
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Clean -MaxFiles 200 -MaxTotalMB 512
```

`-Lane` / `-Task` 是精确过滤，作用于 `-List`、`-Failures`、`-Tail` 与 `-Grep`；`-Grep` 是正则搜索，输出 `run_id:行号: 文本`；`-Tail N` 默认取最近一次运行的最后 80 行。日志不会自动轮转，需要时用 `-Clean` 按保留数量与总大小从最旧运行开始删除。

进程治理：`gelv-dev.ps1 -List` 只列出仓库相关的 `cargo` / `rustc` / `rustdoc` / `clippy-driver`、仓库 `target/` 或共享 target 下的可执行文件、以及包装器登记过的运行，排除当前进程与祖先链，不匹配其他项目；`-CleanStale -ProcessStaleMinutes 30` 只停止超过阈值或父进程已退出的孤儿；`-Clean` 停止全部匹配进程，只在确认没有其他 lane 构建时使用。包装器启动的子进程登记在 `.git/gelv-processes/<pid>.json`，退出即删除。

需要一次跑完四项标准检查（fmt / clippy workspace / test workspace（`--no-fail-fast`）/ deny）时，用 `scripts/dev/gelv-gate.ps1 -Snapshot <commit>`；它同样经包装器取构建锁、复制完整日志到 `-OutDir` 并写 `summary.md`（快照、结果表、失败提取、耗时），退出码 0 全过、1 有失败/超时、75 锁等待超时、64 参数错误；`-DryRun` 只解析并打印四项命令。运行方式与输出字段见 [scripts/dev 说明](../../scripts/dev/README.md) §9。

## 12. `scripts/dev` 命令速查

从 worktree 根运行（脚本也可用绝对路径调用；`-Run` 在当前工作目录执行命令）：

| 目的 | 命令 |
| --- | --- |
| 受治理地跑一条 cargo 命令 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane <lane> -GelvTask <task> -GelvLabel <label> <cargo args...>` |
| 任意 PowerShell 命令并取构建锁/记日志 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Run "<命令>" -Lane <lane> -Task <task> -Label <label> -TimeoutSec 600` |
| 跑完整四项检查 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot <commit> -TimeoutSec 2400` |
| 只预览闸门四项命令 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -DryRun -Snapshot <commit>` |
| 看锁状态 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -LockStatus` |
| 清理陈旧锁 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -CleanStaleLock -StaleMinutes 10` |
| 列出仓库进程 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -List` |
| 清理残留进程 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -CleanStale -ProcessStaleMinutes 30` |
| 看最近一次运行 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Latest` 或默认末尾 80 行 |
| 看失败运行 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Failures -Limit 5` |
| 搜索日志 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Grep "FAILED" -Lane <lane>` |
| 合并锁取/放 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Lock -Lane <lane> -Task <task> -Purpose "<why>"`；释放用同一脚本的 `-Unlock -Lane <lane>` |
| 文档交叉守卫 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1`（可用 `-RepoRoot <worktree>`） |

命令的完整参数、锁协议与退出码以 [scripts/dev 说明](../../scripts/dev/README.md) 为准；构建、验证与基准更新的流程约定见 [工程基座](../design/liyunian-gelv/engineering-foundation.md) §8。

到这里，错误基本可以沿着“编译期 → 主题 prepare → validate/挂载 → 运行时状态 → 测试环境/治理”的顺序定位。想回到原理，读各节链接的设计文档；想沿真实调用形状查接口，读对应的 `gelv/ui/src`、`gelv/components/src`、`gelv/theme/src` 与测试文件。
