# 主题与度量

相关文档：[tokens.md](tokens.md) · [color-surfaces.md](color-surfaces.md) · [typography.md](typography.md) · [box-model.md](box-model.md)

## 1. 它是什么

主题与度量定义格律整套视觉参数的组织方式：有哪些主题 profile、由哪些轴组成；度量 token 分哪些族、各自负责什么；逻辑单位、像素缩放、取整与命名约定；哪些值是语义角色，哪些只是主题实现用的原料；主题在激活前经过哪些准备、语义检查与对比度检查；主题数据怎样导出成稳定的机器可读清单。

它依赖 [tokens.md](tokens.md) 的 Token 运行时，给整个格律提供可被引用的度量与主题角色。它不定义具体控件的外观，也不规定颜色、字体、阴影的内部细节——那些分别在 [color-surfaces.md](color-surfaces.md)、[typography.md](typography.md)、[elevation.md](elevation.md)。

主题数据以 `themes/` 下的受限 CSS 自定义属性方言文件落盘，由 `gelv-theme` 准备成 `ThemeSnapshot` 与 `TokenManifest`；代码侧的 106 个类型化句柄在 `gelv_ui::tokens`，运行时的单一缩放值与取整在 `gelv_ui::metrics` 的 `UiScale`。

## 2. 主题 profile

### 2.1 轴

主题由两个轴组成：

| 轴 | 取值 | 说明 |
| --- | --- | --- |
| 颜色模式 | light / dark | 表面、文字、边框的明暗映射 |
| 对比度 | normal / high | 高对比增强边界、文字与焦点环 |

两个轴组合出四个 profile：`light`、`dark`、`light-high`、`dark-high`。`ThemeProfile` 是闭枚举 `Light`、`Dark`、`LightHigh`、`DarkHigh`；`ThemeProfile::ALL` 按 `Light`、`Dark`、`LightHigh`、`DarkHigh` 的稳定顺序排列，`name()` 给出与文件名一致的小写名称，`from_name(name)` 按名称查找，`color_mode()` 与 `contrast()` 分别返回 `ColorMode::Light`/`Dark` 与 `ContrastLevel::Normal`/`High`，`Display` 输出 `name()`。`ColorMode` 与 `ContrastLevel` 的 `name()` 同样给出 `light`/`dark` 与 `normal`/`high`。

品牌换肤、用户自定义配色、密度切换、独立字号倍率不在这两个轴里。它们不是禁术，只是不以组件内的 if 分支存在；以后要以新的 profile 或明确的缩放层进入同一机制。

“跟随系统外观”是宿主在 light/dark 间选择当前 profile 的行为，不是一个额外主题；“系统高对比设置”同理映射到对应 profile。主题运行时只接收明确的 `ThemeSnapshot`（或包装它的 `Theme`），不查询操作系统。

### 2.2 主题是整套快照

- 一个 profile 对应一份独立预热后的 `ThemeSnapshot`；切换即整份替换。
- 不按组件局部重映射主题；组件代码不判断当前是 light 还是 dark，只选语义角色（例如 `color.bg.canvas`）。
- 新 profile 在所有语义角色上完整，缺角色时没有 fallback 到另一主题的路径。
- 主题内部可以引用原始调色板，但组件只能看到语义角色；`ThemeBundle::prepare` 只把角色清单中的 106 个语义角色登记为需求并导出到清单。

`gelv_ui::Theme` 是显式主题值的封装：它保存 `ThemeProfile` 与 `Arc<ThemeSnapshot>`，`Theme::from_prepared` 消费一个 `PreparedTheme` 并只保留快照，`Theme::prepare(&ThemeBundle, ThemeProfile)` 直接准备单个 profile，`profile()` 与 `snapshot()` 读取两项。`Host` 与 `ViewHost` 接收显式传入的 `Theme`，系统没有全局可变主题。

## 3. 度量 token 族

语义角色按 12 个族组织；族名同时是 `RoleFamily` 的根、角色 key 的首段与导出清单的 `family` 字段：

| 族（`RoleFamily` 根） | 数量 | 值种类（`RoleKind`） | 例子 | 文档 |
| --- | --- | --- | --- | --- |
| `color` | 42 | Color | color.bg.canvas、color.text.primary | color-surfaces.md |
| `space` | 11 | Length | space.3、space.5 | §5.1 |
| `size` | 7 | Length | size.control.md、size.icon.sm | §5.2 |
| `radius` | 7 | Length | radius.2、radius.full | §5.3 |
| `border` | 3 | Length | border.1、border.2、border.3（`border.hairline` 是渲染适配层的保留物理像素语义，不是 KV 声明的 token） | §5.4 |
| `opacity` | 7 | Number | opacity.1、opacity.6（opacity.0–opacity.6） | §5.5 |
| `motion` | 9 | Duration 5、Easing 4 | motion.duration.fast、motion.easing.standard | motion.md |
| `layer` | 4 | Number | layer.popover、layer.modal | overlays.md |
| `layout` | 2 | Length | layout.breakpoint.compact、layout.breakpoint.expanded | layout-responsive.md |
| `font` | 3 | FontStack | font.ui、font.mono、font.emoji | typography.md |
| `type` | 7 | TextStyle | type.body、type.title | typography.md |
| `elevation` | 4 | Elevation | elevation.raised、elevation.overlay | elevation.md |

这个表是约定与角色清单的组织，不是 token 运行时的 schema。`gelv-token` 对 key 前缀没有语义理解；`gelv-theme` 认识这 12 个族根，并把语义族根下不在 `RoleInventory` 里的 key 报为未登记角色（角色改名后的残留就是这样暴露的）。新语义族或角色需要先在设计文档与角色清单登记，页面不能私造 token；调色板等原料放在 `palette.*` 等非语义命名空间，主题层不为它们做角色检查，也不把它们导出进清单。

42 个 `color.*` 角色全部是 `RoleScope::Profile`，由每个 profile 源各自完整声明；其余 64 个共享角色是 `RoleScope::Shared`，由 base、额外共享源或 profile 声明都算（profile 可覆盖共享角色）。

## 4. 逻辑单位与缩放

### 4.1 逻辑单位

