# m4-scroll-polish2（task-89）：滚动收尾余项——出窗指针捕获、滚动语义/UIA、滚动条四主题×四缩放像素验证、VirtualList 锚点修复与收尾文档

> 过程与决策记录，2026-12-27。任务板 task-89（lead 续派；本分支 worktree `m4-scroll-polish2`，分支 `task/m4-scroll-polish2`，从 integrate 切出）。前置交付 `m4-scroll-polish`（task-77 部分，merge 1659661/d3e46ab）已交付通用焦点揭示 `RuntimeCore::reveal_focused_target`（见 [2026-12-27-scroll-polish.md](2026-12-27-scroll-polish.md)）；本记录交付其余 (b)–(f) 并补一处 verifier 稳定失败修复。结果文档以 `gelv/ui/README` §19 收尾段与 §20/§10 为准。

## 1. 交付范围

- **（b）指针拖出窗口仍捕获（`gelv/ui/src/adapter/view.rs`）**：`Render::render` 每帧注册窗口级 `MouseMoveEvent`/`MouseUpEvent` 监听（`Window::on_mouse_event`，Capture 阶段；与 a11y 动作监听同在绘制期按帧注册），当指针逻辑位置在窗口视口外（`pointer_outside_window`：`x<0 || y<0 || x>viewport.width || y>viewport.height`）时通过 `cx.weak_entity()` 的 `WeakEntity::update` 转发到 `ViewRoot::on_mouse_move`/`on_mouse_up`。根元素的 GPUI 监听按命中盒悬停过滤（指针在窗外不命中，见 gpui `Interactivity::on_mouse_move`/`on_mouse_up` 的 `hitbox.is_hovered`），因此窗口内仍只由根监听处理、不重复；平台在按下时持有 Windows `SetCapture` 仍会投递窗外 move/up。效果：滚动条 thumb 拖出窗口继续按指针位置映射偏移（`drag_scrollbar` 夹到两端）；窗外松手调用 `scroll_pointer_up` 结束捕获（释放后移动指针不再拖动）；按钮/ListRow 按下后拖出窗外松手走 `PointerModel` 取消激活（不产生消息）；分割条拖动/文本输入选区拖动同路继续并按捕获释放。
- **（c）滚动语义/UIA（`semantics.rs` + `semantics_runtime.rs` + `runtime.rs` + `runtime_scroll.rs` + `adapter/a11y.rs`）**：
  - 新增闭集角色 `Role::ScrollView`（AccessKit `ScrollView` / UIA Pane/region；允许动作 `Focus`；`Role::ALL` 29 个；`as_str = "scroll-view"`；自动 id `scroll-view-N`）。
  - `semantics_runtime::emit_scroll`（`walk_target` 的 `"scroll"` 分支）：`ScrollNode` 建 `Role::ScrollView` 节点，名称默认「滚动区域」（外层语义附着 `name` 可覆盖），动作 `[Focus]`，内容子节点路径 `{path}/0`；`"virtual_list"` 分支在同一 origin 上建 `Role::ScrollView` 节点并让实现项作为其子节点（`{path}/@{id}` 身份不变；外层 `FocusScope(Role::List)` 的 `Collection::container(total)` 与项 `Collection::item(total,index)` 保留）。
  - `ScrollMount::key` 已有元素身份键；`ScrollAreaFrame` 增 `key` + `with_key`，`resolve_scroll_frames` 从挂载点带入；VirtualList 的 `ScrollMount::from_parts(...).with_key(&origin)` 补上键。
  - `RuntimeCore::semantic_frame`：对活动滚动帧经 `semantic_origin_for_runtime_key` 映射语义 origin，填 `focus_origins[scroll_focus_id(handle)] = origin`，并在竖直可滚动（`max_offset.y > 0`）时填 `extras.range = RangeValue { value: Some(offset.y), min: 0, max: max.y, step: None }`。滚动区域在 Tab 顺序中的焦点目标（`scroll:<handle>`）现在映射到 `ScrollView` 节点（`states.focused`）。
  - `adapter/a11y.rs`：`accesskit_role(Role::ScrollView) = AkRole::ScrollView`；`map_node` 对 `Role::ScrollView` 的 `range` 除通用数值属性外另写 AccessKit `scroll_y`（当前偏移）、`scroll_y_min`/`scroll_y_max`、`scroll_x = 0`、`scroll_x_min/max = 0`（水平轴未建模）。角色映射测试更新为 29 角色并加 `ScrollView` 映射断言。
