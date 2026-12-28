# 2026-12-27 受限静态 SVG 子集：白名单校验、按目标尺寸/密度栅格化与拒绝用例

相关：[image-assets.md](../../design/liyunian-gelv/image-assets.md) §7/§11、[gelv/ui README](../../../gelv/ui/README.md) §1/§3/§10/§11/§14、[2026-12-27-image-core.md](2026-12-27-image-core.md)（余项交接）、[2026-12-26-base-selection.md](../2026-12-26/2026-12-26-base-selection.md)。

本文记录 `m4-svg`（task-42）的决定、白名单、拒绝清单、依赖与许可、测试证据与余项。实现位于 crate 私有的 `gelv/ui/src/svg.rs`（不公开、不进 `PUBLIC_FILES`）、`gelv/ui/src/image.rs`（`ImageFormat::Svg`、`detect` 与解码分支）、`gelv/ui/tests/image_svg.rs`；公开面只增加 `ImageFormat::Svg` 变体，`ImageSource`/`ImageRuntime` 其余接口不变。

## 起点与任务

- 从最新 main `2f9a4a6`（已含 image 资源核心）切出 worktree `D:/Project/Liyunian-worktrees/m4-svg`、分支 `task/m4-svg`；任务板 `task-42`。完成后按流程 `git rebase main` 保持线性、四项标准检查全绿，等 lead 审查通过后再 `git merge --no-ff task/m4-svg` 合入 main、清理 worktree、保留分支；不 push。
- 起点状态：`ImageFormat::detect` 只识别 PNG/JPEG/WebP/GIF 魔数，SVG 与未知格式进入 error；`decode_job` 在工作池里按格式解码光栅字节。SVG 继续经 `ImageSource::from_bytes` → 请求键 → 工作池 → 缓存/失败/取消/事件同一路径，只新增 `ImageFormat::Svg` 分支。
- 设计依据：[image-assets.md](../../design/liyunian-gelv/image-assets.md) §7 要求“矢量图像支持受限的静态 SVG：只使用形状、路径与渐变等绘制原语，不含脚本、事件、动画、外部引用、foreignObject、滤镜与需要外部字体的文字；按目标尺寸与密度栅格化以保持缩放清晰，颜色由资产自身固定，不随主题改变”；§11 的格式与安全验收要求“受限 SVG 正常显示并在 100%–200% 下清晰；含脚本或外链的 SVG 进入 error，不崩溃、不执行外部访问”。

## 决定 1：格式识别与公开面

- `ImageFormat` 增加 `Svg` 变体（枚举已是 `#[non_exhaustive]`）；不新增第二套图像 API，不新增根重导出，`ImageSource`/`ImageRuntime` 接口不变，SVG 与光栅走同一请求/缓存/失败/取消/事件路径。
- `ImageFormat::detect` 先判 PNG/JPEG/GIF/WebP 魔数，再调用 crate 私有 `svg::looks_like_svg`：跳过 UTF-8 BOM（`EF BB BF`）、XML 空白、可选 `<?xml ...?>` 声明（含 `xml-stylesheet` 等 `<?xml...` 前缀，交给校验阶段拒绝）、`<!-- -->` 注释与 DOCTYPE 后，根元素必须以小写 `<svg` 开头且后接空白、`>` 或 `/`；`<svgfoo>`、`<SVG>`、`<html><svg/></html>` 均不识别为 SVG。带 DOCTYPE 的 SVG 仍识别为 SVG，由校验阶段以 DTD/ENTITY 被拒绝报错。不看文件扩展名（测试用 id `logo.png` 的 SVG 字节验证按内容识别）。
- 公开导出快照不变（`ImageFormat` 不在根重导出列表，`PUBLIC_FILES` 不新增文件）；`tests/api_surface.rs` 11 项守卫与导出快照通过。

## 决定 2：独立白名单校验（fail closed）

进入 usvg/resvg 之前先用 `roxmltree 0.21.3` 解析（`ParsingOptions { allow_dtd: false }`）并独立扫描全部节点与属性；另在解析前对原始字节做 ASCII 大小写不敏感的 `<!doctype`/`<!entity` 预扫。任何不满足都返回可读中文 `UiError`，成为运行时 error 状态，不 panic、不读文件或网络、不执行脚本。

