# 图标集

相关文档：[kernel-components.md](kernel-components.md) · [theme-metrics.md](theme-metrics.md) · [accessibility.md](accessibility.md) · [component-api.md](component-api.md) · [color-surfaces.md](color-surfaces.md) · [image-assets.md](image-assets.md)

## 1. 它是什么

格律的图标集是一套闭集的单色矢量符号。每个图标以一个语义名字引用，几何画在同一张 24×24 网格上，由 `Icon` 展示，由 `IconButton` 构成无文字的动作按钮，也出现在 `Button`、输入字段、`Select`、菜单、标签页与对话框关闭按钮等组件的图标槽里。

图标是系统词汇，不是页面资源。页面只能从生成的闭集名字里选择，不能传 SVG、路径数据、图片，也不能在运行时注册新图标。扩充图标集是图标资产与登记项的扩充，不是样式入口。图标集不包含品牌标识、应用图标、插画、头像或位图；位图与静态矢量插图由 [image-assets.md](image-assets.md) 约束，emoji 不作为系统图标使用。

## 2. 网格、描边与光学对齐

每个图标以 24×24 的图标单位网格为基准，原点在左上，横轴向右、纵轴向下。四周各留 2 单位安全边距，可绘制的内容区是居中的 20×20。关键线形状以画布中心 (12, 12) 为中心，数字指描边外缘的可见范围：正方形 18×18，圆形直径 20，竖长方形 16×20，横长方形 20×16。圆形直径每侧比正方形宽 1 单位，是刻意的光学补偿；圆形与曲线在同样外接尺寸下看起来比直边图形小，关键线按视觉重量而不是外接矩形取齐。图标的外接墨迹范围统一居中于 (12, 12)，这一范围由生成器按描边外缘核对。

主描边宽 2 个图标单位，居中于路径，端点为圆头，连接为圆角。横平竖直的主干中心线落在整数坐标上，使 24dp 档的描边边缘落在整像素；斜线坐标可以带小数。图标源只有一种描边宽度，子图元不携带 `stroke-width`，所有线条与细节都继承根的宽 2。小面积实心只用于点状细节：直径 3–4 单位（半径 1.5–2）的实心圆点；大面积轮廓使用描边，避免描边图标与实心图标混在一起时视觉重量失衡。图标不使用渐变、阴影、多层不透明度、多色、嵌入文字或位图；相邻描边之间留出至少一个描边宽度的间隙，更细的间隙在 16dp 下会糊成一片。

光学对齐按墨迹的视觉重心处理，而不是按外接矩形的中点。不对称图形在源几何里做补偿，例如方向性三角或箭头在源几何中向一侧偏移以抵消重心偏向；补偿是图标源数据的一部分，不在运行时按尺寸档再挪动。外接范围的中心与画布中心重合，不因某一档尺寸改变中心，也不因所在控件的文字基线单独平移。

图标从 24 单位网格等比缩放到目标尺寸，不单独为某个尺寸重画。16dp 档的有效描边约为 1.33dp，20dp 档约 1.67dp，24dp 档为 2dp。绘制时把最终盒的短边换算为物理像素并四舍五入（至少 1 像素），以盒中心对齐正方形并把左上角吸附到整物理像素；描边的物理宽度取 `max(1, 2 × 物理边长 / 24)`，因此任何档位下都不细于 1 个物理像素。图标不预先栅格化成位图再拉伸，UI 缩放或 DPI 改变时按新的目标物理像素重新做矢量绘制。网格、描边与关键线是图标资产的几何常数，随图标数据生成，不进入主题 token；运行时尺寸只由 `size.icon.sm`、`size.icon.md`、`size.icon.lg` 决定。

## 3. 尺寸档与布局

图标只有三个尺寸档，来自度量 token：

| 档位 | token | 初值 |
| --- | --- | --- |
| 小 | `size.icon.sm` | 16dp |
| 中 | `size.icon.md` | 20dp |
| 大 | `size.icon.lg` | 24dp |

