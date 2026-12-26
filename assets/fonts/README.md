# 格律字体资产

本目录保存格律随应用分发的字体文件、各自的许可证与署名文件，以及生成静态字重的复核脚本。当前三条 `font.*` 字体链、emoji 彩色来源与取舍记录在 [emoji 资产切换记录](../../docs/notes/2026-12-26-emoji-asset-switch.md) 与 [GPUI COLR emoji 实测记录](../../docs/notes/2026-12-26-emoji-colr-probe.md)；历史 [字体选型记录](../../docs/notes/2026-12-26-font-selection.md) 保留原结论，其中 Noto Color Emoji 条目已由 asset 切换记录取代。这里是资产清单与来源事实。

六个字体族为 SIL Open Font License 1.1（OFL-1.1）；Twemoji Mozilla 为字体构建代码 Apache-2.0 + Twemoji 图形 CC-BY 4.0，必须署名并随附许可文本。所有字体的 `OS/2.fsType` 均为 0（无嵌入限制）。发行应用时须随附本目录的许可证、署名与版权文本，且不得单独出售字体文件本身。

## 字体族与角色

| 用途 | 字体族（FontStack 中的名字） | 随仓库分发的字重 | 目录 |
| --- | --- | --- | --- |
| UI 拉丁主字体 | Inter | 400 / 500 / 600 | `inter/` |
| UI 与 Mono 的中文回退（也作 Emoji 最后的中文兜底） | Noto Sans SC | 400 / 500 / 600 | `noto-sans-sc/` |
| Mono 拉丁主字体（等宽） | JetBrains Mono | 400 / 500 / 600 | `jetbrains-mono/` |
| 数学与通用符号回退 | Noto Sans Math | 400 | `noto-sans-math/` |
| 装饰符号、几何图形与对勾等回退 | Noto Sans Symbols 2 | 400 | `noto-sans-symbols-2/` |
| Emoji 彩色主字体（COLRv0，GPUI 0.3.0 可绘制） | Twemoji Mozilla | 400（单一设计） | `twemoji-mozilla/` |
| Emoji 单色回退（也覆盖 Twemoji 不覆盖的键帽与较新 emoji） | Noto Emoji | 400 | `noto-emoji/` |

以下 Windows 系统字体只出现在主题回退链末尾承担缺字回退，不随仓库分发、不能作为主字体：`Segoe UI Symbol`、`Segoe UI Emoji`、`Microsoft YaHei UI`、`SimSun-ExtB`、`Consolas`。它们在当前 Windows 机器上分别对应 `C:/Windows/Fonts/seguisym.ttf`、`seguiemj.ttf`、`msyh.ttc`、`simsunb.ttf`、`consola.ttf`，均已确认存在。

## 文件清单与 SHA-256

下表路径相对本目录；字节数与 SHA-256 按仓库内 LF 换行内容（Git blob）计算，与 `assets/fonts/README.md` 的清单核对方式一致。字体与许可证/署名文件合计 38,295,709 字节（约 36.5 MiB），共 23 个文件；`build-statics.py` 与 `README.md` 不计入该合计。校验值在 2026-12-26 生成并复核。

