# 理与念 · 开发路线图

相关：[格律设计文档](design/liyunian-gelv/README.md) · [当前待办](todo.md)

> 设计文档说“按什么约束建”，这里只说接下来按什么顺序做、每段做到什么程度算完。与设计文档冲突时，以设计文档为准。

## 现在在哪

已经有的：

- 设计文档：`docs/design/liyunian-gelv/` 下的 26 份，覆盖 Token 运行时、主题度量、盒模型/布局/排版/文本输入、颜色/抬升、焦点/无障碍/浮层/滚动/动效、内核组件、组件运行时与页面元素树、工程基座，以及图标集、图像资源、字段框架、RadioGroup、Listbox、Toast 六份组件规格。
- Token 核：`gelv/token/` 的 M1.5 已完成；复合值（`text-style`、`shadow-layer`、`elevation`）、CSS 规范适配器与 JSON/TOML 兼容、`ParseContext` 嵌套引用与字段路径错误、`SignedLength`、`FontStack` 都在，独立验收 37 条测试与标准 Cargo 检查通过（tokens.md §9 第 8 条 rust-analyzer 人工核对留在杂项）。
- 主题数据与工具：`themes/base.css` 有 64 条声明（50 标量 + 4 elevation + 7 type + 3 font），四份颜色 profile 各 42 个 `color.*`；`assets/fonts/` 有 13 个 OFL TTF 与许可证/选型报告；`gelv/theme/` 提供 106 个必需角色清单、引用/角色/语义检查、对比度矩阵、清单导出与真实 CSS 接入。M2 独立验收已通过：真实主题无夹具四 profile prepare、106 角色、对比度/语义/导出与失败路径全部核对，19 条独立验收测试通过。
- 底座：M3 选型完成，UI 底座定为 **GPUI 0.3.0**（`gpui_platform = "=0.3.0"`，Windows D3D11 后端）；选型报告在 `docs/notes/2026-12-26-base-selection.md`，设计文档已同步底座决定与应对（圆角自担、字体分段回退与 emoji 路由、截图环境、无障碍、邮件正文降级）。GPUI 有 AccessKit/UIA、Gaussian sigma+spread 阴影、`uniform_list`；已知缺口按报告与设计条款处理。
- M4 适配层首段已合入 `main`：`gelv/ui` 有私有 GPUI 0.3.0 适配层（GPUI 类型只在 `adapter` 内）、公共 API 封口守卫（导出清单快照、源码扫描、裸值类型扫描、trybuild compile-fail）、动态扫描 `assets/fonts` 的字体注册、四 profile × 四有效 UiScale 的 16 张截图与几何基线、统一输入脚本、可控时钟、首版 Box（背景/边框/圆角/矩形裁剪/固定尺寸与偏移）、release 性能基线测量入口（`perf/baseline.json`，`budget.status = pending`）。
- M4 已落地的子系统：颜色与度量（`color.rs` sRGB/source-over/语义解析/WCAG 辅助，`metrics.rs` 取整/hairline/圆角/`UiScale::recompute`，36 个真实窗口半透明像素探针对齐 sRGB source-over）；Box 核心（测量/排布协议、Hug/Fill/Fixed、min/max、margin、clip 与命中共用几何、基线、出流、`LeafMeasure`）；动效运行时（`motion.rs`：Clock 驱动、重定向、减少动态效果、标准过渡目录）；文本输入内核（`text_input.rs`：`TextInputModel`，grapheme/选区/命令/撤销重做/事务/IME 会话，未接线）；排版核心与适配层文本（`typography.rs` 字体目录/覆盖/emoji 呈现路由/断行/省略/`Text` 原语；集成已完成：`TextWrap`/`impl Into<String>`、GPUI `TextShaper`、`Text`→`Node::Text` 逐簇绘制、`TextMeasure` 叶测量与 5 张公开 `Text` 真实基线）；无障碍语义模型（`semantics.rs` 平台无关语义树、角色/状态/动作、确定性快照与虚拟列表语义；UIA/AccessKit 桥未接）；交互状态层（`state.rs`：`InteractionState`/`paint_state`/`StateLayer`，40 项单测；尚未接生产消费者）；抬升与阴影（`elevation.rs` 私有 + `Box::elevation`，GPUI `BoxShadow` 多层外阴影与正负 spread、圆角、祖先矩形裁剪，16 张抬升截图基线）；元素树 `Element<M>`（`element.rs` 私有节点协议、`From<Box>`/`From<Text>`、`validate`/`diagnostic`、`UiError::new`）；图像资源核心 `image`（`ImageSource`、后台解码与取消、缓存/失败记录、`fit_image`）；焦点/键盘/指针平台无关模型 `focus`（`FocusModel`/`KeyDispatcher`/`PointerModel`）；组件 API 精确契约与组件运行时契约（`docs/notes/2026-12-26-component-api-contract.md`、`component-runtime.md` / `docs/notes/2026-12-27-element-runtime-contract.md`，冻结 `Element<M>`、`Pressable`/`FocusScope`/`TextInput` 原语与 `ViewHost`/`MessageSender`；运行时实现进行中）。
- 仓库是标准 Cargo workspace：根 `Cargo.toml` 是 `Liyunian` 入口包与 workspace 根，成员是 `gelv/*`；根工具链 Rust 1.101.0（GPUI 0.3.0 要求），edition 2024。

