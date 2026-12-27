# 颜色、表面与状态层

相关文档：[theme-metrics.md](theme-metrics.md) · [tokens.md](tokens.md) · [elevation.md](elevation.md) · [focus-keyboard.md](focus-keyboard.md) · [accessibility.md](accessibility.md)

## 1. 它是什么

颜色子系统定义格律中颜色值如何表示、语义角色如何组织、表面如何分层、交互状态如何着色。它属于视觉基座：主题 token 提供值，组件选择语义角色，绘制层负责合成。页面与组件拿到的是类型化的 token 句柄和语义化的组件参数，而不是颜色数值；颜色运算只在基座内部发生。

颜色子系统不承担主题轴与度量刻度（见 [theme-metrics.md](theme-metrics.md)），不承担阴影与抬升的完整配方（见 [elevation.md](elevation.md)；颜色只为它提供 `color.shadow.*` 等颜色角色），也不承担焦点环的焦点管理与形状（见 [focus-keyboard.md](focus-keyboard.md)）。业务图表、头像提取色等数据驱动的色板同样不在基座的颜色角色清单里，属于组件层的其它语义。

## 2. 颜色值与合成

### 2.1 颜色模型

基座的颜色模型是带 alpha 的 sRGB。分量以 sRGB 编码值（不是线性光分量）保存，归一化到 `0.0..=1.0`；不引入广色域、HDR、线性显示或渐变空间变体。`gelv_token::Color` 是主题数据里的颜色值类型（`r()`、`g()`、`b()`、`a()` 访问器）；`gelv_theme::Srgb` 是公开的对比度与导出用颜色值（`from_components`、`from_color`、`from_hex`、`composite_over`、`relative_luminance`、`contrast_ratio`、`to_hex`）；`gelv/ui` 内部另有一个 crate 私有的同形 `Srgb`（`red()`、`green()`、`blue()`、`alpha()` 访问器）供绘制与状态层合成。

颜色值的规范写法是十六进制 `#RRGGBB` 或 `#RRGGBBAA`，十六进制数字不区分大小写，省略 alpha 时为 1。CSS 主题里直接写该字面量（例如 `--color-bg-canvas: #FFFFFF;`），JSON/TOML 兼容源里写等价字符串（`"#FFFFFF"`）。`Color::from_hex` 只接受这两种长度并以 `#` 开头：`#RGB` 简写、非法十六进制数字与非字符串原始值都被拒绝，错误文本形如「invalid color `#12`: expected #RRGGBB or #RRGGBBAA」或「expected a hex color string (#RRGGBB or #RRGGBBAA), got ...」，转换结果不做夹取。进入绘制边界时，私有 `Srgb::from_components` 再次校验四个分量落在 `0.0..=1.0` 内的有限数里，越界或非有限值返回带分量名的 `UiError`（「sRGB 分量 {name} 必须是 0.0..=1.0 内的有限数，收到 {value}」），同样不夹取；`Srgb::from_token` 是已解析 token 颜色到绘制值的转换入口，`to_rgba8` 按 `round(分量 × 255)` 量化供像素探针使用。`gelv_theme::Srgb::from_components` 对越界与非有限值返回 `TokenValueError`（「color component {name} must be a finite number within 0..=1, got {value}」），语义相同。

### 2.2 source-over 与合成空间

所有合成统一按 sRGB 编码值上的 source-over 计算。不透明底色上，公式是 `out = src * a + dst * (1 - a)`；底色也带 alpha 时按 Porter–Duff source-over 的一般形式求未预乘结果：`a_out = a_src + a_dst * (1 - a_src)`，`rgb_out = (rgb_src * a_src + rgb_dst * a_dst * (1 - a_src)) / a_out`；前景与底色都全透明时结果是全透明黑 `(0, 0, 0, 0)`，不留下 NaN。私有 `Srgb::over(backdrop)` 与 `gelv_theme::Srgb::composite_over` 实现同一公式；`Srgb::over_layers(backdrop, layers)` 按从下到上的顺序折叠叠加，后面的层盖在前面的层上，层序参与结果（交换顺序得到不同的颜色）。

渲染器产生一致的合成结果。GPUI 0.3.0 的 D3D11 路径渲染目标是 `B8G8R8A8_UNORM`（非 `_SRGB` 格式），混合状态为 `SRC_ALPHA` / `INV_SRC_ALPHA` / `ADD`，着色器输出 sRGB 编码值，因此 GPU 混合本身就是 sRGB 编码值上的 source-over。适配层把 `Srgb` 转成 GPUI 颜色类型时不预乘、不线性化、不做别的变换。底座若默认在线性空间混合，适配层负责转换或提供等效路径，并在跨底座截图回归验证之后才修改本约定。`tests/color_blending.rs` 用真实窗口像素探针固定这一点：每个 profile 9 个探针、四个 profile 共 36 个——6 个状态组合（`color.state.hover`、`pressed`、`selected`、`disabled`、`selected → hover`、`selected → pressed`）叠在 `bg.surface` 上，`color.state.hover` 叠在 `bg.canvas` 上，`color.state.selected` 叠在 `bg.subtle` 上，另放一个不透明的 `bg.raised` 对照方块；期望值由测试独立实现的 sRGB 公式计算，同时算出线性空间的对照结果，探针允许每通道 1 个 8 位单位的舍入误差，并要求实测值在两种结果差异足够大时更接近 sRGB 结果。

