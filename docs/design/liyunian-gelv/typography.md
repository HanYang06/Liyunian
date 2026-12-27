# 排版

相关文档：[text-input.md](text-input.md) · [theme-metrics.md](theme-metrics.md) · [box-model.md](box-model.md) · [color-surfaces.md](color-surfaces.md)

## 1. 它是什么

排版子系统负责文字从字体资源到可绘制结果之间的全部规则：字体族与回退、排版角色、塑形、断行、对齐、截断、基线、测量与文字绘制。

它属于原语层，所有组件里的文字都走它。它**不负责**：

- 光标、选区、输入法组字、撤销重做、剪贴板（见 [text-input.md](text-input.md)）；
- 富文本、Markdown、HTML 邮件正文渲染（以后在各自上层实现）；
- 颜色语义本身（见 [color-surfaces.md](color-surfaces.md)）；
- 文本承载的控件外观（TextField、Button 等由组件层组合）。

## 2. 字体模型

### 2.1 字体角色

主题至少提供三类字体角色：

| 角色 | 用途 | 说明 |
| --- | --- | --- |
| UI | 界面正文、标签、标题 | 必须同时覆盖拉丁文字与中文，带确定的回退链 |
| Mono | 代码、数字对齐、诊断信息 | 等宽；中文可回退到 UI 中文字体 |
| Emoji | 表情与图形字符 | 无彩色 emoji 时回退到单色字形 |

具体字体家族、字体文件与授权是主题资产的内容，不写死在引擎里。主 UI 字体应当随应用打包（或来自经过验证的主题资产），不能完全依赖用户系统里碰巧存在的字体；系统字体只作为缺字回退。这样才能跨机器保持版式一致。

### 2.2 注册与回退

- 字体注册表以字体族名、字重、字形风格为索引；主题通过 token 引用族名，不直接引用文件路径。
- 每个族有一个有序回退链：覆盖拉丁、中文、符号、emoji；逐字形按链取第一个存在的字形。字体角色由 `FontStack` token 承载：有序字体族名列表，例如 `font.ui = ["Inter", "Noto Sans SC", "sans-serif"]`；列表顺序就是回退顺序，通用族名作为普通字符串放在末尾。
- 主题在启动渲染前让主 UI 字体就绪，避免首屏先用系统字体再闪成 UI 字体造成布局跳动。字体加载失败必须报错，不能默默换字体。
- 中文字体与拉丁字体混排时，以脚本分段回退；不把一个中文字符塞进拉丁字体碰运气。
- 字重按数值定义（如 400、500、600）。缺少指定字重时在同族中选择最近可用字重，并在调试阶段显式警告；合成粗体默认不启用。
- 字距调整（kerning）与常用连字按塑形引擎的默认结果开启；禁用某个特性必须由排版角色或局部显式设置，不靠全局关闭。
- 随应用打包的字体不能依赖系统回退：Windows 的 DirectWrite 回退只查询系统字体集合，经 `add_fonts` 注册的打包字体只能作为主字体被选中。排版层因此按脚本与字形覆盖在 `FontStack` 中定位打包字体，把它作为该文本段的主字体分段塑形，再把各段结果组成行；系统字体只作为最终缺字兜底，不承担主题指定的回退角色。栈的顺序仍是主题定义的语义顺序。
- Emoji 呈现序列优先于文字回退：`Emoji_Presentation=Yes` 的字符、带 `U+FE0F` 的序列、keycap 序列、区域指示符对、肤色修饰符序列与含 `U+200D` 的 ZWJ 序列，作为一个用户感知字符整体先路由到 `font.emoji` 的字体栈解析；不拆分，也不被 Inter 等 UI 字体里的单色同名字形抢先命中。默认文字呈现的符号（如不带 VS16 的 `❤`、`✓`）仍走 UI 或 Mono 字体。
- 彩色 emoji 只使用底座能实际绘制的彩色字形格式。当前打包的彩色来源是 Twemoji Mozilla 0.7.0（COLRv0；字体构建代码 Apache-2.0、Twemoji 图形 CC-BY 4.0，发布须随附署名与许可文本）。GPUI 0.3.0 的 DirectWrite 路径能绘制 COLRv0，不能绘制 COLRv1 paint（`Noto-COLRv1.ttf` 已实测无墨迹）与 CBDT/CBLC 位图彩色字形（不产生墨迹），这两类不能作为当前可用的彩色来源。Twemoji Mozilla 覆盖的 emoji 画成彩色；它不覆盖的较新 emoji 与 keycap 序列按 `font.emoji` 的顺序显式回退到 Noto Emoji 单色（GPUI 下 `1️⃣` 即走该回退），emoji 不以空白或缺字方框呈现。emoji 呈现序列的字体运行固定用 400 字重，避免 DirectWrite 对单字面字体模拟加粗。更换彩色 emoji 字体或渲染后端前，须重新实测字形覆盖、可绘制性与许可/署名义务，再更新本条款、主题链与记录。

