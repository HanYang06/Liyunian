# 图像与资源策略

相关文档：[kernel-components.md](kernel-components.md) · [accessibility.md](accessibility.md) · [color-surfaces.md](color-surfaces.md) · [icon-set.md](icon-set.md) · [scrolling.md](scrolling.md) · [motion.md](motion.md) · [typography.md](typography.md) · [component-api.md](component-api.md)

## 1. 它是什么

Image 显示位图或静态矢量图像，用于头像、插图、附件预览等展示场景。格律同时定义它背后的图像资源策略：来源怎样进入、元数据怎样先于像素可用、怎样异步解码、何时取消与卸载、结果怎样缓存、失败与空白怎样占位，以及打包资产与远程内容各自归谁管。

图像是内容，不是主题装饰。主题切换只改变 Image 周围的表面、占位与错误提示颜色，不改变图像像素、不重新着色，也不因主题替换图像内容。

Image 不负责从网络下载、身份验证、Cookie 与 Referer、重试策略、邮件远程内容的隐私决定与磁盘缓存，也不负责图片查看器的缩放、平移与裁剪、动图播放、视频、HTML 邮件正文渲染、图表绘制与业务头像的首字母回退组合；这些属于上层或其它子系统。

## 2. 来源与归属

Image 的来源是资源层给出的不透明句柄 `ImageSource`，不是裸 URL 字符串。来源可以是构建清单里的打包资产标识、上层已经获准并读入内存的编码字节、已经解码完成的位图，或由这些内容构成的句柄。句柄由上层或资源服务解析并保证已获授权；Image 不自行打开文件、不解析路径、不发网络请求。

`ImageSource` 不可变，克隆共享引用计数；它由稳定标识 `id`、版本 `version`、按密度升序排列的变体、可选声明的逻辑尺寸与内容哈希构成。`from_bytes(id, version, bytes)` 用一份编码字节创建密度 1.0 的变体；`from_decoded(id, version, bitmap, density)` 直接提供已解码位图和密度，不再经过工作池；`with_variant(density, bytes)` 追加编码字节变体（密度是有限正数且不重复，变体按密度排序）；`with_logical_size(Size)` 声明清单里的固有逻辑尺寸（宽高为有限正数）。只读访问器是 `id()`、`version()`、`content_hash()`、`logical_size()` 与 `density_variants()`。`id` 为空或全空白时构造返回 `UiError`（「ImageSource 的 id 不得为空或全空白」）；非法密度返回「图像密度必须是有限正数，收到 …」；重复密度、非法逻辑尺寸同样返回 `UiError`，不做夹取。内容哈希是 FNV-1a 64 位，由按密度排序的全部变体（密度与字节内容或已解码像素）决定，相同内容得到相同哈希，用于资源身份与去重。`PartialEq`/`Eq` 以 `id`、`version` 与内容哈希判定同一来源身份，克隆与构造都不复制像素或字节。字节是否可解码在请求阶段判定，构造不因坏字节 panic 或阻塞。

同一个来源标识对应确定的字节内容：相同 `id`/`version` 始终是同一份内容，字节改变时更换 `id` 或 `version`。缓存不会把一个标识的旧像素交给另一个版本。来源可以携带多个密度变体，清单声明的逻辑尺寸是多密度变体共享的布局尺寸；未声明逻辑尺寸时，解码结果的逻辑尺寸由像素尺寸除以所选变体密度得到（单个 1x 变体即 1 像素等于 1dp）。运行时按请求密度选择变体：取密度不小于请求密度的最小变体，所有变体都不够大时取最大密度变体；请求密度进入请求键，也决定 SVG 的栅格目标。

远程图像归上层管。应用决定是否、何时、以什么身份请求远程内容；获取字节、发送请求头、处理 Cookie/Referer、跟随重定向、重试、过期、鉴权与磁盘缓存都在上层完成，再把获准的字节或句柄交给 Image。邮件等远程内容缺省不加载；没有获批之前只显示预留盒子与占位，alt 作为可访问名称可用，用户或上层明确允许后才变成加载与已加载状态。获取失败对 Image 只是来源不可用，与解码失败进入同一个错误占位。

打包资产由构建清单登记：稳定标识、格式、固有逻辑尺寸、可选的像素密度变体、用于去重的内容哈希，以及来源与许可记录。运行时不为展示扫描资源目录，也不接受来自不可信内容的任意文件路径；需要读取字节时由资源服务按自己的访问策略完成。组件层只持有句柄并呈现状态。图标集是独立的闭集资产，不由 Image 的清单或解码管线承载。

## 3. 尺寸与布局预留

Image 的布局矩形先于像素成立。尺寸与纵横比由以下任一方式确定：调用方给出宽高或纵横比；打包清单或已缓存的元数据在布局前给出固有尺寸；或者调用方在元数据未知时给出回退盒子或回退纵横比。像素尺寸不参与加载后的布局决定，没有「等图片出来再撑开布局」的路径。缺少元数据又没有回退盒子或纵横比时，挂载期报可读的 `UiError`「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」，不静默跳动。

像素尺寸到逻辑尺寸的换算规则：光栅图像默认把固有像素按 1 像素等于 1dp 解释，除非清单为资产登记了逻辑尺寸与密度变体；同一资产的多个密度变体共享同一逻辑尺寸，资源层按当前 UI 缩放选择覆盖需求的变体，缩放变化只换变体、不改变布局。来源切换、加载完成、失败与清空都不改变已经确定的盒子。

适合模式是闭集 `ImageFit`：

- **Cover**：填满盒子，保持比例，超出部分按盒子裁剪，不变形。
- **Contain**：完整放入盒子，保持比例，不放大到超出盒子，空余由 Image 的透明或语义表面承担，不拉伸内容。
- **Original（原尺寸的受限模式）**：按固有逻辑尺寸显示，受父约束的 min/max 限制；放不下时等比缩小到约束内，不放大超过固有尺寸。父布局收紧只收缩盒子与图像，不能非等比压扁或拉长。

