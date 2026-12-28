# 格律 emoji 字体资产切换记录（2026-12-26）

任务：M4 字体资产切换「Twemoji Mozilla + Noto Emoji 回退落盘与主题同步」（task-24，Timeline tree=tree-d6410adbbe657be9，tasks=m4-typography）。分支 `task/m4-emoji-assets`，工作树 `D:/Project/Liyunian-worktrees/m4-emoji-assets`，从 main `41e560a` 切出。写作用域：`assets/fonts/`、`themes/base.css`、`gelv/theme/tests/`、`docs/notes/`、`docs/design/liyunian-gelv/typography.md`。

本记录是过程记录，也是当前字体资产与三条 `font.*` 链的真值来源。历史 [字体选型记录](2026-12-26-font-selection.md) 保留 2026-12-26 当时的选型结论（Inter + Noto Sans SC + JetBrains Mono + Noto Color Emoji 等）不作改写；其中 Noto Color Emoji 作为 emoji 彩色来源的条目，以及 `font.ui` / `font.mono` / `font.emoji` 三条链，由本记录取代。

## 1. 决定依据

[GPUI COLR emoji 实测记录](2026-12-26-emoji-colr-probe.md)（task-22，实验代码与证据在 `experiments/emoji-font/`）在 Windows 11 26300、NVIDIA RTX 3050、125% 缩放、Rust 1.101.0、GPUI 0.3.0 的真实窗口 `render_to_image` 截图上得到：

1. **Noto Color Emoji 的 CBDT/CBLC 版本**（当时打包的 `NotoColorEmoji_WindowsCompatible.ttf`）在 GPUI 0.3.0 下塑形有字形但页面上 0 墨迹（M3 擂台 `emoji-pixels.json`：`font.emoji` 行标签右侧 0 个非背景像素）。GPUI 的 `color_layers` 只请求并只接受 `DWRITE_GLYPH_IMAGE_FORMATS_COLR`，而该字体基字形 `glyf` 轮廓为空。
2. **Noto Color Emoji 的 COLRv1 版本**（`Noto-COLRv1.ttf`，COLR version 1，5,038,236 B）同样不可用：字体注册成功，12 个 emoji 夹具全部塑形为单字形、无 tofu，但所有字形 `is_emoji=false`；基字形轮廓为空 → 0 墨迹（`colr-fixtures`：12 个 emoji 行 ink=0；`colr-sizes` 14/20/28/40px 的 `flat_color` 全为 0）。根因是 GPUI 0.3.0 用 `IDWriteFactory5::TranslateColorGlyphRun` 只处理 COLRv0，COLRv1 paint 需要 `IDWriteFactory8`。
3. **Twemoji Mozilla 0.7.0（COLR version 0）在 GPUI 0.3.0 下能画彩色**：`twemoji-fixtures` 中 11/12 个彩色夹具有实心彩色像素（`flat_color_pixels` 每个夹具 113–392，`is_emoji=true`）；`twemoji-sizes` 在 14/20/28/40px 四个字号全部有实心彩色墨迹（1180/2597/5637/12613）。
4. **Noto Emoji 3.002 单色回退可用**：13 个夹具全部有轮廓墨迹（`flat_color_pixels=0`，单色）；`✓` 与 `｜` 不在其 `cmap`，在生产字体栈里由 Inter / Noto Sans SC / Noto Sans Math / Noto Sans Symbols 2 覆盖。
5. **Twemoji 的已知缺口**：键帽 `1️⃣` 在 DirectWrite 下塑形为 `[6, 20]` 两个无彩色层字形、`is_emoji=false`、ink=0（Twemoji 的 `ccmp` 键帽连字依赖 `1 + FE0F + 20E3`，DirectWrite 未应用）；覆盖率停在约 Emoji 14/15.1 代（`cmap` 1,418 码位，抽样缺 Emoji 15.0 的 8/10、Emoji 16.0 的 8/8）；`✓` 不在字体里。
6. **字重**：Twemoji 在请求 500 时与 400 逐像素统计相同，请求 600 时被 DirectWrite 模拟加粗（ink 11,551→12,018、flat_color 7,662→7,941、行宽 593.95→594.77 逻辑 px）；emoji 运行必须固定 400 字重。