## 3. 排版角色与 token

排版角色是复合 token（`TextStyle`，CSS 类型标签 `text-style`），由以下字段组成：

| 字段 | 含义 | 类型 |
| --- | --- | --- |
| font_family | 字体角色 token 的引用，例如 `var(--font-ui)` | `FontStack` 引用；必须引用 `font.*` 字体角色 token |
| font_size | 字号（逻辑单位 dp） | `Length`，非负 |
| font_weight | 字重数值 | `FontWeight`，1..=1000 的整数 |
| line_height | 行高（逻辑单位 dp） | `Length`，非负 |
| tracking | 字距（逻辑单位 dp） | `SignedLength`，可负 |

字体角色（`font.ui`、`font.mono`、`font.emoji`）是 `FontStack` token：有序的字体族名列表，代表完整的回退链，条目顺序与通用族名都来自主题文件。`FontFamily` 只表示单个族名，不承载链。

角色按用途命名，不按字体或字号命名。初版角色：

| 角色 token | 用途 | 初值（字号/行高/字重） |
| --- | --- | --- |
| type.heading | 页面或大区标题 | 22 / 32 / 600 |
| type.title | 面板、区块标题 | 16 / 24 / 600 |
| type.body | 默认正文 | 14 / 22 / 400 |
| type.bodystrong | 正文强调 | 14 / 22 / 600 |
| type.label | 控件、表单标签 | 13 / 18 / 500 |
| type.caption | 时间、元信息、说明 | 12 / 18 / 400 |
| type.code | 代码、等宽数据 | 13 / 20 / 400，Mono |

角色在主题文件里写成带类型标签的复合值，字段名与 JSON/TOML 的 `$type` 写法一致：

~~~css
--font-ui: ["Inter", "Noto Sans SC", "sans-serif"];

--type-body: text-style(
    font_family: var(--font-ui),
    font_size: 14dp,
    font_weight: 400,
    line_height: 22dp,
    tracking: 0dp
);
~~~

JSON/TOML 的等价写法是 `$type = "text-style"` 的对象，引用写成 `$ref`；字段类型、缺失与错误规则见 [tokens.md](tokens.md) §3.7。

初值是 token 数据，可以随视觉调整而变；角色名是语义契约。需要一个新角色时增加 token，不允许页面里出现裸字号数值或临时 TextStyle。

## 4. 文字布局模型

### 4.1 输入

- 文本内容（纯文本；富文本以后另算）；
- 一个 TextStyle token；
- 可选的最大宽度约束；
- 换行策略：NoWrap、Word、Anywhere；
- 对齐：Start、Center、End（v0 不提供两端对齐）；
- 最大行数（可选；`Text::max_lines(n)` 的 `0` 是非法值：`Element::validate()` 触发静态诊断「Text 的 max_lines 必须 ≥ 1」；`Text::request`/`TextLayoutRequest::max_lines(n)` 对 0 按 1 行夹取，即至少保留一行，避免非法值进入行截断算法）；
- 溢出策略：Clip 或 Ellipsis；
- 是否保留换行符（段落文本保留；单行标签不保留）。

