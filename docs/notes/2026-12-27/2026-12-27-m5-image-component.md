# 2026-12-27 M5 图像组件、错误占位 chrome 与图像语义记录：gelv_components::Image<M>、paint_icon 失败提示与 SemanticRecordKind::Image

相关：[component-api 契约](../2026-12-26/2026-12-26-component-api-contract.md) §5.1 `Image`/§3.2/§3.7、[image-assets.md](../../design/liyunian-gelv/image-assets.md) §4/§8、[gelv/ui README](../../../gelv/ui/README.md) §14/§17、[gelv/components README](../../../gelv/components/README.md)、[2026-12-27-image-leaf.md](2026-12-27-image-leaf.md)、[2026-12-27-image-runtime.md](2026-12-27-image-runtime.md)、[2026-12-27-components-batch1.md](2026-12-27-components-batch1.md)。

本文记录 `m5-image-component`（task-67）的决定、接口、测试证据与交接。实现位于 `gelv/components/src/image.rs`（`Image<M>` 转发 `gelv_ui::image::ImageView<M>`）、`gelv/components/src/lib.rs`（重导出 `Image`/`ImageSource`/`ImageFit`）、`gelv/ui/src/runtime.rs`（仅 `FrameImageItem` 文档注释与图像语义记录单元测试；`SemanticRecordKind::Image { name, decorative }`、`rebuild_semantic_records` 图像记录循环与 `rect` 字段由已合入的 `m4-runtime-uia` 提供，rebase 后原样保留）、`gelv/ui/src/adapter/image.rs`（Error 占位 chrome 几何/图标绘制/文案几何、`ImageStage::error_items`）、`gelv/ui/src/adapter/view.rs`（ViewRoot 错误 chrome 追加与字体目录按需准备），测试/守卫位于 `gelv/components/tests/*` 与 `gelv/ui/tests/*`。

## 起点与范围

- 从 main `5228a26`（image-leaf 已合入）建 worktree `D:/Project/Liyunian-worktrees/m5-image-component`、分支 `task/m5-image-component`；随后 `git rebase main` 快进到 `5264392`（m5-batch2 输入组件合入）后实现；完成后 main 前进到 `ef01e7f`（m5-batch3 组织与集合前半，且已含 `m4-runtime-uia` 语义树运行时：`SemanticRecordKind::Text/Image`、`semantics_runtime::emit_image`、`runtime_semantics`、`ViewSession` 语义快照），本任务 `git rebase main` 解决冲突后再按 lead 新流程 `git rebase integrate`（`097740e`，规则文档提交）——分支线性，基于 `integrate`。
- 交付：a) `gelv_components::Image<M>`（component-api §5.1 精确签名，一对一转发 `ImageView<M>`；`ImageSource`/`ImageFit` 根重导出）；b) 组件守卫/样例/trybuild/真实窗口行为测试/README；c) 图像语义记录验证（布局叶 `SemanticRecordKind::Image { name, decorative }` 已由 `m4-runtime-uia` 的 `rebuild_semantic_records` 提供，本任务补单测 `image_leaves_export_semantic_records_with_alt_and_decorative_flag`；语义树由 `semantics_runtime` 从元素树建 `Role::Image`/隐藏）；d) Error 占位盒内画 `error` 图标（`color.danger.default` 矢量）+ 空间允许时「无法加载图片」短文案（盒子/相邻布局不变）。
- 未交付（交接）：error 状态的非 live「加载失败」描述（`semantics_runtime::emit_image` 目前 `description: None`，且图像节点在语义构建时读不到运行时 Error 状态——需语义层接图像状态，属 runtime-uia/语义层缺口）；真实 UIA/Narrator 门禁；加载/失败的 live 播报（设计为不自动播报）；`Image` 组件的真实图库/远程策略（由上层负责）。

## 决定 1：`gelv_components::Image<M>`（§5.1 精确签名，转发 ImageView）

