# 排版

相关文档：[text-input.md](text-input.md) · [theme-metrics.md](theme-metrics.md) · [box-model.md](box-model.md) · [color-surfaces.md](color-surfaces.md)

## 1. 范围与分工

排版子系统规定文字从字体资源到可绘制结果之间的全部规则：字体目录与覆盖、字体选择与回退、emoji 呈现路由、排版角色、塑形、断行、省略、对齐、基线、测量与文字绘制。它属于原语层，控件里的普通文字、字段文本、按钮标签与文本输入都通过它排版。

排版层不负责光标、选区、输入法组字、撤销重做与剪贴板，这些归文本输入子系统（见 [text-input.md](text-input.md)）；不负责富文本、Markdown 与 HTML 邮件正文渲染，它们属于各自的上层；不负责颜色语义本身（见 [color-surfaces.md](color-surfaces.md)）；也不负责 TextField、Button 等承载文本的控件外观，那由组件层组合。

## 2. 字体模型

### 2.1 字体角色与主题字体栈

主题至少提供三类字体角色：

| 角色 | 用途 | 说明 |
| --- | --- | --- |
| UI | 界面正文、标签、标题 | 覆盖拉丁文字与中文，带确定的回退链 |
| Mono | 代码、数字对齐、诊断信息 | 等宽；中文回退到 UI 的中文字体 |
| Emoji | 表情与图形字符 | 彩色字形不可绘制或未覆盖时回退到单色字形 |

主题把字体角色写成 `font.ui`、`font.mono`、`font.emoji` 三个 `FontStack` token：每个值是一个有序字体族名列表，列表顺序就是回退顺序，通用族名（如 `sans-serif`、`monospace`）作为普通字符串放在末尾。`FontFamily` 只表示单个族名，不承载回退链。

具体字体家族、字体文件与许可是主题资产的内容，引擎里没有硬编码的族名清单。主 UI 字体随应用打包，系统字体只承担最终缺字兜底，这样同一份主题在不同机器上得到同一版式。随仓库打包的字体资产包含 7 个家族 13 个字体面：Inter、Noto Sans SC、JetBrains Mono 各有 400、500、600 三档字重；Noto Emoji、Noto Sans Math、Noto Sans Symbols 2、Twemoji Mozilla 各有一个 400 字面。族名由主题字体栈给出，字体文件位于主题资产目录。

角色在主题文件里写成带类型标签的复合值，字体栈与排版角色的写法如下：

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

### 2.2 字体目录

`FontCatalog` 是平台无关的只读字体目录。`FontCatalog::from_bundled_dir(dir)` 递归扫描目录下全部 `.ttf`（扩展名大小写不敏感，按相对路径的 POSIX 形式排序），把每个文件解析成一个 `FontFace`；`FontCatalogBuilder::{add_bundled, add_external, build}` 从字节构造目录，供测试与需要从内存注册字体的调用方使用。扫描与目录都不加入任何系统字体。

`FontFace` 记录一个字体面（家族与字重）的覆盖与能力：

- 家族名取排版家族名（OpenType name 表 ID 16 优先，缺失时回退 ID 1）；字重取 OS/2 的 `usWeightClass`。
- 全部 Unicode cmap 子表合并为 `FontCoverage`，在内部保存为升序、互不重叠且已合并的闭区间；`contains`、`contains_codepoint`、`covers`、`missing_chars`、`codepoint_count`、`is_empty` 在该覆盖上查询。`covers` 只做逐字符 cmap 检查，不处理变体选择符与组合规则。
- `supports_keycap` 表示字体具备 keycap 序列所需的 GSUB 连字：存在一条连字，其首字形属于 keycap 基字符（0–9、#、*），其余成分恰为 U+20E3 的字形且不含 U+FE0F。`covers_emoji_cluster` 要求除 U+FE0F、U+FE0E 外全部码点都在 cmap 中，并在簇含 U+20E3 时额外要求 `supports_keycap`。
- `has_color_layers` 表示字体存在 COLR 表；`is_cjk_capable` 表示 cmap 含汉字“中”（U+4E2D），用于中文的脚本分段。
- `source` 是 `FontSource::Bundled { file }` 或 `FontSource::External { label }`；`is_bundled` 与 `label` 提供来源判断与标签。外部字体是可见条目，不参与“打包族优先”的主字体选择。

`FontCatalog` 的访问器包括 `faces`、`len`、`is_empty`、`family_names`、`contains_family`、`weights`（某打包家族可用字重升序）、`face`（某打包家族指定字重的面）与 `face_for_weight`（按最近字重规则选面）。目录按家族、字重、来源标签排序，结果确定。解析或构建失败返回 `TypographyError`：