还缺的：

- **M4 收尾中（2026-12-27 恢复后，结果导向并行推进）**：已合入 main：元素树 `Element<M>`、图像资源核心+受限 SVG、焦点/键盘/指针纯模型、排版集成、滚动模型+`ScrollArea`/ScrollNode、布局原语+`AccessibleName`、`ViewHost`/`MessageSender` 最小闭环+运行时布局接入、交互原语+语义附着、测试扩展 `ViewSession`/`ViewGeometry`/`ViewCapture`、语义树运行时构建+AccessKit/UIA 桥、文本输入模型+适配层辅助+叠加 helper、浮层模型+接线 A（纯逻辑与绘制模块）、图像节点+适配层绘制、M4 fixtures；快照 `1a17dd6` 的批量四项检查全绿（788 passed）。进行中：运行时 interaction 挂载/命中/命令/状态层/焦点环/SplitPane 交互（`m4-runtime-interaction`，分支 `28b113c` 待审）、滚动/浮层/文本输入/图像的运行时 B 接线、图标管线（M5 前置）。待做：`ViewGeometry` 扩展到布局/交互节点与语义快照、release 性能预算冻结、M4 最终验收（verifier 独立验收+人工门禁清单：Narrator/真实中文 IME 等）、之后 M5/M6。
- **M5–M6 还没开始**：内核组件与陈列室、集成样例。
- **开源协议与版权声明还没定**（需要项目作者拍板）。
- **rust-analyzer 人工核对还没做**（tokens.md §9 第 8 条）。

所以当前顺序：按依赖铺 M4 基座原语 → M5 内核组件与陈列室 → M6 集成样例与业务页面。

已经定下的两个取舍：主题规范格式用受限的 CSS 自定义属性方言（`themes/*.css`：`:root` 规则、`--token-name: value;` 声明、`var(--token)` 引用，不引入选择器、级联与继承；复合值用带类型的值形式），JSON 与 TOML 适配器只保留兼容测试与内嵌源用法；目标平台先按 Windows 做，已有的测试镜像与 UIA/Narrator 验收都按 Windows 来，以后扩平台再说。

## 顺手先做的事

这些不挡上面的主线，想到就可以先做：

- 定开源协议，补 `LICENSE`、版权声明，把 `license` 字段写进 `Cargo.toml` 和 README。协议与署名需要项目作者拍板。
- 补一个真实使用公开常量句柄的样例，人工核对 rust-analyzer 的补全、跳转与重命名（tokens.md §9 第 8 条）。

## 怎么推进

开发以里程碑为单位，每个里程碑拆成可以并行的小任务。lead 负责派发任务和代码审查，不承担整块实现；实现由可复用的 agent 按方向完成。并发只受工具与机器上限约束，不设人为并发上限，任务就绪就派。

