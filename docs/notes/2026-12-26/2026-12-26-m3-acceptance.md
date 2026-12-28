# 2026-12-26 · M3 独立验收记录

对象：`main` 上的 M3 交付——`342e55d`（选型报告与设计同步，含 `603d819`）、`19acfbf`（工具链抬到 Rust 1.101.0 与状态更新）、`54fd31e`（按首轮验收发现修正 UIA 计数、component-api 五段样例与精确签名归属、性能预算口径、工具链注释）。
验收分支：`task/m3-accept`（自 `19acfbf` 切出，后 `git merge main` 合入 `54fd31e`，merge `5d4d5e8`）；工作目录 `D:/Project/Liyunian-worktrees/m3-accept`。verifier 只新增并更新本记录，未改生产代码、设计文档、`experiments/` 或共享文件（`rust-toolchain.toml`、`Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`）。
依据：任务板 `task-21`（Timeline `tree-d6410adbbe657be9 / m3-accept`）、`docs/roadmap.md` M3（§M3 正文与“做完的样子”）、`ui-foundation.md` §5–§7、`foundation-scope.md` §4.2、`component-api.md` §8–§9。

## 最终结论

**M3 独立验收通过。**

任务-21 的五项必须核对全部成立：选型结论（UI 底座 **GPUI 0.3.0**）有原始证据支持，报告数字与证据一致（不含夸大或编造），M3 必备输出与 M4 交接事实齐全，六份设计文档同步自洽且 `component-api.md` 已按裁决同步，根工具链 Rust 1.101.0 与 README/AGENTS/roadmap 状态一致，main 上四项标准检查全部通过，报告 91 个链接与两侧证据文件存在且 iced 记录完整保留。

首轮验收（main `19acfbf`）发现并写进本记录的 2 项阻塞缺口与 2 项对 roadmap 字面的偏离，lead 已在 `54fd31e` 按 verifier 裁决处理，本轮逐项复核确认：

- **A（已解决）**：UIA 计数 5 处已由 22 改为 21（报告 §3 表、§4.1，GPUI 擂台记录 23/189/249 行）；再查 `docs/` 与 `experiments/gpui/` 已无“22 项/22/22”残留（仅本验收记录保留首轮发现的历史描述）。原始证据仍是 21 PASS / 0 FAIL、脚本 21 个 `Check`、日志 `UIA checks: 21 total, 0 failed`，修正后与证据一致。
- **B（已解决）**：`component-api.md` §8 第 159 行改为“这五段样例是底座确定后冻结组件 API 的验收样例：在 M4 适配层边界任务中用 GPUI 0.3.0 实际底座验证同一段调用语法能成立，并写入契约与测试”；§9 标题改为“底座确定后冻结的细节”，第 168 行改为底座已定、字面细节在 M4 适配层边界任务冻结。`docs/roadmap.md` M3 第 92 行删去“还要覆盖……在两边都用同一套调用语法成立”，改为明确移入 M4 适配层边界任务（M4 第 1 步）；第 94 行“做完的样子”同步为“组件 API 的句柄归属与签名冻结约束”“性能基线的测量计划与预算冻结口径”；M4 第 1 步（第 100 行）写入“在本任务里用 GPUI 0.3.0 实际底座冻结组件 API 精确签名并用 component-api §8 的五段调用样例验证”。报告 §6.7 增记了该裁决。
- **C（已按裁决接受并落地）**：精确 Rust 签名冻结放到 M4 适配层边界首任务，verifier 裁决可接受（句柄归属与语义契约已在 M3 定清、精确签名依赖真实适配层与五段样例验证、`component-api.md` §9 原本即规定字面签名待验证后冻结）；roadmap M3/M4 第 1 步与 component-api §9 已写入，边界条件满足。
- **D（已按裁决修正口径）**：性能预算不再要求 debug 数值初值；roadmap M3 第 94 行改为“性能基线的测量计划与预算冻结口径”，M4 第 1 步写入“建立 release 性能基线测量与预算配置（在 M5 前冻结）”；报告 §6.8 与 `engineering-foundation.md` §5 口径一致。
- **E（已处理，无阻塞遗留）**：`docs/todo.md:9` 已改 1.101.0；`experiments/gpui/README.md:14` 与 `experiments/gpui/rust-toolchain.toml` 注释已更新为根工具链同为 1.101.0。`roadmap.md:141` 的“GPUI 与 iced 各有短板”保留，属历史对照表述、不构成矛盾（可选润色已报 lead，不阻塞）。

