# 参数详解：从主题到运行时

你刚把一张设置页拼起来：标题、说明、三个输入项和一个保存按钮。界面能看，问题却接踵而来——按钮为什么是 32dp 高，而不是你觉得“刚刚好”的 36dp？说明文字为什么在窄窗口里自己换行，而哪些文字又该保持单行、放不下时用省略号？Windows 显示缩放调到 150% 以后，1dp 的边框到底画成几像素？保存请求进行中，你想让按钮显示“加载中”，又不想把整个表单一起锁死，该用哪个参数？

这些答案不在同一处：有的写在主题文件里，有的是组件方法上的一个闭集选项，还有的是创建宿主时注入的一次性选择。格律把这些参数分成几层，每层只回答一类问题。先把这张地图记住，再往下看具体参数，你更容易判断“这个值该不该我来改”。

## 先建立一张参数地图

格律的参数有三种身份。第一种是**主题里的 token**：它有一个名字，比如 `color.bg.canvas`、`space.4`、`type.body`，值写在 `themes/` 下的 CSS 文件里，由预热后的主题快照提供。第二种是**组件与布局的闭集参数**：你传给 `Button`、`Text`、`HStack` 的东西要么是某个 token 的句柄（`Token<Length>`、`Token<Color>`、`Token<TextStyle>`），要么是 `SizeRule`、`ControlSize`、`TextWrap` 这样的枚举，或者布尔值与可选文本。第三种是**宿主与运行参数**：主题快照、`UiScale`、`ReducedMotion`、`Clock`、输入脚本，由你在创建 `ViewHost`、`Host` 或测试会话时给出。

| 层 | 参数长什么样 | 默认值从哪来 | 想改时去哪里 | 例子 |
| --- | --- | --- | --- | --- |
| 主题数据 | token key 与它的值 | `themes/base.css` 与 `themes/<profile>.css` | 改主题文件并重新 `prepare` | `space.4` = 12dp、`color.bg.canvas`、`type.body`、`elevation.raised` |
| 组件与布局参数 | token 句柄、闭集枚举、`bool`、`Option<...>` | 各自构造器与 builder | 在 `view` 里链式调用 | `SizeRule::fill(FillWeight::ONE)`、`ControlSize::Lg`、`DialogSize::Sm`、`TextOverflow::Ellipsis` |
| 宿主与运行参数 | 主题快照、`UiScale`、`ReducedMotion`、`Clock`、`InputScript` | `ViewHost` / `Host` / `ViewSession` 的构造器与 `with_*` | 开窗或创建会话时传入 | `with_app_scale(1.25)`、`with_reduced_motion(...)`、`UiScale::ONE` |

这套分层替你挡住了三类错误：把颜色 token 传给需要长度的地方，编译期就过不去；主题缺了一个角色或值写错类型，`prepare` 阶段就会失败，而不是在屏幕上露出半套主题；组件收到了空标签、缺内容或非法行数，`Element::validate()` 会给出可读诊断，宿主在开窗前就能报错。参数不只是“可调的旋钮”，它们的类型和归属本身就是约束。

还有一条贯穿全文的规则：**状态归谁**。业务状态——是否选中、当前值、浮层开没开——由你的页面状态 `S` 持有，组件只发消息，你在 `update` 里改状态，下一帧 `view` 再把新状态交回组件。短暂状态——悬停、按下、焦点在哪里、roving 活动项、滚动条何时出现、浮层退场进度——由运行时持有。共享句柄——`TextInputState`、`ScrollState`、`SplitState`、`VirtualListState`、`ToastHostState`——由页面创建并传给控件，跨重建保留。理解了这一点，后面看到 `checked(false)`、`open(false)` 这些默认值，你就知道它们不是组件“自己记着”的状态，而是你交进去的初值。

最后留意默认值的取向：布局默认 `Hug` 与 `Start`，组件默认未选中、未展开、未禁用，控件默认 `ControlSize::Md`。格律不替你决定“占满”或“居中”，需要 `Fill`、`Center`、`checked(true)` 时你得明确写出来。没写参数时，界面倾向紧凑、可预测，父布局也不会悄悄把按钮拉宽。

## 主题参数：106 个角色与四份 profile

假设你想让设置页的卡片内边距从 12dp 变成 16dp，或者让暗色模式下的边框更清楚。第一反应可能是去组件里找 padding 参数——但格律里组件的间距大多来自 `space.*` 角色，颜色来自 `color.*` 角色。改动一个 token，所有引用它的组件一起变；改动组件的某个参数，只影响那一个实例。判断该改哪边，先看这个值是否“全局同义”。

### 一份主题怎样变成界面可用的快照

主题源是受限 CSS 自定义属性方言。共享标量与复合值放在 `themes/base.css`，颜色角色放在 `themes/light.css`、`themes/dark.css`、`themes/light-high.css`、`themes/dark-high.css` 四个 profile 文件里。`ThemeBundle::from_theme_dir` 按 `base.css` 加 `<profile>.css` 的约定装配，`Theme::prepare(&bundle, profile)` 完成全部检查后才交出可用的 `Theme`：

```rust
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::Theme;

fn prepare_theme(profile: ThemeProfile) -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
    Theme::prepare(&bundle, profile).expect("主题必须能通过 prepare")
}
```

`prepare` 依次完成读取与合并、角色清单检查、改名残留检查、全部 106 个角色按类型预热、抬升与字体等语义规则检查、清单导出，以及对比度矩阵检查。任一阶段失败都会返回带角色 key 与位置的错误，不会把半成品交给界面。这就是“为什么主题必须先 prepare”：运行期间渲染不再读文件、不再做字符串查找，颜色与度量都从不可变快照里取；一个缺失的角色不会靠回退到另一个主题蒙混过去。机制细节见 [tokens.md](../design/liyunian-gelv/tokens.md) 与 [theme-metrics.md](../design/liyunian-gelv/theme-metrics.md)。

### 在受限 CSS 方言里声明一个 token

主题文件只允许注释与一个 `:root { ... }` 规则，规则内每条声明都是 `--token-name: value;`，以分号结尾。声明名用单个连字符分隔小写字母数字段，连字符对应 token key 的句点：`--space-3` 是 `space.3`，`--type-bodystrong` 是 `type.bodystrong`；写成 `--type-body-strong` 会得到 `type.body.strong`，那是另一个 key。`var(--token-name)` 用于引用，复合值用带字段的类型化函数，例如：

```css
:root {
    --space-3: 8dp;
    --type-body: text-style(
        font_family: var(--font-ui),
        font_size: 14dp,
        font_weight: 400,
        line_height: 22dp,
        tracking: 0dp
    );
}
```

方言不支持 `calc`、媒体查询、级联或回退值；同一个 key 在同一份源里重复声明是读取错误；值能通过词法但类型不对（例如长度写成 `14px` 或负数）会在预热时报错。长度以逻辑单位 `dp` 书写，动效时长以 `ms` 书写。`border.hairline` 是渲染适配层的保留语义，由适配层恒按 1 物理像素解释，不写进主题文件；普通线宽用 `border.1`、`border.2`、`border.3`。完整词法与错误模型见 [tokens.md](../design/liyunian-gelv/tokens.md) 的受限 CSS 方言一节。

### 106 个角色分成哪些族

`gelv_ui::tokens` 为每个标准角色提供一个类型化句柄，比如 `tokens::SPACE_3`、`tokens::TYPE_BODY`、`tokens::BG_CANVAS`、`tokens::ELEVATION_RAISED`。句柄只是带名字的 `Token<T>`：它保证你传对了类型，值本身要问已预热的 `Theme` 快照。106 个角色按族分布如下，初值是 `themes/base.css` 与各 profile 文件里的落盘值：

| 族 | 数量 | 负责什么 | 初值或例子 |
| --- | --- | --- | --- |
| `color.*` | 42 | 背景、文字、边框、焦点环、强调/危险/状态/选区与阴影色 | 每个 profile 各自声明；例如亮色 `color.bg.canvas = #f2f0eb` |
| `space.*` | 11 | 间距刻度 `space.0`–`space.10` | 0、2、4、8、12、16、24、32、48、64、96dp |
| `size.*` | 7 | 控件高度、图标槽、最小命中区 | `size.control.sm/md/lg` = 28/32/40dp；`size.icon.sm/md/lg` = 16/20/24dp；`size.hit.min` = 24dp |
| `radius.*` | 7 | 圆角刻度 | `radius.1`–`radius.6` = 2/4/6/8/12/16dp；`radius.full` = 999dp（绘制时夹到 `min(宽, 高) / 2`） |
| `border.*` | 3 | 线宽 | `border.1/2/3` = 1/2/3dp；`border.hairline` 不进 KV |
| `opacity.*` | 7 | 命名的透明度 | `opacity.0`–`opacity.6` = 0、0.08、0.16、0.32、0.5、0.72、1 |
| `motion.duration.*` | 5 | 动效时长 | instant 0ms、fast 90ms、normal 150ms、slow 240ms、deliberate 320ms |
| `motion.easing.*` | 4 | 动效曲线 | standard、enter、exit、linear |
| `layer.*` | 4 | 浮层层级 | base 0、popover 100、modal 200、toast 300 |
| `layout.*` | 2 | 响应式断点 | `layout.breakpoint.compact` = 640dp、`layout.breakpoint.expanded` = 1024dp |
| `font.*` | 3 | 字体回退链 | `font.ui`、`font.mono`、`font.emoji`，都是有序 `FontStack` |
| `type.*` | 7 | 完整排版角色（复合值） | heading、title、body、bodystrong、label、caption、code |
| `elevation.*` | 4 | 抬升与阴影配方（复合值） | flat、raised、overlay、modal，引用配对的背景与边框角色 |

`color.*` 的 42 个角色又可细分为：`bg` 八个（canvas、surface、subtle、raised、overlay、modal、scrim、disabled）、`text` 七个（primary、secondary、muted、disabled、inverse、onaccent、danger）、`border` 三个、`focus` 两个、`accent` 四个、`danger` 四个、`warning`/`success`/`info` 各两个、`selection` 两个、`state` 四个、`shadow` 两个。这个族表是约定而不是运行时 schema：Token 运行时不懂 key 前缀的含义，新增族要先进设计文档并在角色清单登记，页面不能私造。