- 任务以完整交付为完成：实现、测试、对应文档和验收结果一起到位。只完成一部分就只报一部分，不勾掉里程碑条目。
- 同一个方向的 agent 长期复用，完成一个任务后继续接该方向的下一个任务，不因为任务结束就弃用。
- lead 自己掌控一条集成分支 `integrate`，作为开发期间唯一的汇合点；`main` 是闸门分支，只在 lead 统一验证通过后才前进。每个任务在从 `integrate` 切出的独立 worktree 与分支里做，开工前写明独占的文件或目录。worker 在自己的分支上直接提交，**不要例行 rebase**：分支基于较早的 `integrate` 是正常状态。只有 `integrate` 的变更确实影响到你时才 rebase——与你改动的文件冲突、你消费的 API/依赖发生变化、或上游变化导致检查失败——并相应调整受影响部分；上游前进但与你无关时直接 `git merge --no-ff` 合并进 `integrate`（merge commit 与其 merge-base 保留了分支从哪里来、何时开始开发的信息，无故 rebase 会抹掉它）。不把 `integrate` 或 `main` merge 进任务分支。worker 回报前只跑基本检查（`cargo fmt --all -- --check` 与 `cargo check`，或限定 crate 的 `cargo clippy -p <crate> …`）和自己判断值得跑的少量针对性单测；全套测试、trybuild、真实窗口与全量 workspace 检查留给 lead 在收口时统一跑。
- lane agent 有长期授权：自行从 `integrate` 开 worktree 与分支；任务太大时自行拆成几个完整的子交付（每个各自一个分支）；基本检查通过后自行用 `git merge --no-ff` 把分支合回 `integrate`：每个交付只留一条合并节点，不 squash、不改写 `integrate` 历史；合并不要求先 rebase（上游无关就直接 merge；冲突或依赖变化才 abort 后 rebase 调整再重试）。并发自行合并用仓库级合并锁 `.git/integrate.lock`（目录形式；已存在就稍等重试；持锁时确认主工作树干净且在 `integrate` 上→直接 `git merge --no-ff`；冲突则 abort+还锁→rebase 调整→重取锁重试；合并成功后移除自己的 worktree、保留分支、删锁）。lead 对所有改动 `integrate` 的命令也取同一把锁；合并后 lead 审 diff，闸门时统一验证，发现问题再派修复。
- lane agent 一次领取一串任务（队列）连续做：完成一个交付→基本检查→自己合并回 `integrate`→立刻做队列里的下一个，不等 lead；中途回报已合并内容即可。绝不把改文档、改测试、改一个函数或参数当成一个任务。到闸门时 lead 在 `integrate` 上跑完整标准检查、修掉失败，再把 `integrate` 一次合入 `main`。
- 用工单和 Timeline 记录任务；任务就绪就派，依赖未满足的压住；前一任务的契约（语法、类型、公开接口）定下来，依赖它的任务才开工。
- 任务按整块交付派发，不拆成小修小补：一个任务覆盖一个完整模块、一个子系统切片或一批组件（实现、测试、文档、验收证据一起，通常跨多个文件、几百到上千行）。同一子系统的相邻缺口和后续项并入同一任务与分支处理；lane agent 在任务内发现本子系统相邻的未完成项且不依赖未合入工作的，就在本任务内一并做完再回报。把工单写详细，让 agent 一次拿到完成整块交付所需的全部信息。
- `Cargo.toml`、`AGENTS.md`、本文件与待办这类手改共享文件只有 lead 能改；worker 需要时提给 lead。`Cargo.lock` 随造成改动的分支提交，合并冲突由合并者按实际依赖解决。
- 不做 PR：没有外部审阅者，lead 的本地审查就是审查；直接在本地合并，再把 `main` 推到 `origin`，避免远端的合并方式破坏历史。
- 任务回报前只跑基本检查（格式、类型检查）；每个里程碑或成批收口时 lead 在 `integrate` 快照上统一跑完整标准检查，并让独立验收 agent 对照设计文档和完成定义复验。标准检查不通过不算完成，`integrate` 不并入 `main`。
- 设计文档是约束来源；实现证明某条机制不成立时，先改设计文档，再改代码与测试。
- 一个里程碑的“做完的样子”全部成立才进入下一个。M3 的底座决定出来前不写生产原语，M5 全部满足完成定义前不写业务页面。

