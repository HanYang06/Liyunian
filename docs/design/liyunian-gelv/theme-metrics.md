# 主题与度量

相关文档：[tokens.md](tokens.md) · [color-surfaces.md](color-surfaces.md) · [typography.md](typography.md) · [box-model.md](box-model.md)

## 1. 它是什么

主题与度量定义格律的“整套视觉参数”的组织方式：

- 有哪些主题 profile，由哪些轴组成；
- 度量 token 分哪些族，各自负责什么；
- 逻辑单位、像素缩放、取整与命名约定；
- 哪些值是语义角色，哪些只是主题实现用的原料。

它依赖 [tokens.md](tokens.md)，给整个格律提供可被引用的度量与主题角色。它不定义具体控件的外观，也不规定颜色、字体、阴影的内部细节——那些分别在各自文档。

## 2. 主题 profile

### 2.1 轴

v0 的主题由两个轴组成：

| 轴 | 取值 | 说明 |
| --- | --- | --- |
| 颜色模式 | light / dark | 表面、文字、边框的明暗映射 |
| 对比度 | normal / high | 高对比增强边界、文字与焦点环 |

因此提供四个 profile：light、dark、light-high、dark-high。

不进入 v0 的轴：品牌换肤、用户自定义配色、密度切换、独立字号倍率。它们不是禁术，但不能偷塞成组件内的 if 分支；以后要以新的 profile 或明确的缩放层进入同一机制。

“跟随系统外观”是宿主在 light/dark 间选择 current profile 的行为，不是一个额外主题；“系统高对比设置”同理映射到对应 profile。主题运行时只接收明确的 ThemeSnapshot，不查询操作系统。

### 2.2 主题是整套快照

- 一个 profile 对应一份独立预热后的 ThemeSnapshot；切换即整份替换。
- 不按组件局部重映射主题；组件代码不判断当前是 light 还是 dark，只选语义角色（例如 color.bg.canvas）。
- 新 profile 必须在所有语义角色上完整，不允许缺角色时 fallback 到另一主题。
- 主题内部可以引用原始调色板，但组件只能看到语义角色。

## 3. 度量 token 族

| 族 | 负责 | 例子 | 文档 |
| --- | --- | --- | --- |
| color.* | 颜色语义角色 | color.bg.canvas、color.text.primary | color-surfaces.md |
| space.* | 间距刻度 | space.3、space.5 | 本文 |
| size.* | 控件/图标/命中区等固定尺寸 | size.control.md、size.icon.sm | 本文 |
| radius.* | 圆角刻度 | radius.2、radius.full | 本文 |
| border.* | 线宽 | border.1、border.2、border.3（`border.hairline` 是渲染适配层的保留物理像素语义，不是 KV 声明的 token） | 本文 |
| type.* | 完整排版角色（复合值） | type.body、type.title | typography.md |
| elevation.* | 抬升/阴影角色（复合值） | elevation.raised、elevation.overlay | elevation.md |
| motion.* | 时长与缓动 | motion.duration.fast、motion.easing.standard | motion.md |
| layer.* | 浮层层级 | layer.popover、layer.modal | overlays.md |
| layout.* | 响应式断点等布局 token | layout.breakpoint.compact、layout.breakpoint.expanded | layout-responsive.md |
| opacity.* | 经命名的透明度 | opacity.1、opacity.6（opacity.0–opacity.6） | 本文 |

这个表是约定，不是运行时 schema。Token 运行时对 key 前缀没有语义理解。新族可以增加，但必须先在本文或对应设计文档登记，不能由页面私造。

## 4. 逻辑单位与缩放

### 4.1 逻辑单位