- 度量的基础单位是逻辑像素 **dp**：在 100% 缩放下 1dp 对应 1 物理像素；它是布局坐标、字体尺寸、间距、边框、圆角的统一计量单位。
- 布局计算全程使用逻辑单位与浮点数（f64 dp），中间步骤不按设备取整。
- 物理像素 = 逻辑值 × 有效缩放。有效缩放由宿主把系统 DPI 缩放与应用缩放合成后传给格律，格律内部只用一个不可变值 `UiScale`：`系统 DPI × 应用缩放`。典型取值：100% → 1.0，125% → 1.25，150% → 1.5，200% → 2.0。
- `UiScale` 的公开 API 包括 `UiScale::ONE`（1.0）、`new(effective: f32) -> Result<Self, UiError>`（拒绝非有限或非正数）、`from_app_scale(system_dpi: f32, app_scale: f32) -> Result<Self, UiError>`（任一参数或乘积非有限、非正时失败）、`recompute(self, previous_system_dpi: f32, new_system_dpi: f32, app_scale_override: Option<f32>) -> Result<Self, UiError>`、`effective() -> f32` 与 `app_scale(system_dpi: f32) -> f32`（`system_dpi` 非正时返回 0.0）；`Default` 为 `ONE`。`effective_f64()`、`app_scale_f64()`、`viewport_dp()`、`physical_px()`、`snap_len()`、`snap_rect()`、`border_px()`、`hairline_px()`、`radius_px()`、`to_logical()` 是 crate 内换算入口。
- `UiScale::recompute` 保留原应用缩放（`None` 时用 `self.effective_f64() / previous_system_dpi` 反推）或采用给定的新应用缩放（`Some(scale)`），再按 `new_system_dpi × 应用缩放` 重新构造；任一参数非有限或非正、或新乘积非法时返回 `UiError`，原 `UiScale` 不受影响。它只做数值重算，不监听窗口事件、不修改窗口或布局。`Host::with_app_scale` 与 `ViewHost::with_app_scale` 在创建时给出应用缩放，非法值在 `run()` 时以 `UiError` 返回（消息以 `应用缩放必须是有限正数` 开头）；有效缩放由窗口创建时的系统 DPI 与应用缩放合成。窗口 DPI 或应用缩放变化后整窗重建布局约束是设计约束，重算使用同一个 `recompute` 公式；当前适配层不监听窗口 DPI 变化，也不执行这一重建（见 [docs/todo.md](../../todo.md) 的已知缺口）。
- 窗口逻辑坐标与物理坐标的关系：`应用缩放 = 有效缩放 / 系统 DPI`；`窗口逻辑像素 = dp × 应用缩放`；`物理像素 = 窗口逻辑像素 × 系统 DPI = dp × 有效缩放`。`viewport_dp(viewport_logical, system_dpi) = 窗口逻辑尺寸 / 应用缩放`，布局断点比较使用换算后的有效 dp 视口，不能只看窗口逻辑宽度。
- 对齐到物理像素只发生在绘制边界：矩形边、线、图标与屏幕对齐处按设备像素取整；文字塑形与字形定位允许子像素。
- 命中测试使用与实际绘制相同的最终几何，不另算一套。
- hairline 是保留语义：`border.hairline` 表示最细可见线（恒 1 物理像素），不是固定的 1dp，也不是“尽量小”。`UiScale::hairline_px()` 是恒为 1 的关联常量，`RenderContext::hairline_px()` 转出同一数值；Box 公开 API 的边框输入是 `Token<Length>` 线宽，绘制路径用 `border_px` 把配置了边框的线宽下限保持为 1 物理像素。

### 4.2 缩放和取整的责任

转换在渲染适配器边界发生；布局、组件、Token 文件都写逻辑值。`gelv/ui/src/metrics.rs` 是取整、吸附与换算的唯一实现，渲染上下文（`RenderContext`，crate 私有）的 `app_scale`、`viewport_dp`、`physical_px`、`physical_len`、`physical_rect`、`physical_to_logical`、`border_px`、`hairline_px`、`radius_px` 都委托给 `UiScale`：

- `physical_px(dp) = dp × effective`，不取整；布局与阴影几何在适配层边界才吸附。
- `snap_len(dp) = round(dp × effective)`，取整到整数物理像素（`round`，半值远离零）；`snap_rect` 把矩形 `x`、`y`、右边缘、下边缘分别取整再求宽高并夹到非负（`PhysicalRect { x, y, width, height }`，整数物理像素、原点在窗口左上角），不逐边累加误差。
- `border_px(dp) = snap_len(dp).max(hairline_px())`：配置了边框时线宽至少 1 物理像素，极小线宽不会消失成 0；`hairline_px()` 是保留语义，永远恰好 1 物理像素。
- `radius_px(radius_dp, box_width_px, box_height_px)`：先把负半径按 0 处理，`snap_len` 取整，再夹到 `min(宽, 高) / 2`（整数物理像素向下取整）；`radius.full = 999dp` 因此始终是完全圆，奇数边长也能夹住。
- `to_logical(physical_px, system_dpi) = physical_px / system_dpi`，把物理像素换回窗口逻辑像素供绘图；阴影偏移、高斯标准差 sigma 与 spread 走 `dp × 应用缩放` 的阴影换算（`RenderContext::shadow_logical_px`）。

所有缩放后的几何非负且有限；普通长度（`Length`）不接受负值，只有阴影偏移、`spread` 与字距使用单独的 `SignedLength`（见 [tokens.md](tokens.md) §3.7）。窗口跨不同 DPI 显示器时，设计约束是整窗重建布局约束，不缩一部分组件；当前窗口路径只在创建时由窗口系统 DPI 与应用缩放合成 `UiScale`，`UiScale::recompute` 与整窗重建尚未接到窗口事件（见 [docs/todo.md](../../todo.md) 的已知缺口）；缩放导致布局放不下时，由布局层的 min/max 与滚动/换行解决，不用“整体缩到放得下”掩盖。命中测试与绘制共用同一份排布后的几何；语义尺寸不越过布局约束的极限，溢出由布局层的 min/max 与滚动/换行处理。

### 4.3 缩放范围

主题运行时支持统一 UI 缩放（系统 DPI × 应用缩放），产品范围保证至少 100%–200% 可测；四档 100/125/150/200% 有换算单测、截图基线与几何基线覆盖。`UiScale::new`/`from_app_scale` 只拒绝非有限或非正数，不限制上限，测试与样例可以显式指定更高缩放以到达 Compact 断点。独立的“仅字号缩放”不在这个机制里：无障碍文本放大通过统一缩放与可重排布局实现；以后若要字号单独放大，作为一套派生主题/缩放层统一生成，不在输入框或文本组件里私乘字号。

## 5. 度量刻度

下面按 `key = 值` 列出初值，均存放在 token 文件里，可以整体调值；它们在主题文件里按 [tokens.md](tokens.md) §3.4 的 CSS 方言写成 `--token-name: value;`。引擎不硬编码这些数值；仓库的 `themes/base.css` 落盘同一组标量，`gelv/theme/tests/m2_acceptance_values.rs` 从 §5.1–§5.5 抽取 35 项标量并与 `base.css`、`ThemeSnapshot`、`TokenManifest` 四方核对。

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

间距优先用布局容器的 gap 或容器 padding；margin 不是万能胶，组件间距离由容器关系表达。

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

控件的可见高度取对应 control 尺寸；最小可点击区域不小于 `size.hit.min`。图标按钮可以视觉较小，但命中区保持不小于最小值。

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

`radius.full` 的语义是完全圆，不是真的画 999dp 的曲线；超过半边的值会被 `radius_px` 夹到 `min(w, h) / 2`（取整后的物理像素）。负半径按 0 处理，零尺寸盒的圆角为 0。

### 5.4 线宽 border

~~~text
border.1 = 1dp
border.2 = 2dp
border.3 = 3dp
~~~

`border.hairline` 是保留的物理像素语义：作为普通长度字面量不写进 KV（主题层把它列为禁止键 `border.hairline`，原因消息为 `border.hairline 是渲染适配层按 1 物理像素解释的保留语义，不写进 KV`），由渲染适配层按 1 物理像素解释，不用 0.5dp 之类的近似值冒名顶替。配置了边框的线宽经 `border_px` 取整后下限为 1 物理像素；1dp 边框在 100%、125%、150%、200% 下分别为 1、1、2、2 物理像素。

