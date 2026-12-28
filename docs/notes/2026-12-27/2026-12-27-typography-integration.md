# 排版集成记录（2026-12-27）

任务：M4 排版集成（task-37，Timeline tree=tree-d6410adbbe657be9）：把平台无关排版核心（`typography`）接到 GPUI 0.3.0 真实塑形与绘制，包括 `TextWrap`/`Text` 命名对齐、GPUI `Shaper` 实现、公开 `Text`→`Node::Text` 逐簇绘制、Box 文本 `LeafMeasure`（`TextMeasure`）与真实原语文本场景/基线。分支 `task/m4-typography-integration`，工作树 `D:/Project/Liyunian-worktrees/m4-typography-integration`。写作用域：`gelv/ui/src/{typography.rs, contract/mod.rs, testing.rs, adapter/{text.rs, paint.rs, app.rs, test_support.rs}}`、`gelv/ui/tests/{text_draw.rs, typography.rs, typography_layout.rs, typography_leaf.rs, typography_shaper.rs, api_surface.rs, compile_fail.rs, ui/*}`、`gelv/ui/tests/baselines/text/**`、`gelv/ui/README.md` 与 `docs/notes/`。不改根 `Cargo.toml`/`Cargo.lock`、`gelv/token`、`gelv/theme`、`themes/`、`assets/`、设计文档、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`；不碰 Box/抬升基线。

## 1. 分支与历史

- 任务从 main `6b6b05a`（merge: task/m4-typography 排版核心与 Text 原语）切出；暂停检查点 `107d441`（`wip(checkpoint)`）保存了初版集成实现（当时未完成、未审查）。
- 恢复时先按旧指示 `git merge main`（main 到 `c50b3b4`，已合入 elevation `e0a7803`、state `289746b` 及文档），解决 README 冲突并改了 `TextWrap`。随后 lead 通知 AGENTS.md 新规：任务分支同步 main 一律 `git rebase main`，禁止 `git merge main` 进任务分支。于是 `git merge --abort`，暂存恢复期的 WIP 编辑，`git rebase main` 把 `107d441` 重放为 `619e8c1`（父 `3ba563d`）；README 冲突按当前 main 版本（保留 elevation、state、typography、semantics、text_input 全部模块/守卫/文档与全部基线）重解并做 `WrapStrategy`→`TextWrap` 改名，`git stash pop` 恢复测试文件编辑。当前分支线性、无 merge 节点。
- 恢复完成后把全部修改提交为 `feat(ui): M4 排版集成…`（原 `9c0d995`）时，main 又前进到 `f1e0757`（merge: task/m4-element 元素树 `Element<M>` 基础），按新规再次 `git rebase main`：`README.md` 与 `tests/compile_fail.rs` 冲突按当前 main 重新解决——保留 main 的 `Element<M>` 交付条目、`src/element.rs` 模块行、`新增元素节点` 约定、`pub mod element`/`UiError` 新接口/`element` 测试命令与 3 个 element compile-fail 样例，同时保留本任务的 `TextWrap`、排版集成各节与 `fail_text_old_wrap_name` 样例；`lib.rs`/`api_surface.rs` 自动合并后核对两边的导出与白名单条目。rebase 后重跑四项标准检查（结果见 §4）。
- lead 审查 `83d3ed7` 后要求：`Text` 新增的 `decorative: bool` 字段、`.decorative(bool)` 与 `.is_decorative()` 违反 lead 已冻结的裁定与契约（`docs/notes/2026-12-27/2026-12-27-element-runtime-contract.md` §6.1 第 2 条与任务表：`Text` 不提供装饰性隐藏，那是 Image/Icon 的语义；`docs/design/liyunian-gelv/component-runtime.md` §6.7 表格同样写明「`Text` 不提供装饰性隐藏」；设计/契约文档已是正确口径，未改），必须移除。已在后续提交 `fix(ui): 按冻结契约移除 Text 的 decorative 字段与方法` 中从 `typography.rs` 删除字段/构造器初始化/两个方法，同步清理 `tests/typography.rs`、`tests/ui/pass_text_public_api.rs`、`tests/api_surface.rs`（builder 白名单去掉两个方法名与 `bool`）、README §1/§3/§11/§13 与本记录；设计/契约文档未改。其余审查项通过（`TextWrap` 全面改名 + fail 样例、`impl Into<String>`、四个枚举 `#[non_exhaustive]`、`MeasureShaper`/`TextMeasure`/`RecordedShaper`、逐簇塑形定位、`TextScene`/`TextNode::from_layout`、公开 `Text` 5 张基线及 README/manifest）。
- 准备回报审查结果时 main 又前进到 `2f9a4a6`（merge: task/m4-image 图像资源核心），按新规第三次 `git rebase main`：`README.md` 各冲突按当前 main 重新解决——保留 main 的 `image` 资源核心交付条目、`src/image.rs` 模块行、§10 图像限制、§11 `pub mod image`、图像测试命令与 §14「图像资源核心」整节，同时保留本任务的排版集成各节、修复后的 `Text` API 文案与 `TextScene`/`TextMeasure` 说明；`lib.rs`、`api_surface.rs`、`Cargo.toml`（`image` 依赖）自动合并后核对（公开模块清单含 `image`，导出快照含 `image`，`ImageSource` 不在根重导出，`Element`/`TextWrap` 导出保留）。rebase 后分支为 `dc9d020`（fix）→ `fc86ffe`（feat）→ `24dbb29`（checkpoint）→ `2f9a4a6`（main），线性无 merge 节点；重跑四项标准检查（结果见 §4）。
- lead 批准合并前，main 又前进到 `d4dcfc2`（merge: task/m4-focus-model 焦点/键盘/指针平台无关模型），按新规第四次 `git rebase main`：`README.md` 各冲突按当前 main 重新解决——保留 main 的 `focus` 交付条目与 §15、`src/focus.rs` 模块行、`pub mod focus` API 清单、focus 测试命令、焦点/指针限制与状态层接线说明，同时保留本任务排版集成各节、修复后的 `Text` API 与 `TextScene`/`TextMeasure` 文案；并修掉此前合并留下的重复「还没做」段落（README 只保留一条合并后的段落）。`lib.rs`/`api_surface.rs` 自动合并后核对：公开模块含 `focus`，`PUBLIC_FILES` 17 项（含 `focus.rs` 与原有 `typography.rs`；本任务没有新增公开源文件，lead 消息里提到的 18 项按实际为 17 项），`expected_modules` 含 `focus`，`STYLE_SURFACE_FILES` 仍为 `["box_model.rs", "typography.rs"]`。rebase 后分支为 `070321b`（docs）→ `8ccf772`（fix）→ `4bfa57c`（feat）→ `436d3e9`（checkpoint）→ `d4dcfc2`（main），线性无 merge 节点；重跑四项标准检查（结果见 §4）。
- 恢复后在 `619e8c1` 之上完成 compile_fail 新 stderr、文档更新（`gelv/ui/README.md`、`tests/baselines/text/README.md`、本记录）、`cargo fmt --all`（也格式化了检查点里未 fmt 的 lib/测试文件）与全量标准检查；这些修改作为普通提交追加在 `619e8c1` 之上（不 squash、不改写）。审查通过后由 lead 合并，最终用 `git merge --no-ff task/m4-typography-integration` 只留一条合并节点。

