# 2026-12-26 · M2 独立验收记录

对象：`main`（M1.5 验收合入后 `b45dc26`）上的 M2 主题数据与主题工具：`themes/`（`base.css` 64 条声明 + 四个配色 profile）、`gelv/theme/` 语义层、`assets/fonts/` 字体资产。
验收分支：`task/m2-accept`（自 `b45dc26` 切出）；工作目录 `D:/Project/Liyunian-worktrees/m2-accept`。verifier 只新增 `gelv/theme/tests/m2_acceptance*` 与本记录，不改生产实现、`themes/`、`assets/` 或共享文件（`Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`）。
依据：`docs/roadmap.md` M2 “做完的样子”、`tokens.md`、`theme-metrics.md`、`color-surfaces.md`（§2、§6、§10）、`typography.md`（§2、§3）、`elevation.md`、`motion.md`、`overlays.md` §3.1、`layout-responsive.md` §8.2、`docs/notes/2026-12-26/2026-12-26-font-selection.md` 与其 `assets/fonts/README.md`。

## 最终结论

**M2 验收通过：任务要求的 7 项必须验证全部成立，未发现实现缺陷或契约缺口。**

- 真实 `themes/base.css` + 四个 profile **不带任何夹具** 通过 `ThemeBundle::from_theme_dir(...).prepare_all()`：每个 profile 106 个必需角色、`pending` 空、`complete: true`、语义规则 24 条、引用残留 0、对比度 265 项检查 / 13 豁免 / 0 失败。
- 独立验收测试 19 条全过（见下）；`fmt`、`clippy`、`test --workspace --locked`、`deny` 与 `gelv-theme` 的 rustdoc `-D warnings` 全绿。
- 独立复核的数值：`base.css` 恰好 64 条声明（64 个共享角色）、四个 profile 各恰好 42 条配色声明且键集一一对应；独立抽取的 50 个标量、7 个排版角色、3 条字体回退链、四级 elevation 配方与真实 CSS、预热快照、导出清单四方一致；字体资产 13 个 TTF、7 个打包族、OFL 1.1 许可证与版权文件齐全。
- 范围外：`theme-metrics.md` §7.5 的截图验收与依赖渲染的缩放/组件条款按路线图留给 M4，本次未纳入，也未据此下结论。

## 新增文件（只写 gelv/theme/tests/ 与 docs/notes/）

| 文件 | 作用 |
| --- | --- |
| `gelv/theme/tests/m2_acceptance_support/mod.rs` | 独立工具：真实主题文本的内存改写、独立 CSS 声明解析（处理多行值/括号/方括号/引号/注释/CRLF）、独立 sRGB/WCAG/source-over 计算、设计文档与笔记的代码块/表格抽取 |
| `gelv/theme/tests/m2_acceptance_real.rs` | 无夹具真实主题 prepare、106 角色/12 族/42 色清单与计数、CSS 文件声明计数与键集一一对应、四 profile 颜色与快照/清单三方一致及别名关系、独立引用计数 24 |
| `gelv/theme/tests/m2_acceptance_values.rs` | 从 `theme-metrics/motion/overlays/layout-responsive` 抽取 50 个标量、从 `typography.md` 抽取 7 个排版角色、从字体选型记录抽取 3 条回退链，与 base.css/snapshot/manifest 四方核对；独立解析四级 elevation 配方并与四个 profile 的快照/清单核对；字体资产存在性、OFL 文本、TTF 魔数与权重文件 |
| `gelv/theme/tests/m2_acceptance_contrast.rs` | 独立列出 265 项矩阵并用自写 WCAG/source-over 逐条复算比值、呈现色、门槛、状态与豁免；逐类计数；README 最紧余量；高对比门槛双向策略覆盖；禁用态默认豁免与设阈值后的硬门槛；改真实颜色触发对比度失败并校验可读报告 |
| `gelv/theme/tests/m2_acceptance_manifest.rs` | 清单字段顺序、schema/版本/mode、106 token 按 key 严格排序与唯一、每 token 值由快照独立重算（九种形态）、font-stack/text-style/elevation 形态、catalog 顺序、JSON 文本可复现与单 profile/`prepare_all` 一致、调色板不外泄、扩展登记角色全流程 |
| `gelv/theme/tests/m2_acceptance_failures.rs` | 改写真实 CSS 文本的失败路径：Roles（缺配色、只在 base、改名、未登记、`border.hairline`、额外共享源）、References（别名/复合 surface/阴影颜色/font_family 的旧名残留）、Token（类型错、字段缺失/类型不符、嵌套负 blur、根标签不符、缺引用、字段自环、同源重复）、Semantics（六条规则逐条 + 别名跟随 + 允许的变体 + 多条排序与 Display）、Source/MissingProfile 与 `prepare_all` 不返回半套目录 |

