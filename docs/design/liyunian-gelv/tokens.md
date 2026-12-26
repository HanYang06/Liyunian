# Token 运行时

相关文档：[ui-foundation.md](ui-foundation.md) · [theme-metrics.md](theme-metrics.md) · [color-surfaces.md](color-surfaces.md) · [elevation.md](elevation.md) · [typography.md](typography.md)

## 1. 它是什么

格律的 Token 运行时是主题值的加载、解析、转换与供应系统。它属于格律内核，不属于组件层，也不属于应用业务层。

它回答三个问题：

1. 代码里的一个 Token 对象对应哪个 key；
2. 这个 key 的值从哪一份 KV 源里读；
3. 这个值何时、以什么类型、经过什么校验，变成可被界面读取的对象。

它**不负责**：

- 决定存在哪些设计 token、叫什么名字、数值是多少；那是设计系统和主题作者的事。
- 决定一个组件该用哪个 token；那是组件的事。
- 读取业务数据、访问网络、管理界面状态。
- 提供页面级样式 API。Token 只供值，不定义控件长什么样。

边界：输入是原 token、KV 内容和类型化句柄；输出是不可变、已预热、强类型的 ThemeSnapshot。

## 2. 四个对象

### 2.1 Token<T>：类型化句柄

~~~rust
pub const COLOR_BG_CANVAS: Token<Color> =
    Token::new("color.bg.canvas");

pub const SPACE_3: Token<Length> =
    Token::new("space.3");
~~~

- 变量持有的是一个轻量对象：规范 key + 期望类型 T。它不持有值，也不持有文件路径。
- 同一个声明同时服务编辑器与运行时：rust-analyzer 能补全、跳转、改名、检查类型；运行时凭 key 和 T 在已预热的快照里取到对应值。
- 取值不是隐式转换：写 theme.get(COLOR_BG_CANVAS)（或等价的带主题句柄方法），显式交入当前主题快照。Rust 没有 Python 式隐式求值，这一层无法省。
- 句柄的常量名可以按代码可读性命名，但 Token::new 的参数必须严格等于 token key。
- 句柄不实现 Deref，也不藏全局当前主题。

### 2.2 SourceToken：原 token

原 token 不是颜色、字号或设计 token。它是一份 KV 源的访问柄，是 token 运行时唯一接触文件/内容的入口。

它由宿主创建，至少包含：

- 源标识（仅用于诊断与排序的稳定名称）；
- 定位信息（文件、内嵌资源等，由适配器解释）；
- 对应的 KV adapter。

它只控制访问：哪份源、怎么读、在主题里排第几。它不理解 key 的语义，不理解颜色、间距或主题。

业务页面、组件和脚本不能创建或读取文件型原 token。它们只能持有 Token<T>。

### 2.3 KV adapter：格式归一化器

合约：

~~~text
read(source) -> KvBatch
KvBatch = { entries: [ (key, RawValue, origin) ], diagnostics: [...] }
~~~

- 把一种文件或内容格式转成扁平的 token key -> RawValue 表。
- 嵌套对象按路径展平；数组保持数组；带类型标签的复合值保持为整个值，不展平；origin 记录在版本允许时能给出的位置。
- key 必须符合规范语法；同一份源内出现重复 key 是错误，不是“后一个赢”。
- 读取源文本时，文件与内嵌源开头可选的一个 UTF-8 BOM（U+FEFF）在适配器入口统一剥除；BOM 不参与词法、内容与列号。三种内置适配器（CSS、JSON、TOML）看到的是同一份剥除后的文本。
- 内置 CSS、JSON、TOML 适配器。规范主题文件用 CSS 自定义属性方言，由 `CssAdapter` 读取；JSON 与 TOML 适配器是兼容源格式，支持同一套值模型与复合值写法。其他格式只有实现 adapter 才能读。格式差异只能存在于 adapter 内。
- `SourceToken` 为三种内置适配器提供 `css` / `css_file` / `css_inline`、`json` / `json_file` / `json_inline`、`toml` / `toml_file` / `toml_inline` 构造入口。

RawValue 是格式无关的未解析值：布尔、数字、字符串、列表、映射、引用与带类型复合值。是否可接受、如何转成类型对象，由类型转换层决定；值的语法与映射见 §3.3。

### 2.4 TokenStore 与 ThemeSnapshot：驻留对象和已预热快照

- **TokenStore** 是 builder。它接收原 token 的有序挂载、调用 adapter、合并原始值表、跟踪句柄需求、执行引用解析与类型转换。
- **ThemeSnapshot** 是结果。它不可变、已通过校验，只暴露转换后的类型化值。界面绘制只读它。

生命周期：

~~~text
空
 -> 挂载原 token
 -> 读取为原始 KV 表
 -> 合并覆盖、建立 key 索引
 -> 需求收集 + 预热
 -> 封存为 ThemeSnapshot
 -> 激活或被替换
~~~

预热成功后不再向快照写东西。热重载不是修改快照，而是构造一份新快照并整体替换。主题切换也是换快照，不做局部重算。

## 3. key、原始值与主题写法

### 3.1 key 语法

- key 由一个或多个用英文句点分隔的段组成，每段只含小写 ASCII 字母和数字：例如 color.bg.canvas、space.3、motion.duration.fast。
- 不允许空段、连续点、首尾带点、空白、大写、连字符与下划线。
- 一个语义名由多个单词组成时，各单词全部小写、直接连写，不拆成额外点号层级，也不保留驼峰：`color.text.onaccent`、`color.accent.onaccent`、`color.focus.ringoffset`、`type.bodystrong`。`color.focus.ring` 与 `color.focus.ringoffset` 是同级角色。
- key 是标识符，不是用户可见文案，不做本地化，不按显示名查找。
- 一旦发布，重命名 key 视为破坏性变更。

### 3.2 合并和覆盖

同一个 key 出现在多个原 token 中时，**挂载顺序靠后的覆盖靠前的**。没有选择器、specificity 或 !important。

