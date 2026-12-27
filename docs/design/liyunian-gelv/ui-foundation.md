# 理与念 · 格律 UI 基座规格

相关文档：[foundation-scope.md](foundation-scope.md) — 基座边界与优先级。

## 名称

- 产品：理与念（Liyunian）
- UI 系统：格律（Gelü，代码命名 gelv）
- 正式全称：理与念 · 格律；日常称“格律 UI”。
- 格：格子、格式、规格。律：规律、节律。念头可以自由，界面得有格律。
- 中文文档写“格律”，拉丁文写 Gelü，crate、模块、目录与代码标识符用小写 gelv。

## 0. 一句话

在选定的原生 Rust 底座上，**格律**是只属于理与念的闭集 UI 基座：**token 是句柄，不是值；KV 文件只供数，原 token 管文件访问，驻留对象管从加载到可用的整个过程。**

不拥有：窗口、GPU 渲染、文字排版、输入法、剪贴板、无障碍树。
拥有：格律的 token 对象模型、主题文件访问、原语、组件、陈列室、验收测试。

## 1. 分层与边界

~~~text
KV 源（CSS 规范格式 / JSON / TOML）
    │  KV adapter：把格式变成扁平的 key -> RawValue
    ▼
SourceToken（原 token）：一份源/文件的访问柄
    │
    ▼
TokenStore（驻留对象）：挂载、覆盖、索引、类型转换、缓存、预热
    │
    ▼
Token<T>（token 对象/句柄）：变量持有它，不持有具体值
    │
    ▼
primitives -> components -> pages
~~~

- 只有一个原生 UI 底座；不在一个窗口里同时嵌两套 UI 框架。
- UI 与业务同进程、同语言、直接函数调用；命令/事件边界仍保留。
- 窗口、GPU、文字排版、输入法、无障碍交给底座；我们是它上面的设计系统，不是另一个通用 GUI 框架。

## 2. Token 对象模型

### 2.1 四种对象，四种职责

| 对象 | 是什么 | 知道 | 不关心 |
| --- | --- | --- | --- |
| Token<T>（句柄） | 带类型的轻对象：一个 key 加“期望类型 T” | 要哪个 token、想要什么类型 | 值是什么、存在哪、怎么读取 |
| 原 token / SourceToken | 一份 KV 源的访问柄 | 源的位置、用哪个 reader、挂载顺序 | 任何设计 token 的 key、类型、值 |
| KV adapter | 一种文件格式的归一化器 | 该格式如何解析 | 设计语义、主题、UI |
| TokenStore（驻留对象） | 一套主题从加载到可用状态的所有者 | 已挂载的源、索引、转换器、缓存 | 格式细节、页面、控件 |

**原 token 不是设计 token**，也不持有颜色或字号。它是访问一份 KV 源的入口；业务代码不能自己打开 token 文件。

### 2.2 “定义”就是代码里的 Token 变量

~~~rust
// ui/src/tokens.rs：不是注册表，只是有名字的 token 对象
pub const CSS_COLOR: Token<Color>  = Token::new("css-color");
pub const CARD_GAP:  Token<Length> = Token::new("space.card.padding");

// 使用处；theme 是已预热通过的主题快照
let color: Color  = theme.get(CSS_COLOR);
let space: Length = theme.get(CARD_GAP);
~~~

一个声明同时做两件事：

- **写给工具看**：rust-analyzer 能看到常量名、类型、文档、跳转和重命名；写 tokens:: 后有补全，传错类型直接报错。
- **写给运行时看**：对象里带着 key 和期望类型 T；theme.get(...) 时去驻留对象的缓存里取对应的 T。变量持有这个对象，对象解析成值。

Rust 与 Python 的区别只有一处：Rust 没有隐式求值，CSS_COLOR 不会自己悄悄变成 Color。取值要写 theme.get(CSS_COLOR)，把主题快照显式交进去。这不是多一层映射，只是 Rust 的语法；对象模型没有变。

