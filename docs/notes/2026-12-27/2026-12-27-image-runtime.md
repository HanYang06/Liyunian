# 2026-12-27 图像节点运行时接线：ViewHost 图像根、每窗口 ImageStage<M>、回调消息与帧唤醒

相关：[component-runtime.md](../../design/liyunian-gelv/component-runtime.md) §6.1/§6.7、[image-assets.md](../../design/liyunian-gelv/image-assets.md) §4/§5、[gelv/ui README](../../../gelv/ui/README.md) §12/§14/§17、[2026-12-27-image-node.md](2026-12-27-image-node.md)、[2026-12-27-host-runtime.md](2026-12-27-host-runtime.md)、[2026-12-27-runtime-integration.md](2026-12-27-runtime-integration.md)。

本文记录 `m4-image-runtime`（task-59）的决定、接口、测试证据与交接。实现位于 `gelv/ui/src/image.rs`（唤醒回调、测试闸门钩子与测试元素构造）、`gelv/ui/src/adapter/image.rs`（`ImageStage<M>` 泛型化、根挂载与消息队列）、`gelv/ui/src/adapter/view.rs`（`ViewRoot` 图像根对账、绘制与帧唤醒）、`gelv/ui/src/adapter/app.rs`（`UiRoot` 固定 `ImageStage<()>`）、`gelv/ui/src/adapter/view_session.rs`（截图允许 Image 根）、`gelv/ui/src/runtime.rs`（`FrameWake`/`frame_wake()` 与 `check_mountable` 接受 Image 根），测试位于 `gelv/ui/tests/runtime_image*.rs`。

## 起点与范围

- 从 main `4bb6343`（含 image-node 的 `ImageNode`/`ImageMount`/`ImageStage` 与真实窗口绘制探针）切出 worktree `D:/Project/Liyunian-worktrees/m4-image-runtime`、分支 `task/m4-image-runtime`。完成后按新规 `git rebase main` 到 `3757d1c`（m4-runtime-interaction 合入：`LowerHook`/`RuntimeHook`/`FrameScene`/`layout_frame`/`evaluate_live`/语义记录/挂载循环）；冲突在 `gelv/ui/src/runtime.rs`、`gelv/ui/src/adapter/view.rs`、`gelv/ui/src/adapter/view_session.rs` 与 `gelv/ui/README.md`，均保留 main 的交互运行时架构并把图像接线移植到新渲染管线（见「移植到新运行时架构」）。
- 交付：`ViewHost` 识别 `Element::as_image()`；每窗口一个 `ImageRuntime` 与单个 `ImageMount<M>` 对账；on_load/on_error 映射为消息并经 `MessageSender` 入队触发 update/view 重建；解码完成经唤醒回调请求一帧；视图移除卸载并释放纹理；真实窗口测试覆盖 PNG/半透明/SVG、切源、Error、解码闸门、200% 缩放、缓存/卸载与空闲 0 帧。
- 未交付（交接）：Image 作为 Box/布局/Adaptive 的嵌套叶（`lower_element` 未接图像）；公开 `Image` 组件（M5 批 1）；alt/装饰语义树与 UIA；Error 的错误图标/“无法加载图片”文案与 live region；`ViewGeometry` 的 Image 节点类别。

## 决定 1：Image 是独立根节点

- 运行时只把根位置上的 Image 当作独立节点：身份路径固定在 `/`，原点 `(0.0, 0.0)`，无祖先裁剪；`check_mountable` 接受 `Element::as_image()`。不把 Image 塞进 Box/布局的 lowering：`Image` 作为 Box 子项时 `lower_element` 仍返回可读错误，挂载期由 `check_mountable` 拒绝（后续 Box 叶/嵌套图像任务在 `lower_element` 与布局测量处接入，需要 `Constraints` 与 Hug/Fill/Fixed 语义）。
- 根图像以 `color.bg.canvas` 铺底（Box/布局根自带背景，Text 根维持窗口默认底），半透明 PNG 的 sRGB source-over 与不透明背景可测。像素不参与加载后布局：盒子由 `resolve_box` 在像素前确定（显式宽高 → 缺边按固有纵横比 → 缓存元数据或 `ImageSource::logical_size()`）。
- 盒子缺失时 `resolve_box` 的原文错误「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」在首帧 `sync_image_root` 经 `self.fail` 返回给宿主并结束窗口（**不是**开窗前错误：初始视图的 `check_mountable`/`validate` 不解析盒子）。这是有意的：盒子解析依赖缓存元数据，属挂载期状态；页面错误仍以可读 `UiError` 呈现。

