# 2026-12-27 图像资源核心（M4→M5 批 1 前置）：来源、后台解码、缓存、取消与拟合几何

相关：[image-assets.md](../../design/liyunian-gelv/image-assets.md)、[color-surfaces.md](../../design/liyunian-gelv/color-surfaces.md)、[gelv/ui README](../../../gelv/ui/README.md) §1/§10/§11/§14、[2026-12-26-component-api-contract.md](../2026-12-26/2026-12-26-component-api-contract.md) §5.1、[2026-12-27-pause-checkpoint.md](2026-12-27-pause-checkpoint.md)。

本文记录 `m4-image`（task-34）的决定、线程/缓存模型、接口、测试证据与余项。实现位于 `gelv/ui/src/image.rs`（公开 `pub mod image`）、`gelv/ui/tests/image_source.rs`、`gelv/ui/tests/image_runtime.rs`、`gelv/ui/tests/image_geometry.rs`。

## 起点、暂停恢复与历史整理

- 任务在分支 `task/m4-image`、worktree `D:/Project/Liyunian-worktrees/m4-image` 进行；暂停前保存了检查点 `9f734c0`（包含初版 `image.rs`、三个图像测试文件、`Cargo.toml`、`lib.rs` 与 `api_surface.rs` 接入）。暂停期间 main 前进并合入 elevation（e0a7803）、state（289746b）与文档。
- 恢复时先按当时流程 `git merge main` 解决冲突；随后 lead 发布新规：任务分支同步 main 一律用 `git rebase main`，不再把 main 的合并节点带进任务分支。于是中止该次未提交的合并，把已解决冲突后的 `Cargo.toml`、`lib.rs`、`tests/api_surface.rs` 结果备份，`git rebase main` 把检查点与后续修复提交重放到 main（`3ba563d`）上：`505a5cc wip(checkpoint)…` → `2e4576b fix(ui): 完善图像解码闸门与并发/取消测试` → 本次收尾提交（README §14 与本记录）。分支历史线性，没有 `Merge branch 'main' into task/...` 节点。
- rebase 冲突只在 `gelv/ui/Cargo.toml`、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`：`Cargo.toml` 同时保留 main 的 `ttf-parser`/`unicode-linebreak`/`unicode-segmentation` 与 `image`（非可选、`default-features = false`、`png`/`jpeg`/`webp`/`gif`）；`lib.rs` 同时保留 image 模块文档与 main 的 box_model/typography/semantics/text_input 模块条目、全部 `pub mod` 与重导出（`pub mod image;` 加入，未加根重导出）；`api_surface.rs` 的 `PUBLIC_FILES` 由 14 变 15（加入 `image.rs`），`expected_modules` 加入 `image`，保留 main 的 `STYLE_SURFACE_FILES`（box_model、typography）与 elevation/state 私有守卫。`Cargo.lock` 沿用 main 的结果（image 0.25.10 与所需传递依赖已在 lock 中，gelv-ui 的 image 从可选变必需不改写 lock 条目），`--locked` 检查通过。

## 决定 1：公开模块与来源句柄

- `gelv/ui/src/image.rs` 公开为 `pub mod image`；`ImageSource`、枚举、运行时与辅助类型都在该模块下，**不**做根重导出。M5 `gelv_components` 是独立 crate，按冻结契约重导出 `ImageSource`/`ImageFit` 或在 `Image` 组件里包装；本任务不新增 `Image` 组件、`AccessibleName` 或任何 GPUI 类型（`api_surface` 的公共文件扫描覆盖 `image.rs`）。
- `ImageSource` 是不透明、不可变、Clone-cheap 的句柄（`Arc<SourceInner>`）：稳定 `id` + `version`、按密度升序的变体、可选声明的逻辑尺寸、整体内容哈希。`from_bytes(id, version, bytes)` 建 1x 编码变体；`with_variant(density, bytes)` 追加变体（密度必须有限正数、重复密度报错）；`with_logical_size(Size)` 声明清单逻辑尺寸；`from_decoded(id, version, bitmap, density)` 直接提供已解码位图（不再经过工作池）。`PartialEq`/`Eq` 以 id+version+内容哈希判定同一来源身份；克隆与构造不复制像素/字节。
- id 为空或全空白报 `UiError`；逻辑尺寸/密度/最大目标像素零、负、非有限都报错，不夹取。来源字节是否可解码留给请求阶段（失败进入 error 状态，不让构造因坏字节 panic 或阻塞）。
- 内容哈希是 FNV-1a 64 位：逐变体覆盖密度 bits 与来自字节（长度+内容）或预解码像素（宽、高、RGBA8）的摘要，来源哈希再按密度排序混合变体数与各摘要；相同内容跨 id 得到相同哈希，字节或密度改变即不同。哈希只用于资源去重/身份，不参与跨来源的缓存共享（请求键仍含来源 id/version）。
- 逻辑尺寸：声明了就用声明值（多密度变体共享同一逻辑尺寸）；未声明时由解码像素尺寸除以所选变体密度得到（单 1x 变体即 1 像素 = 1dp）。`ImageSource::logical_size()` 在解码前即可给布局使用；未声明且需要固有尺寸时由组件用回退盒子/纵横比，解码后的元数据不反向改变布局。

## 决定 2：解码与安全限制

- 格式按内容魔数识别：PNG 签名、`FF D8 FF`（JPEG）、`GIF87a`/`GIF89a`、`RIFF....WEBP`；不看扩展名，不接受 BMP/HEIC/AVIF/视频/SVG（SVG 当前与未知格式一样进入 error，见余项）。
- 解码用 `image` 0.25.10（正式依赖，`default-features = false`，特性只开 `png`/`jpeg`/`webp`/`gif`；与 Cargo.lock 已有版本一致，不引入新版本；同一依赖继续供 `testing.rs` 在 `test-support` 下读写 PNG 基准，`test-support` 特性不再需要 `dep:image`）。`ImageReader::with_format(..., 识别出的格式).limits(...).decode()` 在后台线程执行：`max_image_width=max_image_height=max_dimension`、`max_alloc=max_pixels*4`，解码后再检查源尺寸/总像素上限（防御性双保险）；默认 64 MiB 来源字节、单边 8192 像素、16,777,216 像素，均可经 `ImageRuntimeConfig` 调小/调大。
- GIF、APNG 与动画 WebP 的 `ImageDecoder::read_image`（GIF 的 `next_frame_info` 首帧、WebP 的 `read_image` 首帧、PNG 解码器默认首帧）只返回第一帧，动图不播放 `into_frames` 不被调用；三个首帧用例用真实两帧编码字节（GIF 由 `GifEncoder` 生成；APNG 与动画 WebP 由 Pillow 12.3 生成为小夹具常量）验证首帧红色、次帧蓝色不出现。
- 解码结果 `DynamicImage::into_rgba8()` → 直通 alpha 的 sRGB RGBA8（PNG/JPEG/WebP/GIF 解码器本身输出 sRGB 编码的 8 位值；不做 ICC/广色域转换、不线性化、不预乘、不主题着色）。透明合成由后续绘制层按 color-surfaces §2 的 sRGB source-over 进行；`tests/image_source.rs` 用带半透明/全透明像素的 PNG 验证缓冲区逐字节保留直通 alpha 与 RGB 值。
- `ImageRequestOptions::with_max_pixels(w, h)` 在直通 RGBA 上用 `image::imageops::resize(..., FilterType::Triangle)` 等比缩小到目标盒内（不放大），输出尺寸保持原纵横比；逻辑尺寸仍由原始像素/密度或声明值给出，不随缩小改变。
- 解码包在 `catch_unwind` 里，解码器 panic 转成 `UiError`；损坏/截断/未知格式/非法尺寸/超限全部成为 error 状态，不崩溃。

## 决定 3：每窗口运行时、请求生命周期与缓存

- `ImageRuntime` 是一个窗口私有的值对象，不是全局；内部有 `Arc<WorkerShared>`（任务队列 `Mutex<VecDeque<Job>>` + `Condvar` + 完成通道 `Sender<CompletedJob>` + 配置 + 可选测试闸门）与 `Vec<JoinHandle>`。默认 2 个工作线程（配置 1..=32 验证），每个线程一次只取一个任务，故并发有界。`Drop` 置 shutdown、清空队列、唤醒并 join 全部线程。
- 请求键 `RequestKey { source: (id, version), variant_hash, density_bits, max_pixels }`：来源身份 + 所选变体内容哈希 + 请求密度（f32 bits）+ 目标像素上限。同键在 `inflight: HashMap<RequestKey, InflightJob>` 合并，`subscribers: Vec<slot_index>` 是引用计数；新句柄挂到已有进行中请求只追加订阅，不重复入队；取消一个句柄只移除它的订阅；最后一个订阅移除时从 inflight 删除并置 `cancelled: AtomicBool`（排队任务在 worker 取出后跳过，进行中任务完成后也不发送；即使完成消息已进入通道，`apply_completion` 找不到 inflight 或校验 job id/句柄当前 key 不符时静默丢弃）。
- 句柄表 `handles: Vec<HandleSlot>` 带 generation 与空闲槽复用；`ImageHandle { index, generation }` 是 Copy 值。句柄字段含来源、选项、状态、当前请求键、job id、位图、元数据、待交付事件与可见性。挂载/切换/释放逻辑都经 `release_request` 统一解除订阅、取消失效任务、解除缓存固定并丢弃未交付事件；`unmount` 之后旧句柄所有读取返回 `None`/`false`。
- 状态与事件：`mount` 时按优先级检查失败记录（直接 `Error` + 待交付 `Error`）→ 缓存命中（立即 `Loaded`、`pin` 缓存条目、待交付 `Load`，不出现 Loading）→ 已有 inflight（`Loading` 并挂订阅）→ 新请求（编码变体入队、`Loading`；预解码变体直接按缓存命中式写入但计入当前句柄的 pin）。每个请求只在完成时把 `event` 设为 `Load`/`Error` 一次；`take_event` 取走即清空，普通轮询与重渲染不产生新事件。来源/选项与当前相同是空操作（不重启请求、不重复 `on_load`）；不同来源/选项会取消旧请求并启动新请求（新请求可交付自己的一个事件）。
- `set_visible(false)` 隐藏：释放请求、位图、事件与缓存固定，若仍有来源状态置 `Loading`（不显示占位，但再次可见会重新请求）；`set_visible(true)` 走正常缓存/进行中/新请求路径。`set_source(None)` 回到 `Empty` 且无事件。虚拟化回收用 `unmount`/`set_visible(false)`，虚拟列表未实现项不应调用 `mount`（本模块不提供后台自动预取）。
- 成功完成：`Cache::insert` 以当前仍有效订阅数作为初始 pin 数，再把每个有效句柄置 `Loaded`、填位图/元数据并挂 `Load` 事件；同一完成消息不会重复应用。失败完成：把来源 id/version 插入 `failures` 集合，给每个有效句柄置 `Error`、清空位图/元数据/请求键并挂 `Error` 事件；被取消或陈旧的失败不写失败记录。
- 缓存：`Cache { entries: HashMap<RequestKey, CacheEntry>, total_bytes, tick }`；`CacheEntry` 保存位图、元数据、已解码字节数、`pins` 引用数、LRU `last_used`。`touch` 仅命中时更新 tick；`pin`/`unpin` 增减显示固定数；`evict_to_budget` 在 `total_bytes > cache_byte_limit` 时反复选择 `pins == 0` 且 `last_used` 最小的条目淘汰，直到回到预算内或没有可淘汰项；显示中的条目固定，因此暂时超预算也不淘汰，解除固定后立即回到预算。命中不产生占位帧；被淘汰条目再次显示走正常 Loading → 解码路径，盒子不变。`is_cached` 与 `cached_metadata` 是无副作用的查询（不改变 LRU），后者支持布局前从缓存元数据读取固有尺寸。
- 清空：`clear_cache()` 移除全部 `pins == 0` 的条目（显示中的保留，返回移除数）；`clear_failures()` 清空失败记录；`clear()` 两者都清；窗口关闭即 drop 运行时，缓存随运行时销毁。没有磁盘写入，没有任何跨窗口共享（测试用两个 `ImageRuntime` 验证缓存与失败记录互不可见）。
- 宿主/测试驱动接口：`poll()` 非阻塞排空完成通道并应用；`poll_wait(timeout)` 等待至多一个完成再排空（供测试或无事件循环宿主）；`ImagePoll { completed_jobs, changed_handles }` 报告本次实际应用的完成数与变化句柄。UI 线程只做状态表与缓存操作，从不解码像素。

## 决定 4：测试用可控解码闸门（仅 `test-support`）

- `ImageDecodeGate`（`test-support` 特性下公开，`ImageRuntime::with_test_gate(config, gate)` 安装）让 worker 在进入真实解码前等待条件变量：`reached` 计数、`waiting` 计数、`open` 位；`release()` 打开并唤醒全部，`close()` 重新关闭，`wait_reached(n, timeout)` 在当前线程等待至少 n 个 worker 到达，`wait_idle(timeout)` 等待已到达线程全部离开等待区（放行后再安全 `close()`，避免“放行后立刻关闭”的竞态），`arrive_and_wait` 是 worker 内部调用。所有等待都带超时上限（测试用 10 秒防死锁上限，不是固定延时），实际由条件变量瞬时唤醒；`poll_wait(Duration::from_millis(50))` 驱动收尾，不依赖 sleep 长时或真实网络。
- 用途：验证 UI 线程在 worker 被阻塞时调用 `mount`/`state`/`poll`/`take_event` 立即返回（测试给出 2 秒宽松上界）；同键两个句柄只到达一次闸门（解码一次）；取消一个不影响另一个；隐藏/卸载/来源切换后放行，陈旧完成不应用、不缓存、不交付事件；失败记录命中时不再到达闸门；不同选项（密度）产生第二个解码。

## 决定 5：状态机与拟合几何

- `ImageState` 为 `Empty`/`Loading`/`Loaded`/`Error`；`Image` 不可聚焦、无 hover/pressed/focus-visible/selected/disabled 交互状态，本任务不引入任何交互状态入口。
- `fit_image(fit, box_size, intrinsic) -> Result<Rect, UiError>`：验证盒子/固有尺寸为有限正数；Cover 取 `max(box_w/intrinsic_w, box_h/intrinsic_h)`，内容可超出盒子（原点可能为负），绘制层负责裁剪到盒子与圆角；Contain 取 `min(...)`，完整放入并居中；Original 取 `min(1, ...)`，不放大只缩小。三种模式都严格保持纵横比，不非等比拉伸。盒子由调用方在像素前确定，`fit_image` 不接受也不读取解码状态；`tests/image_geometry.rs` 用 200×100dp 固定盒子与 100×100dp 声明尺寸，在 Loading → Loaded → Error → Empty 及来源切换中核对盒子与三种模式的内容矩形完全相同，且加载后元数据逻辑尺寸仍是声明值而不是 2×2 像素。
- 加载占位、失败图标/短文案、alt/装饰性语义、可访问状态、圆角裁剪与最终绘制不在本任务（`Image` 组件 M5 批 1 与适配层后续）；本任务只给状态、元数据、位图与几何。

## 接口清单（模块 `gelv_ui::image`）

- `ImageSource`：`from_bytes`、`from_decoded`、`with_variant`、`with_logical_size`、`id`、`version`、`content_hash`、`logical_size`、`density_variants`；`Clone`、`PartialEq`/`Eq`、`Debug`。
- `ImageFormat::{Png, Jpeg, WebP, Gif}` + `detect`；`PixelSize`；`ImageMetadata`（`pixel_size`/`logical_size`/`density`/`format`）；`ImageBitmap`（`from_rgba8`/`pixel_size`/`width`/`height`/`rgba8`/`byte_len`）；`ImageFit::{Cover, Contain, Original}`；`fit_image`；`ImageState`；`ImageEvent`；`ImageRequestOptions`；`ImageRuntimeConfig`（默认常量与 builder/getters）；`ImageRuntime`（`new`/`with_config`、`mount`/`unmount`/`set_source`/`set_request_options`/`set_visible`、`state`/`bitmap`/`metadata`/`take_event`、`poll`/`poll_wait`、`cache_bytes`/`cache_entry_count`/`is_cached`/`cached_metadata`、`clear_cache`/`clear_failures`/`clear`、`config`）；`ImageHandle`；`ImagePoll`。
- 仅 `test-support`：`ImageDecodeGate` 与 `ImageRuntime::with_test_gate`。
- 公开接口只依赖 `gelv_ui::geometry::{Rect, Size}`、`UiError` 与标准库，不暴露 `image` crate 类型、GPUI 类型或裸颜色/样式；`api_surface` 对 `image.rs` 的底座标识符扫描与裸值类型扫描通过。

## 验证与结果（rebase 后的最终代码上实跑）

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过（exit 0） |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过（exit 0） |
| `cargo test --workspace --locked` | 通过（exit 0）；`gelv-ui` 单元测试 111 passed；`api_surface` 9 passed；`image_source` 8 passed；`image_runtime` 10 passed；`image_geometry` 3 passed；其余套件（screenshots、elevation、text_*、semantics、typography、motion、text_input、compile_fail 等）全过，doctests 全过 |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` |