## 检查命令与结果（worktree 根执行）

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过（exit 0） |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过（exit 0） |
| `cargo test --workspace --locked` | 通过（exit 0）；全部目标 0 failed |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok`（exit 0） |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p gelv-theme --no-deps --locked` | 通过（exit 0），无文档警告 |

`gelv-theme` 测试：既有 64 条（contrast 11、inventory 5、prepare 14、real_themes 2、references 14、roles 7、semantics 11）全部通过；新增独立验收 19 条（real 3、values 4、contrast 5、manifest 3、failures 4）全部通过，合计 83 条。`gelv-token` 与工作区其余目标（含 `gelv-token` 的 20+1+13+11+19+37+8+3+15 条与 doctests）同样 0 failed。

## 必须验证项逐条结论

### 1) 真实主题无夹具四 profile prepare、106 角色、42 色一一对应与失败用例

通过。

- `m2_acceptance_real::real_themes_prepare_without_fixture_and_inventory_is_complete`：`ThemeBundle::from_theme_dir` + `CssAdapter` 直接读取真实 `themes/`，无任何夹具；四 profile 全部成功，106 token、`pending` 空、`is_complete()` 为真；清单键集与 `RoleInventory::standard()` 键集相等；每 profile 42 个 Color 角色；`semantics_report().checked() == 24`、`reference_report().is_ok()`、对比度 265/13/0。清单族计数：Color 42、Space 11、Size 7、Radius 7、Border 3、Opacity 7、Motion 9、Layer 4、Layout 2、Font 3、Type 7、Elevation 4 = 106；42 个配色角色全部 `RoleScope::Profile`，其余 64 个 `Shared`；全部 `has_converter()` 为真、key 合法且首段等于族根、无重复；`border.hairline` 不在清单（禁止键）。
- `m2_acceptance_real::real_css_declaration_counts_and_key_sets_match_inventory`：用自写 CSS 解析器直接解析文本：`themes/base.css` 恰好 64 条声明，键集恰好等于 64 个共享角色且不含任何 `color.*`、不含 `border.hairline`，包含 `font.ui/mono/emoji`；四个 profile 各恰好 42 条声明、声明名只含小写 ASCII 字母数字与单个连字符、键集全部等于清单的 42 个颜色角色且四 profile 互相相等；base∪profile 的键集等于 106 个清单角色。
- 失败用例（`m2_acceptance_failures`，全部直接改写真实主题文本触发）：light 缺 `color.bg.canvas` → `Roles` 1 项 `Missing{Profile}`；只在 base 声明该角色 → `NotDeclaredInProfile`；light 角色改名 → `Missing` + `UnknownRole` 各 1 项按 key 排序；base 加 `space.11` → `UnknownRole{space}` 且来源显示 `shared:base`；base 加 `border.hairline` → `ForbiddenKey`（原因含“1 物理像素”）；额外共享源加 `font.extra` → `UnknownRole{font}` 且来源 `shared:extra`；base 覆盖一个 profile 也声明的配色角色仍允许。

### 2) 对比度矩阵独立核对

通过。

