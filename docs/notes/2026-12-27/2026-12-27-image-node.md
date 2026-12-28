# 2026-12-27 图像节点与适配层绘制：ImageNode/ImageMount、每窗口图像阶段与真实窗口像素探针

相关：[image-assets.md](../../design/liyunian-gelv/image-assets.md) §3–§5/§7/§8/§11、[component-runtime.md](../../design/liyunian-gelv/component-runtime.md) §6.1/§6.7、[gelv/ui README](../../../gelv/ui/README.md) §1/§3/§10/§12/§14、[2026-12-27-image-core.md](2026-12-27-image-core.md)、[2026-12-27-svg-subset.md](2026-12-27-svg-subset.md)、[2026-12-27-host-runtime.md](2026-12-27-host-runtime.md)。

本文记录 `m4-image-node`（task-50）的决定、接口、测试证据与交接。实现位于 `gelv/ui/src/image.rs`（crate 内 `ImageNode`/`ImageMount`/`ImageScene` 与单元测试）、`gelv/ui/src/adapter/image.rs`（每窗口 `ImageStage`、纹理上传/缓存、fit/圆角/祖先裁剪/占位绘制）、`gelv/ui/src/adapter/app.rs`（`UiRoot` 图像阶段接入与渲染）、`gelv/ui/src/adapter/image_test_support.rs` 与 `gelv/ui/src/testing.rs`（`testing::run_image_script` 公开测试脚本类型）、`gelv/ui/tests/image_paint.rs`、`gelv/ui/tests/image_paint_states.rs`。

## 起点与范围

- 从 main `399502a`（已含 image/SVG、host runtime 最小闭环、layout、scroll 模型等）切出 worktree `D:/Project/Liyunian-worktrees/m4-image-node`、分支 `task/m4-image-node`。完成后按新规两次 `git rebase main`：先到 `c7f2c23`（testing-extension），再因 main 前进到 `00e7ed4`（uia）再次 rebase；冲突在 `gelv/ui/src/testing.rs`（双方都在文件末尾追加：保留 main 的 ViewSession/ViewGeometry/ViewCapture 与本文的图像脚本块，并恢复 ViewSession impl 的闭合花括号）与 `gelv/ui/src/adapter/mod.rs`/`README.md`（合并保留 image 与 view_session/uia 各自内容）；最终分支线性基于 `00e7ed4`。写作用域只动 `src/image.rs`、`src/adapter/image.rs`（新增）、`src/adapter/app.rs`、`src/adapter/mod.rs`、`src/adapter/image_test_support.rs`（新增）、`src/testing.rs`（追加公开测试脚本 API 与 `build_image_scene` 小 helper）、两个新测试文件、README 与本记录；未改 `runtime.rs`/`adapter/view.rs`/`contract`/`paint.rs`/`scroll`/`layout`/`typography` 既有语义、根清单、`AGENTS.md`、roadmap/todo 或任何基线；未新增依赖。
- 交付：crate 内 Image 节点与挂载协议、每窗口图像阶段与纹理上传/绘制（真实窗口像素探针）、测试脚本入口与文档；**未**交付（明确交接）：公开 M5 `Image` 组件、运行时 `ViewHost` 对 Image 节点的挂载/回调接线、语义树 alt/装饰暴露、错误图标+“无法加载图片”文案的最终呈现。

## 决定 1：ImageNode 与 Element 集成（crate 私有）

