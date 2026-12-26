# 理与念 · 开发路线图

相关：[格律设计文档](design/liyunian-gelv/README.md) · [当前待办](todo.md)

> 设计文档回答“按什么约束建”，本文回答“先建什么、按什么顺序、每段何时算完成”。与设计文档冲突时，以设计文档为准；本文不改设计约束。
>
> 依据说明：本路线图主要依据 [ui-foundation.md](design/liyunian-gelv/ui-foundation.md)、[foundation-scope.md](design/liyunian-gelv/foundation-scope.md)、[tokens.md](design/liyunian-gelv/tokens.md)、[engineering-foundation.md](design/liyunian-gelv/engineering-foundation.md)；其余子系统文档尚未逐篇复核，进入对应子系统前先按原文核对。

## 1. 起点盘点

已经有的：

- 设计基线：`docs/design/liyunian-gelv/` 共 19 份 Markdown（含索引），覆盖 Token 运行时、主题度量、盒模型/布局/排版/文本输入、颜色/抬升、焦点/无障碍/浮层/滚动/动效、26 个内核组件、工程基座。
- 一批初值：`space.*`、`size.*`、`radius.*`、`border.*`（theme-metrics §5），排版角色（typography §3），动效时长（motion §2）。它们目前只在文档里，还没有进 KV 文件。
- 工具链：Rust 1.99 stable（MSVC），edition 2024。

还没有的：

- 代码：只有 `src/main.rs` 的 Hello world；没有 workspace、依赖、测试和 CI。
- 主题数据：没有任何主题 KV 文件。颜色只有语义角色表、没有具体色值；字体族未选；elevation 配方是示意；JSON/TOML 谁是规范源未定。
- 底座：未拍板。GPUI 0.3.0 是第一候选、iced 0.14 是对照；两者在目标平台上的中文排版、IME、无障碍（AccessKit → UIA）、DPI、截图确定性都还没有实测。
- 产品定义：没有首个产品切片范围，也没有页面清单。设计文档自述“数值表和组件设计以后单独成文”。

因此：**唯一不被任何未决事项阻塞、且是后续一切前置的工作，是 Token 核。** 视觉数值与底座核实可以并行；底座擂台排在 Token 核之后，用真实的 token 核去比，而不是另起一套 demo。

## 2. 排期原则

1. **先解耦，再绑定底座。** Token 核不依赖任何 UI 框架；先把它做成 `gelv/token` 里的独立 crate，擂台直接使用它。
2. **按依赖铺层，不用演示倒推实现。** 原语按 foundation-scope §4 的顺序建立，每层对照自己的验收条款；集成检查只在该层所需的基础能力成立之后做。缺能力就回基座补，不为让某个页面先跑起来去临时绕过。
3. **护栏随里程碑生长，不后置。** 对应子系统交付时，它自己的测试、基线、导出检查一起交付；工程基座的门禁不必在第一个里程碑全量搭好，但也不能拖到最后统一补（触发点见 §6）。
4. **业务页面最后。** 内核组件不满足完成定义，不进入产品页面；并且按 foundation-scope §4，内核组件与陈列室补齐后才允许业务页面开工。产品页面只在基座上组合，缺能力回基座补。

## 3. 里程碑总览

| 里程碑 | 内容 | 规模（单人全职，量级） | 前置 | 主要出口 |
| --- | --- | --- | --- | --- |
| M0 | 决策与仓库骨架 | S，1–2 天 | — | 开工前问题有结论；workspace 与最小 CI 可跑 |
| M1 | Token 核 | M，1–2 周 | M0 | tokens.md §9 验收全过 |
| M2 | 最小主题数据 | S–M，2–4 天，可与 M1 并行 | M0 | 四个 profile 预热通过、对比度受检 |
| M3 | 底座擂台与拍板 | L，2–4 周（限时） | M1、M2 | 报告 + 一个底座决定 |
| M4 | 基座原语（按子系统顺序） | XL，6–10 周 | M3 | 各子系统验收通过；只用公开 API 的薄样例验证组合 |
| M5 | 内核组件与陈列室 | XL，8–12 周，分批 | M4 | 逐个组件满足完成定义 §7 |
| M6 | 集成样例与业务页面 | L+ | M5 全部完成 | 5 个薄样例通过后，业务页面开工 |

