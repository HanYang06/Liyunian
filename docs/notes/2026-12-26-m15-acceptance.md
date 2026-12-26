# 2026-12-26 · M1.5 独立验收记录

对象：已合入 `main` 的 M1.5 复合值、解析上下文与 CSS 适配器（merge `7e96831`，即 task/m15-impl 合入 main：`c8745d4`、`00ef59c`）。
验收分支：`task/m15-accept`；工作目录：`D:/Project/Liyunian-worktrees/m15-accept`。
依据：`docs/design/liyunian-gelv/tokens.md`（§3.4–§3.7、§7、§9）、`ui-foundation.md`、`elevation.md`、`typography.md`、`docs/roadmap.md` 的 M1.5 “做完的样子”与 `AGENTS.md`。
verifier 只新增验收测试与验收记录，不改生产实现（`gelv/token/src/` 未动）。

## 结论

M1.5 暂不通过验收。独立验收测试共 37 条：32 条通过，5 条保留为失败复现，对应 5 个已由 lead 判定为打回缺口的问题（见下）。另有 1 处设计文档自相矛盾经 lead 裁决按 key 语法优先、改文档不改实现，等待 token-core 更新 `tokens.md` §3.5。

- 标准检查：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo deny check` 在加入验收测试前后都通过；`cargo test --workspace --locked` 在基线（`7e96831`、未加验收测试）全部通过，加入验收测试后因上述 5 条失败复现而失败（`--no-fail-fast` 汇总：3 个测试目标失败）。
- 真实主题：`themes/base.css` 的 `type.*`（7 个角色）与 `elevation.*`（4 个等级）在四个 profile 下用内联 `font.ui` / `font.mono` 夹具全部通过 prepare；值符合 `typography.md` §3 初值与 `elevation.md` §3 两层配方。`font.*` 尚未落盘，缺夹具时 `type.body` 在合并阶段报 `font.ui` 缺失；`elevation.*` 不依赖字体角色，单独可 prepare。

## 新增文件

| 文件 | 作用 |
| --- | --- |
| `gelv/token/tests/m15_acceptance.rs` | CSS 方言结构/声明名/值的读取错误与精确行列、全部禁用 CSS 原生函数、转义/CRLF/制表符/中文字符列号、适配器词法归一化与 origin、注释紧邻 `var()` 变量名的失败复现 |
| `gelv/token/tests/m15_acceptance_formats.rs` | JSON/TOML 读取错误与 key、`$type`/`$ref` 形状、漏 `$type` 展平边界、TOML 内联表/表数组/点分 key 等价、三适配器完整主题等价（24 个 token）、跨格式多源覆盖、嵌套对象与点分 key 等价 |
| `gelv/token/tests/m15_acceptance_values.rs` | 字段/列表项引用前向与后向、各类引用环（顶层、字段、列表、活动栈）、引用目标缺失/非法、语义角色字段必须引用与类型不符、`TextStyle`/`Elevation`/`ShadowLayer` 字段错误（路径、期望类型、原始值摘要、声明位置）、嵌套环完整链的失败复现 |
| `gelv/token/tests/m15_acceptance_scalars.rs` | `SignedLength` 与 `Length` 分离、负值/`-0dp` 拒绝、字体栈顺序/通用族名/非法条目下标路径、`RawValue` 摘要与 160 字符截断、`ParseContext` 公开 API（`detached`、`resolve`、`parse`、`parse_role`、`field`/`item`）与自定义 `TokenValue` 的列表项引用解析 |
| `gelv/token/tests/m15_acceptance_themes.rs` | 真实 `themes/base.css` 的词法与四个 profile + 字体夹具的 prepare、`elevation.*` 不依赖字体、预热只读一次源/每需求转换一次/`get` 不碰源、文件源删除后仍可读取与整快照替换、`DemandSet` 与 `Use` 错误、错误显示顺序 |
| `gelv/token/tests/m15_acceptance_docs.rs` | `tokens.md` / `elevation.md` / `typography.md` 示例代码块的 prepare 与一致性、CSS 映射读取错误的 key、`-0`/缺值/缺分号/`calc()` 读取错误的 key、TOML `nan/inf` 读取阶段、UTF-8 BOM、`TextStyle` 漏 `$type` 的读取阶段行为、补充 insta 快照 |
| `gelv/token/tests/snapshots/m15_acceptance_docs__snapshot_acceptance_list_item_missing_reference_target.snap` | 列表项引用缺失目标的诊断快照（合并阶段、字段路径 `shadow[0]`、无位置） |

## 检查命令与结果

都在 worktree 根执行。

| 时点 | 命令 | 结果 |
| --- | --- | --- |
| 基线（`7e96831`，无验收测试） | `cargo fmt --all -- --check` | 通过（exit 0） |
| 基线 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过（exit 0） |
| 基线 | `cargo test --workspace --locked` | 通过：acceptance 19、compile_fail 1、composites 13、css_adapter 9、diagnostics 16、properties 8、theme_files 3、value_types 15、doctest 1，均 0 failed |
| 基线 | `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok`（exit 0） |
| 加入验收测试后 | `cargo fmt --all -- --check` | 通过（exit 0） |
| 加入验收测试后 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过（exit 0） |
| 加入验收测试后 | `cargo test --workspace --locked` / `--no-fail-fast` | 失败（exit 101）：5 条验收测试失败（3 个测试目标），其余原有测试与 32 条验收测试全部通过；失败均为保留的缺口复现，见下 |
| 加入验收测试后 | `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok`（exit 0） |

新增测试数量：`m15_acceptance` 5（4 过 1 失败）、`m15_acceptance_formats` 7 全过、`m15_acceptance_values` 9（8 过 1 失败）、`m15_acceptance_scalars` 4 全过、`m15_acceptance_themes` 6 全过、`m15_acceptance_docs` 6（3 过 3 失败）。

## 打回缺口（保留失败复现，不改生产代码、不放宽断言）

1. **`var()` 变量名后紧邻注释被拒**（§3.4“注释可以出现在词法单元之间，等效于空白”）。
   - 测试：`m15_acceptance::css_comment_adjacent_to_var_name_is_equivalent_to_whitespace`。
   - 复现：`:root { --space-3: 8dp; --space-x: var(--space-3/*c*/); }`。`var(--space-3 /*c*/)` 与 `var(/*c*/ --space-3)` 都能读出 `Ref("space.3")` 并 prepare；把注释紧贴变量名后，实际在读取阶段报 `invalid variable name \`--space-3/*c*/\` inside \`var()\``（line 1, column 40）。预期：与有空格写法等价，读出 `Ref("space.3")`。
   - 原因定位：`css.rs` 的 `parse_var` 把变量名一直扫描到空白、`,`、`)`，没有在 `/*` 处结束。
