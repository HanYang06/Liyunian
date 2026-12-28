# iced 0.14 M3 擂台记录（真实 token 核与主题的模拟页面）

- 日期：2026-12-26
- 分支 / worktree：`task/m3-iced-arena`（`D:/Project/Liyunian-worktrees/m3-iced-arena`），从 main `ea79351` 切出
- 任务：共享任务 `task-18`「M3 擂台 iced：真实 token 核与主题的模拟页面」（Timeline `tree-d6410adbbe657be9 / m3-arena`）
- 性质：一次性选型原型，不是生产架构，也不导出可交付 API；数值是 debug 构建下的一次性测量，不是性能预算。

## 1. 做了什么

在现有 `experiments/iced/` 工作区（独立 `[workspace]`，不加入根 workspace）里新增 `arena/` crate，用 main 上真实的 `gelv-token` 与 `gelv-theme`（path 依赖）以及真实 `themes/` 与 `assets/fonts/`，搭了一张 1200×800 的模拟工作台并按 `ui-foundation.md` §6 的同口径测量：

- 页面：统一收件箱（10,000 项虚拟列表）、阅读器（长中文 + 嵌入正文图像 + 回复输入）、快速捕获、命令面板、删除确认模态、“移动到”浮层、排版/颜色/抬升素材页；
- 四个配色 profile（light、dark、light-high、dark-high）× 有效缩放 100/125/150/200%；
- 真实 token 核冒烟（CSS/JSON/TOML、覆盖顺序、prepare 拒绝、传播）；
- 字体/emoji 探针（包括打包 Noto Color Emoji 的 CBDT 彩色字形）；
- 基准（启动、帧/输入开销、虚拟列表行数与跳转）；
- 真实窗口内存与 UIA 冒烟。

交付物：

- 源码：[experiments/iced/arena/](../../../experiments/iced/arena/)（`src/` 约 3,900 行 + `tests/state.rs` 86 行；入口 `bin/arena.rs`）
- 脚本：[scripts/arena-run.ps1](../../../experiments/iced/scripts/arena-run.ps1)、[arena-memory.ps1](../../../experiments/iced/scripts/arena-memory.ps1)、[arena-uia.ps1](../../../experiments/iced/scripts/arena-uia.ps1)
- 证据：[experiments/iced/evidence/arena/](../../../experiments/iced/evidence/arena/)（analysis / screenshots / logs）
- 本记录。

## 2. 环境与版本

- 机器：`LAPTOP-SOU5D0PL`，Windows 11 专业版 `10.0.26300`，i7-11800H（8C/16T），NVIDIA RTX 3050 Laptop（驱动 32.0.16.1091）+ Intel UHD。
- rustc 1.99.0 / cargo 1.99.0；实验工作区独立 `Cargo.lock`。
- iced 0.14.0（锁文件解析到 iced_winit 0.14.1、iced_widget 0.14.2、iced_tiny_skia 0.14.1、iced_graphics/renderer/runtime/core 0.14.0、wgpu 27.0.1、winit 0.30.13、cosmic-text 0.15.0、fontdb 0.23.0、tiny-skia 0.11.4）。
- 真实 token/theme：`gelv-token 0.1.0`、`gelv-theme 0.1.0`（main `ea79351`，含 `font.*` 已落盘的 `themes/base.css` 与四份配色）。
- 证据：[evidence/arena/logs/environment.txt](../../../experiments/iced/evidence/arena/logs/environment.txt)、[resolved-versions.txt](../../../experiments/iced/evidence/arena/logs/resolved-versions.txt)。

## 3. 模拟页面与场景

基础骨架：顶栏（品牌、当前 profile 徽标、命令面板按钮）+ 主体。主体按真实断点 token 选择完整方案：

| 有效缩放 | 逻辑视口 | 尺寸类（断点 640 / 1024） | 布局 |
| --- | --- | --- | --- |
| 100% | 1200×800 | Expanded | 侧栏（邮箱列表 + 快速捕获）+ 收件箱 + 阅读器 |
| 125% | 960×640 | Medium | 收件箱（含快速捕获）+ 阅读器 |
| 150% | 800×533.3 | Medium | 收件箱（含快速捕获）+ 阅读器 |
| 200% | 600×400 | Compact | 单栏阅读器（回复输入仍在；快速捕获收起） |

页面使用的内容/控件全部来自真实 token：颜色角色（42 个中的 39 个在页面使用，其余用于探针/清单）、`space.*`、`size.control.*`、`radius.*`、`border.1`、`type.*` 七个排版角色、`font.ui/mono/emoji`、`elevation.raised/overlay/modal`（flat 仅做对照）。按钮的 hover/pressed/selected 状态由真实 `color.state.*` 按 sRGB source-over 合成，没有写死状态色。几何、间距与圆角由 `ArenaTheme::dp/c` 读取；主题切换只换快照，几何不变（matrix 中四个 profile 的 `list_viewport_h / reader_body_h` 一致）。

**场景**（`Scene`）：

