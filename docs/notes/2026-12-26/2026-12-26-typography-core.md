# 排版核心实现记录（2026-12-26）

任务：M4 排版核心「字体目录/覆盖、emoji 呈现路由与回退、断行/测量/省略算法、Text 构建器」（task-28，Timeline tree=tree-d6410adbbe657be9，tasks=m4-typography）。分支 `task/m4-typography`，工作树 `D:/Project/Liyunian-worktrees/m4-typography`，从 main `868556c` 切出。写作用域：`gelv/ui/src/typography.rs`（新）、`gelv/ui/src/lib.rs`、`gelv/ui/tests/typography*.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/tests/compile_fail.rs` 与 `gelv/ui/tests/ui/` 新样例、`gelv/ui/README.md`、`gelv/ui/Cargo.toml`、`Cargo.lock`、`docs/notes/`。没有改 `contract`、`paint`、`adapter`，也没有改根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md` 或设计文档。

## 1. 交付范围与边界

本任务是 typography.md §2–§6 的**平台无关**部分：字体目录与覆盖、字体选择与 emoji 呈现路由、断行/测量/省略算法、`Text` 语义构建器。它不接 GPUI 塑形/绘制，不改 `contract`/`paint`/`adapter`；gpui-scout 并行的适配层文本切片把 GPUI 接在下面的 `Shaper` 接口上，随后再做 `Node::Text`、绘制与截图/几何回归。

代码在 `gelv/ui/src/typography.rs`（约 1500 行，公开为 `pub mod typography`，根重导出 `Text`、`TextAlign`、`TextOverflow`、`TextRole`、`TextTone`、`WrapStrategy`）。API 守卫：新增 `PUBLIC_FILES` 条目 `typography.rs`，新增 `STYLE_SURFACE_FILES` 条目 `typography.rs`，并新增专门的 `text_builder_exposes_only_semantic_controls` 守卫，锁定 `impl Text` 的公开方法集合恰好是 7 个语义构造器 + 5 个可调项 + `content/role/request/plan/layout`，参数/返回类型只能出现闭集语义类型、几何与内容参数。

## 2. 关键决定

### 2.1 字体目录与覆盖

- `FontCatalog::from_bundled_dir(dir)` 递归扫描 `.ttf`（按相对路径排序），用 `ttf-parser 0.25.1` 解析：排版家族名（name ID 16 优先，回退 ID 1）、`OS/2.usWeightClass`、全部 Unicode cmap 子表合并为 `FontCoverage`（升序闭区间）、`COLR` 表存在性（彩色层）、汉字覆盖（cmap 含 U+4E2D）、keycap GSUB 能力。目录不硬编码任何系统字体；显式扫描 assets/fonts 时只有打包的 13 个 TTF / 7 族。
- `FontCatalogBuilder::{add_bundled, add_external, build}` 支持适配层/测试从字节构建目录；`Bundled` 来源带相对路径、`External` 只是可观察条目（不参与打包族优先的主字体选择）。重复 family+weight、非法 sfnt、空目录/不可读目录都返回 `TypographyError`（`InvalidFont` / `NoFonts` / `Io`）。
- 真实资产测试确认：13 个字体面、7 个家族、字重 [400,500,600]（Inter / Noto Sans SC / JetBrains Mono）与 [400]（Noto Emoji / Noto Sans Math / Noto Sans Symbols 2 / Twemoji Mozilla）；目录里没有 Segoe UI、Microsoft YaHei UI、Consolas 等系统族。

### 2.2 keycap 与 emoji 覆盖的实测规则

- 真实资产测试确认：Twemoji Mozilla 的 `cmap` 含数字与 U+20E3，但它的 GSUB keycap 连字是 `base + U+FE0F + U+20E3`（例如 `u31 + ufe0f + u20e3 -> u31_fe0f_20e3`）；GPUI 0.3.0 / DirectWrite 的应用路径会去掉 U+FE0F，导致 `1️⃣` 塑形成两个无彩色层字形、无墨迹（task-22 实测）。Noto Emoji 的连字是 `base + U+20E3`（`one + uni20E3 -> keycap1`），能合成。
- 因此 `FontFace::supports_keycap()` 定义为：GSUB 中存在一条 ligature，其首字形是某个 keycap 基字符（0–9、#、*）的字形，且其余 component 恰为 U+20E3 的字形（不含 VS16）。`covers_emoji_cluster` 除 VS15/VS16 外要求全部码点在 cmap 中，并在含 U+20E3 时额外要求该能力。于是 `1️⃣` 在 emoji 栈里跳过 Twemoji Mozilla、落到 Noto Emoji（单色）；其余 11 个 emoji 夹具由 Twemoji 覆盖。
- 较新 emoji 用 cmap 覆盖事实：`🩷`（U+1FA77）与 `🫨`（U+1FAE8）Twemoji 缺、Noto Emoji 有 → 回退 Noto Emoji；`🫩`（U+1FAE9）两者都缺 → 落到 emoji 栈里第一个非目录族 `Segoe UI Emoji`（系统缺字兜底，带 `MissingGlyph` 诊断）；`🫠`（U+1FAE0）Twemoji 有 → Twemoji。UI 栈里的 `U+10FFFD`（所有打包族都不覆盖）落到 `font.ui` 链里第一个非目录族 `Segoe UI Symbol`。测试断言兜底族等于主题栈里第一个非目录项，而不是硬编码。
- 变体选择符 U+FE0F 不要求字体 cmap 含它；`covers`（原始 cmap 检查）与 `covers_emoji_cluster`（呈现簇覆盖）分开暴露，测试证明 Twemoji 原始 cmap 覆盖 `1 + 20E3` 但不覆盖 keycap 呈现簇。

### 2.3 emoji 呈现判定

Emoji_Presentation 码位表由 Unicode 官方 `emoji-data.txt` 17.0（2025-07-25）生成（81 个合并区间，见 `EMOJI_PRESENTATION_RANGES` 的注释 URL）；其余规则在代码中：

1. keycap（基字符 + 可选 VS16 + U+20E3）→ emoji；
2. 带 VS15（U+FE0E）且无 VS16 → 文字；
3. 带 U+FE0F → emoji（❤️、⚠️、☀️）；
4. 含 ZWJ（U+200D）且至少一个基码点为 Emoji_Presentation 或肤色修饰符 → emoji；
5. 含肤色修饰符且基码点为 Emoji_Presentation → emoji；
6. 任一码点 Emoji_Presentation=Yes（含区域指示符、⭐、✅、❌、👍 等）→ emoji；
7. 其余文字（✓、不带 VS16 的 ❤、⚠、☀、字母数字与标点）。

切簇用 unicode-segmentation 的扩展 grapheme cluster：组合音标、ZWJ 序列、肤色、区域指示符对与 keycap 各成一个簇，不会被拆。

### 2.4 字体选择、脚本分段与字重回退

- 文本簇：按 `FontStack` 顺序在打包族中找第一个覆盖该簇的族。**中文簇**（汉字、假名、谚文、全角标点/字母、CJK 符号范围）额外要求字体面具备汉字覆盖（cmap 含“中”），因此永远不会把中文塞进 Inter/JetBrains Mono，即使某个拉丁字体碰巧含该标点；标准链里落到 Noto Sans SC。非中文簇（拉丁、数字、箭头、标点）按逐簇 cmap 覆盖取第一个打包族。emoji 簇：按 `font.emoji` 栈找第一个覆盖整个 emoji 簇的打包族。
- 系统字体只作最终缺字兜底：所有打包族都不覆盖时，取该 FontStack 里第一个不在字体目录中的族（Windows 系统族或末尾通用族），标记 `bundled=false, fallback=true` 并写 `MissingGlyph` 诊断；不硬编码系统族名。
- 字重：同族内取距离最小的可用字重；并列时请求 ≤500 取较轻、>500 取较重（例如 450 在 {400,500} 取 400，550 在 {500,600} 取 600）；替代写去重的 `WeightSubstituted { family, requested, used }` 诊断（每 (族, 请求, 实际) 一条，保持首次出现顺序）。不启用合成粗体：实际字重永远是目录里存在的字面。emoji 运行固定请求与实际 400 字重；在 Heading（600）里 emoji 运行仍是 400/400，而文字运行保持 600。诊断由适配层在 debug 构建输出（排版核心静默、可确定性测试）。
- `resolve_text_style(theme, role, tone)` 从真实 `type.*` 读 font_size/line_height/font_weight/tracking，并通过 `TextTone::color_token` 只映射到 `color.text.*`（primary/secondary/muted/disabled/inverse/onaccent/danger）。`TextRole` 七个构造器与 `type.*` 一一对应；test 核对真实 base.css 的值（22/32/600、16/24/600、14/22/400、14/22/600、13/18/500、12/18/400、13/20/400）。
- `plan_text_runs(catalog, theme, role, tone, text)` 输出 `TextRunPlan { style, runs, diagnostics }`；`PlannedRun` 带字节范围/文本/族名/实际与请求字重/字号/行高/字距/颜色 token/`RunKind`/打包与兜底标记。连续且字体属性相同（含 kind 与来源范围连续）的簇合并为一个运行。

### 2.5 断行、测量与省略语义

- **Shaper 接口**：`Shaper::shape(&mut self, &ShapeRequest) -> ShapeResult`，`ShapeRequest { text, family, weight, size_dp }`，`ShapeResult { width, height, baseline }`。布局核心按 grapheme cluster 调用；空串调用取 strut 度量（行盒与空行基线），省略号调用取 `…` 的宽度与度量。`width` 是推进宽度（不含字距）；`tracking`（可负）由排版核心按每个簇加一次。结果非有限或 width/height 为负 → `TypographyError::InvalidShape { family, reason }`。
- **换行**：`Word` 用 unicode-linebreak 的 UAX #14 断点（`linebreaks` 的字节位置映射到簇边界；落在簇内部的位置忽略），并显式把被丢弃的换行位置作为可选断点；贪心填行，溢出时回退到本行最后一个合法断点，若当前行内没有合法断点（长 URL/长数字）则继续吞入直到越过一个断点或行尾——不硬切不可断片段。`Anywhere` 在每个簇边界可断，仍不在簇内切；单簇比预算宽时独自成行不丢字。`NoWrap` 不自动断行，只按保留的换行符分行。
- **换行符**：`preserve_newlines=true` 时换行簇是硬换行并分隔段落，空段成空行（`a\n\nb` → 3 行，中间空行 0 宽、行高不变、基线取 strut）；`a\n` 产出尾随空行。`preserve_newlines=false` 时换行簇被丢弃、只在 Word 模式作为可选断点（不渲染空格，不修改语义文本）。`Text` 的 `request` 从 `wrap` 推导：NoWrap → false（单行标签），Word/Anywhere → true（段落）。`TextLayoutRequest` 允许显式覆盖。
- **省略**：`max_lines` 先截断多出的行（0 夹到 1）；`Overflow::Ellipsis` 下：任何超出 `max_width` 的行都会被截断并放省略号（不只末行），`max_lines` 丢行时末行也放省略号；从行尾按簇退让直到 `行宽 + 省略号宽 ≤ max_width`，然后追加真正的 U+2026；省略号是单独的 `LaidOutRun { ellipsis: true, kind: Text, family: 角色文字栈选中族 }`，计入行宽与 `content_width`，但不计入 `source_start..source_end`（语义来源范围保持保留的原文）。若预算连省略号都放不下，该行清空且不画省略号，仍标记 `truncated`。`Clip` 不修改显示文本，行可以超出预算（由调用方在绘制边界裁剪），只按 `max_lines` 截断行数。
- **对齐**：`offset_x` 相对排版参考宽度：`max_width` 为 Some 时参考宽度 = max_width（`size.width` 也是它），否则 = 最宽行宽（`content_width`）；Start 0、Center (参考-行宽)/2、End 参考-行宽。溢出行的偏移可为负（不裁剪）。
- **行盒与基线**：行高恒等于样式的 `line_height`；行基线与 ascent/descent 取该行各簇与 strut 的最大值，基线 = (line_height − (ascent+descent))/2 + ascent（半行距）。`LineBox` 有 `index/source_start/source_end/text/width/height/baseline/top/offset_x/runs/ellipsized`；`TextLayout` 有 `size/content_width/first_baseline/lines/truncated/diagnostics`。空文本（或 NoWrap 下只有被丢弃的换行）→ 0 行、0×0、`first_baseline=None`，不调用 Shaper。
- **幂等与确定性**：同一文本、角色、max_width、字体目录与 Shaper 下结果确定；不修改输入字符串；换行/省略只改变 `LineBox` 的显示文本视图，原文保留在 `request.text` 与来源范围。

## 3. 交付文件

- `gelv/ui/src/typography.rs`（新）：全部平台无关类型与算法。
- `gelv/ui/src/lib.rs`：新增 `pub mod typography;` 与根重导出 `Text` / `TextAlign` / `TextOverflow` / `TextRole` / `TextTone` / `WrapStrategy`；模块文档加入 typography。
- `gelv/ui/Cargo.toml`：新增直接依赖 `ttf-parser = "0.25.1"`、`unicode-linebreak = "0.1.5"`、`unicode-segmentation = "1.14.0"`（版本与 Cargo.lock 已有传递依赖对齐）；`Cargo.lock` 随 gelv-ui 依赖列表更新（无新增包/版本）。
- `gelv/ui/tests/typography.rs`（13 个测试）：真实 assets/fonts 目录与真实 themes 的目录/覆盖/能力、builder 校验、切簇与呈现判定、13 个夹具与 Mono 栈路由、Heading 600 下 emoji 固定 400、中文脚本路由、较新 emoji 回退、系统兜底来自主题栈、字重最近匹配与去重诊断、角色/tone/真实值、Text 语义构建器、经真实主题的 emoji/CJK 非空布局。
- `gelv/ui/tests/typography_layout.rs`（13 个测试）：确定性 `MockShaper` 下的 Word/Anywhere/NoWrap 断行、CJK 收尾/起始禁则（14–220 dp 全宽度扫描）、长 URL 不硬切、Ellipsis 与 max_lines 组合、省略号放不下、首末行省略边界、对齐、基线/strut、空串、tracking（±）、全部 emoji 夹具在 20–1000 dp 宽度下不丢字/不拆簇/非空运行、非法约束与非法度量错误。
- `gelv/ui/tests/api_surface.rs`：`PUBLIC_FILES` 加入 `typography.rs`；`STYLE_SURFACE_FILES` 加入 `typography.rs` 并把排版模块合法的闭集类型/几何与内容参数加入签名白名单（裸 `Color`/`Length`/`FontStack`/`TextStyle` 等仍被全局签名检查拒绝）；导出快照加入 `typography` 模块与 6 个根重导出；新增 `text_builder_exposes_only_semantic_controls` 守卫。
- `gelv/ui/tests/ui/fail_text_raw_style.rs` + `.stderr`、`pass_text_public_api.rs`，并登记进 `gelv/ui/tests/compile_fail.rs`：`Text::body(...).font_size(14.0)`、`.font_family("Inter")`、`.text_color("#ff0000")`、`.font_weight(600)` 均为 E0599（方法不存在）；pass 样例验证语义调用形状可编译运行。
- `gelv/ui/README.md`：§1 已交付/未做、§3 模块地图、§10 已知限制、§11 公开 API 清单、§12 命令速查同步；新增 §13「排版核心（typography，平台无关）」（规则、API、与 gpui-scout 适配层的 Shaper 接口与集成余项；合入 main 的文本适配层 §6 后由 §12 重编号为 §13）。
- 本记录 `docs/notes/2026-12-26/2026-12-26-typography-core.md`。

## 4. 与 gpui-scout 适配层的接口和集成余项

适配层文本切片（`adapter`/`contract`/`paint`）后续接入时需要的接口。main 合入 `e796e98`（task/m4-text-adapter）后已有独立的 `contract::Node::Text`、`adapter/text.rs::TextShaper` 与 5 张文本基线（`tests/baselines/text/`、`tests/text_shape.rs`、`tests/text_errors.rs`、`tests/text_draw.rs`；其 `ShapeRequest` 在 `contract` 模块，与 `typography::ShapeRequest` 不同、不冲突）。本任务交付的是平台无关核心；两者集成时需要：

1. **建目录**：在字体注册同一阶段调用 `FontCatalog::from_bundled_dir(assets/fonts)`（或 `FontCatalogBuilder` 用同一批 TTF 字节构建）；把目录保存在宿主/渲染上下文里，排版期只读目录（不读文件、不装系统字体）。
2. **实现 Shaper**：`fn shape(&mut self, request: &ShapeRequest) -> ShapeResult`。`request.text` 是单个 grapheme cluster、空串（strut）或省略号；`family/weight/size_dp` 是已选好的运行属性。适配层要按 `family/weight` 解析到已注册字体，用 GPUI 的真实塑形得到推进宽度、行盒高度与基线；`width` 不含字距（排版核心按簇加 tracking）。建议按 `(text, family, weight, size_dp)` 缓存结果；如果 GPUI 对某些字体/字重返回到别的面，需要确保实际使用的字面与 `request.weight` 一致（排版核心已经把字重匹配到存在的字面并固定 emoji 为 400）。返回非有限或负的宽度/高度会被核心拒绝为 `TypographyError::InvalidShape`。
3. **接 `Node::Text` 与绘制**：把 `TextLayout.lines[*]` 的 `top/baseline/offset_x/width` 与每行 `runs` 映射为 GPUI 的文本运行（`family/weight/size/tracking/ellipsis`），按 basline 定位；省略号是单独 run（`ellipsis=true`，文本 U+2026）；`LineBox.text` 是显示视图，语义文本仍是输入原文（辅助技术读完整文本）。把 `layout_text` 返回的 `text.diagnostics()`（`WeightSubstituted`、`MissingGlyph`）在 debug 构建各输出一次、发布静默。
4. **回归**：真实主题四 profile × 四缩放下跑 13 个夹具（`❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ✓ ❤`）与长中文/长 URL/混排：期望 `1️⃣` 走 Noto Emoji 单色（GPUI 下 Twemoji 无法合成 keycap），其余 emoji 走 Twemoji Mozilla 彩色，`✓`/`❤` 走 UI 字体（`✓` Inter、`❤` 在 UI 栈为 Inter、在 Mono 栈按覆盖落到 Noto Sans Symbols 2），`Heading` 里的 emoji 仍是 400 字重。截图与几何基线（`tests/baselines/`）待适配层接入后建立，本任务不造渲染基线。

尚未做（明确留给后续集成任务）：`typography::Shaper` 的真实底座实现（把 `Shaper::shape` 接到 `adapter/text.rs` 的 GPUI 塑形与打包字体查询）、`Text`→`Node::Text`/Box `LeafMeasure` 接入、用真实原语文本场景重建/新增截图与几何回归（现有文本基线是显式 run 夹具，见 `docs/notes/2026-12-26/2026-12-26-text-adapter.md`）、宿主开窗前的字体目录构建接线、DPI 缩放下的物理像素取整（排版核心全部用 dp，换算在适配层边界）、真实窗口里对 Twemoji 彩色/Noto Emoji 单色的像素验证。

## 5. 测试与检查结果

在 worktree 根目录、Rust 1.101.0 下执行。最终结果取自把 main 合入本分支后的树：main 在任务期间前进了三次——`9da6251`（颜色/度量/动效合入）、`06083f4`（Box 核心与组件 API 契约合入）与 `e796e98`（文本适配层：`contract::Node::Text`、`adapter/text.rs`、5 张文本基线与 `tests/text_*.rs`）；三次 `git merge main --no-edit` 均保留双方改动，冲突只在共享文件（`gelv/ui/README.md`、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/tests/compile_fail.rs`，第三次只剩 `README.md`）。`api_surface.rs` 的 `PUBLIC_FILES` 在第一次合并时被自动合并成 12 项但长度仍是 11，已在 `59155ba` 修正为 `[&str; 12]`；`compile_fail.rs` 合并后保留 Box 核心的 3 个 fail 样例与本任务的 1 个 fail + 1 个 pass 样例。另外 main 当时 `README.md` 的「宿主 Host / 测试环境」两条与 `src/lib.rs` 的 `testing` / `Host` 两条曾被拼在同一行，合并时顺手拆回独立行（内容未改）。第三次合并后的 `README.md` 取并集（文本适配层 §6、本任务排版核心重编号为 §13，命令速查同时列出 `text_*` 与 `typography*`），`Cargo.lock`/`api_surface.rs`/`lib.rs` 自动合并，`gelv-ui` 依赖列表保留 `ttf-parser`/`unicode-linebreak`/`unicode-segmentation`；16 张 Box 基线、5 张文本基线与全部测试未动。

