# 阴影与抬升

相关文档：[color-surfaces.md](color-surfaces.md) · [box-model.md](box-model.md) · [overlays.md](overlays.md) · [motion.md](motion.md) · [tokens.md](tokens.md)

## 1. 它是什么

阴影与抬升定义格律如何用视觉方式表达「表面离底有多高」。它是一套语义等级、复合阴影 token 与绘制契约，不是几个美术阴影值。它属于视觉基座，需要渲染器能力配合。

它不负责 z 序、点击优先级与浮层管理（见 [overlays.md](overlays.md)），不负责表面与文字的颜色语义（见 [color-surfaces.md](color-surfaces.md)），也不负责组件布局：阴影不参与布局、命中测试与滚动范围。**Elevation 是「看起来抬多高」，z 层是「谁盖住谁」，两者是彼此独立的轴，不互相代替。**

## 2. 四个语义等级

四个等级由语义角色命名，不用像素、模糊值或组件名命名：

| 等级 token | 语义 | 典型表面 |
| --- | --- | --- |
| elevation.flat | 与底布同层，无外阴影 | 页面、普通面板、行内元素 |
| elevation.raised | 静态抬起，一层轻微分离 | 卡片、凸起面板 |
| elevation.overlay | 可交互浮层，浮在内容之上 | Menu、Popover、Select 列表、Tooltip、Toast 表面 |
| elevation.modal | 模态对话层，视觉与交互上的最高层 | Dialog、需要逐出背景的模态 |

Toast 使用 `elevation.overlay` 的阴影但进入更高的层；是否模态由 overlays 决定，不由阴影决定。等级集合是闭集；若需要更多层级，语义与文档先扩展，不在组件里临时写一个数字级别。

一个 elevation token 是复合 token（`gelv_token::Elevation`，CSS 类型标签 `elevation`），包含三个字段：`shadow`（`Vec<ShadowLayer>`，阴影层列表，每层是一个 `shadow-layer` 复合值，见 §3）、`surface`（配对的背景语义角色引用，解析后为 `Color`）、`border`（可选的边界语义角色引用，解析后为 `Option<Color>`；缺省表示没有边界）。`surface` 与 `border` 是对颜色 token 的引用，不能内联色值；`shadow[].color` 同样是颜色 token 引用。类型层（`gelv-token` 的 `TokenValue` 转换器）校验字段齐全性、未知字段、类型与引用形状；语义层（`gelv/theme` 的 `check_semantics`）校验角色配对与层数：

- `elevation.flat`、`elevation.raised`、`elevation.overlay`、`elevation.modal` 的 `surface` 分别引用 `color.bg.canvas`、`color.bg.raised`、`color.bg.overlay`、`color.bg.modal`；
- `border` 可以省略，存在时引用 `color.border.*` 角色（`elevation.flat` 可以让 `border` 省略或存在，其它等级不强制带边界）；
- `shadow[].color` 是已登记的 `color.*` 角色引用（`color.shadow.*` 优先，也接受其它已登记颜色语义角色）；
- `elevation.flat` 的阴影层数为 0，`elevation.raised`、`elevation.overlay`、`elevation.modal` 的阴影层数至少为 2（接触层 + 环境层）。

四个等级在每个 profile 中都存在（`RoleInventory::standard()` 里的 4 个抬升角色属于共享作用域，可在 `base` 声明），缺失、字段缺失、字段类型不符、引用缺失或成环都在主题启用前失败。配对由主题检查负责，token 运行时保证引用存在并解析为颜色。`Surface` 组件与 `Box::elevation`、`Frame::elevation` 选等级时一起应用背景、边界与阴影，不允许组件把 `elevation.modal` 的阴影与 `color.bg.surface` 的背景乱配。

`Box::elevation(Token<Elevation>)` 与 `Frame::elevation(Token<Elevation>)` 只接受四个等级 token。设置等级后，背景与边框颜色只来自等级配对，`.background` 与 `.border` 的**颜色**被忽略；等级带边界时，边框线宽优先取 `.border(color, width)` 的线宽 token，未配置时取 `border.1`（1dp）；`elevation.flat` 没有边界，线宽为 0，即使写了 `.border` 也不进入几何、不绘制边框。配对边框是真实的 Box 边框，按 Box 盒模型参与 padding 与 content 内缩，Hug 尺寸也按 Box 规则包含边框；`.elevation` 不改变 border box 的尺寸、位置、命中矩形、滚动范围与绘制顺序，阴影不进入布局几何（`LaidOutBox.geometry`）。同一个盒多次调用 `.elevation` 时最后一次生效；`flat` 的配对表面是 `color.bg.canvas`，放在 `BG_SURFACE` 父面上的 flat 子盒显示为无阴影、无边框的 canvas 表面。`Surface` 组件公开四个等级构造 `Surface::flat()`、`Surface::raised()`、`Surface::overlay()`、`Surface::modal()`，带 `padding(Token<Length>)`、`clip(bool)`、`width(SizeRule)`、`height(SizeRule)` 与 `child`，默认无内边距、不裁剪、Hug 尺寸；它展开为纵向 `Frame` 并应用配对等级。

