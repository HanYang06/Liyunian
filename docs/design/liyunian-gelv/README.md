# 理与念 · 格律系列文档

格律（拉丁文 Gelü；代码与目录名 gelv / Liyunian-Gelv）是理与念的 UI 系统。这个目录是格律系列设计文档的入口。

## 文档约定

- 总纲与范围文档是上位约束，子系统文档细化其机制；出现冲突先改上位文档，再改实现。
- 阅读顺序建议：总纲 → Token 与度量 → 几何与文本 → 视觉 → 交互 → 组件规格 → 组件与工程（组件 API、组件运行时、组件、工程）。

## 总纲

- [ui-foundation.md](ui-foundation.md) — 分层、Token 对象模型、调用红线、底座选型与实现顺序
- [foundation-scope.md](foundation-scope.md) — 基座边界与优先级，什么必须进基座
- [component-api.md](component-api.md) — 组件调用语法、状态与事件、UI 结构表达、开放与封口

## 数据与度量

- [tokens.md](tokens.md) — Token 运行时。Token<T> 句柄、原 token、KV adapter、CSS 规范主题写法、复合值、合并覆盖、引用、预热与 ThemeSnapshot。
- [theme-metrics.md](theme-metrics.md) — 主题 profile、度量 token 族、逻辑单位、缩放、取整与初版刻度。

## 几何与文本

- [box-model.md](box-model.md) — 唯一盒模型、尺寸规则、margin 规则、测量/排布协议、裁剪与基线。
- [layout-responsive.md](layout-responsive.md) — HStack/VStack、Grid、Spacer、SplitPane、Adaptive 与断点。
- [typography.md](typography.md) — 字体角色与回退、排版角色、测量、断行、截断与绘制。
- [text-input.md](text-input.md) — 编辑会话、grapheme 边界、选区、IME 组字、撤销重做与剪贴板。

## 视觉

- [color-surfaces.md](color-surfaces.md) — sRGB 值模型、语义颜色角色、表面层级、状态层与对比度。
- [elevation.md](elevation.md) — flat/raised/overlay/modal 四级抬升、多层阴影配方、主题与渲染契约。

## 交互

- [focus-keyboard.md](focus-keyboard.md) — 焦点模型、焦点可见性、键盘激活、快捷键分发、指针捕获。
- [accessibility.md](accessibility.md) — GELV-A11Y：语义树、名称/值/状态/动作、播报、对比度与缩放验收。
- [overlays.md](overlays.md) — 浮层宿主、锚定避让、层级、模态、关闭原因与焦点生命周期。
- [scrolling.md](scrolling.md) — ScrollArea、滚动链、滚动条、滚动锚定、VirtualList 与焦点保持。
- [motion.md](motion.md) — 时长与曲线 token、标准过渡、中断重定向、减少动态效果。

## 组件规格

- [icon-set.md](icon-set.md) — 图标集的网格、描边、光学对齐、命名与许可，Icon 与 IconButton 的消费规则
- [image-assets.md](image-assets.md) — Image 的异步解码、取消与卸载、缓存、占位、格式与来源边界
- [field-framework.md](field-framework.md) — 输入字段的标签、说明、错误布局与校验态约定
- [radio-group.md](radio-group.md) — 单选组的组语义、受控值、roving focus 与键盘
- [listbox.md](listbox.md) — 单选列表契约的选项语义、活动项与选中项、typeahead，及与 Select、Menu、VirtualList 的边界
- [toast.md](toast.md) — Toast 宿主、队列与堆叠、时长与暂停、live region 与模态规则

## 组件与工程

- [kernel-components.md](kernel-components.md) — 26 个内核组件的共同契约与逐项规格。
- [engineering-foundation.md](engineering-foundation.md) — 陈列室、确定性测试、截图/几何回归、无障碍测试、性能预算、API 守卫与组件完成定义。
- [component-runtime.md](component-runtime.md) — 页面元素树 Element<M>、交互原语、事件→消息→更新→重建、视图宿主与帧调度、渲染与子系统接线。