| 变体 | 触发条件 | `Display` 文本 |
| --- | --- | --- |
| `Io { path, message }` | 目录或字体文件读取失败 | `读取字体失败 {path}: {message}` |
| `InvalidFont { file, reason }` | sfnt 无法解析、缺家族名，或出现重复的家族与字重 | `字体 {file} 无效: {reason}` |
| `NoFonts { dir }` | 扫描目录里没有任何 `.ttf` | `字体目录 {dir} 里没有 .ttf 文件` |
| `InvalidConstraint { reason }` | 布局约束非法，例如负的或非有限的 `max_width` | `排版约束无效: {reason}` |
| `InvalidShape { family, reason }` | Shaper 返回非有限或不可能的度量 | `Shaper 对字体 {family} 返回了无效度量: {reason}` |

### 2.3 呈现判定、字形分段与字体选择

文本先按扩展 grapheme cluster（Unicode UAX #29，由 `unicode-segmentation` 计算）切成用户感知字符：组合音标、ZWJ 序列、肤色修饰符、区域指示符对与 keycap 序列都留在同一个簇里，不会被拆开。`segment_text` 返回 `TextCluster { start, end, text, newline, emoji }`：`start`/`end` 是原文字节范围，`newline` 标记 `\n`、`\r` 与 `\r\n` 的换行簇，`emoji` 表示该簇按 emoji 呈现整体路由。

`is_emoji_presentation_cluster` 按固定顺序判定一个簇是否按 emoji 呈现：

1. keycap（基字符加可选的 U+FE0F 与 U+20E3，基字符为 0–9、#、*）判为 emoji；
2. 含 U+FE0E 且不含 U+FE0F 的簇判为文字；
3. 含 U+FE0F 的簇判为 emoji（如 `❤️`、`⚠️`、`☀️`）；
4. 含 ZWJ（U+200D）且至少一个基码点具有 `Emoji_Presentation=Yes` 或为肤色修饰符的簇判为 emoji；
5. 含肤色修饰符且基码点具有 `Emoji_Presentation=Yes` 的簇判为 emoji；
6. 任一码点具有 `Emoji_Presentation=Yes` 的簇判为 emoji（含区域指示符、`⭐`、`✅`、`❌`、`👍` 等）；
7. 其余判为文字（`✓`、不带 U+FE0F 的 `❤`、字母、数字与普通标点）。

`Emoji_Presentation` 码位表对齐 Unicode 17.0 的 `emoji-data.txt`，以合并后的闭区间保存在排版核心；变体选择符、keycap、ZWJ、肤色与区域指示符的序列规则由上面的判定实现。

字体选择以簇为单位，按“呈现类别、字体栈、覆盖、字重”的次序决定：

- emoji 呈现的簇使用 `font.emoji` 的字体栈，请求字重固定为 400；文字簇使用角色自己的字体栈（`font.ui` 或 `font.mono`，经角色的 `font_family` 字段给出）与角色的请求字重。
- 按字体栈顺序只检查打包字体面，取第一个覆盖该簇的家族；中文簇（汉字、假名、谚文、全角标点与字母、CJK 符号等）额外要求字体面 `is_cjk_capable`，所以中文不会落进 Inter 或 JetBrains Mono，而是沿 UI 栈落到 Noto Sans SC。
- 同族内按最近字重规则取面：距离最小的可用字重优先；距离相同时请求字重不超过 500 取较轻、超过 500 取较重（450 在 {400, 500} 中取 400，550 在 {500, 600} 中取 600）。实际字重永远是目录里存在的字面，合成粗体不启用。实际字重与请求不同时记一条 `TypographyDiagnostic::WeightSubstituted { family, requested, used }`，按 `(家族, 请求, 实际)` 去重并保持首次出现顺序。emoji 运行在 Heading 这类 600 字重角色里仍是请求与实际都为 400，而同一行的文字运行保持 600。
- 没有任何打包字体面覆盖该簇时，运行交给系统或通用族兜底：兜底家族取当前字体栈里第一个不在目录中的族名，没有时取栈的最后一项；该运行标记为 `bundled = false`、`fallback = true`，实际字重等于请求字重（emoji 为 400），并记一条 `TypographyDiagnostic::MissingGlyph { cluster, fallback_family }`，按簇文本与兜底族去重。兜底族名来自主题栈，不硬编码；该族在运行机器上是否存在属于系统字体范围。

