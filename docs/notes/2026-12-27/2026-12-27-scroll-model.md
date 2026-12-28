# M4 滚动与虚拟化纯模型：决定与接口

> 过程记录，2026-12-27。任务板 task-40（Timeline tree-d6410adbbe657be9 / m4-scroll）；分支 task/m4-scroll，worktree D:/Project/Liyunian-worktrees/m4-scroll，从 main dd639a2 切出（含 text-input 内核、typography、semantics、component-runtime、elevation、state、image）。
> 关联设计：[scrolling.md](../../design/liyunian-gelv/scrolling.md)、[box-model.md](../../design/liyunian-gelv/box-model.md)、[focus-keyboard.md](../../design/liyunian-gelv/focus-keyboard.md)、[motion.md](../../design/liyunian-gelv/motion.md)、[accessibility.md](../../design/liyunian-gelv/accessibility.md)、[component-api.md](../../design/liyunian-gelv/component-api.md)、[component-runtime.md](../../design/liyunian-gelv/component-runtime.md)；组件 API 契约 [2026-12-26-component-api-contract.md](../2026-12-26/2026-12-26-component-api-contract.md) §4/§6。
> 交付范围：roadmap M4 第 10 步「滚动与虚拟化」的平台无关纯模型与公开句柄；不做 GPUI 绘制/事件接线、不做 ScrollArea/VirtualList 组件壳、不做 Element 节点（由运行时/布局/组件任务后续接）。

## 1. 结论与范围

- 新模块 `gelv/ui/src/scroll.rs`（公开 `pub mod scroll`；根重导出六个契约类型 `ScrollState`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`VirtualItemHeight`、`VirtualListState`）。其余辅助类型放在 `scroll::` 模块路径下（§3）。不依赖 GPUI、不读字体/主题文件（只有 `set_item_height` 经 `Theme` 快照把 `Token<Length>` 解析为 dp）；未改 `adapter`/`contract`/`paint`/`box_model`/`typography`/`color`/`state`/`elevation`/`semantics`；未改根清单与设计文档。
- 契约形状按 §4 实现：`ScrollState`（`Clone`、内部可变共享句柄；`new`/`offset`/`scroll_to`/`scroll_to_top`/`scroll_to_bottom`）、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`VirtualItemHeight::{Fixed, Estimated}`（`const fn fixed/estimated`，`Token<Length>`）、`VirtualListState<K>`（`Clone`；`new`/`scroll_state`/`offset`/`scroll_to_key`/`scroll_to_index`；`K: Clone + Eq + 'static`）。新增公开入口写进 README §11 与 `tests/api_surface.rs` 导出快照（公开模块 12、`PUBLIC_FILES` 15、根重导出新增两行 `scroll`；`STYLE_SURFACE_FILES` 仍为 `box_model.rs` + `typography.rs`——`scroll.rs` 不是样式面构造器模块，`VirtualItemHeight` 的 `Token<Length>` 由全局裸值类型扫描覆盖）。
- 未新增依赖：`gelv/ui/Cargo.toml` 与 `Cargo.lock` 未改。

## 2. 状态与句柄模型（ScrollState）