- 同一份源内重复：读取阶段直接报错。
- 不同源重复：合法的覆盖，最终值唯一。
- 覆盖发生在原始值层，之后才统一解析引用和转换类型。
- 一个主题内只使用最后合并出来的值，不保留“哪个组件对应哪个覆盖”这种局部规则。
- CSS 声明名 `--color-bg-canvas` 与 JSON/TOML 的 `color.bg.canvas` 是同一个 key；不同格式的源按同一张 key 表合并。

### 3.3 原始值模型

`RawValue` 是格式无关的未解析值，只有以下种类：

- `Bool`：布尔；
- `Number`：有限的 f64；
- `String`：文本；
- `List`：有序的值序列，元素可以是任意值，包括引用与带类型复合值；
- `Map`：字符串键映射；只出现在列表项或复合值字段里，命名空间位置的普通对象会被展平；
- `Ref`：对另一个 token key 的引用；
- `Typed`：带类型标签的复合值，由类型标签与字段表组成。

三种适配器把各自格式归一化成同一套 `RawValue`：

| 值 | CSS 方言写法 | JSON / TOML 写法 | RawValue |
| --- | --- | --- | --- |
| 布尔 | `true`、`false` | `true`、`false` | `Bool` |
| 数字 | `400`、`0.72`、`-2` | `400`、`0.72`、`-2` | `Number` |
| 字符串 | `"Microsoft YaHei"` | `"Microsoft YaHei"` | `String`（解码后的文本） |
| 十六进制颜色 | `#0A141E`、`#0000001F` | `"#0A141E"`、`"#0000001F"` | `String`（原文） |
| 带单位字面量 | `8dp`、`-2dp`、`90ms` | `"8dp"`、`"-2dp"`、`"90ms"` | `String`（原文） |
| 缓动函数 | `cubic-bezier(0.2, 0.0, 0.0, 1.0)` | `"cubic-bezier(0.2, 0.0, 0.0, 1.0)"` | `String` |
| 列表 | `[8dp, 16dp]` | `["8dp", "16dp"]` | `List` |
| 引用 | `var(--color-bg-canvas)` | `{ "$ref": "color.bg.canvas" }` 或 TOML 内联表 | `Ref("color.bg.canvas")` |
| 带类型复合值 | `text-style(...)` | `{ "$type": "text-style", ... }` | `Typed` |
| 普通映射 | 无字面量 | `{ "a": 1 }` | 命名空间位置展平成 key；列表或字段内保留为 `Map` |

颜色、带单位字面量与缓动在 RawValue 里都是字符串：适配器只做词法归一化，格式与单位的合法性由类型转换器判断。十六进制颜色写作 `#RRGGBB` 或 `#RRGGBBAA`；长度与时长的单位分别是 `dp` 与 `ms`；`cubic-bezier(...)` 只要满足函数词法就成为一个字符串。

用于诊断的原始值摘要是确定性的单行文本：`bool true`、`number 1.5`、`string "…"`、`list of N item(s)`、`map with N entries`、`reference "key"`、`text-style with N field(s)`（其他标签同理），超过 160 个字符时截断并以省略号结尾。

### 3.4 规范主题文件：受限 CSS 自定义属性方言

规范主题源是 UTF-8 文本的 `.css` 文件，或同内容的内嵌源（开头的可选 UTF-8 BOM 已由适配器入口剥除），由内置的 `CssAdapter` 读取。它借用 CSS 自定义属性的外观，只是一份扁平的 token 表：没有选择器匹配，没有级联，也没有继承。设计文档里的 `key = value` 写法只表示逻辑取值；主题文件的唯一语法是本节定义的 CSS 方言。

**文件结构。** 文件只由注释与恰好一个 `:root { ... }` 规则组成。规则外只允许空白与注释；规则内只允许 `--token-name: value;` 形式的声明，每条声明都以 `;` 结尾，最后一条也一样。`:root` 之外的选择器、多于一个的 `:root` 规则、任何 at-rule（`@import`、`@media`、`@supports`、`@property` 等）以及规则外的普通声明都是读取错误。空规则 `:root {}` 合法，产生零条条目。

**声明名与 key。** 声明名以 `--` 开头，随后是若干仅由小写 ASCII 字母与数字组成的段，段之间用单个 `-` 连接。连字符映射为 key 的句点：`--color-bg-canvas` 对应 `color.bg.canvas`，`--space-3` 对应 `space.3`，`--type-bodystrong` 对应 `type.bodystrong`。大写字母、下划线、点号、连续或首尾的连字符都不属于这个名字语法，是读取错误。`--type-body-strong` 映射成的是 `type.body.strong`，不是 `type.bodystrong`。

**空白与注释。** `/* ... */` 不嵌套，可以出现在词法单元之间，等效于空白；未闭合的注释是读取错误，位置指向 `/*`。字符串里的 `/*` 是普通字符。空白包括空格、制表、回车与换行，值可以跨行书写。

**值。** 每个值位置接受下列任一形式，它们可以嵌套在列表与类型化值函数内：

