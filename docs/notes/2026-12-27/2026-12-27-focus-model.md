# 焦点/键盘/指针平台无关模型实现记录（2026-12-27）

任务：M4 第 5 步「焦点、键盘与指针」的平台无关模型部分（task-38，Timeline tree=tree-d6410adbbe657be9，tasks=m4-focus）。分支 `task/m4-focus-model`，工作树 `D:/Project/Liyunian-worktrees/m4-focus-model`，从 main `6b6b05a` 切出；任务暂停时保存为检查点 `0e61194`（focus.rs、tests/focus.rs、tests/focus_keyboard.rs、lib.rs）；恢复后 main 先后前进到 `3ba563d`、`f1e0757`（合入 task/m4-element）与 `2f9a4a6`（合入 task/m4-image），按分支治理新规用 `git rebase main`（不 merge）三次把分支整理为线性历史：最终为 `6f259bc`（原检查点内容）+ `5238d55`（指针测试）+ `31e8c33`（模型/守卫/README/记录）+ `765684e`（PUBLIC_FILES 长度与记录修正）+ 后续记录修正提交，全部线性在 main `2f9a4a6` 之上。写作用域：`gelv/ui/src/focus.rs`（新）、`gelv/ui/tests/focus*.rs`、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、`docs/notes/`。没有改 `adapter`/`contract`/`paint`、根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md` 或设计文档；没有新增依赖（`Cargo.lock` 不变）。

## 1. 交付范围与边界

本任务交付 [focus-keyboard.md](../../design/liyunian-gelv/focus-keyboard.md) §2–§7 与 [component-runtime.md](../../design/liyunian-gelv/component-runtime.md) §3.2 的**平台无关模型**：`gelv/ui/src/focus.rs`（公开为 `pub mod focus`，不做根重导出——页面不接触焦点句柄/裸样式/GPUI 类型）。它不接 GPUI 事件循环、不做焦点环绘制、不消费 `state`/`semantics`/`text_input`/组件回调；这些由后续接线任务完成（接口见 §4）。

三块模型：

- `FocusModel`：窗口级焦点状态（焦点目标稳定身份、逻辑顺序 Tab 停靠点、roving 焦点组、模态陷阱与 inert、焦点归还与回退、focus-visible/caret 语义、`FocusSnapshot`）。
- `KeyDispatcher`：平台无关 `KeyEvent`/`Modifiers`/`KeyChord` 与优先级分发、快捷键注册与冲突检测、上下文作用域栈、角色激活键、文本输入/滚动命令钩子、typeahead。
- `PointerModel`：hover/pressed 独立、按下事务与指针捕获、取消/捕获丢失、拖拽阈值与 `DragStart/Move/End`、指针样式角色、目标失效清理；命中消费运行时用 `LaidOutBox::hit_test` 解析出的结果。

没有全局可变状态：三块模型都是显式持有、`&mut self` 的纯值对象；不依赖 GPU、真实窗口或真实时间（typeahead 用注入的 `KeyEnvironment.now`）。

## 2. 关键决定

### 2.1 焦点身份、顺序与停靠点

- 焦点目标是稳定 `FocusId`（运行时身份 key），不是坐标、数组下标或语义 id；`FocusTarget` 的属性由运行时按挂载树用 `register_target` 同步（同 id 覆盖更新并保留注册顺序），`parent` 是最近的可聚焦祖先目标（回退用，不是几何父容器），`scope` 是所属焦点作用域。
- 逻辑阅读顺序 = 目标注册顺序（`targets: Vec<FocusTarget>`）；Tab/Shift+Tab 在 `tab_stops()` 上移动，不按 z、坐标或绘制顺序。`tab_stop(false)` 的可聚焦区域（如面板）可被指针/脚本/辅助技术聚焦但不进 Tab 序列；`enabled(false)` 与 `focusable(false)` 不可聚焦。只读文本输入仍是 `FocusRole::TextInput` 且可聚焦（只读不是焦点层属性）。
- 非模态到边界不移动（`move_focus` 返回 `None`、焦点保持）；模态陷阱内首尾环绕（`FocusModel` 以「存在顶层 `trap` 作用域」判断是否环绕）。没有焦点时 Tab 到首个停靠点、Shift+Tab 到最后一个。
- 作用域已关闭/未注册的目标（例如浮层关闭后、卸载前的瞬间）不进 `tab_stops()`：浮动层关闭的那个分发调用里 Tab 仍应跳到浮层之后的目标。
- 「焦点目标被移除/禁用/不可聚焦时焦点不能无声掉到根」：`remove_target` / `set_enabled(false)` / `register_target` 更新后若当前焦点不再合法，立即按 2.3 的回退链转移并返回 `FocusChange`。

### 2.2 roving 焦点组

- `FocusScope::new(id).roving(RovingFocus::new(axis, activation))`；`RovingFocus` 是闭集配置：`wrap`（默认 true）、`home_end`（默认 true；RadioGroup v0 设 false）、`typeahead`（默认 false；Menu/Listbox 设 true）。轴 `Vertical`/`Horizontal`/`Both`（Both 按线性顺序：Up/Left 上一个、Down/Right 下一个，不做二维网格）。
- 一个 roving 组只贡献一个 Tab 停靠点：焦点在组内且合法时用当前项；否则用「`selected` 且启用的项优先，否则首个启用可聚焦项」；组内没有启用项时整组没有停靠点（Tab 越过）。组内成员的 `tab_stop` 标志不参与窗口 Tab 序列。
- `FollowFocus`（RadioGroup、Tabs）：方向键/Home/End 移动焦点即产生 `KeyCommand::RovingSelect { scope, target }`（移动无变化时不产生命令）；Space 选中当前项（按下挂起、释放产生 `RovingSelect`）。`OnConfirm`（Menu、Listbox）：方向键/Home/End/typeahead 只移动活动焦点（不发命令），Enter 按下或 Space 释放产生 `KeyCommand::RovingConfirm { scope, target }`。Enter 的按住重复不重复确认。
- `FollowFocus` 组的 Enter 不绑定（RadioGroup/Enter 不选择也不取消；Tabs 同理），会继续落到祖先/全局快捷键——与设计「Enter、Home、End 与字符键不改变选择」一致，不额外吞掉。
- 组的选中显示由父层受控的 `selected` 决定（模型不改 `selected`；下一次 `register_target` 更新后 Tab 入口按新选中计算）。当前焦点项被禁用/移除时回退到「选中且启用项 → 首个启用项」；整组禁用后没有停靠点。
- typeahead（listbox.md §5）：按可见 `label` 忽略大小写前缀匹配（跳过开头空白；`to_lowercase` 做 Unicode 大小写映射，不做完整 case folding/拼音/子串/模糊）；当前项仍以完整缓冲为前缀则保持不动；否则从当前项之后环绕找第一个匹配；完整缓冲无匹配时退回最后输入的单字符继续循环；仍无匹配则不变。缓冲 1 秒（`TYPEAHEAD_WINDOW`）无字符输入后清空（注入 `now`）；任何非字符键、焦点变化、指针按下（运行时调 `reset_typeahead`）都会清空；IME 组字期间不进入 typeahead（由适配层先给输入法、`Consumed` 或 `Composing` 未消费键才会走到分发）。typeahead 只移动活动项，从不提交。

### 2.3 模态/浮层、inert、归还与回退

- `FocusScope`: `trap(true)` 表示模态焦点陷阱；`opener` 是打开者（关闭后归还）；`parent` 是外层作用域（嵌套模态/浮层，用于可达性与模态快捷键范围）；`initial` 是声明的初始焦点；`dismiss_on_escape` 默认 true。
- `register_scope` 只声明拓扑（roving 组等，不移动焦点）；`open_scope` 打开浮层/模态作用域并移入焦点：声明的 `initial`（须是本作用域内合法成员）→ roving 入口 → 首个合法成员 → （仅 `trap`）首个可达停靠点；非模态浮层没有合法成员时保持当前焦点不变（对应不抢焦点的 Popover）。`open_scope` 产生的焦点变化来源为 `Keyboard`（焦点环可见）。
- 模态取「最后声明/打开的 `trap` 作用域」：只有其作用域链（含 `parent` 祖先）可达；其他目标 `is_inert`/`inert_targets`/`FocusSnapshot.inert`（后台与更外层模态都不可达）。Tab 停靠点只在可达集合内，从而在模态内循环。嵌套模态关闭后外层模态恢复为顶层。
- `close_scope` 同时关闭该作用域及其所有后代作用域；若当前焦点在其内：归还 `opener`（合法时）；否则沿 `opener.parent` 找最近合法祖先；再回退到窗口默认焦点位置（`window_default`，合法时）；否则首个停靠点。若关闭时焦点不在被关闭作用域内（例如只收起一个不抢焦点的 Popover），不改焦点。关闭后不回到已关闭浮层里的旧项（`restore_target` 只用旧焦点的祖先前缀，不直接用旧焦点）。
- 目标丢失/不可聚焦的回退顺序（`fallback_after_loss`）：① 所在 roving 组的入口（`selected` 且启用优先，否则首个启用）→ ② 最近合法祖先（沿 `parent` 链）→ ③ 所在作用域链上浮层的 `opener`（及 `opener` 的祖先前缀，合法且可达时；模态内后台打开者因不可达被跳过）→ ④ 顶层模态内的首个合法停靠点 → ⑤ 窗口默认焦点位置 → ⑥ 窗口首个停靠点；都没有时清空焦点（`None`），不会留下指向失效目标的焦点。
- `clear_focus` 在存在顶层模态时拒绝（返回 `None`），避免指针点空白误清模态内必要焦点。`focus(id, cause)` 对未知目标返回 `FocusError::UnknownTarget`，对禁用/不可聚焦/inert 目标返回 `FocusError::Unavailable`。

### 2.4 focus-visible 与文本光标

- `FocusCause::{Pointer, Keyboard, AssistiveTech, Programmatic}`；`shows_focus_ring()` 只有 `Pointer` 为 false（指针聚焦不显示环，键盘/辅助技术/程序化显示）。`FocusChange.focus_visible` 与 `FocusModel::focus_visible()` 即该结果。已聚焦控件收到键盘输入（非 IME 消费）时 `note_key_input()` 把 `focus_visible` 提升为 true（对应 state.rs 的 `KeyInput`）。
- 同一目标以相同来源重复聚焦不产生事件；同目标换来源只更新 focus-visible（可能返回 `previous == current` 的变化）。
- `caret_visible()`：焦点目标是 `FocusRole::TextInput` 且启用时恒为 true——指针聚焦不显示环时仍保留可见光标（由状态层/绘制层决定光标形态）。`FocusSnapshot` 同时带 `focused/focus_visible/caret_visible/modal/inert`。
- 焦点环即时呈现、不做跨控件滑动：本模型不持有过渡，`focus_visible` 一变即成立；`motion` 的 `FocusRing` 在状态层已是立即。

### 2.5 键盘分发优先级与 IME

`KeyDispatcher::dispatch(&mut FocusModel, KeyEvent, &KeyEnvironment)` 的顺序：

1. `KeyEnvironment.ime == ImeDisposition::Consumed`：立即返回 `KeySource::Ime`，不移动焦点、不触发快捷键、不记录键盘输入（不改变 focus-visible）。`Composing` 表示正在组字但输入法未消费该键，继续正常分发（字符/编辑键进 `KeyCommand::TextInput`，非编辑的主修饰键组合可进快捷键）。
2. 最顶层浮层/模态局部键：Esc（无主修饰/Alt）——焦点所在最近浮层作用域（有 `opener` 的作用域链成员，含模态；没有时顶层模态）若允许 Esc 则产生 `KeyCommand::DismissOverlay { scope }`；不允许且是模态时仍由模态消费（`consumed=true`、无命令），不落后台；非模态不允许时继续下落。非模态浮层内 Tab：模型直接 `close_scope` 并发出 `DismissOverlay` 命令，然后按窗口正常 Tab 顺序从打开者之后/之前移动（listbox.md：Tab 离开浮层即关闭，不先回触发者再移动）。
3. Tab/Shift+Tab 焦点导航（`KeySource::Focus`；只认无 primary/alt 或仅 Shift 的 Tab）。
4. 焦点控件本地键：roving 组（方向键/Home/End/typeahead/Space/Enter 见 2.2）→ 非 roving 角色的激活键（见 2.6）→ 文本输入编辑键（`FocusRole::TextInput`：无主修饰/Alt 的字符、Space、Backspace/Delete、Enter、方向键、Home/End、PageUp/PageDown；主修饰键 A/C/V/X/Z/Y 与主修饰键 Backspace/Delete/方向键/Home/End；Tab/Esc 不归文本输入）→ `scrollable` 目标的方向键/Home/End/PageUp/PageDown → `KeyCommand::Scroll(ScrollCommand)`。
5. 祖先键盘上下文作用域：`push_context/pop_context` 的栈（后进先出、内层先命中）中按 `ShortcutScope::Scope(scope)` 解析快捷键。
6. 全局快捷键 `ShortcutScope::Global`。

- 已被某一层消费的键立即返回，不再冒泡；未消费的键以 `KeyOutcome { consumed: false, source: None }` 返回（`allows_default()` 为 true），可由运行时作为默认动作/命令。
- 模态打开时：后台上下文作用域与全局快捷键全部失效；只有顶层模态作用域链（`scope_chain` 含 `parent`）内的作用域快捷键仍有效（`top_modal` 作用域无需显式压栈即可命中）。
- 释放事件（`KeyPhase::Release`）只有 Space 参与激活（按下挂起、释放触发）；其他释放事件不消费（`unhandled`）。适配层可按需只分发按下，或同时分发。
- 重复键（`repeat=true`）：不重复触发 Enter/Space 激活/确认、不重复执行快捷键动作（仍消费该键/组合以避免回落成默认动作）；roving 方向键/Home/End 与文本输入导航允许重复（按住移动），typeahead 字符可重复累积。

### 2.6 角色激活键（`FocusRole`）

- `Button`/`Link`：Enter 按下立即激活（`repeat` 不重复）；Space 按下挂起（`consumed` 无命令）、释放且焦点仍在同一启用目标时产生 `Activate { target, key: Space }`；重复的 Space 按下不重新挂起。
- `CheckBox`/`Switch`/`RadioButton`：Space 按下挂起、释放产生 `Activate { key: Space }`；Enter 不绑定。
- `ListItem`/`MenuItem`/`Option`：Enter 按下立即 `Activate { Enter }`、Space 释放 `Activate { Space }`。
- `Tab`/`Other`：不绑定激活键。`TextInput`：编辑键走 `KeyCommand::TextInput(KeyEvent)`（默认不产生应用激活；Enter 的提交/换行差异由接线层按单行/多行决定）。
- 挂起激活在焦点变化、目标禁用/移除或再次分发时与当前焦点不一致则清除；旧目标的释放不会激活新目标。

### 2.7 快捷键注册与冲突检测

- `ShortcutRegistry` 以 `(ShortcutScope, KeyChord)` 为键（键与修饰键精确相等：`Ctrl+S` 不匹配 `Ctrl+Shift+S` 或单独 `s`）；同一动作重复注册幂等；同作用域同组合不同动作在注册时返回 `Err(ShortcutConflict { scope, chord, existing, requested })` 并追加到 `conflicts()`，该组合保留多个动作。
- 冲突组合在分发时（任何注册顺序）返回 `KeySource::Conflict`、`consumed=true`、无命令：不靠注册顺序选边，也不会回落成默认动作。更内层作用域注册同组合不视为冲突（上下文先命中）。
- 没有内置业务快捷键；模型只给 `KeyCommand::Shortcut { scope, action }`。默认不占用系统保留键是调用方约定（模型不拦截 Alt+F4/Win 等，因为适配层可能永远不把它们送进来）。

### 2.8 指针状态机

- 输入 `PointerEvent::{Move, Down, Up, Leave, WindowBlur, Cancel, CaptureLost}` 携带窗口 dp 位置与运行时解析好的 `Option<PointerHit>`；`PointerHit { target, accepts_pointer, focusable, style, draggable, activation }` 的 `target` 是 `PointerTargetId`（运行时把 `LaidOutBox::hit_test` 的最深/最后绘制节点经元素身份映射到它）。模型不另算命中盒。
- `valid_hit`：`accepts_pointer=false` 或样式 `Disabled` 按未命中处理（disabled 不可命中、不 hover/按下/请求焦点）。
- hover：只由命中决定，目标变化发 `HoverEnter/HoverLeave`；无捕获时 `Leave` 只清 hover；`WindowBlur` 清 hover 并取消事务；`invalidate_target`（禁用/卸载/移出命中树）清该目标的 hover 并取消其事务。pressed 与 hover 独立：`pressed()` 仅在捕获目标仍是当前 hover 时返回它；捕获中指针移到别的目标时 hover 跟随命中、`pressed()` 为 None、捕获仍是原目标。
- 按下有效的可交互目标：进入同一交互事务并取得指针捕获（`CaptureAcquired`），发 `Press`；命中 `focusable` 时发 `FocusRequest`（运行时以 `FocusCause::Pointer` 调 `FocusModel::focus`）。已有捕获时的再次按下被忽略（hover 仍跟随命中）；非捕获按键的释放被忽略。
- 移动：无捕获时只更新 hover；捕获中非拖拽目标不产生拖拽事件；`draggable` 目标在按下后移动距离 ≥ 阈值（`PointerOptions::drag_threshold`，默认 `DRAG_THRESHOLD_DEFAULT = 4.0` dp，非有限/负数按 0）时发 `DragStart`（记录 origin/position），之后每次移动发 `DragMove { origin, position, delta }`；离开控件/窗口后仍继续（捕获在原目标）。
- 释放（捕获按键）：发 `Release`；若已开始拖拽 → `DragEnd { cancelled: false }`（不产生 `Activate`）；否则若释放时仍在捕获目标内且 `activation=true`（命中可激活）→ `Activate`；否则取消（控件外释放取消激活）；最后发 `CaptureReleased` 并结束事务。捕获中重新进入原捕获目标时补发 `Press` 以恢复 pressed 视觉。
- 取消：`Cancel`/`CaptureLost`/`WindowBlur`/目标失效 → `CancelInteraction { target, button }`（清 pressed 视觉、不补发 `Activate`），若拖拽中则 `DragEnd { cancelled: true }`，再 `CaptureReleased`；`CaptureLost` 按取消处理。`Leave` 保留捕获与事务（窗口外 move/up 仍送原目标）。
- 指针样式：`PointerStyle::{Default, Clickable, TextInput, Drag, Disabled}`；拖拽中 `Drag`，否则取 hover 命中样式，无 hover 为 `Default`；变化发 `StyleChanged`。`PointerStyle` 是闭集结果，不直接给 GPUI cursor。
- 所有结果都是可查询状态（`hovered/pressed/captured/dragging/pointer_style/last_position`）+ `PointerOutcome.events`；不直接调用消息回调（运行时/状态层稍后映射）。

### 2.9 与 Box 命中测试的一致性

- 指针目标由运行时用 `LaidOutBox::hit_test`（最终布局矩形 + 有效裁剪）解析后填入 `PointerHit`；模型本身不读几何。`tests/focus_pointer_box.rs` 用真实主题布局（`repository_theme`）与 `Box::layout` 验证：重叠子项命中最后绘制/最深子项；根盒空白处命中根盒；根盒外无命中；圆角不缩命中（圆角外角仍命中）；阴影（`Box::elevation`）不参与命中（border box 外不命中）；margin 不属于命中区域；`clip(true)` 裁掉的溢出部分不命中子项而命中外层根盒，padding/border 环命中父项；把命中结果作为 `PointerHit` 交给 `PointerModel` 后 hover/pressed/activate 与这套解析同源，disabled 目标（`PointerHit::disabled`）不产生 hover/pressed。

## 3. 交付文件

- `gelv/ui/src/focus.rs`（新，约 3200 行含模块文档与单元测试）：全部模型类型与算法。
- `gelv/ui/src/lib.rs`：新增 `pub mod focus;` 与模块文档条目。
- `gelv/ui/tests/focus.rs`（13 测试）：Tab 逻辑顺序/非停靠点/禁用/不可聚焦、无焦点 Tab 首尾、focus-visible 来源/`note_key_input`/文本光标、roving FollowFocus（单选组）与 tab 单停靠点、roving OnConfirm + typeahead 规则、模态陷阱/inert/Tab 循环/Esc 关闭请求/归还、嵌套模态、Esc 禁用策略与模态屏蔽后台快捷键、禁用/移除/祖先/窗口默认/首停靠点回退、roving 成员丢失回退、非模态浮层归还与打开者失效回退、非模态浮层 Tab 关闭并继续、模态内拒绝清除焦点。
- `gelv/ui/tests/focus_keyboard.rs`（7 测试）：分发优先级（IME > 控件本地 > 上下文栈 > 全局）、IME Consumed/Composing 对编辑键与快捷键的影响、各角色 Enter/Space 激活/重复/焦点变化/禁用、文本输入编辑键集合与 Tab/全局快捷键关系、滚动上下文导航键优先、快捷键冲突与顺序无关/同动作幂等/上下文不冲突/重复执行抑制、模态屏蔽后台上下文与全局但保留模态作用域快捷键。
- `gelv/ui/tests/focus_pointer.rs`（6 测试）：hover/pressed/release 内外与拖出取消/重新进入恢复/释放激活、捕获跨 Leave/窗口外 move-up、Cancel/CaptureLost/WindowBlur 不补发激活、disabled/非交互命中忽略、hover 与 pressed 独立、拖拽阈值与 DragStart/Move/End/取消/阈值 0、样式与 `invalidate_target` 清理、事务中再次按下与非捕获按键释放忽略。
- `gelv/ui/tests/focus_pointer_box.rs`（2 测试）：与 `LaidOutBox::hit_test`/有效裁剪/圆角/margin/阴影/elevation 的一致性（见 2.9）。
- `gelv/ui/src/focus.rs` 内单元测试（6 测试）：`Modifiers` 主修饰键归一化与组合、`KeyEvent`/`KeyChord` 与 `ShortcutRegistry` 冲突/幂等、typeahead 匹配（当前项前缀保持/环绕/退回最后字符/跳过空白/大小写）、文本输入编辑键集合、滚动/roving 轴映射、默认选项与阈值清洗。
- `gelv/ui/tests/api_surface.rs`：`PUBLIC_FILES` 加入 `focus.rs`（长度 15）；导出快照（模块集合）加入 `focus`；不加入 `STYLE_SURFACE_FILES`（模型模块不是样式面构造器，签名白名单与全局签名检查继续生效）。
- `gelv/ui/README.md`：§1 已交付/未做、§3 模块地图与计划清单、§10 已知限制（新增焦点/键盘/指针条目并修正状态层/Box/未交付条目的措辞）、§11 公开 API 清单（`pub mod focus`）、§12 命令速查、新增 §15「焦点、键盘与指针模型（`focus`，平台无关）」（本任务期间 main 合入了 §14 图像资源核心，本任务章节与引用由 §14 重编号为 §15）。
- 本记录 `docs/notes/2026-12-27/2026-12-27-focus-model.md`。

## 4. 与其它子系统的接口（后续接线用）

- **状态层（`src/state.rs`，crate 私有）**：`FocusChange { previous, current, focus_visible, cause, reason }` → `InteractionEvent::FocusGained(source)`/`FocusLost`：`cause == Pointer` 映射指针来源，其余（Keyboard/AssistiveTech/Programmatic）映射键盘/辅助技术来源；`focus_visible` 对应 focus-visible；`note_key_input()` 对应 `KeyInput`。`PointerOutcome.events` 的 `HoverEnter/HoverLeave` → `PointerEnter/PointerLeave`、`Press` → `PointerPress`、`Release` → `PointerRelease`、`CancelInteraction` → `PointerCancel`、`Activate` → `Activate`；`invalidate_target` 对目标映射 `SetDisabled`/`Unmount`；`WindowBlur` → `WindowBlur`。焦点环颜色由状态层 `paint_state` 给，几何/绘制由焦点/绘制接线负责。
- **语义层（`src/semantics.rs`）**：`FocusSnapshot { focused, focus_visible, caret_visible, modal, inert }` → `TreeBuilder::focus(id)`（`FocusId` 与语义 `NodeId` 由运行时按同一稳定 key 对应；语义 id 不决定焦点身份）、节点 `States::focused`、模态节点 `States::modal`、`inert` 目标作为 `TreeBuilder::inert`/不可达子树；语义动作（Invoke/Toggle/Select/Focus/Dismiss）必须经与键盘/指针相同的命令路径（`KeyCommand`/`PointerEventOut`）落到组件回调，不另写一套逻辑。
- **动效层（`motion`）**：焦点环即时（`focus_visible` 一变即成立，无跨控件滑动）；状态层 `FocusRing` 过渡为立即；本模型不持有 `TransitionRuntime`。
- **文本输入（`src/text_input.rs` 的 `TextInputModel`）**：`KeyCommand::TextInput(KeyEvent)` 是编辑键落点：接线层把 `KeyEvent` 映射为 `EditCommand`（字符插入/删除/移动/选择/全选/复制/剪切/粘贴/撤销/重做）并送 `TextInputModel::apply`；IME 会话优先：适配层先问输入法，`ImeDisposition::Consumed` 时本模型立即返回 `KeySource::Ime`（不进入编辑/快捷键），`Composing` 表示输入法未消费、可继续；组字期间方向键/Enter/Esc 通常由输入法消费；失焦提交/取消组字由文本输入接线在焦点变化时调用 `blur(commit_preedit)`。本模型不直接读写 `TextInputModel`。
- **滚动（`ScrollState`，后续任务）**：`KeyCommand::Scroll(ScrollCommand::{LineUp, LineDown, LineLeft, LineRight, PageUp, PageDown, Home, End})` 仅在焦点目标声明 `scrollable(true)` 且键未被 roving/文本输入/激活消费时产生（方向键/Home/End/PageUp/PageDown 优先由焦点控件处理，不同时滚两个父容器）；`PointerHit` 由同一份 `LaidOutBox::hit_test` 解析（滚动条 thumb 设 `draggable=true, activation=false`，用 `DragStart/DragMove/DragEnd` 驱动滚动）。焦点/活动项变化后的「最小必要滚入视野」由滚动接线在 `FocusChange`/roving 移动时调用（本模型不滚动）。
- **运行时（`Element<M>`/挂载树）**：每个窗口持有自己的 `FocusModel`/`KeyDispatcher`/`PointerModel`；重建时按创建/对齐后的身份（`FocusId`/`ScopeId`/`PointerTargetId`）调 `register_target`/`register_scope`（roving 组）/`open_scope`（浮层）/`close_scope`（关闭）；`KeyCommand::{Activate, RovingSelect, RovingConfirm, DismissOverlay, Shortcut, TextInput, Scroll}` 与 `PointerOutcome` 的 `Activate/FocusRequest/Drag*` 是映射到组件回调/消息的唯一入口（一次用户动作至多一条命令；键盘、指针、语义动作共用）。
- **适配层（`adapter`/`contract`，未改）**：把 GPUI 键盘/指针/IME 事件归一化为 `KeyEvent`（主修饰键→`Modifiers::PRIMARY`、`repeat`、`phase`、适配层已按 IME 结果给 `ImeDisposition`）与 `PointerEvent`（窗口 dp 坐标、按钮、命中）；`LaidOutBox::hit_test` 的命中节点经运行时身份映射为 `PointerHit`（disabled 目标不进入命中，或映射为 `PointerHit::disabled`）；焦点环由适配层/绘制在窗口级焦点层绘制（不被滚动/圆角裁剪吞掉，形状取控件圆角 token，颜色取状态层 `focus_ring`）；窗口失焦发 `WindowBlur`/`KeyEnvironment` 重置。
- **组件原语（`Pressable`/`FocusScope`/`TextInput`，后续任务）**：组件声明角色（`FocusRole`）、可聚焦/停靠点、roving 配置、模态 `trap`、`opener`/`initial`、指针样式角色与 `draggable/activation`；`Pressable` 的 `InteractionState` 由状态层/运行时从本模型输入驱动。

## 5. 测试与检查结果

在 worktree 根目录、Rust 1.101.0 下执行。最终结果取自第三次 `git rebase main` 之后的树：分支线性落在 main `2f9a4a6`（task/m4-image 合入后的 main）上，无 merge 节点。

- 分支历史整理（按新规只 rebase、不 merge main）：恢复后第一次 `git rebase main`（落到 `3ba563d`）：只 `lib.rs` 冲突（main 的 `semantics`/`text_input` 模块文档条目 vs `focus` 条目），保留并加 `pub mod focus;`。提交后 main 前进到 `f1e0757`（合入 task/m4-element），第二次 `git rebase main`：冲突为 `lib.rs`（`pub mod element;` vs `pub mod focus;`，保留两者）、`README.md`（3 处：§1 还没做、§3 计划清单、§10 限制——以 main 文案为底叠加 focus 条目与措辞）、`tests/api_surface.rs`（`expected_modules` 的 `element` 与 `focus` 保留两者）；`PUBLIC_FILES` 被自动合并为 16 项而长度仍是 15，改为 `[&str; 16]`。随后 main 再前进到 `2f9a4a6`（合入 task/m4-image），第三次 `git rebase main`：冲突为 `README.md` 5 处（开头简介、§1 还没做、§3 计划清单、§10 限制、末尾章节——main 新增 §14 图像资源核心，本任务章节与引用由 §14 重编号为 §15；以 main 文案为底叠加 focus 条目/措辞并保留 image 内容）、`tests/api_surface.rs` 的 `PUBLIC_FILES` 长度再次被自动合成为旧值（image 任务 +1），保留 `[&str; 17]`。最终分支：`6f259bc`（原检查点内容）、`5238d55`（指针测试）、`31e8c33`（模型/守卫/README/记录）、`765684e`（PUBLIC_FILES 长度 17 与记录修正）、后续仅记录修正提交；`git log --merges main..HEAD` 为空，无 merge 节点。
- `cargo fmt --all -- --check` → 退出码 0。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` → 退出码 0、无警告（在最终 rebase 后重跑）。本任务仅对 `focus.rs` 加了模块级 allow：既有 `too_many_lines`/`module_name_repetitions`/`must_use_candidate`/`return_self_not_must_use`/`missing_errors_doc`/`missing_panics_doc`/`struct_excessive_bools`/`similar_names`/`doc_markdown`，以及为保持设计规则逐条可读而保留的 `collapsible_if`（21 处）、`question_mark`、`manual_contains`、`map_unwrap_or`、`match_same_arms`、`option_as_ref_cloned`、`semicolon_if_nothing_returned`、`assigning_clones`、`assert_is_empty`；测试文件 `tests/focus*.rs` 顶部加 `doc_markdown`/`assert_is_empty`/`float_cmp`/`too_many_lines`/`items_after_statements`/`borrow_as_ptr` 等显式 allow（与既有测试做法一致）。没有改动其他模块去绕过 lint。
- `cargo test --workspace --locked` → 退出码 0，全部通过（main `2f9a4a6` + 本分支）：gelv-ui lib 121（含 `focus::tests` 6 个单元测试）、api_surface 11、element 6、focus 13、focus_keyboard 7、focus_pointer 6、focus_pointer_box 2、image_geometry 3、image_runtime 10、image_source 8、compile_fail 1（trybuild 全部样例）、box_core 10、color_blending 1、elevation 2、input_script 1、metrics_scale 5、motion 14、public_api 4、screenshots 2、semantics 19、semantics_snapshot 5、text_draw 1、text_errors 1、text_input 9、text_input_history 10、text_input_ime 10、text_input_properties 3、text_shape 2、typography 13、typography_layout 13；doc-tests gelv-ui 5、gelv-theme 2、gelv-token 1；gelv-token / gelv-theme 既有套件全部通过。
- `cargo deny check` → `advisories ok, bans ok, licenses ok, sources ok`，退出码 0；本任务未新增依赖（`Cargo.lock` 无改动）。
- 本任务测试单跑：`cargo test -p gelv-ui --test focus --test focus_keyboard --test focus_pointer --test focus_pointer_box` → 13 + 7 + 6 + 2 通过；`cargo test -p gelv-ui --lib focus` → 15 通过（其中 `focus::tests` 6 个，其余为 state 模块名含 focus 的既有测试）；`cargo test -p gelv-ui --test api_surface` → 11 通过（含 element 任务新增守卫；focus 模块纳入导出快照、公共文件与公共代码扫描）。

