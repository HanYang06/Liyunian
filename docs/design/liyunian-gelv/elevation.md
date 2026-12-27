# 阴影与抬升

相关文档：[color-surfaces.md](color-surfaces.md) · [box-model.md](box-model.md) · [overlays.md](overlays.md) · [motion.md](motion.md)

## 1. 它是什么

阴影与抬升定义格律如何用视觉方式表达“表面离底有多高”。它是一套语义等级、复合阴影 token 与绘制契约，不是几个美术阴影值。

它属于视觉基座，需要渲染器能力配合。它不负责：

- z 序、点击优先级、浮层管理（[overlays.md](overlays.md)）；
- 表面与文字的颜色语义（[color-surfaces.md](color-surfaces.md)）；
- 组件布局（阴影不参与布局与命中测试）。

**Elevation 是“看起来抬多高”；z 层是“谁盖住谁”。两者是不同的轴，绝不互相代替。**

## 2. 四个语义等级

v0 定义四个等级；它们由语义角色命名，不用像素、模糊值或组件名命名。

| 等级 token | 语义 | 典型表面 |
| --- | --- | --- |
| elevation.flat | 与底布同层，无外阴影 | 页面、普通面板、行内元素 |
| elevation.raised | 静态抬起，一层轻微分离 | 卡片、凸起面板 |
| elevation.overlay | 可交互浮层，浮在内容之上 | Menu、Popover、Select 列表、Tooltip |
| elevation.modal | 模态对话层，视觉与交互上的最高层 | Dialog、需要逐出背景的模态 |

Toast 使用 overlay 阴影但进入更高层；是否模态由 overlays 决定，不由阴影决定。若以后发现四级不够，先改设计文档和语义，不能临时多写一个数字级别。

一个 elevation token 是复合 token（`Elevation`，CSS 类型标签 `elevation`），包含：

- shadow：阴影层列表，每层是一个 `shadow-layer` 复合值（§3）；
- surface：配对的背景语义角色的引用（`color.bg.*`）；
- border：可选的边界语义角色的引用（`color.border.*`）；省略表示没有边界。

`surface`、`border` 必须是对颜色 token 的引用，不能内联色值；`shadow` 里的 `color` 也一样。配对的表面与边界由主题给出；它们是否属于 `color.bg.*` / `color.border.*` 语义组、以及与等级的正确配对（[color-surfaces.md](color-surfaces.md) §4），由主题检查负责，token 运行时保证引用存在并解析为颜色。Surface 组件选等级时一起应用背景、边界和阴影，不允许组件把 elevation.modal 的阴影与 color.bg.surface 的背景乱配。

## 3. 阴影配方

一个阴影配方由多个 `ShadowLayer` 组成。每层写成 `shadow-layer` 复合值，字段：

| 字段 | 含义 | 类型 |
| --- | --- | --- |
| offset_x | 水平偏移 | `SignedLength`，dp，可正可负 |
| offset_y | 垂直偏移 | `SignedLength`，dp，可正可负 |
| blur | 高斯模糊的标准差 sigma | `Length`，dp，>= 0 |
| spread | 模糊前把投影形状向外扩张（正）或向内收缩（负）的长度 | `SignedLength`，dp，可正可负 |
| color | 语义颜色 token 的引用，可含 alpha | `Color`，必须是引用；不写裸色值或 rgba |

`elevation.*` 的 `shadow` 字段是 `shadow-layer` 的列表：每项必须是 `shadow-layer` 复合值，或解析后为它的引用。完整的 CSS 方言与字段规则见 [tokens.md](tokens.md) §3.4 与 §3.7。规范写法（示意，不是最终数值）：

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

`elevation.*` 的字段在类型层校验：缺少 `shadow` 或 `surface`、未知字段、字段类型不符、`surface`/`border`/`color` 不是引用、列表项不是 `shadow-layer`、引用目标缺失或成环，都会在主题启用前失败，错误带 key 与字段路径（例如 `shadow[0].spread`）。`shadow` 可以是空列表（flat 没有阴影层）；`border` 省略表示没有边界。

