# 交互状态层（M4 第 7 步）过程记录（2026-12-27）

任务：M4 第 7 步「交互状态层」（task-33，Timeline tree=tree-d6410adbbe657be9，tasks=m4-state）。分支 `task/m4-state`，worktree `D:/Project/Liyunian-worktrees/m4-state`，从 main `9da6251`（颜色值层与度量合入后）切出；提交前 main 已前进到 `6b6b05a`（并行合入 Box 核心、文本适配层、排版核心与语义模型），按约定 `git merge main`（fast-forward，无冲突；共享文件处理见 §6）。写作用域：`gelv/ui/src/state.rs`（新）、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、`docs/notes/`。未改 `gelv/ui/Cargo.toml`、`Cargo.lock`（没有新增依赖），未改 `adapter/`、`contract/`、`paint`、`color.rs`、`motion.rs`、`themes/`、根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`。

本记录是过程记录：记下设计依据、取舍与证据；当前事实以 `gelv/ui/README.md` §8/§10/§11 与 `gelv/ui/src/state.rs` 的文档为准。

## 1. 依据与起点

设计依据：

- `docs/design/liyunian-gelv/color-surfaces.md` §4–§6：语义角色与状态；§5 交互状态层（中性表面用共享 state layer、强调/危险表面用语义组 hover/pressed 角色、焦点环独立、disabled 不整控件乘 opacity、loading/invalid 不只靠颜色）；§5.2 叠加优先级（禁用时不绘制 hover/pressed 且不接收交互、pressed 优先于 hover、selected 持久且可叠加、focus-visible 不被 hover 盖掉、语义先成立动画只是过渡）；§6 对比度阈值。
- `docs/design/liyunian-gelv/motion.md`：§3 标准过渡（hover/pressed/selected/disabled fast+standard，focus-ring instant）、§6 减少动态效果（本实现沿用运行时的立即切换）。
- `docs/design/liyunian-gelv/focus-keyboard.md`：focus-visible 的指针/键盘来源，焦点环不延迟、不靠状态层颜色表达。
- `docs/design/liyunian-gelv/kernel-components.md`、`ui-foundation.md`：所有可交互组件覆盖同一套状态（default/hover/pressed/focus-visible/disabled/selected/loading/error）。
- `docs/design/liyunian-gelv/component-api.md` §4.2：selected/disabled/loading/invalid 是父层属性，hover/press/focus-visible 是组件内部短暂状态；控件自己拒绝禁用/加载中的激活。

起点已有：`gelv/ui/src/color.rs` 的 crate 私有 `Srgb`（分量校验、`over`、`over_layers`、WCAG `contrast_ratio`、`resolve`）与 `tests/color_blending.rs` 的 `surface + state.*` 真实窗口像素探针；`gelv/ui/src/motion.rs` 的 `TransitionRuntime<f64>`、`TransitionTokens`、`StandardTransition::{Hover, Pressed, Selected, Disabled, FocusRing}`、`ReducedMotion`；`tokens.rs` 的 `STATE_HOVER/PRESSED/SELECTED/DISABLED`、`BG_SURFACE/BG_DISABLED`、`TEXT_PRIMARY/SECONDARY/MUTED/DISABLED/ONACCENT`、`ACCENT_DEFAULT/HOVER/PRESSED`、`DANGER_DEFAULT/HOVER/PRESSED/ON`、`FOCUS_RING`；`gelv/ui` 的 API 守卫（`color.rs` 私有守卫先例）。`color.rs` 当时没有生产调用点、整体放行 `dead_code`；本任务同样不接 adapter/contract/paint，所以 `state.rs` 也以模块级 `#![allow(dead_code)]` 过渡，等接线任务移除。

## 2. 决定

### 2.1 可见性：crate 私有