- `workspace`：主工作台。收件箱虚拟列表只实现“视口覆盖 + overscan 4”的行；右侧阅读器显示选中邮件的主题、长中文正文、嵌入的正文图像、回复输入；左下/中栏有快速捕获；顶栏有命令面板按钮。
- `scrolled`：收件箱滚到第 9000 项附近（用 `scrollable::scroll_to` 操作真实滚动状态），选中邮件 9002。
- `palette`：命令面板打开（scrim + elevation.overlay 面板 + 搜索框 + 7 条命令 + 选中行）。
- `modal`：删除确认模态打开（scrim + 居中 elevation.modal 面板 + 取消/删除按钮，取消按钮画自建焦点环）。
- `popover`：“移动到”浮层打开。浮层用 `Float::translate` 走 iced 的 overlay 通道，画在窗口层、跨过列表与阅读器的分界、盖在基础内容之上（不是普通子布局）。
- `typography`：排版/颜色/抬升/嵌入素材页：七个 type 角色样例、长中文与 URL 断行、`Shaping::Advanced` 的 UI 字体栈、显式 Noto Color Emoji / Noto Emoji / Segoe UI Emoji 对照、`elevation.raised/overlay/modal` 卡片、10 个颜色角色色块、嵌入正文图像。

**截图**：`matrix` 生成 36 张 1200×800 PNG——`workspace-<profile>-<100|125|150|200>.png`（16 张）+ `scrolled/palette/modal/popover/typography-<profile>-100.png`（20 张）。全部在 [evidence/arena/screenshots/](../../../experiments/iced/evidence/arena/screenshots/)，元数据（尺寸、逻辑视口、尺寸类、实现行数、accent/canvas、SHA-256）在 [analysis/matrix.json](../../../experiments/iced/evidence/arena/analysis/matrix.json)。

**调用处样式量 / 自写部分**：

- 页面不出现裸颜色/字号/间距/圆角/阴影 token 值；文字走 `text_with` / `line_text` 两个 helper（从 `type.*` 取字体、字号、行高、字重），按钮统一由 `btn(theme, kind)` 从 token 合成四态配色，输入框走 `input_style(theme)`，滚动条走 `scroll_style(theme)`。
- 自写控件/绘制：`ElevationBackdrop`（约 100 行自定义 Widget，多次 `fill_quad` 画多层阴影再画表面与边线——因为 iced 的 `Shadow` 每 quad 只有一个且没有 spread）、`ring_wrap` 焦点环、`popover_panel` + `Float` 浮层、虚拟列表、`EditField` 撤销栈、按脚本选族与字体注册。
- 页面里的**结构字面量**（不是设计值，均已注释）：物理视口 1200×800、侧栏宽 208、overscan 4 与 10000 项总数、列表宽度比例 0.42/0.40 及若干 min/max clamp、命令面板宽 560、模态宽 420、浮层宽 200、素材卡片 180×84、色块 96×28、标签列宽 132/250、嵌入图像 360×72、快速捕获上限 5。颜色、字号、行高、间距、圆角、边线、阴影、断点、层级、时长/缓动没有写死（断点用于选方案，时长/缓动在 arena 中未被动画消费，仅由 token 冒烟/快照验证）。
- 量级：`page.rs` 1,801 行、`app.rs` 314、`model.rs` 378、`theme.rs` 374、`harness.rs` 335、`probes.rs` 1,209、`tokens.rs` 251、`bin/arena.rs` 234、`tests/state.rs` 86。页面+状态+主题换算约 2,900 行，说明在 iced 上搭这套 UI 的适配层不是“薄封装”。

## 4. Token 系统冒烟

`arena --mode tokens` 共 13 项检查，**13/13 通过**（[analysis/tokens.json](../../../experiments/iced/evidence/arena/analysis/tokens.json)）：

| 检查 | 结果 |
| --- | --- |
| 四个真实 profile 经 `ThemeBundle::from_theme_dir + prepare_all` | 全过；每个 profile：106 个 token、`complete=true`、`pending=0`、语义检查 24 条、引用检查 24 条、对比度矩阵 265 项（13 项豁免、0 失败）；`elevation.raised/modal` 各 2 层，`raised` 的 surface/border/contact 分别等于 `color.bg.raised / color.border.subtle / color.shadow.contact` |
| `font.* / type.* / elevation.*` 真实落盘 | `font.ui` 首族 Inter，`font.mono` 首族 JetBrains Mono，`font.emoji` 首族 Noto Color Emoji；`type.body` 14/22/400，`type.code` 首族 JetBrains Mono，`type.heading` 22/600，`type.bodystrong` 600；`elevation.raised` 2 层、surface/border 配对正确 |
| 派生引用解析 | `text.onaccent = accent.onaccent`、`text.inverse = bg.surface`、`focus.ringoffset = bg.surface` |
| CSS / JSON / TOML 标量等价 | 六项标量（颜色、space、radius、duration、opacity、font.ui）三种源结果完全一致 |
| CSS / JSON 复合值等价 | `type.body`（含 tracking）与 `elevation.raised`（两层 shadow-layer，含负 spread）的 `$type` 映射与 CSS `text-style(...)/elevation(...)` 完全一致 |
| 覆盖顺序 | 后挂载的 override 生效（accent.default `#b45309ff`、accent.hover `#92400eff`、space.5 20dp、radius.4 16dp）；override 先挂载时被 base/light 覆盖，等于 normal；`text.onaccent` 不随 accent.default 变 |
| prepare 拒绝缺失 token | `stage=prepare`、`key=color.does.not.exist`、message `required token is missing` |
| prepare 拒绝类型不符 | 把 `color.bg.canvas` 当 `Length` 请求：`stage=prepare`、expected_type `Length` |
| prepare 拒绝缺少引用目标 | `--color-text-inverse: var(--color-does-not-exist)`：`stage=merge`、key `color.text.inverse` |
| prepare 拒绝复合字段缺失 | `type.body` 缺 `font_family`：`stage=prepare`、`field_path=font_family` |
| JSON 源类型错误 | 颜色写成数字：`stage=prepare`、key `color.bg.canvas` |
| override 精确改变预期 token | 只改 `color.accent.default、color.accent.hover、radius.4、space.5`；42 个颜色里其余不变；30 个长度里其余不变；派生 `text.onaccent` 不变 |
| light 与 dark 配色不同 | 42/42 个颜色角色不同 |