## 2. 交付内容

- **`gelv/ui/src/typography.rs`**：`WrapStrategy` 全部改名 `TextWrap`（无旧名别名）；`TextTone`/`TextAlign`/`TextWrap`/`TextOverflow` 加 `#[non_exhaustive]`（保留 `TextTone::Inverse`）；`Text::heading/title/body/bodystrong/label/caption/code` 与 `new` 改为接受 `impl Into<String>`；`Text` 不提供装饰性隐藏（最终版本无此字段/方法，见 §1 审查记录）；新增公开 `trait MeasureShaper: Send + Sync { fn shape(&self, &ShapeRequest<'_>) -> ShapeResult }`、内部 `SharedShaper`（转发给 `layout_text` 的 `&mut dyn Shaper`）、公开 `TextMeasure { text, catalog: Arc<FontCatalog>, theme, shaper: Arc<dyn MeasureShaper> }`（`new`、`text`、`layout_for(constraints)`、`impl LeafMeasure`）。`Text` 仍无 tone/align getter，也没有字体族/字号/字重/行高/字距/裸颜色入口。
- **`gelv/ui/src/contract/mod.rs`**：`TextRunSpec` 增 `ellipsis: bool`、`fallback: bool`；`TextLineSpec` 增 `offset_x: f64`、`baseline: Option<f64>`；`ShapeRequest` 增 `tracking: f64`；新增 `TextNode::from_layout(&TextLayout, &ResolvedTextStyle, origin, clip)`（每行/每 run 映射为显式行计划，颜色取 `style.color_token`，`emoji = run.kind == RunKind::Emoji`，`fallback = run.fallback`，`offset_x = line.offset_x`，`baseline = Some(line.baseline)`，`tracking = style.tracking`）；新增 `TextScene { items: Vec<TextSceneItem> }`、`TextSceneItem { text: Text, origin, max_width, clip }`。
- **`gelv/ui/src/adapter/text.rs`**（重写）：`TextShaper<'a>` 持有 `&WindowTextSystem` 与 `app_scale`，可选 `Rc<RefCell<Vec<ShapeTrace>>>` 留痕；`from_window` / `from_window_recording`；`impl typography::Shaper` 用真实 GPUI `shape_line` 塑形单簇，空串用同 family/weight 空格探针返回 `width = 0, height = ascent + descent, baseline = ascent`，省略号 `…` 走同一路径，记录 `ShapeTrace { text, family, weight, size_dp, width_dp, height_dp, baseline_dp, resolved_family, resolved_weight, glyph_count, missing_glyph_count, emoji_glyph_count }`；`shape_lines` 逐簇塑形并定位（`pen_x` 从 `offset_x` 起，每簇推进 `width_dp + tracking`，y = `行顶 + 行基线 - 簇自身基线偏移`，行基线取 `line.baseline` 或由簇/strut 推导）；`validate_request` 校验有限值/无换行/非空族/字重范围，`shape_lines` 另行检查非 `fallback` run 的族已注册（`fallback` 交给 GPUI 兜底），emoji run 强制 400；`RecordedShaper::from_trace` 实现 `MeasureShaper`（未命中返回 NaN 触发 `InvalidShape`）；`ShapedText` 改为 `glyph_runs: Vec<ShapedGlyphRun { line, x_dp, y_dp }>` + `info`，`ShapedTextInfo.width_dp = max(offset_x + 行宽)`；新增 `RenderedTextItem { layout, plan, color_token, shaping }`。
- **`gelv/ui/src/adapter/paint.rs`**：`paint_text` 改为逐簇绘制 `shaped.glyph_runs`（`origin = bounds.origin + (x_dp, y_dp) × app_scale`，`ShapedLine::paint(origin, line_height_px, TextAlign::Left, None, window, cx)`），canvas 尺寸按 `info.width_dp/height_dp` 吸附；`clip` 仍用物理像素吸附矩形 + `overflow_hidden`；`to_hsla` 保持 crate 内可见。
- **`gelv/ui/src/adapter/app.rs`**：`UiRoot` 增 `text_scene`、惰性 `catalog: Option<Arc<FontCatalog>>`（`FontCatalog::from_bundled_dir(fonts::packaged_fonts_dir())`）、`last_typography` 与 `last_text_error`；`set_text_scene` 校验项参数有限非负并确保目录；`Text` 与 `TextScene` 两个通道互斥（设非 `None` 时清另一个，设 `None` 只清自身）；`capture_typography_info()` 读回 `Vec<RenderedTextItem>` 或错误；`render_text_scene` 对每项用 recording `TextShaper` 跑 `text.layout` → `TextNode::from_layout` → 无留痕 `shape_lines` → `paint::paint_text`，报告排版/计划/颜色 token/留痕；低级夹具 `self.text` 路径保留。
- **`gelv/ui/src/adapter/test_support.rs`**：`RenderCaseRaw` 增 `text_scene`、`RenderedCaseRaw` 增 `typography`；`render_session_async` 每次 `set_state` 后设置文本状态并读回；新增 `TextLeafCaseRaw`/`TextLeafCaseResultRaw`/`TextLeafSessionRaw` 与 `run_text_leaf_session`（真实窗口 recording `TextShaper` 按与 `TextMeasure` 相同换行宽度排一次记录全部请求 → `RecordedShaper` 快照 → `TextMeasure::layout_for`/`LeafMeasure::measure` 与 `Box::width(hug).height(hug).content(Arc<TextMeasure>)` 的 `box_measured`）。
- **`gelv/ui/src/testing.rs`**：保留旧低级夹具 API（`render_text_cases`、`TextRunFixture`、`TextLineFixture`、`TextRenderCase`、`TextReport/TextLineReport/TextRunReport`、`RenderedTextCase`、`TextRenderSession`）并补齐新契约字段；新增公开 `TextItem`、`TypographyCase`、`TextShapeReport`、`TextItemReport`、`RenderedTypographyCase`、`TypographySession`、`render_typography_cases`（开窗前校验文本项，走 `text_scene` 通道，读回公共报告）；新增 `TextLeafCase`、`TextLeafReport`、`TextLeafSession`、`measure_text_leaf_cases`。
- **测试**：
  - `tests/text_draw.rs` 完全重写为公开 `Text` 驱动的 5 个用例（light/dark × 100%/200% 的 33 项样本 + tracking=1.5dp 主题的 4 项样本）；不再手写 run 夹具。
  - `tests/typography_shaper.rs` 重写/修复：`render_typography_cases` 5 用例（light-100、light-200、tracking-100、weight-700、missing-glyph），`TextAlign` 用相等比较避开 `#[non_exhaustive]`，去掉未用 import。
  - `tests/typography_leaf.rs` 新增（5 测试：4 个 mock `MeasureShaper` + 1 个真实窗口 7 用例）。
  - `tests/typography.rs` 增加 `impl Into<String>` 断言；`typography_layout.rs` 只改名。
  - `tests/api_surface.rs`：根重导出 `TextWrap`、`MeasureShaper`、`TextMeasure` 等登记，builder 白名单加入 `impl`/`Into`/`String` 允许类型（`decorative`/`is_decorative` 与 `bool` 曾随初版加入，审查后已移除）、typography 模块白名单加 `MeasureShaper`；`tests/compile_fail.rs` 注册 `tests/ui/fail_text_old_wrap_name.rs` 并生成 `tests/ui/fail_text_old_wrap_name.stderr`（`use gelv_ui::WrapStrategy;` 报 `no WrapStrategy in the root`）；`tests/ui/pass_text_public_api.rs` 改用 `TextWrap` 与 `String` 参数（`.decorative(false)`/`is_decorative()` 已随审查移除）。
  - `tests/baselines/text/`：旧的显式夹具 5 张（含 `light-100-clip.png`）由公开场景 5 张（`light-100`、`light-200`、`dark-100`、`dark-200`、`light-100-tracking`）替换，`manifest.json` 重写，`README.md` 重写；Box 16 张与 elevation 16 张基线未动。