`plan_text_runs(catalog, theme, role, tone, text)` 返回 `TextRunPlan { style, runs, diagnostics }`，只做切簇、呈现判定与字体选择，不塑形也不测宽。`PlannedRun` 记录原文字节范围、文本、选中的家族、实际与请求字重、字号、行高、字距、语义颜色 token、`RunKind::Text` 或 `RunKind::Emoji`、`bundled` 与 `fallback`。相邻且字体属性相同（家族、实际字重、请求字重、运行类别、打包与兜底标记）且字节范围连续的簇合并成一个运行；换行簇不产生运行。`ResolvedTextStyle { role, tone, color_token, font_size, line_height, tracking, requested_weight }` 由 `resolve_text_style(theme, role, tone)` 从主题快照的类型化 token 读取。

### 2.4 彩色 emoji 与可绘制格式

彩色 emoji 只使用底座能实际绘制的彩色字形格式。打包的彩色来源是 Twemoji Mozilla 0.7.0（COLRv0；字体构建代码为 Apache-2.0，Twemoji 图形为 CC-BY 4.0，发布时随附带署名与许可文本）。GPUI 0.3.0 的 DirectWrite 路径能绘制 COLRv0，不能绘制 COLRv1 paint（`Noto-COLRv1.ttf` 不产生墨迹）与 CBDT/CBLC 位图彩色字形（同样不产生墨迹），这两类格式不作为彩色来源。

Twemoji Mozilla 覆盖的 emoji 画成彩色；它不覆盖的较新 emoji 与 keycap 序列按 `font.emoji` 的顺序显式回退到 Noto Emoji 单色。keycap 的判断来自 GSUB 能力：Twemoji Mozilla 的 keycap 连字形如“基字符 + U+FE0F + U+20E3”，而 GPUI 0.3.0 的 DirectWrite 路径会去掉 U+FE0F，导致 `1️⃣` 在 Twemoji 下塑形为无彩色层、无墨迹的字形；Noto Emoji 的连字是“基字符 + U+20E3”，能合成单色 keycap，所以 `1️⃣` 在 `font.emoji` 栈中跳过 Twemoji Mozilla、落到 Noto Emoji。emoji 呈现运行的请求与实际字重固定为 400，避免 DirectWrite 对单字面字体模拟加粗。

更换彩色 emoji 字体或渲染后端会改变字形覆盖、可绘制性与许可义务；这种更换以重新核对覆盖、可绘制格式与许可署名为前提，`font.emoji` 字体栈与本条的格式结论随之更新。

### 2.5 打包字体、系统回退与就绪

主字体来自随应用打包的字体面。启动阶段把打包字体目录下的全部 `.ttf` 通过 GPUI 的 `add_fonts` 注册进文本系统，排版目录也从同一批文件解析；这一步发生在窗口打开之前，首屏文字因此不会先用系统字体再闪成 UI 字体，也不会因布局变化而跳动。加载字体目录失败、目录里没有任何 `.ttf`、字体文件读取失败或注册失败都返回错误（适配层错误文本如 `加载排版字体目录失败: …`、`读取字体目录失败 …`、`assets/fonts/ 下没有找到任何 .ttf 字体: …`、`向 GPUI 注册打包字体失败: …`），不静默换用系统字体。

Windows 的 DirectWrite 回退只查询系统字体集合，经 `add_fonts` 注册的打包字体只有在被显式选中为主字体时才生效。适配层因此不为文本设置系统回退表：每个簇由排版层按脚本与字形覆盖在角色字体栈中选好打包家族，再以显式的 `family` 与 `weight` 塑形；打包家族在该段文本中作为主字体分段生效，系统字体只在没有打包族覆盖时作为最终缺字兜底。字体栈的顺序仍是主题定义的语义顺序。

非 `fallback` 的运行要求所选家族已出现在文本系统中，否则塑形阶段返回可读错误（`第 {line} 行第 {run} 个 run 的字体族不可用: {family}`）；`fallback` 运行交给 GPUI 的最后兜底解析，不静默换成另一个打包字体去冒充主字体。

## 3. 排版角色、tone 与 token

排版角色是复合 token（`TextStyle`，CSS 类型标签 `text-style`），字段如下：

| 字段 | 含义 | 类型 |
| --- | --- | --- |
| font_family | 字体角色 token 的引用，例如 `var(--font-ui)` | `FontStack` 引用，指向 `font.*` 字体角色 token |
| font_size | 字号（逻辑单位 dp） | `Length`，非负 |
| font_weight | 字重数值 | `FontWeight`，1..=1000 的整数 |
| line_height | 行高（逻辑单位 dp） | `Length`，非负 |
| tracking | 字距（逻辑单位 dp） | `SignedLength`，可负 |