- 度量的基础单位是逻辑像素 **dp**：在 100% 缩放下 1dp 对应 1 物理像素；它是布局坐标、字体尺寸、间距、边框、圆角的统一计量单位。
- 布局计算全程使用逻辑单位与浮点数；不在中间步骤按设备取整。
- 物理像素 = 逻辑值 × 有效缩放。有效缩放由宿主把系统 DPI 缩放与应用缩放合成后传给格律；格律内部只用一个 `UiScale`（`system_dpi × app_scale`，`UiScale::new`/`ONE`/`app_scale`/`app_scale_f64`/`recompute`）。应用缩放变化在 `ViewHost` 创建时给出；窗口 DPI 变化时适配层用 `UiScale::recompute(previous_system_dpi, new_system_dpi, None)` 重算并整窗重建布局。缩放后的几何非负有限；`UiScale` 提供 `snap_len`/`border_px` 等取整与 `hairline_px()`（恒 1 物理像素）。
- 对齐到物理像素只发生在绘制边界：矩形边、线、图标与屏幕对齐处按设备像素取整；文字塑形与字形定位允许子像素。
- 命中测试使用与实际绘制相同的最终几何，不另算一套。
- hairline 是保留语义：border.hairline 表示最细可见线（通常 1 物理像素），不是固定的 1dp，也不是“尽量小”。

### 4.2 缩放和取整的责任

- 转换在渲染适配器边界发生；布局、组件、Token 文件都写逻辑值。
- 所有缩放后的几何必须非负且有限；普通长度（`Length`）不接受负值，只有阴影偏移、`spread` 与字距使用单独的 `SignedLength`（见 [tokens.md](tokens.md) §3.7）。
- 窗口跨不同 DPI 显示器时，整窗重建布局约束；不允许只缩一部分组件。
- 缩放导致布局放不下时，由布局层的 min/max 与滚动/换行解决，不能用“整体缩到放得下”掩盖。

### 4.3 v0 的缩放范围

v0 只支持统一 UI 缩放（系统 DPI × 应用缩放），并保证至少 100%–200% 的可测范围。独立的“仅字号缩放”不进入 v0。无障碍文本放大通过统一缩放与可重排布局实现；以后若要字号单独放大，必须作为一套派生主题/缩放层统一生成，不在输入框或文本组件里私乘字号。

## 5. 初版度量刻度

下面按 `key = 值` 列出初值，均存放在 token 文件里，可以整体调值；它们在主题文件里按 [tokens.md](tokens.md) §3.4 的 CSS 方言写成 `--token-name: value;`。引擎不得硬编码这些数值。

### 5.1 间距 space

4dp 为主网格，保留 2dp 半步用于光学修正：

~~~text
space.0 = 0dp
space.1 = 2dp
space.2 = 4dp
space.3 = 8dp
space.4 = 12dp
space.5 = 16dp
space.6 = 24dp
space.7 = 32dp
space.8 = 48dp
space.9 = 64dp
space.10 = 96dp
~~~

间距优先用布局容器的 gap 或容器 padding；不把 margin 当万能胶。

### 5.2 控件、图标、命中区 size

~~~text
size.control.sm = 28dp
size.control.md = 32dp
size.control.lg = 40dp
size.icon.sm = 16dp
size.icon.md = 20dp
size.icon.lg = 24dp
size.hit.min = 24dp
~~~

控件的可见高度取对应 control 尺寸；最小可点击区域不得小于 size.hit.min。图标按钮可以视觉较小，但命中区至少到最小值。

### 5.3 圆角 radius

~~~text
radius.1 = 2dp
radius.2 = 4dp
radius.3 = 6dp
radius.4 = 8dp
radius.5 = 12dp
radius.6 = 16dp
radius.full = 999dp
~~~

radius.full 的语义是完全圆，不是真的画 999dp 的曲线；超过半边的值会被夹到 min(w,h)/2。

### 5.4 线宽 border

~~~text
border.1 = 1dp
border.2 = 2dp
border.3 = 3dp
~~~

border.hairline 是保留的物理像素语义：不作为普通长度字面量写进 KV，由渲染适配层按 1 物理像素解释，不用 0.5dp 之类的近似值冒名顶替。

高对比主题可以在语义几何不变的情况下使用更粗的可见描边；线宽参与盒模型，不能靠画两层边框来假装更粗。

### 5.5 opacity

~~~text
opacity.0 = 0
opacity.1 = 0.08
opacity.2 = 0.16
opacity.3 = 0.32
opacity.4 = 0.5
opacity.5 = 0.72
opacity.6 = 1
~~~

透明度的语义角色（如 state.hover 的遮罩强度）在 color-surfaces 中定义；不要把 opacity 直接当成“禁用状态”的万能药。

## 6. 语义命名约定

