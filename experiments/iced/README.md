# iced 0.14 能力预检与 M3 擂台工作区

这是 M3 的一次性实验工作区：`precheck/` 用来验证 iced 0.14 在 Windows 上的能力并留下可复现的证据；`arena/` 是用真实 gelv-token / gelv-theme 搭的 M3 擂台模拟页面与测量。竞赛原型不是产品代码。
它自带 `[workspace]`，独立于仓库根 workspace，不加入根 `Cargo.toml`，也不修改根 `Cargo.lock`。
工作区里的全部内容只服务于预检与 M3 擂台，不是产品代码。

结论与逐项说明见 [docs/notes/2026-12-26/2026-12-26-iced-precheck.md](../../docs/notes/2026-12-26/2026-12-26-iced-precheck.md)（能力预检）与 [docs/notes/2026-12-26/2026-12-26-iced-arena.md](../../docs/notes/2026-12-26/2026-12-26-iced-arena.md)（M3 擂台）。

## 目录

```text
experiments/iced/
  Cargo.toml                 独立的 [workspace]，members = ["precheck", "arena"]
  Cargo.lock                 实验工作区自己的锁文件
  arena/                     M3 擂台 crate（真实 gelv-token / gelv-theme + 模拟页面 + 测量）
    src/tokens.rs            106 个标准角色的 Token 句柄与 DemandSet
    src/theme.rs             真实 themes/ 快照 → iced 颜色/长度/字体/阴影换算，字体注册
    src/model.rs             邮件/收件箱样例数据、Model、自建 EditField 撤销栈、嵌入图像
    src/page.rs              模拟页面：收件箱、阅读器、快速捕获、命令面板、模态、浮层、排版素材
    src/app.rs               交互状态机（消息、撤销/重做、命令面板、主题切换、跳转）
    src/harness.rs           tiny-skia/wgpu 无头渲染、截图、PNG/差异、证据输出
    src/probes.rs            token 冒烟、字体/emoji、传播、截图矩阵、基准
    src/bin/arena.rs         入口（tokens/typography/propagation/matrix/bench/page/stay/uia/diff）
    tests/state.rs           撤销栈、状态机、虚拟列表跳转的无头单元测试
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
    run-precheck.ps1         预检一键复现（测试、截图、OS 探针、基准、UIA、剪贴板）
    uia-probe.ps1            预检真实窗口 UIA 树枚举
    scroll-probe.ps1         预检真实窗口 WM_MOUSEWHEEL 投递尝试（自动投递未生效，见记录）
    arena-run.ps1            擂台一键复现（测试、token 冒烟、字体、传播、基准、矩阵×2、内存、UIA）
    arena-memory.ps1         真实窗口 idle/heavy 内存测量
    arena-uia.ps1            擂台真实窗口 UIA 树枚举
  evidence/
    version/                 crates.io 查询快照、Cargo.lock 解析版本、环境
    logs/                    预检截图证据 JSON、几何与 IME 日志、源码检索、UIA 树、基准、跨进程确定性
    screenshots/             预检 1x/2x PNG 截图与跨后端对比图
    arena/                   擂台证据：analysis/（tokens、typography、propagation、matrix、bench、memory）、
                             screenshots/（4 profile × 4 scale 主画面 + 5 场景 × 4 profile + emoji 小样）、logs/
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

## M3 擂台（arena）

`arena` 依赖本 worktree 的 `gelv/token` 与 `gelv/theme`（path 依赖 ../../../gelv/*），用真实
`SourceToken::css_file` 读取仓库 `themes/`，字体来自 `assets/fonts/`。在 `experiments/iced` 下：

~~~powershell
cargo run -p iced-arena --bin arena -- --mode tokens
cargo run -p iced-arena --bin arena -- --mode typography
cargo run -p iced-arena --bin arena -- --mode propagation
cargo run -p iced-arena --bin arena -- --mode bench
cargo run -p iced-arena --bin arena -- --mode matrix
cargo run -p iced-arena --bin arena -- --mode page --profile light --scene workspace
cargo run -p iced-arena --bin arena -- --mode stay --scenario heavy --seconds 30
cargo run -p iced-arena --bin arena -- --mode uia --seconds 20
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-run.ps1
~~~

- 物理窗口固定 1200×800；`matrix` 的 100/125/150/200% 是有效 UiScale = 渲染器 scale_factor，逻辑视口 = 物理尺寸 / 缩放；
  布局用真实 `layout.breakpoint.compact`（640）与 `layout.breakpoint.expanded`（1024）在
  Expanded（三栏，100%）、Medium（两栏，125%/150%）、Compact（单栏阅读器，200%）之间选方案。
- 场景：`workspace`（统一收件箱 + 阅读器 + 快速捕获 + 10000 项虚拟列表 + 嵌入正文图像 + 长中文）、
  `scrolled`（跳到第 9000 项附近）、`palette`（命令面板）、`modal`（删除确认模态）、`popover`（“移动到”浮层经 Float overlay
  跨列表/阅读器边界绘制）、`typography`（type/font/emoji/elevation/颜色素材页）。
- iced 0.14 的全局字体系统不能按 `font.*` 的 FontStack 逐字形回退：arena 把 7 个字体族的打包文件注册进 fontdb 后，
  用“按脚本选族”的绕法（含 CJK 的整段用打包 Noto Sans SC，纯拉丁用 Inter/JetBrains Mono）；emoji 的
  `font.emoji` 顺序不生效，只有显式指定 Noto Color Emoji / Noto Emoji 时才是打包字体（预检里已验证 CBDT 可显示）。
  真实排版层应使用 cosmic-text 自己的 FontSystem + 自建 Fallback。
- iced 没有撤销/重做：arena 在应用层给快速捕获与回复两个受控输入各留一个快照栈（`EditField`），靠键盘订阅处理
  Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z；不合并连续键入、不处理 IME 组字事务，属于原型范围。
- 无头基准用 tiny-skia（CPU）时每帧 `total_ms` 含软件光栅化与读回（约 300ms），**不能用它判断真实窗口帧时间**；
  `bench.json` 另有 `wgpu_frames`（GPU 无头、含截图读回）与 `build_ms` 可参考。数值是 debug 构建，不是 release 预算。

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
- **证据 JSON 键序稳定**：arena 依赖的 `gelv-theme` 启用了 `serde_json/preserve_order`，同一 workspace 里
  feature 统一后 `serde_json::Map` 从字典序 BTreeMap 变成插入序 IndexMap，预检测试重写证据会改键序。
  `precheck/src/harness.rs` 的 `write_json` 现在写出前递归按键排序，`cargo test --workspace` 重写出的
  预检证据与已提交文件逐字节一致。
- 目标目录 `target/` 被根 `.gitignore` 的 `target/` 规则忽略，不提交。
- `scripts/scroll-probe.ps1` 目前只能确认窗口能被拉起；用 `PostMessageW` 合成
  `WM_MOUSEWHEEL` 没有让 iced scrollable 移动（见 `evidence/logs/scroll-probe.txt`）。
  滚轮 → `on_scroll` 通路由无头测试 `tests/scrollable.rs` 验证；真实滚轮请人工验证。
