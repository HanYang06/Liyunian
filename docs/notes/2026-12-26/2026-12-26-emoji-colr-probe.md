# GPUI 0.3.0 下 COLR 彩色 emoji 实测记录（2026-12-26）

任务：M4 字体前置「GPUI 下 COLR 彩色 emoji 实测」（task-22，Timeline tree=tree-d6410adbbe657be9，tasks=m4-typography）。分支 `task/m4-emoji-font`，工作树 `D:/Project/Liyunian-worktrees/m4-emoji-font`，从 main `19acfbf` 切出。写作用域只有 `experiments/emoji-font/` 与 `docs/notes/`；没有改 `assets/fonts/`、`themes/`、`gelv/`、根 `Cargo.*` 或共享文档。实验工作区说明见 [experiments/emoji-font/README.md](../../../experiments/emoji-font/README.md)。

背景：M3 擂台与 GPUI 预检已经发现打包的 `NotoColorEmoji_WindowsCompatible.ttf`（CBDT/CBLC 位图 + 空 `glyf`）在 GPUI 0.3.0 下塑形有字形但页面上一个字形都画不出来（`font.emoji` 行墨迹为 0）。本任务实测上游 `Noto-COLRv1.ttf`（COLRv1）能否在 GPUI 0.3.0 / Windows / Rust 1.101.0 下画出彩色字形，并对照 Noto Emoji 单色回退与 COLRv0 替代方案。

## 1. 结论摘要

1. **Noto Color Emoji 的 COLRv1 版本（`Noto-COLRv1.ttf`，COLR version 1）在 GPUI 0.3.0 下同样画不出来，且没有任何墨迹。** 字体注册成功，13 个夹具中的 12 个 emoji 夹具在塑形时全部命中 `Noto Color Emoji` 的单个字形（ZWJ 序列已合成单字形）、无缺字、无 tofu，但每个字形的 `is_emoji` 都是 `false`。渲染因此走单色路径，而该字体的基字形 `glyf` 轮廓为空（`outlineContours=0`），`raster_bounds` 为空，`rasterize_glyph` 以 “glyph bounds are empty” 结束：`colr-fixtures` 的 12 个 emoji 行 ink 全为 0；`colr-sizes`（14/20/28/40px）的实心彩色像素（`flat_color_pixels`）全为 0，仅有行尾系统回退 `｜ ✓` 的墨迹。COLRv1 在 GPUI 0.3.0 上**不可用**。
2. **Noto Emoji 3.002 单色回退可用。** 13 个夹具全部有轮廓墨迹，`flat_color_pixels` 全为 0（单色，没有实心彩色块；ClearType 次像素抗锯齿会产生彩色边缘，但不构成实心色块）。`✓`（U+2713）不在 Noto Emoji 里，在本实验的 emoji-only 字体集合里塑形成 glyph 0 显示为一个小 tofu 方框；生产字体栈里 `✓` 由 Inter / Noto Sans SC / Noto Sans Math / Noto Sans Symbols 2 覆盖，不依赖 emoji 字体，因此这是实验字体集合的边界，不是产品会出现的 tofu（见 §6）。
3. **Twemoji Mozilla 0.7.0（COLR version 0）在 GPUI 0.3.0 下可以画彩色。** 12 个彩色 emoji 夹具中 11 个在 14/20/28/40px 全部有实心彩色墨迹、`is_emoji=true`（`flat_color_pixels` 每个夹具 113–392）；唯一空白的是键帽序列 `1️⃣`：DirectWrite 把它塑形成 2 个字形 `[6, 20]`、`is_emoji=false`，Twemoji 的 `ccmp` 键帽连字（`u31 + ufe0f + u20e3 -> u31_fe0f_20e3`）没有被应用，没有墨迹。纯文字 `✓` 在本实验里走系统回退为单色（Twemoji 也不含 U+2713）。
4. **推荐方案（详见 §7）**：短期 / 零新增资产用 Noto Emoji 单色保证有墨迹，把彩色 emoji 留待后续；若需要在 GPUI 0.3.0 下现在就有彩色 emoji，选 Twemoji Mozilla 0.7.0 作为 `font.emoji` 主字体，保留 Noto Emoji 单色作显式回退，并在 M4 排版层对 Twemoji 不支持的键帽与 Emoji 15.0+ 新字符做显式回退到 Noto Emoji。Twemoji 的许可为字体代码 Apache-2.0 + 图形 CC-BY 4.0（必须署名），体积 1.47 MB；覆盖率停留在 Emoji 14/15.1 代（抽样缺 Emoji 15.0 的 8/10、Emoji 16.0 的 8/8），这是取舍的关键。**`Noto-COLRv1.ttf` 不应加入 `assets/fonts/`**。
5. 额外发现：单个 400 字重的 emoji 字体在 GPUI/DirectWrite 下，请求 500 字重与 400 渲染完全相同，请求 600 时被略微加粗（Twemoji：ink 11,551 → 12,018，flat_color 7,662 → 7,941，行宽 593.95 → 594.77 逻辑 px；COLRv1 的 600 行只影响系统回退字形）。这与字体选型记录里“合成粗体默认不启用”冲突；M4 排版层应把 emoji 运行的字重固定为 400，或显式禁用模拟粗体（见 §5.5）。