`state` 保持私有模块（`mod state;`），不进入 `PUBLIC_FILES`、不导出任何名字。理由：页面不直接持有状态机或裸颜色（color-surfaces / ui-foundation），现有样式面只接收 `Token<T>`；状态层的消费者是后续的 `Box`/组件与焦点/指针接线，都在 crate 内。`api_surface.rs` 新增 `state_layer_stays_crate_private`：要求 `mod state;` 存在、没有 `pub mod state`/`pub use state`/`pub use crate::state`、`state.rs` 存在且不在 `PUBLIC_FILES`，并扫描 `state.rs`（去掉注释/字符串后）不出现 `gpui`/`gpui_platform`/`Hsla`/`Rgba`/`Pixels`/`Window` 标识符。公开导出快照与 `PUBLIC_FILES`/`expected_modules`/`expected_uses` 不变。

遗留问题（未在本任务决定）：M5 的 `gelv/components` 是独立 crate，若组件作者需要直接驱动或查询状态机，需要届时在 `gelv-ui` 增加公开门面，或让原语接收 `selected`/`disabled`/`loading`/`invalid` 等属性并在内部持有状态层——这属于组件层任务，本任务不为它提前公开状态机（页面不直接持有状态机的约束优先）。

### 2.2 状态机：`InteractionState` 与事件

状态机与视觉运行时分离：`InteractionState` 是纯值（九个具名 bool：hovered/pressed/focused/focus_visible/selected/disabled/loading/invalid/mounted，构造即已挂载的静止态），`apply(InteractionEvent) -> EventOutcome { accepted, changed, activated, blocked }`；`StateLayer` 才持有运行器。这样状态语义的测试不需要主题或时钟，也保证「状态语义立即成立、动画只影响绘制值」。

| 事件 | 状态效果 | 被拒绝（accepted=false, changed=false, blocked） |
| --- | --- | --- |
| 已卸载后的任何事件 | 无 | `Unmounted`（包括再次 `Unmount`） |
| `PointerEnter` | hovered=true | 禁用时 `Disabled`；loading 允许悬停 |
| `PointerLeave` | hovered=false, pressed=false | 无 |
| `PointerPress` | pressed=true（不隐含 hovered） | 禁用 `Disabled`；loading `Loading` |
| `PointerRelease` / `PointerCancel` | pressed=false；不触发动作 | 无（清理类事件始终接受） |
| `FocusGained(Pointer)` | focused=true, focus_visible=false | 禁用 `Disabled` |
| `FocusGained(Keyboard)` | focused=true, focus_visible=true | 禁用 `Disabled` |
| `FocusLost` | focused=false, focus_visible=false；不动 pressed | 无 |
| `KeyInput` | 已聚焦时 focus_visible=true；未聚焦无效果 | 无 |
| `Activate` | activated=true，changed=false（激活是动作不是状态变化） | 禁用 `Disabled`；loading `Loading`（均不清焦点） |
| `SetSelected(v)` | selected=v；在禁用/加载/失焦期间保持 | 无（已挂载时总接受；重复设置 changed=false） |
| `SetDisabled(true)` | disabled=true；清 hovered/pressed/focused/focus_visible；selected/loading/invalid 保持 | 无 |
| `SetDisabled(false)` | disabled=false；不恢复任何旧状态 | 无 |
| `SetLoading(true)` | loading=true；只清 pressed；hovered/focused/focus_visible 保持 | 无 |
| `SetLoading(false)` | loading=false；不恢复旧状态 | 无 |
| `SetInvalid(v)` | invalid=v；不拦任何事件、不影响短暂状态 | 无 |
| `WindowBlur` | hovered=false, pressed=false, focus_visible=false；focused 保留 | 无 |
| `Unmount` | mounted=false；九个标志全部清零（含 selected/loading/invalid） | 无（首次卸载被接受且 changed=true） |

取舍说明：

