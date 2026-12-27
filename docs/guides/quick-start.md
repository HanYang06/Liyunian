# 快速入门

你刚拿到理与念的仓库，想在 Windows 上确认格律能在这台机器上跑起来，然后写一个自己的小页面：一行标题、一句计数文字、一个点一下就加一的按钮。接下来你会先让构建正常工作，打开陈列室看清格律有哪些零件，再用五个样例观察这些零件怎样拼成真实页面，最后新建一个 crate 写下第一页。陈列室、样例和你的第一页用的是同一套公开 API；前面看到的东西，后面都能自己复现。

在动手之前，先把格律页面最核心的一条循环放进脑子里：

```text
状态 S ──view(&S)──▶ Element<M> ──挂载 / 布局 / 绘制──▶ 屏幕
  ▲                                                  │
  └──── update(&mut S, M) ◀──消息队列◀── 回调返回的 M ┘
```

页面由你的状态 `S` 与一对函数驱动：`view(&S)` 只读状态，把它变成元素树描述；用户激活控件时，组件发出一条消息 `M`；运行时排队调用 `update(&mut S, M)` 修改状态，再重建视图。主题是一份先读取、校验并封存的快照，在宿主创建时注入；布局与绘制只读它。这四件事——消息怎样流动、状态归谁、主题为什么先准备、布局怎样测量——会反复出现在接下来的操作里，第 5 节再逐个展开；想先看严谨定义，可以直接翻[组件运行时](../design/liyunian-gelv/component-runtime.md)。

## 1. 准备环境

先确认你在 Windows 上，并且有一个可交互的桌面会话。格律的界面由 GPUI 渲染并显示在真实窗口里；陈列室和样例的真实窗口测试都需要桌面与可用的 D3D11。测试窗口默认会被移到屏幕外（这样不会打断你正在做的事），但它仍然是真实窗口，不是无头渲染。

工具链由仓库根目录的 `rust-toolchain.toml` 固定为 Rust 1.101.0，其中列出了 clippy、rustfmt、rust-analyzer、llvm-tools 与 rust-src。rustup 会读取这个文件：在仓库目录里运行 `cargo` 或 `rustc` 时，它按文件选择工具链并补齐列出的组件。在仓库根目录打开 PowerShell，确认：

```powershell
rustc --version
cargo --version
```

`rustup show` 也会显示当前激活的工具链。如果版本不是 1.101.0，先让 rustup 在仓库根目录完成工具链安装，再继续。

仓库是标准 Cargo workspace：根目录的 `Cargo.toml` 是 `Liyunian` 入口包，`gelv/*` 是成员。你主要会和这些目录打交道：

| 位置 | 内容 |
| --- | --- |
| `gelv/token/` | `gelv-token`：Token 句柄、CSS/JSON/TOML 适配器、引用解析与 `ThemeSnapshot`；不依赖任何 UI 框架 |
| `gelv/theme/` | `gelv-theme`：必需语义角色、`ThemeBundle`、主题 `prepare` 检查与对比度 |
| `gelv/ui/` | `gelv-ui`：盒模型、布局、排版、交互、滚动、浮层等原语，消息运行时与 `ViewHost`，以及私有的 GPUI 适配层 |
| `gelv/components/` | `gelv-components`：26 个内核组件，并重导出页面常用的 `gelv-ui` 原语与 token 句柄 |
| `gelv/gallery/` | `gelv-gallery`：组件陈列室，可直接运行的独立开发入口 |
| `gelv/samples/` | `gelv-samples`：五个集成样例与它们的真实窗口测试 |
| `themes/`、`assets/fonts/`、`assets/icons/` | 主题 CSS、随仓库打包的字体与图标资产 |
| `docs/design/liyunian-gelv/` | 格律设计文档：每份描述一个子系统的约束与机制 |

设计文档的总入口是[格律设计文档索引](../design/liyunian-gelv/README.md)，根目录的 [README](../../README.md) 有开发命令与仓库导航。

成功标志：`rustc --version` 显示 1.101.0，`cargo --version` 正常输出，仓库根能看到 `themes/base.css` 与 `assets/fonts/`。

## 2. 先做一次构建检查

在仓库根目录执行：

```powershell
cargo check --locked
cargo fmt --all -- --check
```

`cargo check --locked` 编译整个 workspace 做类型检查，但不产出可执行文件；第一次需要拉取依赖并编译 GPUI 等依赖，耗时较长。`--locked` 要求按仓库现有的 `Cargo.lock` 解析依赖，不允许 Cargo 顺手改动它。`cargo fmt --all -- --check` 只检查格式、不改文件；如果需要它帮你格式化，去掉 `--check` 即可。