## 1. 报告结论与证据一致性（已抽查核对）

报告结论：UI 底座定为 **GPUI 0.3.0**（Apache-2.0；`gpui_platform = "=0.3.0"` → `gpui_platform_windows 0.3.0` + `gpui_renderer_d3d11 0.3.0`；`gpui-macros 0.3.0` 要求 Rust 1.101.0），不选 iced 0.14（MIT）。报告如实记录了 iced 的三项优势（Rust 1.99 可用、tiny-skia 无头截图逐字节确定、CBDT 彩色 emoji 可绘制、RGBA 嵌入可行）与 GPUI 的短板（§4.2、§5），未丢弃 iced 记录。

| 报告声明 | 原始证据核对 | 结论 |
| --- | --- | --- |
| GPUI arena `summary.txt` 74 条断言全 PASS | 数得 `PASS` 74、`FAIL` 0 | 一致 |
| GPUI `analysis/summary.txt` 预检 59 PASS / 1 项已知缺口 FAIL | 数得 `PASS` 59、`FAIL` 1；FAIL 为 `visual-shadow.rounded_clip_cuts_child_corners`（已知缺口） | 一致 |
| GPUI bench：合成按键→下一帧 avg 6.86 / p95 9.98 ms；连续帧间隔 avg 16.68 / p95 17.47；滚动 dispatch→帧 avg 7.72 / p95 14.01；13.81 行/帧；跳 9000 延迟 1.15 ms、13 行 | `bench.json`：typing avg 6.8584 / p95 9.9802；frame_cadence avg 16.6826 / p95 17.4651；scroll avg 7.7173 / p95 14.0113；`rows_per_frame` 13.8125；jump_9000 1.1488 ms、rows 13、first 9000 | 一致 |
| GPUI 启动到首帧 avg 961.4 ms（948.6–981.1） | `startup-summary.json` runs 981.14 / 948.58 / 954.48，avg 961.40 | 一致 |
| GPUI 内存 idle 174.0/202.5 MB、heavy 172.4/202.2 MB（WorkingSet/Private） | `memory-idle.json`、`memory-heavy.json` 最后采样分别 174.0/202.5、172.4/202.2 | 一致 |
| GPUI 截图同机两次独立进程 diff 0（1,600,000 px） | `diff-determinism.json`：1600×1000，total 1,600,000，diff_pixels 0，max_channel_diff 0 | 一致 |
| GPUI 39 个颜色 token light/dark 全不同；override 只改 4 个 token、像素传播 251,435/1,600,000（15.71%） | `tokens.json` checks `light_and_dark_differ_in_all_color_tokens` differing 39/total 39；`diff-light-override.json` diff_pixels 251435（251435/1600000=15.71%） | 一致 |
| iced 13 TTF 注册 62.0 ms、四 profile prepare 21.3 ms | `bench.json` startup：font_register_ms 62.0298、theme_prepare_all_ms 21.2829 | 一致 |
| iced 真实窗口 boot_ms 27.5–41.8 ms；进程内首帧 view 1300.9–1976.2 ms | iced-arena 记录第 118–119 行；`logs/memory-idle.stdout.txt` 1976.2、`memory-heavy` 1300.9、`arena-uia` 1394.7 | 一致 |
| iced 无头 wgpu 帧 p50 26.9–30.6 ms；tiny-skia 232–323 ms | `bench.json` wgpu p50 26.8583 与 30.6035；tiny-skia p50 232.18 与 323.37 | 一致 |
| iced 非虚拟化 10,000 行构建+布局 684.8 ms；虚拟首帧 14 行；跳 9000 为 9000..9014 | `bench.json` non_virtualized_10000.build_layout_ms 684.8396；startup first_frame_rows_realized 14；jump_9000 rows_realized 14、first 9000、last 9014 | 一致 |
| iced idle 274.3/316.9 MB、heavy 274.5/316.5 MB | `memory.json` | 一致 |
| iced tiny-skia 两次跨进程 36 张 matrix 哈希相同；wgpu 32/32；跨后端 shadows 19,280 px / 最大差 15、overlay 最大差 28 | `determinism.txt` run1=run2 `2B9C62B1…`、`cross-process identical=True`；iced-precheck §5.5（153 行）给跨后端数字；arena README 记 36 张 matrix | 一致 |
| iced override 像素传播 33,873/960,000（3.53%）、最大差 224 | `propagation.json` | 一致 |
| iced Noto Color Emoji CBDT 彩色 5,357 墨迹 / 3,973 彩色像素 | `typography.json`（`emoji-noto-color-emoji.png` ink_pixels 5357、chromatic_pixels 3973、verdict color） | 一致 |
| GPUI 字体三档字重实测、CJK 回退 tofu=0、打包 Noto 回退未使用、CBDT 行墨迹 0 | `arena/analysis/fonts.json`、`emoji-pixels.json`（`ui_chain_line` vivid 62 px；`emoji_role_line` ink_pixels_right_of_label 0） | 一致 |
| GPUI arena 的 UIA 21 项全 PASS（首轮写 22，已在 `54fd31e` 修正） | `uia-summary.txt` 21 PASS / 0 FAIL；`arena-uia.ps1` 21 个 Check；`arena-uia-inspect.log` “UIA checks: 21 total, 0 failed” | 一致（修正后） |