- 我在 `m2_acceptance_support` 中独立实现 sRGB 十六进制解析、`out = src*a + dst*(1-a)` source-over、WCAG 2.x 线性化（阈值 0.04045，权重 0.2126/0.7152/0.0722）与 `(L亮+0.05)/(L暗+0.05)`，不使用 `gelv_theme::Srgb`。
- `m2_acceptance_contrast::real_theme_contrast_matrix_matches_independent_wcag_and_source_over`：独立列出的 265 项矩阵（Text 24、Emphasis 30、Border 18、FocusRing 38、StateText 120、FilledText 10、SelectionText 6、SelectionHighlight 6、DisabledText 13）与四 profile 的 `ContrastReport` 集合双向相等（无缺项、无多余、无重复），每 profile 检查数 265、豁免 13、失败 0。每条检查：自算背景（Role 或按顺序把 layers source-over 叠在 surface 上）、前景按 alpha 叠在背景上后算比值；报告的 `ratio` 与自算值差 < 1e-9，`background_color`/`foreground_color` 的 hex 与分量（< 1e-9）一致；`required` 与分类/档位一致（文本类 4.5 或 7.0，Border/FocusRing/SelectionHighlight 3.0 或 4.5，DisabledText 默认 `None`）；状态按自算比值判定为 Pass/Exempt/Fail 一致；`is_failure()` 与状态一致。矩阵覆盖正文/次级/弱文本/危险文字、五种强调/语义前景、三种边框、焦点环（六表面 + 状态层 + ringoffset + bg.disabled）、选区文字与选区高亮、六种表面、hover/pressed/selected/两两组合状态层（selected→hover、selected→pressed 顺序按文档从下到上合成）与禁用表面/禁用状态层；并断言 light 上 selected→hover 与 hover→selected 合成结果不同且报告采用了正确顺序。
- 门槛与高对比生效：`default_thresholds_match_design_and_srgb_math_is_independent` 核对 `ContrastThresholds::wcag(Normal) = 4.5/3.0/None`、`wcag(High) = 7.0/4.5/None`、`ContrastPolicy::wcag()` 与其一致，以及黑白 21:1、纯红/绿/蓝亮度 0.2126/0.7152/0.0722、半透明黑叠白得到 `1-128/255` 等数值。`high_contrast_thresholds_are_applied_per_profile`：把高对比门槛套到常规档（`with_level(Normal, wcag(High))`）后 Light/Dark 均 `ThemeError::Contrast`，失败集合与独立按 7/4.5 重算的失败集合完全相等且全部非禁用项、required 为 7.0/4.5；把常规门槛套到高对比档（`with_level(High, wcag(Normal))`）后 LightHigh/DarkHigh 仍通过且 required 为 4.5/3.0，从而证明默认高对比 profile 确实按 7:1/4.5:1 判定。
- 禁用态口径：默认四 profile 的 13 条 DisabledText 检查 `required == None`、状态 `Exempt`、不计失败；`disabled_text = Some(21.0)` 时 Light 报 `ThemeError::Contrast`，恰好 13 条禁用检查 Fail、required 21.0、exempt 变 0，其余全 Pass；`Some(0.0)` 时禁用项全 Pass 且 exempt 0。
- README 声称的最紧文本余量独立复算吻合（两位小数）：light 4.62、dark 4.76、light-high 8.68、dark-high 7.15。把真实 light 的 `color.text.primary` 改成与 canvas 相同的 `#f2f0eb` 后 prepare 报 `Contrast`，失败项全部涉及 `color.text.primary`，canvas 失败项比值 1.00:1、required 4.5、Display 含 `[light/text] color.text.primary`、两色 hex、`1.00:1`、`4.50:1` 与 `fail`。

### 3) 语义校验（六条规则、key + 字段路径、失败确实发生）

通过。`m2_acceptance_failures::semantic_rules_on_edited_real_themes_and_allowed_variants` 在真实 base.css 文本上逐条制造违例，并经 `ThemeError::Semantics` 报告：