- 布尔：`true`、`false` → `Bool`。
- 数字：可选 `-` 加至少一位数字，再加可选的小数部分（`.` 后至少一位数字）；不接受 `+`、指数、前导 `.` 或尾随小数点，必须是有限值 → `Number`。例如 `400`、`0.72`、`-2`。
- 带单位字面量：数字字面量紧接一个或多个 ASCII 字母，例如 `8dp`、`-2dp`、`90ms`。整体成为 `String`，内容是原文（包括负号与单位）；数字与单位之间不能有空白或注释。单位是否合法、是否允许负号由类型转换器判断。
- 十六进制颜色：`#` 后接一个或多个 ASCII 字母数字，例如 `#0A141E`、`#0000001F`，映射为 `String`（原文）。是否构成合法颜色由 `Color` 转换器决定；`#RGB` 简写能通过词法，但在预热时报颜色格式错误。
- 字符串：双引号包裹，内容不跨行；`\"` 与 `\\` 是仅有的转义，其他反斜杠序列是读取错误。单引号与未加引号的标识符都不表示字符串；字体族名写成 `"Microsoft YaHei"`。→ `String`（解码后的文本）。
- 列表：`[` 值 `,` 值 … `]`，方括号包裹，逗号分隔，可为空 `[]`，不允许尾随逗号；元素保持顺序，可以是任意值 → `List`。不在方括号里的裸逗号序列不是列表，是读取错误。`FontStack` 的字体族列表就是字符串列表，例如 `["Inter", "Noto Sans SC", "sans-serif"]`。
- 引用：`var(--token-name)`，`var` 小写，括号内只有一个 `--token-name` 形式的声明名（两侧可有空白），映射为指向对应 key 的 `Ref`。`var()` 不能带第二个参数或回退值，不能嵌套，不能省略括号。
- 缓动函数：`cubic-bezier(a, b, c, d)`，恰好四个数字字面量，逗号分隔，映射为 `String`，规范形式为 `cubic-bezier(a, b, c, d)`（逗号后一个空格，数字字面量按原文保留）。控制点是否合法由 `Easing` 转换器判断。
- 类型化值函数：`type-name(field: value, field: value, ...)` → `Typed`。`type-name` 以小写字母开头，后接小写字母、数字或连字符；字段名符合 `[a-z][a-z0-9_]*`；字段与值用冒号分隔，字段之间用逗号分隔；字段顺序无关；重复字段是读取错误；不允许尾随逗号。空字段列表词法上成立，预热时会因缺少必需字段而失败。v0 的类型标签与字段见 §3.7。
- 关键字与函数名区分大小写，只接受小写：`TRUE`、`Var`、`Text-Style` 都是读取错误。

**函数与禁止项。** 函数名与 `(` 之间不能有空白或注释。只识别 `var`、`cubic-bezier` 与带字段的类型化值函数。CSS 原生函数在读取阶段直接报错，包括 `calc`、`min`、`max`、`clamp`、`env`、`attr`、`url`、`rgb`、`rgba`、`hsl`、`hsla`、`hwb`、`lab`、`lch`、`oklab`、`oklch`、`color`、`color-mix`、`linear-gradient`、`radial-gradient`、`conic-gradient` 及其 `repeating-` 形式。`!important`、算术表达式、CSS 转义序列、`@` 规则与嵌套的 `{ ... }` 值都不在方言内。

**完整示例。** 下面的文件包含标量、字符串、十六进制颜色、带单位字面量、缓动、列表、引用与三种类型化值函数：

~~~css
/* 颜色、字体、标量与复合值。注释可以出现在规则内外。 */
:root {
    --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
    --color-bg-canvas: #FFFFFF;
    --color-bg-raised: #FFFFFF;
    --color-border-subtle: #00000014;
    --color-shadow-contact: #0000001F;
    --color-shadow-ambient: #00000014;

    --space-3: 8dp;
    --motion-duration-fast: 90ms;
    --motion-easing-standard: cubic-bezier(0.2, 0.0, 0.0, 1.0);
    --opacity-4: 0.5;

    --type-body: text-style(
        font_family: var(--font-ui),
        font_size: 14dp,
        font_weight: 400,
        line_height: 22dp,
        tracking: 0dp
    );

    --elevation-raised: elevation(
        shadow: [
            shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)),
            shadow-layer(offset_x: 0dp, offset_y: 4dp, blur: 12dp, spread: -2dp, color: var(--color-shadow-ambient))
        ],
        surface: var(--color-bg-raised),
        border: var(--color-border-subtle)
    );
}
~~~

引用按合并后的整张 key 表解析，与声明顺序无关；下面的写法同样合法：

~~~css
:root {
    --elevation-raised: elevation(shadow: [], surface: var(--color-bg-raised));
    --color-bg-raised: #FFFFFF;
}
~~~

**错误与位置。** 读取阶段失败的 `AdapterError` 给出 1-based 的 `line L, column C`，指向出错的第一个字符；未闭合的结构指向它的开头，文件提前结束指向文件末尾。源标识由宿主附上。每条声明的 origin 是声明名起始处的行列，预热阶段的错误用它作为位置；复合值内部的位置由字段路径给出。

同一份源内重复的 key（例如同一个 `:root` 里写两次 `--space-3`）是读取错误，带映射后的 key 与位置。词法合法但类型不合法的值不是读取错误：例如 `--space-3: 14px` 或 `--color-bg-canvas: #12345` 能读成 RawValue，在预热时失败，带 key、期望类型、原始值摘要与该声明的位置。

| 文件或值 | 阶段 | 结果 |
| --- | --- | --- |
| `body { --space-3: 8dp; }` | 读取 | 选择器只能是 `:root` |
| 两个 `:root` 规则 | 读取 | 只允许一个 `:root` 规则 |
| `--space-3: 8dp`（缺分号） | 读取 | 声明必须以 `;` 结尾 |
| `--space-3: ;` | 读取 | 声明缺少值 |
| `color: red;` | 读取 | 规则内只接受 `--token-name: value;` 声明 |
| `--space-3: 8dp, 16dp;` | 读取 | 裸逗号序列不是列表 |
| `--space-3: calc(4dp + 4dp);` | 读取 | `calc` 不受支持 |
| `--space-x: var(--space-3, 16dp);` | 读取 | `var()` 不接受回退值 |
| `--space-x: 8dp !important;` | 读取 | `!important` 不允许 |
| `--Space-3: 8dp;` | 读取 | 声明名只能用小写 ASCII 字母、数字与单个连字符 |
| 同一 `:root` 里两次 `--space-3` | 读取 | 同源重复 key |
| `--space-3: 14px;`，需求为 `Length` | 预热 | 单位必须是 `dp` |
| `--space-3: -2dp;`，需求为 `Length` | 预热 | 普通长度拒绝负值 |

### 3.5 JSON 与 TOML 兼容源

JSON 与 TOML 是兼容源格式，由内置的 `JsonAdapter` 与 `TomlAdapter` 读取。它们与 CSS 归一化到同一套 key 与 RawValue：同内容主题在三种适配器下预热得到相同的类型化值。CSS 能表达的每个值在 JSON/TOML 里都有等价写法，反之亦然。