1. **pressed 独立于 hover**：指针在控件上按下不要求先有 hover（指针捕获/脚本直接按下也成立）；松开/取消/离开清 pressed；合成时再按 pressed 覆盖 hover。
2. **disabled 清短暂状态并拒绝交互**：禁用不是视觉遮罩，而是「不接收命中与激活」；被拒的悬停/按下/聚焦/激活都带 `Disabled`；解除禁用不恢复旧状态，必须重新进入/聚焦/按下。selected/loading/invalid 是父层属性，不因禁用而丢。
3. **loading 只阻止新的按下与激活**：`SetLoading(true)` 清 pressed（正在按下的动作被忙态接管），但焦点、焦点环、悬停保持（忙态不该把键盘用户赶走，也不应丢失焦点环）；loading 下悬停进出、焦点进出、键盘输入与属性更新照常。被拒绝的激活不会改变焦点。
4. **focus-visible 与来源**：`FocusGained(Pointer)` 为假（鼠标点击不显示焦点环），`FocusGained(Keyboard)` 为真（Tab/快捷键/辅助技术），已聚焦后的 `KeyInput` 提升为真；指针来源重新聚焦会收起焦点环但 focused 仍为真。
5. **WindowBlur 与 Unmount 的区别**：窗口失焦只清指针与可见焦点（hovered/pressed/focus_visible），逻辑焦点 focused 保留，回到窗口后 `KeyInput` 或重新聚焦可恢复焦点环；卸载清空一切且不可恢复。
6. **invalid 只是属性**：状态机不拦悬停/按下/聚焦/激活，也不改变任何短暂状态；它的视觉由组件用危险语义色/图标/文字/消息表达（field-framework：不改变几何、不加粗边框、不挤压内容），状态机不提供共享 invalid 颜色。
7. **事件拒绝不改状态**：所有拒绝都在任何字段写入之前返回；`changed` 由前后状态比较得出（重复设置同一属性、离开未悬停控件、空输入等 changed=false），`StateLayer` 只在 changed 时同步权重目标。

### 2.3 状态层着色：`paint_state`

`paint_state(weights, surface, foreground, snapshot) -> StatePaint { background, foreground, focus_ring }`，权重是 `StateWeights { hover, pressed, selected, disabled, focus_visible }`（纯 f64），把 `StateWeights::from_state` 的 0/1 目标与 `StateLayer` 的过渡权重统一成同一输入。合成全部走 `color.rs` 的 `Srgb::over`/`over_layers`（sRGB 编码值上的 source-over），不复制公式。

- **权重夹取**：先 `clamped()` 到 `0.0..=1.0`，非有限值（NaN/无穷）按 0；层色 alpha = token alpha × 权重。
- **层顺序**（从下到上）：selected → hover → pressed → disabled；权重为 0 的层不参与合成（静止态与底色精确相等，不会因浮点运算偏离 1 ulp）。
- **中性表面** `StateSurface::Neutral(Token<Color>)`（如 `BG_SURFACE`、`BG_RAISED`）：底 = 该 token；selected/hover/pressed/disabled 分别叠 `color.state.selected` / `color.state.hover` / `color.state.pressed` / `color.state.disabled`。disabled 选 `color.state.disabled` 而不是 `color.bg.disabled`，与 `tests/color_blending.rs` 的 `surface + state.disabled` 像素探针一致，也符合 §5.1「中性表面可以使用共享 state layer」；`color.bg.*` 的禁用角色留给强调/危险等实色表面。
- **强调 / 危险表面** `Accent` / `Danger`：底 = `accent.default` / `danger.default`；hover 用 `accent.hover` / `danger.hover`，pressed 用 `accent.pressed` / `danger.pressed`（语义组实色角色，不透明）；selected 没有组角色，仍用共享 `color.state.selected` 叠在组色底上（选中 + hover/pressed 时实色组角色在选中层之上，结果落回组角色）；disabled 按权重把 `color.bg.disabled` 叠在最上面（权重 1 时精确等于该不透明色）。
- **pressed 覆盖 hover**：合成时悬停层有效权重 = `hover × (1 - pressed)`；`StateWeights.hover` 本身不因 pressed 清零（过渡运行时 hover track 目标仍为 1），按下时悬停层随 pressed 升起淡出，松开后随 pressed 淡出恢复，不出现 hover+pressed 双层叠加。
- **disabled 不做整控件乘 opacity**：背景是上面的禁用层/`color.bg.disabled` 合成，前景是 `color.text.disabled`（alpha × disabled 权重）叠在正常前景上——权重 1 时前景精确等于不透明的 `color.text.disabled`，文字/图标不被虚化；权重半程时做交叉淡出（disabled 动画的中间状态）。正常前景由调用方以 token 传入（中性 `TEXT_PRIMARY`/`TEXT_SECONDARY`/`TEXT_MUTED`，强调 `TEXT_ONACCENT`，危险 `DANGER_ON`）。
- **焦点环独立**：`focus_ring = (focus_visible > 0).then(|| color.focus.ring × focus_visible)`，与背景/前景分开输出，不被 hover/pressed 覆盖、不并进背景层；权重 0 为 `None`。焦点环几何、`color.focus.ringoffset` 偏移与裁剪由焦点/绘制子系统负责，颜色合成不涉及。
- **loading / invalid 不进入颜色合成**：没有共享状态层 token；`StateWeights` 也没有它们的字段（`from_state` 不产生权重；测试断言 loading/invalid 状态的权重与绘制与对应非 loading/非 invalid 状态相同）。组件按设计用确定进度/静态忙碌表达 loading（保留尺寸），用危险语义色/图标/文字/消息表达 invalid（不只靠红色、不改变几何）。
- **alpha 与 flatten**：结果 `Srgb` 可能带 alpha（如底色 `BG_SCRIM` 或半程权重）；最终 flatten 到实际底色由绘制层按 sRGB 编码值 source-over 完成（与 `color.rs`/`color_blending.rs` 同一约定）。
- **无布局副作用**：`paint_state` 输入没有长度、矩形、字体或文本内容，输出 `StatePaint` 只有三个颜色字段（测试用解构约束字段集合）；状态层不改变布局、字体形状或选中内容位置。

