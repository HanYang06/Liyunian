# 格律字体选型与回退链记录（2026-12-26）

任务：M2 字体选型与回退链（task-4，Timeline tree=tree-d6410adbbe657be9，tasks=m2-base 的字体部分）。分支 `task/m2-fonts`，工作树 `D:/Project/Liyunian-worktrees/m2-fonts`。本文件是带日期的过程记录；资产清单与来源事实同时维护在 [assets/fonts/README.md](../../assets/fonts/README.md)。

## 1. 结论

格律的 UI、Mono、Emoji 三个字体角色使用随应用打包的 OFL-1.1 字体族，Windows 系统字体只放在链末做缺字回退：

- UI：拉丁主字体 **Inter**，中文回退 **Noto Sans SC**，数学/装饰符号 **Noto Sans Math**、**Noto Sans Symbols 2**，emoji **Noto Color Emoji**、**Noto Emoji**。
- Mono：等宽拉丁 **JetBrains Mono**，中文回退 **Noto Sans SC**，符号与 emoji 回退同上。
- Emoji：彩色 **Noto Color Emoji**，单色回退 **Noto Emoji**，再回退到符号与中文，最后到通用族。
- 字重：UI 的 Inter 与 Noto Sans SC 各随仓库提供 400 / 500 / 600 三档静态字重；Mono 的 JetBrains Mono 提供 400 / 500 / 600；符号、数学与 emoji 字体只有 400。缺失字重的策略见 §6。
- 许可证：七个字体族全部是 SIL Open Font License 1.1，`OS/2.fsType=0`，允许随开源或闭源应用打包、嵌入与再分发；条件与逐条依据见 §7。
- 资产：选定字体与许可证文件共 47,530,769 字节（约 45.3 MiB），另有 5,647 字节的复核脚本，全部在 `assets/fonts/`。

建议写入 `themes/base.css` 的 `font.*` token（由 theme-base 执行，本任务没有改 `themes/base.css`）：

```css
--font-ui: ["Inter", "Noto Sans SC", "Noto Sans Math", "Noto Sans Symbols 2", "Noto Color Emoji", "Noto Emoji", "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei UI", "SimSun-ExtB", "sans-serif"];
--font-mono: ["JetBrains Mono", "Noto Sans SC", "Noto Sans Math", "Noto Sans Symbols 2", "Noto Color Emoji", "Noto Emoji", "Consolas", "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei UI", "SimSun-ExtB", "monospace"];
--font-emoji: ["Noto Color Emoji", "Noto Emoji", "Noto Sans Symbols 2", "Noto Sans Math", "Noto Sans SC", "Segoe UI Emoji", "Segoe UI Symbol", "Microsoft YaHei UI", "sans-serif"];
```

这三行是 `FontStack`（有序字体族名列表）的 CSS 写法，key 分别对应 `font.ui`、`font.mono`、`font.emoji`。前段是随应用打包的字体，系统字体族排在打包字体之后，通用族 `sans-serif` / `monospace` 放在最后。

## 2. 约束

来自 [typography.md §2](../../docs/design/liyunian-gelv/typography.md)、[tokens.md §3.7](../../docs/design/liyunian-gelv/tokens.md) 与 [engineering-foundation.md §3](../../docs/design/liyunian-gelv/engineering-foundation.md)：

- 主题至少提供 UI、Mono、Emoji 三个字体角色；UI 必须覆盖拉丁与中文并带确定回退链；Mono 等宽，中文可回退到 UI 中文字体；Emoji 无彩色时回退到单色字形。
- 主 UI 字体随应用打包，不能用系统里碰巧存在的字体当主字体；系统字体只作缺字回退。
- 字体注册表按族名、字重、字形风格索引；主题只引用族名，不引用文件路径。启动渲染前主字体必须就绪，加载失败报错，不默默换字体。
- 中英文混排以脚本分段回退，不把中文字符塞进拉丁字体碰运气。
- 字重按数值定义；缺字重时在同族选最近可用字重并在调试阶段警告；合成粗体默认不启用。
- 目标平台 Windows 优先；截图与测量要确定，测试用打包字体而非系统当前字体。
- `font.ui` / `font.mono` / `font.emoji` 是 `FontStack`（非空、无重复项的有序字体族名列表，末尾可含通用族名）；`type.*` 的 `font_family` 只能引用这些角色。

排版角色初值决定了字重需求（[typography.md §3](../../docs/design/liyunian-gelv/typography.md)）：`type.heading` 600、`type.title` 600、`type.body` 400、`type.bodystrong` 600、`type.label` 500、`type.caption` 400、`type.code` 400（Mono）。所以 UI 字体族需要 400 / 500 / 600 三档；Mono 至少 400，实际随仓库带了 400 / 500 / 600。

## 3. 候选与取舍

### 3.1 UI 拉丁主字体：选 Inter

候选重点比较了 Inter 4.1 与 IBM Plex Sans（Cascadia Code 属于等宽字体，放在 §3.3 比较）。实际下载并检查了 InterVariable（v4.1）与 IBM Plex Sans 的 400/500/600 静态文件，用 fontTools 4.60.1 读取 `cmap`/`name`/`OS/2` 实测：

- Inter 是面向屏幕小字号的 UI 无衬线，带 `opsz` 光学尺寸轴，数字有表格数字特性，Latin/Greek/Cyrillic 与常见箭头、符号覆盖好；实测 2,852 个码位，本记录测试的拉丁字母、数字、常用标点全有，测试符号 41 个里只缺 `✔ ✕ ✖` 三个，`→ ← ↑ ↓ ⇒ ⇔ ✓ ❤` 都有。
- IBM Plex Sans 属于同一套 Plex 家族，和 Plex Sans SC、Plex Mono 搭配统一，但实测只有 951 个码位，测试符号 41 个缺 6 个、13 个几何图形缺 13 个、11 个制表符全缺；作为拉丁主字体覆盖偏窄，符号会更多依赖后面的回退。
- 考虑过 IBM Plex Sans + IBM Plex Sans SC + IBM Plex Mono 的全家桶（统一感最好，并且 SC 自带 400/500/600 静态字重），最终因中文覆盖与符号覆盖两项都弱于 Noto 方案而没有选它，见 §3.2。
- Inter 上游当前只发可变字体与 GitHub release 静态包；release zip（33 MB）在本机下载超时，改用官方仓库 `v4.1` 的 `InterVariable.ttf` 在官方轴 `opsz=14` 实例化出 400/500/600 静态字重（见 §8）。