| 规则（`SemanticRule::name`） | 真实改写 | 报告的 key / path |
| --- | --- | --- |
| `elevation-surface-pairing` | raised.surface 改配 `color.bg.surface` | `elevation.raised` / `surface`（detail 含期望 `color.bg.raised` 与实际 `color.bg.surface`） |
| `elevation-border-role` | raised.border 改引 `color.accent.default` | `elevation.raised` / `border`（detail 含 `color.border.*` 与实际角色） |
| `shadow-color-role` | 加 `--palette-shadow: var(--color-shadow-contact)` 并把 raised 环境层颜色改引它（能转换为 Color、能过引用扫描，但不是登记颜色角色） | `elevation.raised` / `shadow[1].color` |
| `flat-shadow-layers` | flat 的 `shadow: []` 加一层合法 shadow-layer | `elevation.flat` / `shadow`（detail 含“实际有 1 层”） |
| `minimum-shadow-layers` | raised 删掉环境层只留一层 | `elevation.raised` / `shadow`（detail 含“至少需要 2 层”“实际有 1 层”） |
| `font-family-role` | 加 `--palette-stack: ["Inter", "sans-serif"]` 并把 type.heading 的 `font_family` 改引它（Token 层能过 FontStack，引用扫描放行非语义命名空间） | `type.heading` / `font_family`（detail 含 `font.*` 与实际角色） |

- 每 profile 正常真实主题语义规则通过且 `checked() == 24`（4 surface + 3 border + 6 阴影颜色 + 4 层数 + 7 font_family）。
- 顶层别名跟随：额外共享源写 `--elevation-raised: var(--elevation-overlay)` 后语义检查按被引用的 overlay 配方检查 raised，报 `elevation-surface-pairing`（`elevation.raised` / `surface`，detail 含实际 `color.bg.overlay`）。
- 允许的变体：raised 去掉可选 border 仍通过（`checked` 变 23）；flat 加 `border: var(--color-border-subtle)` 仍通过（`checked` 变 25）；阴影颜色改引已有语义颜色角色 `color.bg.canvas` 仍通过（`checked` 24），快照里该层颜色等于 profile 的 `color.bg.canvas`。
- 多条违例一次报出并按 `(key, path, rule)` 排序：`elevation.raised/border`、`elevation.raised/surface`、`type.caption/font_family`；`checked == 24`；`Display` 以“语义检查失败（评估 24 项规则，3 项问题）”开头并列出三条规则名、key 与路径。

### 4) 导出清单与 catalog

通过。`m2_acceptance_manifest`：