- 不需要一份中央定义表，也不需要提前知道一共有多少 token。运行时只认 key；想获得 LSP 补全的 token，就给它一个 const 名字。
- 常量是声明，不是第二套注册表。加 token = 在 KV 里加值 + 在代码里声明名字；没有重复的枚举、映射或生成文件。
- 动态或批量场景仍可向 store 临时要无名字的句柄；那样仍可取值，只是 LSP 不知道它。正式设计 token 都应有 const 名字。
- LSP 给的是标识符、类型、跳转、改名，不是运行时的颜色预览；那需要额外的编辑器工具，与本模型无关。
- 句柄知道“我要哪个、期望什么类型”。具体值在驻留对象里找到、转换、缓存；Token<T> 是强类型句柄，不是裸 Any。

### 2.3 文件只要满足 KV

- KV adapter 的合约：读一个源，输出扁平的 key -> RawValue。嵌套结构由 adapter 展平成点分路径；带类型标签的复合值保持为整个值，不展平（JSON/TOML 写作 `$type`）。
- 主题规范文件是受限的 CSS 自定义属性方言：一个 `:root` 规则、扁平的 `--token-name: value;` 声明、`var(--token-name)` 引用、注释、方括号列表与带类型的复合值函数（`text-style(...)`、`shadow-layer(...)`、`elevation(...)`）。声明名的连字符对应 key 的句点（`--color-bg-canvas` 对应 `color.bg.canvas`）。不借用选择器、级联、继承、`calc()` 与 `var()` 回退；完整规则与正反例见 [tokens.md](tokens.md) §3.4。
- CSS（规范格式）、JSON、TOML 内置；JSON 与 TOML 是兼容与内嵌源格式，用 `$ref` 与 `$type` 表达引用和复合值。其他格式只有在提供了 adapter 后才可读。“任何格式”不等于“不用写读取器”，而是格式差异只能存在于 adapter 里，不能侵入 token 或 UI。
- 同一个 key 在多个源中出现：按原 token 的挂载顺序，后者覆盖前者。没有选择器、specificity、!important。
- 每个值最终要由类型转换器变成对象：Color、Length、SignedLength、Number、Duration、Easing、FontWeight、FontFamily、FontStack、TextStyle、ShadowLayer、Elevation 等。格式错误、类型不符、字段缺失或未知、缺 key 都是错误，不静默 fallback；复合值字段错误带 key 与字段路径。

### 2.4 原 token 就是文件控制口

- 宿主按顺序挂载原 token：base -> theme -> 可选的用户覆盖源。后挂载的覆盖前面的同名 key。
- 原 token 只控制“访问哪一份源、用什么 reader、处在什么顺序”。它不解析 token 语义。
- 业务页面、组件、脚本不直接读 token 文件；它们只持有代码里声明的 Token 句柄，运行时由驻留对象解析。
- 将来加用户主题，就是再挂一份原 token。控制层不关心里面有哪些 key，也不需要认识 Token 类型。

### 2.5 从加载、读取到可用化

1. **挂载**：宿主创建原 token，交给 TokenStore。
2. **读取**：每个源通过自己的 adapter 变成 KV 表；TokenStore 按顺序合并，建立索引。
3. **查值**：变量持有 Token<T>；向当前已准备的快照取值。需要时沿着引用找到目标 key，转换成 T 并缓存。
4. **预热（prepare）**：主题启用前，对这次主题实际会用到的句柄做一次性解析、类型转换和缓存。任何缺失、坏格式、类型不符都在这里失败，拒绝启用该主题。
5. **锁定**：预热后的快照不可变。渲染只读缓存，不读文件、不做字符串查找、不临时转换。
6. **切换**：切主题 = 切到另一份已预热的快照；不设全局“当前主题”可变变量，旧快照的句柄不会偷偷读到新主题的值。

预热这一步是“从加载读取到可用化”的控制点。没有全量表，就不能靠编译器拦截所有文件值，所以改为在主题可启用之前把本主题需要的 token 全部验证完。

### 2.6 从 CSS 借什么，不借什么

借：

