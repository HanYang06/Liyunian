# 格律 UI 文本适配层切片记录（2026-12-26）

任务：M4 适配层文本切片「GPUI 塑形/测量/绘制、`Node::Text` 与字体注册查询」（task-29，Timeline tree=tree-d6410adbbe657be9，tasks=m4-typography）。分支 `task/m4-text-adapter`，工作树 `D:/Project/Liyunian-worktrees/m4-text-adapter`，从 main `868556c` 切出。

本记录是过程记录，同时是适配层文本接口与 GPUI 文本 API 事实的真值来源；结果性说明（模块地图、公开 API、限制）同步写进 `gelv/ui/README.md` §6。字体策略、断行、emoji 呈现序列路由由 theme-font 并行任务（task/m4-typography，新建 `src/typography.rs`）负责；本切片只做 GPUI 适配与节点接入，没有伪造字体回退/emoji 路由，也没有新建 `src/typography.rs`（切出时 main 上还没有该文件）。

## 1. 交付内容

- `gelv/ui/src/adapter/text.rs`（新，私有）：`TextShaper`（`from_window`/`new`/`shape`/`family_available`/`font_names`/`covers`）、`ShapedText` + `ShapedTextInfo`（dp 口径的宽/高/首行基线与每行/每字体运行的测量）、`validate_request`、emoji run 强制 400 字重（`EMOJI_RUN_WEIGHT`）。
- `gelv/ui/src/contract/mod.rs`：`ShapeRequest` / `TextLineSpec` / `TextRunSpec` / `TextNode` 与 `Node::Text(TextNode)`（`Node::from_text`、`Node::as_text`）。
- `gelv/ui/src/adapter/paint.rs`：`paint_text(&TextNode, &ShapedText, &RenderContext)` 绘制分支；`to_hsla` 提为 `pub(crate)` 供文本塑形取色共用。
- `gelv/ui/src/adapter/app.rs`：`UiRoot` 持有 `text: Option<TextNode>`（`set_text_state` 校验请求并请求一帧）、每帧 `render` 里用当前窗口文本系统塑形 → `paint_text` → `Node::Text` 的 `text` 分支结果作为根 div 的子元素追加；`capture_text_info()` 返回测量；塑形错误记录后由测试读回。
- `gelv/ui/src/adapter/test_support.rs`：`RenderCaseRaw`/`RenderedCaseRaw` 增加可选文本与测量摘要；会话流程在 `set_state` 后调 `set_text_state`，读回时带 `capture_text_info()`。
- `gelv/ui/src/testing.rs`：新增公开测试 API `render_text_cases`、`TextRenderCase`、`TextLineFixture`、`TextRunFixture`、`TextReport` / `TextLineReport` / `TextRunReport`、`RenderedTextCase`、`TextRenderSession`（与既有 `RenderCase`/`render_cases` 并列，不改旧字段）。
- 测试：`tests/text_shape.rs`（真实窗口 6 用例塑形/测量 + 不弹窗的不变量错误测试）、`tests/text_errors.rs`（真实窗口错误路径）、`tests/text_draw.rs`（5 个绘制/裁剪用例 + 像素检查 + 新基线）。
- 新基线：`tests/baselines/text/{light-100,light-200,dark-100,dark-200,light-100-clip}.png` + `manifest.json` + 目录 README。现有 16 张 Box 基线（`screenshots/`、`geometry/`）未改、重跑仍通过。
- 文档：`gelv/ui/README.md`（§1、§3、§4、新 §6、§10 限制、§11 公开 API、§12 命令；旧 §6–§11 顺延为 §7–§12）、本记录。
- 未改：根 `Cargo.toml`、`Cargo.lock`（无依赖变化）、`gelv/token`、`gelv/theme`、`themes/`、`assets/`、`docs/design/`、`docs/roadmap.md`、`docs/todo.md`、`AGENTS.md`、`box_model.rs`、`host.rs`。

写作用域说明：`testing.rs` 不在任务列出的写作用域字面清单里，但公开测试入口只能在 `testing` 模块（`test-support` 门控）暴露；本切片只做**追加**（不改既有类型/函数），`adapter/test_support.rs` 属于任务的 `adapter/*.rs`。`paint.rs` 只把 `to_hsla` 从私有改成 `pub(crate)` 并追加 `paint_text`。

