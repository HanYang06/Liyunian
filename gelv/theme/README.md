# gelv-theme · 格律主题语义层

`gelv-theme` 建在 `gelv-token` 之上，承担主题语义与验收：必需语义角色清单、base + 四个 profile 的
prepare 入口、角色一一对应与改名残留检查、对比度自动检查，以及 token 值清单导出。token 运行时保持
通用；组件和页面只从已预热的 `ThemeSnapshot` 取值。

## 公开 API

| 项 | 作用 |
| --- | --- |
| `ThemeSource` | 一份主题源：源标识 + `SourceLocation` + `Arc<dyn KvAdapter>`。内置 JSON/TOML 的内嵌与文件构造器；`source_token()` 产出挂进 `TokenStore` 的 `SourceToken`。 |
| `ThemeBundle` | base 源 + 四个 profile 源 + 角色清单 + 对比度策略。`prepare(profile)` 准备单个 profile；`prepare_all()` 返回 `ThemeCatalog`；`from_theme_dir(dir, &adapter)` 按 `themes/` 布局装配 `base.css` 与 `<profile>.css`。 |
| `PreparedTheme` | 一个 profile 的 `ThemeSnapshot`、`TokenManifest`、通过的 `ReferenceReport` 与 `ContrastReport`。 |
| `ThemeCatalog` | 四个已准备主题；`to_json` / `to_json_pretty` / `to_json_compact` 导出四份清单。 |
| `RoleInventory` / `Role` | 必需语义角色清单与单项描述（key、族、值种类、声明作用域）；`try_with_extra` 可在文档登记后追加角色。 |
| `RoleReport` / `RoleIssue` | 角色检查的结构化问题：缺角色、profile 没有各自声明配色角色、未登记角色、禁止键。 |
| `ReferenceReport` / `ReferenceIssue` | 原始层引用残留：引用目标落在语义族命名空间里却不是登记角色。 |
| `ContrastPolicy` / `ContrastThresholds` / `ContrastReport` / `ContrastCheck` | 对比度门槛、完整矩阵报告与单条检查；`Srgb` 提供 WCAG 相对亮度、对比度与 source-over 合成。 |
| `TokenManifest` / `TokenEntry` / `ManifestValue` / `PendingRole` | 稳定、机器可读的 token 值清单。 |
| `ThemeError` | 准备失败的分类错误：`MissingProfile` / `Source` / `Roles` / `References` / `Token` / `Contrast`。 |

## 必需语义角色清单（106 个）

- `color`（42，每个 profile 源必须各自完整声明）：`bg` canvas / surface / subtle / raised / overlay / modal /
  scrim / disabled；`text` primary / secondary / muted / disabled / inverse / onaccent / danger；`border`
  subtle / default / strong；`focus` ring / ringoffset；`accent` default / hover / pressed / onaccent；`danger`
  default / hover / pressed / on；`warning` / `success` / `info` 各 default / on；`selection` background / text；
  `state` hover / pressed / selected / disabled；`shadow` contact / ambient。
- `space.0`–`space.10`（11）、`size.control.sm/md/lg`、`size.icon.sm/md/lg`、`size.hit.min`（7）、`radius.1`–`radius.6`、
  `radius.full`（7）、`border.1`–`border.3`（3）、`opacity.0`–`opacity.6`（7）、`layer.base/popover/modal/toast`（4）、
  `layout.breakpoint.compact/expanded`（2）、`motion.duration.instant/fast/normal/slow/deliberate`（5）、
  `motion.easing.standard/enter/exit/linear`（4）。
- 复合角色（`gelv-token` 尚无转换器，当前只做原始存在性 + 引用残留检查，导出列入 `pending`）：`font.ui/mono/emoji`
  （`FontStack`，3）、`type.heading/title/body/bodystrong/label/caption/code`（`TextStyle`，7）、
  `elevation.flat/raised/overlay/modal`（`Elevation`，4）。

规则：

