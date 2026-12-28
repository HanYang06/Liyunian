# 2026-12-26 M4 度量与颜色值：sRGB 值层、source-over 实证与度量收敛

相关：[color-surfaces.md](../../design/liyunian-gelv/color-surfaces.md)、[theme-metrics.md](../../design/liyunian-gelv/theme-metrics.md)、[gelv/ui README](../../../gelv/ui/README.md)、[M3 底座选型记录](2026-12-26-base-selection.md)。

本文记录 M4 第 2 步「度量与颜色值」的实现决定、混合空间调查证据、验证命令与结果、以及留给后续子系统的部分。

## 范围与起点

- 任务：在 `gelv/ui` 中提供 sRGB 颜色值、sRGB 编码值上的 source-over 与多层合成、经 `ThemeSnapshot` 的语义角色解析、WCAG 相对亮度/对比度辅助；把颜色值接入现有 Box 绘制；把取整、物理像素吸附、hairline、圆角夹取与物理/逻辑换算收敛为 `metrics.rs` 的单一实现；提供 DPI/缩放变化后的 `UiScale` 数值重算 helper。
- 起点：分支 `task/m4-metrics-color`，worktree `D:/Project/Liyunian-worktrees/m4-metrics-color`，从 main `868556c` 切出；实现期间 main 前进到 `12ab31b`（只改 `AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`），已用 `git merge main` 快进合入本分支，无冲突、未 rebase。
- 写作用域：`gelv/ui/src/color.rs`（新）、`gelv/ui/src/metrics.rs`、`gelv/ui/src/contract/mod.rs`、`gelv/ui/src/adapter/paint.rs`、`gelv/ui/src/lib.rs`、`gelv/ui/tests/color_blending.rs`（新）、`gelv/ui/tests/metrics_scale.rs`（新）、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、本记录。未改根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、`themes/`、`gelv/token`、`gelv/theme`、`docs/design`；没有新增依赖，`Cargo.lock` 未变。

## 决定 1：颜色值层是 crate 私有模块

`src/color.rs` 以私有 `mod color;` 加入 `lib.rs`，不新增公开模块或公开导出；`tests/api_surface.rs` 新增 `color_value_layer_stays_crate_private` 守卫，确认 `mod color;` 存在、没有 `pub mod color` / `pub use color`，且 `color.rs` 不列入 `PUBLIC_FILES`。页面与公共样式面仍然只接收 `Token<Color>`，编译失败样例 `tests/ui/fail_raw_color*.rs` 保持不变。

`Srgb` 的取值与算法：

- 四个 `f64` 分量存 sRGB 编码值，归一化 `0.0..=1.0`；`Srgb::from_token(Color)` 走 `from_components`，对非有限或越界分量返回带分量名的 `UiError`，不夹取。`gelv_token::Color` 的十六进制解析已经保证合法范围，这里的校验是绘制边界的防线，单元测试覆盖负值、`>1`、`NaN`、`±∞`。
- `over(backdrop)`：不透明底色时就是 design 公式 `out = src * a + dst * (1 - a)`；底色带 alpha 时按一般 Porter–Duff source-over 求未预乘结果（`a_out = a_src + a_dst * (1 - a_src)`，`rgb_out = (rgb_src * a_src + rgb_dst * a_dst * (1 - a_src)) / a_out`），两者全透明时返回全透明黑而不是 NaN。
- `over_layers(backdrop, layers)`：按从下到上的顺序折叠叠加，后面的层盖在前面的层之上；状态层的 selected → hover / pressed 与阴影多层共用它。
- `resolve(&ThemeSnapshot, Token<Color>)`：经已预热快照取值，再转成 `Srgb`；`RenderContext::color` 改为返回 `Srgb` 并调用它。缺失或未预热角色保持 `ThemeSnapshot::get` 的既有失败契约；数值越界（正常不会发生）以带角色 key 的 panic 报出，不静默夹取。
- WCAG 2.x 辅助：`relative_luminance` 用阈值 `0.04045` 的 sRGB 线性化与权重 `0.2126/0.7152/0.0722`；`contrast_ratio(foreground, background)` 先把带 alpha 的前景按 source-over 叠到不透明背景，再算 `(L亮 + 0.05) / (L暗 + 0.05)`。这里只提供单点算法，不复制 `gelv-theme` 的完整对比度矩阵。
- `to_rgba8` 按 `round(分量 × 255)` 量化，供像素探针与测试期望使用。