结论：M1.5 的 CSS 适配器、复合值（FontStack/TextStyle/Elevation/ShadowLayer）与 `gelv-theme` 的语义校验、对比度矩阵在真实主题上全部可用；arena 的页面消费链路（`ArenaTheme`）只读已预热快照。

## 5. 字体、emoji 与渲染链路

- 打包字体从 `assets/fonts/` 读取并注册进 iced 的全局字体系统（`iced_graphics::text::font_system().write().load_font`）：13 个 TTF（Inter×3、JetBrains Mono×3、Noto Sans SC×3、Noto Color Emoji、Noto Emoji、Noto Sans Math、Noto Sans Symbols 2）。字体系统共 **166** 个族名；关心族的 face 数：Inter 3、JetBrains Mono 3、Noto Sans SC 5（其中含系统里同名族，需在可移植基线里排除）、Noto Color Emoji 1、Noto Emoji 1、Noto Sans Math 1、Noto Sans Symbols 2 1、Segoe UI Emoji 1、Microsoft YaHei UI 6。
- **iced 全局字体系统的限制**：`Font` 只有一个 `Family`，全局 `FontSystem` 在 iced 内部以 `OnceLock` 构造，回退表固定为 cosmic-text 的 Windows PlatformFallback；不能按 `themes/base.css` 里 `font.ui / font.mono / font.emoji` 的有序 FontStack 逐字形回退。arena 的绕法：把打包字体装入 fontdb；页面文字按“整段是否含 CJK”选族（含 CJK → 打包 Noto Sans SC；纯拉丁 → 互操作 Inter / JetBrains Mono）；emoji 只有显式指定族名时才是打包字体。真实 M4 排版层应自建 cosmic-text `FontSystem` + 自定义 `Fallback`（预检记录已确认二者公开），不要沿用这个绕法。
- **emoji 探针**（`arena --mode typography`，tiny-skia 无头，[analysis/typography.json](../../../experiments/iced/evidence/arena/analysis/typography.json)）：

| 显式族 | 结果 | 墨迹像素 / 彩色像素（彩度>24） |
| --- | --- | --- |
| Noto Color Emoji（打包，CBDT/CBLC 彩色位图） | **彩色** | 5,357 / 3,973 |
| Noto Emoji（打包，单色） | 单色 | 2,478 / 0 |
| Segoe UI Emoji（系统，对照） | 彩色 | 4,227 / 3,990 |
| Noto Sans SC（未显式指定 emoji 族） | 彩色（经平台回退拿到系统彩色 emoji） | 3,698 / 2,809 |
| Inter（未显式指定 emoji 族） | 彩色（同上） | 3,491 / 2,184 |

  即 **Noto Color Emoji 的 CBDT 位图彩色字形在 iced 0.14（tiny-skia 无头）下可以正常显示**，不需要降级到单色 Noto Emoji；但 UI 字体栈里的 emoji 回退走的是系统 Segoe UI Emoji（font.emoji 顺序不生效）。样本见 [screenshots/emoji-noto-color-emoji.png](../../../experiments/iced/evidence/arena/screenshots/emoji-noto-color-emoji.png) 与 `typography-light-100.png`。
  注意：emoji 探针只跑了 tiny-skia；wgpu 无头/真实窗口没有单独做像素统计。
- 中文排版：长中文段落用 `type.body`（14/22/400）换行正常，无缺字方框；标点与行高来自排版角色；`Wrapping::Word` 默认。省略号/最大行/字距（`tracking`）/基线 API  iced 仍没有：收件箱主题/预览的截断是 `fit_text` 在**数据层**按估算宽度预截（加 `…`），不是排版层省略号；所有 `type.*` 的 tracking 目前是 0dp，忽略无可见差异。`shaping` 统一显式设 `Shaping::Advanced`（绕开默认 Auto 对纯 ASCII 用 Basic）。

## 6. 测量数字