| 文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `build-statics.py` | 5647 | `6a844ff14c545a3448880466b04d2d78ef81858483fef2fc48abb39e857ea3ea` |
| `inter/Inter-Regular.ttf` | 342040 | `740ea9bf00b49f59910ab0b0eaad28e1d9425ad6a9c43e7ce608f35d2ba41fb2` |
| `inter/Inter-Medium.ttf` | 342604 | `8d4947e83e20a8476218d08168d32cb5361ed4d66f3598cecb94c2e46ecb3984` |
| `inter/Inter-SemiBold.ttf` | 343292 | `87625383a7301d60d0e853cdbb1634bfc54492134ec1faa43d6b6014f8335996` |
| `inter/LICENSE.txt` | 4380 | `262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a` |
| `noto-sans-sc/NotoSansSC-Regular.ttf` | 10,596,584 | `5c96a8391265bfca2454db9650c31c4aa654321cb91d1f88624acbbbeb0ef2db` |
| `noto-sans-sc/NotoSansSC-Medium.ttf` | 10,589,740 | `de8ccebccbf3d758ec943983cc043608c2837568e6047c2ea549b0b2b492bf64` |
| `noto-sans-sc/NotoSansSC-SemiBold.ttf` | 10,586,224 | `14fad89a49508c18c1e75a34cc94c153c4293d95f0cf3ac4d257690d8ff4e2dd` |
| `noto-sans-sc/OFL.txt` | 4388 | `1c05c68c34f9708415aada51f17e1b0092d2cea709bf4a94cd38114f9e73d7d9` |
| `jetbrains-mono/JetBrainsMono-Regular.ttf` | 273,900 | `a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f` |
| `jetbrains-mono/JetBrainsMono-Medium.ttf` | 273,860 | `31c92d01a8a08528b718a43addf0ad3df0af2ca4b7b3290a452f70f358e14d3d` |
| `jetbrains-mono/JetBrainsMono-SemiBold.ttf` | 277,092 | `1b3bfa1ed5665a4ce3f9feb68d2d4e40e70bf8b4b7d9a3edd418f321b4e166a0` |
| `jetbrains-mono/OFL.txt` | 4399 | `30f0c136e3c88e422d0791acd97238870f9054a9729bc34cf2ff0d4ed8cac4ad` |
| `noto-sans-math/NotoSansMath-Regular.ttf` | 1,015,396 | `3f495fe933c06786e4d5f6d86b8ee70b6753a68ee3b9d87528726de0f6e2c47d` |
| `noto-sans-math/OFL.txt` | 4380 | `403a95275b469061b7d4371c328e0ada3bc7d63328abe2e88aad5cd243b2fe21` |
| `noto-sans-symbols-2/NotoSansSymbols2-Regular.ttf` | 1,233,128 | `7d5fb73b7ca67a6798101741f5d280a3d016a56a197afcd4199dbb57b4b82a21` |
| `noto-sans-symbols-2/OFL.txt` | 4383 | `b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0` |
| `noto-emoji/NotoEmoji-Regular.ttf` | 886,936 | `718c47311ed78027e8b60c1fc3469010002abd713d7333ca4c264fd1fae0ce1d` |
| `noto-emoji/OFL.txt` | 4330 | `500bb1ccf43df7bbb522112f9133a52b16e1c35e809632f5d8609b179152de5b` |
| `twemoji-mozilla/Twemoji.Mozilla.ttf` | 1,474,284 | `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e` |
| `twemoji-mozilla/LICENSE.md` | 2172 | `64419edc28e9163204c3be73f835a8dfc34cd6c9b8f7d067bb685f119f839a99` |
| `twemoji-mozilla/Apache-2.0.txt` | 11,358 | `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30` |
| `twemoji-mozilla/CC-BY-4.0.txt` | 18,657 | `9ba9550ad48438d0836ddab3da480b3b69ffa0aac7b7878b5a0039e7ab429411` |
| `twemoji-mozilla/ATTRIBUTION.md` | 2182 | `7e4ef5b10f2e3748a12942e12a7ccd4426f0bc3280a29dee61f44e7b36496816` |

用 PowerShell 复核：`Get-ChildItem -Recurse -File assets/fonts | Get-FileHash -Algorithm SHA256`（Windows 检出时文本文件为 CRLF，磁盘哈希与按 LF blob 计算的清单不同；TTF 为二进制，磁盘哈希与清单一致。可用 `git cat-file blob HEAD:assets/fonts/<path>` 取 LF 内容核对清单）。

## 上游来源与版本

