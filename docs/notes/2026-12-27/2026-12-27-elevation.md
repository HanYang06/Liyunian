# 格律抬升与阴影记录（2026-12-27）

任务：M4 第 8 步「抬升与阴影」（task-36，Timeline tree=tree-d6410adbbe657be9，tasks=m4-elevation）。工作树 `D:/Project/Liyunian-worktrees/m4-elevation`，分支 `task/m4-elevation`，从 main `06083f4` 切出。本文件是过程与决策记录；当前事实以 `gelv/ui/README.md` §5/§7/§10 与代码为准。

## 1. 交付内容

- `gelv/ui/src/elevation.rs`（新，crate 私有）：解析已预热快照中的 `Token<Elevation>` 为 `ResolvedElevation`（`shadow: Vec<ShadowLayerSpec>`、`surface: Srgb`、`border: Option<Srgb>`）；`ShadowLayerSpec` 保存 dp 偏移/高斯 σ/spread 与 `Srgb` 颜色；`shadow_logical_px` 统一 dp → GPUI 逻辑像素换算；防御性清洗非有限值与负 σ。
- `gelv/ui/src/box_model.rs`：`Box::elevation(Token<Elevation>)` 公开入口；`BoxPaint.elevation: Option<ResolvedElevation>`；measure/arrange 共用 `effective_border_width`（elevation 配对边框的线宽规则），排布时解析 elevation 配对并在 `BoxPaint` 中只保存一次结果，几何与绘制共用。
- `gelv/ui/src/contract/mod.rs`：`RenderContext::shadow_logical_px`（`dp × 应用缩放`）；`LayoutContext::theme()` 供排布阶段解析 elevation。
- `gelv/ui/src/adapter/paint.rs`：按 `BoxPaint.elevation` 选择配对背景/边框颜色，并把阴影层映射为 GPUI 0.3.0 `BoxShadow`：`blur_radius = σ 逻辑像素`、`spread_radius = 带符号 spread 逻辑像素`、偏移与圆角同源；层顺序保持 token 列表顺序。
- `gelv/ui/src/lib.rs`：声明私有 `mod elevation;` 并更新模块/颜色文档。
- 测试：`src/elevation.rs` 3 个单元测试；`tests/elevation.rs` 2 个测试（四 profile × 四缩放真实窗口截图基线 + 像素探针；纯几何与配对边框规则）；新增 `tests/ui/fail_raw_elevation.rs`、`tests/ui/fail_elevation_private.rs` 及 `.stderr`；`tests/ui/pass_box_public_api.rs` 加入 `.elevation(tokens::ELEVATION_*)` 调用形状；`tests/api_surface.rs` 增加 `elevation_layer_stays_crate_private` 守卫（私有模块、无 gpui 标识符、不列入 `PUBLIC_FILES`）。
- 新基线：`tests/baselines/elevation/screenshots/*.png`（16 张 1600×1000）、`manifest.json`、`README.md`（更新/审查流程）。既有 `tests/baselines/screenshots/**` 16 张 PNG 与 `geometry/**` 16 份 JSON 未改动。
- 文档：`gelv/ui/README.md` 标题/§1/§3/§5/§6/§9/§10/§11；本记录；`tests/baselines/elevation/README.md`。

## 2. GPUI 0.3.0 阴影能力与参数实测证据

来源（本机 cargo registry，`gpui-0.3.0` / `gpui_renderer_d3d11-0.3.0` 源码；预检与擂台记录在 `docs/notes/`）：