`fit_image(fit, box_size, intrinsic)` 用盒子与固有逻辑尺寸计算内容矩形（dp，相对 Image 盒子左上角）：令 `scale_x = box_w / intrinsic_w`、`scale_y = box_h / intrinsic_h`，Cover 取两者最大值、Contain 取最小值、Original 取 `min(1, scale_x, scale_y)`，宽高按该比例缩放并在盒子内居中（Cover 的矩形可以超出盒子，原点为负，由绘制层裁剪）。盒子或固有尺寸含非有限、零或负分量时返回 `UiError`。

圆角裁剪来自 radius token，内容与占位裁剪到 border box 并跟随圆角；Image 不接受任意圆角数值，也不把阴影画进图像范围。盒子在 empty、loading、loaded、error 四种状态与来源切换中保持同一几何；错误文案与占位图标画在盒子内部，不改变盒子尺寸或相邻控件位置。

### 3.1 组件与布局实现

图像子系统在 `gelv_ui::image` 提供公开资源原语：`ImageSource`、`ImageBitmap`（`from_rgba8(width, height, rgba)`、`pixel_size()`、`width()`、`height()`、`rgba8()`、`byte_len()`，行优先直通 alpha sRGB RGBA8，宽高为 0 或缓冲长度不符时返回 `UiError`）、`ImageMetadata`（`pixel_size()`、`logical_size()`、`density()`、`format()`）、`PixelSize`、`ImageFormat`（`#[non_exhaustive]` 的 `Png`/`Jpeg`/`WebP`/`Gif`/`Svg` 与 `detect(&[u8]) -> Option<ImageFormat>`）、`ImageRequestOptions`（`new()` 默认密度 1.0、不限制目标像素；`with_density(f32)` 只接受有限正数；`with_max_pixels(width, height)` 要求宽高都大于 0；访问器 `density()`、`max_pixels()`）、`ImageState { Empty, Loading, Loaded, Error }`、`ImageEvent { Load, Error }`、`ImageFit`、`fit_image`、`ImageHandle`、`ImagePoll`（`completed_jobs()`、`changed_handles()`）、`ImageRuntime`/`ImageRuntimeConfig`/`ImageDecodeGate`。`ImageRuntimeConfig` 的缺省值是内存缓存 32 MiB（`DEFAULT_CACHE_BYTES`）、并发解码 2（`DEFAULT_MAX_CONCURRENT_DECODES`，取值 1..=32）、单个来源编码字节上限 64 MiB（`DEFAULT_MAX_SOURCE_BYTES`）、解码单边上限 8192（`DEFAULT_MAX_DIMENSION`）、像素上限 16,777,216（`DEFAULT_MAX_PIXELS`）；配置项通过 `with_cache_byte_limit`、`with_max_concurrent_decodes`、`with_max_source_bytes`、`with_decode_limits` 设置，非法值在创建运行时时返回 `UiError`。`ImageDecodeGate` 仅在 `test-support` 特性下存在，可关闭、放行、读取到达数并等待到达或空闲，通过 `ImageRuntime::with_test_gate` 或进程级 `set_runtime_image_decode_gate` 安装，供真实窗口测试确定性捕获加载占位与取消。

布局与元素层：公开低层原语是 `gelv_ui::image::ImageView<M>`（`M: Clone + 'static`，`Clone`），构造器 `new(source: ImageSource, alt: impl Into<AccessibleName>)` 与 `decorative(source)`，可调项 `fit(ImageFit)`（默认 `Cover`）、`radius(Token<Length>)`（默认 `tokens::RADIUS_3`，初值 6dp）、`width(SizeRule)`、`height(SizeRule)`（默认 `Hug`）、`on_load(M)`、`on_error(M)`，并实现 `From<ImageView<M>> for Element<M>`；`gelv_components::Image<M>` 一对一转发这些入口（构造时固定默认圆角为 `tokens::RADIUS_3`，实现 `Into<Element<M>>`），并在 `gelv_components` 根重导出 `Image`、`ImageSource`、`ImageFit`。`ImageView` 的公开方法集合恰好是这八个构造与可调入口，不接受裸数字宽度、裸圆角、颜色或任意解码参数，`gelv/ui/tests/compile_fail.rs` 与 `gelv/components/tests/compile_fail.rs` 以类型不符拒绝裸样式调用。

`ImageView` 可以位于元素根，或作为图像叶嵌入 `HStack`、`VStack`、`Grid`、`Frame`、`Adaptive`、`SplitPane`、`ScrollArea` 及其中的 `Pressable`/`FocusScope`/语义包装内容与浮层内容；它不直接作为 `Box` 子项，因为 `Box` 的子项只接受 `Box`。作为根时根图像 bounds 取视口；作为布局叶时由运行时 `RuntimeHook` 在 lowering 阶段降为 Box 叶，布局给出最终 border box 与有效裁剪。几何读回没有独立的 Image 根节点类别：根图像不进入 `ViewGeometry.nodes`，布局内图像叶以 Box 节点出现（元素身份路径，未选中的 Adaptive 方案没有节点）。图像不参与命中、指针目标、焦点目标、状态层与焦点环，不产生 `Pressable`/`FocusScope` 记录；`ImageView` 没有 `empty` 构造器，`Image` 组件也没有空来源构造器；`Empty` 状态只由 crate 内 `ImageNode::empty()` 测试路径或运行时 `set_source(None)` 出现。

