//! 理与念格律 UI 基座的主题语义层（`gelv-theme`）。
//!
//! 本 crate 建立在 [`gelv_token`] 之上，提供主题验收与消费需要的四类能力；token 运行时保持通用，
//! 主题语义全部放在这里：
//!
//! 1. **必需语义角色清单**（[`RoleInventory`]）：设计文档要求的 106 个角色及其值种类、声明作用域，
//!    覆盖颜色、间距、尺寸、圆角、线宽、透明度、动效、层级、断点、字体、排版与抬升；
//! 2. **四个 profile 的 prepare 入口**（[`ThemeBundle::prepare`] / [`ThemeBundle::prepare_all`]，目录装配可用
//!    [`ThemeBundle::from_theme_dir`]）：
//!    挂载 base 与 profile 源，检查角色一一对应、改名残留，再交给 [`TokenStore::prepare`](gelv_token::TokenStore::prepare) 做类型化预热，
//!    最后跑对比度矩阵并导出清单；
//! 3. **对比度自动检查**（[`ContrastReport`]）：WCAG 2.x sRGB，覆盖正文、弱文本、强调/危险按钮、
//!    语义前景、边框、焦点环、选区与 hover / pressed / selected / disabled 状态层 source-over
//!    合成，高对比 profile 使用更高门槛；
//! 4. **token 值清单导出**（[`TokenManifest`]、[`ThemeCatalog`]）：稳定、机器可读的 JSON，供陈列室
//!    与底座擂台使用，值只来自已预热的 [`ThemeSnapshot`](gelv_token::ThemeSnapshot)。
//!
//! # 输入与当前接入状态
//!
//! 主题输入由 [`ThemeSource`] 描述：源标识 + [`SourceLocation`](gelv_token::SourceLocation) +
//! `Arc<dyn KvAdapter>`。本 crate 内置 JSON / TOML 的内嵌与文件源构造器；真实主题 `themes/*.css`
//! 需要 `gelv-token` 的受限 CSS 适配器，落地后直接以
//! `ThemeSource::new("light", SourceLocation::file(...), Arc::new(CssAdapter))` 传入，公开 API 不变。
//! 在那之前，测试与内嵌主题用 JSON/TOML 源即可完整驱动同一套检查。
//!
//! 角色清单里的 `font.*`、`type.*`、`elevation.*` 是复合角色（`FontStack`、`TextStyle`、
//! `Elevation`）。`gelv-token` 目前还没有这些类型：prepare 对它们做原始存在性与改名残留检查，
//! 类型化 demand 与导出列入清单的 `pending`。M1.5 复合类型合并后，在
//! `prepare::demand_role` 与 `manifest::manifest_value` 两处接入即可，其余流程与公开 API 不变。
//!
//! # 快速开始
//!
//! 用文件源加载 base 与四个 profile（对应 `themes/base.*` 与 `themes/<profile>.*`），准备全部主题并
//! 导出清单：
//!
//! ```no_run
//! use gelv_theme::{ThemeBundle, ThemeProfile, ThemeSource};
//!
//! # fn main() -> Result<(), gelv_theme::ThemeError> {
//! let base = ThemeSource::json_file("base", "themes/base.json");
//! let bundle = ThemeProfile::ALL
//!     .into_iter()
//!     .fold(ThemeBundle::new(base), |bundle, profile| {
//!         let path = format!("themes/{}.json", profile.name());
//!         bundle.with_profile(profile, ThemeSource::json_file(profile.name(), path))
//!     });
//! let catalog = bundle.prepare_all()?;
//! for theme in catalog.iter() {
//!     let manifest = theme.manifest();
//!     println!("{}: {} tokens, complete = {}", theme.profile(), manifest.tokens().len(), manifest.is_complete());
//! }
//! println!("{}", catalog.to_json_pretty());
//! # Ok(())
//! # }
//! ```
//!
//! 失败时错误带结构化报告；例如对比度不通过时，报告的每一项都包含 profile、矩阵分类、前景/背景
//! 角色或层叠合成、实际呈现的十六进制颜色、测得比值与门槛。颜色数学也可以直接用于展示与调试：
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
//! [`RoleInventory::standard`] 的角色按族列出（总数 106）：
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
//! | `font` | 3 | `font.ui`、`font.mono`、`font.emoji`（`FontStack`，待接入） |
//! | `type` | 7 | `type.heading/title/body/bodystrong/label/caption/code`（`TextStyle`，待接入） |
//! | `elevation` | 4 | `elevation.flat/raised/overlay/modal`（`Elevation`，待接入） |
//!
//! 规则：
//! - 配色角色（`RoleScope::Profile`）必须在**每个 profile 源里各自完整声明**，不允许从 base 或别的
//!   profile 回退；其余角色为共享角色（`RoleScope::Shared`），base 或任一 profile 声明即可；
//! - 声明在语义族命名空间（`color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、
//!   `layout`、`font`、`type`、`elevation`）里却不在清单中的 key 报未登记角色——角色改名后的残留
//!   就是这么发现的；调色板等原料放 `palette.*` 等非语义命名空间；
//! - 原始值里的引用（`$ref` / `var()`，含列表与映射内部的嵌套引用）只要目标落在语义族命名空间里，
//!   就必须指向清单登记过的角色，否则报改名残留；引用是否合法、前向/后向、成环与类型错误一律交给
//!   [`TokenStore::prepare`](gelv_token::TokenStore::prepare) 判定，本 crate 不重复实现引用解析语义。
//!
//! # prepare 的检查顺序与错误
//!
//! 1. 读取 base 与 profile 源（失败 → [`ThemeError::Source`]）；
//! 2. 角色清单检查（失败 → [`ThemeError::Roles`]，[`RoleReport`] 按 key 排序）；
//! 3. 改名残留检查（失败 → [`ThemeError::References`]）；
//! 4. 把 base、profile 的 `SourceToken` 挂进 [`TokenStore`](gelv_token::TokenStore)，对全部有转换器的角色登记需求后
//!    `prepare`（失败 → [`ThemeError::Token`]，原始 [`TokenError`](gelv_token::TokenError) 不丢失）；
//! 5. 从快照导出清单（[`TokenManifest`]）；
//! 6. 对比度矩阵检查（失败 → [`ThemeError::Contrast`]，[`ContrastReport`] 含全部检查与失败项）。
//!
//! 任一阶段失败都不会返回半成品快照。`TokenStore` 负责的引用缺失/非法/环、类型不符、同源重复 key
//! 等错误原样包装在 `ThemeError::Token` 里。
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
//!     { "key": "motion.duration.fast", "family": "motion", "value": { "type": "duration", "ms": 90.0 } },
//!     { "key": "space.3", "family": "space", "value": { "type": "length", "dp": 8.0 } }
//!   ],
//!   "pending": [
//!     { "key": "type.body", "kind": "TextStyle" }
//!   ]
//! }
//! ```
//!
//! - 颜色统一为小写 `#rrggbbaa`；长度 `dp`、时长 `ms`、缓动 `cubic_bezier: [x1, y1, x2, y2]`、数字 `value`、
//!   字体族 `name`，`value.type` 取 `color` / `length` / `number` / `duration` / `easing` / `font-family`；
//! - `pending` 列出尚无转换器、只通过原始层检查的复合角色，`complete` 为 `true` 当且仅当 `pending` 为空；
//! - [`ThemeCatalog::to_json`] 输出 `{ "schema": "gelv.theme.catalog", "schema_version": 1, "themes": [四个清单] }`，
//!   顺序固定为 light、dark、light-high、dark-high；
//! - 清单只含必需语义角色，调色板等原料不导出；值全部来自已预热的 [`ThemeSnapshot`](gelv_token::ThemeSnapshot)。
//!
//! # 后续接入步骤
//!
//! - CSS 适配器就绪后：把四个 profile 与 base 的 `themes/*.css` 包成 `ThemeSource::new`（传入
//!   CSS 适配器）即可跑同一套 `prepare_all`；不需要改本 crate 的公开 API。
//! - M1.5 复合类型合并后：在 `prepare::demand_role` 为 `FontStack` / `TextStyle` / `Elevation` 登记
//!   对应句柄，在 `manifest::manifest_value` 增加导出分支；`pending` 随之清空、清单变完整。

mod contrast;
mod error;
mod manifest;
mod prepare;
mod profile;
mod raw;
mod reference;
mod role;
mod source;

pub use contrast::{
    ContrastBackground, ContrastCategory, ContrastCheck, ContrastPolicy, ContrastReport,
    ContrastStatus, ContrastThresholds, Srgb,
};
pub use error::ThemeError;
pub use manifest::{ManifestValue, PendingRole, TokenEntry, TokenManifest};
pub use prepare::{PreparedTheme, ThemeBundle, ThemeCatalog};
pub use profile::{ColorMode, ContrastLevel, ThemeProfile};
pub use reference::{ReferenceIssue, ReferenceReport};
pub use role::{
    Role, RoleFamily, RoleInventory, RoleInventoryError, RoleIssue, RoleKind, RoleReport, RoleScope,
};
pub use source::ThemeSource;