### 4.2 结果

排版层返回：

- 测量尺寸（宽、高）与首行基线；
- 行盒（每行的范围与基线）；
- 塑形后的字形运行（供绘制）；
- 必要时用于命中测试的位置映射。

这些结果交给 Box 的测量阶段和绘制层；组件不自己估算文字宽度。

### 4.3 断行规则

- 遵守 Unicode 断行（UAX #14）与 CJK 的常见禁则：标点不落在不该落的位置，句读尽量随前文；具体禁则由底座的塑形/断行库或适配层保证，并写进排版回归测试。
- 不在一个用户感知的字符（grapheme cluster）内部断行；组合音标、ZWJ 序列、变异选择符随其基字符。
- Word 模式优先在空格、连字符和合法 CJK 边界断行；对不可断的超长串（URL、长数字、代码）不硬切，除非调用方选择 Anywhere。
- Anywhere 只在用户感知字符边界处断行，仍然不在 grapheme 内部切。
- NoWrap 不换行；宽度不足时按溢出策略裁切或省略。
- 换行不改变文本内容，不插入实际换行符；复制与输入状态仍以原文为准。

### 4.4 截断与省略

- 最大行数达到后，最后一行按溢出策略处理。
- Ellipsis 使用真正的省略号字符，不画三个点拼接的假货；省略号必须属于最终行宽。
- Clip 允许在绘制边界裁切，不能把字形篡改或缩小去挤进容器。
- 省略号不改变语义文本；辅助技术读取完整文本，显示完整文本的提示方式由组件组件负责（如需要）。
- 省略号与 `max_lines` 截断是排版结果的一部分：测量得到的高度已经按截断后的行数计算，绘制不重新决定截多少行；`max_lines` 截断后的末行与超宽行共用同一条省略号预算规则（省略号属于最终行宽，放不下时清空该行并标记截断）。

### 4.5 语言、混排与空白

- 拉丁、中文、数字、emoji 混排必须可测；双向文字由底座塑形/排版引擎处理。
- 不自动合并用户输入里的空格与换行；由调用方是否 trim 决定。显示字符串与编辑中的文本是同一份数据，不渲染层悄悄改。
- 空白字符按保留模式处理；组件的 placeholder 等文本也走同一套排版。
- 制表符不承担对齐布局用途；表格/列对齐由布局完成。

## 5. 绘制和颜色

- Text 组件接受语义 tone，例如 primary、secondary、muted、disabled、onAccent、danger；最终从 color.text.* 语义角色选择（tone `onAccent` 取 `color.text.onaccent`）。页面不传裸颜色。
- 文本绘制在设备像素比例下进行，不把文本先排成位图再拉伸；缩放/DPI 变化后重新塑形与栅格化。
- 字形抗锯齿与次像素定位由底座负责；排版层只保证几何与字形运行正确。
- 文本选择高亮属于输入/选择状态，使用 color.selection.*；不是排版角色的一部分。
- 文本实际占用的墨迹可以超出队列矩形（如字偶间距）；可点击区域仍按行盒/组件提供的矩形，不按墨迹轮廓。
- 布局内的 `Text` 叶把测量时的换行上界（`TextMeasure::wrap_width` = `min(max_width, available_width)`，有限时取非负）记录到运行时的 `TextWrapRecorder`/`WrapRecordingLeaf`/`TextWrapSlot` 中，绘制重排使用同一个 `max_width`，而不是测量后的自然内容宽；测量与绘制两侧的应用缩放都取 f64（`UiScale::app_scale_f64`），塑形字号约定相同。因此 Hug 到自然宽的单行文本不会在绘制时把末字折到下一行，窄盒折行、省略号、`max_lines` 与对齐参考宽度在测量与绘制之间一致。基础树与每棵浮层内容树各用独立的 `TextWrapRecorder`；文本输入叶的测量与占位/输入绘制使用同一口径。作为根挂载的 `Text` 由适配层按视口宽塑形绘制，不经过运行时 `TextMeasure`。