结论：Inter 在 UI 小字号、符号覆盖与字重齐全上最合适，许可证为 OFL-1.1。

### 3.2 中文回退：选 Noto Sans SC

真正下载并比较了两种开源的 400/500/600 方案：Noto Sans SC（2.004，可变字体）与 IBM Plex Sans SC（`google/fonts` 的 400/500/600 静态 TTF）。实测结果：

| 指标 | Noto Sans SC | IBM Plex Sans SC |
| --- | ---: | ---: |
| `cmap` 码位数 | 30,890 | 29,286 |
| 基本区汉字（U+4E00–U+9FFF） | 20,976 | 20,971 |
| 扩展 A（U+3400–U+4DBF） | 6,582 | 6,592 |
| 扩展 B（U+20000–U+2A6DF） | 54 | 44 |
| GBK 汉字覆盖（21,075 个测试字） | 21,075 / 21,075 | 21,051 / 21,075 |
| 测试符号（41 个）缺失 | 3（`✔ ✕ ✖`） | 9（另含 `£ § ¶ ⇒ ⇔ ✓` 等） |
| 测试数学符号（33 个）缺失 | 3（`ℝ ℤ ⋅`） | 15 |
| 测试中文/全角标点（29 个）缺失 | 0 | 0 |
| 测试制表符（11 个）缺失 | 0 | 0 |
| 原生静态 600 | 官方静态 OTF 没有 600，需由官方可变字体实例化 | 有 |

取舍：IBM Plex Sans SC 的优点是官方静态文件直接带 600，且和 IBM Plex 家族一致；但它少了 24 个 GBK 汉字（上游 issue 也记录缺少部分 GB18030-2022 字符，如 Kangxi Radicals），并在英镑、段落、章节符号与数学/箭头符号上弱于 Noto Sans SC。理与念是中文优先的产品，中文回退字体自身的完整性比少一次实例化重要；Noto Sans SC 对 GBK 全部 21,075 个测试字全覆盖，并且 2.004 的可变字体可以在官方轴上得到精确的 400/500/600，所以选 Noto Sans SC。官方静态缺 600 的问题通过实例化解决，不需要退到“600 用 700 替代”。

Noto Sans SC 的许可证是 OFL-1.1，`OFL.txt` 声明 `Reserved Font Name 'Source'`；分发的字体族名是 `Noto Sans SC`，不使用 `Source`，实例化后的派生文件仍按 OFL 分发（见 §7）。

### 3.3 Mono：选 JetBrains Mono

实测 JetBrains Mono 2.304 与 IBM Plex Mono 的 Regular/Medium/SemiBold 静态文件：

- JetBrains Mono：1,363 个码位，测试拉丁、数字、标点齐全；制表符 11/11、几何图形 12/13（只缺 `➤`）、符号 38/41（缺 `℃ ✔ ✖`）、数学符号 31/33（缺 `∠ ⋅`），希腊字母齐全。等宽字体里对代码与诊断常见的制表符、箭头、符号覆盖足够，连字特性默认由塑形引擎处理（排版文档要求不全局关闭连字）。
- IBM Plex Mono：1,049 个码位，测试符号缺 11 个（含 Greek 的 `Δ Ω α β γ`）、13 个几何图形全缺、数学符号缺 22 个，制表符齐全。
- Cascadia Code / Cascadia Mono（OFL-1.1）是 Windows 11 自带字体，本机 `C:/Windows/Fonts/CascadiaCode.ttf`、`CascadiaMono.ttf` 存在；但它在本机只作为系统回退候选，不作为打包主字体，原因是项目不依赖系统字体、且上游发布包体积大（150 MB 级）。系统 `Consolas` 也不作主字体，仅放在 Mono 回退链末尾做缺字回退。

结论：JetBrains Mono 2.304（OFL-1.1），随仓库带官方 400/500/600 静态文件。

### 3.4 符号与数学回退：两个 Noto 字体都保留

实测两个候选的覆盖互补，单独任何一个都不够：

- Noto Sans Math 3.000：测试数学符号 33/33 全有；测试符号 41 个里缺 7 个（`‰ ℃ № ™ ✔ ✕ ✖`）；测试几何图形 13 个里缺 3 个（`➔ ➜ ➤`）；制表符缺 6/11；还有 `→ ← ↑ ↓ ⇒ ⇔` 等箭头。
- Noto Sans Symbols 2 2.008：测试几何图形 13/13 全有，`✔` 等装饰符号有；但不含任何测试箭头（`→ ← ↑ ↓ ⇒ ⇔` 全缺）、21 个测试符号缺失、数学符号只覆盖 2/33，与 Noto Sans Math 正好相反。
- 两者都没有 emoji 和中文，所以回退链里放在中文之后、emoji 之前。Noto Sans Math 在前：它对数学符号更完整，也能兜住大部分箭头；Noto Sans Symbols 2 在后：补数学字体没有的对勾、几何图形与 `➔ ➜ ➤`。
- 两个字体都是 OFL-1.1，各 1 MB 左右，保留成本低。

### 3.5 Emoji：选 Noto Color Emoji（Windows 兼容 CBDT）+ Noto Emoji 单色回退