- 顶层必须是对象或表。普通嵌套对象/表按路径展平成点分 key，数组保持 `List`，叶子转成对应的 RawValue。
- 带 `$type` 的对象是复合值：它成为所在 key 的 `Typed` 值，不展平，字段名原样保留。根对象本身不能是 `$type` 对象，也不能是 `$ref` 对象。
- 带 `$ref` 的对象是引用：它只能包含 `$ref` 一个键，值必须是字符串，形状不合法是读取错误；目标 key 是否符合 key 语法、以及目标是否存在，在合并阶段检查。`$ref` 可以出现在顶层别名、列表项、复合值字段与嵌套对象中。
- 带 `$type` 的对象不能同时含 `$ref`；`$type` 必须是字符串，类型标签遵循小写 kebab-case 语法。`$type` 的值未知或与期望类型不符时，在预热时作为类型错误报告；`$type` 不是字符串，或与 `$ref` 同时出现，是读取错误。
- 复合值字段内的普通对象保留为 `Map`（或按 `$type`/`$ref` 变为 `Typed`/`Ref`），不展平；是否合法由字段类型判定。
- 没有 `$type` 的普通嵌套对象始终展平：`{"space":{"3":"8dp"}}` 与 `{"space.3":"8dp"}` 都得到 key `space.3`。复合 token 漏写 `$type` 时同样按普通对象展平，展平出的每个 key 都必须通过 §3.1 的 key 语法校验。只要有展平 key 含下划线、大写等非法字符，读取阶段就报 invalid token key：例如漏写 `$type` 的 `text-style` 会把字段 `font_family` 展平成 `type.body.font_family`，这是读取错误。只有全部展平 key 合法时（例如 `elevation` 的 `shadow`、`surface`、`border`），需求句柄指向的复合 key 才在合并表里不存在，预热阶段报告缺少需求 key。适配器不会猜测补全 `$type`。
- TOML 的整数与浮点都转成 `Number`；`Number` 是有限 f64，TOML 的 `nan`、`+nan`、`-nan`、`inf`、`+inf`、`-inf` 在读取阶段拒绝并附上 `bytes start..end` 位置，TOML 日期时间不是 token 值，是读取错误；TOML 的实例表与内联表等价。JSON 同一对象内的重复键是读取错误，适配器显式检测，不由后一个静默覆盖。

下面是 §3.4 示例的 JSON 等价写法：

~~~json
{
  "font": { "ui": ["Inter", "Noto Sans SC", "sans-serif"] },
  "color": {
    "bg": { "canvas": "#FFFFFF", "raised": "#FFFFFF" },
    "border": { "subtle": "#00000014" },
    "shadow": { "contact": "#0000001F", "ambient": "#00000014" }
  },
  "space": { "3": "8dp" },
  "motion": {
    "duration": { "fast": "90ms" },
    "easing": { "standard": "cubic-bezier(0.2, 0.0, 0.0, 1.0)" }
  },
  "opacity": { "4": 0.5 },
  "type": {
    "body": {
      "$type": "text-style",
      "font_family": { "$ref": "font.ui" },
      "font_size": "14dp",
      "font_weight": 400,
      "line_height": "22dp",
      "tracking": "0dp"
    }
  },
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

等价的 TOML：

~~~toml
[font]
ui = ["Inter", "Noto Sans SC", "sans-serif"]

[color.bg]
canvas = "#FFFFFF"
raised = "#FFFFFF"

[color.border]
subtle = "#00000014"

[color.shadow]
contact = "#0000001F"
ambient = "#00000014"

[space]
"3" = "8dp"

[motion.duration]
fast = "90ms"

[motion.easing]
standard = "cubic-bezier(0.2, 0.0, 0.0, 1.0)"

[opacity]
"4" = 0.5

[type.body]
"$type" = "text-style"
font_family = { "$ref" = "font.ui" }
font_size = "14dp"
font_weight = 400
line_height = "22dp"
tracking = "0dp"

[elevation.raised]
"$type" = "elevation"
surface = { "$ref" = "color.bg.raised" }
border = { "$ref" = "color.border.subtle" }
shadow = [
  { "$type" = "shadow-layer", offset_x = "0dp", offset_y = "1dp", blur = "2dp", spread = "0dp", color = { "$ref" = "color.shadow.contact" } },
  { "$type" = "shadow-layer", offset_x = "0dp", offset_y = "4dp", blur = "12dp", spread = "-2dp", color = { "$ref" = "color.shadow.ambient" } },
]
~~~

| 源片段 | 阶段 | 结果 |
| --- | --- | --- |
| `{"x":{"$ref":"y","extra":1}}` | 读取 | `$ref` 对象只能含 `$ref` |
| `{"x":{"$type":1}}` | 读取 | `$type` 必须是字符串 |
| `{"x":{"$type":"text-style","$ref":"y"}}` | 读取 | 复合值不能同时是引用 |
| `{"type":{"body":{"font_family":{"$ref":"font.ui"},...}}}` | 读取 | 漏写 `$type` 后按普通对象展平，`type.body.font_family` 含下划线，报 invalid token key |
| `{"elevation":{"raised":{"shadow":[],"surface":{"$ref":"color.bg.raised"}}}}` | 预热 | 漏写 `$type` 后展平出的 key 都合法，但 `elevation.raised` 不存在，报缺少需求 key |
| `{"elevation":{"raised":{"$type":"elevation","shadow":[{"offset_x":"0dp",...}],"surface":{"$ref":"color.bg.raised"}}}}` | 预热 | 列表项不是 `shadow-layer` 复合值，路径 `shadow[0]` |

### 3.6 引用与解析上下文

引用是一等值：顶层别名可以指向另一个 key；复合值字段与列表项可以引用另一个 token；被引用的值自身也可以含引用。引用按合并后的最终 key 表解析，因此前向引用与后向引用等价，跨源的别名追到覆盖后的目标。解析在预热阶段按需求进行：没有被需求的 token 不会被解析或转换。

解析规则：

- 引用链一直追到不再是 `Ref` 的最终值。目标必须存在，目标 key 必须符合 key 语法；否则是引用错误（合并阶段）。
- 任何引用若回到当前解析栈上已有的 key（根 key 或经字段/列表引用进入的复合值 key），或回到本次引用链上已访问的 key，就是引用环，属于引用错误。错误消息按顺序列出完整 key 链，并带引用所在的字段路径：活动栈上的环从栈上最早的相关 key 开始，经活动前缀与本次引用链回到重复的 key（例如 `elevation.raised -> shadow.a -> elevation.raised`，自环写成 `elevation.raised -> elevation.raised`）；同一引用链内的环列出从起点到重复结束的链（如 `font.ui -> font.alt -> font.ui`）。
- 类型一致性按位置判定：顶层按需求句柄的期望类型，复合值字段按字段类型，列表项按元素类型。最终值转换失败是类型错误（预热阶段）。key 表本身不携带类型声明，因此目标“类型”由转换结果体现。
- 语义角色字段（§3.7）在解析前必须先是一个引用；内联字面量即使类型相符也被拒绝。引用解析后的值再按字段的标量类型转换。
- 解析到另一个复合值或列表中的引用时，活动解析栈继续延伸，因此嵌套环同样会被发现。

转换器通过解析上下文拿到引用解析器。类型转换器的接口与上下文如下：

~~~rust
pub trait TokenValue: Clone + Send + Sync + 'static {
    const TYPE_NAME: &'static str;

    /// 把一个原始值转换并校验成类型化值。
    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError>;
}

