# 格律图标资产

本目录是格律 v0 图标集的原创矢量源与登记表，对应设计规格 [icon-set.md](../../docs/design/liyunian-gelv/icon-set.md)。起点词表共 14 个图标，供 `Icon` 与 `IconButton` 使用；运行用的闭集图标表由 `gelv-ui` 在构建期依据本目录与设计规格生成，本目录不包含运行时代码。

## 目录结构

- `src/<name>.svg` — 每个图标一份可编辑的 24×24 矢量源，文件名与图标名一致。
- `registry.json` — 机器可读登记表，记录画布与描边约定、许可状态，以及每个图标的含义、来源、源文件、许可与别名。
- `README.md` — 本说明。

## 图标清单

| 名字 | 含义 | 源文件 |
| --- | --- | --- |
| `check` | 勾选、已选中 | [src/check.svg](src/check.svg) |
| `minus` | 部分选中、移除 | [src/minus.svg](src/minus.svg) |
| `close` | 关闭、清除、取消 | [src/close.svg](src/close.svg) |
| `search` | 搜索 | [src/search.svg](src/search.svg) |
| `plus` | 添加、增加 | [src/plus.svg](src/plus.svg) |
| `more-horizontal` | 更多操作 | [src/more-horizontal.svg](src/more-horizontal.svg) |
| `chevron-down` | 向下、展开 | [src/chevron-down.svg](src/chevron-down.svg) |
| `chevron-up` | 向上、折叠 | [src/chevron-up.svg](src/chevron-up.svg) |
| `chevron-left` | 向左 | [src/chevron-left.svg](src/chevron-left.svg) |
| `chevron-right` | 向右 | [src/chevron-right.svg](src/chevron-right.svg) |
| `info` | 信息提示 | [src/info.svg](src/info.svg) |
| `success` | 成功、已完成 | [src/success.svg](src/success.svg) |
| `warning` | 警告 | [src/warning.svg](src/warning.svg) |
| `error` | 错误、失败 | [src/error.svg](src/error.svg) |

名字与含义以设计规格的起点词表为准。登记表是运行时闭集名字的成员清单，`src/` 下的矢量源是几何的唯一来源；图标集测试核对两者与设计规格一致。

## 画布与描边约定

- 画布 24×24，`viewBox="0 0 24 24"`，四周留 2 单位安全边距；墨迹不越出居中的 20×20 内容区，x、y 都在 2 到 22 之间（含端点）。
- 关键线形状按描边外缘计：正方形 18×18、圆形直径 20、竖长方形 16×20、横长方形 20×16，均以画布中心 (12, 12) 居中。当前 `info`、`success`、`error` 使用直径 20 的圆形关键线，`warning` 使用落在 20×20 内容区内的三角形；其余图标落在正方形或长方形关键线内。
- 主描边宽 2 个单位，居中于路径；端点为圆头，连接为圆角。横平竖直的主干中心线落在整数坐标上，使 24dp 档的描边边缘落在整像素；斜线与曲线的坐标可以带小数。
- 小面积实心只用于点状细节，直径 3–4 个单位；大面积轮廓使用描边。实心点以 `fill="currentColor" stroke="none"` 绘制。
- 颜色只用 `currentColor`（描边与实心点）或 `none`，不写具体色值；最终颜色由运行时语义 tone 决定，没有随主题切换的图像内容。
- 源文件只使用 `path` 与 `circle`（外圈与实心点都用 `circle`）；描边属性统一写在根 `<svg>` 上并由子元素继承。没有 `style` 标签或 `style` 属性、脚本、事件属性、位图、文字、外部引用、滤镜、变换或嵌入样式。
- 画布、描边、关键线是图标资产的几何常数，随图标数据编译，不进入主题 token；`size.icon.sm`、`size.icon.md`、`size.icon.lg` 由运行时按矢量源等比缩放，不为某个尺寸档单独重画。

## 登记表字段

`registry.json` 的顶层字段：

| 字段 | 含义 |
| --- | --- |
| `schemaVersion` | 登记表格式版本，当前为 1 |
| `canvas` | 画布宽高、viewBox 与内容区（x、y、width、height） |
| `stroke` | 描边宽度、端点、连接与颜色约定 |
| `license` | 资产整体的许可状态与说明 |
| `icons` | 图标登记项数组，顺序与设计规格词表一致 |

每个登记项：

| 字段 | 含义 |
| --- | --- |
| `name` | 图标名，小写 ASCII 与连字符；同时是文件名与 Icon 闭集生成的名字来源 |
| `description` | 图标的一般概念含义，不绑定某个页面动作 |
| `source` | 相对本目录的源文件路径 |
| `origin` | 来源；当前全部为原创、为理与念绘制 |
| `license` | 该图标的许可说明；当前为随仓库许可、开源协议待定 |
| `aliases` | 别名数组；当前全部为空。别名只用于已发布名字在弃用迁移期的兼容，不作为同义词、图形复用或页面自定义名字的入口 |