布局叶的尺寸规则是闭集 `SizeRule` 的语义矩阵。`Hug`/`Hug` 取固有逻辑尺寸；`Fixed(token)`/`Hug` 的宽取主题长度 dp、高按固有纵横比补齐；`Hug`/`Fixed(token)` 的高取主题长度 dp、宽按固有纵横比补齐；`Fill(weight)`/`Hug` 的宽由父布局分配、高按内容约束里的实际内容宽与纵横比计算；`Hug`/`Fill(weight)` 的宽取固有宽、高由父布局分配；`Fill`/`Fill` 两轴都由父布局分配，叶度量只提供无界 Fill 回退与固有宽度报告；`Fixed`/`Fixed` 按规则尺寸，不强制纵横比，内容由 fit 裁剪或留白。固有逻辑尺寸的来源优先级是每窗口图像阶段已加载来源记录的缓存元数据（来源 `id`+`version`+内容哈希）与来源声明的 `ImageSource::logical_size()`；两者都没有时，两侧都有明确规则（`Fixed`/`Fixed` 或 `Fill`/`Fill`）的盒仍可确定，任何需要固有尺寸或纵横比的 `Hug` 组合返回统一错误「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」，该错误在首帧 lowering 或挂载期以可读 `UiError` 结束宿主。显式 dp 构造只存在于 crate 内测试与 `test_image_element`，公开入口只接 `SizeRule`。根位置时 `image_root_node` 先把规则换算为显式 dp：`Fixed(token)` 取主题长度、`Fill` 取视口对应维度、`Hug` 不设显式边，再交 `resolve_box`（显式宽高优先，缺的一边按固有纵横比补齐，两边都缺取固有逻辑尺寸；宽高非有限或非正报「Image 的盒子宽高必须是有限正数，收到 …」）。根以视口为唯一约束，`Fill` 宽加 `Hug` 高按视口宽与纵横比得到高度；布局叶的 `Fill` 则由父布局按约束分配，这是根与叶在尺寸口径上的差别。

绘制：每窗口的 `ImageStage<M>` 持有 `ImageRuntime`、按稳定身份键对账的挂载项、纹理缓存与 `on_load`/`on_error` 消息队列。根图像的身份键是 `root`，图像测试脚本是 `scene:{index}`，布局叶是元素身份路径（如 `/0`、`/0/0`、`/0/c`），浮层内容叶是 `overlay:<key>/…` 前缀键；根图像、布局叶与浮层内容共用同一阶段、同一运行时、同一缓存与失败记录。对账先解析全部盒子（任何一项失败不改动已挂载状态），再按身份键复用并 `sync` 来源/选项/回调、挂载新键、卸载消失的键并释放纹理；来源与选项不变的同身份重建是空操作，仅更新盒与裁剪。根与脚本路径的盒子由 `resolve_box` 推导（缓存命中时先读缓存元数据），布局叶直接使用运行时布局给出的最终 border box 与裁剪。纹理键是来源 `id`/`version`/内容哈希、元数据密度与目标像素尺寸，相同键跨项跨帧复用同一张纹理；位图从直通 alpha 的 sRGB RGBA8 逐像素交换 R/B 成直通 BGRA 后上传为 GPUI 图像，alpha 不预乘，sRGB source-over 混合由绘制层完成。Loaded 用 `fit_image` 求内容矩形，按 `app_scale` 映射到窗口逻辑像素后以 `window.paint_image` 的盒子 bounds 与内容 image bounds 绘制，Cover 超出部分由 bounds 交集裁掉，四角半径由 `radius` token 经物理像素取整并夹到半边长；祖先裁剪由有效 clip 映射为与 Box/文本相同的 `overflow_hidden` 容器。Loading 画 `color.bg.subtle` 的中性表面（跟随圆角、无边框、无动画）；Error 在同一表面外加 1dp `color.danger.default` 边框（经 `border.1` 取物理像素并至少为 1 像素）；Empty 不产出任何元素但保留盒子。占位、边框与图像内容都使用同一 border box。

图像根以 `color.bg.canvas` 为底；布局根的背景沿用布局根自身的背景。布局根的绘制层序是基础场景、状态层、运动项、图标、文本、焦点环、滚动条、布局内图像叶，之后追加 Error 占位 chrome，再绘制浮层宿主；根图像直接以画布色为底并绘制根图像项。图像内容只受主题影响的仅是占位表面、边框与错误 chrome，图像像素不随主题改变；100%–200% 缩放与密度变体按当前有效 UiScale 重新栅格化或选择变体，盒子不变。

`on_load`/`on_error` 消息与帧调度：`ImageMount` 在挂载与重建对账时把 `ImageEvent::Load`/`Error` 映射为回调消息，每个来源请求至多一次；`ImageStage::poll` 在每帧开头排空后台完成、刷新状态并把事件映射为消息，`drain_messages` 交给宿主经 `MessageSender::send` 入队，在下一帧 `step` 处理并重建视图；同一帧内多批消息只产生一次最终绘制。解码完成由 `ImageRuntime` 的唤醒回调请求一帧；缓存命中挂载即 `Loaded` 并交付一次 `on_load`，没有可见的 Loading 占位帧；空闲时没有后续帧请求。`ViewHost` 中根图像与布局叶共用同一阶段，视图移除或根从 Image 切换为其它根时根项被卸载，布局叶为空时卸载全部布局图像叶，已加载来源的固有尺寸表与解码缓存按窗口保留。

## 4. 状态与呈现

Image 的内部状态是 `ImageState::{Empty, Loading, Loaded, Error}`，不适用 hover、pressed、focus-visible、selected 或 disabled 的交互状态；Image 不可聚焦、不进入 Tab 顺序、不接收激活、没有悬停或按压反馈，包在 Button 或列表行里时交互状态属于外层控件。

- **Empty**：没有来源。保留声明的布局盒子，不画占位图形，不产生错误 chrome；公开的 `Image` 与 `ImageView` 不提供无来源构造，空来源只出现在 crate 内 `ImageNode::empty()` 路径与运行时 `set_source(None)`。头像首字母等业务回退由上层在盒子里组合，Image 不猜。
- **Loading**：像素未就绪时显示取自语义 token `color.bg.subtle` 的中性占位表面，不猜测图像内容，不加位移、闪烁或渐变动画。内存缓存命中或足够快的解码直接从 empty 到 loaded，不显示可见的加载帧。加载状态不向 live region 播报；信息性图像的 alt 名称在加载期间已经可用。
- **Loaded**：按适合模式绘制。每个来源请求的 loaded 状态首次成立时发出一次 `on_load`（即使来自缓存）；同一来源的普通重渲染不重复发。
- **Error**：来源不可用、解码失败、格式不支持、超过限制或违反 SVG 子集时，在同一盒子里显示失败占位。占位由 `color.bg.subtle` 表面、1dp `color.danger.default` 边框与盒内 chrome 组成；chrome 是取自图标集 `error` 图标的语义色失败图标，空间允许时加「无法加载图片」短文案，让颜色之外的图标形状与文字共同表达失败。极小盒子只保留可辨识图标或仅表面与边框，可访问状态与描述仍完整。失败不自动重试成循环；来源换成新标识或宿主清理失败记录后才重新请求。每个来源请求至多发出一次 `on_error`。