- `pub struct Image<M: Clone + 'static> { view: ImageView<M> }`（不新增节点/不重建布局逻辑）：`new(source: ImageSource, alt: impl Into<AccessibleName>)`、`decorative(source)`、`fit(ImageFit)`（默认 Cover）、`radius(Token<Length>)`（默认 `tokens::RADIUS_3`，构造时显式设以固定组件默认）、`width(SizeRule)`、`height(SizeRule)`（默认 Hug，转发 `ImageView` 的闭集规则）、`on_load(M)`、`on_error(M)`；`impl Into<Element<M>>`（孤儿规则下按契约 §3.2 只实现 `Into`；`From` 在 `gelv_ui::image::ImageView` 已提供）。不可聚焦、不接收指针、无点击。
- alt 规则：`Image::new` 经 `AccessibleName`（`From<&str>`/`From<String>` 空或仅空白在构造处 panic「可访问名称不能为空或仅空白」；动态文本用 `AccessibleName::new` 拿可读 `UiError`）；`decorative(source)` 不接收 alt；`ImageView`/`ImageNode` 的诊断「Image 必须提供非空 alt 或显式声明为装饰性」保持不变（公开入口不会产生缺 alt 的节点）。
- `gelv_components/src/lib.rs`：`mod image;`、`pub use gelv_ui::image::{ImageFit, ImageSource};`、`pub use crate::image::Image;`。页面经 `gelv_components::{Image, ImageSource, ImageFit}` 使用；低层 `ImageView` 仍在 `gelv_ui::image`（不重导出，页面组件入口唯一）。
- 组件守卫同步：`api_surface` 的 `PUBLIC_FILES` 加 `image.rs`（rebase 合并批 3 的 `list_row.rs`/`tabs.rs` 后共 17 项）、`STYLE_SURFACE_FILES` 加 `image.rs`（共 14 项）、签名白名单加 `ImageSource`/`ImageFit`、导出快照加 `Image`/`ImageFit`/`ImageSource`（含批 3 新名字共 57 个根名字）、README 名单与文件清单加 Image 项；`compile_fail` 增加 `fail_image_raw_style.rs`（`.width(120.0)`/`.radius(4.0)` 类型不符，stderr 已生成）与 `pass_image_public_api.rs`（调用形状，不打开窗口）。
- 测试：`component_api_samples` 在批 1 组合视图（邮件列表：收件人头像信息性 Image + 附件缩略图装饰性 Image）中加入 Image，并新增 `image_component_samples_alt_rules_and_contract_shape`（全链式可调项、作为 HStack 子项、默认值、动态 AccessibleName、空/仅空白字面量 panic 消息、空白来源 id 的 `UiError`）；`component_tokens` 新增 `image_default_radius_and_size_tokens_resolve_from_theme`（四 profile：`RADIUS_3`=radius.3=6dp、`SPACE_8`=48dp、`SPACE_9`=64dp；默认 Image/头像/装饰缩略图在四主题静态校验）；新真实窗口 `tests/image_behavior.rs`（见测试证据）。

## 决定 2：图像语义记录（alt/装饰性；沿用已合入的 runtime-uia 实现，本任务补测试）