| 字体 | 版本（name ID 5） | 上游与固定点 | 使用的文件 / URL |
| --- | --- | --- | --- |
| Inter | 4.001（发布 `v4.1`） | `rsms/inter`，tag `v4.1`，commit `e3a3d4c57d5ecc01453a575621882a384c1995a3` | 源文件 `docs/font-files/InterVariable.ttf`（SHA-256 `4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf`）；`https://github.com/rsms/inter/blob/v4.1/docs/font-files/InterVariable.ttf`；许可证 `LICENSE.txt`，`https://github.com/rsms/inter/blob/v4.1/LICENSE.txt` |
| Noto Sans SC | 2.004 | `notofonts/noto-cjk`，main 在 2026-12-26 的 commit `f8d157532fbfaeda587e826d4cd5b21a49186f7c`；`google/fonts` 的 `ofl/notosanssc` 记录的上游 commit 为 `523d033d6cb47f4a80c58a35753646f5c3608a78` | 源文件 `Sans/Variable/TTF/Subset/NotoSansSC-VF.ttf`（SHA-256 `d68bafcb48a2707749396aa12bbbd833cb70401f3a9a689fd2902c7e0d295964`）；`https://github.com/notofonts/noto-cjk/blob/f8d157532fbfaeda587e826d4cd5b21a49186f7c/Sans/Variable/TTF/Subset/NotoSansSC-VF.ttf`；许可证 `OFL.txt` 取自 `https://github.com/google/fonts/blob/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosanssc/OFL.txt` |
| JetBrains Mono | 2.304 | `JetBrains/JetBrainsMono`，tag `v2.304`，commit `cd5227bd1f61dff3bbd6c814ceaf7ffd95e947d9` | 未修改的静态文件 `fonts/ttf/JetBrainsMono-{Regular,Medium,SemiBold}.ttf`；`https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304`；许可证 `OFL.txt` |
| Noto Sans Math | 3.000 | `google/fonts` commit `d50d12f162efc7bde4ce60f64b03949c56c9f317` | `ofl/notosansmath/NotoSansMath-Regular.ttf` 与 `OFL.txt`；`https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosansmath` |
| Noto Sans Symbols 2 | 2.008 | `google/fonts` commit `d50d12f162efc7bde4ce60f64b03949c56c9f317` | `ofl/notosanssymbols2/NotoSansSymbols2-Regular.ttf` 与 `OFL.txt`；`https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosanssymbols2` |
| Noto Emoji | 3.002 | `google/fonts` commit `d50d12f162efc7bde4ce60f64b03949c56c9f317` | 源文件 `ofl/notoemoji/NotoEmoji[wght].ttf`（SHA-256 `de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551`）；`https://github.com/google/fonts/blob/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notoemoji/NotoEmoji%5Bwght%5D.ttf`；许可证 `OFL.txt` |
| Twemoji Mozilla | 0.7.0 | `mozilla/twemoji-colr`，release `v0.7.0`（2022-10-28，asset id 82596825）；字体构建代码 Apache-2.0（Copyright 2016-2018 Mozilla Foundation），Twemoji 图形 CC-BY 4.0 | `Twemoji.Mozilla.ttf`（1,474,284 B，SHA-256 `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e`，未修改）；`https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf`；上游 `LICENSE.md` 取自 `https://github.com/mozilla/twemoji-colr/blob/v0.7.0/LICENSE.md`；完整 `Apache-2.0.txt` 取自 `https://www.apache.org/licenses/LICENSE-2.0.txt`，`CC-BY-4.0.txt` 取自 `https://creativecommons.org/licenses/by/4.0/legalcode.txt`；`ATTRIBUTION.md` 为本仓库撰写 |

下载与镜像：Inter、Noto Sans SC、JetBrains Mono、Noto Sans Math、Noto Sans Symbols 2、Noto Emoji 经 jsDelivr 的 GitHub 镜像取得（本机 `raw.githubusercontent.com` 很慢且会重置、`github.com` release zip 超时）。Twemoji Mozilla 的 release 资产经 `gh-proxy.com` 镜像取得（`https://gh-proxy.com/https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf`），SHA-256 与第三方仓库 linebender/vello 记录的 v0.7.0 字体哈希 `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e` 一致。以上 SHA-256 为最终落盘文件的实际值，下载日期 2026-12-26。`noto-color-emoji/`（Noto Color Emoji 2.057 CBDT/CBLC，10,739,048 B）已从本目录移除：GPUI 0.3.0 不能绘制它，见 emoji 资产切换记录。

## 静态实例的生成

Inter、Noto Sans SC、Noto Emoji 的上游在当前版本只发布可变字体（Inter 另有 GitHub release 的静态 TTF，但 release 下载在本机不可用；Noto Sans SC 官方静态 OTF 没有 600 这档）。为了让 `400/500/600` 三档以普通静态字面加载、不依赖渲染器的可变字体支持，这三种族由官方可变字体在官方轴上实例化，未改字形轮廓：

- Inter：`opsz=14`（Text 光学尺寸，对应 UI 的 12–22dp 字号）与 `wght=400`、`500`、`600`。
- Noto Sans SC：`wght=400`、`500`、`600`；不裁剪字符集，保留全部 30,890 个码位。
- Noto Emoji：`wght=400`（该族可变范围 300–700，回退只需要 Regular）。

复现方式：

```text
pip install fonttools==4.60.1
python assets/fonts/build-statics.py <sources-dir>
```

`<sources-dir>` 放入上表三个源文件 `InterVariable.ttf`、`NotoSansSC-VF.ttf`、`NotoEmoji-VF.ttf`。脚本用 `fontTools.varLib.instancer` 实例化后统一名称与元数据：name ID 16/17 写排版家族名与子族名（`Inter` / `Noto Sans SC` / `Noto Emoji` 与 `Regular` / `Medium` / `SemiBold`），ID 1 对非 Regular 字重写成 `Family Style`、ID 2 固定为 `Regular`，`OS/2.usWeightClass` 写 400/500/600，`fsSelection` 只置 REGULAR（OS/2 v4 另置 USE_TYPO_METRICS），`head.macStyle=0`，删除 `fvar`/`STAT`，固定 `head.modified=0` 并关闭时间戳重算。因此同一 fontTools 版本与同一源文件重复运行得到逐字节相同的 TTF（2026-12-26 已实测：脚本重跑后 7 个实例文件的 SHA-256 与本表一致）。源文件本身不提交到仓库，只有 URL 与 SHA-256。