Icon 单独使用时的布局盒是这个尺寸的正方形，默认取中档。`IconSize` 是 `#[non_exhaustive]` 闭集（`Sm`/`Md`/`Lg`，`ALL` 按小到大排列，`token()` 映射到 `size.icon.*`，`dp(&Theme)` 从已预热主题快照解析 dp 值）；调用方在这三档中选择，不能传像素值。带 `ControlSize` 尺寸档的控件通过 `ControlSize::icon_size()` 把 Sm、Md、Lg 映射到 `size.icon.sm`、`size.icon.md`、`size.icon.lg`，`Button`、`IconButton`、`TextField`/`TextArea` 与 `Tabs` 的图标槽据此确定；没有尺寸档的固定小槽（菜单项图标、`Select` 触发箭头与选项勾选标记、`Dialog` 关闭按钮、字段错误图标）固定取 `IconSize::Sm`。调用方不能为这些槽位单独指定图标尺寸，大按钮里没有小图标，小控件里也没有大图标。

IconButton 的命中区默认是边长为对应 `size.control.sm`（28dp）、`size.control.md`（32dp）、`size.control.lg`（40dp）的正方形，宽高同时不小于 `size.hit.min`（24dp），图标在其中居中；`width` 规则取 `Fixed` 或 `Fill` 时命中区可以更宽，高度仍为控件边长。命中区属于控件，视觉图形本身不决定命中范围。Icon 自身不可聚焦、没有命中区；需要点击时由 IconButton 或其它公开控件承载，Icon 上没有点击事件。

## 4. 名称与图标词表

图标名使用小写 ASCII 与连字符，例如 chevron-down。名字描述一般概念而不是某个页面的动作：关闭、清除输入、关闭通知共用 close；动作语义由所在按钮的可访问名称和提示文本给出。一个名字对应一个图形，一个图形只登记一个名字，同一图形在不同语境里不重复登记别名。方向与镜像在源几何里维护成独立名字，例如 chevron-left 与 chevron-right；运行时没有旋转、翻转或按书写方向自动镜像的参数。

图标名经生成成为闭集。`gelv_ui::Icon` 是 14 个 v0 名字的枚举，变体按稳定顺序声明为 `Check`、`Minus`、`Close`、`Search`、`Plus`、`MoreHorizontal`、`ChevronDown`、`ChevronUp`、`ChevronLeft`、`ChevronRight`、`Info`、`Success`、`Warning`、`Error`；`Icon::ALL` 给出同样顺序的 14 项，`index()` 是判别值兼生成表下标，`name()` 返回连字符名字，`from_name(&str)` 做区分大小写的反查并在未知名字上返回 `None`，`Display` 输出连字符名字。`gelv_components` 把 `gelv_ui::Icon` 重导出为 `IconName`；组件 `Icon` 以类型为 `IconName` 的关联常量提供 `Icon::Check`、`Icon::Close` 等 14 个名字，并用 `Icon::new(IconName)` 构造。名字一经发布，含义不随造型微调而改变；删除或改名按公开 API 的弃用周期处理，登记表的 `aliases` 数组只为弃用迁移保留，v0 为空。闭集里没有的名字没有构造入口，运行时没有占位图或空白回退。

v0 的起点词表覆盖内核组件直接需要的含义：

| 名字 | 含义 | 典型消费者 |
| --- | --- | --- |
| `check` | 勾选、已选中 | `Select` 选项选中标记、`Button` 前置图标 |
| `minus` | 部分选中、移除 | 混合态或移除动作的图标入口 |
| `close` | 关闭、清除、取消 | `Dialog` 关闭按钮、`TextField` 清除动作、`IconButton` |
| `search` | 搜索 | 搜索入口的 `IconButton` 或 `Button` |
| `plus` | 添加、增加 | `Button`、菜单项图标、`IconButton` |
| `more-horizontal` | 更多操作 | 更多或菜单入口的 `IconButton` |
| `chevron-down` | 向下、展开 | `Select` 触发箭头、`Button` 尾部图标 |
| `chevron-up` | 向上、折叠 | 折叠或收起入口 |
| `chevron-left` | 向左 | 方向与导航按钮 |
| `chevron-right` | 向右 | 方向与导航按钮 |
| `info` | 信息提示 | 信息提示图标（独立使用或行内 leading） |
| `success` | 成功、完成 | 成功状态图标 |
| `warning` | 警告 | 警告提示图标 |
| `error` | 错误、失败 | 字段错误行、`Image` 失败占位图标、错误提示 |

词表是 v0 内核组件需要的最小集合，不是永久封闭的产品词表。产品新增图标时按同一网格与命名规则进入统一的图标集登记，页面不能用 emoji、字符、内联 SVG 或图片拼出近似图形。

## 5. 来源、许可与生成