## 决定 2：每窗口 ImageStage<M> 与重建对账

- `ViewRoot<S, M>` 新增 `image_stage: Option<ImageStage<M>>`，首次遇到 Image 根时惰性创建（`ImageStage::<M>::new(ImageRuntimeConfig::new())`），窗口关闭随 `ViewRoot` 释放（工作线程 join、缓存丢弃）。
- `ImageStage<M>` 由原 `ImageStage`（M=()）泛型化：`StageItem<M>` 持 `ImageMount<M>`；新增 `messages: Vec<M>` 与 `drain_messages()`；`poll()` 在 `runtime.poll()` 后刷新状态、逐项 `ImageMount::take_event` 收集消息并清理纹理；`clear()` 额外清空消息。`show(scene, density)` 保留为 `ImageStage<()>` 的测试绘制入口；新增 `show_root(node, origin, clip, density)`（运行时单根）走同一 `reconcile`。`UiRoot` 的 `image_stage` 固定为 `ImageStage<()>`（测试脚本无消息）。
- 每帧 `render` 顺序（新架构）：`step`（批处理消息 → update → view 重建）→ 读 `current().as_image()`（Image 根时 `RuntimeCore::clear_frame()` 清掉上一帧 `FrameScene`、文本叶与 `semantic_records`）→ `sync_image_root` → 布局/交互根走 `evaluate_live`/`layout_frame` 的「求值 → lowering → 布局 → 对账」循环（至多 `MAX_MOUNT_PASSES = 4`）、Text 根走文本排版、Image 根跳过两者 → 追加文本/图像元素（图像在文本之后）→ `next_deadline` 定时帧 → 帧末 `end_frame`。`sync_image_root`：Some 时 `show_root` 对账（同来源/选项 `sync` 为空操作；来源变化 `set_source` 取消旧请求并丢弃旧事件；选项随有效 `UiScale` 变化 `set_request_options`；回调槽位更新为新节点消息）→ `poll` → `drain_messages` → 逐条 `MessageSender::send`；None 时 `stage.clear()`（unmount 取消请求、释放纹理与消息，保留运行时已解码缓存供再次挂载命中，同来源再次挂载 `mount` 即 `Loaded` 并交付一次 `on_load`）。
- 回调语义：`ImageEvent::Load → on_load`、`Error → on_error`，每个来源请求至多一次（运行时保证），视图移除/切源后旧事件不交付；回调消息在下一帧 `step` 被处理（同一帧内可多批，最终一次绘制）。`Msg` 不需要 `Send`（`ImageStage<M>` 只在 UI 线程使用）；`M: Clone` 由 `MessageSender`/`ImageMount` 既有约束给出。

## 决定 3：帧唤醒（不忙轮询、空闲 0 帧）

