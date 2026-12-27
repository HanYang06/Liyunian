# 待办

相关：[开发路线图](roadmap.md) · [格律设计文档](design/liyunian-gelv/README.md)

> 只列眼前要做的事，做完一项勾一项。为什么是这个顺序、做到什么程度算完、任务怎么分工，见路线图。

## 已经做完

- [x] 固定工具链（Rust 1.101.0，clippy / rustfmt / rust-analyzer / llvm-tools / rust-src）、workspace lints、`deny.toml`
- [x] 根 workspace：`Cargo.toml` 是 `Liyunian` 入口包与 workspace 根，成员 `gelv/*`；`.gitignore` 忽略任意层级 `target/`
- [x] `gelv/token/` Token 核的标量部分：key 语法、`RawValue`/`KvBatch`/诊断、JSON 与 TOML adapter、`SourceToken`、`Token<T>`、引用解析、`TokenStore`、`ThemeSnapshot`、`DemandSet`、错误模型
- [x] 七种标量转换器：Color、Length、Number、Duration、Easing、FontWeight、FontFamily
- [x] 测试：验收、类型、属性（固定种子）、compile-fail、诊断 insta 快照；公开 API 文档零警告
- [x] 标准 Cargo 检查在根目录全部通过；README 指向文档索引与路线图
- [x] 主题规范格式取受限的 CSS 自定义属性方言；JSON 与 TOML 只留兼容测试与内嵌源用法
- [x] 目标平台先按 Windows 做
- [x] M1.5 复合值契约、实现与独立验收（M1.5 验收测试 37 条、5 个缺口修复复验、标准检查全绿；tokens.md §9 第 8 条 rust-analyzer 人工核对另列杂项）
- [x] M2 主题数据、工具与独立验收（真实主题无夹具四 profile prepare、106 角色、对比度/语义/导出全过；M2 独立验收测试 19 条）

## 第一波开工前

- [x] 把工作树里已有的改动（AGENTS.md、README、roadmap、todo、Cargo 配置与根包入口）核对后提交，作为并行开发的干净起点
- [x] 按路线图“怎么推进”为每个任务写明独占的写作用域与验收命令

## 第一波（可并行）

### M1.5 契约（先定，定完下面的实现才开工）

- [x] 定 CSS 规范写法：`--token-name` 与 key 的映射、`var()` 引用、`:root` 规则、注释；禁止选择器、级联、继承、`calc()` 与 `var()` 回退
- [x] 定复合 token 的写法：CSS 的带类型值形式，JSON/TOML 的带 `$type` 等价映射；普通嵌套对象仍展平成点分 key
- [x] 统一命名：`type.bodystrong`、`elevation.overlay`、`color.text.onaccent`、`color.focus.ringoffset` 等全小写 key，同步 typography.md、kernel-components.md、color-surfaces.md
- [x] 定解析上下文接口 `ParseContext` 与 `TokenValue::from_raw`；`Map`/`List` 里的 `$ref` 按顶层规则追链、查环、查类型，错误带字段路径
- [x] 定有符号长度 `SignedLength` 类型，供阴影偏移、`spread`、字距使用；普通 `Length` 仍拒绝负值
- [x] 定 ShadowLayer、Elevation、TextStyle 与 FontStack 类型（字段按 elevation.md §3、typography.md §3），以及 elevation 的 surface/border 配对
- [x] 把以上写进 tokens.md，并同步 ui-foundation.md 里内置适配器与验收的表述：CSS 规范写法、复合值写法、嵌套引用、错误规则

### M1.5 实现（契约后开工）