### profile 怎么选、为什么整份切换

主题由两条轴组成：颜色模式（light / dark）与对比度（normal / high），组合出 `ThemeProfile::Light`、`Dark`、`LightHigh`、`DarkHigh` 四个 profile，文件名分别是 `light`、`dark`、`light-high`、`dark-high`。调用 `Theme::prepare` 时传入你要的 profile；陈列室可以用 `--profile light|dark|light-high|dark-high` 直接选一个打开，见 [陈列室命令行](../../gelv/gallery/src/cli.rs)。

每个 profile 都必须独立、完整地声明全部 42 个颜色角色，缺角色不会从另一个 profile 回退；标量、排版、字体与抬升是共享角色，写在 `base.css`。切换主题等于整份替换快照：组件代码从不判断“现在是浅色还是深色”，只选 `color.bg.canvas` 这样的语义角色；换主题后间距、尺寸与布局几何不变，变的只有颜色。常规 profile 的文本对比度门槛是 4.5:1、必要图形 3:1，高对比 profile 提高到 7:1 与 4.5:1；状态层带 alpha 的颜色会先按 sRGB 编码值做 source-over 合成再算对比度。配色角色与状态层见 [color-surfaces.md](../design/liyunian-gelv/color-surfaces.md)，抬升配方见 [elevation.md](../design/liyunian-gelv/elevation.md)。

“跟随系统外观”不是第五个主题：应用外壳在创建宿主前决定用哪个 profile，主题运行时只接收明确的 `Theme` 快照，不查询操作系统。宿主运行期间主题不变；换主题用新的快照重新创建宿主即可（后面“运行时参数”会再看到这一点）。

### 改一个 token 会牵动什么

把 `base.css` 里的 `--space-4: 12dp;` 改成 14dp，所有用 `tokens::SPACE_4` 的地方一起变，比如按钮的水平内边距和字段 `ControlSize::Lg` 档的水平内边距（字段的 `Md` 档用的是 `space.3`）。你可以打开 [base.css](../../themes/base.css) 对照每个 token 的用途。改组件上的 `.gap(tokens::SPACE_3)` 则只影响那一个布局节点。两条路径都合法，区别是语义：角色 token 是全局约定，组件参数是局部结构。设计文档把“角色 token 存值、组件只引用”定为不变量（见 [theme-metrics.md](../design/liyunian-gelv/theme-metrics.md) 的语义命名约定与主题校验）；页面代码里写裸数字或裸颜色，在 Rust 类型上就过不去。

调值时有一点很实用：先确认你改的角色是否被多个语义共用。改 `space.3` 会同时移动字段中档内边距、列表行间距与页面布局；只对某一处有要求时，优先用已有角色组合或调整组件参数，而不是改动全局刻度。

想亲手确认这条链路，可以走三步：打开 [base.css](../../themes/base.css) 找到 `--space-4: 12dp;`，临时把它改成 16dp；用前面的 `prepare_theme` 准备主题并运行一个带按钮的页面；观察按钮水平内边距随之变化，再把值改回 12dp。这个练习的目的是让你看到：组件没有变、代码没有变，唯一的输入是主题快照里的那个值。

## 缩放参数：dp、UiScale 与取整边界

接下来是显示缩放的问题：在 125% 或 150% 的 Windows 显示设置上，1dp 的边框为什么不总是 1 像素？为什么“把字号单独放大”不是格律的参数？答案在逻辑单位与有效缩放的分工里。

### 有效缩放从哪来

布局、字号、间距、圆角与线宽全部用逻辑单位 `dp` 书写与计算。物理像素 = 逻辑值 × 有效缩放，而有效缩放由系统 DPI 缩放与应用缩放合成：`UiScale = 系统 DPI × 应用缩放`。类型是 `UiScale`，构造入口有三个：

| 入口 | 类型 | 含义 | 默认或约束 |
| --- | --- | --- | --- |
| `UiScale::new(effective)` | `f32 -> Result<UiScale, UiError>` | 直接给出有效缩放 | 必须有限且为正；`UiScale::ONE` 是 1.0，`Default` 也是 1.0 |
| `UiScale::from_app_scale(system_dpi, app_scale)` | `(f32, f32) -> Result<...>` | 系统 DPI × 应用缩放 | 两个因子都必须有限为正；例如 1.25 × 1.5 = 1.875 |
| `UiScale::recompute(self, previous_system_dpi, new_system_dpi, app_scale_override)` | `(f32, f32, Option<f32>) -> Result<...>` | 从当前有效缩放反推应用缩放再重算 | `None` 表示窗口移到另一台显示器时保留原应用缩放；`Some(scale)` 表示宿主切换了缩放档位 |

读回时用 `.effective()` 得有效倍数，用 `.app_scale(system_dpi)` 得应用缩放。`UiScale` 是不可变值：重算失败不会改动原值。适配层在创建宿主时用窗口系统 DPI 与应用缩放合成有效缩放；`recompute` 是提供数值重算的纯函数，跨显示器 DPI 变化后用 `recompute(previous_system_dpi, new_system_dpi, None)` 算出新值并整窗重建布局（不做“只缩一部分组件”）是设计条款，尚未接到窗口事件（见[待办](../todo.md)的已知缺口）。有效缩放的数学与取整责任见 [theme-metrics.md](../design/liyunian-gelv/theme-metrics.md) 第 4 节，实现注释在 [metrics.rs](../../gelv/ui/src/metrics.rs)。

### 缩放参数放在宿主哪里

`UiScale` 不写在主题文件里，也不是组件的参数，而是宿主的输入：

| 宿主 | 参数与默认 | 说明 |
| --- | --- | --- |
| `Host::new(theme, scene)` | `.with_app_scale(f32)`，默认 1.0 | 静态 `Box` 场景入口；开窗时按“窗口系统 DPI × 应用缩放”求有效值 |
| `ViewHost::new(theme, state, view, update)` | `.with_app_scale(f32)`，默认 1.0 | 带消息的页面入口；应用缩放变化在创建宿主时给出 |
| `ViewSession::new(...)` | 第二个参数是 `UiScale`，直接给有效缩放；测试通常用 `UiScale::ONE` | 测试会话不会乘系统 DPI 再算一次，传什么就是什么 |

这三处容易混：`with_app_scale` 收的是应用缩放因子，`ViewSession::new` 收的是已经合成好的 `UiScale`。另外，布局断点比较用的也是换算后的有效 dp：窗口逻辑宽度除以应用缩放。一个逻辑宽度 1280 的窗口在 150% 应用缩放下，可供内容比较的是约 853dp，而不是 1280dp。

### 取整为什么只发生在绘制边界

布局阶段全程用 `f64` dp，不在中间步骤按设备像素取整；取整、吸附到物理像素网格只发生在实际绘制边界，由适配层调用 `UiScale` 的 `snap_len`、`border_px`、`hairline_px`、`radius_px` 完成：

- `snap_len(dp)` 把长度乘有效缩放后四舍五入到整数物理像素（半值远离零），是线宽、圆角与网格吸附的唯一入口。
- `border_px(dp)` 给配置了边框的线宽取整后至少保留 1 物理像素，极小线宽不会消失成 0。
- `hairline_px()` 恒为 1 物理像素，与缩放无关，对应 `border.hairline` 的保留语义。
- `radius_px(radius, 宽, 高)` 先取整圆角，再夹到 `min(宽, 高) / 2`，所以 `radius.full` 在任意尺寸上都是完全圆，不会溢出盒子。

于是同样是 `border.1 = 1dp`，在 100%、125%、150%、200% 下画出的物理像素是 1、1、2、2；`space.3 = 8dp` 是 8、10、12、16；`space.5 = 16dp` 是 16、20、24、32。布局坐标不累积取整误差，命中测试再用同一份最终几何，因此你手算“边框会不会盖住内容”时只需按 dp 加，不必猜像素。`hairline` 在任何缩放下都是 1px，适合最细分隔线；需要随缩放变粗的线用 `border.1` 等普通长度。

格律只支持统一缩放，不提供“仅放大字号”的独立参数：无障碍文本放大通过统一缩放与可重排布局实现，字号仍来自 `type.*` 角色。不要自己把字号乘一个倍数——那会绕开主题的角色语义，也让测量与绘制对不上。

## 布局参数：尺寸规则、对齐与响应式

把页面骨架搭起来时，你几乎每一步都在回答“这个盒子占多少、剩下的给谁、窄了以后怎么办”。格律的布局参数都围绕 Box 的测量与排布协议工作：父给约束，子报尺寸，父再安排子矩形。理解了这两个阶段，`Hug`、`Fill`、`Fixed` 的差别就清楚了。

### 盒子怎样被测量和排布

一个 `Box` 的几何字段包括宽高规则、`min_width`/`max_width`/`min_height`/`max_height`、`padding`、`border`、`margin`、`radius`、`clip`；宽度与高度尺寸指 border box。缺省时：margin 为 0、min 为 0、max 为无限、padding 为 0、不裁剪；没有显式设置宽高的根盒子铺满视口，其余盒子在非根位置按 0 测量（布局原语与组件通常会显式给出 `Hug`、`Fill` 或 `Fixed`）。颜色、边框色与字体不属于几何字段，由 `Surface`、`Text` 等组件在绘制阶段处理。

`measure` 阶段传下 `Constraints`（最小/最大上下界与可用尺寸），子盒返回尺寸、基线与固有信息；`arrange` 阶段父层把最终矩形交给子盒再递归。测量不能读兄弟位置、不能有副作用；同一内容、样式、约束与缩放必须得到同一结果。文本的 `Hug` 是受约束的测量：宽度有限时先按可用宽度换行，再得到高度。原始规则见 [box-model.md](../design/liyunian-gelv/box-model.md) 第 2、3 节。

### SizeRule：Hug、Fill、Fixed

宽高都接受 `SizeRule`，三种规则与常见默认如下：