- `ImageRuntime` 增加解码完成唤醒：`WorkerShared.wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>`，worker 在 `sender.send(completion)` 成功后调用（未安装则无操作）；`ImageRuntime::set_wake` 安装/替换（`adapter::image::ImageStage::set_wake` 转发）。
- `MessageSender<M>` 新增 `frame_wake() -> Option<FrameWake>`：只克隆宿主已安装的唤醒回调，包成不携带 `M` 的 `FrameWake`（`request()` 直接调用），不要求 `M: Send`；宿主已关闭或未安装时返回 `None`。`ViewRoot` 创建 `ImageStage` 时安装 `frame_wake().request()`；它与 `MessageSender::send` 共用同一唤醒泵（`wake_tx` → 前景任务 → `refresh_windows`）。
- **发现并修正的既有帧调度缺陷：** GPUI 的 `Window::refresh()` 仅在 `draw_phase == None` 时生效，而 `ViewRoot::render` 运行在绘制阶段（Prepaint/Paint），所以 `render` 末尾 `end_frame() == true` 分支里的 `window.refresh()` 实际是空操作：每帧超过 256 条消息的溢出队列无法继续处理，且 `step` 之后（图像回调）入队的消息会永久滞留（`settle_view` 因 `pending != 0` 超时；真实窗口诊断显示消息入队后不再出现下一帧）。修正为在 `more` 分支调用 `frame_wake().request()` 经唤醒泵预约下一帧（无唤醒回调时回退 `window.refresh()`）；图像回调消息仍由帧内 `send`（`frame_active` 去重，不唤醒）入队，由同一帧末分支统一预约。空闲（无消息、无后台完成）不请求帧；后台解码完成只唤醒一帧；缓存命中直接 `Loaded`，无额外 Loading 帧。
- 调试过程：曾用临时环境变量开关在 render/入队/唤醒泵处打印帧轨迹，确认帧 1（挂载 Loading）→ 帧 2（后台完成唤醒，poll 取 `Load` 入队，`end_frame more=true`）→ 帧 3（step 处理 on_load，update 重建）后无后续帧；改为唤醒泵后通过。临时诊断已全部移除。

## 决定 4：测试入口（仅 test-support，不冻结公开 Image 组件）

- `set_runtime_image_decode_gate(Option<ImageDecodeGate>)`：进程级运行时闸门钩子。`ImageStage::new` 在 `test-support` 下若已安装闸门则以 `ImageRuntime::with_test_gate` 创建运行时，否则普通创建；`with_test_gate` 保留为显式路径。用于 ViewHost 真实窗口测试确定性捕获 Loading 占位并验证 UI 不阻塞、释放后唤醒、卸载取消；测试结束前必须清理（先释放闸门再置 `None`，并先 drop 会话）。
- `test_image_element::<M>(source, width, height, on_load, on_error) -> Element<M>`：真实窗口测试构造 Image 根的入口（显式宽高、Cover、无圆角、装饰性）；正式公开 `Image` 组件（M5 批 1）另行冻结 API，本函数不构成公开表面。
- `ViewSession::capture` 允许 Image 根（`root_box`/`root_text`/`laid_from_core` 皆无且非 Image 根才报「运行时没有当前挂载元素」），截图可读回；Image 根不参与布局帧（运行时已清掉上一帧场景），`laid_from_core` 仅在非 Image 根时读取 `frame_laid_clone()`，因此 `ViewGeometry.nodes` 为空（未新增 `ViewNodeKind::Image`，避免改动 testing.rs 公共 API；非 Box/Text 的布局/交互根仍读回运行时最后一帧布局树）。
- 真实窗口测试拆分：`tests/runtime_image.rs`（ViewSession 加载/回调/切源/Error/卸载）、`tests/runtime_image_gate.rs`（ViewSession + 全局闸门）、`tests/runtime_image_scale.rs`（ViewSession + UiScale 2.0）、`tests/runtime_image_frames.rs`（`run_view_script` 帧调度）；一个测试二进制只启动一次 GPUI 应用。

## 移植到新运行时架构（rebase 到 3757d1c 后）