- 起点时 integrate/main 尚无 `SemanticRecordKind::Image`，本任务最初在 `runtime.rs` 增加该变体、`FrameImageItem` 的 `box_path`/`laid_path` 字段与 `rebuild_semantic_records` 图像记录循环。rebase 到 `ef01e7f` 时 main 已由 `m4-runtime-uia` 合入同形状但更完整的实现：`SemanticRecordKind::Image { name: Option<String>, decorative: bool }`、`SemanticRecord.rect`、3.5 图像记录循环（`box_path = origin_box_path(&item.key)`、`laid_path = translate_path(...)`、`rect = semantic_visible_rect(item.border_box, item.clip, viewport)`，`attrs = mount.semantics` 同身份合并）。冲突按「取 main 实现」解决：`FrameImageItem` 不保留本任务曾加的 `box_path`/`laid_path` 字段，`rebuild_semantic_records` 用 main 的循环；本任务在 `runtime.rs` 只剩 `FrameImageItem` 文档注释更正与单元测试。
- 语义树消费（`m4-runtime-uia`，已合入）：`semantics_runtime::emit_image` 从元素树的 `ImageNode` 读取 `decorative`/`alt`：信息性 → `Role::Image` + alt 名称（loading/loaded/error 全部状态保留）；`decorative: true` 或空 alt → 不建节点（全部状态隐藏）；`runtime_semantics::build_frame` 用 `semantic_records` 的 `rect` 给节点 bounds，根图像 bounds 取视口（`semantic_image_root_alt_or_decorative_and_text_root_keep_window_bounds` 覆盖）；布局叶记录由 `semantic_records()` 读回。
- 本任务单元测试 `runtime::tests::image_leaves_export_semantic_records_with_alt_and_decorative_flag`：HStack 内信息性 `ImageView::new(source, "收件人头像")` 与装饰性 `ImageView::decorative(source)` 的首次布局叶记录 `key` 为 `/0`、`/1`，`Image { name: Some("收件人头像"), decorative: false }` 与 `Image { name: None, decorative: true }`，`box_path == [0]`、`laid_path == Some([0])`；未选 Adaptive 方案的图像不在 `image_items`、无记录。
- 缺口：`emit_image` 的 `description` 为 `None`，error 状态没有额外的非 live「加载失败」描述（设计验收项；需语义层可见图像运行时状态后再接）；加载/失败不自动 live 播报。

## 决定 3：Error 占位 chrome（error 图标 + 空间允许时「无法加载图片」短文案）

- 依据 image-assets §4/§8：失败图标取图标集 `error` 的语义色（`color.danger.default`）、空间允许时加「无法加载图片」短文案，让颜色之外的形状与文字共同表达失败；极小盒只保留可辨识图标；错误文案使用满足对比度的语义角色；不改盒子尺寸/相邻布局；装饰性失败视觉占位仍显示但语义隐藏。
- 几何（`adapter/image.rs::error_chrome_geometry`，全部在既有 border box 内）：短边 < `space.4`=12dp 不画 chrome（保留表面+边框）；内边距 `space.3`=8dp（短边 < `size.icon.md`(20)+2×8=36dp 时取 `space.2`=4dp）；图标边长 = min(`size.icon.md`=20dp, 短边 − 2×内边距)，< `space.3`=8dp 不画；宽 ≥ `space.10`=96dp 且高 ≥ `space.8`=48dp 时显示短文案（图标在上居中、文案在下居中，文案原点 `(x+padding, y+padding+icon+space.2)`、最大宽 `宽−2×padding`），否则只保留居中图标。`error_wants_label(theme, item)` 供 ViewRoot 预判是否需要字体目录。
- 绘制：`ImageStage::error_items()` 返回 Error 状态项的窗口 border box（含滚动平移后的 laid 盒）与 `effective_clip`；ViewRoot 在基础场景/文本/图像元素之后追加 `adapter::image::error_chrome(&render, &error_items)` 的图标元素（`canvas` + `adapter::icon::paint_icon(window, bounds, Icon::Error, danger.default)`，绝对定位、与占位表面同一套 `physical_rect`/`physical_to_logical` 逻辑，有 `clip` 时包 `overflow_hidden` 容器）与短文案（`Text::caption("无法加载图片").tone(TextTone::Primary).align(TextAlign::Center)` 经 `render_text_scene` 排版，`TextSceneItem { origin, max_width, clip: label.clip }`；`Tone::Primary` 选语义正文色以保证在 `bg.subtle` 上的对比度，图标/边框用 danger.default）。文案排版需要字体目录：仅当存在足够大的 Error 盒时在 `render` 内按需 `ensure_catalog()`；短文案排版失败经 `paint_failure` 转为运行时错误。
- 表面/边框不变：原 `placeholder()` 仍画 Loading（`BG_SUBTLE` 无边框）与 Error（`BG_SUBTLE` + 1dp danger 边框）表面；chrome 仅叠加在盒内。`UiRoot` 图像脚本/`image_paint_states` 走原有 `ImageStage::paint` 路径（不经过 ViewRoot chrome；既有 UiRoot Error 表面/边框断言保持通过）。`ViewHost` 图像根、布局内图像叶（含 HStack/Grid/Adaptive/SplitPane/ScrollArea）均经过 ViewRoot chrome。
- 既有 ViewHost 图像测试更新：`runtime_image` 的 64×64 Error 盒原来断言中心 `(32,32)` == `BG_SUBTLE`，现中心是 error 图标墨迹 → 改为 `(10,10)` 表面 + 断言中心与表面有 >8 差值的图标墨迹；`runtime_image_layout` 的 48×48 Error 盒把 `(24,24)` 表面探针改为 `(8,24)`，并增加图标区域（14..34）内含 >20 个非表面像素的墨迹计数。`image_paint_states`（UiRoot 脚本）不受影响。