链接与证据：报告内 91 个 Markdown 相对链接目标全部存在（修正后重查）；`component-api.md` 新增的选型报告链接可解析；`experiments/` 392 个文件在 git 中（iced 44 张截图、GPUI 16 张截图：14 张矩阵 + `light-100-run2.png` + `emoji-band-zoom.png`）；`docs/notes/` 下 GPUI/iced 的 precheck、arena、font-selection 记录齐全。报告以证据链接而非内嵌截图的方式“带截图”，截图本体在两侧 `experiments/*/evidence/arena/screenshots/`，可接受。

## 2. M3 必备输出与 M4 交接事实

| 任务-21／路线图要求 | 报告与路线图位置 | 结论 |
| --- | --- | --- |
| 有一份带截图、数字和结论的选型报告 | 报告 §1–§4 与两侧 evidence | 满足 |
| 选定一个底座 | §1：GPUI 0.3.0 | 满足 |
| 写清已知短板与应对 | §5.1–§5.9：工具链、圆角裁剪、字体回退、emoji、无障碍、撤销重做、reduced-motion/UiScale、邮件正文、性能口径 | 满足（9 项均有应对或降级决定） |
| 适配层放哪、crate 怎么切 | §6.1：新 crate `gelv/ui` 私有模块；公共 API 不导出 GPUI 类型；M4 原语按子系统放在 `gelv-ui` 内；M5 才分 `gelv/components`、`gelv/gallery` | 满足 |
| 截图环境和容差 | §6.2：真实窗口 `render_to_image` + `test-support`；固定机器/GPU/驱动/缩放/ClearType/打包字体/逻辑视口/UiScale；同机逐字节基线；跨机固定 runner 或重建基线后按明确像素容差；失败留实际图/差异图/布局树/事件日志/语义树 | 满足 |
| 文本塑形/断行归属 | §6.3：DirectWrite 塑形、GPUI ICU `LineSegmenter` 断行；格律排版层负责字体注册/字重索引、FontStack 分段、emoji 路由、省略/最大行/tracking/测量/基线/行盒/命中 | 满足 |
| 无障碍桥方案 | §6.4：GPUI AccessKit/UIA + 格律语义树；静态文本显式语义节点；Dialog 以带名称顶层窗口语义；虚拟列表计数/索引由语义层给；语义树快照自建；Narrator 人工门禁 | 满足 |
| UiScale 来源 | §6.5：有效 UiScale = 系统 DPI（`Window::scale_factor()`，随 `WM_DPICHANGED`）× 应用缩放；换算处统一乘入；断点用有效 dp | 满足 |
| 时钟与减少动态效果来源 | §6.6：可注入 Clock（不用全局可变时钟），测试用 `TestDispatcher::advance_clock`/`simulate_next_frame`；减少动态效果由宿主读 `UISettings.AnimationsEnabled` 或 `SPI_GETCLIENTAREAANIMATION` + 应用偏好，经 `App::set_reduce_motion` 注入 | 满足 |
| 组件 API 句柄归属与签名冻结约束 | §6.7：父层持有 `TextInputState`/`ScrollState`/浮层打开状态；组件为 builder；事件向上；焦点句柄、`Entity`、视图重建留 `gelv-ui` 内、不导出 GPUI 类型；精确 Rust 签名、回调泛型/消息类型、Element/Entity 包装在 M4 适配层边界任务冻结并写入契约（roadmap M3 第 94 行、M4 第 1 步、component-api §9 一致） | 满足（首轮判为可接受的偏离，已按裁决写入路线图与 component-api） |
| 性能基线测量计划与预算冻结口径 | §6.8：debug/合成事件/单机数字不作预算；M4 首任务测 release 基线（列覆盖项）→ 写预算配置 → M5 前冻结；不设 debug 数值初值；目标硬约束保留；roadmap M3 第 94 行与 M4 第 1 步一致 | 满足（首轮按裁决修正口径） |
| 原型不保留为产品代码 | `experiments/gpui`、`experiments/iced` 各自 `[workspace]`，根 `Cargo.toml` members 仅 `gelv/*`；报告 §8 与设计文档写明原型一次性 | 满足 |