- **文档**：`gelv/ui/README.md` 重写 §6（文本适配层与排版集成：私有接口、契约/节点映射、GPUI 事实、绘制、`TextMeasure`、测试与基线），更新 §1/§3/§4/§5/§10/§11/§12/§13 与标题/导语；保留 main 的 elevation、state、semantics、text_input 与元素树（`Element<M>`）内容与编号。

## 3. 关键决定

### 3.1 命名与闭集

`WrapStrategy` 全量改名为 `TextWrap`（含 `typography.rs`、`lib.rs`、测试与 README），不留旧名别名，并用 compile-fail 样例锁住。`TextTone`/`TextAlign`/`TextWrap`/`TextOverflow` 加 `#[non_exhaustive]`，外部 crate 的 match 需带通配/改用相等比较；`TextTone::Inverse` 保留。

### 3.2 `Text` 构造器

七个语义构造器与 `new` 接受 `impl Into<String>`，方便调用方直接传 `String`；`api_surface` 的 builder 白名单加入 `impl`/`Into`/`String`。`Text` 只承载角色/tone/对齐/换行/行数/溢出，不提供装饰性隐藏（Image/Icon 的语义）。`Text` 没有 `tone()` getter，适配层需要 tone 对应的颜色/字号/行高/字距时用 `text.plan(catalog, theme).style`（`ResolvedTextStyle { color_token, tone, font_size, line_height, tracking, requested_weight, ... }`），不为此新增 getter。

