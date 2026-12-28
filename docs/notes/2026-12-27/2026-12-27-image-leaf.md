# 2026-12-27 图像布局叶与公开低层图像元素原语：ImageView<M>、image_leaf_box、FrameImageItem 与 ImageStage 身份对账

相关：[image-assets.md](../../design/liyunian-gelv/image-assets.md) §3/§4、[component-runtime.md](../../design/liyunian-gelv/component-runtime.md) §6.7、[component-api 契约](../2026-12-26/2026-12-26-component-api-contract.md) §5.1 `Image`、[gelv/ui README](../../../gelv/ui/README.md) §1/§12/§14/§17/§18、[2026-12-27-image-runtime.md](2026-12-27-image-runtime.md)、[2026-12-27-runtime-interaction.md](2026-12-27-runtime-interaction.md)。

本文记录 `m4-image-leaf`（task-62）的决定、接口、测试证据与交接。实现位于 `gelv/ui/src/image.rs`（公开 `ImageView<M>`、`ImageNode` 的 `width_rule`/`height_rule`、`image_leaf_box`/`image_root_node`/`ImageIntrinsicKey`）、`gelv/ui/src/runtime.rs`（`FrameImageItem`、`MountState.images`、`RuntimeHook` Image 分支、`layout_frame` 图像叶收集、`clear_frame`/图像项与固有尺寸表、`MountCheckHook` 接受图像叶）、`gelv/ui/src/adapter/image.rs`（`ImageStage` 身份键对账、`show_layout`、`intrinsics` 记录）、`gelv/ui/src/adapter/view.rs`（`sync_layout_images`、`ensure_image_stage`、`sync_image_root` 根规则换算/固有尺寸同步、布局根绘制顺序），测试位于 `gelv/ui/tests/runtime_image_layout*.rs` 与 `tests/image_view.rs`，守卫在 `tests/api_surface.rs`/`tests/compile_fail.rs`/`tests/ui/`。

## 起点与范围

- 从 main `9bd3b9c` 建 worktree `D:/Project/Liyunian-worktrees/m4-image-leaf`、分支 `task/m4-image-leaf`。完成后按新规 `git rebase main` 到 `719604d`（scroll-wiring 合入，另含 view-geometry 与 components 批 1）：冲突在 `gelv/ui/src/runtime.rs`（`frame_geometry_clone` 与新增 `set_image_intrinsics`/`image_items` 相邻，保留两边方法）与 `gelv/ui/tests/compile_fail.rs`（保留 icon_glyph 与 image_view 两组用例）；`adapter/view_session.rs` 自动合并为 `root_image` + `frame_geometry_clone`（Image 根读回为空，布局根按运行时给出的元素身份路径几何），`README.md` 自动合并。rebase 后 `runtime_image_layout` 的 Adaptive 几何节点路径由布局索引 `/0/0` 改为元素身份路径 `/2/0`（Expanded 方案在 lowered 子项位置 2；未选方案无节点），并补 ScrollArea 内图像叶的滚动/裁剪阶段（见测试证据）。
- 交付：a) 图像作为布局叶嵌套在 HStack/VStack/Grid/Adaptive/SplitPane 中（公开 `ImageView` 构建器 + `RuntimeHook` lowering + `layout_frame` 收集 + `ImageStage` 身份对账/复用纹理/fit/圆角/占位/回调）；b) 公开低层图像元素原语 `gelv_ui::image::ImageView<M>`（M5 `Image` 组件一对一转发目标）及守卫/样例/文档。
- 未交付（交接）：M5 `Image` 组件本身（`gelv_components`）、alt/装饰语义树与 `semantic_records` 的 uia 消费、错误图标/“无法加载图片”文案/live region、带裁剪的祖先容器（ScrollArea/浮层等其它 lane 接入后自动生效）。

## 决定 1：公开低层原语 `ImageView<M>`（命名与 API）