> 规模只是量级提示，不是承诺、不是考核目标，也不能反过来压缩完成定义。M4/M5 的估算高度依赖 M3 选出的底座与团队人数；若只有一人，M4+M5 是最大的一段。排期与完成定义冲突时，以完成定义为准。

### 代码与 workspace 的组织

仓库根目录是标准的 Cargo 工程：根 `Cargo.toml` 既是 `Liyunian` 入口包，也是整个 workspace 的根；成员列在 `[workspace] members` 里（当前为 `gelv/token`）。`gelv/` 是放各子系统 crate 的普通分组目录，它们共享根的一份 `Cargo.lock` 与 `target`。根目录的 `cargo check`、`cargo test`、`cargo run` 以及 rust-analyzer 因此都能直接工作。

| 目录 | crate / 职责 | 建立于 |
| --- | --- | --- |
| `gelv/token/` | Token 运行时：`Token<T>`、`SourceToken`、adapter、store、snapshot；不依赖任何 UI 框架 | M1 |
| `gelv/metrics/` | 主题 profile、度量 token 族、逻辑单位与缩放（theme-metrics） | M4 |
| `gelv/box/` | 唯一盒模型、测量与排布协议 | M4 |
| `gelv/layout/` | HStack/VStack、Grid、Spacer、SplitPane、Adaptive | M4 |
| `gelv/typography/` | 字体角色、排版角色、测量、断行与绘制 | M4 |
| `gelv/text-input/` | 编辑会话、选区、IME 组字、撤销重做、剪贴板 | M4 |
| `gelv/color/` | sRGB 颜色值、语义颜色角色、表面层级与状态层 | M4 |
| `gelv/elevation/` | 抬升等级、阴影配方与渲染契约 | M4 |
| `gelv/focus/` | 焦点模型、键盘激活、快捷键分发、指针捕获 | M4 |
| `gelv/accessibility/` | 语义树、角色/名称/状态/动作、播报（AccessKit 桥） | M4 |
| `gelv/overlays/` | 浮层宿主、锚定避让、层级、模态与焦点生命周期 | M4 |
| `gelv/scrolling/` | ScrollArea、滚动链、滚动条、虚拟化契约 | M4 |
| `gelv/motion/` | 时长与曲线、标准过渡、减少动态效果 | M4 |
| `gelv/components/` | 26 个内核组件 | M5 |
| `gelv/gallery/` | 陈列室（开发用应用） | M4 |
| 根包（`src/`） | `Liyunian` 入口可执行程序 | 已有 |

子系统目录名与切分是草案；完整开发后它们不一定真的各自独立，可能聚合成较少的几个 crate。哪个子系统单独成 crate、哪个与相邻子系统合并，等 M3 底座拍板与 M4 实作时确认。新增子系统时把它作为成员加入根 `[workspace] members`，不另起独立 workspace。Token 核最先建立；其余在对应里程碑建。

第三方的共享依赖写在根 `Cargo.toml` 的 `[workspace.dependencies]`，成员用 `.workspace = true` 引用；跨 crate 依赖写 path；`Cargo.lock` 只有根一份并提交进仓库。底座适配层（把选定的 UI 框架包在格律 API 之后）的归属在 M3 拍板后再定，可能是单独 crate，也可能落在各子系统内部。`themes/` 是主题 KV 数据，`experiments/` 是底座擂台等一次性原型（做完即弃，不进入生产），二者都不是 crate。