所有数字来自 [analysis/bench.json](../../../experiments/iced/evidence/arena/analysis/bench.json)、[analysis/memory.json](../../../experiments/iced/evidence/arena/analysis/memory.json) 与真实窗口 stdout。**debug 构建**（`cargo run` / `cargo test` 默认 profile），无头基准用 tiny-skia CPU 时每帧含软件光栅化与 1200×800 截图读回；wgpu 无头包含 GPU 读回。不是 release 预算，也不是窗口呈现延迟。

### 6.1 启动与内存

| 项 | 数字 | 说明 |
| --- | --- | --- |
| 打包字体注册（13 TTF） | 62.0 ms | 冷启动，加入 iced 全局字体系统 |
| `ThemeBundle::prepare_all`（4 profile） | 21.3 ms | 读真实 CSS、角色/语义/对比度/清单全过 |
| `AppState::new`（再准备 4 份快照，供切换） | 23.7 ms | arena 启动时预载四 profile |
| 无头渲染器创建（tiny-skia） | 0.1 ms | |
| 首帧构建（tiny-skia，含布局，不含光栅化） | 29.1 ms（总 602 ms 含首帧光栅化） | 首帧首次分配/缓存 |
| 真实窗口 `boot_ms`（主题准备完成） | 27.5–41.8 ms | `--mode stay/uia` stdout，3 次 |
| 真实窗口首帧 view 耗时（进程内起点到首次 view） | 1,300.9–1,976.2 ms | 含 winit 窗口、wgpu 设备、首帧构建；debug；不同运行波动大 |
| 进程工作集 / 私有内存（idle） | 274.3 MB / 316.9 MB | 真实窗口，主工作区顶部 |
| 进程工作集 / 私有内存（heavy） | 274.5 MB / 316.5 MB | 收件箱跳到第 9000 项附近；不含 GPU 专用显存 |

heavy 与 idle 几乎相同：虚拟列表只实现 14 行，四个主题 preload 在 idle 就已存在；这也说明“滚到 9000 项”不会让实现行数增长。

### 6.2 帧 / 输入开销（每帧 = 消息更新 → 重建页面 → 布局 → 绘制 → 截图读回）

| 场景 | tiny-skia 总耗时（p50 / p95） | 其中构建/布局 p50 | wgpu 无头总耗时（p50 / p95） |
| --- | --- | --- | --- |
| 主工作区静止 8 帧 | 323.4 / 338.9 ms | 20.5 ms | 26.9 / 28.2 ms |
| 快速捕获交替键入/退格 40 次 | 308.3 / 358.9 ms | 20.3 ms | 27.7 / 33.3 ms（20 次） |
| 虚拟列表滚动 48 步（每步 +90dp） | 232.2 / 327.5 ms | 20.5 ms | 30.6 / 34.3 ms（24 次）（每帧 14 行） |

tiny-skia 的总耗时几乎全在 CPU 软件光栅化 + 读回（约 280–300 ms），不能代表真实窗口的 GPU 帧时间；较有意义的是 `build_ms`（约 20 ms/帧，debug）与 wgpu 无头帧（约 27–31 ms，含 GPU 截图读回，debug，无头离屏）。**真实窗口的展示延迟/帧回调时间没有测量**（iced 不暴露 on_next_frame 回调，也没有稳定的合成输入注入；见遗留）。

### 6.3 虚拟列表与跳转

- 100%（Expanded）视口 656dp 高、行高 66dp（`size.control.lg + space.6 + space.1`）：每帧实现 **14** 行（`ceil(656/66)=10` + overscan 4）；滚动 48 步内 `rows_realized_min = max = 14`。
- 跳转第 9000 项：`first_row=9000、last_row=9014`、实现 14 行；选中邮件 9002 的阅读器照常显示。
- 非虚拟化对照：把 10,000 行固定高度容器 + text 放进 scrollable，仅构建/布局耗时 **684.8 ms**；主页面首帧构建（含全部页面元素）20.2 ms。行数从 14 变成 10,000 时构建成本是数量级的差别，必须自建虚拟化。

### 6.4 确定性

- 同进程重复渲染 `workspace-light-100` 两次：哈希相同（`1c26b310caff…`）。
- 跨进程 matrix 跑两遍：整个 `matrix.json` 的 SHA-256 相同（`2B9C62B1…6169`，36 张截图全部一致）。
- 证据：[logs/determinism.txt](../../../experiments/iced/evidence/arena/logs/determinism.txt)、[analysis/matrix-run1.json](../../../experiments/iced/evidence/arena/analysis/matrix-run1.json)、[matrix-run2.json](../../../experiments/iced/evidence/arena/analysis/matrix-run2.json)。

## 7. 逐项结论与短板应对（对照 `ui-foundation.md` §6）

### 7.1 视觉控制力、自定义控件成本、调用处样式量

