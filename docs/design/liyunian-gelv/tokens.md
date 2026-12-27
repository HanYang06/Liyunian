# Token 运行时

相关文档：[ui-foundation.md](ui-foundation.md) · [theme-metrics.md](theme-metrics.md) · [color-surfaces.md](color-surfaces.md) · [elevation.md](elevation.md) · [typography.md](typography.md)

## 1. 它是什么

格律的 Token 运行时（`gelv-token`）是主题值的加载、解析、转换与供应系统。它属于格律内核，不依赖任何 UI 框架，也不属于组件层或应用业务层。

它回答三个问题：

1. 代码里的一个 Token 对象对应哪个 key；
2. 这个 key 的值从哪一份 KV 源里读；
3. 这个值何时、以什么类型、经过什么校验，变成可被界面读取的对象。

它不负责：

- 决定存在哪些设计 token、叫什么名字、数值是多少；那是设计系统和主题作者的事。
- 决定一个组件该用哪个 token；那是组件的事。
- 读取业务数据、访问网络、管理界面状态。
- 提供页面级样式 API。Token 只供值，不定义控件长什么样。

边界很清楚：输入是原 token（`SourceToken`）、KV 内容和类型化句柄；输出是不可变、已预热、强类型的 `ThemeSnapshot`。

## 2. 四个对象

### 2.1 Token<T>：类型化句柄

~~~rust
pub const COLOR_BG_CANVAS: Token<Color> =
    Token::new("color.bg.canvas");

pub const SPACE_3: Token<Length> =
    Token::new("space.3");
~~~

`Token<T>` 是一个轻量值对象，保存规范 key、由该 key 预先算出的 64 位标识（FNV-1a，在 const 上下文中确定计算）与期望类型 `T`。它不持有值，也不持有文件路径。`Token::new` 是 const 函数，参数是 `&'static str` 的规范 key；句柄常量名只服务代码可读性，key 的合法性在预热时校验，不合法的 key 或缺失的 key 都成为错误，不会静默回退。`Token::key()` 返回这个规范 key。

`Token<T>` 实现 `Clone`、`Copy`、`Debug`、`PartialEq` 与 `Eq`；相等性按 key 比较，`Debug` 只显示 key。它不实现 `Deref`，也不藏全局当前主题；`Token<T>::erased` 只在 `T: TokenValue` 时可用，供需求登记与预热使用。

同一个声明同时服务编辑器与运行时：rust-analyzer 能补全、跳转、改名、检查类型；运行时凭预计算的 key 哈希与值类型在已预热的快照里取到对应值。取值没有隐式转换：调用方通过 `ThemeSnapshot::get`/`try_get`（或 `Theme::snapshot().get`）显式把句柄交给当前主题快照，Rust 没有隐式求值，这一层无法省略。

### 2.2 SourceToken：原 token

原 token 不是颜色、字号或设计 token。它是一份 KV 源的访问柄，是 token 运行时唯一接触文件/内容的入口。

`SourceToken` 由源标识、`SourceLocation` 与一个 `Arc<dyn KvAdapter>` 组成。源标识是用于诊断与来源记录的稳定名称；定位信息由 `SourceLocation` 表示，只有两种形态：

- `SourceLocation::File(PathBuf)`：磁盘上的文件，内置适配器按 UTF-8 文本读取；
- `SourceLocation::Inline { name, content }`：内嵌在进程中的文本，带用于诊断的名称。

`SourceLocation` 带 `#[non_exhaustive]`，提供 `file(path)` 与 `inline(name, content)` 构造器。`SourceToken` 提供 `new(id, location, adapter)`、按适配器区分的 `css` / `json` / `toml`（参数为 `id` 与 `location`）、内嵌源构造器 `css_inline` / `json_inline` / `toml_inline`（参数为 `id`、显示名与内容）以及文件源构造器 `css_file` / `json_file` / `toml_file`（参数为 `id` 与路径）；`id()` 与 `location()` 读取两项信息，`Debug` 只显示这两项。

读取源文本集中在 `SourceLocation::read_text` 这一个 crate 内入口：文件走 `fs::read_to_string`，读取失败归类为源不可用（`AdapterError::unavailable`，消息为 `cannot read `{path}`: {error}`）；内嵌源直接克隆文本。文本开头可选的一个 UTF-8 BOM（U+FEFF）在这里统一剥除，三种内置适配器与所有自定义适配器看到的都是同一份剥除后的文本，BOM 不参与词法、内容与列号。

`SourceToken` 只控制访问：哪份源、怎么读、在主题里排第几。它不理解 key 的语义，不理解颜色、间距或主题。业务页面、组件和脚本不创建或读取文件型原 token，它们只持有 `Token<T>`；主题层的对应句柄是 `ThemeSource`（见 [theme-metrics.md](theme-metrics.md)）。

### 2.3 KV adapter：格式归一化器

适配器合约：

~~~rust
pub trait KvAdapter: Send + Sync {
    fn read(&self, location: &SourceLocation) -> Result<KvBatch, AdapterError>;
}

pub struct KvBatch {
    pub entries: Vec<KvEntry>,
    pub diagnostics: Vec<KvDiagnostic>,
}

pub struct KvEntry {
    pub key: String,
    pub value: RawValue,
    pub origin: Option<String>,
}
~~~

`KvEntry` 有 `new(key, value)`（`origin` 为 `None`）与 `with_origin(origin)`；`KvDiagnostic` 有 `new(message, origin: Option<String>)` 以及 `message()`、`origin()`。`KvBatch` 的 `diagnostics` 留给适配器报告非致命诊断，三种内置适配器返回空列表。

适配器把一种文件或内容格式转成扁平的 token key 到 `RawValue` 的表：嵌套对象按路径展平；数组保持数组；带类型标签的复合值保持为整个值，不展平；`origin` 记录格式能给出的位置。三种内置适配器产出的条目都按 key 字典序排列，因此同一内容在不同格式和不同书写顺序下得到相同的条目顺序。

key 语法与同源重复的校验发生在 `TokenStore` 的读取/合并阶段（阶段 `Read`），适配器产出的坏 key 与重复 key 在这里统一报错；CSS 适配器在词法阶段另外拒绝不合法的声明名，JSON 适配器在解析阶段检测同一 JSON 对象内的重复键，TOML 解析器拒绝重复键。

内置三种适配器：规范主题文件用受限 CSS 自定义属性方言，由 `CssAdapter` 读取；`JsonAdapter` 与 `TomlAdapter` 是兼容源格式，支持同一套值模型与复合值写法；其他格式需要实现 `KvAdapter` 才能读。格式差异只存在于适配器内。

`RawValue` 是格式无关的未解析值：布尔、数字、字符串、列表、映射、引用与带类型复合值。是否可接受、如何转成类型对象，由类型转换层决定；值的语法与映射见 §3.3。

### 2.4 TokenStore 与 ThemeSnapshot：驻留对象和已预热快照

`TokenStore` 是 builder：

~~~rust
#[derive(Default)]
pub struct TokenStore { /* sources, demands */ }

impl TokenStore {
    pub fn new() -> Self;
    pub fn mount(self, source: SourceToken) -> Self;
    pub fn require<T: TokenValue>(self, token: Token<T>) -> Self;
    pub fn with_demands(self, demands: &DemandSet) -> Self;
    pub fn prepare(self) -> Result<ThemeSnapshot, TokenError>;
}
~~~

它接收原 token 的有序挂载、调用 adapter、合并原始值表、跟踪句柄需求、执行引用解析与类型转换。`mount` 把源追加在所有已挂载源之后；`require` 追加一个类型化句柄；`with_demands` 追加一个 `DemandSet` 中的全部需求；`prepare` 消耗 store，成功时返回 `ThemeSnapshot`，失败时返回第一个 `TokenError`。`Debug` 输出源数量与需求数量。

`ThemeSnapshot` 是结果。它内部持有 `Arc` 包装的只读值表，`Clone` 只是共享同一份不可变数据；`Debug` 只报告已预热条目数。它只暴露转换后的类型化值：

~~~rust
impl ThemeSnapshot {
    pub fn get<T: TokenValue>(&self, token: Token<T>) -> T;
    pub fn try_get<T: TokenValue>(&self, token: Token<T>) -> Result<T, TokenError>;
}
~~~