高对比主题可以在语义几何不变的情况下使用更粗的可见描边；线宽参与盒模型，不靠画两层边框来假装更粗。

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

透明度的语义角色（如 `color.state.hover` 的遮罩强度）在 [color-surfaces.md](color-surfaces.md) 中定义；opacity 系数是命名的标量刻度，不直接当成“禁用状态”的万能药。

## 6. 语义命名约定

- 原始刻度只存在于主题值文件；组件和页面使用语义角色或刻度 token。
- 语义角色按“用途/角色”命名，不按“看起来是什么”命名。例如 `color.text.secondary` 而不是 lightGray；`elevation.overlay` 而不是 shadowBig（浮层的层级 token 是同级的 `layer.popover`）。
- 不按页面造 token（如 mailSidebarBackground）。页面需要的新语义若可复用，回格律登记；否则用现有语义组合。
- 同一语义在所有主题中都存在；原始调色板 token 在各主题之间可以不同。
- 所有视觉相关 token 的值都是 Token 文件中的值，不进入组件的硬编码常量；`gelv/components` 的编译失败守卫拒绝裸颜色、裸 padding、裸圆角与裸时长。

## 7. 主题的准备与校验

主题层（`gelv-theme`）建立在 `gelv-token` 之上：`TokenStore` 保持通用，主题语义（角色清单、改名残留、语义配对、对比度、清单导出）全部在主题层。一个 profile 在成为可用主题之前完成下面的准备流程；任一阶段失败都返回带结构化报告的 `ThemeError`，不返回半成品快照。

### 7.1 角色清单与作用域

`RoleInventory::standard()` 是主题角色清单的单一来源：106 个角色，按 12 个族列出，每个角色有 key、`RoleFamily`、`RoleKind` 与 `RoleScope`。`Role::new(key, family, kind, scope)` 构造，`key()`、`family()`、`kind()`、`scope()` 读取；`RoleInventory` 提供 `standard()`、`roles()`、`iter()`、`len()`、`is_empty()`、`get(key)`、`in_family(family)` 与 `try_with_extra(role)`。

| 族 | 数量 | 值种类 | 作用域 | 角色 key |
| --- | --- | --- | --- | --- |
| `color` | 42 | Color | Profile | `color.bg.canvas`、`color.bg.surface`、`color.bg.subtle`、`color.bg.raised`、`color.bg.overlay`、`color.bg.modal`、`color.bg.scrim`、`color.bg.disabled`、`color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.disabled`、`color.text.inverse`、`color.text.onaccent`、`color.text.danger`、`color.border.subtle`、`color.border.default`、`color.border.strong`、`color.focus.ring`、`color.focus.ringoffset`、`color.accent.default`、`color.accent.hover`、`color.accent.pressed`、`color.accent.onaccent`、`color.danger.default`、`color.danger.hover`、`color.danger.pressed`、`color.danger.on`、`color.warning.default`、`color.warning.on`、`color.success.default`、`color.success.on`、`color.info.default`、`color.info.on`、`color.selection.background`、`color.selection.text`、`color.state.hover`、`color.state.pressed`、`color.state.selected`、`color.state.disabled`、`color.shadow.contact`、`color.shadow.ambient` |
| `space` | 11 | Length | Shared | `space.0`、`space.1`、`space.2`、`space.3`、`space.4`、`space.5`、`space.6`、`space.7`、`space.8`、`space.9`、`space.10` |
| `size` | 7 | Length | Shared | `size.control.sm`、`size.control.md`、`size.control.lg`、`size.icon.sm`、`size.icon.md`、`size.icon.lg`、`size.hit.min` |
| `radius` | 7 | Length | Shared | `radius.1`、`radius.2`、`radius.3`、`radius.4`、`radius.5`、`radius.6`、`radius.full` |
| `border` | 3 | Length | Shared | `border.1`、`border.2`、`border.3` |
| `opacity` | 7 | Number | Shared | `opacity.0`、`opacity.1`、`opacity.2`、`opacity.3`、`opacity.4`、`opacity.5`、`opacity.6` |
| `motion` | 9 | Duration 5、Easing 4 | Shared | `motion.duration.instant`、`motion.duration.fast`、`motion.duration.normal`、`motion.duration.slow`、`motion.duration.deliberate`、`motion.easing.standard`、`motion.easing.enter`、`motion.easing.exit`、`motion.easing.linear` |
| `layer` | 4 | Number | Shared | `layer.base`、`layer.popover`、`layer.modal`、`layer.toast` |
| `layout` | 2 | Length | Shared | `layout.breakpoint.compact`、`layout.breakpoint.expanded` |
| `font` | 3 | FontStack | Shared | `font.ui`、`font.mono`、`font.emoji` |
| `type` | 7 | TextStyle | Shared | `type.heading`、`type.title`、`type.body`、`type.bodystrong`、`type.label`、`type.caption`、`type.code` |
| `elevation` | 4 | Elevation | Shared | `elevation.flat`、`elevation.raised`、`elevation.overlay`、`elevation.modal` |

`RoleFamily` 有 12 个变体（`Color`、`Space`、`Size`、`Radius`、`Border`、`Opacity`、`Motion`、`Layer`、`Layout`、`Font`、`Type`、`Elevation`），`RoleFamily::ALL` 按上表顺序排列，`name()` 与 `root()` 返回族名（也是角色 key 的首段），`from_root(root)` 按首段查找族，非语义命名空间返回 `None`。`RoleKind` 有 9 个变体（`Color`、`Length`、`Number`、`Duration`、`Easing`、`FontFamily`、`FontStack`、`TextStyle`、`Elevation`），`type_name()` 给出类型名（如 `Color`、`Length`、`FontStack`、`TextStyle`、`Elevation`），`has_converter()` 对所有 9 个变体都返回真。`RoleScope` 的 `Profile` 表示由每个 profile 源各自声明，`Shared` 表示 base 或任一共享源/profile 声明即可。

`try_with_extra(role)` 追加清单外的角色，先做代码层一致性校验：key 不符合 token key 语法返回 `RoleInventoryError::InvalidKey`（消息 `role key `{key}` is not a valid token key`）；key 首段不等于 `family.root()` 返回 `FamilyMismatch`（消息 `role key `{key}` does not start with family root `{root}``）；key 已在清单里返回 `DuplicateKey`（消息 `role `{key}` is already in the inventory`）。新角色先在设计文档登记，再进入清单；`border.hairline` 是禁止写进 KV 的保留键，原因文本为 `border.hairline 是渲染适配层按 1 物理像素解释的保留语义，不写进 KV`。

`gelv/ui/src/tokens.rs` 的 106 个类型化句柄（`tokens::BG_CANVAS` 等常量）与 `RoleInventory::standard()` 一一对应，单元测试 `token_constants_cover_standard_role_inventory_exactly_once` 核对 106 个 key 集合相等、无重复且每个 key 都在角色清单里。标准清单按 `RoleKind` 计数为 Color 42、Length 30、Number 11、Duration 5、Easing 4、FontStack 3、TextStyle 7、Elevation 4；`FontFamily` 种类有转换器但标准清单不使用。

