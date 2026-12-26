# 2026-12-26 · M3 独立验收记录

对象：`main`（`19acfbf`，含 `342e55d` 选型报告与设计同步、`19acfbf` 工具链抬到 Rust 1.101.0 与状态更新）上的 M3 交付：GPUI 0.3.0 底座决定、`docs/notes/2026-12-26-base-selection.md` 选型报告、六份同步后的设计文档、根工具链升级与 trybuild stderr 更新。
验收分支：`task/m3-accept`（自 `19acfbf` 切出）；工作目录 `D:/Project/Liyunian-worktrees/m3-accept`。verifier 只新增本记录，未改生产代码、设计文档、`experiments/` 或共享文件（`rust-toolchain.toml`、`Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`）。
依据：任务板 `task-21`（Timeline `tree-d6410adbbe657be9 / m3-accept`）、`docs/roadmap.md` M3（§M3 正文与“做完的样子”，82–94 行）、`ui-foundation.md` §5–§7、`foundation-scope.md` §4.2、`component-api.md` §8–§9。

## 最终结论

**M3 独立验收不通过（暂不通过）：存在 2 项阻塞缺口，需修正后复验；另有 2 项对路线图字面的偏离需 lead 明确裁决并同步文档（verifier 已给出裁决意见）与 3 项轻微遗留。**

选型结论本身有证据支持：**选 GPUI 0.3.0 是正确的**，报告主体数字与原始证据逐项吻合，六份设计文档同步与报告一致，根工具链 1.101.0 下 main 的四项标准检查全绿，91 个报告链接全部存在，iced 的记录与证据完整保留。但在下面两项修正/裁决完成前，不能写“通过”：

1. **报告与 `gpui-arena.md` 的 UIA 计数不实**：三处写“22 项/22/22”，原始证据是 **21 项**（`uia-summary.txt` 21 PASS / 0 FAIL；`scripts/arena-uia.ps1` 恰 21 个 `Check`；`logs/arena-uia-inspect.log` 末行 `UIA checks: 21 total, 0 failed`）。违反任务-21 “不夸大不编造”；结论方向不受影响，但报告（40、57 行）与 `docs/notes/2026-12-26-gpui-arena.md`（23、189、249 行）必须改成 21。
2. **roadmap M3 明确要求覆盖的 component-api §8 五段调用样例在两侧“用同一套调用语法成立”未做、无证据、报告未披露**；且 `component-api.md` 仍残留“等底座拍板后再敲定”“GPUI 与 iced 选型的 API 试验……同一段调用语法必须两边都成立”等与“底座已拍板”矛盾的表述（详见 §5）。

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
| GPUI arena 的 UIA 22/22 项通过 | `uia-summary.txt` 21 PASS；`arena-uia.ps1` 21 个 Check；`arena-uia-inspect.log` “UIA checks: 21 total, 0 failed” | **不一致（缺陷 A）** |

链接与证据：报告内 91 个 Markdown 相对链接目标全部存在；`experiments/` 392 个文件在 git 中（iced 44 张截图、GPUI 16 张截图：14 张矩阵 + `light-100-run2.png` + `emoji-band-zoom.png`）；`docs/notes/` 下 GPUI/iced 的 precheck、arena、font-selection 记录齐全。报告以证据链接而非内嵌截图的方式“带截图”，截图本体在两侧 `experiments/*/evidence/arena/screenshots/`，可接受。

## 2. M3 必备输出与 M4 交接事实

| 任务-21／路线图要求 | 报告位置 | 结论 |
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
| 组件 API 精确签名与句柄归属 | §6.7：句柄归属与语义契约已定（父层持有 `TextInputState`/`ScrollState`/浮层打开状态；组件为 builder；事件向上；焦点句柄、`Entity`、视图重建留 `gelv-ui` 内；不以 GPUI Element builder 作页面 API）；精确 Rust 签名、回调泛型/消息类型、Element/Entity 包装推迟到 M4 适配层边界首任务冻结并写进契约 | 句柄归属满足；精确签名**推迟**（verifier 裁决见 §5-C） |
| 性能预算口径 | §6.8：debug/合成事件/单机数字不作预算；M4 首任务测 release 基线（列覆盖项）→ 写预算配置 → M5 前冻结；目标硬约束保留 | 口径满足；**数值初值未给**（见 §5-D） |
| 原型不保留为产品代码 | `experiments/gpui`、`experiments/iced` 各自 `[workspace]`，根 `Cargo.toml` members 仅 `gelv/*`；报告 §8 与设计文档写明原型一次性 | 满足 |