## 2. 环境与版本

| 项 | 值 |
| --- | --- |
| 采集时间 | 2026-12-26T23:33:00+08:00（见 `evidence/analysis/environment.txt`） |
| OS | Microsoft Windows 11 专业版，version 10.0.26300，build 26300（注册表 ProductName 仍写 `Windows 10 Pro`，DisplayVersion `26H2`） |
| GPU / 驱动 | NVIDIA GeForce RTX 3050 Laptop GPU，驱动 32.0.16.1091 |
| 显示缩放 | 窗口 `scale_factor=1.25`（`Window::scale_factor()`，系统 125% 缩放） |
| Rust | rustc 1.101.0 (4fe83d837 2026-12-22)，cargo 1.101.0 (6b5fa4792 2026-12-16) |
| GPUI | gpui 0.3.0、gpui_platform 0.3.0、gpui_platform_windows 0.3.0、gpui_renderer_d3d11 0.3.0（Cargo.lock 锁定） |
| 其他 | image 0.25.10；serde_json 1.0.157；Python 3.12 + Pillow 12.3.0（用于像素分析）；fontTools 4.60.1（用于字体结构检查） |
| 渲染路径 | 真实 GPUI 窗口（`show: true`，`focus: false`）+ `Window::render_to_image()`（D3D11 staging readback）；每次运行短暂出现窗口 |

实验工作区：`experiments/emoji-font/`（自带 `[workspace]`，成员 `probe`；有自己的 `Cargo.lock` 与 `rust-toolchain.toml`）。`probe` 依赖 `gpui = "=0.3.0"` 与 `gpui_platform = "=0.3.0"`（都开 `test-support`，`render_to_image` 需要）、`anyhow`、`serde`、`serde_json`、`image`（仅 png）。首次构建需要联网补齐少数缓存中没有的 crate（如 `accesskit_consumer 0.38.0`），之后可用 `--offline`。

## 3. 字体下载与来源

### 3.1 Noto-COLRv1.ttf（官方 Noto Color Emoji COLRv1）

- 上游：`googlefonts/noto-emoji`，commit `3f09871afd5de7289104b2feb6192f5c196af32a`（2026-12-15 的 main；最新 release tag 为 `v2026-09-24-unicode18_0`）。
- 路径：`2D/fonts/Noto-COLRv1.ttf`；URL `https://github.com/googlefonts/noto-emoji/blob/3f09871afd5de7289104b2feb6192f5c196af32a/2D/fonts/Noto-COLRv1.ttf`。
- 落盘：`experiments/emoji-font/fonts/Noto-COLRv1.ttf`，5,038,236 字节，SHA-256 `b8e25ea68db82f9e4d0aee921f4420be2be39887bd5c893a2ad98710531f9d0c`，魔数 `00 01 00 00`，fontTools 可正常打开。
- 元数据：family `Noto Color Emoji`（name ID 16 不存在，ID 1 即家族名），subfamily Regular，weight 400，`OS/2.fsType=0`，Version 2.057 (`GOOG;noto-emoji:20260911…`)，42,330 字形，`cmap` 1,508 码位，表 `COLR`（version 1）、`CPAL`（1 palette / 6,396 entries）、`GSUB`、`glyf`、`vhea`/`vmtx` 等，不含 `CBDT`/`CBLC`/`SVG`。
- 夹具覆盖（fontTools）：`❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ❤` 都在 `cmap` 里，U+200D 与 U+20E3 在 `cmap` 里，U+FE0F 不在 `cmap`（正常）；`✓`（U+2713）不在 `cmap` 里。13 个夹具基字形的 `glyf` 轮廓全是 0 个轮廓、0 个坐标（COLRv1 靠 paint graph 上色，基字形没有单色轮廓）。
- 许可证：OFL-1.1；`fonts/Noto-COLRv1-LICENSE.txt`（上游 `2D/fonts/LICENSE`，从仓库 `assets/fonts/noto-color-emoji/LICENSE.txt` 复制，同一上游文件）与 `fonts/Noto-COLRv1-AUTHORS`（上游 `AUTHORS`）。字体元数据版权 `Copyright 2022 Google Inc.`。
- 下载过程：本机 `raw.githubusercontent.com` 连接重置、`github.com` 直连超时；最终经 jsDelivr 的 GitHub 镜像取得（`@main` / 完整 commit 的完整 GET 曾返回 63 字节 `Invalid URL` 文本；`-r 0-4095` 的 range 请求被服务端当作完整响应返回，得到 5,038,236 字节的完整 sfnt，再用魔数、SHA-256、fontTools 三重验证）。过程中曾得到错误文本文件，已丢弃，未进入仓库。