报告 §6.9 另给了邮件正文降级（v0 受限内容、富 HTML 留业务期、不作为 M5 前置），§8 列了 M4 首批闭环 7 项与人工门禁 10 项，内容完整。

## 3. 设计文档同步与状态

`603d819` 的 6 份设计文档同步与报告 §7 清单一致、未发现与报告数字冲突：

- `ui-foundation.md` §5 从“候选清单（待擂台确认）”改为“UI 底座：GPUI 0.3.0”（平台后端、工具链、iced 落选理由、GPUI 仍需格律自建项）；§7 改为邮件正文降级与业务期富 HTML 路线。
- `box-model.md` §2、§5、§8、§9：clip 只沿 padding box 矩形边界；圆角只属于背景/边框/阴影与自担内圆角的内容；滚动容器圆角由内容或遮罩承担；命中仍按矩形边界；验收加“方形角不从圆角父容器漏出”。
- `elevation.md` §5、§8：圆角几何统一；子内容不随父级圆角裁剪；底座门槛改为多层高斯外阴影（含 spread、alpha）、矩形裁剪与 100–200% 缩放重算，圆角子内容不是底座门槛。
- `typography.md` §2.2、§7、§8：打包字体只作主字体分段选择（不依赖系统回退）；emoji 呈现序列优先路由；彩色 emoji 只接受可绘制格式（如 COLRv1）、CBDT 空白须跳过、回退单色、禁止空白。
- `engineering-foundation.md` §3、§4.4、§5：真实窗口 `render_to_image` 截图环境、同机逐字节与跨机 runner/容差；语义树快照自建；debug/合成事件数字不定预算、release 基线后冻结。
- `accessibility.md` §8、§10：GPUI AccessKit/UIA 桥、静态文本显式语义、Dialog 顶层窗口语义、虚拟列表总数/位置可读、Narrator 门禁。