字体角色（`font.ui`、`font.mono`、`font.emoji`）是 `FontStack` token；角色按用途命名，不按字体或字号命名。七个排版角色与它们的 token、用途、主题初值如下：

| 角色 token | `TextRole` 变体 | 用途 | 初值（字号/行高/字重，字体栈） |
| --- | --- | --- | --- |
| type.heading | `Heading` | 页面或大区标题 | 22 / 32 / 600，UI |
| type.title | `Title` | 面板、区块标题 | 16 / 24 / 600，UI |
| type.body | `Body` | 默认正文 | 14 / 22 / 400，UI |
| type.bodystrong | `BodyStrong` | 正文强调 | 14 / 22 / 600，UI |
| type.label | `Label` | 控件、表单标签 | 13 / 18 / 500，UI |
| type.caption | `Caption` | 时间、元信息、说明 | 12 / 18 / 400，UI |
| type.code | `Code` | 代码、等宽数据 | 13 / 20 / 400，Mono |

`TextRole` 是七个角色的闭集枚举，`TextRole::token()` 返回对应的 `Token<TextStyle>` 句柄，`TextRole::all()` 按上表顺序返回全部七个角色。初值是 token 数据，可以随视觉调整而变；角色名是语义契约。页面里没有裸字号、裸字距或临时的 `TextStyle`；新角色以在主题里增加 token 的形式出现。

文本 tone 只映射到 `color.text.*` 语义颜色角色，不接受裸颜色：

| `TextTone` 变体 | 语义颜色 token |
| --- | --- |
| `Primary` | color.text.primary |
| `Secondary` | color.text.secondary |
| `Muted` | color.text.muted |
| `Disabled` | color.text.disabled |
| `Inverse` | color.text.inverse |
| `OnAccent` | color.text.onaccent |
| `Danger` | color.text.danger |

`TextTone::color_token()` 返回对应的 `Token<Color>`。`resolve_text_style(theme, role, tone)` 把角色 token 的字号、行高、字重、字距与 tone 的颜色句柄合成 `ResolvedTextStyle`；排版角色切换只改排版数据，颜色主题切换只改颜色 token，版式尺寸不随颜色主题变化。JSON/TOML 的等价写法是 `$type = "text-style"` 的对象，字段引用写成 `$ref`，类型、缺失与错误规则见 [tokens.md](tokens.md) §3.7。

## 4. 文字布局模型

### 4.1 请求与默认值

排版输入是纯文本、一个排版角色与 tone、一个可选的宽度约束，以及换行、对齐、截断与溢出策略。低层输入由 `TextLayoutRequest` 承载：

| 字段 | 类型 | 默认值 | 含义 |
| --- | --- | --- | --- |
| `role` | `TextRole` | 构造时给出 | 排版角色 |
| `tone` | `TextTone` | `Primary` | 语义颜色 |
| `text` | `String` | 构造时给出 | 输入原文（不修改语义） |
| `align` | `TextAlign` | `Start` | 水平对齐：`Start`、`Center`、`End` |
| `wrap` | `TextWrap` | `Word` | 换行策略：`NoWrap`、`Word`、`Anywhere` |
| `max_lines` | `Option<usize>` | `None` | 最大行数；`None` 表示不限 |
| `overflow` | `TextOverflow` | `Clip` | 溢出策略：`Clip`、`Ellipsis` |
| `preserve_newlines` | `bool` | `true` | 是否把换行符保留为硬换行 |
| `max_width` | `Option<f64>` | `None` | 可用宽度（dp）；`None` 不按宽度换行 |

`TextLayoutRequest::new(role, text)` 给出上表默认值，并提供同名的链式设置方法。`max_lines(n)` 把 `0` 按 `1` 行处理；直接构造（`layout_text`）时行截断也把 0 夹到至少 1，非法行数不会进入行截断算法。`max_width` 只接受有限非负数，否则 `layout_text` 返回 `TypographyError::InvalidConstraint`（错误文本为 `max_width 必须是有限非负数，收到 {width}`）。`Text` 构建器是这份请求的语义封装，`Text::request(max_width)` 从 `wrap` 推导 `preserve_newlines`：`NoWrap` 得到单行标签（不保留换行符），`Word` 与 `Anywhere` 得到段落（保留换行符为硬换行）。

### 4.2 段落、硬换行与断行

文本按 grapheme cluster 切分后，换行簇（`\n`、`\r`、`\r\n`）是段落边界。`preserve_newlines` 为真时换行簇作为硬换行分隔段落，空段形成空行：`a\n\nb` 得到三行，中间空行宽度为 0、行高不变、基线取 strut；`a\n` 产生尾随空行。`preserve_newlines` 为假时换行簇被丢弃，只在 `Word` 模式作为可选断点，不渲染成空格，也不修改语义文本；没有任何可见字符时得到 0 行、0×0 的空布局。