### 7.2 prepare 顺序

`ThemeBundle` 描述一套主题输入：一份共享 base 源、按添加顺序排列的额外共享源、四个 profile 源，以及可替换的角色清单（默认 `RoleInventory::standard()`）与对比度策略（默认 `ContrastPolicy::wcag()`）。`new(base)` 创建输入，`with_profile(profile, source)` 挂上或替换 profile 源，`with_shared_source(source)` 追加额外共享源，`from_theme_dir(directory, &Arc<dyn KvAdapter>)` 按目录约定装配 `base.css`、`light.css`、`dark.css`、`light-high.css`、`dark-high.css`（源标识为文件名 stem：`base`、`light`、`dark`、`light-high`、`dark-high`，文件缺失或格式错误在 prepare 时统一报告），`with_inventory` 与 `with_contrast_policy` 替换默认值，`base()`、`shared_sources()`、`profile_source(profile)`、`inventory()` 读取各项。

`ThemeSource` 是主题层的源句柄：标识 + `SourceLocation` + `Arc<dyn KvAdapter>`，提供 `new`、`css`/`css_inline`/`css_file`、`json_inline`/`json_file`、`toml_inline`/`toml_file`、`id()`、`location()`、`source_token()`（构造可挂载进 `TokenStore` 的 `SourceToken`）与 `read()`（直接读原始批次供角色与引用扫描）。

`prepare(profile)` 的顺序固定如下：

1. 查找 profile 源；没有配置时返回 `ThemeError::MissingProfile(profile)`。
2. 读取并合并原始条目：挂载顺序是 base → 额外共享源（按添加顺序）→ profile，后挂载的同名 key 覆盖先挂载的；`ThemeSource::read()` 失败包装成 `ThemeError::Source { source, message, position }`（源不可读与格式错误都归在这一类），不区分 `Mount`/`Read` 阶段。读取同时记录每个共享源与 profile 源各自声明过的 key 集合，用于角色作用域与未登记角色检查。进入第 5 步时，原始扫描与 `TokenStore::prepare` 各读一次源，即每个源在这次主题 `prepare` 中被 adapter 读两次。
3. 角色清单检查（`check_roles`）：先检查每个源声明的 key——落在禁止键 `border.hairline` 上的报 `ForbiddenKey`；首段属于 12 个语义族根却不在清单里的报 `UnknownRole`；其它命名空间（`palette.*` 等）忽略。再对清单中的每个角色检查：合并后不存在报 `Missing`（带作用域）；profile 作用域的配色角色合并后存在但没有在 profile 源自身声明报 `NotDeclaredInProfile`。问题按 `(key, 问题种类 Missing→NotDeclared→Unknown→Forbidden, 来源)` 排序；有问题的报告作为 `ThemeError::Roles(RoleReport)` 返回。base 或额外共享源可以覆盖一个 profile 也声明的配色角色（结果允许），但配色角色只在 base 声明时属于 `NotDeclaredInProfile`。
4. 改名残留检查（`scan_references`）：对合并后的全部原始条目深度优先遍历所有 `Ref`，包括顶层引用、列表元素、普通映射与带类型复合值字段里的引用，路径从 `$` 开始，字段为 `$.field`、列表项为 `$.shadow[0].color`；每一处引用计入 `checked`。目标首段属于语义族根而目标不在角色清单里时记 `ReferenceIssue::UnknownRoleTarget { key, target, path, source }`（source 是合并后提供该条目的源），问题按 `(key, path, target)` 排序；非语义命名空间的目标（如 `palette.*`）不在这一步检查，引用的合法性、前向/后向、成环与类型仍由 `TokenStore` 判定。失败返回 `ThemeError::References(ReferenceReport)`。
5. 类型化预热：把 base、额外共享源与 profile 的 `SourceToken` 按同一挂载顺序交给 `TokenStore`，对角色清单中的每个角色按 `RoleKind` 登记类型化需求（`Color` → `Token<Color>`、`Length` → `Token<Length>`、`Number` → `Token<Number>`、`Duration` → `Token<Duration>`、`Easing` → `Token<Easing>`、`FontFamily` → `Token<FontFamily>`、`FontStack` → `Token<FontStack>`、`TextStyle` → `Token<TextStyle>`、`Elevation` → `Token<Elevation>`），再调用 `TokenStore::prepare()`。失败返回 `ThemeError::Token(TokenError)`，原始 `TokenError` 的阶段、key、字段路径、期望类型、原始值摘要与位置都保留。
6. 语义规则检查（`check_semantics`）：在类型化预热成功后运行，失败返回 `ThemeError::Semantics(SemanticsReport)`（见 §7.3）。
7. 从已预热快照导出清单 `TokenManifest::build(profile, inventory, snapshot)`（见 §7.5）。
8. 对比度矩阵检查：按策略取当前 profile 对比度档位的门槛，评估后失败返回 `ThemeError::Contrast(ContrastReport)`（见 §7.4）。
9. 成功时返回 `PreparedTheme { profile, snapshot, manifest, references, semantics, contrast }`，访问器为 `profile()`、`snapshot()`、`manifest()`、`reference_report()`、`semantics_report()`、`contrast_report()`，`into_snapshot()` 丢弃清单与报告只保留快照。

`prepare_all()` 按 `ThemeProfile::ALL` 的顺序准备四个 profile，返回 `ThemeCatalog`；任一 profile 失败立即返回该错误，不返回部分目录。`ThemeCatalog` 提供 `get(profile)`、`iter()`（按 `ThemeProfile::ALL` 顺序）、`to_json()`、`to_json_pretty()` 与 `to_json_compact()`。

### 7.3 语义检查

语义检查在 `TokenStore::prepare` 成功后运行，只检查类型层无法表达的文档规则；它读取合并后的原始条目与已预热的类型化值，沿顶层引用找到复合原始值以查看字段里引用的角色 key，不重新判定缺失、环或类型错误。六条规则的分类名为 `SemanticRule::name()` 的稳定小写形式：

| 规则 | 分类名 | 检查内容 |
| --- | --- | --- |
| `ElevationSurfacePairing` | `elevation-surface-pairing` | `elevation.*` 的 `surface` 按等级分别引用配对表面角色 |
| `ElevationBorderRole` | `elevation-border-role` | `elevation.*` 的 `border` 若存在则引用 `color.border.*` 角色 |
| `ShadowColorRole` | `shadow-color-role` | `elevation.*` 的 `shadow[].color` 是已登记的 `color.*` 角色引用 |
| `FlatShadowLayers` | `flat-shadow-layers` | `elevation.flat` 的阴影层数为 0 |
| `MinimumShadowLayers` | `minimum-shadow-layers` | `raised`、`overlay`、`modal` 至少 2 层阴影 |
| `FontFamilyRole` | `font-family-role` | `type.*` 的 `font_family` 引用 `font.*` 字体角色 |

