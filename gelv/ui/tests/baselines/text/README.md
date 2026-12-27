# 文本基线（`tests/baselines/text/`）

由排版集成任务（task-37）重建：场景由公开 `Text` 原语驱动，经排版核心（`layout_text` + GPUI `TextShaper`）得到 `TextLayout`，再由 `TextNode::from_layout` 映射为 `Node::Text` 逐簇绘制。本目录与 Box 基线（`../screenshots/`、`../geometry/`）、抬升基线（`../elevation/`）分开，16 张 Box 与 16 张抬升基线不受影响。

- **用例（5 张 PNG，1600×1000 物理像素）：** `light-100`、`light-200`、`dark-100`、`dark-200`（light/dark × 100%/200% 有效 UiScale 的完整排版样本）与 `light-100-tracking`（同一主题把 `type.*.tracking` 覆写为 1.5dp 后重画 4 项对比文本）。
- **主样本（33 个文本项，画布 `BG_CANVAS` + 两个 `ACCENT_DEFAULT` 色块）：**
  - 标题 `Text::heading("格律 Typography 2026")`（520dp 宽，Start）；正文混排 + 全角标点（Secondary）；Word 换行段落（中英数字混排，340dp）；长中文 Word 换行（340dp，多行）；长 URL `TextWrap::Anywhere`（200dp）；
  - `max_lines(2) + Ellipsis`（180dp）；`NoWrap + Clip` 加 `Rect(450,250,120,22)dp` 矩形裁剪（行宽超预算、在矩形处裁掉）；`NoWrap + max_lines(1) + Ellipsis`（120dp）；
  - `Start/Center/End` 对齐（NoWrap，对齐参考宽度 = max_width 200dp；Center/Danger、End/Muted、Start/Primary）；`max_lines(1)` 不追加省略号（Clip）的 260dp 长中文；tracking 对比文本 `Tracking 理与念 12345`（NoWrap，400dp）；
  - 四种 tone 标签（Primary/Secondary/Muted/Disabled，`Text::label`）；两个 `ACCENT_DEFAULT` 色块上的 `OnAccent` 与 `Inverse` 文本；
  - 13 个 emoji 夹具（`❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ✓ ❤`）：除 `1️⃣`（Twemoji 缺 keycap 连字，回退 Noto Emoji 单色）、`✓`、`❤`（默认文字呈现）外均走 Twemoji 彩色；
  - 空串 `Text::body("")`（0 行、0×0、无墨迹）。
  文本项的参数只有公开 `Text` 的语义构造器与 `tone/align/wrap/max_lines/overflow`，字号/行高/字重/字体族来自真实 `themes/` 与 `assets/fonts/`；不再有手写的 run 夹具或裸样式。
- **tracking 用例（4 项）：** `Tracking 理与念 12345`（body 14/22）、`格律 Tracking 2026`（heading 22/32）、`Center 居中`（Danger）、`End 右对齐`（Muted），坐标 (16,16)/(16,56)/(16,104)/(16,140)dp；与主样本的 tracking 文本比对墨迹宽度（普通 147px → tracking 173px，+26px）。
- **运行与更新：** `cargo test -p gelv-ui --test text_draw`；更新 `$env:GELV_UPDATE_BASELINES = 1; cargo test -p gelv-ui --test text_draw`（需逐张打开 PNG 审阅差异原因；文本基线更新与 Box `GELV_UPDATE_BASELINES` 同开关但目录分开）。
- **口径：** 同机同配置逐字节零容差（`diff_pixels = 0` 且尺寸一致）。除 PNG 基线外，测试对每个文本项断言：行宽预算（`NoWrap + Clip` 除外）、尺寸/内容宽/首行基线/对齐偏移、区域内有墨迹、tone 颜色（最近墨迹像素与主题 `color.text.*` 抗锯齿容差）、emoji 有墨迹/无缺字/期望族与字重、彩色项出现高饱和像素、单色项以 `emoji_glyph_count == 0` + 有墨迹验证（DirectWrite 子像素抗锯齿会让单色墨迹边缘带少量彩色条纹）、Ellipsis 末行以 U+2026 收尾且省略号计入行宽、Center/End 墨迹落点、Clip 矩形外右侧无墨迹且内容宽超预算、空串无墨迹；100%/200% 的 dp 尺寸/内容宽/首行基线/行文本/字体计划/诊断/塑形请求序列一致。
- **失败产物：** `target/gelv-ui-failures/text-<case>/{actual.png,diff.png,report.txt}`（差异像素亮红、相同像素黑）。
- **manifest.json：** 记录 runner（窗口 `scale_factor`）、逻辑视口、profile、UiScale、字体与场景说明（随 `GELV_UPDATE_BASELINES` 生成）。
- **历史：** 本目录原为文本适配层切片（task-29）的显式 `ShapeRequest` 夹具基线（`light-100`、`light-200`、`dark-100`、`dark-200`、`light-100-clip`）；排版集成后用公开 `Text` 场景的 5 张基线（含 `light-100-tracking`）替换，旧 `light-100-clip.png` 已删除。过程见 `docs/notes/2026-12-27-typography-integration.md`。
