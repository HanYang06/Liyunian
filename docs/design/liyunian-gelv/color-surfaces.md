# 颜色、表面与状态层

相关文档：[theme-metrics.md](theme-metrics.md) · [elevation.md](elevation.md) · [focus-keyboard.md](focus-keyboard.md) · [accessibility.md](accessibility.md)

## 1. 它是什么

颜色子系统定义格律里颜色值如何表示、语义角色如何组织、表面如何分层、交互状态如何着色。它属于视觉基座：Theme token 负责给值，组件负责选角色，绘制层负责合成。

它不负责：

- 主题轴和度量刻度（[theme-metrics.md](theme-metrics.md)）；
- 阴影与抬升的完整系统（[elevation.md](elevation.md)）；颜色只为其提供颜色 token；
- 焦点环的焦点管理与形状（[focus-keyboard.md](focus-keyboard.md)）。
- 业务图表、头像提取色等数据驱动的色板（以后在组件层实现）。

## 2. 颜色值与合成

- v0 的颜色模型是 **sRGB，带 alpha**；不做广色域、HDR、线性显示或渐变空间变体。
- 颜色值的规范写法是十六进制 #RRGGBB 或 #RRGGBBAA：CSS 主题里直接写该字面量（`--color-bg-canvas: #FFFFFF;`），JSON/TOML 兼容源里写等价字符串（`"#FFFFFF"`）。转换后是带 alpha 的 sRGB 值，分量归一化到 0..1，非法值直接报错，不夹取了事。
- 混合统一按 **sRGB 编码值上的 source-over** 计算：out = src * a + dst * (1 - a)。渲染器必须产生一致的结果；若底层 GPU 默认在线性空间混合，适配器负责转换或提供等效路径，并以跨底座截图验证后才可修改本约定。
- 不靠运行时变亮/变暗/自动反转生成状态色。状态色是显式 token；同一个颜色在不同背景上的可读性需要被明确设计。
- 透明度属于颜色或 opacity token；禁止在组件里随意写 rgba 数字调透明度。

## 3. 语义角色

组件不能直接选调色板原色（如 blue.500），只能选语义角色。调色板可以存在于主题值文件里，但不作为公共 token 句柄暴露给页面。

### 3.1 背景与表面

| 语义角色 | 用途 |
| --- | --- |
| color.bg.canvas | 应用级底布 |
| color.bg.surface | 主要面板、列表等正常内容表面 |
| color.bg.subtle | 次级区块、条纹、内嵌区域 |
| color.bg.raised | 被抬起的静态表面（卡片/浮起面板） |
| color.bg.overlay | 菜单、弹层、下拉列表的表面 |
| color.bg.modal | 模态对话框表面 |
| color.bg.scrim | 模态遮罩层 |

背景角色与 [elevation.md](elevation.md) 的等级一一配对；Surface 组件按等级取配对 token，不单独拼装。

### 3.2 文字、边框、强调与状态

| 角色组 | 内容 |
| --- | --- |
| color.text.* | primary、secondary、muted、disabled、inverse、onaccent；正文按语义选择 |
| color.border.* | subtle、default、strong；分隔线与输入框边界 |
| color.focus.* | ring、ringoffset；焦点环专用，不借用普通边框 |
| color.accent.* | default、hover、pressed、onaccent；主强调色 |
| color.danger.* | default、hover、pressed、on；危险操作/错误 |
| color.warning.*、color.success.*、color.info.* | 各自的语义组；存在且对比度受检 |
| color.selection.* | 文本选区背景与文字颜色 |
| color.state.* | 中性表面的 hover/pressed 覆盖色等可复用状态层 |

v0 的具体颜色角色键如下（`color.bg.*` 另见 §3.1，含 `disabled`）：

- 背景：`color.bg.canvas`、`color.bg.surface`、`color.bg.subtle`、`color.bg.raised`、`color.bg.overlay`、`color.bg.modal`、`color.bg.scrim`、`color.bg.disabled`；
- 文字：`color.text.primary`、`color.text.secondary`、`color.text.muted`、`color.text.disabled`、`color.text.inverse`、`color.text.onaccent`、`color.text.danger`；
- 边框：`color.border.subtle`、`color.border.default`、`color.border.strong`；
- 焦点：`color.focus.ring`、`color.focus.ringoffset`；
- 强调：`color.accent.default`、`color.accent.hover`、`color.accent.pressed`、`color.accent.onaccent`；
- 危险：`color.danger.default`、`color.danger.hover`、`color.danger.pressed`、`color.danger.on`；
- 状态语义组：`color.warning.default`、`color.warning.on`、`color.success.default`、`color.success.on`、`color.info.default`、`color.info.on`；
- 选区：`color.selection.background`、`color.selection.text`；
- 中性状态层：`color.state.hover`、`color.state.pressed`、`color.state.selected`、`color.state.disabled`（半透明状态层）；
- 阴影：`color.shadow.contact`、`color.shadow.ambient`。