**允许元素（15 个）：** `svg`（仅根，嵌套 `svg` 拒绝）、`g`、`defs`、`clipPath`、`use`、`path`、`rect`、`circle`、`ellipse`、`line`、`polyline`、`polygon`、`linearGradient`、`radialGradient`、`stop`。元素命名空间只允许无命名空间或 SVG 命名空间（`http://www.w3.org/2000/svg`）；节点上的命名空间声明只允许 SVG、xlink（`http://www.w3.org/1999/xlink`）与 XML 保留命名空间。

**允许属性（44 个无命名空间属性 + `xlink:href`）：** `id`、`width`、`height`、`x`、`y`、`rx`、`ry`、`cx`、`cy`、`r`、`x1`、`y1`、`x2`、`y2`、`points`、`d`、`viewBox`、`preserveAspectRatio`、`transform`、`href`、`gradientUnits`、`gradientTransform`、`spreadMethod`、`fx`、`fy`、`fr`、`offset`、`fill`、`fill-opacity`、`fill-rule`、`stroke`、`stroke-width`、`stroke-linecap`、`stroke-linejoin`、`stroke-miterlimit`、`stroke-dasharray`、`stroke-dashoffset`、`stroke-opacity`、`opacity`、`clip-path`、`clip-rule`、`stop-color`、`stop-opacity`、`pathLength`。属性命名空间只允许无命名空间或 xlink（xlink 只接受 `href`）。

**引用与值规则：**

- `href` 只允许出现在 `use` 与 `linearGradient`/`radialGradient` 上且必须是 `#id`；`use` 目标只能是形状或 `g`（`path`/`rect`/`circle`/`ellipse`/`line`/`polyline`/`polygon`/`g`），渐变 `href` 目标只能是线性/径向渐变；同一元素多个 href 拒绝。
- `fill`/`stroke` 只接受 `none`、颜色字面量或整段单个本地 `url(#id)`（可带成对引号与空白；目标是线性/径向渐变）；不允许回退/组合（如 `url(#g) red`）或先颜色后 `url()`。
- `clip-path` 只接受 `none` 或整段本地 `url(#id)`，目标是 `clipPath`。
- 任何属性值出现 `url(` 而属性不是 `fill`/`stroke`/`clip-path` 都拒绝；全部属性值（命名空间声明除外）按 ASCII 大小写不敏感拒绝 `currentcolor`、`var(`、`javascript:`、`vbscript:`、`data:`、`file:`、`http://`、`https://`、`ftp://`、`@import`、`expression(`。
- `id` 只允许非空 ASCII 字母/数字与 `-`、`_`、`.`，同一文档内重复 id 拒绝；所有 `href`、`url(#id)` 必须解析到已存在且类型匹配的目标（未解析引用不交给 usvg 忽略）。
- 根尺寸之外，`width`/`height` 等属性值不强制单位（如内部形状可用百分比，由 usvg 相对 viewport 解析）；根元素的 `width`/`height` 必须是数字或 `px` 后缀、有限正数，`viewBox` 必须恰好 4 个有限数字且宽高为正。

**拒绝清单：**

- 元素：`script`、`style`、`foreignObject`、`image`、`text`/`tspan`/`textPath`/`tref`、`filter` 与全部 `fe*`、`animate`/`animateTransform`/`animateMotion`/`animateColor`/`set`/`discard`、`pattern`、`mask`、`marker`、`a`、`symbol`、`switch`、`view`、`title`/`desc`/`metadata`、`iframe`/`video`/`audio`/`canvas`/`html`/`body`、任何未列出的未知元素、嵌套 `svg`。
- 属性：任何 `on*` 事件属性（显式“事件属性”消息）、`style` 属性（显式消息）、任何未列入白名单的属性、任何非允许命名空间的属性、任意 `xlink:*` 非 `href`。
- 文档结构：`DOCTYPE`/`ENTITY`、XML 处理指令（`<?xml-stylesheet ...?>` 等）、元素间非空文本内容（文字必须在资产中转为轮廓路径）、非法 XML/非 UTF-8/截断、根不是 `svg`。
- 引用：外部/远程/data/file 的 `href` 或 `url()`、缺失目标、目标类型不符、`use`/渐变/clipPath 引用环（含经组的间接环）、引用链超过 8 层；`use` 展开后实例数超过 16384。
- 尺寸/限制：根缺 width/height 且无 viewBox、只提供 width/height 之一、百分比/其它单位/0/负/非有限尺寸、viewBox 宽高 <= 0、逻辑尺寸超过 `max_dimension`（dp 按像素口径）、最终栅格目标超过 `max_dimension`、总像素超过 `max_pixels`、编码字节超过 `max_source_bytes`。