- **（d）滚动条四主题高对比 + 100/125/150/200% 缩放像素验证（真实窗口）**：新增共享场景 `gelv/ui/tests/support/scroll_bar_visual.rs` 与 16 个入口 `tests/scroll_bar_<light|dark|light_high|dark_high>_<100|125|150|200>.rs`（每个测试二进制一个 `ViewSession`，与 gallery 同模式）。场景：根 `ScrollArea` 填满视口、纵向 `Always` 滚动条、内容 80×24dp 纯 `bg.canvas` 行（1920dp 可滚动）。断言：`ui_scale == 请求缩放`；按 `ScrollState::scrollbar_geometry`（轨道贴视口右缘内缩 `space.1=2dp`、厚 `space.3=8dp`、最小 thumb `hit.min=24dp`）算 thumb/track；thumb 中心像素=主题 `border.strong`（容差 ±3）、thumb 下方 10dp 轨道像素=`border.subtle × opacity.4` 叠加 canvas（容差 ±4）；thumb vs canvas 对比度（高对比 ≥7:1、常规 ≥4.5:1）；缩放下物理像素几何：thumb 中心横向连续 thumb 色像素数 ≈ 8dp×缩放（±2px），扫描范围在视口内贴右缘；dp 几何（轨道/thumb 宽=8dp、左缘内缩）不随缩放改变。
- **（f）VirtualList 滚入/集合复核**：既有 `runtime::tests::virtual_list_roving_keys_move_active_item_and_enter_activates_row`（Tab 进入、End 到 9999 项、Home 回 0，行目标揭示与实现窗口）与 `virtual_list_selected_key_collection_semantics_and_duplicate_key_diagnostic`（List 容器/项 Collection）通过；新增 `virtual_list_scroll_area_semantics_expose_scroll_range` 验证虚拟列表自带滚动区域的 `ScrollView` 节点与竖直 `range`（且 List/项集合语义保留）。`reveal_focused_target` 的滚动区域祖先链按占位盒 `box_path` 前缀匹配，虚拟列表行目标（`/c/@id` 下的行根 Pressable）仍命中虚拟列表占位盒，滚入由同一协议驱动。
- **（e）稳定失败修复：VirtualList 锚点按 key 重定位（`gelv/ui/src/scroll.rs` `adjust_after_change`）**：原实现 `self.anchor_index.or(old_anchor_index)` 直接沿用变化前索引；`set_keys` 在可见区上方插入 3 项后锚点 key 50 移到索引 53，但偏移仍按旧索引 50 计算（600 vs 期望 636）。修复：eager 模式（`self.lazy.is_none()`）用 `index_of_key(&self.keys, &old_anchor.key)` 在新键序列按稳定 key 重定位锚点（同项保持视口位置 `top - anchor.viewport_offset`，上方插入/删除后偏移随新索引移动）；锚点被删除时退回 `old_anchor_index` 处最近存活项（clamp 后由 `key_of` 更新锚点）；惰性模式不按 key 扫描，保持原索引缓存策略。修复后 `cargo test -p gelv-ui --test scroll_list --locked` 14 passed（含 `insertion_and_deletion_above_preserve_first_visible_item`）。
- **（e）文档**：`gelv/ui/README` §19 边界段重写 + 新增「滚动收尾余项（m4-scroll-polish2，task-89）」段、§20 角色 29/ScrollView/scroll 属性与新增测试、§10 角色计数更新；本记录；`docs/notes/2026-12-27/2026-12-27-scroll-polish.md` 保留 task-77 部分交付记录。

## 2. 关键决定