| 规则 | 构造 | 含义 | 默认出现的地方 | 后果与建议 |
| --- | --- | --- | --- | --- |
| `SizeRule::Hug` | `SizeRule::hug()` | 按内容固有尺寸收缩；有限宽度下可换行或由子布局收窄 | `HStack`、`VStack`、`Grid`、`Frame` 的宽高默认值；`Button`、`Image` 宽度默认；`Surface` 默认 | 内容多宽就多宽，不抢占剩余空间；文本会按可用宽度换行。希望按钮按标签自然宽时保留它 |
| `SizeRule::Fixed(Token<Length>)` | `SizeRule::fixed(token)` | 固定逻辑长度，只能来自长度 token 或布局层算出的长度 | 控件高度（`size.control.*`）、分隔线、`IconButton` 默认命中边长 | 不受父剩余空间影响；最小/最大约束仍会夹取。不要用裸数字，选语义 token |
| `SizeRule::Fill(FillWeight)` | `SizeRule::fill(weight)` | 沿父布局对应轴争取剩余空间，按权重分 | `Adaptive`、`SplitPane`、`ScrollArea`、`VirtualList` 默认 `Fill(1)`；`ListRow`、Tabs 等内部填满 | 必须在有确定可用空间的轴上使用；无界轴上使用会得到 `Overflow.unbounded_fill` 诊断而不是猜一个高度。撑满不是隐式行为，要显式写 |

`FillWeight` 是正整数相对权重，不是像素或百分比：`FillWeight::ONE`/`TWO`/`THREE` 是常用常量，`FillWeight::new(0)` 归一为 1。主轴分配算法是：先测量非 `Fill` 项（`Hug` 与 `Fixed`）并计入 margin，扣除 gap、margin 与已定尺寸，再把剩余空间按权重分给 `Fill` 项；分配后夹进各自的 min/max，被夹掉的余量在仍需空间的 `Fill` 项之间重新分配，直到稳定。最小尺寸之和已经超过可用空间时保留最小尺寸并报告溢出，由滚动或裁剪层处理，不产生负尺寸，也不自动缩字体。

选择规则可以记成一句话：**不知道多大、由内容决定就用 `Hug`；要占满或按比例分剩余空间就用 `Fill`；由语义 token 规定固定尺寸就用 `Fixed`。** 一个 `HStack` 里只有 `Fill` 项参与剩余空间分享，`Hug` 项不参与；交叉轴要撑满也要子项自己写 `Fill`，宿主不会偷偷拉伸按钮或输入框。

### 对齐、gap 与 Margin

`HStack` 的主轴是 x、`VStack` 的主轴是 y。它们默认无 gap、主轴 `Start`、交叉轴 `Start`、宽高 `Hug`，和 `Grid`、`Frame` 的默认一致。对齐参数是闭集：

| 参数 | 类型与取值 | 默认 | 视觉/行为后果与建议 |
| --- | --- | --- | --- |
| 主轴对齐 | `MainAxis::{Start, Center, End, SpaceBetween}` | `Start` | 剩余空间为负（内容溢出）时四种都退化为 `Start`，间隙不为负；只有剩余为正时 `SpaceBetween` 把空隙均分到相邻项之间。`SpaceBetween` 能解决等距分布时，不必再加 `Spacer` |
| 交叉轴对齐 | `CrossAxis::{Start, Center, End, Baseline}` | `Start` | `Center`/`End` 在剩余为负时退化为 `Start`。`Baseline` 只对 `HStack` 有效：按各子项首行基线对齐，无基线的盒子用底边回退；`VStack` 用 `Baseline` 是静态校验错误（「VStack 不支持基线对齐（只有 HStack 支持）」） |
| gap | `.gap(Token<Length>)`、`.column_gap(...)`、`.row_gap(...)` | 无（0） | 只作用于相邻子项，首尾不加。优先用容器 gap 表达同层间距 |
| Margin | `Margin::all(token)`、`Margin::xy(水平, 垂直)`、`Margin::new(上, 右, 下, 左)` | 0 | 每条边来自间距 token；参与父布局空间计算，但不绘制、不算命中区域；不允许负值；同层 margin 不合并（没有 CSS 的 margin collapse），也不支持 auto margin。主要用于单个盒子的隔离修正，同层间距优先用 gap。`Box::margin(...)` 才生效，不要把它同 `padding` 混用 |

`padding` 是盒子内边距（内容原点向内缩），`margin` 是盒子外的占位。`Box::padding(token)` 四边等宽；`Frame` 的 `padding` 与 `padding_x`/`padding_y` 互斥，后调用者生效。

### Grid 与 Spacer

`Grid` 是显式列轨道加自动行的二维排布，默认宽高 `Hug`、无行列 gap；`columns(...)` 必填，不设置或空迭代器会得到静态诊断「Grid 缺少列轨道」。它不提供 span、dense packing、命名区域或显式行轨道；需要跨列时用嵌套的 `HStack`/`VStack` 组合。列轨道是 `GridTrack`：

| 轨道 | 构造 | 行为 | 选择建议 |
| --- | --- | --- | --- |
| 固定列 | `GridTrack::fixed(token)` | 列宽取长度 token | 图标列、操作列、固定标签列 |
| 分数列 | `GridTrack::fraction(weight)` | 扣除固定列、`Auto` 列与列 gap 后按权重分剩余宽度；权重 0 归一为 1 | 让主要列吃掉剩余空间，左右对称就用相同权重 |
| 自动列 | `GridTrack::auto()` | 列宽取该列子项的最大固有宽度（含 margin） | 内容宽度适合由内容决定的小列 |

列宽解析顺序是：固定列取固定值，`Auto` 列先按内容固有宽度确定，然后剩余给 `Fraction` 列按权重分配，最后在最终列宽下重新测量换行与行高，行高取该行子项的最大高度。空间不足时遵守子项 min/max 并报告溢出；Grid 不自动隐藏或重排。

`Spacer` 是零内容的 `Fill` 项，用 `Spacer::new()` 创建。放在 `HStack`/`VStack` 里时只沿主轴吃掉剩余空间，交叉轴不拉伸；放在 `Grid` 单元里填满列宽，对行高按零内容贡献；作为根元素或 `Adaptive` 方案时填满可用宽高。多个 `Spacer` 按权重 1 等分剩余空间。它不画背景、不接收输入，常见用法是把一组操作推到行尾；不要拿它当 margin 或固定宽度占位，已经用 `SpaceBetween` 表达的就不要再叠两个 `Spacer`。

### SplitPane 与 SplitRatio

`SplitPane` 把矩形沿水平或垂直方向切成两个窗格，中间是可拖拽分隔条，用来搭列表/详情、导航/内容、三栏工作台等结构。构造是 `SplitPane::new(direction, state)`，`SplitDirection::Horizontal` 表示左右两窗格与竖直分隔条，`Vertical` 表示上下两窗格与水平分隔条。

| 参数 | 类型 | 默认 | 行为与建议 |
| --- | --- | --- | --- |
| `SplitRatio` | `SplitRatio::percent(u8)` 或 `SplitRatio::HALF` | 没有隐式默认，创建 `SplitState` 时给出 | 百分比夹到 `1..=99`，0 归为 1、≥100 归为 99；`HALF` 是 50%。用 `SplitState::new(ratio)` 创建共享句柄 |
| `min_first` / `min_second` | `Token<Length>` | `SPACE_7` = 32dp | 两窗格各自的最小尺寸；调整与容器缩小时都不得突破。两最小值之和超过可用内联尺寸时保留最小值并报告溢出诊断，不产生负尺寸 |
| `draggable` | `bool` | `true` | 设为 `false` 时不响应拖拽与键盘调整；需要锁死分栏比例时用它 |
| `divider_name` | `AccessibleName` | 「调整窗格大小」 | 分隔条的可访问名称，也是焦点目标的名称；有多组窗格时起一个能区分位置的名字 |
| `width` / `height` | `SizeRule` | `Fill(1)` / `Fill(1)` | 作为工作区主体时保留默认；嵌在内容宽度里时按需改 `Hug` 或 `Fixed` |
| `on_resize` / `on_reset` | 可选消息 `M` | 无 | `on_resize` 只在比例实际变化时入队；`on_reset` 在双击复位时入队。上层需要持久化窗格尺寸时监听它们 |

分隔条的视觉宽度来自 `border.1`（1dp），可命中区域至少 `space.3`（8dp），可向视觉线两侧扩展；键盘调整步长是 `space.5`（16dp），焦点在分隔条上时方向键、Home、End 可用。指针捕获从按下持续到松开，拖出分隔条甚至离开窗口仍追踪同一次拖拽；双击分隔条回到初始比例。容器变宽变窄时，状态句柄先尽量保持当前窗格实际尺寸，空间不足再按 min 约束压缩可收缩的一侧；是否需要折叠成单栏由上层 `Adaptive` 决定，`SplitPane` 自己不擅自隐藏窗格。`SplitState` 的克隆共享同一份状态，任一克隆上的调整或复位对所有克隆立即可见；它还有 `reset()` 与 `first_fraction()` 可读接口。完整契约见 [layout-responsive.md](../design/liyunian-gelv/layout-responsive.md) 第 7 节。

### Adaptive 与断点

窗口变窄时，微调间距和换行往往够用；真正需要“三栏换成单栏”这种结构变化时，用 `Adaptive` 在完整方案之间选择。断点来自 `layout.breakpoint.compact = 640dp` 与 `layout.breakpoint.expanded = 1024dp`；比较的是 `Adaptive` 所在容器可供内容使用的内联宽度，不是永远看窗口宽度：

| 尺寸类 `SizeClass` | 条件 | 建议的典型结构 |
| --- | --- | --- |
| `Compact` | 可用内联宽度 `< 640dp` | 单栏，导航收进标签或抽屉入口，列表与详情只显示一个 |
| `Medium` | `640dp ≤ 宽度 < 1024dp` | 两栏，保留导航与主内容 |
| `Expanded` | 宽度 `≥ 1024dp` | 三栏，导航、列表与详情并存 |

`Adaptive::new()` 默认宽高是 `Fill(1)`/`Fill(1)`，用 `.width(...)`/`.height(...)` 可改。`.compact(...)`、`.medium(...)`、`.expanded(...)` 三个方案都必填，缺任何一个都是静态校验错误；方案是完整的 `Element<M>`，通常内部用 `SplitPane`、`Tabs` 等搭出该宽度下合法的布局。只有选中方案会被挂载：未选方案不参与测量、排布、命中与语义绑定，因此不会悄悄绑定句柄或抢焦点。尺寸变化导致重选方案时，父层状态与 `TextInputState`、`SplitState` 这些共享句柄按身份保留，同一控件仍是同一控件；新方案中没有原焦点节点时按焦点回退规则处理。

