# GPUI 0.3.0 COLR 彩色 emoji 实测实验工作区

本目录是 M4 字体前置任务（task-22，Timeline tree=tree-d6410adbbe657be9，tasks=m4-typography）的一次性实验工作区，只回答一个问题：**GPUI 0.3.0 在 Windows 下能否用 COLR 彩色 emoji 字体画出彩色字形**。它不是生产代码，也不加入仓库根 workspace；实验结论与完整过程记录见 [docs/notes/2026-12-26/2026-12-26-emoji-colr-probe.md](../../docs/notes/2026-12-26/2026-12-26-emoji-colr-probe.md)。

## 隔离方式

- 自带 `[workspace]`（本目录 `Cargo.toml`，成员 `probe`），不加入根 workspace，不改根 `Cargo.toml` / `Cargo.lock`；本目录有自己的 `Cargo.lock`（复用 experiments/gpui 的锁定版本并由 cargo 增补本包条目）。
- `/target/` 在 `.gitignore` 中忽略，不入库。
- 实验字体放在 `fonts/`，不写入 `assets/fonts/`，不改 `themes/`、`gelv/` 与任何共享文档。
- `rust-toolchain.toml` 固定 Rust 1.101.0（与当前仓库根工具链一致）。

## 字体与许可证

| 文件 | 字节 | SHA-256 | 来源 / 版本 / 许可 |
| --- | ---: | --- | --- |
| `fonts/Noto-COLRv1.ttf` | 5038236 | `b8e25ea68db82f9e4d0aee921f4420be2be39887bd5c893a2ad98710531f9d0c` | `googlefonts/noto-emoji` commit `3f09871afd5de7289104b2feb6192f5c196af32a` 的 `2D/fonts/Noto-COLRv1.ttf`；Version 2.057；OFL-1.1 |
| `fonts/Noto-COLRv1-LICENSE.txt` | 4393 | `88f117575237307bdd86a17ef15e21790fc9a662fe4dfb103ca1ca077f0d9982` | 同仓库 `2D/fonts/LICENSE`（从 assets/fonts/noto-color-emoji/LICENSE.txt 复制，来源相同） |
| `fonts/Noto-COLRv1-AUTHORS` | 375 | `b750f2f5ff2beccd04fa3759c39b2f19f43f969f18383606802e6a65b8433ad4` | 同仓库 `AUTHORS` |
| `fonts/Twemoji.Mozilla.ttf` | 1474284 | `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e` | `mozilla/twemoji-colr` release `v0.7.0` asset `Twemoji.Mozilla.ttf`（asset id 82596825）；Version 0.7.0；COLR version 0；字体代码 Apache-2.0 + Twemoji 图形 CC-BY 4.0 |
| `fonts/Twemoji-LICENSE.md` | 2172 | `64419edc28e9163204c3be73f835a8dfc34cd6c9b8f7d067bb685f119f839a99` | `mozilla/twemoji-colr` tag `v0.7.0` 的 `LICENSE.md` |
| `fonts/NotoEmoji-Regular.ttf` | 886936 | `718c47311ed78027e8b60c1fc3469010002abd713d7333ca4c264fd1fae0ce1d` | 仓库 `assets/fonts/noto-emoji/NotoEmoji-Regular.ttf` 的副本（Version 3.002，OFL-1.1），用于单色对照 |
| `fonts/NotoEmoji-OFL.txt` | 4423 | `5b604079234bcdb49401d290e3002797bf6c8a6b95f9e4ae392eb7956ae6460b` | 仓库 `assets/fonts/noto-emoji/OFL.txt` 的副本 |

正式来源 URL：

- Noto-COLRv1：`https://github.com/googlefonts/noto-emoji/blob/3f09871afd5de7289104b2feb6192f5c196af32a/2D/fonts/Noto-COLRv1.ttf`（实际经 `https://cdn.jsdelivr.net/gh/googlefonts/noto-emoji@3f09871afd5de7289104b2feb6192f5c196af32a/2D/fonts/Noto-COLRv1.ttf` 下载；上游最新 release tag 为 `v2026-09-24-unicode18_0`，该文件取自 2026-12-15 的 main 提交）。
- Twemoji Mozilla：`https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf`（实际经 `https://gh-proxy.com/https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf` 下载，因为本机直连 GitHub release 超时/重置；SHA-256 与第三方 vello 仓库记录 `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e` 一致）。
- Twemoji LICENSE：`https://github.com/mozilla/twemoji-colr/blob/v0.7.0/LICENSE.md`。

