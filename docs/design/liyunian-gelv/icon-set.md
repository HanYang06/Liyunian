# 图标集

相关文档：[kernel-components.md](kernel-components.md) · [theme-metrics.md](theme-metrics.md) · [accessibility.md](accessibility.md) · [component-api.md](component-api.md) · [color-surfaces.md](color-surfaces.md) · [image-assets.md](image-assets.md)

## 1. 它是什么

格律的图标集是一套闭集的单色矢量符号。每个图标以一个语义名字引用，几何画在同一张 24×24 网格上，由 Icon 展示，由 IconButton 构成无文字的动作按钮，也出现在 Button、字段和其他组件的图标槽里。

图标是系统词汇，不是页面资源。页面只能从生成的闭集名字里选择，不能传 SVG、路径数据、图片或在运行时注册新图标。扩充图标集是图标资产与登记项的扩充，不是样式入口。图标集不包含品牌标识、应用图标、插画、头像或位图；位图与静态矢量插图由 [image-assets.md](image-assets.md) 约束，emoji 不作为系统图标使用。

## 2. 网格、描边与光学对齐

每个图标以 24×24 的图标单位网格为基准，原点在左上，横轴向右、纵轴向下。四周各留 2 单位安全边距，可绘制的内容区是居中的 20×20。关键线形状以画布中心 (12, 12) 为中心，数字指描边外缘的可见范围：正方形 18×18，圆形直径 20，竖长方形 16×20，横长方形 20×16。圆形直径每侧比正方形宽 1 单位，是刻意的光学补偿；圆形与曲线在同样外接尺寸下看起来比直边图形小，关键线按视觉重量而不是外接矩形取齐。

主描边宽 2 个图标单位，居中于路径，端点为圆头，连接为圆角。横平竖直的主干中心线落在整数坐标上，使 24dp 档的描边边缘落在整像素；细节线与主描边同宽。小面积实心只用于点状细节（直径 3–4 单位的圆点或端点），大面积轮廓使用描边，避免描边图标与实心图标混在一起时视觉重量失衡。图标不使用渐变、阴影、多层不透明度、多色、嵌入文字或位图；相邻描边之间至少留出一个描边宽度的间隙，更细的间隙在 16dp 下会糊成一片。

光学对齐按墨迹的视觉重心处理，而不是按外接矩形的中点。不对称图形在源几何里做补偿，例如向右的播放三角形整体右移约 1 单位以抵消重心偏左；补偿是图标源数据的一部分，不在运行时按尺寸档再挪动。图标的外接范围统一居中于 24×24 画布，不因某一档尺寸改变中心，也不因所在控件的文字基线单独平移。

图标从 24 单位网格等比缩放到目标尺寸，不单独为某个尺寸重画。16dp 档的有效描边约为 1.33dp，20dp 档约 1.67dp，24dp 档为 2dp；绘制时描边不细于 1 个物理像素，边缘可按设备像素取整，但不预先栅格化成位图再拉伸。UI 缩放或 DPI 改变时重新以矢量绘制。网格、描边与关键线是图标资产的几何常数，随图标数据生成，不进入主题 token；运行时尺寸只由 `size.icon.*` 决定。

## 3. 尺寸档与布局

图标只有三个尺寸档，来自度量 token：

| 档位 | token | 初值 |
| --- | --- | --- |
| 小 | `size.icon.sm` | 16dp |
| 中 | `size.icon.md` | 20dp |
| 大 | `size.icon.lg` | 24dp |

Icon 单独使用时的布局盒是这个尺寸的正方形，默认取中档；调用方可以在三档中选择，不能传像素值。`IconSize` 是 `#[non_exhaustive]` 闭集（`Sm`/`Md`/`Lg`，`ALL`、`token()` 映射到 `size.icon.*`、`dp(&Theme)` 从主题快照解析）。控件里的图标槽由宿主控件的尺寸档唯一决定：`ControlSize` 的 Sm、Md、Lg 分别对应 `size.icon.sm`、`size.icon.md`、`size.icon.lg`。Button、IconButton 与字段的图标槽不另外暴露图标尺寸，不允许在大按钮里塞小图标或反过来。

IconButton 的命中区是边长为对应 `size.control.*`（sm 28dp、md 32dp、lg 40dp）的正方形，默认 Hug，图标在其中居中；需要更宽时由父布局约束或 Fill 决定。命中区不小于 `size.hit.min`，视觉图形本身永远不会决定命中范围。Icon 自身不可聚焦、没有命中区；需要点击时必须由 IconButton 或其它公开控件承载，不能给 Icon 挂点击事件。