- [x] 实现 CSS 适配器（受限方言），接入 `SourceToken` 与 `TokenStore`
- [x] JSON/TOML adapter 支持复合值的等价写法；三种 adapter 不再展平复合值，对同内容保持一致结果
- [x] 引用解析支持复合值内部的 `$ref`，前向/后向都能解析，嵌套环被拒绝
- [x] 复合值错误能指出 key 与出错字段路径，保留原始值摘要
- [x] 实现 ShadowLayer、Elevation、TextStyle 等复合类型与转换器、FontStack 与 SignedLength，以及 elevation 的 surface/border 配对
- [x] 补单元/属性测试（嵌套环、字段类型不符、缺字段）、三适配器同内容测试与 insta 快照
- [x] 独立验收与修复闭环（var() 注释、读取错误 key、完整环链、TOML 非有限、UTF-8 BOM、§3.5 漏 $type 文档修正）

### M2 主题（标量部分不等 M1.5）

- [x] 选色板，填齐四个 profile 的全部 `color.*` 语义角色（42 个/配置，四 profile 一一对应）；补登 `color.shadow.*`、`color.state.*`、`color.selection.*` 等被引用角色
- [x] 选字体族、有序回退链与许可证（Inter + Noto Sans SC / JetBrains Mono / Noto 符号 emoji，全部 OFL 1.1，13 个 TTF 与许可证入 `assets/fonts/`）；`font.*` 字体角色
- [x] space / size / radius / border（不含 hairline）/ opacity 落盘；motion 曲线、`layer.*`、`layout.*` 断点按文档初值转录
- [x] `themes/` 下 base（64 条声明）与 light / dark / light-high / dark-high（CSS）
- [x] `gelv/theme/`：106 个必需语义角色清单与引用/语义检查，四个 profile 角色一一对应，角色改名后能发现残留引用
- [x] 对比度自动检查：按 color-surfaces §6 的矩阵覆盖文本、边框、焦点环、各表面与状态层合成，高对比主题用更高门槛（每 profile 265 项，0 失败）
- [x] `type.*` 七个排版角色与 `elevation.*` 四级配方（复合值）落盘
- [x] 四个 profile 无夹具真实 CSS prepare 通过；导出 token 值清单（106 角色、complete=true），供陈列室与擂台使用
- [x] M2 独立验收通过（真实主题/对比度/语义/导出/失败路径 7 项全部核对，0 缺陷）

theme-metrics §7.5 的截图验收与 §9 中依赖渲染的缩放、组件条款不在 M2，随 M4 验收。

### 底座预检（M3 前置）

- [x] GPUI 0.3.0：中文排版、IME、AccessKit / UI Automation、DPI、截图确定性、圆角裁剪阴影、浮层、滚动虚拟化（报告与实验证据在 docs/notes/2026-12-26-gpui-precheck.md 与 experiments/gpui/）
- [x] iced 0.14：同一张清单（报告与实验证据在 docs/notes/2026-12-26-iced-precheck.md 与 experiments/iced/）
- [x] 汇成一份带证据的预检结论；只记结论，不写生产代码

### 杂项（不挡主线）

- [ ] 定开源协议并补版权：加 `LICENSE` 与版权声明，把 `license` 字段写进 `Cargo.toml` 和 README（需要项目作者拍板）
- [ ] 可选：一个最小 CLI/示例，加载主题并打印取值，方便人工检查
- [ ] 补一个真实使用公开常量句柄的样例，人工核对 rust-analyzer 的补全、跳转与重命名（tokens.md §9 第 8 条）；当前只有 compile-fail 覆盖类型检查

## 接着（第一波之后）

- [x] M3：用 M1.5 的 Token 核与能跑的主题开擂台，产出带截图、数字和结论的选型报告并选定底座（两侧擂台、选型报告、设计同步与独立验收通过；GPUI 0.3.0 已选定）；原型放 `experiments/`，不保留为产品代码

## M4 · 基座原语（恢复中）