## 2. GPUI 0.3.0 文本 API 事实（源码位置：`gpui-0.3.0/src` 与 `gpui_platform_windows-0.3.0/src`）

- **单行塑形**：`text_system.rs:784` `WindowTextSystem::shape_line(text: SharedString, font_size: Pixels, runs: &[TextRun], force_width: Option<Pixels>) -> ShapedLine`；text 不得含 `\n`（debug_assert）；`TextRun { len: usize(UTF-8 字节), font: Font, color: Hsla, background_color, underline, strikethrough }`（`text_system.rs:1186`）。多行文本由调用方拆行；本适配层只塑形显式行，不调用 `shape_text`（那会引入 GPUI 自己的断行/回退策略）。
- **测量**：`ShapedLine`（`text_system/line.rs:43`）Deref 到 `LineLayout { font_size, width, ascent, descent, runs, len }`（`text_system/line_layout.rs:21`）；`line.width()`、`line.ascent`、`line.descent` 可直接读。`ShapedRun { font_id, glyphs }`（`line_layout.rs:38`）；`ShapedGlyph { id: GlyphId, position, index, is_emoji }`（`line_layout.rs:234`）。
- **绘制与基线**：`ShapedLine::paint(origin, line_height, align, align_width, window, cx)`（`text_system/line.rs:107`）→ `paint_line`（`line.rs:522`）用 `padding_top = (line_height - ascent - descent) / 2`（`line.rs:540`），基线 y = origin.y + padding_top + ascent：这就是适配层 `first_baseline_dp = (line_height - ascent - descent)/2 + ascent` 的来源。`paint_line` 包在 `window.paint_layer(|window| ...)`（`line.rs:539`）里，字形 primitive 用 `window.snapped_content_mask()`；因此绘制放在祖先 `overflow_hidden` 容器里会自动被矩形裁剪（裁剪不切圆角，与 Box 相同）。`Window::paint_glyph`（`window.rs:5672`）带 `debug_assert_paint`，只能在 paint 阶段调用。
- **字体解析**：`Font { family, features, fallbacks, weight: FontWeight(f32), style }`；`TextRun` 用 `Font` 指定主字体。DirectWrite 的 `select_and_cache_font`（`direct_write.rs:254`）按 `[custom_font_collection, system_font_collection]` 顺序查（`direct_write.rs:260`）：经 `add_fonts` 进入自定义集合的打包字体**作为显式主字体可以解析**；`Font.fallbacks` 生成的 DirectWrite fallback 只查系统集合（`generate_font_fallbacks`，`direct_write.rs:338`，`direct_write.rs:349` 用 `system_font_collection.GetFontSet()`），所以适配层不设 `Font.fallbacks`，不指望它承载打包字体；缺字由系统回退兜底（只承担最终兜底，不冒充主题角色）。
- **字体族查询**：`TextSystem::all_font_names()`（`text_system.rs:293`）在 Windows 上合并系统集合与自定义集合（`direct_write.rs:1099`）；适配层用它做 `family_available` 与 `shape` 的主字体族前置校验（不可用返回 `UiError`，不让 `resolve_font` panic）。`get_font_for_id`（`text_system.rs:338`）可取回已解析的 `Font`（族名与请求字重），用于测量报告与测试断言（打包字体作主字体、emoji run 实际按 400 塑形）。`add_fonts`（`direct_write.rs:300`）每次重建自定义集合，所以字体只在开窗前注册一次。
- **彩色 emoji 判定**：DirectWrite 的 `is_emoji = color_font && is_color_glyph(font_face, id, ...)`（`direct_write.rs:1511`）只对彩色字形（COLRv0，如 Twemoji Mozilla）为真；`Noto Emoji` 单色回退字形为假。因此 `emoji_glyph_count > 0` 可证明 Twemoji COLRv0 字形确实参与塑形并被标记为彩色。
- **缺字**：`.notdef` 的 `GlyphId(0)` 记为 `missing_glyph_count`；本轮测试场景全部为 0。
- **空行**：DirectWrite 在 `font_runs` 为空时返回空 `LineLayout`（`direct_write.rs:566-571`；`shape_line("", ...)` 安全，宽度/ascent/descent 为 0）。空行的 ascent/descent 用同一字体塑形一个空格探针行取得（与行布局同源）：`WindowTextSystem::descent`/`TextSystem::descent` 在 Windows 上返回负数（`FontMetrics::descent` 直接乘字体度量，`text_system.rs:1341`；DirectWrite `font_metrics` 的 `descent: -(Base.descent)`），符号与 `LineLayout.descent`（正数）相反，不能直接用于基线公式。
- **emoji 固定 400 字重**：M3 COLR 预检（`2026-12-26-emoji-colr-probe.md`）观察到 DirectWrite 对单字面彩色字体按请求字重模拟加粗导致发糊；适配层对 `TextRunSpec.emoji == true` 的 run 强制 `FontWeight(400)`，即使调用方传 600/700。emoji 呈现序列识别与 `font.emoji` 路由不由适配层做。
- **颜色**：`TextRun.color: Hsla` 是每个 run 的字形颜色；适配层在塑形时用 `RenderContext::color(run.color)`（合并颜色值层后经 `color::resolve` 返回 `Srgb`）再经 `paint::to_hsla` 转成 `Hsla` 写入 `TextRun`。`RenderContext::app_scale()` 把 dp 换为窗口逻辑像素（`font_size_px = font_size_dp × app_scale`、`line_height_px = line_height_dp × app_scale`），测量结果再除以 `app_scale` 回 dp；`UiScale` 变化时重新塑形，因此 100%/200% 的 dp 口径测量一致（实测宽差 < 0.01 dp、基线差 < 1e-4 dp，测试容差 0.5 / 0.05 dp）。
- **paint 阶段 API 选择**：使用 `gpui::canvas(prepaint, paint)`（`elements/canvas.rs`，实现 `Element + Styled`，可 `.absolute().left/top/w/h().overflow_hidden()`）。`paint` 闭包拿到元素在窗口坐标里的 `bounds.origin`，直接作为行盒左上角传给 `ShapedLine::paint`；无需写自定义 `Element`。`ShapedLine` 是 `Clone`，闭包捕获克隆的行副本与预计算的逻辑像素偏移，保证 `'static`。
- **未使用/未接入**：`shape_text`（带 GPUI 断行/回退，留给 typography 决定是否借用）；`TextLayout`/`StyledText` 元素（它们走 GPUI 自己的字体选择/回退/包裹策略，无法按我们的显式 run 计划与行高、基线、裁剪契约控制）；`TextRun` 没有 tracking 字段，字距调整留给 typography。