## 当前推进

M1.5、M2、M3 均已通过独立验收；底座定为 GPUI 0.3.0，选型报告与设计文档同步已入库。M4 的 `gelv/ui` 私有 GPUI 适配层、API 封口与确定性测试环境已合入；现在按原语子系统分线并行：适配层与测试环境、度量与颜色、Box 与排版、布局、焦点键盘与指针、文本输入、状态层与动效、抬升与阴影、浮层、滚动与虚拟化；每个子系统一个所有者。M5 按四批做，同批组件分给不同任务，陈列室与基线随组件一起交付。

## M1.5 · 复合值契约

先在 Token 核里把复合值的表达和解析补齐，仍然不依赖任何 UI 框架。

- 主题文件用受限的 CSS 自定义属性方言（`:root` 规则、`--token-name` 与 key 的句点映射、`var()` 引用；不接受 `:root` 之外的选择器、级联、继承、`calc()` 与 `var()` 回退）；排版角色与颜色 key 全部小写连写（`type.bodystrong`、`color.text.onaccent`、`color.focus.ringoffset`），elevation 用 `elevation.overlay`。
- 复合 token 在 CSS 里用带类型名的值形式（`text-style(...)`、`shadow-layer(...)`、`elevation(...)`），JSON/TOML 用带 `$type` 的等价映射；普通嵌套对象仍照旧展平；`FontStack` 字体角色是有序字符串列表。
- 让转换器能拿到解析上下文，使 `Map`/`List` 里的 `$ref` 按与顶层 key 相同的规则追链、查环、查类型。
- 有符号长度：给阴影偏移、`spread`、字距这些明确允许负号的字段一个类型或转换路径；普通 `Length` 仍然拒绝负值。
- 实现 ShadowLayer、Elevation、TextStyle 等复合类型与转换器，字段按 elevation.md §3 与 typography.md §3；elevation 的 surface/border 配对按 elevation 文档。类型 v0 先放在 `gelv-token`，以后子系统立起来再看是否迁移。
- 实现 CSS 适配器（受限方言），接入 `SourceToken` 与 `TokenStore`；JSON/TOML 适配器同步支持复合值的等价写法，三种适配器对同内容的主题得出相同结果。
- 复合值的错误要能指出 key 和出错字段路径，保留原始值摘要。
- 更新 tokens.md 与 ui-foundation.md，写清 CSS 规范写法、复合值写法、嵌套引用与错误规则；补单元测试、属性测试（嵌套环、字段类型不符、缺字段）与 insta 快照。

做完的样子：`type.*` 和 `elevation.*` 能真实写进 CSS 主题文件并通过 prepare；同一主题用 JSON/TOML 的等价写法得到相同结果；复合值里的引用前向、后向都能解析，嵌套环被拒绝；字段缺失或类型不符时能报出 key 和字段路径；标准 Cargo 检查通过。

## M2 · 最小主题数据

给 Token 核一份能跑起来的主题，也给底座比较准备素材。标量选值和字体选型可以在 M1.5 期间先做，复合 token 等 M1.5 完成后再写。

- `themes/` 下放 base 与 light / dark / light-high / dark-high 四个 profile，用 CSS 自定义属性写；主题语义（必需角色、引用检查、对比度、导出）放 `gelv/theme/`，Token 运行时保持通用。
- 标量：选色板，填齐全部 `color.*` 语义角色，补登 `color.shadow.*`、`color.state.*`、`color.selection.*` 等被引用的角色；space / size / radius / border（不含 hairline）/ opacity 按已有初值或调整后的值落盘；motion 曲线、`layer.*`、`layout.*` 断点按文档初值转录。
- 字体：`font.*` 字体角色与有序回退链；`type.*` 排版角色按 typography.md 的字段写成复合值。
- 抬升：四级 elevation 配方与 surface / border 配对，写成复合值，含 `color.shadow.*` 引用。
- 必需语义角色清单与引用检查：四个 profile 的角色一一对应；角色改名后能发现残留引用。
- 对比度自动检查：按 color-surfaces §6 的矩阵覆盖正文、弱文本、边框、焦点环与各表面，以及 hover / pressed / selected / disabled 状态层叠在对应底色上的合成结果；高对比主题用更高门槛。
- 导出 token 值清单，供陈列室与擂台使用。