如果同时有别的构建在跑，仓库的包装脚本会先等构建锁再执行，并把输出完整记进日志：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane quickstart check --locked
```

构建锁、日志与进程治理的说明在 [scripts/dev/README.md](../../scripts/dev/README.md)；提交前完整检查所用的标准 Cargo 命令与各项守卫的意义见根 [README](../../README.md) 与[工程基座](../design/liyunian-gelv/engineering-foundation.md)。先把 `check` 与 `fmt` 跑通就够了。

成功标志：两条命令都以退出码 0 结束。

## 3. 打开陈列室：先看零件

陈列室（`gelv-gallery`）的回答是“格律里已经有哪些零件、每个零件在什么状态下长什么样”。它把每个内核组件的变体、尺寸与状态分节摆出来，并且只用公开 API 与公开原语搭建，不走测试专用的样式后门。你在窗口里看到的按钮、字段、列表与浮层，都能用你以后写页面时的同一套组件构造出来。

先不打开窗口，看看它提供哪些选项和场景：

```powershell
cargo run -p gelv-gallery --locked -- --help
cargo run -p gelv-gallery --locked -- --list
```

命令里的 `--` 是给 Cargo 的分隔符：它前面的选项归 Cargo，后面的原样交给 `gelv-gallery`。忘了这条分隔线时，`--profile` 会被 Cargo 当成自己的选项。`--help` 只打印用法，`--list` 只打印分节、场景矩阵与分节基线用例名，两者都不开窗口。

| 选项 | 取值 | 默认 | 作用 |
| --- | --- | --- | --- |
| `--profile` | `light` / `dark` / `light-high` / `dark-high` | `light` | 选主题 profile：浅色、深色、浅色高对比或深色高对比 |
| `--scale` | `100` / `125` / `150` / `200` | `100` | 应用缩放；宿主创建时再乘系统 DPI 得到有效缩放 |
| `--section` | `overview` / `colors` / `typography` / `actions` / `display` / `inputs` / `collections` / `media` / `feedback` / `guide` / `pending` | `overview` | 打开窗口时停在哪一节 |
| `--reduced-motion` | `reduced` / `full` | `reduced` | 减少动态效果；`full` 按真实过渡时长播放状态变化与浮层进退场 |
| `--list` | 无 | 关 | 打印分节、4×4 主题×缩放矩阵与 Light@100 的分节基线场景后退出 |
| `--help`、`-h` | 无 | 关 | 打印帮助后退出 |

现在打开窗口，直接看默认的概览：

```powershell
cargo run -p gelv-gallery --locked --
```

窗口页头是“格律 · 组件陈列室”，后面显示当前主题、缩放与动态效果；下面是分节导航标签，内容区是可纵向滚动的当前分节。点击标签就能切换分节；用键盘时，按 Tab 到标签栏后按 ←/→ 或 Home/End 切换（标签栏是一个 roving 组，只占一个 Tab 停靠点），再按 Tab 进入当前分节里的按钮、字段等控件，Enter 激活按钮、方向键移动列表或菜单。

不必按固定路线逛。第一次可以照这个顺序看几眼：

- 在“概览”看代表性的按钮、图标、徽章、开关、列表行与表面；
- 切到“颜色”与“排版”，对照页面上显示的 token 名字与解析值，以后写页面挑 `tokens::...` 句柄时心里有数；
- 切到“操作”“输入”“集合”“反馈”，试 Tab、方向键、点击与开关，观察禁用、加载、错误和选中态；
- 到“指南”看键盘与焦点顺序说明；那里也解释了四个主题与四档缩放如何组成陈列室的场景矩阵。

再看一个换了主题、缩放和起始分节的例子：

```powershell
cargo run -p gelv-gallery --locked -- --profile dark --scale 150 --section actions --reduced-motion full
```

有几处行为值得先知道：

- **主题与缩放是注入宿主的，不是运行中原地切换的。** `ViewHost` 创建时接收已预热的 `Theme` 与应用缩放，并把主题与缩放交给同一个窗口；所以更换主题或缩放的办法是用新参数重开窗口。陈列室把“换 profile/缩放”实现成用新参数重开窗口，而不是在窗口里原地替换。
- **`--scale` 是应用缩放，不是最终有效缩放。** 有效缩放等于系统 DPI 乘应用缩放；在系统显示缩放为 125% 的机器上，`--scale 100` 的实际有效缩放是 1.25。场景名（如 `light-100`）里的数字指确定性测试直接注入的有效缩放 1.0，不经过系统 DPI。
- **默认的 `reduced` 让状态变化立即到位。** 陈列室默认用 `reduced`，切换状态时不必等过渡，画面也更稳定；想观察状态层、浮层进退场与 Toast 的真实时长时，用 `--reduced-motion full`。
- **陈列室是开发期入口，不是产品页面。** 它不接入根 `Liyunian` 包；真正写页面时你依赖的是下面的组件层与宿主层。

窗口内各分节与基线细节见[陈列室 README](../../gelv/gallery/README.md)，参数解析在 [cli.rs](../../gelv/gallery/src/cli.rs)，窗口入口在 [gelv-gallery.rs](../../gelv/gallery/src/bin/gelv-gallery.rs)，根视图在 [view.rs](../../gelv/gallery/src/view.rs)。为什么要有陈列室、它和组件完成标准的关系，见[工程基座](../design/liyunian-gelv/engineering-foundation.md)；`ViewHost` 注入主题与缩放的约定见[组件运行时](../design/liyunian-gelv/component-runtime.md)。

成功标志：`--list` 打印 11 个分节、16 个矩阵场景名（例如 `light-100`、`dark-high-200`）与 11 个分节场景名；不带 `--list` 时窗口页头显示“格律 · 组件陈列室”、当前主题/缩放/动态效果；点击标签或用 ←/→ 能切换分节；换 `--profile`、`--scale` 或 `--section` 重开后页头与起始分节随参数变化。

## 4. 看五个样例：再看组合

陈列室看的是单个组件的全状态；样例看的是几个组件、状态句柄与布局怎样组成一个完整页面。`gelv/samples` 的五个样例是库模块（`samples::mail`、`samples::workspace`、`samples::form`、`samples::confirm`、`samples::editor`），没有独立可执行入口；它们的运行与查看方式是各自的真实窗口测试。测试用 `ViewSession` 注入真实主题、有效缩放、减少动态效果与时钟，派发点击、键盘、滚轮等输入，再对页面状态、语义树、几何与画面做断言。

| 样例 | 源码与测试目标 | 它展示什么 |
| --- | --- | --- |
| 邮箱 | [`samples::mail`](../../gelv/samples/src/samples/mail.rs) · `--test mail` | 三栏收件箱、10,000 项的 `VirtualList`（只实现可见项附近）、键盘与滚轮、选中行、`Menu` 与 `Toast` |
| 工作区 | [`samples::workspace`](../../gelv/samples/src/samples/workspace.rs) · `--test workspace`、`workspace_scale`、`workspace_compact` | `SplitPane` 与 `Adaptive` 的三栏、两栏、单栏方案，面板切换，四种主题与 100–200% 缩放 |
| 设置/表单 | [`samples::form`](../../gelv/samples/src/samples/form.rs) · `--test form` | 字段输入与校验、加载中与禁用、提交、撤销 Toast、恢复默认 |
| 删除确认 | [`samples::confirm`](../../gelv/samples/src/samples/confirm.rs) · `--test confirm` | `Popover`/`Menu`/`Dialog`/`Toast` 的打开与关闭、模态焦点陷阱与归还、危险动作与撤销 |
| 大文本编辑 | [`samples::editor`](../../gelv/samples/src/samples/editor.rs) · `--test editor`、`editor_zoom` | 多行 `TextArea`、只读与禁用、中文 IME 提交路径、长文换行、外层滚动与焦点滚入、150% 缩放 |

样例库只用 `gelv_components` 与 `gelv_ui` 的公开 API 组合页面，不引入业务存储、网络或真实邮件协议。各自测试在 `gelv/samples/tests/` 下，文件名与测试目标同名，例如 [confirm.rs](../../gelv/samples/tests/confirm.rs)、[workspace_scale.rs](../../gelv/samples/tests/workspace_scale.rs)、[editor_zoom.rs](../../gelv/samples/tests/editor_zoom.rs)。

先跑不需要窗口的纯 CPU 检查。状态机测试与视图静态校验写在样例模块里，不会打开 GPUI：

```powershell
cargo test -p gelv-samples --lib --locked
```

再跑真实窗口测试。一次只跑一个目标；下面的命令都带上 `-- --test-threads=1`，让同一测试二进制里的用例顺序执行：

```powershell
cargo test -j 4 -p gelv-samples --test mail --locked -- --test-threads=1
cargo test -j 4 -p gelv-samples --test workspace --locked -- --test-threads=1
cargo test -j 4 -p gelv-samples --test workspace_scale --locked -- --test-threads=1
cargo test -j 4 -p gelv-samples --test workspace_compact --locked -- --test-threads=1
cargo test -j 4 -p gelv-samples --test form --locked -- --test-threads=1
cargo test -j 4 -p gelv-samples --test confirm --locked -- --test-threads=1
cargo test -j 4 -p gelv-samples --test editor --locked -- --test-threads=1
cargo test -j 4 -p gelv-samples --test editor_zoom --locked -- --test-threads=1
```

默认情况下测试窗口会被移到屏幕外：它不出现在桌面、不抢焦点，但照常完成真实布局、绘制与输入脚本。想在屏幕上看着它操作，在同一个 PowerShell 会话里先设置环境变量再运行测试；测试结束时窗口会自己关闭，鼠标与键盘由脚本驱动，你不需要（也不应该）去点它：

```powershell
$env:GELV_VISIBLE_WINDOWS = '1'
cargo test -j 4 -p gelv-samples --test confirm --locked -- --test-threads=1
Remove-Item Env:GELV_VISIBLE_WINDOWS
```

`GELV_VISIBLE_WINDOWS` 在窗口创建时读取，值 `1`、`true`、`yes`、`on` 都会让 `test-support` 构建的窗口回到屏幕内居中、可激活；删掉变量或设成其他值就恢复离屏静默。

运行真实窗口测试还有几点要注意：

- **一个测试二进制只启动一次 GPUI 应用。** 多个真实窗口测试目标不要并发跑，也不要同时开着一个正在编译的 Cargo；按上面的命令逐个执行，耗时通常几十秒，不是卡住。
- **需要可用的交互桌面与 D3D11。** 只连远程终端、没有桌面会话的环境，开窗会失败；默认离屏并不等于可以在没有桌面的 CI 上运行。
- **`workspace_compact` 的 3.0 缩放是测试专用的。** 固定 1280×800 逻辑视口下，产品档 100–200% 只能落到 Expanded 或 Medium；`workspace_compact` 用 `UiScale::new(3.0)` 把可用宽度压到 640dp 以下，才进入 Compact 单栏。`workspace_scale` 则用 2.0 的有效缩放进入 Medium 两栏。它们验证的是 `Adaptive` 的完整方案切换，不是陈列室的 `--scale` 选项能接受 300。
- **`form` 目标里既有 CPU 状态机测试，也有真实窗口测试。** 一起跑时会顺序执行；只跑它也会启动一次真实窗口。

成功标志：`cargo test -p gelv-samples --lib --locked` 通过；至少一个真实窗口目标（比如 `confirm`）以 `test result: ok` 结束；设置 `GELV_VISIBLE_WINDOWS=1` 时，你能看到窗口里脚本自己打开浮层、移动焦点、输入与关闭，最后窗口随测试结束消失。

先看陈列室、再看样例，是因为两处回答的问题不同：陈列室把单个组件的每个状态摊开给你看，样例把组件放进真实页面，展示状态归谁、消息怎么发、布局怎样随宽度变化、滚动与焦点怎样在长内容里保持。等你写自己的页面时，先在陈列室挑组件与状态，再去对应样例找组合方式，比从设计文档第一页读起快得多。样例背后的设计约束在[工程基座](../design/liyunian-gelv/engineering-foundation.md)与[组件 API](../design/liyunian-gelv/component-api.md)；每个样例的详细说明与测试行为见[样例 README](../../gelv/samples/README.md)。

## 5. 四件要先明白的事

### 5.1 状态向下、消息向上：为什么不让组件直接改状态

回到开头那张循环图：`view(&S) -> Element<M>` 把你的状态变成一棵元素树描述，`update(&mut S, M, &MessageSender<M>)` 是唯一修改应用状态的地方。在视图里，按钮只声明“按下时发出哪条消息”，比如 `Button::primary("加一").on_press(Msg::Increment)`；它不持有你的 `&mut S`，也不会直接改计数。用户激活按钮后，运行时把这条 `M` 放进先进先出的消息队列，逐条调用 `update`；更新函数同步改完状态后，运行时在合适的时机调用一次 `view(&S)`，校验并重建元素树，再布局、绘制。同一帧里可以处理多批消息，但只提交一帧画面；没有输入、消息、活动过渡或到期计时器时，运行时不会请求新帧。

为什么不让组件或回调直接改状态？原因有三层：

1. **状态只有一个所有者。** `view` 只拿到 `&S`，组件回调只携带一条消息值，拿不到修改状态的入口。你的计数、选中项、错误文案都在一个普通 Rust 值里，由 `update` 一处修改，视图每次都是新状态的全新投影，调试时只需要看状态与这条 `view`。
2. **运行时掌握时序。** 回调不直接调用 `update`，消息按到达顺序处理；同一批消息合并成一次重建；禁用或加载中的控件会拒绝激活，连消息都不会发。只有运行时知道何时该重建、何时该出帧，所以焦点保持、动画过渡与浮层退场可以按顺序完成，而不会在某个回调的半途被另一条消息打断。
3. **异步工作回到同一条路。** `update` 里可以把可克隆的 `MessageSender<M>` 交给后台线程或任务，工作完成后调用 `sender.send(M)` 把结果作为消息入队；不需要组件等待，也不需要一个固定的命令执行器。当 `M: Send` 时 `MessageSender<M>` 可以跨线程；页面状态 `S` 与消息 `M` 本身不要求 `Send`。宿主关闭后，迟到的 `send` 是无操作。

浮层的打开与关闭也是同一套循环。`Dialog`、`Menu`、`Popover`、`Select` 的打开状态是父层的 `bool`，你把状态传给组件；Esc、点击外部、关闭按钮等只会发出一条关闭请求（`on_dismiss(reason)` 或 `on_open_change(false)`），由你的 `update` 把 `bool` 置回 `false`。组件不会自己把父层状态改成关闭，也不会自己从树上消失；父层状态变了，下一次重建才让浮层退场并卸载。

这条循环与关闭协议在[组件 API](../design/liyunian-gelv/component-api.md)和[组件运行时](../design/liyunian-gelv/component-runtime.md)中有完整说明。

### 5.2 状态归谁，什么能跨重建保留

业务数据归你：计数、选中哪封邮件、表单当前的值、校验错误与加载标记，都是你的 `S`。需要持续的交互状态则以共享句柄的形式由你持有并传进视图：`TextInputState` 保存已提交文本、选区、IME 组字与撤销历史，`ScrollState` 与 `VirtualListState` 保存偏移、活动项与滚动锚点，`SplitState` 保存分隔比例，`ToastHostState` 保存队列与计时。

临时状态归运行时：hover、pressed、focus-visible、焦点落在哪个控件、消息队列、浮层宿主与过渡轨道都不在你的 `S` 里，也不存在全局主题或全局消息总线里；它们属于一个宿主实例（一个窗口）。每次重建时，`view` 返回的是一棵全新的元素树描述，运行时按身份把旧的短暂状态对齐到新树上：绑定了 `TextInputState` 等句柄的控件优先按句柄识别，虚拟列表项按稳定 key，其余按“父身份加子项顺序”。因此更新计数不会清掉输入框里的文本与选区，切换列表内容不会无缘无故丢掉滚动位置，换 `Adaptive` 方案后同一个 `TextInputState` 仍对应同一个输入控件。

焦点也遵循同一套身份与归属。键盘焦点由窗口里的焦点模型持有；Tab 顺序通常就是可聚焦控件在视图里的声明顺序，而 Tabs、Menu、RadioGroup 这类 roving 组只占一个 Tab 停靠点，组内由方向键移动。浮层打开时，组件把触发者记为打开者；模态 `Dialog` 用焦点陷阱把 Tab 留在内部，关闭请求变成消息，父层把 `open` 设为 `false` 后浮层退场、卸载，焦点再回到打开者（如果它还在）；打开者已经被移除时，焦点按焦点模型的回退规则找到最近的合法目标。焦点环在窗口级焦点层绘制，不会被滚动容器或圆角裁剪吞掉。细节见[焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)与[浮层](../design/liyunian-gelv/overlays.md)。

### 5.3 为什么主题要先 prepare

`ViewHost` 接收的不是一份还没解析的 CSS，而是一个已经准备好的 `Theme`。准备主题分两层：`ThemeBundle::from_theme_dir` 通过 `CssAdapter` 读取 `themes/base.css` 与所选 profile（`light`、`dark`、`light-high`、`dark-high`）的 CSS；`Theme::prepare(&bundle, profile)`（或先 `ThemeBundle::prepare` 再 `Theme::from_prepared`）把合并后的 KV 值交给 Token 运行时，按需求解析引用与类型，再检查主题语义。

`gelv-theme` 的 `prepare` 会依次做角色清单检查（106 个语义角色，其中 42 个颜色角色由每个 profile 各自声明）、改名残留的引用检查、Token 挂载与类型转换、抬升配对与字体引用等语义规则检查，以及按 profile 对比度档位执行的对比度矩阵检查。任何一步失败都返回 `ThemeError`，不会给你一份半成品主题；只有全部通过，才封存成不可变的 `ThemeSnapshot`。窗口运行期间，布局与绘制只从这个快照按 `Token<T>` 句柄取类型化值，不读文件、不查字符串。

这正是“先 prepare”的意义：如果值缺失、单位写错（例如把 `dp` 写成 `px`）、引用成环或角色漏声明，你会在开窗之前就看到带 key 与位置的错误；对比度不达标也会在准备阶段以带角色与比值的失败报告拦下，而不是在窗口某处看到一个缺失颜色或空白的控件。`Token<T>` 只是“key 加期望类型”的轻量句柄，不持有值；页面和组件只传句柄，不传裸颜色或裸尺寸，所以同一个组件换一份主题快照就能得到整套新的视觉值。

主题也没有隐藏的“当前主题”全局变量：`ViewHost` 创建时注入 `Theme` 与应用缩放，一个宿主运行期间保持这套快照；切换主题就是准备另一份快照并重新创建宿主（陈列室用重开窗口来展示四主题矩阵）。主题文件、引用、合并顺序与失败模型的细节在 [Token 运行时](../design/liyunian-gelv/tokens.md)，profile 与度量、对比度与颜色角色的约束分别在[主题与度量](../design/liyunian-gelv/theme-metrics.md)与[颜色与表面](../design/liyunian-gelv/color-surfaces.md)，分层边界见[总纲](../design/liyunian-gelv/ui-foundation.md)。

### 5.4 布局如何测量，焦点和命中跟谁走

元素树不是像素：它是“用什么、里面放什么、怎样伸缩”的描述。挂载后，运行时把它降低成盒子树，按盒子协议做两阶段布局：测量（measure）时父项把可用宽高与 min/max 约束交给子项，子项报告自己需要的尺寸；排布（arrange）时父项把最终矩形与内容区交给子项，子项再安排自己的孩子。`Hug` 按内容尺寸收缩，`Fill(权重)` 在剩余空间里按权重分配，`Fixed` 只能用长度 token；文本测量由排版层提供，换行与省略由文本策略决定，不由布局随意压缩。`HStack`、`VStack` 的 `gap` 与内边距也来自距离 token，所以间距在 100% 到 200% 缩放下成比例变化而不是写死的数字。

这解释了你写第一页时为什么要给根节点设 `Fill`：`ViewHost` 的窗口给根元素一份有限的可用空间（初始逻辑视口为 1280×800），`Hug` 的根只会缩到内容需要的大小，剩下的区域交给根节点的背景；把根 `Surface` 的宽高设为 `Fill(ONE)` 才会铺满可用区域。另一个推论是，滚动区域给内容的高度是无界的，所以在滚动的纵向内容里再要求纵向 `Fill` 没有意义，布局会给出诊断而不是猜一个高度；需要随空间伸缩的层级应放在有界容器里。细节见 [Box 模型](../design/liyunian-gelv/box-model.md)与[布局与响应式](../design/liyunian-gelv/layout-responsive.md)，文本约束见[排版](../design/liyunian-gelv/typography.md)。

测量与排布完成后，命中测试、滚动条与焦点滚入都使用同一份最终矩形，所以你能看到的按钮边界就是能点到的边界；指针移动只改变 hover 这类短暂状态，不产生消息，只有真正的激活才发消息。滚动容器、分隔条与焦点在长内容里的滚入也建立在同一份几何上，具体规则在[滚动与虚拟化](../design/liyunian-gelv/scrolling.md)。

## 6. 写你的第一页

现在把前面的零件拼起来。我们在 `gelv/my-page/` 新建一个小 crate；根 workspace 的成员通配是 `gelv/*`，所以放进去就是成员，不需要改根 `Cargo.toml`。

先看依赖链。页面入口要读仓库主题、准备 `Theme`、用 `ViewHost` 打开窗口，所以会同时用到四个 crate：

| crate | 目录 | 在你的代码里做什么 |
| --- | --- | --- |
| `gelv-token` | `gelv/token/` | 定义 `Token<T>`、`CssAdapter`/`KvAdapter` 与 `ThemeSnapshot`，读取主题源并产出类型化值 |
| `gelv-theme` | `gelv/theme/` | 基于 token 提供 `ThemeBundle`、`ThemeProfile` 与 `prepare` 的各项检查 |
| `gelv-ui` | `gelv/ui/` | 把准备好的快照包成 `Theme`，提供 `ViewHost`、`MessageSender` 与页面原语，内部对接 GPUI |
| `gelv-components` | `gelv/components/` | 提供 26 个内核组件，并重导出 `Element`、`Text`、布局原语与 `tokens` 等页面名字，以及 `gelv_ui` 的相关类型 |

依赖方向是 `gelv-components` → `gelv-ui` → `gelv-theme` → `gelv-token`（组件也直接使用 `gelv-token` 的值类型），页面只经这条链的公开 API 使用它们。纯页面逻辑模块其实只需要 `gelv_components` 重导出的名字；[`gelv/samples/Cargo.toml`](../../gelv/samples/Cargo.toml) 就是这样把库依赖限定为 `gelv-ui` 与 `gelv-components`，而把准备真实主题用的 `gelv-token`、`gelv-theme` 放进测试依赖。你自己的入口程序因为要准备主题并调用 `ViewHost`，四个都列上。

创建 `gelv/my-page/Cargo.toml`：

```toml
[package]
name = "my-page"
version = "0.1.0"
edition = "2024"
rust-version = "1.99"
publish = false

[lints]
workspace = true

[dependencies]
gelv-token = { path = "../token" }
gelv-theme = { path = "../theme" }
gelv-ui = { path = "../ui" }
gelv-components = { path = "../components" }
```

再创建 `gelv/my-page/src/main.rs`：

```rust
use std::path::Path;
use std::sync::Arc;

use gelv_components::box_model::FillWeight;
use gelv_components::{Button, Element, SizeRule, Surface, Text, TextTone, VStack, tokens};
use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::{MessageSender, ReducedMotion, Theme, UiError, ViewHost};

/// 页面状态：只有计数，归应用所有。
#[derive(Clone)]
struct Counter {
    count: u32,
}

/// 消息：组件只能发它，不能直接改 Counter。
#[derive(Clone)]
enum Msg {
    Increment,
}

/// 视图：只读状态，返回一份元素树描述。
fn view(state: &Counter) -> Element<Msg> {
    Surface::flat()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_5)
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_3)
                .child(Text::heading("我的第一页"))
                .child(
                    Text::body(format!("已点击 {} 次", state.count))
                        .tone(TextTone::Secondary),
                )
                .child(Button::primary("加一").on_press(Msg::Increment)),
        )
        .into()
}

/// 更新：唯一修改状态的地方；这里暂时用不到 sender。
fn update(state: &mut Counter, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Increment => state.count += 1,
    }
}

fn main() -> Result<(), UiError> {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    let theme = Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库主题必须能准备");

    ViewHost::new(theme, Counter { count: 0 }, view, update)
        .with_app_scale(1.0)
        .with_reduced_motion(ReducedMotion::Reduced)
        .run()
}
```

逐段看这份代码为什么这样写：

- `Counter` 与 `Msg` 是普通的 Rust 值，`Msg` 派生了 `Clone`，因为页面消息要满足 `M: Clone + 'static`。`view` 的参数是 `&Counter`，它不能改计数，只能把当前值投影成文字。
- 根 `Surface::flat()` 取 `elevation.flat` 的配对表面（画布背景）；`.width(SizeRule::fill(...))` 与 `.height(...)` 让它占满窗口，`.padding(tokens::SPACE_5)` 与 `VStack` 的 `.gap(tokens::SPACE_3)` 用距离 token 留白。`Text::heading`、`Text::body` 与 `Button::primary` 都从 `gelv_components` 取；它们内部已经按语义角色选好了文字与表面的 token，页面不传颜色或字号。`Button::primary("加一").on_press(Msg::Increment)` 表达的是“激活时发出 `Msg::Increment`”。
- `update` 收到消息后只改 `state.count`，不调用 `view`；运行时会在一批消息处理完后重建并重绘。`_sender` 现在没用到；等你需要异步工作（例如加载一个文件或等待一个结果）时，在 `update` 里克隆它并移动到后台任务，完成时 `send` 一条消息回来，不要让 `update` 阻塞等待。
- `main` 用 `CssAdapter` 读 `themes/` 下的 CSS，`ThemeBundle::from_theme_dir` 的目录以 `CARGO_MANIFEST_DIR` 为基准拼出（从 `gelv/my-page` 往上两级是仓库根），因此从哪里启动 `cargo run` 都不影响主题查找。`Theme::prepare` 在开窗前完成所有检查；`ViewHost::new` 接收已准备的 `theme`、初始 `Counter`、纯视图 `view` 与更新函数 `update`，`.with_app_scale(1.0)` 是默认应用缩放（有效缩放还会乘系统 DPI），`.with_reduced_motion(ReducedMotion::Reduced)` 让状态变化立即呈现，`.run()` 打开窗口并在窗口关闭后返回。

从仓库根运行：

```powershell
cargo run -p my-page
```

第一次不要加 `--locked`：新工作区成员需要写进 `Cargo.lock`，有了这一次之后就可以用 `cargo run -p my-page --locked`。如果你只是试验这个 crate，之后删掉 `gelv/my-page` 并还原 `Cargo.lock` 即可，根 `Cargo.toml` 没有动过。

成功标志：窗口标题是“格律 — 页面”，里面显示“我的第一页”、“已点击 0 次”和“加一”按钮。用鼠标点“加一”，计数变成 1、2、3；按 Tab 把焦点移到按钮上，焦点环出现，按 Enter 同样让计数增加；点击窗口标题栏的关闭按钮后进程以退出码 0 结束。

如果结果不对，按这三处检查：

- 点击后数字不变：先看 `Button` 是否真的链了 `.on_press(...)`，`update` 的 `match` 是否改了 `count`，以及 `view` 是否把 `state.count` 放进了文字。按钮本身不会替你改任何状态。
- 窗口没出现：看终端里在开窗前报出的错误。`Theme::prepare(...).expect(...)` 失败会带着 `ThemeError` 终止，不会打开半成品窗口；`ViewHost::run` 在初始视图校验或挂载失败时返回可读的 `UiError`。主题路径要能从你的 crate 指到仓库的 `themes/`。
- 窗口里只有左上角一小块：根 `Surface` 没设 `Fill` 的宽高时按 `Hug` 收缩；给根补上 `SizeRule::fill(FillWeight::ONE)` 就会铺满。若出现的是布局或组件诊断，`Element::validate()` 与 `ViewHost::run` 返回的 `UiError` 会给出可读原因。

这份页面用到的调用形状在[组件 API](../design/liyunian-gelv/component-api.md)里有完整约定，`ViewHost`、消息批处理与重建保持见[组件运行时](../design/liyunian-gelv/component-runtime.md)，`Theme::prepare` 的来源见[Token 运行时](../design/liyunian-gelv/tokens.md)。陈列室里的 [`theme_loader.rs`](../../gelv/gallery/src/theme_loader.rs) 与 [`gelv-gallery.rs`](../../gelv/gallery/src/bin/gelv-gallery.rs) 正是以同样的顺序准备主题并调用 `ViewHost`。

## 7. 下一步读什么

读完上面的机制，可以按这个顺序继续。不必一次读完，先读跟手头问题最近的一篇：

1. **[组件 API](../design/liyunian-gelv/component-api.md)**：三段式调用语法、单向循环、哪些入口开放、哪些被 API 封口挡在编译期。接着读[组件运行时](../design/liyunian-gelv/component-runtime.md)，看 `Element<M>`、事件到消息到更新再到重建的完整协议、`ViewHost` 与浮层接线。
2. **[Token 运行时](../design/liyunian-gelv/tokens.md)**、[主题与度量](../design/liyunian-gelv/theme-metrics.md)、[颜色与表面](../design/liyunian-gelv/color-surfaces.md)：token 句柄与源、如何预热与失败、profile 与度量刻度、语义颜色角色与对比度。
3. **[Box 模型](../design/liyunian-gelv/box-model.md)**、[布局与响应式](../design/liyunian-gelv/layout-responsive.md)、[排版](../design/liyunian-gelv/typography.md)：测量与排布协议、Hug/Fill/Fixed、断点与布局方案、字体与断行。
4. **[焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)**、[浮层](../design/liyunian-gelv/overlays.md)、[滚动与虚拟化](../design/liyunian-gelv/scrolling.md)、[无障碍](../design/liyunian-gelv/accessibility.md)、[动效](../design/liyunian-gelv/motion.md)：键盘与焦点模型、模态与焦点归还、长内容滚动、语义树与减少动态效果。
5. **[内核组件](../design/liyunian-gelv/kernel-components.md)** 与各组件规格（图标、图像、字段、单选组、列表、Toast），再把[工程基座](../design/liyunian-gelv/engineering-foundation.md)读完，了解陈列室、确定性测试、基线、API 封口与性能预算怎样托住这些组件。

读源码时，从样例最小的页面开始最省力：先读[删除确认样例](../../gelv/samples/src/samples/confirm.rs)看浮层与焦点，再读[表单样例](../../gelv/samples/src/samples/form.rs)看字段校验与异步状态，然后读[工作区](../../gelv/samples/src/samples/workspace.rs)看 `Adaptive`/`SplitPane`，最后读[邮箱](../../gelv/samples/src/samples/mail.rs)的 10k 虚拟列表与[编辑样例](../../gelv/samples/src/samples/editor.rs)的文本输入与滚动。想对照“组件有哪些合法状态”，就回陈列室的源码：[state.rs](../../gelv/gallery/src/state.rs) 展示父层状态与消息，[view.rs](../../gelv/gallery/src/view.rs) 展示根视图，[`pages/mod.rs`](../../gelv/gallery/src/pages/mod.rs) 按分节分发到 `foundations`、`components`、`collections`、`feedback` 各页。

教程的导航在[教程索引](README.md)；全部设计文档在[格律设计文档索引](../design/liyunian-gelv/README.md)，仓库级文档在[文档索引](../README.md)。

## 8. 走到这里的成功标志

- 环境与构建：`rustc --version` 是 1.101.0；`cargo check --locked` 与 `cargo fmt --all -- --check` 都退出 0。
- 陈列室：`cargo run -p gelv-gallery --locked -- --list` 打印 11 个分节、16 个矩阵场景名与 11 个分节场景名；不带 `--list` 的窗口以“格律 · 组件陈列室”页头打开，可以点击或用 ←/→ 切换分节；用 `--profile dark --scale 150 --section actions` 重开会看到页头与起始分节随参数变化。
- 样例：`cargo test -p gelv-samples --lib --locked` 通过；至少一个真实窗口目标（如 `confirm`）以 `test result: ok` 结束；设置 `GELV_VISIBLE_WINDOWS=1` 时能看着窗口自己完成脚本操作。
- 你的第一页：`cargo run -p my-page` 打开标题为“格律 — 页面”的窗口，鼠标点击与 Tab 后 Enter 都能把“已点击”计数加一，关闭窗口后进程正常退出。
- 机制理解：能用自己的话说清为什么 `view` 只读状态、按钮通过 `Msg` 通知 `update` 而不是直接改计数；为什么主题必须先 `prepare`、失败时不会打开窗口；根节点为什么写 `Fill`；为什么浮层关闭后焦点能回到触发它的按钮。

这些就是继续读样例与设计文档的起点。