## 3. 阴影配方

一个阴影配方由多个 `ShadowLayer` 组成，每层写成 `shadow-layer` 复合值，字段固定为：

| 字段 | 含义 | 类型 |
| --- | --- | --- |
| offset_x | 水平偏移 | `SignedLength`，dp，可正可负 |
| offset_y | 垂直偏移 | `SignedLength`，dp，可正可负 |
| blur | 高斯模糊的标准差 sigma | `Length`，dp，非负 |
| spread | 模糊前把投影形状向外扩张（正）或向内收缩（负）的长度 | `SignedLength`，dp，可正可负 |
| color | 语义颜色 token 的引用，可含 alpha | `Color`，引用而非裸色值或 rgba |

`elevation.*` 的 `shadow` 字段是 `shadow-layer` 的列表：每项是 `shadow-layer` 复合值、或解析后为它的引用。完整的 CSS 方言与字段规则见 [tokens.md](tokens.md) §3.4 与 §3.7。仓库规范主题的四个等级配方如下，几何在四个 profile 间共享：

| 等级 | 阴影层（offset_x, offset_y, sigma, spread, 颜色角色） | surface | border |
| --- | --- | --- | --- |
| elevation.flat | `[]` | `color.bg.canvas` | 无 |
| elevation.raised | `(0, 1, 2, 0, color.shadow.contact)`；`(0, 4, 12, -2, color.shadow.ambient)` | `color.bg.raised` | `color.border.subtle` |
| elevation.overlay | `(0, 2, 4, 0, color.shadow.contact)`；`(0, 8, 24, -4, color.shadow.ambient)` | `color.bg.overlay` | `color.border.subtle` |
| elevation.modal | `(0, 4, 8, 0, color.shadow.contact)`；`(0, 16, 48, -8, color.shadow.ambient)` | `color.bg.modal` | `color.border.subtle` |

配方中的两个层按「接触层 → 环境层」排列：contact 紧贴表面定出轮廓，ambient 更软更宽给出距离感；接触层在前、环境层在后，列表顺序就是绘制顺序（后列出的层叠在上面）。等级几何按倍数关系组织：overlay 是 raised 的 2 倍、modal 是 raised 的 4 倍；偏移只在垂直方向，模糊约为对应偏移的 3 倍，环境层用负 spread 收住扩散边缘。明暗与高对比差异只由各 profile 的 `color.shadow.*` alpha 承担，几何不随 profile 改变（light 的 contact 为 `#1f1c1666`、ambient 为 `#1f1c1424`；dark 为 `#00000080`、`#0000002e`；light-high 为 `#0000004d`、`#0000001a`；dark-high 为 `#00000059`、`#0000001f`）。

主题里的规范写法（示意，不是最终数值）：与上表数值一致。

~~~css
:root {
    --elevation-raised: elevation(
        shadow: [
            shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)),
            shadow-layer(offset_x: 0dp, offset_y: 4dp, blur: 12dp, spread: -2dp, color: var(--color-shadow-ambient))
        ],
        surface: var(--color-bg-raised),
        border: var(--color-border-subtle)
    );
    --elevation-flat: elevation(
        shadow: [],
        surface: var(--color-bg-canvas)
    );
}
~~~

JSON/TOML 的等价写法用 `$type` 与 `$ref`：

~~~json
{
  "elevation": {
    "raised": {
      "$type": "elevation",
      "shadow": [
        { "$type": "shadow-layer", "offset_x": "0dp", "offset_y": "1dp", "blur": "2dp", "spread": "0dp", "color": { "$ref": "color.shadow.contact" } },
        { "$type": "shadow-layer", "offset_x": "0dp", "offset_y": "4dp", "blur": "12dp", "spread": "-2dp", "color": { "$ref": "color.shadow.ambient" } }
      ],
      "surface": { "$ref": "color.bg.raised" },
      "border": { "$ref": "color.border.subtle" }
    }
  }
}
~~~