- 命名 `gelv_ui::image::ImageView<M>`（不是 M5 组件名 `Image`；页面经 `gelv_components` 的 `Image` 使用）。`pub struct ImageView<M: Clone + 'static>` 包装 crate 私有 `ImageNode<M>`（不新增第二套节点）；`From<ImageView<M>> for Element<M>`。
- 构造器与可调项与 component-api §5.1 `Image` 一一对应：`new(source: ImageSource, alt: impl Into<AccessibleName>)`、`decorative(source)`、`fit(ImageFit)`（默认 `Cover`）、`radius(Token<Length>)`（默认 `tokens::RADIUS_3`，与契约一致；`ImageNode`/内部根测试默认仍是直角 `None`）、`width(SizeRule)`、`height(SizeRule)`、`on_load(M)`、`on_error(M)`。图像不可聚焦、不接收指针、无点击。
- alt 规则沿用 `AccessibleName`：`new` 接收 `impl Into<AccessibleName>`（`From<&str>`/`From<String>` 空或仅空白时 panic 并给出「可访问名称不能为空或仅空白」，动态文本用 `AccessibleName::new` 拿到可读 `UiError`）。因此公开原语不会产生缺 alt 的节点；节点诊断「Image 必须提供非空 alt 或显式声明为装饰性」仍由 crate 内 `ImageNode::alt("   ")` 用例覆盖。M5 `Image::new(source, alt)` 直接转发 `AccessibleName`。
- 迁移出 `image.rs` 的 crate 内辅助：`ImageNode::width_rule/height_rule` builder（规则优先并清 legacy dp）、`image_root_node`（根 SizeRule 换算）、`image_leaf_box`（布局叶 lowering + 叶度量）、`ImageIntrinsicKey`/`image_intrinsic_key`（已加载来源 id/version/内容哈希 → 固有逻辑尺寸；`ImageSource` 未实现 `Hash`，不为此扩展公开 trait 面）。
- 守卫：`api_surface` 新增 `image_view_builder_exposes_only_contract_controls`（公开方法集合恰好 `new/decorative/fit/radius/width/height/on_load/on_error`；签名去掉 `Token<...>` 后只允许 `ImageView/M/ImageSource/AccessibleName/impl/Into/ImageFit/SizeRule/self/mut`；并要求 `From<ImageView<M>> for Element<M>` 存在）。`compile_fail` 新增 `fail_image_view_raw_size.rs`（`.width(120.0)`/`.radius(4.0)` 类型不符，stderr 已生成）与 `pass_image_view_public_api.rs`（调用形状；不打开窗口）。

## 决定 2：尺寸规则与盒子先于像素

- `ImageView::width/height` 是闭集 `SizeRule`；默认 `Hug`。语义矩阵（`image_leaf_box`，盒子在 lowering 时确定、像素永不参与）：
  - `Hug`/`Hug`：固有逻辑尺寸（宽、高都取自固有尺寸）。
  - `Fixed(token)` + `Hug`：宽取主题长度 dp；未显式一侧的 `Hug` 在 lowering/Box 测量时按固有纵横比补齐（高=宽÷纵横比）。
  - `Hug` + `Fixed(token)`：高取主题长度 dp；宽按纵横比补齐（宽=高×纵横比）。
  - `Fill(weight)` + `Hug`：宽由父布局分配；高在 Box 的 Hug 高度测量中按内容约束里的实际内容宽与纵横比计算（`ImageLeafMeasure::height_from_width`）。
  - `Hug` + `Fill(weight)`：宽取固有宽；高由父布局分配。
  - `Fill`/`Fill`：两轴都由父约束分配；叶度量只用于无界 Fill 回退（`overflow.unbounded_fill`）与固有宽度报告。
  - `Fixed`/`Fixed`（或 legacy 显式 dp 两侧）：按规则尺寸，不强制纵横比；内容按 `fit`（Cover/Contain/Original）裁剪或留白。
  - 无固有尺寸（来源无声明、无缓存元数据）：`Fixed`/`Fixed`（或两轴 `Fill`）仍可确定盒；任何需要固有尺寸/纵横比的 `Hug` 组合返回统一错误「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」。
  - legacy dp（`ImageNode::width/height(f64)`，仅 crate 内/测试与 `test_image_element` 使用）：两侧按显式 dp（经 `resolve_box` 的纵横比规则）落到 Hug 叶的目标尺寸；`ImageView` 不再暴露裸数字。