- `manifest_schema_order_roles_values_and_snapshot_agreement`：四 profile 的 `to_json()` 顶层字段顺序固定为 `schema, schema_version, profile, color_mode, contrast, complete, tokens, pending`；`schema = "gelv.theme.manifest"`、`schema_version = 1`、`profile/color_mode/contrast` 与 `ThemeProfile` 一致（light/light-normal、dark/dark-normal、light-high/light-high、dark-high/dark-high）、`complete = true`、`pending = []`；106 个 token 的 JSON 字段顺序为 `key, family, value`，key 严格升序且唯一，清单键集等于 106 个清单角色；按 `value.type` 计数为 color 42、length 30、number 11、duration 5、easing 4、font-stack 3、text-style 7、elevation 4（标准清单不使用 font-family 形态，共 8 种）。每个 token 的 `value` 均由 verifier 从 `ThemeSnapshot` 类型化句柄独立重算后逐项相等（颜色小写 `#rrggbbaa`、长度/数字/时长/缓动数组、字体族名、`font-stack.families` 顺序、`text-style` 的解析后字体族与字号/字重/行高/字距、`elevation` 的 `shadow/surface/border` 形状与 hex/null），并与 `TokenEntry::value()` API 的 JSON 一致。
- 三类复合值形态：`font.*` 的 `families` 与字体选型记录 §9 完全一致；七个 `type.*` 的 JSON 字段恰为 `type, font_family, font_size, font_weight, line_height, tracking`，字体族为解析后的 `font.ui`/`font.mono` 列表，字重为 1..=1000 整数，字号/行高为正数；`elevation.*` 字段恰为 `type, shadow, surface, border`，每层恰为 `offset_x, offset_y, blur, spread, color` 且颜色为 9 位小写 `#rrggbbaa`、`blur >= 0`、flat 的 `shadow` 为空数组且 `border` 为 `null`、其余两层且 `border` 为 9 位小写 hex。
- `manifest_and_catalog_json_are_reproducible_and_ordered`：`catalog.to_json()` 顶层字段顺序 `schema, schema_version, themes`、`schema = "gelv.theme.catalog"`、版本 1；`themes` 长度 4，顺序固定 light、dark、light-high、dark-high（与 `catalog.iter()` 一致），每项等于对应 profile 的 `manifest.to_json()`；`to_json_pretty` 连续两次相同且可解析回 `to_json()`；`to_json_compact` 等于 `to_json().to_string()`；全新 bundle 再次 `prepare_all` 的 pretty 文本逐字节相同；单 profile `prepare` 与 `prepare_all` 的清单 pretty 文本逐字节相同。
- `palette_tokens_stay_out_and_extra_registered_role_flows_through`：在 base 加 `--palette-m2-check` 与 `--palette-alias: var(--color-accent-default)` 后 Light 仍通过、清单仍 106 token、无 palette 键、引用扫描计数从 24 变 25（别名里的 var 计入）、语义仍 24、对比度仍 265；用 `try_with_extra` 追加 `space.11` 后未声明时报 `Roles::Missing{space,11}`，声明 `--space-11: 128dp` 后 107 token、`space.11` 导出为 length 128.0、key 仍严格排序、`complete` 为真；同份含 `space.11` 的 base 用标准清单则报 `UnknownRole{space.11, Space}`；`try_with_extra` 对坏 key、族不匹配、重复 key 分别返回 `InvalidKey`/`FamilyMismatch`/`DuplicateKey`。

### 5) 真实值与字体资产核对（独立抽取）

通过。`m2_acceptance_values`：

