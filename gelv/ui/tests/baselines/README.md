# Box 基线（四 profile × 四 UiScale）

本目录是 `tests/screenshots.rs` 的冻结基准，在本机 Windows 11、显示 125%（窗口 `scale_factor = 1.25`）上生成。

- `screenshots/<profile>-<scale>.png`：16 张读回图像（1600×1000 物理像素）。
- `geometry/<profile>-<scale>.json`：同一用例的几何快照（dp 矩形、物理像素矩形、边框/圆角/裁剪、token key）。
- `manifest.json`：runner（窗口缩放）、逻辑视口（1280×800）、profile、有效 UiScale、字体与容差口径（字体从 `assets/fonts/` 动态扫描，当前 7 族 13 个 TTF，开窗前注册）。

口径：同机同配置逐字节比较（零容差）；几何 JSON 语义相等。换机器、GPU/驱动或显示缩放时，在固定 Windows runner 上重建基准，并用明确写进测试配置的容差比较；容差不在测试里临时放宽。跨机容差矩阵尚未建立（见 `gelv/ui/README.md` §7/§10）。

重新生成（必须逐项审阅 PNG 与几何 JSON 的变化原因，不能全量更新掩盖错误）：

```powershell
$env:GELV_UPDATE_BASELINES = 1
cargo test -p gelv-ui --test screenshots
```

失败时实际图、差异图（差异像素亮红）、几何 JSON 与失败报告写到 `target/gelv-ui-failures/<case>/`。用例与场景见 `tests/screenshots.rs`。