- `ImageNode<M>` 字段：`source: Option<ImageSource>`（None = Empty）、`fit: ImageFit`（默认 Cover）、`radius: Option<Token<Length>>`、显式 `width`/`height`（dp，可缺边）、`alt: Option<String>`/`decorative: bool`、`on_load: Option<M>`/`on_error: Option<M>`；builder 方法与字段同名字段供本 crate 直接构造；实现 `ElementNode<M>`（kind = "image"），`From<ImageNode<M>> for Element<M>` 与 `Element::as_image()`（inherent impl 写在 `image.rs`，未改 `element.rs`）。
- `resolve_box(cached)`：显式宽高优先；只给一边时按固有纵横比补齐；都缺时取固有逻辑尺寸（已缓存 `ImageMetadata::logical_size()` 优先，其次 `ImageSource::logical_size()`）；都没有时报 `UiError::new("Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源")`；零/负/非有限拒绝。盒子在像素前确定，不等待加载撑开。
- `diagnostic()` 校验 alt 二选一：无 `decorative` 且 `alt` 缺失/空白 →「Image 必须提供非空 alt 或显式声明为装饰性」；`decorative()` 清 alt、`alt()` 清 decorative。语义树与可访问状态由后续语义任务消费这些属性，本切片不建语义节点。
- **公开 Image 组件交接：** 本切片不冻结公开 API。M5 批 1 或后续公开桥任务应在 `gelv_ui::image` 提供薄 `Image<M>` 构建器（字段与 `ImageNode<M>` 一一对应，返回 `Element<M>`），并由 `gelv_components` 重导出；`Image::new/decorative/fit/radius/width/height/on_load/on_error` 的契约方法映射到 `ImageNode` 的 builder。页面不能直接看到 `ImageNode`（crate 私有）。

## 决定 2：ImageMount 运行时接线协议

- `ImageMount<M>::mount(runtime, node, options)`：有来源则 `runtime.mount`（缓存命中直接 `Loaded`、无 Loading 帧），无来源保持 `Empty` 且不分配句柄；`sync(runtime, node, options)`：重建时对账——来源变化走 `set_source`、选项变化走 `set_request_options`、回调槽位更新为新节点的消息，相同来源/选项是空操作；`take_event(runtime)`：宿主每帧 `runtime.poll()` 后调用，`Load→on_load`、`Error→on_error` 至多一次（由运行时事件一次性保证），同时刷新状态快照；`set_visible` 隐藏取消/再次可见重新请求；`unmount` 取消请求、丢弃未交付事件、解除缓存固定。
- 运行时仍由调用方每窗口创建并 `&mut` 传入（不新增全局或第二套缓存）；`ImageRuntime`/`ImageSource`/`fit_image` 等公开 API 保持不变；单元测试用 `ImageMount<&'static str>` 验证事件映射、缓存命中、来源切换/卸载/隐藏的陈旧事件丢弃与失败记录重试。

## 决定 3：每窗口图像阶段与绘制（适配层）

- `ImageStage`（`adapter/image.rs`）= `ImageRuntime` + 按索引对账的 `StageItem`（`ImageMount<()>` + 节点属性 + origin/clip/解析盒子 + `ever_loading`）+ `textures: HashMap<TextureKey, Arc<RenderImage>>` + `uploads`。`show(scene, density)` 先校验全部项并解析盒子（任何一项失败不改动已挂载状态），再按索引挂载/切换来源/卸载多余索引，最后清理不再被当前 Loaded 项引用的纹理；`poll()` 调 `runtime.poll()`、刷新状态、维护 `ever_loading` 并清理纹理；`paint(render)` 产出绝对定位元素；`capture_info(render)` 读回状态、物理 `border_box`/`content_box`、`pixel_size`/`format`、`ever_loading` 与 `texture_count`/`upload_count`/运行时缓存计数；`clear_cache` 转调 `runtime.clear_cache()`。
- 纹理：`ImageBitmap` 直通 alpha sRGB RGBA8 → 逐像素交换 R/B → 直通 BGRA `image::Frame` → `gpui::RenderImage::new(vec![frame])`（不预乘、不改 alpha；GPUI 的 `decode_static_image`/`svg_renderer` 为同一约定）。纹理键 = 来源 id/version/内容哈希 + 元数据密度 bits + 像素尺寸；同键跨项/跨帧复用，卸载/来源切换/旧状态后不再存活的键被 `retain` 释放；`image::Frame` 依赖与 gpui 同版本（0.25.x，lock 对齐）。
- 绘制：`RenderContext::physical_rect` 吸附盒子与裁剪、`physical_to_logical` 映射到窗口逻辑像素；Loaded 调 `fit_image(fit, box_size, metadata.logical_size())` 得内容矩形（dp）按 `app_scale` 映射为窗口逻辑像素，`window.paint_image(bounds=盒子, image_bounds=内容矩形, Corners::all(radius_logical), image, 0, false)`——bounds 交集裁剪 Cover 溢出，四角半径来自 `radius token → RenderContext::radius_px(dp, w, h) → physical_to_logical`；祖先裁剪（`ImageSceneItem::clip`）映射为与 Box/文本相同的物理像素吸附 `overflow_hidden` 容器。
- 占位：Loading 画 `color.bg.subtle` 的 `div` 表面（圆角随 radius token，无边框、无动画）；Error 在同表面外加 1dp `color.danger.default` 边框（`border.1` 经 `RenderContext::border_px` 至少 1 物理像素）；Empty 不产出元素但保留盒子；占位/边框随主题 token 变化，Loaded 图像像素不随主题变化；盒子由 `resolve_box` 在挂载前确定，四态与来源切换不变。错误图标与“无法加载图片”短文案由 M5 `Image` 组件/语义层叠加（本切片只保证语义表面、边框与盒子）。
- `UiRoot` 集成：新增 `image_stage: Option<ImageStage>`、`last_image_error`、测试闸门 `image_gate`；`set_image_scene(Some(scene))` 按当前有效 `UiScale` 作 density 展示场景（首次创建阶段；`None` 清空并卸载/释放纹理）；`render` 开头 `stage.poll()`，末尾按当前主题/缩放 `stage.paint()` 并追加到根 div（图像绘制在 Box/文本之后）；`capture_image_info(window)` 供测试读回。真实窗口脚本（`adapter/image_test_support.rs`）总是安装 `ImageDecodeGate`（默认放行），`CloseGate`/`ReleaseGate` 步骤可稳定捕获 Loading 占位；等待均有超时上限。