- 纯文本主题文件（受限 CSS 自定义属性方言），可 diff、可审阅。
- CSS 自定义属性式的变量与引用，用来做别名和语义层；复合值用带类型标签的值形式表达。
- 有序覆盖，用来做主题。
- 一套生命周期处理所有 token：不按 token 写特殊加载逻辑。

不借：

- 选择器、specificity、!important、按 UI 树级联或隐式继承。
- CSS 的计算与动态能力：`calc()`、at-rule（`@import`、`@media` 等）、`var()` 回退、`env()`/`attr()`/`url()` 与原生颜色函数；token 值只有字面量、列表、带类型复合值与引用。
- 静默 fallback；未知变量拖到运行时才炸。
- 渲染时按字符串找 token；把全部值永远当字符串。
- 运行时全局可变主题。主题是显式传入的、已准备的快照。

### 2.7 取舍与代价

- 不做“全量定义层 + 编译生成所有 Theme 字段”：那是静态登记表，会让新增 token 变重，也不符合对象模型。
- 保持：文件控制不认 token 语义；token 不直接碰文件；调用侧只拿 token 对象或语义组件。
- 代价：类型检查主要发生在预热/主题切换时，而不是 Rust 编译器里。补偿手段是预热必须通过、测试覆盖主题，以及句柄保持强类型。

## 3. 调用侧的纪律

- 页面和业务层拿不到原始样式入口：不接收裸颜色、裸字号、裸 padding、裸圆角。只接受产品语义变体和 token 类型。
- 页面不打开 token 文件，不解析 KV，不写 key 字符串去查值。引用 tokens 模块里声明的 Token 对象，或者使用组件。
- 组件必须覆盖 default、hover、pressed、focus-visible、disabled、selected、loading、error 等状态。
- 缺一个设计值时，正确动作是向源里加值、拿一个新句柄，而不是在页面里写魔法数字。原始样式逃生口只存在于实验陈列室，不存在于业务代码。
- 状态专用 token 显式命名，例如 control.primary.bg.hover；由组件选 key，不靠选择器推导。

~~~rust
// 页面这样写
Button::primary("记下念头").size(ControlSize::Md)

// 页面写不出这种：ui crate 不导出原始样式入口
Button::new("记下念头").padding(13.0).color("#4f6bed")
~~~

## 4. 原语先行

- 盒模型与布局：Box、Stack、Grid、Split、Scroll、Spacer；padding/margin/gap/border、min/max/fill/hug、基线对齐。不让页面自己算像素。
- 排版：文字、富文本、选择；中日韩字体回退、行高角色、输入法安全。一律走 token 句柄，不写裸字体参数。
- 交互：点击目标、键盘激活、焦点作用域与遍历、指针捕获、拖拽、悬停/按下状态层。
- 浮层：tooltip、menu、popover、dialog、toast；锚定、避让、层级、焦点陷阱与归还、Esc 约定。
- 集合：虚拟列表/表格、键盘导航、选择。收件箱和长列表是刚需。
- 动效：Duration、Easing token；支持减少动态效果。
- 每个原语都必须向底座暴露状态与无障碍语义。

## 5. UI 底座：GPUI 0.3.0

格律的界面底座是 GPUI 0.3.0（Apache-2.0）。Windows 平台后端由 `gpui_platform = "=0.3.0"` 选择 `gpui_platform_windows 0.3.0` 与 `gpui_renderer_d3d11 0.3.0`（D3D11 渲染器）；底座构建要求 Rust 1.101.0。版本精确锁定，不跟随未审阅的底座更新。

选择 GPUI 的根据来自底座预检与擂台实测（见[选型记录](../../notes/2026-12-26-base-selection.md)）：原生 AccessKit/UI Automation 桥提供了可验收的无障碍树；DirectWrite 承担字形塑形、中文排版与输入法接线，断行由 GPUI 的 ICU 分段完成；taffy 布局、高斯 sigma 与正负 spread 的多层阴影、`uniform_list` 一万行虚拟化、PerMonitorV2 的多档 DPI 与真实窗口 `render_to_image` 的同机截图都已在擂台上成立。评估过的另一候选 iced 0.14 没有内置无障碍、圆角裁剪、高斯 sigma + spread 阴影与虚拟化，Box、排版、无障碍与浮层几乎全部要自建；它的工具链、无头截图确定性、CBDT 彩色 emoji 与 RGBA 嵌入优势不足以抵消这些缺口。