### 3.2 Twemoji.Mozilla.ttf（COLRv0 候选）

- 上游：`mozilla/twemoji-colr`，release `v0.7.0`（2022-10-28），asset `Twemoji.Mozilla.ttf`（asset id 82596825，1,474,284 字节）。
- URL：`https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf`。
- 落盘：`experiments/emoji-font/fonts/Twemoji.Mozilla.ttf`，1,474,284 字节，SHA-256 `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e`，魔数 `00 01 00 00`。
- 元数据：family `Twemoji Mozilla`，Regular，weight 400，`fsType=0`，Version 0.7.0，13,723 字形，`cmap` 1,418 码位，表 `COLR`（**version 0**，3,689 个 ColorLayers）、`CPAL`（1 palette / 1,063 entries）、`GSUB`（`ccmp` 键帽连字）、`glyf` 等。基字形 `glyf` 轮廓同样为空，颜色来自 COLRv0 图层。
- 许可证：`fonts/Twemoji-LICENSE.md`（上游 tag `v0.7.0` 的 `LICENSE.md`，经 jsDelivr 取得）：**代码**（Copyright 2016-2018 Mozilla Foundation）为 **Apache License 2.0**；**视觉设计**（来自 Twemoji 的 emoji 图形）为 **CC-BY 4.0**，要求署名、提供许可链接、指出是否修改，且不得暗示背书。字体本身不再声明 OFL。
- 下载过程：GitHub release 直连两次超时/连接重置（`api.github.com` 的 release 元数据可用，但下载 asset 挂起）；`gh-proxy.com` 代理成功（`https://gh-proxy.com/https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf`，约 73 KB/s，200/1,474,284 字节）。SHA-256 与第三方仓库 linebender/vello 记录的 v0.7.0 字体哈希 `6d90152e…` 一致。

### 3.3 Noto Emoji 单色对照

- 从仓库 `assets/fonts/noto-emoji/NotoEmoji-Regular.ttf` 与 `OFL.txt` 原样复制到 `experiments/emoji-font/fonts/NotoEmoji-Regular.ttf`、`NotoEmoji-OFL.txt`；字体 886,936 字节，SHA-256 `718c47311ed78027e8b60c1fc3469010002abd713d7333ca4c264fd1fae0ce1d`，Version 3.002，OFL-1.1。

三者都不是本次任务加到 `assets/fonts/` 的资产；实验结束后 `assets/fonts/`、`themes/` 没有改动。

## 4. 探针设计与复现

`experiments/emoji-font/probe/src/main.rs`：每次运行渲染一个场景的最小 GPUI 视图（纯白背景 `#FFFFFF`、文本色 `#111827`、上内距 24、行间距 12、行高 = 字号 × 1.4，逻辑像素），调用 `TextSystem::add_fonts` 注册 `Noto-COLRv1.ttf`、`NotoEmoji-Regular.ttf`、`Twemoji.Mozilla.ttf`（进程内注册，不装系统），等 8 帧后用 `shape_line` 对每行塑形并记录实际命中的家族、字形 id、`is_emoji`、`tofu` 计数，再等 2 帧用 `Window::render_to_image()` 截图，写出 PNG 与元数据 JSON。

运行命令（在 `experiments/emoji-font/` 下）：

```powershell
cargo build --bin emoji-colr-probe
pwsh -NoProfile -File scripts/run-probe.ps1 -Python <python-with-pillow>
python scripts/make_compare.py
```

`scripts/run-probe.ps1` 跑 8 个场景（`colr-fixtures`、`mono-fixtures`、`colr-sizes`、`mono-sizes`、`colr-weights`、`twemoji-fixtures`、`twemoji-sizes`、`twemoji-weights`），每个场景后再运行 `scripts/analyze_emoji_pixels.py`。本次一次完整运行的日志在 `evidence/logs/run-probe.log`，8 个场景全部离开码 0。

像素判定口径（详见 `scripts/analyze_emoji_pixels.py` 头部注释）：

- 行位置按固定布局公式换算成物理像素区间（`scale_factor=1.25`），空白行也能对应到夹具；同时记录连续墨迹带和越界扫描线数做交叉核对。本次所有场景 `ink_scanlines_outside_row_boxes=0`。
- `ink_pixels`：与背景任一通道差 > 12。
- `chromatic_pixels`：ink 且 RGB 最大最小通道差 > 32。**单色字形的 ClearType 次像素抗锯齿会大量产生这种像素，不能单独当作彩色 emoji 的证据**。
- `flat_color_pixels`（判定彩色字形）：chromatic 且色差 > 40，且 8 邻域至少 6 个邻居是相近色（每通道差 ≤ 40）；`>= 20` 记为 `has_solid_color_ink`。实测单色/空行的 `flat_color_pixels` 全为 0，Twemoji 的每个彩色夹具为 113–392。