抬升等级规则为 `(角色 key, 配对的 surface, 最少阴影层数)`：`elevation.flat` → `color.bg.canvas` / 0；`elevation.raised` → `color.bg.raised` / 2；`elevation.overlay` → `color.bg.overlay` / 2；`elevation.modal` → `color.bg.modal` / 2。对清单里每个 Elevation 类型且原始条目存在的等级：

- 从快照取 `Elevation` 的阴影层数，评估一次层数规则并计入 `checked`；`flat` 层数非 0 报 `FlatShadowLayers`（路径 `shadow`，说明 `flat 不得有阴影层，实际有 {n} 层`）；其他等级少于 2 层报 `MinimumShadowLayers`（路径 `shadow`，说明 `该等级至少需要 2 层阴影（接触层 + 环境层），实际有 {n} 层`）。
- 解析原始条目里的 `surface` 引用：目标是 `RawValue::Ref` 时评估一次并计入 `checked`，等于配对的 `color.bg.*` 角色，否则报 `ElevationSurfacePairing`（路径 `surface`，说明 `surface 必须与等级配对：应引用 `{expected}`，实际引用了 `{target}``）。
- `border` 可选：存在且是引用时评估一次并计入 `checked`，目标是清单中 `RoleKind::Color` 且 key 以 `color.border.` 开头的角色，否则报 `ElevationBorderRole`（路径 `border`，说明 `border 若存在必须引用 `color.border.*` 角色，实际引用了 `{target}``）。`flat` 可以带 `border`，非 flat 可以省略 `border`。
- `shadow` 的每个列表项解析为 Typed 后取 `color` 引用：每层评估一次并计入 `checked`，目标是清单中任意已登记的 `Color` 角色（`color.shadow.*` 是主题惯例，`color.bg.canvas` 等已有颜色角色同样允许），否则报 `ShadowColorRole`（路径 `shadow[{i}].color`，说明 `shadow[{i}].color 必须是已登记的 `color.*` 角色引用，实际引用了 `{target}``）。
- 清单中 `RoleFamily::Type` 族的每个角色检查 `font_family` 引用：目标是清单中 `RoleFamily::Font` 的角色，否则报 `FontFamilyRole`（路径 `font_family`，说明 `font_family 必须引用 `font.*` 字体角色，实际引用了 `{target}``）；每一项评估计入 `checked`。

顶层别名会被跟随到目标复合值再检查字段引用。`SemanticsReport` 的 `checked()` 是实际评估过的规则次数（含通过项），标准真实主题为 24（4 个层数 + 4 个 surface + 3 个 border + 6 个阴影颜色 + 7 个 font_family）；`issues()` 按 `(key, 路径, 规则)` 排序，每条 `SemanticIssue` 有 `key`、`path`、`rule`、`detail`，`Display` 形如 `[rule] `key` 的 `path`：detail`；报告 `Display` 在通过时为 `语义检查通过（评估 {n} 项规则）`，失败时为 `语义检查失败（评估 {n} 项规则，{m} 项问题）` 后逐行列出 `  - {issue}`。`is_ok()`、`len()`、`is_empty()` 与 `issues()` 读取报告。

### 7.4 对比度矩阵

对比度门槛默认遵循 WCAG 2.x：`ContrastThresholds::wcag(ContrastLevel::Normal)` 为文本 4.5:1、必要图形 3.0:1、禁用文字 `None`；`wcag(High)` 为文本 7.0:1、必要图形 4.5:1、禁用文字 `None`。`ContrastThresholds::new(text, graphics, disabled_text: Option<f64>)` 构造，`text()`、`graphics()`、`disabled_text()` 读取；`ContrastPolicy` 持有 normal 与 high 两档门槛，`wcag()`/`Default` 给出默认值，`thresholds(level)` 取对应档，`with_level(level, thresholds)` 返回替换一档后的新策略。`disabled_text` 为 `None` 时禁用文字只测量并列为 `Exempt`；设为 `Some(limit)` 时成为硬门槛。

颜色数学在 sRGB 编码值上进行，由 `Srgb` 承载归一化到 `0..=1` 的 `r`、`g`、`b`、`a` 四个 f64 分量：`Srgb::from_components` 拒绝非有限或越界分量（错误文本带分量名），`from_color(Color)` 从 token 颜色值转换，`from_hex` 使用与 `Color::from_hex` 相同的十六进制规则，`r()`/`g()`/`b()`/`a()` 读取分量，`to_hex()` 输出小写 `#rrggbbaa`（每通道先 clamp 到 0..=1 再 `round(×255)`，alpha 永远写出两位）。`composite_over(backdrop)` 按 sRGB 编码值上的 source-over 计算：`out = src × a + dst × (1 - a)`（每通道），输出 alpha 为 `a_src + a_dst × (1 - a_src)`；常量 `THRESHOLD_EPSILON = 1e-9` 只用于判定是否达到门槛，不改变报告里的精确比值。`relative_luminance()` 先按阈值 0.04045 线性化 sRGB 通道（低段 `c/12.92`，高段 `((c+0.055)/1.055)^2.4`），再以 `0.2126`、`0.7152`、`0.0722` 加权；`contrast_ratio(other)` 为 `(L_较亮 + 0.05) / (L_较暗 + 0.05)`（范围 1.0..=21.0），两边的 alpha 不参与计算；带 alpha 的前景在测量前先按 source-over 叠到背景上。

矩阵固定定义：

- 内容表面 `SURFACES` 六个：`color.bg.canvas`、`color.bg.surface`、`color.bg.subtle`、`color.bg.raised`、`color.bg.overlay`、`color.bg.modal`，按表面层级从低到高排列。
- 文本角色 `TEXT_ROLES` 四个：`color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.danger`。
- 语义前景角色 `EMPHASIS_ROLES` 五个：`color.accent.default`、`color.danger.default`、`color.warning.default`、`color.success.default`、`color.info.default`。
- 边框角色 `BORDER_ROLES` 三个：`color.border.subtle`、`color.border.default`、`color.border.strong`。
- 状态层组合 `STATE_COMBOS` 五个，分层从下到上：`[state.hover]`、`[state.pressed]`、`[state.selected]`、`[state.selected, state.hover]`、`[state.selected, state.pressed]`（即 `color.state.hover`、`color.state.pressed`、`color.state.selected` 与 selected 再叠 hover / pressed）。
- 填充色上的文字配对 `FILLED_TEXT_PAIRS` 六个：`color.text.onaccent` × `color.accent.default`/`hover`/`pressed`；`color.danger.on` × `color.danger.default`/`hover`/`pressed`；`color.text.inverse` × `color.accent.default`；`color.warning.on` × `color.warning.default`；`color.success.on` × `color.success.default`；`color.info.on` × `color.info.default`。

检查分九类，`ContrastCategory::name()` 给出稳定小写名：