## 6. Text 组件

Text 是排版层暴露的展示组件：

- 语义构造器：Text::heading、Text::title、Text::body、Text::bodystrong、Text::label、Text::caption、Text::code（与 type.* 角色映射）。
- 可调项只限：tone、align、wrap strategy、max_lines、overflow；不允许直接设置字体族、字号、字重、行高、字距。`max_lines(0)` 按契约静态校验失败（`Element::validate()` 报「Text 的 max_lines 必须 ≥ 1」），直接排版（`request`/`layout`）对 0 按 1 行夹取。`Text` 提供 `content()`、`role()` 只读访问与 `request(max_width)`/`plan(&FontCatalog, &Theme)`/`layout(...)` 排版入口，不提供 tone/align getter，也不提供装饰性隐藏；静态文本语义由运行时按节点显式建立（见 accessibility.md）。
- 不接收回车提交、焦点或编辑事件；它只是可读文字。
- 文本为空时的处理由调用方决定；Text 不自动显示占位符。

## 7. 不变量

- 同一文本、角色、宽度约束、缩放、字体资产下，测量与断行结果确定；运行时测量与绘制使用同一换行上界与同一 f64 应用缩放口径，自然宽单行文本不会因绘制重新排版而把末字折到下一行。
- 排版层从不修改输入字符串的语义；折叠空白、省略号只发生在格式化/绘制视图中。
- 字形在用户感知字符内部不被切开；行盒和基线可被 Box 的测量/排布协议使用。
- 颜色只取语义角色，字号与行高只取 type token；组件不直接写入排版数值。
- 主字体未就绪时不开始显示首屏文字，也不回退到不可控的系统默认字体造成版式漂移。
- 打包字体在主字体路径按脚本分段生效；emoji 呈现序列整体走 `font.emoji`；彩色字形不可绘制时仍有可见的单色 emoji，不出现空白。

## 8. 验收

- 中文、英文、数字、全角标点、emoji、组合音标、ZWJ 序列各自与混排时，不出现缺字方框、断字错误或基线跳动。
- NoWrap / Word / Anywhere 与 Clip / Ellipsis、max_lines 的组合结果正确；省略号在预算宽度内。
- 字重缺失、字体缺失、字体加载失败分别按规则处理，调试阶段能看见警告。
- 100%、125%、150%、200% 缩放下文本测量和渲染一致，不出现先缩放后模糊。
- 用排版角色切换主题时，字号/行高不因颜色主题改变；高对比主题只影响颜色。
- 运行时布局内的 `Text` 叶在自然宽单行盒内不折行（body、caption、heading、label 等各角色与 `Pressable` 内容闭包/浮层内容/滚动裁剪内均成立），96dp 窄盒按可用宽度折行，`NoWrap + Ellipsis` 与 `max_lines(2) + Ellipsis` 的测量高度与绘制行数一致。
- 长中文正文、长 URL、纯英文混排与空字符串的 Text 均通过截图与测量回归。
- 打包字体在分段回退中作为主字体生效，不依赖系统回退集合；emoji 夹具（`❤️`、`⚠️`、`☀️`、`1️⃣`、`🇨🇳`、`👍🏽`、`👨‍👩‍👧‍👦`、`🧑‍💻`、`⭐`、`✅`、`❌` 与纯文字 `✓`、`❤`）按呈现序列整体走 `font.emoji`，彩色不可用时回退单色，无空白与缺字方框。

## 9. 交接

- 输入与编辑：[text-input.md](text-input.md)
- 长度与缩放：[theme-metrics.md](theme-metrics.md)
- 文本在盒模型里的测量：[box-model.md](box-model.md)
- 文本颜色与选中态：[color-surfaces.md](color-surfaces.md)
- Text 组件与控件：[kernel-components.md](kernel-components.md)