## 5. 逐项实测结果

### 5.1 逐夹具：COLRv1 / Twemoji COLRv0 / Noto Emoji 单色（20px，400 字重）

列依次为：20px 单行夹具、COLRv1 主字体（`Noto Color Emoji`）的 ink / `is_emoji`、Twemoji COLRv0 的 ink / `flat_color` / `is_emoji`、Noto Emoji 单色的 ink / `flat_color` / glyph。数据来自 `colr-fixtures-pixels.json`、`twemoji-fixtures-pixels.json`、`mono-fixtures-pixels.json` 与对应元数据。

| 夹具 | COLRv1 ink | COLRv1 is_emoji | Twemoji ink | Twemoji flat_color | Twemoji is_emoji | Noto Emoji ink | Noto Emoji flat_color |
| --- | ---: | --- | ---: | ---: | --- | ---: | ---: |
| ❤️ | 0 | false | 444 | 338 | true | 460 | 0 |
| ⚠️ | 0 | false | 361 | 181 | true | 235 | 0 |
| ☀️ | 0 | false | 296 | 113 | true | 268 | 0 |
| 1️⃣ | 0 | false | **0** | **0** | false, false | 386 | 0 |
| 🇨🇳 | 0 | false | 471 | 311 | true | 292 | 0 |
| 👍🏽 | 0 | false | 408 | 295 | true | 253 | 0 |
| 👨‍👩‍👧‍👦 | 0 | false | 607 | 204 | true | 347 | 0 |
| 🧑‍💻 | 0 | false | 454 | 140 | true | 450 | 0 |
| ⭐ | 0 | false | 293 | 168 | true | 201 | 0 |
| ✅ | 0 | false | 576 | 392 | true | 662 | 0 |
| ❌ | 0 | false | 273 | 117 | true | 354 | 0 |
| ✓ | 71（系统回退） | false | 71（系统回退） | 0 | false | 97（glyph 0 tofu） | 0 |
| ❤ | 0 | false | 444 | 338 | true | 460 | 0 |

补充：

- COLRv1 的 12 个 emoji 夹具塑形家族全是 `Noto Color Emoji`、glyph id 依次为 `3740, 3646, 3588, 20, 3811, 597, 923, 3087, 3756, 3695, 3733, 3740`（`❤️`/`❤` 同 glyph），`tofu_glyphs=0`、`is_emoji=false`。其中 `1️⃣` 塑形为单字形 gid 20（字形名 `one`），`👨‍👩‍👧‍👦` 为单字形 gid 923，`🧑‍💻` 为 gid 3087。
- Twemoji 的 11 个彩色夹具 `is_emoji=true`，glyph id 依次为 `167, 111, 58, 1830, 5137, 6000, 11735, 181, 142, 160, 167`。`1️⃣` 是 `[6, 20]` 两个字形、`is_emoji=[false,false]`、ink 0；`✓` 塑形到一个未知系统家族（gid 16272，本探针没有注册任何文字字体，`<unknown>` 即不在自定义集合里的系统字体），只有单色轮廓与 ClearType 彩色边缘（flat_color=0）。
- Noto Emoji 的 13 行 ink 全部 > 0，但 `flat_color=0`；`✓` 是 glyph id 0（tofu 方框，截图第 12 行可见小矩形）；它与 `｜`（全角竖线）都不在 Noto Emoji 的 cmap 里。
- 并排对照图：`experiments/emoji-font/evidence/screenshots/compare-fixtures.png`（从左到右：COLRv1 空白 / Twemoji COLRv0 彩色 / Noto Emoji 单色轮廓）。

### 5.2 多种字号（14 / 20 / 28 / 40 逻辑 px，整行夹具）

| 场景 | 字号 | ink | flat_color | 说明 |
| --- | ---: | ---: | ---: | --- |
| `colr-sizes`（COLRv1） | 14 / 20 / 28 / 40 | 101 / 155 / 273 / 499 | 0 / 0 / 0 / 0 | 每行墨迹的 x 起点为 517 / 726 / 1004 / 1422，只在行尾 `｜ ✓`（系统回退）；emoji 部分空白；全部 `is_emoji=false`、`tofu=0` |
| `twemoji-sizes`（COLRv0） | 14 / 20 / 28 / 40 | 2396 / 4812 / 8983 / 17863 | 1180 / 2597 / 5637 / 12613 | 四个字号全部有实心彩色墨迹（整行中的键帽 `1️⃣` 仍空白）；bbox 从 x=30 开始 |
| `mono-sizes`（Noto Emoji） | 20 / 40 | 4548 / 14411 | 0 / 0 | 单色轮廓；每行 `tofu=2`（`｜` 与 `✓` 不在字体里） |