合成与 WCAG 辅助是状态层运行时与测试共用的实现，当前切片还没有状态层的生产调用点；`color.rs` 在模块级放行 `dead_code`，等状态层运行时接入后消费。

## 决定 2：GPU 混合空间——GPUI 0.3.0 的 D3D11 路径就是 sRGB 编码值 source-over

调查方式：直接读本机 cargo registry 中锁定版本的源码，再用真实窗口像素探针确认落盘结果。源码位置如下（`C:/Users/Hy06/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`）：

- `gpui-0.3.0/src/color.rs`：`Rgba`（第 36–48 行）与 `Hsla` 的相互转换（`From<Hsla> for Rgba` 第 194–222 行、`From<Rgba> for Hsla` 第 677–713 行）；`paint.rs` 用 `Srgb → gpui::Rgba → gpui::Hsla` 交给 GPUI，GPUI 内部不做线性化。
- `gpui_renderer_d3d11-0.3.0/src/directx_renderer.rs`：`RENDER_TARGET_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM`（第 71 行，非 `_SRGB` 格式）；`create_blend_state`（第 1555–1565 行）设置 `BlendEnable = true`、`BlendOp/BlendOpAlpha = D3D11_BLEND_OP_ADD`、`SrcBlend = D3D11_BLEND_SRC_ALPHA`、`DestBlend = D3D11_BLEND_INV_SRC_ALPHA`、`SrcBlendAlpha = D3D11_BLEND_ONE`、`DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA`；不透明矩形走 `create_opaque_blend_state`（第 1573–1582 行，`BlendEnable = false`）。
- `gpui_renderer_d3d11-0.3.0/src/shaders.hlsl`：`hsla_to_rgba`（第 157–204 行）输出 sRGB 编码的 RGBA；纯色背景在 `background_color`（第 345–350 行）直接返回、不做渐变抖动（抖动只在渐变分支第 392–395 行）；简单图元在 `quad_fragment`（第 557–560 行）直接返回 `input.background.color0`；`is_opaque_rectangle`（第 522–527 行）把不透明、无圆角、无边框的矩形送进不透明通道，其余半透明矩形走 quad 通道的有混合路径。

结论：D3D11 的 `UNORM` 渲染目标混合的是已经编码成 sRGB 的存储值，混合状态是 `SRC_ALPHA` / `INV_SRC_ALPHA` / `ADD`，因此屏幕结果就是 color-surfaces §2 要求的 sRGB 编码值 source-over；**不需要** CPU 预合成、线性空间转换或修改 GPUI 着色器。适配层只把 `Srgb` 转成 GPUI 颜色类型，不做别的变换。

像素探针见 `gelv/ui/tests/color_blending.rs`（真实窗口 + `render_to_image`，`UiScale = 1.25`）：场景把 `color.state.hover/pressed/selected/disabled` 单独以及 selected → hover / selected → pressed 两两嵌套地叠在 `bg.surface`、`bg.canvas`、`bg.subtle` 上，另放一个不透明的 `bg.raised` 对照；每个 48dp 实心方块取几何报告里的中心物理像素，避开圆角、边框与抗锯齿边。期望值由测试独立实现同一公式（不调用 `src/color.rs`），并同时算出一个“如果在线性空间混合”的对照结果。

实测（`cargo test -p gelv-ui --test color_blending -- --nocapture`，本机 Windows 11 / 125% 显示 / D3D11）：四 profile 共 36 个探针全部通过；与独立 sRGB 期望的最大偏差为 1 个 8 位单位（多数为 0，原因是 HSL 往返与 8 位量化舍入），窗口像素 alpha 恒为 255。抽样：