### 2.4 过渡：`StateLayer`

- **track 绑定**：`state.hover` ↔ `StandardTransition::Hover`、`state.pressed` ↔ `Pressed`、`state.selected` ↔ `Selected`、`state.disabled` ↔ `Disabled`（都 fast + standard）；`state.focus-visible` ↔ `FocusRing`（instant + linear）。track 名是 `&'static str`，诊断/测试可读。
- **同步规则**：`apply(event)` 先 `state.apply`，仅当 `changed` 时 `sync_transitions`：未挂载则对五个 track 调 `remove`（权重即时归零、不残留待完成过渡）；否则先 `runtime.tick(clock.now())` 让在途过渡推进到当前时刻，再逐个 track 比较新目标与上次目标——目标未变跳过；已有条目且当前值不等于目标则 `retarget`（从当前值平滑续接）；没有条目则 `track(0.0 -> target)`；当前值已等于目标（例如 fast 过渡刚开始就切回原状态）则 `cancel` 冻结为静止，不制造视觉零变化却要 tick 的活动过渡。
- **状态立即、动画只过渡权重**：`apply` 返回时状态已成立、权重目标已设置；`weights()` 读取最近一次 tick/apply 后的插值（不读时钟、不推进）；消费方每帧 `tick(now)`，用 `is_idle()`/`next_deadline()` 决定是否继续请求帧（静止时不需要 tick）。
- **完成事件内部拉取丢弃**：`TransitionRuntime::poll_completed` 是拉取式，`StateLayer` 不向消费者回调，每次 `apply`/`tick`/`set_reduced_motion` 后都拉取并丢弃，防止 `VecDeque` 累积；测试断言过渡完成、FocusRing 立即完成、卸载、减少动态效果切换后 `pending_completion_count() == 0`。
- **减少动态效果**：创建时传 `ReducedMotion`，`set_reduced_motion` 原样转发给运行器；`Reduced` 时所有过渡立即到达目标（权重立即等于目标、无活动过渡、无 deadline）；运行中途切到 `Reduced` 会把在途权重落到目标（完成事件被丢弃），切回 `Full` 只影响之后的变化。
- **主题切换**：`StateLayer::new(theme, clock, reduced_motion)` 只从主题读时长/缓动 token；与运行器一样，主题切换需要重建状态层（不在两套 token 间插值）。
- **无全局状态**：`StateLayer` 持有 `Arc<dyn Clock + Send + Sync>` 与自己的 `TransitionRuntime<f64>`；测试证明两个状态层各自的时钟推进、状态与历史互不影响。