- **Noto Color Emoji 2.057**：`2D/fonts/NotoColorEmoji_WindowsCompatible.ttf`，CBDT/CBLC 位图彩色字体，`cmap` 有 1,510 个码位，4,046 个字形，带 `GSUB`、`CBDT`、`CBLC`、`glyf`。实测本记录测试的 11 个 emoji 基码点（`😀 👍 🏽 ❤ 🇨🇳 ⭐ ✅ ❌ ⚠ ☀` 等）全部有字形；`U+200D`（ZWJ）与 `U+20E3`（keycap）在 `cmap` 里；`U+FE0F` 变体选择符不在 `cmap` 中是正常现象（由塑形处理）。许可证 OFL-1.1。
- **Noto Emoji 3.002**：单色轮廓字体，`cmap` 1,489 个码位，测试的 11 个 emoji 基码点全有，`U+200D`/`U+FE0F`/`U+20E3` 的测试项也全有；只有 `glyf`/`GSUB`。用于“无彩色 emoji 时回退到单色字形”，也作为彩色字体不可用时的退路。由官方 `NotoEmoji[wght].ttf` 在 `wght=400` 实例化。许可证 OFL-1.1。
- 考虑过 Twemoji Mozilla（COLRv0，图形为 CC-BY 4.0，需要署名）与 OpenMoji（CC BY-SA 4.0，相同方式共享），许可证没有 OFL 简洁，且字形更新覆盖与 Noto 有差距；Noto Color Emoji 与其余 Noto/Inter 字体同为 OFL，随附版权与许可证即可。没有选 COLRv1 版本（`Noto-COLRv1.ttf` 约 5 MB），因为 Windows 10 与当前 Windows 目标的 DirectWrite 对 CBDT/CBLC 的支持路径更早（上游 README：Windows 10 Anniversary Update 起支持），且 `NotoColorEmoji_WindowsCompatible.ttf` 是上游专门发布在 `2D/fonts/` 的 Windows 兼容变体。
- **风险**：`CBDT/CBLC` 彩色位图在 GPUI 0.3.0 的 DirectWrite 路径与 iced 0.14 的 cosmic-text/swash 路径上的实际渲染，本任务没有验证，M3 预检必须实测（见 §10）。

## 4. 最终有序回退链

回退链就是 `FontStack` 的条目顺序，逐字形取第一个存在该字形的字体。以下括号内注明了“打包”或“系统缺字回退”。

### 4.1 `font.ui`

```text
1. Inter                    （打包，拉丁主字体：拉丁字母、数字、基本标点、常见箭头与符号；400/500/600）
2. Noto Sans SC             （打包，中文：汉字、全角标点、制表符、多数数学/箭头的 CJK 字形；400/500/600）
3. Noto Sans Math           （打包，数学符号与剩余箭头）
4. Noto Sans Symbols 2      （打包，几何图形、对勾与装饰符号：✔ ✕ ✖ ➔ ➜ ➤ 等）
5. Noto Color Emoji         （打包，彩色 emoji）
6. Noto Emoji               （打包，单色 emoji 与变体选择符回退）
7. Segoe UI Symbol          （系统缺字回退）
8. Segoe UI Emoji           （系统缺字回退）
9. Microsoft YaHei UI       （系统缺字回退：Noto Sans SC 之外的生僻汉字）
10. SimSun-ExtB             （系统缺字回退：CJK 扩展 B 及以后）
11. sans-serif              （通用族）
```

### 4.2 `font.mono`

```text
1. JetBrains Mono           （打包，等宽拉丁主字体；400/500/600）
2. Noto Sans SC             （打包，中文回退到 UI 中文字体，按 typography §2.1）
3. Noto Sans Math           （打包，符号与数学）
4. Noto Sans Symbols 2      （打包，几何图形与装饰符号）
5. Noto Color Emoji         （打包，彩色 emoji）
6. Noto Emoji               （打包，单色 emoji 回退）
7. Consolas                 （系统缺字回退：Windows 等宽兜底）
8. Segoe UI Symbol          （系统缺字回退）
9. Segoe UI Emoji           （系统缺字回退）
10. Microsoft YaHei UI      （系统缺字回退）
11. SimSun-ExtB             （系统缺字回退）
12. monospace               （通用族）
```

### 4.3 `font.emoji`

```text
1. Noto Color Emoji         （打包，彩色主字体）
2. Noto Emoji               （打包，单色回退）
3. Noto Sans Symbols 2      （打包，被当作图形字符用的 ★ ✓ 等符号）
4. Noto Sans Math           （打包，数学符号）
5. Noto Sans SC             （打包，混入的中文兜底）
6. Segoe UI Emoji           （系统缺字回退）
7. Segoe UI Symbol          （系统缺字回退）
8. Microsoft YaHei UI       （系统缺字回退）
9. sans-serif               （通用族）
```

系统族在当前 Windows 机器上的落盘文件均存在，已核对：`seguisym.ttf`（Segoe UI Symbol）、`seguiemj.ttf`（Segoe UI Emoji）、`msyh.ttc`（Microsoft YaHei / Microsoft YaHei UI）、`simsunb.ttf`（SimSun-ExtB）、`consola.ttf`（Consolas）、`CascadiaMono.ttf`（Cascadia Mono，候选未入链）。这些家族只出现在打包字体之后，只承担缺字回退；字体加载失败仍按 typography 报错，不应因为链里有系统字体就默默换掉主字体。

## 5. 字符覆盖实测

用 fontTools 4.60.1 读取各字体的 `cmap`（合并所有 Unicode 子表），对固定测试集做逐码点覆盖检查。测试集：

- 拉丁：`ABCabc0123`
- 中文与标点：`理与念格律中文字体测试，。：；！？（）《》“”‘’——……、·`（29 个不同码点）
- 符号：`→←↑↓⇒⇔✓✔✕✖×÷±≤≥≠≈∞∑√π°℃€¥£©®™§¶•‰′″№αβγΔΩ`（41 个）
- 几何图形：`➔➜➤▶◀▲▼◆◇●○■□`（13 个）
- 制表符：`─│┌┐└┘├┤┬┴┼`（11 个）
- 数学：`∀∂∃∅∇∈∉∏∑−√∞∠∧∨∩∪∫≈≠≡≤≥⊂⊃⊆⊇⊕⊗⊥⋅ℝℤ`（33 个）
- emoji 基码点：`😀👍🏽❤🇨🇳⭐✅❌⚠☀`（11 个不同码点；这是 `cmap` 覆盖检查，不检查 ZWJ 序列塑形）
- emoji 组合码点：`U+200D`、`U+FE0F`、`U+20E3`

缺失数（越少越好；“—”表示该字体不承担这类字形）：