## 3. 内部接口与数据流

输入（`contract`，平台无关）：

```rust
pub(crate) struct ShapeRequest { pub(crate) lines: Vec<TextLineSpec>, pub(crate) font_size: f64, pub(crate) line_height: f64 }
pub(crate) struct TextLineSpec { pub(crate) runs: Vec<TextRunSpec> }
pub(crate) struct TextRunSpec { pub(crate) text: String, pub(crate) family: String, pub(crate) weight: u16, pub(crate) color: Token<Color>, pub(crate) emoji: bool }
pub(crate) struct TextNode { pub(crate) request: ShapeRequest, pub(crate) origin: Point, pub(crate) clip: Option<Rect> }
pub(crate) enum Node { Box(LaidOutBox), Text(TextNode) }
```

适配层（`adapter::text`，私有）：

```rust
impl<'a> TextShaper<'a> {
    pub(crate) fn from_window(window: &'a Window) -> Self;
    pub(crate) fn new(text_system: &'a WindowTextSystem) -> Self;
    pub(crate) fn shape(&self, request: &ShapeRequest, render: &RenderContext<'_>) -> Result<ShapedText, UiError>;
    pub(crate) fn font_names(&self) -> Vec<String>;
    pub(crate) fn family_available(&self, family: &str) -> bool;
    pub(crate) fn covers(&self, family: &str, weight: u16, ch: char) -> bool;
}
pub(crate) struct ShapedText { pub(crate) lines: Vec<ShapedLine>, pub(crate) info: ShapedTextInfo }
```