`elevation.*` 的字段在类型层与语义层校验：缺少 `shadow` 或 `surface`、未知字段、字段类型不符、`surface`/`border`/`color` 不是引用、列表项不是 `shadow-layer`、引用目标缺失或成环，都在主题启用前失败，错误带 key 与字段路径（例如 `shadow[0].spread`）。类型转换的错误文本形如「expected a `elevation` value, got ...」「missing required field `shadow`」「unknown field `...`」「expected a `shadow-layer` value, got ...」；语义规则错误由 `SemanticsReport` 与 `SemanticIssue` 报告，带 `SemanticRule` 名称（`elevation-surface-pairing`、`elevation-border-role`、`shadow-color-role`、`flat-shadow-layers`、`minimum-shadow-layers`）与字段路径（`surface`、`border`、`shadow[i].color`、`shadow`）。`shadow` 可以是空列表（flat 没有阴影层）；`border` 省略表示没有边界。

阴影配方还有以下设计性质：`elevation.raised`、`elevation.overlay`、`elevation.modal` 至少有「接触阴影 + 环境阴影」两层，一层紧贴表面给出边缘，一层更软更宽给出距离感，层数少而可控；`elevation.flat` 没有阴影层，结构靠背景与边界区分；基座只做外阴影，不做内阴影、文字阴影或任意方向的投影工具，内侧凹陷用表面色与边界表达或由新增语义角色承担；阴影颜色来自专门的 `color.shadow.*` 语义组（以及已登记的颜色语义引用），随主题变化；组件里不写自定义阴影、任意 blur 或叠加多个 elevation 来表达更立体，一个可见表面只用它所属的一个等级。

## 4. 亮度与主题

亮色主题的阴影用较低 alpha 的暖或冷灰黑色；边界保持轻；过渡柔和，避免硬边灰块。暗色主题里阴影的可辨识度降低，不能作为唯一的分离手段；抬起表面同时使用更亮的表面色与细描边，阴影保持克制，底色不用纯黑堆叠。高对比主题用明确的边框、更强的文字与焦点环表达层级，阴影可以减弱或只保留极少轮廓；等级语义不变，视觉配方随 profile 变化（规范的 `light-high` 与 `dark-high` 以更低的阴影 alpha 与更强的 `color.border.*` 实现）。每个 profile 完整定义四个等级；缺等级、字段缺失、字段类型不符或阴影层引用缺失都是主题失败。主题只改值，不改等级名与组件代码。

## 5. 绘制契约

渲染适配器对任意圆角矩形绘制多层外阴影，支持偏移、高斯模糊 sigma、扩张与收缩、带 alpha 的颜色；阴影画在 border box 外，不影响布局尺寸、滚动范围、焦点顺序与命中测试。阴影本身不被自己的盒裁剪，但会被祖先的 clip 裁掉；要完整显示阴影的表面，由父布局留出空间或把它放进浮层。表面自身的背景、边框与阴影在同一圆角几何上计算，不出现圆角错位；子内容不被父级圆角裁剪，需要在圆角内呈现的填充内容由自身绘制相同的内圆角或由上层遮罩处理（见 [box-model.md](box-model.md) §5），祖先的矩形 clip 只按矩形边界裁掉越界部分。在 100%–200% 缩放与跨 DPI 时，阴影按逻辑单位重算，不缩放已经栅格化的位图导致模糊或锯齿。多阴影层的合成顺序与颜色合成遵守 [color-surfaces.md](color-surfaces.md) §2 的 sRGB source-over 约定；跨底座的截图回归覆盖阴影区域。静态阴影可以按几何缓存以避免滚动时重算，缓存键包含大小、圆角、等级、缩放与主题；实现也可以每次按逻辑单位重算而不缓存。

**底座能力门槛**：底座稳定支持圆角矩形上的多层高斯外阴影（含偏移、sigma、正负 spread 与 alpha）、阴影自身的圆角与矩形裁剪，以及 100%–200% 缩放下的重算，才满足抬升的绘制要求。圆角内的子内容裁剪不是底座门槛：它由格律的圆角内容自担内圆角或遮罩负责。