做完的样子：四个 profile 全部通过 prepare（缺一个角色、字段缺失或类型不对都会失败）；对比度检查通过；引用检查能发现改名残留；能导出一份 token 值清单。theme-metrics §7.5 的截图验收，以及 §9 里依赖渲染的缩放、组件条款，留给 M4。

## M3 · 底座选型

用 M1.5 的 token 核和 M2 冻结的主题快照 v1，按 ui-foundation.md §5–§7 与 foundation-scope.md §4.2 的清单，在 GPUI 0.3.0 和 iced 0.14 上各做同一张模拟页面并记录数据。主题能跑起来就可以开擂，不等 M2 的视觉打磨、引用检查和导出完善。这是选型原型，不演变成生产架构。

特别留意：

- 中文输入与无障碍：IME 组字、选区、剪贴板、撤销重做，以及 AccessKit / UI Automation 能否从底座暴露。语义桥不成立时，要算上自建适配层的成本。
- 截图确定性：固定字体、固定 DPI、GPU 差异。“能截图回归”本身就是选型门槛。
- 邮件正文嵌入：按 ui-foundation §7 提前验证，或明确接受早期降级。

还要覆盖：Box / 布局与测量、圆角裁剪下的多层模糊阴影、浮层与滚动虚拟化、DPI 与缩放来源、文本塑形/断行库的归属、可注入时钟与减少动态效果来源。component-api §8 的五段真实调用样例（邮件列表行、写邮件表单、删除确认框、三栏工作台、设置页）与精确 API 签名不在 M3 的双底座裸原型里验证，移入 M4 适配层边界任务（见 M4 第 1 步）。

做完的样子：有一份带截图、数字和结论的选型报告；选定一个底座；写清已知短板和应对办法；并得出 M4 需要的事实：适配层放哪、crate 怎么切、截图环境和容差、文本塑形与断行归谁、无障碍桥方案、UiScale 来源、时钟与减少动态效果来源、组件 API 的句柄归属与签名冻结约束、性能基线的测量计划与预算冻结口径。组件 API 的精确签名与五段调用样例在 M4 适配层边界用 GPUI 实际底座冻结并验证；性能预算不拿 debug 数据定值，由 M4 首任务测 release 基线后写入并在 M5 前冻结。原型不保留为产品代码。

## M4 · 基座原语

在选定的底座上先立适配层边界，再按下面的顺序做；每一步对照对应设计文档的验收条款。