- **能做出来**：四个 profile 的整套颜色/排版/抬升都能从真实 token 快照驱动，页面主要视觉（面板、按钮、输入框、列表行、模态、浮层、阴影、色块）用 token 值渲染，四主题截图见 `screenshots/workspace-*-100.png` 等；换 profile 只换快照，几何尺寸不变（matrix 中同缩放下 `list_viewport_h`/`reader_body_h`/rows 一致）。
- **成本高于薄封装**：iced 提供的是低层 widget；按钮四态配色、输入框聚焦态、滚动条、焦点环、多层阴影面板、浮层定位、虚拟列表、按脚本选族都要自己写。页面+状态+主题约 2,900 行，另有约 2,000 行探针/测量。设计系统落在 iced 上应把 `ArenaTheme`/样式 helper/ElevationBackdrop/EditField 这类东西沉到 M4 适配层，而不是每个组件重复。
- **页面调用处的样式量**：没有裸颜色/字号/间距；所有设计值来自 `ArenaTheme`；结构字面量见 §3 清单（需要时可由布局 token/原语替换）。如果按“页面写出几个样式闭包”计：每类控件一个 helper（button 6 种 kind、input、text、scroll），页面不单独写色值。

### 7.2 中文、回退、断行、emoji

- 长中文正文、混排（英文/数字/全角标点）、URL 断行、标题/标签/说明/等宽都正常；emoji 彩色（Noto Color Emoji CBDT 实测可显示；UI 字体栈经系统回退也彩色）。
- **限制**：① `font.*` 的 FontStack 不能被 iced 逐字形消费（全局 FontSystem 固定 PlatformFallback）——arena 用按整段脚本选族的绕法，混排一段内中英文会统一用 Noto Sans SC；真实逐字形回退需自建 cosmic-text FontSystem + Fallback。② 无省略号/最大行/字距/基线 API：主题与预览的截断在数据层预截；tracking 目前为 0。③ 字重缺失警告无 iced 接口。④ 字体族名可能与系统同名字面合并（本机 Noto Sans SC 5 个 face 中含系统 font，可移植基线需隔离或用唯一族名/自建 FontSystem）。
- 应对：M4 排版层直接基于 cosmic-text 0.15（公开 `FontSystem` / `Buffer` / `Fallback`）实现注册、回退链、测量、行盒、基线、省略/最大行；iced 只保留绘制与事件或完全由自建层绘制文本。

### 7.3 IME 组字、选区、剪贴板、撤销重做

- arena 的快速捕获与回复输入用的是 iced 内置 `text_input`（与预检同一路径）。本分支重跑了预检测试（`cargo test --workspace` 全过；`text_input` 3 项：IME 组字/提交/取消的消息语义、grapheme 与选区替换、无 undo 行为；`scrollable` 1 项；`layout` 3 项；arena `state` 3 项）。真实窗口剪贴板写读自检在本分支重跑 PASS（[logs/precheck-clipboard-selftest.txt](../../../experiments/iced/evidence/arena/logs/precheck-clipboard-selftest.txt)）。
- **IME**：iced_winit 把 winit Ime 映射为 input_method 事件，preedit 由 iced_winit 在光标处画带下划线覆盖层，不写入缓冲区；提交只发一次 `on_input`；取消不发消息。组字中按键是否被 iced/应用抢走仍需**真实微软拼音人工验证**（预检的结论；arena 未做真机 IME 自动化）。arena 通过 `iced::keyboard::listen` 订阅 Ctrl+K、Ctrl+Z/Y、Esc、上下键；如果真实 IME 在组字期间也发键盘事件，订阅里对这些组合键的处理可能抢键——需要按预检风险验证；我们的订阅没有检查 IME 组字状态（iced 的 `Event::InputMethod` 不进入 `keyboard::listen` 的键盘事件流，应用层要自己追踪 preedit 状态才能正确屏蔽快捷键）。
- **选区/剪贴板**：内置 `text_input` 支持鼠标/键盘选区、Ctrl+C/X/V（剪贴板 trait）；arena 的输入框是该 widget，因此继承这些行为；真实输入框内的 Ctrl+C/V 路径仍只有源码+预检 API 自检，没有在 arena 做自动化键盘注入。
- **撤销/重做**：iced 0.14 内置没有。arena 自建了应用级历史：`EditField` 对快速捕获和回复各保留快照栈，每次文本变化压入旧值并清空重做栈；键盘订阅处理 Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y（仅作用于最近活动的输入框）；不合并连续键入、不设容量上限、不覆盖 IME 组字事务，属于原型范围。`state` 单测验证了 undo/redo/新编辑清空重做栈/无变化不压栈；bench 中 40 次键入后 undo 深度 41。**完整的编辑内核（事务、历史分组、grapheme 边界、IME 会话状态）仍需按 text-input.md 自建**。
- 真实窗口人工验证入口：`cargo run -p iced-arena --bin arena -- --mode page --profile light --scene workspace`（点击输入框用微软拼音试组字、退格、取消、提交，Ctrl+C/V，Ctrl+Z；Esc 关模态/命令面板/浮层）。

### 7.4 焦点、键盘路径、UIA 语义树