截图：`evidence/screenshots/colr-sizes.png`（只有行尾 `｜ ✓` 可见）、`twemoji-sizes.png`（四行彩色 emoji，键帽位置为间隙）、`mono-sizes.png`（四行轮廓与 tofu 方框）、各自的 `*-zoom.png`。

`colr-sizes` 行尾的 `｜`、`✓` 与 `twemoji-sizes`/`mono-sizes` 里的 `｜`、`✓` 之所以走系统字体，是因为本探针只注册了三个 emoji 字体；生产字体栈里 `｜`（U+FF5C）由 Noto Sans SC 覆盖、`✓` 由 Inter / Noto Sans SC / Noto Sans Math 覆盖。

### 5.3 字重（32px 整行夹具，400 / 500 / 600）

| 场景 | 字重 | ink | flat_color | 行宽（逻辑 px） | 说明 |
| --- | ---: | ---: | ---: | ---: | --- |
| `twemoji-weights` | 400 | 11551 | 7662 | 593.95 | 彩色 |
| `twemoji-weights` | 500 | 11551 | 7662 | 593.95 | 与 400 逐像素统计完全相同 |
| `twemoji-weights` | 600 | 12018 | 7941 | 594.77 | 比 400 略粗、行宽 +0.82，bbox 右边界 772 → 774 |
| `colr-weights` | 400 / 500 / 600 | 332 / 332 / 419 | 0 / 0 / 0 | 1060.09 / 1060.09 / 1060.09 | 只有系统回退的 `｜ ✓` 有墨迹；600 行墨迹更多来自回退字形的模拟加粗，emoji 仍为空白 |

解读：Twemoji 只有 Regular 一个 face，DirectWrite/GPUI 在 600 下对单字重字体做了视觉上的加粗（很可能是字体模拟 / bold simulation），500 则没有变化。字体选型记录规定“合成粗体默认不启用”，所以 M4 排版层把 emoji 呈现序列路由到 `font.emoji` 时，应使用 400 字重（`TextRun` 的 font.weight = 400），而不是沿用围绕角色的 600。

### 5.4 截图与元数据清单

| 场景 | 截图 | 元数据 | 像素分析 |
| --- | --- | --- | --- |
| colr-fixtures | `evidence/screenshots/colr-fixtures.png`（+zoom） | `evidence/analysis/colr-fixtures.json` | `evidence/analysis/colr-fixtures-pixels.json` |
| mono-fixtures | `evidence/screenshots/mono-fixtures.png`（+zoom） | `evidence/analysis/mono-fixtures.json` | `evidence/analysis/mono-fixtures-pixels.json` |
| colr-sizes | `evidence/screenshots/colr-sizes.png`（+zoom） | `evidence/analysis/colr-sizes.json` | `evidence/analysis/colr-sizes-pixels.json` |
| mono-sizes | `evidence/screenshots/mono-sizes.png`（+zoom） | `evidence/analysis/mono-sizes.json` | `evidence/analysis/mono-sizes-pixels.json` |
| colr-weights | `evidence/screenshots/colr-weights.png`（+zoom） | `evidence/analysis/colr-weights.json` | `evidence/analysis/colr-weights-pixels.json` |
| twemoji-fixtures | `evidence/screenshots/twemoji-fixtures.png`（+zoom） | `evidence/analysis/twemoji-fixtures.json` | `evidence/analysis/twemoji-fixtures-pixels.json` |
| twemoji-sizes | `evidence/screenshots/twemoji-sizes.png`（+zoom） | `evidence/analysis/twemoji-sizes.json` | `evidence/analysis/twemoji-sizes-pixels.json` |
| twemoji-weights | `evidence/screenshots/twemoji-weights.png`（+zoom） | `evidence/analysis/twemoji-weights.json` | `evidence/analysis/twemoji-weights-pixels.json` |
| 对照图 | `evidence/screenshots/compare-fixtures.png` | — | — |

所有元数据里 `noto_font_names_visible` 均包含 `Noto Color Emoji`、`Noto Emoji`（以及系统安装的 `Noto Sans SC`、`Noto Serif SC`），窗口 `scale_factor` 为 1.25；图片尺寸为逻辑尺寸 × 1.25（例如 1000×660 → 1250×825，1400×420 → 1750×525）。

### 5.5 根因：GPUI 0.3.0 的 DirectWrite 彩色路径

源码位置见 `evidence/analysis/source-audit.md`（本机 Cargo 缓存 `gpui_platform_windows-0.3.0/src/direct_write.rs`，Apache-2.0）：