`get` 在句柄没有在本快照中预热、或缓存值的类型与句柄不符时 panic，panic 文本就是 `try_get` 的错误文本；这两种情况都属于编程错误。`try_get` 返回阶段为 `Stage::Use` 的 `TokenError`。查找键是 `(token.id(), TypeId::of::<T>())`，不做字符串比较；`T: TokenValue` 要求 `Clone`，读取复制已缓存的值，不触碰源文件、不做临时转换。

生命周期如下：

~~~text
空
 -> 挂载原 token
 -> 读取为原始 KV 表
 -> 合并覆盖、建立 key 索引
 -> 需求收集 + 预热
 -> 封存为 ThemeSnapshot
 -> 激活或被替换
~~~

预热成功后不再向快照写东西。快照不保留源句柄、原始值表或诊断信息。热重载不修改快照，而是构造一份新快照并整体替换；主题切换也是换快照，不做局部重算。

### 2.5 需求集合 DemandSet

`DemandSet` 是类型化句柄的显式收集器：

~~~rust
#[derive(Debug, Clone, Default)]
pub struct DemandSet { /* erased tokens */ }

impl DemandSet {
    pub fn new() -> Self;
    pub fn require<T: TokenValue>(&mut self, token: Token<T>);
    pub fn with<T: TokenValue>(self, token: Token<T>) -> Self;
    pub fn extend(&mut self, other: &Self);
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
}
~~~

每个需求项记录 key、key 哈希、期望值的 `TypeId`、类型名与类型擦除后的转换函数，不记录具体值。`len()` 统计已登记句柄数量并包含重复项；`require` 与 `with` 都追加一项而不去重；`extend` 追加另一个集合的全部项。去重与类型冲突判定发生在 `TokenStore::prepare`：同一个 key 以相同类型重复登记时只有第一次生效，以不同类型登记同一个 key 时预热失败，消息为 `token key is demanded with different types: {existing} and {other}`。

## 3. key、原始值与主题写法

### 3.1 key 语法

- key 由一个或多个用英文句点分隔的段组成，每段只含小写 ASCII 字母和数字：例如 `color.bg.canvas`、`space.3`、`motion.duration.fast`。
- `is_valid_key` 判定这一语法：空 key、空段、连续点、首尾带点、空白、大写、连字符与下划线都不是合法 key。段内的 Unicode 小写字母同样不在语法内。
- 一个语义名由多个单词组成时，各单词全部小写、直接连写，不拆成额外点号层级，也不保留驼峰：`color.text.onaccent`、`color.accent.onaccent`、`color.focus.ringoffset`、`type.bodystrong`。`color.focus.ring` 与 `color.focus.ringoffset` 是同级角色。
- key 是标识符，不是用户可见文案，不做本地化，不按显示名查找。
- 一旦发布，重命名 key 视为破坏性变更。

### 3.2 合并和覆盖

同一个 key 出现在多个原 token 中时，挂载顺序靠后的覆盖靠前的。系统没有选择器、specificity 或 `!important`。

- 同一份源内重复：读取阶段直接报错。CSS 适配器在声明处报 `duplicate token key `{key}` in the same source`；JSON 同一对象的重复键由适配器报 `duplicate key `{key}` within one JSON object`；`TokenStore` 对每个源产出的条目再做 key 语法与重复检查，报 `invalid token key syntax` 或 `duplicate token key in the same source`，阶段为 `Read`，带源标识与 key。
- 不同源重复：合法的覆盖，最终值唯一。
- 覆盖发生在原始值层，之后才统一解析引用和转换类型；被引用的别名追到覆盖后的目标值。
- 一个主题内只使用最后合并出来的值，不保留“哪个组件对应哪个覆盖”这种局部规则。
- CSS 声明名 `--color-bg-canvas` 与 JSON/TOML 的 `color.bg.canvas` 是同一个 key；不同格式的源按同一张 key 表合并。

合并后的条目记录值、提供该值的源标识与来源位置（如 CSS 声明的行列）；覆盖后这两个来源字段属于覆盖者。

### 3.3 原始值模型

`RawValue` 是格式无关的未解析值：

~~~rust
pub enum RawValue {
    Bool(bool),
    Number(f64),
    String(String),
    List(Vec<RawValue>),
    Map(BTreeMap<String, RawValue>),
    Typed { type_name: String, fields: BTreeMap<String, RawValue> },
    Ref(String),
}
~~~

- `Bool`：布尔；
- `Number`：有限的 f64；
- `String`：文本；
- `List`：有序的值序列，元素可以是任意值，包括引用与带类型复合值；
- `Map`：按 key 排序的字符串键映射；只出现在列表项或复合值字段里，命名空间位置的普通对象会被展平；
- `Ref`：对另一个 token key 的引用；
- `Typed`：带类型标签的复合值，由类型标签与按字段名排序的字段表组成。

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

类型标签的语法由 crate 内的类型标签检查统一判定：首字符是小写 ASCII 字母，其余字符是小写 ASCII 字母、数字或连字符；CSS 的函数名与 JSON/TOML 的 `$type` 共用这条语法。

`RawValue::summary()` 给出用于诊断的确定性单行文本：`bool true`、`number 1.5`、`string "…"`（按 Rust `Debug` 的字符串形式）、`list of N item(s)`、`map with N entries`、`reference "key"`、`text-style with N field(s)`（其他类型标签同理）。超过 160 个字符时保留前 160 个字符并追加一个省略号 `…`。

### 3.4 规范主题文件：受限 CSS 自定义属性方言

规范主题源是 UTF-8 文本的 `.css` 文件，或同内容的内嵌源（开头的可选 UTF-8 BOM 已由适配器入口剥除），由内置的 `CssAdapter` 读取。它借用 CSS 自定义属性的外观，只是一份扁平的 token 表：没有选择器匹配，没有级联，也没有继承。设计文档里的 `key = value` 写法只表示逻辑取值；主题文件的唯一语法是下面定义的 CSS 方言。

**文件结构。** 文件只由注释与恰好一个 `:root { ... }` 规则组成。规则外只允许空白与注释；规则内只允许 `--token-name: value;` 形式的声明，每条声明都以 `;` 结尾，最后一条也一样。`:root` 之外的选择器、多于一个的 `:root` 规则、任何 at-rule（`@import`、`@media`、`@supports`、`@property` 等）以及规则外的普通声明都是读取错误。空规则 `:root {}` 合法，产生零条条目。

结构错误带有精确的位置：