`component-api.md`（修正后）与底座决定一致：第 159 行把五段样例定为 M4 适配层边界任务的验收样例（用 GPUI 0.3.0 实际底座验证同一段调用语法）；§9 标题“底座确定后冻结的细节”、第 168 行写明底座已定为 GPUI 0.3.0、句柄归属已定、字面细节在 M4 适配层边界任务冻结并写入契约。全仓库复查：`docs/design/`、`docs/roadmap.md`、`docs/todo.md`、`AGENTS.md`、`README.md` 中已无“等底座拍板”“GPUI 与 iced 选型试验”“同一段调用语法必须两边都成立”“待擂台”“1.99.0”等矛盾/过时表述；保留的“GPUI / iced 等底座 API”（component-api 第 21 行适配层定义表）、“用这套真实的 token 核做 GPUI / iced 选型擂台，拍板底座”（ui-foundation §8 历史步骤）、“候选底座不提供对应暴露”（accessibility 通用条件）是通用或历史条款；“GPUI 与 iced 各有短板”（roadmap 第 141 行风险段）为历史对照，不构成矛盾（可选润色已报 lead）。

**工具链与状态**：

- `rust-toolchain.toml`：`channel = "1.101.0"`，components 含 clippy/rustfmt/rust-analyzer/llvm-tools/rust-src；`rustc 1.101.0 (4fe83d837 2026-12-22)`、`cargo 1.101.0 (6b5fa4792 2026-12-16)`。
- `README.md:14`：工具链固定 Rust 1.101.0。
- `AGENTS.md` Current state：UI base = GPUI 0.3.0、根工具链 1.101.0、M3 独立验收进行中；顺序与 `docs/roadmap.md` 一致。
- `docs/roadmap.md`：14–15、19、24、51、84–94、100 行与当前状态一致（M3 验收进行中、M4 未开始）；M3/M4 第 1 步已按裁决同步。
- `docs/todo.md`：第 9 行已改为 Rust 1.101.0；M3 条目（75 行）未勾选并注明“两侧擂台与选型报告已完成、GPUI 0.3.0 已选定；verifier 独立验收进行中”，属关闭 gate 前的正确状态，由 lead 在关闭 M3 时勾选并同步 roadmap/AGENTS 的“进行中”字样（本记录不代改）。
- `experiments/gpui/README.md:14` 与 `experiments/gpui/rust-toolchain.toml` 注释已更新为根工具链同为 1.101.0。

## 4. 根工具链与 main 标准检查

在 **main 主工作树 `D:/Project/Liyunian`** 实际执行，检查前后 `git status --short` 均为空：

| 检查 | `19acfbf`（首轮） | `54fd31e`（修正后复跑） |
| --- | --- | --- |
| `cargo fmt --all -- --check` | exit 0 | exit 0 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | exit 0 | exit 0 |
| `cargo test --workspace --locked` | exit 0，0 failed | exit 0，0 failed（31 个 `test result: ok` 行） |
| `cargo deny check` | exit 0（advisories ok, bans ok, licenses ok, sources ok） | exit 0（advisories ok, bans ok, licenses ok, sources ok） |

`cargo test --workspace --locked` 输出中各目标均 `test result: ok`：`gelv-theme` 83 条（contrast 11、inventory 5、m2_acceptance 19、prepare 14、real_themes 2、references 14、roles 7、semantics 11）、`gelv-token` 127 条（acceptance 20、compile_fail 1、composites 13、css_adapter 11、diagnostics 19、m15_acceptance 37、properties 8、theme_files 3、value_types 15），另有 2+1 条 doc-test；0 failed。`compile_fail` 在 1.101.0 下通过（`gelv/token/tests/ui/typed_get_mismatch.stderr` 已含新增 `impl ThemeSnapshot {` 行）。`54fd31e` 只改文档与实验注释，上述复跑确认工具链与测试不受影响。

同一组检查在验收 worktree（`task/m3-accept`，`19acfbf` 时）也跑过一遍，结果相同（fmt/clippy/test/deny 均 exit 0）。

## 5. 首轮发现、修正与复核证据

首轮验收在 `main 19acfbf` 上记录“暂不通过”，列出的具体项与 `54fd31e` 的处理如下，verifier 已逐项在原文件上复核：

### A（已解决）：UIA 计数 22 → 21