GPUI 提供窗口、GPU 绘制、平台文本系统、输入法与剪贴板接线、布局引擎和 UIA 桥；它不是组件库。格律仍在自己的一侧建立 Box 协议、排版层（字体注册、按脚本选择主字体、emoji 呈现路由、省略与基线）、文本编辑内核（含撤销/重做）、焦点与快捷键分发、浮层宿主与模态、滚动与虚拟化、动效运行时、语义树和全部内核组件。底座的具体限制分别落在 [box-model.md](box-model.md)、[elevation.md](elevation.md)、[typography.md](typography.md)、[accessibility.md](accessibility.md)、[engineering-foundation.md](engineering-foundation.md) 与本文 §7 的约定里。

## 6. UI 选型擂台（使用真实的 token 核）

同一张模拟页面：统一收件箱、阅读器、快速捕获、命令面板、模态框与浮层、可编辑输入区、长中文文本、一万行虚拟列表、浅色/深色/高对比、100/125/150/200% 缩放。

要记录：

- 视觉控制力、自定义控件的成本、页面调用处写了多少样式。
- 冷启动/热启动到可用、空闲和重负载内存、输入延迟。
- 中文排版、IME 组字、选区、剪贴板、撤销重做。
- DPI 缩放、字体回退、焦点与键盘、无障碍树冒烟。
- 改一个 token 能传播到哪里、有没有组件不跟随。
- 能否嵌入独立的邮件正文渲染面。
- token 系统冒烟：CSS 规范主题与 JSON/TOML 等价源都能读、复合值与嵌套引用可解析、覆盖顺序正确、预热能拒绝缺失、字段错误与错误类型。

结果用截图、数字和结论报告。选型原型是一次性的，不变成生产架构。

## 7. 邮件正文

邮件正文是带历史包袱的 HTML/CSS，比普通控件更硬。Windows 上 GPUI 0.3.0 的 D3D11 渲染器忽略原生视图，平台后端没有原生视图挂载，GPUI 本身也不渲染 HTML，原生嵌入不成立。

v0 明确接受早期降级：邮件阅读器用格律自己的文本排版呈现纯文本与受限内容（段落、引用块、代码块、长 URL 折行；远端图片按 [image-assets.md](image-assets.md) 的边界由上层决定是否加载），不承诺渲染任意 HTML/CSS。富 HTML 的交互式渲染作为上层独立高风险子系统放到业务期：可选路线是 WebView2 子窗口叠加（自管几何、DPI、层级、焦点与滚动，并处理它盖在 GPU 内容之上的浮层关系），或把 HTML 离屏渲染成位图/受限内容再显示（选区、链接、图片、无障碍与缩放重排都要另建）。这些路线不属于 v0 基座能力，也不作为进入 M5 的前置条件。

## 8. 实现顺序

1. 审阅并确认本规格，尤其是 Token<T> / 原 token / TokenStore 三个对象的边界。
2. 先实现与 UI 框架无关的 token 核：KV adapter、原 token、驻留对象、Token<T>、代码里的常量声明、预热、缓存。
3. 用这套真实的 token 核做 GPUI / iced 选型擂台，拍板底座。
4. 建格律的其余部分：原语、组件、陈列室、截图回归；代码命名统一在 gelv 命名空间下。
5. 才写业务页面。
6. 更后面：脚本调用同一套核心命令，不做 UI 自动化。

token 核的验收至少覆盖：CSS 规范源与 JSON/TOML 等价源得到相同结果、CSS 方言的读取错误带位置、复合值与字段路径错误、覆盖顺序、缺失 key、类型不符、循环引用（含复合值内部）、有符号长度字段、预热失败的主题不可启用、预热后的读取不碰文件和字符串查找。

---

本规格是方向约束，不是视觉定稿；数值表与组件设计由系列中的专门文档承载（见 [README.md](README.md)）。