- `DirectWriteTextSystem` 使用 `IDWriteFactory5`（57/87/120 行）。
- 塑形为每个字形设置 `is_emoji = color_font && is_color_glyph(font_face, id, factory)`（1470、1511–1512 行）；`is_color_glyph` 用 `IDWriteFactory5::TranslateColorGlyphRun` 请求 `DWRITE_GLYPH_IMAGE_FORMATS_COLR | SVG | PNG | JPEG | PREMULTIPLIED_B8G8R8A8`，以 `.is_ok()` 判定（1877–1911 行）。
- 渲染：`color_layers`（797–849 行）调用 `TranslateColorGlyphRun(..., DWRITE_GLYPH_IMAGE_FORMATS_COLR, ...)`，并只保留 `image_format == DWRITE_GLYPH_IMAGE_FORMATS_COLR` 的 run；`raster_bounds`（855–894 行）只在 `is_emoji` 为真时尝试彩色层，层为空就回退到单色 `glyph_analysis`；`rasterize_glyph`（909–935 行）在 bounds 为空时 `bail!("glyph bounds are empty")`，`rasterize_color`（1007–1010 行）在层为空时 `ensure!` 失败。
- 对 `Noto-COLRv1.ttf`：实测 12 个 emoji 夹具塑形正常、无 tofu，但所有字形 `is_emoji=false`。这说明 GPUI 的颜色字形判定（`is_color_glyph`）没有把 COLRv1 字形识别为彩色字形；基字形 `glyf` 轮廓为空，于是渲染在 bounds 为空处结束，页面上 0 墨迹。即使 `is_emoji` 被置真，`color_layers` 也只调用同一个旧接口并只接受 `DWRITE_GLYPH_IMAGE_FORMATS_COLR`，不会绘制 COLRv1 paint graph。
- 微软文档：COLRv1 的彩色字形枚举由 `IDWriteFactory8::TranslateColorGlyphRun`（`dwrite_3.h`，Windows App SDK 1.2+，Windows 10 1809+）提供。参考：https://learn.microsoft.com/en-us/windows/windows-app-sdk/api/win32/dwrite_3/nf-dwrite_3-idwritefactory8-translatecolorglyphrun 。GPUI 0.3.0 没有走这个接口。
- 对 Twemoji COLRv0：`is_emoji=true`（`is_color_glyph` 成功），`color_layers` 取得 COLR 图层并绘制，说明 GPUI 的 COLRv0 路径可用；因此结论不是 “GPUI 不能画 COLR”，而是 “GPUI 0.3.0 只支持 COLRv0（以及它过滤掉的其它格式），不支持 COLRv1”。
- 单色字形的彩色叠加来自 `rasterize_monochrome` 的 `DWRITE_TEXTURE_CLEARTYPE_3x1` 次像素抗锯齿（约 1040 行起），不是彩色 emoji。

## 6. 覆盖率与许可 / 体积取舍

### 6.1 覆盖

fontTools 读取 `cmap` 得到的对比（同一次运行，脚本逻辑记录在 README，数值为 2026-12-26 实测）：

| 字体 | cmap 码位 | Emoji 14 抽样（10） | Emoji 15.0 抽样（10） | Emoji 15.1 抽样（4） | Emoji 16.0 抽样（8） | 夹具基码点（13） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Noto-COLRv1 2.057 | 1,508 | 0 缺 | 0 缺 | 0 缺 | 0 缺 | 0 缺 |
| Noto Color Emoji CBDT 2.057（当前打包） | 1,510 | 0 缺 | 0 缺 | 0 缺 | 0 缺 | 0 缺 |
| Noto Emoji 3.002（单色） | 1,489 | 0 缺 | 0 缺 | 0 缺 | 7 缺（U+1FA89, 1FA8A, 1FA8E, 1FA8F, 1FABE, 1FADC, 1FAE9） | 0 缺 |
| Twemoji Mozilla 0.7.0 | 1,418 | 0 缺 | 8 缺（U+1FA75, 1FA76, 1FA77, 1FA87, 1FA88, 1FAE8, 1FAF7, 1FAF8） | 0 缺 | 8 缺（全部） | 0 缺 |

（抽样是每组 emoji 基码点的子集，不是全量 Unicode 证明。Twemoji v0.7.0 发布于 2022-10，大致对应 Emoji 14 代；U+2713 ✓ 不是 emoji 基码点，三者都不含它。）

### 6.2 许可

- **Noto-COLRv1 / Noto Color Emoji / Noto Emoji**：OFL-1.1（`fsType=0`），与现有 `assets/fonts/` 的许可口径一致，随附 OFL 文本与版权即可；不要求署名到 CC-BY 那种程度。
- **Twemoji Mozilla 0.7.0**：字体构建代码 Apache-2.0（Copyright 2016-2018 Mozilla Foundation）；Twemoji 图形为 **CC-BY 4.0**，使用时必须给出适当署名（如 “Emoji artwork from Twemoji, © Twitter/X, licensed under CC-BY 4.0”）、提供许可链接、注明是否有修改；不得暗示背书。不需要把应用本身开源或采用相同许可，但发布包要在“关于/许可”或等价位置包含署名与许可文本（`Twemoji-LICENSE.md`）。对本项目是可接受的，但比 OFL 多一项归属义务，需要 lead 确认。

