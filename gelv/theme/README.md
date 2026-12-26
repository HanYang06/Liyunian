# gelv-theme · 格律主题语义层

`gelv-theme` 建在 `gelv-token` 之上，承担主题语义与验收：必需语义角色清单、base + 共享源 + 四个 profile 的
prepare 入口、角色一一对应与改名残留检查、语义规则检查、对比度自动检查，以及 token 值清单导出。token 运行时
保持通用；组件和页面只从已预热的 `ThemeSnapshot` 取值。规范主题格式是受限 CSS 自定义属性方言，`gelv-token`
的 `CssAdapter` 直接接入真实 `themes/*.css`。

## 公开 API

| 项 | 作用 |
| --- | --- |
| `ThemeSource` | 一份主题源：源标识 + `SourceLocation` + `Arc<dyn KvAdapter>`。`css_inline` / `css_file` / `css` 用内置 `CssAdapter`，另有 JSON/TOML 的内嵌与文件构造器；`source_token()` 产出挂进 `TokenStore` 的 `SourceToken`。 |
| `ThemeBundle` | base 源 + 额外共享源 + 四个 profile 源 + 角色清单 + 对比度策略。`prepare(profile)` 准备单个 profile；`prepare_all()` 返回 `ThemeCatalog`；`from_theme_dir(dir, &adapter)` 按 `themes/` 布局装配 `base.css` 与 `<profile>.css`；`with_shared_source(source)` 追加 base 之后、profile 之前的共享源（例如测试里的 inline 字体夹具，或拆分的共享主题文件）。 |
| `PreparedTheme` | 一个 profile 的 `ThemeSnapshot`、`TokenManifest`、通过的 `ReferenceReport`、`SemanticsReport` 与 `ContrastReport`。 |
| `ThemeCatalog` | 四个已准备主题；`to_json` / `to_json_pretty` / `to_json_compact` 导出四份清单。 |
| `RoleInventory` / `Role` | 必需语义角色清单与单项描述（key、族、值种类、声明作用域）；`try_with_extra` 可在文档登记后追加角色。 |
| `RoleReport` / `RoleIssue` | 角色清单的结构化问题：缺角色、profile 没有各自声明配色角色、未登记角色、禁止键。 |
| `ReferenceReport` / `ReferenceIssue` | 原始层引用残留：引用目标落在语义族命名空间里却不是登记角色（含 `RawValue::Typed` 复合字段、列表、映射里的嵌套引用）。 |
| `SemanticsReport` / `SemanticIssue` / `SemanticRule` | 语义规则的结构化报告：角色 key、字段路径、规则分类、说明；`SemanticRule` 有稳定小写名称（如 `elevation-surface-pairing`）。 |
| `ContrastPolicy` / `ContrastThresholds` / `ContrastReport` / `ContrastCheck` | 对比度门槛、完整矩阵报告与单条检查；`Srgb` 提供 WCAG 相对亮度、对比度与 source-over 合成。 |
| `TokenManifest` / `TokenEntry` / `ManifestValue` / `ManifestShadowLayer` / `PendingRole` | 稳定、机器可读的 token 值清单。 |
| `ThemeError` | 准备失败的分类错误：`MissingProfile` / `Source` / `Roles` / `References` / `Token` / `Semantics` / `Contrast`。 |

## 必需语义角色清单（106 个，全部类型化）

- `color`（42，每个 profile 源必须各自完整声明）：`bg` canvas / surface / subtle / raised / overlay / modal /
  scrim / disabled；`text` primary / secondary / muted / disabled / inverse / onaccent / danger；`border`
  subtle / default / strong；`focus` ring / ringoffset；`accent` default / hover / pressed / onaccent；`danger`
  default / hover / pressed / on；`warning` / `success` / `info` 各 default / on；`selection` background / text；
  `state` hover / pressed / selected / disabled；`shadow` contact / ambient。