1. **适配层边界、API 封口与确定性测试环境。** 第一个公开原语出现时就建立。公共 API 不导出底座类型、原始样式字段与绘制接口；加导出检查和“禁止裸样式”的 compile-fail 测试。固定字体、固定 DPI 与缩放的测试环境，统一的输入事件脚本，可控时钟。第一个绘制原语（Box 的边框、圆角、裁剪）出现时建立截图与几何基线。组件 API 的精确签名、句柄归属与五段调用样例已按 GPUI 0.3.0 实际底座冻结在 `docs/notes/2026-12-26-component-api-contract.md`（编译验证在 M5 组件壳落地后）；release 性能基线测量已建立（`gelv/ui/perf/baseline.json`），预算配置在 M5 前冻结。
2. **度量与颜色值。** UiScale、逻辑单位、取整、hairline、跨显示器重建；sRGB 颜色值、语义角色解析、source-over 合成与对比度矩阵。颜色值先做，因为 Box 的边框、背景和文字绘制马上要用。
3. **Box 核心与排版并行。** Box：测量/排布协议、Hug/Fill/Fixed、min/max、裁剪、命中几何。排版：字体注册与回退、塑形、断行、截断、测量、基线、绘制。Box 给排版提供通用测量接口，排版的文本测量与基线接回 Box。Box 的文本相关验收等排版接上后再补，不等完整 Box 验收才开始排版。
4. **布局原语。** HStack / VStack / Grid / Spacer / Adaptive 先做，只依赖 Box 协议。SplitPane 的拖拽、键盘与指针捕获等焦点和指针就绪后再接。Adaptive 换断点时保留滚动位置、焦点和输入状态。
5. **焦点、键盘与指针。** 焦点模型、焦点可见性、Tab 顺序、焦点作用域、键盘激活、快捷键分发（先留出编辑与 IME 的上下文钩子）、指针捕获与命中测试。无障碍语义词汇和树从 Box 与第一个原语起就跟着长；焦点就绪后接上 focused 状态与动作；平台桥按 M3 的结论接入 UIA。
6. **文本输入：先内核，再接接线。** 编辑内核（grapheme 边界、选区、编辑命令、撤销重做、剪贴板语义、事务、IME 会话状态）在排版就绪后就能写和单测。接线（焦点、IME 优先于快捷键、指针选择与拖动、光标/选区滚入视野、选区颜色、无障碍 textbox 语义）要等焦点、颜色、滚动与无障碍就绪。文本输入以接线完成算交付。
7. **状态层与动效运行时。** 交互状态层（hover / pressed / selected / focus-visible / disabled / loading / invalid）在颜色与焦点/指针之后建立，值统一来自 token。动效运行时（时长与曲线求值、过渡运行器、中断重定向、减少动态效果、可控时钟）在底座与度量之后尽早建立，不放到最后；标准过渡目录随着颜色反馈、焦点环、浮层进退、滚动条淡出这些消费者补齐。
8. **抬升与阴影。** 颜色、Box 圆角和裁剪、M3 核实过的阴影渲染能力之后，再做四级 elevation；阴影与表面色调、细边线配对。涉及滚动容器、嵌套浮层、裁剪父容器的验收等滚动与浮层就绪后再做。
9. **浮层。** 浮层宿主与层级，锚定、边界避让、翻转/平移与视口约束，生命周期与关闭原因（Esc、点击外部、按下释放不误关），模态遮罩、焦点陷阱、初始焦点与归还、背景 inert，无障碍语义，退场动效，内部超长内容滚动。依赖 Box 几何、焦点、无障碍、动效与颜色/阴影。
10. **滚动与虚拟化。** ScrollState、裁剪视口、滚轮/触控板/键盘滚动，滚动条（指针捕获与动效淡出），焦点滚入视野与滚动锚定，虚拟化契约（稳定 key、可变高度测量修正、逻辑焦点与选区保持、无障碍总数与索引），最后是 VirtualList 机制。浮层和滚动会互相用到：滚动里开浮层、浮层关闭回到同一逻辑项，契约先定，交叉验收等两边都落地后再做。
11. **元素树与组件运行时。** 组件 API 契约把页面元素统一为 `Element<M>`，交互原语为 `Pressable`/`FocusScope`/`TextInput`，宿主入口为 `ViewHost<S, M>` 与 `MessageSender<M>`，`view(&S) -> Element<M>` / `update(&mut S, M, &MessageSender<M>)` 驱动消息分发、重建保持、校验与无障碍/焦点/文本输入/滚动/浮层的接线；设计与拆分见 `docs/design/liyunian-gelv/component-runtime.md` 与 `docs/notes/2026-12-27-element-runtime-contract.md`（任务：`m4-element`、`m4-layout`、`m4-host-runtime`、`m4-testing-extension`、`m4-interaction`、`m4-text-wiring`、`m4-uia` 等）。图像资源（来源句柄、异步解码与取消、窗口内存缓存、失败记录与拟合几何）是 M5 `Image` 的前置，按 `image-assets.md` 实施。

做完的样子：各子系统设计文档里的机制条款通过；用只依赖公开原语和原语级 API 的夹具或薄样例（例如用原语搭出的表单布局与列表骨架，不依赖 M5 的组件）验证键盘能走通、中文能输入、四主题和 100–200% 缩放成立。写成组件行为的条款（菜单/Select、TextField、VirtualList 组件壳、嵌套浮层等）归 M5，对应组件交付时验证。