- **API**：`gpui-0.3.0/src/style.rs` 的 `BoxShadow { color: Hsla, offset: Point<Pixels>, blur_radius: Pixels, spread_radius: Pixels, inset: bool }`；`Styled::shadow(Vec<BoxShadow>)`（`gpui-macros-0.3.0/src/styles.rs`）设置 `box_shadow`。`BoxShadow::new(offset_x, offset_y, color).blur_radius(px).spread_radius(px)` 构造；v0 不使用 `.inset()`。
- **blur_radius = 高斯标准差 σ**：`gpui_renderer_d3d11-0.3.0/src/shaders.hlsl:977` 把 `shadow.blur_radius` 直接传给 `prepare_blurred_rounded_rect(..., sigma)`；没有 CSS `box-shadow` 的 `blur_radius = 2σ` 换算。预检 §4.6 的像素样本与 `analysis/shadow.json`、`screenshots/shadow*.png` 已实测该语义。
- **偏移与 spread**：`gpui-0.3.0/src/window.rs::paint_drop_shadows`：`shape_bounds = cover_bounds((bounds + shadow.offset).dilate(shadow.spread_radius))`；`spread_radius` 可正可负（预检 B 组正 spread 外向扩张、负 spread 收缩通过）。偏移与 spread 是窗口逻辑像素，作用于元素 bounds。
- **单位与缩放**：`paint_drop_shadows` 里 `blur_radius = shadow.blur_radius.scale(scale_factor)`，`shape_corner_radii = corner_radii.scale(scale_factor)`，阴影图元边界留出 `3σ` 尾巴；`BoxShadow` 的长度是**窗口逻辑像素**，GPUI 在绘制时乘 `scale_factor` 变成物理像素。格律的换算因此是 `dp × 应用缩放（UiScale.effective / 系统 DPI）` 交给 GPUI，再由它乘系统 DPI 还原成 `dp × UiScale.effective`；每次都按逻辑单位重算，不拉伸位图。
- **圆角**：阴影的 `shape_corner_radii` 来自元素 `.rounded()`（与背景/边框同一 `radius_px`），预检 A 组圆角外/内像素与 C3“子内容自绘同圆角”证明阴影遵守自身圆角；父级圆角不参与阴影或裁剪形状。
- **祖先裁剪**：`paint_drop_shadows` 把当前 `snapped_content_mask()` 写进阴影图元；GPUI 的 `overflow_hidden` 产生矩形 `ContentMask`。预检 C1（父容器外 8px 回到画布色、父容器内子块阴影可见）与本次 `tests/elevation.rs` 的 clip 探针共同验证：祖先 clip 裁掉阴影越界部分。
- **自身 clip 不裁自己的阴影**：`adapter/paint.rs` 的盒元素（含 `.shadow`）画在 `overflow_hidden` 包装器之外，包装器只包 children；因此本盒 `clip(true)` 只裁子项与子树，阴影仍在盒外可见（本次探针在卡片自身 border box 外、clip 父容器 padding 内采样到变暗）。
- **多层与顺序**：`paint_drop_shadows` 按切片顺序插入阴影图元，`Scene::finish` 对 `shadows` 的排序是稳定排序（同 order 保持插入顺序）；因此阴影列表顺序即绘制顺序，后列出的层叠在上面。格律按 token `shadow` 列表顺序原样交给 GPUI：base.css 中 contact 在前、ambient 在后。四个 profile 的两层阴影颜色同色相不同 alpha，视觉上顺序不造成明显差异；本约定写入 README §5。
- **sRGB/source-over**：`adapter/paint.rs` 把 `color::Srgb` 经 `Rgba → Hsla` 交给 GPUI（与背景/边框同一转换，无预乘/线性化）；D3D11 渲染目标 `B8G8R8A8_UNORM` + `SRC_ALPHA`/`INV_SRC_ALPHA` 的 sRGB 编码值混合已由 `tests/color_blending.rs` 像素探针证实验证（四 profile × 九组表面/状态层，最大偏差 1 个 8 位单位）。阴影的 alpha 颜色走同一混合路径；本次截图/像素探针验证了阴影可见性、圆角、裁剪与缩放，但未对阴影渐变区域逐像素计算精确期望色（高斯渐变的解析期望超出本任务范围）。

## 3. 四级配方解析与配对

`elevation::resolve(snapshot, token)` 读取 `ThemeSnapshot::get(Token<Elevation>)` 的已解析 `Elevation { shadow, surface, border }`，转换结果为：

| 等级 | shadow 层（dp：offset_x, offset_y, σ, spread, 颜色） | surface | border |
| --- | --- | --- | --- |
| `elevation.flat` | `[]` | `color.bg.canvas` | 无（`None`） |
| `elevation.raised` | `(0, 1, 2, 0, color.shadow.contact)`；`(0, 4, 12, -2, color.shadow.ambient)` | `color.bg.raised` | `color.border.subtle` |
| `elevation.overlay` | `(0, 2, 4, 0, color.shadow.contact)`；`(0, 8, 24, -4, color.shadow.ambient)` | `color.bg.overlay` | `color.border.subtle` |
| `elevation.modal` | `(0, 4, 8, 0, color.shadow.contact)`；`(0, 16, 48, -8, color.shadow.ambient)` | `color.bg.modal` | `color.border.subtle` |