## 决定 4：测试脚本入口（仅 test-support）

- `testing::run_image_script(steps: Vec<ImageRunStep>) -> Result<ImageRenderSession, UiError>`；公开测试类型：`ImagePaintItem`（source/fit/radius/origin/width/height/clip/decorative/alt，`new`/`empty` 构造）、`ImageRunStep::{Theme, Show, WaitSettled, NextFrame, CloseGate, ReleaseGate, ClearCache, Capture}`、`ImageItemReport`、`ImageRenderCapture`、`ImageRenderSession`。`Show` 前必须先 `Theme`；`Show` 同时设置背景 Box 场景与图像项并做挂载对账；`Capture` 先等一帧（保证 render 已 poll）再 `render_to_image` + 读回；一个测试二进制只启动一次真实窗口。`build_image_scene` 把夹具转成 `ImageScene`（校验 alt/装饰二选一）。
- 约束：`UiRoot` 图像阶段不在每帧自动请求下一帧；测试脚本按步骤驱动帧。后续运行时接线应在存在 Loading 项或通道有完成时请求帧（或由计时器/完成唤醒），避免停留在 Loading 占位。

## 测试证据（自测，最终代码上实跑）

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过（exit 0） |
| `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` | 通过（exit 0） |
| `cargo test -p gelv-ui --locked --lib --test api_surface --test image_source --test image_runtime --test image_geometry --test image_svg --test image_paint --test image_paint_states --test public_api` | 通过；`gelv-ui` 单元测试 244 passed（含 `image`/`adapter::image` 新测试），`api_surface` 16 passed，`image_source` 8、`image_runtime` 10、`image_geometry` 3、`image_svg` 18、`image_paint` 1、`image_paint_states` 1、`public_api` 4、`box_core` 10 passed |