错误占位 chrome 的几何全部落在既有 border box 内：盒子短边小于 `space.4`（12dp）时不画图标与文案，只保留表面和边框；内边距取 `space.3`（8dp），短边小于 `size.icon.md`（20dp）加 2×8dp 即 36dp 时改取 `space.2`（4dp）；图标边长取 `min(size.icon.md = 20dp, 短边 − 2×内边距)`，小于 `space.3`（8dp）时同样不画；图标在盒内水平居中，显示短文案时图标位于顶部内边距处、文案在其下方 `space.2`（4dp）处，否则图标在盒内居中。宽不小于 `space.10`（96dp）且高不小于 `space.8`（48dp）时显示短文案「无法加载图片」，以 `Text::caption`、`TextTone::Primary`、`TextAlign::Center` 排版，最大宽度为盒宽减两侧内边距；否则只保留 `color.danger.default` 的居中 `error` 图标。占位表面、边框与盒子尺寸不变，相邻几何不变。错误占位 chrome 由 `ViewHost` 适配层对根图像与布局内图像叶绘制，浮层内容中的图像在浮层内容层序里同样绘制 chrome；`UiRoot` 图像测试脚本路径（`ImageRenderSession`/`image_paint_states`）只画表面、边框与占位，不叠加 chrome。

Image 没有自带的加载进度条、遮罩动画或淡入要求；像素就绪后立即显示，不以动画延迟可见性。减少动态效果只影响非必要的动效，不影响以上状态语义。主题切换不重新解码、不重新加载、不从缓存里取另一张图；只更新占位表面、边框、错误图标与文案、文字颜色，图像像素保持不变。每个状态与主题切换都不改变盒子的位置与尺寸。

## 5. 异步解码、取消与卸载

图像请求经过这些阶段：解析来源并取得元数据（声明的逻辑尺寸与变体表在句柄里直接可得，已缓存元数据由缓存提供；解码后的像素元数据在后台产生）→ 在 UI 线程之外解码并在有目标像素盒时等比缩小或按密度栅格化 → 把结果经通道交回 UI 线程 → 在 UI 线程的 `poll`/`poll_wait` 中一次性切换为 `Loaded` 或 `Error`。像素解码永远不在 UI 线程上进行，布局、滚动与输入不等待大图。

`ImageRuntime` 是每窗口私有的值对象，拥有 `ImageRuntimeConfig::max_concurrent_decodes` 个后台工作线程（默认 2）、请求队列、进行中请求表、已解码内存缓存与失败记录；每个工作线程一次取一个任务，因此并发有界。工作线程取出任务时、解码闸门放行后与解码完成后都检查取消标志；取消的任务跳过解码或丢弃结果。运行时 `Drop` 时置关闭、清空队列、唤醒并 join 全部线程，缓存随窗口销毁。运行时提供 `mount`、`unmount`、`set_source`、`set_request_options`、`set_visible`、`state`、`bitmap`、`metadata`、`take_event`、`poll`、`poll_wait`、`cache_bytes`、`cache_entry_count`、`is_cached`、`cached_metadata`、`clear_cache`、`clear_failures`、`clear` 与 `config`；`poll` 非阻塞排空完成通道，`poll_wait(timeout)` 最多等待一个完成用于测试或无事件循环宿主，`ImagePoll` 报告本次实际应用的完成数与变化句柄。

请求键是 `RequestKey { source: (id, version), variant_hash, density_bits, max_pixels }`：来源身份、所选变体的内容哈希、请求密度与最大目标像素盒。同一键的并发请求合并为一条进行中请求，订阅者列表按句柄引用计数；后挂载的同键句柄只追加订阅，不重复入队；取消一个句柄只移除它的订阅，最后一个订阅移除时把任务标记取消并从进行中表删除。完成消息应用时只有仍存活、job id 与句柄当前键都匹配的订阅者接收结果；取消、隐藏、卸载或来源切换后的陈旧成功与陈旧失败都不会写入状态、缓存或失败记录。

句柄状态由 `mount` 按固定优先级确定：失败记录命中则直接 `Error` 并挂起一次 `Error` 事件；缓存命中则立即 `Loaded`、固定缓存条目并挂起一次 `Load` 事件，不出现 Loading 帧；已有同键进行中请求则 `Loading` 并追加订阅；否则新建请求（编码变体入队并 `Loading`；预解码变体直接写入缓存与句柄、状态 `Loaded` 并挂起 `Load`）。每个请求只在完成时把待交付事件设为一次 `Load` 或 `Error`，`take_event` 取走即清空，普通轮询与重渲染不产生新事件。`set_source` 传入与当前相等的来源是空操作，否则取消旧请求、切到新来源并开始新请求（新来源自己至多交付一次事件）；`set_request_options` 对相同选项是空操作，否则取消旧请求并按新选项重新请求，选项变化改变请求键。`set_visible(false)` 释放当前请求、位图、事件与缓存固定，若仍有来源则状态置为 `Loading`（隐藏期间不展示占位），再次可见按缓存、进行中或新请求路径重新请求；`set_source(None)` 回到 `Empty` 且没有事件；`unmount` 释放来源引用、取消请求、解除缓存固定并丢弃未交付事件，之后旧句柄的所有读取返回 `None` 或 `false`，不再产生回调。`ImageHandle` 是带槽位与 generation 的 Copy 值，卸载或复用的旧句柄失效。

取消在 Image 卸载、来源切换、选项变化、虚拟化回收或变为隐藏时发生。取消尽力而为，但正确性不依赖解码是否及时停下：完成或取消后的旧来源结果绝不画进新来源的 Image，旧来源的 `on_load` 与 `on_error` 也不会在来源切换之后到达；组件卸载后不产生任何回调。来源切换立即回到 Loading 占位，不把上一张图继续显示成当前内容。每个来源请求最多交付一次 `on_load` 或 `on_error`，且不在已失效的请求上交付。