## M5 · 内核组件与陈列室

按依赖分四批。每批做完，组件要同时满足 engineering-foundation.md §7 的完成定义，才算完成：

1. **展示与操作**：Text、Icon（先定图标集规格：网格、描边、光学对齐与来源）、Image（先定解码与资源策略）、Surface、Divider、Badge、Button、IconButton。
2. **输入（不含 Select）**：字段框架（label / description / error 与无障碍关联），然后 TextField、TextArea、Checkbox、Radio（含 RadioGroup）、Switch。
3. **组织与集合**：ListRow、Tabs、ScrollArea、SplitPane、VirtualList（公开组件壳，机制在 M4；`Text`、`ScrollArea`、`SplitPane` 与布局原语由 M4 的 `gelv_ui` 交付并重导出，M5 不造第二套壳）。
4. **浮层与反馈**：Tooltip、Popover、Menu、Dialog、Toast（先定队列与宿主职责）、Spinner、Progress；最后做 Select，它依赖浮层、Listbox 契约、typeahead 和虚拟列表。

每批同时产出：陈列室条目（全部变体、状态、四主题、四缩放、长中文）、截图与几何基线、无障碍语义树快照、事件与键盘测试。分批只是施工上的先后，不代表可以提前开业务页面：内核组件和陈列室补齐后（M6）才写业务页面。

组件前置规格已经独立成文：`icon-set.md`、`image-assets.md`、`field-framework.md`、`radio-group.md`、`listbox.md`、`toast.md`，实现各批次时按它们执行。

## M6 · 集成样例与业务页面

先做 engineering-foundation §4.5 的 5 个薄样例（邮箱式多栏 + 虚拟列表、工作区三栏、设置/表单、删除确认模态流、长中文编辑），只验证原语组合与 API 成立。之后才写真实产品页面与领域运行时（存储、同步、邮件协议等，都不在格律里）。

## 下一阶段（候选，尚未开工）

收口之后的工作由文档治理、开发工具（devtools）与业务种子页构成。文档治理把 26 份设计文档改写为叙事/陈述体、把 98 份过程记录统一修订勘验，并完善 AGENTS.md 与各级 README；开发工具把性能并入 devtools，基于真实数据做 P50/P80/P99 与可观测面板（含 VirtualList 10k 基线重测）；热重载作为单独的大任务，按重叠式双进程延迟热载 + watch supervisor + 资源/主题热载推进；业务种子页把 `samples::mail` 升格为真实邮件页，用真业务页压测基座。人工勘验（真实 UIA/Narrator、微软拼音 IME、跨机/跨显示器基线、硬件延迟）延后到业务上线后直接拿业务试。分配与旧任务隔离对照见 `docs/notes/2026-12-27-next-stage-replan.md`。

## 一直适用的几条做法

- Token 核不依赖任何 UI 框架；只有一个底座；页面拿不到裸样式、裸颜色、裸尺寸和底座类型，缺能力就回基座补。
- 子系统交付时把自己的测试、基线和检查一起带上，不拖到最后补。
- 不拿 demo 或“先凑个能跑”倒推实现；一个组件是否完成，只看 design 文档的验收条款和 engineering-foundation §7 的完成定义。
- 实现如果证明某条设计不成立，先改设计文档再改代码与测试。
- 这些都是为了自己用着顺手、代码将来还能改，不是为了走流程或给别人看。

## 几个容易低估的地方

- 复合值契约是 M2 之前的硬前置；不先补它，`type.*` 与 `elevation.*` 写不进 KV。
- 底座的平台成熟度是最可能改变顺序的一件事：GPUI 0.3.0 在 Windows 上的 IME、UI Automation、DPI、字体回退要实测，GPUI 与 iced 各有短板。
- 26 个组件，每个都要全部状态 × 四主题 × 四缩放 × 截图/语义/性能，量不小；按依赖一步步做，别先铺默认态。
- 颜色、字体、回退链、阴影配方是真正的设计活，不是填表。
- 适配层容易漏底座类型和裸样式，从第一个原语起就守住。
