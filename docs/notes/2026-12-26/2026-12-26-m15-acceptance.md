# 2026-12-26 · M1.5 独立验收记录

对象：已合入 `main` 的 M1.5 复合值、解析上下文与 CSS 适配器。验收基线为 merge `7e96831`（task/m15-impl 合入 main：`c8745d4`、`00ef59c`）；验收发现的缺口由 task/m15-fix 修复并合入 main（merge `3da3051`，含 `0390fe1` 与 main 集成 `58f35fa`）。
验收分支：`task/m15-accept`；工作目录：`D:/Project/Liyunian-worktrees/m15-accept`。提交顺序：`5c992bf`（独立验收测试与初版记录，保留 5 条失败复现）→ `29c6cfb`（`git merge main`，无冲突）→ `ec3b57c`（修复合入后更新验收预期）→ 本记录更新提交。
依据：`docs/design/liyunian-gelv/tokens.md`（§3.4–§3.7、§7、§9）、`ui-foundation.md`、`elevation.md`、`typography.md`、`docs/roadmap.md` 的 M1.5 “做完的样子”与 `AGENTS.md`。
verifier 只新增验收测试与验收记录，不改生产实现（`gelv/token/src/` 未动）。verify 期间所有失败复现均保留到修复合入；修复合入后复跑转绿，未放宽断言（仅按新行为把 JSON 读取错误已带映射 key 的预期收紧，以及主题测试在字体角色已落盘时改用真实字体角色）。

## 最终结论

**M1.5 的 5 个打回缺口已全部修复并复验通过；M1.5 的“做完的样子”5 项全部成立；标准 Cargo 检查在合入 main 后的分支上全绿。**

独立验收测试共 37 条，修复前 32 过 5 失败；修复合入 main 后 37 条全部通过。验收覆盖的 §9 条款为第 1–7 条与第 9–16 条，共 15 条全部通过。**§9 第 8 条仍为“部分/未验证”**：`ThemeSnapshot::get` 的编译期类型检查有 trybuild compile-fail 覆盖；rust-analyzer 的补全、跳转、重命名在真实工程中的人工核对仍是 `docs/todo.md` “顺手先做的事”里的既有未完成项，本次未做人工 LSP 核对，因此不把第 8 条计为通过（见下）。

最终检查命令与结果（merge main 后，在 worktree 根执行）：

- `cargo fmt --all -- --check`：通过（exit 0）。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：通过（exit 0）。
- `cargo test --workspace --locked`：通过（exit 0），全部测试目标 0 failed。
- `cargo deny check`：`advisories ok, bans ok, licenses ok, sources ok`（exit 0）。

`cargo test --workspace --locked` 通过的测试目标与数量：根入口包 0；`gelv-theme` 单测 0、contrast 11、inventory 5、prepare 14、real_themes 2、references 14、roles 7、semantics 11；`gelv-token` 单测 0、acceptance 20、compile_fail 1、composites 13、css_adapter 11、diagnostics 19、m15_acceptance 5、m15_acceptance_docs 6、m15_acceptance_formats 7、m15_acceptance_scalars 4、m15_acceptance_themes 6、m15_acceptance_values 9、properties 8、theme_files 3、value_types 15；doctest 2 + 1。均 0 failed。

## 新增文件

