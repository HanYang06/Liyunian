# 动效与反馈收尾（m5-motion-feedback，2026-12-27）

> 过程与决策记录，2026-12-27。分支 `task/m5-motion-feedback`，worktree `D:/Project/Liyunian-worktrees/m5-motion-feedback`，从 `integrate` `eb1f4a6`（后随退出码修复 rebase 到 `dbe00cf`）切出。写作用域：`gelv/ui/src/{motion.rs,box_model.rs,layout.rs,lib.rs,interaction.rs,runtime.rs,overlays_wiring.rs,adapter/{paint.rs,view.rs,overlays.rs}}`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、`gelv/components/src/{spinner.rs,progress.rs}`、`gelv/components/tests/{component_behavior_batch4.rs,component_motion_feedback.rs,component_motion_feedback_reduced.rs}`、`gelv/components/README.md`、设计文档 `motion.md`/`kernel-components.md`/`toast.md`/`overlays.md`/`field-framework.md`/`text-input.md`/`color-surfaces.md`/`accessibility.md`/`component-runtime.md` 与 `docs/notes/2026-12-27/2026-12-27-docs-guard.md`/本记录。未改根清单、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、`Cargo.toml`/`Cargo.lock`；未新增依赖。

## 1. 交付

### 1.1 活动指示驱动（Spinner / Progress 不定进度）

- `motion.rs` 新增公开 `Activity`（`#[non_exhaustive]`）：`Spinner { color: Token<Color> }` / `Indeterminate { fill: Token<Color> }`；根重导出并更新 `tests/api_surface.rs` 导出快照与样式面白名单（`Activity` 是闭集语义类型）；`lib.rs` 文档同步。
- `Box`/`BoxPaint`/`Frame` 新增 `activity: Option<Activity>` 与公开 `activity(Activity)` builder（只传闭集 `Activity`，不引入裸颜色/时长）；`Frame` lowering 透传到 Box；不改变布局、命中、语义或滚动范围。
- 运行时（`runtime.rs`）：`progress_period` 取 `StandardTransition::ProgressLoop.timing().duration()`（`slow` = 240ms，线性）；`progress_phase` 在 `ReducedMotion::Reduced` 下恒为 0，否则按注入时钟绝对时间取模；布局后 `collect_motion_items` 遍历 laid 树（基础树与浮层内容各自收集）生成 `MotionPaintItem { kind, rect, clip, radius_dp, border_dp, track, color, phase }` 存入 `FrameScene::motion_items` / `OverlayContentScene::motion_items`；`motion_active` 仅在存在活动指示、周期有效且非减少动态效果时为真。
- 适配层（`adapter/paint.rs::paint_motion_items`）：在状态层之后、图标/文本之前绘制，`overflow_hidden` 按有效裁剪；Spinner 用 `PathBuilder` 圆头描边沿内接圆绘制 90° 弧（相位 0 在 12 点方向起顺时针；弧宽 = 盒子边框线宽、不细于 1 物理像素）；不定进度用圆角填充路径重绘轨道底色，再在轨道内按相位滑动 1/3 宽强调段（相位 0 停在左端，与静态分段一致）。基础树与浮层内容场景都调用；适配层不读时钟/主题 token。
- 组件：`Spinner` 圆环轨道改为 `border.subtle` + `Activity::Spinner { color: 语气色 }`、中心点保持语气色；`FocusScope` 新增公开 `busy(bool)` 语义入口（`RadioGroup` 等既有调用不受影响），Spinner 设 `.busy(true)` 让 `Role::Progress` 节点带 `states.busy`；`Progress` 不定模式在轨道 `Frame` 声明 `Activity::Indeterminate { fill: 语气色 }`，保留静态 1:2 分段作为减少动态效果/降级兜底；确定模式不变（随数据更新直接显示，不做值插值）。

### 1.2 连续动画帧节奏

- `runtime.rs` 新增 `ANIMATION_FRAME_INTERVAL = 16ms`：它是显示刷新的调度量子，不是用户可见动效时长（相位/时长仍只来自 `motion.*` token）。
- `RuntimeCore::next_deadline` 在存在连续动画（`motion_active`、任一状态层/Toast 按钮状态层非 idle、浮层过渡运行中、滚动程序化动画 `is_animating`）时返回 `now + ANIMATION_FRAME_INTERVAL` 或更早的未来截止；已到/过期的原始截止时间不会被用来压住动画帧（只预约未来时刻）。纯等待计时器（Toast 超时、Tooltip 延迟、滚动条淡出）不触发中间帧；空闲/减少动态效果返回 `None`。`OverlayWiring::has_running_transitions` 暴露浮层过渡运行状态。
- `ViewRoot::render` 原有 `deadline > now` 预约逻辑保持不变；`ViewSession::advance_clock` 的 `next_deadline` 触发路径沿用。