> 2026-12-27 恢复后按结果导向并行推进（见 `docs/notes/2026-12-27-integration-workflow.md`）：lead 管控集成分支 `integrate`，lane 自行开分支/自行合并回 `integrate`（合并锁），lead 闸门统一跑完整标准检查后再并入 `main`。当前 `integrate` 已含：M4 全部运行时接线（交互/滚动/浮层 B+内容/图像叶/文本输入/语义树 UIA/图标绘制/文本折行一致性/ViewGeometry/浮层内容语义）与 M5 全部组件（批 1/2/3a/3b/4/4b、Image、IconGlyph、ListRow/Tabs/VirtualList/Select）。在途队列：性能预算冻结（theme-color）、陈列室 gelv/gallery（theme-tools）、紧急 dev-infra（runtime-core：静默窗口/构建锁/日志聚合）、M6 样例 gelv/samples（form/editor/...）、滚动收尾、浮层内容收尾、真实 UIA/Narrator 门禁、M5 完成定义验收、M4 fixtures 收口。历史恢复记录见 `docs/notes/2026-12-27-pause-checkpoint.md`。

- [x] 适配层边界、API 封口与确定性测试环境：`gelv/ui` 私有 GPUI 适配层、导出检查/禁止裸样式 compile-fail、固定字体/UiScale 的截图与几何基线、统一输入脚本、可控时钟、第一个 Box 绘制原语基线（已合入 main；16 张截图/几何基线与 4×4 缩放、API 守卫与 trybuild、动态字体注册、Box 首段）
- [x] 用 GPUI 实际底座冻结组件 API 精确签名与五段调用样例（`docs/notes/2026-12-26-component-api-contract.md` + component-api/kernel-components/overlays 同步；编译验证在 M5 组件壳后执行）
- [x] 组件运行时契约：`component-runtime.md`（设计文档第 26 份）与 `docs/notes/2026-12-27-element-runtime-contract.md`（Element<M>、交互原语、ViewHost/MessageSender、消息与重建保持、帧调度、测试扩展、实现拆分与 lead 裁定落定）
- [x] 元素树 `m4-element`：`Element<M>` 不透明元素、私有 `ElementNode` 节点协议、`From<Box>`/`From<Text>`、前序 `validate`/`diagnostic`、`UiError::new` 公开、api_surface 豁免本地 Element 与 trybuild（合入 f1e0757；lead 独立检查全绿）
- [x] 布局原语 `m4-layout`：HStack/VStack/Grid/Spacer/Adaptive/SplitPane 精确契约、Box 协议算法（Fill 权重/min-max/基线/溢出）、Adaptive 只测选中方案、SplitPane SplitState/SplitGeometry/anchor/纯交互、lower_element + TextMeasure 工厂、AccessibleName、守卫（合入 75f5fe2）
- [x] 交互原语 `m4-interaction`：Pressable/FocusScope/InteractionState 公开快照、on_press/on_press_with 单槽、Role→FocusRole/激活键一致、语义状态/动作、SemanticId 与任意 Element 语义附着（合入 40b80c6）
- [x] 视图宿主最小闭环 `m4-host-runtime`：ViewHost/MessageSender、消息邮箱/FIFO 批/256 上限/同帧一次布局绘制、Clock/ReducedMotion、真实窗口 Box/Text 根与键盘指针归一化（合入 399502a）
- [x] 运行时布局接入：布局原语/Text 叶（RecordedShaper+TextMeasure）/Adaptive 选中方案/SplitPane 布局接入 ViewHost（合入 163cfa2）
- [x] 测试扩展 `m4-testing-extension`：ViewSession（独立 UI 线程、Send 限制）/ViewGeometry/ViewCapture/失败产物/InputStep 扩展（合入 c7f2c23）
- [x] 语义树运行时构建与 UIA 桥 `m4-uia`：semantics_runtime（NodeId 作用域前缀/关系诊断/焦点模态 inert/动作派发/Snapshot）与 adapter/a11y AccessKit 映射（合入 00e7ed4；真实 UIA/Narrator 人工门禁未做）
- [x] 组件运行时实现：interaction 闭环（3757d1c）、滚动接线（719604d）、浮层 B（3e05f08）+ 浮层内容/Toast/嵌套（ebf5493）、图像运行时（9bd3b9c）+ 图像叶/ImageView（5228a26）、文本输入接线（094b67f）+ 收尾（112e80f）、ViewGeometry 扩展（68a5594）、语义树运行时（efb73bb）、图标运行时绘制与语义（755c17b）、图像组件/错误占位（85c332a）、Select 触发者修复（8f691f4）、文本折行一致（0f5ced9）、浮层语义映射（c09a114）；M4 最终验收待收口
- [x] 排版集成：`TextWrap` 命名（旧名 compile-fail）、`impl Into<String>`、`Text` 无 decorative、GPUI `TextShaper`、`Text`→`Node::Text` 逐簇绘制、`TextMeasure`（RecordedShaper + LeafMeasure）、公开 `Text` 驱动的 5 张真实基线（合入 c1fba28；lead 独立检查全绿并审阅基线；Box 叶内容绘制等遗留见 README §10）
- [ ] 建立 release 性能基线测量与预算配置：首轮 release 基线已落盘（`gelv/ui/perf/baseline.json`，budget pending）；theme-color 正在 m4-perf-budget 复测运行时场景并冻结预算（task-71）
- [x] 度量与颜色：sRGB/source-over/语义解析/WCAG 辅助、取整/hairline/圆角/UiScale::recompute、36 个真实窗口混合像素探针、16 基线零变化
- [x] Box 核心：测量/排布协议、Hug/Fill/Fixed、min/max、margin、clip 与命中、基线、出流、LeafMeasure（10 集成 + 16 单元测试，基线不变）
- [x] 动效运行时：TransitionRuntime/TransitionTokens、缓动求值、中断重定向、减少动态效果、15 项标准过渡目录（14 集成 + 12 单元测试）
- [x] 文本输入内核：`TextInputModel` + `TextInputState`/`TextInput<M>`（49918b7）+ 适配层辅助/CPU 胶水（6a2dabf）+ 叠加绘制 helper（0ae42d2）+ ViewRoot 绘制/IME/运行时挂载（094b67f）+ 语义/SetValue/TextField/TextArea 行为/TextAreaHeight/焦点滚入（112e80f）；微软拼音人工门禁与 AutoGrow 内部滚动待补
- [x] 排版核心：`typography.rs` 字体目录/覆盖、emoji 呈现路由、UAX14/Anywhere/NoWrap 断行、省略/对齐/基线、`Text` 构建器（含 `TextWrap`/`impl Into<String>`/`TextMeasure`）
- [x] 适配层文本切片：`adapter/text.rs` 显式 run 塑形/测量/绘制、`Node::Text`、emoji 固定 400、打包字体主字体（已由排版集成替换为公开 Text 绘制通道）
- [x] 无障碍语义模型：`semantics.rs` 稳定 NodeId、28 角色/状态/动作/动作分发、模态/inert/焦点、确定性 JSON 快照与虚拟列表语义（24 项测试）+ 语义树运行时构建与 AccessKit/UIA 桥（00e7ed4）+ 运行时语义树/读回/动作派发（efb73bb）+ 浮层内容语义映射（c09a114）；真实 UIA/Narrator 人工门禁在 runtime-uia 队列（task-84）
- [x] 抬升与阴影：`elevation.rs` 解析/配对、`Box::elevation`、GPUI 多层外阴影、16 张抬升基线（合入 main e0a7803；lead 独立检查全绿）
- [x] 交互状态层：`state.rs` 状态机/`paint_state`/`StateLayer` 与 40 项单测（合入 289746b）；运行时 interaction 挂载接入消费（3757d1c）
- [x] 图像资源核心：`image.rs` `ImageSource`、内容识别 PNG/JPEG/WebP/GIF 首帧解码、每窗口工作池/请求合并/取消、LRU 缓存与失败记录、`ImageDecodeGate`、`fit_image` 与几何（合入 2f9a4a6；lead 独立检查全绿）
- [x] 焦点/键盘/指针纯模型：`focus.rs` FocusModel/KeyDispatcher/PointerModel 与状态语义接点（合入 d4dcfc2；lead 独立检查全绿；GPUI 事件接线归运行时）
- [x] 滚动与虚拟化纯模型：`scroll.rs` ScrollState 共享句柄、轴/锁定/链、键盘单容器、焦点滚入、滚动条几何/输入/淡出、VirtualListState 锚定/贴底/按 key 定位与待修正/语义集合、10k/100k 压力（合入 e16f4c6）
- [x] 受限静态 SVG 子集：`svg.rs` 白名单（15 元素/44 属性）fail-closed 校验、拒绝脚本/事件/动画/外链/foreignObject/滤镜/文字等、resvg 0.49 按密度栅格化、ImageFormat::Svg 集成（合入 59cf4ef）
- [x] 滚动原语 `m4-scroll-primitive`（1a17dd6）+ 滚动接线 A/B（719604d）+ VirtualList 组件壳/惰性运行时（dcd9911）；滚动收尾（通用焦点滚入/出窗捕获/滚动语义/高对比缩放）列 token-core 队列 task-77
- [x] 浮层模型（7b21a0d）+ 接线 A（d7bbc25）+ B（3e05f08）+ 内容子树/Toast/嵌套（ebf5493）+ 浮层语义映射（c09a114）；内容内 TextInput/Image/Icon 等收尾列 iced-scout task-73
- [x] 图像节点/绘制（4bb6343）+ 运行时（9bd3b9c）+ 图像布局叶与公开 ImageView（5228a26）+ M5 Image 组件与错误占位（85c332a）
- [x] 图标管线（14 向量源/几何表/闭集）+ IconGlyph 运行时绘制与信息性语义（755c17b）
- [x] M4 fixtures：公开 API 薄样例 + 真实窗口冒烟（26b722d、68a5594）；收口更新列 theme-base 队列 task-80
- [x] ViewGeometry 扩展（68a5594）；文本测量/绘制折行一致性（0f5ced9）
- [ ] 待做：release 性能预算冻结（task-71）、紧急 dev-infra（task-76：静默窗口/构建锁/日志聚合）、真实 UIA/Narrator 门禁（task-84）、M5 完成定义验收（task-82）、M4 最终验收与 `integrate`→`main` 统一验证与 push。