- 文件开头不是 `:root`（例如 `body { ... }`、`@import ...`），或文件为空：在首个字符处报 `only a single `:root` rule is allowed; selectors and at-rules are not supported`；
- `:root` 后面紧跟既不是空白、`{` 也不是注释的字符（例如 `:root:hover`）：在 `:root` 起点报 `expected `:root` followed by `{``；
- `:root` 后缺少 `{`：在当前位置报 `expected `{` after `:root``；
- `:root` 规则结束后还有内容（第二个 `:root` 或任何非空白文本）：在首个多出字符处报 `unexpected content after the `:root` rule; a source may contain only one `:root` rule`；
- 规则内出现不以 `--` 开头的声明（包括规则内的 `@media`）：在声明起点报 `only `--token-name: value;` declarations are allowed inside `:root``；
- `:root` 规则到文件末尾仍未闭合：在文件末尾报 `unterminated `:root` rule: expected `}``；
- 规则内缺少 `:`：在当前位置报 `expected `:` after declaration name `--{name}``；
- 规则内缺少值（冒号后直接是 `;`、`}` 或文件末尾）：在当前位置报 `declaration `--{name}` is missing a value`；
- 规则内缺少 `;`（包括值后直接遇到 `}` 或下一个记号）：在当前位置报 `declaration `--{name}` must end with `;``；
- 同一份源内重复 key（例如同一个 `:root` 里写两次 `--space-3`）：在重复声明的起点报 `duplicate token key `{key}` in the same source`，带映射后的 key。

**声明名与 key。** 声明名以 `--` 开头，随后是若干仅由小写 ASCII 字母与数字组成的段，段之间用单个 `-` 连接。连字符映射为 key 的句点：`--color-bg-canvas` 对应 `color.bg.canvas`，`--space-3` 对应 `space.3`，`--type-bodystrong` 对应 `type.bodystrong`。大写字母、下划线、点号、连续或首尾的连字符都不属于这个名字语法，是读取错误，在声明起点报 `invalid declaration name `--{name}`: use lowercase ASCII letters and digits joined by single hyphens`；不合法的声明名没有可映射的 key，`--type-body-strong` 映射成的是 `type.body.strong`，不是 `type.bodystrong`。

**空白与注释。** `/* ... */` 不嵌套，可以出现在词法单元之间、等效于空白；未闭合的注释是读取错误，位置指向 `/*`，消息为 `unterminated comment (missing `*/`)`。字符串里的 `/*` 是普通字符。空白包括空格、制表、回车与换行，值可以跨行书写。行列按字符计数，CRLF 视为一次换行，制表符占一列。注释只出现在语法允许空白的位置：函数名与 `(` 之间、数字与单位之间、数字记号内部都不接受注释（`cubic-bezier/*c*/(...)` 会被当成裸标识符后报错，`8/*c*/dp` 会在 `dp` 处报声明缺少 `;`）；`var()` 的括号内两侧与变量名之后接受注释（`var(--space-3/*c*/)` 与 `var(/*c*/ --space-3)` 等价）。

**值。** 每个值位置接受下列任一形式，它们可以嵌套在列表与类型化值函数内：

- 布尔：`true`、`false` → `Bool`。关键字区分大小写；`TRUE` 报 `bare identifier `TRUE` is not a value; strings need double quotes`。
- 数字：可选 `-` 加至少一位数字，再加可选的小数部分（`.` 后至少一位数字）；不接受 `+`、指数、前导 `.` 或尾随小数点，只接受有限值 → `Number`。例如 `400`、`0.72`、`-2`。`+5` 与 `.5` 在值起点报 `unexpected character `+` in a value` / `unexpected character `.` in a value`；`5.` 报 `invalid number literal: expected digits after `.``；`-` 后没有数字报 `invalid number literal`；过长的数字溢出有限 f64 时报 `number literal must be finite`；`1e3` 会先读成带单位字面量再在后续字符处报声明缺少 `;`。
- 带单位字面量：数字字面量紧接一个或多个 ASCII 字母，例如 `8dp`、`-2dp`、`90ms`。整体成为 `String`，内容是原文（包括负号与单位）；数字与单位之间不能有空白或注释。单位是否合法、是否允许负号由类型转换器判断。
- 十六进制颜色：`#` 后接一个或多个 ASCII 字母数字，例如 `#0A141E`、`#0000001F`，映射为 `String`（原文）。`#` 后没有字母数字时在 `#` 处报 `expected hexadecimal digits after `#``。是否构成合法颜色由 `Color` 转换器决定；`#RGB` 简写能通过词法，但在预热时报颜色格式错误。
- 字符串：双引号包裹，内容不跨行；`\"` 与 `\\` 是仅有的转义，其他反斜杠序列是读取错误，在反斜杠处报 `unsupported string escape `\{other}`; only quote and backslash can be escaped`；未闭合的字符串在起始引号处报 `unterminated string literal`，跨行时在起始引号处报 `string literals cannot span lines`。单引号与未加引号的标识符都不表示字符串，前者报 `unexpected character `'` in a value`，后者报 `bare identifier `{name}` is not a value; strings need double quotes`；字体族名写成 `"Microsoft YaHei"`。→ `String`（解码后的文本）。
- 列表：`[` 值 `,` 值 … `]`，方括号包裹，逗号分隔，可为空 `[]`，不允许尾随逗号（在 `]` 处报 `trailing comma is not allowed in a list`）；元素保持顺序，可以是任意值 → `List`。缺少逗号时在下一项处报 `expected `,` or `]` in list`，未闭合时在 `[` 处报 `unterminated list: expected `]``。不在方括号里的裸逗号序列不是列表：`--space-3: 8dp, 16dp;` 读完 `8dp` 后在逗号处报 `declaration `--space-3` must end with `;``。`FontStack` 的字体族列表就是字符串列表，例如 `["Inter", "Noto Sans SC", "sans-serif"]`。
- 引用：`var(--token-name)`，`var` 小写，括号内只有一个 `--token-name` 形式的声明名（两侧可有空白或注释），映射为指向对应 key 的 `Ref`。`var()` 不能带第二个参数或回退值：遇到 `,` 在逗号处报 `` `var()` does not accept a fallback value``；变量名不以 `--` 开头、为空或含非法字符时报 `var() expects a single `--token-name` variable name` 或 `invalid variable name `{name}` inside `var()``；不能嵌套，不能省略括号，缺少 `)` 时报 `expected `)` after variable name`。
- 缓动函数：`cubic-bezier(a, b, c, d)`，恰好四个数字字面量，逗号分隔，映射为 `String`，规范形式为 `cubic-bezier(a, b, c, d)`（逗号后一个空格，数字字面量按原文保留）。数量不对或缺少逗号/右括号时在出错位置报 `cubic-bezier() needs exactly four comma-separated numbers`。控制点是否合法由 `Easing` 转换器判断。
- 类型化值函数：`type-name(field: value, field: value, ...)` → `Typed`。`type-name` 以小写字母开头，后接小写字母、数字或连字符；字段名符合 `[a-z][a-z0-9_]*`，否则在该字段处报 `typed values use `field: value` arguments with lowercase snake_case field names`；字段与值用冒号分隔，缺少冒号报 `expected `:` after field `{field}``；缺少值报 `field `{field}` is missing a value`；字段之间用逗号分隔，缺少逗号或右括号报 `expected `,` or `)` in `{type_name}(...)` value`；字段顺序无关；重复字段在重复字段处报 `duplicate field `{field}` in `{type_name}(...)` value`；尾随逗号在 `)` 处报 `trailing comma is not allowed in `{type_name}(...)` value`；空字段列表 `foo()` 词法上成立，预热时会因缺少必需字段而失败。类型标签与字段见 §3.7。
- 关键字与函数名区分大小写，只接受小写：`TRUE`、`Var`、`Text-Style` 都是读取错误；`Var(...)` 与 `Text-Style(...)` 报 `` `Var(` is not a supported function; exposed type names must be lowercase kebab-case``。