用 `Adaptive` 的前提是先让自然布局成立：能靠 `Fill`、`Hug`、min/max、换行与 gap 连续伸缩的，不必写三套方案；断点只是一个尺寸类选择，不是媒体查询字符串。把具体页面的三栏/两栏结构写在页面里，格律只提供原语与断点。原理见 [layout-responsive.md](../design/liyunian-gelv/layout-responsive.md) 第 8 节。

### 一段布局代码的参数位置

下面这段取自工作区样例的形状：页头是 `HStack`，靠一个 `Spacer` 把刷新按钮推到行尾；主体是 `SplitPane`，用 `Fill(1)` 占满剩余空间。真实样例里还会用 `Adaptive` 在三套方案之间切换，见 [workspace 样例](../../gelv/samples/src/samples/workspace.rs)。

```rust
use gelv_components::{
    Button, CrossAxis, Element, HStack, SizeRule, Spacer, SplitDirection, SplitPane, SplitState,
    Text, VStack, tokens,
};
use gelv_ui::box_model::FillWeight;

#[derive(Clone)]
struct AppState {
    split: SplitState,
}

#[derive(Clone)]
enum Msg {
    Refresh,
}

fn view(state: &AppState) -> Element<Msg> {
    let header = HStack::<Msg>::new()
        .gap(tokens::SPACE_3)
        .align(CrossAxis::Center)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("收件箱"))
        .child(Spacer::new())
        .child(Button::quiet("刷新").on_press(Msg::Refresh));

    let body = SplitPane::new(SplitDirection::Horizontal, state.split.clone())
        .first(Text::body("列表"))
        .second(Text::body("详情"))
        .min_first(tokens::SPACE_9)
        .min_second(tokens::SPACE_9)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE));

    VStack::<Msg>::new()
        .gap(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(header)
        .child(body)
        .into()
}
```

注意默认值在这里的作用：`HStack` 和 `VStack` 不写 `.width(...)` 时会收缩到内容宽度，所以页头和主体都显式写了 `Fill(1)`；页头子项不写宽度就保持各自的 `Hug`，只有 `Spacer` 吃掉剩余空间。`SplitPane` 的宽高默认已经是 `Fill(1)`，这里显式写出来是为了让意图一目了然；`HStack`、`VStack`、`Grid` 与 `Frame` 的默认则是 `Hug`，不写宽度就收缩到内容。

## 文本参数：角色、tone 与换行策略

列表里的一条标题太长，你希望它最多两行、末尾出现省略号；正文里的长 URL 在窄栏里又不想把整行撑破；而时间元信息应该始终一行不换。这些不是一回事，格律用 `Text` 上的几组闭集参数分别回答：角色决定字形与行高，tone 决定颜色，`wrap`、`overflow`、`align`、`max_lines` 决定文字在盒子里怎么排。

### 七个角色与七个 tone

`TextRole` 是闭集，对应 `type.*` 复合 token；每个角色一次性决定字体栈、字号、行高与字重，你不能再单独传字号或字体族：

| 角色（`TextRole` / 构造器） | token | 字号 / 行高 / 字重 | 字体栈 | 典型用途 |
| --- | --- | --- | --- | --- |
| `Heading` / `Text::heading` | `type.heading` | 22 / 32 / 600 | `font.ui` | 页面或大区标题 |
| `Title` / `Text::title` | `type.title` | 16 / 24 / 600 | `font.ui` | 面板、区块标题 |
| `Body` / `Text::body` | `type.body` | 14 / 22 / 400 | `font.ui` | 默认正文 |
| `BodyStrong` / `Text::bodystrong` | `type.bodystrong` | 14 / 22 / 600 | `font.ui` | 正文强调 |
| `Label` / `Text::label` | `type.label` | 13 / 18 / 500 | `font.ui` | 控件、表单标签 |
| `Caption` / `Text::caption` | `type.caption` | 12 / 18 / 400 | `font.ui` | 时间、元信息、说明 |
| `Code` / `Text::code` | `type.code` | 13 / 20 / 400 | `font.mono` | 代码、等宽数据 |

角色按用途命名，不按字体或字号命名。需要一个新角色时，正确做法是新增一个 `type.*` token 并同步登记，而不是在页面里写临时样式。角色值来自 [base.css](../../themes/base.css) 的 `text-style(...)` 复合声明，设计依据在 [typography.md](../design/liyunian-gelv/typography.md) 第 3 节。

`TextTone` 决定文字颜色，映射到 `color.text.*` 语义角色，默认是 `Primary`：

| tone | 颜色角色 | 使用建议 |
| --- | --- | --- |
| `TextTone::Primary` | `color.text.primary` | 默认正文、标题 |
| `TextTone::Secondary` | `color.text.secondary` | 说明与次要信息 |
| `TextTone::Muted` | `color.text.muted` | 弱化说明、占位性提示 |
| `TextTone::Disabled` | `color.text.disabled` | 禁用控件上的文字；不要把任意文字“调灰”成禁用观感 |
| `TextTone::Inverse` | `color.text.inverse` | 反色表面上的文字 |
| `TextTone::OnAccent` | `color.text.onaccent` | 强调色实心表面上的文字 |
| `TextTone::Danger` | `color.text.danger` | 危险语义文字与错误消息 |

文字颜色只做语义选择，不接收裸颜色。`Text` 上的 `.tone(...)` 只改变角色到语义色的映射，不会改变字号与布局；换主题时同一角色的几何保持一致。颜色角色与状态层见 [color-surfaces.md](../design/liyunian-gelv/color-surfaces.md)。

### 换行、溢出、对齐与最大行数

`Text` 与底层的 `TextLayoutRequest` 共用这些参数；`Text` 的构造器只开放 `tone`、`align`、`wrap`、`max_lines`、`overflow` 五项，不暴露字体、字号、字重、行高与字距：

| 参数 | 类型与取值 | 默认 | 视觉/行为后果与选择建议 |
| --- | --- | --- | --- |
| `TextRole` | `Heading`、`Title`、`Body`、`BodyStrong`、`Label`、`Caption`、`Code` | 由构造器决定 | 决定字体栈、字号、行高、字重；选最接近用途的角色，不要自建字号 |
| `wrap` | `TextWrap::{NoWrap, Word, Anywhere}` | `Word` | `Word` 在 UAX #14 合法断点与 CJK 禁则允许处换行，不硬切长 URL/长数字；`Anywhere` 在每个用户感知字符（grapheme cluster）边界都可断行，仍不在簇内部切；`NoWrap` 不换行，宽度不足时按 `overflow` 裁切或省略，并被视为单行标签，请求不再保留换行符。长串必须折行时选 `Anywhere`；短标签用 `NoWrap`；普通段落用默认 `Word` |
| `overflow` | `TextOverflow::{Clip, Ellipsis}` | `Clip` | `Clip` 在行或盒边界裁切，不改变显示文本；`Ellipsis` 用真正的省略号 U+2026 截断末行，省略号计入行宽。配合 `max_lines` 时，测量高度已按截断后的行数计算，绘制不会重新决定截多少行。希望“两行后省略”就同时设 `max_lines` 与 `Ellipsis` |
| `align` | `TextAlign::{Start, Center, End}` | `Start` | 行内水平对齐；没有两端对齐。文字按窄宽度折成多行、各行长短不一时，`Start`/`Center`/`End` 的差别才看得出来 |
| `max_lines` | `Option<usize>`，`Text::max_lines(n)` | 未设（不限行） | 达到上限后按 `overflow` 处理。`Text::max_lines(0)` 是非法值：`Element::validate()` 报「Text 的 max_lines 必须 ≥ 1」；直接排版（`request`/`layout`）把 0 按 1 行夹取，至少保留一行。只在确实要截断时设置 |
| `preserve_newlines` | `bool`（`TextLayoutRequest`） | `true` | `Word`/`Anywhere` 把换行符当硬换行；`NoWrap` 丢掉换行符并只当可选断点。`Text` 的请求根据 `wrap` 自动决定，无需手动切 |

还有一条容易被忽略的规则：`Text` 的语义文本永远是完整内容。省略号、裁切与换行只发生在排版结果里，不修改字符串；辅助技术读取完整文本。想给被截断的文本提供完整提示时，由外层组件（如 Tooltip 或行组件的标题）负责，不要截断原文。

### 测量与绘制为什么用同一个宽度

一个常见的界面 bug 是：文本测量时按窄宽度折成两行，绘制时却按自然宽度排成一行，于是末字莫名换行、省略号数量对不上。格律让布局内的 `Text` 叶在测量时把换行上界 `min(max_width, available_width)` 记录进运行时的 `TextWrapRecorder`，绘制重排复用同一个 `max_width`，测量与绘制两侧的缩放都取同一个 `f64` 应用缩放。因此 `Hug` 到自然宽的单行文本不会在绘制时把末字折到下一行；窄盒折行、省略号、`max_lines` 与对齐参考宽度在测量与绘制之间也一致。你不需要自己估文字多宽，也不要给 `Text` 外面再包一层“按字符数估算”的宽度——交给布局与排版去测。

文本省略与 `max_lines` 是排版结果的一部分，不属于布局层；布局只消费测量结果。文本在滚动区域里的换行与高度、焦点滚入等问题属于滚动与焦点系统，见 [scrolling.md](../design/liyunian-gelv/scrolling.md) 与 [focus-keyboard.md](../design/liyunian-gelv/focus-keyboard.md)。

### 一段文本代码的参数位置

```rust
use gelv_components::{Text, TextOverflow, TextTone, TextWrap};

let summary = Text::body(summary_text)
    .tone(TextTone::Secondary)
    .wrap(TextWrap::Word)
    .max_lines(2)
    .overflow(TextOverflow::Ellipsis);
```