### 1.3 Toast 按钮交互收尾

- 指针释放激活：`handle_overlay_pointer_down` 只记录 `toast_hover`/`toast_pressed`（按下候选），不再激活；`handle_overlay_pointer_move` 在按下候选离开自身按钮命中区（移到表面/其它按钮/窗口外）时清 pressed（拖出取消，回到按钮不恢复）；`handle_overlay_pointer_up(position, now)` 仅在释放点 `toast_hit` 仍等于按下候选时激活一次（Action / Close），按钮外释放取消；激活消息入队规则与既有 `activate_toast_action`/`dismiss_toast` 相同。`adapter/view.rs::on_mouse_up` 传释放点与 `now`。
- 状态层过渡：`RuntimeCore::toast_layers: BTreeMap<FocusId, StateLayer>` 为每个可见可交互 Toast 的动作/关闭按钮持有状态层；`sync_toast_layers(now)` 在 `reconcile_after_overlay(now)` 中调用（适配层在 Toast 焦点目标同步之后调用），按 `toast_hover`/`toast_pressed`/键盘 `key_pressed`/焦点来源/窗口失焦下发与挂载目标相同的事件；`next_deadline`/`tick_layers` 纳入其截止与推进。`ToastButtonState` 增 `weights: StateWeights`（去掉 `Eq`）；`toast_paint_state` 读取状态层权重；`adapter/overlays.rs::toast_button_background` 按 `weights` 调 `paint_state`（hover/pressed 按 `fast` 90ms + `standard` 过渡、非二值），`hovered`/`pressed` 布尔仍用于绘制判定与诊断。键盘 Space 按住显示 pressed（`key_pressed`），Enter/Space 激活仍走 `activate_focus_target` 同一入口，只发一次；Toast 按钮没有 disabled/loading 模型入口，始终按启用处理。

### 1.4 TextArea 内部滚动（替换内容盒裁剪）

- `MountState` 增 `text_input_scroll: BTreeMap<u64, ScrollState>`（按 owner，纵向轴）与 `text_input_metrics: BTreeMap<u64, (显示文本, 内容宽度, 自然高度 dp)>` 缓存。
- `sync_text_input_scroll(now, env)`（`layout_frame_with` 在文本输入焦点对账之后、外层焦点滚入与场景构建之前调用）：用当帧塑形环境/缓存求自然内容高度（空文本按单空格取行高），把视口 = 输入内容盒高度（行数上限夹取后的高度）、内容 = `max(自然高度, 视口)` 写入 `ScrollState::set_metrics`；文本/宽度/视口变化且输入聚焦时用同一份几何把光标最小滚入内部视口（`scroll_rect_into_view`，不居中）；无塑形环境保留既有句柄/缓存；卸载 owner 清理句柄与缓存。
- 偏移应用：`text_input_visible_origin`（内容原点 − 内部滚动偏移）用于 `TextInputPlacement.origin`（基础与浮层内容）、`focused_text_input().origin`（IME 候选框/字符索引）与 `reveal_focused_text_input` 的光标窗口矩形；`text_input_point` 指针/拖选坐标加回偏移；`TextInputPlacement.clip` 仍是可见内容盒（绘制裁剪不变）。
- 输入链：`run_text_input` 在存在内部句柄时把它作为 `TextInputLayoutHost.scroll`（否则回退 `env.scroll`），因此键盘移动/编辑与 `complete()` 的光标滚入直接作用于内部 `ScrollState`；`scroll_wheel` 先在指针命中文本输入且存在内部句柄时按其纵向滚动，未消费的剩余量换算回逻辑像素后继续交给外层滚动链（边界传外层）。
- 外层 `ScrollArea` 的焦点/光标滚入继续由 `reveal_focused_text_input` 处理，使用可见光标矩形（内部滚出可见区的光标不触发外层滚动，也不强制回滚内部视口）。外框/输入叶高度由行数范围决定，不随内容增长；内容缩短时指标收敛、偏移夹回。

### 1.5 测试与文档