不靠运行时变亮、变暗或自动反转生成状态色。状态色是显式 token；同一个颜色在不同背景上的可读性由主题设计明确给出。透明度属于颜色值（`#RRGGBBAA`）或 `opacity.*` 命名透明度 token；状态层按权重缩放的是状态 token 自身的 alpha，组件与页面不写 rgba 数字来调整透明度。

## 3. 语义角色

组件选择语义角色，不直接选调色板原色（如 blue.500）。调色板可以存在于主题值文件里，但只落在非语义命名空间（例如 `palette.*`），不作为公共 token 句柄暴露给页面，也不进入导出清单。标准语义角色清单由 `gelv_theme::RoleInventory::standard()` 给出，共 106 个角色，其中颜色角色 42 个；`gelv/ui/src/tokens.rs` 以类型化 `Token<T>` 常量与之一一对应，键名与数量的一致性由单元测试 `token_constants_cover_standard_role_inventory_exactly_once` 核对。

`RoleInventory` 把角色按语义族（`color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、`layout`、`font`、`type`、`elevation`）分组，每个角色带有 key、族、值种类（`RoleKind`）与声明作用域（`RoleScope`）。落在这些语义族命名空间里却不在清单中的 key 被当作未登记角色报错，角色改名后的残留通常以此形式暴露；调色板等原料放在其它命名空间即可，不算语义角色。`color` 族的角色都是 `RoleScope::Profile`：每个 profile 源各自完整声明全部颜色角色。

### 3.1 背景与表面

| 语义角色 | 用途 |
| --- | --- |
| color.bg.canvas | 应用级底布，elevation.flat 的配对表面 |
| color.bg.surface | 主要面板、列表等正常内容表面 |
| color.bg.subtle | 次级区块、条纹、内嵌区域，不承担抬升 |
| color.bg.raised | 被抬起的静态表面（卡片、浮起面板），与 elevation.raised 配对 |
| color.bg.overlay | 菜单、弹层、下拉列表表面，与 elevation.overlay 配对 |
| color.bg.modal | 模态对话框表面，与 elevation.modal 配对 |
| color.bg.scrim | 模态遮罩覆盖层；半透明，叠在内容上而不是新的不透明表面 |
| color.bg.disabled | 禁用控件与禁用表面的底色 |

背景角色与 [elevation.md](elevation.md) 的等级成对：`elevation.flat` 配对 `color.bg.canvas`，`elevation.raised` 配对 `color.bg.raised`，`elevation.overlay` 配对 `color.bg.overlay`，`elevation.modal` 配对 `color.bg.modal`；`color.bg.subtle` 用于分组，`color.bg.scrim` 是覆盖层，`color.bg.disabled` 是禁用表面的配色。`Surface` 组件按等级取配对 token，不单独拼装背景、边框与阴影。

### 3.2 文字、边框、强调与状态

| 角色组 | 内容 |
| --- | --- |
| color.text.* | primary、secondary、muted、disabled、inverse、onaccent、danger；正文按语义选择 |
| color.border.* | subtle、default、strong；分隔线、输入框边界与抬起面描边 |
| color.focus.* | ring、ringoffset；焦点环及其间隔专用，不借用普通边框 |
| color.accent.* | default、hover、pressed、onaccent；主强调色 |
| color.danger.* | default、hover、pressed、on；危险操作与错误 |
| color.warning.*、color.success.*、color.info.* | 各自的 default/on 语义组 |
| color.selection.* | background、text；文本选区的背景与文字 |
| color.state.* | hover、pressed、selected、disabled；中性表面的半透明状态层 |
| color.shadow.* | contact、ambient；接触与环境阴影色 |

标准颜色角色共 42 个，按族列出如下（`color.bg.*` 另见 §3.1）：

- 背景：`color.bg.canvas`、`color.bg.surface`、`color.bg.subtle`、`color.bg.raised`、`color.bg.overlay`、`color.bg.modal`、`color.bg.scrim`、`color.bg.disabled`；
- 文字：`color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.disabled`、`color.text.inverse`、`color.text.onaccent`、`color.text.danger`；
- 边框：`color.border.subtle`、`color.border.default`、`color.border.strong`；
- 焦点：`color.focus.ring`、`color.focus.ringoffset`；
- 强调：`color.accent.default`、`color.accent.hover`、`color.accent.pressed`、`color.accent.onaccent`；
- 危险：`color.danger.default`、`color.danger.hover`、`color.danger.pressed`、`color.danger.on`；
- 状态语义组：`color.warning.default`、`color.warning.on`、`color.success.default`、`color.success.on`、`color.info.default`、`color.info.on`；
- 选区：`color.selection.background`、`color.selection.text`；
- 中性状态层：`color.state.hover`、`color.state.pressed`、`color.state.selected`、`color.state.disabled`；
- 阴影：`color.shadow.contact`、`color.shadow.ambient`。

`Text` 接收语义 tone（`TextTone::{Primary, Secondary, Muted, Disabled, Inverse, OnAccent, Danger}`，`color_token()` 分别映射到 `color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.disabled`、`color.text.inverse`、`color.text.onaccent`、`color.text.danger`），不接收颜色值。焦点环只从 `color.focus.ring` 与 `color.focus.ringoffset` 取色，不借用 `color.border.*`。`color.border.*` 作为图形对象，在全部六个内容表面上达到必要图形的对比度门槛（常规 3:1、高对比 4.5:1）。

以上 42 个角色是登记在标准清单里的完整集合；组件与页面不发明清单外的颜色名，主题文件与角色清单按这份集合逐项校验。

### 3.3 命名

角色按用途命名，不按外观命名：使用 `color.text.secondary` 而不是 `gray600`；同一个角色在亮色与暗色下可以是完全不同的数值，名字仍然表达它承担的角色。组件名不作为第一层语义，避免 `color.button.bg` 这类把控件名铺进角色树的命名；只有当一个状态色确实只属于一类控件且无法在控件间共享时，才会出现 `color.control.primary.bg.hover` 这种控件级角色形态，标准清单里没有预置这一类角色。同一个语义角色在每个主题 profile 中都有值；缺失即主题不可用，不以回落值补齐。原始调色板、混合结果等原料不直接导出给页面。

## 4. 表面层级

表面从低到高是：canvas（最底层的工作区底布）、surface（承载常规内容的主要平面）、subtle（比 surface 更弱或内嵌的分组表面，不承担抬升）、raised（静态抬起表面，与 `elevation.raised` 配对）、overlay（浮层表面，与 `elevation.overlay` 配对）、modal（模态表面，与 `elevation.modal` 配对）、scrim（模态遮罩；它是覆盖在内容上的颜色层，不是新的不透明背景表面）。`color.bg.disabled` 是禁用控件与禁用表面的底色，不进入层级顺序。

层级由表面色调、边界与阴影三者共同表达，不只是更换底色；每种等级的具体阴影与配对边界见 [elevation.md](elevation.md)。亮色主题通常靠表面变亮与阴影加深表达抬起，暗色主题靠表面提亮、细描边与克制的阴影，高对比主题靠更强的文字与边框对比；四个主题的差异由 profile 的颜色角色承担，几何配方保持不变。表面层级不是 z-index：抬起的视觉效果不决定谁盖住谁、谁接受点击，层叠与输入顺序由 [overlays.md](overlays.md) 的层管理决定。一个可见表面只选一个语义等级，不把一个表面叠上多个大阴影来表达更高级。

## 5. 交互状态层

可交互组件覆盖其适用的状态：default（默认）、hover（悬停）、pressed（按下）、focus-visible（键盘/辅助技术焦点可见，见 [focus-keyboard.md](focus-keyboard.md)）、disabled（禁用）、selected（持久选中）、loading（加载中；视觉反馈通常不只是颜色）、invalid/error（校验失败；视觉通常不只是颜色）。

### 5.1 状态层怎么着色

颜色变化通过语义 token 选择或状态层合成，不在组件里对颜色做亮度或饱和度变换。中性表面使用共享的 state layer：在当前底色之上按统一 source-over 绘制一层带 alpha 的状态色，形状按内容根的圆角裁剪；它不改变布局尺寸、字体形状、断行或选中内容的位置。强调色（accent/danger）与其他需要稳定对比度的实色表面在主题里定义各自语义组的 `hover` 与 `pressed` 角色；通用半透明状态层不能保证落在所有底色上的对比度。焦点环独立绘制，不并入 hover 层，它的可见性不依赖状态层颜色。disabled 不对整个控件乘 opacity（那会把文字与图标一起虚化并破坏对比度）：中性表面用共享的 `color.state.disabled` 层叠在底色上，强调与危险表面交叉淡出到 `color.bg.disabled`，文字与图标改用 `color.text.disabled` 语义色；实色表面的禁用配色不以整体透明度替代。loading 用确定的进度指示或明确的静态忙碌表达（如 `Spinner`、`Progress` 的不定进度或按钮的静态忙态圆点），加载期间保留控件尺寸，不靠颜色变淡表示。invalid 由危险语义色（如 `color.text.danger`、`color.danger.default`）、错误图标、错误文案与语义信息共同表达，不只靠红色。

状态模型在 `gelv/ui` 的 crate 私有 `state` 模块内。`InteractionState` 保存九个具名布尔标志（`hovered`、`pressed`、`focused`、`focus_visible`、`selected`、`disabled`、`loading`、`invalid`、`mounted`），构造即处于已挂载的静止态；`apply(InteractionEvent) -> EventOutcome` 是唯一的状态转移入口。`InteractionEvent` 包括 `PointerEnter`、`PointerLeave`、`PointerPress`、`PointerRelease`、`PointerCancel`、`FocusGained(FocusSource)`、`FocusLost`、`KeyInput`、`Activate`、`SetSelected(bool)`、`SetDisabled(bool)`、`SetLoading(bool)`、`SetInvalid(bool)`、`WindowBlur` 与 `Unmount`（`FocusSource` 为 `Pointer` 或 `Keyboard`）。`EventOutcome { accepted, changed, activated, blocked }` 中 `accepted = false` 表示事件被 `Unmounted`、`Disabled` 或 `Loading` 拒绝，被拒绝的事件不改状态；`activated` 只在 `Activate` 通过检查时为真；`changed` 只在标志确实变化时为真。

事件的状态效果是固定的：`PointerEnter` 置 `hovered`（禁用时拒绝，loading 允许悬停）；`PointerLeave` 清 `hovered` 与 `pressed`；`PointerPress` 置 `pressed`（不隐含 `hovered`；禁用时 `Disabled`，loading 时 `Loading`）；`PointerRelease` 与 `PointerCancel` 只清 `pressed`，不激活；`FocusGained(Pointer)` 得到 `focused = true`、`focus_visible = false`，`FocusGained(Keyboard)` 两者都为真，禁用时拒绝；`FocusLost` 清 `focused` 与 `focus_visible` 而不动 `pressed`；已聚焦时的 `KeyInput` 把 `focus_visible` 提升为真；`SetDisabled(true)` 清掉 `hovered`、`pressed`、`focused`、`focus_visible` 并拒绝后续悬停、按下、聚焦与激活，`selected`、`loading`、`invalid` 保持，解除禁用不恢复旧状态；`SetLoading(true)` 只清 `pressed`，焦点、焦点环与悬停保持，按下与激活被 `Loading` 拒绝；`SetSelected` 与 `SetInvalid` 只是父层属性，不拦事件；`WindowBlur` 清 `hovered`、`pressed` 与 `focus_visible`，保留逻辑焦点 `focused`；`Unmount` 清空全部九个标志并让之后的一切事件被 `Unmounted` 拒绝。`Activate` 在可用且不忙时给出 `activated = true`，不改变状态标志。

视觉侧由 `StateWeights { hover, pressed, selected, disabled, focus_visible }` 与 `StateSurface` 驱动。`StateWeights::from_state` 把已成立的每个状态映射为 1.0、其余为 0.0，未挂载时全部为 0.0；`clamped()` 把每个权重夹到 `0.0..=1.0`，非有限值按 0.0 处理。`StateSurface` 有三种：`Neutral(Token<Color>)` 以给定中性底色（如 `BG_SURFACE`、`BG_RAISED`）为底，hover/pressed/selected/disabled 都叠共享的 `color.state.*` 层，禁用层用 `color.state.disabled`；`Accent` 以 `color.accent.default` 为底，hover/pressed 用 `color.accent.hover` 与 `color.accent.pressed` 实色角色，禁用按权重叠 `color.bg.disabled`；`Danger` 以 `color.danger.default` 为底，hover/pressed 用 `color.danger.hover` 与 `color.danger.pressed`，禁用同样叠 `color.bg.disabled`。`paint_state(weights, surface, foreground, snapshot) -> StatePaint` 产出三个字段：`background`（按 selected → hover → pressed → disabled 从下到上合成，可能仍带 alpha，最终落到实际底色的 flatten 由绘制层的 sRGB source-over 完成）、`foreground`（在给定前景角色之上按 disabled 权重叠 `color.text.disabled`，权重 1 时精确落在该角色上，不做整控件乘 opacity）与 `focus_ring`（`focus_visible > 0` 时为按该权重缩放 alpha 的 `color.focus.ring`，否则为 `None`）。权重为 0 的层不参与合成，静止态与底色精确相等。`paint_state` 的输入不含长度、矩形、字体或文本内容，输出只有三个颜色字段，状态层因此不改变布局、字体形状或选中内容的位置。`loading` 与 `invalid` 没有共享状态层 token，不进入颜色合成。

### 5.2 状态叠加优先级

禁用时，hover 与 pressed 都不绘制、控件不接收交互，状态常驻；状态机在进入 `disabled` 时清掉短暂状态并拒绝相应事件，禁用期间的 `hovered`、`pressed`、`focus_visible` 权重为 0。pressed 优先于 hover 的覆盖：合成时悬停层的有效权重是 `hover × (1 - pressed)`，按下时不再叠加完整悬停层，`StateWeights.hover` 本身不因 pressed 清零，松开后随 pressed 权重回落恢复；按下进入时若旧过渡还在途中，pressed 从 0 过渡上升的同时悬停层淡出。selected 是持久状态，与 hover/pressed 共存：层顺序是先 `color.state.selected` 底色，再按需叠 hover/pressed，selected 在悬停、按下、禁用、加载、无效或失焦期间都保持。focus-visible 与其它状态叠加显示，焦点环颜色由独立的 `focus_visible` 权重给出，不被 hover/pressed 颜色盖掉。状态变化可以有视觉过渡，但状态语义在事件被接受的那一刻已经成立，动画只影响绘制权重。

### 5.3 状态权重、过渡与绘制

每个可交互目标在运行时持有一个 crate 私有的 `StateLayer`，它由 `InteractionState`、注入时钟与 `TransitionRuntime<f64>` 组成，提供 `new(theme, clock, reduced_motion)`、`state()`、`apply(InteractionEvent) -> EventOutcome`、`tick(Duration)`、`weights() -> StateWeights`、`paint(StateSurface, Token<Color>, &ThemeSnapshot) -> StatePaint`、`is_idle() -> bool`、`next_deadline() -> Option<Duration>` 与 `set_reduced_motion(ReducedMotion)`。五个权重各有稳定 track 名（`state.hover`、`state.pressed`、`state.selected`、`state.disabled`、`state.focus-visible`）：hover、pressed、selected、disabled 按 `StandardTransition::{Hover, Pressed, Selected, Disabled}`（`fast` + `standard`，90ms）过渡，focus-visible 按 `StandardTransition::FocusRing`（`instant` + `linear`）立即显示或消失。`apply` 先让状态机立即更新，仅在 `changed` 时同步目标：先按注入时钟把在途过渡推进到当前时刻，目标未变的 track 跳过；已有条目的当前值已等于新目标时取消为静止（不制造视觉上零变化却持续要帧的活动过渡）；已有条目时用 `retarget` 从当前权重续接到新目标，没有条目时用 `track(0.0 → target)` 建立过渡。卸载时移除全部五个 track、权重立即归零；完成事件在层内部拉取后丢弃（状态语义已经成立，消费方不需要逐段回调）。状态层不读时钟以外的全局状态，同一个进程里的多个层各有自己的时钟、状态与历史；减少动态效果下权重立即跳到目标。

运行时每帧按固定顺序把模型对账到状态层：父层属性（`SetDisabled`、`SetLoading`、`SetSelected`、`SetInvalid`）→ hover/pressed（`PointerEnter`/`PointerLeave` 与 `PointerPress`/`PointerRelease`，键盘的按下也计入 pressed）→ 焦点与焦点可见性（`FocusGained` 带来源、焦点可见时的 `KeyInput`、否则 `FocusLost`）；窗口失焦期间只下发一次 `WindowBlur` 并停止补发 hover/焦点事件，回到窗口后由下一次输入恢复。`Pressable` 内容闭包收到的是公共的只读 `InteractionState` 快照（`hovered`、`pressed`、`focus_visible`、`disabled`、`loading`、`selected`、`invalid`、`checked() -> ToggleState`、`expanded`），组件据此选择语义色与忙碌、错误表达；crate 私有状态机与公共快照之间由 `interaction_state_from_layer` 与 `state_weights` 换算，`checked` 与 `expanded` 是只存在于公共快照的父层属性。

绘制路径上，有底色的 `Pressable` 目标（内容根带背景 token）由运行时根据该 token 选择 `StateSurface`：`color.accent.default` 映射为 `Accent`，`color.danger.default` 映射为 `Danger`，其它背景映射为 `Neutral(token)`；运行时按权重调用 `paint_state` 得到背景色，以目标的命中矩形（由 border box 与继承裁剪求得）和内容根圆角生成 `StateOverlay`，叠画在基础盒场景之后、文本之前；仅在任一状态权重为正时生成。没有底色的控件（如 quiet 按钮）不生成运行时状态层叠画，由内容闭包直接按 `InteractionState` 选择 `color.state.hover` 与 `color.state.pressed`。Toast 的动作与关闭按钮各持有一个 `StateLayer`，按钮背景同样按权重调用 `paint_state`，悬停与按下按 `fast` 过渡呈现非二值的中间态。

焦点环是独立的窗口级绘制。成员控件与 `SplitPane` 分隔条的焦点环颜色由 `paint_state` 输出的 `focus_ring`（`color.focus.ring` 按 `focus_visible` 权重缩放）给出，容器环与 Toast 按钮的焦点环直接解析 `color.focus.ring`；间隔颜色是 `color.focus.ringoffset`；环宽取 `border.2`（2dp），环节点与控件边界之间的间隔取 `space.1`（2dp）。适配层把控件 border box 向外扩「环宽 + 间隔」，在外扩矩形上画两层圆角描边：外圈是 `color.focus.ring`，靠近控件的一圈间隔是 `color.focus.ringoffset`；环宽与间隔按物理像素计算并至少为 1 物理像素，圆角同样吸附到物理像素。控件圆角优先取 `Pressable::focus_radius(Token<Length>)`，缺省回退到内容根圆角。焦点环在窗口级叠加在基础树与文本之后、普通裁剪之外，不被控件自身或滚动容器裁掉。`FocusScope::focus_ring(Token<Length>)` 配置的容器环画在容器 border box 上（半径来自该配置），成员获得焦点时成员自身的环不重复绘制；`SplitPane` 分隔条的焦点环画在分隔条命中矩形上（圆角为 0）；浮层内容内的焦点环按内容内边距平移后在窗口级绘制；Toast 按钮的焦点环画在按钮矩形上。

文本选区的颜色来自 `color.selection.background` 与 `color.selection.text`。文本输入适配层把 `color.selection.background` 用作逐行选区高亮色带（叠在文本之下）与 IME 组字下划线的颜色，`color.selection.text` 由同一组颜色解析并经对比度矩阵受检；选区文本保持自己的语义 tone。选区、光标与组字下划线只叠加绘制，不改排版几何。

## 6. 对比度与可读性

对比度按 WCAG 2.x 的相对亮度与对比度公式在 sRGB 值上计算：通道按阈值 0.04045 线性化（低段 `c / 12.92`，高段 `((c + 0.055) / 1.055)^2.4`），相对亮度是 `0.2126 R + 0.7152 G + 0.0722 B`，对比度是 `(L_较亮 + 0.05) / (L_较暗 + 0.05)`。背景取文本或图形实际落在的颜色：带 alpha 的前景先按 source-over 叠到已解析的背景上再比较亮度，带 alpha 的填充色先叠到每个内容表面上；半透明状态层按从下到上的层序合成后作为背景。

门槛按档位区分。常规档的正文与其它文本至少 **4.5:1**，必要图形（边框、焦点环、选区高亮）至少 **3:1**；设计给出的「大字文本至少 3:1」是更宽的下限，文本类检查统一按 4.5:1 计，因此大字文本也高于其下限。高对比档（`light-high`、`dark-high`）的文本至少 **7:1**，必要图形至少 **4.5:1**；高对比档同时保证强调边框与焦点环可辨识。焦点环在所在表面、`color.focus.ringoffset`、`color.bg.disabled` 与每个状态合成表面上都达到所在档位的图形门槛，从而与相邻颜色区分。禁用文字默认只测量不计失败：`ContrastThresholds::disabled_text` 为 `None` 时禁用态以 `Exempt` 列入报告，门槛策略可以给禁用文字设置下限（`ContrastThresholds::new(text, graphics, Some(limit))`）把它纳入判定；禁用态仍通过禁用配色与禁用的语义状态表达不可操作，不让用户误以为它仍可操作。

主题的对比度检查是 `ThemeBundle::prepare` 的固定阶段。默认策略 `ContrastPolicy::wcag()` 给常规档 `(text 4.5, graphics 3.0, disabled None)`、高对比档 `(text 7.0, graphics 4.5, disabled None)`；`ContrastPolicy::with_level(level, thresholds)` 在默认策略之上替换某一档的门槛。每个 profile 的检查矩阵有 265 项，按（分类，前景，背景）稳定排序，类别与覆盖范围如下：

- `Text`：`color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.danger` 落在六个表面角色（`color.bg.canvas`、`color.bg.surface`、`color.bg.subtle`、`color.bg.raised`、`color.bg.overlay`、`color.bg.modal`）上；
- `Emphasis`：`color.accent.default`、`color.danger.default`、`color.warning.default`、`color.success.default`、`color.info.default` 作为前景落在六个表面上；
- `Border`：`color.border.subtle`、`color.border.default`、`color.border.strong` 落在六个表面上；
- `FocusRing`：`color.focus.ring` 落在六个表面、`color.focus.ringoffset`、`color.bg.disabled` 以及每个状态合成表面上；
- `StateText`：四个文本角色落在六个表面分别与 `color.state.hover`、`color.state.pressed`、`color.state.selected`、`color.state.selected + color.state.hover`、`color.state.selected + color.state.pressed` 的 source-over 合成结果上；
- `FilledText`：`color.text.onaccent` 落在 `color.accent.default/hover/pressed` 上，`color.danger.on` 落在 `color.danger.default/hover/pressed` 上，`color.text.inverse` 落在 `color.accent.default` 上，`color.warning.on`、`color.success.on`、`color.info.on` 落在各自 `default` 上；带 alpha 的填充色先叠到六个内容表面上分别检查；
- `SelectionText`：`color.selection.text` 落在「`color.selection.background` 叠在表面」的合成结果上；`SelectionHighlight`：`color.selection.background` 叠在表面上后相对该表面的可辨程度按图形门槛检查；
- `DisabledText`：`color.text.disabled` 落在 `color.bg.disabled`、六个表面与「`color.state.disabled` 叠在表面」的合成结果上，默认 `Exempt`，设了下限后按禁用文字门槛判定。

每一项检查由 `ContrastCheck` 记录 profile、类别、前景角色、背景描述（`ContrastBackground::Role` 或 `Layered { surface, layers }`）、前景与背景的实际呈现颜色、测得比值、要求门槛与 `ContrastStatus::{Pass, Fail, Exempt}`；`ContrastReport` 暴露 `checks()`、`failures()`、`is_ok()`、`failure_count()` 与 `exempt_count()`。检查矩阵缺少某个自定义角色时对应项跳过，标准清单包含全部矩阵角色。任一 `Fail` 使 `prepare` 返回 `ThemeError::Contrast(ContrastReport)`，主题不进入可用状态。

对比度检查覆盖主题角色层面；组件层的状态组合由另一层测试与状态层单元测试固定：`gelv/theme/tests/contrast.rs` 与 `m2_acceptance_contrast.rs` 用独立实现的 WCAG/source-over 核对 265 项矩阵、门槛策略、状态层叠序、选区、禁用与强调配对；`gelv/ui/src/state.rs` 的单元测试对四个 profile 断言中性表面的文本与弱化文本在各状态合成、焦点环对表面与画布、强调与危险的 on-color 与禁用文字的可读下限；`gelv/gallery/tests/contrast.rs` 检查陈列室实际使用的代表性组合（常规 ≥4.5:1、高对比 ≥7:1）与 42 个颜色角色目录；`tests/color_blending.rs` 在真实窗口像素上锁定渲染出的 sRGB 合成结果。

颜色不是唯一信号：错误、选中、焦点、状态标签都有文字、形状、位置或语义等冗余线索；焦点可见性有独立的焦点环，错误有图标与文案，选中与当前项既有颜色也有状态或位置线索。

## 7. 主题映射

四个主题 profile 是 `light`、`dark`、`light-high`、`dark-high`（`ThemeProfile::{Light, Dark, LightHigh, DarkHigh}`，由 `ColorMode` 与 `ContrastLevel` 两个轴组成），每个 profile 都是一份独立预热后的整快照，各自提供完整的 42 个 `color.*` 角色；每份 profile 源亲自声明全部颜色角色，写在 `base` 里的颜色定义不算该 profile 声明过。组件在四个主题下走同一个语义路径，代码里没有按颜色模式选择 token 的分支；页面同样不依赖主题模式。主题值文件可以引用调色板原始 token 与其它角色（例如 `color.text.inverse` 引用 `color.bg.surface`，`color.text.onaccent` 引用 `color.accent.onaccent`），这些引用组织属于主题实现，不是组件 API。主题切换是整快照替换：一帧只读同一份 `ThemeSnapshot`，不会出现某个组件已换色、另一个仍滞留旧值的情形。

主题源经过固定校验链才成为可用主题，任一阶段失败都返回对应错误而不产生半成品：

1. 读取并合并原始条目（`base` → 额外共享源 → profile），扫描角色清单与改名残留。`RoleReport` 与 `RoleIssue` 报告 `Missing`（合并后仍缺）、`NotDeclaredInProfile`（profile 作用域角色没有在 profile 源里声明）、`UnknownRole`（语义族命名空间里未登记的 key）与 `ForbiddenKey`（例如保留键 `border.hairline`，它由渲染适配层恒按 1 物理像素解释、不写进 KV）；错误为 `ThemeError::Roles`。
2. 扫描引用（`reference::scan_references`）：引用目标落在语义族命名空间里时只接受已登记角色，调色板等非语义命名空间的引用不计入语义角色；改名残留的引用在这里暴露（`ThemeError::References`，问题类型 `ReferenceIssue::UnknownRoleTarget`）。
3. `TokenStore::prepare` 做类型化预热：检查引用缺失、非法值、成环、类型不符与复合字段缺失，错误带 key 与字段路径（`ThemeError::Token`）。
4. 语义规则检查（`ThemeError::Semantics`）：`elevation.*` 的配对表面、可选边界角色、阴影颜色角色与层数；`type.*` 的 `font_family` 引用 `font.*` 角色。
5. 生成导出清单（`TokenManifest`），然后执行对比度矩阵（`ThemeError::Contrast`）。

`ThemeBundle::prepare_all` 按 `ThemeProfile::ALL` 的顺序准备四个 profile，任一 profile 失败时不返回部分目录（`ThemeCatalog` 要么完整要么不存在）。错误是可读的结构化报告，`ThemeError` 的 `Display` 与各报告类型暴露问题明细。

## 8. 与其它子系统的关系

- **Elevation**：阴影颜色使用 `color.shadow.*` 等颜色角色；`Box::elevation`、`Frame::elevation` 与 `Surface` 按等级解析表面、边界与阴影，组件不自由组合。
- **Focus**：焦点环使用 `color.focus.ring` 与 `color.focus.ringoffset`，绘制位置与形状由 [focus-keyboard.md](focus-keyboard.md) 管理。
- **Typography**：文字使用 `color.text.*` 的语义角色（含 `color.text.onaccent`）；`Text` 接收语义 tone 而不是颜色。
- **Overlays**：scrim 与 overlay、modal 背景是固定角色；层顺序由 [overlays.md](overlays.md) 管理，不由颜色深浅推断。
- **Accessibility**：对比度、非颜色依赖与状态语义由颜色文档与 [accessibility.md](accessibility.md) 共同约束。

## 9. 不变量

- 组件只选择语义角色，不接收裸颜色；颜色运算不发生在页面或组件里。`Box`、`Frame`、`Text` 等公共样式面只接受 `Token<Color>` 或语义 tone。
- 四个主题下面每个强制角色都有值；缺一个角色不是回退到其它值，而是主题准备失败。
- 状态层只改变绘制颜色，不改变布局、字体形状、断行与文本内容；焦点、选中、错误不只靠颜色表达。
- 阴影与抬升不是层顺序；颜色不是交互优先级的唯一来源。
- sRGB 编码值 source-over 的合成约定在所有底座上一致；偏离该约定的底座需要等价转换与截图回归例外说明，不能悄悄发生。
- 状态语义先于动画成立；`disabled` 状态下不绘制 hover/pressed，也不接收悬停、按下、聚焦与激活；`pressed` 覆盖 `hover`，`selected` 与 `focus-visible` 独立叠加。
- 焦点环独立于状态层背景与前景，不被 hover/pressed 覆盖，也不延迟显示。

## 10. 检验面与守卫

主题侧的检查由 `gelv/theme` 的测试固定：`roles.rs` 与 `inventory.rs` 核对 106 个角色、12 个族、42 个颜色角色与角色作用域；`references.rs` 覆盖改名残留与嵌套引用；`semantics.rs` 覆盖抬升配对与字体引用规则；`contrast.rs` 覆盖 WCAG 与 source-over 数学、默认门槛、四 profile 的完整矩阵、各分类的失败判定与禁用门槛；`prepare.rs`、`real_themes.rs`、`m2_acceptance_*` 用仓库真实主题核对角色、清单、对比度与失败路径（265 项矩阵条目逐项独立计算）。

颜色值与状态层的测试在 `gelv/ui`：`color.rs` 的 8 个单元测试覆盖 token 分量转换（含 alpha）、越界与非有限分量报错不夹取、不透明底色的 source-over 公式、半透明底色的 Porter–Duff 形式、多层合成顺序、WCAG 红绿蓝参考亮度、黑白 21:1 与 `#767676` 对白底约 4.54:1、半透明前景先合成再计算、四个真实 profile 的角色解析与状态层半透明性；`state.rs` 的 40 个单元测试覆盖状态机（新建即静止、悬停/按下/离开/取消、焦点来源、键盘提升、窗口失焦、禁用、加载、选中、无效、卸载与事件拒绝、重复设置无变化、激活结果、权重换算）、着色（中性表面的各状态与层序、pressed 覆盖 hover、部分权重与越界夹取、禁用角色与不整体乘 opacity、强调与危险组角色、焦点环独立、loading/invalid 不加共享层、四个 profile 的对比度断言）与过渡（ManualClock 下的 fast + standard 采样、FocusRing 即时、半程 retarget 不跳变、selected 持续、加载/禁用/卸载清理、减少动态效果立即落点与中途切换、两个状态层独立、输出只有颜色字段）。