1. `Text`：`TEXT_ROLES` × 六个表面，共 24 项，文本门槛；
2. `Emphasis`：`EMPHASIS_ROLES` × 六个表面，共 30 项，文本门槛；
3. `Border`：`BORDER_ROLES` × 六个表面，共 18 项，图形门槛；
4. `FocusRing`：`color.focus.ring` ×（六个表面 + 五组状态层叠在六个表面上的 30 个合成背景 + `color.focus.ringoffset` + `color.bg.disabled`），共 38 项，图形门槛；
5. `StateText`：`TEXT_ROLES` ×（五组状态层叠在六个表面上的 30 个合成背景），共 120 项，文本门槛；
6. `FilledText`：六组填充文字配对，共 10 项（`text.inverse`、`warning.on`、`success.on`、`info.on` 各 1 项，`text.onaccent` 与 `danger.on` 各 3 项），文本门槛；填充色不透明时以其角色本身为背景，带 alpha 时先分别叠到六个表面上再检查；
7. `SelectionText`：`color.selection.text` ×（`color.selection.background` 分别叠在六个表面上的合成背景），共 6 项，文本门槛；
8. `SelectionHighlight`：`color.selection.background` 叠在六个表面上后相对该表面，共 6 项，图形门槛；
9. `DisabledText`：`color.text.disabled` ×（`color.bg.disabled` 直接一项 + 六个表面上直接测量 6 项 + `color.state.disabled` 分别叠在六个表面上的 6 项），共 13 项；门槛取 `disabled_text`，默认 `None` 时状态为 `Exempt`，只测量不判定。

标准清单下每个 profile 共 265 项检查（24+30+18+38+120+10+6+6+13），默认 13 项禁用文字为 `Exempt`。前景色带 alpha 时先 `composite_over(background_color)` 再与背景计算比值；背景由 `ContrastBackground` 描述：`Role(角色 key)` 直接使用角色颜色，`Layered { surface, layers }` 从 surface 角色开始按 `layers` 顺序从下到上依次 `composite_over`（后一层盖在前一层上），`surface()` 与 `layers()` 读取两项，`Display` 输出 `surface + layer…`。`fill_backgrounds` 判断填充色的 alpha：大于等于 1.0 时返回 `Role(fill)`，否则对六个表面各返回一个 `Layered { surface, layers: [fill] }`。

每条检查的 `ContrastCheck` 记录 `profile`、`category`、`foreground`、`background`、`foreground_color`（前景已按 alpha 叠在背景上的实际颜色）、`background_color`、`ratio`、`required`（`None` 表示豁免）与 `status`（`ContrastStatus::Pass`/`Fail`/`Exempt`，`name()` 为 `pass`/`fail`/`exempt`），并提供同名访问器与 `is_failure()`。判定规则：`required` 为 `None` 时 `Exempt`；`ratio + 1e-9 >= limit` 时 `Pass`，否则 `Fail`。阈值分类为：`Border`、`FocusRing`、`SelectionHighlight` 用 `graphics()`；`DisabledText` 用 `disabled_text()`；`Text`、`Emphasis`、`StateText`、`FilledText`、`SelectionText` 用 `text()`。`ContrastCheck` 的 `Display` 形如 `[light/text] color.text.primary (#1d1b18ff) on color.bg.canvas (#f2f0ebff) = 15.20:1，需要 ≥ 4.50:1，pass`；豁免项末尾为 `，豁免（无硬门槛，仅列出）`。

`ContrastReport` 保存 `profile` 与按 `(category, foreground, background.to_string())` 排序的全部检查，提供 `profile()`、`checks()`、`failures()`、`is_ok()`、`failure_count()`、`exempt_count()`；通过时 `Display` 为 `对比度检查通过：[{profile}] 共 {n} 项检查，{k} 项豁免`，失败时为 `对比度检查失败：[{profile}] {f} / {n} 项未达门槛` 后逐行列出失败检查。标准角色清单下四个真实 profile 的完整矩阵通过（265 项检查、13 项豁免、0 项失败）；自定义清单缺少矩阵用到的颜色角色时对应检查被跳过（`roles_available` 同时检查前景与背景的全部角色都在清单中且种类为 Color，`FilledText` 还检查文字角色与填充色角色），不会从未登记角色取值。

### 7.5 清单导出

`TokenManifest` 从一个 profile 已预热的 `ThemeSnapshot` 导出，只含角色清单中的语义角色，值全部来自快照而不是原始条目；调色板等原料不导出。`TokenManifest::build(profile, inventory, snapshot)` 对清单中的每个角色：`RoleKind::has_converter()` 为真时生成一个 `TokenEntry { key, family, value }`，否则进入 `pending`（`PendingRole { key, kind }`）；随后 `tokens` 与 `pending` 都按 key 字典序排序。9 个 `RoleKind` 都有转换器，所以标准清单的 `pending` 为空、`is_complete()`（`pending` 为空）为真；`pending` 字段仍保留在 JSON 结构里维持格式稳定。`TokenManifest` 提供 `profile()`、`tokens()`、`pending()`、`is_complete()`、`token(key)`（线性查找）、`to_json()`、`to_json_pretty()`（两空格缩进）与 `to_json_compact()`。

`ManifestValue`（带 `#[non_exhaustive]`）有九种形态，`type_name()` 与 JSON `value.type` 对应如下：

| `value.type` | Rust 变体 | JSON 形态 |
| --- | --- | --- |
| `color` | `Color { hex }` | `{ "type": "color", "hex": "#rrggbbaa" }`（小写 8 位，alpha 永远写出） |
| `length` | `Length { dp }` | `{ "type": "length", "dp": 14.0 }` |
| `number` | `Number { value }` | `{ "type": "number", "value": 0.5 }` |
| `duration` | `Duration { ms }` | `{ "type": "duration", "ms": 90.0 }` |
| `easing` | `Easing { cubic_bezier }` | `{ "type": "easing", "cubic_bezier": [x1, y1, x2, y2] }` |
| `font-family` | `FontFamily { name }` | `{ "type": "font-family", "name": "Inter" }` |
| `font-stack` | `FontStack { families }` | `{ "type": "font-stack", "families": ["Inter", "sans-serif"] }`（按回退顺序） |
| `text-style` | `TextStyle { font_family, font_size, font_weight, line_height, tracking }` | `{ "type": "text-style", "font_family": [...], "font_size": 14.0, "font_weight": 400, "line_height": 22.0, "tracking": 0.0 }`（`font_family` 是解析后的族名列表，`font_weight` 为 u16） |
| `elevation` | `Elevation { shadow, surface, border }` | `{ "type": "elevation", "shadow": [{ "offset_x": 0.0, "offset_y": 1.0, "blur": 2.0, "spread": 0.0, "color": "#rrggbbaa" }], "surface": "#rrggbbaa", "border": "#rrggbbaa" 或 null }` |

`ManifestShadowLayer` 公开 `offset_x`、`offset_y`、`blur`、`spread`（f64 dp）与 `color`（规范化小写 `#rrggbbaa`），`to_json()` 输出 `{ offset_x, offset_y, blur, spread, color }`。`TokenEntry` 提供 `key()`、`family()`、`value()` 与 `to_json()`（字段顺序 `key`、`family`、`value`）；`PendingRole` 提供 `key()`、`kind()` 与 `to_json()`（`{ "key", "kind" }`，`kind` 为 `RoleKind::type_name()`）；`ManifestValue` 提供 `type_name()` 与 `to_json()`。