impl<'a> ParseContext<'a> {
    /// 正在预热的根 token key；错误里的 key 始终是它。
    pub fn key(&self) -> &str;
    /// 以字段名派生路径子上下文。
    pub fn field(&self, name: &str) -> ParseContext<'a>;
    /// 以列表下标派生路径子上下文。
    pub fn item(&self, index: usize) -> ParseContext<'a>;
    /// 沿引用链解析到最终的非引用值，并给出最终 key。
    pub fn resolve<'r>(&'r self, raw: &'r RawValue) -> Result<Resolved<'r>, TokenValueError>;
    /// 先解析引用，再把最终值按 T 转换。
    pub fn parse<T: TokenValue>(&self, raw: &RawValue) -> Result<T, TokenValueError>;
    /// 要求 raw 本身是引用，再按 T 解析；供语义角色字段使用。
    pub fn parse_role<T: TokenValue>(&self, raw: &RawValue) -> Result<T, TokenValueError>;
}

pub struct Resolved<'a> {
    /// 最终字面值所在的 token key。
    pub key: &'a str,
    /// 不再是引用的最终原始值。
    pub value: &'a RawValue,
}
~~~

- 传给转换器的 `raw` 是根级引用链已经解析后的值；顶层别名由 store 处理，字段与列表内的引用由上下文处理。
- `field` 与 `item` 只改变错误路径前缀，不改变根 key、key 表或活动解析栈。路径以字段名用 `.` 连接，列表项写成 `[i]` 紧跟在所属路径后：`surface`、`shadow[0]`、`shadow[0].offset_x`。根路径为空，不出现在错误里。
- `resolve` 只沿引用链走并报告引用错误（目标缺失、目标 key 非法、引用环），不执行类型转换。
- `parse::<T>` 等于先 `resolve`、再把最终值交给 `T::from_raw`。若发生了解引用，类型错误的说明注明最终 key（`after resolving references to ...`）。
- `parse_role::<T>` 先检查 `raw` 是 `Ref`，再执行 `parse::<T>`。它用于 `elevation` 的 `surface`、`border`，`shadow-layer` 的 `color` 与 `text-style` 的 `font_family`（`T` 为 `FontStack`）。
- 转换器返回的 `TokenValueError` 带消息、可选的字段路径和失败种类（引用失败或值失败）；`path()` 与 `is_reference()` 读取这两项。字段路径由上下文补成完整路径。上下文产生的引用失败映射为合并阶段，其余值失败映射为预热阶段。
- `ParseContext::detached(key)` 给出一个不带 key 表的独立上下文，供不涉及引用的标量转换器直接测试；在这个上下文里解析引用会返回引用错误。
- 根转换器在调用字段转换时用 `field(..)`/`item(..)` 派生上下文，嵌套转换器产生的相对路径因此自动带上外层前缀。

### 3.7 类型、转换器与复合值

标量类型与 RawValue 的对应如下（缺失的需求 key 与非法字面量都在预热阶段失败）：

| 类型（`TYPE_NAME`） | RawValue | 合法值 |
| --- | --- | --- |
| `Color` | `String` | `#RRGGBB` 或 `#RRGGBBAA`；非法色值不夹取，直接报错 |
| `Length` | `String` | 十进制数加 `dp`，有限且非负；以 `-` 开头的字面量（包括 `-0dp`）一律拒绝 |
| `SignedLength` | `String` | 十进制数加 `dp`，有限，可带负号 |
| `Number` | `Number` | 有限 f64 |
| `Duration` | `String` | 十进制数加 `ms`，有限且非负 |
| `Easing` | `String` | `cubic-bezier(x1, y1, x2, y2)`，四个有限数，x1 与 x2 在 0..=1 |
| `FontWeight` | `Number` | 1..=1000 的整数 |
| `FontFamily` | `String` | 非空且不是全空白的字体族名 |
| `FontStack` | `List` | 非空、有序的字体族名列表；每项是 `String`，非空且不是全空白，条目不得重复 |

**字体栈。** `FontStack` 是字体角色的值类型，承载有序回退链：一个非空 `List`，每项是字体族名字符串，按从首选到回退的顺序排列，最后可以放通用族名（如 `sans-serif`、`serif`、`monospace`、`system-ui`，作为普通字符串）。`FontFamily` 仍是单个字体族名，不承载链。校验规则：值必须是列表，裸字符串（包括 `"Inter"`）不是 `FontStack`；列表不得为空；每项必须是字符串且非空、非全空白；不得有重复条目（按字符串完全相等判定）；条目顺序原样保留。错误消息给出出错的条目下标或重复的族名，字段路径写成 `[i]`；引用被字段解析时，下标接在字段名之后，例如 `font_family[1]`。`font.ui`、`font.mono`、`font.emoji` 是 `FontStack` token，写法为 CSS `--font-ui: ["Inter", "Noto Sans SC", "sans-serif"];` 或 JSON/TOML 的字符串数组。`text-style` 的 `font_family` 字段引用这样的字体角色 token，解析后得到 `FontStack`。