绘制层面的验证由 `gelv/ui/tests/color_blending.rs` 的真实窗口 36 个像素探针与 `tests/runtime_polish.rs` 的定时帧、焦点环裁剪用例承担；`tests/screenshots.rs` 的 16 张 Box 截图与几何基线、`gelv/gallery` 的 4 profile × 4 缩放矩阵基线与 `contrast.rs` 共同覆盖四主题四缩放下的表面、状态层与代表性对比度组合。

公共面守卫由 `gelv/ui/tests/api_surface.rs` 与 trybuild 编译失败样例承担：`color_value_layer_stays_crate_private` 要求 `mod color;` 存在、没有 `pub mod color` 或 `pub use color`、`color.rs` 不在公共文件清单里且不含 GPUI 标识符；`state_layer_stays_crate_private` 对 `state` 作同样约束；`style_surface_builders_only_accept_token_handles_and_closed_types`、`public_signatures_never_expose_bare_token_value_types`、`public_code_never_mentions_backend_types_or_draw_entrypoints` 与 `private_internal_modules_are_the_only_place_with_backend_code` 阻止裸颜色、裸样式与底座类型进入公共签名；`tests/ui/fail_raw_color.rs`、`fail_raw_color_value.rs` 等编译失败样例证明页面不能传裸颜色或裸颜色字符串。设计文档与导出名、token key 的对应由 `scripts/dev/check-docs.ps1` 交叉核对。