| 字体 | 码位 | 拉丁 | 中文 | 符号 | 几何 | 制表 | 数学 | emoji |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Inter (v4.1 VF) | 2,852 | 0/10 | 22/29 | 3/41 | 3/13 | 11/11 | 19/33 | 8/11 |
| Noto Sans SC (2.004 VF) | 30,890 | 0/10 | 0/29 | 3/41 | 3/13 | 0/11 | 3/33 | 9/11 |
| IBM Plex Sans SC (候选) | 29,286 | 0/10 | 0/29 | 9/41 | 5/13 | 0/11 | 15/33 | 11/11 |
| JetBrains Mono (2.304) | 1,363 | 0/10 | 22/29 | 3/41 | 1/13 | 0/11 | 2/33 | 10/11 |
| IBM Plex Mono (候选) | 1,049 | 0/10 | 22/29 | 11/41 | 13/13 | 0/11 | 22/33 | 10/11 |
| Noto Sans Symbols 2 (2.008) | 2,955 | 0/10 | 22/29 | 25/41 | 0/13 | 11/11 | 31/33 | 6/11 |
| Noto Sans Math (3.000) | 3,033 | 0/10 | 22/29 | 7/41 | 3/13 | 6/11 | 0/33 | 10/11 |
| Noto Emoji (3.002 VF) | 1,489 | 6/10 | 29/29 | 36/41 | 11/13 | 11/11 | 33/33 | 0/11 |
| Noto Color Emoji (2.057) | 1,510 | — | — | — | — | — | — | 0/11 |

组合码点：Inter 缺 `U+200D`、`U+FE0F`、`U+20E3` 三个；Noto Sans SC 同理；JetBrains Mono 与 Noto Sans Math 缺 `U+FE0F` 等变体选择符；Noto Emoji 全部有；Noto Color Emoji 有 `U+200D` 与 `U+20E3`，`U+FE0F` 不在 `cmap`（正常，变体选择符由塑形器处理）。

关键结论：

- 对最终资产的并集复核：UI 链前四项（Inter → Noto Sans SC → Noto Sans Math → Noto Sans Symbols 2）对拉丁、中文、符号、几何、制表符、数学六组合计 137 个码点的并集覆盖为 137/137；三条链的打包字体对 151 个码点（上述 137 个加上 11 个 emoji 基码点与 3 个组合码点）的并集覆盖均为 151/151。emoji 基码点由 Noto Color Emoji 覆盖；中文由 Noto Sans SC 单独 100% 覆盖（GBK 21,075/21,075）。测试集是抽样，不是全 Unicode 证明；生僻 CJK 扩展区由系统回退兜底。
- **Inter 自己带 emoji 相关字形是个关键发现**：`U+2764`（❤）与 `U+2713`（✓）在 Inter 里就有；Noto Sans SC 则带 `U+2600`（☀）与 `U+26A0`（⚠）。按“逐字形取回退链第一个有字形的字体”的规则，UI 链里 `❤️`（U+2764 U+FE0F）会先在 Inter 命中，`⚠️` 会先在 Noto Sans SC 命中，从而绘制成单色字形而不是 Noto Color Emoji 的彩色字形。因此排版层必须在按文字字体回退之前识别 emoji 呈现序列并整体走 `font.emoji`（或对 Emoji_Presentation=Yes 的码点、带 `U+FE0F` 的序列、keycap、区域指示符、肤色修饰符、ZWJ 序列优先查 emoji 字体）。这一点已转给 lead，后续转 M4 typography。
- 同一个测试集也解释了为什么链里要同时有 Noto Sans Math 与 Noto Sans Symbols 2：`✔ ✕ ✖`、`➔ ➜ ➤` 只在前者与后者之间互补；没有哪个单一字体同时覆盖数学、箭头、几何图形。

## 6. 字重需求与缺失字重策略

由排版角色推出的需求：

| 排版角色 | 字重 | 字体角色 | 需要的字面 |
| --- | ---: | --- | --- |
| `type.heading` | 600 | UI | Inter SemiBold + Noto Sans SC SemiBold |
| `type.title` | 600 | UI | Inter SemiBold + Noto Sans SC SemiBold |
| `type.body` | 400 | UI | Inter Regular + Noto Sans SC Regular |
| `type.bodystrong` | 600 | UI | Inter SemiBold + Noto Sans SC SemiBold |
| `type.label` | 500 | UI | Inter Medium + Noto Sans SC Medium |
| `type.caption` | 400 | UI | Inter Regular + Noto Sans SC Regular |
| `type.code` | 400 | Mono | JetBrains Mono Regular |

随仓库分发的字面：Inter 400/500/600，Noto Sans SC 400/500/600，JetBrains Mono 400/500/600；Noto Sans Math、Noto Sans Symbols 2、Noto Color Emoji、Noto Emoji 只有 400。JetBrains Mono 的 500/600 目前没有被 `type.*` 引用，一并带上是为了后续在标签/标题内联代码等场景不触发字重替换，也只增加约 0.55 MB。

缺失字重策略（补充 typography §2.2 的可执行细节，交给 M4 排版层实现）：

1. 在请求的字体族内取 `OS/2.usWeightClass` 最接近的可字面；距离相等时的决胜规则固定：请求字重 `<= 500` 时取较轻的一档，请求字重 `>= 600` 时取较重的一档（与 CSS 字体匹配的方向一致）。例如请求 600 而族内只有 {500, 700} 时取 700；请求 500 而族内只有 {400, 600} 时取 400；请求 700 而族内只有 {400, 500, 600} 时取 600。
2. 符号、数学、emoji 字体只有 400：任何 400/500/600 的请求都解析到 400，不合成粗体；Noto Color Emoji 与上述单字重字体不是错误。
3. 发生替代时在调试构建对每个 `(字体族, 请求字重)` 只警告一次（避免同一段文字每帧刷屏），警告里写出请求值与实际使用的字重；发布构建不警告。字体或字重缺失都不允许静默改变版式：缺字体（打包字体加载失败）是错误，缺字重是同族替代 + 调试警告。
4. 合成粗体与斜体默认不启用；仓库不带斜体字面，排版角色也不请求 `italic`。字距调整与连字交给塑形引擎默认结果。
5. 查找以 `(family, weight, style)` 为单位；本仓库字面都是 `style = normal`，权重来自 `OS/2.usWeightClass`（已由构建脚本写入 400/500/600）。

