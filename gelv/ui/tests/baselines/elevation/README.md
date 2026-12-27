# 抬升与阴影截图基线（tests/baselines/elevation）

本目录是 `cargo test -p gelv-ui --test elevation` 的真实窗口截图基线，与 `tests/baselines/screenshots/**` 的 Box 基线彼此独立、互不覆盖。

- `screenshots/<profile>-<scale>.png`：4 profile（light / dark / light-high / dark-high）× 4 有效 UiScale（100/125/150/200%）= 16 张，图像 1600×1000 物理像素（窗口逻辑视口 1280×800、测试 runner 系统缩放 125%）。
- `manifest.json`：runner、逻辑视口、profile、缩放、场景与比较口径说明。
- 场景由 `gelv/ui/tests/elevation.rs::scene()` 定义：`BG_SURFACE` 父面内的 `elevation.flat` 子盒；64×64dp、圆角 16dp、`clip(true)` 的 `elevation.raised` / `overlay` / `modal` 卡片（各含一个 accent 子块）；带 `clip(true)` 的父容器内的 `elevation.overlay` 子盒（阴影只在父 padding 区内可见）；一个同时写了 `.background`/`.border` 颜色与 `.elevation(OVERLAY)` 的配对覆盖测试卡。

## 比较与失败产物

- 普通运行：`cargo test -p gelv-ui --test elevation --locked`，同机同配置逐字节零容差（`diff_pixels = 0`、尺寸一致）。
- 失败时诊断产物在 `target/gelv-ui-failures/elevation/<case>/`：`actual.png`、`diff.png`（差异像素亮红）、`report.txt`（全部失败消息，含像素探针）。
- 跨机器/GPU/驱动/DPI 时在固定 Windows runner 上重建基线并审阅；跨机容差矩阵尚未建立（见 `gelv/ui/README.md` §7/§10）。

## 更新与审查流程

1. 仅在审阅并接受视觉变化后更新：`$env:GELV_UPDATE_ELEVATION_BASELINES = '1'; cargo test -p gelv-ui --test elevation --locked`。
2. 更新后逐张打开 `screenshots/*.png` 核对：flat 无阴影且配对 canvas；raised/overlay/modal 有可见外阴影、圆角一致、配对表面与 `BORDER_SUBTLE` 边界正确；祖先 clip 容器外的区域回到 canvas、容器内 padding 区可见子盒阴影；配对覆盖卡使用 `BG_OVERLAY` 与 `BORDER_SUBTLE`（显式背景/边框颜色被覆盖）、线宽 2dp。
3. 不要把本目录的更新变量 `GELV_UPDATE_ELEVATION_BASELINES` 与旧 Box 基线的 `GELV_UPDATE_BASELINES` 混用；旧 16 张 `tests/baselines/screenshots/**` 不因抬升改动而变化。
4. 基线变更必须与对应实现/主题改动一起提交并单独说明原因，不允许用全量更新掩盖错误。