- `space.0`–`space.10`（11）、`size.control.sm/md/lg`、`size.icon.sm/md/lg`、`size.hit.min`（7）、`radius.1`–`radius.6`、
  `radius.full`（7）、`border.1`–`border.3`（3）、`opacity.0`–`opacity.6`（7）、`layer.base/popover/modal/toast`（4）、
  `layout.breakpoint.compact/expanded`（2）、`motion.duration.instant/fast/normal/slow/deliberate`（5）、
  `motion.easing.standard/enter/exit/linear`（4）。
- 复合角色（M1.5 起都有转换器，登记为 `Token<FontStack>` / `Token<TextStyle>` / `Token<Elevation>` 的 demand）：
  `font.ui/mono/emoji`（`FontStack`，3）、`type.heading/title/body/bodystrong/label/caption/code`（`TextStyle`，7）、
  `elevation.flat/raised/overlay/modal`（`Elevation`，4）。

规则：

- 配色角色必须在每个 profile 源里各自声明，不允许从 base、共享源或别的 profile 回退；其余角色共享。
- 语义族命名空间（`color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、`layout`、`font`、
  `type`、`elevation`）里清单之外的 key 报未登记角色；调色板等原料放 `palette.*` 等非语义命名空间，不导出。
- `border.hairline` 是渲染适配层按 1 物理像素解释的保留语义，写进 KV 直接报 `ForbiddenKey`。
- key 只允许小写段：`color.text.onaccent`、`color.accent.onaccent`、`color.focus.ringoffset`、`type.bodystrong`。
- 原始层改名残留扫描覆盖 `$ref` / `var()` 目标，包括 `RawValue::Typed` 复合字段与列表/映射内部的嵌套引用
  （路径如 `$.surface`、`$.shadow[0].color`）；引用合法性、前向/后向解析、成环、类型与复合字段错误仍只由
  `TokenStore::prepare` 判定，本 crate 不实现第二套引用解析语义。

## 准备流程

`ThemeBundle::prepare(profile)` 固定按以下顺序执行，任一阶段失败都返回结构化错误，不返回半成品：

1. 按 base → 额外共享源（按添加顺序）→ profile 读取并合并源（后者覆盖前者）；读取失败 → `ThemeError::Source`。
2. 角色清单检查（存在性、profile 一一对应、未登记角色、禁止键）→ `ThemeError::Roles`。
3. 改名残留扫描 → `ThemeError::References`。
4. 把全部源的 `SourceToken` 挂进 `TokenStore`，对全部 106 个角色登记 demand 后 `prepare`；引用缺失/非法/成环、
   类型不符、复合字段缺失/非法/标签不符、同源重复等错误以 `TokenError`（含 key 与 `field_path()`）原样包在
   `ThemeError::Token` 里。
5. 语义规则检查 → `ThemeError::Semantics`（独立报告，不并入 `Roles`）。
6. 从已预热 `ThemeSnapshot` 构建 `TokenManifest`。
7. 按 profile 的对比度档位跑对比度矩阵 → 失败返回 `ThemeError::Contrast(ContrastReport)`。

通过时 `PreparedTheme` 保留 `reference_report()`、`semantics_report()`、`contrast_report()` 三份通过报告。

## 语义规则

语义检查在 `TokenStore` 预热成功后运行，只验收类型层无法表达的文档规则；每条 `SemanticIssue` 带 `key`、
`path`（`surface`、`border`、`shadow`、`shadow[i].color`、`font_family`）、`rule` 与 `detail`。

| 规则分类 (`SemanticRule::name`) | 要求 |
| --- | --- |
| `elevation-surface-pairing` | `elevation.flat/raised/overlay/modal` 的 `surface` 必须分别引用 `color.bg.canvas` / `color.bg.raised` / `color.bg.overlay` / `color.bg.modal`。 |
| `elevation-border-role` | `border` 若存在必须引用 `color.border.*` 角色；`border` 可选：允许 flat 带边框，也不强制 non-flat 必须带。 |
| `shadow-color-role` | `shadow[i].color` 必须是已登记的 `color.*` 角色引用（优先 `color.shadow.*`，允许现有颜色语义角色；调色板原料不行）。 |
| `flat-shadow-layers` | `elevation.flat` 的阴影层数必须为 0。 |
| `minimum-shadow-layers` | `elevation.raised` / `overlay` / `modal` 至少 2 层阴影（接触层 + 环境层）。 |
| `font-family-role` | 每个 `type.*` 的 `text-style.font_family` 必须引用 `font.*` 字体角色（运行时已保证解析为 `FontStack`）。 |

检查只读取合并后的原始条目与已预热的类型化值：层数用类型化后的 `Elevation.shadow.len()`；为查看字段引用的
角色 key，会沿顶层引用追到复合原始值（别名如 `elevation.modal: { $ref: elevation.raised }` 也会按被引用配方
检查），但不会重复判定缺失、环或类型。标准夹具每 profile 评估 24 条规则（4 surface + 3 border + 6 阴影颜色 +
4 层数 + 7 font_family）；自定义清单缺少相应角色时跳过对应规则。

## 对比度矩阵

门槛：常规档文本 4.5:1、图形 3:1；高对比档文本 7:1、图形 4.5:1（`ContrastThresholds::wcag`）。
`SURF` = `bg.canvas`、`surface`、`subtle`、`raised`、`overlay`、`modal`；`TEXT` = `text.primary`、`secondary`、
`muted`、`danger`；`STATE` = 对各表面依次叠 `state.hover`、`state.pressed`、`state.selected`、`selected` 再
`hover`、`selected` 再 `pressed`。每个 profile 共 265 项检查：

1. `TEXT` × `SURF`（文本门槛）；
2. `text.onaccent` × `accent.default/hover/pressed`、`danger.on` × `danger.default/hover/pressed`、`text.inverse` ×
   `accent.default`、`warning.on` / `success.on` / `info.on` × 各自 `default`（文本门槛）；
3. `accent.default`、`danger.default`、`warning.default`、`success.default`、`info.default` × `SURF`（文本门槛）；
4. `border.subtle/default/strong` × `SURF`（图形门槛）；
5. `focus.ring` × [`SURF`、`focus.ringoffset`、`bg.disabled`、全部 `STATE` 合成表面]（图形门槛）；
6. `TEXT` × `STATE` 合成表面（文本门槛）；
7. `selection.text` ×（`selection.background` 叠在 `SURF` 上的合成表面）（文本门槛）；
   `selection.background` 叠在 `SURF` 上相对该表面（图形门槛）；
8. `text.disabled` × [`bg.disabled`、`SURF`、`state.disabled` 叠在 `SURF` 上的合成表面]：默认只测量不判定
   （`Exempt`）；给 `ContrastThresholds::disabled_text` 设值后成为硬门槛。

带 alpha 的前景、状态层、选区背景按 sRGB 编码值上的 source-over（`out = src * a + dst * (1 - a)`）先合成；
带 alpha 的填充色先分别叠到六个表面上再检查。失败项通过 `ContrastReport::failures()` 取出，每条
`ContrastCheck` 带 profile、分类、前景角色、背景角色或层叠、呈现色十六进制、比值、门槛与状态。

## 导出清单

`schema_version` 保持 1：顶层字段（`schema`、`schema_version`、`profile`、`color_mode`、`contrast`、`complete`、
`tokens`、`pending`）、`tokens` 按 key 排序与 catalog 结构都不变，只新增 `value.type` 变体。完整形态见
`TokenManifest` 的文档与 `tests/snapshots/prepare__manifest_light.snap` 黄金快照（106 个 token、`pending: []`、
`complete: true`）。九种值：

- `color`：`{ "type": "color", "hex": "#rrggbbaa" }`；`length`：`{ "type": "length", "dp": 8.0 }`；
- `number`：`{ "type": "number", "value": 0.5 }`；`duration`：`{ "type": "duration", "ms": 90.0 }`；
- `easing`：`{ "type": "easing", "cubic_bezier": [x1, y1, x2, y2] }`；`font-family`：`{ "type": "font-family", "name": "..." }`；
- `font-stack`：`{ "type": "font-stack", "families": ["Inter", "sans-serif"] }`（有序回退链）；
- `text-style`：`{ "type": "text-style", "font_family": [族名...], "font_size": 14.0, "font_weight": 400, "line_height": 22.0, "tracking": 0.0 }`（`font_family` 为解析后的族名列表）；
- `elevation`：`{ "type": "elevation", "shadow": [{ "offset_x": 0.0, "offset_y": 1.0, "blur": 2.0, "spread": 0.0, "color": "#rrggbbaa" }], "surface": "#rrggbbaa", "border": "#rrggbbaa" | null }`（解析后的颜色，`border` 可为 `null`）。

`pending` 列出没有转换器的角色种类；M1.5 之后标准清单全部角色都有转换器，因此恒为空数组（字段保留以维持
格式稳定），`complete` 为 `true` 当且仅当 `pending` 为空。`ThemeCatalog::to_json` 为 `gelv.theme.catalog`，
`themes` 顺序固定为 light、dark、light-high、dark-high。

## 真实主题

- 仓库 `themes/` 是 `base.css` + `light/dark/light-high/dark-high.css`；`base.css` 已有 64 条声明（含 `font.ui` /
  `font.mono` / `font.emoji` 三个 `FontStack` 回退链）与 `type.*`、`elevation.*` 复合角色。
  `ThemeBundle::from_theme_dir("themes", &adapter)`（`adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter)`）直接读取，
  不需要任何夹具。
- 无夹具真实目录四 profile 全部通过：106 tokens、`pending` 空、`complete: true`、语义 24 条规则、对比度
  265 项 / 13 豁免 / 0 失败；最紧余量为 light 4.62/4.50、dark 4.76/4.50、light-high 8.68/7.00、dark-high 7.15/7.00。
- `tests/real_themes.rs` 有两个用例：`real_themes_prepare_with_inline_font_fixture` 用 `with_shared_source` 追加
  inline CSS 字体夹具，覆盖共享源与夹具覆盖路径（不改 `themes/`）；
  `real_themes_without_font_fixture_reflect_font_status` 读取真实目录：若 `base.css` 已声明 `--font-ui:` /
  `--font-mono:` / `--font-emoji:`（当前状态）就要求真实目录不带夹具直接 `prepare_all` 通过；某个检出若尚未落盘
  `font.*`，则断言唯一失败是三个共享字体角色缺失。

## 测试与复现命令

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
RUSTDOCFLAGS="-D warnings" cargo doc -p gelv-theme --no-deps --locked
```