`image_source` 覆盖：PNG RGBA 逐字节直通保留与元数据、`on_load` 仅一次、声明逻辑尺寸与 1x/1.5x/3x 密度变体选择、JPEG/WebP/GIF 按内容解码、动画 GIF/WebP/APNG 首帧、最大目标像素等比缩小与逻辑尺寸不变、未知/损坏/超限字节/超限尺寸/超限像素拒绝且运行时仍可继续、预解码来源直接 Loaded；`image_runtime` 覆盖：缓存命中直接 Loaded 且事件一次、LRU 淘汰未固定条目、显示固定与解除后回收、失败按 id/version 记录且新 id/version 重试与清空记录重试、同键合并一次解码与独立取消、不同选项不同请求、陈旧成功/失败不落地且不写失败记录、隐藏/卸载取消与 UI 不阻塞、两个运行时隔离、清空接口保留显示固定、来源/选项切换的事件语义与空操作；`image_geometry` 覆盖三种适合模式在多种约束下保持比例/不越界/不放大及状态切换盒子不变。`src/image.rs` 单元测试覆盖格式魔数表、来源校验与内容哈希、密度排序/重复拒绝、请求选项与配置校验、位图长度校验与拟合几何（含非有限/零尺寸拒绝）。

## 余项与交接

- **受限 SVG 子集**是下一步单列任务，未在本任务实现：需要单独的安全解析/白名单（形状、路径、渐变；拒绝脚本、事件、动画、外部引用、`foreignObject`、滤镜与需外部字体的文字）、按目标尺寸/密度栅格化以及相应拒绝用例；当前 SVG 会被格式识别拒绝并进入 error，不崩溃、不读外部资源。
- **`Image` 组件（M5 批 1）**：按契约提供 `Image::new(source, alt)` / `Image::decorative(source)` / `Image::fit(ImageFit)` / `radius` / `width` / `height` / `on_load(M)` / `on_error(M)`；把 `ImageSource` 重导出或包装；持有一个 `ImageHandle`（挂载/更新/卸载/隐藏），每帧或按消息循环调用 `poll` 与 `take_event` 把 `ImageEvent` 映射为至多一次 `M`；用 `ImageRuntime::cached_metadata` 或 `ImageSource::logical_size()` 在像素前确定盒子，用 `fit_image` 计算内容矩形；loading 用语义表面、error 用 `error` 图标 + “无法加载图片”短文案且盒子不变；信息性图像 alt 在全部状态保留、装饰性在所有状态从语义树隐藏；加载/失败不建立 live region、不自动播报；`Image` 不可聚焦、无点击。组件如何把 `ImageRequestOptions` 的密度绑定到当前 `UiScale`（例如 `with_density(ui_scale.effective())`）由 M5 接线决定，本模块只按传入密度选择变体。
- **适配层绘制**：适配层（`adapter/paint.rs`、`contract`）后续补 `Node::Image`/纹理上传；`ImageBitmap::rgba8()` 是直通 alpha sRGB RGBA8，需按 sRGB 编码值 source-over 与盒子圆角裁剪合成（沿用 color 文档与既有 GPU 探针约定）；本任务按写作用域未改 adapter/contract/paint，也未新增截图基线（无 Image 绘制）。
- **主题与缩放**：主题切换不重新解码/不重新取图（运行时与缓存不携带主题；组件复用同一 `ImageHandle`/请求键即可）；密度变体按 `ImageRequestOptions::density` 选择，缩放变化只需修改句柄选项或重新挂载，布局盒子与逻辑尺寸由声明/元数据决定、不由像素撑开；本模块不监听窗口 DPI 事件。
- **未新增依赖**：`image` 从仅 `test-support` 可选依赖提升为正式依赖并启用四种格式特性（版本与 lock 已有 0.25.10 对齐）；未新增其它 crate 或线程池库（工作池用标准库线程/队列/通道实现）。
- **基线**：本任务没有改任何截图/几何基线；既有基线与 `--locked` 检查全部保持通过。