lead 据此决定正式切到 **Twemoji Mozilla 0.7.0（COLRv0）+ Noto Emoji 单色回退**：移除 GPUI 下不可用且占 10.7 MB 的 Noto Color Emoji CBDT 资产，不引入同样不可用的 Noto-COLRv1。

## 2. 资产变更

### 2.1 新增 `assets/fonts/twemoji-mozilla/`

| 文件 | 字节（LF blob） | SHA-256 | 来源 |
| --- | ---: | --- | --- |
| `Twemoji.Mozilla.ttf` | 1,474,284 | `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e` | 从 `experiments/emoji-font/fonts/Twemoji.Mozilla.ttf` 原样复制（与上游 release asset 字节一致，未修改） |
| `LICENSE.md` | 2172 | `64419edc28e9163204c3be73f835a8dfc34cd6c9b8f7d067bb685f119f839a99` | 上游 `mozilla/twemoji-colr` tag `v0.7.0` 的 `LICENSE.md`，原样保留 |
| `Apache-2.0.txt` | 11,358 | `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30` | 完整 Apache License 2.0 文本，`https://www.apache.org/licenses/LICENSE-2.0.txt` |
| `CC-BY-4.0.txt` | 18,657 | `9ba9550ad48438d0836ddab3da480b3b69ffa0aac7b7878b5a0039e7ab429411` | 完整 CC BY 4.0 法律文本，`https://creativecommons.org/licenses/by/4.0/legalcode.txt` |
| `ATTRIBUTION.md` | 2182 | `7e4ef5b10f2e3748a12942e12a7ccd4426f0bc3280a29dee61f44e7b36496816` | 本仓库撰写：许可构成、发布时必须随附的署名文本与链接 |

字体事实（fontTools 4.60.1 与 task-22 实测）：family `Twemoji Mozilla`，Regular，weight 400，`OS/2.fsType=0`，Version 0.7.0，13,723 字形，`cmap` 1,418 码位；表 `COLR`（version 0，3,689 个 ColorLayers）、`CPAL`（1 palette / 1,063 entries）、`GSUB`（`ccmp` 键帽连字）、`glyf` 等；基字形 `glyf` 轮廓为空，颜色来自 COLRv0 图层。

来源与固定点：`mozilla/twemoji-colr` release `v0.7.0`（2022-10-28；asset `Twemoji.Mozilla.ttf`，asset id 82596825，1,474,284 字节），URL `https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf`；上游许可 `https://github.com/mozilla/twemoji-colr/blob/v0.7.0/LICENSE.md`。本机直连 GitHub release 超时/重置，经 `gh-proxy.com` 镜像取得，SHA-256 与 linebender/vello 记录的 v0.7.0 字体哈希一致。

**许可补齐与署名义务。** 上游 `LICENSE.md` 分别给出字体构建代码的 Apache-2.0 声明（Copyright 2016-2018 Mozilla Foundation）与 Twemoji 图形的 CC-BY 4.0 声明，但没有附带两份许可的完整正文；本仓库除原样保留 `LICENSE.md` 外，补齐 `Apache-2.0.txt` 与 `CC-BY-4.0.txt` 全文，并增加 `ATTRIBUTION.md`。发布应用/安装包时必须在“关于 → 许可”或等价可查看位置随附这三份许可文本与署名（英文原文与中文说明见 `ATTRIBUTION.md`），署名须归属 Twemoji 与 CC BY 4.0、给出许可链接、注明字体文件未修改，不得暗示 Twitter/X 或 Mozilla 背书。Apache-2.0 要求附带许可副本与保留声明；CC-BY 4.0 要求署名与许可链接。字体文件未作修改。