**有符号长度。** `SignedLength` 是与 `Length` 并列的独立类型，字面量语法相同，只是允许负号。它只用于明确允许负号的字段：`ShadowLayer` 的 `offset_x`、`offset_y`、`spread` 与 `TextStyle` 的 `tracking`。`blur`、`font_size`、`line_height` 以及 `space.*`、`size.*`、`radius.*`、`border.*` 等度量仍是 `Length`；把 `-2dp` 用于这些 token 会在预热时失败。`SignedLength` 有自己的句柄类型 `Token<SignedLength>`、`TYPE_NAME` 与和 `Length` 相同的 `dp()` 访问器；同一字面量在 CSS 写 `-2dp`，在 JSON/TOML 写 `"-2dp"`。

**复合值。** v0 有三个带类型标签的复合类型。类型标签在 CSS 中作函数名、在 JSON/TOML 中作 `$type` 的值；字段名在三种格式中相同，统一使用小写 snake_case。

`TextStyle`（类型标签 `text-style`）：

| 字段 | 必需 | 字段类型 | 含义 |
| --- | --- | --- | --- |
| font_family | 是 | `FontStack` 引用 | 对 `font.*` 字体角色 token 的引用（`FontStack`）；不内联族名或族名列表 |
| font_size | 是 | `Length` | 字号，dp，非负 |
| font_weight | 是 | `FontWeight` | 1..=1000 的整数 |
| line_height | 是 | `Length` | 行高，dp，非负 |
| tracking | 是 | `SignedLength` | 字距，dp，可为负 |

`ShadowLayer`（类型标签 `shadow-layer`）：

| 字段 | 必需 | 字段类型 | 含义 |
| --- | --- | --- | --- |
| offset_x | 是 | `SignedLength` | 水平偏移，可正可负 |
| offset_y | 是 | `SignedLength` | 垂直偏移，可正可负 |
| blur | 是 | `Length` | 高斯模糊的标准差 sigma，非负 |
| spread | 是 | `SignedLength` | 投影形状向外扩张（正）或向内收缩（负）的长度 |
| color | 是 | `Color` 引用 | 对颜色 token 的引用，可含 alpha；不内联色值 |

`Elevation`（类型标签 `elevation`）：

| 字段 | 必需 | 字段类型 | 含义 |
| --- | --- | --- | --- |
| shadow | 是 | `List<ShadowLayer>` | 阴影层列表；每项是 `shadow-layer` 复合值，或解析后为它的引用；可为空列表 |
| surface | 是 | `Color` 引用 | 配对的背景颜色角色引用（语义上属于 `color.bg.*`） |
| border | 否 | `Color` 引用 | 可选的边界颜色角色引用（语义上属于 `color.border.*`）；省略表示没有边界 |

转换结果的结构是：

~~~rust
pub struct TextStyle {
    pub font_family: FontStack,
    pub font_size: Length,
    pub font_weight: FontWeight,
    pub line_height: Length,
    pub tracking: SignedLength,
}

pub struct ShadowLayer {
    pub offset_x: SignedLength,
    pub offset_y: SignedLength,
    pub blur: Length,
    pub spread: SignedLength,
    pub color: Color,
}

pub struct Elevation {
    pub shadow: Vec<ShadowLayer>,
    pub surface: Color,
    pub border: Option<Color>,
}
~~~

`ShadowLayer` 是单个阴影层的类型，`elevation` 的 `shadow` 字段是 `ShadowLayer` 列表，阴影配方本身没有单独的标签。`Elevation` 是 surface 与 border 的配对类型：它们与阴影 `color` 一样在原始值里必须是对颜色 token 的引用，转换后保存解析得到的 `Color`；等级与语义角色的配对由主题检查验收。

字段规则：

- 根值必须是类型标签匹配的 `Typed` 值；其他形状或标签在当前位置报类型错误（`expected a text-style value, got ...`）。
- 必需字段缺失与未知字段都是预热错误，字段路径是缺失或未知的字段名；字段顺序无关。重复字段在读取阶段按格式拒绝（CSS 重复字段名、JSON 重复键、TOML 重复键）。
- 字段值可以是字面量或引用，引用按 §3.6 解析。角色字段（`surface`、`border`、阴影 `color`、`font_family`）的原始值必须是引用；内联字面量在字段路径报错。字段的最终值必须能按字段类型转换，否则在该字段路径报类型错误。
- 列表字段可以引用一个列表 token；列表项逐个按元素类型解析，路径带下标。列表项不是 `shadow-layer` 复合值（也非解析后为它的引用）时在该下标路径报错。
- 颜色角色引用是否属于 `color.bg.*` / `color.border.*`、字体角色引用是否属于 `font.*`，以及语义配对是否正确，由主题检查负责；token 运行时只保证它是引用、目标存在并转换为字段类型（`Color` 或 `FontStack`）。
- `Elevation` 转换不规定最少阴影层数：空 `shadow` 列表在类型层合法，供 `elevation.flat` 使用；raised、overlay、modal 至少两层的规则由 [elevation.md](elevation.md) 定义并在主题检查中验收。

复合值的负例（需求为 `type.body: TextStyle` 或 `elevation.raised: Elevation`）：