- 实现：`image_leaf_box` 生成 `Box` 叶：`Fixed(token)` 直接作为 Box 宽度/高度规则（由 Box 的主题长度解析）；`Fill(weight)` 作为 Box 规则交父布局；`Hug`/legacy 用 `SizeRule::Hug` + `ImageLeafMeasure`（回报 `hug_w`、`hug_h`、`height_from_width`、固有宽度 `IntrinsicSize`；`baseline` 无内容基线、`has_baseline=false`；图像不产生溢出诊断）。Box 的 min/max/可用约束继续生效（父容器可夹紧 Hug 尺寸）。
- 固有逻辑尺寸来源优先级：每窗口 `ImageStage` 已加载来源记录（`intrinsics`，来自已解码元数据 `logical_size`）→ `ImageSource::logical_size()`（声明逻辑尺寸）；两者都没有才报错。`ViewRoot` 在每次图像阶段 `poll` 后把 `intrinsics` 克隆写入 `RuntimeCore::set_image_intrinsics`，供下一帧 lowering 使用（首帧尚无缓存元数据时依赖声明逻辑尺寸或显式规则；与根图像首帧 `resolve_box(None)` 同口径）。
- 根位置 `ImageView`（独立 Image 根）：`image_root_node` 把规则换算为显式 dp（`Fixed`→主题长度 dp、`Fill`→视口对应 dp、`Hug`→不设显式边用固有/纵横比），再交现有 `resolve_box`；根 `Fill` 宽 + `Hug` 高按视口宽与纵横比，`Hug` 宽 + `Fill` 高按视口高与纵横比（与布局叶规则略有差异，因为根以视口为唯一约束，记录于此）。
- `check_mountable`/`MountCheckHook`：图像叶类别只判可挂载（`MountCheckHook::lower` 对 `ImageNode` 返回占位 `Box`），真正盒子解析在 `layout_frame` 的 `RuntimeHook::lower` 里进行并以可读 `UiError` 结束宿主（错误时机与根图像首帧相同：不是开窗前）。
- 布局叶包盒后仍是普通 Box：`ViewGeometry` 中图像叶以 Box 节点出现（border/padding/content box 同值、clipped 由有效裁剪给出）；根图像仍无几何节点（未加 `ViewNodeKind::Image`）。

## 决定 3：运行时 lowering、身份与 ImageStage 对账

- `RuntimeHook::lower` 新增 Image 分支（位于语义包装/作用域/Pressable 分支之前，`any.downcast_ref::<ImageNode<M>>()`）：`image_leaf_box(image, self.theme, self.image_intrinsics)?` 得 Box 叶；把 `{key: access_key(access), node: image.clone(), box_path}` 推入 `MountState.images`（`begin_pass` 清空）并返回 `Some(leaf)`。图像可在 `Pressable`/`FocusScope`/语义包装的内容子树内（`LowerStep::Content` 进入身份路径）。
- `layout_frame` 在 Adaptive 解析完成后把 `mount.images` 按 `translate_path` 翻译为 laid 路径并取 `laid_node.geometry.border_box` 与 `effective_clip`，生成 `FrameImageItem<M>`（`key`=元素身份路径 / 节点快照 / 最终盒 / 裁剪）存 `RuntimeCore.image_items: Vec<FrameImageItem<M>>`；未选中 Adaptive 方案内的图像 `translate_path` 返回 `None`（不收集、不挂载、不回调、不绘制；`key` 例：HStack/Grid 的 `/0`、Adaptive Expanded 方案内的 `/2/0`、ScrollArea 内容 VStack 内的 `/0/0`）。`RuntimeCore::clear_frame` 同步清 `image_items`（根 Image 帧没有布局帧）；Text 根不运行 `layout_frame`，适配层传空列表清空布局图像叶。view-geometry 合入后，`ViewSession`/`ViewGeometry` 的几何读回按 `RuntimeCore` 给出的**元素身份路径**报告 laid 盒（图像叶表现为 Box 节点；未选 Adaptive 方案无节点），laid 路径仅用于取最终盒——这是 rebase 后测试路径调整的原因。
- `ImageStage<M>` 由按索引对账改为按身份键对账（`StageItem.key`）：根 `root`、图像脚本 `scene:{index}`、布局叶 `access_key`（如 `/0`、`/0/0`、`/0/c`）。`reconcile` 按新输入顺序回收同键项（`sync` 来源/选项/回调，更新盒子/裁剪）、挂载新键、unmount 旧键并清纹理；`show_root`/`show`/`show_layout` 都是同一条对账路径；`show_layout(items, density)` 直接使用布局给出的 border box 与裁剪（不再 `resolve_box` 二次推导）；根/脚本路径仍由 `resolve_box` 求盒。`intrinsics` 表在 `reconcile` 与 `poll` 后记录，`clear` 保留。
- 身份语义：同一身份路径 + 同来源 + 同选项的重建是 `sync` 空操作（不重新解码、不重复 `on_load`），仅布局盒/裁剪更新；同一身份切来源走 `set_source`（取消旧请求、丢弃旧事件、新来源交付一次 `on_load`/`on_error`）；身份消失（移除/换根/Adaptive 未选中）unmount，之后不交付旧事件；同来源再次以新身份挂载命中运行时缓存直接 `Loaded`（不经后台解码、不闪 Loading、无 Loading 帧）。不同布局容器间具有相同路径前缀（如 HStack 的 `/0` 与 Grid 的 `/0`）视为同一身份，这是按「父身份 + 声明顺序」路径规则的直接结果。
- 帧/回调：`ViewRoot::render` 在布局循环与失败检查后调用 `sync_layout_images`（`ensure_image_stage` → `show_layout` → `poll` → `drain_messages` → `MessageSender::send`），消息在帧内入队（不唤醒），帧末 `end_frame` 为真时经 `frame_wake().request()` 预约下一帧，`step` 处理 `on_load`/`on_error` 后 update/view 重建；解码完成经 `ImageStage::set_wake` → `FrameWake` 唤醒一帧；空闲 0 帧。根与布局叶共用一个 `ImageStage`/`ImageRuntime`（同一窗口缓存/失败记录/工作池）。

