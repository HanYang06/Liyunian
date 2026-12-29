# 待办

相关：[开发路线图](roadmap.md) · [格律设计文档](design/liyunian-gelv/README.md) · [格律教程](guides/README.md)

> 只列眼前要做的事，做完一项勾一项。为什么是这个顺序、做到什么程度算完，见路线图；历史与验收细节在 `docs/notes/`。

## 文档治理（2026-12-28 完成）

- [x] 根 README 从前往后重写为叙事文档并添加静态徽章（Rust 1.101.0、Windows 优先、GPUI 0.3.0、文档入口）。
- [x] 25 份设计文档（另有入口 README）逐项对照实现与落定契约，补全机制与参数，统一改为叙事/陈述体。
- [x] 建立 `docs/guides/` 教程体系：快速入门、格律 API 导览、参数详解、格律参考、读懂样例、进阶用法、排障与常见问题。
- [x] 统一 `docs/README.md`、设计/教程入口 README、过程记录索引与全部入口链接。
- [x] 扩展文档守卫，覆盖设计文档、教程索引、notes 索引与入口链接；更新 `scripts/dev/README.md`。
- [x] 审计各 crate/脚本/资产 README 与过期源码注释，与当前实现对齐。
- [x] 更新 `AGENTS.md`、`docs/roadmap.md` 与本待办到当前真相。

## UI 底座拆分与整理（2026-12-30 完成）

- [x] 把 `gelv/ui/src` 的超大模块（runtime、layout、box_model、overlays、focus、state、scroll、semantics、text_input、typography、motion、image、svg、testing 等）机械拆分为目录模块，单文件 ≤ 1200 行，公开路径与行为不变。
- [x] 拆分 `gelv/ui`、`gelv/components`、`gelv/token` 的 1200 行以上测试/示例文件并迁出内嵌测试模块。
- [x] `api_surface` 守卫适配目录模块树并拆分超大测试文件；新增 `source_layout` 守卫强制 1200 行上限；同步文档链接与过程记录。
- [x] 修复 resvg 0.51 与 `svg.rs` 的编译不兼容。
- [ ] `liyunian-review` 复核：逐项确认死代码候选（公开 API 误报与真实死代码），记录拆分后的 jscpd 重复率并处理剩余高价值重复。

## 接下来（尚未开工）

### 开发工具 devtools（下一步）

- [ ] `gelv-devtools/p99`：Inspector P0（语义树、几何、焦点顺序、命中、token、事件与帧轨迹；dev-only）。
- [ ] 性能观测与真实 P50/P80/P99 面板；真实测量 VirtualList 10k 等场景，写回 `gelv/ui/perf/baseline.json` 并验证 `-Check`。
- [ ] 按“文档治理中确认的实现缺口”逐项认领并收口（见下）。

### 热重载（单独任务，工程量偏大）

- [ ] 重叠式双进程延迟热载 + `gelv-dev watch` supervisor + 资源/主题热载；见 `docs/notes/2026-12-27/2026-12-27-hot-reload-design.md`。

### 业务与人工勘验