### 3.3 逐簇塑形定位（tracking 与基线一致性的来源）

排版核心按**每个 grapheme cluster** 累加推进宽度（`width` 不含字距，字距由排版核心逐簇相加），行基线 = 半行距 + 最大 ascent/descent（空行/短行有 strut）。GPUI 0.3.0 `TextRun` 没有 tracking 字段，若整行一次 `ShapedLine::paint` 既没有字距，也会引入跨簇 kerning、与排版宽度不一致。因此 `shape_lines` 逐簇真实塑形，`pen_x += cluster.width_dp + request.tracking`；每簇自身基线为 `(line_height - ascent - descent)/2 + ascent`，绘制 y 取 `行顶 + 排版行基线 - 簇自身基线偏移`，使所有簇共享排版层算出的行基线；`offset_x` 是行首对齐偏移；`ShapedTextInfo.width_dp` 取 `max(offset_x + 行宽)`。emoji run 强制 400 字重；`ellipsis` run（U+2026）与普通文本同路径。代价是放弃整行 GPUI 排版（跨簇无 kerning/跨簇连字不整形），已写入 README §10 限制。

### 3.4 测量接口：`MeasureShaper` + `RecordedShaper` 快照 + `TextMeasure`

平台的 `Shaper` 是 `&mut self` 且真实实现借用 `&WindowTextSystem`（非 `Send + Sync`），不能直接进 `LeafMeasure`（要求 `Send + Sync + 'static` 的纯函数）或 `Box::content(Arc<dyn LeafMeasure>)`。方案：排版核心新增 `MeasureShaper: Send + Sync`（`&self` 反复调用），`SharedShaper` 把它转发给 `layout_text`（`layout_text` 仍只依赖 `Shaper`，`MockShaper` 测试与 `typography_leaf` 的 mock 都直接实现 `MeasureShaper` 或 `Shaper`）；真实窗口测量先把排版阶段实际发出的全部簇/空串/省略号请求用 recording `TextShaper` 记成 `ShapeTrace`，再 `RecordedShaper::from_trace` 成纯值快照驱动 `TextMeasure`。`RecordedShaper` 未命中返回 NaN → `layout_text` 的 `InvalidShape`；`TextMeasure` 不读窗口/时间/文件/全局状态，跨主题/缩放/字体变化需重建快照（运行时未做缓存/失效检测）。