**函数与禁止项。** 函数名与 `(` 之间不能有空白或注释。只识别 `var`、`cubic-bezier` 与带字段的类型化值函数。列出名字的 CSS 原生函数在读取阶段直接报错，在函数名起点报 `the CSS function `{name}()` is not supported in this dialect`：`calc`、`min`、`max`、`clamp`、`env`、`attr`、`url`、`rgb`、`rgba`、`hsl`、`hsla`、`hwb`、`lab`、`lch`、`oklab`、`oklch`、`color`、`color-mix`、`linear-gradient`、`radial-gradient`、`conic-gradient`、`repeating-linear-gradient`、`repeating-radial-gradient`、`repeating-conic-gradient`。名字符合小写 kebab-case 的其他函数会被读成类型化值，未知类型标签在预热时作为类型错误报告；名字不符合该语法的函数在读取阶段报 `is not a supported function`。`!important`、算术表达式、CSS 转义序列、`@` 规则与嵌套的 `{ ... }` 值都不在方言内：值后多出的 `!important` 或算术记号在记号处报声明缺少 `;`，值开头的 `!` 或 `+` 报 `unexpected character ... in a value`，嵌套的 `{` 报 `unexpected character `{` in a value`，字符串里的 CSS 转义报 `unsupported string escape ...`。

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

**错误与位置。** 读取阶段失败的 `AdapterError` 带可选的 `position` 字符串 `line L, column C`（1-based，按字符计数）：位置指向出错的第一个字符；未闭合的结构指向它的开头，文件提前结束指向文件末尾。`AdapterError` 有 `message()`、`position()`、`key()`，`Display` 为 `message` 加可选的 ` at {position}`。源标识由宿主附上。每条 CSS 声明条的 `origin` 是声明名起始处的行列，预热阶段的错误用它作为 `location`；JSON 与 TOML 条目的 `origin` 为 `None`，错误里不出现位置。

声明名合法后，声明内部的取值、缺少冒号、缺少分号、缺少值、未闭合结构与同源重复声明等读取错误都带映射后的声明 key（适配器通过 `AdapterError::with_key` 携带，store 写入 `TokenError::key()`）；声明名本身不合法、选择器或规则级错误没有可映射的 key。

同一份源内重复的 key 是读取错误，带映射后的 key 与位置。词法合法但类型不合法的值不是读取错误：例如 `--space-3: 14px` 或 `--color-bg-canvas: #12345` 能读成 RawValue，在预热时失败，带 key、期望类型、原始值摘要与该声明的位置。

| 文件或值 | 阶段 | 结果 |
| --- | --- | --- |
| `body { --space-3: 8dp; }` | 读取 | `only a single `:root` rule is allowed; selectors and at-rules are not supported`，位置在 `body` |
| 两个 `:root` 规则 | 读取 | `unexpected content after the `:root` rule; a source may contain only one `:root` rule`，位置在第二个 `:root` |
| `--space-3: 8dp`（缺分号） | 读取 | `declaration `--space-3` must end with `;``，位置在 `}` 或文件末尾 |
| `--space-3: ;` | 读取 | `declaration `--space-3` is missing a value`，位置在 `;`；带 key `space.3` |
| `color: red;` | 读取 | `only `--token-name: value;` declarations are allowed inside `:root``，位置在 `color` |
| `--space-3: 8dp, 16dp;` | 读取 | `declaration `--space-3` must end with `;``，位置在 `, 16dp`；带 key `space.3` |
| `--space-3: calc(4dp + 4dp);` | 读取 | `the CSS function `calc()` is not supported in this dialect`；带 key `space.3` |
| `--space-x: var(--space-3, 16dp);` | 读取 | `` `var()` does not accept a fallback value``，位置在 `, 16dp` |
| `--space-x: 8dp !important;` | 读取 | `declaration `--space-x` must end with `;``，位置在 `!` |
| `--Space-3: 8dp;` | 读取 | `invalid declaration name `--Space-3`: use lowercase ASCII letters and digits joined by single hyphens`，无 key |
| 同一 `:root` 里两次 `--space-3` | 读取 | `duplicate token key `space.3` in the same source`，位置在第二条声明起点；带 key `space.3` |
| `--space-3: 14px;`，需求为 `Length` | 预热 | `length must use the `dp` unit (for example `8dp`), got `14px``，key `space.3`，期望 `Length`，原始值 `string "14px"`，位置在该声明起点 |
| `--space-3: -2dp;`，需求为 `Length` | 预热 | `length must not be negative, got `-2dp`` |

### 3.5 JSON 与 TOML 兼容源

JSON 与 TOML 是兼容源格式，由内置的 `JsonAdapter` 与 `TomlAdapter` 读取。它们与 CSS 归一化到同一套 key 与 RawValue：同内容主题在三种适配器下预热得到相同的类型化值。CSS 能表达的每个值在 JSON/TOML 里都有等价写法，反之亦然。

- 顶层是对象或表；非对象顶层报 `a token source must have an object/table at the top level`。普通嵌套对象/表按路径展平成点分 key，数组保持 `List`，叶子转成对应的 RawValue。点分 key 与嵌套写法等价：`{"space":{"3":"8dp"}}` 与 `{"space.3":"8dp"}` 都得到 key `space.3`。
- 带 `$type` 的对象是复合值：它成为所在 key 的 `Typed` 值，不展平，除 `$type` 外的字段名原样保留。根对象本身不能是 `$ref` 对象（报 `a token source cannot be a reference itself`），也不能是 `$type` 对象（报 `a token source cannot be a typed value itself`）。
- 带 `$ref` 的对象是引用：它只包含 `$ref` 一个键，值只接受字符串；多键报 `a `$ref` reference object may contain only the `$ref` key`，非字符串值报 `` `$ref` must be a string``，均为读取错误并带上展平路径 key。`$ref` 可以出现在顶层别名、列表项、复合值字段与嵌套对象中。目标 key 是否符合 key 语法、以及目标是否存在，在合并阶段检查：目标 key 非法报 `reference target `{target}` is not a valid token key`，缺失报 `reference target `{target}` is missing (reached from `{root}`)`，阶段都是 `Merge`。
- 带 `$type` 的对象不能同时含 `$ref`。同时含两者时在 `$ref` 形状检查处失败，消息为 `a `$ref` reference object may contain only the `$ref` key`。`$type` 只接受字符串，否则报 `` `$type` must be a string``；类型标签遵循小写 kebab-case 语法，否则报 `` `$type` must be a lowercase type tag such as `text-style`, got `{tag}` ``。`$type` 的值未知或与期望类型不符时，在预热时作为类型错误报告；`$type` 不是字符串、标签语法不合法，或与 `$ref` 同时出现，是读取错误。
- 复合值字段内的普通对象保留为 `Map`（或按 `$type`/`$ref` 变为 `Typed`/`Ref`），不展平；是否合法由字段类型判定。数组元素中的对象与数组同样保持原有形状，`$ref` 与 `$type` 在数组元素里照常识别。
- 没有 `$type` 的普通嵌套对象始终展平：复合 token 漏写 `$type` 时同样按普通对象展平，展平出的每个 key 都按 §3.1 的 key 语法校验。只要有展平 key 含下划线、大写等非法字符，`TokenStore` 在读取阶段就报 `invalid token key syntax`：例如漏写 `$type` 的 `text-style` 会把字段 `font_family` 展平成 `type.body.font_family`，这是读取错误，key 为 `type.body.font_family`。只有全部展平 key 合法时（例如 `elevation` 的 `shadow`、`surface`、`border`），需求句柄指向的复合 key 才在合并表里不存在，预热阶段报告 `required token is missing`（key 为需求 key，期望类型为需求类型，位置与源省略）。适配器不会猜测补全 `$type`。
- TOML 的整数与浮点都转成 `Number`；`Number` 是有限 f64，TOML 的 `nan`、`+nan`、`-nan`、`inf`、`+inf`、`-inf` 在读取阶段拒绝，消息为 `TOML float values must be finite (nan and inf are not token numbers)`，并附上第一个非有限字面量的 `bytes start..end` 位置与展平后的 key；TOML 日期时间不是 token 值，是读取错误，消息为 `TOML datetime values are not token values`。TOML 的数组表、内联表与点分 key 在展平和值层面等价。
- JSON 同一对象内的重复键是读取错误，适配器用自定义访问器显式检测，消息为 `duplicate key `{key}` within one JSON object`（外层包装为 `invalid JSON: ...`），不由后一个静默覆盖；展平后不同路径落到同一个 key（例如嵌套 key 与点分 key 并列）时，由 `TokenStore` 报 `duplicate token key in the same source`。JSON 的 `null` 不是 token 值，报 `null is not a token value`；非有限或越界的数字报 `token numbers must be finite` 或 JSON 解析错误；JSON 语法错误报 `invalid JSON: {error}`，位置为 serde_json 给出的 `line L, column C`。TOML 语法错误报 `invalid TOML: {error}`，有 span 时位置为 `bytes start..end`。
- JSON/TOML 的展平路径错误（`$ref`/`$type` 对象形状、`null`、非有限数、TOML datetime 等）经 `AdapterError::with_key` 带上出错路径的 key；文件级语法错误与根对象形状错误没有 key。JSON/TOML 条目没有来源位置，`origin` 为 `None`，对应的 `TokenError::location()` 也为 `None`。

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
| `{"x":{"$ref":"y","extra":1}}` | 读取 | `a `$ref` reference object may contain only the `$ref` key`，key `x` |
| `{"x":{"$type":1}}` | 读取 | `` `$type` must be a string``，key `x` |
| `{"x":{"$type":"text-style","$ref":"y"}}` | 读取 | `a `$ref` reference object may contain only the `$ref` key`，key `x` |
| `{"type":{"body":{"font_family":{"$ref":"font.ui"},...}}}` | 读取 | 漏写 `$type` 后按普通对象展平，`type.body.font_family` 含下划线，报 `invalid token key syntax`，key `type.body.font_family` |
| `{"elevation":{"raised":{"shadow":[],"surface":{"$ref":"color.bg.raised"}}}}` | 预热 | 漏写 `$type` 后展平出的 key 都合法，但 `elevation.raised` 不存在，报 `required token is missing` |
| `{"elevation":{"raised":{"$type":"elevation","shadow":[{"offset_x":"0dp",...}],"surface":{"$ref":"color.bg.raised"}}}}` | 预热 | 列表项不是 `shadow-layer` 复合值，报 `expected a `shadow-layer` value, got map with {n} entries`，字段路径 `shadow[0]` |
| `{"x":{"$type":"unknown-tag","a":1}}`，需求为 `x: Length` | 预热 | 类型错误，字段路径为空，消息 `expected a string value (8dp), got unknown-tag with 1 field(s)` |

### 3.6 引用与解析上下文

引用是一等值：顶层别名可以指向另一个 key；复合值字段与列表项可以引用另一个 token；被引用的值自身也可以含引用。引用按合并后的最终 key 表解析，因此前向引用与后向引用等价，跨源的别名追到覆盖后的目标。解析在预热阶段按需求进行：没有被需求的 token 不会被解析或转换。

解析规则：

- 引用链一直追到不再是 `Ref` 的最终值。目标存在且目标 key 符合 key 语法；否则是引用错误（合并阶段）。
- 任何引用若回到当前解析栈上已有的 key（根级引用链上的 key，或字段/列表解析中正在转换的目标值 key），或回到本次引用链上已访问的 key，就是引用环，属于引用错误。错误消息按顺序列出完整 key 链，并带引用所在的字段路径：活动栈上的环从栈上最早的相关 key 开始，经活动前缀与本次引用链回到重复的 key（例如 `elevation.raised -> shadow.a -> elevation.raised`，自环写成 `elevation.raised -> elevation.raised`）；同一引用链内的环列出从起点到重复结束的链（如 `font.ui -> font.alt -> font.ui`）。
- 类型一致性按位置判定：顶层按需求句柄的期望类型，复合值字段按字段类型，列表项按元素类型。最终值转换失败是类型错误（预热阶段）。key 表本身不携带类型声明，因此目标“类型”由转换结果体现。
- 语义角色字段（§3.7）在解析前只接受引用；内联字面量即使类型相符也被拒绝，消息为 `a semantic role field must reference a token, got {summary}`。引用解析后的值再按字段的标量类型转换。
- 解析到另一个复合值或列表中的引用时，解析上下文在转换该目标值期间把解析得到的最终 key 压入活动解析栈，因此嵌套环同样会被发现。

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
    /// 最终字面值所在的 token key；没有发生解引用时是根 key。
    pub key: &'a str,
    /// 不再是引用的最终原始值。
    pub value: &'a RawValue,
}
~~~

