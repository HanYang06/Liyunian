# GPUI 0.3.0 能力预检实验工作区

本目录是 M3 底座选型之前的**一次性预检工作区**：只验证 GPUI 0.3.0 在 Windows 上的能力边界并留下证据，不是生产代码，也不会变成产品架构。能力预检结论见 [docs/notes/2026-12-26-gpui-precheck.md](../../docs/notes/2026-12-26-gpui-precheck.md)；M3 擂台（同一目录下的 `arena` 可执行，用真实 token 核与真实主题搭出模拟页面）见 [docs/notes/2026-12-26-gpui-arena.md](../../docs/notes/2026-12-26-gpui-arena.md)。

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
│       ├── arena/                 # M3 擂台：真实 gelv-token + 真实主题的模拟页面与测量
│       │   ├── tokens.rs          # arena 用到的全部 token 句柄与 DemandSet
│       │   ├── theme.rs           # 主题准备（themes/base.css + 四配色 + override）与值换算
│       │   ├── page.rs            # 模拟页面：收件箱/阅读器/快速捕获/命令面板/模态/Toast/三档布局
│       │   ├── input.rs           # 主题化单行输入框（EntityInputHandler 合约、选区、剪贴板、IME）
│       │   ├── tokens_smoke.rs    # token 系统冒烟（不弹窗）
│       │   ├── fonts_probe.rs     # 字体注册表/字重/emoji 回退/CBDT 实测
│       │   ├── bench.rs           # 分位数统计与证据写盘
│       │   └── app.rs             # 运行模式（page/shot/startup/bench/stay/uia/diff/tokens/fonts/pixels）
│       └── bin/
│           ├── arena.rs           # 擂台可执行入口
│           ├── probe.rs           # text / anim / layout / overlay / list 程序化探针
│           ├── visual.rs          # text / shadow / overlay / list / dpi 真实窗口离屏截图
│           ├── input_probe.rs     # 输入：打字/选区/剪贴板/IME 合约序列
│           ├── input_live.rs      # 人工微软拼音测试用活体输入框
│           ├── live_app.rs        # AccessKit/UIA 活体窗口（真实可见）
│           └── smoke.rs           # 最初的最小出图冒烟
├── scripts/
│   ├── run-all.ps1                # 一键重跑全部探针 + 截图 + 确定性比较 + UIA（约 60-90 秒，会弹窗）
│   ├── uia-inspect.ps1            # 用 Windows UI Automation 读取活体窗口并 Invoke/Toggle
│   ├── run-arena.ps1              # 一键重跑 M3 擂台全套证据（约 3 分钟，会弹窗）
│   ├── arena-uia.ps1              # 对 arena 活体窗口做 UIA 冒烟（命令面板、主题切换、模态取消）
│   └── collect-version.ps1        # 收集版本/环境/cargo tree/lock 证据
└── evidence/
    ├── version/                   # crates.io 元数据、Cargo.lock 包校验和、环境、字体哈希
    ├── logs/                      # 构建、工具链安装、探针、UIA 等日志
    ├── analysis/                  # 各探针 JSON、summary.txt、determinism.txt、source-audit.md
    ├── screenshots/               # text / shadow / overlay / list / dpi-*.png 及局部放大图
    └── arena/                     # 擂台证据：summary.txt、screenshots、analysis、uia-tree*、events.log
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

+## 擂台（arena）

`arena` 是 [ui-foundation.md §6](../../docs/design/liyunian-gelv/ui-foundation.md) 的 GPUI 一侧模拟页面：真实 `gelv-token`（`gelv/token` 路径依赖）+ 真实 `themes/base.css` 与四份配色（light / dark / light-high / dark-high），没有 inline 字体夹具；字体角色 `font.ui` / `font.mono` / `font.emoji` 全部来自 `themes/base.css`，字体文件从仓库 `assets/fonts/` 的 13 个静态 TTF 注册。页面包括统一收件箱（`uniform_list` 10,000 行）、阅读器邮件卡（长中文正文、引用块、code 块、长 URL、两行 emoji 夹具）、快速捕获（主题化输入框 + 最近念头 + 四档 elevation 小卡）、命令面板（Ctrl+K，11 条命令）、删除确认模态（Tab 焦点陷阱、Esc 取消、焦点归还）、Toast（2 秒自动消失）、四档 profile 切换与 100/125/150/200% 应用级缩放；三档响应式布局按视口逻辑宽度除以 `ui_scale` 后的 dp 与 `layout.breakpoint.expanded` 1024dp、`layout.breakpoint.compact` 640dp 比较。