## 7. 许可证结论

七个字体族全部是 SIL Open Font License 1.1（OFL-1.1），逐字体核对结果如下（`OS/2.fsType` 是用 fontTools 对最终资产实测值）：

| 字体族 | 资产内许可证 | 版权声明 / 保留字体名 | fsType | 修改情况 |
| --- | --- | --- | ---: | --- |
| Inter | `inter/LICENSE.txt` | `Copyright (c) 2016 The Inter Project Authors`；未声明保留字体名 | 0 | 由官方 VF 在官方轴实例化为 400/500/600；仍以 OFL 分发，未使用保留名 |
| Noto Sans SC | `noto-sans-sc/OFL.txt` | `Copyright 2014-2021 Adobe`，`with Reserved Font Name 'Source'` | 0 | 由官方 VF 在 wght 轴实例化为 400/500/600；保留名为 `Source`，分发字体族名为 `Noto Sans SC`，未使用保留名；仍以 OFL 分发 |
| JetBrains Mono | `jetbrains-mono/OFL.txt` | `Copyright 2020 The JetBrains Mono Project Authors`；未声明保留字体名 | 0 | 未修改，官方静态文件 |
| Noto Sans Math | `noto-sans-math/OFL.txt` | `Copyright 2022 The Noto Project Authors (https://github.com/notofonts/math)`；未声明保留字体名 | 0 | 未修改，官方静态文件 |
| Noto Sans Symbols 2 | `noto-sans-symbols-2/OFL.txt` | `Copyright 2022 The Noto Project Authors (https://github.com/notofonts/symbols)`；未声明保留字体名 | 0 | 未修改，官方静态文件 |
| Noto Emoji | `noto-emoji/OFL.txt` | `Copyright 2013 Google LLC`；未声明保留字体名 | 0 | 由官方 VF 在 wght 轴实例化为 400；仍以 OFL 分发，未使用保留名 |
| Noto Color Emoji | `noto-color-emoji/LICENSE.txt`（上游 `2D/fonts/LICENSE`）+ `AUTHORS` | 字体元数据 `Copyright 2022 Google Inc.`；未声明保留字体名 | 0 | 未修改，官方 `NotoColorEmoji_WindowsCompatible.ttf` |

OFL-1.1 允许什么：可以免费使用、研究、复制、合并、嵌入、修改、再分发，也可以随任何软件（开源或闭源、免费或收费）打包、嵌入和销售，只要满足条件。对本项目而言：

1. **随开源项目打包是允许的。** 本项目自身许可证尚未选定不影响字体：OFL 只约束字体软件本身，不要求宿主应用采用 OFL；把字体与应用的产物一起分发属于“bundled with software”，无需额外商业授权或付费。
2. **随附版权声明与许可证文本。** OFL 条件 2）：每一份副本都必须包含版权声明与许可证。仓库已经把每个字体族的许可证与版权文件放在 `assets/fonts/<family>/`；发布应用时安装包必须包含这些文件（例如“关于 → 许可”页与安装目录），不能只把 TTF 放进二进制而丢掉许可证。
3. **不得单独出售字体。** 不能把字体文件本身作为商品出售；随应用分发没有问题。
4. **修改后的字体仍须 OFL，且不得使用保留字体名。** Inter、Noto Sans SC、Noto Emoji 的实例化文件是 OFL 允许的修改版本，继续以 OFL 分发；Noto Sans SC 的保留名是 `Source`，我们的字体里没有使用它；其余字体没有声明保留字体名。
5. **不得用作者名称为修改版背书。** 不要用字体作者、Google、IBM 等名称做推广或暗示背书。
6. **嵌入位。** 七个字体族的 `OS/2.fsType` 都是 0（Installable Embedding，无限制），技术上也允许嵌入 PDF/文档或应用资源；本项目只随应用打包字体文件。
7. **Emoji 的归属。** Noto Color Emoji 的许可证文件在 `2D/fonts/LICENSE`，版权在字体元数据与 `AUTHORS` 中；已一并复制到 `noto-color-emoji/`。上游仓库的构建脚本与 SVG/PNG 图片资源使用 Apache-2.0，但本仓库只分发字体文件与其 OFL 许可证，不分发那些工具/图片。

结论：许可证清晰，允许随开源项目打包与再分发；唯一需要长期落实的工程动作是发布包随附 `assets/fonts/` 中的许可证与版权文本（以及不单独售卖字体）。不需要为字体额外付费或申请授权。

## 8. 打包资产、来源与校验

### 8.1 资产清单

全部在 `assets/fonts/` 下。字体与许可证合计 47,530,769 字节；`build-statics.py` 是复核脚本。SHA-256 于 2026-12-26 对最终落盘文件计算：