适配层落在 GPUI 0.3.0 的 D3D11 路径上。GPUI 的 `BoxShadow` 把 `blur_radius` 直接作为高斯模糊的标准差 sigma 传给着色器（不做 CSS `box-shadow` 的 2σ 换算），`spread_radius` 可正可负，偏移与 spread 是窗口逻辑像素；绘制时 GPUI 把阴影长度与圆角乘以窗口缩放因子。格律的 `elevation::resolve(snapshot, token)` 把已预热快照里的 `Elevation` 转成 crate 私有的 `ResolvedElevation { shadow: Vec<ShadowLayerSpec>, surface: Srgb, border: Option<Srgb> }`；`ShadowLayerSpec` 保存 `offset_x`、`offset_y`、`blur`、`spread`（dp）与带 alpha 的 `Srgb` 颜色。token 转换层已拒绝非有限长度与负 `blur`，解析层再做防御性清洗：非有限的偏移、sigma、spread 归 0，负 sigma 夹到 0，负偏移与负 spread 保留；颜色越界以带角色 key 的 panic 报出，不静默夹取。长度换算由 `shadow_logical_px(dp, app_scale)` 完成：`dp × app_scale`，其中 `app_scale = UiScale.effective / 系统 DPI`；GPUI 再乘系统 DPI 还原为 `dp × UiScale.effective`，所以偏移、sigma 与 spread 在 100%–200% 缩放下按逻辑单位重算，不吸附物理像素。`Box::elevation` 的解析结果在排布阶段写入 `BoxPaint.elevation`（`arrange_box` 解析一次），背景与边框颜色只从这一个结果取；elevation 盒的 `BoxPaint.background` 与 `border_color` 为 `None`，阴影列表不进入几何。

浮层表面同样走等级配对：Dialog 表面取 `elevation.modal`，Popup、Tooltip 与 Toast 表面取 `elevation.overlay`，以 `border.1` 作为配对边界线宽，Popup、Modal 与 Toast 用 12dp 圆角、Tooltip 用 6dp 圆角（取 `radius.5` 与 `radius.3` 的规范值，适配层以常量给出）；配对表面、边框与外阴影都经 `elevation::resolve` 与同一物理像素口径绘制，文本与内容在表面内按各自内边距排布。

## 6. 与交互、层级的关系

默认状态下 hover 与 pressed 不改 elevation 等级；按钮不因为指针移上去就浮起。如果组件确实有层级变化，那是一个显式设计并遵循 [motion.md](motion.md) 的过渡规则。elevation 不是模态状态的实现：Dialog 的模态性、遮罩、焦点陷阱与背景 inert 由 [overlays.md](overlays.md) 负责，`elevation.modal` 只是它的外观。z 层 token 不塞进 elevation，点击命中也不根据阴影判断。浮层使用 overlay 等级（阴影）与 overlay 层（层级）两个不同角色；跨层时按语义配对，两套机制各自独立。提示或浮层被裁剪、遮挡时先检查层级与 z 顺序，不用加阴影来补存在感。

## 7. 动效

elevation 等级切换如果要过渡，使用 [motion.md](motion.md) 的时长与曲线，能中断并以最终等级为准。大多数静态层级不需要动画；hover 加阴影、弹跳与弹簧阴影不进入基座。阴影动画的成本与性能遵守 [engineering-foundation.md](engineering-foundation.md) 的帧预算；在长列表滚动中不为每行重算动态阴影。实现里四个等级只在布局与绘制时按 token 解析，没有为等级切换建立动画轨道；阴影几何没有单独的缓存，每次随盒元素按逻辑单位重算。

## 8. 不变量

- 四个等级在所有主题 profile 下存在并解析；`shadow`、`surface`、`border` 字段合法；`surface` 与 `border` 引用对应主题里的颜色角色，阴影的 `color` 引用已登记的颜色角色。
- `elevation.raised`、`elevation.overlay`、`elevation.modal` 至少两层阴影；层偏移与 `spread` 可负但有限，`blur` 非负；颜色来自颜色 token 引用，没有裸色值或未知引用。
- 阴影不改变布局矩形、命中区域、Tab 顺序与滚动范围；圆角父容器里的填充子内容按自担内圆角或遮罩显示，不出现方形角从圆角容器漏出；阴影遵守自身圆角并被祖先的矩形裁剪约束。
- 暗色与高对比主题下，抬起层级仍能靠表面色调与边界识别，不只靠阴影；亮、暗、高对比与 hover/pressed 的表面组合满足对比度要求，边框在承担图形对比度时达到 3:1（高对比 4.5:1）。
- 阴影层的列表顺序是绘制顺序，层合成遵守 sRGB source-over；缩放按逻辑单位重算。
- 配对表面、边界与阴影来自同一个等级 token，组件不能只取阴影而换用别的表面或边界颜色。

