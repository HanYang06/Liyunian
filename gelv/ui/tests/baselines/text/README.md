# 文本基线（`tests/baselines/text/`）

由文本适配层切片（task-29）建立：本目录与 Box 基线（`../screenshots/`、`../geometry/`）分开，16 张 Box 基线不受影响。

- **用例（5 张 PNG，1600×1000 物理像素）：** `light-100`、`light-200`、`dark-100`、`dark-200`（三行混排显式 run 文本，light/dark × 100%/200% 有效 UiScale）与 `light-100-clip`（同一文本带 `Rect(40,40,60,30)dp` 矩形裁剪）。
- **场景：** 根 Box `BG_CANVAS` 铺满视口；文本原点 (40,40)dp，字号 16dp，行高 26dp。
  - 第一行「格律 Typography 2026 😀」：Noto Sans SC 600 / Inter 400 / Inter 500 / Twemoji Mozilla（`emoji=true`，请求 600 被强制为 400），全部 `TEXT_PRIMARY`；
  - 第二行「Hello, world! 理与念。」：Inter 400 / Noto Sans SC 400，`TEXT_SECONDARY`；
  - 第三行「const n = 42;」：JetBrains Mono 400，`TEXT_PRIMARY`。
  文本 run 计划是**显式夹具**（`TextRunFixture`），不是公共样式入口；字体选择、emoji 路由与断行由排版层（typography）负责。
- **运行与更新：** `cargo test -p gelv-ui --test text_draw`；更新 `$env:GELV_UPDATE_BASELINES = 1; cargo test -p gelv-ui --test text_draw`（需评审）。
- **口径：** 同机同配置逐字节零容差；除 PNG 基线逐像素比较外，测试还检查每行墨迹非空、200% 墨迹像素明显多于 100%、缺字数（GlyphId 0）为 0、`TEXT_PRIMARY`/`TEXT_SECONDARY` 行取色正确、emoji 区域出现高饱和彩色像素、裁剪矩形外无墨迹且矩形内像素与未裁剪用例逐像素一致。失败产物写 `target/gelv-ui-failures/text-<case>/{actual.png,diff.png,report.txt}`。
- **manifest.json：** 记录 runner（窗口 `scale_factor`）、逻辑视口、profile、UiScale、字体与夹具说明（随 `GELV_UPDATE_BASELINES` 生成）。
- **后续：** 排版层接入公共 `Text` 原语后，这些夹具基线由真实原语场景重建并评审；本目录记录的是适配层切片（显式 run）的渲染真值。
