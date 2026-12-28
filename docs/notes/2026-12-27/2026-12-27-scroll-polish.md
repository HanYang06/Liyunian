# m4-scroll-polish（task-77）：滚动收尾——焦点最小滚入接线（部分交付）

日期：2026-12-27。本分支交付滚动收尾的 **(a) 通用焦点变化最小必要滚入**；其余 (b) 拖出窗外捕获、
(c) 滚动语义/UIA、 (d) 滚动条高对比与 100–200% 缩放像素验证、 (e) 完整文档收尾仍待继续（本任务保持 in_progress）。

## 已交付（本分支）

- `gelv/ui/src/runtime.rs`：
  - `RuntimeCore::last_focus_reveal: Option<FocusId>`（初始化 None）：只在焦点目标变化时触发滚入，避免每帧滚动/抖动。
  - `RuntimeCore::reveal_focused_target(&mut self, laid, now) -> bool`：取当前焦点目标对应的活动交互目标
    （`mount.targets` 里 `active && focus_id == focused && tree.is_none()`；文本输入焦点不在此表 → 由文本输入接线自行滚入，
    浮层内容树里的目标不在本列），用最终 laid 树的 `border_box` 作为目标矩形；按共享 `ScrollState::handle_id()` 把
    `scroll_frames` 对回 `scroll_mounts` 的占位盒 `box_path`，占位盒路径是目标 `box_path` 前缀的帧才是包含它的滚动区域，
    链按最内层在前（`box_path` 更长优先）；调用已有协议 `ScrollRuntime::reveal_rect`（最小必要滚入：不居中、已完全可见不滚、
    内层滚后调整矩形再给外层），返回是否改变偏移。
  - `layout_frame_with` 在 `sync_focus` / `sync_virtual_focus` 之后调用，结果 OR 进 `needs_reeval`：偏移改变时同一帧再跑一轮
    「求值 → lowering → 布局」收敛（`MAX_MOUNT_PASSES` 上限内）。
  - 覆盖：键盘/roving 焦点目标（`Pressable`/`FocusScope` roving、Tabs、ListRow、VirtualList 行、SplitPane 分隔条）；
    VirtualList 行进入视口也走同一协议（虚拟列表自身的 `reveal_active` 仍保留，二者均为一次性最小滚入）。
- 测试：`gelv/ui/src/runtime.rs` 新增 CPU 测试 `focus_change_reveals_target_minimally_inside_scroll_area`：
  400×320 视口、`ScrollArea` 内 8 个 64dp 高 `Pressable` 按钮（内容 512dp）；逐次 Tab，断言每个焦点项都在视口内且 offset 等于
  最小必要量 `(目标底边 − 视口高).max(0)`（不居中、不滚到顶）；第 8 项（`/0/7`）offset = 192；位置 0 时初始不滚动。通过。

## 仍未完成（后续继续）

- (b) 滚动条/列表指针拖出窗口仍捕获（`ViewSession` 真实窗口指针移出窗外的拖动继续滚动/滚动条拖动）：需适配层指针捕获与
  `runtime_scroll::drag_pointer` 在窗外坐标下的行为核对与真实窗口测试。
- (c) 滚动语义/UIA 记录（scroll 区域可滚动、范围、偏移、Collection/项数接入 runtime-uia 语义树与 `SemanticNodeExtras` 扩展）。
- (d) 滚动条四主题高对比与 100/125/150/200% 缩放像素验证（真实窗口测试）。
- (e) 上述测试/README/notes 完整收尾；文本输入滚入与 theme-font 的 m4-text-followup 对接核对。

## 验证

- `cargo test -j 4 -p gelv-ui --lib focus_change_reveals --locked`：1 passed。
- `cargo clippy -j 4 -p gelv-ui --all-targets --all-features --locked -- -D warnings` 与 `cargo fmt --all -- --check`：见回报。