`TextShaper` 是一个不透明的 crate 私有句柄：它的名字和签名里没有 GPUI 类型，公共模块 `typography.rs` 可以把它写进 crate 私有函数签名而不违反 `tests/api_surface.rs` 的底座标识符守卫（`Window`/`Font` 等整词禁词不会出现）。适配器在渲染阶段构造它，再传给排版层的 plan/layout 函数；排版层根据 `family_available`/`covers` 选主字体、按脚本分段与 emoji 路由产出 `ShapeRequest`，然后调 `shape`。

数据流：`RootState`/`UiRoot.text`（`TextNode`，可重复塑形数据）→ `Render::render`（有 `&mut Window`）→ `TextShaper::from_window(window)` + `shape(&node.request, &render)` → `ShapedText`（`lines` 可绘制、`info` 测量）→ `paint::paint_text(&node, &shaped, &render)` 生成绝对定位 `canvas`（带可选裁剪 wrapper）追加到根 `Div`；同一帧把 `info` 存到 `UiRoot.last_text` 供测试读回。文本节点不存 GPUI 状态，主题/缩放/字体变化后每帧重新塑形自然更新。

测量规则（`ShapedTextInfo`）：`width_dp = max(各行 ShapedLine::width())`；`height_dp = 行数 × line_height_dp`（0 行时为 0）；`first_baseline_dp = (line_height - ascent - descent)/2 + ascent`（只对首行）；每行 `ascent_dp`/`descent_dp` 是参与基线计算的值（空行取探针行）；`glyph_count`/`missing_glyph_count`（GlyphId 0）/`emoji_glyph_count`（DirectWrite `is_emoji`）按 `ShapedRun` 分组并汇总。

校验（`validate_request`，不需要窗口，`testing::render_text_cases` 在开窗前先调一次；`UiRoot::set_text_state` 也会调）：字号/行高为有限正数；run 文本不含 `\n`/`\r`；`family` 非空白；`weight ∈ 1..=1000`。`shape` 还会在塑形前校验所有 run 的 `family` 都出现在 `all_font_names()` 里，否则返回带「第 i 行第 j 个 run」位置的 `UiError`（不会 panic、不会静默换系统字体）。

## 4. 与 typography 的集成状态与步骤

切出与提交时 main 上没有 `gelv/ui/src/typography.rs`（theme-font 任务尚未合入），所以本切片没有实现/调用任何 `Shaper` trait，也没有公开 `Text` 原语。适配层接口按「可被 typography 调用」设计；集成步骤：

1. typography 在 `src/typography.rs` 产出显式行计划：按脚本与字形覆盖在主题 `FontStack` 中定位**具体**主字体族（`sans-serif` 等通用别名不能作为 `family` 传入，`shape` 会报「字体族不可用」；可用 `TextShaper::family_available`/`covers` 判断），把 emoji 呈现序列（Emoji_Presentation、VS16、keycap、区域指示符对、肤色修饰、ZWJ）整体路由到 `font.emoji` 链并标 `emoji: true`；断行、对齐、截断、tracking 也在 typography 完成。
2. 适配器在渲染阶段（有窗口）构造 `TextShaper::from_window(window)` 传给排版层；排版层返回 `ShapeRequest`（或由它填 `TextNode`），适配层 `shape`，把 `ShapedText.info` 作为 Box 测量阶段的输入，`ShapedText.lines` 留给绘制。
3. 节点接入：`contract::Node::Text(TextNode)` 已存在；当前 `UiRoot` 通过独立 `text` 通道渲染（不进 Box 子项）。合并 Box 核心（`5e05563`，Box 核心已有公开 `LeafMeasure` 叶测量扩展点与 crate 私有 `ChildLayout`/`allocate_fill` 排布钩子）后，排版层可提供文本的 `LeafMeasure` 实现并把 `Node::Text` 放进 Box 的裁剪容器内继承祖先有效裁剪；当前 `TextNode.clip` 已实现与 Box 相同的物理像素吸附 + `overflow_hidden` 矩形裁剪。
4. 公开 `Text` 原语（`Token<TextStyle>` 入口、对齐/断行/截断、测量与绘制）在 `src/typography.rs` 落地；同步 `tests/api_surface.rs` 的 `PUBLIC_FILES`/`STYLE_SURFACE_FILES`、`lib.rs` 导出、README §11 与 compile-fail 样例。
5. 接入后的真实原语截图测试（中文/英文/数字/emoji 混排、light/dark、100%/200%）替换本切片的显式 run 夹具基线；当前 `tests/text_draw.rs` 的显式 run 夹具（每段 run 显式给 family/weight，emoji run 显式 `emoji: true`）只证明适配层能力，不代表排版层的路由结果。

