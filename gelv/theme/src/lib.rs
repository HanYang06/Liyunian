//! 理与念格律 UI 基座的主题语义层（`gelv-theme`）。
//!
//! 本 crate 建立在 [`gelv_token`] 之上，提供主题验收与消费需要的五类能力；token 运行时保持通用，
//! 主题语义全部放在这里：
//!
//! 1. **必需语义角色清单**（[`RoleInventory`]）：设计文档要求的 106 个角色及其值种类、声明作用域，
//!    覆盖颜色、间距、尺寸、圆角、线宽、透明度、动效、层级、断点、字体、排版与抬升；
//! 2. **四个 profile 的 prepare 入口**（[`ThemeBundle::prepare`] / [`ThemeBundle::prepare_all`]，目录装配可用
//!    [`ThemeBundle::from_theme_dir`]）：挂载 base、额外共享源与 profile 源，检查角色一一对应、改名残留，
//!    交给 [`TokenStore::prepare`](gelv_token::TokenStore::prepare) 做类型化预热，再跑语义规则与对比度矩阵，
//!    最后导出清单；
//! 3. **语义规则检查**（[`SemanticsReport`]）：`elevation.*` 的 surface 按等级配对、`border` 角色归属、
//!    `shadow[].color` 必须是登记过的颜色角色、阴影层数、`type.*` 的 `font_family` 必须引用 `font.*` 角色；
//! 4. **对比度自动检查**（[`ContrastReport`]）：WCAG 2.x sRGB，覆盖正文、弱文本、强调/危险按钮、
//!    语义前景、边框、焦点环、选区与 hover / pressed / selected / disabled 状态层 source-over
//!    合成，高对比 profile 使用更高门槛；
//! 5. **token 值清单导出**（[`TokenManifest`]、[`ThemeCatalog`]）：稳定、机器可读的 JSON，供陈列室
//!    与底座擂台使用，值只来自已预热的 [`ThemeSnapshot`](gelv_token::ThemeSnapshot)。
//!
//! # 输入与当前接入状态
//!
//! 主题输入由 [`ThemeSource`] 描述：源标识 + [`SourceLocation`](gelv_token::SourceLocation) +
//! `Arc<dyn KvAdapter>`。规范主题格式是受限 CSS 自定义属性方言，`gelv-token` 的 [`CssAdapter`](gelv_token::CssAdapter)
//! 已可用：`ThemeSource::css_inline` / `css_file` / `css` 构造 CSS 源，[`ThemeBundle::from_theme_dir`] 按
//! `themes/base.css` + `themes/<profile>.css` 的约定装配真实主题目录。JSON/TOML 源构造器保留，用于内嵌源与
//! 测试夹具。
//!
//! M1.5 的 `FontStack`、`TextStyle`、`Elevation` 已经进入 `gelv-token`：`font.*`、`type.*`、`elevation.*`
//! 全部登记为类型化 demand 并导出，标准清单的 106 个角色都能预热；`pending` 恒为空、`complete` 为真。
//! `themes/base.css` 已包含 `font.*` 字体角色与 `type.*`、`elevation.*` 复合角色。若某个检出缺少共享角色，
//! 或要把共享主题拆成多份源，可用 [`ThemeBundle::with_shared_source`] 追加一个共享源（例如测试里的 inline CSS
//! 字体夹具）而不修改主题文件；共享源按 base 之后、profile 之前的顺序挂载。
//!
//! # 快速开始
//!
//! 用规范 CSS 主题目录装配并准备全部 profile，然后导出清单：
//!
//! ```no_run
//! use std::sync::Arc;
//!
//! use gelv_theme::{ThemeBundle, ThemeProfile};
//! use gelv_token::{CssAdapter, KvAdapter};
//!
//! # fn main() -> Result<(), gelv_theme::ThemeError> {
//! let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
//! let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
//! let catalog = bundle.prepare_all()?;
//! for theme in catalog.iter() {
//!     let manifest = theme.manifest();
//!     println!(
//!         "{}: {} tokens, complete = {}",
//!         theme.profile(),
//!         manifest.tokens().len(),
//!         manifest.is_complete()
//!     );
//! }
//! println!("{}", catalog.to_json_pretty());
//! # Ok(())
//! # }
//! ```
//!
//! 失败时错误带结构化报告；例如语义规则或对比度不通过时，报告逐项给出角色 key、字段路径或层叠合成、
//! 测得比值与门槛。颜色数学也可以直接用于展示与调试：
//!
//! ```rust
//! use gelv_theme::{Srgb, ThemeProfile};
//!
//! // WCAG 2.x 相对亮度与 contrast ratio。
//! let black = Srgb::from_hex("#000000").expect("valid hex");
//! let white = Srgb::from_hex("#ffffff").expect("valid hex");
//! assert!((black.contrast_ratio(white) - 21.0).abs() < 1e-9);
//!
//! // state layer 按 sRGB 编码值 source-over 叠在表面上：out = src * a + dst * (1 - a)。
//! let hover = Srgb::from_hex("#00000014").expect("valid hex");
//! let surface = Srgb::from_hex("#ffffff").expect("valid hex");
//! let composited = hover.composite_over(surface);
//! assert!((composited.r() - (1.0 - 0x14 as f64 / 255.0)).abs() < 1e-9);
//!
//! assert_eq!(ThemeProfile::LightHigh.contrast().name(), "high");
//! ```
//!
//! # 必需语义角色清单
//!
//! [`RoleInventory::standard`] 的角色按族列出（总数 106，全部有转换器）：
//!
//! | 族 | 数量 | 角色 |
//! | --- | --- | --- |
//! | `color` | 42 | bg（canvas / surface / subtle / raised / overlay / modal / scrim / disabled）、text（primary / secondary / muted / disabled / inverse / onaccent / danger）、border（subtle / default / strong）、focus（ring / ringoffset）、accent（default / hover / pressed / onaccent）、danger（default / hover / pressed / on）、warning / success / info（default / on）、selection（background / text）、state（hover / pressed / selected / disabled）、shadow（contact / ambient） |
//! | `space` | 11 | `space.0` .. `space.10` |
//! | `size` | 7 | `size.control.sm/md/lg`、`size.icon.sm/md/lg`、`size.hit.min` |
//! | `radius` | 7 | `radius.1` .. `radius.6`、`radius.full` |
//! | `border` | 3 | `border.1`、`border.2`、`border.3`（`border.hairline` 是禁止写入 KV 的保留语义） |
//! | `opacity` | 7 | `opacity.0` .. `opacity.6` |
//! | `motion` | 9 | `motion.duration.instant/fast/normal/slow/deliberate`、`motion.easing.standard/enter/exit/linear` |
//! | `layer` | 4 | `layer.base/popover/modal/toast` |
//! | `layout` | 2 | `layout.breakpoint.compact/expanded` |
//! | `font` | 3 | `font.ui`、`font.mono`、`font.emoji`（`FontStack` 有序回退链） |
//! | `type` | 7 | `type.heading/title/body/bodystrong/label/caption/code`（`TextStyle`） |
//! | `elevation` | 4 | `elevation.flat/raised/overlay/modal`（`Elevation`） |
//!
//! 规则：
//! - 配色角色（`RoleScope::Profile`）必须在**每个 profile 源里各自完整声明**，不允许从 base、共享源或别的
//!   profile 回退；其余角色为共享角色（`RoleScope::Shared`），base 或任一共享源/ profile 声明即可；
//! - 声明在语义族命名空间（`color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、
//!   `layout`、`font`、`type`、`elevation`）里却不在清单中的 key 报未登记角色——角色改名后的残留
//!   就是这么发现的；调色板等原料放 `palette.*` 等非语义命名空间，不导出；
//! - 原始值里的引用（`$ref` / `var()`，含列表、映射与 `RawValue::Typed` 复合字段内部的引用）只要目标落在
//!   语义族命名空间里，就必须指向清单登记过的角色，否则报改名残留；引用是否合法、前向/后向、成环、
//!   类型错误与复合字段错误一律交给 [`TokenStore::prepare`](gelv_token::TokenStore::prepare) 判定，
//!   本 crate 不重复实现引用解析语义。
//!
//! # 语义规则
//!
//! 语义检查在 `TokenStore` 预热成功后运行，只验收类型层无法表达的文档规则，失败返回
//! [`ThemeError::Semantics`]；每条 [`SemanticIssue`] 带角色 key、字段路径（如 `surface`、`shadow[0].color`、
//! `font_family`）、[`SemanticRule`] 分类与说明：
//!
//! - `elevation.flat / raised / overlay / modal` 的 `surface` 必须分别引用 `color.bg.canvas`、
//!   `color.bg.raised`、`color.bg.overlay`、`color.bg.modal`（`ElevationSurfacePairing`）；
//! - `border` 若存在必须引用 `color.border.*` 角色；`border` 保持可选，不禁止 flat 带边框，也不强制
//!   non-flat 必须带（`ElevationBorderRole`）；
//! - `shadow[].color` 必须是已登记的 `color.*` 角色引用，`color.shadow.*` 优先、允许现有颜色语义角色
//!   （`ShadowColorRole`）；
//! - `flat` 的阴影层数必须为 0（`FlatShadowLayers`），`raised / overlay / modal` 至少 2 层（`MinimumShadowLayers`）；
//! - `type.*` 的 `font_family` 必须引用 `font.*` 字体角色（`FontFamilyRole`），运行时已保证它解析为 `FontStack`。
//!
//! 语义检查只读取合并后的原始条目与已预热的类型化值；为查看字段里引用的角色 key，它会沿顶层引用追到复合
//! 原始值，但不重新判定缺失、环或类型。角色清单报告（[`ThemeError::Roles`]）只负责清单/未登记角色/禁止键，
//! 两者不混在一起。
//!
//! # prepare 的检查顺序与错误
//!
//! 1. 读取并合并 base、额外共享源与 profile 源（失败 → [`ThemeError::Source`]）；
//! 2. 角色清单检查（失败 → [`ThemeError::Roles`]，[`RoleReport`] 按 key 排序）；
//! 3. 改名残留检查（失败 → [`ThemeError::References`]）；
//! 4. 把全部源的 `SourceToken` 按挂载顺序交给 [`TokenStore`](gelv_token::TokenStore)，对全部 106 个角色登记
//!    类型化 demand 后 `prepare`（失败 → [`ThemeError::Token`]，原始 [`TokenError`](gelv_token::TokenError)
//!    不丢失，含 key 与字段路径）；
//! 5. 语义规则检查（失败 → [`ThemeError::Semantics`]，[`SemanticsReport`]）；
//! 6. 从快照导出清单（[`TokenManifest`]）；
//! 7. 对比度矩阵检查（失败 → [`ThemeError::Contrast`]，[`ContrastReport`] 含全部检查与失败项）。
//!
//! 任一阶段失败都不会返回半成品快照。通过时 [`PreparedTheme`] 保留通过的引用残留、语义规则与对比度报告。
//!
//! # 对比度矩阵
//!
//! 门槛（[`ContrastThresholds::wcag`]，可用 [`ContrastPolicy`] 覆盖）：常规档文本 4.5:1、必要图形
//! 3:1；高对比档文本 7:1、必要图形 4.5:1。对比度按 WCAG 2.x 相对亮度公式在 sRGB 编码值上计算
//! （[`Srgb`]）；带 alpha 的前景与状态层、选区背景按 sRGB 编码值上的 source-over 先合成。
//!
//! 表面 `SURF` = `color.bg.canvas`、`surface`、`subtle`、`raised`、`overlay`、`modal`；文本 `TEXT` =
//! `color.text.primary`、`secondary`、`muted`、`danger`；状态合成 `STATE` = 对每个表面依次叠
//! `state.hover`；`state.pressed`；`state.selected`；`state.selected` 再 `state.hover`；`state.selected` 再
//! `state.pressed`（层按列出顺序从下到上合成）。每个 profile 的完整矩阵共 265 项检查：
//!
//! 1. `TEXT` × `SURF`，文本门槛（[`ContrastCategory::Text`]）；
//! 2. `text.onaccent` × `accent.default/hover/pressed`、`danger.on` × `danger.default/hover/pressed`、
//!    `text.inverse` × `accent.default`、`warning.on` / `success.on` / `info.on` × 各自 `default`，文本门槛
//!    （[`ContrastCategory::FilledText`]）；
//! 3. `accent.default`、`danger.default`、`warning.default`、`success.default`、`info.default` 作为前景
//!    落在 `SURF` 上，文本门槛（[`ContrastCategory::Emphasis`]）；
//! 4. `border.subtle/default/strong` × `SURF`，图形门槛（[`ContrastCategory::Border`]）；
//! 5. `focus.ring` × [`SURF`、`focus.ringoffset`、`bg.disabled`、全部 `STATE` 合成表面]，图形门槛
//!    （[`ContrastCategory::FocusRing`]）；
//! 6. `TEXT` × `STATE` 合成表面，文本门槛（[`ContrastCategory::StateText`]）；
//! 7. `selection.text` ×（`selection.background` 分别叠在 `SURF` 上的合成表面），文本门槛
//!    （[`ContrastCategory::SelectionText`]）；`selection.background` 叠在 `SURF` 上后相对该表面，图形门槛
//!    （[`ContrastCategory::SelectionHighlight`]）；
//! 8. `text.disabled` × [`bg.disabled`、`SURF`、`state.disabled` 分别叠在 `SURF` 上的合成表面]，默认
//!    只测量不判定（`Exempt`，[`ContrastCategory::DisabledText`]）；给
//!    [`ContrastThresholds`] 的 `disabled_text` 设值即可把它变成硬门槛。
//!
//! 填充色带 alpha 时先分别叠到六个 `SURF` 上再检查其上的文字。自定义清单缺少矩阵角色时对应检查
//! 被跳过（标准清单不会）。通过时 [`PreparedTheme::contrast_report`] 保留全部测量结果；失败时
//! `prepare` 返回 [`ThemeError::Contrast`]，[`ContrastReport::failures`] 给出失败项，每项
//! [`ContrastCheck`] 带 profile、分类、前景角色、背景（角色或 [`ContrastBackground::Layered`] 层叠）、
//! 实际呈现的十六进制颜色、测得比值、门槛与状态，`Display` 可读且不省略关键信息。
//!
//! # 导出格式
//!
//! [`TokenManifest::to_json`] 输出（`schema_version: 1`，字段顺序固定，`tokens` 按 key 字典序）：
//!
//! ```json
//! {
//!   "schema": "gelv.theme.manifest",
//!   "schema_version": 1,
//!   "profile": "light",
//!   "color_mode": "light",
//!   "contrast": "normal",
//!   "complete": true,
//!   "tokens": [
//!     { "key": "color.bg.canvas", "family": "color", "value": { "type": "color", "hex": "#f2f0ebff" } },
//!     { "key": "elevation.raised", "family": "elevation", "value": {
//!         "type": "elevation",
//!         "shadow": [{ "offset_x": 0.0, "offset_y": 1.0, "blur": 2.0, "spread": 0.0, "color": "#00000026" }],
//!         "surface": "#ffffffff", "border": "#6c6962ff" } },
//!     { "key": "font.ui", "family": "font", "value": { "type": "font-stack", "families": ["Inter", "sans-serif"] } },
//!     { "key": "motion.duration.fast", "family": "motion", "value": { "type": "duration", "ms": 90.0 } },
//!     { "key": "type.body", "family": "type", "value": {
//!         "type": "text-style",
//!         "font_family": ["Inter", "sans-serif"],
//!         "font_size": 14.0, "font_weight": 400, "line_height": 22.0, "tracking": 0.0 } }
//!   ],
//!   "pending": []
//! }
//! ```
//!
//! - `value.type` 共九种：`color`、`length`、`number`、`duration`、`easing`、`font-family`、`font-stack`、
//!   `text-style`、`elevation`。颜色统一为小写 `#rrggbbaa`；长度 `dp`、时长 `ms`、缓动
//!   `cubic_bezier: [x1, y1, x2, y2]`、数字 `value`、单个字体族 `name`；`font-stack` 的 `families` 是有序回退链；
//!   `text-style` 的 `font_family` 是解析后的族名列表；`elevation` 的 `surface`/`border` 是解析后的颜色
//!   （`border` 可为 `null`），`shadow[].color` 同样是颜色。
//! - `pending` 列出没有转换器的角色种类；M1.5 之后标准清单全部角色都有转换器，因此恒为空数组（字段保留
//!   以维持格式稳定）。`complete` 为 `true` 当且仅当 `pending` 为空。
//! - [`ThemeCatalog::to_json`] 输出 `{ "schema": "gelv.theme.catalog", "schema_version": 1, "themes": [四个清单] }`，
//!   顺序固定为 light、dark、light-high、dark-high；
//! - 新增的复合 `value.type` 是能力扩展，不改变顶层字段、`tokens` 排序与 catalog 结构，所以 `schema_version`
//!   保持 1；清单只含必需语义角色，调色板等原料不导出，值全部来自已预热的快照。
//!
//! # 真实主题与后续事项
//!
//! - 仓库 `themes/` 已是 `base.css` + 四份配色 CSS；`base.css` 含 `font.*` 字体角色（`font.ui` / `font.mono` /
//!   `font.emoji`）与 `type.*`、`elevation.*` 复合角色。[`ThemeBundle::from_theme_dir`] 配
//!   [`CssAdapter`](gelv_token::CssAdapter) 直接读取，无需任何夹具即可 `prepare_all` 通过（106 个角色、
//!   `pending` 空、`complete` 为真）。
//! - [`ThemeBundle::with_shared_source`] 与 inline CSS 字体夹具仍保留在测试里覆盖共享源链路；若某个检出缺少
//!   共享角色，可用它补位或覆盖，而不修改 `themes/`。

mod contrast;
mod error;
mod manifest;
mod prepare;
mod profile;
mod raw;
mod reference;
mod role;
mod semantics;
mod source;

pub use contrast::{
    ContrastBackground, ContrastCategory, ContrastCheck, ContrastPolicy, ContrastReport,
    ContrastStatus, ContrastThresholds, Srgb,
};
pub use error::ThemeError;
pub use manifest::{ManifestShadowLayer, ManifestValue, PendingRole, TokenEntry, TokenManifest};
pub use prepare::{PreparedTheme, ThemeBundle, ThemeCatalog};
pub use profile::{ColorMode, ContrastLevel, ThemeProfile};
pub use reference::{ReferenceIssue, ReferenceReport};
pub use role::{
    Role, RoleFamily, RoleInventory, RoleInventoryError, RoleIssue, RoleKind, RoleReport, RoleScope,
};
pub use semantics::{SemanticIssue, SemanticRule, SemanticsReport};
pub use source::ThemeSource;