在组件与宿主层，`ImageMount` 持有句柄、来源、选项、回调槽位与最近状态快照，重建时对账来源、选项与回调：来源变化走 `set_source`、选项变化走 `set_request_options`、回调槽位更新为新节点的消息，相同来源与选项是空操作；每帧在运行时 `poll` 后取事件映射为至多一条消息。虚拟列表只挂载实现项，未实现的离屏项不发起解码；预取属于上层自己的获取策略，内核不为离屏项解码或联网。

卸载与释放：Image 离开树时释放对来源的引用；最后一个引用释放后，解码得到的像素或纹理由缓存或直接释放，不保留解码器、文件句柄、回调与计时器。成功结果可以因缓存策略继续留在内存里供别的 Image 复用；未完成的请求随引用取消。

## 6. 缓存

v0 的解码缓存是每个窗口各自持有的内存缓存，保存元数据与已解码的像素，键与请求键一致；同一窗口内相同键的 Image 共享结果。窗口关闭时缓存随运行时销毁，宿主或应用可以调用 `clear_cache`/`clear_failures`/`clear` 主动清空以配合退出登录或隐私要求。没有磁盘写入，没有跨窗口共享，也没有全局可变状态。

缓存按已解码字节数设置上限（默认 32 MiB，可由 `ImageRuntimeConfig::with_cache_byte_limit` 调整，0 表示不保留未被显示的条目），在未被当前显示引用的条目（`pins == 0`）之间按最近最少使用淘汰：每次淘汰选择最久未使用的未固定条目，直到回到预算内或没有可淘汰项。正在被显示的条目被引用固定，不因淘汰而消失；暂时超预算时也不淘汰固定条目，解除固定后立即淘汰回到预算。缓存命中更新最近使用并增加固定数；固定与解除固定由挂载、卸载、隐藏、来源与选项切换驱动。`is_cached` 与 `cached_metadata` 是不改变 LRU 顺序的无副作用查询，前者报告命中，后者支持布局前从缓存元数据读取固有尺寸。被淘汰的条目再次需要时按正常流程进入 loading 占位、重新解码；仍在缓存里的就不出现占位闪烁。`clear_cache` 只移除 `pins == 0` 的条目并返回移除数，显示中的条目保留固定。缓存不写磁盘、不在窗口之间共享，持久缓存与跨窗口共享由上层自己管理并通过句柄传入。

失败按来源标识（`id` 与 `version`）记录在运行时的失败集合里，使同一坏来源的重渲染不会反复解码；它不变成跨来源的永久失败，新来源标识或 `clear_failures` 后重新尝试。失败只在存活请求实际完成失败时写入，取消或陈旧的失败不记录；失败源不会写入缓存，后续合法来源在同一运行时继续加载。内核不做自动重试、指数退避或后台刷新；需要重试时由上层改变来源标识或请求重新加载。来源标识与字节一一对应，上层的隐私隔离通过给不同内容分配不同的来源标识与缓存范围完成，缓存不会把旧标识的内容交给新标识。`clear` 同时清空可清空缓存与失败记录并返回移除的缓存条目数；两个独立运行时各自拥有缓存与失败记录，互不可见。

## 7. 格式、解码约束与资源打包

v0 支持的光栅格式是 PNG、JPEG、静态 WebP 与 GIF；GIF 以及 APNG、动画 WebP 一律只显示首帧，不自动播放、不提供播放控制，动图播放不是 v0 能力。矢量图像支持受限的静态 SVG 子集。其它格式、视频与不支持的编码进入 error 状态。格式按内容识别而不是按扩展名猜测：`ImageFormat::detect` 依次识别 PNG 签名、JPEG `FF D8 FF`、`GIF87a`/`GIF89a`、`RIFF....WEBP`，最后嗅探 SVG——跳过 UTF-8 BOM、XML 空白、可选 `<?xml ...?>` 声明、注释与 DOCTYPE 后，根元素以小写 `<svg` 开头且后接空白、`>` 或 `/` 的字节被识别为 SVG，`<svgfoo>`、`<SVG>` 与 `<html><svg/></html>` 不被识别为 SVG；带 DOCTYPE 的 SVG 仍被识别为 SVG，再由白名单校验以 DTD 拒绝。未知字节返回 `None`，请求进入 error。

光栅解码在工作线程内进行：按识别出的格式交图像解码器，设置单边尺寸、总像素与内存上限（宽高上限为 `max_dimension`，分配上限为 `max_pixels × 4`），解码后再核对源尺寸非零、单边与总像素不超过配置上限；解码调用包在异常兜底中，解码器 panic、数据损坏、截断、非法尺寸、超限与未知格式全部转为 `UiError` 并进入 error 状态，不崩溃、不长时间占住后台线程。GIF、APNG 与动画 WebP 只读取首帧，不调用多帧遍历。解码结果归一为直通 alpha 的 sRGB RGBA8：不做 ICC/广色域转换、不线性化、不预乘、不按主题着色；透明合成由绘制层按 sRGB 编码值上的 source-over 与背景完成。设置 `ImageRequestOptions::with_max_pixels` 时，解码后的 RGBA 若超过目标盒则按 `min(box_w/w, box_h/h)` 等比缩小，使用三角滤波，不放大，输出尺寸四舍五入并夹在 1 与源尺寸之间；逻辑尺寸仍由声明值或「源像素尺寸 ÷ 变体密度」给出，不随缩小改变。`ImageMetadata` 的 `pixel_size` 是输出像素尺寸，`logical_size` 是固有逻辑尺寸，`density` 是所选变体或请求密度，`format` 是识别出的 `ImageFormat`（预解码位图的 `format` 为 `None`）。

受限 SVG 子集先经过独立的 XML 白名单校验，校验通过后才交给 SVG 解析与栅格化，整个解析与栅格化又包在异常兜底中；任何不合规都返回可读 `UiError`，成为运行时 error 状态，不 panic、不读文件或网络、不执行脚本。白名单是 fail-closed 的：解析前对原始字节做 ASCII 大小写不敏感的 `<!doctype`/`<!entity` 预扫，解析时关闭 DTD；未知元素或属性、未解析或类型不符的本地引用、非法尺寸都在交给栅格化器之前被拒绝。