`TextMeasure` 的语义：换行宽度 `min(constraints.max_width, constraints.available_width)`（有限时 `Some(max(0))`，否则 `None`）；`layout_for` 走 `text.request(wrap_width)`；`LeafMeasure::measure` 的 `size = layout.content_width × layout.size.height`，`baseline = first_baseline.unwrap_or(height)`，`has_baseline = first_baseline.is_some()`；`intrinsic.min_width` = `Anywhere`、`max_width = 0`、不截断、Start 对齐的 `content_width`，`intrinsic.max_width` = 自然布局（不按宽换行/不截断/Start）`content_width.max(min_width)`；`overflow.width/height` = 内容相对 `min(max, available)` 限制的超出量；排版错误（非法约束或非法 Shaper 度量）时 trait `measure` 返回 0×0 无基线、默认 intrinsic/overflow，`layout_for` 保留错误详情。

### 3.5 公开 `Text` 的渲染通道与互斥

`UiRoot` 保留低级 `text: Option<TextNode>`（`set_text_state`，旧夹具/错误测试用）并新增 `text_scene: Option<TextScene>`（`set_text_scene`，公开 `Text` 场景）。两者互斥：设非 `None` 时清掉另一个；设 `None` 只清自身。`set_text_scene` 只做参数校验（origin/max_width/clip 有限、非负）并惰性构建一次 `FontCatalog`；目录与真实 `assets/fonts/` 同一批文件（`fonts::packaged_fonts_dir()`）。渲染时每项先 recording 塑形排版得到 `TextLayout`（`Text` 的 tone 用 `plan.style.color_token`），映射 `TextNode::from_layout`，再无留痕塑形并 `paint_text`；排版/塑形错误记入 `last_text_error` 由 `capture_typography_info` 上抛，不 panic。