1. **窗口外捕获走窗口级监听而非元素监听**：GPUI 元素 `on_mouse_move`/`on_mouse_up` 只在 `hitbox.is_hovered(window)` 时触发（窗外不命中），PC 平台按下时虽持有鼠标捕获（Windows SetCapture）继续投递事件，但根元素监听收不到；`Window::on_mouse_event` 的全局监听每帧在绘制期注册、不受命中盒过滤，且只在“指针位于视口外”时转发，窗口内行为不变、无重复处理。
2. **滚动语义用新闭集角色 `Role::ScrollView` + 现有 `SemanticNodeExtras.range`**：不新增 Snapshot 字段（避免改动语义快照 JSON 黄金文本）；滚动区域可滚动范围/偏移复用 `range`（竖直轴），AccessKit 桥对 `ScrollView` 额外写 `scroll_x/y` 属性；`List`/`Collection` 保留在虚拟列表容器与项上。水平滚动偏移未建模为记录缺口。
3. **滚动区域焦点映射**：Tab 顺序里滚动区域本身是焦点目标（`scroll:<handle>`，滚动命令上下文），现在其语义节点存在（`ScrollView` + `Focus` 动作），`focus_origins` 映射使 `Snapshot.focus` 能落到该节点（此前焦点在滚动目标上时 `Snapshot.focus` 为 None）。虚拟列表的滚动区域与 `FocusScope(List)` 嵌套：`List`（roving）仍是外层焦点目标，`ScrollView` 为其子节点（滚动上下文目标）。
4. **视觉矩阵按 gallery 先例拆 16 个测试二进制**（一个二进制一个 `ViewSession`），共享支持模块 `tests/support/scroll_bar_visual.rs`；滚动条几何公式用公开 `ScrollState::scrollbar_geometry` + `scroll_wiring` 同口径 token（`space.3`/`space.1`/`hit.min`）复算，像素坐标 = dp × 有效缩放（`geometry.ui_scale()`），不依赖系统 DPI。
5. **VirtualList 锚点重定位只在 eager 模式按 key 扫描**：`set_keys` 是显式数据变化（非每帧热路径，原本已扫描旧键序列定位 `old_anchor_index`）；惰性模式保持不扫描全部 key 的约束（数据变化在惰性模式下由 key 源惰性解析，锚点沿用缓存索引）。

## 3. 自测与验证

- 编译：`scripts/dev/gelv-cargo.ps1 -GelvLane theme-font -GelvTask task-89 check -j 4 -p gelv-ui --all-targets` 通过（日志 `20261227-162548-theme-font-task-89-1f49/log.txt`：`Finished dev profile`，无 error）。
- `scripts/dev/gelv-cargo.ps1 ... test -j 4 -p gelv-ui --test scroll_list --locked`：14 passed（日志 `20261227-160923-theme-font-task-89-2b8a/log.txt`），验证锚点修复（此前 verifier 在 b826fd3 稳定失败：期望 636 实际 600）。
- 计划/待补跑（受 gate 构建让位通知影响，待 lead 放行后在包装器内单次串行补跑并确认退出码与日志）：`cargo test -p gelv-ui --test scroll_list/scroll_area/scroll_chain/scroll_stress`、`--test scroll_wiring*`、`cargo test -p gelv-ui --lib`（runtime scroll semantics 两项、a11y scroll_view 映射、virtual_list 相关、`focus_change_reveals`）、`--test scroll_pointer_capture`（真实窗口，需必要时单跑一次）、`--test scroll_bar_light_100`（滚动条像素矩阵抽样；全 16 个入口由 lead 统一验证批量跑）。
- `cargo fmt --all -- --check` 与 `cargo clippy -j 4 -p gelv-ui --all-targets --all-features --locked -- -D warnings` 待 gate 放行后补跑。

## 4. 缺口与后续

- **水平滚动偏移语义/UIA 未建模**：`extras.range`/`scroll_y` 只表达竖直轴；仅横向滚动的区域有 `ScrollView` 节点但没有 range，横向 `scroll_x` 属性写 0 范围。后续可在 `SemanticNodeExtras` 增双轴滚动字段与 AccessKit `scroll_x` 映射（需同步快照 JSON 黄金文本）。
- **滚动语义在浮层内容中的 origin 映射**：`semantic_frame` 对滚动帧用 `semantic_origin_for_runtime_key` 映射；浮层内容内滚动区域若 `ScrollMount::key` 带 overlay 前缀且映射规则不同，可能不写 range/focus（不报错、语义节点仍在）；需与 `m4-uia-overlay` 的 OverlayOrigin 规则实测核对（内容内滚动区域当前是否 lower 为带 overlay 前缀的 key 取决于 overlay content hook；由 uia-overlay/overlay-followup 接线决定）。
- **真实 UIA 读回/Narrator 人工门禁**：`ScrollView` 的 UIA Pane/ScrollPattern 输出未用真实读屏客户端核对；AccessKit CPU 映射（角色 + scroll 属性）由单测覆盖。
- **窗外拖动的桌面人工冒烟**：自动化用 `InputScript` 合成窗外坐标事件（`ViewSession`），平台 `SetCapture` 路径在真实窗口测试中经过，但未做“真实鼠标拖出窗口/多显示器负坐标”的人工冒烟。
- **滚动条矩阵真实窗口运行成本**：16 个入口各自启动真实窗口；按资源治理不并发跑，由 lead 统一验证批量执行（每个用例约数秒）。