### 6.3 体积

| 字体 | 字节 | 相对当前 CBDT Noto Color Emoji（10,739,048 B） |
| --- | ---: | --- |
| Noto COLRv1 | 5,038,236 | 约 −5.70 MB（但 GPUI 0.3.0 下不可用） |
| Twemoji Mozilla 0.7.0 | 1,474,284 | 约 −9.26 MB（可替代）；若保留 CBDT 则为 +1.47 MB |
| Noto Emoji 单色（已在 assets） | 886,936 | 不变 |
| 当前 CBDT Noto Color Emoji | 10,739,048 | — |

## 7. 推荐方案

### 7.1 明确结论

- **不要把 `Noto-COLRv1.ttf` 加入 `assets/fonts/`，也不要把 `font.emoji` 主字体换成它。** 它在 GPUI 0.3.0 下与现有 CBDT 版本一样无墨迹，且体积多 5 MB。COLRv1 在 GPUI 0.3.0 不可用是底座限制：需要 GPUI 改走 `IDWriteFactory8::TranslateColorGlyphRun` / DWriteCore 的 COLRv1 paint API，或在适配层自行解析 COLRv1 paint graph 并栅格化；这超出 M4 字体前置任务。
- **单色兜底优先**：在 GPUI 0.3.0 下保证 emoji 有墨迹的最小改动是让 `font.emoji` 的有效主字体为 **Noto Emoji 3.002**（已在 `assets/fonts/noto-emoji/`，OFL-1.1，886,936 B），即 `font.emoji` 链以 `["Noto Emoji", ...]` 开头（或保留现有链但 M4 排版层在 GPUI 路线把运行路由到 Noto Emoji，不把 `Noto Color Emoji` 当主字体）。这样 emoji 呈单色轮廓，不是缺字方框，且无需新增字体与许可义务。
- **彩色选项（可选，交 lead/产品决定）**：如果 M4 阶段就希望 GPUI 下有彩色 emoji，用 **Twemoji Mozilla 0.7.0（COLRv0）** 作 `font.emoji` 主字体，并接受：1.47 MB 体积、CC-BY 4.0 署名义务、覆盖率停在 Emoji 14/15.1 代、键帽 `1️⃣` 在 DirectWrite 下空白（需要排版层对键帽显式回退到 Noto Emoji 单色）。
- **M3 结论中“CBDT 不绘制”的结论仍然成立**；本实验把可选范围缩小为：GPUI 0.3.0 能用的彩色格式只有 COLRv0（当前字体集合里只有 Twemoji Mozilla 可作候选），COLRv1 与 CBDT 都不可用。

### 7.2 若选 Twemoji：精确的资产与主题更新建议（供后续任务，不在本任务执行）

1. 新增 `assets/fonts/twemoji-mozilla/Twemoji.Mozilla.ttf`（1,474,284 B，SHA-256 `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e`）与 `LICENSE.md`（SHA-256 `64419edc28e9163204c3be73f835a8dfc34cd6c9b8f7d067bb685f119f839a99`）。来源：`https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf`、`https://github.com/mozilla/twemoji-colr/blob/v0.7.0/LICENSE.md`。
2. `themes/base.css` 的 `font.emoji` 首项从 `"Noto Color Emoji"` 改为 `"Twemoji Mozilla"`，第二项保留 `"Noto Emoji"`（单色回退）；其余符号/数学/中文回退不动。`font.ui`/`font.mono` 中的 `"Noto Color Emoji"` 项对 GPUI 无效，可保留（用于其它平台/未来）或在纯 GPUI 资产中移除；若保留现有 CBDT 字体，需要接受 10.74 MB 的“当前不可用”体积。
3. `assets/fonts/README.md` 与 `docs/notes/2026-12-26/2026-12-26-font-selection.md` 的字体清单、许可结论与体积同步更新：新增 Twemoji 的 CC-BY 4.0 署名要求、`font.emoji` 链、SHA-256 与版本；若移除 `noto-color-emoji/`（10,739,048 B）+ 它的 LICENSE/AUTHORS，资产净减少约 9.26 MB；是否移除 CBDT 取决于是否还要为非 GPUI 渲染路径保留。
4. M4 排版层（`gelv/ui` 的排版/字体注册表）需要显式策略（GPUI 自定义字体不能作回退，`generate_font_fallbacks` 只查系统集合，所以不能依赖 FontStack 后半段自动生效）：
   - 把 Emoji 呈现序列路由到 `font.emoji` 的有效主字体，字重固定 400（避免 DirectWrite 对单字面模拟粗体，见 §5.3）。
   - `1️⃣` 等键帽序列（base + U+FE0F + U+20E3）在 Twemoji 下无墨迹：排版层检测键帽簇并改选 `Noto Emoji`（单色），或交给后续 COLRv0 更新的字体；必须写进回归夹具。
   - Twemoji 不含的 emoji（抽样：Emoji 15.0 的 8/10 与 Emoji 16.0 的 8/8）按“字形是否存在于字体 cmap”做簇级回退到 `Noto Emoji`；不能只靠系统回退（不同机器结果不同）。
   - `✓`、`❤` 等文字呈现或文本符号：`✓` 由 Inter/Noto Sans SC/Noto Sans Math/Symbols 2 负责；`❤`（U+2764，无 VS16）在 emoji 路由下由 Twemoji 画成彩色心形，符合当前“emoji 呈现优先”的方向；纯文字 `✓` 不得路由到 emoji 字体。