工具链固定在仓库根的 `rust-toolchain.toml`：Rust 1.99.0，附带 clippy、rustfmt、rust-analyzer、llvm-tools 与 rust-src。根 `Cargo.toml` 的 `[workspace.lints]` 统一 lint 规则（禁 unsafe、要求公开项文档、clippy all + pedantic）；`deny.toml` 用 cargo-deny 管许可证、安全公告、重复版本与依赖来源；属性测试用 proptest，快照测试用 insta 与 cargo-insta；cargo-nextest、cargo-machete、cargo-llvm-cov 作为可选的加速与体检工具。日常检查使用标准 Cargo 命令：`cargo check`、`cargo test --workspace`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo fmt --all -- --check`、`cargo deny check`；不额外维护脚本。

### M0 · 决策与仓库骨架（1–2 天）

做什么：

- 收敛 §5 中“M0/M1 前”必须拍板的决策，记进 `docs/decisions/`（一条一个文件，写清背景、选项、结论、影响）。
- 保持根目录为标准 Cargo 入口包 + workspace 根；`.gitignore` 忽略任意层级的 `target/`。
- 建立 `gelv/token/` crate（`gelv/token/Cargo.toml`，包名 `gelv-token`）并加入根 workspace，准备 `themes/`、`docs/decisions/`。
- 本地检查用标准 Cargo 命令：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`。
- 对底座做一次时间盒预检（见 §7），不写生产代码。

完成判据：§5 里标 M0/M1 的决策都有结论；上述标准 Cargo 命令在仓库根目录全部通过；README 能指引到设计文档与路线图。

### M1 · Token 核（1–2 周）

按 [tokens.md](design/liyunian-gelv/tokens.md) 实现独立 crate，不含任何 UI 依赖。建议内部顺序：

1. key 语法与 `RawValue` / `KvBatch` / 诊断结构。
2. JSON、TOML adapter（同内容同结果）；`SourceToken`；挂载顺序、同源重复报错、跨源覆盖。
3. `Token<T>` 常量句柄（`const fn new(key)`、不实现 Deref）与类型化 `get`。
4. 引用解析（前向/后向、成环、类型一致）；`TokenValue` trait 与 v0 标量转换器：Color、Length、Number、Duration、Easing、FontWeight、FontFamily。
5. `TokenStore` builder：挂载 → 读取 → 合并 → 需求 → 预热 → 冻结；`ThemeSnapshot` 不可变、只读、已缓存。
6. 需求集合收集 API（按 M0 的决定）与错误模型（源 / 阶段 / key / 期望类型 / 原始值摘要）。

完成判据：tokens.md §9 逐条有自动化测试；预热后 `get` 不再访问源；主题切换/热重载是整快照替换；crate 无全局可变主题。

注意：复合类型（Shadow、TextStyle、Layer）可在 M2 再补，但 `TokenValue` 的设计要先容得下它们。

### M2 · 最小主题数据（2–4 天，可与 M1 并行）

给 Token 核一份能真实跑起来的主题，也给擂台准备素材。

- 定规范格式（JSON 或 TOML 二选一，另一格式只做兼容测试）；`themes/` 下放 base + light / dark / light-high / dark-high。
- 补上文档里没有的具体值：全部 `color.*` 语义角色的色值、字体族选型与许可（含中文回退）、elevation 各级数值配方、motion 曲线、`layer.*`、`layout.*` 断点、`opacity.*`。已有初值的（space / size / radius / border / typography / duration）直接落盘。
- 实现复合类型转换（Shadow、TextStyle）并通过预热。
- 对比度自动检查（color-surfaces §6 与验收条款）。

完成判据：四个 profile 全部通过 prepare（缺角色/类型错即失败）；对比度检查通过；能导出一份 token 值清单供陈列室/擂台使用。

### M3 · 底座擂台与拍板（2–4 周，限时）

按 [ui-foundation.md](design/liyunian-gelv/ui-foundation.md) §5–§7 的清单，用 M1 的 token 核和 M2 的主题，在 GPUI 0.3.0 与 iced 0.14 上各做同一张模拟页面并记录数据。这是选型原型，不演变成生产架构。

要特别留意的三件事：

- **中文输入与无障碍**：IME 组字、选区、剪贴板、撤销重做，以及 AccessKit / UI Automation 能否从底座暴露。若候选底座的语义桥不成立，评估要包含“自建适配层”的成本。
- **截图确定性**：固定字体、固定 DPI、GPU 差异；“可截图回归”本身就是选型门槛。
- **邮件正文嵌入**：按总纲 §7 提前验证或明确接受降级。

完成判据：一份含截图、数字与结论的选型报告；一个明确的底座决定；已知短板及其应对（适配层 / 降级 / 等待）。原型打完分后不保留为产品代码。

### M4 · 基座原语（6–10 周）