报告 §6.9 另给了邮件正文降级（v0 受限内容、富 HTML 留业务期、不作为 M5 前置），§8 列了 M4 首批闭环 7 项与人工门禁 10 项，内容完整。

## 3. 设计文档同步与状态

提交 `603d819` 只改 6 份设计文档与选型报告，逐份 diff 与报告 §7 清单一致、未发现与报告数字冲突：

- `ui-foundation.md` §5 从“候选清单（待擂台确认）”改为“UI 底座：GPUI 0.3.0”（平台后端、工具链、iced 落选理由、GPUI 仍需格律自建项）；§7 改为邮件正文降级与业务期富 HTML 路线。
- `box-model.md` §2、§5、§8、§9：clip 只沿 padding box 矩形边界；圆角只属于背景/边框/阴影与自担内圆角的内容；滚动容器圆角由内容或遮罩承担；命中仍按矩形边界；验收加“方形角不从圆角父容器漏出”。
- `elevation.md` §5、§8：圆角几何统一；子内容不随父级圆角裁剪；底座门槛改为多层高斯外阴影（含 spread、alpha）、矩形裁剪与 100–200% 缩放重算，圆角子内容不是底座门槛。
- `typography.md` §2.2、§7、§8：打包字体只作主字体分段选择（不依赖系统回退）；emoji 呈现序列优先路由；彩色 emoji 只接受可绘制格式（如 COLRv1）、CBDT 空白须跳过、回退单色、禁止空白。
- `engineering-foundation.md` §3、§4.4、§5：真实窗口 `render_to_image` 截图环境、同机逐字节与跨机 runner/容差；语义树快照自建；debug/合成事件数字不定预算、release 基线后冻结。
- `accessibility.md` §8、§10：GPUI AccessKit/UIA 桥、静态文本显式语义、Dialog 顶层窗口语义、虚拟列表总数/位置可读、Narrator 门禁。

**残留矛盾（缺陷 B）**：`docs/design/liyunian-gelv/component-api.md` 在 M3 未被修改（最后一次提交为 `8e3b49d`），仍写：

- 第 159 行：“这些样例同时成为 GPUI 与 iced 选型的 API 试验：同一段调用语法必须两边都成立。若为了迁就某个底座要漏出底座类型或破坏调用形式，那个底座不合格。”
- 第 161–168 行：标题“## 9. 等底座拍板后再敲定的细节”与“**语义契约现在就定……字面签名等原型验证后冻结。**”

底座已拍板、擂台已完成，这些表述是任务-21 第 3 项所指的“待擂台确认/候选”类残留矛盾，需同步（见 §5-B/C）。其他搜索到的“候选/选型后”措辞是通用或历史条款，不算矛盾：`accessibility.md:41`（“若候选底座不提供对应暴露”通用条件）、`foundation-scope.md:131`（“选型后先立”讲推进顺序）、`ui-foundation.md:189`（§8 实现顺序的历史步骤）、`roadmap.md:141`（“GPUI 与 iced 各有短板”建议改为只写 GPUI 0.3.0 的待实测项，见 §5-E）。

**工具链与状态**（已逐项核对）：

- `rust-toolchain.toml`：`channel = "1.101.0"`，components 含 clippy/rustfmt/rust-analyzer/llvm-tools/rust-src；`rustc 1.101.0 (4fe83d837 2026-12-22)`、`cargo 1.101.0 (6b5fa4792 2026-12-16)`。
- `README.md:14`：工具链固定 Rust 1.101.0。
- `AGENTS.md` Current state：UI base = GPUI 0.3.0、根工具链 1.101.0、M3 独立验收进行中；顺序与 `docs/roadmap.md` 一致。
- `docs/roadmap.md`：14–15、19、24、51、84–94 行与当前状态一致（M3 验收进行中、M4 未开始）。
- `docs/todo.md`：M3 条目（75 行）未勾选并注明“两侧擂台与选型报告已完成、GPUI 0.3.0 已选定；verifier 独立验收进行中”，关闭 gate 时由 lead 勾选，属预期。
- 小遗留：`docs/todo.md:9` 已做项仍写“固定工具链（Rust 1.99.0，…）”，与根 1.101.0 不一致；`experiments/gpui/README.md:14` 仍写“仓库根 `rust-toolchain.toml` 固定的 Rust 1.99.0 编译不了 GPUI 0.3.0……若 M3 选定 GPUI，需要 lead 决定是否把仓库根工具链抬到 1.101.0”；`experiments/gpui/rust-toolchain.toml` 注释同义。均为过时表述，属过程资产（见 §5-E）。