`Word` 模式的断点来自 Unicode 断行算法（UAX #14）：把段落内可见簇拼成扁平文本取断点，再把断点位置映射回簇边界，落在簇内部的位置忽略；被丢弃的换行位置也作为可选断点。填行是贪心的：当前行加入下一簇就会超过 `max_width` 时，回退到本行最后一个合法断点；本行没有合法断点时继续吞入后续簇直到越过一个断点或到达行尾，因此长 URL、长数字与代码片段不会被硬切。CJK 的收尾与行首禁则由 UAX #14 的断点结果承担（标点与句读随前文）。

`Anywhere` 在每个簇边界都可断行，仍然不在簇内部切；单个簇比预算宽时独自成行，不会丢字。`NoWrap` 不按宽度换行；`preserve_newlines` 为真时仍按硬换行分行，为假时全部可见簇拼成一行。换行不改变文本内容，也不插入实际的换行符，复制与输入状态仍以原文为准。

排版不自动合并或裁剪用户输入里的空格与换行，空白按原样参与宽度与断行；制表符不承担列对齐，表格与列对齐由布局完成。双向文字的重排由底座塑形与排版引擎承担，排版核心不实现双向算法。组件的占位文字等文本也走同一套排版。

### 4.3 省略、截断、对齐与尺寸

`max_lines` 在行划分之后截断多出的行，并设置 `truncated`。`Overflow::Ellipsis` 下，任何超出 `max_width` 的行都会被按簇退让并放上省略号，不只限于最后一行；`max_lines` 丢行时末行也放省略号。退让从行尾开始，直到“行宽 + 省略号宽 ≤ max_width”；省略号是真正的 U+2026，单独构成一个 `LaidOutRun { ellipsis: true, kind: Text }`，家族取角色文字栈按覆盖率选中的字体。省略号计入行宽与 `content_width`，但不计入 `source_start..source_end`，语义来源范围保持被保留的原文，`LineBox.text` 是包含 U+2026 的显示视图。预算连省略号都放不下时，该行清空、不画省略号，但仍标记 `truncated` 与 `ellipsized = false`。没有 `max_width` 时只有 `max_lines` 截断会追加省略号。省略号不改变语义文本，辅助技术读取完整文本，完整文本的提示方式由承载组件决定。

`Overflow::Clip` 不修改显示文本，行宽可以超过预算，由调用方在绘制边界裁切；它只按 `max_lines` 截断行数。

对齐相对排版参考宽度计算：`max_width` 为 `Some` 时参考宽度等于该值，否则等于最宽行的实际宽度；`Start` 偏移为 0，`Center` 为 `(参考宽度 - 行宽) / 2`，`End` 为 `参考宽度 - 行宽`。溢出行的偏移可以为负，不额外裁剪。`TextLayout.size` 的宽度是参考宽度，高度是行数乘样式行高；`content_width` 是最宽行的实际推进宽度（含省略号，不含对齐偏移）。空文本的尺寸是 0×0。

### 4.4 行盒、基线与运行

每行是一个 `LineBox { index, source_start, source_end, text, width, height, baseline, top, offset_x, runs, ellipsized }`；`TextLayout { size, content_width, first_baseline, lines, truncated, diagnostics }` 汇总结果，`line_count()` 给出行数，`is_empty()` 表示没有任何行。行高恒等于角色的 `line_height`；行盒的 ascent 与 descent 取该行各簇度量的最大值与 strut 度量的较大者，基线为 `(line_height - (ascent + descent)) / 2 + ascent`（半行距），行顶是该行的 `top`，首行基线是 `first_baseline`。

strut 是空串的塑形度量，取角色文字栈中第一个打包家族（不要求覆盖具体字符），在行内没有可见簇或短行时参与基线计算；取不到打包家族时回退到字体栈首项并以请求字重记录。空文本不调用 Shaper，也不产生 strut 行。空行（如两个硬换行之间的行）以 0 宽度、0 宽度来源锚点进入结果，行高与基线仍按样式计算。

行内运行按原文顺序把“字体属性相同且来源连续”的簇合并为 `LaidOutRun { start, end, text, family, weight, requested_weight, size, line_height, tracking, width, kind, bundled, fallback, ellipsis }`；省略号运行追加在行尾，`start`/`end` 等于该行的来源终点。运行文本取自原文切片，换行被丢弃时对应的分隔符不进入行文本。编辑用到的命中位置来自行盒与逐簇推进宽度（见 [text-input.md](text-input.md) §8）。