| 输入片段 | 阶段 | key | 字段路径 | 结果 |
| --- | --- | --- | --- | --- |
| `text-style(font_family: var(--font-ui), font_size: 14px, font_weight: 400, line_height: 22dp, tracking: 0dp)` | 预热 | type.body | font_size | 长度必须使用 `dp` |
| `text-style(font_family: "Inter", font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp)` | 预热 | type.body | font_family | 字体角色字段必须是引用 |
| `text-style(font_family: var(--font-ui), ...)`，而 `--font-ui: "Inter"` | 预热 | type.body | font_family | `font.ui` 不是 `FontStack` 列表 |
| `--font-ui: [];`，需求为 `FontStack` | 预热 | font.ui | （根） | 字体栈不得为空列表 |
| `--font-ui: ["Inter", "Inter"];`，需求为 `FontStack` | 预热 | font.ui | `[1]` | 重复的字体族名 `Inter` |
| `--font-ui: ["Inter", "  "];`，需求为 `FontStack` | 预热 | font.ui | `[1]` | 字体族名不得为空或全空白 |
| `text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp)` | 预热 | type.body | tracking | 缺少必需字段 |
| `text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: "400", line_height: 22dp, tracking: 0dp)` | 预热 | type.body | font_weight | 字重必须是数字 |
| `elevation(shadow: [], surface: var(--color-bg-raised))` | 合法 | — | — | `border` 省略，阴影为空列表 |
| `elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: -1dp, spread: 0dp, color: var(--color-shadow-contact))], surface: var(--color-bg-raised))` | 预热 | elevation.raised | shadow[0].blur | 模糊长度非负 |
| `elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: #0000001F)], surface: var(--color-bg-raised))` | 预热 | elevation.raised | shadow[0].color | 阴影颜色必须是引用 |
| `elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)), 8dp], surface: var(--color-bg-raised))` | 预热 | elevation.raised | shadow[1] | 列表项必须是 `shadow-layer` |
| `elevation(shadow: [], surface: var(--color-missing))` | 合并 | elevation.raised | surface | 引用目标缺失 |
| `border: #00000014` | 预热 | elevation.raised | border | 边界颜色必须是引用 |
| JSON 列表项缺少 `$type: "shadow-layer"` | 预热 | elevation.raised | shadow[0] | 期望 `shadow-layer` 复合值 |
| 在 `type.body` 上写 `elevation(...)` | 预热 | type.body | （根） | 期望 `text-style`，得到 `elevation` |
| `--font-ui: var(--font-alt); --font-alt: var(--font-ui)` 且 `font_family: var(--font-ui)` | 合并 | type.body | font_family | 引用环 `font.ui -> font.alt -> font.ui` |

错误里的原始值摘要是根 token 最终的 RawValue 摘要（例如 `text-style with 5 field(s)`）；字段级错误的说明还包含该字段的原始值摘要与字段期望类型。

## 4. 从加载到可用化

1. **挂载**：宿主给出有序原 token 表。原 token 指定源和 adapter。
2. **读取**：adapter 读成 KvBatch；检查 key 语法、同源重复、无法解析的条目。CSS 方言违规、JSON/TOML 语法错误、`$ref` 与 `$type` 对象形状不合法都在这一步失败。
3. **合并**：按挂载顺序覆盖，得到每主题一份的原始 key 表。原 token 在这一步之后可释放。
4. **需求**：界面组合过程中创建或显式登记的 Token<T> 组成 demand set；TokenStore 知道本主题需要校验哪些句柄。需求只含句柄身份与类型，不含具体值。
5. **预热**：从需求 key 出发解析顶层引用、转换类型、解析复合值字段与列表内的引用、验证全部需求；缓存结果。任何一项失败，快照不准封存或激活。
6. **封存**：得到只读 ThemeSnapshot。原始值表与来源解析状态可以丢弃，保留转换结果与诊断信息。
7. **使用**：theme.get(handle) 只读转换后的类型值；不读文件、不查字符串、不做临时转换。
8. **切换**：选择另一份已经预热好的快照，或整体替换。显式传参，不设全局可变的“当前主题”。

预热是“从加载读取到可用化”的硬闸门。因为系统不维护全量类型定义表，类型错误无法靠预先登记发现，所以必须在主题启用前把本主题的需求集合全部验证一遍。

## 5. 需求集合怎么来

Token 运行时本身不猜“页面会用到哪些 token”。它接受一个需求集合，来源有两种：

- 主题/页面启动时显式登记的关键句柄；
- 界面运行时在构建阶段（视图构造、布局或组件装配）创建并收集的句柄。

两种都进入同一个 prepare 调用。需求集合去重后统一校验。预热完成后才进入使用阶段；组件不得在绘制中途首次提出一个未验证的新句柄。若出现这种情况，属于适配层/加载顺序错误，应报诊断而不是静默补读。

## 6. 主题、快照与作用域

- 一份 ThemeSnapshot 对应一个主题 profile。profile 由 [theme-metrics.md](theme-metrics.md) 定义，包含颜色模式、对比度等轴。
- 不同 profile 各自构建、各自预热，不共享可变状态。
- 快照可以低成本共享（例如引用计数持有）；读取是只读的。
- 多个窗口可选择不同快照；不存在“全局当前主题”。切换主题必须显式换传入的快照。
- 开发热重载只构造新快照并整体替换；旧快照的句柄不会读到新主题值。

## 7. 错误模型

全部错误都要可诊断，不允许静默 fallback。

| 阶段 | 错误 | 行为 |
| --- | --- | --- |
| 挂载 | 源不可用或不可读、adapter 读取失败 | 主题不可激活 |
| 读取 | 格式解析失败（CSS 方言违规、JSON/TOML 语法错误）、坏 key、同源重复、`$ref`/`$type` 对象形状非法、非有限数字（TOML `nan`/`inf`） | 主题不可激活 |
| 合并 | 引用不能解析：目标缺失、目标 key 非法、引用环（顶层或复合值/列表内） | 主题不可激活 |
| 预热 | 缺失需求、值字面量非法、类型不符、复合值类型标签不符、必需字段缺失、未知字段、字段类型不符、语义角色字段不是引用、`FontStack` 条目不合法 | 主题不可激活 |
| 使用 | 对未预热句柄取值、跨快照误用 | 编程错误；调试/测试中立即失败 |

错误至少包含：阶段、源标识、token key、期望类型、原始值摘要与可用的位置；字段内的错误还带字段路径（如 `shadow[0].offset_x`）。规则：