允许的元素（15 个）：`svg`（仅根，嵌套 `svg` 拒绝）、`g`、`defs`、`clipPath`、`use`、`path`、`rect`、`circle`、`ellipse`、`line`、`polyline`、`polygon`、`linearGradient`、`radialGradient`、`stop`。元素使用无命名空间或 SVG 命名空间；命名空间声明只允许 SVG、xlink 与 XML 保留命名空间。允许的无命名空间属性（44 个）是 `id`、`width`、`height`、`x`、`y`、`rx`、`ry`、`cx`、`cy`、`r`、`x1`、`y1`、`x2`、`y2`、`points`、`d`、`viewBox`、`preserveAspectRatio`、`transform`、`href`、`gradientUnits`、`gradientTransform`、`spreadMethod`、`fx`、`fy`、`fr`、`offset`、`fill`、`fill-opacity`、`fill-rule`、`stroke`、`stroke-width`、`stroke-linecap`、`stroke-linejoin`、`stroke-miterlimit`、`stroke-dasharray`、`stroke-dashoffset`、`stroke-opacity`、`opacity`、`clip-path`、`clip-rule`、`stop-color`、`stop-opacity`、`pathLength`，另有 `xlink:href`（xlink 命名空间只接受 `href`）。

引用与值规则：`href` 只允许出现在 `use` 与 `linearGradient`/`radialGradient` 上且只取本地 `#id`；`use` 目标只能是形状或 `g`（`path`/`rect`/`circle`/`ellipse`/`line`/`polyline`/`polygon`/`g`），渐变 `href` 目标只能是线性或径向渐变；同一元素提供多个 href 被拒绝。`fill`/`stroke` 只接受 `none`、颜色字面量或整段单个本地 `url(#id)`（可带成对引号与空白，目标为渐变），不接受 `url(#g) red` 之类的回退或组合写法；`clip-path` 只接受 `none` 或整段本地 `url(#id)`（目标为 `clipPath`）。任何属性值出现 `url(` 而属性不是 `fill`/`stroke`/`clip-path` 都被拒绝；全部属性值（命名空间声明除外）按 ASCII 大小写不敏感拒绝 `currentcolor`、`var(`、`javascript:`、`vbscript:`、`data:`、`file:`、`http://`、`https://`、`ftp://`、`@import` 与 `expression(`。`id` 只允许非空 ASCII 字母、数字与 `-`、`_`、`.`，同文档重复 id 被拒绝；所有 `href` 与 `url(#id)` 都解析到存在且类型匹配的目标。根元素的 `width` 与 `height` 只接受数字或 `px` 后缀（px 视为 dp）的有限正数，或两者都缺省时取恰好四个有限数字且宽高为正的 `viewBox`；只提供一边、百分比或其它单位、零、负与非有限尺寸都被拒绝；内部形状的宽高等属性不强制单位，由 SVG 解析器相对 viewport 解析。

拒绝清单覆盖：元素 `script`、`style`、`foreignObject`、`image`、`text`/`tspan`/`textPath`/`tref`、`filter` 与全部 `fe*`、动画元素（`animate`/`animateTransform`/`animateMotion`/`animateColor`/`set`/`discard`）、`pattern`、`mask`、`marker`、`a`、`symbol`、`switch`、`view`、`title`/`desc`/`metadata`、`iframe`/`video`/`audio`/`canvas`/`html`/`body`、任何未列出的未知元素与嵌套 `svg`；属性上的任何 `on*` 事件（显式事件属性消息）、`style` 属性、未列入白名单的属性、非允许命名空间的属性与任何非 `href` 的 `xlink:*`；文档结构上的 DOCTYPE/ENTITY、XML 处理指令（如 `xml-stylesheet`）、元素间非空文本（文字在资产中转为轮廓路径）、非法 XML、非 UTF-8、截断与根不是 `svg`；引用上的外部、远程、data 或 file 目标、缺失目标、目标类型不符、`use`/渐变/clipPath 引用环（含经组的间接环）与超过 8 层的引用链；尺寸与限制上的根缺尺寸且无 viewBox、根宽高非法、viewBox 宽高非正、逻辑尺寸或最终栅格目标超过 `max_dimension`、总像素超过 `max_pixels`、编码字节超过 `max_source_bytes`。规模上限为元素 4096 个、嵌套深度 64 层、单个属性值 256 KiB、`d` 与 `points` 累计 1 MiB、引用 512 个、`use` 元素 64 个、引用链深度 8、`use` 展开后的元素实例 16,384 个。

SVG 的固有逻辑尺寸取自根 `width`/`height`（数字或 `px`），两者都缺省时取 `viewBox` 宽高；`ImageSource::with_logical_size` 的声明逻辑尺寸覆盖固有尺寸作为输出逻辑尺寸。目标像素是输出逻辑尺寸乘以请求密度并四舍五入、至少 1 像素；设置了 `max_pixels` 目标盒且更小时按 `min(box_w/w, box_h/h)` 等比缩小并夹到盒内，不放大；逻辑尺寸与目标尺寸都要经过 `max_dimension` 与 `max_pixels` 限制。栅格化时显式关闭资源目录与注入样式表、以固有尺寸作为默认尺寸，按目标尺寸与固有尺寸的比例渲染到像素缓冲，再反预乘得到直通 alpha 的 sRGB RGBA8（透明区域为 `(0, 0, 0, 0)`，边缘抗锯齿允许舍入误差）。颜色由资产自身固定，不读取 `currentColor`、CSS 变量或主题，不随主题改变；元数据的 `pixel_size` 是栅格后的目标像素尺寸、`logical_size` 是输出逻辑尺寸、`density` 是请求密度、`format` 是 `Some(ImageFormat::Svg)`。SVG 与光栅共用同一 `ImageRuntime` 的请求队列、`ImageDecodeGate`、缓存、失败记录、取消与陈旧丢弃、请求键与事件路径。

打包资产在构建期写入清单：稳定标识、格式、固有逻辑尺寸、可选的多密度变体、用于去重的内容哈希，以及来源与许可记录。构建不联网、结果确定；缺失或损坏的打包资产在运行时表现为 error 占位，而不是崩溃。密度变体按 UI 缩放选择且逻辑尺寸不变；alt 不在资产清单里固化，因为同一张图在不同语境下的含义不同，alt 由使用处在构造 Image 时给出。图标集是独立的闭集资产，不经过 Image 的资源与解码管线。`ImageSource` 的内容哈希基于全部变体内容计算，可用于清单去重。