### 4.5 错误与诊断

`layout_text` 拒绝非法约束与非法度量：`max_width` 非有限或为负时返回 `TypographyError::InvalidConstraint`；Shaper 返回的 `width`、`height`、`baseline` 中任一非有限，或 `width`/`height` 为负时返回 `TypographyError::InvalidShape`，`reason` 记录三项数值。

字体选择产生 `TypographyDiagnostic`：`WeightSubstituted { family, requested, used }` 与 `MissingGlyph { cluster, fallback_family }`，诊断按各自键去重并保持首次出现顺序，随 `TextLayout.diagnostics` 与 `TextRunPlan.diagnostics` 返回。诊断是确定性值，排版核心本身不输出到控制台；当前适配层也不打印诊断，只在布局结果中返回（调试构建展示一次的设计尚未接入，见 [docs/todo.md](../../todo.md) 的已知缺口）。

## 5. Text 原语

`Text` 是排版层暴露的展示原语，保存角色、内容与有限的语义可调项：

- 语义构造器 `Text::heading`、`Text::title`、`Text::body`、`Text::bodystrong`、`Text::label`、`Text::caption`、`Text::code` 分别对应七个 `type.*` 角色，内容参数为 `impl Into<String>`。
- 可调项只有 `tone(TextTone)`、`align(TextAlign)`、`wrap(TextWrap)`、`max_lines(usize)`、`overflow(TextOverflow)`。默认值是 `Primary`、`Start`、`Word`、无行数上限、`Clip`。
- 构建器不提供字体族、字号、字重、行高、字距、裸颜色或装饰性隐藏的入口；公开构建器守卫锁定 `impl Text` 的方法集合与签名类型白名单，只允许闭集语义类型、内容与几何参数，页面因此无法拼出裸样式文本。
- 只读访问器是 `content()` 与 `role()`；排版入口是 `request(max_width)`、`plan(&FontCatalog, &Theme)` 与 `layout(shaper, catalog, theme, max_width)`。`tone()`、`align()` 没有 getter，适配层需要样式时从 `plan(...).style` 读取 `ResolvedTextStyle`。
- `max_lines(0)` 是非法值。`Text` 保留原始行数，`Element::validate()` 对 `Text` 节点给出静态诊断 `Text 的 max_lines 必须 ≥ 1`；`request` 与 `TextLayoutRequest::max_lines` 对 0 按 1 行夹取，直接排版不把非法值带进行截断算法。
- `Text` 不接收回车提交、焦点或编辑事件，也不自动显示占位符；空文本的显示由调用方决定。静态文本语义由运行时按节点建立：`TextRole::Heading` 建 `Role::Heading`，其余角色建 `Role::Text`，名称是文本内容，内容为空或仅空白的文本不建语义节点（见 [accessibility.md](accessibility.md)）。

`Text` 实现 `From<Text> for Element<M>`，进入元素树时只携带自身，不在此塑形或断行；运行时在 lowering 时把它变成 Hug×Hug 的 `Box` 叶，内容测量交给 `TextMeasure`，绘制项由文本场景通道按同一份布局参数建立。

## 6. 塑形、测量与绘制

### 6.1 Shaper、MeasureShaper 与快照

排版核心通过两个抽象取得真实字形度量。`Shaper` 是可变借用的单 run 塑形接口：`shape(&mut self, &ShapeRequest<'_>) -> ShapeResult`；`ShapeRequest { text, family, weight, size_dp }` 表示一段连续文本（一个簇、空串 strut 或省略号 `…`，不跨行、不跨运行），`ShapeResult { width, height, baseline }` 以 dp 返回推进宽度（不含字距）、行盒高度与从 run 顶到基线的距离。排版核心按每个簇调用一次，把 `width + tracking` 累加为推进宽度，字距由核心按簇相加而不是由 Shaper 返回。

`MeasureShaper: Send + Sync` 是共享只读版本：`shape(&self, &ShapeRequest<'_>) -> ShapeResult`，供 Box 的 `LeafMeasure::measure(&self, …)` 与 `Arc<dyn LeafMeasure>` 使用。内部的 `SharedShaper` 把 `MeasureShaper` 转发成 `layout_text` 需要的 `&mut dyn Shaper`。真实窗口里 GPUI 的文本系统借用于窗口而不是 `Send + Sync`，所以适配层先把一次排版阶段实际发出的全部簇、空串与省略号请求录成 `ShapeTrace`，再用 `RecordedShaper::from_trace` 固化成纯值快照；快照按 `(text, family, weight, size_dp)` 查表，未记录的请求返回 NaN 度量，排版核心随后把它映射为 `TypographyError::InvalidShape`。

