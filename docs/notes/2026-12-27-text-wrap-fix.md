# 运行时文本测量/绘制折行一致性修复记录（2026-12-27）

任务：task-75 / `m4-text-wrap-fix`（Timeline tree=tree-d6410adbbe657be9）。分支 `task/m4-text-wrap-fix`，worktree `D:/Project/Liyunian-worktrees/m4-text-wrap-fix`，从 `integrate` `ebf5493` 切出。

## 缺陷复现与根因

在 `UiScale::ONE`（125% 显示 → 有效缩放 1.0、`app_scale = 1.0/1.25 = 0.8`）的真实窗口里，运行时绘制的 `Text::body("已选")` 布局盒宽 28dp、高 22dp（单行），但绘制重排成两行；`caption("中性")`、`heading("格律 · 组件陈列室")`、长 body 同样把末字折到下一行。临时打印（已移除）显示：

- 布局测量得到的盒内容宽 `27.999999105930343`（body "已选"）；
- 绘制侧 `TextSceneItem.max_width = Some(content.size.width) = 27.999999105930343`；
- 绘制侧重排的每簇推进宽度 `13.999999762` → 两簇和 `27.999999524 > 27.999999106`，贪心断行把第二字折到下一行（`layout.line_count() == 2`）。

**根因 1（精度口径不一致）**：布局测量的文本工厂在 `adapter/view.rs::build_text_factory`（以及文本输入的 `record_shaper`）里用 `f64::from(self.ui_scale.app_scale(window.scale_factor()))` 取应用缩放，`app_scale()` 返回 `f32`（0.8 → `0.800000011920929`）；而绘制侧的 `RenderContext::app_scale()` 用 `app_scale_f64`（精确 0.8）。GPUI 塑形按 `font_size_px = (size_dp * app_scale) as f32` 取字号，簇宽再除以 `app_scale` 得到 dp：录制快照除以稍大的 `f32` 口径得到稍小的簇宽（13.99999955），绘制重排除以精确 0.8 得到稍大的簇宽（13.99999976）——每簇约 2e-7dp 的差在「盒宽 = 测量自然宽」恰好等于总和时越过断行阈值。body/caption/heading 的角色字号在该比例下 `font_size_px` 的 f32 舍入相同、但除回 dp 的缩放不同；label 角色因为字号/取整路径不同没有越过阈值。

**根因 2（绘制复用了错误的换行上界）**：运行时给 `TextSceneItem.max_width` 传的是 `content_box.size.width`（Text 叶 Hug 后的**最终内容宽**），而不是测量时 `TextMeasure::wrap_width` 使用的**可用宽度上界**。即使簇宽逐位一致，这也会在窄盒折行/省略号/`max_lines`/对齐参考宽度下让绘制用比测量更窄的宽度重排：例如 96dp 窄盒测量按 96dp 折行，Hug 盒内容宽是较宽行的实际宽度（<96），绘制若按该宽度重排会改变断点或进一步截断；省略号行的内容宽已被截断到 `≤ limit`，按它重排还会再删字。

## 修复（按整块加固文本运行时绘制一致性）

1. **统一应用缩放口径（`adapter/view.rs`）**：`build_text_factory` 与 `record_shaper` 改用 `self.ui_scale.app_scale_f64(window.scale_factor())`，与 `RenderContext::app_scale`/`paint`/`shape_lines` 同一 f64 口径。录制快照与绘制现场塑形的簇宽、字号逐位一致（顺带修复 TextInput 的多行测量/绘制不一致）。
2. **测量与绘制共享换行上界（`src/runtime.rs` + `src/typography.rs`）**：`TextMeasure::wrap_width`（`min(constraints.max_width, constraints.available_width)`，有限时 `max(0)`）改为 `pub(crate)` 供运行时复用；`runtime.rs` 新增 `TextWrapRecorder`/`WrapRecordingLeaf`/`TextWrapSlot`（`Arc<Mutex<…>>`，满足 `LeafMeasure: Send + Sync`）：为每个 lowering 的 Text 叶分配记录槽并包装真实 `TextMeasure`，`measure` 时记录 `TextMeasure::wrap_width(constraints)` 后转发。这次布局最后调用对应的槽就是该叶最终排布使用的换行上界。
3. **运行时文本项传测量上界**：基础树（`build_scene`）与浮层内容（`layout_overlay_contents`）的 `TextSceneItem.max_width` 改为该 Text 叶记录的换行上界（`Some(width)` 或记录为无界时 `None`）；未记录时回退到原来的 `content_box.size.width`（仅兼容非标准内容叶）。`Text` 根仍由适配层按视口宽绘制（不经过运行时测量）。绘制 `render_text_scene` 用同一 `max_width` 重排，重建出与布局测量完全相同的折行/省略号/截断/对齐参考宽度。
4. **文本内容路径对齐（相邻缺口一并修复）**：`content_paths`（lowering 后带 `Box::content` 的路径先序）此前只剔除了文本输入叶；图像叶也使用 `Box::content`（`ImageLeafMeasure`），若图像位于文本之前会把文本记录槽/`live_texts` 顺序错位。基础树与每个浮层内容树现在同时剔除文本输入叶与图像叶路径，使路径顺序与文本叶 lowering 顺序（记录槽顺序）及 `live_texts` 一一对应。
5. **TextInput**：多行输入叶的测量通过同一 `record_shaper`/`TextMeasure` 口径；`TextInputPlacement.content_width` 来自已排布的内容区宽度，绘制 `text_input_scene_item` 的 `max_width` 与测量上界一致。单行输入为 `NoWrap` 不受折行影响；多行占位/输入文本测量与绘制行数一致。