- [ ] 业务种子页：把 `samples::mail` 升格为真实邮件页（存储/网络/邮件协议留在产品层）。
- [ ] 人工勘验（延后，等业务上线后直接拿业务试）：真实 UIA/Narrator、微软拼音 IME、跨机/跨显示器基线、硬件延迟；清单见 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md`。

### 杂项

- [ ] 定开源协议并补版权：`LICENSE`、`Cargo.toml` 的 `license` 字段与 README 徽章（需要项目作者拍板）。
- [ ] 补一个真实使用公开常量句柄的样例，人工核对 rust-analyzer 的补全、跳转与重命名。

## 文档治理中确认的实现缺口（待后续任务认领）

以下是从设计文档与实现逐项对照时确认的差异。设计文档保留设计条款或按已落定行为描述，具体修复/裁定由对应子系统后续任务完成；它们不阻塞文档交付。

### 运行时、输入与交互

- [ ] `ViewHost` 的 `ReducedMotion` 默认是 `Full`，设计条款写的“读取系统减少动态效果设置”尚未接入适配层。
- [ ] 跨显示器 DPI 变化后的 `UiScale::recompute` 与整窗重建未接到窗口事件（仅创建时求值）。
- [ ] 文本输入不绘制焦点环（只有光标/选区）；语义模型没有选区字段，UIA TextPattern 选区读回未做。
- [ ] 应用快捷键注册（`ShortcutRegistry`/`KeyDispatcher::register_shortcut`/上下文栈）只在模型层，运行时没有公开注册入口与消费者。
- [ ] `set_window_default`/`clear_focus` 未在运行时使用；Tab 顺序按 Pressable → 文本输入 → 滚动区域 → Toast 分段注册后重排，混合页面中不等于逻辑阅读顺序。
- [ ] 模板/占位符类语义与控件缺口：`Slider` 动作在模型层但运行时命令一律拒绝；`Heading` 的 level 未写；`SplitPane` 分隔条无 `Focus` 动作、焦点语义为空；`ScrollView` 只建模竖直范围；`Separator` 焦点缺口。
- [ ] 单行文本输入没有内部横向滚动，光标滚入只对多行内部滚动成立；外层 `ScrollArea` 拖选不自动滚动；输入叶命中高度可能小于 `size.hit.min`。

### 滚动、虚拟列表与浮层

- [ ] `VirtualListState::scroll_to_key` 在惰性 key 模式下查不到 key（`configure_lazy` 清空 eager keys），页面需用 `scroll_to_index`；惰性模式下顶部插入/删除的锚定不保持。
- [ ] 固定项只自动加入活动项，焦点项/IME 组字项/浮层锚点项需页面显式 `pin_key`；宽度/字体/缩放变化不会自动 `invalidate_measured_heights`。
- [ ] 普通 `ScrollState` 没有通用容器滚动锚定；焦点在非滚动目标时未消费的方向键不会交给祖先滚动链。
- [ ] 浮层中断退场重开时 `begin_enter` 用 `track(0→1)` 重置进度而非从当前视觉 `retarget`；Tooltip 显示走 `OverlayEnter`、隐藏直接移除；锚点只滚出视口时不自动关闭。
- [ ] `Toast` tone 状态图标未绘制；堆叠空间不足时以隐藏而非回等待队列处理；Toast 移除后的焦点归还只走通用回退，不回到进入前焦点；信息型 Toast 表面点击可能穿透。

### 组件与 API

- [ ] `Tabs` 空 key 诊断未实现（`K` 约束不足）；`Frame<M>` 未从 `gelv_components` 根重导出。
- [ ] `compile_fail` 缺少 `VirtualList<K, M>` 构造形状的 pass 样例；`IconButton::tooltip` 仅记录文本、未挂载 Tooltip；`Tooltip` 触发者名称无法静态读取。
- [ ] `Dialog` 的 `dismiss_on_escape`/`dismiss_on_outside_press` 在打开时捕获，打开期间修改不生效；`Toast::validate()` 需页面显式调用；`ToastHostState` 非 `Send`。
- [ ] `RadioGroup` 长标签换行时指示器对齐整行中心；`RadioGroup` hover/pressed/选中无过渡；禁用节点快照仍带 `Select` 动作（派发被拒）；空值校验未实现。
- [ ] `ListRow` 无 `on_press` 时不建 `ListItem` 语义；`Select` 全禁用时语义焦点为空；`Listbox` 活动项按逻辑索引而非稳定值保存；选中底色会被 hover/pressed 覆盖。

### 视觉、媒体与文本

- [ ] 选区文字颜色 `color.selection.text` 已解析但绘制仍使用节点 tone；`Icon` 的 tone 只能取 `TextTone`（info/success/warning 没有对应入口）。
- [ ] 图标生成器只接受 `path`/`circle`（不支持 `rect` 与曲线命令）；打包图像资产清单生成器未实现；图像错误 chrome 只在 `ViewHost` 路径绘制（`UiRoot` 测试脚本无 chrome）。
- [ ] 排版诊断只在布局结果中、不在调试构建打印；跨 grapheme cluster 的 kerning/连字不参与；双向文字跨簇重排未实现或未测试。

### 测试、性能与工程

- [ ] 冻结的 `gelv/ui/perf/baseline.json` 基于 VirtualList 组件壳之前的 harness，当前 `perf_baseline.rs` 已使用 VirtualList，需真实重测写回并让 `-Check` 对齐。
- [ ] 性能诊断只有逐指标表与失败项，没有火焰图/分配剖析/帧日志对比；跨机固定 runner 与容差未建立；真实 OS resize/多显示器 DPI 未测。
- [ ] `runtime_image_frames` 在并发负载下出现真实窗口时序抖动（单测复跑通过）；Box/布局缺少固定种子随机约束性质测试；基线 manifest 未记录 GPU/驱动/ClearType。
- [ ] `LayoutResize` 过渡目录无运行时使用点；`Tooltip` 单条 `with_delay` 未接线；`ReducedMotion` 与系统设置读取缺口同上。