按 [foundation-scope.md](design/liyunian-gelv/foundation-scope.md) §4 与 [ui-foundation.md](design/liyunian-gelv/ui-foundation.md) §8 的顺序，在选定底座上先立适配层边界，再逐个子系统实现，并对照各自设计文档的“验收”一节验收：度量与 Box → 排版与文本输入 → 颜色/状态层 → 焦点与键盘 → Elevation/阴影 → 浮层与层级 → 滚动与虚拟化 → 动效。

- 固定字体/固定 DPI 的截图与几何基线，在第一个绘制原语（Box 的边框、圆角、裁剪）出现时建立，不等组件。
- API 导出检查与“禁止裸样式”的 compile-fail 测试，从适配层与第一组公开原语起就存在。
- 早期可以做小范围纵向冒烟（例如主题快照 → 一个 Box → 一段文字 → 焦点），它的定位是验证适配层与快照边界的**风险探针**，不是里程碑交付物，不计入任何完成判据，不作为进度展示；探针里任何为了“先跑起来”而绕过公开 API 的代码都不允许留进代码库。
- 不先做 `Text`/`Button`/`TextField` 的骨架来倒推原语顺序；这些属于 M5，等原语成立后按完成定义实现。

完成判据：各子系统设计文档的验收条目通过；一个不含业务数据的薄样例（例如设置表单或收件箱骨架）只用公开原语与原语级 API 搭出来，键盘可走通、中文可输入、四主题与 100–200% 缩放成立。薄样例是验收夹具，不是产品页面。

### M5 · 内核组件与陈列室（8–12 周，分批）

按依赖分批，每批结束后组件必须同时满足 [engineering-foundation.md](design/liyunian-gelv/engineering-foundation.md) §7 的完成定义才勾掉：

1. 展示与操作：Text、Icon、Image、Surface、Divider、Button、IconButton。
2. 输入：TextField、TextArea、Checkbox、Radio、Switch、Select。
3. 组织与集合：Tabs、ListRow、ScrollArea、VirtualList、SplitPane。
4. 浮层与反馈：Tooltip、Menu、Popover、Dialog、Toast、Spinner、Progress、Badge。

每批同时产出：陈列室条目（全部变体/状态/四主题/四缩放/长中文）、截图与几何基线、无障碍语义树快照、事件与键盘测试。完成定义逐组件适用：一个组件必须满足 §7 全部条款才算完成。分批只是施工组织，不构成提前开业务页面的理由——开工前置按 foundation-scope §4，内核组件与陈列室补齐后（M6）才允许业务页面。

### M6 · 集成样例与业务页面

先做 engineering-foundation §4.5 的 5 个薄样例（邮箱式多栏 + 虚拟列表、工作区三栏、设置/表单、删除确认模态流、长中文编辑），它们只验证原语组合与 API 成立。之后才写真实产品页面与领域运行时（存储、同步、邮件协议等，均不在格律内）。

## 4. 并行线与关键路径

- **关键路径**：M0 → M1 → M3 → M4 → M5 → M6。
- **并行 A（设计侧）**：M2 的主题数值/字体选型可与 M1 并行；M0 一结束就能开始，别等 M1 做完。
- **并行 B（风险核实）**：GPUI / iced 在目标平台上的能力预检放在 M0，用一两天换掉“擂台做完才发现硬伤”的风险。
- **贯穿**：工程护栏（§6）、文档与决策记录。

## 5. 开工前要拍板的决策