- `Arc<Mutex<ScrollInner>>`：克隆共享同一份偏移/视口/内容/最大范围/轴/目标/动画/锁定/链参与/滚动条状态；无全局状态；互斥锁中毒时取回内部值（临界区不会留下半改状态）。
- 位置与尺寸都是 dp。偏移始终夹在 `[0, max]`，`max = (content − viewport).max(0)` 按轴计算，非活动轴恒为 0；NaN 偏移按 0，非有限或负的尺寸按 0；内容/视口/轴变化走 `reconcile_bounds` 统一收敛（夹取偏移与目标、重新夹取或结束进行中的动画）。
- `target()`：有程序化动画时是动画终点，否则等于当前偏移。程序化滚动（`scroll_to`/`scroll_to_top`/`scroll_to_bottom`/`scroll_to_animated`/`scroll_rect_into_view`/绝对命令）与用户滚动（`scroll_by`/`scroll_chain`/`scroll_by_key`/滚动条按下与拖动）都只走内部同一组偏移更新助手（`scroll_to_inner`/`scroll_by_inner`），没有第二份偏移。
- 锁语义：`scroll_locked` 只阻止**用户发起**的滚动（`scroll_by`/滚动链/键盘/滚动条按下与拖动）；程序化滚动（含焦点滚入与虚拟列表按 key/index 定位）不受锁影响。
- 链参与：`chain_enabled = false` 时被 `scroll_chain`/`scroll_by_key` 跳过；直接 `scroll_by` 仍可用（锁定仍阻止直接 `scroll_by`）。这是原语选项，页面不能私自改链。
- 轴独立：每轴分别夹取；不活动轴的分量原样作为 leftover 返回；滚动链逐层传递剩余量，不反弹；空链返回原 delta。
- 键盘：`ScrollKey`（Arrow*/PageUp/PageDown/Home/End）→ `ScrollCommand`；`scroll_by_key(states, key, line_step)` 从 `states[0]`（最近滚动祖先）到外层找**第一个**能真正改变偏移的容器（在副本上试算）并只让它消费一次；已到边界、轴不活动、锁定或不参与链的容器被跳过；一次按键不会同时滚两个父容器。方向键/Home/End 是否先由焦点控件消费由焦点子系统决定（focus-keyboard.md §3），只有未被消费的键才交给本函数。
- 焦点滚入：`scroll_rect_into_view(content_rect)` 以内容坐标矩形求最小必要滚动（只露出对应边缘、已完全可见不滚、不居中；比视口大的矩形只露顶部/左缘）；非有限矩形忽略。程序化定位，打断动画，不受锁影响。
- 统一命令：`ScrollCommand::{By, To, ToTop, ToBottom, LineUp/Down/Left/Right, PageUp, PageDown, Home, End}`；`apply_command(command, line_step) -> ScrollCommandOutcome { changed, leftover }`；`By`/`Line*`/`Page*` 是相对量（`line_step` 清洗为非负有限；Page = 视口高度），`To*`/`Home`/`End` 是绝对量（纵向首尾，保留横向偏移；leftover 为 `(0, 0)`）；锁定/边界/轴不活动时 `changed = false`。
- 程序化动画（可选 ScrollTo）：`scroll_to_animated(target, tokens, reduced_motion, now)`——距离 = 主轴最大位移；时长 = `fast + (deliberate − fast) × min(距离 / SCROLL_TO_FULL_DISTANCE(480dp), 1)`（短距离从 `fast` 起步，480dp 及以上用 `deliberate` 上界）；缓动取 `StandardTransition::ScrollTo` 的 `standard` 角色（真实主题 deliberate = 320ms、fast = 90ms）。减少动态效果、时长 0 或目标等于当前 → 立即完成并返回 `false`。`advance(now)` 每帧推进（注入时钟）：progress = elapsed / duration，eased = 曲线采样，到达/超过终点落到目标并结束；时钟倒退按进度 0；无动画返回 `false`。新的 `scroll_to_animated` 从当前偏移续接（打断旧动画、不跳回起点）；`scroll_to`/`scroll_rect_into_view`/`scroll_by`/滚动条按下均打断动画；`cancel_scroll_animation` 停在当前位置。未持有 `TransitionRuntime`：时长与曲线直接来自 `TransitionTokens`（与 motion 运行时同一 token 源），由调用方用注入时钟调用 `advance`。

## 3. 滚动条纯模型