- main 的 `m4-runtime-interaction` 把 `ViewRoot::render` 从「Box/Text 双路径」改成挂载循环：`step` 之后 `evaluate_live` → `layout_frame`（`LowerHook` lowering、布局、Adaptive/Split 同步、交互目标/作用域、状态层对账、`FrameScene`）至多 4 轮，再绘制 `FrameScene`（基础 Box、状态层、文本项、窗口级焦点环）；`ViewRoot` 新增 `timer_generation`/`schedule_deadline` 与 `next_deadline` 定时帧；`ViewSession::capture` 对非 Box/Text 根读取 `RuntimeCore::frame_laid_clone()`。
- 图像根按与 Text 根同样的「特殊根」方式接入新管线：`check_mountable` 接受 `Element::as_image()`（挂载期不经过探针 lowering），`ViewRoot::render` 跳过 `evaluate_live`/`layout_frame`（`text_root.is_none() && image_root.is_none()` 才进入挂载循环；Image 根时也不走 `ensure_catalog`），先 `RuntimeCore::clear_frame()` 清掉上一帧布局场景/文本叶/语义记录，再 `sync_image_root`（`show_root`/`poll`/`drain_messages`/`send`）并在 `else if image_root.is_some()` 分支画布色底 + `stage.paint(&render)`；`paint_failure` 统一走 `fail`。图像不进入 `FrameScene`/命中/状态层/语义记录（与「Box/布局内的 Image 叶未接、alt 语义树留 uia」一致）。
- 帧调度沿用 main 的 `next_deadline` 定时帧与 `end_frame` → `frame_wake().request()`（不要求 `M: Send`，与后台完成通知共用唤醒泵）；图像后台完成经 `ImageStage::set_wake` → `FrameWake::request()` 唤醒一帧；空闲 0 帧。`RenderContext` 按字段直接构造（`&self.theme`/`self.ui_scale`/窗口缩放/逻辑视口），避免 `render_context(&self)` 整体借用与 `self.image_stage.as_mut()` 冲突。