页面只从主题快照取值：颜色、字号/行高/字重、间距、圆角、线宽、阴影、层级、透明度全部走 token 句柄；写死的只有窗口逻辑尺寸、栏宽系数、行高合成、样例文本与少量原型常量（见 `arena/page.rs` 顶部注释）。

```powershell
cd D:/Project/Liyunian-worktrees/m3-gpui-arena/experiments/gpui
$env:CARGO_HOME = (Join-Path $PWD '.cargo-home')
cargo build --bin arena --offline
pwsh -NoProfile -File scripts/run-arena.ps1 -SkipBuild   # 全量：tokens/fonts/14 张截图/pixels/diff/startup/bench/memory/UIA（约 3 分钟，会弹窗）
```

单跑某一项：

```powershell
cargo run -q --bin arena --offline -- --mode page --profile light --scale 1.0          # 交互页面，直到关闭窗口
cargo run -q --bin arena --offline -- --mode shot --profile dark --scale 1.0 --out dark-100
cargo run -q --bin arena --offline -- --mode shot --profile light --scale 1.0 --window 600x800 --out light-compact
cargo run -q --bin arena --offline -- --mode tokens                                     # token 系统冒烟（不弹窗）
cargo run -q --bin arena --offline -- --mode fonts --profile light --out fonts          # 字体注册表/字重/emoji 回退
cargo run -q --bin arena --offline -- --mode pixels --a evidence/arena/screenshots/light-100.png --out emoji-pixels
cargo run -q --bin arena --offline -- --mode bench --profile light --out bench
cargo run -q --bin arena --offline -- --mode startup --profile light --out startup-1
cargo run -q --bin arena --offline -- --mode stay --profile light --scenario heavy --seconds 10
cargo run -q --bin arena --offline -- --mode uia --profile light --seconds 26           # 配合 scripts/arena-uia.ps1
cargo run -q --bin arena --offline -- --mode diff --a <a.png> --b <b.png> --out diff-x
```

额外选项：`--override` 挂传播演示 override 源（改 `color.accent.default` / `color.accent.hover` / `space.5` / `radius.4`）；`--overlay none|palette|modal|toast` 预置浮层（截图与 UIA 用）；`--wheel N` 让 `shot` 在截图前于窗口中心向下派发 N 次滚轮（每次 −50px，用于截滚动到底部的画面）；`--no-fonts` 跳过打包字体注册（排查用）。`--mode stay` 的 `idle` 场景页面静止；`heavy` 场景跳到第 9000 项后每 ~8ms 派发滚动（±90px/步，24 步换向）并刷新。

证据在 `evidence/arena/`：

- `summary.txt`、`run-arena-console.log`：一次完整运行的断言与日志（当前全部 PASS）。
- `screenshots/*.png` 与 `analysis/<out>.json`：14 张截图（light / dark / light-high / dark-high @100%、light 125/150/200%、600×800 单栏顶部与滚动到底、override、命令面板、模态、Toast、确定性复跑）及几何 / 缩放 / 选中 / 行构造元数据。
- `analysis/tokens.json`、`analysis/fonts.json`、`analysis/emoji-pixels.json`、`analysis/bench.json`、`analysis/startup-summary.json`、`analysis/memory-{idle,heavy}.json`、`analysis/diff-*.json`。
- `uia-tree*.txt`、`uia-summary.txt`、`events.log`：UIA 语义树与事件流程核对。
- `screenshots/emoji-band-zoom.png`、`emoji-role-line.png`：`font.ui` 链与 `font.emoji` 链两行 emoji 的放大留证。
- `analysis/source-audit.md`：擂台结论对应的 GPUI 0.3.0 / gpui_platform_windows 源码位置。

擂台实测到的 GPUI 0.3.0 限制（细节与源码行号见报告与 `evidence/arena/analysis/source-audit.md`）：