2. **CSS 声明内可确定 key 的读取错误 `TokenError::key()` 为 `None`**（§7“读取错误的 key 是源里违规的 key 或映射后的声明 key”；§3.4“同源重复 key 是读取错误，带映射后的 key 与位置”）。
   - 测试：`m15_acceptance_docs::css_read_errors_carry_the_mapped_declaration_key`。
   - 复现：同源重复 `--space-3` 的实际显示为 `[read] duplicate token key \`space.3\` in the same source (source: css) (at: line 1, column 25)`，`error.key()` 为 `None`；同样，`--space-3: calc(4dp + 4dp);`、`--space-3: ;`、`--space-3: 8dp }` 在合法声明名内报错时 key 也都是 `None`。预期：映射后的声明 key 为 `Some("space.3")`。
   - 附带确认：声明名本身不合法（`--Space-3`）时 key 为 `None`，符合 §7；JSON/TOML 的坏 key、展平后重复 key 已带 `TokenError::key()`。
3. **活动解析栈上的嵌套环消息不列完整 key 链**（§3.6“错误消息按顺序列出 key 链，并带引用所在的字段路径”）。
   - 测试：`m15_acceptance_values::cycle_messages_list_a_closed_key_chain`。
   - 复现：列表 token 自环 `--shadows: [var(--shadows)]`（经 `elevation.raised.shadow` 引用进入）实际消息 `reference cycle: shadows`，只有一个 key；`shadow-layer` 的 `color` 引用回自己（`--sl ... color: var(--sl)`）、列表项直接引用根 `elevation.raised` 同样只有单个 key。预期：链不止一个 key 并闭合，例如 `shadows -> shadows`（测试断言链至少 2 个 key 且首尾为同一重复 key）。
   - 现状：顶层环、字段别名环（`font.ui -> font.alt -> font.ui`）、跨源顶层环已输出完整链；失败只在“引用立即命中活动解析栈”的情形。