- 配色角色必须在每个 profile 源里各自声明，不允许从 base 或别的 profile 回退；其余角色共享。
- 语义族命名空间（`color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、`layout`、`font`、
  `type`、`elevation`）里清单之外的 key 报未登记角色；调色板等原料放 `palette.*` 等非语义命名空间，不导出。
- `border.hairline` 是渲染适配层按 1 物理像素解释的保留语义，写进 KV 直接报 `ForbiddenKey`。
- key 只允许小写段：`color.text.onaccent`、`color.accent.onaccent`、`color.focus.ringoffset`、`type.bodystrong`。

## 准备流程

`ThemeBundle::prepare(profile)` 固定按以下顺序执行，任一阶段失败都返回结构化错误，不返回半成品：

1. 读取并合并 base 与 profile 源（后者覆盖前者）；读取失败 → `ThemeError::Source`。
2. 角色清单检查 → `ThemeError::Roles`。
3. 改名残留检查（只判断引用目标是否指向清单登记的角色）→ `ThemeError::References`。
4. 把 base 与 profile 的 `SourceToken` 列表挂进 `TokenStore`，对全部有转换器的角色登记需求后 `prepare`；
   引用缺失/非法/成环、类型不符、同源重复等错误以 `TokenError` 原样包在 `ThemeError::Token` 里。
   本 crate 不实现第二套引用解析、环检测或类型转换语义。
5. 从已预热 `ThemeSnapshot` 构建 `TokenManifest`。
6. 按 profile 的对比度档位跑对比度矩阵 → 失败返回 `ThemeError::Contrast(ContrastReport)`。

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

见 `TokenManifest::to_json` 的文档与 `tests/snapshots/prepare__manifest_light.snap` 黄金快照。要点：
`schema = "gelv.theme.manifest"`、`schema_version = 1`、`profile`、`color_mode`、`contrast`、`complete`、
`tokens`（按 key 排序）、`pending`；`ThemeCatalog::to_json` 为 `gelv.theme.catalog`，`themes` 顺序固定为
light、dark、light-high、dark-high。

## 当前接入状态与后续步骤

已经可以用 JSON/TOML 源（内嵌或文件）完整驱动全部检查与导出；真实 `themes/*.css` 需要 `gelv-token` 的受限 CSS
适配器（M1.5 实现），目前尚未合入。接入步骤：

1. CSS 适配器合入后，用 `ThemeBundle::from_theme_dir("themes", &adapter)` 或逐个 `ThemeSource::new(...,
   SourceLocation::file(...), Arc::new(CssAdapter))` 替换 JSON/TOML 源；公开 API 与检查逻辑不变。
2. `themes/base.css` 补齐 `font.*`、`type.*` 角色后，清单里这些角色才有原始值；目前它们会被角色检查报缺。
3. M1.5 的 `FontStack`、`TextStyle`、`Elevation` 类型合入 `gelv-token` 后：在 `src/prepare.rs` 的 `demand_role`
   为复合种类登记句柄，在 `src/manifest.rs` 的 `manifest_value` 增加导出分支；`pending` 随之清空、`complete`
   变为 `true`。对比度矩阵、角色检查、导出结构无需改动。

## 测试与复现命令

```text
cargo fmt -p gelv-theme -- --check
cargo clippy -p gelv-theme --all-targets --locked -- -D warnings
cargo test -p gelv-theme --locked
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
| 未知角色引用（含别名、嵌套列表/映射、旧 camelCase） | `references::unknown_role_reference_is_reported_even_for_non_demanded_alias`、`references::nested_references_inside_lists_and_maps_are_scanned`、`references::legacy_camelcase_target_is_caught_as_rename_residue` |
| 只改引用不改角色 / 引用旧角色名 | `references::missing_role_target_is_reported_as_role_failure_first` |
| 缺引用目标、引用成环、类型错误（`TokenStore` 判定） | `references::missing_reference_target_is_a_token_error`、`references::reference_cycle_is_a_token_error`、`references::wrong_type_is_a_token_error_with_key_and_expected_type` |
| 常规档通过、高对比档 7:1 不通过 | `contrast::ordinary_profile_passes_while_high_contrast_rejects_seven_to_one_shortfall` |
| 状态层 hover 合成后正文不通过（含 source-over 报告字段） | `contrast::state_layer_failure_reports_source_over_composited_background` |
| `selected` 再 `hover` / `pressed` 的合成顺序与失败 | `contrast::selected_then_hover_and_pressed_combinations_are_checked_in_order` |
| 边框、焦点环、ring offset 失败 | `contrast::border_and_focus_ring_failures_respect_their_thresholds` |
| 选区文字、选区高亮失败 | `contrast::selection_text_and_highlight_failures_are_reported` |
| 强调色前景、填充色上文字失败 | `contrast::emphasis_and_filled_text_failures_are_reported` |
| 半透明前景/填充先合成再检查 | `contrast::translucent_foreground_and_fill_are_composited_before_measuring` |
| 禁用文字默认豁免、设门槛后可失败 | `contrast::disabled_text_is_measured_but_exempt_by_default_and_can_be_strictened` |
| 清单、目录 JSON 稳定与 JSON/TOML 等价 | `prepare::manifest_json_is_stable_machine_readable_and_reproducible`、`prepare::catalog_exports_all_four_manifests_in_stable_order`、`prepare::json_and_toml_sources_produce_identical_results` |
| 导出格式黄金快照 | `prepare::manifest_golden_snapshot_for_the_light_profile` |
| `themes/` 目录装配（`base.css` + `<profile>.css`） | `prepare::theme_dir_loader_assembles_base_and_all_four_profiles` |

黄金快照位于 `tests/snapshots/prepare__manifest_light.snap`；格式有意变更时用
`INSTA_UPDATE=always cargo test -p gelv-theme --test prepare` 更新并审查差异。