| 用例 | 实测 RGB | 独立 sRGB 期望 | 线性空间对照 | 说明 |
| --- | --- | --- | --- | --- |
| light `bg.surface` + `state.hover` | `[234, 233, 230]` | `[234, 233, 230]` | `[242, 241, 239]` | 编码值混合差 9 个单位 |
| light `bg.surface` + `state.selected` + `state.hover` | `[211, 215, 223]` | `[211, 215, 223]` | `[229, 229, 233]` | 两层嵌套后差 18 |
| dark `bg.surface` + `state.selected` | `[39, 43, 51]` | `[39, 43, 51]` | `[51, 65, 101]` | 暗色下线性对照偏差 50 |
| dark-high `bg.surface` + `state.selected` + `state.hover` | `[47, 50, 55]` | `[47, 50, 55]` | `[87, 93, 108]` | 差 53 |
| light-high `bg.surface` + `state.selected` + `state.hover` | `[215, 218, 227]` | `[215, 219, 226]` | `[236, 236, 239]` | 实测偏差 1，仍在 ±1 内 |

探针在差异足够大（线性对照与 sRGB 期望最大通道差 ≥3）时还断言实测更接近 sRGB 结果而不是线性结果；全部满足。既有 16 张截图基线没有变化（不需要更新，详见决定 3）。

验证范围：只在当前 Windows 11 + GPUI 0.3.0 + D3D11 + 本机 GPU/驱动下验证；跨 GPU、跨驱动、跨底座或未来 GPUI 改变混合路径时需按 color-surfaces §2 重跑探针并做截图回归，不能只凭源码推断。

## 决定 3：度量换算收敛到 `metrics.rs`

`metrics.rs` 现在是取整、吸附与换算的唯一实现；`contract::RenderContext` 的 `app_scale`、`viewport_dp`、`physical_px`、`physical_len`、`physical_rect`、`physical_to_logical` 全部委托给它，并新增 `border_px`、`hairline_px`、`radius_px` 上下文入口：

- `snap_len(dp) = round(dp × effective)`：半值远离零。
- `snap_rect(rect)`：`x`、`y`、右边缘、下边缘分别取整再求宽高并夹到非负；`physical_rect` 用它，`PhysicalRect` 类型也移到 `metrics.rs` 并在 `contract` 重导出，`testing.rs` 的 `crate::contract::PhysicalRect` 路径不变。
- `border_px(dp) = snap_len(dp).max(hairline_px())`：配置了边框时线宽至少 1 物理像素；`hairline_px()` 是不依赖实例的关联函数，恒为 1 物理像素（`border.hairline` 的保留语义，不是固定 dp）。
- `radius_px(radius_dp, box_width_px, box_height_px)`：先 `snap_len(max(radius, 0))`，再夹到 `min(宽, 高) / 2`（整数物理像素）；`radius.full` 不会溢出盒尺寸，奇数边长向下取半。
- `to_logical(physical_px, system_dpi) = physical_px / system_dpi`；`app_scale_f64` 与 `viewport_dp` 统一有效 dp 视口的换算。

`adapter/paint.rs` 只做三处接线：`to_hsla` 改收 `Srgb`、边框线宽改调 `render.border_px(...)`、圆角改调 `render.radius_px(node.paint.radius, border_box.width, border_box.height)`（去掉 paint 内部的 `min(... / 2)` 夹取）；其它几何与文本分支未碰。`testing.rs` 的几何报告仍通过 `RenderContext::physical_len` 与自己的半边长夹取报告同样的数值，本轮没有改 `testing.rs`；`RenderContext::hairline_px` 目前尚未有 Box 公开入口调用（Box 公开 API 还没有 hairline 参数），留给 Box 核心原语接入。

**基线结果**：`cargo test -p gelv-ui --test screenshots --locked` 的 16 个用例全部通过且没有设置 `GELV_UPDATE_BASELINES`，即 16 张 PNG 与 16 份几何 JSON 与基线逐项一致；`git status` 中 `gelv/ui/tests/baselines/**` 没有改动。原因是现有用例的边框线宽（1dp/2dp）与圆角在四档缩放下取整结果本就 ≥1px 且夹取结果不变，新 helper 只是把同一公式收敛到一处。