4. **TOML `nan`/`inf` 被读成非有限 `RawValue::Number`，到 prepare 才报错**（§3.3“`Number`：有限的 f64”；lead 判定属读取阶段缺口）。
   - 测试：`m15_acceptance_docs::toml_non_finite_floats_are_read_errors`。
   - 复现：`num.x = nan`（以及 `inf`、`-inf`、`+inf`、`-nan`）实际为 `[prepare] number must be finite (key: num.x) (expected: Number) (raw: number NaN) (source: toml)`（stage Prepare）。预期：读取阶段（stage Read）拒绝，源标识保留，不把非有限值放进 `RawValue::Number`。没有静默接受。
5. **UTF-8 BOM 开头的 CSS 被拒**（lead 决定接受可选 UTF-8 BOM，读取源文本时统一剥掉，CSS 至少；并写进 `tokens.md` 适配器规则）。
   - 测试：`m15_acceptance_docs::css_utf8_bom_is_accepted`。
   - 复现：`\u{feff}:root { --space-3: 8dp; }` 实际在 line 1, column 1 报 `only a single \`:root\` rule is allowed; selectors and at-rules are not supported`。预期：`CssAdapter` 读出 `space.3 = "8dp"`，并可通过 prepare。
   - JSON/TOML 的 BOM 未在本次失败用例里覆盖（lead 只要求 CSS 至少）；建议统一在 `SourceLocation::read_text` 处理。

## 契约矛盾（已裁决：改文档，不改实现）

`tokens.md` §3.5 正文与表格称：复合 token 漏写 `$type` 时按普通对象展平，“需求的复合 key 因此缺失，预热报告缺少需求 key”，并以 TextStyle 字段（`font_family` 等）的 JSON 为例标“预热 / `type.body` 缺失”。实际按 §3.1 key 语法，TextStyle 字段名含下划线，展平成 `type.body.font_family` 等非法 key，读取阶段就报 `[read] invalid token key syntax (key: type.body.font_family)`；字段名全合法的 elevation 漏 `$type` 才会展平成合法 key 并在 prepare 报 `elevation.raised` 缺失。

lead 裁决：key 语法优先，实现行为正确，由 token-core 更新 `tokens.md` §3.5（漏 `$type` 仍展平并接受 key 语法校验；含非法字符的展平 key 读取阶段报坏 key，只有全部合法时才落到 prepare 缺需求 key）。对应验收用例 `m15_acceptance_docs::json_text_style_without_type_fails_reading_on_illegal_flattened_key` 已按读取阶段断言并通过。

## §9 逐条结论