## 决定 4：绘制、顺序、命中与裁剪

- 布局根（Box/HStack/VBox/Grid/Adaptive/SplitPane）的渲染顺序：基础 `paint_scene` → 状态层叠画 → 文本项 → 窗口级焦点环 → 布局内图像项（按 lowering 顺序逐个追加；在本帧 `stage.paint(&render)` 产生）。根图像仍以 `color.bg.canvas` 为底；布局根保持原有背景行为（无额外铺底）。图像项使用 `StageItem` 的盒子/裁剪/节点属性，绘制复用 `adapter/image.rs` 的纹理上传/缓存（纹理键=来源 id/version/内容哈希+密度+像素）、`fit_image` 内容矩形、图像自身圆角（`radius_px` 物理吸附）、Loading/Error/Empty 占位（`color.bg.subtle` / danger 1dp 边框）与 `overflow_hidden` 祖先裁剪包装；纹理只在仍被当前 Loaded 项引用时保留。
- 图像不参与命中测试/指针目标/焦点目标/状态层/焦点环，也不产生 `SemanticRecord`（`layout_frame` 的 `image_items` 与 `mount.semantic_records` 相互独立）；alt/decorative 仅随 `ImageNode` 快照保存在 `FrameImageItem`（供后续 uia 语义任务消费）。`ImageView` 不是 `Pressable`/`FocusScope` 的交互节点，无焦点顺序条目。
- 祖先裁剪：`FrameImageItem.clip = laid.geometry.effective_clip`，绘制层按 `StageItem.clip` 包装 `overflow_hidden`（与 `tests/image_paint.rs` 的祖先 clip 探针同一段代码）；HStack/VStack/Grid/Adaptive/SplitPane 本身没有 `clip`、`Box` 只能包含 `Box` 子项；ScrollArea（scroll-wiring 的 `ScrollViewportLayout`）在排布时按滚动偏移平移内容子树并把 `effective_clip` 设为视口与祖先裁剪的交集，布局层把平移后的 `border_box` 与 `effective_clip` 放进 `FrameImageItem`，图像叶因此自动随滚动平移并被视口裁剪（`tests/runtime_image_layout.rs` 阶段 12：初始红色 y∈[0,40)、蓝色 y∈[40,80) 裁到视口 64；滚动 16dp 后红色 box.y=−16、蓝色 box.y=24，视口 96×64 外不绘制）。浮层等其它带裁剪容器接入后同理自动生效，无需改图像项；图像自身 `radius` 裁剪（内容与占位）已由探针覆盖。
- 根图像的 `sync_image_root` 行为调整：根不是 Image 时不再 `stage.clear()` 整个阶段（否则会把布局内图像叶每帧卸载重挂）；根项（键 `root`）在非 Image 根的布局对账（`show_layout` 键集合不含 `root`）或 Text/无图像根的空列表对账里被 unmount。