如果这段文字需要始终占满一行并让过长部分省略，把 `.wrap(TextWrap::Word)` 换成 `.wrap(TextWrap::NoWrap)` 再把 `max_lines` 保持为 1（或不设而依靠单行）；如果要让长 URL 在窄栏里断行，用 `.wrap(TextWrap::Anywhere)`。排版与测量的完整规则见 [typography.md](../design/liyunian-gelv/typography.md) 第 4 至 6 节。

## 组件参数：尺寸档、状态与各自默认值

组件层的参数看起来最多，实际上大多落在两个问题上：这个控件用哪一档尺寸，以及它现在处于什么状态。把公共规格和状态语义先弄清楚，再看各组件自己的少量专属参数，就不必逐个背签名了。组件的调用语法与构造规则见 [component-api.md](../design/liyunian-gelv/component-api.md)，各内核组件的行为契约见 [kernel-components.md](../design/liyunian-gelv/kernel-components.md)，可访问名称与语义状态的约定见 [accessibility.md](../design/liyunian-gelv/accessibility.md)。

### ControlSize 与 IconSize

`ControlSize` 是控件尺寸档的闭集，`Button`、`IconButton`、`TextField`、`TextArea`、`Select`、`Checkbox`、`Switch`、`RadioGroup`、`Tabs`、`Spinner`、`Progress` 都用它；默认是 `ControlSize::Md`。列表行 `ListRow` 不用尺寸档，它通过 `fixed_height` 与行内边距控制行高。

| 档位 | 控件尺寸（`size.control.*`） | 图标槽 | 说明 |
| --- | --- | --- | --- |
| `ControlSize::Sm` | `size.control.sm` = 28dp | `size.icon.sm` = 16dp | 紧凑工具栏、小标签页 |
| `ControlSize::Md`（默认） | `size.control.md` = 32dp | `size.icon.md` = 20dp | 常规表单与按钮 |
| `ControlSize::Lg` | `size.control.lg` = 40dp | `size.icon.lg` = 24dp | 主操作、较大点击目标 |

`Button`、字段与勾选类控件的高度取 `size.control.*`；`Spinner` 借用 `size.icon.*` 决定圆环直径，`Progress` 借用 `space.1/2/3` 决定轨道厚度。图标槽由控件档位决定 `size.icon.*`，调用方不能再单独给图标传像素或另一个尺寸。按钮的水平内边距是 `space.4`（12dp）、图标与标签间距是 `space.2`（4dp）、圆角是 `radius.3`（6dp）、最小命中区是 `size.hit.min`（24dp）；字段的水平内边距随档位变化：Sm 用 `space.2`、Md 用 `space.3`、Lg 用 `space.4`。改字号不是尺寸档的职责：`Text::label` 仍是 13dp，不会因为按钮用了 `Lg` 就变大。

`IconSize` 是单独展示图标的尺寸档：`Sm`/`Md`/`Lg` 对应 `size.icon.sm/md/lg` = 16/20/24dp；`Icon` 组件默认 `IconSize::Md`。控制档位只改高度与图标槽，不改变命中区下限，也不改变标签字号。

### 状态参数：disabled、loading、selected、invalid、read_only、required

这些布尔参数本身很简单，真正需要理解的是“它们各自由谁设置、带来什么后果”：

| 参数 | 适用组件 | 默认 | 视觉与行为后果 | 选择建议 |
| --- | --- | --- | --- | --- |
| `disabled` | `Button`、`IconButton`、`TextField`、`TextArea`、`Select`、`Checkbox`、`Switch`、`RadioGroup`、`Tabs` 的标签项、`ListRow` 等 | `false` | 不聚焦、不激活、不发消息、不显示 hover/pressed；文字转 `TextTone::Disabled`；字段不显示错误、不暴露 invalid，说明仍可读，控件底色转 `bg.disabled`、边框转 `border.subtle`；整组禁用时所有选项不可聚焦不可选 | 暂时不可操作，且希望用户知道“现在不能用”时用它。焦点已经在控件上时，先为焦点安排去处再设 `disabled` |
| `loading` | `Button`、`IconButton` | `false` | 保持尺寸与焦点、暴露 busy 语义、阻止激活；按钮前置图标槽显示一个静态忙态圆点（不旋转），后置图标隐藏；quiet 变体在 loading 时也不画 hover/pressed | 保存、提交等异步进行中用它：尺寸不跳、焦点不丢、重复激活被挡住。不要用 `disabled` 代替 loading，否则焦点和尺寸语义都会变 |
| `selected` | `ListRow`、`Tabs`、`Select`（通过当前值）、`RadioGroup`（通过当前值） | `false` / 无选中 | `ListRow` 可交互行的选中由运行时状态层叠画 `color.state.selected`，非交互静态行直接以该 token 作背景；`Tabs` 用 `selected` key 决定唯一选中标签与挂载的面板；`Select`/`RadioGroup` 按当前值是否相等决定选中项 | 选中是父层业务状态，不要期待组件自己记住；列表里只有一个选中项时由父层统一更新 |
| `invalid` | `Checkbox`、`Switch`（直接参数）；`TextField`、`TextArea`、`Select` 由 `error` 推导 | `false` / 无错误 | `invalid` 只改变边框/语义，不改变尺寸、内边距、标签字号或字重。字段的 `error` 去空白后非空且未禁用即 invalid；错误消息取代说明，错误图标与 `Text::caption` danger 文案进入消息区并作为 live 播报；禁用时错误被抑制 | 校验失败时用字段的 `error` 传入可读文案，而不是只把边框变红；`Checkbox`/`Switch` 无内嵌消息区时用 `invalid` 配合外部说明 |
| `read_only` | `TextField`、`TextArea`、`Select` | `false` | 可聚焦、可选择、可复制，不改文本、不发 `on_change`；字段仍可显示错误；`Select` 保持可聚焦但触发控件不请求打开、列表强制不展开、不改变值 | 内容需要被阅读和复制、但不该被修改时用 `read_only`；完全不想让用户到达该控件才用 `disabled` |
| `required` | `TextField`、`TextArea`、`Select`、`RadioGroup` | `false` | 标签后显示一个 4dp 的图形标记（不进入可访问名称），`TextField`/`TextArea`/`Select`/`RadioGroup` 都把 `required` 写入语义状态；`RadioGroup` 写入的是组的 `FocusScope` 节点（`Role::RadioGroup`），选项节点不带该项 | 表单必填项用它，并在字段的错误消息里说明校验失败原因；不要用 `*` 文本自己画标记 |

字段的固定结构是 label → `space.2` → 控件 → `space.2` → 消息区。消息区始终预留一行 `type.caption` 的高度，空时用空格文本占位，所以出现或消失错误不会让下方布局跳动。这些约定见 [field-framework.md](../design/liyunian-gelv/field-framework.md)。

### 各组件的专属参数速查

下面把各组件最常用的参数与默认值放在一起。构造器名与 builder 名以当前公开 API 为准，想确认某个参数在哪个文件，可沿着类型名打开 [组件源码 lib.rs](../../gelv/components/src/lib.rs) 或对应模块文件。