| # | 条款要点 | 结论 | 证据 |
| --- | --- | --- | --- |
| 1 | CSS/JSON/TOML 同内容同结果；普通嵌套对象展平，`$type` 保持完整 | 通过（TOML 非有限浮点问题见缺口 4，属 §3.3/§3.5 边界） | `m15_acceptance_formats::rich_theme_is_equivalent_across_css_json_and_toml`（24 个 token 三适配器逐项相等并显式核对语义值）；`typed_objects_unknown_tags_and_flatten_boundaries`；`toml_inline_tables_table_arrays_and_dotted_keys_are_equivalent` |
| 2 | 嵌套对象展平；点分 key 与 key 语法一致 | 通过 | `m15_acceptance_formats::nested_objects_and_dotted_keys_flatten_to_the_same_tokens`；`json_read_errors_cover_shape_syntax_and_keys`（大写、连字符、空段 key 读取阶段报坏 key）；`toml_read_errors_cover_duplicates_datetimes_and_keys` |
| 3 | 多源覆盖顺序正确；同源重复报错 | 通过 | `m15_acceptance_formats::overrides_apply_last_wins_across_formats_before_resolution`（CSS+JSON+TOML 三层覆盖，引用与复合值追到最终值）；同源重复在 `m15_acceptance::css_syntax_errors_are_read_errors_with_exact_positions`、`json_read_errors_cover_shape_syntax_and_keys`、`toml_read_errors_cover_duplicates_datetimes_and_keys` |
| 4 | 引用前向/后向可解析；成环报错；类型一致 | 通过（环消息链问题记入第 12 条与缺口 3） | `m15_acceptance_values::field_and_list_references_resolve_in_both_declaration_orders`；`reference_cycles_are_merge_errors_with_key_and_field_path`；`missing_or_invalid_reference_targets_are_merge_errors`；`semantic_role_fields_must_be_token_references`（指向错误类型失败并注明最终 key）；三格式错误一致见 `three_adapters_agree_on_error_stage_key_path_expected_and_raw` |
| 5 | 缺需求 key、类型不符、坏字面量均使 prepare 失败 | 通过 | `m15_acceptance_themes::demand_set_and_use_errors`（任一需求坏即整体失败）；`m15_acceptance_values::text_style_field_errors_report_path_expected_raw_and_location`、`elevation_and_shadow_layer_field_errors_report_nested_paths`；`m15_acceptance_formats::rich_theme...` 之外的坏字面量用例（非法颜色 `#fff` 等由 `m15_acceptance::css_syntax_errors...`/现有 value_types 覆盖）；TOML `nan` 也是 prepare 失败（但应在读取阶段拒绝，缺口 4） |
| 6 | 预热后 get 取到正确值与缓存；原始源不再访问 | 通过 | `m15_acceptance_themes::prepare_reads_once_converts_each_demand_and_get_never_touches_sources`（自定义适配器读取 1 次、每需求转换 1 次、5 次 get + clone 后计数不变）；`snapshot_is_independent_of_sources_and_replacement_is_atomic`（文件源 prepare 后删除仍可 get，修改文件后新快照生效而旧快照不变） |
| 7 | 主题切换/热重载为整快照替换，无新旧混合 | 通过 | `m15_acceptance_themes::snapshot_is_independent_of_sources_and_replacement_is_atomic`（新旧快照与 clone 互不影响）；`demand_set_and_use_errors` |
| 8 | 代码句柄的 rust-analyzer 补全、跳转、重命名、类型检查在真实工程中可用 | 部分/未验证 | 已有 trybuild compile-fail 通过（`ThemeSnapshot::get` 类型不符编译失败）；rust-analyzer 补全/跳转/人工重命名核对仍是 `docs/todo.md` “顺手先做的事”未完成项，本次未做人工 LSP 验证 |
| 9 | 规范 CSS 方言按 §3.4 解析，违规在读取阶段失败并带源与行列位置 | 失败（局部缺口） | 正向：`css_adapter_normalizes_values_and_declaration_origins`、`css_positions_count_characters_tabs_and_crlf`、文档示例全过；读取错误：`css_syntax_errors_are_read_errors_with_exact_positions`（含精确行列）、`css_forbidden_functions_and_non_dialect_forms_are_rejected`（24 个原生函数 + 大写/转义/算术/`!important`/回退）。缺口：`var()` 注释紧邻（缺口 1）；声明内读取错误缺 key（缺口 2）；BOM（缺口 5，lead 决定接受并补文档） |
| 10 | `text-style`/`shadow-layer`/`elevation` 三格式可表达并转换；普通嵌套对象展平，缺 `$type` 不成复合值 | 通过（文档矛盾按 lead 裁决） | `m15_acceptance_formats::rich_theme...`；`typed_objects_unknown_tags_and_flatten_boundaries`；`m15_acceptance_themes::real_themes_prepare_all_type_roles_and_elevations_with_font_fixture`；`json_text_style_without_type_fails_reading_on_illegal_flattened_key` |
| 11 | 字段缺失/未知/类型不符/`$type` 不符为预热错误，带 key、字段路径、期望类型、原始值摘要；引用缺失/非法/环为合并错误，带 key 与字段路径 | 通过 | `m15_acceptance_values::text_style_field_errors_report_path_expected_raw_and_location`、`elevation_and_shadow_layer_field_errors_report_nested_paths`、`check` 三格式一致；`missing_or_invalid_reference_targets_are_merge_errors`；`reference_cycles_are_merge_errors_with_key_and_field_path` |
| 12 | 复合值字段/列表项引用前向、后向、跨源追到覆盖值；字段与列表内环被拒绝 | 部分（环被正确拒绝，消息链不完整） | `field_and_list_references_resolve_in_both_declaration_orders`、`overrides_apply_last_wins_across_formats_before_resolution`；环拒绝见 `reference_cycles...`（stage Merge、根 key、字段路径均正确）；失败复现 `cycle_messages_list_a_closed_key_chain`（缺口 3） |
| 13 | `surface`/`border`/阴影 `color`/`font_family` 只接受引用；内联字面量在字段路径失败；目标值须按字段类型转换 | 通过 | `m15_acceptance_values::semantic_role_fields_must_be_token_references`（含内联字面量即使类型相符也被拒、目标错类型、指向复合值、别名链成功）；`runtime_does_not_enforce_semantic_role_name_groups`（语义分组留给主题检查） |
| 14 | `SignedLength` 接受负 dp 用于偏移/`spread`/字距；`Length` 拒绝负值（含 `-0dp`）；有符号类型有自己句柄 | 通过 | `m15_acceptance_scalars::signed_length_and_length_are_separate_types`（`-1.5dp`、`-0dp`、`-2dp`；Length 拒 `-2dp`/`-0dp`；同 key 双类型需求被拒；`try_get` 用错类型报 Use；`TYPE_NAME = SignedLength`；三适配器一致） |
| 15 | `FontStack` 保序、接受通用族名；空/非字符串/空或全空白/重复/裸字符串被拒并指出 key 与下标或字段路径 | 通过 | `m15_acceptance_scalars::font_stack_preserves_order_and_reports_invalid_entries`（含 JSON Map 项、`var()` 项、真实制表符、`font_family[2]` 字段路径；`FontFamily` 单族名） |
| 16 | 诊断快照覆盖字段路径、key、阶段、原始值摘要与位置；错误显示顺序与 §7 一致 | 通过（读取错误缺 key 的内容偏差见缺口 2） | 既有 `diagnostics.rs` 16 个 insta 快照覆盖；新增 `snapshot_acceptance_list_item_missing_reference_target`；`m15_acceptance_themes::error_display_order_matches_section_7`（prepare/merge 完整串精确相等，JSON 无位置、缺需求与 Use 字段跳过，read 的顺序约束） |