一个名字只对应一个图形，一个图形只登记一个名字。方向与镜像在源几何里维护成独立名字，运行时没有旋转、翻转或自动镜像参数。

## 如何检查

改动图标资产后按以下规则核对。构建期生成器（`gelv/ui/icon_gen.rs`，由 `gelv/ui/build.rs` 调用）与测试（`cargo test -p gelv-ui --test icons_source --test icons_geometry --test icons_render`）执行这些核对；图标渲染探针都从主题 token 与几何期望现算。

1. **登记表与文件集合一致**：`registry.json` 可解析；`icons` 与 `src/` 下的 SVG 一一对应（当前 14 项）；名字唯一且符合 `^[a-z0-9]+(-[a-z0-9]+)*$`；每项 `source` 指向存在的文件，`src/` 下没有未登记的 SVG；14 个名字与设计规格 [icon-set.md](../../docs/design/liyunian-gelv/icon-set.md) 的起点词表完全一致。
2. **SVG 结构符合受限子集**：每个文件是格式良好的 XML；根元素为 `svg`，`viewBox="0 0 24 24"`、`width` 与 `height` 为 24；根上 `fill="none"`、`stroke="currentColor"`、`stroke-width="2"`、`stroke-linecap="round"`、`stroke-linejoin="round"`；只出现 `svg`、`path`、`circle` 及形状、描边属性（生成器当前只接受这两种图元，不支持 `rect`、曲线或弧）；没有 `style` 标签或属性、脚本、`on*` 事件属性、`image`、`text`、`href`/`xlink:href`、`filter`、`transform` 或外部引用；`fill`/`stroke` 的取值只有 `none` 或 `currentColor`。
3. **几何不越界**：对每条可描边图元取中心线或圆周的包围盒，并按描边半径 1 单位向四边扩展（圆头与圆角连接都不会超过这个扩张）；对实心点取圆心与半径。所有图元并集的墨迹包围盒落在 `[2, 22] × [2, 22]` 内。横平竖直的主干中心线使用整数坐标；实心点直径为 3–4 单位。
4. **视觉核对**：在浅色、深色与高对比底色上，以 16、20、24dp 三档与 100%–200% 缩放查看，确认图标居中、不裁切、不模糊、相邻形不粘连；状态图标在 16dp 下仍能分辨。`info`、`success`、`error` 的圆环与内部图形之间保留可见间隙，`warning` 的感叹号位于三角形内且不触碰边线。
5. **语义与颜色**：图标源不含标题、描述或可访问名称文本；名称由 Icon 或 IconButton 的使用处提供。图标不能是状态或动作的唯一线索，状态图标必须与文字一起出现。

## 来源与许可

当前 14 个图标均为原创，为理与念绘制，来源记录在登记表每项的 `origin` 中。图标资产随仓库许可发布；仓库的开源协议尚未由项目作者选定，因此本目录不填写任何具体协议名，登记表顶层的 `license` 与每项的 `license` 都如实登记为待定。协议确定后，在仓库根许可文件与登记表中统一补写具体协议名称；图标本身的来源与归属不因此改变。

以后引入第三方图标时，逐条登记来源、许可、署名与所做修改，只有在许可兼容且来源清晰时才进入图标集；许可不兼容或来源不明的图标不进入本目录。许可声明随资产目录一起保留，构建期生成的图标表与运行时使用同一名字集合。

## 新增与修改图标

1. 先在 [icon-set.md](../../docs/design/liyunian-gelv/icon-set.md) 补充或确认名字与含义；名字使用小写 ASCII 与连字符，描述一般概念，不按页面动作命名，不用别名充当新名字。
2. 在 `src/<name>.svg` 添加 24×24 矢量源，遵守上面的画布、描边、关键线、光学对齐与允许的 SVG 子集；运行时图标表由它生成，不在页面里放 SVG。
3. 在 `registry.json` 的 `icons` 中按设计规格的顺序登记，填写 `description`、`source`、`origin`、`license`，新图标的 `aliases` 为空。已发布名字的含义与图形语义不随意改变；弃用或改名按公开 API 的弃用周期进行，过渡期用 `aliases` 记录旧名并同步设计规格。
4. 更新本 README 的图标清单，并按“如何检查”核对；几何或命名的任何例外先在设计规格里讨论，不悄悄放宽校验。
5. 图标资产与图标集登记一起发布；构建期生成器消费同一份登记表与源文件，生成后由图标集测试核对名字、几何与数量。