其余字体（JetBrains Mono、Noto Sans Math、Noto Sans Symbols 2、Twemoji Mozilla）是上游静态文件，原样复制、未修改。

## 字体注册表与排版层必须知道的几点

1. **按排版家族名分组。** Medium/SemiBold 的旧式家族名（name ID 1）是 `Inter Medium`、`Noto Sans SC SemiBold` 这类名字；`FontStack` 里的名字是 ID 16 的排版家族名 `Inter`、`Noto Sans SC`、`JetBrains Mono`、`Noto Emoji`。注册表应优先用 ID 16/17（没有 ID 16 时退回 ID 1/2），再用 `OS/2.usWeightClass` 建 `(family, weight, style)` 索引。JetBrains Mono 的 Regular 没有 ID 16，`Noto Sans Math`、`Noto Sans Symbols 2`、`Twemoji Mozilla` 也没有 ID 16，这些家族的 ID 1 就是 `FontStack` 中的名字。
2. **Emoji 呈现序列整体优先走 `font.emoji`。** Inter 自带 `U+2764`（❤）、`U+2713`（✓）等带文字呈现的字形，Noto Sans SC 自带 `U+2600`（☀）、`U+26A0`（⚠）等。按“逐字形取回退链第一个有字形的字体”，`❤️`、`⚠️` 会先在文字字体命中而画成单色字形。排版层需要把 Emoji_Presentation 码位、带 `U+FE0F` 的序列、keycap、区域指示符、肤色修饰符与 ZWJ 序列作为一个用户感知字符整体交给 `font.emoji`，不要先查文字链；默认文字呈现的 `✓`、不带 VS16 的 `❤` 仍走文字字体。
3. **彩色源是 Twemoji Mozilla（COLRv0），键帽与新 emoji 显式回退 Noto Emoji。** GPUI 0.3.0 的 DirectWrite 路径能绘制 COLRv0（`Twemoji.Mozilla.ttf`），不能绘制 COLRv1 paint 与 CBDT/CBLC（`NotoColorEmoji` 与 `Noto-COLRv1` 均实测无墨迹，二者不分发）。DirectWrite 回退只查系统字体集合，经 `add_fonts` 注册的打包字体只能作为主字体；因此 Twemoji 不覆盖的键帽 `1️⃣`（DirectWrite 下塑形为两个无彩色层字形）与较新 emoji 必须由排版层按 FontStack 显式改选 `Noto Emoji` 单色，不能只依赖后半段链或系统回退。
4. **Emoji 运行固定 400 字重。** Twemoji 只有 Regular 一个字面；GPUI/DirectWrite 在请求 600 时会对它模拟加粗（实测 ink 11,551→12,018），与“合成粗体默认不启用”冲突。排版层路由 emoji 运行时应把字重固定为 400，不随所在排版角色的 600/500 变化。

## 许可证与署名约束

- Inter、Noto Sans SC、JetBrains Mono、Noto Sans Math、Noto Sans Symbols 2、Noto Emoji 均为 OFL-1.1：随应用分发时保留各自的许可证与版权声明即可；不得单独出售字体；修改字体后仍须以 OFL 分发且不得使用保留字体名。Noto Sans SC 的 OFL 声明保留名 `Source`，与本仓库字族名 `Noto Sans SC` 不冲突；其余 OFL 字体未声明保留字体名。逐条依据见 [字体选型记录](../../docs/notes/2026-12-26-font-selection.md) §7。
- **Twemoji Mozilla**：字体构建代码 Apache-2.0（Copyright 2016-2018 Mozilla Foundation），Twemoji 图形 CC-BY 4.0。发布应用时必须在“关于 → 许可”或等价可查看位置随附 `twemoji-mozilla/LICENSE.md`、`Apache-2.0.txt`、`CC-BY-4.0.txt` 与署名（见 `twemoji-mozilla/ATTRIBUTION.md`）：署名须给出 Twemoji 与 CC-BY 4.0 的归属及许可链接、注明字体文件未修改，且不得暗示 Twitter/X 或 Mozilla 对产品背书。不得在字体之上附加限制他人行使许可权利的法律条款或技术措施。
- 字体文件原样分发，不修改（改字体需按各许可重新核对保留名/署名）。