| 文件 | 作用 |
| --- | --- |
| `gelv/token/tests/m15_acceptance.rs` | CSS 方言结构/声明名/值的读取错误与精确行列、全部 24 个禁用 CSS 原生函数、转义/CRLF/制表符/中文字符列号、适配器词法归一化与 origin、注释紧邻 `var()` 变量名（原缺口 1 复现，现通过） |
| `gelv/token/tests/m15_acceptance_formats.rs` | JSON/TOML 读取错误与 key、`$type`/`$ref` 形状、漏 `$type` 展平边界、TOML 内联表/表数组/点分 key 等价、三适配器完整主题等价（24 个 token）、跨格式多源覆盖、嵌套对象与点分 key 等价 |
| `gelv/token/tests/m15_acceptance_values.rs` | 字段/列表项引用前向与后向、各类引用环（顶层、字段、列表、活动栈）、引用目标缺失/非法、语义角色字段必须引用与类型不符、`TextStyle`/`Elevation`/`ShadowLayer` 字段错误、活动栈完整环链（原缺口 3 复现，现通过） |
| `gelv/token/tests/m15_acceptance_scalars.rs` | `SignedLength` 与 `Length` 分离、负值/`-0dp` 拒绝、字体栈顺序/通用族名/非法条目下标路径、`RawValue` 摘要与 160 字符截断、`ParseContext` 公开 API 与自定义 `TokenValue` 的列表项引用解析 |
| `gelv/token/tests/m15_acceptance_themes.rs` | 真实 `themes/base.css` 词法、四个 profile 的 7 个 `type.*` 与 4 个 `elevation.*` prepare（字体角色已落盘时用真实 `font.*`，未落盘时用 inline 夹具）、`elevation.*` 不依赖字体、预热只读一次源/每需求转换一次/`get` 不碰源、文件源删除后仍可读取与整快照替换、`DemandSet` 与 `Use` 错误、错误显示顺序 |
| `gelv/token/tests/m15_acceptance_docs.rs` | `tokens.md` / `elevation.md` / `typography.md` 示例代码块的 prepare 与一致性、CSS 映射读取错误的 key（原缺口 2 复现，现通过）、TOML `nan/inf` 读取阶段（原缺口 4 复现，现通过）、UTF-8 BOM（原缺口 5 复现，现通过）、`TextStyle` 漏 `$type` 的读取阶段行为、补充 insta 快照 |
| `gelv/token/tests/snapshots/m15_acceptance_docs__snapshot_acceptance_list_item_missing_reference_target.snap` | 列表项引用缺失目标的诊断快照（合并阶段、字段路径 `shadow[0]`、无位置） |
| `docs/notes/2026-12-26/2026-12-26-m15-acceptance.md` | 本验收记录 |

## 打回缺口的复核（全部已修复）

1. **`var()` 变量名后紧邻注释**（§3.4“注释可以出现在词法单元之间，等效于空白”）——已修复并复验通过。
   - 复现用例 `m15_acceptance::css_comment_adjacent_to_var_name_is_equivalent_to_whitespace`：`:root { --space-3: 8dp; --space-x: var(--space-3/*c*/); }` 在基线报 `[read] invalid variable name \`--space-3/*c*/\` inside \`var()\``（line 1, column 40）；修复后与 `var(--space-3 /*c*/)`、`var(/*c*/ --space-3)` 一样读出 `Ref("space.3")` 并通过 prepare。修复见 `0390fe1`（`css.rs` 变量名扫描在 `/` 处停止）。
2. **CSS 声明内可确定 key 的读取错误 `TokenError::key()`**（§7、§3.4）——已修复并复验通过。
   - 复现用例 `m15_acceptance_docs::css_read_errors_carry_the_mapped_declaration_key`：同源重复 `--space-3`（line 1, column 25）、`--space-3: calc(4dp + 4dp);`、`--space-3: ;`、`--space-3: 8dp }` 现在都返回 `key = Some("space.3")`，阶段仍为 Read，消息与位置保持；声明名不合法的 `--Space-3` 仍为 `key = None`。修复通过 `AdapterError::with_key` 携带读取 key 并写入 `TokenError::key()`；JSON 的 `$ref`/`$type` 形状错误、`null` 值等也同步带上展平路径 key（验收测试预期相应收紧）。
3. **活动解析栈上的嵌套环消息完整 key 链**（§3.6）——已修复并复验通过。
   - 复现用例 `m15_acceptance_values::cycle_messages_list_a_closed_key_chain`：列表 token 自环、列表项的 `color` 引用回列表、`shadow-layer` 的 `color` 引用回自己、列表项直接引用根 `elevation.raised` 四种活动栈环，现在消息都是闭合的完整链（实测为 `elevation.raised -> elevation.raised`、两种列表自环的 `shadows -> shadows`、`shadow-layer` 自环的 `sl -> sl`；测试断言链至少 2 个 key 且首尾为同一重复 key），字段路径仍为 `shadow[0]` / `shadow[0].color`，阶段为 Merge。`tokens.md` §3.6 已写清活动前缀规则。