`TokenManifest::to_json` 的顶层字段顺序固定为 `schema`、`schema_version`、`profile`、`color_mode`、`contrast`、`complete`、`tokens`、`pending`：`schema = "gelv.theme.manifest"`、`schema_version = 1`、`profile = ThemeProfile::name()`、`color_mode = ColorMode::name()`、`contrast = ContrastLevel::name()`、`complete = is_complete()`。标准清单 106 个 token 按 `value.type` 计数为 color 42、length 30、number 11、duration 5、easing 4、font-stack 3、text-style 7、elevation 4（共 8 种形态，`font-family` 形态为单个字体族角色保留），key 严格升序且唯一。`ThemeCatalog::to_json` 输出 `{ "schema": "gelv.theme.catalog", "schema_version": 1, "themes": [四个清单] }`，顶层字段顺序固定，`themes` 顺序固定为 `light`、`dark`、`light-high`、`dark-high`（与 `ThemeProfile::ALL` 和 `ThemeCatalog::iter` 一致）；`to_json_pretty` 与 `to_json_compact` 在 catalog 上同样提供。

### 7.6 错误与报告

`ThemeError` 是主题准备的失败类型，带 `Debug`、`Clone`、`PartialEq`、`Display` 与 `std::error::Error`（`source()` 对 `Token`、`Roles`、`References`、`Semantics`、`Contrast` 返回内部报告，对 `MissingProfile` 与 `Source` 返回 `None`）：

| 变体 | 字段 | `Display` |
| --- | --- | --- |
| `MissingProfile(ThemeProfile)` | profile | `theme profile `{profile}` has no configured source` |
| `Source { source, message, position }` | 源标识、适配器消息、可选位置 | `cannot read theme source `{source}`: {message}`，有位置时追加 ` at {position}` |
| `Roles(RoleReport)` | 角色检查报告 | 报告的 `Display` |
| `References(ReferenceReport)` | 引用残留检查报告 | 报告的 `Display` |
| `Token(TokenError)` | 原始 token 运行时错误 | `token prepare failed: {error}` |
| `Semantics(SemanticsReport)` | 语义检查报告 | 报告的 `Display` |
| `Contrast(ContrastReport)` | 对比度检查报告（含全部检查） | 报告的 `Display` |

`RoleReport` 的 `issues()` 返回排序后的 `RoleIssue`，`is_ok()`、`len()`、`is_empty()` 读取报告，`Display` 在有问题时为 `角色检查失败（{n} 项）` 后逐行 `  - {issue}`。`RoleIssue` 四种变体及 `Display`：

- `Missing { profile, key, scope }`：Profile 作用域为 `[{profile}] 必需配色角色 `{key}` 在 base 与 profile 合并后仍缺失`，Shared 作用域为 `[{profile}] 必需共享角色 `{key}` 在 base 与 profile 合并后缺失`；
- `NotDeclaredInProfile { profile, key }`：`[{profile}] 配色角色 `{key}` 没有在 profile 源里声明（每个 profile 必须各自完整声明全部颜色角色）`；
- `UnknownRole { source, profile, key, family }`：来源在共享源时显示 `shared:{source}`、在 profile 源时显示 `profile:{profile}`，消息为 `[{source}] 角色 `{key}` 不在 `{family}` 族清单里（未登记角色，或角色改名后的残留）；调色板等原料请放在非语义命名空间（如 `palette.*`）`；
- `ForbiddenKey { source, profile, key, reason }`：消息为 `[{source}] 键 `{key}` 不得写进 KV：{reason}`。

`ReferenceReport` 有 `checked()`（扫描过的引用出现次数，含顶层与嵌套引用）、`issues()`、`is_ok()`；通过时 `Display` 为 `引用残留检查通过（扫描 {n} 条引用）`，失败时为 `引用残留检查失败（扫描 {n} 条引用，{m} 项问题）` 后逐行 `  - {issue}`。唯一的 `ReferenceIssue::UnknownRoleTarget { key, target, path, source }` 的 `Display` 为 `` `{key}` 的 `{path}` 引用了 `{target}`，但它不是角色清单里的语义角色（源 {source}）；可能是角色改名后的残留，或引用了未登记的角色``。

`SemanticsReport` 与 `ContrastReport` 的字段与显示见 §7.3 与 §7.4。`RoleInventoryError` 的三个变体消息见 §7.1。

## 8. 和布局、阴影、排版的关系

- 布局只消费逻辑长度与约束，不解释颜色或主题模式；布局断点把 `layout.breakpoint.compact`（640dp）与 `layout.breakpoint.expanded`（1024dp）同 `UiScale::viewport_dp` 给出的有效 dp 视口比较，不只看窗口逻辑宽度。
- 阴影是复合值 token，不是度量刻度；它引用颜色与 `Length`/`SignedLength`，由 [elevation.md](elevation.md) 定义四个等级配方与配对关系。`Elevation` 的 `shadow` 是 `ShadowLayer` 列表（偏移与 spread 为 `SignedLength`，blur 为 `Length`，color 为颜色角色引用），`surface` 与可选 `border` 是颜色角色引用；主题语义检查按等级配对 `surface` 并限制阴影层数。
- 排版角色是复合值 token `TextStyle`，包含 `FontStack` 引用（`font.*`）、字号与行高（`Length`）、字重（`FontWeight`）与字距（`SignedLength`）；七个 `type.*` 的值与 `font.*` 回退链由 [typography.md](typography.md) 定义，排版层按 `FontStack` 逐字形回退并路由 emoji 呈现序列。
- 亮/暗主题只改变语义 token 的值，不改变间距、尺寸结构；同一布局在换主题后几何不变，换主题后焦点环、选中态与抬起面仍可辨识。主题准备要求对比度与语义配对在四个 profile 上成立；四 profile × 四缩放的截图/几何基线与对比度矩阵锁定几何不变、视觉映射与可辨识性（见 §10）。

## 9. 主题数据的落盘形态与实现结构

`themes/` 目录持有四份独立 profile 与一份共享 base，全部是受限 CSS 自定义属性方言：