每个图标在工作树里有一份 24×24 画布的矢量源 `assets/icons/src/<name>.svg` 与一条登记项；登记表 `assets/icons/registry.json` 记录画布、描边、许可与图标数组，图标数组按词表顺序给出每项的名字、含义、源文件、来源、许可与 `aliases`。矢量源只使用 `<svg>` 根、`path` 与 `circle` 两种子元素和描边属性：根位于 SVG 命名空间并带齐 `viewBox="0 0 24 24"`、`width="24"`、`height="24"`、`fill="none"`、`stroke="currentColor"`、`stroke-width="2"`、`stroke-linecap="round"`、`stroke-linejoin="round"`；子元素只允许 `path` 的 `d`/`fill`/`stroke` 与 `circle` 的 `cx`/`cy`/`r`/`fill`/`stroke`，`fill`/`stroke` 只取 `none` 或 `currentColor`，实心细节只写成 `fill="currentColor" stroke="none"` 的圆点，路径都是 `fill="none"` 的描边。路径数据只支持 `M`/`L`/`H`/`V`/`Z` 及其相对形式与隐式重复，相对坐标归一化为绝对坐标，`H`/`V` 归一化为 `LineTo`；水平或垂直线段的中心线坐标取整数，斜线可以带小数；实心圆点半径在 1.5–2 之间，描边圆的圆心与半径取整数。SVG 源不含样式表、`style` 属性、脚本、事件属性、变换、滤镜、位图、文字、外部引用或命名空间属性；文字节点只允许空白，注释可以出现；每个图标至少有一个图元。这份子集比 Image 的 SVG 子集更窄：图标源没有渐变、裁剪、`use`、椭圆、矩形或曲线路径，圆环与圆点由圆图元表示，圆在绘制阶段用三次贝塞尔近似。

登记项记录名字、概念含义、来源与许可。名字是小写 ASCII 字母、数字与连字符，满足 `^[a-z0-9]+(-[a-z0-9]+)*$`，不能以连字符开头或结尾，不能有连续连字符；`source` 等于 `src/<name>.svg`，`description`、`origin`、`license` 非空，`aliases` 为空数组；`src/` 目录下没有未登记的 `.svg`，每个登记名都有源文件。登记表顶层还校验 `schemaVersion` 为 1、画布为 24×24 且内容区为 `(2, 2)` 20×20、描边为宽度 2、圆头端点、圆角连接、`currentColor`，以及非空的许可状态。

几何校验按墨迹外接范围进行：描边路径把顶点包围盒向外扩 1 个单位，描边圆按半径加 1，实心点按半径；所有图元并集落在 `[2, 22]×[2, 22]` 内，外接范围中心为 `(12, 12)`（容差 1e-6）。`info`、`success`、`error` 含圆心 `(12, 12)`、半径 9（描边外缘直径 20）的描边圆，且墨迹范围恰为内容区；`warning` 含闭合三顶点描边路径，其墨迹范围恰为内容区；其余图标在居中的前提下，半宽与半高落在正方形 18×18、竖长方形 16×20 或横长方形 20×16 之一内。生成器核对的是外接范围与指定图元，视觉重心、相邻描边间隙这类需要源评审的绘画约定不进入生成器判定。

运行用的图标表在构建期由 `gelv/ui/build.rs` 与共享生成器 `gelv/ui/icon_gen.rs` 生成：构建脚本读取登记表与 14 个 SVG 源，把每个图标编译为规范化几何；校验失败时列出全部错误（每条带图标名与原因）并让 crate 构建失败；成功时把 `ICON_GEOMETRIES: [IconGeometry; 14]` 写入 `OUT_DIR/icon_table.rs`，由 `gelv/ui/src/icons.rs` 以 `include!` 引入。生成物不检入仓库，只存在于构建输出目录，因此没有手改生成物的路径；`cargo:rerun-if-changed` 覆盖共享生成器、登记表、`src` 目录与每个 SVG，资产改动触发重新生成与重新编译。构建只读仓库内的资产目录，不联网、不调用在线服务。运行时与页面不解析 SVG、不读图标文件、不联网取图标；图标资源缺失是构建失败，不是界面上的加载状态。