5. 许可合规：应用“关于/许可”页与发布包包含 `Twemoji-LICENSE.md`、CC-BY 4.0 署名文本（含 Twemoji 与 Twitter/X 的归属、许可链接、未修改声明），并在 `assets/fonts/README.md` 记录。
6. 回归测试：把本实验的 13 个夹具（至少 `❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ✓ ❤`）加入排版截图/测量夹具；期望：除 `1️⃣` 回退单色外全部彩色；`✓` 走文字字体；字重 600 的角色里 emoji 仍用 400 字重。

### 7.3 若选择“彩色留待后续”

- 本任务不改 `assets/fonts/`；下一项把 `font.emoji` 有效主字体切到 Noto Emoji（或在 M4 排版层把 emoji 运行指向 Noto Emoji）以消除 GPUI 下的空白 emoji；保留 CBDT `Noto Color Emoji` 文件与否由 lead 决定（GPUI 0.3.0 不使用，但在其它渲染器/未来升级中仍可能有用）。
- 把“GPUI 0.3.0 只支持 COLRv0、不支持 COLRv1/CBDT”记入 M4 排版事实与设计文档更新（若设计说彩色 emoji 是必须，需先改设计或接受升级 GPUI / 适配 DWriteCore 的成本）。

## 8. 风险与未验证项

- 只在本机（Windows 11 26300、RTX 3050、125% 缩放、D3D11）验证；未覆盖其它 Windows 版本（Windows 10 的 DirectWrite 版本差异可能让 COLRv0 也不可用；目标平台 Windows 11 优先，Windows 10 需要另测）、其它 GPU/驱动、软件渲染或其它后端。
- 窗口缩放只测了系统 125% 与逻辑字号 14/20/28/40；没有切换系统 DPI（125/150/200）重跑；字号变化已覆盖 raster 路径，DPI 下的 COLRv0 缩放应由 M4 截图环境再验。
- 未测试 IME、无边框窗口、窗口跨显示器拖动、release 构建；结论是“能画出彩色墨迹”的能力判断，不是性能/确定性测量。
- Twemoji 的键帽空白是 DirectWrite 塑形行为（`1️⃣` 没触发 `ccmp`）；是否可用加粗/特殊写法绕过、或在其它 shaper 下不同，未验证。
- Twemoji 覆盖抽样只测了 4 组共 32 个基码点；完整覆盖以字体 cmap 与后续 emoji 版本为准。
- Noto-COLRv1 的 `is_emoji=false` 实测明确；但 `is_color_glyph` 内到底是 `IsColorFont()` 为假还是 `TranslateColorGlyphRun` 返回错误，没有单独拆分验证——两者都在 GPUI 0.3.0 的颜色判定里，结论（GPUI 0.3.0 不识别/不绘制 COLRv1 字形）不依赖这个区分。
- 本实验没有改任何生产代码、主题或资产；后续把 Twemoji 或 Noto Emoji 主字体切换落进 `assets/fonts/`、`themes/base.css`、字体注册表与排版层需要各自的正常任务与验收。

## 9. 复现命令与环境产物

```powershell
cd D:/Project/Liyunian-worktrees/m4-emoji-font/experiments/emoji-font
cargo build --bin emoji-colr-probe                       # 首次可去掉 --offline；本次首次构建联网补齐了少数 crate
pwsh -NoProfile -File scripts/run-probe.ps1 -Python <python-with-pillow>
& <python-with-pillow> scripts/make_compare.py
```

- 本次实际使用的 Python 为 DSH 自带 Python 3.12（Pillow 12.3.0）；`run-probe.ps1` 默认 `python`，本机 PATH 上的 `python` 是商店存根，所以显式传 `-Python`。
- 8 个场景全部离开码 0；一次完整运行日志：`evidence/logs/run-probe.log`；构建日志：`evidence/logs/build.log`。
- 字体哈希、许可文件哈希见 `experiments/emoji-font/README.md`；源码审计见 `evidence/analysis/source-audit.md`；环境见 `evidence/analysis/environment.txt`。