- 自定义注册字体只能作 primary，不能进回退链：DirectWrite 的 `generate_font_fallbacks` 只查系统字体集合，`font.ui` 里打包的 Noto 回退未被采用，emoji 实际落到系统 `Segoe UI Symbol` / `Segoe UI Emoji`，且没有 `Emoji_Presentation` / VS16 / ZWJ 优先路由（`❤️` 等被 Inter 单色字形吃掉）。
- `Noto Color Emoji` 是 CBDT/CBLC 彩色位图 + 空 `glyf` 轮廓；GPUI 的彩色层只处理 `COLR`，`font.emoji` 行在页面上墨迹为 0（标签右侧 0 个非背景像素），等于画不出来。若底座选定 GPUI，M4 需要改用 COLR 彩色字体或自行适配 CBDT 并补显式 emoji 路由。
- UIA 树只暴露带 role / aria_label 的节点，不暴露静态文本节点；`Role::Dialog` 表现为顶层 `Window`；列表项带 `selected` 状态。
- 无内建 dialog / toast / 焦点陷阱：命令面板、模态、Toast、Tab 循环与焦点归还全部是页面侧自建。
- 输入框没有撤销 / 重做；真实微软拼音、真实剪贴板与 Narrator 读屏不在自动化证据内（`input_live` 留给人工）。

测量口径：所有数字来自 debug 构建（`target/debug`），不是 release 优化；时间测量是单机的合成事件（`dispatch_keystroke` / `dispatch_event`），启动耗时是进程入口到首次 `on_next_frame` 回调且未清 OS 文件缓存（不是严格冷启动）；截图确定性只在本机 125% 显示、同一 GPU 驱动下验证。

## 证据怎么看


- `evidence/analysis/summary.txt`：一次完整运行的 60 条断言；其中 `visual-shadow.rounded_clip_cuts_child_corners` 是**已记录的 GPUI 缺口，预期 FAIL**，其余应全 PASS。
- `evidence/analysis/determinism.txt`：文本探针 JSON 与 `text.png` / `shadow.png` 两次独立运行的 SHA-256。
- `evidence/analysis/source-audit.md`：GPUI 0.3.0 / gpui_platform_windows / gpui_renderer_d3d11 源码位置引证。
- `evidence/arena/`：M3 擂台证据，见上文“擂台（arena）”。
- `evidence/screenshots/shadow.png` 与 `shadow-c2-crop.png`：圆角裁剪子内容漏色的直接证据；`shadow-c3` 在整张图右下区域展示子内容自绘圆角的规避方案。
- 报告：[../../docs/notes/2026-12-26-gpui-precheck.md](../../docs/notes/2026-12-26-gpui-precheck.md)。

## 已知限制

- 真实微软拼音组字、真实 Windows 剪贴板、Narrator 读屏、鼠标拖选都未自动验证；`input_live` 留给人工。
- 截图确定性只在同一台机器/同一 DPI(125%)/同一 GPU 驱动上验证；跨机器需要固定测试镜像并用容差或统一参考渲染器。
- `visual dpi` 用真实 `WM_DPICHANGED` 切换 96/120/144/180/192 DPI；屏幕只有 1920x1080@125%，>150% 时窗口被系统限制，所以记录的“逻辑视口”不再是 800x600（图像尺寸仍等于逻辑视口×缩放）。
- `input_example.rs` 是 GPUI 示例的复制件（Apache-2.0），仅作预检参考实现，不进产品代码；`arena/input.rs` 同样是官方 input 示例的主题化改写（同样没有撤销/重做）；撤销/重做需在格律文本内核里自建。
- 打包字体在 GPUI 0.3.0 下的注册表与回退限制见上文“擂台（arena）”：自定义字体只能作 primary；`font.emoji` 的 Noto Color Emoji（CBDT）在页面上不绘制任何字形；emoji 没有优先路由。
- 擂台的内存 / 时间数字来自 debug 构建；`uniform_list` 是固定行高，可变高度列表没有在擂台里做。
- 擂台里 UIA 读不到静态文本（收件箱标题、邮件正文等纯文本），只暴露带 role / aria_label 的节点。