字体结构（fontTools 4.60.1 实测）：

- Noto-COLRv1.ttf：family `Noto Color Emoji`，weight 400，fsType 0，42,330 字形，表 `COLR`（version 1）、`CPAL`（1 palette）、`GSUB`、`glyf`；13 个夹具的基字形 `glyf` 轮廓全为空（`outlineContours=0`）。
- Twemoji.Mozilla.ttf：family `Twemoji Mozilla`，weight 400，fsType 0，13,723 字形，表 `COLR`（version 0，3,689 个 ColorLayers）、`CPAL`（1 palette）、`GSUB`（`ccmp` 键帽连字）、`glyf`；夹具基字形轮廓同样为空，但彩色层有效。
- NotoEmoji-Regular.ttf：family `Noto Emoji`，weight 400，fsType 0，1,891 字形，仅 `glyf`/`GSUB` 单色轮廓。

## 构建与运行

前提：Rust 1.101.0 工具链、Windows SDK 的 `fxc.exe`、Python 3 + Pillow（本机用 DSH 自带 Python 的 Pillow 12.3.0）。首次 `cargo build` 需要取包（本机默认 Cargo 缓存缺 `accesskit_consumer 0.38.0` 等少数包，已在线补齐）；之后可用 `--offline`。

```powershell
cd experiments/emoji-font
cargo build --bin emoji-colr-probe
pwsh -NoProfile -File scripts/run-probe.ps1 -SkipBuild -Python <python-with-pillow>
# 或者单独跑一个场景：
pwsh -NoProfile -File scripts/run-probe.ps1 -SkipBuild -Scenario twemoji-fixtures -Python <python-with-pillow>
python scripts/make_compare.py        # 生成 compare-fixtures.png
```

`run-probe.ps1` 依次运行 8 个场景：每个场景打开一个 1 秒级的真实 GPUI 窗口（会短暂出现在屏幕上），等待 8+2 帧后调用 `Window::render_to_image()` 保存 PNG 与塑形元数据，再用 `scripts/analyze_emoji_pixels.py` 做像素分析；最后可运行 `scripts/make_compare.py` 生成并排对照图。日志写入 `evidence/logs/run-probe.log`。

## 场景

| 场景 | 窗口（逻辑） | 行内容 | 主字体 / 回退 |
| --- | --- | --- | --- |
| `colr-fixtures` | 1000×660 | 13 个夹具各一行，20px | Noto Color Emoji（COLRv1）/ Noto Emoji |
| `mono-fixtures` | 1000×660 | 同 13 行，20px | Noto Emoji / Noto Color Emoji |
| `colr-sizes` | 1400×420 | 整行夹具 × 字号 14/20/28/40 | Noto Color Emoji（COLRv1）/ Noto Emoji |
| `mono-sizes` | 1400×300 | 整行夹具 × 字号 20/40 | Noto Emoji / Noto Color Emoji |
| `colr-weights` | 1400×380 | 整行夹具 × 字重 400/500/600，32px | Noto Color Emoji（COLRv1）/ Noto Emoji |
| `twemoji-fixtures` | 1000×660 | 13 个夹具各一行，20px | Twemoji Mozilla / Noto Emoji |
| `twemoji-sizes` | 1400×420 | 整行夹具 × 字号 14/20/28/40 | Twemoji Mozilla / Noto Emoji |
| `twemoji-weights` | 1400×380 | 整行夹具 × 字重 400/500/600，32px | Twemoji Mozilla / Noto Emoji |

13 个夹具：`❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ✓ ❤`；整行夹具在它们之间加空格并含全角竖线 `｜` 与纯文字 `✓ ❤`。最大字号取 40 而不是 48：本机屏幕 1920×1080@125%（逻辑宽 1536），Noto Emoji 字宽较大，48px 整行会折行，40px 可保持单行。

## 像素分析口径

`scripts/analyze_emoji_pixels.py` 输出 `evidence/analysis/<scenario>-pixels.json`：