**规模上限：** 元素 4096、嵌套深度 64、单属性值 256 KiB、`d`/`points` 累计 1 MiB、引用 512、`use` 64、引用链深度 8、`use` 展开实例数 16384；编码字节沿用 `max_source_bytes`。这些上限由 `svg.rs` 单元测试与集成拒绝用例覆盖。

## 决定 3：固有尺寸、密度与栅格化

- 固有逻辑尺寸：根 `width`/`height`（数字或 `px`，px 视为 dp）优先；两者都缺省时取 `viewBox` 宽高；只给一边拒绝。`ImageSource::with_logical_size` 的声明逻辑尺寸覆盖固有尺寸作为输出逻辑尺寸（与光栅路径语义一致，布局先看声明值）。
- 目标像素 = 输出逻辑尺寸 × 请求密度 `ImageRequestOptions::density`（四舍五入、最少 1 像素）；`max_pixels` 目标盒存在且更小时按 `min(box_w/w, box_h/h)` 等比缩小并 round/clamp 到盒内（不放大、不拉伸）；最终目标单边/总像素按 `ImageRuntimeConfig` 的 `max_dimension`/`max_pixels` 校验，逻辑尺寸也先按 `max_dimension` 拒绝超大 viewBox。
- 例：8×8 逻辑在密度 1.0/1.5/2.0 下分别栅格成 8×8/12×12/16×16；逻辑尺寸与元数据密度对应保持 8×8 与请求密度；密度 2.0 + `max_pixels(8,8)` 得到 8×8；`max_pixels(64,64)` 不放大仍为 8×8；密度 2.0 + `max_pixels(4,8)` 等比缩为 4×4。
- 栅格化：`usvg::Options` 显式 `resources_dir = None`、`style_sheet = None`、`default_size = 固有逻辑尺寸`；`usvg::Tree::from_data` 解析校验后的文本；`tiny_skia::Pixmap::new(target_w, target_h)`，`resvg::render(&tree, Transform::from_scale(target_w/tree_w, target_h/tree_h), &mut pixmap.as_mut())`；整个解析+渲染包在 `catch_unwind`，失败或 panic 转 `UiError`。resvg 的 `text`/`system-fonts`/`raster-images` 特性由 gpui 的传递依赖启用，但白名单在进入 usvg 前就拒绝文字、位图与外部资源，`Options` 也不提供资源目录/样式表/字体数据库（默认空 `fontdb`）。
- 颜色与透明：`tiny_skia::Pixmap` 内部为预乘 RGBA8，使用 `take_demultiplied()` 反预乘得到直通 alpha 的 sRGB RGBA8；透明区域精确为 `(0, 0, 0, 0)`（集成测试对矩形外/裁剪外/圆外像素逐字节断言），抗锯齿边缘允许舍入误差（测试容差 2）；颜色由资产自身固定，不读取 `currentColor`/CSS 变量/主题，不随主题改变。
- 元数据：`pixel_size` = 栅格化后尺寸，`logical_size` = 输出逻辑尺寸，`density` = 请求密度，`format = Some(ImageFormat::Svg)`；位图/元数据进入同一 `ImageRuntime` 缓存、失败记录、取消/陈旧丢弃、事件、请求键（来源 id/version + 变体哈希 + 密度 bits + max_pixels）与 LRU 路径。

## 决定 4：运行时与闸门复用（无额外代码路径）

- `decode_job` 在识别 `ImageFormat::Svg` 后调用 `decode_svg_job`：校验 + 栅格化全部在工作线程内、`ImageDecodeGate` 之后执行，因此 `test-support` 的 `ImageDecodeGate` 对 SVG 同样生效（同键合并只栅格化一次、取消/隐藏/卸载/来源切换的陈旧结果丢弃、失败按来源 id/version 记录且新身份重试、UI 线程不阻塞）。
- 失败记录：任何白名单/引用/尺寸/限制/解析/栅格化错误都返回 `Err(UiError)`，按现有路径写入失败记录并交付一次 `ImageEvent::Error`；缓存不写入失败条目；后续合法 SVG 在同一运行时继续加载（测试在每个拒绝批次后验证）。
- 未改 `adapter`/`contract`/`paint`、根 `Cargo.toml`/`AGENTS.md`/`docs/roadmap.md`/`docs/todo.md` 或任何基线。