- 首轮发现：报告 `2026-12-26-base-selection.md` 第 40、57 行与 `2026-12-26-gpui-arena.md` 第 23、189、249 行写 22；原始证据 `uia-summary.txt` 21 PASS / 0 FAIL、`arena-uia.ps1` 恰 21 个 `Check`、`arena-uia-inspect.log` 末行 `UIA checks: 21 total, 0 failed`。
- 复核：`54fd31e` 把报告两处与 arena 记录三处全部改为 21（报告 §3 表“UIA 21/21 项通过”、§4.1“arena 的 21 项 UIA 断言通过”）；`docs/` 与 `experiments/gpui/` 中不再有“22 项/22/22”（只有本验收记录描述首轮历史）。选型结论不受影响（21/21 仍全过，UIA 桥仍成立）。

### B（已解决）：五段调用样例与“同一套调用语法”移入 M4

- 首轮发现：`docs/roadmap.md` 第 92 行原要求 component-api §8 五段样例“在两边都用同一套调用语法成立”，而两侧 arena 都是基于底座 API 的自建页面（无共享组件 API；只部分覆盖收件箱行/删除模态，三栏仅布局存在且 SplitPane 拖拽未实现，写邮件表单与设置页没有），报告未提及；`component-api.md` 第 159 行与 §9（161、168 行）仍写“GPUI 与 iced 选型的 API 试验……等底座拍板后再敲定”。
- 复核：`54fd31e` 把 roadmap 第 92 行改为“component-api §8 的五段真实调用样例……与精确 API 签名不在 M3 的双底座裸原型里验证，移入 M4 适配层边界任务（见 M4 第 1 步）”；第 94 行与 M4 第 1 步（100 行）同步写入“在本任务里用 GPUI 0.3.0 实际底座冻结组件 API 精确签名并用 component-api §8 的五段调用样例验证”；`component-api.md` 159/161/168 行改写为“底座确定后冻结、在 M4 适配层边界任务中用 GPUI 0.3.0 验证五段样例并写入契约与测试”；报告 §6.7 增记该裁决。复查 `docs/design/` 已无“等底座”“GPUI 与 iced 选型试验”“同一段调用语法必须两边都成立”残留。该偏离由 lead 明确裁决并写入路线图与设计文档，M3 的覆盖项与文档矛盾均已消除。

### C（裁决已落地）：精确 Rust 签名冻结放到 M4 适配层首任务——可接受

- verifier 裁决理由：M3 已定句柄归属与语义契约（父层持有 `TextInputState`/`ScrollState`/浮层打开状态；组件为 builder；事件向上；焦点句柄、`Entity`、视图重建留 `gelv-ui` 内、不以 GPUI Element builder 作页面 API）；精确 Rust 签名（回调泛型/消息类型、Element/Entity 包装）依赖真实适配层与五段样例验证，M3 的两侧 raw 原型不足以冻结；`component-api.md` §9 原本规定字面签名待验证后冻结。
- 落地复核：roadmap M3 第 94 行改为“组件 API 的句柄归属与签名冻结约束”，M4 第 1 步把“用 GPUI 0.3.0 实际底座冻结组件 API 精确签名并用 component-api §8 五段调用样例验证”列为任务交付；`component-api.md` §9 与报告 §6.7 一致。偏离已通过路线图与设计文档同步消除，不再是未满足项。

### D（裁决已落地）：性能预算不设 debug 数值初值——口径合理

- 首轮发现：报告 §6.8 给出口径与冻结时点（debug 数字不作预算；M4 首任务 release 基线 → 写预算配置 → M5 前冻结；硬约束保留），但 roadmap 第 94 行字面写“性能预算初值”；`engineering-foundation.md` §5 已同步为 release 基线后冻结。
- 复核：`54fd31e` 把 roadmap 第 94 行改为“性能基线的测量计划与预算冻结口径”，并在 M4 第 1 步写入“同时建立 release 性能基线测量与预算配置（在 M5 前冻结）”；报告 §6.8 与设计文档口径一致，未引入 debug 数值；偏离已通过路线图同步消除。

### E（已处理，无阻塞遗留）