- **UIA**：真实窗口 `--mode uia --scene modal`（含按钮、输入框、模态）枚举结果：根 `ControlType.Window`、name `iced arena`、class `Window Class`；`descendant_count=0`，Button/Edit/Text 均为 0，ControlView 无子节点（[logs/uia-tree.txt](../../../experiments/iced/evidence/arena/logs/uia-tree.txt)）。iced 0.14 无内置无障碍语义/桥，按钮与输入框对辅助技术完全不可见。要做桥需在 M4 自建语义树并通过 `window::raw_id` 接 AccessKit Windows/UIA 或 vendor iced_winit。
- **键盘路径（arena 自建范围）**：`--mode page` 中实现了 Esc 关闭模态/命令面板/浮层、Ctrl+K 开关命令面板、命令面板里点击命令项/输入框 Enter 提交当前选中命令、上下键改选中项（键盘订阅）、Ctrl+Z/Y 撤销重做、选中邮件切阅读器、快速捕获 Enter 记下、回复 Enter 提交。模态/面板的按钮可用指针点击；**没有实现** Tab 焦点遍历、焦点陷阱与归还、背景 inert、按钮的键盘激活（Enter/Space）统一路径、初始焦点管理（iced 无全局焦点管理器，只有 focusable 操作与 focus_next/previous 等操作；arena 没有接入）。因此“纯键盘完成模态/菜单/表单”在 arena 上还不成立，是 M4 必须自建的重点。
- **焦点环**：iced 内置 button/text_input 没有统一的 focus-visible 焦点层；arena 自建 `ring_wrap` 给聚焦的输入框/模态按钮画环（focus.ring + ringoffset 余量）；它不参与布局命中（容器边框不占布局），但向外扩了容器尺寸，静态截图里作为视觉证据；真实焦点状态与语义/键盘目前并未完整同步。
- **指针**：按钮的 hover/pressed 状态由 iced button Status 驱动并用 token 状态层合成；列表点击选中有 on_press；模态遮罩点击不关闭、点击外部关闭未实现；指针捕获/拖拽（SplitPane/滚动条拖动）未在 arena 实现（iced scrollable 自带滚动条拖动）。

### 7.5 DPI 与 100–200% 缩放

- 实现：物理窗口固定 1200×800；`--mode matrix` 用 `renderer.screenshot(physical, scale_factor, bg)`，在 100/125/150/200% 时把渲染器 `scale_factor` 设为 1.0/1.25/1.5/2.0、逻辑视口设为 `物理/缩放`；页面用真实 `layout.breakpoint.compact/expanded` 选 Expanded/Medium/Compact 方案。物理输出始终 1200×800，布局与字号按逻辑 dp 由 iced 以目标缩放重新栅格化（文字/圆角/阴影不是位图拉伸）。
- 结果：100% 三栏 14 行；125% 两栏 11 行；150% 两栏 10 行；200% 单栏阅读器（列表收起，实现 0 行）；四 profile × 四缩放 16 张截图全部生成，无重叠/裁切到不可用的证据见 `screenshots/workspace-*.png`。1200×800 物理窗口在 200% 下逻辑只有 600×400，Compact 方案保留阅读器与回复输入，快速捕获/收件箱通过其他方案提供（Adaptive 选择完整方案，不拼凑 if 判断）。
- **iced 的限制**：iced 只有窗口 scale_factor（系统 DPI，来源 winit ScaleFactorChanged → window::Event::Rescaled）；没有应用级 UiScale。arena 的矩阵把“有效 UiScale”建模为渲染器 scale_factor（设计里的“系统 DPI × 应用缩放”合成值）；**纯应用缩放**在真实窗口里需要格律度量层把倍率乘进逻辑长度（本原型只在 `ArenaTheme::dp` 预留了 `ui_scale` 乘数，默认 1.0，没有真实窗口的 app zoom 入口）。跨显示器拖动后的 `Rescaled` 重建未自动验证；真实窗口的 200% DPI 视觉也未自动验证。

### 7.6 改一个 token 的传播

- 用 override 源（只读实验，不改 `themes/`）改 4 个 token：`color.accent.default → #b45309`、`color.accent.hover → #92400e`、`space.5 → 20dp`、`radius.4 → 16dp`。
- 快照对比：42 个颜色中只有这两个变化；30 个长度中只有 `radius.4`、`space.5` 变化；派生 `text.onaccent` 不变（引用的是 `accent.onaccent`，不跟着 `accent.default` 变）。
- 页面传播：同一工作区在 normal/override 两张截图的逐像素差异 **33,873 / 960,000 像素（3.53%）**，最大通道差 224；accent 按钮/选中行/发送按钮颜色与涉及 `space.5`/`radius.4` 的间距/圆角改变。见 [analysis/propagation.json](../../../experiments/iced/evidence/arena/analysis/propagation.json)、`screenshots/propagation-light-normal-100.png`、`propagation-light-override-100.png`。
- 机制说明：`ArenaTheme` 只从已预热 `ThemeSnapshot` 取值，页面不缓存 token 值；改值 = 重新 prepare/换快照，再重建页面。主题切换（命令面板“切换主题到下一个 profile”）是换已准备快照（AppState 预载四 profile），不重读文件；bench 中 light→dark 的冷/热 tiny-skia 整帧为 563/306 ms（含 CPU 光栅化，不是有效帧时间参考）。

### 7.7 浮层、模态、命令面板