## 5. 关键决定与限制

- **不自动断行/不自动选字体**：`shape` 只接受显式行与显式 run；行数、行高、换行、对齐、截断都属排版层。这样适配层不会与 typography 的断行/回退策略冲突，也避免 `shape_text` 引入 GPUI 自己的回退与包裹语义。
- **emoji 字重在适配层强制**：`TextRunSpec.emoji` 由排版层在路由 emoji 呈现序列后标记；适配层统一强制 400，避免调用方漏传。
- **打包字体只作主字体**：不设置 `Font.fallbacks`；缺字交给 GPUI/DirectWrite 系统回退兜底。若未来要验证「回退链中的打包字体」需改 GPUI 或按脚本分段（排版层职责）。
- **文本节点裁剪**：本轮 `TextNode` 不是 Box 子项，`clip: Option<Rect>` 是节点自身矩形裁剪（dp，窗口坐标；物理像素吸附后换算回逻辑像素）。它用与 Box 裁剪相同的 `overflow_hidden` 机制，因此后续放进 Box 裁剪容器时行为一致；`effective_clip`（祖先∩自身）随 Box 子项接入补齐。
- **文本绘制放在 paint 阶段的 `canvas` 里**：`ShapedLine::paint` 依赖 `window.paint_layer` 与 `debug_assert_paint`，不能在 render/prepaint 里调用；`canvas` 回调拿到窗口坐标的 `bounds.origin`，每行行盒顶部按 dp 位置吸附到物理像素网格（避免行距累计误差）。
- **字体查询接口当前无调用者**：`TextShaper::new`/`font_names`/`family_available`/`covers` 是给 typography 预留的接口（标了 `#[allow(dead_code)]` 并写清用途）；`shape` 自身用 `all_font_names()` 做族可用性校验。
- **已知未做（本切片）**：tracking；缺少指定字重时的最近字重告警（DirectWrite 选最近字面）；下划线/删除线/背景色 run；文本命中测试与 `index_for_position` 映射；bidi 显式控制；Box 测量/排布协议；`src/typography.rs` 与公开 `Text` 原语；字体覆盖表缓存（`covers` 每次解析字体并查 `typographic_bounds`，当前仅供排版层少量查询，未做批量缓存）。
- **一个显式观测**：`get_font_for_id` 对回退解析出的 FontId 可能返回 `None`（只对 Direct 缓存命中）；测量报告的 `family`/`weight` 因此是 `Option`，回退 run 显示 `None`。本切片测试场景所有主字体都命中打包字体（Direct），无回退 run。

## 6. 测试与证据（2026-12-26，本机 Windows 11、显示 125%、`system_scale=1.25`）

- `tests/text_shape.rs`（真实窗口 1 会话 6 用例 + 1 个不开窗的不变量测试）：全部通过。
  - 混排 light-100：5 行计划（英文/中文/数字/emoji 混排行、纯中文 500、等宽代码、空 run 行、零 run 行）；文本块宽 126.00 dp、高 110.00 dp、首行基线 16.77 dp、首行 15 字形（其中彩色 emoji 1）；解析出的 run 字体族/字重：Inter 400 与 500、Noto Sans SC 400/500、JetBrains Mono 400、Twemoji Mozilla 400（输入请求 600，被强制 400）；所有行/run 缺字数 0。
  - 同一文本 dark-200（UiScale 2.0）：宽 126.00 dp、首行基线与每行宽在容差内与 100% 一致；`emoji_glyph_count` 仍为 1。
  - 独立 emoji 用例「😀🚀」请求 700 字重：解析字重 400、彩色字形 ≥ 2、无缺字。
  - 空文本两行（空 run 行 + 零 run 行）：宽 0、高 44 dp、首行基线在 (0, 22) dp、字形/缺字 0；空 run 行 ascent>0 来自空格探针行，零 run 行 ascent/descent 为 0。
  - 零行请求：宽/高/基线 0。
  - 带 `clip=Rect(24,24,80,30)` 的用例：测量与无裁剪用例完全相等（裁剪只影响绘制）。
  - 不弹窗错误测试：run 含 `\n`、字重 0、字号 0 均在开窗前返回 `UiError`（含行号/run 序号）。