### 2.5 对比度结论（真实主题，四 profile）

测试用 `Srgb::contrast_ratio` 断言（阈值：普通 profile 文本 ≥4.5、图形/焦点环 ≥3；高对比文本 ≥7、图形/焦点环 ≥4.5；禁用文本用 3 / 4.5 的可读底线，设计上禁用可低于常规门槛但仍要读得清）：

- 中性表面：`TEXT_PRIMARY` 在 default / hover / pressed / selected / selected+hover / selected+pressed 上为 16.47… / 10.88… 等，最低 10.88（Light selected+pressed），四 profile 全部超过阈值；`TEXT_MUTED` 在 selected+hover / selected+pressed 上最低 5.17（Light），高对比最低 9.36/9.50。
- 焦点环：`color.focus.ring` 对 `BG_SURFACE` 为 5.65 / 9.28 / 10.11 / 12.68（Light / Dark / LightHigh / DarkHigh），对 `BG_CANVAS` 为 5.18 / 10.07 / 10.11 / 13.62。
- 禁用：`TEXT_DISABLED` 在 `state.disabled` 叠 `BG_SURFACE` 上为 3.89 / 4.34 / 5.48 / 6.55，在 selected+disabled 上为 3.31 / 3.49 / 4.62 / 5.40；强调/危险禁用（`TEXT_DISABLED` 在 `BG_DISABLED`）为 3.70 / 4.55 / 5.37 / 6.77。
- 强调 on-color：`TEXT_ONACCENT` 在 `accent.default/hover/pressed` 上 6.36–10.39（Light）、7.69/9.22/6.23（Dark）、9.83–14.90（LightHigh）、10.95–12.84/8.90（DarkHigh）；危险 `DANGER_ON` 在 `danger.*` 上 8.19–11.81（Light）、9.85/11.62/7.99（Dark）、13.86–17.51（LightHigh）、12.94/14.71/10.97（DarkHigh）；selected 叠加后仍达标。

### 2.6 没有做的事

- 不碰 `adapter/`、`contract/`、`paint.rs`、`box_model.rs`：本任务不做 GPUI 绘制、焦点/指针/命中接线，`Box` 公开 API 没有新增状态入口。
- 不改 `color.rs` 与 `motion.rs`（复用既有辅助与运行器；`color.rs` 的 `#[allow(dead_code)]` 等接线后由消费者任务移除），不新增 token、不新增依赖、不改 `Cargo.toml`/`Cargo.lock`。
- 不公开 `state` 模块（见 2.1）。

## 3. 接口（crate 内消费者）

- `FocusSource::{Pointer, Keyboard}`；`InteractionEvent`（16 个变体）；`EventBlocked::{Unmounted, Disabled, Loading}`；`EventOutcome { accepted, changed, activated, blocked }`。
- `InteractionState::{new, hovered, pressed, selected, focus_visible, focused, disabled, loading, invalid, is_mounted, apply}`（+ `Default`）。
- `StateWeights { hover, pressed, selected, disabled, focus_visible }`（`Default` 全 0；`from_state(&InteractionState) -> Self`）。
- `StateSurface::{Neutral(Token<Color>), Accent, Danger}`；`StatePaint { background: Srgb, foreground: Srgb, focus_ring: Option<Srgb> }`；`paint_state(StateWeights, StateSurface, Token<Color> /* foreground */, &ThemeSnapshot) -> StatePaint`。
- `StateLayer::{new(&Theme, Arc<dyn Clock + Send + Sync>, ReducedMotion), state() -> &InteractionState, apply(InteractionEvent) -> EventOutcome, tick(Duration), weights() -> StateWeights, paint(StateSurface, Token<Color>, &ThemeSnapshot) -> StatePaint, is_idle() -> bool, next_deadline() -> Option<Duration>, set_reduced_motion(ReducedMotion)}`。