## 8. 无障碍与 alt

每张 Image 在构造处明确二选一：信息性图像给出非空 alt，或者显式声明为装饰性。`ImageView::new(source, alt: impl Into<AccessibleName>)` 与 `Image::new` 用非空 `AccessibleName` 强制要求信息性 alt，`ImageView::decorative(source)` 与 `Image::decorative` 明确声明装饰性；空或仅空白的 `&str`/`String` 转 `AccessibleName` 在构造处 panic，消息为「可访问名称不能为空或仅空白」，动态文本先经 `AccessibleName::new` 得到可读 `UiError`。crate 内 `ImageNode` 诊断对既没有有效 alt 又没有装饰性声明的节点报「Image 必须提供非空 alt 或显式声明为装饰性」，公开构造器不会产生缺 alt 的节点。alt 描述图像在语境中的内容或目的，不是文件名、URL 或格式；图中文字要在 alt 里表达；复杂图表或示意图的完整替代说明由上层放在图像附近，Image 只承载名称。

信息性 Image 在 loading、loaded 与 error 状态下都以 `Role::Image` 和 alt 名称暴露；装饰性 Image 在所有状态下都从语义树隐藏，包括加载占位与错误占位。语义树从元素树读取 `Image` 节点的 `alt` 与装饰性声明：非装饰性且 alt 去空白后非空时建 `Role::Image` 节点，名称取 alt，没有动作、不可聚焦；装饰性或无有效 alt 时不建节点。布局内图像叶同时产出 `SemanticRecordKind::Image { name, decorative }` 语义记录与几何；根图像 bounds 取视口，布局叶 bounds 取 border box 经有效裁剪与视口裁后的可见矩形换算为物理像素；浮层内容内的图像叶按 `overlay:` 前缀记录，窗口几何由浮层宿主矩形与内容 laid 树合成后进入语义树。加载失败时适配层 `ImageStage::failed_keys()` 报告 `Error` 状态图像的身份键（根图像键 `root` 映射为 `/`），运行时把失败项写入 `image_failures`，语义节点获得非 live 描述「无法加载图片」，alt 名称保留、不因失败替换；失败项清除后描述消失。错误占位的图标与短文案由适配层直接绘制，对辅助技术隐藏，语义信息由图像节点本身承担。加载与失败都不触发 assertive 播报，也不建立 live region，避免成组图片同时失败时刷屏；需要提醒用户时由上层用自己的 Toast、段落内提示或操作结果表达。信息性图像在加载、失败与重建期间的名称恒定。

Image 不可聚焦，没有点击动作或快捷键；点击打开附件场景的操作由外层按钮或列表行承载，外层控件有自己的名称与键盘路径，Image 的 alt 不替代外层动作名称。错误占位使用满足对比度的语义角色（`TextTone::Primary` 的文案、`color.danger.default` 的图标与边框、`color.bg.subtle` 的表面）；高对比主题只增强占位、边框与文字的对比，不改变图像内容。加载与错误反馈不依赖动画，减少动态效果下没有闪烁与位移，状态仍在像素或失败就绪时立即成立；200% 缩放与四档缩放、小窗口下占位与错误提示仍可读，或至少可由可访问状态获得。

## 9. 边界

- 错误占位 chrome 由 `ViewHost` 适配层绘制（根图像与布局内图像叶，浮层内容中的图像随浮层内容层序一并绘制）；`UiRoot` 图像测试脚本路径（`ImageRenderSession`/`image_paint_states`）只画表面、边框与占位，不含 chrome。
- `Image` 与 `ImageView` 没有空来源构造；空来源只出现在 crate 内 `ImageNode::empty()` 与运行时 `set_source(None)`。语义树的建节点规则按节点的 alt 与装饰性声明决定而不按运行时状态，因此内部无来源的信息性节点仍按 `Role::Image` 加 alt 建立节点；公开构造器下不出现这种节点。
- `ImageSource` 不实现 `Hash`；运行时用来源 `id`+`version`+内容哈希组成的 `ImageIntrinsicKey` 等内部键记录缓存元数据与固有尺寸。
- `ImageView` 作为根或布局容器中的图像叶存在；不直接作为 `Box` 子项（`Box` 只接受 `Box` 子项），也不参与命中、焦点与状态层。根图像以视口为唯一约束，布局叶的 `Fill` 由父布局分配，二者对 `Fill`+`Hug` 的纵横比换算因此有差异。
- 与 Icon 不同：Icon 是闭集单色矢量符号，颜色继承语义 tone，随主题与状态着色，不经过解码、缓存与网络；Image 显示内容图像，图像像素不随主题着色。两者不互换，系统图标不通过 Image 加载。
- 远程获取、鉴权、Cookie/Referer、重试、磁盘缓存与隐私批准属于上层；Image 不接收裸 URL 并自行联网，不因渲染而发送任何请求或遥测。
- 图片查看器的缩放、平移、旋转、裁剪与编辑不属于 v0；动图播放、视频、HEIC/AVIF 等不在 v0 支持范围；HDR、广色域与线性输出管线不在 v0，带广色域或 HDR 信息的来源按 sRGB 结果显示。
- 主题相关的插图切换、着色与内容替换由上层选择不同来源完成；Image 不因 light、dark、高对比而替换或重绘内容。
- 头像首字母、文件名占位、附件类型图标等业务回退由上层组合；Image 只提供 empty 与 error 状态与盒子。
- 不使用 Image 作为任意容器的背景样式入口；页面不能传裸像素尺寸、裸圆角、裸颜色或任意解码参数。
- HTML 邮件正文渲染与其中的图片策略是独立子系统；它在上层获准后把资源句柄交给 Image，但 Image 不解析 HTML。
- SVG 白名单之外的特性（`pattern`、`mask`、`filter`、`text`、`marker`、`symbol`、动画、样式表、字体、位图嵌入、外部引用、`currentColor`、`var()`）被整体拒绝为 error，白名单保持 fail-closed；扩展白名单属于设计变更并要同步安全用例。
- 打包图像资产的构建清单由资源层生成与维护；`gelv_ui` 与 `gelv_components` 只消费 `ImageSource` 句柄，不包含清单生成器与图像资产目录。