## 4. 名称与图标词表

图标名使用小写 ASCII 与连字符，例如 chevron-down。名字描述一般概念而不是某个页面的动作：关闭、清除输入、关闭通知共用 close；动作语义由所在按钮的可访问名称和提示文本给出。一个名字对应一个图形，一个图形只登记一个名字，同一图形在不同语境里不重复登记别名。方向与镜像在源几何里维护成独立名字，例如 chevron-left 与 chevron-right；运行时没有旋转、翻转或按书写方向自动镜像的参数。

图标名经生成成为闭集，页面看到的是由名字映射出的枚举式标识（如 `Icon::Close`）。`gelv_ui::Icon` 是 14 个 v0 名字的枚举（`ALL`、`index()`、`name()`、`from_name(&str)`，按稳定顺序声明）；`gelv_components` 把它重导出为 `IconName`，`Icon` 组件以关联常量提供 `Icon::Close` 等 14 个名字。名字一经发布，含义不随造型微调而改变；删除或改名按公开 API 的弃用周期处理。缺少某个名字是构建期错误，不在运行时静默回退到占位图或空白。

v0 的起点词表覆盖内核组件直接需要的含义：

| 名字 | 含义 | 典型消费者 |
| --- | --- | --- |
| `check` | 勾选、已选中 | Checkbox、Listbox 选中标记 |
| `minus` | 部分选中、移除 | Checkbox 的 indeterminate 状态 |
| `close` | 关闭、清除、取消 | Dialog、TextField 清除动作、Toast 关闭、IconButton |
| `search` | 搜索 | IconButton、搜索入口 |
| `plus` | 添加、增加 | Button、列表操作 |
| `more-horizontal` | 更多操作 | Menu 的触发按钮 |
| `chevron-down`、`chevron-up`、`chevron-left`、`chevron-right` | 展开、折叠与方向 | Select、Menu 触发、滚动与导航按钮 |
| `info` | 信息提示 | Toast 的 info tone、独立信息图标 |
| `success` | 成功、已完成 | Toast 的 success tone |
| `warning` | 警告 | Toast 的 warning tone、表单与提示 |
| `error` | 错误、失败 | Toast 的 danger tone、字段错误图标、Image 失败占位 |

起点词表是 v0 内核组件需要的最小集合，不是永久封闭的产品词表。产品需要新图标时按同一网格与命名规则补充，进入统一的图标集登记，不在页面里用 emoji、字符、内联 SVG 或图片拼出近似图形。

## 5. 来源、许可与生成

每个图标在工作树里有一份 24×24 画布的矢量源与一条登记项，登记项记录名字、含义、来源与许可。矢量源只使用形状、路径、圆、矩形与描边属性，可以是受限的 SVG 形状子集或等价的路径数据；它不带样式表、滤镜、位图、文字、事件、外部引用与运行时变换。

图标资产是专为理与念绘制的原创作品，与仓库采用同一许可发布。引入第三方图标时逐条保留原许可与署名，记录来源和所做修改；许可不兼容或来源不明的图标不进入图标集。许可声明随资产目录一起保留，生成表与运行时拿到的是同一个名字集合。

运行用的图标表在构建期由矢量源生成：把每个图标编译成规范化的几何数据，把名字收进闭集清单，并核对画布范围、关键线、描边、名字格式与唯一性。生成物是只读的，不手改；构建不联网、不调用第三方在线服务。运行时与页面不解析 SVG、不读图标文件、不联网取图标；图标资源缺失是构建失败，不是界面上的加载状态。

格律的实现是 `gelv/ui/build.rs` 与共享生成器 `icon_gen.rs`：构建期读取 `assets/icons/src/<name>.svg` 与登记表，编译为 `ICON_GEOMETRIES`（经 `OUT_DIR/icon_table.rs` 引入的 14 项只读表），校验受限 SVG 子集（仅形状/路径/圆/矩形与描边属性，无样式、脚本、事件、滤镜、位图、文字、外部引用）、内容区（20×20，边距 2）、主描边 2 与关键线、名字与登记项一一对应、唯一性与顺序；失败使构建失败。公开只读入口是 `icons::icon_geometry(Icon) -> &'static IconGeometry`（`IconGeometry { icon, shapes: &'static [IconShape], ink_bounds: IconInkBounds }`；`IconShape` 为 `StrokePath(&[IconPathCommand])`/`StrokeCircle`/`FilledCircle`；`IconPathCommand` 为 `MoveTo`/`LineTo`/`Close`；几何常量为 `ICON_CANVAS = 24.0`、`ICON_CONTENT_MIN = 2.0`、`ICON_CONTENT_MAX = 22.0`、`ICON_STROKE_WIDTH = 2.0`、`ICON_CENTER = (12.0, 12.0)`）。