## 4. 与焦点/指针/Box/组件/宿主的接线余项

1. **焦点与指针子系统（尚未存在）**：命中测试/指针捕获/焦点遍历决定哪个控件收到事件，并把它们翻译成 `InteractionEvent`：悬停进入/离开、按下/松开/取消、`FocusGained(Pointer|Keyboard)`、`FocusLost`、已聚焦的 `KeyInput`、`Activate`、`WindowBlur`、`Unmount`。焦点可见的「指针 vs 键盘/辅助技术」来源判定也由焦点子系统给出；`focus-keyboard.md` 的焦点环绘制要同时消费 `StatePaint.focus_ring`（颜色）与 `focus.ringoffset`/几何（目前都尚未接入）。
2. **Box/组件消费**：需要 `Box` 或后续组件原语接受状态属性（selected/disabled/loading/invalid 由父层传入）与内部短暂状态，在绘制时用 `StateLayer`（或上游传入的 `StateWeights`）调用 `paint_state`，把 `background`/`foreground` 落到实际绘制（`contract::Node` + `adapter/paint.rs` 的绘制分支）；状态层只改颜色，不改变布局、边框宽度、内边距、图标尺寸或选中内容位置。loading 的进度/静态忙碌指示（`ProgressLoop` 或静态表达）与 invalid 的错误文本/图标/消息由组件实现（`field-framework.md`）。
3. **宿主**：检测系统「减少动态效果」后在创建/更新时传入 `ReducedMotion` 并调用 `StateLayer::set_reduced_motion`；按 `is_idle()`/`next_deadline()` 调度动画帧并每帧 `tick(now)`（目前 `Host` 只跑静态场景，适配层尚未按 `motion` 的 deadline 调度帧）。
4. **M5 组件层**：`gelv/components` 是独立 crate；需要决定是公开状态机门面，还是由 `gelv-ui` 的组件原语在内部持有状态层并只对外暴露属性/事件（见 2.1）。
5. **主题切换/重建**：宿主切换主题时按既有约定重建 `StateLayer`（以及其 `TransitionRuntime`）。
6. **移除 `state.rs` 的 `#![allow(dead_code)]`**：第一个生产消费者接入时一并移除，并让 `color.rs` 的同名过渡放行随消费者收敛。

## 5. 测试与证据

新增的自动化测试全部在 `gelv/ui/src/state.rs` 的 `#[cfg(test)] mod tests` 内（状态层是 crate 私有模块，集成测试无法导入；不另建 `tests/state*.rs`），用仓库真实 `themes/` 的四个 profile 与 `ManualClock`，不需要真实窗口。测试共 40 项：