## 依赖与许可

- 新增直接依赖：`resvg = { version = "=0.49.0", default-features = false }` 与 `roxmltree = "=0.21.3"`，版本与 `Cargo.lock` 中 gpui 已带入的传递依赖完全一致；`usvg 0.49.0`、`tiny-skia 0.12.0` 经 `resvg` 的公开再导出（`resvg::usvg`、`resvg::tiny_skia`）使用，不加直接依赖、不引入新版本或新包。`Cargo.lock` 只在 `gelv-ui` 的依赖列表增加 `resvg` 与 `roxmltree` 两行。
- 许可（registry 清单核对）：`resvg` / `usvg` / `svgtypes` / `simplecss` = `Apache-2.0 OR MIT`；`roxmltree` = `MIT OR Apache-2.0`；`tiny-skia` = `BSD-3-Clause`；`imagesize` = `MIT`。这些包在加入前已由 gpui 带入 lock，`cargo deny check` 的 advisories/bans/licenses/sources 全部通过。

## 测试证据（最终代码上实跑）

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过（exit 0） |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过（exit 0） |
| `cargo test --workspace --locked` | 通过（exit 0）：`gelv-ui` 单元测试 137 passed（含 `svg` 8 项）；`api_surface` 11 passed；`image_svg` 18 passed；`image_source` 8 passed；`image_runtime` 10 passed；`image_geometry` 3 passed；其余套件与 doctests 全过 |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` |

- `tests/image_svg.rs`（18 项）：矩形/圆/椭圆/线/折线/路径（evenodd、三次贝塞尔曲线）/线性与径向渐变（含渐变 href 继承）/g transform/opacity/clipPath/本地 use 与 xlink:href 的关键像素与透明背景断言；viewBox-only、`px` 与无单位宽高的固有逻辑尺寸；100%/150%/200% 密度与 max_pixels 夹取（不放大/非等比等比缩小/逻辑尺寸不变）；声明逻辑尺寸覆盖固有尺寸；运行时 mount→poll_wait→Loaded 与 Load 事件一次、缓存命中直接 Loaded、不同选项三个缓存键、闸门阻塞 UI 与同键合并且只栅格化一次、隐藏/卸载取消、来源切换陈旧丢弃、失败按身份记录与新版本重试；26 个恶意/非法 SVG 用例（script、onload、animate、外链 href、远程 image、data URL、foreignObject、filter、text、style 元素、style 属性、DOCTYPE/ENTITY、currentColor、var()、坏 XML、无尺寸、超大尺寸、百分比尺寸、use 环、70 层深嵌套、未知元素、未知属性、嵌套 svg、xml-stylesheet、外部命名空间、@import）全部 error 且运行时继续可用；单独配置验证单边/总像素/密度导致的目标超限与字节上限。
- `src/svg.rs` 单元测试（8 项）：嗅探（BOM/XML 声明/空白/注释/DOCTYPE/`<svgfoo>`/大写/不完整注释）、最小 SVG 栅格化为直通 RGBA8、元素/属性/事件/style/`currentColor`/`var()`/foreignObject/filter/text/嵌套/未知拒绝、DOCTYPE/ENTITY/PI、外部/缺失/类型不符/环引用、引用链深度、尺寸/像素/路径数据/字节上限与错误消息关键词。
- 既有 `image_source`/`image_runtime`/`image_geometry` 全部保持通过（`ImageFormat` 无冲突断言）。

## 余项与交接

- 未纳入白名单的 SVG 特性（`pattern`/`mask`/`filter`/`text`/`marker`/`symbol`/动画/样式表/字体/位图嵌入等）按拒绝进入 error；后续若需要扩展白名单，须先更新设计与安全用例，并保持 fail-closed。
- `Image` 组件（M5 批 1）与适配层 `Node::Image`/纹理绘制、loading/error 占位、alt/装饰性语义与 live region 规则不在本任务；SVG 已可作为 `ImageSource` 经同一运行时消费。
- 主题切换不重新栅格化（颜色由资产固定）；密度选项由组件绑定 `UiScale`，缩放变化通过 `ImageRequestOptions::density` 产生不同目标像素的 SVG 位图。
- 合并前若 main 前进，我会 `git rebase main` 并重跑四项标准检查；审查通过后按指示 `git merge --no-ff task/m4-svg`、清理 worktree、保留分支，不 push。