4. **TOML `nan`/`inf` 在读取阶段拒绝**（§3.3 有限 f64、§3.5、§7）——已修复并复验通过。
   - 复现用例 `m15_acceptance_docs::toml_non_finite_floats_are_read_errors`：`num.x = nan`、`inf`、`-inf`、`+inf`、`-nan` 现在都是 stage Read（source `toml`），不再进入 prepare；`tokens.md` §3.5/§7 已补充规则与 `bytes start..end` 位置说明。
5. **UTF-8 BOM 开头的 CSS**（lead 决定接受可选 BOM，至少 CSS，统一处理更好）——已修复并复验通过。
   - 复现用例 `m15_acceptance_docs::css_utf8_bom_is_accepted`：`\u{feff}:root { --space-3: 8dp; }` 在基线报 line 1, column 1 的只允许 `:root` 错误；修复后在 `SourceLocation::read_text` 统一剥除文件与内嵌源开头的一个 BOM，CSS 读出 `space.3 = "8dp"` 并通过 prepare。`tokens.md` §2.3 与 §3.4 已写明适配器入口统一剥除 BOM；JSON/TOML 走同一入口。

## 契约矛盾处置（已按裁决更新文档）

基线 `tokens.md` §3.5 正文与表格称复合 token 漏写 `$type` 后展平，需求的复合 key 缺失在预热报告，并以 TextStyle 的 `font_family` 等字段举例。按 §3.1 key 语法，TextStyle 字段名含下划线，展平成 `type.body.font_family` 即非法 key，读取阶段就报坏 key；只有字段名全部合法的 elevation 漏 `$type` 才落到 prepare。lead 裁决 key 语法优先、改文档不改实现；修复提交 `0390fe1` 已更新 `tokens.md` §3.5 正文与负例表（TextStyle 漏 `$type` 为读取阶段 `invalid token key`；elevation 漏 `$type` 为预热缺少需求 key）。验收用例 `m15_acceptance_docs::json_text_style_without_type_fails_reading_on_illegal_flattened_key` 与 `m15_acceptance_formats::typed_objects_unknown_tags_and_flatten_boundaries` 均按此断言并通过。

## §9 逐条结论（最终）