## 11. 实现形态

颜色值层是 `gelv/ui/src/color.rs` 的 crate 私有模块（`mod color;`，不导出任何公开项），它把已预热 `ThemeSnapshot` 里的 `Token<Color>` 经 `resolve` 转成绘制用 `Srgb`；`resolve` 在缺失或未预热角色上按 `ThemeSnapshot::get` 的契约失败，数值意外越界时以带角色 key 的 panic 报出（「主题角色 {key} 的颜色值非法：{error}」）。`Box::background(Token<Color>)`、`Box::border(Token<Color>, Token<Length>)`、`Frame` 的同名样式方法与 `Text::tone(TextTone)` 是颜色进入绘制的公开入口，页面与组件不持有裸颜色或混合结果；适配层把颜色经 `to_hsla` 交给 GPUI。

状态层由 `gelv/ui/src/state.rs` 的 crate 私有模块（`mod state;`）实现：`FocusSource`、`InteractionEvent`、`EventBlocked::{Unmounted, Disabled, Loading}`、`EventOutcome`、`InteractionState`、`StateWeights`、`StateSurface::{Neutral, Accent, Danger}`、`StatePaint`、`paint_state`、`StateLayer` 都在该模块内，不进入公共 API，也不出现在 `PUBLIC_FILES`。公共的交互快照是同名类型 `InteractionState` 在 `interaction` 模块的公开面（与 `Pressable`、`FocusScope` 一起导出，字段只读、由运行时构造），它与 crate 私有状态机之间通过 `interaction_state_from_layer`、`target_state` 与 `state_weights` 换算。运行时为每个活动的 `Pressable` 目标保留一份 `StateLayer` 与一份由内容根背景 token 推导的 `StateSurface`；`StateOverlay` 列表交给适配层的 `paint_state_overlays` 在基础盒场景之后、文本之前绘制；焦点环由 `FocusRingPaint` 与 `paint_focus_ring` 在窗口级绘制，宽度与间隔常量分别绑定 `tokens::BORDER_2` 与 `tokens::SPACE_1`；Toast 按钮的状态层保存在 `toast_layers`；`TextInputColors` 解析选区、占位、组字与其他文本输入语义色，选区色带与光标/组字下划线经 `paint_bands` 叠加。