## M5 · 内核组件与陈列室

- [x] 批 1 展示与操作：Text/Icon/Surface/Divider/Badge/Button/IconButton/ControlSize（dc98ba9）+ IconGlyph 运行时绘制与语义（755c17b）+ M5 Image 组件（85c332a）
- [x] 批 2 输入：字段框架、TextField/TextArea/Checkbox/Switch/RadioGroup（5264392）+ 文本输入真实行为/TextAreaHeight/语义（112e80f）+ RadioGroup 组级语义修复（bd0c89d）
- [x] 批 3 组织与集合：ListRow/Tabs/TabItem（ef01e7f）、VirtualList 组件壳+运行时惰性实现（dcd9911）、ScrollArea/SplitPane 重导出
- [x] 批 4 浮层与反馈：Tooltip/Popover/Menu/Dialog/Toast+ToastHost/Spinner/Progress（bd0c89d）
- [x] 批 4b Select/SelectOption（Listbox/typeahead/浮层/字段框架，8f691f4）；展开列表真实窗口行为待 overlays-content 复核
- [ ] 陈列室 `m5-gallery`（gelv/gallery：全组件矩阵/四主题四缩放/截图几何基线/语义快照/键盘测试/token 浏览，theme-tools task-70）
- [ ] M5 完成定义验收（task-82）：逐组件对照 engineering-foundation §7 与设计文档核验