## 4. 根工具链与 main 标准检查

在 **main 主工作树 `D:/Project/Liyunian`**（HEAD `19acfbf`，检查前后 `git status --short` 均为空）实际执行：

```
cargo fmt --all -- --check                                  exit 0
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings    exit 0
cargo test --workspace --locked                             exit 0
cargo deny check                                            exit 0（advisories ok, bans ok, licenses ok, sources ok）
```

`cargo test --workspace --locked` 输出中各目标均 `test result: ok`：`gelv-theme` 83 条（contrast 11、inventory 5、m2_acceptance 19、prepare 14、real_themes 2、references 14、roles 7、semantics 11）、`gelv-token` 127 条（acceptance 20、compile_fail 1、composites 13、css_adapter 11、diagnostics 19、m15_acceptance 37、properties 8、theme_files 3、value_types 15），另有 2+1 条 doc-test；0 failed。`compile_fail` 在 1.101.0 下通过（`gelv/token/tests/ui/typed_get_mismatch.stderr` 已含新增 `impl ThemeSnapshot {` 行）。

同一组检查在验收 worktree（`task/m3-accept`，同一 HEAD `19acfbf`）也跑过一遍，结果相同（fmt/clippy/test/deny 均 exit 0）。

## 5. 缺口、裁决与遗留（逐条）

### A（阻塞，文档事实错误）：UIA 计数 22 → 21

- 报告 `2026-12-26-base-selection.md` 第 40 行（§3 表）与第 57 行（§4.1）写“22/22 项”“22 项 UIA 断言”；`docs/notes/2026-12-26-gpui-arena.md` 第 23、189、249 行写“22 项全 PASS/22 项 UIA 断言”。
- 原始证据：`experiments/gpui/evidence/arena/uia-summary.txt` 共 21 个 `PASS`、0 个 `FAIL`；`experiments/gpui/scripts/arena-uia.ps1` 恰 21 次 `Check`；`experiments/gpui/evidence/logs/arena-uia-inspect.log` 末行 `UIA checks: 21 total, 0 failed`。
- 修正：上述 5 处改为 21/21（21 项全 PASS）。**不影响选型结论**（21/21 仍全过，UIA 桥仍成立），但按“不夸大不编造”的口径必须在关闭 M3 前改正，并保留原始日志为证。

### B（阻塞，未满足的 M3 覆盖项 + 设计文档矛盾）：component-api §8 五段调用样例与“同一套调用语法”

- `docs/roadmap.md:92`（M3 正文）明确要求“还要覆盖……以及 component-api §8 的五段真实调用样例（邮件列表行、写邮件表单、删除确认框、三栏工作台、设置页）在两边都用同一套调用语法成立”。
- 核实结果：GPUI 与 iced 的 arena 都是直接基于底座 API 的自建页面（GPUI `page.rs` 1809 行自写按钮/输入框/列表行/命令面板/模态/Toast，iced 自建 widget 与浮层），**没有任何共享的组件 API 或“同一套调用语法”的可编译样例**；报告 §2 自述“两侧的页面结构、初始状态与实现方式不同”。两侧页面只部分覆盖了样例场景（都有收件箱列表行与删除确认模态；三栏只在布局层面存在，两侧都没有可拖拽的 SplitPane，iced 明确记录了 SplitPane 拖拽未实现；**写邮件表单**（TextField/TextArea/错误/字数/发送 loading/发送与取消）与**设置页**（Switch/Checkbox/Select 一致状态）两侧都没有对应场景）。
- 报告与两侧 arena 记录、notes 中均未提及这一项，既没做、也没写“未做/移到 M4”。这是 roadmap M3 明确列出的覆盖项，验收依据包含它；按任务-21 “有未满足就列缺口，不写通过”，列为阻塞缺口。
- 可选处理（由 lead 裁决）：(1) 补做一次 API 试验——在两侧各用同一套调用语法（可先用 `component-api.md` §8 的示意语法或最小公共 API 样张）覆盖五段样例并保存可编译/截图证据，或将五段场景补进现有 arena 并说明调用语法一致性；(2) 明确裁决把该项移出 M3、改为 M4 组件 API 冻结/组件验收项，并在 roadmap、component-api.md 与选型报告中写明该偏离与理由（verifier 不能自行豁免 roadmap 条款）。
- 同时需要同步 `component-api.md` 第 159 行与 §9（第 161、168 行）：改写为“底座已定为 GPUI 0.3.0；调用语法的一致性在 M4 的组件 API 边界任务中以……冻结”，或按处理 (1) 保留并补上证据指向；不得继续保留“等底座拍板后再敲定”。