### 3.6 测试口径与两个实测现象

- **单色 emoji 的判定不靠像素饱和度**：DirectWrite 子像素抗锯齿会让单色墨迹边缘出现少量高饱和条纹（最初用 `chromatic == 0` 断言时 `1️⃣`、`✓`、`❤` 在三套 profile/缩放下报 19–201 个高饱和像素）。最终：彩色项要求 `emoji_glyph_count > 0` 且区域高饱和像素 ≥ 1；单色/文字呈现项要求 `emoji_glyph_count == 0` 且有墨迹；两者都断言期望解析族/字重。
- **`NoWrap + Clip` 行允许超宽度预算**：`Clip` 不改显示文本，行宽可以超 `max_width`，由节点 `clip` 矩形裁掉；行宽预算检查只对非 `Clipped` 项执行，Clipped 项另行断言矩形外右侧 200dp 无墨迹且 `content_width` 超预算。
- 基线对比同机逐字节零容差；tone 颜色检查取每项区域中与主题 `color.text.*` token 最近的墨迹像素（抗锯齿容差 ≤ 110/255 通道距离）；Center/End 对齐用墨迹左右缘与 offset 公式比较（±4/±5dp 容差）；空串要求 0 项墨迹、0×0、无 strut 留痕（`layout_text` 对空文本返回 0 行，不调用 Shaper）。

### 3.7 GPUI 0.3.0 事实（沿用并补强 text-adapter 记录）

`WindowTextSystem::shape_line` 一次塑形一行；`Font` 以显式 `family` 使用 `add_fonts` 注册的打包字体（`Font.fallbacks` 只查系统集合，不设）；`get_font_for_id` 取回实际解析的族/字重；`is_emoji` 只对 COLR 彩色字形为真（`emoji_glyph_count`）；`glyph.id.0 == 0` 为 `.notdef`（缺字计数）；`ShapedLine::paint` 在 paint 阶段栅格化，`overflow_hidden` 祖先容器裁剪文本；GPUI 逻辑像素 = dp × 应用缩放（`app_scale = UiScale / 系统 DPI`）。13 个 emoji 夹具路由：`1️⃣` 因 Twemoji 缺 keycap 连字回退 Noto Emoji 单色，`✓`（U+2713）与不带 VS16 的 `❤`（U+2764）默认文字呈现走 Inter，其余 10 项走 Twemoji（`❤️ ⚠️ ☀️ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌`）；`🫩`（U+1FAE9）无打包覆盖 → 系统 `Segoe UI Emoji` fallback 族 + `MissingGlyph` 诊断。

## 4. 测试与基线结果（本机 Windows 11、显示 125%、`system_scale = 1.25`）

| 测试二进制 | 结果 | 关键实测 |
| --- | --- | --- |
| `typography_leaf` | 5 测试通过（4 mock + 1 真实窗口 7 用例） | `Text::body("Hello, 理与念！")` 100%：宽 97.71dp / 高 22.00dp / 首行基线 17.10dp；长中文 180dp 下 7 行；`measured == box_measured`（除 Box 加边框/padding 的用例按规则比较） |
| `typography_shaper` | 1 测试通过（5 用例） | `light-100` 混排宽 124.53dp / 首行基线 17.10dp；13 个 emoji 夹具；诊断 `WeightSubstituted Inter 700→600, Noto Sans SC 700→600` 与 `MissingGlyph` |
| `text_draw` | 1 测试通过（5 用例） | 主样本 33 项（含 13 emoji）；tracking 墨迹 普通 147px → 173px（+26px）；5 张基线逐像素零差异；会话首帧约 193.6 ms；约 4.3 s |
| `typography` / `typography_layout` | 13 / 13 通过 | 真实资产目录/emoji 路由/Text 构建器；mock shaper 断行/省略/对齐/基线 |
| `api_surface` | 9 通过 | 根重导出与 builder 白名单更新 |
| `compile_fail` | 通过（16 个 compile-fail + 2 个 pass） | 新增 `fail_text_old_wrap_name.stderr`；`TRYBUILD=overwrite` 重生成后逐项审阅，其它 `.stderr` 未变 |
| `text_shape` / `text_errors` | 见全量 `cargo test --workspace --locked` | 旧低级夹具路径保留 |