- overlay：`scrollbar_geometry(orientation, track, min_thumb_length)` 由调用方给定轨道矩形（通常贴视口右/下缘、不占内容布局）与最小可拖长度算轨道/thumb 命中矩形；不可滚动轴（`max <= 0`）或轨道主长度 `<= 0` → `None`；`thumb_len = clamp(track_len × viewport/(viewport+max), min_thumb, track_len)`；thumb 起点 = 轨道起点 + `offset/max × (track_len − thumb_len)`。显隐、活动与拖动不改变视口/内容/最大范围（拖动只映射偏移），因此不改内容宽度；颜色/粗细/圆角/高对比/缩放由 token 与布局/绘制层负责。
- `ScrollBarGeometry { orientation, track, thumb, track_length, thumb_length, min_thumb_length }`；`hit_test(point)` 先 thumb 后轨道，否则 `None`。
- 按下：`scrollbar_press(geometry, point)` → `ScrollBarPressOutcome::{ThumbDragStarted, TrackPage{changed}, Outside, Ignored}`。thumb → 开始拖动（记录抓取点、轴、轨道与 thumb 长度；打断动画；本次按下不滚动）；轨道 → 按一页（视口主长度；视口为 0 时用 max）朝按下点方向 `scroll_by`（用户路径，到边界夹住）；锁定 → `Ignored`；轨道外 → `Outside`。`consumes_pointer()` 对非 `Outside` 结果为真——指针接线层不得把滚动条上的按下传给内容选择/文本选中。
- 拖动：`scrollbar_drag_to(point)` 按按下时的抓取点把指针位置线性映射到该轴偏移（夹 `0..max`）；指针离开轨道继续（夹到端点）；只改拖动的轴；锁定时不移动（拖动状态保留）；`scrollbar_release()` 释放（返回之前是否在拖）；`is_dragging_scrollbar()`。指针捕获本身由指针子系统按此状态设置/释放。
- 自动显隐：`set_scrollbar_visibility(Auto 默认/Always/Hidden)`；`Hidden` 只隐藏视觉，仍可滚轮/键盘/程序化滚动。`scrollbar_presence(now, tokens, reduced_motion) -> ScrollBarPresence { visible, opacity, fading }`：`Always` 恒显示；`Hidden` 恒隐藏；`Auto` 在拖动中或指针靠近时完全显示，否则从最后一次活动起空闲 `SCROLLBAR_IDLE_DELAY`（1000ms，非动效 token，滚动子系统自定并在此记录）后按 `StandardTransition::ScrollbarFade`（`fast` + `exit`，真实主题 90ms）淡出（progress → exit 曲线，`opacity = 1 − eased`）；减少动态效果下淡出时长按 0（空闲后立即隐藏）；没有活动记录 → 隐藏；时钟倒退按空闲 0。滚动输入本身不带时间：接线层在每次滚动输入或观察到偏移变化时调用 `note_scrollbar_activity(now)`，指针靠近/离开用 `set_scrollbar_pointer_near(near, now)`（两者都重置空闲计时）；拖动期间恒显示，松开后接线层记一次活动（否则按上次活动计空闲）。presence 是纯查询、不改状态、不持有计时器；只在显示/淡出期间按剩余时间请求帧。

## 4. 滚动锚定与贴底（虚拟列表）

- 锚点 `VirtualAnchor<K> { key, viewport_offset }`：当前第一个可见项的稳定 key 与它顶部相对视口顶边的偏移（dp）。用户滚动/页面程序化滚动/外部动画完成后按当前位置重取。
- 可见区域上方插入/删除/高度变化（实测回填、失效重测、高度配置变化、`set_keys`）时：偏移 = `top(锚点索引) − viewport_offset`（夹 `0..max`），锚点项的屏幕位置不变；锚点被删除时改选旧锚点位置最近的存活项（同下标的新项，越界取最后一项），不跳到顶部；列表清空 → 锚点 `None`、偏移归 0；首次有内容（之前锚点 `None`）不调整偏移（不会把新列表当贴底）。
- 贴底：偏移在底部容差 `STICK_TO_BOTTOM_TOLERANCE`（0.5dp）内且内容本来可滚动（`max.y > 0`）视为贴底；`set_keys`（追加或任意数据变化）与实测回填（`stick_ok = true`）继续保持贴底（`offset.y = 新 max.y`）；用户已向上阅读（超过容差）时不拉到底、改按锚点保持阅读位置。初始在顶部（即使内容未溢出）追加不会被拉到底。样式/失效类变化（`set_item_height`、`invalidate_measured_heights`）不贴底、只按锚点保持。
- 锚定暂停：`anchoring_enabled = false`（接线层可在用户主动滚动期间关闭）、正在拖动滚动条（共享 `ScrollState::is_dragging_scrollbar`）、外部程序化动画进行中（`is_animating`）时，内容/高度变化只刷新边界与夹取，不按锚点补偿也不贴底；锚点按当前位置重取。
- 外部滚动：`VirtualListState` 每次操作前 `observe_external`：共享 `ScrollState` 的偏移被外部（用户/页面）改变时取消未完成的待修正请求（`Cancelled`）并按新位置重取锚点；外部程序化动画进行中压过锚定与待修正请求（锚点 `None`，动画完成后按最终位置重取）。
- 不做全量测量：锚定只用当前锚点索引与前缀和；锚点被删时只取旧下标附近的项。