## 测试证据

rebase 前（基于 `5264392` 的实现，`e19e516`）在任务 worktree 实跑完整相关测试集；rebase 到 `ef01e7f`/integrate 后按 lead 新流程只重跑基本检查与少量针对性测试（其余由 lead 在 integrate 收口时统一验证）。

### rebase 前实跑（`e19e516`）

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy -p gelv-ui -p gelv-components --all-targets --all-features --locked -- -D warnings` | 通过 |
| `cargo test -p gelv-components --locked --lib --test api_surface --test component_api_samples --test component_tokens --test image_behavior --test compile_fail` | 通过：`api_surface` 5；`component_api_samples` 7（含新 Image 用例）；`component_tokens` 6（含新 Image token 用例）；`image_behavior` 1（6.0s）；`compile_fail` 1（约 185s，含 `fail_image_raw_style.rs` 生成 stderr 与 `pass_image_public_api.rs`） |
| `cargo test -p gelv-ui --locked --lib --test runtime_image --test runtime_image_gate --test runtime_image_scale --test runtime_image_frames --test runtime_image_layout --test runtime_image_layout_size --test image_view --test image_source --test image_runtime --test image_geometry --test image_svg --test image_paint --test image_paint_states --test api_surface` | 通过：库单测 318（含新增 `image_leaves_export_semantic_records_with_alt_and_decorative_flag`）、`api_surface` 20、`runtime_image` 1（12s）、`runtime_image_layout` 1（15.7s）、其余各 1/2/3/8/10/18 等（见下） |
| 组件回归 `component_behavior`/`component_behavior_batch2` | 见最终自测（未改交互/状态层；`view.rs` 仅在图像根/布局图像路径上新增错误 chrome 追加，Button/Icon 等无图像视图不进入 chrome 分支） |

- `tests/image_behavior.rs`（真实窗口 `ViewSession`，`gelv_components::Image`）：Mail 视图内 HStack gap 16dp：信息性头像（48×48 红、alt「发件人头像」、on_load/on_error）与装饰性缩略图（32×32 绿、on_load）——`on_load` 各一次（日志 `[avatar-loaded, decor-loaded]`）、几何 `/0/0`=(0,0,48,48)、`/0/1`=(64,0,32,32)、红/绿中心像素、默认 `RADIUS_3` 圆角外为背景、圆角内近角为红、gap 区域为背景；Ping 重建不重复 `on_load`、像素/几何不变；Error 视图（96×48 坏来源，`on_error` 一次）：盒内上部图标区域（38..58, 8..28）墨迹 >20、下部文案区域（8..88, 32..48）墨迹 >20、`(8,8)` 为 `BG_SUBTLE`、顶部 `(48,0)` 为 danger 边框、`(0,0)` 圆角外为背景、盒子 96×48 不变；Ping 后 `on_error` 不重复、图标/文案仍在；TinyError（24×24 圆角全圆、新坏来源，`on_error` 一次）：只保留居中图标（图标区域 (5..19,5..19) 墨迹 >8）、`(1,12)` 为 `BG_SUBTLE` 表面、圆角外为背景、盒子 24×24 不变。
- `tests/component_api_samples.rs` / `component_tokens.rs` / `api_surface.rs` / `compile_fail.rs`：见决定 1。
- `gelv/ui`：`runtime::tests::image_leaves_export_semantic_records_with_alt_and_decorative_flag` 断言 HStack 中信息性/装饰性 ImageView 记录为 `Image { name: Some("收件人头像"), decorative: false }` 与 `Image { name: None, decorative: true }`，`box_path`/`laid_path` 为 `[0]`；原有 `image_leaf_box_rules_*`/`image_root_node_*` 保持通过；`runtime_image` 与 `runtime_image_layout` 的 Error 探针按决定 3 更新后通过；`image_paint`/`image_paint_states`（UiRoot 脚本，无 chrome）保持通过。

## 冲突与限制

- rebase 到 `ef01e7f`/`097740e` 的冲突解决：`runtime.rs` 取 main 的 `Text`/`Image` 变体、3.5 图像记录循环与语义测试块，本任务测试追加在 tests 模块末尾；`gelv/components/src/lib.rs`、`tests/api_surface.rs`、`tests/compile_fail.rs`、`tests/component_api_samples.rs`、`tests/component_tokens.rs`、`README.md` 保留批 3（`ListRow`/`Tabs`/滚动重导出）并并入 Image 项（导出数 57、`PUBLIC_FILES` 17、`STYLE_SURFACE_FILES` 14）；`view.rs`/`adapter/image.rs`/`runtime_image*.rs`/`gelv/ui/README.md` 自动合并。未改 `semantics_runtime`/`runtime_semantics`（runtime-uia 已交付的语义树实现保持不动）。
- 限制：error 状态无非 live 描述（`semantics_runtime::emit_image` 的 `description: None`，需语义层接图像状态）；`adapters` 的错误 chrome 在 ViewRoot 路径，`UiRoot` 图像脚本（`image_paint_states`）只画表面/边框/占位不含 chrome；`Image` 组件无 `empty` 构造（契约只给 `new`/`decorative`；无来源占位由上层组合或运行时 `ImageNode::empty()` 测试路径覆盖）；Error 文案用 `TextTone::Primary`（在 `bg.subtle` 上满足对比度；若设计改为 danger 文本只需改 `view.rs` 一处 `TextTone`）；`error` 图标由 `adapter::icon::paint_icon` 直接画在 Error 占位盒内（不依赖 `IconGlyph` 运行时节点接线）；短文案只在宽 ≥96dp 且高 ≥48dp 的盒内显示，极小盒仅有图标（语义/描述由 uia 提供）；`UiRoot` 图像脚本（`image_paint_states`/`run_image_script`）不含 runtime chrome。
- rebase 后基本检查与针对性测试见下表（lead 新流程只要求 fmt + check/clippy + 少量便宜针对性测试）：

| 检查（rebase 后 `cc81868` 上） | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过（exit 0） |
| `cargo clippy -p gelv-ui -p gelv-components --all-targets --all-features --locked -- -D warnings` | 通过（exit 0，两个 crate 含全部测试目标） |
| `cargo test -p gelv-ui --locked --lib`（含 `image_leaves_export_semantic_records_with_alt_and_decorative_flag` 与 main 的语义/文本测试） | 通过：326 passed；`gelv-ui --test api_surface` 20 passed |
| `cargo test -p gelv-components --locked --test api_surface --test component_api_samples --test component_tokens` 与 `gelv-ui --test api_surface` | 通过：`api_surface` 5、`component_api_samples` 9、`component_tokens` 7 |
| 针对性真实窗口：`gelv-ui --test runtime_image --test runtime_image_layout`、`gelv-components --test image_behavior` | 通过：`runtime_image` 1（7.24s）、`runtime_image_layout` 1（9.92s）、`image_behavior` 1（4.33s） |

- rebase 前自测命令：`cargo fmt --all -- --check`；`cargo clippy -p gelv-ui -p gelv-components --all-targets --all-features --locked -- -D warnings`；`cargo test -p gelv-components --locked --lib --test api_surface --test component_api_samples --test component_tokens --test image_behavior --test compile_fail`；`cargo test -p gelv-ui --locked --lib --test runtime_image --test runtime_image_gate --test runtime_image_scale --test runtime_image_frames --test runtime_image_layout --test runtime_image_layout_size --test image_view --test image_source --test image_runtime --test image_geometry --test image_svg --test image_paint --test image_paint_states --test api_surface`。