以上为 v0 的必备角色；组件不得发明不在主题登记里的颜色名，主题文件与角色清单按这份集合校验。

### 3.3 命名

- 按用途命名，不按外观命名（text.secondary，不是 gray600）。
- 不用组件名做第一层语义（避免 color.button.bg 这种到处重复）；只有当一个状态色确实只属于一类控件且不能共享时才用控件角色，例如 color.control.primary.bg.hover。
- 同一个语义角色在所有主题 profile 中都必须有值；缺失即主题不可用。
- 原始调色板、混合结果等原料不直接导出给页面。

## 4. 表面层级

从低到高：

1. canvas：最底层的工作区底布。
2. surface：承载常规内容的主要平面。
3. subtle：比 surface 更弱或内嵌的表面，用来分组，不承担抬升。
4. raised：静态抬起表面；与 elevation.raised 配对。
5. overlay：浮层表面；与 elevation.overlay 配对。
6. modal：模态表面；与 elevation.modal 配对。
7. scrim：模态遮罩，是颜色覆盖层，不是新背景表面。

规则：

- 层次靠**表面色调 + 边界 + 阴影**三者共同表达，不是只换底色。具体阴影配对见 elevation。
- 亮色主题通常靠亮度下降和阴影加深表达抬起；暗色主题靠表面变亮、细描边和更克制的阴影；高对比主题靠更强的文字/边框对比。
- 表面层级不是 z-index；抬升的视觉效果不决定谁接受点击。层级顺序由 [overlays.md](overlays.md) 管理。
- 不把多个大阴影叠在一个表面上来“更高级”；选一个语义等级。

## 5. 交互状态层

所有可交互组件必须覆盖其适用的状态：

- default（默认）
- hover（悬停）
- pressed（按下）
- focus-visible（键盘/辅助技术焦点可见；见焦点文档）
- disabled（禁用）
- selected（持久选中）
- loading（加载中；视觉反馈通常不只是颜色）
- invalid/error（校验失败；视觉通常不只是颜色）

### 5.1 状态层怎么画

- 颜色变化通过语义 token 选择，不在组件里对颜色做亮度变换。
- 中性表面可以使用共享的 **state layer**：在当前背景上方按统一 source-over 绘制一层带 alpha 的状态色，形状随背景圆角裁剪。它不改变布局、字体形状或选中内容的位置。
- 对强调色（accent/danger）或需要更高对比度的表面，应在 token 文件中定义该语义组的 hover/pressed 等角色；通用状态层不能保证所有底色上的对比度。
- 焦点环独立绘制，不并入 hover 层；其可见性不能仅靠状态层。
- disabled 不使用整个控件乘 opacity 的做法（会把文字与图标也虚化并破坏对比度）；使用 color.text.disabled、color.bg.* 的禁用角色与/or 控件禁用语义。整个控件不透明度只在确有规范且测试通过时使用。
- loading 用确定的进度指示或明确的忙状态，不应仅靠颜色变淡；加载仍保留尺寸，避免布局跳动。
- invalid 必须有文字/图标或可访问性信息辅助，不只靠红色。

### 5.2 状态叠加优先级

- 禁用时：不绘制 hover/pressed，不接收交互；状态常驻。
- pressed 优先于 hover 的覆盖；松开后回到 hover 或默认。
- selected 是持久状态，与 hover/pressed 可同时存在：先选中底色，再按需叠加悬停/按下层。
- focus-visible 与其它状态叠加显示，不能被 hover 颜色盖掉。
- 状态变化可以配合动效，但状态语义必须先成立；动画只是过渡（[motion.md](motion.md)）。

## 6. 对比度与可读性

- 使用 WCAG 2.x 的相对亮度/对比度公式在 sRGB 值上计算；背景取文本实际落在的颜色。
- 普通正文文本对背景至少 **4.5:1**；大字文本至少 **3:1**。
- 边框、图标等必要图形对象至少 **3:1**；焦点环至少 **3:1**，并且与相邻颜色均能区分。
- 高对比 profile：普通文本至少 **7:1**，大字与必要图形至少 **4.5:1**；同时强调边框与焦点环的可辨识性。
- 禁用态可以低于这些门槛，但不得让用户误以为仍可操作（须有禁用视觉/语义）。
- 对比度检查是主题验收的固定步骤；只检查白底文字不够，还必须覆盖 hover/pressed/selected/disabled 等实际组合，以及高对比主题。
- 颜色不是唯一信号：错误、选中、焦点、状态标签都必须有文字、形状或位置等冗余线索。

## 7. 主题映射

- 四个主题 profile（light、dark、light-high、dark-high）各自提供完整的 color.* 角色；组件在四个主题下走同一个语义路径。
- 组件里不出现 isDark()/matchesTheme() 来选色；页面更不能依赖主题模式。
- 主题值文件可以用调色板原始 token 与引用组织取值；这属于主题实现，不是组件 API。
- 主题切换是整快照替换；不出现某个组件已换色、另一个还滞留旧值的情形。