- 颜色全部来自真实主题角色（`color::resolve` 对照验证），`Srgb` 保留带 alpha 分量；单元测试在四个 profile 上逐项核对四个等级的层数、顺序、偏移/σ/spread 与 surface/border/颜色角色。`tests/baselines/elevation` 中四个 profile 的像素探针再次验证实际绘制色。
- **错误/非法情形**：主题在 `gelv_theme` prepare 阶段已保证 `elevation.*` 是完整复合值、`surface`/`border`/`color` 是已解析的颜色 token 引用、`Length` 非负且有限、`SignedLength` 有限（tokens.md §3.7）。因此 `resolve` 正常路径不返回错误；非有限偏移/σ/spread 防御性归 0、负 σ 夹到 0（`ShadowLayerSpec::sanitized`，单测覆盖）；颜色越界按角色 key 报可读 panic（不静默夹取）；未登记/未预热的 token 按 `ThemeSnapshot::get` 既有契约失败，不做 fallback。
- **配对唯一性**：`Box::elevation(token)` 的解析结果保存于 `BoxPaint.elevation`（在 `arrange_box` 中解析一次）；绘制背景/边框颜色与阴影都取同一个 `ResolvedElevation`，组件无法只取阴影而换用别的 surface 颜色。阴影解析层保持 crate 私有（`api_surface` 守卫 `elevation_layer_stays_crate_private`）。

### 3.1 边框宽度与优先级决定

elevation token 只携带 `border` 颜色引用，不携带线宽。按任务授权由本任务决定：

- `Box::elevation(token)` 设置后，**背景与边框颜色只来自等级配对**；`.background(...)` 与 `.border(...)` 的颜色被忽略（配对覆盖由像素测试卡验证），从而杜绝“modal 阴影 + 别的 surface 背景”的乱配。
- 等级带边界时，边框线宽按 Box 的 border token 规则：优先用 `.border(_, width)` 配置的线宽 token；未配置时用 `border.1`（1dp）。等级 `flat` 无边界：不画边框、线宽为 0（即使写了 `.border` 也不进几何）。
- **配对边框是真实的 Box 边框**（参与 box-model 的 `padding_box`/`content_box` 内缩，Hug 尺寸按 Box 规则包含边框），与 `.border` 的既有几何语义一致；`.elevation` 不改变 **border box** 的尺寸/位置、命中矩形、滚动范围、绘制顺序，阴影不进 `LaidOutBox.geometry`。固定尺寸的卡片加不加 elevation，border box 与命中矩形一致由 `tests/elevation.rs` 的纯几何测试证明；如果将来要求配对边框也不参与盒模型，需要先改 box-model/Surface 设计再调整实现。
- 多次调用 `.elevation` 以最后一次为准；`flat` 的配对 surface 是 canvas，所以在 `BG_SURFACE` 父面上能看到一个无阴影无边框的 canvas 子盒。

## 4. 绘制、裁剪与缩放决定

- **共用同一份排布结果**：elevation 的解析值随 `LaidOutBox.paint.elevation` 传给 `paint.rs`；`BoxPaint.background`/`border_color` 在 elevation 盒上为 `None`（testing 几何 JSON 对这类盒的 background/border_color 为 null；既有 16 份几何 JSON 不含 elevation 盒，未变）。
- **层顺序**：token 的 `shadow` 列表顺序原样保持为绘制顺序（contact 先画、ambient 后画在上面），与 GPUI 图元插入顺序一致。
- **尺寸换算**：偏移、σ、spread 都用 `RenderContext::shadow_logical_px` = `dp × 应用缩放`；不吸附物理像素（σ 是连续高斯参数；偏移与几何吸附的关系：元素位置仍按物理像素吸附，阴影随元素 bounds 移动；本次像素探针在 100/125/150/200% 下采样同一 dp 偏移，`light` 12dp 处阴影深度恒为 18 个 RGB 单位和、`light-high` 恒为 15、`dark` 恒为 3；`dark-high` 在 12dp 处 8 位量化后为 0，但 0–4dp 近边缘探针仍见严格变暗）。这验证了阴影按逻辑单位重算而非按固定物理像素写死。
- **裁剪**：本盒 `clip(true)` 只把子项放进定位在 padding box 的 `overflow_hidden` 容器；带阴影的盒元素在容器外，故自身阴影不被本盒 clip 裁掉。祖先 `clip(true)` 的容器把子盒元素（含阴影）包在 `overflow_hidden` 内，阴影被矩形遮罩裁剪。测试：子盒在父 padding 区内右侧 4dp 采样比 `BG_SUBTLE` 更暗（阴影可见）；父盒外侧 3/8/16dp 采样等于 `BG_CANVAS`（无泄露）。
- **圆角**：元素与阴影共用 `radius_px = min(round(radius_dp × effective), min(w_px,h_px)/2)`；`radius_px > 0` 时元素 `.rounded`，GPUI 同时用于背景、边框与阴影。探针确认圆角外包围盒角落不被配对表面色填满，卡片中心为表面色。
- **高对比/暗色**：阴影 alpha 由 `color.shadow.contact/ambient` 随 profile 变化（高对比更低），几何不变；像素探针确认四 profile 下配对表面与 `BORDER_SUBTLE` 边界都按真实 token 绘制且二者不同色，高对比/暗色下靠表面色调与边界仍可辨识层级，不单靠阴影。

