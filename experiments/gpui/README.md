# GPUI 0.3.0 能力预检实验工作区

本目录是 M3 底座选型之前的**一次性预检工作区**：只验证 GPUI 0.3.0 在 Windows 上的能力边界并留下证据，不是生产代码，也不会变成产品架构。结论与逐项分析见 [docs/notes/2026-12-26-gpui-precheck.md](../../docs/notes/2026-12-26-gpui-precheck.md)。

## 隔离方式

- 自带 `[workspace]`（本目录 `Cargo.toml`），不加入仓库根 workspace，也不改根 `Cargo.toml` / `Cargo.lock`；本目录有自己的 `Cargo.lock`。
- `/target/` 与 `/.cargo-home/` 在本目录 `.gitignore` 中忽略，不入库。
- `.cargo-home/` 是预检时为避开共享 Cargo 包缓存锁而创建的隔离 Cargo 主目录（registry/cache + src）。删掉它也能用默认 `~/.cargo` 重新 `cargo fetch`，只是首次要重新下载约 420 个包。

## 版本与工具链（重要）

- `gpui = "=0.3.0"`（crates.io，Apache-2.0，2026-12-09 发布）。`gpui` 只含框架本体，Windows 上真实开窗/输入/无障碍/渲染必须再加 `gpui_platform = "=0.3.0"`，它会在 Windows 选择 `gpui_platform_windows` 0.3.0 与 `gpui_renderer_d3d11` 0.3.0（D3D11）。
- **仓库根 `rust-toolchain.toml` 固定的 Rust 1.99.0 编译不了 GPUI 0.3.0**：`gpui-macros 0.3.0` 使用了 `str::trim_prefix_suffix`，在 1.99.0 上仍是不稳定特性（E0658，见 `evidence/logs/03-build-smoke.log`）。本目录的 `rust-toolchain.toml` 单独固定 `1.101.0`（2026-12-22），构建与探针均在该工具链下完成；它只影响在本目录内执行的 cargo 命令。若 M3 选定 GPUI，需要 lead 决定是否把仓库根工具链抬到 1.101.0（共享文件，由 lead 改）。
- Windows 上编译 D3D11 渲染器需要 Windows SDK 的 `fxc.exe`（本机为 Windows SDK 10.0.26100.0）。GPUI 的 `build.rs` 会查找它，或读取 `GPUI_FXC_PATH`。
- 固定字体：探针从 `C:/Windows/Fonts/NotoSansSC-VF.ttf`（OFL，Noto Sans SC 可变字体，SHA-256=`763146584cf0710223441356b4395e279021b0806c196614377a7a0174ae074a`）读入进程注册，不安装到系统，也不把字体文件复制进仓库。换机器复现需要该文件或替换 `precheck/src/lib.rs::FIXED_FONT_PATH`。

## 目录

```text
experiments/gpui/
├── Cargo.toml / Cargo.lock        # 自带 [workspace] 的一次性工作区
├── rust-toolchain.toml            # 实验专用 1.101.0
├── precheck/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs                 # 固定字体加载、证据目录、像素助手
│       ├── input_example.rs       # 取自 gpui 0.3.0 examples/input.rs（Apache-2.0）的参考输入框；无撤销重做
│       └── bin/
│           ├── probe.rs           # text / anim / layout / overlay / list 程序化探针
│           ├── visual.rs          # text / shadow / overlay / list / dpi 真实窗口离屏截图
│           ├── input_probe.rs     # 输入：打字/选区/剪贴板/IME 合约序列
│           ├── input_live.rs      # 人工微软拼音测试用活体输入框
│           ├── live_app.rs        # AccessKit/UIA 活体窗口（真实可见）
│           └── smoke.rs           # 最初的最小出图冒烟
├── scripts/
│   ├── run-all.ps1                # 一键重跑全部探针 + 截图 + 确定性比较 + UIA（约 60-90 秒，会弹窗）
│   ├── uia-inspect.ps1            # 用 Windows UI Automation 读取活体窗口并 Invoke/Toggle
│   └── collect-version.ps1        # 收集版本/环境/cargo tree/lock 证据
└── evidence/
    ├── version/                   # crates.io 元数据、Cargo.lock 包校验和、环境、字体哈希
    ├── logs/                      # 构建、工具链安装、探针、UIA 等日志
    ├── analysis/                  # 各探针 JSON、summary.txt、determinism.txt、source-audit.md
    └── screenshots/               # text / shadow / overlay / list / dpi-*.png 及局部放大图
```