- 行定位：探针布局固定（上内距 24、行距 12、行高 = 字号 × 1.4 逻辑像素），由 metadata 的 `scale_factor` 与每行 `size_px` 计算每行物理像素纵向区间；空白行也能正确对应夹具。同时输出连续墨迹带与越界扫描线数作交叉核对。
- `ink_pixels`：与纯白背景任一通道差 > 12 的像素。
- `chromatic_pixels`：ink 且 RGB 最大最小通道差 > 32。注意单色字形的 ClearType 次像素抗锯齿也会产生彩色边缘，不能单凭这项判断彩色 emoji。
- `flat_color_pixels`（判定彩色字形的依据）：chromatic 且色差 > 40，并且 8 邻域里至少 6 个邻居是相近色（每通道差 ≤ 40）的像素；`flat_color_pixels >= 20` 记为 `has_solid_color_ink`。实测 8 个单色/空行场景的 total flat_color 全为 0，而 Twemoji 彩色 emoji 每个夹具 113–392 px。
- 每行同时带上探针塑形元数据中的命中家族、字形 id、`is_emoji`、`tofu` 计数；`all_shaped_tofu_zero` 检查整场景是否无 glyph 0。

## 证据索引

| 文件 | 内容 |
| --- | --- |
| `evidence/screenshots/compare-fixtures.png` | 三个 fixtures 场景左侧 emoji 列并排对照（COLRv1 / Twemoji COLRv0 / Noto Emoji 单色） |
| `evidence/screenshots/*.png`、`*-zoom.png` | 8 个场景原图与 2× 放大图 |
| `evidence/analysis/<scenario>.json` | 探针写的窗口/字体/逐行塑形元数据（字体家族、glyph id、is_emoji、tofu、窗口 scale_factor 等） |
| `evidence/analysis/<scenario>-pixels.json` | 像素分析结果（逐行 ink/chromatic/flat_color/bbox/主要颜色 + 汇总） |
| `evidence/analysis/source-audit.md` | GPUI 0.3.0 `gpui_platform_windows` DirectWrite 源码位置与对应关系 |
| `evidence/analysis/environment.txt` | Rust、Windows build、GPU/驱动、窗口缩放因子、Cargo.lock 中的 GPUI 版本 |
| `evidence/logs/` | 构建日志与 8 场景探针/分析日志 |

## 结论速览

- **Noto Color Emoji COLRv1 在 GPUI 0.3.0 下画不出来**：字体注册成功、12 个 emoji 夹具塑形到 `Noto Color Emoji` 且无缺字，但所有字形 `is_emoji=false`；基字形 `glyf` 轮廓为空，于是 0 墨迹（`colr-fixtures` 的 12 个 emoji 行 ink=0；`colr-sizes` 的 4 行 flat_color=0，墨迹仅来自行尾的系统回退 `｜ ✓`）。源码上 GPUI 用 `IDWriteFactory5::TranslateColorGlyphRun` 且 `color_layers` 只接受 `DWRITE_GLYPH_IMAGE_FORMATS_COLR`，不支持 COLRv1 paint（需要 `IDWriteFactory8::TranslateColorGlyphRun`）。
- **Noto Emoji 单色可用**：13 个夹具全部有轮廓墨迹（`flat_color=0`）；`✓` 不在 Noto Emoji 里，在只注册 emoji 字体的本探针里显示为 glyph 0 tofu 方框（生产栈中 `✓` 由 Inter / Noto Sans SC / Noto Sans Math 覆盖，不应出现这个 tofu）。
- **Twemoji Mozilla 0.7.0（COLRv0）在 GPUI 0.3.0 下可画彩色**：11/12 彩色夹具在 14/20/28/40px 全部有实心彩色墨迹，`is_emoji=true`；`1️⃣` 键帽序列空白（DirectWrite 把它塑形成 2 个无彩色层字形，Twemoji 的 `ccmp` 键帽连字未被应用）；`✓` 走系统回退为单色（本探针未注册文字字体）。
- 取舍：Twemoji 体积仅 1.47 MB（Noto-COLRv1 5.04 MB、当前 CBDT 10.74 MB），但覆盖停在约 Emoji 14/15.1（抽样缺 Emoji 15.0 的 8/10 与 Emoji 16.0 的 8/8），并且图形是 CC-BY 4.0 必须署名；许可与署名的完整分析、推荐方案与资产更新建议见过程记录。
