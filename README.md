# 理与念 Liyunian

理与念是一个个人开源项目，当前的工程主体是写在 Rust 与 GPUI 0.3.0 之上、由 token 驱动、面向 Windows 的闭集 UI 基座“格律”（Gelü，代码与目录名 `gelv`）；产品页面与领域运行时排在基座之后，尚未开始。

![Rust 工具链 1.101.0](https://img.shields.io/badge/Rust_toolchain-1.101.0-orange)
![Windows 优先](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Windows%20%E4%BC%98%E5%85%88-0078D4)
![UI 基座 GPUI 0.3.0](https://img.shields.io/badge/UI%20%E5%9F%BA%E5%BA%A7-GPUI%200.3.0-6E56CF)
[![文档入口](https://img.shields.io/badge/docs-%E6%96%87%E6%A1%A3%E5%85%A5%E5%8F%A3-blue)](docs/README.md)
[![文档站](https://img.shields.io/badge/%E6%96%87%E6%A1%A3%E7%AB%99-GitHub%20Pages-2ea44f)](https://hanyang06.github.io/Liyunian/)
[![Machine checks](https://github.com/HanYang06/Liyunian/actions/workflows/machine-checks.yml/badge.svg)](https://github.com/HanYang06/Liyunian/actions/workflows/machine-checks.yml)
[![Tests](https://github.com/HanYang06/Liyunian/actions/workflows/tests.yml/badge.svg)](https://github.com/HanYang06/Liyunian/actions/workflows/tests.yml)
[![Build](https://github.com/HanYang06/Liyunian/actions/workflows/build.yml/badge.svg)](https://github.com/HanYang06/Liyunian/actions/workflows/build.yml)
[![CodeQL](https://github.com/HanYang06/Liyunian/actions/workflows/codeql.yml/badge.svg)](https://github.com/HanYang06/Liyunian/actions/workflows/codeql.yml)
[![Docs](https://github.com/HanYang06/Liyunian/actions/workflows/docs.yml/badge.svg)](https://github.com/HanYang06/Liyunian/actions/workflows/docs.yml)
![Python Scripting](https://img.shields.io/badge/Python-Script%20Support-green)

## 理与念与格律

理与念想做的不是又一个通用 GUI 框架，而是一套属于自己的界面系统，用来承载之后的产品页面。界面的一致性很少由某个按钮单独决定，它来自颜色、间距、圆角、阴影、排版、状态、焦点、浮层与无障碍这些贯穿所有页面的约定；这些约定如果分散在各自的页面里，代码会越来越难改，键盘用户、读屏用户与不同缩放下的使用者最容易成为被遗忘的一方。格律把这些约定收进一处，让页面只描述内容、状态与交互。名字里，“格”是格子、格式、规格，“律”是规律、节律——念头可以自由，界面得有格律。

格律不拥有窗口、GPU 渲染、文字排版、输入法、剪贴板和操作系统无障碍树，这些由选定的原生底座承担；它拥有 token 对象模型、主题文件访问、原语、组件、陈列室与验收测试。仓库只有一个 UI 底座，不在一个窗口里混用两套 UI 框架；界面与业务同进程、同语言，直接函数调用。项目出于个人兴趣开发，目标是让自己用着顺手、代码将来还能改。

## 格律的设计取向

**Token 是句柄，不是值。** 组件与页面持有 `Token<T>` 句柄，实际值来自一份已经预热的 `ThemeSnapshot`。主题用受限的 CSS 自定义属性方言写成：`themes/base.css` 给出共享的度量、排版、抬升与动效角色，四个 profile 文件各自给出 `color.*` 配色；`gelv-token` 负责 key 语法、引用解析、复合值类型转换与错误，`gelv-theme` 要求 106 个必需语义角色齐全、角色映射一致、语义规则成立，并对文本、表面、边框、焦点环与状态层做对比度检查。主题只有在全部内容通过准备后才会交给窗口；缺一个角色或类型不符，失败发生在开窗之前，不会出现半套主题。渲染期间只从快照取值，不读文件、不查字符串；页面拿不到裸颜色、裸尺寸、裸样式和底座类型，新的视觉效果需要先成为 token 角色，再由基座消费。

**闭集与封口。** 格律是一套闭集系统：106 个语义角色、26 个内核组件和 14 个图标构成固定的词汇表，组件只暴露有限的变体、尺寸、状态与槽位。公共 API 不导出 GPUI 类型：`gelv-ui` 是工作区内唯一接触底座的 crate，GPUI 类型只出现在它私有的 `adapter` 模块里；`gelv-components`、`gelv-gallery` 与 `gelv-samples` 只依赖 `gelv_ui` 的公开 API 和 token 值类型。封口靠守卫而不是口头约定维持——导出清单快照、公共源码扫描、裸值类型扫描、样式面签名白名单，以及一组 trybuild compile-fail 用例，使裸颜色、裸 padding、裸圆角、裸尺寸与底座类型在编译期失败。闭集让行为可穷举、可回归，也让页面无法悄悄绕过规则；底座缺少的能力回到基座补齐。

**无障碍。** 无障碍是原语与组件的契约，不是最后补上的一层。每个有意义的绘制元素都会进入语义树，带有闭集角色、名称、描述、值、状态、动作、关系与物理 bounds；焦点顺序、roving 组、模态焦点陷阱与关闭归还由焦点模型统一维护；对比度由主题层自动检查，状态不只靠颜色区分，缩放与减少动态效果也有对应的主题与运行时支持。语义树映射到 AccessKit 与 Windows UI Automation，并以确定性快照保存为基线；平台读屏与真实输入法的人工验收属于另一道门禁。

**确定性测试与基线。** 可见行为尽量在真实 GPUI 窗口中、以可重复的方式验证。测试环境固定字体、DPI、有效缩放、输入脚本与可控时钟；窗口用 `render_to_image` 读回截图，截图逐像素、几何与语义快照逐文本与基线比较，失败时保留实际图、差异图与报告。真实窗口默认离屏、不抢焦点、不出现在任务栏与 Alt+Tab 中，多个工作树并行测试时不会互相打断或扰动桌面；设置 `GELV_VISIBLE_WINDOWS=1` 时测试窗口可见。性能同样进入验收：release 基线覆盖启动、输入、滚动、列表、浮层与重排等场景，预算冻结在 `gelv/ui/perf/baseline.json`，并带空闲不持续请求帧、虚拟列表只实现可见范围等硬约束。组件的完成定义把实现、测试、基线、文档与验收放在一起，没有通过验证的组件不算完成。

**设计文档与教程。** 格律的文档分清了两件事：设计是什么，以及怎样学会使用它。`docs/design/liyunian-gelv/` 的设计文档是约束来源，以叙事陈述当前的设计机制与取舍；决策过程、实验数据与验收记录不写进设计文档，而是留在按日期归档的 `docs/notes/`。教程是另一条线，面向第一次接触格律的读者，从在 Windows 上跑起仓库、写出第一页，到参数、样例、参考与排障，围绕使用路径组织并允许具体步骤与示例。设计文档回答“规则是什么、为什么这样定”，教程回答“怎样把它用起来”；两者互相链接但不互相替代。

## 建设现状

已落地的部分覆盖 M1.5 至 M6：基座原语、26 个内核组件、陈列室、五个集成样例、release 性能预算与开发基础设施都已就位。

M1.5 与 M2 落在数据与主题层。`gelv/token` 的 token 运行时支持标量 token 与 `text-style`、`shadow-layer`、`elevation` 等复合值，把受限 CSS 自定义属性方言作为规范主题格式，JSON 与 TOML 适配器对同一份主题得出一致结果；引用解析、预热、快照与错误都在这里完成，复合值的错误带 key 与出错字段路径。`gelv/theme` 建立主题语义层：106 个必需语义角色、base 与四个 profile 的 prepare、角色一一对应与改名残留检查、语义规则、对比度矩阵和 token 值清单导出。`themes/` 存放 `base.css` 与 light、dark、light-high、dark-high 四个 profile，`assets/fonts/` 随仓库分发 7 族 13 个字体文件及各自的许可证与署名。

M3 选定了 UI 底座 GPUI 0.3.0（Windows D3D11 后端）。M4 在它上面立起了 `gelv/ui` 的基座原语：私有 GPUI 适配层与公共 API 封口、固定字体与缩放的确定性测试环境、Box 的测量排布与裁剪、颜色与度量、HStack/VStack/Grid/Spacer/Adaptive/SplitPane 布局、排版与字体回退、文本输入内核与 IME 接线、焦点/键盘/指针模型、交互状态层与动效运行时、四级抬升与多层阴影、浮层宿主、滚动与虚拟化、图像资源（PNG/JPEG/WebP/GIF 与受限静态 SVG）、图标管线、语义树及 AccessKit/UIA 桥、元素树 `Element<M>` 与视图宿主 `ViewHost`/`MessageSender`。M5 在这套原语上交付 26 个内核组件——Text、Icon、Image、Surface、Divider、Badge、Button、IconButton、TextField、TextArea、Checkbox、Switch、RadioGroup、Select、ListRow、Tabs、ScrollArea、SplitPane、VirtualList、Tooltip、Popover、Menu、Dialog、Toast、Spinner、Progress——以及陈列室 `gelv-gallery`：11 个分节、四主题 × 四缩放矩阵、截图/几何/语义基线、键盘与指针脚本、四 profile 对比度检查；陈列室是独立开发目标，发布产品不包含它的入口。M6 交付了 `gelv/samples` 的五个薄集成样例：邮箱式多栏与 10k 虚拟列表、工作区三栏、设置/表单、删除确认模态流、大文本中文编辑；它们只用公开 API 组合而成，不引入存储、网络或真实协议。真实产品页面与领域运行时尚未开始。

工程基座与上述成果一同落地：`gelv/ui/tests/baselines/` 与 `gelv/gallery/tests/baselines/` 保存截图、几何与语义基线，`gelv/ui/perf/baseline.json` 保存 release 性能基线与已冻结的预算；`scripts/dev/` 的构建锁、合并锁、进程治理、日志聚合、闸门与文档守卫，让多工作树并行开发时的构建与验证保持可控，真实窗口测试默认离屏静默。工具链固定为 Rust 1.101.0，配置在 `rust-toolchain.toml`。

开发工具 `gelv-devtools/p99` 仍在起步阶段，目前只有最小进程入口；Inspector、真实 P50/P80/P99 性能观测等后续能力列在路线图与待办中。真实 UIA/Narrator 读屏、微软拼音输入法、跨机/跨显示器基线与硬件延迟尚未经过人工验收，相关清单留在待办中。

## 仓库地图

仓库根是标准 Cargo workspace：根 [Cargo.toml](Cargo.toml) 是 `Liyunian` 入口包与 workspace 根，成员为 `gelv/*` 和 `gelv-devtools/*`，根 [src/main.rs](src/main.rs) 目前只是占位入口；[rust-toolchain.toml](rust-toolchain.toml) 固定工具链与组件，[deny.toml](deny.toml) 配置 cargo-deny 的公告、许可证、禁用项与来源策略。

| 路径 | 包 | 职责 |
| --- | --- | --- |
| [`gelv/token/`](gelv/token/) | `gelv-token` | Token 运行时：`Token<T>` 句柄、原 token、KV 适配器（受限 CSS 自定义属性方言，JSON 与 TOML 作为兼容适配）、复合值（`TextStyle`、`Elevation`、`ShadowLayer`、`FontStack`）、引用解析、`TokenStore`、`DemandSet`、预热与 `ThemeSnapshot`、结构化错误；不依赖任何 UI 框架。 |
| [`gelv/theme/`](gelv/theme/) | `gelv-theme` | 主题语义层：106 个必需语义角色的清单、`ThemeBundle` 与 prepare、base 与四个 profile 的配色角色和共享源、引用/语义/对比度检查、token 值清单导出；`themes/` 的真实 CSS 由此接入。 |
| [`gelv/ui/`](gelv/ui/) | `gelv-ui` | 基座原语：工作区内唯一的 GPUI 0.3.0 私有适配层、API 封口守卫、确定性测试环境、Box/布局/排版/文本输入/焦点键盘指针/状态层/动效/抬升/浮层/滚动虚拟化/图像与受限 SVG/图标/语义树与 UIA 桥、元素树与 `ViewHost`、`ViewSession`、release 性能入口。 |
| [`gelv/components/`](gelv/components/) | `gelv-components` | 26 个内核组件与字段框架，只依赖 `gelv_ui` 的公开 API 与 token 值类型；`ScrollArea`、`SplitPane` 与 `VirtualList` 由 `gelv_ui` 提供并在本 crate 根重导出，不是第二套壳。 |
| [`gelv/gallery/`](gelv/gallery/) | `gelv-gallery` | 组件陈列室与验收设施：11 个分节、四主题 × 四缩放矩阵与 Light@100 全分节基线（截图/几何/语义）、键盘与指针脚本、对比度检查；开发入口 `cargo run -p gelv-gallery --`，不接入产品包。 |
| [`gelv/samples/`](gelv/samples/) | `gelv-samples` | 五个薄集成样例（`mail`、`workspace`、`form`、`confirm`、`editor`），只组合 `gelv_components` 与 `gelv_ui` 的公开 API，用来验证原语组合与 API 形状；不含存储、网络或真实协议。 |
| [`gelv-devtools/p99/`](gelv-devtools/p99/) | `p99` | 开发工具的基础包，目前只有最小可执行入口；Inspector 与真实 P50/P80/P99 性能观测等能力在此展开。 |
| [`themes/`](themes/) | — | `base.css`（64 条声明）与 light、dark、light-high、dark-high 四个 profile；受限 CSS 自定义属性方言，由 `gelv-token` 解析、`gelv-theme` 校验。 |
| [`assets/`](assets/) | — | 随仓库分发的 7 族 13 个字体文件及许可证/署名、14 个原创图标 SVG 源与 `registry.json`；字体与图标各有说明（[assets/fonts](assets/fonts/README.md)、[assets/icons](assets/icons/README.md)）。 |
| [`scripts/dev/`](scripts/dev/) | — | 开发治理与检查脚本：构建锁/合并锁、进程治理、日志查询、四项闸门与文档交叉守卫，见 [scripts/dev/README.md](scripts/dev/README.md)；[`scripts/uia/`](scripts/uia/) 是 Windows UIA 读回冒烟脚本。 |
| [`docs/`](docs/) | — | 文档索引与全部文档：设计文档、教程、过程记录、路线图与待办，入口见 [docs/README.md](docs/README.md)。 |
| [`experiments/`](experiments/) | — | M3 底座选型与 emoji 字体探测的原型与证据，不保留为产品代码。 |

各 crate 与资产目录的进一步说明在各自的 README：[gelv-theme](gelv/theme/README.md)、[gelv-ui](gelv/ui/README.md)、[gelv-components](gelv/components/README.md)、[gelv-gallery](gelv/gallery/README.md)、[gelv-samples](gelv/samples/README.md)、[assets/fonts](assets/fonts/README.md)、[assets/icons](assets/icons/README.md)；token 核与主题的机制规格在设计文档 [tokens.md](docs/design/liyunian-gelv/tokens.md) 与 [theme-metrics.md](docs/design/liyunian-gelv/theme-metrics.md)。

## 文档

文档按用途分开，入口统一在 [docs/README.md](docs/README.md)。

- **总览**：根 README 与 docs 索引给出项目地图、现状与入口。README 是总览，不是教程，也不是 API 手册；第一次使用格律的人从教程开始。
- **设计文档**：`docs/design/liyunian-gelv/` 是格律系列设计文档（25 份设计文档与入口 README 共 26 份），按总纲（ui-foundation、foundation-scope、component-api）、数据与度量（tokens、theme-metrics）、几何与文本（box-model、layout-responsive、typography、text-input）、视觉（color-surfaces、elevation）、交互（focus-keyboard、accessibility、overlays、scrolling、motion）、组件规格（icon-set、image-assets、field-framework、radio-group、listbox、toast）与组件和工程（component-runtime、kernel-components、engineering-foundation）编排。它们是设计约束的来源：实现证明某条约束不成立时，先改设计文档，再改代码与测试。设计文档以叙事陈述当前设计，变更过程留在过程记录中。
- **教程**：`docs/guides/` 面向使用格律的人，从快速入门与格律 API 导览开始，覆盖进阶用法、参数、样例阅读、参考与排障；教程从 [教程索引](docs/guides/README.md) 开始。README 只链接教程，不复述其中的步骤。
- **过程记录**：`docs/notes/` 按日期保存选型、设计决定、调查、变更与验收记录，说明事情如何发生、当时有哪些取舍与证据；索引在 [过程记录索引](docs/notes/README.md)。
- **路线图与待办**：`docs/roadmap.md` 说明开发顺序、每个里程碑的完成标准与推进方式；`docs/todo.md` 列出眼前要做的事。开发顺序和当前动作以这两份为准。

| 入口 | 内容 |
| --- | --- |
| [文档索引](docs/README.md) | 全部文档的起点 |
| [格律设计文档](docs/design/liyunian-gelv/README.md) | 设计约束与各子系统规格 |
| [教程索引](docs/guides/README.md) | 面向使用者的教程 |
| [过程记录索引](docs/notes/README.md) | 按日期归档的决策、调查与验收记录 |
| [开发路线图](docs/roadmap.md) | 开发顺序、完成标准与推进方式 |
| [当前待办](docs/todo.md) | 眼前要做的事 |

## 开发与验证

仓库是标准 Cargo workspace，工具链由 [rust-toolchain.toml](rust-toolchain.toml) 固定为 Rust 1.101.0（edition 2024，含 clippy、rustfmt、rust-analyzer、llvm-tools 与 rust-src），依赖策略在 [deny.toml](deny.toml)。在仓库根目录，标准 Cargo 命令即完整的检查方式：

```text
cargo check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo fmt --all -- --check
cargo deny check
```

多个工作树并行开发时，重负载命令通常经 `scripts/dev/gelv-cargo.ps1 <cargo 参数>` 或 `scripts/dev/gelv-dev.ps1 -Run "<命令>"` 运行：包装器在标准 Cargo 命令之外提供构建锁（`.git/gelv-build.lock`）串行化、进程归属识别与清理、输出捕获与日志查询；合并锁（`.git/integrate.lock`）保护对集成分支的短合并临界区；日志根默认在仓库外的 `D:/Project/Liyunian-logs`，可用 `GELV_LOG_DIR` 覆盖。`scripts/dev/gelv-gate.ps1` 在指定快照上按顺序执行 fmt、clippy、test 与 deny 四项并生成摘要；`scripts/dev/check-docs.ps1` 是只读的文档交叉守卫，核对设计文档中的 106 个 token key（按完整 key 边界匹配）、`gelv_ui` 与 `gelv_components` 的根导出名与公开模块名、26 个内核组件名，以及全仓有效 Markdown 文档的本地链接（含引用式链接定义与引用）和设计/教程/过程记录三个索引、根 README 与文档总索引的入口链接。用法和退出码见 [scripts/dev/README.md](scripts/dev/README.md)。

真实窗口测试在 `gelv/ui` 的 `test-support` 特性下构建，会启动真实的 GPUI 窗口。默认窗口被摆到屏幕外、不抢焦点、不出现在任务栏与 Alt+Tab 中；`GELV_VISIBLE_WINDOWS=1` 让测试窗口可见。`gelv/ui` 的 `unsafe_code` 为 `deny`，仅测试窗口离屏摆放与测试会话释放鼠标捕获两处局部允许 Win32 调用。真实窗口测试每个二进制会启动一次 GPUI 应用，耗时从数秒到数十秒，通常按目标单独运行；测试脚本与排障说明见 [教程索引](docs/guides/README.md)，脚本参数与退出码见 [scripts/dev/README.md](scripts/dev/README.md)。

截图、几何、语义与性能基线各自的位置固定：[gelv/ui/tests/baselines/](gelv/ui/tests/baselines/README.md) 保存 Box 在四 profile × 四 UiScale 下的 16 组截图与几何基线，以及抬升与公开 `Text` 的文本基线；[gelv/gallery/tests/baselines/](gelv/gallery/tests/baselines/manifest.json) 保存 16 个主题×缩放矩阵用例与 11 个分节用例的截图、几何、语义快照和清单；[gelv/ui/perf/baseline.json](gelv/ui/perf/baseline.json) 保存 release 性能基线与冻结预算，由 [gelv/ui/scripts/perf-baseline.ps1](gelv/ui/scripts/perf-baseline.ps1) 重测并按预算比较。基线以同机同配置为准（截图逐字节、几何与语义逐文本）；换机器、GPU/驱动或显示缩放时，在固定 Windows runner 上重建并逐项核对。测试层次、API 守卫、性能预算与组件完成定义见 [工程基座设计文档](docs/design/liyunian-gelv/engineering-foundation.md)。

## 项目性质

理与念是个人开源项目，没有公司、预算、工期、审批链或汇报线，也没有保持私有的打算；项目出于个人兴趣开发，目标是自己用着顺手、代码将来还能改。开源协议与版权声明尚未选定，待项目作者决定后补上。路线图里的里程碑只说明做什么、按什么顺序做、什么时候算完成；后续方向与当前事项见 [开发路线图](docs/roadmap.md) 与 [当前待办](docs/todo.md)。