## 9. 相关契约

- 颜色语义：[color-surfaces.md](color-surfaces.md)
- 圆角、裁剪与几何：[box-model.md](box-model.md)
- 浮层层序与焦点：[overlays.md](overlays.md)
- 抬升变化的动效约束：[motion.md](motion.md)
- 复合值写法、字段类型与错误路径：[tokens.md](tokens.md)
- 组件如何使用 elevation：[kernel-components.md](kernel-components.md)

## 10. 实现形态

主题数据在 `themes/base.css` 的四个 `elevation.*` 复合 token 里，配方与 §3 的表格一致；`color.shadow.contact` 与 `color.shadow.ambient` 在各 profile 以不同 alpha 定义，几何配方共用。抬升解析封在 `gelv/ui/src/elevation.rs` 的 crate 私有模块（`mod elevation`）：`resolve(snapshot: &ThemeSnapshot, token: Token<Elevation>) -> ResolvedElevation`、`ShadowLayerSpec::sanitized` 与 `shadow_logical_px(dp, app_scale)` 都不公开；`api_surface.rs` 的 `elevation_layer_stays_crate_private` 核对它不在公共文件清单里、没有 GPUI 标识符、不会被公开导入。`tests/ui/fail_elevation_private.rs` 证明 `gelv_ui::elevation` 不可导入，`tests/ui/fail_raw_elevation.rs` 证明 `.elevation(2.0)` 这类裸值不被接受，`pass_box_public_api.rs` 覆盖四个等级 token 的调用形状。`Surface` 组件的 `SurfaceLevel` 是 crate 私有枚举，公开面是四个等级构造函数。

绘制接线在 `gelv/ui/src/adapter/paint.rs`：`ResolvedElevation` 的阴影层映射为 GPUI `BoxShadow`（`blur_radius` 为 sigma 逻辑像素，`spread_radius` 为带符号 spread 逻辑像素，偏移同源，颜色经 `to_hsla` 转换），层顺序保持 token 列表顺序；阴影加在盒元素上，盒元素画在 `overflow_hidden` 子项包装器之外，因此本盒 `clip(true)` 只裁子项、不裁自己的阴影，祖先的 `overflow_hidden` 包装器把带阴影的子盒元素包在里面，阴影越界部分被矩形遮罩裁掉；元素背景、边框、阴影与圆角共用同一个 `radius_px`（先按物理像素取整，再夹到 `min(宽, 高) / 2`）。浮层表面与阴影由 `gelv/ui/src/adapter/overlays.rs` 的 `surface_div` 按 `elevation.modal` 或 `elevation.overlay` 解析并绘制。

像素与几何验证在 `tests/elevation.rs`：四个 profile × 四个有效 `UiScale`（100%、125%、150%、200%）共 16 个用例，各与 `tests/baselines/elevation/screenshots/` 下的 1600×1000 截图基线比对并做像素探针——flat 无阴影无边框且配对 canvas；raised/overlay/modal 的配对表面与边界、至少 1 物理像素的边框、圆角像素与圆角外角；盒下方 0、1、2、4dp 至少一处严格暗于 canvas；阴影不受自身 clip 裁掉但受祖先矩形 clip 裁剪；配对覆盖卡片的背景与边框颜色由等级覆盖而显式 2dp 线宽生效；light 与 light-high 的 12dp 阴影深度跨四档缩放一致。同文件的纯几何测试证明加不加 elevation 的 border box、命中矩形一致，配对边框按盒模型参与内缩与 Hug 尺寸。`src/elevation.rs` 的 3 个单元测试覆盖四个 profile 的四级配方解析与配对颜色、防御性清洗、跨缩放逻辑像素换算；阴影与半透明合成路径的 sRGB 正确性由 `tests/color_blending.rs` 的像素探针覆盖。

实现的边界：基座只做外阴影，不做内阴影、文字阴影或自定义阴影 API；`Frame` 与 `Box` 的 clip 是矩形，不随圆角裁剪子内容（圆角内容自担内圆角或由上层遮罩）；没有跨底座的像素对照与跨机器容差矩阵，基线固定在 Windows + GPUI 0.3.0 D3D11 环境（`tests/baselines/elevation/README.md` 记录更新与审阅流程）；高斯阴影渐变区域没有解析的逐像素期望值，像素探针测的是可见性、相对深度、配对颜色、裁剪与缩放一致性；阴影几何没有单独缓存。