- 根上下文由 store 创建，根 key 是正在预热的根 token key，路径为空；`ParseContext::new` 是 crate 内部入口。传给转换器的 `raw` 是根级引用链已经解析后的最终字面值；顶层别名由 store 处理，字段与列表内的引用由上下文处理。
- `field` 与 `item` 只改变错误路径前缀，不改变根 key、key 表或活动解析栈。路径以字段名用 `.` 连接，列表项写成 `[i]` 紧跟在所属路径后：`surface`、`shadow[0]`、`shadow[0].offset_x`。根路径为空，不出现在错误里。
- `resolve` 只沿引用链走并报告引用错误（目标缺失、目标 key 非法、引用环），不执行类型转换。`raw` 不是引用时它直接返回 `Resolved { key: self.key, value: raw }`；发生解引用时返回最终非引用值与目标 key。目标 key 非法报 `reference target `{current}` is not a valid token key`；目标缺失报 `reference target `{current}` is missing (reached from `{self.key}`)`；活动栈上的环与本次引用链内的环分别按上面的链格式报 `reference cycle: ...`。
- `parse::<T>` 等于先 `resolve`、再在发生了引用解析时把最终 key 压入活动栈、把最终值交给 `T::from_raw` 并弹出。若发生了解引用，类型错误的说明会追加 `` (after resolving references to `{key}`)``；字段路径在错误没有路径时由当前上下文补齐（最内层路径优先）。
- `parse_role::<T>` 先检查 `raw` 是 `Ref`，不是引用时在当前路径报 `a semantic role field must reference a token, got {summary}`，否则执行 `parse::<T>`。它用于 `elevation` 的 `surface`、`border`，`shadow-layer` 的 `color` 与 `text-style` 的 `font_family`（`T` 为 `FontStack`）。
- 列表字段用 crate 内的 `parse_list::<T>`：先解析字段级引用，再要求结果是 `List`（否则报 `expected a list, got {summary}`），逐项用 `item(index).parse::<T>` 解析并在第一个失败项处停止；字段级引用解析后同样把最终 key 压入活动栈，错误同样补上 `` (after resolving references to `{key}`)`` 说明。
- 转换器返回的 `TokenValueError` 带消息、可选的字段路径和失败种类（引用失败或值失败）；`message()`、`path()` 与 `is_reference()` 读取这些项。上下文产生的引用失败映射为合并阶段，其余值失败映射为预热阶段。
- `ParseContext::detached(key)` 给出一个不带 key 表的独立上下文，供不涉及引用的标量转换器直接测试；在这个上下文里解析引用会返回引用错误 `reference target `{target}` cannot be resolved without a token table`。
- 根转换器在调用字段转换时用 `field(..)`/`item(..)` 派生上下文，嵌套转换器产生的相对路径因此自动带上外层前缀。

### 3.7 类型、转换器与复合值

标量类型与 RawValue 的对应如下（缺失的需求 key 与非法字面量都在预热阶段失败）：

| 类型（`TYPE_NAME`） | RawValue | 合法值 |
| --- | --- | --- |
| `Color` | `String` | `#RRGGBB` 或 `#RRGGBBAA`；大写十六进制数字同 `a-f` 与 `A-F` 一样接受；八位形式的最后两位是 alpha；非法色值不夹取，直接报错 |
| `Length` | `String` | 十进制数加 `dp`，有限且非负；以 `-` 开头的字面量（包括 `-0dp`）一律拒绝 |
| `SignedLength` | `String` | 十进制数加 `dp`，有限，可带负号 |
| `Number` | `Number` | 有限 f64 |
| `Duration` | `String` | 十进制数加 `ms`，有限且非负 |
| `Easing` | `String` | `cubic-bezier(x1, y1, x2, y2)`，四个有限数，x1 与 x2 在 0..=1 |
| `FontWeight` | `Number` | 1..=1000 的整数 |
| `FontFamily` | `String` | 非空且不是全空白的字体族名 |
| `FontStack` | `List` | 非空、有序的字体族名列表；每项是 `String`，非空且不是全空白，条目互不重复 |

各标量类型的校验与错误文本：

- `Color`：`Color::from_hex` 只接受 7 字节（`#RRGGBB`）或 9 字节（`#RRGGBBAA`）的十六进制字符串，错误为 `invalid color `{text}`: expected #RRGGBB or #RRGGBBAA`；`from_raw` 遇到非字符串报 `expected a hex color string (#RRGGBB or #RRGGBBAA), got {summary}`。分量归一化到 `0..=1`（每通道 `/ 255`），六位形式 alpha 为 1；`r()`、`g()`、`b()`、`a()` 读取分量。
- `Length`：非字符串报 `expected a string value (8dp), got {summary}`；后缀不是 `dp` 报 `length must use the `dp` unit (for example `8dp`), got `{text}``；以 `-` 开头报 `length must not be negative, got `{text}``；数字部分不符合十进制语法报 `{text} is not a decimal number`，非有限报 `{text} is not finite`。`dp()` 返回 dp 数值。
- `SignedLength`：与 `Length` 并列的独立类型，字面量语法相同但允许负号；`from_raw` 的非字符串提示为 `expected a string value (-2dp), got {summary}`，`dp()` 返回 dp 数值。它只用于明确允许负号的字段：`ShadowLayer` 的 `offset_x`、`offset_y`、`spread` 与 `TextStyle` 的 `tracking`。`blur`、`font_size`、`line_height` 以及 `space.*`、`size.*`、`radius.*`、`border.*` 等度量仍是 `Length`；把 `-2dp` 用于这些 token 会在预热时失败。同一字面量在 CSS 写 `-2dp`，在 JSON/TOML 写 `"-2dp"`。
- `Number`：`RawValue::Number` 只接受有限值，否则报 `number must be finite`；其他 RawValue 报 `expected a number, got {summary}`。`get()` 返回 f64。
- `Duration`：非字符串报 `expected a string value (90ms), got {summary}`；后缀不是 `ms` 报 `duration must use the `ms` unit (for example `90ms`), got `{text}``；以 `-` 开头报 `duration must not be negative, got `{text}``；数字部分错误同十进制解析。`ms()` 返回毫秒数值。
- `Easing`：非字符串报 `expected a cubic-bezier string, got {summary}`；`Easing::from_css` 要求文本为 `cubic-bezier(...)`，否则报 `easing must be written as cubic-bezier(x1, y1, x2, y2), got `{text}``；逗号分隔后不是四个数字报 `cubic-bezier needs exactly four numbers, got `{text}``；数字不是有限十进制数报十进制解析错误；x1 或 x2 不在 0..=1 报 `cubic-bezier x control points must be within 0..=1, got `{text}``；y 分量只要求有限。`x1()`、`y1()`、`x2()`、`y2()` 读取控制点。
- `FontWeight`：数字是有限整数且位于 1..=1000，否则报 `font weight must be an integer in 1..=1000, got {value}`；非数字报 `expected a numeric font weight in 1..=1000, got {summary}`。`value()` 返回 u16。
- `FontFamily`：字符串去空白后非空，否则报 `font family name must not be empty`；非字符串报 `expected a font family name string, got {summary}`。`name()` 返回原文本。
- `FontStack`：非列表报 `expected an ordered list of font family names (FontStack), got {summary}`；空列表报 `font stack must contain at least one font family`；列表项不是字符串时在该项路径报 `font stack entries must be font family name strings, got {summary}`；空白项报 `font family name must not be empty`；重复项报 `duplicate font family `{name}` in font stack`。条目顺序原样保留，通用族名（如 `sans-serif`、`serif`、`monospace`、`system-ui`）作为普通字符串写在末尾。`families()` 返回 `&[FontFamily]`。`FontFamily` 仍是单个字体族名，不承载链。