- 命令面板与模态：作为根 `stack` 的层叠（scrim + 居中的 elevation.overlay / elevation.modal 面板）；面板的多层阴影用 `ElevationBackdrop`（2 层阴影 + 表面 + 边线）绘制。模态底下的页面仍被绘制，scrim 用 `color.bg.scrim` 压暗；面板中的“取消”有自建焦点环。
- “移动到”浮层：用 `Float::translate` 把面板翻译到目标位置，走 iced 的 overlay 画在窗口层——截图中它跨过列表/阅读器分界、盖在阅读器正文上（`screenshots/popover-light-100.png`），证明 overlay 绘制层不受普通父容器裁剪。`palette/modal` 的开关、Esc 关闭、命令执行（跳转/切主题/开模态/开浮层）在状态机里成立，并通过 `tests/state.rs` 验证。
- **没有的**：锚定/避让/翻转/视口约束引擎（位置是 arena 按当前布局算的公式）、点击外部关闭（含防误触的 press/release 区分）、焦点陷阱/初始焦点/归还、背景 inert（键盘或语义）、关闭原因枚举、退场动效生命周期、层级 token 的通用层栈（arena 的层序是手工 Stack 顺序 + Float overlay 的固定索引）。这些在 M4 浮层子系统自建；iced 提供的是 overlay 绘制/事件通道（预检结论一致）。

### 7.8 虚拟列表

- 自建原型：`Metrics` 从逻辑视口与行高算可见 + overscan 4；只构建 `first..last` 的行，前后用 `Space` 撑起总高，放在真实 `scrollable` 里；`on_scroll(Viewport)` 回写 `inbox_offset` 后重建页面。10,000 项时每帧实现 14 行，滚动 48 步恒定；跳转 9000 后为 9000..9014。
- **没有的**：可变高度回填、稳定 key 的可见项锚定（滚动锚定/插入删除保持位置）、焦点/选区跨回收保持、无障碍总数/索引语义、按 key 滚动到可见的对齐、键盘滚动/PageUp/Down、嵌套滚动链。iced 的 `scrollable` 只给偏移/裁剪/滚动条；这些问题在 M4 滚动子系统自建（预检已列）。

### 7.9 邮件正文嵌入

- 采用**离屏 RGBA → 贴图**路线：`model::make_banner` 用当前主题的 accent.default/accent.hover/accent.onaccent 生成 480×96 RGBA 缓冲（渐变 + 文本条/徽标矩形），经 `image::Handle::from_rgba` 显示在阅读器正文顶部（`screenshots/workspace-light-100.png` 可见）与 typography 素材页；其下是纯文本长中文正文（降级显示）。图像句柄在切换 profile 时重建（颜色随主题）。
- **没有**：真实 HTML 引擎（Blitz 等）的离屏渲染、链接点击、选区/复制、查找、图片加载、无障碍、按内容高度的滚动测量；iced 没有 HTML/webview 组件，`iced_wgpu` 不公开可共享的设备；交互式正文渲染仍是独立高风险子系统。M3 结论与预检一致：短期接受静态图像/纯文本降级，或在业务期单独验证带离屏渲染的引擎。

### 7.10 token 系统冒烟

见 §4：CSS/JSON/TOML 三种源等价、覆盖顺序、prepare 拒绝缺失/类型错误/缺引用/复合字段缺失、四 profile 经 `gelv-theme` 全过、propagation 精确。全部 13 项通过。

## 8. 设计偏差与原型限制（不是生产架构）

- **阴影**：arena 用 iced 内置 quad 阴影（SDF smoothstep 近似），`elevation.*` 的 `spread`（-2 / -4 / -8）在 iced 中被忽略（`ArenaTheme::shadows` 只用 offset 与 blur）；与 `elevation.md` §3 的“高斯 sigma + spread”仍有偏差（预检已列，需 M3 报告决策）。多层阴影通过多次 `fill_quad` 实现，正常画在面板外。
- **圆角裁剪**：arena 没有实现 Box 圆角裁剪（预检结论：iced 内置 clip 不是圆角层）；本页面没有用需要内圆角裁剪的子内容（嵌入图像为矩形、滚动条独立）来验证。
- **文本截断**：数据层预截（`fit_text`）而非排版层省略号；tracking 忽略（均为 0）；默认 `Shaping::Advanced` 而非 Auto。
- **字体**：按脚本选族绕法 + 全局 FontSystem；非真实 FontStack 逐字形回退；Noto Sans SC face 数与系统同名字体混合。
- **焦点/无障碍**：自建焦点环与简化焦点记录；无 Tab/焦点陷阱/inert/语义树/UIA 桥。
- **撤销**：仅应用级快照栈；不合并键入；不处理 IME 事务。
- **窗口**：arena 的 `--mode page` 在系统 DPI 下以 1200×800 逻辑窗口启动；`--scale` 仅影响无头 matrix（有效 scale_factor），真实窗口的 app zoom 未实现入口。
- **基准**：debug 构建；无头每帧含截图/读回；不是 release 预算；真实窗口输入延迟/帧呈现未测。

## 9. 未验证项与遗留