- `docs/todo.md:9`：已改为“固定工具链（Rust 1.101.0，…）”。
- `experiments/gpui/README.md:14` 与 `experiments/gpui/rust-toolchain.toml` 注释：已改为根工具链随 M3 决定同为 1.101.0、实验目录保留 pin 以隔离。
- `docs/roadmap.md:141`“GPUI 与 iced 各有短板”保留：属风险段的历史对照，不与底座决定矛盾；如要润色（只写 GPUI 0.3.0 待实测项）可报 lead 处理，不阻塞验收。
- 非问题：`accessibility.md:41`、`foundation-scope.md:131`、`ui-foundation.md:189`、`component-api.md:21/23` 的“候选/选型后/GPUI / iced 等底座 API”是通用或公理式条款；`docs/todo.md:75` M3 未勾选与 `docs/roadmap.md:19/51`“M3 独立验收进行中”是关闭 gate 前的正确状态，由 lead 在关闭 M3 时同步。

## 6. 残余风险与未验证项（与报告一致，未夸大）

报告 §2、§5.9、§8 如实列出了两侧都未自动验证的事项：真实微软拼音组字/上屏/取消/候选窗与组字中按键、真实 Win32 剪贴板、鼠标拖选、Narrator 朗读与焦点顺序、真实硬件输入延迟、跨机器/GPU/驱动截图复现、跨显示器 DPI 拖动、可变高度虚拟列表（GPUI `list`/`ListDelegate` 首次实测）、GPUI 0.3.0 版本漂移。verifier 复核确认这些项在 notes 中都有对应表述，没有被写成已通过；它们作为 M4/M5 测试与人工门禁输入是合理的。

性能数字均为 debug、合成事件、单机 125% 显示下的少量样本，两侧口径不同（启动定义、有无 `on_next_frame`、无头视口 vs 真实窗口、内存采样点与进程内容不同），报告已明确不能逐项相减或作预算；`docs/notes/2026-12-26/2026-12-26-base-selection.md` 中 GPUI 与 iced 的数字均能回溯到原始 JSON/TXT，除首轮 A 的 UIA 计数（已修正）外未发现其他夸大或编造。

## 7. 复验与结论

- 选型结果（GPUI 0.3.0）与 M4 交接事实成立，verifier 未发现反对该决定的证据；iced 记录、优势与证据都保留。
- A/B/C/D 与 E 已由 `54fd31e` 处理并经本轮复核；任务-21 五项必须核对全部成立。**最终结论：M3 独立验收通过。**
- 关闭 gate 时的状态同步由 lead 完成：`docs/roadmap.md:19/51`（“M3 独立验收进行中”）、`docs/todo.md:75`（M3 条目勾选）、`AGENTS.md` Current state（同样“M3 independent acceptance in progress”）。这些是 gate 状态记账，不是交付缺陷；verifier 写作用域仅 `docs/notes/`，未代改。

## 8. 本次验收的操作记录

- worktree：`D:/Project/Liyunian-worktrees/m3-accept`，分支 `task/m3-accept`，起点 `19acfbf`；首轮记录提交 `68b5292`；随后 `git merge main --no-edit` 合入 `54fd31e`（merge `5d4d5e8`，无冲突）；本最终记录更新提交见分支 HEAD。未改生产/设计/共享文件；新增/修改仅 `docs/notes/2026-12-26/2026-12-26-m3-acceptance.md`。
- 只读核对：报告 207 行全文与修正 diff、两侧 arena/precheck notes 与原始 evidence（JSON/TXT/日志/脚本/截图清单）、`docs/roadmap.md`、`docs/todo.md`、`AGENTS.md`、`README.md`、`rust-toolchain.toml`、六份设计文档 diff、`component-api.md` §8–§9（修正后）、`git show 603d819`/`19acfbf`/`54fd31e`。
- 命令：main 上 `19acfbf` 与 `54fd31e` 各执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`，全部 exit 0；`git status --short` 前后干净。
- 交付：分支 `task/m3-accept`；未 push、未自行合并 main；等 lead 批准合并。
