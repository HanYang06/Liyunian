# iced arena 证据目录

这是 M3 擂台 iced 侧的运行产物，由 `experiments/iced/scripts/arena-run.ps1` 生成；说明与结论见
[docs/notes/2026-12-26/2026-12-26-iced-arena.md](../../../../docs/notes/2026-12-26/2026-12-26-iced-arena.md)。
数值是 debug 构建下的一次性测量，不是性能预算。

## 布局

- `analysis/tokens.json`：真实 themes/ 四个 profile 的 token 冒烟（106 角色、语义/引用/对比度检查、prepare 拒绝、override 传播、light/dark 差异），13 项检查。
- `analysis/typography.json`：字体加载与 emoji 探针（Noto Color Emoji 的 CBDT 彩色字形、Noto Emoji 单色、系统回退）。
- `analysis/propagation.json`：只改 4 个 token 的前后截图与像素差。
- `analysis/matrix.json`（及 `matrix-run1/2.json`）：36 张截图的元数据（布局类别、逻辑视口、行范围、哈希），两次独立进程结果一致。
- `analysis/bench.json`：启动、warm 帧、连续输入、滚动、10k 跳转、非虚拟化对照，以及 wgpu 无头对照。
- `analysis/memory.json`：真实窗口 idle / heavy 两档的进程工作集与私有内存。
- `screenshots/`：`workspace-<profile>-<100|125|150|200>.png` 16 张、5 个场景 × 4 profile（100%）20 张、字体/emoji 探针 5 张、`emoji-ui-stack.png`、propagation 2 张。
- `logs/`：各 mode 的原始输出（tokens、typography、propagation、bench、matrix-run1/run2、determinism、memory-*.stdout/stderr、uia-tree、uia）、`cargo-test.log`、`environment.txt`、`resolved-versions.txt`、`precheck-clipboard-selftest.txt`。

## 重新生成

在 `experiments/iced` 下：

```powershell
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-run.ps1
```

脚本会依次重建 arena、跑全 workspace 无头测试、tokens、typography、propagation、bench、两遍 matrix、真实窗口内存与 UIA 冒烟。
单个 mode 的命令见记录第 10 节。