| # | 决策 | 最晚时点 | 建议 / 说明 |
| --- | --- | --- | --- |
| 1 | 目标平台与首发窗口形态 | M0 | 验收基线（Windows 测试镜像、UIA/Narrator）已隐含 Windows 首发，需明确确认；它直接决定擂台的评估权重 |
| 2 | 底座候选名单是否维持 GPUI / iced | M0 预检后、M3 拍板 | 先做 1–2 天能力预检再决定是否调整候选 |
| 3 | 需求集合（demand set）怎么收集 | M1 编码前 | 建议 v0 用显式登记 + 构建阶段累积的 builder API，不自动注册、不扫源码；等组件出现再评估是否需要宏 |
| 4 | 真实主题的规范格式（JSON 还是 TOML） | M2 | 另一种只做适配器兼容测试；两种都能读，不代表两种都要维护 |
| 5 | 字体族选型与许可 | M2 | 工程基座要求打包固定字体、截图不用系统字体；中文字体与许可证要一并确认 |
| 6 | workspace 结构与 crate 命名 | M0 | 根目录是标准 Cargo workspace（根包 `Liyunian`）；`gelv/` 是成员 crate 的分组目录；当前成员 `gelv/token`（包名 `gelv-token`） |
| 7 | 截图回归在哪里跑 | M4（第一个绘制原语前） | 固定 Windows 镜像，还是统一参考渲染器 + 容差；先定环境再建基线 |
| 8 | 第一个产品切片 | M5 前，仅用于排优先级 | 从产品侧选一个最小切片（例如快速捕获 + 收件箱），只用来决定组件分批的先后；不授权提前写产品页面，不改变组件完成定义 |
| 9 | Token 标量值类型（Color、Length、Number、Duration、Easing、FontWeight、FontFamily）放在哪个 crate | M1 编码前 | 建议 v0 先放在 `gelv-token`；等 color / metrics / typography / motion 子系统建立后再决定迁移或复用 |

其中 #3 在实现时还有一层技术选择：异构句柄（`Token<Color>` 与 `Token<Length>`）要能进入同一个需求集合，需要类型擦除（例如 `ErasedToken` + 转换器函数指针 / TypeId）。这不改变设计文档的三对象边界，但要在 M1 里先定 API。

## 6. 工程护栏的启用时点

| 触发点 | 启用的护栏 | 依据 |
| --- | --- | --- |
| M0 | fmt / clippy / test；决策记录 | 工程基座 §8 快速层 |
| M1 | token 单元/不变量测试；API 文档 | tokens.md §9 |
| M2 | 主题校验、对比度检查 | color-surfaces 验收 |
| M4（第一个绘制原语起） | 固定字体/固定 DPI 的截图与几何基线；API 导出检查 | engineering-foundation §3、§4.3、§6 |
| M4（排版/输入、浮层/滚动子系统交付时） | 键盘/IME 脚本测试、语义树快照、浮层/滚动专项回归 | engineering-foundation §4 |
| M5（VirtualList 起） | 性能基线与预算（先测后定） | engineering-foundation §5 |
| M6 | 集成样例与 UIA/Narrator 冒烟门禁 | engineering-foundation §4.4、§4.5 |

## 7. 主要风险

- **底座的平台成熟度**：若目标平台是 Windows，GPUI 0.3.0 的版本年轻和 Windows 支持成熟度需要实测（IME、UI Automation、DPI、字体回退）。这是最可能推翻排期的单点。对策：M0 预检 + M3 限时 + 预先承认缺口/适配成本。
- **范围总量**：26 个组件的“全部状态 × 四主题 × 四缩放 + 截图/语义/性能”工作量很大。对策：按子系统依赖顺序实现、组件分批推进、逐个按完成定义验收；不设演示节点来倒逼范围；估算只用于预期管理。
- **排期冲动**：拿可见 demo 或周数倒推，很容易滑向“先凑个能跑”。对策：里程碑出口只认设计文档的验收条款与完成定义，“能演示”不是出口条件；任何被包装成“基础能力”的临时实现都不算数。
- **主题数据被低估**：颜色值、字体、阴影配方都要人定，不是“填个表”。对策：M2 作为独立里程碑，M0 就启动设计侧。
- **适配层泄漏**：禁止页面拿到底座类型/裸样式，意味着要有一层干净的 adapter，底座不会自动满足。对策：M4 一开就立 API 边界并加导出检查。
- **范围外的东西提前混入**：HTML 邮件正文、富文本、复杂表格、领域运行时都不在基座。对策：M6 之前不碰；需要时单独立项。
- **文档与实现分叉**：实现若证明某条机制不成立，先改设计文档再改代码（工程基座 §9）。对策：决策记录 + 每里程碑回写文档。

## 8. 下一步

是否现在开工、以及是否先把设计文档逐篇审一遍，待你确认后再动代码。若确认开工，按 [todo.md](todo.md) 的 M0 清单：先拍板、建 workspace、做底座预检；随后并行启动 M1（Token 核）与 M2（最小主题数据）。