## 5. 测试与基线结果

- `cargo test -p gelv-ui --lib --locked elevation::`：3 passed（四级配方解析/配对/颜色、防御性清洗、逻辑像素换算）。
- `cargo test -p gelv-ui --test elevation --locked`：2 passed。窗口测试覆盖 4 profile × 4 UiScale = 16 个用例，每例：截图基线零容差比较 + 像素探针（flat 无阴影/无边框/配对 canvas；raised/overlay/modal 配对表面与边界、边框宽度至少 1px、圆角像素、圆角外角、盒下方 0/1/2/4dp 至少一处严格暗于 canvas、阴影不受自身 clip 但受祖先 clip 裁剪；配对覆盖卡背景/边框色被等级覆盖且显式 2dp 线宽生效）+ 缩放一致性（light/light-high 12dp 阴影深度跨四档一致，min ≥ 3）。
- 基线：`tests/baselines/elevation/screenshots/` 16 张 PNG（light/dark/light-high/dark-high × 100/125/150/200%，每张 1600×1000；文件约 39–85 KB）、`manifest.json`、`README.md`。更新变量 `GELV_UPDATE_ELEVATION_BASELINES=1`；`GELV_ELEVATION_DEBUG=1` 可打印 12dp 阴影深度。既有 16 张 Box 基线在合入后复跑仍零差异。
- 编译期守卫：新增 `fail_raw_elevation`（`.elevation(2.0)` 期望 `Token<Elevation>`，found floating-point number）与 `fail_elevation_private`（`use gelv_ui::elevation;` 私有模块不可导入）及 `.stderr`；`pass_box_public_api` 覆盖四个等级 token 的调用形状；`api_surface` 5+1 项通过。
- 最终标准检查（合并 main 后）：见本记录末尾。

## 6. 合并 main 与冲突解决（2026-12-27）

本任务开始时 main 在 `06083f4`；工作期间 main 前进到 `e36a1df`（合入 `typography` 排版核心、适配层文本切片 `adapter/text.rs` + `Node::Text`、`semantics` 语义树模型、运行时契约文档与 `Cargo.lock` 变更）。先在 `06083f4` 上提交抬升实现（`25eaea9`），再 `git merge main`（不 rebase），冲突解决如下：

- `gelv/ui/src/adapter/paint.rs`：只冲突文件头 `use gpui::{...}` 一行——合并为同时引入我们的 `BoxShadow` 与 main 的 `TextAlign, canvas, point`；文件其余部分自动合并成功：main 的 `paint_text` 文本绘制分支与我们的 `elevation` 配对背景/边框、阴影绘制代码共存，`append_node` 的阴影/裁剪结构未受影响。
- `gelv/ui/src/lib.rs`：公开模块文档列表冲突——保留 main 的 `typography`、`semantics` 条目，同时保留 `box_model`/`motion`/`elevation` 说明；`mod elevation;` 与模块声明自动合并。
- `gelv/ui/tests/compile_fail.rs`：编译失败清单冲突——同时保留我们的 `fail_raw_elevation`、`fail_elevation_private` 与 main 的 `fail_text_raw_style`；pass 样例两者都保留。
- `gelv/ui/README.md`：main 新增 §6 文本适配层、§13 排版核心并把测试环境/限制/API/命令顺延为 §7/§10/§11/§12；逐处合并保留双方事实：开头与 §1 交付清单（Box/抬升/文本适配/排版/语义）、§3 模块表（Box 行含 elevation、加入 typography/semantics 行，移除已交付的 elevation 计划项）、§5‘绘制接线与基线’（`BoxPaint.elevation` + 文本分支见 §6，基线引用改 §7）、§10 限制（保留 main 的字体/文本/语义条目与我们的 Box/裁剪/抬升条目及 motion/host/test/API 条目）、§11 API 清单（`box_model` 加 `elevation`，保留 `typography`/`testing` 文本条目，私有清单同时含 `text` 与 `elevation`）；清理了合并产生的重复开头段落。
- `gelv/ui/src/contract/mod.rs`、`src/box_model.rs`、`tests/api_surface.rs`、`tests/testing.rs`、`Cargo.toml`、`Cargo.lock` 自动合并成功：main 的文本契约/测试环境/排版依赖与我们的 `RenderContext::shadow_logical_px`、`BoxPaint.elevation`、`elevation_layer_stays_crate_private` 守卫共存。
- 既有 16 张 Box 基线、main 的 5 张文本基线与本任务的 16 张抬升基线在合并后全部复跑通过；`Cargo.lock` 只包含 main 引入的排版依赖（本任务没有新增依赖）。