## 测试证据（最终代码上实跑）

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` | 通过 |
| `cargo test -p gelv-ui --locked --lib --test api_surface --test image_source --test image_runtime --test image_geometry --test image_svg --test image_paint --test image_paint_states --test runtime_image --test runtime_image_gate --test runtime_image_scale --test runtime_image_frames` | 通过：库单测 302；`api_surface` 19；`image_source` 8；`image_runtime` 10；`image_geometry` 3；`image_svg` 18；`image_paint` 1；`image_paint_states` 1；`runtime_image`/`gate`/`scale`/`frames` 各 1 |
| 回归抽检 `runtime_image*` / `runtime_interaction` / `runtime_layout` / `runtime_window` / `runtime_window_text` / `view_session` / `view_session_text` / `runtime_core` / `public_api` | 通过（`runtime_image*` 各 1、`runtime_interaction` 1、`runtime_layout` 1、`runtime_window` 1、`runtime_window_text` 1、`view_session` 1、`view_session_text` 1、`runtime_core` 4、`public_api` 4）；此前未 rebase 版本 `runtime_window` 另连跑 5/5 通过（见下方说明） |

- `runtime_image.rs`：初始 64×64 纯红 PNG 异步加载，`on_load` 恰好一次并触发 update/重建；画面红色与盒子外画布背景；重复捕获与 Ping 重建不重复 `on_load`；半透明蓝与 `BG_CANVAS` 的 sRGB source-over；切纯蓝后中心/近角均为蓝（旧红不残留）；坏来源 Error 占位（`BG_SUBTLE` 表面 + `(0,0)` `DANGER_DEFAULT` 1dp 边框）、盒子不变、`on_error` 一次且 Ping 不重复；40×40 SVG 在 ViewHost 中加载并绘制（左半品红/右半青、边界 19/20 分色、盒子外画布）；切到 Box 根后只画画布背景、Ping 不交付 `on_load`；切回图像同来源重新挂载 `on_load` 再 +1、SVG 像素正确。
- `runtime_image_gate.rs`：关闭闸门创建会话 → `loads=0`、Loading 占位（`BG_SUBTLE`、无边框）；Ping 消息在宽松时间上界内被处理（消息/帧仍响应）；释放闸门后经后台唤醒完成并交付 `on_load`，红图出现；再关闭闸门并切到绿色来源 → Loading 占位（旧红不残留）；阻塞期间切到 Box 根移除图像 → 释放闸门后等待并 Ping → `loads` 不变、`errors=0`、Box 背景；再切回图像 → 绿色、`on_load` 再 +1。
- `runtime_image_scale.rs`：UiScale 2.0 下 40dp SVG 物理盒 80×80，按 80×80 重新栅格化（分界物理 x=39/40 两侧品红/青，近右沿青，盒外一像素即画布）；切 64dp 纯红 PNG 后物理盒 128×128，源像素保持、原 SVG 位置变红、盒外画布。
- `runtime_image_frames.rs`：`run_view_script` 脚本无 `Send` 步骤（只有 WaitIdle/Capture/AdvanceClock）；`on_load` 恰好一次、`errors=0`，两帧截图红图与画布正确；稳定后 WaitIdle、AdvanceClock(50ms)、WaitIdle 均 0 帧；总帧数 2–16（首帧 + 唤醒/消息帧，无忙轮询）。
- 说明：一次 `runtime_window` 连跑中 `WaitIdle` 多出 2 帧（7 vs 5）导致既有断言失败；加帧轨迹诊断后 8 帧均 `more=false`（新分支从未触发），随后单独连跑 5/5 通过，判为 GPUI 自身调度波动而非本次改动引入。`runtime_window` 的既有断言保持不变。

## 冲突接点与限制

- 冲突接点与解决（rebase 到 `3757d1c`）：`runtime.rs` 保留 main 的 `LowerHook`/`RuntimeHook`/`FrameScene`/`layout_frame`/`evaluate_live`/交互与语义记录全部实现，仅 `check_mountable` 接受 `as_image` 并把「Image 根」写入错误文案，另加 `RuntimeCore::clear_frame()`（清 `scene`/`live_texts`/`semantic_records`，只在 `ViewRoot::render` 检测到 Image 根时调用；Text 根与布局根路径行为不变）；`adapter/view.rs` 保留 main 的挂载循环、`scene` 绘制（`paint_scene`/`paint_state_overlays`/文本项/`paint_focus_ring`）、`schedule_deadline` 与帧末唤醒分支，图像根在 `step` 之后检测与 `sync_image_root`，挂载循环条件收窄为 `text_root.is_none() && image_root.is_none()`，图像分支在 `scene` 分支前插为 `else if image_root.is_some()`（画布色底 + `stage.paint`），图像元素在文本元素之后追加，`RenderContext` 改为按字段直接构造以避免与 `image_stage` 可变借用冲突；`adapter/view_session.rs` 合并 main 的 `laid_from_core`（`frame_laid_clone`）与 `root_image`，Image 根时其视为 `None`；`README.md` 保留 main 的 §17 新架构段落（批次 2、LowerHook/layout_frame/FrameScene、测试清单）并补上 Image 根接入、ViewSession 限制与「不在范围」表述。
- 未改 `interaction`/`layout`/`focus`/`state`/`scroll`/`overlays`/`text` 语义与 `testing.rs`；`adapter/image.rs` 的 `ImageStage` 由非泛型改为 `ImageStage<M>` 是 crate 私有 API（`UiRoot` 与测试脚本用 `ImageStage<()>`，无需改 `testing.rs`）。
- 限制：Image 仅支持独立根（不参与 `LowerHook`/`evaluate_live`/`layout_frame`/`FrameScene`/交互挂载/语义记录；从布局根切到 Image 根时旧 `FrameScene` 与语义记录由 `clear_frame` 清掉）；`ImageStage::show`（场景）仍只用于测试绘制；alt/decorative 只在节点属性（`describe()`/诊断）；语义树/UIA、M5 `Image` 组件、错误图标/文案/live region、`ViewNodeKind::Image` 几何待后续；`ImageStage` 只在有后台完成时唤醒，不轮询；`ViewHost` 每帧对图像根做一次 `show_root` 对账（单根、常数开销）。
- 自测命令：`cargo fmt --all -- --check`；`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`；`cargo test -p gelv-ui --locked --test runtime_image --test runtime_image_gate --test runtime_image_scale --test runtime_image_frames --test runtime_interaction --test runtime_layout --test api_surface --test image_source --test image_runtime --test image_geometry --test image_svg --test image_paint --test image_paint_states`；回归 `--test runtime_window --test runtime_window_text --test view_session --test view_session_text --test runtime_core --test public_api`。