| # | 条款要点 | 结论 | 证据 |
| --- | --- | --- | --- |
| 1 | CSS、JSON 与 TOML 的同内容源产生相同结果；普通嵌套对象展平，带 `$type` 的复合值保持完整 | 通过 | `m15_acceptance_formats::rich_theme_is_equivalent_across_css_json_and_toml`（24 个 token 三适配器逐项相等并显式核对语义值）；`toml_inline_tables_table_arrays_and_dotted_keys_are_equivalent`；`m15_acceptance_docs::documentation_examples_prepare_and_agree`；TOML 非有限浮点现在读取阶段拒绝 |
| 2 | 嵌套对象展平；点分 key 与文件内 key 语法一致 | 通过 | `m15_acceptance_formats::nested_objects_and_dotted_keys_flatten_to_the_same_tokens`；`json_read_errors_cover_shape_syntax_and_keys`（大写、连字符、空段 key 读取阶段报坏 key 并带 key）；`toml_read_errors_cover_duplicates_datetimes_and_keys` |
| 3 | 多源覆盖顺序正确；同源重复报错 | 通过 | `m15_acceptance_formats::overrides_apply_last_wins_across_formats_before_resolution`（CSS+JSON+TOML 三层覆盖，别名与复合字段追到最终值）；同源重复见 `m15_acceptance::css_syntax_errors_are_read_errors_with_exact_positions`、`json_read_errors...`、`toml_read_errors...`，CSS 重复现已带 `key = Some("space.3")` |
| 4 | 引用前向/后向都能解析；成环报错；类型要一致 | 通过 | `m15_acceptance_values::field_and_list_references_resolve_in_both_declaration_orders`；`reference_cycles_are_merge_errors_with_key_and_field_path`（顶层、字段、列表、跨源环均 Merge）；`missing_or_invalid_reference_targets_are_merge_errors`；`semantic_role_fields_must_be_token_references`（目标错类型 Prepare 并注明最终 key）；三格式错误一致见 `three_adapters_agree_on_error_stage_key_path_expected_and_raw` |
| 5 | 声明了需求但缺 key、值类型不符、坏字面量，都让 prepare 失败 | 通过 | `m15_acceptance_themes::demand_set_and_use_errors`（任一需求坏即整体失败）；`text_style_field_errors_report_path_expected_raw_and_location`、`elevation_and_shadow_layer_field_errors_report_nested_paths`；`m15_acceptance_scalars::signed_length_and_length_are_separate_types`；`m15_acceptance::css_syntax_errors...`；非法颜色 `#fff` 等在现有 `diagnostics`/`value_types` 与 `css_adapter` 覆盖 |
| 6 | 预热后 get 取到正确类型值和缓存；原始源不再访问 | 通过 | `m15_acceptance_themes::prepare_reads_once_converts_each_demand_and_get_never_touches_sources`（自定义适配器读取 1 次、每需求转换 1 次、5 次 get + clone 后计数不变）；`snapshot_is_independent_of_sources_and_replacement_is_atomic`（文件源 prepare 后删除仍可 get，修改文件后新快照生效、旧快照不变） |
| 7 | 主题切换/热重载为整快照替换，不出现新旧混合 | 通过 | `m15_acceptance_themes::snapshot_is_independent_of_sources_and_replacement_is_atomic`（新旧快照与 clone 互不影响）；`demand_set_and_use_errors` |
| 8 | 代码句柄的 rust-analyzer 补全、跳转、重命名、类型检查在真实工程中可用 | 部分/未验证（既有遗留，不计为通过） | trybuild compile-fail `typed_get_mismatch` 通过，覆盖类型检查；rust-analyzer 补全/跳转/人工重命名核对仍是 `docs/todo.md` “顺手先做的事”未完成项，本次未做人工 LSP 验证 |
| 9 | 规范 CSS 方言按 §3.4 解析：…非 `:root` 选择器、多个规则、at-rule、`calc()` 与原生 CSS 函数、`var()` 回退、`!important`、坏声明名、缺分号、未闭合结构、同源重复都在读取阶段失败，并带源与行列位置 | 通过 | `m15_acceptance::css_syntax_errors_are_read_errors_with_exact_positions`（含精确行列、EOF、未闭合结构、同源重复）、`css_forbidden_functions_and_non_dialect_forms_are_rejected`（24 个原生函数 + 大写/转义/算术/`!important`/回退）、`css_adapter_normalizes_values_and_declaration_origins`、`css_positions_count_characters_tabs_and_crlf`、`css_comment_adjacent_to_var_name_is_equivalent_to_whitespace`（现通过）、`m15_acceptance_docs::css_read_errors_carry_the_mapped_declaration_key`（现通过）、`css_utf8_bom_is_accepted`（现通过） |
| 10 | `text-style`、`shadow-layer`、`elevation` 在 CSS 与 JSON/TOML 中可表达并转换成 `TextStyle`、`ShadowLayer`、`Elevation`；普通嵌套对象仍展平，复合对象不带 `$type` 时不成为复合值 | 通过 | `m15_acceptance_formats::rich_theme_is_equivalent_across_css_json_and_toml`；`typed_objects_unknown_tags_and_flatten_boundaries`；`m15_acceptance_themes::real_themes_prepare_all_type_roles_and_elevations_with_font_fixture`；`m15_acceptance_docs::json_text_style_without_type_fails_reading_on_illegal_flattened_key`（§3.5 更新后） |
| 11 | 复合值字段缺失、未知、类型不符、`$type` 不符都以预热错误报告，带需求 key、字段路径、期望类型与原始值摘要；引用目标缺失、目标 key 非法、引用环以合并阶段报告，同样带 key 与字段路径 | 通过 | `m15_acceptance_values::text_style_field_errors_report_path_expected_raw_and_location`、`elevation_and_shadow_layer_field_errors_report_nested_paths`、`three_adapters_agree_on_error_stage_key_path_expected_and_raw`；`missing_or_invalid_reference_targets_are_merge_errors`；`reference_cycles_are_merge_errors_with_key_and_field_path` |
| 12 | 复合值字段与列表项中的引用前向、后向都能解析，跨源追到覆盖后的值；字段与列表内的引用环被拒绝 | 通过 | `m15_acceptance_values::field_and_list_references_resolve_in_both_declaration_orders`；`m15_acceptance_formats::overrides_apply_last_wins_across_formats_before_resolution`；`reference_cycles_are_merge_errors_with_key_and_field_path`；`cycle_messages_list_a_closed_key_chain`（现输出完整闭合链） |
| 13 | `surface`、`border`、阴影 `color` 与 `font_family` 只接受 token 引用；内联字面量在字段路径失败；解析后的目标值必须能按字段类型转换（`Color` 或 `FontStack`），否则在字段路径失败 | 通过 | `m15_acceptance_values::semantic_role_fields_must_be_token_references`（内联字面量即使类型相符也被拒、目标错类型、指向复合值、别名链成功）；`runtime_does_not_enforce_semantic_role_name_groups`（语义分组留给主题检查）；`m15_acceptance_formats::rich_theme...` 中正常配对 |
| 14 | `SignedLength` 接受带负号的 dp 用于阴影偏移、`spread` 与字距；普通 `Length` 仍拒绝负值（含 `-0dp`）；有符号类型有自己的句柄类型 | 通过 | `m15_acceptance_scalars::signed_length_and_length_are_separate_types`（`-1.5dp`、`-0dp`、`-2dp`；Length 拒 `-2dp`/`-0dp`；同 key 双类型需求被拒；`try_get` 用错类型报 Use；`TYPE_NAME = SignedLength`；三适配器一致） |
| 15 | `FontStack` 保持条目顺序并接受通用族名；空列表、非字符串项、空或全空白项、重复项、裸字符串都被拒绝，错误指出键与条目下标或字段路径 | 通过 | `m15_acceptance_scalars::font_stack_preserves_order_and_reports_invalid_entries`（含 JSON Map 项、`var()` 项、真实制表符、`font_family[2]` 字段路径；`FontFamily` 单族名） |
| 16 | 诊断快照覆盖字段路径、key、阶段、原始值摘要与位置；错误显示顺序与 §7 一致 | 通过 | 既有 `diagnostics.rs` 19 个 insta 快照覆盖（含新增的漏 `$type` 坏 key、活动栈环、TOML 非有限数）；新增 `snapshot_acceptance_list_item_missing_reference_target`；`m15_acceptance_themes::error_display_order_matches_section_7`（prepare/merge 完整串精确相等，JSON 无位置、缺需求与 Use 字段跳过，read 错误顺序约束，且读取错误现在带 key） |