主题侧的实现位于 `gelv/theme`：`role.rs` 定义 12 个语义族、106 个标准角色与角色检查；`reference.rs` 做改名残留扫描；`semantics.rs` 做抬升与字体的语义规则检查；`contrast.rs` 实现 `Srgb`、`ContrastPolicy`、`ContrastThresholds`、265 项矩阵与 `ContrastReport`；`prepare.rs` 串起完整 `prepare` 与 `prepare_all` 链并产出 `PreparedTheme`（快照、清单、引用报告、语义报告、对比度报告）与 `ThemeCatalog`；`profile.rs` 定义 `ColorMode`、`ContrastLevel` 与四个 `ThemeProfile`。仓库真实主题放在 `themes/base.css` 与 `themes/{light,dark,light-high,dark-high}.css`，`css` 适配器解释受限的 `:root` + `--token: value;` 方言。

实现边界：颜色模型是 sRGB 带 alpha，没有广色域、HDR 或线性显示分支；状态层与焦点环只在颜色上做合成与加权，不产生几何；`color.selection.text` 角色在主题检查与适配层解析中受检，而选区文字当前保持节点 tone，选区高亮由 `color.selection.background` 色带承担；主题由 `Theme::prepare` 产出不可变快照，运行时不查询系统的外观设置，由宿主选择 profile；`loading` 与 `invalid` 没有共享状态层颜色 token，它们的外观分别由进度/忙碌原语与危险语义、图标、文案表达；运行时除状态层按权重缩放 alpha 与 source-over 合成之外，没有亮度、饱和度或混色运算。