### 6.2 TextMeasure 与叶测量

`TextMeasure` 把公开 `Text`、`Arc<FontCatalog>`、`Theme` 与 `Arc<dyn MeasureShaper>` 组合成 Box 叶测量器（`TextMeasure::new`，`text()` 返回被测量的 `Text`）。`wrap_width(constraints)` 取 `min(constraints.max_width, constraints.available_width)`，有限时夹到非负，否则返回 `None`；`layout_for(constraints)` 以该换行宽度对 `text.request(wrap_width)` 排版并返回 `Result<TextLayout, TypographyError>`。

`LeafMeasure::measure(constraints)` 在内容区约束下返回 `MeasureResult`：`size` 是当前布局的 `content_width` 与总行高；`baseline` 是首行基线，无首行时等于高度，`has_baseline` 反映是否存在首行；最小内容宽度来自“`Anywhere`、宽度 0、不截断、保留换行”的布局并进入 `intrinsic.min_width`，自然宽度来自“不按宽度换行、不截断、Start 对齐”的布局，它与最小内容宽度的较大者进入 `intrinsic.max_width`；`overflow.width`/`overflow.height` 是内容相对 `min(max, available)` 限制的超出量，`unbounded_fill` 为假。排版错误在 `layout_for` 中保留详情，在 trait `measure` 中降级为 0×0、无基线；运行时在 lowering 时用 `typography_text_factory` 为每个 `Text` 叶新建 `TextMeasure`。

### 6.3 适配层 TextShaper 与文字绘制

适配层的 `TextShaper` 借用窗口的 `WindowTextSystem` 与一个 f64 应用缩放（`app_scale = UiScale / 系统 DPI`，即 dp 到窗口逻辑像素的倍数）。它实现 `typography::Shaper`：单簇用 `shape_line` 以显式 `family`、`weight`、字号塑形；空串 strut 用同族同字重的一个空格探测行盒，返回 `width = 0`、`height = ascent + descent`、`baseline = ascent`；省略号与普通簇走同一路径。`ShapeTrace` 记录请求、结果、解析出的实际家族与字重、字形总数、缺字形数（GlyphId 0）与彩色 emoji 字形数，供真实窗口测试读回一致性。

`TextShaper::shape_lines(&ShapeRequest, &RenderContext)` 把排版层的显式行与运行计划塑造成可绘制字形。它先校验请求不变量：字号与行高是有限正数，字距与每行 `offset_x`、`baseline` 有限，运行文本不含换行符，主字体族名非空，字重落在 1..=1000；任一不满足返回带行号或运行序号的 `UiError`。非 `fallback` 运行的主字体族在文本系统中不存在时，塑形返回可读错误（`第 {line} 行第 {run} 个 run 的字体族不可用: {family}`）；emoji 运行在此再次强制 400 字重。

绘制按簇定位以保持字距与基线跟排版结果逐位一致：每簇单独塑形，`pen_x` 从行的 `offset_x` 起步，每簇推进 `簇宽 + tracking`；每簇在行内的纵向位置取“行顶 + 排版行基线 - 该簇按行高计算出的自身基线”，使所有簇共享排版层算出的行基线；行内运行信息按解析出的实际字体与字重聚合。`ShapedTextInfo` 的宽度是各行 `offset_x + 行宽` 的最大值，高度是行数乘行高。GPUI 的文本运行没有 tracking 字段，整行一次绘制既没有字距也会引入跨簇字偶调整，所以绘制按簇进行；代价是跨簇的字偶调整与跨簇连字不参与排版结果，簇内的引擎默认字形选择保留。

`paint_text` 把已塑形的簇字形画进与 Box 相同的坐标系：文本原点按物理像素网格吸附后再换算回窗口逻辑像素；每个簇按 `x_dp`、`y_dp` 乘应用缩放定位到 canvas 原点并调用 `ShapedLine::paint`；节点带裁剪矩形时用物理像素吸附矩形加 `overflow_hidden` 容器裁切（只沿矩形，不切圆角）。文本不先排成位图，字形在绘制阶段按当前窗口缩放直接栅格化；缩放或 DPI 变化后重新塑形与栅格化。布局内的文本项在绘制时按 `max_width` 重排，重建与测量相同的折行、省略、截断与对齐参考宽度。字形抗锯齿与次像素定位由底座负责，排版层负责几何与字形运行正确；字形墨迹可以略微超出排版矩形，可点击区域仍按行盒或组件提供的矩形，不按墨迹轮廓。文本选择高亮属于输入或选择状态，使用 `color.selection.*`，不是排版角色的一部分。