- 读取错误的 key 是源里违规的 key 或映射后的声明 key（适配器通过 `AdapterError::with_key` 携带，store 转写到 `TokenError::key()`）；CSS 中声明名合法后，该声明内的值/分号/重复声明等读取错误都带映射后的声明 key，同源重复声明带该 key。声明名本身不合法、选择器或规则级错误没有可映射的 key，消息直接指出违规内容与位置；适配器能给出位置时附上位置（CSS 为 `line L, column C`，TOML 解析错误与 TOML 非有限数字为 `bytes start..end`）。
- 合并与预热错误里的 key 始终是正在预热的根 token key（解析的起点）；引用目标缺失或非法时，目标 key 写在消息里。`raw_summary` 是根 token 最终的 RawValue 摘要；引用解析在目标缺失或成环处失败时，取链上最后一条存在条目的原始值摘要。
- `field_path`（由 `TokenError::field_path()` 读取）只出现在复合值或列表内部：字段名以 `.` 连接，列表项写成 `[i]` 紧跟在所属路径后。根级错误没有字段路径。
- 源标识与位置来自提供最终原始值的那条条目（CSS 是声明名起始处的行列）；引用解析失败时来自链上最后一条存在的条目；适配器无法给出位置时省略。
- 错误的显示顺序固定为阶段、消息、key、字段路径、期望类型、原始值摘要、源标识、位置，缺失的部分跳过：`[prepare] message (key: type.body) (field: font_size) (expected: TextStyle) (raw: text-style with 5 field(s)) (source: base) (at: line 3, column 5)`。
- 发布版遇到主题加载失败时显示诊断，不展示“半套主题”的界面。

## 8. 不变量

- 没有中央全量定义表；增加一个 token 只需要源中的 key 和在代码里声明句柄。
- 运行时只有一种 token 对象，不分“原始 token 类/语义 token 类”。分层靠命名约定和主题文件，不靠两套机制。
- 任意数量 token 不改变加载流程；流程只由源、需求和类型决定。
- 同一主题内每个 key 最终只有一个值；覆盖规则固定。
- ThemeSnapshot 封存后不可变，绘制期不产生文件 IO 和字符串查找。
- 每个已预热 token 的转换结果被缓存；变化只能通过换快照发生。
- 所有缺失和类型错误在主题激活前失败，不显示局部主题。
- 规范主题文件只有一种写法（受限 CSS 自定义属性方言）；JSON 与 TOML 是兼容源，三种内置适配器对同内容产生相同结果。
- 原始值只有一套模型；格式差异在适配器内结束，类型语义只在转换器里。
- 语义角色字段只能引用 token，不能内联字面量；引用存在、可解析且能按字段类型转换在预热前检查。
- 复合值的每个字段错误都能定位到 key 与字段路径；缺失、未知、类型不符都在快照封存前失败。
- 普通长度拒绝负值；只有明确声明为 `SignedLength` 的字段或类型接受负号。
- 字体角色是 `FontStack`，回退顺序原样保留；`FontFamily` 只表示单个字体族名。

## 9. 验收

1. CSS、JSON 与 TOML 的同内容源产生相同结果；普通嵌套对象展平，带 `$type` 的复合值保持完整。
2. 嵌套对象展平；点分 key 与文件内 key 语法一致。
3. 多源覆盖顺序正确；同源重复报错。
4. 引用前向/后向都能解析；成环报错；类型要一致。
5. 声明了需求但缺 key、值类型不符、坏字面量，都让 prepare 失败。
6. 预热后 get 取到正确类型值和缓存；原始源不再访问。
7. 主题切换/热重载为整快照替换，不出现新旧混合。
8. 代码句柄的 rust-analyzer 补全、跳转、重命名、类型检查在真实工程中可用。
9. 规范 CSS 方言按 §3.4 解析：单个 `:root`、扁平声明、注释、`var()` 引用、`cubic-bezier()`、列表与类型化值函数；非 `:root` 选择器、多个规则、at-rule、`calc()` 与原生 CSS 函数、`var()` 回退、`!important`、坏声明名、缺分号、未闭合结构、同源重复都在读取阶段失败，并带源与行列位置。
10. `text-style`、`shadow-layer`、`elevation` 在 CSS 与 JSON/TOML 中可表达并转换成 `TextStyle`、`ShadowLayer`、`Elevation`；普通嵌套对象仍展平，复合对象不带 `$type` 时不成为复合值。
11. 复合值字段缺失、未知、类型不符、`$type` 不符都以预热错误报告，带需求 key、字段路径（如 `shadow[0].offset_x`）、期望类型与原始值摘要；引用目标缺失、目标 key 非法、引用环以合并阶段报告，同样带 key 与字段路径。
12. 复合值字段与列表项中的引用前向、后向都能解析，跨源追到覆盖后的值；字段与列表内的引用环被拒绝。
13. `surface`、`border`、阴影 `color` 与 `font_family` 只接受 token 引用；内联字面量在字段路径失败；解析后的目标值必须能按字段类型转换（`Color` 或 `FontStack`），否则在字段路径失败。
14. `SignedLength` 接受带负号的 dp 用于阴影偏移、`spread` 与字距；普通 `Length` 仍拒绝负值（含 `-0dp`）；有符号类型有自己的句柄类型。
15. `FontStack` 保持条目顺序并接受通用族名；空列表、非字符串项、空或全空白项、重复项、裸字符串都被拒绝，错误指出键与条目下标或字段路径。
16. 诊断快照覆盖字段路径、key、阶段、原始值摘要与位置；错误显示顺序与 §7 一致。

## 10. 交接

- 主题轴与度量 token：见 [theme-metrics.md](theme-metrics.md)。
- 颜色值语义：见 [color-surfaces.md](color-surfaces.md)。
- 阴影复合 token 与字段：见 [elevation.md](elevation.md) §3。
- 排版复合 token 与字段：见 [typography.md](typography.md) §3。
- 规范 CSS 写法、JSON/TOML 兼容写法、引用上下文与字段路径：见本文 §3.4–§3.7。
- 动效时长/曲线：见 [motion.md](motion.md)。
- 组件如何只用语义 token：见 [component-api.md](component-api.md)。