图标资产是专为理与念绘制的原创作品，随仓库许可发布。仓库的开源协议由项目作者选定后在仓库根许可文件与登记表中统一补写具体协议名称，在此之前登记表的许可字段只记录待定状态。引入第三方图标时逐条保留原许可、署名、来源与所做修改；许可不兼容或来源不明的图标不进入图标集。许可声明随资产目录一起保留，生成表与运行时拿到的是同一个名字集合。

公开只读入口在 `gelv_ui::icons` 模块：`icon_geometry(Icon) -> &'static IconGeometry` 返回生成表项，`IconGeometry` 含 `icon`、`shapes: &'static [IconShape]` 与 `ink_bounds: IconInkBounds`；`IconShape` 为 `StrokePath(&'static [IconPathCommand])`、`StrokeCircle { cx, cy, r }` 或 `FilledCircle { cx, cy, r }`；`IconPathCommand` 为 `MoveTo(f64, f64)`、`LineTo(f64, f64)` 或 `Close`；`IconInkBounds` 含 `min_x`、`min_y`、`max_x`、`max_y`。几何常量是 `ICON_CANVAS = 24.0`、`ICON_CONTENT_MIN = 2.0`、`ICON_CONTENT_MAX = 22.0`、`ICON_STROKE_WIDTH = 2.0`、`ICON_CENTER = (12.0, 12.0)`。`gelv_ui` 根重导出 `Icon` 与 `IconSize`；`IconGlyph`、`IconGeometry`、`IconShape`、`IconPathCommand`、`IconInkBounds` 与这些常量只在 `icons` 模块路径下。

## 6. Icon 与 IconButton 如何消费

`gelv_components::Icon` 是图标展示组件：非泛型，`Icon::new(IconName)` 构造，可调项是 `.size(IconSize)`（默认 `Md`）、`.tone(TextTone)`（默认 `Primary`）与 `.accessible_name(impl Into<AccessibleName>)`。它实现 `Into<Element<M>>`，展开为低层原语 `gelv_ui::icons::IconGlyph`：有可访问名称时把名称传给 `IconGlyph::accessible_name`，没有名称时显式调用 `.decorative(true)`。`IconGlyph::new(icon)` 默认 `IconSize::Md`、`TextTone::Primary`、装饰性；`.size()`、`.tone()`、`.decorative(bool)`、`.accessible_name(impl Into<AccessibleName>)` 是它的构造项，其中 `accessible_name` 同时把图标标记为非装饰性；`From<IconGlyph> for Element<M>` 生成 crate 私有的 `icon-glyph` 节点。`.decorative(false)` 而没有名称是静态校验错误，诊断文本包含 `IconGlyph` 与 `accessible_name`。Icon 没有事件、不可聚焦，也没有 hover、pressed、selected 或 loading 状态；这些状态属于承载它的按钮或控件。

图标的颜色只取语义 tone。`TextTone` 是闭集 `Primary`/`Secondary`/`Muted`/`Disabled`/`Inverse`/`OnAccent`/`Danger`，分别映射到 `color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.disabled`、`color.text.inverse`、`color.text.onaccent`、`color.text.danger`，由主题快照经 `color::resolve` 解析为 sRGB；组件不接受裸颜色。独立使用的 Icon 默认 `Primary`；所在控件把自身的文字语义 tone 传给图标，`Pressable` 内容闭包在 hover/pressed 等状态变化时重新求值并传入新的 tone，因此图标颜色随闭包重算更新。`Button`/`IconButton` 有底色的变体只用状态层叠画表面状态色，图标 tone 只在 `disabled` 时变为 `TextTone::Disabled`；`quiet` 变体的背景由内容闭包按 `InteractionState` 选择 `color.state.hover`/`color.state.pressed`，图标 tone 仍与变体一致。

Icon 默认是装饰性的，对辅助技术隐藏。图标单独承担信息（旁边没有等价文字，也不是按钮的一部分）时，所在组件为它提供显式可访问名称，此时它按 `Role::Image` 与名称暴露，没有动作、不可聚焦，bounds 取图标槽最终 border box 的物理像素；自动语义 id 在所在作用域下按角色生成为 `image-{n}`（窗口作用域下即 `window/image-{n}`），显式 `semantic_id` 经作用域前缀得到全局 id（如 `window/<id>`）。图标登记名不自动成为可访问名称，读屏不把登记名读成英文词。装饰性图标即使被外层 `semantic_id` 包装也不产生语义节点，其附着属性随隐藏丢弃，指向它的关系按缺失目标诊断。放进 Button、IconButton、字段图标槽、菜单项、标签页与错误消息行的图标一律装饰性；名称由按钮的可见文本、IconButton 的必填名称或外层控件的名称提供。