## 5. 虚拟化契约与句柄（VirtualListState<K>）

- 输入：`set_keys(keys)`（带重复校验；重复 → `ScrollError::DuplicateKey { first, second }`，消息为 `VirtualList key 重复：index a 与 index b`；失败不改状态）；大列表或调用方保证唯一时 `set_keys_unchecked`（跳过 Eq-only 重复检查的 O(n²) 最坏情况）。`K: Clone + Eq + 'static`（契约），key 查找（`index_of`/`key_at`）是线性扫描（只在用户请求/数据操作，不在每帧热路径）。数据同步：相同顺序走 O(n) 相等快速路径；单段插入/删除/替换按公共前缀/后缀 O(n) 保留按 key 的实测高度；任意重排按 key 匹配（K 只有 Eq，最坏 O(n·m)）。
- 实现集合 `RealizedItems { range, fixed }`：`range` = 可见项（与视口相交的逻辑项）向两侧扩 overscan（默认 4，`set_overscan`），截断到项数；`fixed` = 区间外的活动项（`set_active_key`）与显式固定项（`pin_key`: `Focus`/`Ime`/`OverlayAnchor`；同索引多类只一次；已在 range 内不计入 fixed）。其余项被回收（接线层释放元素/回调/短暂状态；本模型保留逻辑 key、实测高度与按 key 的选中/活动/展开/固定状态）。`indices()` 给升序去重列表；`iter()` 无分配（先区间再固定）。
- 高度：`set_item_height(VirtualItemHeight, &Theme)` 经主题快照把 `Token<Length>` 解析为 dp；默认配置 `Estimated(tokens::SPACE_10)`、overscan 4，未调用 `set_item_height` 前按 0 dp（接线层在首次布局前配置）。`Fixed` → 所有项同一高度，不测量不修正，忽略回填；`Estimated` → 未测项用估计，`report_item_height(key)`/`report_item_height_at(index)` 回填实测（非有限/负高度按 0；重复值无操作；未知 key → `UnknownKey`；越界 → `IndexOutOfRange`）。总高度 = 已测 + 未测估计之和（Fenwick 前缀和：总高度 O(1)，点更新、前缀定位与可见定位 O(log n)），不做全量求和/测量。
- 失效重测：`invalidate_measured_heights()` 丢弃已测（回到估计），保留逻辑 key、选中/活动/展开/固定与锚点（按锚点保持阅读位置），不读字体；`Fixed` 或无实测时无操作；重测由接线层在新布局下回填。宽度/字体/样式/缩放变化的失效由接线层触发。
- 按 key/index 定位：`scroll_to_key(key)`（等价 `ScrollAlign::Nearest`：最小必要滚动，已完全可见不动）、`scroll_to_index(index, align)`（`Start`/`Center`/`End`/`Nearest`）。先按当前高度（估计）落点；`Estimated` 且目标未实测 → `PendingCorrection`，待目标项实测后按真实高度修正一次并 `Completed`，不反复抖动（其它项测量在待修正期间不移动偏移——程序化请求压过锚定；`Nearest` 的修正以请求发起时的偏移为基准）；目标已实测或 `Fixed` → 直接 `Completed`；目标 key 缺失/被删除 → `CancelledMissingKey`（不误滚到别的项）；index 越界 → `CancelledOutOfRange`；新请求/用户滚动/外部滚动/外部动画/`cancel_scroll_request()` → 旧请求被替换或 `Cancelled`。请求状态由 `scroll_request_status()` 读取。`reveal_active()` 把活动项以 `Nearest` 滚入视野并发出请求。
- 按 key 保留：`selected`（父层受控 `set_selected_key`，按原样保留；数据中不存在时语义 `selected_index = None`，不报错）、`active`（`set_active_key`；数据中不存在的 key 视为清除；同步时清除已删除 key）、`expanded`（`set_expanded_keys`；同步时移除缺失 key，保留设置顺序）、pins（同步时移除缺失 key）。重排下都按 key 保留。
- 语义：`semantics() -> VirtualListSemantics { total, active_index, selected_index, realized }`；`container()`/`item(index)`/`active()`/`selected()` 返回 `semantics::Collection`（总数与 0 起 index；未实现项仍计入 total，不因虚拟化丢计数）。鼠标/键盘/滚动条/程序化滚动共用同一 `ScrollState`（`scroll_state()` 返回同一份句柄的克隆，不新建实例）。