### 2.2 移除 `assets/fonts/noto-color-emoji/`

删除 `NotoColorEmoji_WindowsCompatible.ttf`（10,739,048 B，SHA-256 `2c7ede2f5438f9c1da098778bd681535933a345334008bb03fc51119f6b1cd72`）、`LICENSE.txt`、`AUTHORS`。原因：GPUI 0.3.0 的 DirectWrite 路径不能绘制 CBDT/CBLC；保留它是 10.7 MB 的死资产，并会让 `font.emoji` 误指向画不出墨迹的字体。若未来渲染后端能绘制 CBDT 或 COLRv1，须按新的实测记录决定是否重新引入并重新登记许可。

### 2.3 资产清单与 README

`assets/fonts/README.md` 已重写：字体族表移除 Noto Color Emoji、加入 Twemoji Mozilla；文件清单更新为 23 个字体/许可/署名文件（合计 38,295,709 字节，LF blob 口径；另有 `build-statics.py` 5,647 B 与 README 本身不计入）；来源表加入 Twemoji Mozilla、删去 Noto Color Emoji；许可与署名约束、注册表与排版层注意点同步更新。文件哈希清单按 `git cat-file blob` 口径核对：23 个字体/许可/署名文件逐项一致。

## 3. 主题变更（`themes/base.css`）

只改字体角色区（注释 + 三条 `--font-*` 声明），其余声明、顺序与数值不变：

- `font.ui`：移除 `Noto Color Emoji`，`Noto Emoji` 前移到符号字体之后；长度为 10。
- `font.mono`：移除 `Noto Color Emoji`，`Noto Emoji` 前移；长度为 11。
- `font.emoji`：首项从 `Noto Color Emoji` 换成 `Twemoji Mozilla`，第二项保留 `Noto Emoji`，长度仍为 9。
- 注释写明：三条链以本记录 §5 为准、取代历史选型记录 §9 的过时条目；emoji 呈现序列整体优先路由到 `font.emoji`，不被 Inter 等文字字体的单色字形抢先命中；彩色源是 Twemoji Mozilla 0.7.0（COLRv0）；键帽与较新 emoji 由排版层按 FontStack 显式回退到 Noto Emoji 单色（GPUI 的 DirectWrite 回退只查系统集合）；emoji 运行固定 400 字重避免模拟加粗。

`type.*` 七个排版角色的 `font_family` 引用不变（`type.code` 用 `var(--font-mono)`，其余用 `var(--font-ui)`）。

## 4. 测试与文档同步