运行时把 `IconGlyph` 降为尺寸档占位槽：`RuntimeHook::lower` 的 `icon-glyph` 分支先于语义包装与 `Pressable` 捕获图标的标识、尺寸档、tone、装饰性与可访问名称，并合并外层语义属性，返回宽高都由 `SizeRule::fixed(IconSize::token())` 决定的正方形 Box（`size.icon.*` 的 dp 值），参与 Box 布局与祖先裁剪。布局后 `resolve_icons` 按 Adaptive 选中方案翻译盒路径（未选中方案中的图标跳过），取最终 border box 与 `effective_clip`，把 tone 解析为 `color.text.*` 的主题颜色，生成 `IconPaintItem { key, icon, rect, color, clip }`；信息性图标同时生成独立的 `IconSemanticRecord`（角色 `Role::Image`、名称、附着属性、盒路径、laid 路径与最终矩形），装饰性图标不生成记录。浮层内容中的图标经内容的 laid 树以 `overlay:<key>/…` 键解析为内容场景里的绘制项，裁剪取内容有效裁剪与内容内边距的交集，并只在该浮层内容 live 时绘制与产生语义记录。

绘制由 crate 私有的 `adapter::icon` 完成，直接使用 GPUI 的 `PathBuilder`/`paint_path` 把矢量路径交给 GPU 按当前 DPI 光栅化。`paint_icon` 把逻辑矩形换算为物理像素，按第 2 节的规则取正方形边长与描边物理宽度，把 24 单位网格映射到物理边长；描边路径与描边圆用 `PathStyle::Stroke`（圆头端点、圆角连接），实心点用填充路径，圆用四段三次贝塞尔近似（控制点比例 k = 4(√2−1)/3）；颜色是主题快照解析后的 sRGB 值。图标每帧按目标物理像素重画，没有位图纹理缓存，也不解析 SVG 文件；DPI 或 UiScale 改变后自然按新物理尺寸重画。有祖先裁剪时以 `rect` 与 `effective_clip` 的交集为可见区，用 `overflow_hidden` 容器包住并把图标相对可见区偏移；图标裁剪沿用 Box 的矩形裁剪，不切圆角。绘制层序为基础场景 → 状态层叠画 → 运动项 → 图标 → 文本 → 焦点环（其后的滚动条、布局内图像与浮层按各自层序追加），焦点环位于窗口级层，不随图标几何缩放或被图标裁剪。

IconButton 是无文字的图标动作按钮：`IconButton::new(icon, name)` 等价于 `quiet`，另有 `primary`/`secondary`/`quiet`/`danger` 构造，参数为 `IconName` 与必填的 `impl Into<AccessibleName>`；可调项是 `.size(ControlSize)`（默认 `Md`）、`.disabled(bool)`、`.loading(bool)`、`.tooltip(impl Into<String>)`、`.width(SizeRule)`（默认 `Hug`）与 `.on_press(M)`。名称来自 `AccessibleName`：空或仅空白的 `&str`/`String` 转换在构造处 panic，消息为「可访问名称不能为空或仅空白」，动态文本先经 `AccessibleName::new` 得到可读 `UiError`；缺少名称参数在编译期即不成立。图标名只决定图形，不决定名称；工具提示文本只作为补充记录在按钮上，不代替名称。IconButton 展开为 `Pressable`（角色 `Button`、名称、disabled/loading、`focus_radius` 为 `radius.3`），内容闭包是一行居中内容：高度为 `size.control.*`、宽度默认等于高度（`Fixed`/`Fill` 规则可使其更宽）、宽高同时不小于 `size.hit.min`、圆角 `radius.3`，按变体选择语义背景、边框与文字 tone；图标取 `ControlSize::icon_size()`、装饰性隐藏并居中，不拉伸也不裁掉内容区。`loading` 时图标槽由静态忙态指示替代：一个居中、直径 `space.3`（8dp）、圆角全圆、颜色为当前文字 tone 的实心圆点，图标本身不旋转；`Button` 的 loading 同样用该圆点替代前置图标并省略尾部图标，两类的盒子尺寸在 loading 前后不变并暴露忙碌状态。