## 运行

前提：Rust 1.101.0（`scripts` 或手工 `rustup toolchain install 1.101.0 --profile minimal --component rustfmt --component clippy`）、Windows SDK fxc.exe、`C:/Windows/Fonts/NotoSansSC-VF.ttf`。在本目录执行（`rust-toolchain.toml` 会选中 1.101.0）：

```powershell
cd D:/Project/Liyunian-worktrees/m3-gpui-precheck/experiments/gpui
$env:CARGO_HOME = (Join-Path $PWD '.cargo-home')   # 可选：复用预检隔离缓存，或去掉让 Cargo 用默认位置
cargo build --bins --offline                        # 首次去掉 --offline 让它取包
pwsh -NoProfile -File scripts/run-all.ps1 -SkipBuild
```

单跑某一项：

```powershell
cargo run -q --bin probe --offline -- text      # text | anim | layout | overlay | list
cargo run -q --bin visual --offline -- shadow   # text | shadow | overlay | list | dpi
cargo run -q --bin input_probe --offline
cargo run -q --bin input_live                   # 人工：微软拼音组字、剪贴板、选区（没有撤销重做）
# UIA 冒烟：两个终端，或直接
pwsh -NoProfile -File scripts/run-all.ps1 -SkipBuild   # 已包含 UIA
```

注意：`visual` 与 `live_app` 会打开真实窗口（`visual` 每个场景约 1 秒，`live_app` 默认 18-40 秒后自动退出）。GPUI 0.3.0 在 Windows 上没有 `VisualTestAppContext`（仅 macOS）也没有 `current_headless_renderer`，所以截图走真实窗口的 `Window::render_to_image()`（D3D11 staging readback，需要 `test-support` feature）；窗口会短暂出现在屏幕上。

## 证据怎么看

- `evidence/analysis/summary.txt`：一次完整运行的 60 条断言；其中 `visual-shadow.rounded_clip_cuts_child_corners` 是**已记录的 GPUI 缺口，预期 FAIL**，其余应全 PASS。
- `evidence/analysis/determinism.txt`：文本探针 JSON 与 `text.png` / `shadow.png` 两次独立运行的 SHA-256。
- `evidence/analysis/source-audit.md`：GPUI 0.3.0 / gpui_platform_windows / gpui_renderer_d3d11 源码位置引证。
- `evidence/screenshots/shadow.png` 与 `shadow-c2-crop.png`：圆角裁剪子内容漏色的直接证据；`shadow-c3` 在整张图右下区域展示子内容自绘圆角的规避方案。
- 报告：[../../docs/notes/2026-12-26-gpui-precheck.md](../../docs/notes/2026-12-26-gpui-precheck.md)。

## 已知限制

- 真实微软拼音组字、真实 Windows 剪贴板、Narrator 读屏、鼠标拖选都未自动验证；`input_live` 留给人工。
- 截图确定性只在同一台机器/同一 DPI(125%)/同一 GPU 驱动上验证；跨机器需要固定测试镜像并用容差或统一参考渲染器。
- `visual dpi` 用真实 `WM_DPICHANGED` 切换 96/120/144/180/192 DPI；屏幕只有 1920x1080@125%，>150% 时窗口被系统限制，所以记录的“逻辑视口”不再是 800x600（图像尺寸仍等于逻辑视口×缩放）。
- `input_example.rs` 是 GPUI 示例的复制件（Apache-2.0），仅作预检参考实现，不进产品代码；撤销/重做需在格律文本内核里自建。
