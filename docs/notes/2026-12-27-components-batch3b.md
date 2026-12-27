# M5 批 3b：VirtualList 组件壳与运行时惰性实现/回收（task-68）

日期：2026-12-27。范围：`VirtualList<K, M>` 公开组件（`gelv/ui` 定义、`gelv/components` 根重导出）+ 运行时惰性实现、
回收、高度回填/锚定、稳定 key 身份段、单一 roving 焦点、键盘移动与滚入、`selected_key` 落点/集合语义、
`PendingCorrection`、10k 性能、CPU 与真实窗口测试、文档。

## 交付

- **公开组件（`gelv/ui/src/virtual_list.rs`，`gelv/components/src/virtual_list.rs` 薄重导出）**
  - `VirtualList<K, M>::new(count, key_at: impl Fn(usize) -> K + 'static)`、`item(build: impl Fn(usize) -> Element<M> + 'static)`、
    `state(VirtualListState<K>)`、`item_height(VirtualItemHeight)`（默认 `Estimated(tokens::SPACE_10)` = 96dp）、
    `selected_key(Option<K>)`、`overscan(usize)`（默认 4）、`width(SizeRule)`/`height(SizeRule)`（默认 `Fill(1)`）、
    `From<VirtualList<K, M>> for Element<M>`。根重导出 `gelv_ui::VirtualList`（与 `VirtualListState`/`VirtualItemHeight` 同一 `gelv_ui` 类型）。
  - 静态校验（精确文本）：缺 item → `VirtualList 缺少 item 构建器`；缺 state → `VirtualList 缺少 VirtualListState`（按 item → state 顺序报第一条）。
  - 决定：类型放 `gelv_ui` 而非 `gelv/components`——元素节点协议（`ElementNode`）与运行时 lowering 都是 `gelv_ui` crate 私有，
    与 `ScrollArea`/`SplitPane` 先例一致；`gelv/components` 不定义第二套类型、不扩展节点种类。
- **元素树形状**：`FocusScope(roving 纵向 OnConfirm、wrap=false、home_end=false、role List) → VirtualListNode`
  （`kind = "virtual_list"`，`children()` 为空：实现项是运行时产物）。`ElementNode` 加默认方法 `as_virtual_list()`（不破坏既有节点）。