## 8. 与其它子系统的关系

- **Elevation**：阴影颜色使用 color token；Surface 的表面、边框和阴影必须来自配对的 elevation token，不由组件自由组合。
- **Focus**：焦点环使用 color.focus.*，绘制位置/形状由 focus 文档管。
- **Typography**：文字用 color.text.* 的语义角色（包括 color.text.onaccent），Text 接收语义 tone（`onAccent` 取 color.text.onaccent）而非颜色。
- **Overlays**：scrim 与 overlay 背景固定角色；层顺序由 overlay 管理，不由颜色深浅推断。
- **Accessibility**：对比度、非颜色依赖、状态语义都由本文与 accessibility 共同验收。

## 9. 不变量

- 组件只选语义角色，不接收裸颜色；颜色运算不发生在页面或组件里。
- 全部主题下面每个强制角色都有值；缺一个就不是回退，而是失败。
- 状态层不改变布局与文本内容；焦点、选中、错误不只靠颜色。
- 阴影/抬升不是层级顺序；颜色不是交互优先级的唯一来源。
- sRGB source-over 的合成约定对所有底座一致；偏离要有截图回归例外说明，不能悄悄发生。

## 10. 验收

- 四个 profile 下正文、弱文本、强调按钮、危险按钮、边框、焦点环、选区的对比度通过门槛。
- hover、pressed、selected、focus-visible、disabled、loading、invalid 的状态层在所有内核组件上覆盖且互不吞没。
- 亮/暗主题切换只换颜色，不改变布局几何、文本断行或焦点顺序。
- 状态层和颜色 token 的引用找不到、值非法、合成空间不一致的时候能被测试发现。
- 一个颜色角色在页面控件中被绕过时，API 层无法直接传入裸颜色；代码审查无例外。

## 11. 实现形态与当前边界

- 角色清单：`gelv/theme` 的 `RoleInventory::standard()` 与 `gelv/ui/src/tokens.rs` 的 106 个类型化常量一一对应，其中颜色 42 个（`color.bg.*` 8、`color.text.*` 7、`color.border.*` 3、`color.focus.*` 2、`color.accent.*` 4、`color.danger.*` 4、`color.warning/success/info` 各 2、`color.selection.*` 2、`color.state.*` 4、`color.shadow.*` 2）；四个 profile 必须角色齐全且一一对应，缺角色/多角色/改名残留与对比度由 `gelv-theme` 检查（含状态层 source-over 合成与高对比更高门槛）。
- 颜色值：`color` 模块封在 `gelv/ui` 私有层，sRGB 带 alpha、source-over 按 sRGB 编码值合成；`Box`/`Frame` 的背景与边框只接收 `Token<Color>`，在渲染上下文经 `ThemeSnapshot` 解析成颜色值交给 GPUI 的 D3D11 路径混合（像素探针见 `gelv/ui/tests/color_blending.rs`）。页面与组件不持有裸颜色或混合结果。
- 状态层：`gelv/ui` 私有 `state` 模块的 `InteractionState`→`StateLayer`→`StateWeights`→`paint_state` 把 hover/pressed/selected/focus-visible/disabled/loading/invalid 映射为权重与颜色；中性表面用共享 `color.state.hover/pressed/selected/disabled` 叠加，强调/危险表面用各自语义组的 `hover/pressed` 角色与 `bg.disabled`，文字/图标用 `text.disabled` / `text.onaccent` / `text.danger` 等语义角色，**不做整控件乘 opacity**。状态层叠画在底色之上、文字/图标之下（由组件的内容闭包与运行时 `Pressable` 状态层共同配合：有底色的 Button/IconButton 由运行时状态层叠画，quiet 等无底色控件由闭包直接选状态色），状态层颜色过渡用 `StandardTransition`（Hover/Pressed/Selected/Disabled/FocusRing）；焦点环独立在窗口级焦点层绘制（`color.focus.ring` 与 `ringoffset`，`border.2` 宽、`space.1` 间隔），不并入状态层。
- 表面与抬升配对：`elevation.*` 的 `surface`/`border` 是颜色引用并在主题检查中与等级配对；`Box::elevation`/`Frame::elevation`/`Surface` 按等级解析表面、边界与阴影，组件不单独拼装；`scrim` 用于模态遮罩（sRGB source-over 叠在内容上），`bg.overlay` 用于浮层表面、`bg.modal` 用于模态表面。
- 当前边界：状态层视觉权重与颜色过渡的精确中间帧由 `motion` 与像素/几何测试覆盖，高对比主题的状态层对比度按主题检查报告；Toast 按钮状态层为二值无过渡；真实 UIA/Narrator 与中文输入法人工门禁不属于颜色子系统但同在验收清单（见 accessibility.md）。