**字体栈。** `FontStack` 是字体角色的值类型，承载有序回退链；`font.ui`、`font.mono`、`font.emoji` 是 `FontStack` token，写法为 CSS `--font-ui: ["Inter", "Noto Sans SC", "sans-serif"];` 或 JSON/TOML 的字符串数组。`text-style` 的 `font_family` 字段引用这样的字体角色 token，解析后得到 `FontStack`。错误消息给出出错的条目下标或重复的族名，字段路径写成 `[i]`；引用被字段解析时，下标接在字段名之后，例如 `font_family[1]`。

**复合值。** 主题方言有三个带类型标签的复合类型。类型标签在 CSS 中作函数名、在 JSON/TOML 中作 `$type` 的值；字段名在三种格式中相同，统一使用小写 snake_case。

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

`ShadowLayer` 是单个阴影层的类型，`elevation` 的 `shadow` 字段是 `ShadowLayer` 列表，阴影配方本身没有单独的标签。`Elevation` 是 surface 与 border 的配对类型：它们与阴影 `color` 一样在原始值里只接受对颜色 token 的引用，转换后保存解析得到的 `Color`；等级与语义角色的配对由主题检查负责（见 [theme-metrics.md](theme-metrics.md)）。

字段规则：

- 根值是类型标签匹配的 `Typed` 值。其他标签报 `expected a `{tag}` value, got typed value `{other}``，其他形状报 `expected a `{tag}` value, got {summary}`，字段路径是当前位置（根值没有路径）。
- 必需字段缺失与未知字段都是预热错误，字段路径是缺失或未知的字段名：缺失报 `missing required field `{name}``，未知报 `unknown field `{name}``。字段顺序无关；类型转换按 `TextStyle` 的 `font_family`、`font_size`、`font_weight`、`line_height`、`tracking`，`ShadowLayer` 的 `offset_x`、`offset_y`、`blur`、`spread`、`color`，`Elevation` 的 `shadow`、`surface`、`border` 的顺序进行，遇到第一个失败字段即停止。未知字段在必需字段检查之前被拒绝。重复字段在读取阶段按格式拒绝（CSS 重复字段名、JSON 重复键、TOML 重复键）。
- 字段值可以是字面量或引用，引用按 §3.6 解析。角色字段（`surface`、`border`、阴影 `color`、`font_family`）的原始值只接受引用；内联字面量在字段路径报 `a semantic role field must reference a token, got {summary}`。字段的最终值按字段类型转换，失败时在该字段路径报类型错误。
- 列表字段可以引用一个列表 token；列表项逐个按元素类型解析，路径带下标。列表项不是 `shadow-layer` 复合值（也非解析后为它的引用）时在该下标路径报 `expected a `shadow-layer` value, got ...`。
- 颜色角色引用是否属于 `color.bg.*` / `color.border.*`、字体角色引用是否属于 `font.*`，以及语义配对是否正确，由主题检查负责；token 运行时只保证它是引用、目标存在并转换为字段类型（`Color` 或 `FontStack`）。
- `Elevation` 转换不规定最少阴影层数：空 `shadow` 列表在类型层合法，供 `elevation.flat` 使用；raised、overlay、modal 至少两层的规则由 [elevation.md](elevation.md) 定义并由主题语义检查执行。

复合值的负例（需求为 `type.body: TextStyle` 或 `elevation.raised: Elevation`）：

| 输入片段 | 阶段 | key | 字段路径 | 结果 |
| --- | --- | --- | --- | --- |
| `text-style(font_family: var(--font-ui), font_size: 14px, font_weight: 400, line_height: 22dp, tracking: 0dp)` | 预热 | type.body | font_size | `length must use the `dp` unit (for example `8dp`), got `14px`` |
| `text-style(font_family: "Inter", font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp)` | 预热 | type.body | font_family | `a semantic role field must reference a token, got string "Inter"` |
| `text-style(font_family: var(--font-ui), ...)`，而 `--font-ui: "Inter"` | 预热 | type.body | font_family | `expected an ordered list of font family names (FontStack), got string "Inter"`，并注明解析到 `font.ui` |
| `--font-ui: [];`，需求为 `FontStack` | 预热 | font.ui | （根） | `font stack must contain at least one font family` |
| `--font-ui: ["Inter", "Inter"];`，需求为 `FontStack` | 预热 | font.ui | `[1]` | `duplicate font family `Inter` in font stack` |
| `--font-ui: ["Inter", "  "];`，需求为 `FontStack` | 预热 | font.ui | `[1]` | `font family name must not be empty` |
| `text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp)` | 预热 | type.body | tracking | `missing required field `tracking`` |
| `text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: "400", line_height: 22dp, tracking: 0dp)` | 预热 | type.body | font_weight | `expected a numeric font weight in 1..=1000, got string "400"` |
| `elevation(shadow: [], surface: var(--color-bg-raised))` | 合法 | — | — | `border` 省略，阴影为空列表 |
| `elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: -1dp, spread: 0dp, color: var(--color-shadow-contact))], surface: var(--color-bg-raised))` | 预热 | elevation.raised | shadow[0].blur | `length must not be negative, got `-1dp`` |
| `elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: #0000001F)], surface: var(--color-bg-raised))` | 预热 | elevation.raised | shadow[0].color | `a semantic role field must reference a token, got string "#0000001F"` |
| `elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)), 8dp], surface: var(--color-bg-raised))` | 预热 | elevation.raised | shadow[1] | `expected a `shadow-layer` value, got string "8dp"` |
| `elevation(shadow: [], surface: var(--color-missing))` | 合并 | elevation.raised | surface | `reference target `color.missing` is missing (reached from `elevation.raised`)` |
| `border: #00000014` | 预热 | elevation.raised | border | `a semantic role field must reference a token, got string "#00000014"` |
| JSON 列表项缺少 `$type: "shadow-layer"` | 预热 | elevation.raised | shadow[0] | `expected a `shadow-layer` value, got map with {n} entries` |
| 在 `type.body` 上写 `elevation(...)` | 预热 | type.body | （根） | `expected a `text-style` value, got typed value `elevation`` |
| `--font-ui: var(--font-alt); --font-alt: var(--font-ui)` 且 `font_family: var(--font-ui)` | 合并 | type.body | font_family | `reference cycle: font.ui -> font.alt -> font.ui` |

错误里的原始值摘要是根 token 顶层引用链最终字面值（`top.value`）的 RawValue 摘要（例如 `text-style with 5 field(s)`）；字段级错误的说明通过 `got ...` 带上该字段的原始值摘要，期望类型字段仍是根需求类型（例如 `TextStyle`），字段本身的期望类型写在消息里。源标识与位置来自顶层引用链最终字面值所在的条目，字段内的引用解析不替换成字段目标条目的来源或位置。