- **状态机（15 项）**：初始静止且已挂载；悬停进入/离开与 changed 语义；pressed 独立于 hover；指针离开/取消清 pressed 且不激活；禁用清短暂状态并拒绝悬停/按下/聚焦/激活（`Disabled`），解除不恢复；selected 在悬停/按下/禁用/加载/无效/失焦期间保持、重复设置无变化；loading 清 pressed、保留 hover/focus/focus_visible、拒绝按下与激活（`Loading`）、结束后恢复激活；focus-visible 的来源规则（指针焦点为假、键盘焦点为真、指针重新聚焦收起）；未聚焦 KeyInput 无效果、已聚焦提升 focus_visible；WindowBlur 清 hover/pressed/focus_visible 保留 focused、KeyInput 恢复焦点环；invalid 独立且不拦事件；卸载清空一切并拒绝之后的所有事件（`Unmounted`，含再次 Unmount）；属性重复设置 changed=false；激活结果（accepted/changed/activated/blocked）组合；`StateWeights::from_state` 随状态变化、loading/invalid 不产生权重、卸载归零。
- **着色（10 项）**：四 profile 下中性表面的 default/hover/pressed/selected/selected+hover/selected+pressed 与层顺序；pressed 覆盖 hover（不是叠加）；部分权重（hover=1、pressed=0.5；disabled=0.5）与越界/NaN 夹取；disabled 用 `color.state.disabled`/`color.text.disabled`、前景不透明且不做整控件 opacity、selected+disabled 与残留 hover/pressed 权重时的层序；Accent 与 Danger 的组角色 hover/pressed、selected 共享层、disabled 交叉淡出到 `BG_DISABLED` 与 `TEXT_DISABLED`、半程混合；焦点环独立（单独出现、hover/pressed 不覆盖、部分权重 alpha 缩放、不影响填充/前景）；loading/invalid 不改变权重与绘制；四 profile 对比度断言（中性文本/弱化文本、焦点环对表面与画布）；强调/危险 on-color 与 disabled 对比度断言。
- **过渡（15 项）**：新建空闲零权重；hover 在 `ManualClock` 下按 fast + standard 过渡（半程 = `TransitionTokens::sample(Standard, 0.5)`，到点精确 1.0、空闲、无 deadline、完成事件已被内部拉取）；FocusRing 立即（键盘焦点权重即 1、空闲、无 deadline）；悬停中按下（pressed 0→1，paint 中悬停有效权重 = 1 - pressed，到点只剩 pressed 层）；半程松开从当前值 retarget（同刻不跳变、按标准缓动降到 0、悬停层随之恢复）；selected 过渡、与 hover 并存、离开后保持、取消选中回 0；同刻进入/立刻离开取消为静止（不启动零变化过渡、状态为 Cancelled、之后再进入正常 Running）；禁用清 hover/pressed/focus-visible 权重并过渡到 disabled（半程权重/绘制断言、到点前景 `TEXT_DISABLED`、焦点环消失、选中保持），被拒事件不改权重，解除禁用只让 disabled 回落；加载中保留 hover/focus 权重、清 pressed、拒绝按下/激活；`Reduced` 立即跳到目标（无活动过渡/无 deadline），中途切换立即落目标、切回 Full 恢复动画；卸载立即移除全部 track、权重归零、后续事件被拒；WindowBlur 动画清 hover/pressed、焦点环立即消失、逻辑焦点保留且 KeyInput 恢复焦点环；两个状态层各自时钟/状态/历史独立；`StatePaint` 只有三个颜色字段且输出确定（无布局/字体输入）。
- **API 守卫（`gelv/ui/tests/api_surface.rs`，+1 项）**：`state_layer_stays_crate_private` 检查私有声明、不公开、`state.rs` 不入 `PUBLIC_FILES`、不含 GPUI 标识符。

运行结果（worktree 根目录，Rust 1.101.0；详细数字见提交报告/§6）：

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：通过。
- `cargo test --workspace --locked`：全量通过（47 组 `test result: ok`，0 失败；合并 main 后的最终结果见 §6）。
- `cargo deny check`：通过（`advisories ok, bans ok, licenses ok, sources ok`）。
- 相关单测（最终 HEAD）：`cargo test -p gelv-ui --lib --locked` 102 项通过（含 state 40 项；main 并行任务的单元测试一并通过）；`cargo test -p gelv-ui --test api_surface --locked` 8 项通过（含 `state_layer_stays_crate_private`）。合并 main 后 `RUSTDOCFLAGS=-D warnings cargo doc -p gelv-ui --no-deps --all-features --locked` 只报 main 的 `semantics.rs` 既有 4 处 `Display` 未解析链接（本任务未改该文件），不加 `-D warnings` 时 `cargo doc` 通过（见 §6）。

过程中修正的两个问题（记录以备查）：

1. `paint_state` 的 disabled 层最初对所有表面统一用 `color.bg.disabled`；对照 `tests/color_blending.rs` 的 `surface + state.disabled` 探针与 color-surfaces §5.1 后改为：中性表面用 `color.state.disabled`，强调/危险表面才交叉淡出到 `color.bg.disabled`（`color.bg.*` 禁用角色用于实色表面）。
2. 一个单元测试对越界权重（NaN hover、pressed=2、selected=-1、disabled=1）的期望漏算了夹取后的 pressed 层，修正期望为 `state.disabled` 叠在 `state.pressed` 层之上（实现无误）。