## M1.5 “做完的样子”（最终）

| 完成标准 | 结论 | 证据 |
| --- | --- | --- |
| `type.*` 和 `elevation.*` 能真实写进 CSS 主题文件并通过 prepare | 通过 | `themes/base.css` 经 `CssAdapter` 读出完整 `Typed` 值（`real_base_css_parses_type_and_elevation_as_typed_values`）；base + 四个 profile 下 7 个 `type.*` 与 4 个 `elevation.*` 全部 prepare，值符合 typography.md 初值与 elevation.md 配方（`real_themes_prepare_all_type_roles_and_elevations_with_font_fixture`）。当前 main 的 `themes/base.css` 已落盘真实 `font.ui` / `font.mono` / `font.emoji`（M2 字体任务先合入），测试在字体角色存在时直接用真实字体栈、不存在时回退到 inline 夹具；本次合入后为真实字体栈路径，四个 profile 全过 |
| 同一主题用 JSON/TOML 的等价写法得到相同结果 | 通过 | `m15_acceptance_formats::rich_theme_is_equivalent_across_css_json_and_toml`；`m15_acceptance_docs::documentation_examples_prepare_and_agree`（tokens/elevation/typography 文档示例三格式一致） |
| 复合值里的引用前向、后向都能解析，嵌套环被拒绝 | 通过 | `field_and_list_references_resolve_in_both_declaration_orders`；`reference_cycles_are_merge_errors_with_key_and_field_path`；`cycle_messages_list_a_closed_key_chain`（完整闭合链） |
| 字段缺失或类型不符时能报出 key 和字段路径 | 通过 | `text_style_field_errors_report_path_expected_raw_and_location`、`elevation_and_shadow_layer_field_errors_report_nested_paths`、`three_adapters_agree_on_error_stage_key_path_expected_and_raw` |
| 标准 Cargo 检查通过 | 通过 | 最终 `fmt` / `clippy` / `test` / `deny` 全绿（见上）；`cargo test --workspace --locked` exit 0 |