- **运行时（`gelv/ui/src/runtime.rs`、`virtual_list.rs`、少量 `scroll.rs`/`layout.rs`/`runtime_scroll.rs`/`semantics_runtime.rs` 增量）**
  - `MountState.virtual_lists`：列表身份路径（`FocusScope` 内容槽访问键，如 `/0/c`、根列表 `/c`）→ 类型擦除内核
    （`VirtualListRuntime<M>`；`K` 只在 `VirtualKernel<K, M>` 内部）。跨帧保留活动/选中 key 与稳定 id 映射；本帧 lowering 没见到的内核被清理。
  - `eval_walk`（`evaluate_live` 阶段）对虚拟列表节点配置内核（`configure_lazy`：逻辑项数 + 按需 key 源 + 高度/overscan/selected_key）、
    按视口规则估计视口、`realized()` 求实现索引（可见 ± overscan + 固定项）、**只对实现索引调用一次 `key_at` 与 `item` 闭包**，
    实现项缓存在节点上（`cache: RefCell<Vec<(index, id, Element)>>`），再递归收集项内文本/交互目标（沿用同一路径/语义附着规则）。
  - lowering 把节点降成与 `ScrollArea` 同构的滚动占位盒（`clip(true)` + `VirtualListLayout: ChildLayout` + `ScrollMount`），
    子项只包含本帧实现项（按实现升序，占位盒 laid 子项下标 = 实现序号）。`VirtualListLayout` 是纯值（`tops` 前缀顶部快照 +
    `offset_y` 快照，`Send + Sync`；`!Send` 的 `VirtualListState` 不进布局树），`arrange` 对每项用
    `scroll_wiring::layout_box_content`（纵向无界、宽 = 视口）排布后 `translate_and_clip_laid` 平移到
    `content_box.origin + (0, top − offset_y)` 并裁到占位盒有效可见区域（`runtime_scroll::translate_and_clip_laid` 改为 `pub(crate)`）。
  - 滚动接线复用：`ScrollMount::from_parts(state.scroll_state(), ScrollBarVisibility::Auto, None, box_path)`——同一份
    `ScrollState`（`VirtualListState::scroll_state()`）；滚轮/键盘滚动/滚动条 overlay/悬停/淡出/拖动沿用 scroll wiring。
  - 布局后回填（`layout_frame` 4.5 步）：按占位盒 laid 节点实测 border box 取视口、按实现项 laid 子项高度写回
    `report_item_height_at(index, height)`；总高度/偏移/视口变化或 `PendingCorrection` 刚完成时置 `needs_reeval`（`MAX_MOUNT_PASSES` 内再跑一轮求值→布局收敛）。
    `Fixed` 模式忽略回填；估计→实测稳定后不再多跑。
  - **稳定 key 身份段**：每项在身份路径里占 `/@<id>` 段（如 `/0/c/@7`、根列表 `/c/@0`）。id 是单调递增数字，按「逻辑索引 + 同一 key」
    复用（`ids: BTreeMap<index, (K, id)>`）：滚动回收再回来身份路径不变；同一索引 key 变化或越界清理后分配新 id。`LowerStep::ItemId(usize)`
    是新的访问步骤；`access_key` 渲染为 `/@<id>`；`locate_element` 在虚拟列表节点处按节点本帧实现项缓存展开 `ItemId`（返回拥有的
    `Element` 克隆，激活/求值不再依赖常驻子项）；`geometry_element` 对 `virtual_list` 输出占位盒 + 实现项递归几何；`origin_box_path_with_virtual`
    把语义记录里的 `/@id` 按 `mount.virtual_positions`（列表身份 → id → 实现序号）还原为 Box 路径（Text 记录与 Image 记录两处改用）。
  - **回收**：实现窗口之外的项不构建元素/子树/交互目标/语义节点/几何；活动项（`active_index`）始终是模型实现集合的固定项，滚出视口也不回收、
    焦点目标保留；选中/活动按稳定 key 记在 `VirtualListState`（懒模式下逻辑索引缓存，不做每帧 key 扫描）；滚回时重建并复用原 id。
  - **键盘/焦点**：`RuntimeCore::handle_key` 在 `KeyDispatcher::dispatch` 之前拦截焦点位于虚拟列表项内时的
    Plain 方向键/Home/End/PageUp/PageDown：只移动活动项（clamp 首尾、Page 按可见行数、跳过当前实现窗口内禁用的行根目标）、
    `reveal_active()` 最小必要滚入（`Nearest`；`PendingCorrection` 在目标实测后修正一次）、`request_focus`；下一帧
    `sync_virtual_focus` 按活动项稳定 id 找行根 `Pressable`（键 = 列表身份 + `/@id`）聚焦（`Keyboard`，焦点可见），找不到/被禁用时不清退活动项。
    Enter/Space 仍走 `FocusModel` 的 `RovingConfirm` → 该行自己的 `Pressable::activate`（行 `on_press`；不是列表级事件）。
    `sync_focus` 给活动/选中行的根目标标 `.selected(true)`，roving 组 Tab 落点落在选中/活动行；行与行内可交互子元素的 Tab 停靠点由 roving 组抑制。
    指针点击行/行内子元素后 `sync_virtual_active_from_focus` 把活动项同步到焦点所在项的逻辑索引（`handle_key`/`handle_pointer` 末尾与布局帧）。
  - **selected_key**：只用于 roving 初始落点（无活动项时以选中项为活动项）与集合语义索引；`set_selected_key` 在 lazy 模式下 key 不变是 no-op，
    变化时一次 `key_at` 扫描解析索引（记录为权衡：不设置/不变时 0 次扫描，不在每帧/滚动路径）。
  - **集合语义**：`semantic_frame` 把内核的 `collection_extras()` 填入 `SemanticNodeExtras.collection`：`List` 容器（`FocusScope` 身份路径）
    `Collection::container(total)`，每个实现项 `{list}/@{id}` `Collection::item(total, index)`（总数是逻辑项数，未实现项照常计数）。
    `semantics_runtime` 的 walker 新增 `"virtual_list"` 分支：节点自身不建语义节点，只遍历实现项缓存（路径 `{path}/@{id}`）。
  - **重复 key 运行时诊断**：实现窗口内发现同一 key 两个索引 → `UiError`「`VirtualList key 重复：index 3 与 index 7`」
    （`evaluate_live` 阶段记入 `MountState.virtual_error`，下一轮 `layout_frame` 以可读 `UiError` 结束宿主并记入 `diagnostics`）。
    不做 10k 项全量 `key_at` 扫描：只有两个重复项同时落入实现窗口时才被诊断（记录缺口）。
  - **`VirtualListState<K>` 惰性模式（`scroll.rs`）**：`configure_lazy(count, key_at, height, theme)`（相同 count 只替换 key 源/高度）、
    `set_active_index(Option<usize>)`/`active_index()`/`selected_index()`（`pub(crate)` 运行时接口）；`realized_items` 加活动项固定项；
    `PendingRequest` 加 `index`（lazy 按索引修正，eager 按 key）；`report_item_height(key)` 惰性按需解析索引；锚点加缓存 `anchor_index`
    （`refresh_anchor` 同步维护；高度回填/锚定/外部滚动不再按 key 全表扫描——修复了实测回填每项一次 10k `key_at` 扫描的性能问题）。
    **`VirtualListState<K>` 保持 `Send`**：惰性 key 闭包不放进互斥锁值，而是按线程登记在 `LAZY_KEY_SOURCES`（线程局部表，`LazyVirtual` 只存数字句柄，
    `Drop` 注销）；页面/运行时都在 UI 线程配置与解析。跨线程 clone/drop 或跨线程使用惰性解析不受支持（登记表在配置线程上；跨线程 drop 会留下登记表项，记录缺口）。
    `set_keys` 切回 eager 模式（活动/选中按 key 映射）。