- raised、overlay、modal 至少有“接触阴影 + 环境阴影”两层：一层紧贴表面给边缘，一层更软更宽给距离感。层数保持少而可控。
- flat 没有阴影层；它的结构靠背景/边框区分。
- v0 只做外阴影，不做内阴影、文字阴影或任意方向的投影工具。内侧凹陷用表面色与边界表达，或用以后新增的语义角色。
- 阴影颜色来自专门的 color.shadow.* 语义组（及现有语义引用），随主题变化。
- 不允许在组件里写自定义阴影、任意 blur 或叠加多个 elevation 来“更立体”。一个可见表面只用它所属的一个等级。

## 4. 亮度与主题

- **Light**：阴影用较低 alpha 的暖/冷灰黑色；边界保持轻；过渡要柔和，避免硬边灰块。
- **Dark**：阴影的可辨识度降低，不能作为唯一分离手段。抬起表面同时使用更亮的表面色和细描边，阴影保持克制；底色不用纯黑堆叠。
- **High contrast**：以明确的边框、更强文字与焦点环表达层级；阴影可减弱或只保留极少轮廓。等级语义不变，视觉配方可以变。
- 每个 profile 都完整定义四个等级；缺等级、字段缺失、字段类型不符或 shadow 层引用缺失都是主题失败。
- 主题只改值，不改等级名和组件代码。

## 5. 绘制契约

渲染适配器必须做到：

- 对任意圆角矩形绘制多层外阴影，支持偏移、高斯模糊 sigma、扩张/收缩、带 alpha 的颜色；
- 阴影画在 border box 外，不影响布局尺寸、滚动范围、焦点顺序与命中测试；
- 阴影本身不被自己的盒裁剪；但会被祖先的 clip 裁掉。要完整显示阴影的表面，父布局应留出空间或把它放进浮层；
- 表面自身的背景、边框与阴影在同一圆角几何上计算，不能出现圆角错位；子内容不被父级圆角裁剪，需要在圆角内呈现的填充内容由自身绘制相同的内圆角，或由上层遮罩处理（见 [box-model.md](box-model.md) §5）；祖先的矩形 clip 只按矩形边界裁掉越界部分；
- 在 100%–200% 缩放与跨 DPI 时按逻辑单位重算阴影，不能缩放已经栅格化的位图导致模糊/锯齿；
- 多阴影层的合成顺序与颜色合成遵守 color 文档的 sRGB source-over 约定；跨底座的截图回归要覆盖阴影区域；
- 允许对静态阴影做几何缓存以避免滚动时重算；但缓存键必须含大小、圆角、等级、缩放与主题。

**底座能力门槛**：底座稳定支持圆角矩形上的多层高斯外阴影（含偏移、sigma、正负 spread 与 alpha）、阴影自身的圆角与矩形裁剪，以及 100%–200% 缩放下的重算，才满足抬升的绘制要求。圆角内的子内容裁剪不是底座门槛：它由格律的圆角内容自担内圆角或遮罩负责。

## 6. 与交互、层级的关系

- 默认状态下，hover/pressed 不改 elevation 等级。按钮不会因为鼠标移上去就“浮起来”；如果组件确有层级变化，必须显式设计并遵循 motion 规则。
- 不把 elevation 当作模态状态的实现：Dialog 的模态性、遮罩、焦点陷阱、背景 inert 由 [overlays.md](overlays.md) 负责；elevation.modal 只是它的外观。
- 不把 z 层 token 塞进 elevation；也不根据阴影判断点击命中。
- 浮层使用 overlay 层（阴影）与 overlay 层（层级）两个不同角色；跨层时按语义配对，但机制各自独立。
- 提示/浮层被裁剪、遮挡时先检查层级与 z 顺序，不能用加阴影来“补存在感”。

## 7. 动效

- elevation 等级切换如要做过渡，使用 motion.token 的时长/曲线；必须能中断，并以最终等级为准。
- 大多数静态层级不需要动画。hover 加阴影、弹跳、弹簧阴影不进入基座。
- 阴影动画的成本与性能需遵守 engineering 文档的帧预算；在长列表滚动中不为每行重算动态阴影。