| 文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `build-statics.py` | 5647 | `6a844ff14c545a3448880466b04d2d78ef81858483fef2fc48abb39e857ea3ea` |
| `inter/Inter-Regular.ttf` | 342040 | `740ea9bf00b49f59910ab0b0eaad28e1d9425ad6a9c43e7ce608f35d2ba41fb2` |
| `inter/Inter-Medium.ttf` | 342604 | `8d4947e83e20a8476218d08168d32cb5361ed4d66f3598cecb94c2e46ecb3984` |
| `inter/Inter-SemiBold.ttf` | 343292 | `87625383a7301d60d0e853cdbb1634bfc54492134ec1faa43d6b6014f8335996` |
| `inter/LICENSE.txt` | 4380 | `262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a` |
| `noto-sans-sc/NotoSansSC-Regular.ttf` | 10596584 | `5c96a8391265bfca2454db9650c31c4aa654321cb91d1f88624acbbbeb0ef2db` |
| `noto-sans-sc/NotoSansSC-Medium.ttf` | 10589740 | `de8ccebccbf3d758ec943983cc043608c2837568e6047c2ea549b0b2b492bf64` |
| `noto-sans-sc/NotoSansSC-SemiBold.ttf` | 10586224 | `14fad89a49508c18c1e75a34cc94c153c4293d95f0cf3ac4d257690d8ff4e2dd` |
| `noto-sans-sc/OFL.txt` | 4388 | `1c05c68c34f9708415aada51f17e1b0092d2cea709bf4a94cd38114f9e73d7d9` |
| `jetbrains-mono/JetBrainsMono-Regular.ttf` | 273900 | `a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f` |
| `jetbrains-mono/JetBrainsMono-Medium.ttf` | 273860 | `31c92d01a8a08528b718a43addf0ad3df0af2ca4b7b3290a452f70f358e14d3d` |
| `jetbrains-mono/JetBrainsMono-SemiBold.ttf` | 277092 | `1b3bfa1ed5665a4ce3f9feb68d2d4e40e70bf8b4b7d9a3edd418f321b4e166a0` |
| `jetbrains-mono/OFL.txt` | 4399 | `30f0c136e3c88e422d0791acd97238870f9054a9729bc34cf2ff0d4ed8cac4ad` |
| `noto-sans-math/NotoSansMath-Regular.ttf` | 1015396 | `3f495fe933c06786e4d5f6d86b8ee70b6753a68ee3b9d87528726de0f6e2c47d` |
| `noto-sans-math/OFL.txt` | 4380 | `403a95275b469061b7d4371c328e0ada3bc7d63328abe2e88aad5cd243b2fe21` |
| `noto-sans-symbols-2/NotoSansSymbols2-Regular.ttf` | 1233128 | `7d5fb73b7ca67a6798101741f5d280a3d016a56a197afcd4199dbb57b4b82a21` |
| `noto-sans-symbols-2/OFL.txt` | 4383 | `b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0` |
| `noto-color-emoji/NotoColorEmoji_WindowsCompatible.ttf` | 10739048 | `2c7ede2f5438f9c1da098778bd681535933a345334008bb03fc51119f6b1cd72` |
| `noto-color-emoji/LICENSE.txt` | 4301 | `6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2` |
| `noto-color-emoji/AUTHORS` | 364 | `451de3fcfd07574e43cb5131f7a6cc688372fa8b1d4f52c26d1a3f7ce03aff32` |
| `noto-emoji/NotoEmoji-Regular.ttf` | 886936 | `718c47311ed78027e8b60c1fc3469010002abd713d7333ca4c264fd1fae0ce1d` |
| `noto-emoji/OFL.txt` | 4330 | `500bb1ccf43df7bbb522112f9133a52b16e1c35e809632f5d8609b179152de5b` |

`assets/fonts/README.md` 记录了同样的清单与来源，供资产目录自身自描述。

### 8.2 来源、版本与下载过程

| 字体 | 版本 | 上游固定点 | 文件与 URL |
| --- | --- | --- | --- |
| Inter | 4.001（`v4.1`） | `rsms/inter` tag `v4.1`（commit `e3a3d4c57d5ecc01453a575621882a384c1995a3`） | 源 `docs/font-files/InterVariable.ttf`，SHA-256 `4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf`；`https://github.com/rsms/inter/blob/v4.1/docs/font-files/InterVariable.ttf`；许可证 `https://github.com/rsms/inter/blob/v4.1/LICENSE.txt` |
| Noto Sans SC | 2.004 | `notofonts/noto-cjk` main commit `f8d157532fbfaeda587e826d4cd5b21a49186f7c`；`google/fonts` 元数据记录的上游 commit `523d033d6cb47f4a80c58a35753646f5c3608a78` | 源 `Sans/Variable/TTF/Subset/NotoSansSC-VF.ttf`，SHA-256 `d68bafcb48a2707749396aa12bbbd833cb70401f3a9a689fd2902c7e0d295964`；`https://github.com/notofonts/noto-cjk/blob/f8d157532fbfaeda587e826d4cd5b21a49186f7c/Sans/Variable/TTF/Subset/NotoSansSC-VF.ttf`；许可证 `OFL.txt` 取自 `google/fonts` commit `d50d12f162efc7bde4ce60f64b03949c56c9f317` 的 `ofl/notosanssc/OFL.txt` |
| JetBrains Mono | 2.304 | `JetBrains/JetBrainsMono` tag `v2.304`（commit `cd5227bd1f61dff3bbd6c814ceaf7ffd95e947d9`） | `fonts/ttf/JetBrainsMono-{Regular,Medium,SemiBold}.ttf` 与 `OFL.txt`；`https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304` |
| Noto Sans Math | 3.000 | `google/fonts` commit `d50d12f162efc7bde4ce60f64b03949c56c9f317` | `ofl/notosansmath/NotoSansMath-Regular.ttf` 与 `OFL.txt`；`https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosansmath` |
| Noto Sans Symbols 2 | 2.008 | 同上 | `ofl/notosanssymbols2/NotoSansSymbols2-Regular.ttf` 与 `OFL.txt` |
| Noto Emoji | 3.002 | 同上 | 源 `ofl/notoemoji/NotoEmoji[wght].ttf`，SHA-256 `de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551`；`OFL.txt` 同目录；`https://github.com/google/fonts/blob/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notoemoji/NotoEmoji%5Bwght%5D.ttf` |
| Noto Color Emoji | 2.057（`GOOG;noto-emoji:20260911`） | `googlefonts/noto-emoji` commit `3f09871afd5de7289104b2feb6192f5c196af32a`（2026-12-15 的 main；最新发布 tag 为 `v2026-09-24-unicode18_0`） | `2D/fonts/NotoColorEmoji_WindowsCompatible.ttf`；`https://github.com/googlefonts/noto-emoji/blob/3f09871afd5de7289104b2feb6192f5c196af32a/2D/fonts/NotoColorEmoji_WindowsCompatible.ttf`；许可证 `2D/fonts/LICENSE` 复制为 `LICENSE.txt`，另有 `AUTHORS` |

下载过程与网络情况：