**`UiScale::recompute`**（公开 API）：`recompute(self, previous_system_dpi, new_system_dpi, app_scale_override: Option<f32>) -> Result<UiScale, UiError>`。`app_scale_override = None` 时用 `self.effective / previous_system_dpi` 反推并保留原应用缩放；`Some(scale)` 改用新应用缩放；再按 `new_system_dpi × 应用缩放` 通过 `from_app_scale` 构造新值。任一参数非有限或非正数、乘积越界都返回 `UiError`，原 `UiScale` 不可变。只做数值重算，不监听 `WM_DPICHANGED`，不修改窗口或布局。

## 测试与检查结果

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过 |
| `cargo test --workspace --locked` | 通过（含下表各测试） |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo test -p gelv-ui --lib --locked` | 27 passed；新增 `color::tests::*` 8 项、`metrics::tests::*` 10 项（其中 8 项新增、2 项原有保留） |
| `cargo test -p gelv-ui --test metrics_scale --locked` | 5 passed |
| `cargo test -p gelv-ui --test color_blending --locked -- --nocapture` | 1 passed（36 个像素探针） |
| `cargo test -p gelv-ui --test api_surface --locked` | 6 passed（含新增 `color_value_layer_stays_crate_private`） |
| `cargo test -p gelv-ui --test screenshots --locked` | 2 passed；16 张截图与几何 JSON 保持基线，未更新 |
| `cargo test -p gelv-ui --test compile_fail --locked` | 9 个 should-fail + 1 个 pass 样例通过，`.stderr` 未变 |

新增单元测试覆盖：

- `color::tests`：token 分量转换（含 alpha）、非法分量报错不夹取、不透明底色 source-over 设计公式、半透明底色 Porter–Duff、多层叠加顺序（交换顺序结果不同）、WCAG 红绿蓝参考亮度、黑白 21:1 与 `#767676` 对白底约 4.54:1、半透明前景先合成再算、真实主题四 profile 的 `ThemeSnapshot` 角色解析与状态层半透明性。
- `metrics::tests`：100/125/150/200% 下多组 dp 的物理取整期望表、矩形四边分别取整（含 0.4dp 宽得 1px 与 1.2dp..4.5dp 的 125% 例）、边框至少 1px、0.75dp 在 200% 下为 2px、hairline 恒 1px 且不比 hairline 细、圆角先取整后半边长夹取（含奇数像素、零尺寸与负半径）、物理↔逻辑往返与有效 dp 视口、`recompute` 保留/覆盖应用缩放与非法输入。

## 复现命令

```powershell
cd D:/Project/Liyunian-worktrees/m4-metrics-color
cargo test -p gelv-ui --lib --locked
cargo test -p gelv-ui --test color_blending --locked -- --nocapture
cargo test -p gelv-ui --test metrics_scale --locked
cargo test -p gelv-ui --test api_surface --locked
cargo test -p gelv-ui --test screenshots --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo deny check
```

## 遗留与交接

- `color.rs` 的 `over`/`over_layers`/`relative_luminance`/`contrast_ratio`/`to_rgba8` 目前由单元测试与像素探针使用；状态层运行时（`src/state.rs`，后续任务）接入后消费这些辅助，届时可移除模块级 `dead_code` 放行。
- `UiScale::recompute` 只是数值 helper；`WM_DPICHANGED`、宿主应用缩放切换、窗口重建与跨显示器行为仍需宿主/适配层事件接线（M4 后续任务）。
- `border.hairline` 的 1 物理像素语义已有 `UiScale::hairline_px`、`RenderContext::hairline_px` 与单测，但 Box 公开 API 仍只有 `Token<Length>` 线宽、没有 hairline 入口；由 Box 核心/后续原语按 theme-metrics §5.4 接入。
- 混合空间证据只覆盖当前 GPUI 0.3.0 Windows D3D11 与本机 runner；跨 GPU/驱动、跨底座以及未来底座升级需重跑 `tests/color_blending.rs` 并做截图回归。
- 截图/几何基线的跨机器容差矩阵仍未建立（沿用 M4 首段遗留）；本轮没有改基线，无需更新评审。
- 未改公共样式面：`Box` 仍只接受 `Token<Color>`/`Token<Length>`/`SizeRule`；没有新增依赖，`Cargo.lock` 未变。