- `tests/text_errors.rs`（真实窗口 1 会话）：未知主字体族 `No Such Family` 返回 `UiError`（含「字体族不可用」「No Such Family」「第 0 行第 0 个 run」），不 panic、不静默换系统字体。
- `tests/text_draw.rs`（真实窗口 1 会话 5 用例：light/dark × 100%/200% 混排 + `light-100-clip`）：全部通过。混排三行（中文/英文/数字/emoji 的 `TEXT_PRIMARY` 行、`TEXT_SECONDARY` 行、等宽代码行）；墨迹像素 100%=3150、200%=9772（200% 明显更多）；首帧约 545 ms（debug 测试进程，不是性能数字）；每行最接近 token 色的墨迹像素在抗锯齿容差内且该行更接近自己的 token 色；第一行出现高饱和彩色像素（Twemoji 彩色 emoji）；裁剪用例矩形外 0 墨迹、矩形内 ≥50 墨迹且矩形内像素与未裁剪用例逐像素一致；未裁剪用例在裁剪矩形外有墨迹（对照）。
- 新基线：`tests/baselines/text/` 5 张 PNG（约 35–58 KB/张，1600×1000）+ `manifest.json` + `README.md`；更新后再次运行 `cargo test -p gelv-ui --test text_draw`（不设 `GELV_UPDATE_BASELINES`）逐像素零差异通过。
- 现有 Box 基线：`cargo test -p gelv-ui --test screenshots` 2/2 通过（16/16 PNG 与 16 份几何 JSON 未变）。
- API 封口：`cargo test -p gelv-ui --test api_surface` 5/5 通过（`testing.rs` 新增公开项无底座标识符、无裸 token 值类型；导出快照未变，因为新 API 都在既有 `testing` 模块内；没有新公开模块/文件）。
- 全量检查（worktree 根）：见 §7。

## 7. 合并与检查结果（worktree 根，Rust 1.101.0）

**分支提交（从旧到新，均在本分支 `task/m4-text-adapter`，main 未 push）：**

- `bb3ee4a` `feat(ui): 文本适配层——GPUI 塑形/测量/绘制、Node::Text 与打包字体查询`（实现、测试、基线、README、本记录）。
- `f042134` `docs(notes): 文本适配层记录补充合并 main 与合并后检查结果`。
- `7fe87d2` `Merge branch 'main' into task/m4-text-adapter`：main `8033b3b`（task/m4-motion 动效运行时 + `12ab31b` 计划文档）。唯一冲突在 `gelv/ui/README.md`（本分支插入新 §6「文本适配层」并把旧 §6–§11 顺延为 §7–§12；动效内容按旧编号写入）：以本分支编号为底，并入动效模块行、§8 时钟+运行器说明、§10 动效限制条目、§11 根重导出与 `pub mod motion` 行、§12 命令，动效内容无删减。`lib.rs`、`api_surface.rs`、`motion.rs`、`tests/motion.rs` 等自动合并。
- `c153cfd` `Merge branch 'main' into task/m4-text-adapter`：main `9da6251`（task/m4-metrics-color 颜色值层/度量重算）。冲突三处：`README.md`（并入 color 任务的标题/简介/§1/§2/§3/§4/§10/§11/§12 内容并保持本分支编号与文本 §6）、`contract/mod.rs`（保留 main 的 `color::resolve -> Srgb` 返回类型、`border_px`/`radius_px`/`UiScale` 委托与物理像素 API，叠加 `Node::Text` 与文本契约类型）、`adapter/paint.rs`（保留 main 的 `Srgb -> Hsla` `to_hsla` 与 Box 绘制，追加 `paint_text`；`to_hsla` 保持 `pub(crate)` 供 `text.rs` 取色）。`color.rs`、`metrics.rs`、`lib.rs`、`api_surface.rs`、`tests/color_blending.rs`、`tests/metrics_scale.rs` 自动合并。
- `23e354b` `Merge branch 'main' into task/m4-text-adapter`：main `5e05563`（task/m4-box Box 核心测量/排布/命中 + `9cf6c96` 组件 API 精确契约）。唯一冲突在 `README.md`：并入 Box 核心协议/API/LeafMeasure/ChildLayout/测试/限制与组件 API 契约相关内容（保持文本 §6 与顺延编号），并顺手修复 main 里三处 bullet 粘连缺换行；`contract/mod.rs` 因 Box 核心使 `LaidOutBox` 变大触发 `clippy::large_enum_variant`，把 `Node::Box(LaidOutBox)` 改为 `Node::Box(Box<LaidOutBox>)`（`Node::from_scene` 与注释同步）；`box_model.rs`、`lib.rs`、`api_surface.rs`、`compile_fail.rs`、`tests/ui/*`、`tests/box_core.rs` 自动合并。
- `bbcd188` `Merge branch 'main' into task/m4-text-adapter`：main `06083f4`（仅 `AGENTS.md`/`docs/roadmap.md`/`docs/todo.md` 计划文档更新，无冲突）；随后提交 `e2d63a0` 仅修正本记录文字，为最终 HEAD（`main` 是 HEAD 的祖先）。