- 标量：从 `theme-metrics.md` §5.1–§5.5（35 项）、`motion.md` §2.1/§2.2（9 项）、`overlays.md` §3.1（4 项）、`layout-responsive.md` §8.2（2 项）共独立抽取 50 项 `key = value`；其 key 集恰好等于 `base.css` 除 `font.*/type.*/elevation.*` 外的 50 个标量键；对每一项，文档值、`base.css` 文本值、`ThemeSnapshot` 类型化值、`TokenManifest` 值四方一致（length dp、number、duration ms、easing 四元组）。
- 排版：从 `typography.md` §3 初版角色表抽取 7 个 `type.*` 的（字号、行高、字重、是否 Mono）；`base.css` 里 `type.*` 恰好这 7 个且每个 `text-style(...)` 恰有 5 个文档字段；每个字段值（`font_family` 引用 `font.ui`/`font.mono`、`font_size`、`line_height`、`font_weight`、`tracking=0dp`）与文档一致；四个 profile 的快照与清单中的 `TextStyle`（字号/行高/字重/字距/解析后的 `FontFamily` 列表）全部一致；抽查 heading 22/32/600、body 14/22/400、code 13/20/400 且 code 为 Mono。
- elevation：用独立解析器读取 `base.css` 的 `elevation(...)` 与 `shadow-layer(...)`：字段名集合、`surface`/`border` 的 `var()` 角色、阴影层数、每层五字段与 `blur >= 0`、接触层 `color.shadow.contact`/环境层 `color.shadow.ambient`；四个 profile 的快照 `Elevation`（SignedLength/Length/Color 分量 < 1e-12）与清单 `elevation`（数值与 `#rrggbbaa`）逐层一致；配对的 surface/border 颜色解析自各自 profile CSS；几何为 flat 0 层、raised `[(0,1,2,0),(0,4,12,-2)]`、overlay `[(0,2,4,0),(0,8,24,-4)]`、modal `[(0,4,8,0),(0,16,48,-8)]`，并验证 overlay 的 offset_y/blur/spread=2×raised、modal=4×raised、水平偏移全 0、blur 非负、环境层 spread 为负。
- 颜色：`m2_acceptance_real::profile_colors_match_snapshot_and_manifest_one_to_one` 对四 profile 的 42 个颜色全部用独立解析器（含同文件 `var()` 别名）解析成 RGBA，与快照 `Color` 分量（< 1e-12）和清单 `#rrggbbaa` 一致；四 profile 键集相同且值确有差异；`color.text.inverse`/`color.text.onaccent`/`color.text.danger`/`color.focus.ringoffset` 与各自目标角色逐 profile 相等；`light.color.bg.canvas` 独立值为 `#f2f0ebff`。
- 字体回退链：从 `docs/notes/2026-12-26/2026-12-26-font-selection.md` §9 的 CSS 块独立抽取三条 `font.*` 栈，与 `base.css`、三个 profile 的快照 `FontStack`、清单 `font-stack` 完全一致；长度 11/12/9，无重复、无空项、无路径/文件/字重后缀；`font.ui` 前 6 项为 Inter→Noto Sans SC→Noto Sans Math→Noto Sans Symbols 2→Noto Color Emoji→Noto Emoji，`font.mono` 以 JetBrains Mono 开头，`font.emoji` 以 Noto Color Emoji→Noto Emoji→Noto Sans Symbols 2→Noto Sans Math→Noto Sans SC 开头；通用族在末尾；`Segoe UI Symbol`/`Segoe UI Emoji`/`Microsoft YaHei UI`/`SimSun-ExtB`/`Consolas` 系统回退只出现在全部打包族之后。
- 资产：`assets/fonts/` 下恰有 7 个打包族目录与栈中的打包族一一对应；共 13 个 TTF（Inter/Noto Sans SC/JetBrains Mono 各 3 个字重，其余各 1 个），每个文件 >100KB 且以合法 sfnt 魔数开头（`00 01 00 00`/`OTTO`/`true`/`ttcf`）；每族带 `LICENSE.txt` 或 `OFL.txt` 且文本含 “Open Font License” 与 “1.1”；Noto Color Emoji 带非空 `AUTHORS`；UI/Mono 所需的 400/500/600 文件名（Regular/Medium/SemiBold）齐全；系统回退族没有被打包成资产目录。
- 外部哈希核对（PowerShell，独立于测试）：7 个字体族共 13 个 TTF 的字节数与 SHA-256 与字体选型记录 §8.1 / `assets/fonts/README.md` 表格完全一致；许可证/版权/构建脚本的 blob（`git show HEAD:...`）大小与 SHA-256 也与记录一致（例如 Inter LICENSE 4380 字节 `262481…`、JetBrains Mono OFL 4399 字节 `30f0c1…`、Noto Color Emoji AUTHORS 364 字节 `451de3…`）；工作区磁盘上的许可证文本比记录大 93 字节是 `core.autocrlf=true` 检出带来的 CRLF 转换，不是内容变化。字体 TTF 总计 47,499,844 字节，与记录中“字体 + 许可证 47,530,769 字节”一致（按 LF blob 计）。

### 6) 失败路径与报告可读性

通过。除语义与对比度用例（见 2、3 节）外，`m2_acceptance_failures` 还覆盖：