### C（裁决）：精确 Rust 签名冻结放到 M4 适配层首任务——**可接受（有边界条件）**

裁决：**可接受**。理由如下：

1. roadmap M3 第 94 行要求“得出 M4 需要的事实……组件 API 的精确签名与句柄归属”。报告 §6.7 已把**句柄归属与语义契约**定清楚：需要句柄的交互状态（`TextInputState`、`ScrollState`、浮层打开状态）由父层/页面持有，组件是 builder，语义事件向上、不执行异步/IO；焦点句柄、`Entity` 与视图重建留在 `gelv-ui` 内部，不导出 GPUI 类型，不以 GPUI 的 Element builder 作页面 API。这些正是 M3 能定、也必须定的方向。
2. `component-api.md` §9 本来就规定“语义契约现在就定……字面签名等原型验证后冻结”；精确 Rust 签名（回调泛型/消息类型、`Element`/`Entity` 包装方式）依赖真实适配层与组件调用样例的验证，M3 的两侧原型是 raw 页面而非共享组件 API，**本就不具备在 M3 冻结签名的依据**。把冻结放到 M4 适配层边界的首任务（报告 §8 第 1 项也列为 M4 首批闭环第 1 项）是合理且有验收出口的安排，不是遗漏。
3. 边界条件：这是一项**对 roadmap 字面的偏离**，需 lead 在关闭 M3 时把 roadmap/todo 的措辞同步（例如在 M3 “做完的样子”旁注明“精确 Rust 签名在 M4 适配层边界首任务冻结并写入契约”，并把该条写进 M4 首任务说明），且需与 B 一并处理（component-api 的“原型验证后冻结”前提——五段样例——缺失，否则“已验证”的字面基础不成立）。在 B 未处理前，本裁决不使 M3 变成“通过”。

### D（裁决）：性能预算初值——**口径可接受，数值初值缺失是 roadmap 字面的偏离，需 lead 同步**

- 报告 §6.8 给的是**口径与冻结时点**：M3 数字全是 debug/合成事件/单机/少量样本且两侧口径不同，不构成预算、不写进配置；M4 首任务测 release 基线（冷/热启动、idle 与 10,000 项/长中文重负载内存、输入延迟与帧时间、resize 与可变高度列表重排、主题/缩放/浮层切换耗时）→ 写预算配置 → **M5 开始前冻结**；硬约束保留（空闲不持续渲染、只有活动动画请求帧、虚拟列表每帧工作量由可见+overscan 决定）。`engineering-foundation.md` §5 已同步为“由 release 基线实测确定，并在进入 M5 组件之前冻结”。
- 任务-21 的 M4 事实清单用词是“性能预算口径”，按此**满足**；但 roadmap M3 第 94 行字面写“性能预算**初值**”，报告明确没有给任何数值。按 roadmap 字面，这是未满足项，不能由 verifier 自行判为“已给初值”。
- 裁决意见：**报告的口径合理，拒绝用 debug/合成事件数字充当预算是正确的**；建议 lead 接受这一偏离，把 roadmap 第 94 行的“性能预算初值”同步为“性能预算口径与基线/冻结计划（初值在 M4 首任务 release 基线后写入）”，并在 M4 任务说明中写入该交付与 M5 前冻结的时点。若 lead 要求 M3 字面必须给数值，则当前报告不满足，需补数值（但 verifier 不建议用 debug 数字补）。