- 探测稳健性：纹理四边形最外沿（尤其是角点）偶发受 GPU/图集过滤与帧时序影响；对纹理内容的角点断言统一内缩 4px（近角像素），占位/边框/圆角/裁剪仍探测外沿。一次多二进制连跑的 `image_paint_states` 在切换后 (40,40) 最外沿出现红蓝混合，单独复跑 4/4 通过，随后按上述方式收紧了探针。
- `tests/image_paint.rs`（真实窗口）：PNG 纯红、半透明蓝 PNG 与 `BG_CANVAS` 的 sRGB source-over 期望（容差 2）、JPEG 纯绿、WebP 纯蓝、GIF 首帧纯黄、SVG 左半品红/右半青；Cover 内容矩形 `(-20,100,160,80)` 与盒外不画、Contain `(120,120,80,40)` 上下留空、Original 不放大 `(260,160,80,40)`；`RADIUS_4` 圆角外左上角为背景、中心/直边中点/近角内侧画内容，直角左上角为内容；祖先裁剪内画/裁剪外不画；深色主题下几何与像素不变、半透明半透明像素与深色背景重新混合；100%→200%：SVG 像素 40×40→80×80 且边界处像素在 39/40 处仍清晰分色，PNG 保持源 8×8 像素。
- `tests/image_paint_states.rs`（真实窗口）：Error/Empty→（CloseGate）Loading/Empty/Error→ReleaseGate Loaded→深色主题→深色 Loading→Loaded 的状态序列；三项 border box 跨状态/主题恒为 (40/140/240,40,64,64) 且第四项 (340,40,64,64) 稳定；Loaded 才有 `content_box`/`pixel_size`；Error 表面 `BG_SUBTLE` + 角落 `DANGER_DEFAULT` 边框（浅/深色各自 token），Loading 表面 `BG_SUBTLE` 无边框（浅/深色），Empty 为背景色；切换红→蓝来源后中心与角落为蓝色、旧红不残留、`texture_count` 保持 1 且 `upload_count` 只增 1、运行时缓存保留；卸载全部后 `texture_count=0`；同来源再次挂载缓存命中直接 `Loaded`、`ever_loading=false`、仍上传一次纹理；全部卸载后 `ClearCache` 使 `runtime_cache_entries=0`。
- `src/image.rs` 单元测试：`resolve_box` 显式/缺边补齐/声明逻辑尺寸/缓存元数据/缺失错误原文/非法尺寸；alt 与装饰性诊断、`Element` 转换与 `as_image`；`ImageMount` 挂载→Loaded 的 `on_load` 恰好一次、再取为 None、同源 sync 空操作、卸载后同源挂载缓存命中直接 Loaded 并交付一次；坏来源 `on_error` 一次、失败记录命中直接 Error、来源切换后旧 `on_error` 不落到新来源、立即卸载后句柄失效且无事件、隐藏取消不交付、再次可见按缓存 Loaded 交付一次。
- `src/adapter/image.rs` 单元测试：直通 RGBA→直通 BGRA（交换 R/B、不预乘、alpha 不变）。既有 `image_source`/`image_runtime`/`image_geometry`/`image_svg` 保持通过；另抽检 `box_core`（10）、`elevation`（2）、`screenshots`（2）、`text_draw`（1）全部通过；Box/文本/抬升基线未改。

## 余项与交接

- **运行时挂载接线**（`runtime.rs`/`adapter/view.rs`，未在本任务写作用域）：`check_mountable` 仍只接受 Box/Text，`ViewHost` 尚未挂载 `ImageNode<M>`。接入方需要：识别 `Element::as_image()`；每窗口持有 `ImageRuntime`（或复用 `ImageStage` 并泛化到 M）；重建时按元素身份/索引用 `ImageMount<M>::sync` 对账并更新 on_load/on_error 消息；每帧 `runtime.poll()` 后 `take_event` 发消息（`MessageSender<M>`），有 Loading 项/完成时请求帧；卸载/节点移除时 `unmount`；绘制复用 `adapter/image.rs` 的纹理/占位/fit/圆角/祖先裁剪路径（可把 `ImageStage` 泛化为 `ImageStage<M>` 或拆出无消息纹理/绘制 helper）。
- **M5 `Image` 组件**：公开 `Image` 包装 `ImageNode<M>`（构建器与契约 `Image::new/decorative/fit/radius/width/height/on_load/on_error` 一一对应）；信息性 alt/装饰语义树、错误图标+短文案、loading/error 占位在组件/语义层叠加（本切片 Error 只有 danger 边框与中性表面）；`Image` 不聚焦、不进入 Tab、无点击。
- **未做**：语义节点与 UIA 映射；图标集与错误图标；主题切换重绘以外的动效（无）；尚未接入的 `ImageStage` 自动帧调度；`Image` 组件公开 API 冻结。
- 合并前若 main 前进，按新规 `git rebase main`（不 merge main）并重跑本任务自测；审查通过后由本 agent `git merge --no-ff task/m4-image-node`，清理 worktree、保留分支、不 push。