- `gelv/theme/tests/m2_acceptance_support/mod.rs` 的 `documented_font_stacks()` 改为读取 **本记录 §5** 的 CSS 块（此前读历史字体选型记录 §9）。历史记录保留不改，新记录是自己链的唯一文档真值来源。
- `gelv/theme/tests/m2_acceptance_values.rs`：字体链长度断言从 `(11, 12, 9)` 改为 `(10, 11, 9)`；UI 前缀 5 项改为 `Inter / Noto Sans SC / Noto Sans Math / Noto Sans Symbols 2 / Noto Emoji`，Mono 前缀 5 项改为 `JetBrains Mono / Noto Sans SC / Noto Sans Math / Noto Sans Symbols 2 / Noto Emoji`，Emoji 前缀 5 项改为 `Twemoji Mozilla / Noto Emoji / Noto Sans Symbols 2 / Noto Sans Math / Noto Sans SC`；打包字体集合 `bundled_order` 用 Twemoji Mozilla 取代 Noto Color Emoji；`asset_map` 用 `("Twemoji Mozilla", "twemoji-mozilla", 1)` 取代 `("Noto Color Emoji", "noto-color-emoji", 1)`。字体文件总数断言保持 13 个 TTF（3+3+1+1+1+1+3）。测试名改为 `font_stacks_match_asset_switch_note_and_asset_licenses`，断言消息里的 font selection note 改为 emoji asset switch note。
- 许可断言并未削弱：对六个 OFL 字体族仍要求 `LICENSE.txt`/`OFL.txt` 含 Open Font License 与 1.1；对 Twemoji Mozilla 改为更严格的检查——`LICENSE.md` 必须同时含 Apache-2.0 代码声明与 CC-BY-4.0 图形声明，`Apache-2.0.txt` 必须含完整 Apache License 2.0 文本头，`CC-BY-4.0.txt` 必须含 CC BY 4.0 法律文本，`ATTRIBUTION.md` 必须写出 Twemoji、CC BY 4.0 与 Apache-2.0，且 Twemoji 目录不得出现 `OFL.txt`/`LICENSE.txt`；另增加“`assets/fonts/noto-color-emoji` 必须不存在”的断言。
- `gelv/theme/tests/m2_acceptance_manifest.rs` 注释与字体链一起改指本记录 §5；断言逻辑不变（`documented_font_stacks()` 已改源）。
- 未改的合成夹具：`tests/real_themes.rs` 的 `FONT_FIXTURE_CSS`、`tests/common/mod.rs` 的默认夹具、`tests/prepare.rs` 与快照 `prepare__manifest_light.snap` 都用合成夹具（不验证真实资产），其中 `Noto Color Emoji` 名称只是任意夹具值，保留不动。真实资产/真实主题的断言由 `m2_acceptance_values.rs` 的字体链与资产检查覆盖。
- `docs/design/liyunian-gelv/typography.md` §2.2 彩色 emoji 条款：把“如 COLRv1 / 彩色格式的最终字体在验证字形覆盖与许可后确定”改为当前事实——Twemoji Mozilla 0.7.0（COLRv0，Apache-2.0 + CC-BY 4.0，须署名）为当前打包的彩色来源；GPUI 0.3.0 能绘制 COLRv0，不能绘制 COLRv1 paint 与 CBDT/CBLC；Twemoji 不覆盖的较新 emoji 与 keycap（`1️⃣` 在 DirectWrite 下）回退 Noto Emoji 单色；emoji 运行固定 400 字重；换彩色字体或渲染后端须重新实测覆盖、可绘制性与许可。引擎职责与其它条款不变。

## 5. 三条最终字体链（落盘值）

以下是 `themes/base.css` 当前落盘的三条 `FontStack`（也是 `m2_acceptance_values.rs` / `m2_acceptance_manifest.rs` 核对用的文档真值）：

```css
--font-ui: ["Inter", "Noto Sans SC", "Noto Sans Math", "Noto Sans Symbols 2", "Noto Emoji", "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei UI", "SimSun-ExtB", "sans-serif"];
--font-mono: ["JetBrains Mono", "Noto Sans SC", "Noto Sans Math", "Noto Sans Symbols 2", "Noto Emoji", "Consolas", "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei UI", "SimSun-ExtB", "monospace"];
--font-emoji: ["Twemoji Mozilla", "Noto Emoji", "Noto Sans Symbols 2", "Noto Sans Math", "Noto Sans SC", "Segoe UI Emoji", "Segoe UI Symbol", "Microsoft YaHei UI", "sans-serif"];
```

读法：UI 与 Mono 的前段是随应用打包的拉丁/中文/符号与单色 emoji 字体，不再有彩色 emoji 字体；emoji 角色以 Twemoji Mozilla（彩色 COLRv0）为首，Noto Emoji（单色）为显式回退，再往后是符号、数学、中文与 Windows 系统缺字回退。`type.*` 七个角色仍只引用 `font.ui` / `font.mono`；`font.emoji` 由排版层对 emoji 呈现序列整体路由。

## 6. 残余风险与后续

