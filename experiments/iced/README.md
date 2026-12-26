# iced 0.14 能力预检工作区

这是 M3 前置的一次性实验工作区，用来验证 iced 0.14 在 Windows 上的能力并留下可复现的证据。
它自带 `[workspace]`，独立于仓库根 workspace，不加入根 `Cargo.toml`，也不修改根 `Cargo.lock`。
工作区里的全部内容只服务于预检与 M3 擂台，不是产品代码。

结论与逐项说明见 [docs/notes/2026-12-26-iced-precheck.md](../../docs/notes/2026-12-26-iced-precheck.md)。

## 目录

```text
experiments/iced/
  Cargo.toml                 独立的 [workspace]，members = ["precheck"]
  Cargo.lock                 实验工作区自己的锁文件
  precheck/                  探针 crate（lib + 4 个 bin + 3 个集成测试）
    src/lib.rs               共享消息类型与默认字体常量
    src/harness.rs           可指定后端/缩放的无头截图、PNG 保存、像素探针、字体枚举
    src/widgets.rs           多层阴影探针与浮层探针（自定义 Widget / Overlay）
    src/pages.rs             8 个预检页面：排版、圆角裁剪、阴影、浮层、嵌入、布局、虚拟列表、表单
    src/main.rs              真实窗口探针（IME 人工验证、UIA、剪贴板自检、虚拟列表滚动）
    src/bin/screenshots.rs   批量截图、同进程/跨进程哈希、像素探针、跨后端差异
    src/bin/os-probe.rs      Windows 减少动态效果设置读取
    src/bin/bench-list.rs    列表构建基准（证明 scrollable 不虚拟化）
    tests/layout.rs          布局/测量几何探针
    tests/text_input.rs      IME、grapheme、选区、撤销重做探针
    tests/scrollable.rs      滚轮 → translation / on_scroll 探针
  scripts/
    run-precheck.ps1         一键复现（测试、截图、OS 探针、基准、UIA、剪贴板）
    uia-probe.ps1            真实窗口 UIA 树枚举
    scroll-probe.ps1         真实窗口 WM_MOUSEWHEEL 投递尝试（自动投递未生效，见记录）
  evidence/
    version/                 crates.io 查询快照、Cargo.lock 解析版本、环境
    logs/                    截图证据 JSON、几何与 IME 日志、源码检索、UIA 树、基准、跨进程确定性
    screenshots/             1x/2x PNG 截图与跨后端对比图
```

## 复现

在 `experiments/iced` 目录下：

```powershell
cargo build
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/run-precheck.ps1
```

脚本会依次执行：

1. `ICED_TEST_BACKEND=tiny-skia` 下运行全部集成测试（单线程），日志写入 `evidence/logs/cargo-test.log`；
2. 用 tiny-skia 无头渲染器生成全部页面 1x/1.25x/1.5x/2x 截图与像素探针，连跑两次比较跨进程哈希；
3. 用 wgpu 无头渲染器再生成一遍，并记录与 tiny-skia 的逐像素差异；
4. 运行 `os-probe` 读取 Windows 减少动态效果设置；
5. 运行 `bench-list` 记录列表构建耗时；
6. 启动真实窗口做平台剪贴板自检，并用 `scripts/uia-probe.ps1` 枚举 UIA 树。

单独运行某个探针：

```powershell
cargo test -p iced-precheck -- --test-threads=1
cargo run -p iced-precheck --bin screenshots -- tiny-skia evidence
cargo run -p iced-precheck --bin screenshots -- wgpu evidence
cargo run -p iced-precheck --bin os-probe
cargo run -p iced-precheck --bin bench-list
cargo run -p iced-precheck --bin iced-precheck -- --page forms
cargo run -p iced-precheck --bin iced-precheck -- --page virtual-list
cargo run -p iced-precheck --bin iced-precheck -- --clipboard-selftest
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/uia-probe.ps1
```

## 已知注意事项

- **无头测试用 tiny-skia**：wgpu 无头渲染器在多线程并发创建时，本机出现过间歇的
  `0xc0000005`（3 次并行运行中 1 次失败）；单线程 wgpu 通过，tiny-skia 并行通过且更快。
  因此测试默认设 `ICED_TEST_BACKEND=tiny-skia` 并用 `--test-threads=1`。
- **Fira Sans 的来源**：实验里 Fira Sans 可用，是因为 `iced_test` 打开了
  `iced_renderer/fira-sans` 特性（特性在依赖图中统一）。产品 crate 若不用 `iced_test`，
  需要显式开启 `fira-sans` 或自带字体。
- **中文回退用系统字体**：当前截图使用系统里的 Microsoft YaHei UI 回退；
  跨机器截图基线必须改用随应用打包的字体（字体选型与许可证由主题任务定）。
- **真实窗口**：`scripts/uia-probe.ps1` 用 EnumWindows 找标题为 `iced precheck` 的可见窗口，
  不用 `Process.MainWindowHandle`（它可能落在 winit 的隐藏事件窗口上）。
- `tests/*` 会把证据写到 `../evidence/logs`（cargo 以 crate 目录为测试工作目录），
  因此请从 `experiments/iced` 运行或把参数里的证据目录传对。
- 目标目录 `target/` 被根 `.gitignore` 的 `target/` 规则忽略，不提交。
- `scripts/scroll-probe.ps1` 目前只能确认窗口能被拉起；用 `PostMessageW` 合成
  `WM_MOUSEWHEEL` 没有让 iced scrollable 移动（见 `evidence/logs/scroll-probe.txt`）。
  滚轮 → `on_scroll` 通路由无头测试 `tests/scrollable.rs` 验证；真实滚轮请人工验证。