## 测试证据（最终代码上实跑）

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` | 通过 |
| `cargo test -p gelv-ui --locked --test runtime_image_layout --test runtime_image_layout_size --test image_view` | 通过（`runtime_image_layout` 1、`runtime_image_layout_size` 1、`image_view` 2） |
| 既有相关（rebase 到 `719604d` 后实跑）：库单测 317、`api_surface` 20、`runtime_image`/`runtime_image_gate`/`runtime_image_scale`/`runtime_image_frames` 各 1、`image_source` 8、`image_runtime` 10、`image_geometry` 3、`image_svg` 18、`image_paint` 1、`image_paint_states` 1、`runtime_interaction` 1、`runtime_layout` 1；`compile_fail` 在 rebase 后实跑通过（含 scroll 侧 `icon_glyph` 与 `image_view` 两组用例；新增样例 stderr 已生成） |

- `tests/runtime_image_layout.rs`（真实窗口 `ViewSession`，UiScale 1.0）：(1) HStack 两个 Hug 图像（声明逻辑尺寸 40×40），闸门阻塞时几何 80×40 / 40×40 / 40×40、Loading 占位 `BG_SUBTLE`、圆角外与盒外为背景；(2) 释放闸门后 `on_load` 各一次（[1,1,0]）、红色/蓝色像素与默认 `RADIUS_3` 圆角外背景、近角颜色；(3) Ping 重建不重复回调、盒子与像素不变；(4) Grid 固定两列 96dp：图像叶位于 (0,0)/(96,0)（同身份同来源不重复回调）；(5) Adaptive 根（视口 1600dp → Expanded）只挂载选中方案的红色图像（新身份 `/2/0` 交付一次 `on_load`），compact/medium 的蓝色图像不加载/不回调/不绘制/无几何节点（几何按元素身份路径：选中方案 `/2`、图像 `/2/0`，`/0/0`、`/1/0` 不存在）；(6) SplitPane 左右窗格图像叶（左 (0,0)、右 x>700 且 <1600，各交付一次 `on_load`），窗格间无图像；(7) HStack 内 `Fill` 宽 + `Fixed(SPACE_7)` 高：图像盒 1600×32dp（同身份改尺寸不重复 `on_load`），内缩探针红色、固定高度下为背景；(8) 坏来源 Error 占位：固定 48×48 盒、`BG_SUBTLE` 表面 + 顶部 1dp `DANGER_DEFAULT` 边框、`on_error` 一次且 Ping 不重复；(9) 同身份 `/0` 从坏来源切绿色 40×40：盒子重排、旧占位不残留、`on_load` 再 +1、`on_error` 保持 1；(10) 改 Box 根（无图像）：图像叶卸载、不绘制、不交付旧事件、仅画 Box 背景；(11) 再次关闭闸门后重新挂载 HStack 两图（同来源仍缓存）：直接 `Loaded`（不经后台解码、无 Loading 帧）、各交付一次 `on_load`、像素与圆角正确；(12) ScrollArea（scroll-wiring 合入后）垂直视口 96×64、内容 VStack 两张 40×40 图像（内容高 80 → 可滚 16dp）：新身份 `/0/0`、`/0/1` 各交付一次 `on_load`（[6,4,0]），初始红色盒 (0,0,40,40)、蓝色盒 (0,40,40,40)，蓝色 `effective_clip` 为视口 (0,0,96,64)，像素：红色/蓝色在视口内可见、y=70 与 x=110 视口外为背景；发送 `ScrollY(16)` 后布局盒平移为红色 (0,−16)、蓝色 (0,24)，像素随之上移、视口外仍不绘制，且滚动不重新加载（`loads` 保持 [6,4,0]）。
- `tests/runtime_image_layout_size.rs`（真实窗口 `ViewHost::run`）：HStack 内的 `ImageView` 无 width/height 规则、来源 PNG 未声明逻辑尺寸（16×16）且无缓存元数据时，首帧返回可读 `UiError`「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」并结束宿主。
- `tests/image_view.rs`（纯 CPU）：`ImageView::new/decorative/fit/radius/width/height/on_load/on_error` 链式调用与 `Into<Element>`；HStack/Grid/Adaptive/SplitPane 子项与根校验；非 Send 消息类型（含 `Rc`）可构造；`AccessibleName` 空/仅空白拒绝与动态名使用；空字面量 alt 的 panic 消息含「可访问名称不能为空或仅空白」。
- `src/runtime.rs` 单元测试：`image_leaf_box_rules_resolve_before_pixels_and_reject_missing_size`（Hug/Hug、Fixed+Hug、Hug+Fixed、Fixed/Fixed、Fill+Hug、Hug+Fill、Fill/Fill、无固有尺寸 Fixed/Fixed 合法、Hug 缺尺寸错误原文、已缓存元数据的 Hug 64×32）与 `image_root_node_converts_size_rules_to_dp_for_resolve_box`（Fixed 宽+Hug 高按纵横比 48×24、Fill 宽=视口 400 与高 200、默认 Hug 80×40）。
- 守卫：`api_surface` 20 passed（新增 ImageView 守卫）；`compile_fail` 通过（新增 `fail_image_view_raw_size.rs` 生成 stderr：`width` 期望 `SizeRule`、`radius` 期望 `Token<Length>`；`pass_image_view_public_api.rs` 编译通过）。
- 观察：最终自测中一次 `runtime_interaction` 在「pressed 状态层叠画」断言失败（实际为 hover/基层色，9.16s 即失败）；该用例不含图像，单独连跑 3/3 通过（44–50s），判为指针/帧时序波动（与之前 `runtime_window` 的 GPUI 帧波动同类），未改其断言。

## 冲突与限制

- 未改其它 lane 独立文件（scroll/text/overlay/components/icons/uia 等）与根 Cargo/AGENTS/roadmap/todo/既有基线；`runtime.rs` 改动集中在：Image 导入、`FrameImageItem`/`ImageLeafRecord` 类型、`MountState.images`、`RuntimeHook` 的 Image 分支与 `image_intrinsics` 字段、`RuntimeCore` 的 `image_intrinsics`/`image_items` 字段与访问器/`clear_frame`、`layout_frame` 钩子构造与图像叶收集、`MountCheckHook` Image 分支、单元测试；`adapter/view.rs` 改动集中在 `ensure_image_stage`/`sync_layout_images`/`sync_image_root` 与 render 的 1.5/1.6 块与布局根绘制。rebase `main` 时若与 scroll/overlay/text/uia 分支冲突，保留双方：图像侧保留 `RuntimeHook` Image 分支与 `image_items` 收集、`sync_layout_images` 调用、布局根 `stage.paint` 追加、`ImageView` 与 `image_leaf_box`；其它 lane 的节点分支/字段一并保留。
- 限制：HStack/VStack/Grid/Adaptive/SplitPane 不提供 `clip`、`Box` 不能包含 Element 子项，布局内图像叶的祖先裁剪目前来自 ScrollArea 视口（已验证）与后续浮层等带裁剪容器（自动生效）；`ImageView` 只挂在根或 HStack/VStack/Grid/Adaptive/SplitPane/ScrollArea（含其内 Pressable/FocusScope/语义包装内容）中；M5 `Image` 组件与 alt/装饰语义树/UIA/错误图标文案/live region 未做；根与叶对 `Fill`+`Hug` 的纵横比处理略有差异（见决定 2）；`ImageSource` 未实现 `Hash`（用 `ImageIntrinsicKey` 代替）；`ImageStage` 的 `intrinsics` 表只在加载过元数据后才有（首帧缺声明逻辑尺寸的 Hug 图仍按统一错误处理）；几何读回按元素身份路径（未选 Adaptive 方案无节点、图像叶为 Box 节点）。
- 自测命令：`cargo fmt --all -- --check`；`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`；`cargo test -p gelv-ui --locked --test runtime_image_layout --test runtime_image_layout_size --test image_view --test runtime_image --test runtime_image_gate --test runtime_image_scale --test runtime_image_frames --test image_source --test image_runtime --test image_geometry --test image_svg --test image_paint --test image_paint_states --test runtime_interaction --test runtime_layout --test api_surface`；`cargo test -p gelv-ui --locked --lib`；`cargo test -p gelv-ui --locked --test compile_fail`。