- **守卫/样例**：`gelv/ui/tests/api_surface.rs`（`PUBLIC_FILES` 24→25 增 `virtual_list.rs`，根导出快照加 `pub use virtual_list::VirtualList;`）；
  `gelv/components/tests/api_surface.rs`（`PUBLIC_FILES` 16→17、根导出名字快照 54→55、README 清单与源文件清单加 `VirtualList`）；
  `component_api_samples.rs` 加批 3b 调用形状/默认值/静态错误表（缺 item、缺 state、两者都缺先报 item、空列表合法、重导出同类型）；
  `component_tokens.rs` 加默认估计高度 `Estimated(tokens::SPACE_10)`；`gelv/components/README.md`、`gelv/ui/README.md` §19 同步。
  未新增 trybuild 失败样例（`VirtualList` 公开面只有 token/`SizeRule`/闭集/泛型；裸样式由 `gelv/ui` `PUBLIC_FILES` 的签名守卫覆盖）。

## 测试与验证

- `cargo test -j 4 -p gelv-ui --lib virtual_list --locked`：3 个新 CPU 测试通过（另有 2 个既有 scroll 测试匹配过滤）：
  - `virtual_list_realizes_only_visible_window_and_recycles_with_stable_ids`：10,000 项首帧 `item` 调用 ≤ 32（实测 8 项：视口 320dp、行高 96dp → 可见 4 + overscan 4），
    `key_at` ≤ 48；实现窗口 `0..8`、几何只有实现项且路径 `/c/@0..7`；滚到 500 项后旧项回收、新窗口实现（单帧调用 ≤ 64）、几何不含 `/c/@0`；
    滚回顶部重建并复用 `/c/@0..7`。
  - `virtual_list_roving_keys_move_active_item_and_enter_activates_row`：Tab 进入 roving 落点 → 活动项 0；↓ 到 1、↑ 到 0、首项 ↑ 不环绕；
    End 到 9999（最少滚入、窗口贴底、末行实现）、↑ 到 9998、Enter 消息入队且 `update` 收到 9998（行自身 `on_press`）；Home 回 0（稳定 id 复用）；
    手动滚动到中段后活动项（1、2）作为固定项保留、焦点目标不丢、继续 ↓ 实现新活动行。
  - `virtual_list_selected_key_collection_semantics_and_duplicate_key_diagnostic`：`selected_key=5000` → 选中/活动索引 5000、作为固定项实现、
    `List` 容器 `Collection::container(10_000)`、实现项 `Collection::item(10_000, 逻辑索引)` 与语义名称一致、选中项实现；重复 key（12 项 key `index % 6`）
    `layout_frame` 报错精确文本 `VirtualList key 重复：index 0 与 index 6`。