- 原始刻度只存在于主题值文件；组件和页面应使用语义角色或刻度 token。
- 语义角色按“用途/角色”命名，不按“看起来是什么”命名。例如 color.text.secondary 而不是 lightGray；elevation.overlay 而不是 shadowBig（浮层的层级 token 是同级的 layer.popover）。
- 不按页面造 token（如 mailSidebarBackground）。页面需要的新语义若可复用，回格律登记；否则用现有语义组合。
- 同一语义在所有主题中必须存在；原始调色板 token 不要求跨主题一致。
- 所有视觉相关 token 的值都是 Token 文件中的值，不进入组件的硬编码常量。

## 7. 主题校验

一个 profile 在激活前必须满足：

1. [tokens.md](tokens.md) 的预热全部通过；本文定义的所有必需语义角色都被解析。
2. 文本与背景的对比度达到色文档列出的门槛；高对比主题达到其更高门槛。
3. 度量刻度有限；普通长度非负，只有明确允许偏移的字段使用 `SignedLength`，并且语义尺寸不越过布局约束的极限。
4. 每个主题的语义角色与其它主题一一对应；缺角色不是用 fallback 补，而是失败。
5. 主题切换后焦点环、选中态、抬起面仍可辨识；这由主题验收截图检查。

## 8. 和布局、阴影、排版的关系

- 布局只消费逻辑长度与约束，不解释颜色或主题模式。
- 阴影是复合值 token，不是度量刻度；它引用颜色与长度，由 elevation 文档定义。
- 排版角色是复合值 token，包含字体角色（`FontStack` 引用）、字号、行高、字重、字距；由 typography 文档定义。
- 亮/暗主题只改变语义 token 的值，不改变间距、尺寸结构；同一布局在换主题后几何不变。

## 9. 验收

- 四个 profile 都只缺一个语义角色时，theme prepare 失败。
- 在 100%、125%、150%、200% 缩放下，1dp 边框、hairline、圆角与命中区都按约定换算。
- 在所有主题下，交互组件只使用语义 token，没有“当前是深色”的分支。
- 一个语义角色改名时，能在引用检查中发现残留；度量刻度不能被页面当作任意数值入口传入。

## 10. 交接

- token 的加载/预热：[tokens.md](tokens.md)
- 颜色角色与状态层：[color-surfaces.md](color-surfaces.md)
- 度量如何进入布局：[box-model.md](box-model.md)、[layout-responsive.md](layout-responsive.md)
- 排版与动效的复合值：[typography.md](typography.md)、[motion.md](motion.md)
- 高度的视觉效果：[elevation.md](elevation.md)

## 11. 实现形态与当前边界

- `gelv_ui::tokens` 维护 106 个标准语义角色的类型化句柄（颜色 42、间距 11、控件/图标/命中区尺寸 7、圆角 7、线宽 3、透明度 7、动效时长 5、缓动 4、层级 4、断点 2、字体角色 3、排版角色 7、抬升 4）；`gelv/theme` 的 `RoleInventory::standard()` 与 `tokens.rs` 单元测试核对 key 与数量，四个 profile 的真实主题在 `themes/base.css` + `themes/{light,dark,light-high,dark-high}.css`。`themes/base.css` 落盘标量（space、size、radius、border、opacity、motion.duration、motion.easing、layer、layout.breakpoint）与 `font.*`、`type.*`、`elevation.*` 复合 token；`border.hairline` 不写进 KV，由渲染适配层恒按 1 物理像素解释。
- 主题校验：`gelv/theme` 检查角色齐全、跨 profile 一一对应、改名残留、引用检查、elevation 配对（flat 无阴影、raised/overlay/modal 至少两层且 surface/border 配对）与 WCAG 2.x 对比度（含状态层 source-over 合成与高对比更高门槛）；缺失/非法值在 prepare 前失败，不 partial fallback。快照不可变、显式传入、无全局主题。
- 当前边界：`theme-metrics.md` 的刻度初值可由主题数据整体调整（角色名与语义不变）；独立字号缩放、密度切换、用户自定义配色不在 v0；应用缩放变化在 `ViewHost` 创建时给出，运行中窗口 DPI 变化由 `UiScale::recompute` 整窗重建。