## 6. 测试与验证

- 单元（`src/scroll.rs`，8）：Fenwick 前缀/边界/点更新；清洗与夹取 helper；`reconcile_bounds`（轴/内容缩短/非有限）；`scroll_by` 轴独立与 leftover；滚动链（边界传递/轴独立/锁定与不参与链跳过）；键盘只让第一个可消费容器滚；滚动条几何/最小 thumb/拖动映射/轨道页/锁定；虚拟列表实现区间与待修正修正一次。
- `tests/scroll.rs`（10）：初始状态与 Clone 共享；夹取/目标/内容与视口变化收敛；top/bottom 保留横向；轴切换；锁定只阻止用户输入；`scroll_rect_into_view` 最小必要；统一命令（By/Line/Page/End/Home/To + 边界 leftover）；ScrollTo 动画（真实主题 320ms/90ms、半程 standard 采样、短距离缩短、480dp 满时长、同目标立即完成、超 max 先夹取）；ReducedMotion 立即完成；新目标/用户输入打断与重定向、cancel、时钟倒退。
- `tests/scroll_chain.rs`（7）：滚轮链最内层先滚、边界传外层；轴独立；锁定/不参与链跳过（直接 `scroll_by` 仍可用）；全部耗尽返回剩余（不反弹）；键盘单容器（含 PageDown/End/Home/ArrowUp 由谁消费）；轴/锁定/链参与；Page/Home/End 使用各自视口高度。
- `tests/scroll_bar.rs`（10）：纵向/横向几何与最小 thumb；轨道按页与到边界；thumb 拖动（抓取、离开轨道、松开释放）；锁定消费指针不滚动；显隐/活动不改视口/内容/最大范围/偏移（overlay）；Auto 显隐与 ScrollbarFade（真实主题 90ms、exit 曲线半程、空闲延迟、重新活动、指针靠近/离开、时钟倒退）；ReducedMotion 空闲后立即隐藏；Always/Hidden；拖动期间恒显示与 thumb 按下打断动画。
- `tests/scroll_list.rs`（14）：重复/未知 key 错误与请求取消；Fixed 实现区间/回收/截断/忽略回填；可变高度实测锚定稳定（上方/下方/重复/NaN/负值）；顶部插入、锚点删除取最近存活项、清空重新填充；贴底追加、上翻不拉到底、测量修正仍贴底；Start/Center/End/Nearest 与 `scroll_to_key`、边界夹取、缺失/越界取消；待修正一次、重复不修正、目标删除取消、用户滚动取消、新请求替换、取消请求；活动项与 pin 固定项、区间内不重复计入、unpin、活动项在区间内、清除活动、删除 key 清除 pin；选中/活动/展开重排保留与缺失 key 清理、语义索引跟随；失效重测锚点与焦点/选中保留、Fixed 无操作、重切 Estimated；语义集合 total/index/selected/realized；`reveal_active` 最小必要；Fixed/Estimated 切换与 token 解析；外部程序化动画压过锚定直至完成。
- `tests/scroll_stress.rs`（2）：10,000 项（走 `set_keys` 校验路径）5,000 帧滚动 + 按 index/key 定位；100,000 项（`set_keys_unchecked`）10,000 帧滚动 + 按 key/index 定位 + 一次可变高度回填；每帧断言实现区间 ≤ 可见 50 + 2×overscan 4 (+1 浮点边界项)，并有 10s 的宽松墙钟上界（本机实际 < 1s；若每帧 O(n) 全量会显著超预算）。纯 CPU，无需 GPU 或真实窗口。
- 标准检查（worktree 根）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`；结果见提交报告。
- API 封口：`lib.rs` 加 `pub mod scroll` 与两行根重导出（`scroll::{ScrollAlign, ScrollAxis, ScrollBarVisibility, ScrollState}`、`scroll::{VirtualItemHeight, VirtualListState}`，按守卫的单行 `pub use ...;` 形状拆分）；`tests/api_surface.rs` 的 `PUBLIC_FILES` 15（加 `scroll.rs`）、`expected_modules` 加 `scroll`、`expected_uses` 加两行；其余守卫（底座标识符扫描、裸值类型扫描、样式面白名单、compile-fail）通过。

## 7. 接线余项（留给后续任务）

- Element/`Scroll` 节点与运行时：真实滚轮/触控板增量归一化；键盘焦点上下文（未被焦点控件消费的方向键/PageUp/PageDown/Home/End 才调用 `scroll_by_key`）；指针捕获宿主（`scrollbar_press`/`drag_to`/`release` 驱动捕获；捕获丢失按取消）；`on_scroll` 节流消息与最终偏移准确；帧调度（`advance(now)` 与滚动条淡出按剩余时间请求帧；滚动条活动计时调用 `note_scrollbar_activity`）。
- GPUI 绘制：滚动条外观（颜色/粗细/圆角/高对比/缩放）、overlay 轨道位置与 thumb 命中、裁剪、光标形状；滚动条不算布局行。
- `ScrollArea`/`VirtualList` 组件壳：默认 axis/scrollbar/overscan/item_height（`Estimated(SPACE_10)`）绑定、`key_at`/`item` 闭包只对被实现索引调用（`realized().indices()`）、`set_keys` 同步时机（数据变化时）、实测回填、失效触发（宽度/字体/样式/缩放变化）、`selected_key` 透传、行 `on_press` 与活动项 roving 焦点（方向键/Home/End 只移动活动项并 `reveal_active`）。
- 真实交互验收：嵌套滚动的滚轮/触控板/键盘/拖动滚动条、焦点滚入、长列表 10k/100k 滚动帧率、可变高度/快速滚动/窗口宽度与字体变化后无持续跳动、按 key 定位与删除取消、无障碍树总数/索引/焦点（UIA/AccessKit 桥）。
- 已知取舍：K 只有 `Eq` 导致 key 查找线性、任意重排的实测高度保留最坏 O(n·m)、`set_keys` 重复校验最坏 O(n²)（大列表走 `set_keys_unchecked`，由组件/运行时在 `key_at` 诊断重复）；锚点不跨外部写入持久化（按当前 `ScrollState` 偏移重取）；滚动条空闲延迟 1000ms 与 ScrollTo 距离阈值 480dp 是滚动子系统自定常数（非 token），若设计/主题后续给出角色再替换；`scrollbar_presence` 需要 `TransitionTokens`（接线层在主题就绪后使用）；presence 是纯查询，不持有计时器。
- `ScrollBarPressOutcome::TrackPage { changed }` 的字段保留：当前几何下从轨道向边界点击仍会向内容方向移动（有效点击基本 `changed = true`），字段留给后续布局/几何变化与诊断；锁定用 `Ignored` 表示。

## 8. 未改动的共享文件与依赖

- 未改 `adapter`/`contract`/`paint`/`box_model`/`typography`/`color`/`state`/`elevation`/`semantics` 等其它模块；未改根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、设计文档；`Cargo.toml`/`Cargo.lock` 未改（无新增依赖）。
- 改/新增：`gelv/ui/src/scroll.rs`（新）、`gelv/ui/tests/scroll.rs`、`scroll_chain.rs`、`scroll_bar.rs`、`scroll_list.rs`、`scroll_stress.rs`（新）、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、`docs/notes/2026-12-27/2026-12-27-scroll-model.md`（本记录）。