合并后的标准检查：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过（先修掉测试里 3 处 `collapsible_if`/`single_match_else`）；`cargo deny check` 通过；`cargo test --workspace --locked` 结果见下方。

合并后各测试结果：

- `cargo test -p gelv-ui --locked`（全部）：库单元测试（含 elevation 3 项）通过、`api_surface` 7、`box_core` 10、`color_blending` 1、`compile_fail`（17 个样例全部符合预期，含新增 2 个抬升样例与 main 的文本样例）、`elevation` 2、`input_script` 1、`metrics_scale` 5、`motion` 14、`public_api` 4、`screenshots` 2、`text_*`/`typography*`/`semantics*` 等 main 既有测试通过、doctests 通过。
- `cargo test --workspace --locked`：全部通过；旧 16 张 Box PNG/几何 JSON 基线、main 的 5 张文本基线与新 16 张抬升 PNG 基线均零差异（详见最终回复）。

**第二次合并 main（同日稍后）**：提交第一次合并后 main 又前进到 `dd639a2`（合入 `task/m4-text-input` 文本输入内核 `TextInputModel`、测试与文档同步）。再次 `git merge main`，冲突仅在 `gelv/ui/README.md`（开头、§1、§3 计划模块列表、§10 限制、§11 私有清单/文档）与 `gelv/ui/src/lib.rs`（公开模块文档列表）：按同一原则合并，保留 `text_input` 内核与 §11/§12 的条目、同时保留抬升条目与 `BoxPaint.elevation` 说明；`tests/api_surface.rs`、`tests/compile_fail.rs`、`src/box_model.rs`、`src/contract/mod.rs`、`adapter/paint.rs` 自动合并。合并后再次复跑 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check` 全部通过；三类基线（Box 16、文本 5、抬升 16）均零差异。

## 7. 遗留与风险

- v0 只做外阴影；不做内阴影、文字阴影或自定义阴影 API。阴影层列表顺序即绘制顺序已写入 README；若将来希望“第一层在上”的 CSS 语义，需要先改设计/主题约定再改映射（当前四个 profile 的两个颜色同色相不同 alpha，顺序影响可忽略）。
- 配对边框按 Box 盒模型参与内缩与 Hug 尺寸；若后续 Surface 组件要求 elevation 不改变任何内部布局，需要先更新 box-model/Surface 设计后再调整边框参与方式。
- 未实现静态阴影几何缓存（elevation.md §5 允许而非要求）；未接跨显示器 DPI 事件（`WM_DPICHANGED`/宿主缩放切换随宿主任务补，当前由 `UiScale` 的单一有效缩放驱动）。
- GPUI 的 `overflow_hidden` 只做矩形裁剪，祖先圆角不裁剪阴影或子内容（设计如此；需要圆角遮罩由内容/上层处理）；阴影不能被自身 clip 裁掉这一点依赖 `paint.rs` 的盒元素/子项包装结构，后续改 paint 时需保持。
- 阴影渐变的精确逐像素期望值未解析计算（高斯 σ 渐变 + 圆角 + spread 的解析/数值积分成本高）；像素探针测的是可见性、相对深度、配对色、裁剪与缩放一致性；精确 sRGB source-over 由 `tests/color_blending.rs` 的既有路径证据覆盖。
- 跨机器/GPU/驱动/DPI 的基线容差矩阵尚未建立（同 §6/§9 的既有遗留）；新基线需固定 Windows runner 重建并审阅。
- 与并行任务：gpui-scout 的文本分支可能在 `adapter/paint.rs`/`contract/mod.rs` 改动；本任务只改阴影/Box 绘制区域，提交前 `git merge main` 解决冲突并保留双方。