**最终（`bbcd188`）复跑结果：**

- `cargo fmt --all -- --check` ✓
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` ✓
- `cargo test --workspace --locked` ✓：gelv-ui 单元 56（含本切片 `adapter::text` 4 个校验/字重单元测试、color/metrics/motion/box 单测）、`api_surface` 6（`PUBLIC_FILES` 已含 color.rs，`testing.rs` 仍在其中且新增文本测试 API 通过底座标识符/裸值类型扫描；导出快照不变）、`box_core` 10、`color_blending` 1、`compile_fail` 1（含 Box 核心新增的裸 min/max/margin/Fill 权重样例）、`input_script` 1、`metrics_scale` 5、`motion` 14、`public_api` 4、`screenshots` 2（16/16 Box 基线未变）、`text_draw` 1、`text_errors` 1、`text_shape` 2、doctest 3；gelv-token/gelv-theme 既有测试全部通过。
- `cargo deny check` ✓（advisories / bans / licenses / sources ok；无新增依赖）。
- 单独复跑 `cargo test -p gelv-ui --test text_draw`（不设 `GELV_UPDATE_BASELINES`）✓，文本基线逐像素零差异。
- `git diff --stat main..HEAD` 只包含本任务文件：`gelv/ui/src/adapter/text.rs`（新）、`adapter/{app,mod,paint,test_support}.rs`、`contract/mod.rs`、`testing.rs`、`tests/text_{shape,errors,draw}.rs`、`tests/baselines/text/**`、`gelv/ui/README.md`、`docs/notes/2026-12-26/2026-12-26-text-adapter.md`；main 是 HEAD 的祖先，未改根 Cargo.toml、Cargo.lock、box_model.rs、color.rs、metrics.rs、motion.rs、typography（main 上尚无该文件；m4-typography 工作树已在并行开发但截至合并时未合入 main）。

说明：合并期间有一次 `cargo test --workspace --locked` 在并发 cargo 进程争用指纹缓存时出现 `unicode_bidi`/`skrifa`/`imagesize`/`harfrust` 的 “required to be available in rlib format” 构建错误；未改任何代码，稍后重跑即全部通过，此后各次合并复跑均一次通过。
## 8. 遗留与后续任务

- 排版层 `src/typography.rs`（theme-font）：FontStack 分段主字体选择、emoji 呈现序列路由（含 Twemoji 缺键帽 `1️⃣` 回退 Noto Emoji）、断行/对齐/截断、`Token<TextStyle>` 解析成 `ShapeRequest`、tracking、字重缺失告警、公开 `Text` 原语、命中测试与测量协议。
- Box 核心/布局：把 `Text` 纳入 Box 子项（测量/排布/有效裁剪/命中），并给 `Node::Text` 提供来自 Box 树的 `origin`/`clip`（当前由测试夹具显式给）。
- 文本基线重建：typography 接入公共 `Text` 原语后用真实原语场景重建 `tests/baselines/text/` 并评审；本切片的显式 run 夹具基线可保留作适配层回归。
- 适配层可选增强：`covers` 的字体覆盖缓存、`TextShaper` 测量回调若排版层需要「先测量再布局」可复用 `shape` 的 `info`；如需 tracking 则要在 GPUI 之外做字形位置调整（或向 GPUI 上游提需求）。