- `themes/base.css` 恰好 64 条声明，等于 64 个共享角色：11 个 `space.*`、7 个 `size.*`、7 个 `radius.*`、3 个 `border.*`、7 个 `opacity.*`、5 个 `motion.duration.*`、4 个 `motion.easing.*`、4 个 `layer.*`、2 个 `layout.breakpoint.*`、3 个 `font.*`（`FontStack` 回退链）、7 个 `type.*`（`TextStyle`）与 4 个 `elevation.*`（`Elevation`）；base 不含任何 `color.*` 声明，也不含 `border.hairline`。
- `themes/light.css`、`themes/dark.css`、`themes/light-high.css`、`themes/dark-high.css` 各有恰好 42 条 `color.*` 声明，四个文件的键集互相一致且等于清单的 42 个颜色角色；颜色可以在同文件内用 `var()` 引用别的颜色角色（例如 `color.text.inverse`、`color.text.onaccent`、`color.text.danger`、`color.focus.ringoffset`），解析在合并后的整张表上进行。
- 共 50 个标量键（`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、`layout`）加 3 个字体角色、7 个排版角色与 4 个抬升角色共 64 个共享声明；`border.hairline` 由渲染适配层按 1 物理像素解释，不写进主题文件。

主题层 `gelv-theme` 的模块划分为 `profile`、`source`、`raw`（crate 内原始条目合并）、`role`、`reference`、`semantics`、`contrast`、`manifest`、`prepare`、`error` 与统一重导出的 `lib`；对外导出的主要类型为 `ThemeProfile`、`ColorMode`、`ContrastLevel`、`ThemeSource`、`ThemeBundle`、`PreparedTheme`、`ThemeCatalog`、`ThemeError`、`Role`、`RoleFamily`、`RoleKind`、`RoleScope`、`RoleInventory`、`RoleInventoryError`、`RoleIssue`、`RoleReport`、`ReferenceIssue`、`ReferenceReport`、`SemanticIssue`、`SemanticRule`、`SemanticsReport`、`ContrastPolicy`、`ContrastThresholds`、`ContrastCategory`、`ContrastBackground`、`ContrastCheck`、`ContrastReport`、`ContrastStatus`、`Srgb`、`ManifestValue`、`ManifestShadowLayer`、`PendingRole`、`TokenEntry` 与 `TokenManifest`。

`gelv_ui` 侧：`gelv_ui::tokens` 是 106 个 `Token<T>` 句柄的模块；`gelv_ui::theme` 的 `Theme` 封装 `ThemeProfile` 与 `Arc<ThemeSnapshot>`（根导出 `Theme`）；`gelv_ui::metrics` 的 `UiScale`（根导出 `UiScale`）承担缩放与取整；`Host` 与 `ViewHost` 接收显式 `Theme` 与应用缩放；`gelv_ui::color` 在 sRGB 编码值上实现同一 source-over 公式并用于绘制，主题层 `Srgb` 在对比度矩阵中计算相同合成（见 [color-surfaces.md](color-surfaces.md)）。

## 10. 测试与守卫

`gelv/theme/tests/` 的测试覆盖主题层的每一段准备流程：

- `prepare.rs` 覆盖组合主题的四个 profile、清单与 catalog 结构、JSON/TOML 准备等价、覆盖顺序、错误类型、额外登记角色、`prepare_all` 失败不返回部分目录、真实主题目录装配与 light 清单快照（`snapshots/prepare__manifest_light.snap`）；
- `roles.rs` 覆盖每个 profile 缺一个颜色角色时失败、共享角色缺失、只在 base 声明的颜色角色不算 profile 声明、改名残留、未登记角色、`border.hairline` 禁止键与调色板允许但不导出；
- `references.rs` 覆盖未登记目标引用（含不被 demand 的别名）、复合值与普通映射内的嵌套引用、旧驼峰名残留、合法角色与调色板引用计数、缺失目标/环/类型错误/字段错误/类型标签/字体栈与缺失源文件；
- `semantics.rs` 覆盖六条规则、顶层别名跟随、允许的变体（flat 带 border、非 flat 省略 border、阴影颜色使用已有颜色角色）、多条问题排序与显示；
- `contrast.rs` 覆盖默认门槛、四 profile 全矩阵通过、普通档与高对比差异、状态层 source-over 合成与 selected→hover/pressed 顺序、边框/焦点环/选区/强调/填充文字失败、半透明前景与填充合成以及禁用文字的默认豁免与收紧；
- `inventory.rs` 覆盖 106 个角色的完整列表、key/族/种类/作用域不变量、族名与根、种类类型名与转换器可用性、`try_with_extra` 的三种错误；
- `real_themes.rs` 覆盖真实主题无夹具或字体夹具时的准备；
- `m2_acceptance_real.rs` 独立核对真实四 profile 无夹具准备、106 个角色/12 族/42 色、base 64 条与 profile 42 条声明及键集对应；`m2_acceptance_values.rs` 从 §5.1–§5.5（35 项）、motion/overlays/layout-responsive 共抽取 50 项标量并与 `base.css`、快照、清单四方核对，同时核对七个排版角色、四级 elevation 配方、三条字体回退链与字体资产；`m2_acceptance_contrast.rs` 独立复算 265 项矩阵（Text 24、Emphasis 30、Border 18、FocusRing 38、StateText 120、FilledText 10、SelectionText 6、SelectionHighlight 6、DisabledText 13）、13 项豁免、门槛与高对比策略、禁用态口径与破坏颜色后的失败报告；`m2_acceptance_manifest.rs` 核对清单字段顺序、106 个 token 按 key 排序与唯一、每 token 值从快照独立重算、三类复合值形态、catalog 顺序与可复现性、调色板不外泄与额外登记角色流程；`m2_acceptance_failures.rs` 用改写真实主题文本覆盖 Roles、References、Token、Semantics、Source 与 MissingProfile 各条失败路径与报告排序；
- `m2_acceptance_values.rs` 直接读取 `theme-metrics.md` 的 `### 5.1 间距 space` 至 `### 5.5 opacity` 文本块并解析 `key = value` 行，因此这些标题与文本块同时是文档与主题数据的契约；`gelv/token/tests/m15_acceptance_docs.rs` 同样读取 `tokens.md` 的示例代码块与锚点。

与度量、缩放相关的测试在 `gelv/ui`：`src/metrics.rs` 的单元测试覆盖 100/125/150/200% 下多组 dp 的 `snap_len` 期望表、矩形四边分别取整、`border_px` 至少 1 物理像素、`hairline_px` 恒 1、`radius_px` 取整后夹半边长（含奇数像素、零尺寸与负半径）、物理↔逻辑往返、`recompute` 保留/覆盖应用缩放与非法输入；`tests/metrics_scale.rs` 覆盖缩放换算与真实几何；`tests/color_blending.rs` 在真实窗口验证 sRGB 编码值 source-over 的像素结果（四 profile 共 36 个探针）；`tests/screenshots.rs` 与 `gelv/gallery/tests/matrix_*.rs` 覆盖四 profile × 四有效缩放的截图/几何基线。

文档与导出的守卫是 `scripts/dev/check-docs.ps1`：它从 `gelv/theme/src/role.rs` 解析 106 个必需角色 key 并与 `gelv/ui/src/tokens.rs` 的 106 个句柄双向核对，要求每个 key 以完整字符串出现在设计文档中；同时核对 `gelv_ui` 与 `gelv_components` 的根导出名以反引号标识符出现在设计文档、`kernel-components.md` 的 26 个组件标题、设计文档与入口及索引文档（根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录）中的相对链接存在、设计/教程/过程记录三个索引各自覆盖全部文档，以及根 `README.md` 与 `docs/README.md` 的入口链接。`gelv/ui/src/tokens.rs` 的单测与 `gelv/components/tests/component_tokens.rs` 的组件令牌检查在多组件公开构造与四 profile 尺寸/圆角 token 解析层面覆盖角色可用性。

## 11. 相关文档

- token 的加载/预热、错误模型与不变量：[tokens.md](tokens.md)
- 颜色角色、状态层与对比度门槛的设计依据：[color-surfaces.md](color-surfaces.md)
- 度量如何进入布局：[box-model.md](box-model.md)、[layout-responsive.md](layout-responsive.md)
- 排版与动效的复合值：[typography.md](typography.md)、[motion.md](motion.md)
- 高度的视觉效果与配方：[elevation.md](elevation.md)
- 浮层层级与尺寸：[overlays.md](overlays.md)，[ui-foundation.md](ui-foundation.md)