## M1.5 “做完的样子”

| 完成标准 | 结论 | 证据 |
| --- | --- | --- |
| `type.*` 和 `elevation.*` 能真实写进 CSS 主题文件并通过 prepare | 通过（依赖字体夹具） | `themes/base.css` 经 `CssAdapter` 读出完整 `Typed` 值（`real_base_css_parses_type_and_elevation_as_typed_values`）；base + 四个 profile + 内联 `font.ui`/`font.mono` 夹具下 7 个 `type.*` 与 4 个 `elevation.*` 全部 prepare，值符合 typography.md 初值与 elevation.md 配方（`real_themes_prepare_all_type_roles_and_elevations_with_font_fixture`） |
| 同一主题用 JSON/TOML 的等价写法得到相同结果 | 通过 | `m15_acceptance_formats::rich_theme_is_equivalent_across_css_json_and_toml`；`m15_acceptance_docs::documentation_examples_prepare_and_agree`（文档示例三格式一致） |
| 复合值里的引用前向、后向都能解析，嵌套环被拒绝 | 通过（环消息链缺口另记） | `module` 内多条引用/环测试；`reference_cycles_are_merge_errors_with_key_and_field_path` |
| 字段缺失或类型不符时能报出 key 和字段路径 | 通过 | `text_style_field_errors...`、`elevation_and_shadow_layer_field_errors...`、三格式一致 |
| 标准 Cargo 检查通过 | 基线通过；加入失败复现后 `cargo test` 按预期失败 | 见“检查命令与结果”；待 5 个缺口修复后复跑应全绿 |