| 组件 | 关键参数与默认值 | 行为与建议 |
| --- | --- | --- |
| `Button` | `primary`/`secondary`/`quiet`/`danger`；`size` 默认 `Md`；`disabled`/`loading` 默认 `false`；`width` 默认 `Hug`；`leading_icon`/`trailing_icon` 可选 | 标签纯文本兼可访问名称，空标签是静态校验错误；`on_press` 每次激活恰好一次，disabled/loading 不发。`quiet` 没有默认底色，适合列表内联动作 |
| `IconButton` | `new` 等价 `quiet`，另有 `primary`/`secondary`/`quiet`/`danger`；`size` 默认 `Md`；`disabled`/`loading` 默认 `false`；`width` 默认 `Hug` | 名称必填；Hug 时命中区为 `size.control.*` 的正方形且不小于 `size.hit.min`；`tooltip` 只是补充提示文本，不替代可访问名称 |
| `TextField` | `size` 默认 `Md`；`show_label` 默认 `true`；`required`/`read_only`/`disabled`/`clearable` 默认 `false`；`placeholder`/`description`/`error` 默认无；可带前后图标 | 句柄必须是 `TextInputState::single_line()`；`clearable` 在有文本且设置了 `on_change` 时显示「清除输入」按钮；宽默认 `Fill(1)` |
| `TextArea` | `size` 默认 `Md`；高度默认 `TextAreaHeight::rows(3)`；`show_label` 默认 `true`；`required`/`read_only`/`disabled` 默认 `false` | 句柄必须是 `TextInputState::multiline()`；Enter 插入换行，只有设置 `on_submit` 后才启用主修饰键加 Enter 的显式提交；行高取 `type.body` 行高，控件上下内边距取 `space.2` |
| `TextAreaHeight` | `rows(n)`（0 归一为 1）；`auto_grow(min_rows, max_rows)`（min≥1、max≥min，夹取） | 固定行数时高度恰为 n 行加内边距；自动增高时内容行数夹在 `[min, max]`，超过最大行数由内部滚动承载；不要传裸像素 |
| `Checkbox` | `checked` 默认 `false`；`indeterminate` 默认 `false`；`disabled`/`invalid` 默认 `false`；`size` 默认 `Md` | 标签是可见文本也是可访问名称，空标签报错；`on_change(Fn(bool) -> M)` 发送下一次的 checked 值；混合态只改呈现与语义，激活仍按选中约定发送 `true`；无 `on_change` 时激活不改值 |
| `Switch` | `checked` 默认 `false`；`disabled`/`invalid` 默认 `false`；`size` 默认 `Md` | 立即生效的开关；`on_change(Fn(bool) -> M)` 发送 `!checked`；轨道宽 Sm 用 `space.7`、Md/Lg 用 `space.8`，高取 `size.icon.*` |
| `RadioGroup` | `value` 为 `Option<V>`；`direction` 默认 `Vertical`（`Horizontal` 不自动折行）；`size` 默认 `Md`；`required`/`disabled` 默认 `false`；`error` 默认无 | 选项用 `RadioOption::new(value, label)`；`on_change(Fn(V) -> M)` 只在选到与当前值不同的启用选项时发一次；方向键在两方向下都可用并首尾环绕、跳过禁用项 |
| `Select` | `value` 为 `Option<V>`；`open` 默认 `false`；`size` 默认 `Md`；`show_label` 默认 `true`；`required`/`read_only`/`disabled` 默认 `false` | 选项用 `SelectOption::new(value, label)`；打开/关闭请求走 `on_open_change(bool)`，提交不同值且设了 `on_change` 时发 `on_change(V)` 并应由页面把 `open` 置假；同值提交只请求关闭；空选项是静态错误 |
| `Tabs` | `selected` 由父层给出；`size` 默认 `Md`；`width`/`height` 默认 `Fill(1)`；`label` 可选 | 每项用 `TabItem::new(key, label)`；只挂载选中标签的面板，未选面板不进元素树；`on_change(Fn(K) -> M)` 只在激活另一个启用标签时发一次；重复 key、selected 不在集合、选中标签缺面板都是静态错误 |
| `ListRow` | `selected`/`disabled` 默认 `false`；`fixed_height` 默认随内容（最小高度 `space.8` = 48dp）；`description`/`meta` 可选；`leading`/`trailing` 为任意 `Element` 槽位 | 标题必填且兼可访问名称；没有 `on_press` 时是非交互静态行，不显示按压反馈；有 `on_press` 时整行成为 `ListItem` 可按压目标；`description`/`meta` 是单行省略纯文本 |
| `Icon` | `size` 默认 `IconSize::Md`；`tone` 独立使用默认 `Primary`；默认为装饰性 | 图标名是 14 个闭集名字之一（如 `Icon::Close`、`Icon::Search`）；调用 `accessible_name` 后成为信息性图像，否则对辅助技术隐藏；尺寸只接 `IconSize` |
| `Image` | `fit` 默认 `Cover`；`radius` 默认 `radius.3`；`width`/`height` 默认 `Hug`；`on_load`/`on_error` 可选 | `Image::new(source, alt)` 为信息性，`Image::decorative(source)` 隐藏语义；不可聚焦、无点击；每个来源请求的加载/失败回调至多一次，失败占位不改变盒子尺寸 |
| `Badge` | `neutral`/`accent`/`success`/`warning`/`danger`；`dot` 默认 `false` | 文本用 `Text::caption`，空或仅空白是静态错误；状态点纯装饰，含义由文本承担；颜色不是唯一线索 |
| `Surface` | `flat`/`raised`/`overlay`/`modal`；`padding` 默认 0；`clip` 默认 `false`；`width`/`height` 默认 `Hug` | 只选语义抬升等级，配对的表面、边框与阴影由 `Box::elevation` 解析；`Surface::flat()` 无外阴影、靠底布区分；有内容时把子项链上 `.child(...)` |
| `Divider` | 方向 `horizontal`（默认）/`vertical`；`inset` 默认无；`decorative` 默认 `false` | 线宽取 `border.1`、颜色取 `color.border.default`；非装饰时包一层只声明 `Role::Separator` 的语义载体；纯装饰分隔才设 `decorative(true)` |
| `Dialog` | `open` 默认 `false`；`size` 默认 `DialogSize::Md`；`show_close_button` 默认 `false`；`dismiss_on_escape` 默认 `true`；`dismiss_on_outside_press` 默认 `true` | 可见标题必填且兼可访问名称；打开只能由页面把 `open` 置真；关闭时设了 `on_dismiss` 就只发 `on_dismiss(DismissReason)`，否则发 `on_open_change(false)`。危险确认建议关掉遮罩点击关闭（如 `dismiss_on_outside_press(false)`），并让「取消」成为初始焦点 |
| `DialogSize` | `Sm`/`Md`（默认）/`Lg` = 3/4/5 × `space.10` = 288/384/480dp | 宽度受浮层安全区与视口约束，不是固定像素；窄确认框用 `Sm`，内容较多的短任务用 `Lg` |
| `Popover` | `open` 默认 `false`；`placement` 缺省 Bottom/Start；`dismiss_on_outside_press` 默认 `true`；`focus_content` 默认 `false` | `content` 必填；非模态、无遮罩、无焦点陷阱；关闭协议同 Dialog：设了 `on_dismiss` 只发带原因的 `on_dismiss`，否则发 `on_open_change(false)`；打开消息由页面触发者负责 |
| `Menu` | `open` 默认 `false`；`placement` 缺省 Bottom/Start；`items` 至少一个动作项 | 触发器由页面提供并负责切换 `open`；面板是纵向 roving 菜单，Enter/Space 激活一次 `on_select(key)`；重复 key、空标签、空 key 是静态错误；关闭协议同 Popover |
| `Tooltip` | 无 `open` 状态与回调；文本必填且不能为空 | hover 进入后延迟 `TOOLTIP_SHOW_DELAY`（400ms）显示，键盘焦点触发立即显示；离开、失焦、Esc 或锚点丢失立即隐藏；不抢焦点、不可交互；文本只作为触发者的补充描述，不替代名称 |
| `Toast` / `ToastTone` | 构造器 `info`/`success`/`warning`/`danger`；`action(label, message)` 单槽位；`dismissible` 默认 `false` | `ToastTone` 决定播报等级：info/success/warning 为 polite，danger 为 assertive；设计上 tone 也决定状态图标，但当前实现只绘制消息、动作与关闭按钮，状态图标尚未绘制（见[待办](../todo.md)的已知缺口）；动作激活先发动作消息再按 ActionTriggered 结束；后设的动作覆盖先设的；空消息/空动作标签用 `Toast::validate()` 检查 |
| `ToastHost` | 用父层持有的 `ToastHostState<M>` 创建；`on_remove(Fn(ToastId, ToastEndReason) -> M)` 可选 | 队列、堆叠、计时与 live region 由宿主和运行时负责；无动作 Toast 默认停留 4s、带动作 8s，退场时长取主题 `motion.duration.fast`（默认 90ms，减少动态效果下立即结束）；关闭按钮不延长时长；`ToastHostState::push` 按到达顺序入队 |
| `Spinner` | 名称必填；`size` 默认 `Md`；`tone` 默认 `StatusTone::Accent` | 圆环直径取 `size.icon.*`；不确定进度以 `Role::Progress`、busy 状态暴露；减少动态效果下弧段停在静态起点，不请求动画帧 |
| `Progress` | 名称必填；`value` 默认 0；`indeterminate` 默认 `false`；`size` 默认 `Md`；`tone` 默认 `Accent`；`label` 可选 | `value` 归一化到 0..=1（NaN 归 0、越界夹取）；轨道厚度 Sm/Md/Lg 取 `space.1/2/3` = 2/4/8dp；`indeterminate(true)` 忽略 value；可见 `label` 同时成为可访问名称（覆盖 `new` 传入的名称） |
| `ScrollArea` | `axis` 默认 `Vertical`；`scrollbar` 默认 `Auto`；`width`/`height` 默认 `Fill(1)`；`on_scroll` 可选 | 内容槽必填，缺失时报「ScrollArea 缺少内容」；`ScrollBarVisibility::{Auto, Always, Hidden}` 中 `Hidden` 只隐藏视觉滚动条，滚轮、键盘与程序化滚动仍有效；`on_scroll` 只在偏移实际变化时触发，可节流但最终偏移准确。机制见 [scrolling.md](../design/liyunian-gelv/scrolling.md) |
| `VirtualList` | `item_height` 默认 `Estimated(space.10)`；`overscan` 默认 4；`width`/`height` 默认 `Fill(1)`；`auto_scope` 默认 `true`；`selected_key`/`typeahead`/`reveal_initial_active` 可选 | `item` 构建器与 `state: VirtualListState<K>` 必填；只实现视口可见项加 overscan 附近项和固定项；方向键/Home/End/PageUp/PageDown 移动内部活动项且不发消息，Enter/Space 或点击调用行自己的 `on_press`；重复 key 是运行时诊断 |

### 谁持有状态：受控参数与焦点归还

看几个具体例子会更清楚。`Checkbox::checked(false)`、`Switch::checked(false)`、`Select::open(false)`、`Dialog::open(false)`、`Tabs::new(selected, ...)` 里的选中 key，都是你在 `view` 里读父层状态传进去的值。用户点击复选框时，组件不会自己把 `checked` 改成 true：它调用 `on_change` 里的映射得到一条消息 `M` 入队；运行时的 `update` 把状态里的布尔值翻转；下一帧 `view` 再把新的 `checked(true)` 交给组件。如果你没有写 `on_change`，或者 `update` 没有改状态，界面就会保持原样——这是受控组件的约定，不是 bug。

浮层的打开也遵循同一规则，只是关闭协议多了一步。以 `Dialog` 为例：`open(true)` 只能由页面设置（通常来自某个按钮的 `on_press`）；按 Esc、点击关闭按钮或（在允许时）点击遮罩，浮层原语产生 `DismissReason`，组件把它映射成 `on_dismiss(reason)`，没有设置 `on_dismiss` 时则映射为 `on_open_change(false)`；你在 `update` 里把 `open` 置假，浮层进入 Closing，退场结束后才卸载。打开期间焦点被限制在模态作用域内并按初始焦点顺序落入；关闭后焦点归还打开它的那个触发者（如果它仍在），触发者不在了就回退到最近合法祖先或窗口默认焦点。这套焦点归还不是页面代码要手写的逻辑，它由焦点模型与浮层运行时承担；你只需要保证 `open` 状态与触发者仍在正确的重建后身份上。规则见 [overlays.md](../design/liyunian-gelv/overlays.md) 与 [focus-keyboard.md](../design/liyunian-gelv/focus-keyboard.md) 第 6 节。

`disabled` 与 `loading` 的差别也值得再强调一次：disabled 的控件不进入激活路径、不聚焦、不发消息；loading 保持尺寸与焦点、暴露 busy 语义、只是阻止激活。保存请求进行中把按钮设成 `loading(true)`，用户看得到尺寸不跳、焦点不丢，重复点击也发不出第二条保存消息；如果把它设成 `disabled(true)`，按钮外观会变成“不可用”，正在进行的异步反馈反而不见了。

### 一段表单代码的参数位置

下面是一个受控复选框和危险确认对话框的最小形状；消息在那里被产生，状态只在 `update` 里改变：