## 6. Icon 与 IconButton 如何消费

Icon 的构造只接受图标名；可调项是尺寸档与语义 tone。tone 缺省继承所在控件的文字语义 tone；独立使用时显式传入语义 tone。颜色只从 `color.text.*` 等语义角色取得，不接收裸颜色。Icon 没有事件、不可聚焦，状态中也没有 hover、pressed、selected 或 loading；需要这些状态的是按钮。

Icon 默认是装饰性的，对辅助技术隐藏。当图标单独承担信息（旁边没有等价文字，也不是按钮的一部分）时，所在组件必须为它提供显式可访问名称，此时它按 Image 角色与名称暴露；图标登记名本身不自动成为可访问名称，读屏不应把 warning 读成英文词。放进 Button、IconButton、字段图标槽的图标一律装饰性；名称由按钮的可见文本或 IconButton 的名称提供。

实现上，Icon 组件（非泛型 `gelv_components::Icon`）展开为低层原语 `gelv_ui::icons::IconGlyph`：`IconGlyph::new(icon)` 默认 `IconSize::Md`、`TextTone::Primary`、装饰性；`.size()`/`.tone()`/`.decorative(false)`/`.accessible_name(impl Into<AccessibleName>)`（设置名称同时标记为非装饰性）。`Icon::new(name)`/`.size()`/`.tone()`/`.accessible_name()` 转发到它；`Icon` 的 `tone` 可来自所在控件内容闭包对 `InteractionState` 的选择（例如 `Pressable` 内容闭包在 hover/pressed 时换语义 tone），因此图标的最终颜色随闭包重求值更新。

运行时 lowering 把 `IconGlyph` 降为尺寸档占位槽（`size.icon.*` 的正方形，参与 Box 布局与祖先裁剪），布局后按最终 tone 解析 `color.text.*` 颜色记录绘制项：适配层（crate 私有 `adapter::icon`）在 `IconGlyph` 的最终 border box 内以矢量路径重画 14 个图标的生成几何（缩放比例按当前 UiScale/设备像素，不栅格化缓存、不解析 SVG），受祖先/自身 `effective_clip` 的矩形裁剪；`IconGlyph` 参与 `IconPaintItem` 绘制并在每个主题/缩放/尺寸档下保持清晰。光标 `hover`/`pressed`/`selected`/`disabled`/`loading` 状态属于承载控件：`Button`/`IconButton` 的图标 tone 只随 `disabled` 变为 `TextTone::Disabled`（其余状态色由状态层叠画），内容闭包自行选 tone 的 `Pressable`/`IconGlyph` 场景随闭包重求值。

IconButton 必须接收一个非空的可访问名称，例如 `IconButton::new(Icon::Close, "关闭")`。图标名只决定图形，不决定名称；工具提示可以补充说明，但不能代替名称。缺少名称是构造期或校验期的错误，不能静默发布一个匿名按钮。IconButton 的变体、尺寸档、状态与键盘行为与 Button 完全相同：Enter 激活、Space 按下并在内部释放时激活、disabled 或 loading 不激活，loading 保持边长不变并暴露忙碌状态；图标在 loading 时由按钮的忙态原语替代显示，不旋转图标本身。指针在命中区内按下并释放激活，拖出后释放取消，行为与 Button 相同；键盘焦点与指针操作都只作用在 IconButton 上。图标在按钮中居中，不拉伸、不裁掉 20×20 内容区；禁用使用 `color.text.disabled` 等语义角色，不用整体降透明度代替。

字段、Button、Menu 的图标槽沿用同一规则：槽位里的图标由控件尺寸决定、装饰性隐藏、tone 由控件状态决定；槽位位置与间距由控件布局决定，不由图标自带边距。

## 7. 无障碍