IconButton 的键盘与指针行为与 Button 相同：Enter 激活，Space 按下并在内部释放时激活，disabled 或 loading 不激活；指针在命中区内按下并释放激活，拖出后释放取消；键盘焦点与指针命中只作用在 IconButton 控件上；焦点环属于控件，由焦点子系统在窗口级绘制，不随图标几何缩放或被图标裁剪。命中区不小于 `size.hit.min`。禁用使用 `color.text.disabled` 等语义角色，不通过整体降透明度代替。

字段、Button、Menu、Tabs 与 Select 的图标槽沿用同一套规则：槽位里的图标由控件尺寸档（或固定小槽的 `IconSize::Sm`）决定尺寸、装饰性隐藏、tone 由控件状态决定；槽位的位置与间距由控件布局决定，不由图标自带边距。`IconGlyph` 自身不带外边距。

## 7. 无障碍

装饰性图标保持在语义树之外，包括按钮内图标、字段错误图标、状态图标与其它图标槽。信息性图标以 `Role::Image` 和显式 `accessible_name` 暴露：名称只来自可访问名称，不由图标登记名推断；没有动作、不可聚焦；bounds 为最终 border box 的物理像素；自动语义 id 沿用当前作用域的角色自动段（窗口作用域下为 `window/image-{n}`），显式 `semantic_id` 参与作用域前缀。`decorative(false)` 而未给名称是 `IconGlyph` 的静态校验错误；装饰性图标即使被外层语义包装包裹也不产生语义节点。图标按钮的名称完整表达动作及其对象，例如「关闭通知」而不是「关闭图标」；状态图标与文本一起出现，文案本身表达含义，颜色和图标都不是唯一线索。

图标的墨迹颜色来自语义前景色；对比度核对覆盖 `color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.danger`、`color.danger.default`、`color.info.default`、`color.success.default`、`color.warning.default` 在 `color.bg.canvas` 与 `color.bg.surface` 上的组合，常规 profile 门槛为 4.5:1、高对比 profile 为 7:1，高于必要图形对象 3:1 / 4.5:1 的最低要求（见 [color-surfaces.md](color-surfaces.md)）。失败占位所用的 `error` 图标取 `color.danger.default`（与 `color.text.danger` 同值），错误文案取 `TextTone::Primary`。

焦点环属于承载图标的控件；图标按钮的命中区不小于 `size.hit.min`。减少动态效果下图标保持静态，按钮忙态用静态可见的加载表达，图标不参与任何靠动画才能理解的状态。100%–200% 缩放下图标边缘清晰、光学中心不漂移，200% 时仍落在独立的布局盒内。语义树与快照由运行时从元素树构建，平台无障碍桥把 `Role::Image` 映射为图像角色；真实读屏客户端输出属于平台桥接与人工核对的范畴。

## 8. 边界

- 图标集不是 Image：它不加载位图、不走解码与缓存管线、不因主题切换而重新加载；Image 不负责系统图标。
- emoji、字符、应用图标、品牌标识、插画与照片不属于图标集；需要它们的界面走 Image 或产品组件。
- v0 只有一种描边样式，没有实心、双色或动画变体；这些若将来需要，是图标集规格的扩充，不是 Icon 的变体参数。
- Icon 不是按钮、不可点击；可点击图标由 IconButton 承载，不绕过命中区与焦点规则。
- 页面不能提供图标路径、注册名字、选择描边粗细或叠颜色；缺图标时扩充图标集，不在页面拼装。
- 图标登记名不表达业务语义；把 mail 图标用于「收件箱」按钮时，业务含义由按钮名称承担。
- 图标的裁剪沿祖先或自身的有效矩形 clip（与 Box 的裁剪一致，不切圆角）；`Button`/`IconButton` 的图标 tone 不随 hover/pressed 变化（表面状态色由状态层叠画，只有 disabled 改变图标 tone），`quiet` 按钮的背景随闭包变化；信息性图标进入语义树，平台 UIA/读屏输出由无障碍桥接承担；`IconGlyph` 在浮层内容中按 `overlay:<key>` 前缀解析、绘制并产生语义记录，且只在内容 live 时存在。
- `IconGlyph` 只在 `gelv_ui::icons` 暴露，`icon_glyph_of` 是 crate 私有；低层 `icons` 模块不接收颜色、像素或 GPUI 类型。

## 9. 不变量