- 真实窗口（`gelv/components/tests/virtual_list_behavior.rs`，`ViewSession`，`ViewSession::new` 状态 `Send`）通过（约 15s）：
  首帧 `item` 调用 ≤ 120（一帧 10,000 项）、`key_at` ≤ 160；实现窗口 = 可见行 ± overscan；几何按前缀偏移定位（行 `index` 顶部 = index×64dp，行高 `SPACE_9`=64dp）；
  `List` 容器与实现项集合语义；选中/普通/禁用行像素（`bg.surface` + 状态层）；Tab 落点选中行、↓/↑ 跳过禁用行 2、方向键不发消息；
  End 贴底并实现末行、Enter 行自身 `on_press`（`update` 记录 `open:9999`、选中 key 更新）；滚轮向上滚动（`-60_000` 逻辑像素）离开底部、中段窗口、
  旧项回收、活动项 9999 固定实现且焦点保留（滚出后 Enter 仍激活行自身 `on_press`）、滚轮帧 `item` 增量 ≤ 240；Home 滚回顶部并复用稳定 id 0。
- `cargo clippy -j 4 -p gelv-ui -p gelv-components --all-targets --all-features --locked -- -D warnings`：通过（exit 0）；`cargo fmt --all -- --check`：通过。
- 其它定向单测：`gelv-components` 的 `component_api_samples` 9 passed、`component_tokens` 7 passed、`api_surface` 5 passed；`gelv-ui` 的 `api_surface` 20 passed。
- 未跑全量测试/trybuild/workspace 全量（按团队规则由 lead 统一收口）。

## 决定、缺口与后续

- **仅纵向虚拟化（v0）**；水平虚拟化不在本批。行内 typeahead 不做（留给 Select 批）。
- `VirtualList` 没有滚动条 builder：滚动条固定 `Auto`（滚轮/键盘/滚动条共用同一 `ScrollState`；轨迹/thumb 与 scroll wiring 相同）。
- **项需自身可聚焦**（如带 `on_press` 的 `ListRow` 是 `Pressable`）才能成为活动焦点落点；纯静态项不建焦点目标（活动 key 与集合索引仍正确）。
- **重复 key**：只在两个重复项同时落入实现窗口时诊断（不做全量 10k 扫描）；错误文本不含 key 值（`K: Clone + Eq` 无 `Debug`，契约原文「同为 <key>」省略）。
- **`selected_key` 解析**：惰性模式下`selected_key` 变化时一次 O(n) `key_at` 扫描（得到集合索引与 roving 初始落点）；不设置/不变时 0 次；不在每帧/滚动路径。
- **`VirtualListState<K>` 与线程**：状态保持 `Send`（惰性 key 闭包按线程登记）；跨线程惰性解析/跨线程 drop 不受支持（登记表项按线程保留）。
- **禁用行跳过**：方向键/Page/Home/End 跳过当前实现窗口内已实现且行根目标 `disabled` 的行；窗口外未实现的行按启用处理（移动后下一帧实现；若届时禁用，焦点停留原处、活动项不回退）。
- **布局快照**：占位盒的项前缀顶部与偏移在 lowering 时取快照；父层直接对共享 `ScrollState` 做程序化动画时占位盒位置下一帧收敛（列表自己的按 key/index 定位、滚入与 `PendingCorrection` 均为一次性落点）。
- **焦点滚入缺口**：普通 `ScrollArea` 内容内焦点变化的最小必要滚入（`reveal_rect` 接线）仍未接（m4-scroll-polish 处理）；虚拟列表自己的活动项移动经 `reveal_active` 最小滚入。
- **滚动条拖出窗口外捕获**沿用既有缺口（后续滚动收尾处理）；滚动条高对比/缩放像素验证、滚动语义（可滚动/范围/偏移 UIA 记录）也在滚动收尾。
- `ViewGeometry`/语义包含实现项（与状态一致）；未实现项不建节点但计入 `Collection.total`。
- **性能**：每帧工作量 = O(可见 + overscan + 固定项)，锚点/高度回填/待修正无全表 key 扫描；`VirtualListLayout::arrange` 对每项调用 `layout_box_content`（与 ScrollArea 内容同一路径）。