装饰性图标保持在语义树之外，包括按钮内图标、状态图标、错误提示图标与图标槽；信息性图标以 `Role::Image` 和显式 `IconGlyph::accessible_name` 暴露（名称不从图标登记名推断；无动作、不可聚焦，bounds 为最终 border box 的物理像素；自动语义 id 以 `window/` 开头，显式 `semantic_id` 参与作用域前缀）。`decorative(false)` 而未给名称是 `IconGlyph` 的静态校验错误（诊断文本含 `IconGlyph` 与 `accessible_name`）；装饰性图标即使被外层 `semantic_id` 包装也不产生语义节点。图标按钮的名称完整表达动作及其对象，例如“关闭通知”而不是“关闭图标”。状态图标与文本一起出现，文案本身表达含义，颜色和图标都不是唯一线索；高对比主题下图标颜色与相邻背景达到必要图形 3:1、高对比 4.5:1 的对比度（见 [color-surfaces.md](color-surfaces.md)）。

焦点环属于承载图标的控件，由焦点子系统绘制，不随图标几何缩放或被图标裁剪；图标按钮的命中区不小于 `size.hit.min`。减少动态效果下图标保持静态，按钮忙态用静态可见的加载表达；图标不参与任何必须靠动画才能理解的状态。100%–200% 缩放下图标边缘清晰、光学中心不漂移，200% 时仍落在独立的布局盒内。

## 8. 边界

- 图标集不是 Image：它不加载位图、不走解码与缓存管线、不因主题切换而重新加载；Image 不负责系统图标。
- emoji、字符、应用图标、品牌标识、插画与照片不属于图标集；需要它们的界面走 Image 或产品组件。
- v0 只有一种描边样式，没有实心、双色或动画变体；这些若将来需要，是图标集规格的扩充，不是 Icon 的变体参数。
- Icon 不是按钮、不可点击；可点击图标必须用 IconButton，不能绕过命中区与焦点规则。
- 页面不能提供图标路径、注册名字、选择描边粗细或叠颜色；缺图标时扩充图标集，不在页面拼装。
- 图标登记名不表达业务语义；把 mail 图标用于“收件箱”按钮时，业务含义由按钮名称承担。
- 当前实现中，图标的绘制裁剪沿祖先/自身的有效矩形 clip（与 Box 的裁剪一致，不切圆角）；`Button`/`IconButton` 的图标 tone 不随 hover/pressed 变化（按控件状态层叠画），信息性图标的语义已入树但真实 UIA/读屏输出仍待人工门禁；`IconGlyph` 在浮层内容中同样按 `overlay:<key>` 前缀解析、绘制并产生语义记录（仅内容 live 时）。

## 9. 不变量

- 所有名字来自生成的闭集；一个名字对应一个 24×24 网格上的源图形，运行时无缺省占位图。
- 几何常数只存在于图标源与生成物中，运行时尺寸只取 `size.icon.*`，颜色只取语义 tone。
- 装饰性隐藏、信息性命名、图标按钮命名；图标登记名不进入可访问名称。
- 命中区属于控件而不是图形；焦点环属于控件；loading、disabled、hover、pressed 状态属于控件。
- 图标不能是状态或动作的唯一线索；颜色、形状、文字共同表达。

## 10. 验收

- 起点词表与之后登记的全部图标都能以 Icon 在 16、20、24dp 三档、100%–200% 缩放和四个主题下绘制，无缺名、无裁切、无模糊拉伸；关键线中心、光学中心与描边宽度由几何快照核对。
- IconButton 在 default、hover、pressed、focus-visible、disabled、loading 下覆盖四个主题；命中区为对应控件边长的正方形且不小于 `size.hit.min`；Enter 与 Space 行为、重复触发阻止、禁用不触发和焦点环完整可见均通过。
- 没有名称的 IconButton 在构造或校验阶段失败；图标在无障碍树中不作为可聚焦节点出现；信息性 Icon 有显式名称，装饰性 Icon 与按钮内图标不出现语义节点。
- Button 与字段图标槽的图标尺寸随控件尺寸档映射，不出现调用方单独指定的图标尺寸；图标颜色随语义 tone 与状态变化，不出现裸颜色。
- 图标集校验能发现越出画布、描边或关键线不符、名字重复或格式错误、登记项缺失、生成物与源不一致；图标资产来源与许可逐条可查，运行时不读取矢量文件、不联网。
- 高对比与四个 profile 下状态与信息图标对比度达标；减少动态效果下忙态仍有静态表达；状态图标从不单独承载含义。
- 陈列室覆盖全部图标名、三档尺寸、四个主题与四档缩放；长中文界面里图标与文字对齐，不改变所在控件行高。