## 依赖与观察

- **真实 base.css 的字体夹具依赖**：`themes/base.css` 注释写明 `font.*` 由后续字体任务补入，当前 `themes/*.css` 没有 `--font-ui`/`--font-mono`。因此 `type.*` 的 `font_family` 在真实主题下需要 M2 的字体角色；本次按现状用内联 `:root { --font-ui: [...]; --font-mono: [...]; }` 夹具验证，并断言无夹具时 `type.body` 在合并阶段报 `reference target \`font.ui\` is missing`（字段路径 `font_family`）。`elevation.*` 只用 base.css + 配色 profile 即可 prepare。测试里的无夹具断言只在 `themes/` 尚未声明 `--font-ui:` 时执行，字体落盘后自动不再约束当前缺字体状态。
- **§7 字段级引用链的 `raw_summary`/来源/位置**：顶层引用链断裂时“取链上最后一条存在条目”已验证（跨源 overlay 的 `--b` 进入 raw/source/at）。字段级引用链（如 `surface -> color.alias -> color.missing`）实现沿用根 token 的原始值摘要、源与声明位置；§7 “引用解析失败时来自链上最后一条存在的条目”对字段内链是否同样适用存在措辞歧义，本次用例只断言 stage/key/字段路径/消息，未把它当作缺陷；建议在文档修订时一并说清。
- **契约与实现当前不一致但由 lead 决策的文档项**：`docs/roadmap.md` 的“现在在哪/还缺的”仍写“规范主题文件还读不了”“复合值还进不了主题文件”，`docs/todo.md` 的 M1.5 实现项仍未勾选，`AGENTS.md` 的 Current state 仍写复合值与 CSS 适配器未支持。这些是 lead 手改共享文件，verifier 未修改；合并 M1.5 时需同步更新。
- **建议一并做的文档补充**：§3.5 漏 `$type` 与 key 语法的关系（lead 已定）；§7 读取错误 `key()` 的映射范围（合法声明名内可确定的 key）；§3.6 活动栈环的链样式；适配器对 UTF-8 BOM 的统一处理（至少 CSS）。
- **未覆盖/残余风险**：UTF-8 BOM 对 JSON/TOML 未写失败用例；`SourceLocation::File` 读取非 UTF-8 归为挂载错误（未单独测）；`cargo test` 因保留失败复现当前不绿，需缺口修复后复跑；rust-analyzer 人工核对（§9 第 8 条）仍待做。

## 交付与复跑

- 验收分支 `task/m15-accept`，基线 `7e96831`；提交信息：`test(token): M1.5 独立验收测试与记录（5 项缺口复现）`。未 push、未合并 main。
- 修复后复跑：在整合后的 main（或本分支合入修复后）执行完整四条标准命令；另可定向跑 `cargo test -p gelv-token --locked --test m15_acceptance --test m15_acceptance_values --test m15_acceptance_docs` 看 5 条复现是否转绿，再跑全套 `cargo test --workspace --locked`。