- `cargo fmt --all -- --check` → 退出码 0。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` → 退出码 0、无警告。期间按 pedantic 修正了源文件里的可折叠 `if`、函数内后置 item 位置、字段名、相似绑定名等，并在 `tests/typography.rs` / `tests/typography_layout.rs` 顶部加入显式 allow 列表（`doc_markdown`、`doc_lazy_continuation`、`assert_is_empty`、`float_cmp`、`cast_precision_loss`、`too_many_lines`、`items_after_statements`，与既有 `tests/screenshots.rs`、`tests/public_api.rs` 的做法一致）。
- `cargo test --workspace --locked` → 退出码 0，全部通过（合入 main `e796e98` 后）：gelv-ui lib 56、api_surface 7、box_core 10、color_blending 1、compile_fail 1（15 个 trybuild 样例全部 ok：13 个 fail + 2 个 pass）、input_script 1、metrics_scale 5、motion 14、public_api 4、screenshots 2、text_draw 1（5 张文本基线）、text_errors 1、text_shape 2、typography 13、typography_layout 13；doc-tests gelv-ui 4（含 `typography::Text` 文档示例）、gelv-theme 2、gelv-token 1；gelv-token / gelv-theme 既有套件全部通过。
- `cargo deny check` → `advisories ok, bans ok, licenses ok, sources ok`，退出码 0。
- 本任务新增测试单跑：`cargo test -p gelv-ui --test typography --test typography_layout` → 13 + 13 通过；`cargo test -p gelv-ui --test api_surface` → 7 通过（含 `text_builder_exposes_only_semantic_controls`）；`cargo test -p gelv-ui --test compile_fail` → 通过（`fail_text_raw_style.stderr` 在新增样例时由 `TRYBUILD=overwrite` 生成，后续标准检查按快照比对通过）。
- 新增依赖 `ttf-parser 0.25.1`、`unicode-linebreak 0.1.5`、`unicode-segmentation 1.14.0` 均为 lock 中已有版本，`Cargo.lock` 只更新了 `gelv-ui` 的依赖列表，没有新增包或版本变化；`cargo deny check` 的 licenses/bans 通过。

## 6. 残余风险与未验证项

- **GPUI 渲染未在本任务验证**：本任务只用真实资产/真实主题验证值层与 plan，用 `MockShaper` 验证断行算法；真实 GPUI 塑形宽度、字号/字重匹配、彩色 emoji 的像素表现与截图回归由适配层文本切片任务和后续 M4 验收覆盖（task-22 已单独实测 Twemoji COLRv0 可画彩色、keycap 空白、600 会被模拟加粗）。
- **Unicode 17.0 表**：Emoji_Presentation 表与 emoji-data.txt 17.0 对齐；若未来升级 Unicode/emoji 版本，需要同时更新该表与测试（当前夹具与 Emoji 15/16 代表字符不受影响）。
- **ZWJ/旗帜/肤色序列的覆盖判定**：除 keycap 外，多码点 emoji 簇的“字体是否覆盖”只看各码点 cmap + 组合规则（不逐条验证 GSUB 连字）；例如某个字体有全部基码点却没有该 ZWJ 连字时会判定为覆盖并可能画成多个 emoji 而非单个（不会空白或 tofu）。未来若要更严格，可在 `FontFace` 增加基于 GSUB 的序列能力。
- **`Word` 模式的空格与省略号**：换行时行尾空格计入行宽（不自动 trim，符合“不自动合并用户输入空格”）；省略号按簇退让，可能留下行尾空格再放省略号；这是记录在测试里的确定性行为，若设计要 CSS 式悬挂空格需另开条款调整。
- **半行距基线**：行高严格取 token 的 `line_height`，即使 glyph 的 ascent+descent 超过行高也不扩大行盒（基线会按半行距偏移）；真实底座若强制最小行高，需要由适配层在 Shaper 的 height/baseline 约定里处理并在集成时确认。
- **系统兜底族**：`MissingGlyph` 的兜底族取 FontStack 中第一个非目录族；若该族在运行机器上不存在，真实渲染仍可能 tofu——这属于系统字体缺失，按 typography.md “系统只作最终缺字兜底”记录诊断，不静默换字体。
- **Windows 并行冲突与集成边界**：`src/lib.rs`、`tests/api_surface.rs`、`README.md`、`Cargo.toml`/`Cargo.lock` 是共享编辑点。main 已前进三次（`9da6251` 颜色/度量/动效、`06083f4` Box 核心与组件 API 契约、`e796e98` 文本适配层），本分支用 `git merge main --no-edit` 生成三个合并提交（`bfb03ef`、`62451f3`、`13787f2`）保留双方改动；冲突仅在 README、`src/lib.rs`、`api_surface.rs`、`compile_fail.rs`，按「双方新增内容取并集」解决，`PUBLIC_FILES` 长度由后续提交 `59155ba` 修正为 12。合入 main 后全部标准检查重跑通过（见 §5）。适配层 `adapter/text.rs` 的 `TextShaper` 与 `contract::Node::Text` 是独立于本核心的切片，尚未消费 `typography::plan_text_runs`/`layout_text`/`Text`，`typography::Shaper` 也还没有真实实现——这正是后续集成任务的范围（见 §4）。