### E（轻微遗留，不阻塞）

- `docs/todo.md:9`：已做项“固定工具链（Rust 1.99.0，…）”应为 1.101.0（或注明 1.99 起步、现为 1.101.0）。
- `experiments/gpui/README.md:14` 与 `experiments/gpui/rust-toolchain.toml` 注释仍是“根 1.99.0、若选定再决定抬版”的过时表述；建议更新注释或在该 README 标明为过程记录。根已成为 1.101.0，实验目录的固定工具链文件与之相同，无害。
- `docs/roadmap.md:141`“GPUI 与 iced 各有短板”建议改为只写 GPUI 0.3.0 在 Windows 上的 IME/UI Automation/DPI/字体回退待实测，避免读者误以为 iced 仍在候选。
- 非问题：`accessibility.md:41`、`foundation-scope.md:131`、`ui-foundation.md:189`、`component-api.md:21/23` 的“候选/选型后/GPUI / iced 等底座 API”是通用或公理式条款；`docs/todo.md:75` M3 未勾选与 `docs/roadmap.md:19` “M3 独立验收还没关闭”是当前 gate 状态的正确反映。

## 6. 残余风险与未验证项（与报告一致，未夸大）

报告 §2、§5.9、§8 如实列出了两侧都未自动验证的事项：真实微软拼音组字/上屏/取消/候选窗与组字中按键、真实 Win32 剪贴板、鼠标拖选、Narrator 朗读与焦点顺序、真实硬件输入延迟、跨机器/GPU/驱动截图复现、跨显示器 DPI 拖动、可变高度虚拟列表（GPUI `list`/`ListDelegate` 首次实测）、GPUI 0.3.0 版本漂移。verifier 复核确认这些项在 notes 中都有对应表述，没有被写成已通过；它们作为 M4/M5 测试与人工门禁输入是合理的。

性能数字均为 debug、合成事件、单机 125% 显示下的少量样本，两侧口径不同（启动定义、有无 `on_next_frame`、无头视口 vs 真实窗口、内存采样点与进程内容不同），报告已明确不能逐项相减或作预算；`docs/notes/2026-12-26-base-selection.md` 中 GPUI 与 iced 的数字均能回溯到原始 JSON/TXT，除 A 的 UIA 计数外未发现其他夸大或编造。

## 7. 复验与结论

- 选型结果（GPUI 0.3.0）与 M4 交接事实主体成立，verifier 未发现反对该决定的证据；`iced` 记录、优势与证据都保留。
- 需要修正/裁决后才能关闭 M3：**A**（UIA 计数改 21 并在报告与 gpui-arena 记录同步）、**B**（五段调用样例与同一调用语法：补做/补证据，或 lead 明确裁决移出 M3 并同步 roadmap 与 component-api）、**C**（精确签名推迟到 M4 首任务：verifier 裁决可接受，前提是同步 roadmap 字面并把该条写入 M4 首任务；与 B 绑定）、**D**（性能预算初值：口径满足，roadmap 字面偏离需 lead 接受并同步）。
- 复验成本很低：A 是 5 处文字修正；B/C/D 是文档同步与裁决（若选择补做五段样例，需要少量两侧实验代码与证据）。修正后 verifier 可快速复核并给出“通过”记录；在此之前本记录保持“不通过（有缺口）”。
- E 的轻微遗留可随手修正，不阻塞。

## 8. 本次验收的操作记录

- worktree：`D:/Project/Liyunian-worktrees/m3-accept`，分支 `task/m3-accept`，起点 `19acfbf`（= main）；未修改生产/设计/共享文件；新增文件仅本记录（`docs/notes/2026-12-26-m3-acceptance.md`）。
- 只读核对：报告 207 行全文、两侧 arena/precheck notes 与原始 evidence（JSON/TXT/日志/脚本/截图清单）、`docs/roadmap.md`、`docs/todo.md`、`AGENTS.md`、`README.md`、`rust-toolchain.toml`、六份设计文档 diff、`component-api.md` §8–§9、`git show 603d819`/`19acfbf`。
- 命令：main 上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check` 全部 exit 0；worktree 同组检查复跑一致；`git status --short` 前后干净。
- 交付：分支 `task/m3-accept` 本记录提交；未 push、未自行合并 main，等 lead 审查与处理缺口指示。