## 4. 从加载到可用化

1. **挂载**：宿主给出有序原 token 表。原 token 指定源和 adapter。
2. **读取**：adapter 读成 `KvBatch`；`TokenStore` 检查 key 语法、同源重复与源不可用。CSS 方言违规、JSON/TOML 语法错误、`$ref` 与 `$type` 对象形状不合法都在这一步失败；源不可用归入 `Mount`，格式或 key 错误归入 `Read`。
3. **合并**：按挂载顺序覆盖，得到每主题一份的原始 key 表，每个 key 记录值、提供值的源标识与来源位置（覆盖者是后来的源）。
4. **需求**：界面组合过程中创建或显式登记的 `Token<T>` 组成 `DemandSet` 或直接登记到 `TokenStore`；store 知道本主题需要校验哪些句柄。需求只含句柄身份与类型，不含具体值。
5. **预热**：依次处理每个需求：同 key 同类型重复跳过，同 key 不同类型报 `token key is demanded with different types`；从需求 key 出发解析顶层引用链，转换类型、解析复合值字段与列表内的引用、验证全部需求，并把转换结果放入以 `(key 哈希, TypeId)` 为键的缓存；哈希相同而 key 不同的碰撞报 `token identifier collision between `{existing}` and `{demand}``。任何一项失败，`prepare` 返回第一个 `TokenError`，不产生快照。
6. **封存**：得到只读 `ThemeSnapshot`。原始值表、来源解析状态与源句柄都被丢弃，快照只保留已预热的类型化结果。
7. **使用**：`ThemeSnapshot::get(handle)` 只读转换后的类型值；不读文件、不查字符串、不做临时转换。未预热的句柄或类型不符由 `try_get` 返回 `Stage::Use` 错误，`get` 直接 panic。
8. **切换**：选择另一份已经预热好的快照，或整体替换。显式传参，不设全局可变的“当前主题”。

预热是“从加载到可用化”的硬闸门。因为系统不维护全量类型定义表，类型错误无法靠预先登记发现，所以主题启用前会把本主题的需求集合全部验证一遍；`TokenStore::prepare` 消耗 store，失败时既没有半成品快照，也没有可继续追加的来源。

## 5. 需求集合怎么来

Token 运行时本身不猜“页面会用到哪些 token”。它接受一个需求集合，入口是 `TokenStore::require` 与 `TokenStore::with_demands`，收集器是 `DemandSet`：

- 主题层在 `ThemeBundle::prepare` 中按角色清单逐项登记全部角色对应的类型化句柄（`Token<Color>`、`Token<Length>`、`Token<FontStack>`、`Token<TextStyle>`、`Token<Elevation>` 等，按 `RoleKind` 选择），因此由真实主题目录准备出的快照包含全部 106 个标准角色；
- 调用方也可以在视图构建、布局或组件装配阶段累积 `DemandSet`，再一次性交给 `TokenStore::with_demands`；两种来源进入同一个 `prepare` 调用。

需求集合在 `TokenStore::prepare` 中按 key 去重后统一校验；同 key 同类型只保留第一次登记的顺序，同 key 不同类型是预热错误。预热完成后才进入使用阶段；快照里不存在未登记的需求，绘制中途首次提出的未验证句柄不是补读信号，而是使用阶段错误：`try_get` 返回 `Stage::Use` 的 `TokenError`（消息 `token was not prepared in this theme snapshot`），`get` 直接 panic。

标准主题的全部 106 个角色都由 `gelv-theme` 在准备时登记为需求；`gelv_ui::tokens` 里的 106 个句柄与 `RoleInventory::standard()` 一一对应，单元测试核对两者的 key 集合与数量。

## 6. 主题、快照与作用域

- 一份 `ThemeSnapshot` 对应一个主题 profile。profile 由 [theme-metrics.md](theme-metrics.md) 定义，包含颜色模式、对比度等轴。
- 不同 profile 各自构建、各自预热，不共享可变状态。
- 快照可以低成本共享：`ThemeSnapshot` 内部是 `Arc`，`Clone` 共享同一份不可变数据；读取是只读的。`gelv_ui::Theme` 把 profile 与 `Arc<ThemeSnapshot>` 包装成一个显式主题值，`Theme::prepare` 从 `ThemeBundle` 准备单个 profile，`Theme::from_prepared` 消费 `PreparedTheme` 并只保留快照，`profile()` 与 `snapshot()` 分别读取两者。
- 多个窗口可以持有不同的 `Theme` 与快照；系统不存在“全局当前主题”。切换主题是显式换传入的 `Theme` 或快照。
- 热重载只构造新快照并整体替换；旧快照的句柄继续读到旧值，不会读到新主题值，也不会出现新旧混合。

## 7. 错误模型

全部错误都是结构化的，系统不做静默 fallback。`Stage` 有五个变体，`as_str()` 与 `Display` 给出小写阶段名：`mount`、`read`、`merge`、`prepare`、`use`。

| 阶段 | 错误 | 行为 |
| --- | --- | --- |
| 挂载（`Mount`） | 源不可用或不可读（文件缺失、不可读、非 UTF-8 等），`AdapterError::unavailable` | 主题不可激活 |
| 读取（`Read`） | 格式解析失败（CSS 方言违规、JSON/TOML 语法错误）、坏 key、同源重复、`$ref`/`$type` 对象形状非法、非有限数字（TOML `nan`/`inf`） | 主题不可激活 |
| 合并（`Merge`） | 引用不能解析：目标缺失、目标 key 非法、引用环（顶层或复合值/列表内） | 主题不可激活 |
| 预热（`Prepare`） | 缺失需求、值字面量非法、类型不符、复合值类型标签不符、必需字段缺失、未知字段、字段类型不符、语义角色字段不是引用、`FontStack` 条目不合法、同 key 不同类型需求、哈希碰撞 | 主题不可激活 |
| 使用（`Use`） | 对未预热句柄取值、跨快照误用 | 编程错误；`try_get` 返回错误，`get` 直接 panic |

`TokenError` 携带阶段、消息，以及按来源填充的可选字段：源标识 `source()`、token key `key()`、字段路径 `field_path()`、期望类型 `expected_type()`、原始值摘要 `raw_summary()`、来源位置 `location()`。

- 读取错误的 key 是源里违规的 key 或映射后的声明 key（适配器通过 `AdapterError::with_key` 携带，store 转写到 `TokenError::key()`）；CSS 中声明名合法后，该声明内的值/冒号/分号/重复声明等读取错误都带映射后的声明 key，同源重复声明带该 key。声明名本身不合法、选择器或规则级错误没有可映射的 key，消息直接指出违规内容与位置；适配器能给出位置时附上位置（CSS 为 `line L, column C`，JSON 语法错误为 `line L, column C`，TOML 解析错误与 TOML 非有限数字为 `bytes start..end`）。挂载错误带源标识，没有 key、期望类型或原始值摘要。
- 合并与预热错误里的 key 始终是正在预热的根 token key（解析的起点）；引用目标缺失或非法时，目标 key 写在消息里。`raw_summary` 是根 token 顶层引用链最终字面值的 RawValue 摘要；顶层引用解析在目标缺失或成环处失败时，取链上最后一条存在条目的原始值摘要。字段与列表内引用解析失败时，`raw_summary`、源标识与位置仍来自顶层引用链最终字面值所在条目，不替换成字段目标条目。
- `expected_type()` 是需求句柄的 `TokenValue::TYPE_NAME`（根类型名，如 `Color`、`Length`、`TextStyle`）；复合字段本身的期望类型只写在错误消息的 `got ...` 说明里。缺失需求 key 的错误只有阶段、消息、key 与期望类型（消息 `required token is missing`），没有源、原始值摘要与位置。
- `field_path()`（由 `TokenError::field_path()` 读取）只出现在复合值或列表内部：字段名以 `.` 连接，列表项写成 `[i]` 紧跟在所属路径后。根级错误没有字段路径。字段路径为空不出现在错误里。
- 源标识与位置来自提供最终原始值的那条条目（CSS 是声明名起始处的行列）；引用解析失败时来自链上最后一条存在的条目；适配器无法给出位置时省略。
- 错误的显示顺序固定为阶段、消息、key、字段路径、期望类型、原始值摘要、源标识、位置，缺失的部分跳过：`[prepare] message (key: type.body) (field: font_size) (expected: TextStyle) (raw: text-style with 5 field(s)) (source: base) (at: line 3, column 5)`。`TokenError` 的 `Display` 按这一顺序输出；`AdapterError` 的 `Display` 为消息加可选的 ` at {position}`；`TokenValueError` 的 `Display` 为消息加可选的 ` at field {path}`。
- 主题加载失败时调用方拿到的是结构化 `TokenError`，没有半成品快照可用；界面不展示“半套主题”。