## 10. 不变量

- 布局盒子先于像素确定，并且在 loading、loaded、error、empty 与来源切换之间保持同一尺寸；盒子不由解码结果撑开。
- 像素解码在 UI 线程之外；UI 线程不做像素级阻塞工作；同窗口相同请求键的去重共享。
- 取消、隐藏或来源切换之后，旧来源的像素与回调绝不落到新状态；每个来源请求最多交付一次 `on_load` 或 `on_error`；卸载后无回调。
- 缓存限制在内存与字节预算内，显示中的条目不淘汰；失败按来源身份记录且不自动重试；来源标识与字节一一对应；缓存可被清空。
- Image 不发起网络与文件访问，不因主题改变内容；远程内容只能通过上层获准的来源进入。
- alt 二选一明确；信息性名称在全部状态保留，装饰性在全部状态隐藏；加载与失败不自动播报；失败状态提供非 live 的「无法加载图片」描述且清除后消失。
- 解码结果始终是直通 alpha 的 sRGB RGBA8；SVG 白名单与规模限制是 fail-closed 的，任何不合规来源进入 error 而不执行脚本或读取外部资源。
- 图像盒、圆角与内容矩形只由布局规则、`ImageFit` 与固有逻辑尺寸决定；主题与状态不改变盒和内容像素。

## 11. 守卫与核对

资源层核心由 `gelv/ui/tests/image_source.rs`（8 项：PNG RGBA 直通保留与元数据、`on_load` 仅一次、声明逻辑尺寸与密度变体选择、JPEG/WebP/GIF 按内容解码、动画 GIF/WebP/APNG 首帧、最大目标像素等比缩小且逻辑尺寸不变、未知/损坏/超限字节进入 error 且运行时继续可用、预解码来源直接 Loaded）、`gelv/ui/tests/image_runtime.rs`（10 项：缓存命中直接 Loaded 且无占位闪烁、LRU 淘汰未固定条目、显示固定与卸载释放、失败按来源身份记录与新身份重试、同键合并一次解码与独立取消、陈旧成功/失败不落地且不写失败记录、隐藏/卸载取消且 UI 不阻塞、运行时互相隔离、清空接口保留显示固定、事件每请求一次且来源/选项变化启动新请求）、`gelv/ui/tests/image_geometry.rs`（3 项：适合模式保持比例与边界、非法尺寸拒绝、四态与来源切换下盒子与内容矩形不变）和 `gelv/ui/tests/image_svg.rs`（18 项：形状/渐变/`use`/viewBox/密度与 `max_pixels`/声明逻辑尺寸覆盖/运行时挂载与缓存键、闸门、取消、陈旧结果、失败记录、26 个恶意或非法 SVG 用例、尺寸/像素/字节限制）核对。`gelv/ui/src/svg.rs` 另有 8 个单元测试覆盖嗅探、最小 SVG 栅格化为直通 RGBA8、元素与属性拒绝、DOCTYPE/ENTITY/处理指令、引用缺失/类型不符/成环、引用链深度、尺寸与规模上限以及错误消息关键词。

真实窗口绘制由 `gelv/ui/tests/image_paint.rs` 与 `image_paint_states.rs` 核对：PNG、半透明 PNG 与背景的 sRGB source-over、JPEG、WebP、GIF 首帧、SVG 分色、Cover/Contain/Original 的内容矩形、盒外不画、圆角裁剪、祖先裁剪、深色主题几何与像素、100% 到 200% 的 SVG 重栅格与 PNG 源像素保持；状态用例核对 Error、Empty、Loading、Loaded 的序列、border box 跨状态与主题不变、占位表面与边框、来源切换不残留、纹理复用与释放、缓存命中与清空。`gelv/ui/tests/runtime_image.rs`、`runtime_image_gate.rs`、`runtime_image_scale.rs`、`runtime_image_frames.rs`、`runtime_image_layout.rs` 与 `runtime_image_layout_size.rs` 覆盖 `ViewHost` 下的 Image 根与布局叶：加载/绘制/重建回调一次、切源不残留、Error 占位与回调一次、SVG 加载、闸门阻塞下 UI 仍响应且卸载取消、UiScale 2.0 的重栅格与物理盒、后台完成只唤醒所需帧且空闲 0 帧、HStack/Grid/Adaptive/SplitPane/ScrollArea 中的图像叶/盒先于像素/未选方案不挂载/滚动平移与视口裁剪、缺尺寸时的可读错误；浮层内容中的图像由 `overlays_wiring_content_media.rs` 与 `overlays_wiring_content_gaps.rs` 覆盖。组件层由 `gelv/components/tests/image_behavior.rs` 核对信息性头像与装饰性缩略图的加载、像素、默认圆角、回调一次、Error 盒内图标与「无法加载图片」文案墨迹、极小盒仅图标且盒子不变，由 `component_semantics.rs` 核对信息性/装饰性语义与失败描述。`gelv/ui/tests/image_view.rs`（2 项）核对公开原语构造、链式入口、容器形状与 `AccessibleName` 规则。

接口与样式守卫由 `gelv/ui/tests/api_surface.rs` 的 `image_view_builder_exposes_only_contract_controls` 冻结 `ImageView` 的八个公开入口、参数类型白名单与 `From<ImageView<M>> for Element<M>`；`gelv/components/tests/api_surface.rs` 把 `image.rs` 纳入公共文件与样式面文件，冻结根导出 `Image`/`ImageSource`/`ImageFit` 与签名白名单；trybuild 用例 `pass_image_public_api.rs`、`fail_image_raw_style.rs`、`pass_image_view_public_api.rs`、`fail_image_view_raw_size.rs` 核对公开调用形状与裸数字宽度/圆角拒绝；`component_api_samples` 与 `component_tokens` 核对 Image 的调用形状、alt 规则、默认 `RADIUS_3` 尺寸与四主题 token 解析。平台 UIA/读屏客户端输出不在这些自动核对的范围内。
