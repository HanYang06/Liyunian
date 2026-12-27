# 理与念 · 格律系列文档

格律（拉丁文 Gelü；代码与目录名 gelv / Liyunian-Gelv）是理与念的 UI 系统。这个目录是格律系列设计文档的入口。

## 设计文档的位置

设计文档陈述格律当前的设计真相，是设计约束的来源：系统现在是什么、由哪些机制和约束构成、约束为什么成立。实现如果证明某条约束不成立，先改设计文档，再改代码与测试。

设计文档不是教程。要动手使用格律，从[格律教程](../../guides/README.md)开始；项目总览与仓库地图在[仓库 README](../../README.md)。决策经过、实验数据、验收与交接属于过程，按日期保存在[过程记录](../../notes/README.md)中，设计文档只保留结论与约束。开发顺序和眼前动作分别以[开发路线图](../../roadmap.md)和[待办](../../todo.md)为准。

## 文档约定与阅读顺序

- 总纲与范围文档是上位约束，子系统文档细化其机制；出现冲突先改上位文档，再改实现。
- 建议顺序：总纲（ui-foundation、foundation-scope、component-api）→ 数据与度量（tokens、theme-metrics）→ 几何与文本（box-model、layout-responsive、typography、text-input）→ 视觉（color-surfaces、elevation）→ 交互（focus-keyboard、accessibility、overlays、scrolling、motion）→ 组件规格（icon-set、image-assets、field-framework、radio-group、listbox、toast）→ 组件运行时与内核组件（component-runtime、kernel-components）→ 工程基座（engineering-foundation）。
- 只关心某个子系统时直接读对应分组；总纲给出各子系统共同遵守的分层、Token 对象模型与调用边界。

## 总纲

- [ui-foundation.md](ui-foundation.md) — 格律 UI 基座规格：分层与边界、Token 对象模型、调用侧的边界、原语与公开模块、GPUI 0.3.0 底座与应对、工程结构、邮件正文范围
- [foundation-scope.md](foundation-scope.md) — 基座边界与优先级：判定一个能力是否属于基座的准则、基座包含与不包含的部分、边界带来的设计后果，以及按依赖深度排序的优先级
- [component-api.md](component-api.md) — 组件调用形式：三段式调用语法、状态/事件/反馈与执行、UI 结构表达、类型共享、作者错误与诊断、封口守卫与边界、公开面准入与命名，附五段典型调用样例

## 数据与度量

- [tokens.md](tokens.md) — Token 运行时：`Token<T>` 句柄、SourceToken、KV adapter（受限 CSS 自定义属性方言及 JSON/TOML 兼容源）、TokenStore/ThemeSnapshot/DemandSet、key 与合并覆盖、复合值、引用解析、预热与作用域、错误模型和测试守卫
- [theme-metrics.md](theme-metrics.md) — 主题与度量：profile、度量 token 族、逻辑单位与缩放、度量刻度、语义命名约定、主题的准备与校验、与布局/阴影/排版的关系、落盘形态及测试守卫

## 几何与文本

- [box-model.md](box-model.md) — Box 模型：盒子的构成、测量与排布协议、基线与对齐、裁剪/圆角与绘制范围、出流子项，以及与其他子系统的关系、不变量和公开面守卫
- [layout-responsive.md](layout-responsive.md) — 布局与响应式：HStack/VStack、Grid、Spacer、Adaptive 与断点、SplitPane、AccessibleName，以及共同约束、尺寸类、边界和公开面守卫
- [typography.md](typography.md) — 排版：字体模型、七个排版角色与 tone、文字布局模型、Text 原语、塑形/测量/绘制和不变量
- [text-input.md](text-input.md) — 文本输入与编辑：编辑模型与命令/事务、输入法/键盘/指针/剪贴板、TextInputState 与 TextInput 原语、TextField 与 TextArea、视觉与无障碍、与排版层的关系及真实窗口接线边界

## 视觉

- [color-surfaces.md](color-surfaces.md) — 颜色、表面与状态层：sRGB 值与 source-over 合成、语义颜色角色、表面层级、交互状态层、对比度与可读性、主题映射、实现形态与检验面
- [elevation.md](elevation.md) — 阴影与抬升：flat/raised/overlay/modal 四个语义等级、多层阴影配方、亮度与主题、绘制契约、与交互层级和动效的关系

## 交互

- [focus-keyboard.md](focus-keyboard.md) — 焦点、键盘与交互：焦点模型与焦点可见性、键盘激活与导航、快捷键分发、指针与指针捕获、状态变化与焦点保持
- [accessibility.md](accessibility.md) — 无障碍契约：语义树模型、名称/描述与值、状态与动作、播报与实时变化、视觉与缩放、键盘焦点与阅读顺序、实现机制、不变量与人工检查边界
- [overlays.md](overlays.md) — 浮层、锚定与层级：术语与层级、锚定与定位、模态与非模态、打开与关闭、各浮层类型的焦点与键盘约定、视口/滚动/裁剪、无障碍与公开原语 API
- [scrolling.md](scrolling.md) — 滚动与虚拟化：ScrollArea、输入与滚动链、滚动条、滚动锚定、虚拟化、性能与数量边界、无障碍以及测试与守卫
- [motion.md](motion.md) — 动效：时长与曲线 token、标准过渡目录、运行机制、中断与重定向、减少动态效果，以及和主题、抬升、浮层的关系

## 组件规格

- [icon-set.md](icon-set.md) — 图标集：网格/描边/光学对齐、尺寸档与布局、名称与图标词表、来源许可与生成、Icon 与 IconButton 的消费规则、无障碍与守卫核对
- [image-assets.md](image-assets.md) — 图像与资源策略：来源与归属、尺寸与布局预留、状态与呈现、异步解码/取消/卸载、缓存、格式与解码约束、alt 与边界、守卫核对
- [field-framework.md](field-framework.md) — 字段框架：结构与布局、消息区与布局稳定、属性/状态与校验、控件外框与颜色、TextField/TextArea/RadioGroup/Select 的共同约定、无障碍关联与播报
- [radio-group.md](radio-group.md) — 单选组：公开形状与数据语义、解剖与布局、键盘与焦点、指针操作、状态与外观、无障碍与播报、边界与不变量
- [listbox.md](listbox.md) — 列表选择：选项解剖、选中项与活动项、键盘与焦点、typeahead、指针与滚动、状态与外观、无障碍，以及与 Select、Menu、VirtualList、ListRow、RadioGroup 的边界和 Select 内的 Listbox 组成
- [toast.md](toast.md) — Toast 宿主与队列：宿主/位置与层级、内容与公开类型、队列/堆叠与模态规则、时长/暂停与关闭、可交互与键盘规则、无障碍与播报、边界与不变量

## 组件与工程

- [component-runtime.md](component-runtime.md) — 组件运行时与页面元素树：`Element<M>` 的公开形状与私有节点、Pressable/FocusScope/TextInput 原语与组件展开、事件到消息到更新再到重建、ViewHost 与帧调度、测试环境扩展、渲染与各子系统接线（含语义树与 UIA）
- [kernel-components.md](kernel-components.md) — 内核组件：26 个组件的共同契约（形态与入口、尺寸/布局与字段框架、状态/事件/激活、语义与无障碍、诊断）与逐项规格，另有共同不变量与守卫验证面
- [engineering-foundation.md](engineering-foundation.md) — 工程基座：组件陈列室、确定性测试环境与测试层次、性能测量与预算、API 封口与样式守卫、文档交叉守卫、组件完成定义、闸门四项检查与开发基础设施