1. **Twemoji 覆盖停滞**：v0.7.0（2022-10）约 Emoji 14/15.1 代，抽样缺 Emoji 15.0 的 8/10 与 Emoji 16.0 的 8/8；`cmap` 1,418 码位（Noto Color Emoji 2.057 为 1,510）。较新 emoji 必须由 M4 排版层检测 Twemoji 是否含字形并显式回退 Noto Emoji 单色，不能依赖 GPUI 的 DirectWrite 回退（只查系统集合）或只靠链后半段。
2. **键帽回退**：`1️⃣` 等 keycap 序列在 DirectWrite + Twemoji 下无墨迹；M4 排版层要对 keycap 簇改选 Noto Emoji 单色。
3. **固定 400 字重**：emoji 运行必须用 400，否则 600 会被 DirectWrite 模拟加粗（与合成粗体默认不启用的规则冲突）。
4. **CC-BY 署名随发布分发**：`assets/fonts/twemoji-mozilla/` 的 `LICENSE.md`、`Apache-2.0.txt`、`CC-BY-4.0.txt` 与 `ATTRIBUTION.md` 必须进入发布包与应用的“关于 → 许可”页；当前仓库只保证资产里有文件，安装包/应用内展示需在打包与 UI 任务中落实。
5. **历史记录的阅读歧义**：`docs/notes/2026-12-26/2026-12-26-font-selection.md` 仍写 `Noto Color Emoji` 与旧链，这是历史过程记录不作改写；当前真值以本记录与 `assets/fonts/README.md` 为准。
6. **真实渲染未在本任务重跑**：本任务只改资产、主题、测试与文档；GPUI 下的彩色/键帽/字重行为证据来自 task-22 的实验（`experiments/emoji-font/`，未改），M4 排版接入后需在真实主题与排版回归里再验一次。
7. **许可证文本完整性**：Twemoji 的 `Apache-2.0.txt`/`CC-BY-4.0.txt` 取自官方文本（apache.org / creativecommons.org），`LICENSE.md` 是上游 v0.7.0 原文；测试校验许可文本关键内容，但未校验哈希（哈希记录在 `assets/fonts/README.md`）。
8. **单一平台验证**：COLRv0 可绘制性只在 Windows 11 26300 / GPUI 0.3.0 / 125% 缩放验证；其它平台/后端若行为不同，需按 typography.md §2.2 重新评估。

## 7. 校验记录

以下检查在 2026-12-26 于本 worktree（`D:/Project/Liyunian-worktrees/m4-emoji-assets`，Rust 1.101.0）运行：

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过（exit 0） |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过（exit 0） |
| `cargo test --workspace --locked` | 通过（exit 0；31 个测试套件、213 个测试全部通过，0 failed） |
| `cargo deny check` | 通过（exit 0：`advisories ok, bans ok, licenses ok, sources ok`） |
| `cargo test -p gelv-theme --locked` | 通过；其中 `font_stacks_match_asset_switch_note_and_asset_licenses`、`manifest_schema_order_roles_values_and_snapshot_agreement`、`real_themes_*` 全部 ok |

补充核对：

- 以 `git cat-file blob` 对 `assets/fonts/README.md` 清单逐项核对：24 条（`build-statics.py` + 23 个字体/许可/署名文件）全部与仓库 LF blob 的字节数和 SHA-256 一致。
- `themes/base.css` 三条链与 `m2_acceptance_values.rs`、`m2_acceptance_manifest.rs` 的核对源（本记录 §5）一致；真实主题无夹具四 profile prepare、106 角色导出、语义 24 条、对比度矩阵 265 项与豁免 13 项仍全部通过（`real_themes.rs`）。
- `git diff HEAD --stat` 范围：`assets/fonts/README.md`、删除 `assets/fonts/noto-color-emoji/` 3 个文件、新增 `assets/fonts/twemoji-mozilla/` 5 个文件、`themes/base.css`、`gelv/theme/tests/` 3 个文件、`docs/design/liyunian-gelv/typography.md`、`docs/notes/2026-12-26/2026-12-26-emoji-asset-switch.md`；未改根 `Cargo.toml`/`Cargo.lock`、`gelv/token`、`gelv/ui`、`AGENTS.md`/`docs/roadmap.md`/`docs/todo.md`、`experiments/`。