## 8. 验收

- 四个等级在所有主题 profile 下存在并解析；`shadow`、`surface`、`border` 字段合法；`surface` 与 `border` 引用对应主题里的颜色角色，阴影的 `color` 引用 `color.shadow.*` 等颜色角色。
- raised、overlay、modal 至少两层阴影；各层偏移与 `spread` 可为负但有限，`blur` 非负；颜色来自颜色 token 引用，没有裸色值或未知引用。
- 圆角、缩放 125%/150%/200%、裁剪父容器、滚动容器、嵌套浮层的阴影显示符合约定。
- 阴影不改变布局矩形、命中区域、Tab 顺序和滚动范围；clip 下不会出现假外溢。
- 圆角父容器里的填充子内容按自担内圆角或遮罩显示，不出现方形角从圆角容器漏出；阴影遵守自身圆角并被矩形祖先裁剪。
- 暗色/高对比主题下，抬起层级仍能靠表面色调与边界识别，不是只靠阴影。
- 亮/暗/高对比与 hover/pressed 的截图回归通过；达到字体与图形对比度要求（边框在必要时承担 3:1）。

## 9. 交接

- 颜色语义：[color-surfaces.md](color-surfaces.md)
- 圆角、裁剪与几何：[box-model.md](box-model.md)
- 浮层层序与焦点：[overlays.md](overlays.md)
- 抬升变化的动效约束：[motion.md](motion.md)
- 复合值写法、字段类型与错误路径：[tokens.md](tokens.md) §3.7
- 组件如何使用 elevation： [kernel-components.md](kernel-components.md)

## 10. 实现形态与当前边界

- 主题数据：`themes/base.css` 的四个 `elevation.*` 复合 token：`elevation.flat`（`shadow: []`、`surface: color.bg.canvas`、无 border）；`elevation.raised`（contact: offset_y 1dp/blur 2dp/spread 0dp + ambient: offset_y 4dp/blur 12dp/spread −2dp，`surface: color.bg.raised`、`border: color.border.subtle`）；`elevation.overlay`（contact: 2dp/4dp/0 + ambient: 8dp/24dp/−4dp，`surface: color.bg.overlay`、`border: color.border.subtle`）；`elevation.modal`（contact: 4dp/8dp/0 + ambient: 16dp/48dp/−8dp，`surface: color.bg.modal`、`border: color.border.subtle`）。阴影颜色只引用 `color.shadow.contact`/`color.shadow.ambient`（各 profile 以颜色 alpha 调整强度），四个 profile 共用几何配方。
- 解析与绘制：抬升解析封在 `gelv/ui` 私有 `elevation` 模块，`Box::elevation(Token<Elevation>)`/`Frame::elevation`/`Surface` 的等级选择同时写入配对背景、边界与阴影层；适配层把解析出的多层外阴影交给 GPUI `BoxShadow`（`blur_radius` 即高斯 σ，偏移/正负 spread 与带 alpha 颜色按 token 值，逻辑单位）；阴影画在 border box 外、遵守本盒圆角、不被本盒 clip 裁掉但会被祖先矩形 clip 裁掉，不参与布局、滚动范围、命中与语义。表面自身背景、边框与阴影使用同一圆角几何；子内容不因父圆角被裁剪（需圆角内容自担内圆角或由上层遮罩处理）。
- 对比度与主题：`color.bg.raised/overlay/modal` 与 `color.shadow.*` 由 `gelv/theme` 检查配对与对比度；高对比主题以更强边框/表面区分，阴影减弱由颜色 alpha 控制；`Surface` 组件按 flat/raised/overlay/modal 四档取配对 token，不单独拼装。
- 当前边界：`elevation` 不用于 z 层级；浮层遮挡与输入优先级由 `overlay`/`layer.*` 管理；阴影复杂场景（圆角/缩放/裁剪父容器/滚动容器/嵌套浮层）的像素回归与 16 张 Box/文本/抬升基线由 `gelv/ui` 测试与 lead 统一验证覆盖；`Frame`/`Box` 的 clip 仍是矩形（不切圆角）。