公开 `Text` 的渲染通道在适配层按“先排版输出 `TextLayout`、再塑形、再逐簇绘制”执行：`render_text_scene` 对每项用 recording 的 `TextShaper` 调用 `text.layout`，把行与运行映射成 `Node::Text` 的显式行计划（每行的 `offset_x`、`baseline`、每簇 tracking、emoji 标记、省略号标记、`fallback` 标记与 tone 对应的颜色 token），再无留痕塑形并交给 `paint_text`，同时保留 `RenderedTextItem { layout, plan, color_token, shaping }` 供读回。排版失败或塑形失败以带项序号的 `UiError` 返回（`第 {index} 个文本项排版失败: …`、`第 {index} 个文本项塑形失败: …`），不 panic。

### 6.4 运行时测量与绘制的一致口径

运行时把 `Text` 叶降为 Hug×Hug 的 `Box`，`Box::content` 持有 `TextMeasure`；布局完成后同一份文本又被建立为文本场景项：原点取内容盒原点，裁剪取有效裁剪矩形，`max_width` 取测量时的换行上界而不是 Hug 后的最终内容宽。换行上界记在 `TextWrapRecorder` / `WrapRecordingLeaf` / `TextWrapSlot` 中：运行时在 lowering 时为每个文本叶分配一个记录槽，包装真实 `TextMeasure`，`measure` 时记录 `TextMeasure::wrap_width(constraints)` 后转发；最后一次布局对某个槽的调用就是该叶最终排布使用的换行上界。

测量录制与绘制现场使用同一个 f64 应用缩放口径（`UiScale::app_scale_f64`），字号换算为 `font_size_px = size_dp × app_scale`，簇宽除以同一 `app_scale` 回 dp；“盒宽等于测量自然宽”的单行文本因此在绘制重排时不会因舍入差把末字折到下一行，窄盒折行、省略号截断位置、`max_lines` 与对齐参考宽度在测量与绘制之间一致。基础树与每棵浮层内容树各有独立的 `TextWrapRecorder`；浮层内容文本项同样使用各自记录槽的换行上界。文本输入叶的测量走同一个录制塑形口径，文本输入场景项的 `max_width` 等于排版时的内容区宽度，占位与输入文本的测量行数与绘制行数一致。

作为根挂载的 `Text` 没有布局树，由适配层按视口宽度（`origin` 在窗口原点、`max_width` 为视口 dp 宽度、不裁剪）作为单个文本项排版并绘制，不经过运行时 `TextMeasure`。浮层、错误提示等适配层自带的文本项按显式 `max_width` 排版；所有文本项都由同一套字体目录、排版核心与 `TextShaper` 负责。

## 7. 不变量

- 同一文本、角色、宽度约束、缩放与字体资产下，测量、断行与运行计划确定；换行与省略只改变显示视图，不修改输入字符串的语义，也不插入实际换行符。
- 字形在用户感知字符内部不被切开；组合音标、ZWJ 序列、变异选择符、肤色与 keycap 随其簇整体选择字体与断行。
- 中文簇只落进具备汉字覆盖的字体面；打包字体在主字体路径按字体栈顺序分段生效，系统或通用族只在没有打包覆盖时作为最终缺字兜底，兜底产生 `MissingGlyph` 诊断。
- emoji 呈现序列整体走 `font.emoji`，固定 400 字重；彩色字形不可绘制或未覆盖时仍有可见的单色 emoji，不出现空白或缺失字形方框。
- 行高恒取角色 `line_height`；行盒与首行基线可供 Box 的测量与排布协议使用；行宽、`content_width`、省略号与对齐偏移都按同一套字形推进宽度计算。
- 颜色只取 `color.text.*` 语义角色，字号、行高、字重与字距只取 `type.*` 角色 token；排版层与组件里没有裸排版数值或裸颜色。
- 主字体未就绪时不开始显示首屏文字；字体目录或打包字体加载失败是错误，不静默换成不可控的系统默认字体。
- 运行时测量与绘制使用同一换行上界与同一 f64 应用缩放口径，自然宽单行文本不会在绘制重排时把末字折到下一行。

## 8. 相关文档

- 输入与编辑：[text-input.md](text-input.md)
- 长度、缩放与命中区：[theme-metrics.md](theme-metrics.md)
- 文本在盒模型里的测量与基线：[box-model.md](box-model.md)
- 文本颜色与选中态：[color-surfaces.md](color-surfaces.md)
- Text 组件与承载文本的控件：[kernel-components.md](kernel-components.md)
- 静态文本的语义与无障碍：[accessibility.md](accessibility.md)