失败样例与对应命令（`cargo test -p gelv-theme --test <文件> <测试名> -- --exact --nocapture`）：

| 场景 | 测试 |
| --- | --- |
| 四个 profile 各缺一个配色角色都失败 | `roles::each_profile_missing_one_color_role_fails_prepare` |
| 共享/复合角色缺失，问题按 key 排序 | `roles::missing_shared_and_composite_roles_are_reported_sorted_by_key` |
| 配色角色只在 base 里、profile 没声明 | `roles::color_role_declared_only_in_base_does_not_count_for_the_profile` |
| 角色改名残留：缺角色 + 未登记角色 | `roles::renamed_role_leaves_missing_and_unknown_residue` |
| base/profile 里的未登记角色 | `roles::unknown_role_in_base_and_in_profile_is_reported` |
| `border.hairline` 禁止写进 KV | `roles::border_hairline_is_forbidden_in_kv` |
| 未知角色引用（别名、Typed 复合字段、普通映射、旧 camelCase） | `references::unknown_role_reference_is_reported_even_for_non_demanded_alias`、`references::nested_references_inside_typed_composites_are_scanned`、`references::nested_references_inside_plain_maps_are_still_scanned`、`references::legacy_camelcase_target_is_caught_as_rename_residue` |
| 只改引用不改角色 / 引用旧角色名 | `references::missing_role_target_is_reported_as_role_failure_first` |
| 缺引用目标、引用成环（`TokenStore` 判定） | `references::missing_reference_target_is_a_token_error`、`references::reference_cycle_is_a_token_error` |
| 标量类型错误 | `references::wrong_type_is_a_token_error_with_key_and_expected_type` |
| 复合字段类型错误（字段路径 `font_size`）、缺字段（`shadow`）、标签不符、`FontStack` 裸字符串 | `references::composite_field_type_error_is_a_token_error_with_field_path`、`references::composite_missing_field_is_a_token_error_with_field_path`、`references::composite_tag_mismatch_is_a_token_error`、`references::font_stack_must_be_a_list_of_family_names` |
| 语义规则通过（每 profile 24 条） | `semantics::complete_fixture_passes_all_semantic_rules` |
| elevation surface 按等级配对 | `semantics::elevation_surface_must_pair_with_its_level` |
| elevation border 必须是 `color.border.*`（可选性另测） | `semantics::elevation_border_must_reference_a_border_role`、`semantics::border_stays_optional_for_flat_and_non_flat` |
| shadow 颜色必须是登记 `color.*` 角色（允许现有语义色） | `semantics::shadow_color_must_be_a_registered_color_role` |
| flat 0 层、non-flat ≥2 层阴影 | `semantics::flat_must_not_have_shadow_layers`、`semantics::non_flat_elevations_need_at_least_two_shadow_layers` |
| `font_family` 必须引用 `font.*` | `semantics::font_family_must_reference_a_font_role` |
| elevation 顶层别名追到被引用配方 | `semantics::elevation_alias_is_followed_when_checking_semantics` |
| 多条语义问题一次报出并排序、Display 与 Error 链 | `semantics::all_semantic_issues_are_reported_sorted_and_displayable` |
| 常规档通过、高对比档 7:1 不通过 | `contrast::ordinary_profile_passes_while_high_contrast_rejects_seven_to_one_shortfall` |
| 状态层 hover 合成后正文不通过（含 source-over 报告字段） | `contrast::state_layer_failure_reports_source_over_composited_background` |
| `selected` 再 `hover` / `pressed` 的合成顺序与失败 | `contrast::selected_then_hover_and_pressed_combinations_are_checked_in_order` |
| 边框、焦点环、ring offset 失败 | `contrast::border_and_focus_ring_failures_respect_their_thresholds` |
| 选区文字、选区高亮失败 | `contrast::selection_text_and_highlight_failures_are_reported` |
| 强调色前景、填充色上文字失败 | `contrast::emphasis_and_filled_text_failures_are_reported` |
| 半透明前景/填充先合成再检查 | `contrast::translucent_foreground_and_fill_are_composited_before_measuring` |
| 禁用文字默认豁免、设门槛后可失败 | `contrast::disabled_text_is_measured_but_exempt_by_default_and_can_be_strictened` |
| 清单、目录 JSON 稳定与 JSON/TOML 等价（Typed 夹具真实回读） | `prepare::manifest_json_is_stable_machine_readable_and_reproducible`、`prepare::catalog_exports_all_four_manifests_in_stable_order`、`prepare::json_and_toml_sources_produce_identical_results` |
| 导出格式黄金快照（106 tokens、复合值形态、pending 空） | `prepare::manifest_golden_snapshot_for_the_light_profile` |
| `themes/` 目录装配（JSON 适配器验证布局） | `prepare::theme_dir_loader_assembles_base_and_all_four_profiles` |
| 真实 `themes/*.css` + inline 字体夹具四 profile prepare/语义/对比度/导出 | `real_themes::real_themes_prepare_with_inline_font_fixture` |
| 真实 `themes/` 不带夹具时的字体落盘状态（自动切换） | `real_themes::real_themes_without_font_fixture_reflect_font_status` |

黄金快照位于 `tests/snapshots/prepare__manifest_light.snap`；格式有意变更时用
`INSTA_UPDATE=always cargo test -p gelv-theme --test prepare` 更新并审查差异。