- 网络可达，但 GitHub 较不稳定：未认证 GitHub API 很快触发速率限制（403）；`raw.githubusercontent.com` 大文件很慢（约 6 KB/s 并会重置）；`github.com` 的 release zip 下载（Inter 34 MB）在 10 分钟里只到 80 KB 而超时；`api.github.com` 的 release 元数据与 `git ls-remote` 可用。
- 最终改用 jsDelivr 的 GitHub 镜像 `https://cdn.jsdelivr.net/gh/<owner>/<repo>@<tag|commit>/<path>` 下载全部字体与许可证（速度足够；tag/commit 与上表固定点一致）。Noto Color Emoji 在 jsDelivr 的 `@main` 路径上曾返回 63 字节“Invalid URL”文本，首次用 `@main` 与断点续传得到的 10.7 MB 文件实际上不是字体；检查魔数发现后改用短 commit 路径 `@3f09871/2D/fonts/NotoColorEmoji_WindowsCompatible.ttf` 重新下载，得到 `00 01 00 00` 开头、带 `CBDT/CBLC` 表的有效 sfnt，SHA-256 `2c7ede…` 与清单一致。这次问题说明落盘后必须用魔数与 fontTools 复核，报告中的校验值均由最终有效文件计算。
- 下载日期：2026-12-26。源文件没有提交到仓库，只记录 URL 与 SHA-256；资产中保存的是最终分发文件。

### 8.3 静态实例化

Inter、Noto Sans SC、Noto Emoji 的静态字重由 `assets/fonts/build-statics.py` 从官方可变字体实例化得到：

- Inter：`opsz=14`、`wght=400/500/600`；Noto Sans SC：`wght=400/500/600`；Noto Emoji：`wght=400`。
- 工具：fontTools 4.60.1，`fontTools.varLib.instancer`；脚本随后统一名称表（ID 16/17 排版家族与子族、ID 1/2 旧式家族与 Regular、ID 4 全名、ID 6 PostScript 名、ID 21/22 WWS、ID 25）、`OS/2.usWeightClass` 与 `fsSelection`、`head.macStyle`，删除 `fvar`（以及存在的 `STAT`），固定 `head.modified=0` 并关闭时间戳重算。
- 2026-12-26 已实际重跑脚本复核：7 个实例化 TTF 的 SHA-256 与上表一致；上游静态字体（JetBrains Mono 三档、Noto Sans Math、Noto Sans Symbols 2、Noto Color Emoji）原样复制、字节未变。
- 结果元数据：Inter 的三个族 `OS/2.usWeightClass` 为 400/500/600，ID 16 = `Inter`，ID 17 = Regular/Medium/SemiBold；Noto Sans SC 为 400/500/600，ID 16 = `Noto Sans SC`；Noto Emoji 400；全部 `fsType=0`、`fvar` 不存在。

## 9. CSS / token 建议写法

`themes/base.css` 由 theme-base 负责；本任务只给建议值。按 tokens.md §3.7，`FontStack` 在 CSS 里是方括号包裹的双引号字符串列表，通用族名也写成普通字符串放在末尾；列表不得为空、不得有重复项、每项不得为空白。写进 `themes/base.css` 的 `:root` 规则：

```css
/* 字体角色：有序 FontStack，顺序即逐字形回退顺序（typography.md §2）。 */
--font-ui: ["Inter", "Noto Sans SC", "Noto Sans Math", "Noto Sans Symbols 2", "Noto Color Emoji", "Noto Emoji", "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei UI", "SimSun-ExtB", "sans-serif"];
--font-mono: ["JetBrains Mono", "Noto Sans SC", "Noto Sans Math", "Noto Sans Symbols 2", "Noto Color Emoji", "Noto Emoji", "Consolas", "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei UI", "SimSun-ExtB", "monospace"];
--font-emoji: ["Noto Color Emoji", "Noto Emoji", "Noto Sans Symbols 2", "Noto Sans Math", "Noto Sans SC", "Segoe UI Emoji", "Segoe UI Symbol", "Microsoft YaHei UI", "sans-serif"];
```

`type.*` 排版角色通过 `font_family` 引用它们：`type.heading` / `type.title` / `type.body` / `type.bodystrong` / `type.label` / `type.caption` 引用 `var(--font-ui)`，`type.code` 引用 `var(--font-mono)`。`font.emoji` 不由现有七个 `type.*` 角色直接引用，供组件/排版在 emoji 呈现序列上按需选取（见 §10）。

不建议：

- 不要在 `FontStack` 里写文件路径、字重后缀（如 `Inter-SemiBold` 文件名）或旧式家族名 `Inter SemiBold`；族名是 ID 16 的排版家族名。
- 不要把系统字体放在打包字体前面；不要用 `Inter` 里已有的字形去承担 emoji 呈现（见 §10）。
- 不要把 `font.emoji` 链写成只有 `Noto Color Emoji`：没有单色回退和符号回退时，彩色字体不覆盖的图形字符与渲染器回退会变成缺字方框。

## 10. 交给 M4 typography 与 M3 预检的实施要点与风险