- 真实窗口（全动效）`gelv/components/tests/component_motion_feedback.rs`：Spinner/Progress 受控时钟 60ms 区域像素改变、240ms 一周期回到相位 0 同一画面；TextArea AutoGrow 8 行夹 4 行高度固定（叶 4×行高、外框 +10dp）、滚轮内部滚动改变内容像素/滚回恢复、Ctrl+End 光标跟随且外框高度不变；Toast 动作按钮悬停/按下半程既非静止也非终态（`fast` 过渡非二值）、按下不激活、命中区内释放激活一次、拖出/按钮外释放取消且回按钮不恢复、正常点击一次、Tab+空格键盘激活一次。
- 真实窗口（减少动态效果）`gelv/components/tests/component_motion_feedback_reduced.rs`：Spinner 轨道环/中心点/相位 0 静态弧与 Progress 静态左端 1/3 段可辨；时钟推进 60ms 两区域逐像素不变。
- CPU 单测（`runtime.rs` tests）：`text_input_cpu_text_area_internal_scroll_follows_caret_and_wheel`（固定/上限高度、最大偏移、Ctrl+End 滚到底、placement 原点减偏移、滚轮上下、内容缩短收敛）；`activity_motion_phase_drives_frames_and_reduced_motion_stays_static`（相位 60ms=0.25、`next_deadline` 只预约未来帧、空闲 None、减少动态效果相位 0 且 None）。
- `component_behavior_batch4.rs`：Spinner 圆环轨道颜色断言改为 `border.subtle`（轨道环与相位 0 旋转弧分离）。
- 文档：设计文档 `motion.md` §11、`kernel-components.md`（TextArea/Toast/Spinner/Progress）、`toast.md`、`overlays.md`、`field-framework.md`、`text-input.md`、`color-surfaces.md`、`accessibility.md`、`component-runtime.md` 同步为当前事实；`gelv/ui/README.md`、`gelv/components/README.md` 增补；`docs/notes/2026-12-27/2026-12-27-docs-guard.md` §3.2 第 5/6/7 行标记已关闭部分与剩余项。

## 2. 关键决定

1. **活动指示而不是组件计时器**：Spinner/Progress 不读时钟、不建定时器、不自己排帧；`Activity` 只声明类型与语义色，相位与绘制由运行时/适配层统一处理，既满足「所有时长来自 token」也保证空闲不持续渲染。Spinner 弧色/Progress 段色只接受 `Token<Color>`，与组件既有语义色一致。
2. **Spinner 轨道与强调弧分离**：旋转弧若与静态圆环同色不可见，因此圆环轨道改为 `border.subtle`，强调色由运行时弧段（及中心点）表达；减少动态效果下相位 0 的静态弧仍可见。
3. **确定进度不做值插值**：按 motion.md §3「确定性进度变化随数据更新」，Progress 确定模式继续即时显示；本任务只接不定循环（`ProgressLoop`）。
4. **帧节奏是调度量子不是 token**：`ANIMATION_FRAME_INTERVAL`（16ms）只决定活动动画期间多久请求一次帧；不新增/不发明动效时长 token，相位仍由 `slow` 周期决定。活动动画以外不请求中间帧。
5. **Toast 状态层与控件共用同一状态机/过渡**：不复制着色公式或二值分支；按钮状态层权重驱动 `paint_state`，`fast` 过渡来自主题；`disabled/loading` 无模型入口，不做假状态。
6. **TextArea 内部滚动按 owner 的纵向 `ScrollState`**：复用已有滚动模型（轴/指标/夹取/最小滚入），不另造滚动算法；偏移只影响绘制/指针/IME 映射与光标滚入，不进入布局测量；外层 `ScrollArea` 链在边界继续承接滚轮；外层焦点滚入使用可见光标矩形。

## 3. 检查与证据

（待补：已按 lead 让位通知等待 gate；构建窗口恢复后运行 `cargo fmt --all -- --check`、`cargo check -p gelv-ui -p gelv-components --all-targets --locked`、定向 CPU 测试与真实窗口测试，并记录结果。）

## 4. 缺口与后续

- `Progress`/`Spinner` 的 `RangeValue`（value/min/max/now）语义仍待语义树运行时（**runtime-uia task-87**）；Spinner 已带 `busy`。
- Toast 按钮 disabled/loading 无模型入口（不适用）；`ToastHost` 非 `Send` 与 `Toast::validate()` 显式调用仍为既有边界。
- 真实 UIA/Narrator、中文输入法人工门禁、100%–200% 与减少动态效果端点的真实窗口截图/像素验收由 lead 统一验证/人工门禁覆盖（本任务新增了 100% 下的全动效/减少动态效果真实窗口测试）。
- 浮层内容内文本输入内部滚动可随通用路径工作，但外层 `ScrollArea` 焦点/内容滚入对浮层内容输入的祖先链仍按既有记录（内容内滚动链未单独接）。