错误字段在各类失败里的填充规则：挂载失败与读取失败由 `TokenStore::merge_sources` 包装 `AdapterError` 产生，带源标识与可用的 key/位置；顶层引用链失败（缺失、非法目标、环）由 `resolve_top_level` 产生，阶段 `Merge`，带根 key、期望类型与链上最后一条存在条目的摘要/源/位置；缺失需求 key 由 `resolve_top_level` 产生，阶段 `Prepare`，只有 key 与期望类型；类型转换失败由 store 包装 `TokenValueError` 产生，带根 key、期望类型、最终原始值摘要、源与位置以及可选的字段路径，若 `TokenValueError::is_reference()` 为真则阶段 `Merge`，否则阶段 `Prepare`，若顶层解引用到别的 key 且不是引用错误，消息末尾追加 `` (after resolving references to `{final_key}`)``；使用失败由 `ThemeSnapshot::try_get` 产生，阶段 `Use`，带 key 与期望类型，在没有缓存值或类型不符时分别报 `token was not prepared in this theme snapshot` 与 `prepared value has an unexpected type`。

## 8. 不变量

- 没有中央全量定义表：token 运行时对 key 前缀与类型没有预注册清单，增加一个普通 token 只需要源中的 key 和在代码里声明句柄；主题语义角色另由 `gelv-theme` 的角色清单登记并与 `gelv_ui::tokens` 对应（见 [theme-metrics.md](theme-metrics.md)）。
- 运行时只有一种 token 对象 `Token<T>`，不分“原始 token 类/语义 token 类”；分层靠命名约定和主题文件，不靠两套机制。
- 任意数量 token 不改变加载流程；流程只由源、需求和类型决定。
- 同一主题内每个 key 最终只有一个值；覆盖规则固定为后挂载者胜出。
- `ThemeSnapshot` 封存后不可变，绘制期不产生文件 IO 和字符串查找（查找使用 key 哈希与 `TypeId`）。
- 每个已预热 token 的转换结果被缓存且只转换一次；变化只能通过换快照发生。
- 所有缺失和类型错误在主题快照封存前失败，不显示局部主题；`prepare` 失败不返回半成品。
- 规范主题文件只有一种写法（受限 CSS 自定义属性方言）；JSON 与 TOML 是兼容源，三种内置适配器对同内容产生相同结果。
- 原始值只有一套模型；格式差异在适配器内结束，类型语义只在转换器里。
- 语义角色字段只能引用 token，不能内联字面量；引用存在、可解析且能按字段类型转换在快照封存前检查。
- 复合值的每个字段错误都能定位到 key 与字段路径；缺失、未知、类型不符都在快照封存前失败。
- 普通长度拒绝负值；只有明确声明为 `SignedLength` 的字段或类型接受负号。
- 字体角色是 `FontStack`，回退顺序原样保留；`FontFamily` 只表示单个字体族名。
- 句柄相等性按 key 判定，值读取按 `(key 哈希, TypeId)` 查表；同一 key 以不同类型登记需求是预热错误，不同 key 发生哈希碰撞也被显式报错。
- 每个源在一次 `TokenStore::prepare` 中只由 adapter 读取一次；预热后的取值与克隆不访问源。

## 9. 测试与守卫

`gelv/token/tests/` 下的测试按机制覆盖运行时：

- `acceptance.rs` 覆盖 JSON/TOML 同内容等价、嵌套与点分 key 展平等价、坏 key 与同源重复、多源覆盖、前后向引用、合并/预热/使用三类错误、同 key 不同类型需求、自定义适配器的读取与转换次数、`DemandSet` 与 `Use` 错误、`get` 对未预热句柄的 panic、快照整体替换、数组保留与自定义 `TokenValue`、`$ref` 形状、文件挂载错误以及 TOML 非有限浮点的位置；
- `css_adapter.rs` 覆盖完整 CSS 示例、词法映射、声明名到 key 的映射、语法错误位置、类型错误位置、未知类型函数、空 `:root`、三适配器标量等价、`var()` 内注释与 BOM；
- `composites.rs` 覆盖三种格式的复合值等价、跨源字段/列表引用、字体链与阴影层、flat elevation、字段缺失/未知/类型不符、语义角色字段、嵌套引用环、`FontStack` 路径、漏写 `$type` 的展平边界与顶层别名到复合值；
- `diagnostics.rs` 与 `tests/snapshots/*.snap` 用 insta 快照锁定阶段、key、字段路径、原始值摘要、源与位置的显示（覆盖缺失需求、非法颜色、类型错误、坏 key、JSON 重复键、缺失引用目标、引用环、`Use` 错误、复合字段缺失、嵌套类型不符、嵌套引用环、字段引用目标缺失、类型标签不符、字体栈重复、CSS 读取错误、CSS 重复 key、活动栈环、漏 `$type` 坏 key、TOML 非有限浮点）；
- `m15_acceptance*.rs` 覆盖 CSS 结构/声明名/值的读取错误与精确行列、全部 24 个禁用 CSS 函数、转义/CRLF/制表符/中文字符列号、词法归一化与 origin、JSON/TOML 形状与格式等价、字段与列表引用及各类环、语义角色字段、`TextStyle`/`Elevation`/`ShadowLayer` 字段错误、`SignedLength` 与 `Length` 分离、`FontStack`、`RawValue` 摘要截断、`ParseContext` 公开契约、真实 `themes/base.css` 的词法与四个 profile 的复合角色、预热只读一次/每需求转换一次/`get` 不碰源、文件源删除后快照仍可读、整快照替换、`DemandSet` 与错误显示顺序；`m15_acceptance_docs.rs` 直接读取 `tokens.md` 的示例代码块与锚点，验证 CSS/JSON/TOML 示例互相一致并能 prepare；
- `properties.rs` 用属性测试生成合法/非法 key、多源覆盖、引用链、顶层与嵌套引用环、复合字段遗漏与类型错误；
- `value_types.rs` 覆盖每个标量与 `FontStack` 的接受与拒绝；`theme_files.rs` 覆盖真实主题文件的标量读取、四个 profile 与缺失文件的挂载错误；
- `compile_fail.rs` 与 `tests/ui/typed_get_mismatch.rs`（及 `.stderr`）用 trybuild 锁定 `ThemeSnapshot::get` 在句柄类型不匹配时编译失败。

跨 crate 的对应守卫包括 `gelv/ui/src/tokens.rs` 的单元测试（106 个句柄的 key 与 `RoleInventory::standard()` 一一对应、无重复）、`gelv/theme/tests/` 通过真实主题准备与对比度矩阵间接覆盖运行时行为，以及 `scripts/dev/check-docs.ps1` 对 106 个 token key、根导出名、内核组件标题，以及设计文档与入口、索引文档（根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录）中的相对链接、三个文档索引的覆盖与入口链接的核对。

## 10. 相关文档

- 主题轴、角色清单、主题准备、语义检查、对比度与度量 token：见 [theme-metrics.md](theme-metrics.md)。
- 颜色值语义：见 [color-surfaces.md](color-surfaces.md)。
- 阴影复合 token 与字段：见 [elevation.md](elevation.md) §3。
- 排版复合 token 与字段：见 [typography.md](typography.md) §3。
- 规范 CSS 写法、JSON/TOML 兼容写法、引用上下文与字段路径：见 §3.4–§3.7。
- 动效时长/曲线：见 [motion.md](motion.md)。
- 组件如何只用语义 token：见 [component-api.md](component-api.md)。
- 布局、命中与元素树：[box-model.md](box-model.md)、[layout-responsive.md](layout-responsive.md)、[ui-foundation.md](ui-foundation.md)。