## M6 · 集成样例与业务页面

- [x] 样例 crate 骨架 `gelv/samples`（gelv-samples；`src/samples/mod.rs`）
- [ ] 五个薄样例：mail（邮箱多栏+虚拟列表，task-78）、workspace（工作区三栏，task-81）、form（设置/表单，task-79）、confirm（删除确认模态流，task-83）、editor（大文本中文编辑，task-85）
- [ ] M6 验收与收尾（五样例完成后统一验收、文档/导出同步）

## 协作与基础设施

- [x] 集成分支 `integrate` 与 lane 自行合并（合并锁）规则；任务按整块交付、队列连做（AGENTS.md / roadmap）
- [ ] 紧急 dev-infra（task-76）：无头静默窗口测试、进程并发治理（构建锁/并行度/清理）、输出捕获与日志聚合
## 先不做

- 不写业务页面；不搭陈列室 UI（等 M3 选定底座）；不预研 HTML 邮件正文渲染（放到产品期）；不引入第二套 UI 框架。
## 2026-12-27 收尾结果（已完成）

- [x] 最终统一 gate：快照 `cff2bbf` 上四项全绿（fmt、clippy --workspace、cargo test --workspace：1162 passed / 0 failed / 1 ignored（人工门禁 `uia_gate`）、deny）；trybuild 全过、无抖动；报告 `docs/notes/2026-12-27-final-gate.md`
- [x] gate 通过后：`integrate` 并入 `main`（`b30f0dd`）、annotated tag `gate/m4-m5-m6`、push `origin`；M4/M5/M6 全部交付（26 个组件、陈列室、5 个样例、验收记录、设计文档同步、dev-infra、两个 skill）
- [x] 本轮收尾修复汇总：`c20d56e`（VirtualKernel clippy allow）、`cff2bbf`（gallery 基线 CRLF 归一化）、`a47ffc1`/`493d36c`（KeyUp harness、VirtualList Fill 收敛、Focus Tab 顺序、TextInput name、Role 29 等）