```rust
use gelv_components::{
    Button, Checkbox, Dialog, DialogSize, DismissReason, Element, SizeRule, VStack, tokens,
};
use gelv_ui::box_model::FillWeight;

#[derive(Clone)]
struct Settings {
    notify: bool,
    confirm_open: bool,
}

#[derive(Clone)]
enum Msg {
    ToggleNotify(bool),
    OpenConfirm,
    CancelConfirm,
    ConfirmDelete,
    DismissConfirm(DismissReason),
}

fn view(state: &Settings) -> Element<Msg> {
    let notify = Checkbox::new("新评论通知")
        .checked(state.notify)
        .on_change(Msg::ToggleNotify);

    let confirm = Dialog::new("删除这条记录？")
        .open(state.confirm_open)
        .size(DialogSize::Sm)
        .description("删除后无法恢复。")
        .dismiss_on_outside_press(false)
        .on_dismiss(Msg::DismissConfirm)
        .actions([
            Button::secondary("取消").on_press(Msg::CancelConfirm),
            Button::danger("删除").on_press(Msg::ConfirmDelete),
        ]);

    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_4)
        .child(notify)
        .child(Button::quiet("删除…").on_press(Msg::OpenConfirm))
        .child(confirm)
        .into()
}

fn update(state: &mut Settings, message: Msg, _sender: &gelv_ui::MessageSender<Msg>) {
    match message {
        Msg::ToggleNotify(notify) => state.notify = notify,
        Msg::OpenConfirm => state.confirm_open = true,
        Msg::CancelConfirm | Msg::ConfirmDelete | Msg::DismissConfirm(_) => {
            state.confirm_open = false;
        }
    }
}
```

这里没有任何一处由组件“记住”业务状态：复选框每次按下一个新值，对话框的打开来自 `on_press(Msg::OpenConfirm)`，关闭来自 `on_dismiss` 或按钮消息，`update` 是唯一改状态的地方。`Dialog` 的「删除」按钮是危险操作，`dismiss_on_outside_press(false)` 避免外部点击误关，`DialogSize::Sm` 让它保持窄确认框的宽度；焦点陷阱、初始焦点与归还仍由运行时完成。

## 运行时参数：ViewHost、Clock、ReducedMotion 与消息

页面能显示、能交互之后，你会开始关心更外层的事：窗口开多大、主题能不能运行中切换、动画在测试里怎么确定地结束、一条消息什么时候到达 `update`、怎么在测试里模拟点击和按键。这些属于宿主的参数，和组件参数不在同一张 builder 上。

### ViewHost 的窗口、主题与缩放

`ViewHost<S, M>` 把显式主题、初始状态 `S`、纯视图函数 `view(&S) -> Element<M>` 与更新函数 `update(&mut S, M, &MessageSender<M>)` 组合成一个窗口，默认值为：

| 参数 | 入口 | 默认 | 说明 |
| --- | --- | --- | --- |
| 主题 | `ViewHost::new(theme, ...)` | 无默认，必须给 `Theme` | 一个宿主运行期间主题不变；切换主题就是换一份已预热的主题快照并重新创建宿主 |
| 应用缩放 | `.with_app_scale(f32)` | `1.0` | 开窗时与窗口系统 DPI 相乘得有效 `UiScale`；非法值在 `run()` 时报错，不 panic |
| 减少动态效果 | `.with_reduced_motion(ReducedMotion)` | `ReducedMotion::Full` | 显式覆盖；读取系统「减少动态效果」设置尚未接入适配层（见[待办](../todo.md)的已知缺口），系统或应用偏好由应用外壳解析后传入。测试与确定性环境应总是显式给出 |
| 时钟 | `.with_clock(Arc<dyn Clock + Send + Sync>)` | `SystemClock` | 只驱动过渡运行时与 Toast、Tooltip 等计时，不读系统墙钟做动画判定 |
| 窗口 | 无公开尺寸参数 | 初始逻辑视口 1280×800 | 一个 `ViewHost` 打开一个可调整大小的真实窗口；窗口尺寸变化触发整窗重排与 `Adaptive` 重新选择，状态与共享句柄保留。窗口关闭后 `run()` 返回 `Ok(())`，之后 `MessageSender::send` 是无操作 |
| 静态场景入口 | `Host::new(theme, Box)` | `.with_app_scale(1.0)` | 只画 `Box` 场景，不带消息；页面请用 `ViewHost` |

`ViewHost::run()` 在开窗前检查应用缩放是否合法、初始视图能否通过 `Element::validate()` 与挂载检查；作者错误（空按钮标签、缺面板的 `Tabs`、缺内容的浮层等）不会进入业务错误通道，也不会以空白窗口继续运行。字体加载失败、窗口创建失败等基础设施错误同样返回可读的 `UiError`。主题、缩放、焦点模型、消息队列、过渡运行时与浮层宿主都属于这个宿主实例，没有全局可变主题或全局消息总线；一个进程只启动一次 GPUI 应用，每个宿主实例的状态只属于它自己。设计与实现边界见 [component-runtime.md](../design/liyunian-gelv/component-runtime.md) 第 5 节与 [runtime.rs](../../gelv/ui/src/runtime/mod.rs)。

### Clock 与 ReducedMotion

`Clock` 只有一个方法 `now() -> Duration`，返回距离时钟原点单调不减的经过时间。生产用 `SystemClock::new()`（以创建时刻为原点读操作系统单调时钟）；测试用 `ManualClock::new()`（停在 0，只在 `advance(by)` 或 `set(to)` 时变化，内部是原子值，可跨线程共享）。时钟显式传给动效运行时或通过 `.with_clock(...)` 注入宿主，没有全局可变时钟。这样过渡、Toast 超时、Tooltip 延迟与滚动条淡出都能在测试里用确定的时间推进验证，不必真实 `sleep`。

`ReducedMotion` 是两态闭集：`Full` 按过渡自己的时长与曲线运行；`Reduced` 下所有过渡立即到达目标并各入队一次完成事件，不产生过渡帧，之后新建的过渡也立即完成，切回 `Full` 不会恢复已完成的过渡。状态、焦点、命中区域与计时逻辑在两种模式下不变；`Spinner` 与不定进度的相位固定在静态起点，仍清晰表达“正在忙”，但运行时不把它计入连续帧请求。减少动态效果不是把动画时长改成 0 后再播一遍，而是直接取消过渡帧并保持状态语义立即成立。细节见 [motion.md](../design/liyunian-gelv/motion.md) 第 6 节。

### 消息怎样流动：消息上限与批处理

一次用户操作到界面更新，中间经过这样的路径：输入事件先归一成运行时命令；`Pressable` 的激活、文本输入回调、浮层关闭协议或定时器把消息 `M` 放进先进先出队列，或者你在后台工作完成后调用克隆出来的 `MessageSender<M>::send(message)` 入队；运行时逐条取出消息调用 `update(&mut S, msg, &sender)`，更新期间新入队的消息进入下一批；当前可处理的批结束后调用一次 `view(&S)`、校验并挂载；若队列还有消息，继续下一批与下一次重建，直到清空或达到**每帧处理上限 256 条消息**，剩余消息留到下一帧继续按顺序处理。一帧内可以处理多批并重建多次，但只布局、绘制并提交一帧；没有消息、没有输入、没有活动过渡或到期计时器时不请求帧。

这个上限的意义是防止应用自激的消息流饿死渲染：即使 `update` 每次都 `send` 一条新消息，渲染帧也仍会推进，剩下的消息按 FIFO 在下一帧继续。`MessageSender` 从不直接调用 `update`，入队与唤醒都是异步的；当 `M: Send` 时它自动可跨线程，非 `Send` 的页面消息只能在 UI 线程使用。宿主结束后，已经克隆出去的消息句柄仍可持有，但 `send` 变成无操作，不 panic。回调与挂载树的关系也要记清：重建后旧树的回调被丢弃，输入只分发给当前命中或焦点节点；已经入队的消息仍然有效。完整规则见 [component-runtime.md](../design/liyunian-gelv/component-runtime.md) 第 4.3、4.4 节。

### ViewSession 与输入脚本

`gelv_ui::testing`（仅 `test-support` 特性）里的 `ViewSession<S, M>` 在真实窗口上驱动与 `ViewHost::run` 相同的运行时，供确定性测试使用。它的默认与约束和 `ViewHost` 有几处不同，需要留意：

| 参数/方法 | 类型 | 说明 |
| --- | --- | --- |
| `ViewSession::new(theme, ui_scale, reduced_motion, clock, state, view, update)` | `Theme`、`UiScale`、`ReducedMotion`、`Arc<ManualClock>`、`S`、视图与更新闭包 | 第二个参数是有效 `UiScale`（测试通常传 `UiScale::ONE`），不是应用缩放因子；要求 `S`/`M: Clone + Send + 'static` 且闭包 `Send + 'static`；窗口固定 1280×800 逻辑视口；一个测试二进制只能创建一个会话，多次脚本与捕获复用同一窗口 |
| `sender()` / `state()` / `event_log()` | `MessageSender<M>` / `&S` / `&[String]` | `state()` 是最近一次命令后的状态克隆快照；`event_log()` 记录命令与脚本步骤，供失败产物写报告 |
| `run_script(&InputScript)` | `Result<ViewScriptReport, UiError>` | 按真实窗口输入路径派发脚本，逐步返回 `ViewStepReport { description, handled, frames_before, frames_after }` 与总帧数；每步后等待运行时空闲 |
| `advance_clock(Duration)` | `Result<(), UiError>` | 推进注入的 `ManualClock` 并处理到期工作，不真实等待；空闲时不产生帧 |
| `capture()` | `Result<ViewCapture, UiError>` | 先等待队列与帧稳定，返回 `image: CapturedImage`、`geometry: ViewGeometry` 与 `semantics: Option<Snapshot>`；几何报告包含 `profile()`、`ui_scale()`、`system_scale()`、`viewport_logical()`、`image_size()`、`nodes()`、`overlays()`、`scrollbars()` |
| `dispatch_action(&ActionRequest)` | `Result<ActionOutcome, UiError>` | 与真实窗口的无障碍动作共用入口，返回 `Handled`/`Rejected` 并更新状态；下一次 `capture().semantics` 反映新快照 |