**标准检查（worktree 根目录，最终状态全部通过；每次 rebase（`f1e0757` 元素树、`2f9a4a6` 图像资源、`d4dcfc2` 焦点/键盘/指针模型）与移除 `decorative` 的修复后都重跑）：** `cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过（0 warning/0 error；恢复后新代码修了 `similar_names`、`collapsible_if`，三个新测试文件按需加 `#![allow]` 并列明 lint）；`cargo test --workspace --locked` 全部通过——57 个测试二进制、64 条 `test result: ok`（含 Doc-tests），`api_surface` 9、`typography` 13、`typography_layout` 13、`typography_leaf` 5、`typography_shaper` 1、`text_draw` 1（5 用例）、`text_shape` 2、`text_errors` 1、`element` 6，以及 main 的 `focus`/`focus_keyboard`/`focus_pointer`/`focus_pointer_box`、`image_source`/`image_runtime`/`image_geometry`、`screenshots`/`elevation` 等既有测试全部通过；`compile_fail` 19 个 fail + 3 个 pass（含 main 的 3 个 element 样例与新增 `fail_text_old_wrap_name`）；`cargo deny check` 通过（advisories / bans / licenses / sources ok）。`text_draw` 在不设 `GELV_UPDATE_BASELINES` 时多次运行都与新基线逐像素零差异。

## 5. 遗留与已知限制

详见 `gelv/ui/README.md` §6 与 §10：
- Box 叶内容只测不画：`Box::content(Arc<TextMeasure>)` 参与测量/排布/基线/Hug，但 `LeafMeasure` 没有绘制钩子、Box 不绘制叶内容；公开 `Text` 目前经 `TextScene`/`Node::Text` 独立通道绘制，`Host` 运行时尚未消费 `TextScene`。需要后续任务给 Box/绘制层加叶内容绘制钩子（与 `contract`/`adapter` 同步改）。
- tracking 逐簇实现、非 GPUI 原生；不使用整行 `ShapedLine::paint`，无跨簇 kerning。
- `TextMeasure` 依赖纯值快照 `RecordedShaper`，跨主题/缩放/字体变化与字体替换需重建；无运行时缓存与失效检测；未命中→`InvalidShape`→0×0。
- `WeightSubstituted`/`MissingGlyph` 仅在 `diagnostics` 中，未在 debug 构建输出一次；运行时缺字由 GPUI 系统回退兜底。
- `Text` 无 tone/align getter，样式从 `plan.style` 取；`max_lines(0)` 夹到 1；`TextTone`/`TextAlign`/`TextWrap`/`TextOverflow` 为 `#[non_exhaustive]`。
- 未做：下划线/删除线/背景色 run、选中态、文本命中测试、按 `(text, family, weight, size)` 的塑形缓存、bidi 显式控制、候选框/输入法接线（属于 text-input 接线任务）。

## 6. 相关文件

- 结果文档：`gelv/ui/README.md` §6（文本适配层与排版集成）、§10（限制）、§11（公开 API）、§12（命令）、§13（排版核心）；`gelv/ui/tests/baselines/text/README.md`。
- 之前的过程记录：`docs/notes/2026-12-26/2026-12-26-typography-core.md`（排版核心）、`docs/notes/2026-12-26/2026-12-26-text-adapter.md`（适配层切片与 GPUI API 事实）。