## 下一阶段（2026-12-27 重新分配，尚未开工）

原来的剩余 7 项（人工门禁、VirtualList 10k 性能基线、文档真相同步、API 审计小项、devtools Inspector、延迟热载、业务种子页）已隔离重排；对照表与说明见 `docs/notes/2026-12-27-next-stage-replan.md` 与时间线 `tree-5e1429708fa552de`。

- [ ] 文档治理（要项，先立出来；什么时候做后面再定）：
  - 设计文档 26 份改叙事/陈述体（去祈使规约与过程口吻，按 `liyunian-docs`；吸收原 task-96 的文档回写；`check-docs.ps1` 通过）
  - notes 98 份统一修订勘验整理（事实核对、去重/合并同日碎片、分类索引、失效链接、历史勘误）
  - AGENTS.md 与各级 README 进一步完善（现状、入口、限制、命令同步）
  - API 审计小项清理（原 task-97：Frame 重导出、Tabs 空 key 校验、compile_fail 补 VirtualList 样例等）
- [ ] 开发工具 devtools（性能并入）：
  - Inspector P0（语义树/几何/焦点顺序/命中/token/事件与帧轨迹；dev-only）
  - 真实 P50/P80/P99 与可观测面板设计（吸收原 task-95 的 VirtualList 10k 基线重测写回与 -Check）
- [ ] 热重载（单独成任务，工程量大）：重叠式双进程延迟热载 + gelv-dev watch supervisor + 资源/主题热载（见 `docs/notes/2026-12-27-hot-reload-design.md`）
- [ ] 业务种子页（先于人工勘验）：把 `samples::mail` 升格为真实邮件页
- [ ] 人工勘验（延后）：真实 UIA/Narrator、微软拼音 IME、跨机/跨显示器基线、硬件延迟——不现在验，等业务上线直接拿业务试