## 影响面审计

- `runtime.rs` 的 `max_width` 三处：`3619`（浮层内容测量约束 `inner_max.width`，测量输入不是绘制项，正确）；`3731`（浮层内容文本项，已改为记录槽上界）；`4467`（基础树文本项，已改为记录槽上界）。`build_scene` 签名新增 `text_wrap_slots: &[TextWrapSlot]`。
- `adapter/text.rs` 的 `shape_lines` 绘制路径（逐簇 `pen_x += width_dp + tracking`）不变：它消费排版核心输出的显式行/run 计划，不自行断行；修复点在排版输入的 `max_width` 与塑形度量口径。
- `adapter/app.rs`（`UiRoot`/Host 静态场景与 `render_text_scene`）不变（仅移除临时调试打印）；`TextScene` 公开夹具测试仍按显式 `max_width` 排版。
- Pressable 内容闭包、布局容器、滚动占位/裁剪、浮层内容、TextInput 占位与输入文本都经过基础树或浮层内容的同一文本项构造路径，自动获得修复；状态层/交互/语义路径未改。
- 精度说明：f32 `Pixels` 的 `font_size_px` 仍按 GPUI 约定取整；统一的是 `app_scale`（测量与绘制都用 f64），并且绘制复用测量的 `max_width`，因此即使某些字体回退/塑形存在极小差异，折行上界不再等于被测量的自然宽而制造伪折行；真正窄盒两者使用同一上界。

## 测试

新增 `gelv/ui/tests/text_wrap_consistency.rs`（真实窗口 `ViewSession`，单会话按模式切换，`UiScale::ONE`、`ReducedMotion::Reduced`）：

1. `Roles`：body `已选`、caption `中性`、heading `格律 · 组件陈列室`、label `已选`、中英混排 body、长 body 自然宽单行——逐行从 `ViewCapture.geometry` 取文本叶盒几何，断言盒高等于该角色单行行高（22/18/32/18/22/22dp）、盒内有墨迹、行范围内盒外下方无第二行墨迹；
2. `Wrap`：96dp 窄盒长 body 按 Word 折成多行（高度 = 22dp 整数倍且 ≥2 行、每行带内均有墨迹、测量高度之外无墨迹）；`NoWrap + Ellipsis` 单行、有墨迹、不越出盒宽；`max_lines(2) + Ellipsis` 高度恰为两行、无第三行墨迹；
3. `PressableText`：Pressable 内容闭包内 `Text::body("已选")` 单行不折行；
4. `Inputs`：多行 `TextInput` 空状态占位文字与预填输入文本的测量高度/绘制行数一致（盒外无多画一行）；
5. `ScrollClip`：`ScrollArea`（隐藏滚动条、96×96 视口、裁剪）内 `Text::body("已选")` 单行不因裁剪/视口宽度多折一行。

验证（worktree）：`cargo test -p gelv-ui --test text_wrap_consistency --locked` 通过（1 passed）；另跑 `runtime_layout`、`runtime_window_text`、`typography_leaf`、`text_draw` 等相关用例与 `cargo fmt --all -- --check`、`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`（见回报）。

## 遗留/决定

- 未改 `typography.md`（该文档只规定排版核心的换行/省略算法；本次是运行时/适配层的测量—绘制接线一致性，不改变排版核心语义）。
- 运行时录制槽依赖「lowering 文本工厂调用顺序 = 文本叶内容路径顺序」；已剔除文本输入叶/图像叶，若将来新增其它使用 `Box::content` 的非文本叶，需要同步加入剔除或改用显式标记。未选中 Adaptive 方案的文本叶不会被测量，槽为空且其路径被 Adaptive 翻译丢弃。
- 浮层内容文本使用每棵浮层内容树独立的 `TextWrapRecorder`；其测量/绘制宽度一致。
- 完整 workspace/全量真实窗口验证由 lead 统一跑；本次仅按基本检查 + 定向测试验证。