`InputScript` 用链式方法追加步骤，坐标单位都是 dp：

| 方法 | 步骤 | 说明 |
| --- | --- | --- |
| `.key(keystroke)` | `InputStep::Key` | 一个完整按键（先按下再释放），语法与 `Keystroke::parse` 一致，如 `"tab"`、`"enter"`、`"space"`、`"escape"`、`"a"`、`"ctrl-a"` |
| `.click(x, y)` | `InputStep::Click` | 在 dp 坐标左键点击（先移动、按下、再释放） |
| `.scroll(x, y, dy)` | `InputStep::Scroll` | 在 dp 坐标滚动，`dy` 为 dp，负值向上 |
| `.move_to(x, y)` / `.hover(x, y)` | `InputStep::MoveTo` / `Hover` | 移动指针到 dp 坐标，走真实 MouseMove 路径，悬停由运行时指针模型处理 |
| `.pointer_down(x, y)` / `.pointer_up(x, y)` | `PointerDown` / `PointerUp` | 分开按下与释放，用于验证按下挂起、释放激活的控件 |
| `.ime_set_composition(text)` / `.ime_commit(text)` / `.ime_cancel()` | IME 步骤 | 纯输入表示；当前运行时把 IME 步骤当作显式 no-op（`handled = false`），仍刷新一帧维持脚本节拍 |

下面是一条真实窗口测试的形状：先注入手工时钟与 `ReducedMotion::Reduced`，捕获初始状态，再按 Tab 与 Enter，最后读回状态与几何。完整测试见 [confirm 样例测试](../../gelv/samples/tests/confirm.rs)。

```rust
use std::sync::Arc;
use std::time::Duration;

use gelv_samples::samples::confirm::{self, ConfirmMsg, ConfirmState};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{InputScript, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

fn run(theme: Theme, state: ConfirmState) -> Result<(), gelv_ui::UiError> {
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        state,
        confirm::view,
        |state, message: ConfirmMsg, _sender: &MessageSender<ConfirmMsg>| {
            confirm::update(state, message);
        },
    )?;

    let initial = session.capture()?;
    let _root = initial.geometry.node("/");
    session.run_script(&InputScript::new().key("tab").key("enter"))?;
    session.advance_clock(Duration::from_millis(100))?;
    Ok(())
}
```

`ViewSession` 的另一个常见用途是截图与几何回归：`capture()` 得到的 `ViewGeometry` 按元素身份路径报告 `Box`、`Text`、`Divider`、图像、图标与滚动视口的最终几何（逻辑 dp），`ViewCapture::write_failure_artifacts(dir, expected, log)` 会把 `actual.png`、`diff.png`、`geometry.json`、`semantics.json` 与 `report.txt` 写到指定目录。测试环境扩展的设计见 [component-runtime.md](../design/liyunian-gelv/component-runtime.md) 第 5.3 节。

## 测试与开发参数：环境变量

最后是一组不需要经过类型检查的参数：环境变量。它们不改变格律的设计语义，只影响测试窗口是否可见、基线是否被重写，以及开发治理脚本如何取锁、并发与记录日志。

### 测试窗口与基线更新

| 环境变量 | 生效范围 | 取值与行为 |
| --- | --- | --- |
| `GELV_VISIBLE_WINDOWS` | `gelv/ui` 的 `test-support` 构建 | 设为 `1`、`true`、`yes` 或 `on`（不区分大小写、忽略首尾空白）时，测试窗口恢复屏幕内居中、可激活的可见窗口；未设置时测试窗口在 `(-32000, -32000)` 离屏、不抢焦点、不占任务栏，仍正常出帧与渲染。非 `test-support` 的生产入口不受这个变量影响，默认可见。仅调试测试窗口时打开它，性能基线窗口会强制保持静默 |
| `GELV_UPDATE_BASELINES` | `gelv-ui` 的 `screenshots` 与 `text_draw` 测试 | 存在即进入基线更新模式，重写 Box 截图/几何与文本截图基线；需要逐张审阅差异原因，不能用来掩盖非预期变化 |
| `GELV_UPDATE_ELEVATION_BASELINES` | `gelv-ui` 的 `elevation` 测试 | 存在即重写抬升截图基线；它与 `GELV_UPDATE_BASELINES` 分开，避免把抬升基线与 Box/文本基线混用 |
| `GELV_ELEVATION_DEBUG` | `gelv-ui` 的 `elevation` 测试 | 存在时额外打印 `shadow deltas` 诊断，帮助核对不同缩放下的阴影深度 |
| `GELV_UPDATE_GALLERY_BASELINES` | `gelv-gallery` 的真实窗口测试 | 存在即重写陈列室的截图、几何与语义基线；同样必须逐项审阅差异 |

例如，在 PowerShell 里只看一次可见窗口：

```powershell
$env:GELV_VISIBLE_WINDOWS = '1'
cargo test -p gelv-ui --test screenshots
```

在分场会话里直接观察不同主题与缩放，可以用陈列室的命令行选项，不需要设置环境变量：`--profile light|dark|light-high|dark-high`、`--scale 100|125|150|200`、`--reduced-motion reduced|full`、`--list`、`--help`。命令行定义在 [陈列室命令行](../../gelv/gallery/src/cli.rs)。

### 开发治理脚本的环境变量

日常构建与测试走 `scripts/dev/` 里的包装器时，以下环境变量控制构建锁、并发、日志与进程归属；它们由包装器读取，或传给子进程作为 Cargo 环境。用法与锁协议的完整说明见 [scripts/dev/README.md](../../scripts/dev/README.md)。

| 环境变量 | 作用 | 默认或建议 |
| --- | --- | --- |
| `GELV_JOBS` | 包装器设置子进程的 `CARGO_BUILD_JOBS` | 未给 `-Jobs`、`GELV_JOBS` 与已有 `CARGO_BUILD_JOBS` 时为 4 |
| `GELV_SHARED_TARGET` | 设为 `1` 时把 `CARGO_TARGET_DIR` 指向 `.git/gelv-shared-target` | 默认不设置，每个 worktree 使用自己的 `target/`；共享 target 节省磁盘但会因 Cargo 文件锁阻塞、跨分支指纹失效 |
| `GELV_LOG_DIR` | 覆盖运行日志根目录 | 默认为 `<主工作树根>-logs`，即 `D:/Project/Liyunian-logs` |
| `GELV_LANE` / `GELV_TASK` | 记录到运行日志的 lane 与 task 标签 | `local` / `none`；也可用 `-Lane`/`-Task` 或 `-GelvLane`/`-GelvTask` 传入 |
| `GELV_EXTRA_ROOTS` | 进程治理额外识别的目录前缀，分号分隔 | 默认为空；只有仓库/worktree 之外的路径才需要 |
| `GELV_REPO_ROOT` | 让 `scripts/dev` 脚本在别处也能定位仓库根 | 默认由脚本位置推导 |

`scripts/dev/gelv-dev.ps1 -Run "<cargo 命令>"` 与 `scripts/dev/gelv-cargo.ps1` 会自动获取构建锁、把输出写入日志并恢复环境；合并到 `integrate` 前的短临界区才需要合并锁 `.git/integrate.lock`。这些是开发流程参数，不会进入构建产物，也不影响运行时的主题、缩放或布局。确定性测试环境、截图与几何回归的层次和职责划分见 [engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md) 第 3、4 节。

## 遇到问题时先查哪一层

参数体系熟悉以后，排查问题可以按“先归属、再取值、后后果”的顺序走，通常比逐个试参数快：

1. **先确认参数属于哪一层。** 颜色、间距、字号不对，先去 `themes/base.css` 或对应 profile 的 token 值里查；组件尺寸不对，查 `ControlSize`/`IconSize` 与对应 `size.*` token；布局分配不对，查 `SizeRule`、父级的 `gap`/对齐与约束；窗口整体比例不对，查宿主的 `UiScale` 与应用缩放；主题/缩放切换不生效，先看你是不是在运行中的宿主上调主题或缩放——它们都是创建宿主时给出的，换主题要换快照，换缩放要重开宿主。
2. **确认默认值是否是你以为的那个。** `HStack`/`VStack`/`Grid`/`Frame` 默认 `Hug`；`Adaptive`/`SplitPane`/`ScrollArea`/`VirtualList` 默认 `Fill(1)`；`Text` 默认 `Word` + `Clip`、不设 `max_lines`；`TextArea` 默认 3 行；`Dialog` 默认 `Md`、不显示关闭按钮、Esc 与遮罩点击都关闭；`Toast` 默认 `dismissible(false)`；`Icon` 默认装饰性。拿不准时看对应源文件的 `new`/构造器注释，或直接查上面的速查表。
3. **让校验先说话。** `Element::validate()` 的静态诊断（空标签、缺面板、缺内容、缺失列轨道、缺方案、绑定错误的多行或单行句柄、`Text::max_lines(0)`）会在开窗前或重建时给出可读错误；主题问题会在 `Theme::prepare` 时给 key 与位置。先修这些，再谈视觉微调。
4. **再检查缩放与取整。** 间距是 dp，1dp 在 125% 下是 1px、150% 下是 2px，`hairline` 恒 1px；圆角会被夹到 `min(宽, 高)/2`；`Fill` 在无界轴上会报 `Overflow.unbounded_fill` 而不是猜高度。用 `ViewGeometry` 或几何基线核对最终的 dp，不要靠截图目测猜数值。
5. **最后才调值或加角色。** 局部问题改局部参数；全局语义变化才改 token；确实缺一个语义角色时，先在对应设计文档登记，再在主题文件与角色清单里加入，而不是在页面里写裸值或临时样式。

把这五步当作排查顺序，参数就不再是散落在主题、组件和宿主里的名字，而是同一条从“值”到“几何”再到“帧”的链路。想回到各子系统的完整规则，从 [设计文档索引](../design/liyunian-gelv/README.md) 进入；想查一份能直接运行的组合，[workspace 样例](../../gelv/samples/src/samples/workspace.rs) 与 [表单样例](../../gelv/samples/src/samples/form.rs) 覆盖了布局、组件、浮层与受控状态的常见搭配。

继续阅读：[教程总览](README.md)。