## 6. 残余风险、未验证项与集成余项

- **GPUI 接线/真实窗口未验证**：本切片是纯模型，未接 GPUI 事件循环、未做真实键盘/指针/IME/焦点/焦点环冒烟与截图/几何回归；真实窗口的修饰键归一化（Cmd/Ctrl）、死键/布局字符、指针捕获（SetCapture）与焦点环绘制由接线任务覆盖。焦点环不被滚动/圆角裁剪吞掉这一点需要真实窗口截图验收。
- **非模态浮层 Tab 语义**：v0 以 listbox/menu 约定统一处理——Tab/Shift+Tab 关闭非模态浮层并从打开者继续窗口 Tab 顺序；任意内容的 Popover 内部 Tab 遍历（焦点只在它自身与外部正常移动）需要浮层/组件任务细化（可用独立的非浮层容器或给 `FocusScope` 增加策略表达）。
- **typeahead 大小写**：用 `to_lowercase` 逐字符映射（Unicode 大小写映射），不是完整 Unicode case folding（例如 ß/SS 等特殊情况）；设计允许「忽略大小写（Unicode 大小写折叠）」，当前对常见拉丁/中文标签足够，后续可换完整折叠实现。字符键的 `Character(char)` 由适配层按当前布局与 Shift 给出；不覆盖死键/IME 组合文本。
- **指针事务限制**：一次只处理一个按下事务/一个捕获按键（多键同时按住不建模）；捕获期间 hover 仍跟随实际命中（拖动经过的其他目标会收到 Hover 事件；若要拖动时抑制 hover，由状态层/运行时按 `dragging()` 过滤）；不建模多指触控/平板手势。
- **禁用与命中的分工**：`LaidOutBox` 没有 disabled 属性，运行时在把命中节点映射为 `PointerHit` 时要排除 disabled 目标（或传 `PointerHit::disabled`）；指针捕获跨出窗口后的坐标与平台事件送达依赖适配层的鼠标捕获。
- **回退语义**：目标丢失/禁用时的回退顺序（roving 入口 → 最近祖先 → 打开者 → 顶层模态首项 → 窗口默认 → 首个停靠点）在模型文档与测试中固定；运行时若未声明 `parent`（可聚焦祖先）或 `window_default`，回退可能更快落到首个停靠点。非模态浮层打开作用域时焦点进入初始项且 `focus_visible=true`（即使是点击触发）；指针打开浮层时是否显示环由接线任务按组件规则决定（可随后用 `FocusCause::Pointer` 重新聚焦或由组件状态层覆盖）。
- **快捷键**：只做精确键组合匹配（不处理长短按/组合序列/作用域优先级以外的平台差异）；系统保留键不拦截（由适配层不发送）；冲突只在注册时返回 `ShortcutConflict` 并记录，调试输出由运行时/适配层负责。
- **与 design 文档**：实现未发现需要修正的设计冲突；非模态浮层 Tab 的 v0 简化（见上）若 lead 希望更完整的 Popover 语义，可后续在 focus/overlay 接线任务里加策略字段并在 design 文档补条款。
- **分支历史**：任务中途曾按旧规则 `git merge main` 产生 `Merge branch 'main'` 节点；恢复后按新规 `git rebase main`（不 merge）整理为线性分支（最终 `6f259bc` 原检查点 + `5238d55` 指针测试 + `31e8c33` 模型/守卫/README/记录 + `765684e` 与后续修正提交），经三次 rebase 到 main `2f9a4a6`，不再 merge main；最终由 lead 审查后用 `git merge --no-ff` 合入 main 并清理 worktree、保留分支。