## 依赖与观察（最终）

- **真实 base.css 与字体角色**：验收开始时 `themes/*.css` 尚无 `font.*`（`base.css` 注释写明由后续字体任务补入），当时用内联 `--font-ui` / `--font-mono` 夹具验证并确认无夹具时 `type.body` 在合并阶段报 `reference target \`font.ui\` is missing`。修复合入 main 时，M2 字体任务（`8eda9dd` 等）已把真实 `font.ui` / `font.mono` / `font.emoji` 落盘到 `themes/base.css`，因此最终复跑走真实字体角色路径：`type.heading`/`title`/`body`/`bodystrong`/`label`/`caption` 引用 `font.ui`、`type.code` 引用 `font.mono`，四个 profile 全部 prepare；测试保留“字体未落盘时用夹具”的条件分支，字体落盘后该夹具不再使用，也不再约束缺字体状态。
- **§7 字段级引用链的 `raw_summary`/来源/位置**：顶层引用链断裂时“取链上最后一条存在条目”已验证（跨源 overlay 的 `--b` 进入 raw/source/at）。字段级引用链（如 `surface -> color.alias -> color.missing`）实现沿用根 token 的原始值摘要、源与声明位置；§7 “引用解析失败时来自链上最后一条存在的条目”对字段内链是否同样适用仍有措辞歧义，本次用例只断言 stage/key/字段路径/消息，未把它当作缺陷；建议后续文档修订一并说清。
- **lead 手改共享文件仍需同步**：截至最终复跑，`docs/roadmap.md` 的“现在在哪/还缺的”仍写“规范主题文件还读不了”“复合值还进不了主题文件”，`docs/todo.md` 的 M1.5 实现项仍未勾选，`AGENTS.md` 的 Current state 仍写复合值与 CSS 适配器未支持。这些是 lead 独占文件，verifier 未修改；关闭 M1.5 gate 时需更新。
- **未覆盖/残余风险**：§9 第 8 条的 rust-analyzer 人工核对仍待做（既有 todo）；`SourceLocation::File` 读取非 UTF-8 归为挂载错误未单独测；TOML 非有限数位置依赖附加文本扫描（`bytes start..end`），本次验收断言阶段与源，未逐个核对字节区间；BOM 现已统一在适配器入口剥除并写入 `tokens.md`，验收失败用例覆盖 CSS，JSON/TOML 未单列回归（实现为同一入口）。

## 复跑命令

- 完整标准检查：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`。
- 独立验收定向：`cargo test -p gelv-token --locked --test m15_acceptance --test m15_acceptance_formats --test m15_acceptance_values --test m15_acceptance_scalars --test m15_acceptance_themes --test m15_acceptance_docs`。