## 6. 合并 main 与最终检查

提交前按约定 `git merge main`（不 rebase）。main 在任务期间多次前进，实际顺序：

1. **第一次合并**：main 从 `9da6251` 前进到 `6b6b05a`（并行合入 Box 核心、文本适配层、排版核心、语义模型）。此时本分支尚无提交，工作区改动 stash 后 fast-forward 合入 main 再恢复；`lib.rs` 与 `api_surface.rs` 自动合并成功（`mod state;`、状态文档与 main 的 `typography`/`semantics` 导出、`PUBLIC_FILES` 12 项并存）；`README.md` 冲突较大（main 侧新增 Box 核心/文本/排版章节并重编号），采用「以 main 版 README 为底、重新叠加状态层改动」解决：交付清单新增状态层条目、§8 新增三段状态层说明、§3 模块地图新增 `src/state.rs` 私有行并更新 motion 行的消费者说明、§4 补状态单测说明、§10 更新动效运行时/API 守卫/尚未交付并新增状态层限制条目、§11 私有清单加 `state`、§12 命令注释更新、§1 简介与「还没做」同步。该次合并在工作区完成、含在功能提交里。
2. **功能提交**：在 `6b6b05a` 上提交 `e214139 feat(ui): 新增 crate 私有交互状态层与状态层着色`（5 个文件，+3192/−12）。
3. **第二次合并**：main 前进到 `637c621`（合入语义模型、元素树/组件运行时契约、文本输入内核）。`git merge main --no-edit` 仅 `gelv/ui/README.md` 冲突；`lib.rs`、`api_surface.rs` 自动合并（`PUBLIC_FILES` 14 项、`PUBLIC_FILES` 与导出快照同时包含 main 的 `text_input`/`semantics` 与本分支的 `state` 私有声明）；README 以本分支版本（已含状态层）为底、补入 main 的文本输入内容（简介、交付/还没做、模块地图 `src/text_input.rs` 行、计划/已交付句、§10 文本输入内核限制条目与「尚未交付」措辞、§12 `text_input` 测试命令），未动 main 的 Box/文本/排版/语义内容；合并提交 `6c29e08`。
4. **第三次合并**：main 前进到 `dd639a2`（仅 docs/plan：`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`），`git merge main --no-edit` 无冲突，合并提交 `b0833ca`（最终 HEAD）。`docs/roadmap.md`/`docs/todo.md`/`AGENTS.md` 的变更是 main 的，不在本分支 diff 内。

最终 `git diff main --stat`：只有 `docs/notes/2026-12-27/2026-12-27-state-layer.md`、`gelv/ui/README.md`、`gelv/ui/src/lib.rs`、`gelv/ui/src/state.rs`、`gelv/ui/tests/api_surface.rs` 五个文件（+3186/−16）；`gelv/ui/Cargo.toml`、`Cargo.lock` 无改动、无冲突。

最终检查（worktree 根目录，HEAD `b0833ca` 加上本记录更新）：

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：通过。
- `cargo test --workspace --locked`：通过（53 组 `test result: ok`，0 失败；`gelv-ui` lib 102 项含 state 40 项、`tests/api_surface.rs` 8 项含 `state_layer_stays_crate_private`、`tests/motion.rs` 14 项、`tests/color_blending.rs`，以及 Box/文本/排版/语义/文本输入等并行任务测试；无 OOM 或重试）。
- `cargo deny check`：通过（`advisories ok, bans ok, licenses ok, sources ok`）。
- `cargo doc -p gelv-ui --no-deps --all-features --locked`：通过（有 main 的 `semantics.rs` 4 处 `Display` 未解析链接警告，属于 main 既有内容）；加 `RUSTDOCFLAGS=-D warnings` 时因此失败（`DOC` 严格模式不是本仓库标准四项检查之一；合并前本分支树上严格模式曾通过，状态层文档本身没有警告）。

功能提交 `e214139` 的父提交是 `6b6b05a`；合并提交 `6c29e08`、`b0833ca` 只解决共享文件冲突与同步 main 的文档提交，不改状态层实现。