- 所有名字来自生成的闭集；一个名字对应一个 24×24 网格上的源图形，运行时没有缺省占位图。
- 几何常数只存在于图标源与生成物中，运行时尺寸只取 `size.icon.*`，颜色只取语义 tone。
- 装饰性图标隐藏、信息性图标显式命名、图标按钮有名称；图标登记名不进入可访问名称。
- 命中区属于控件，焦点环属于控件，loading、disabled、hover、pressed 状态属于控件。
- 图标不是状态或动作的唯一线索；颜色、形状与文字共同表达。
- 构建期校验失败使构建失败，生成表只读且与源一致；登记表、生成表与运行时使用同一名字集合。
- 图标每帧按目标物理像素从生成几何矢量重画，不预栅格化、不拉伸、不缓存位图纹理。

## 10. 守卫与核对

构建期校验由 `gelv/ui/build.rs` 与 `gelv/ui/icon_gen.rs` 执行，`gelv/ui/tests/icons_source.rs` 用复制资产后的坏源逐类核对拒绝路径（越界墨迹、非法元素、非法属性与 style/transform/事件、根描边与画布、非法路径与填充路径、实心点直径与整数主干/整数描边圆、关键线圆形/三角/居中、名字格式/重复/登记不同步/缺字段、缺文件/未登记 SVG/损坏 XML），同时核对真实资产生成结果确定。`gelv/ui/tests/icons_geometry.rs` 固定一份几何文本快照，并核对闭集与根导出、三个尺寸 token 在四个 profile 下的 dp、内容区与关键线不变量。`icons.rs` 的六个单元测试覆盖名字稳定性与往返、生成表与源一致、几何常量与关键线、尺寸 token、四 profile 下图标 tone 的对比度，以及 `IconGlyph` 的默认装饰性与缺失名称诊断。

真实窗口探针 `gelv/ui/tests/icons_render.rs` 在一个会话里覆盖四个 profile × 14 图标 × 三档 @100% 与 @200%，外加状态 tone 用例：核对背景色、墨迹存在、墨迹落在背景到 tone 的混合线上、200% 时存在满覆盖纯 tone 像素、盒外环带为背景、墨迹外接范围与几何期望一致、居中偏差不超过 1.25px、`minus` 的描边覆盖积分约等于 `max(1, 2×边长/24)`、16dp@100% 与 16dp@200% 的覆盖图经 2×2 降采样后同构；期望值来自主题 token 与几何，不保存永久截图基线。

运行时与组件的核对包括：`gelv/ui/src/runtime.rs` 的 `icon_glyph_records_paint_items_and_image_semantics` 在四个 profile 下核对图标绘制项的位置、尺寸、tone 颜色与裁剪，以及信息性图标的 `Role::Image` 语义记录、名称、附着属性、路径与 bounds；四个真实窗口场景 `runtime_icon`、`runtime_icon_dark`、`runtime_icon_light_high`、`runtime_icon_dark_high` 共享 `tests/support/icon_wiring.rs`，核对三档像素与居中、`Pressable` 内容闭包 tone、裁剪、Grid/SplitPane 位置与信息性图标语义快照；`gelv/ui/src/runtime.rs` 的浮层内容媒体用例核对内容内图标的 `overlay:` 键、内容局部布局路径与语义记录；`gelv/components/tests/component_icon_behavior.rs` 核对 Button/IconButton 的图标像素与状态 tone、loading 忙态圆点替代、disabled/loading 不激活与激活一次；`gelv/components/tests/component_semantics.rs` 核对信息性图标的角色、名称、无动作、不可聚焦与 bounds。

接口与样式守卫由 `gelv/ui/tests/api_surface.rs` 的 `icons_module_is_public_and_generation_stays_build_time` 冻结图标模块的公开边界（构建期生成、不检入几何表、低层不接颜色、adapter 私有且走 `PathBuilder`/`paint_path`、`IconGlyph` 只接闭集语义参数）与 `IconGlyph` 方法白名单；`gelv/components/tests/api_surface.rs` 冻结 `Icon`/`IconName`/`IconSize`/`IconButton` 的根导出与签名白名单；trybuild 用例 `pass_icon_glyph_public_api.rs`、`fail_icon_glyph_raw_style.rs`、`fail_icon_button_missing_name.rs` 与 `pass_batch1_public_api.rs` 核对调用形状、裸样式拒绝与名称必填。平台 UIA/读屏客户端输出不在这些自动核对的范围内。