1. 真实微软拼音 IME 人工验证（组字显示、候选框位置、组字中按键是否被 iced 或 arena 的键盘订阅抢走、失焦/切回、选区被 preedit 替换）。入口 `--mode page`；预检测试只能覆盖事件消息语义。
2. 真实窗口的输入延迟与帧呈现（`on_next_frame` 类回调 iced 没有；合成输入注入不稳定）。当前只有无头 CPU/GPU 帧耗时与真实窗口内存。
3. 真实窗口 200%/125%/150% 系统 DPI 与跨显示器 `Rescaled`；app-only zoom 的真实窗口实现。
4. 真实窗口 Ctrl+C/V/X 与选区交互的自动化（剪贴板 API 自检 PASS 仅说明平台剪贴板通路）。
5. UIA/Narrator 真实冒烟（当前 0 子节点；需要自建语义树 + AccessKit/UIA 桥之后才可做）。
6. 真实滚轮/触控板滚动收件箱的可视化人工确认（无头 matrix 用 `scroll_to` 操作验证状态与实现行；真实窗口 wheel 没自动注入）。
7. wgpu 真实窗口与 tiny-skia 之间的截图跨后端差异（预检已有数据；arena 的 matrix 只用 tiny-skia）。
8. HTML 引擎离屏渲染集成（未接 Blitz）；交互式正文。
9. release 构建性能与预算（本记录全是 debug 数字）。
10. 模态/浮层的完整焦点与键盘契约（Tab、陷阱、归还、inert、Esc 局部优先级、打开/关闭动效生命周期）。

## 10. 复现与证据索引

在 `experiments/iced` 下：

~~~powershell
cargo build
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-run.ps1
~~~

脚本依次：构建 arena → `cargo test --workspace -- --test-threads=1`（`ICED_TEST_BACKEND=tiny-skia`）→ tokens → typography → propagation → bench → matrix 跑两遍比跨进程哈希 → 真实窗口内存 → 真实窗口 UIA。

单独运行：

~~~powershell
cargo run -p iced-arena --bin arena -- --mode tokens
cargo run -p iced-arena --bin arena -- --mode typography
cargo run -p iced-arena --bin arena -- --mode propagation
cargo run -p iced-arena --bin arena -- --mode bench
cargo run -p iced-arena --bin arena -- --mode matrix
cargo run -p iced-arena --bin arena -- --mode page --profile light --scene workspace
cargo run -p iced-arena --bin arena -- --mode stay --scenario heavy --seconds 30
cargo run -p iced-arena --bin arena -- --mode uia --seconds 20
cargo run -p iced-arena --bin arena -- --mode diff --a <png> --b <png>
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-memory.ps1
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-uia.ps1
~~~

证据：

- 分析：[analysis/tokens.json](../../../experiments/iced/evidence/arena/analysis/tokens.json)、[typography.json](../../../experiments/iced/evidence/arena/analysis/typography.json)、[propagation.json](../../../experiments/iced/evidence/arena/analysis/propagation.json)、[matrix.json](../../../experiments/iced/evidence/arena/analysis/matrix.json)（+ run1/run2）、[bench.json](../../../experiments/iced/evidence/arena/analysis/bench.json)、[memory.json](../../../experiments/iced/evidence/arena/analysis/memory.json)
- 截图：[screenshots/](../../../experiments/iced/evidence/arena/screenshots/)（36 张 matrix + 5 张 emoji 探针 + propagation 两张 + emoji-ui-stack）
- 日志：[logs/](../../../experiments/iced/evidence/arena/logs/)（cargo-test、各 mode、determinism、memory、uia-tree、environment、resolved-versions、precheck-clipboard-selftest）
- 页面/场景说明与已知注意事项：[experiments/iced/README.md](../../../experiments/iced/README.md)
- 相关前序记录：[2026-12-26-iced-precheck.md](2026-12-26-iced-precheck.md)、[2026-12-26-font-selection.md](2026-12-26-font-selection.md)

## 11. 本次变更

- 新增 `experiments/iced/arena/`（`Cargo.toml`、`src/`、`tests/`）。
- 修改 `experiments/iced/Cargo.toml`（members 加入 arena）、`experiments/iced/Cargo.lock`（加入 gelv-token/gelv-theme 及 toml 依赖）、`experiments/iced/README.md`（arena 说明）。
- 新增 `experiments/iced/scripts/arena-run.ps1`、`arena-memory.ps1`、`arena-uia.ps1`。
- 新增 `experiments/iced/evidence/arena/` 全部证据。
- 小修 `experiments/iced/precheck/src/harness.rs`：`write_json` 写出前递归按键排序。原因是 arena 引入 `gelv-theme` 后启用了 `serde_json/preserve_order`，同一个实验 workspace 的 feature 统一让预检测试重写证据时键序从字典序变成插入序；排序后 `cargo test --workspace` 重写出的 7 个预检证据与 HEAD 逐字节一致（`evidence/logs/` 无 diff），内容不变。
- 新增本记录 `docs/notes/2026-12-26/2026-12-26-iced-arena.md`。
- 未改：根 `Cargo.toml`、根 `Cargo.lock`、`gelv/`、`themes/`、`assets/`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、`docs/design/`、`precheck/` 其余源码与证据（实验工作区只改了自己的 Cargo.toml/Cargo.lock/README、预检 harness 的键排序以及新增文件）。