1. **字体注册表按 ID 16 分组。** 本仓库分发的静态字体里，非 Regular 字重的旧式家族名（name ID 1）是 `Inter Medium`、`Inter SemiBold`、`Noto Sans SC Medium`、`Noto Sans SC SemiBold` 等，而 `FontStack` 用的是 ID 16 的 `Inter`、`Noto Sans SC`；JetBrains Mono 的 Regular 没有 ID 16（ID 1 = `JetBrains Mono`）。注册表应优先用 ID 16/17，没有时回退 ID 1/2，再用 `OS/2.usWeightClass` 建 `(family, weight, style)` 索引，否则 500/600 字重会变成独立家族而被判定“缺字体”。如果底座（GPUI/iced）的字体枚举只暴露旧式家族名，适配层必须在注册时把 ID 16 作为规范家族名建立别名。
2. **Emoji 呈现优先于文字回退。** 见 §5 的发现：Inter 有 `U+2764` ❤ 与 `U+2713` ✓，Noto Sans SC 有 `U+2600` ☀ 与 `U+26A0` ⚠。排版层应把以下内容整体交给 `font.emoji` 解析（或把 Noto Color Emoji 提到文字链之前仅对这些码点/序列）：`Emoji_Presentation=Yes` 的码点、带 `U+FE0F` 的序列、keycap（`U+20E3`）、区域指示符对（`U+1F1E6..U+1F1FF`）、肤色修饰符（`U+1F3FB..U+1F3FF`）与含 `U+200D` 的 ZWJ 序列。建议截图与测量回归夹具至少包含：`❤️`（U+2764 U+FE0F）、`⚠️`（U+26A0 U+FE0F）、`☀️`、`1️⃣`（U+0031 U+FE0F U+20E3）、`🇨🇳`、`👍🏽`、`👨‍👩‍👧‍👦`、`🧑‍💻`、`⭐`、`✅`、`❌`；夹具同时覆盖纯文字 `✓` 与 `❤`（不带 VS16）以确认文字呈现仍走文字字体。
3. **彩色 emoji 的格式风险必须在 M3 实测。** Noto Color Emoji 是 CBDT/CBLC 彩色位图 + `glyf`/`GSUB`，不是 COLR/CPAL。上游 README 说明 Windows 10 Anniversary Update 起在 Chrome/Edge 支持 CBDT；GPUI 0.3.0 的 DirectWrite 文本系统与 iced 0.14 的 cosmic-text 是否能画彩色位图字形、还是只能画 `glyf` 回退或空白，需要两个预检分别截图验证。若某底座不能画 CBDT，适配层应把 `Noto Color Emoji` 视为不可用并继续到 `Noto Emoji` 单色字形，而不是绘制空白/缺字方框；同时记录这一差异对 M3 公平比较的影响。
4. **系统回退仅用于缺字。** 链里的 `Segoe UI Symbol`、`Segoe UI Emoji`、`Microsoft YaHei UI`、`SimSun-ExtB`、`Consolas` 是 Windows 系统字体，不能保证其它平台存在；主字体加载失败必须报错（typography §2.2），不得因为链里有这些名字就退到系统字体。确定性截图测试的夹具必须全部由打包字体覆盖；专门测系统回退的用例要显式标记测试环境（当前 Windows 镜像）。
5. **字重缺失的警告要做去重与分档。** 见 §6；单字面的符号/数学/emoji 字体是常态，不应每帧警告；调试构建按 `(family, requested_weight)` 去重，发布构建静默。
6. **字体资产体积与更新。** 资产合计约 45.3 MiB，其中 Noto Sans SC 三档约 31.8 MB，Noto Color Emoji 约 10.7 MB。未做字符子集化以保留中文完整性；未使用 Git LFS，字体以普通二进制提交。后续升级字体时要同步更新 `assets/fonts/README.md` 的版本、URL、SHA-256 与 `docs/notes/` 的新日期记录，并用脚本重生成实例化字重。
7. **可复核性的边界。** 字符覆盖是本记录固定测试集的抽样结果，不是全 Unicode 穷举；实例化版本固定为 fontTools 4.60.1，换 fontTools 版本可能改变头部或表顺序，哈希以本清单为准。Inter 的 `opsz=14` 是 UI 光学尺寸；若未来给大标题引入 `type.display` 并需要 Inter Display 光学尺寸，需另加 `opsz=32` 的实例，不在本次范围。
8. **未改动项。** `themes/base.css` 没有改（theme-base 落盘 `font.*`）；设计文档没有改（`FontStack` 契约已在 tokens.md/typography.md 中）；根 Cargo.toml、AGENTS.md、roadmap、todo 均未改。`font.emoji` 在排版中的接线与 M4 的字体注册表/字重回退实现是后续任务，不在本任务交付范围。

## 11. 复核方法与结果

- 覆盖检查：用临时安装的 fontTools 4.60.1 读取每个字体所有 Unicode `cmap`，对照 §5 的测试集逐码点判定；可复现脚本见本记录 §5 的测试集与 `assets/fonts/README.md` 的来源表。
- 名称/字重/嵌入位检查：逐字体读取 `name` ID 1/2/4/6/16/17、`OS/2.usWeightClass`、`OS/2.fsType`、`OS/2.fsSelection`、`maxp.numGlyphs` 与 `fvar`/`STAT` 是否存在；结果见 §8.1 与 §6 的元数据说明。
- 校验值：用 Python `hashlib.sha256` 对 `assets/fonts/` 全目录计算；也可用 `Get-ChildItem -Recurse -File assets/fonts | Get-FileHash -Algorithm SHA256`。
- 构建脚本复核：`PYTHONPATH=<fonttools> python assets/fonts/build-statics.py <sources-dir>` 重跑后，7 个实例化 TTF 的哈希与 §8.1 一致；四个上游静态字体未变。
- 系统字体存在性：`Get-ChildItem C:/Windows/Fonts` 过滤 `segoeui|seguiemj|seguisym|msyh|simsunb|consola|cascadia`，确认 §4 列出的系统回退字体均存在。
- 本任务没有运行 Cargo 检查：改动只在 `docs/notes/` 与 `assets/fonts/`，不涉及 Rust 代码、Cargo 清单或主题文件；资产校验与字体元数据检查已覆盖本次交付。

## 12. 遗留项

- theme-base 把 §9 的 `--font-ui` / `--font-mono` / `--font-emoji` 写入 `themes/base.css`，并让 `type.*` 引用它们（lead 已安排）。
- M3 预检：GPUI 0.3.0 与 iced 0.14 实测 Noto Color Emoji 的 CBDT 彩色字形、Inter/Noto 静态字重匹配与字体回退；把结论反馈给 M4。
- M4 typography：按 ID 16 建家族索引；实现 emoji 呈现序列优先走 `font.emoji`；实现 §6 的缺失字重策略与调试警告去重；从 `assets/fonts/` 注册字体。
- 发布打包：确保安装包包含 `assets/fonts/*/LICENSE.txt|OFL.txt` 与 `AUTHORS`（OFL 条件 2），后续可在应用的“关于/许可”页展示。
- 项目自身许可证仍未选定（路线图中的作者拍板项），与字体 OFL 分发相互独立，不阻塞字体资产使用。