- 真实主题文本的标量类型错（`--space-0: 12`）→ `ThemeError::Token`，`Stage::Prepare`、key `space.0`、expected `Length`、raw `number 12`、source `base`，`to_string()` 以 `[prepare] expected a string value` 开头。
- 复合字段缺失（type.heading 删 `tracking`）→ Token/Prepare、key `type.heading`、field `tracking`、expected `TextStyle`、raw `text-style with 4 field(s)`；字段类型不符（type.body `font_size: 14px`）→ 路径 `font_size`、raw 5 fields；嵌套负 blur → key `elevation.raised`、field `shadow[1].blur`、raw `elevation with 3 field(s)`；根标签不符（type.caption 改成合法 `elevation(...)`）→ path None、raw `elevation with 2 field(s)`、消息含 `expected a `text-style` value, got typed value `elevation``。
- 非语义命名空间引用缺失（elevation.flat.surface → `--palette-missing-surface`）绕过引用残留扫描，由 Token 层报 `Stage::Merge`、key `elevation.flat`、field `surface`、raw 2 fields、missing 目标写在消息里；elevation.raised.surface 引用回自身 → `Stage::Merge`、key `elevation.raised`、field `surface`、消息 `reference cycle: elevation.raised -> elevation.raised`；顶层别名/复合字段/列表颜色/字体字段的旧角色名残留分别报 `References`，带 key、target、路径 `$`、`$.surface`、`$.shadow[1].color`、`$.font_family` 与源标识（`light`/`base`）。
- 源与 profile：不存在 themes 目录 → `Source{source: base, message: cannot read…, position: None}`；未配置 Dark → `MissingProfile(Dark)` 且显示 `theme profile \`dark\` has no configured source`；base CSS 缺值 → `Source{source: base, message: missing a value, position: line 1, column 20}`；一个 profile 缺角色时 `prepare_all()` 整体返回 `Roles`、不给半套目录；`ThemeError` 的 `Display` 与 `Error::source` 链可读。

### 7) 标准检查与全套测试

通过，结果见上表。

## 文档偏差与遗留观察

- 未发现实现与设计文档的冲突。以下为不阻塞验收的文档观察：
  1. `color-surfaces.md` §3.1/§3.2 以组通配描述颜色角色（如 `color.warning.*`/`color.selection.*`/`color.state.*`），42 个具体键名与 `color.bg.disabled`、`color.text.danger` 等展开由 `gelv/theme/README.md`、`lib.rs` 清单与 `themes/*.css` 固化；设计文档本身未逐键列全 42 个。建议后续在设计文档补全或以清单为单一来源，避免新增角色时两处对照。
  2. 验收期间 main 增加了 lead 的 `f8bf26e`（docs(plan): 关闭 M1.5 并更新当前状态）：`docs/todo.md` 的 M2 条目已勾选、`docs/roadmap.md` 与 `AGENTS.md` 的当前状态已写到“M2 数据与工具已齐备、独立验收进行中”。本分支已用 `git merge main` 合入该提交（merge `8dd9295`）；验收完成后由 lead 在关闭 M2 gate 时把“M2 独立验收进行中”改成已关闭即可。verifier 未修改这些共享文件。
  3. 字体许可证文件的磁盘字节数与 SHA-256 记录不同仅因 Windows 检出 CRLF（blob 内容哈希一致）；若以后用行尾敏感方式核对，需要在干净 LF 检出或用 git blob 哈希。
- 遗留风险：本 gate 未覆盖 `theme-metrics.md` §7.5 截图验收与依赖渲染的缩放/组件条款（路线图明确留给 M4）；`ContrastReport` 的填充色分支按“填充色不透明”走角色背景（真实四 profile 均验证为不透明），若未来主题引入半透明填充色，矩阵会把该填充叠到六个表面上分别检查（实现已有此分支，但本次真实主题未触发）；调色板中的引用只在被 demand 时由 TokenStore 校验（本次 palette 别名指向已登记角色且不计入清单），未被 demand 的 palette 内部断链不会让 prepare 失败——这是“引用合法性只由 TokenStore 按需求判定、调色板原料不外泄”的设计结果，记录供后续主题作者留意。

## 交付

- 分支 `task/m2-accept`（自 `b45dc26` 切出）：`6e2603f` 验收测试与记录 → `8dd9295` 将 main（含 lead 的 `f8bf26e` 计划更新）合入本分支（无冲突）→ 本记录更新提交。改动仅 `gelv/theme/tests/m2_acceptance*` 与 `docs/notes/2026-12-26/2026-12-26-m2-acceptance.md`。未 push、未自行合并 main，等 lead 审查与合并指示。
- 复跑命令：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`；独立验收定向：`cargo test -p gelv-theme --locked --test m2_acceptance_real --test m2_acceptance_values --test m2_acceptance_contrast --test m2_acceptance_manifest --test m2_acceptance_failures`。