# 工程基座

相关文档：[README.md](README.md) · [ui-foundation.md](ui-foundation.md) · [component-runtime.md](component-runtime.md) · [kernel-components.md](kernel-components.md)

## 1. 定位与组成

工程基座是让格律各子系统按设计成立、改动后不退化的开发期基础设施。它不向应用用户展示功能，但属于格律基座不可分割的一部分。

基座由以下部分衔接组成：

- 组件陈列室与五类标准集成样例；
- 确定性测试环境：静默窗口、固定字体与缩放、真实窗口截图、视图会话、统一输入脚本与失败产物；
- 分层测试与回归基线：token 与主题、布局、排版、文本输入的单元与不变量测试，组件行为契约，截图与几何基线，无障碍语义与对比度检查；
- 性能测量、冻结预算与回归检查；
- API 与样式封口守卫、文档交叉守卫；
- 组件完成定义、闸门四项检查、开发基础设施（构建锁、合并锁、进程治理、日志聚合）。

一个组件是否完成由设计文档小节、公开 API、陈列室条目、基线与语义检查、行为测试、性能预算和文档索引共同判定；“本机能跑、看起来差不多”不构成完成条件。

## 2. 组件陈列室

陈列室是独立 crate `gelv/gallery`（包名 `gelv-gallery`），由库 `gelv_gallery` 与开发期可执行入口 `src/bin/gelv-gallery.rs` 组成，不接入 `Liyunian` 产品包，发布构建不包含画廊入口，也不属于产品页面。库公开 `catalog`、`cli`、`scene`、`state`、`theme_loader`、`view` 模块与 `AppState`、`Msg`、`apply_message`、`initial_state`、`update`、`view` 名字；页面实现位于私有模块 `pages`。独立入口通过 `cargo run -p gelv-gallery -- …` 启动，接受 `--profile light|dark|light-high|dark-high`（默认 light）、`--scale 100|125|150|200`（默认 100）、`--section <name>`（默认 overview）、`--reduced-motion reduced|full`（默认 reduced）、`--list` 与 `--help`。`--scale` 是应用缩放，宿主创建窗口时再乘系统 DPI；确定性测试把 `GalleryScale` 的倍数直接作为 `ViewSession` 的有效 `UiScale`（1.0、1.25、1.5、2.0）。主题与缩放由 `ViewHost` 在创建时注入已预热的主题快照，切换主题或缩放等于用新参数重开窗口的分场会话。

窗口由页头、分节导航与内容面板组成。页头显示标题、所显示的主题 profile、缩放、动态效果模式与最近事件；导航是 Sm 尺寸的 `Tabs`（roving 焦点、自动激活、跳过禁用标签、方向键与 Home/End 移动）；内容面板是纵向 `ScrollArea`，滚动条设为 `Hidden` 以消除截图与渐隐时机之间的耦合。分节切换经 `Msg::Show(SectionId)` 写回状态并滚回顶部。最近事件日志最多保留 16 条，每条超过 48 个字符时截断并加省略号，页头显示最后一条。陈列室自身只用 `gelv_components` 根导出与 `gelv_ui` 公开原语搭页面，页面容器使用公开的 `Frame`，不接触 GPUI 类型，也不使用仅供测试的样式入口；`ViewSession` 只出现在测试中，应用入口使用 `ViewHost`。

陈列室按 11 个分节组织，顺序与导航标签一致；场景名用于 `--section` 与基线文件名：

| 分节 | 场景名 | 内容 |
| --- | --- | --- |
| 概览 | `overview` | 紧凑概览，包含 Button×5、IconButton×5、Icon 三档、Badge×5、Checkbox/Switch、ListRow、Divider、Image、Surface；200% 有效视口 800×500dp 下全部可见，同时是 4×4 矩阵的截图页 |
| 颜色 | `colors` | 42 个颜色角色色块与 token key 的三列网格 |
| 排版 | `typography` | 7 个排版角色样例；间距、尺寸、圆角、线宽、断点的主题真实解析值；透明度、时长、缓动、层级、字体 key；4 个抬升表面；主题准备阶段的对比度自检摘要 |
| 操作 | `actions` | Button/IconButton 的 4 变体 × 3 尺寸、disabled/loading、leading/trailing 图标槽与图标按钮状态 |
| 展示 | `display` | Text 七种 tone（OnAccent/Inverse 带示例底）、Word 换行与 NoWrap+Ellipsis/居中、14 个图标 × 3 档与 7 种 tone、Badge 5 变体 × dot、Divider 横/inset/垂直、Surface 4 个抬升等级 |
| 输入 | `inputs` | TextField（预置文本、描述、placeholder、必填、前导图标、清除按钮、on_change/on_submit；空值、错误态与 Sm）、TextArea（多行预置两行、描述、placeholder、4 行固定高）、Select（选中值、打开态由父层持有、必填、描述、on_change/on_open_change，浮层内容为 Listbox 3 选项）、Checkbox/Switch 各状态 × Sm/Md/Lg、RadioGroup 垂直错误态与水平含禁用项 |
| 集合 | `collections` | ListRow 的交互选中/静态选中/禁用/槽位/meta/description/fixed_height；嵌套 Tabs 含 icon/disabled/面板；ScrollArea 10 行；VirtualList 48 项惰性实现与回收、方向键/Home/End/PageUp/PageDown、Enter/Space/点击激活、selected_key/overscan/item_height 与 80dp 视口；SplitPane 拖拽与键盘 |
| 媒体 | `media` | Image 的 Cover/Contain/Original、decorative+radius.full、Error 占位（error 图标与短文案）、信息性 alt 与语义说明 |
| 反馈 | `feedback` | Spinner 3 尺寸 × 5 语气；Progress 值 25/60/100%、Success/Warning/Danger 与不确定态；Tooltip 悬停 400ms；Popover/Menu/Dialog 的触发器与父层 open 状态、运行时关闭协议；ToastHost 条目的文字说明 |
| 指南 | `guide` | 键盘操作、焦点顺序、四主题 × 四缩放矩阵、基线/测试入口与减少动态效果说明 |
| 已知边界 | `pending` | 导航标签「待补」；已知运行时与组件边界：ToastHost 非 Send、真实 UIA/读屏人工门禁、键盘-only 覆盖边界等 |

各组件条目使用同一套标准样例数据：中文/英文标准文案、长中文、长英文 URL；空内容由空文本、禁用态或空面板表达；极端数量由 ScrollArea 的 10 行、VirtualList 的 48 项逻辑列表与集合分节多行 ListRow 表达。

陈列室的组件覆盖存在若干边界。`ToastHost` 与 Toast 宿主条目未进入陈列室：`ToastHostState` 内含 `Rc<RefCell>` 而非 `Send`，`ViewSession` 要求状态 `Send`，Toast 的堆叠、动作与自动消失由 `gelv-components` 的真实窗口行为测试覆盖。`Image` 的 Loading 状态不进入固定截图矩阵：Loaded 通过 `from_decoded` 直接呈现，Error 通过非法来源并在媒体分节等待 120ms 让后台解码失败落定。反馈分节给出 Popover/Menu/Dialog/Select 的触发器与打开态；这些浮层的键盘-only 流程（Dialog 焦点陷阱与归还、Menu 方向键、Popover Esc 等）由组件行为测试覆盖，陈列室键盘脚本不包含它们。陈列室键盘脚本覆盖导航标签栏的 Tab 进入、左右方向键与 Home/End，Tab 进入页面后用有界 Tab+Enter 循环验证「保存」先于「取消」激活，以及按几何中心点击 ListRow 命中。焦点顺序等于根视图声明顺序：页头（无目标）→ 导航标签栏（roving 组只有一个 Tab 停靠点）→ 所选分节页面控件 → 回到导航。

陈列室场景由 `scene` 枚举：`scene_matrix()` 是四主题 × 四缩放 × 概览页的 16 个 cell，`cell_name()` 形如 `<profile>-<scale>`（例如 `dark-high-200`）；`section_scenes()` 是 Light@100% × 11 个分节，`section_case_name()` 形如 `section-<section>-light-100`。`tests/support/gallery_harness.rs` 为场景打开真实窗口 `ViewSession`，主题来自仓库 `themes/`，减少动态效果固定为 `Reduced`（状态层立即可见，基线确定），有效 `UiScale` 为缩放倍数；分节捕获先取一次让通知重绘与图像叶状态落定，再取第二次作为基线，媒体分节额外等待 120ms。16 个 `tests/matrix_<profile>_<scale>.rs` 各自覆盖一个矩阵 cell（每个测试二进制只启动一次 GPUI 应用），`tests/sections_light_100.rs` 在一个会话内依次切换并捕获 11 个分节，`tests/keyboard_light_100.rs` 用真实输入脚本覆盖键盘与指针，`tests/contrast.rs` 与 `tests/gallery_structure.rs` 是纯 CPU 检查。

陈列室基线位于 `gelv/gallery/tests/baselines/`，包含 27 张截图、27 份几何 JSON、27 份语义 JSON 与 `manifest.json`（`screenshots/`、`geometry/`、`semantics/` 三个子目录）。比较口径为同机同配置的逐像素零容差（尺寸一致且 `diff_pixels == 0`）以及几何/语义 JSON 归一化 CRLF/LF 后的逐文本相等；失败产物写入 `target/gelv-gallery-failures/<case>/` 下的 `actual.png`、`diff.png`、`geometry.json`、`semantics.json`、`report.txt`；更新基线由 `GELV_UPDATE_GALLERY_BASELINES` 环境变量触发，基线写回前逐项核对差异原因。`manifest.json` 记录 runner 缩放（`system_scale = 1.25`）、逻辑视口 1280×800、图像尺寸 1600×1000、四 profile、四缩放、16 个矩阵用例名、11 个分节用例名、比较口径、更新变量与失败产物目录。

`tests/contrast.rs` 对四个 profile 运行主题准备的对比度自检，并锁定陈列室代表组合（`TEXT_PRIMARY`、`TEXT_SECONDARY`、`TEXT_MUTED`、`TEXT_DANGER` 对 `BG_CANVAS` 与 `BG_SURFACE`，`TEXT_ONACCENT` 对 `ACCENT_DEFAULT` 与 `DANGER_DEFAULT`）在常规档至少 4.5:1、高对比档至少 7:1，同时断言 42 个颜色角色 key 唯一且可从主题快照取值。`tests/gallery_structure.rs` 校验分节、缩放、4×4 矩阵与分节场景的枚举和唯一命名，四 profile × 11 分节的 `view().validate()`，四种缩放与完整动态效果的校验，导航/组件回调/事件封顶/弹层 open 状态的更新逻辑，真实主题度量刻度与对比度自检文本，以及 CLI 默认值、完整参数、错误与清单/帮助文本。

## 3. 确定性测试环境

确定性测试以真实 GPUI 窗口的输出为基准。GPUI 0.3.0 在 Windows 上没有无头渲染器，也不提供 `VisualTestAppContext`，测试因此在可用的交互桌面上打开真实窗口，用 `Window::render_to_image` 读回图像；结果以同一构建、同一 Windows 配置（D3D11 后端、固定显示缩放与显卡/驱动环境）的输出为基准。`gelv/ui` 的 `test-support` 特性启用 `testing` 模块与 GPUI 的测试支持，只用于测试、示例与陈列室，不进入默认生产特性。

测试窗口默认静默。`test-support` 构建下 `windows_visible()` 为假：窗口以 `show: true`、`focus: false`、`WindowKind::PopUp`（Windows 工具窗口，不占任务栏、没有 Alt-Tab 条目）正常创建，随后在首帧绘制前由 `place_silent_window` 调用 Win32 `SetWindowPos` 移到 `(-32000, -32000)`；窗口保持可见、未最小化、非前台，因此继续出帧、可截图、可接收直接派发的输入与 UIA，但不出现在任何显示器可见区域内，也不抢前台焦点。`GELV_VISIBLE_WINDOWS` 取 `1`、`true`、`yes` 或 `on` 时，`windows_visible()` 为真，窗口恢复为居中可见、可激活的 `WindowKind::Normal`。性能探针使用 `silent_window_options` 与 `place_window_offscreen`，无条件离屏。`gelv/ui` 的 crate 级 lint `unsafe_code = "deny"` 只在 `adapter/app.rs` 保留两处 `#[allow(unsafe_code)]`：离屏 `SetWindowPos` 与仅 `test-support` 编译的会话收尾 `ReleaseCapture`；其余 `gelv/ui` 代码不包含 `unsafe`。窗口从正常创建到移出屏幕之间在理论上存在极短的首帧间隔；非 Windows 平台的离屏辅助为空实现，目标平台是 Windows。

字体与主题来自仓库资产。`assets/fonts/` 的打包字体在开窗前注册（7 族 13 个 TTF，动态扫描目录），主题从 `themes/` 的 CSS 与真实 token 值准备；文本内容使用公开 `Text` 语义构造器与主题字体栈，系统字体只作为主题栈声明的回退项，不作为主字体。测试窗口逻辑视口固定为 1280×800；runner 是 Windows 11、显示 125%（窗口 `scale_factor = 1.25`），读回图像为 1600×1000 物理像素；四主题 profile 与四档有效 `UiScale`（1.0、1.25、1.5、2.0）构成基线矩阵。`gelv/ui/tests/baselines/` 的 Box、抬升与文本三组清单分别记录 runner、逻辑视口、profile、UiScale 与字体信息。

同一机器同一配置下的截图比较是零容差：尺寸一致且 `diff_pixels == 0`；几何与语义快照按归一化换行后的文本相等比较。换机器、GPU/驱动或显示缩放时，基准在固定配置的 Windows runner 上重建并逐项核对，容差策略写进测试配置，测试运行时不临时放宽容差。跨机器容差矩阵没有建立，仓库保存的是零容差基线，抬升基线的清单也记录这一点。

时间由可注入的 `Clock` 驱动。`ManualClock` 是确定性测试使用的时钟，`SystemClock` 是生产默认时钟；`ViewHost` 与 `ViewSession` 在创建时显式注入主题、有效 `UiScale`、`ReducedMotion` 与 `Arc<ManualClock>`。`ViewSession::advance_clock` 推进注入时钟，并仅在运行时 `needs_frame()` 为真或 `next_deadline(now)` 存在时刷新并等待帧，不等待真实时间；`ViewRunStep::AdvanceClock` 在视图脚本中表达同一动作。动画测试在固定时间点检查中间状态与最终状态，`ReducedMotion::Reduced` 下状态层立即可见、Spinner 与不确定 Progress 保持静止，`Full` 过渡由运行时截止时间驱动。图像后台解码与加载的真实窗口测试用短等待或轮询让异步结果落定；性能探针按设计测量真实墙钟。测试只读取仓库内的主题、字体与资产，不使用网络或用户配置。

统一输入脚本 `testing::InputScript` 由 `InputStep` 序列组成：`Key`（按下再释放同一击键，语法为 `Keystroke::parse`，释放阶段让 Space 激活），`Click`（移动到 dp 坐标后按下、再释放），`Scroll`（dp 坐标与纵向增量，负值向上），`MoveTo`、`Hover`（真实鼠标移动路径，`Hover` 是 `MoveTo` 的可读别名），`PointerDown`、`PointerUp`（真实左键按下/释放），以及 `ImeSetComposition`、`ImeCommit`、`ImeCancel`。`InputScript` 提供对应的 `key`、`click`、`scroll`、`move_to`、`hover`、`pointer_down`、`pointer_up`、`ime_set_composition`、`ime_commit`、`ime_cancel` 构建器。`run_input_script` 在探针窗口上派发脚本并返回逐步结果与帧节拍；`ViewSession::run_script` 在真实窗口与运行时上派发同一步骤，返回 `ViewScriptReport`（每步描述、`handled`、前后帧数，以及总帧数）。`run_view_script` 使用 `ViewRunStep`（`Send`、`SendFromThread`、`Key`、`Click`、`Scroll`、`AdvanceClock`、`WaitIdle`、`Capture`、`CloseWindow`）驱动 `ViewHost` 的最小垂直切片。IME 的三个步骤是显式 no-op，返回 `handled = false`，不伪装成已消费；真实中文输入经平台文本输入路径进入文本输入内核，微软拼音的组字、候选、取消与失焦属于人工门禁。`ViewSession::dispatch_action(&ActionRequest)` 走与真实窗口 AccessKit/UIA 动作相同的 `RuntimeCore::dispatch_semantic_action` 入口，返回 `Handled` 或 `Rejected`。

视图会话 `ViewSession<S, M>` 在一个独立 UI 线程上运行与 `ViewHost::run` 相同的 `RuntimeCore`、`ViewRoot` 与消息唤醒泵，测试线程通过通道驱动多次脚本、时钟推进与捕获。会话要求 `S: Clone + Send + 'static`、`M: Clone + Send + 'static`，`view` 与 `update` 闭包满足 `Send + 'static`；状态或消息非 `Send` 的页面不进入该会话，而使用 `ViewHost` 并在同线程驱动。一个测试二进制只创建一个会话（GPUI 应用不可重入），多次脚本与捕获复用同一窗口。`ViewSession::new(theme, ui_scale, reduced_motion, clock, state, view, update)` 在开窗前完成初始视图的 `validate()` 与可挂载检查，失败返回 `UiError` 且不留下窗口或 UI 线程；会话提供 `sender()`、`state()`、`event_log()`、`run_script()`、`advance_clock()`、`capture()` 与 `dispatch_action()`。`capture()` 先等待消息队列与帧稳定，再返回 `ViewCapture { image, geometry, semantics }`：`image` 是 `CapturedImage`（RGBA、宽高、像素访问、PNG 读写），`geometry` 是 `ViewGeometry`，`semantics` 是 `Option<Snapshot>`，即运行时每帧构建的确定性语义树（Box 与 Text 根也有以 Window 根和静态文本组成的最小语义树）。`ViewCapture::write_failure_artifacts(dir, expected, log)` 写入 `actual.png`、`diff.png`、`geometry.json`、`semantics.json` 与 `report.txt`，语义不可得时写 `null`。

`ViewGeometry` 报告 profile、有效 `UiScale`、系统缩放、逻辑视口、图像尺寸、按先序排列的节点、浮层条目与滚动条几何。节点包含 `path`、`kind`（`Box`、`Text`、`Divider`、`Image`、`Icon`、`Scroll`，`ViewNodeKind` 为 `#[non_exhaustive]`）、`border_box`、`padding_box`、`content_box`、`baseline`、`has_baseline`、`clip_rect`、`effective_clip` 与 `overflow`。路径与运行时元素身份一致：根为 `/`，布局与 Box 子项追加 `/index`，`Pressable` 与 `FocusScope` 的内容追加 `/c`，语义包装透明而不增加路径段，`Adaptive` 只报告选中方案并按该方案的声明序号取路径，`SplitPane` 窗格为 `/0` 与 `/1`、合成分隔条为 `<路径>#divider`。浮层条目包含浮层宿主/Toast 条目与已定位的内容元素几何；滚动条条目路径为 `<区域路径>#scrollbar-v` 或 `#scrollbar-h`，包含轨道、thumb、可见裁剪、`visible` 与 `opacity`。既有 Box 场景的 `GeometryReport` 与 `tests/baselines/` 下的 16 盒截图/几何基线保持独立。

失败产物按测试套件分目录：Box 基线写到 `target/gelv-ui-failures/<case>/`（`actual.png`、`diff.png`、几何 JSON 与报告），抬升基线写到 `target/gelv-ui-failures/elevation/<case>/`（`actual.png`、`diff.png`、`report.txt`），文本基线写到 `target/gelv-ui-failures/text-<case>/`（`actual.png`、`diff.png`、`report.txt`），陈列室写到 `target/gelv-gallery-failures/<case>/`（上述五个文件）。

确定性夹具不使用随机源；使用随机序列的性质测试固定种子（`text_input_properties.rs` 的 xorshift64* 种子常量，性能数据集的种子 `0x5EED20261227`）；基线与几何清单记录 runner 与配置。基线清单不记录 GPU、驱动与 ClearType 的具体值；窗口有效 `UiScale` 在创建时由系统 DPI 与应用缩放求值，跨显示器 DPI 变化后的重算不在窗口路径中。

## 4. 测试层次

### 4.1 单元与不变量

Token 与主题层由 `gelv/token/tests/` 与 `gelv/theme/tests/` 覆盖：adapter 解析、同源与跨源覆盖、引用、类型转换、诊断、固定种子属性测试与主题文件一致性，106 个主题角色、主题准备与失败、引用、语义、真实主题、对比度矩阵与各类值测试。

Box 与布局由 `box_core.rs` 与 `layout_api.rs` 覆盖。公开 API 的盒模型用例验证嵌套 padding/border/margin、Hug 文本换行、Fixed/Fill 与 min/max 夹取、margin 不合并且不可命中、clip 与命中共享 padding box、圆角父容器不缩小命中/裁剪矩形、基线来自首个内容或回退 border 底边、根盒规则与确定性以及命中测试；布局用例验证构造器的公开 token/闭集 API、静态诊断文本、深度优先校验顺序与 SplitPane 比例夹取。Box/布局约束的确定性用例是现有测试集的一部分；固定种子的随机序列性质测试落在文本输入编辑内核（`text_input_properties.rs`），没有布局随机约束用例。

排版由 `typography.rs`、`typography_layout.rs` 与 `text_draw.rs` 覆盖：打包字体目录解析不使用系统字体、字体族覆盖、emoji 呈现路由、字重匹配与主题 token 角色；Word/Anywhere/NoWrap/Clip/Ellipsis、换行保留、`max_lines`、对齐、基线、tracking、emoji 与非法参数错误；真实窗口截图、像素与几何断言覆盖绘制结果。

文本输入由 `text_input.rs`、`text_input_ime.rs`、`text_input_history.rs` 与 `text_input_properties.rs` 覆盖：grapheme 边界、选区、编辑命令、历史分组、粘贴规则、IME 合成序列，以及固定种子的随机编辑序列不变量与单步、多步撤销/重做可逆性。

颜色、抬升、动效与度量由 `color_blending.rs`、`elevation.rs`、`motion.rs`、`metrics_scale.rs` 及各模块单元测试覆盖：颜色合成、阴影层解析、过渡/缓动/时长、缩放度量与减少动态效果。

### 4.2 组件契约

组件契约由 `gelv/components` 与 `gelv/ui` 的公开 API 测试共同约束。`component_api_samples.rs` 以公开名字构造并 `validate()` 全部组件样例、契约中的五段样例（`sample_mail_list`、`sample_compose_form`、`sample_delete_dialog`、`sample_workbench`、`sample_settings`）与错误表；`component_tokens.rs` 断言控件与图标尺寸、图像默认圆角与尺寸、四主题下变体的构造与校验、IconName 的 14 项闭集、TextAreaHeight 的归一与默认值、VirtualList 默认 item 高度 `SPACE_10` 等来自真实主题 token。

组件行为测试在真实窗口 `ViewSession` 上覆盖事件、键盘与指针路径、焦点与归还、状态与像素：`component_behavior.rs`（Button/IconButton）、`component_behavior_batch2.rs`（Checkbox/Switch/RadioGroup）、`component_behavior_batch3.rs`（ListRow/Tabs）、`component_behavior_batch4.rs`（Tooltip/Popover/Menu/Dialog/Toast）、`component_behavior_select.rs`/`component_behavior_select_closed.rs`/`component_behavior_select_virtual.rs`（Select 展开/关闭与 10,000 选项虚拟化）、`component_text_behavior.rs`（TextField/TextArea）、`component_icon_behavior.rs`、`image_behavior.rs`、`virtual_list_behavior.rs`、`component_motion_feedback.rs` 与 `component_motion_feedback_reduced.rs`。

组件契约的设计性质包括：所有适用状态存在且视觉与语义状态一致；启用时事件恰好发一次，disabled/loading 时不发；键盘路径与指针路径达成同一结果；焦点进入、离开与归还正确，焦点环不被裁剪；无障碍角色、名称、值、状态、动作与关系正确；长内容、窄容器与 200% 缩放下不重叠、不裁掉必要内容；公开 API 不接受裸样式。各行为测试的具体断言以对应测试文件为准。

### 4.3 截图与几何回归

截图基线分布在四组独立目录，互不覆盖。Box 基线 `gelv/ui/tests/baselines/screenshots/` 与 `geometry/` 各 16 份（四 profile × 四有效 `UiScale`），由 `tests/screenshots.rs` 用一个由背景、边框、圆角、内边距、矩形裁剪、不裁剪溢出与圆角父容器子方块组成的 Box 场景生成；测试除比较截图与几何 JSON 外，还断言语义几何不变量（border box = content + padding + border、clip 沿 padding box、有效裁剪是交集、物理像素取整规则）并按几何坐标采样像素，与真实主题 token 值核对。抬升基线 `tests/baselines/elevation/screenshots/` 有 16 张图，由 `tests/elevation.rs` 覆盖 flat/raised/overlay/modal、带裁剪父容器内的阴影、配对覆盖卡与像素探针。文本基线 `tests/baselines/text/` 有 5 张图（light/dark × 100/200 有效 `UiScale` 加 `light-100-tracking`），由 `tests/text_draw.rs` 用 33 个公开 `Text` 文本项验证行宽预算、尺寸、首行基线、对齐偏移、tone 颜色、emoji 呈现与回退、省略号 U+2026、`NoWrap+Clip` 裁剪与 tracking 对墨迹宽度的影响。陈列室的 27 组截图/几何/语义基线见第 2 节。

更新基线的开关分别是 `GELV_UPDATE_BASELINES`（Box 与文本）、`GELV_UPDATE_ELEVATION_BASELINES`（抬升）与 `GELV_UPDATE_GALLERY_BASELINES`（陈列室）；比较失败不会自动改写基线，基线变化与对应实现或主题改动一起提交并逐项核对差异。失败产物路径见第 3 节。

几何快照覆盖 `GeometryReport`（Box）与 `ViewGeometry`（`ViewSession` 与陈列室）：记录最终 border/padding/content box、内容原点、首行基线、clip 与有效裁剪、溢出、浮层条目与滚动条几何；截图看不出 1px 漂移的情况由几何断言与像素探针补上。浮层定位有专门回归：`overlays_position.rs`、`overlays_host.rs` 及 `overlays_wiring*.rs` 覆盖窗口边缘、小窗口、嵌套浮层与模态场景。动画在固定时钟时间点检查中间与最终状态，不依赖真实动画速度。

主题与缩放覆盖由四 profile × 四有效 `UiScale` 的 Box、抬升矩阵与陈列室 16 cell 矩阵承担；文本基线为两主题 × 100/200 加 tracking；样例覆盖 150%、200% 与测试专用 3.0 缩放。跨 DPI 拖动窗口后的布局重建不在自动测试内，窗口有效 `UiScale` 在创建时求值且没有跨显示器 DPI 变化重算；真实 OS 窗口 resize 也未进入自动测试，重排成本由性能 harness 的合成视口重排 `ViewRoot::time_layout_reflow` 度量。

### 4.4 无障碍与语义测试

语义模型在纯 CPU 层由 `semantics.rs` 与 `semantics_snapshot.rs` 测试：角色、动作与状态词汇闭集稳定，快照 JSON 字段顺序固定且输出逐字节稳定，虚拟列表按逻辑总数计数而只实现可见行，模态、inert 与关闭转换的确定性，以及构建错误、动作分发与边界。

运行时语义在真实窗口 `ViewSession` 上由 `capture().semantics` 导出。`uia_runtime.rs` 覆盖 Text/Heading、Pressable、FocusScope 模态对话框、SplitPane 分隔条、bounds 与焦点/模态/inert，经 `dispatch_action` 走 Invoke/Focus/Toggle 动作并验证禁用、不可达与缺失动作被拒绝且无副作用，同时覆盖 Box/Text 根的最小语义树；`uia_overlay.rs` 覆盖 Popup/Menu 内容节点与 bounds、Modal Dialog 的模态与背景 inert/隐藏、经浮层宿主的 Dismiss、Tooltip 触发者 description、Toast 的 live region 与动作/关闭按钮动作；`component_semantics.rs` 覆盖全部内核组件与关键状态、语义动作、角色/名称/状态/关系、bounds、Collection、RangeValue、Image 的错误描述与 Toast 状态；`fixtures_runtime.rs` 的跨原语集成样例也断言语义快照与语义动作。陈列室的 27 份语义基线把每帧语义树与截图、几何一起冻结。

真实 Windows UIA 读回由 `scripts/uia/uia_readback.ps1` 承担：脚本以系统 `UIAutomationClient` 读取运行中窗口的 RawView 节点（ControlType、Name、AutomationId、启用/离屏/焦点状态、矩形、模式与值等），可按名称执行 Focus、Invoke、Toggle 与 SetValue，输出 JSON 报告，参数包括 `-ProcessId`、`-OutputPath`、`-TimeoutSeconds`（默认 20）、`-MaxDepth`（默认 14）与 `-AfterActionDelayMs`（默认 700）。`gelv/ui/tests/uia_gate.rs` 是标记为 `#[ignore]` 的真实 UIA 读回冒烟脚手架，打开带标题、正文、按钮、复选框、文本输入与禁用按钮的 `ViewSession` 窗口并驱动脚本；普通测试运行不执行它。GPUI 0.3.0 只在 `window.is_a11y_active()` 时构建 AccessKit 树且需要再渲染一帧送出合成节点，`TreeUpdate.focus` 只跟随根 div，因此 UIA 焦点读回与格律 `Snapshot.focus` 的差异属于平台限制；真实 UIA 端到端、Narrator 读屏与中文输入法属于人工门禁，门禁清单与记录模板位于 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md` 与 `docs/notes/2026-12-27/2026-12-27-uia-overlay.md`，自动语义树不能替代真实读屏。

键盘-only 脚本覆盖表单、菜单选择、Tabs、列表、Dialog 与浮层焦点归还：`component_behavior*`、`component_behavior_select*`、`component_text_behavior`、`samples::confirm` 的键盘-only 真实窗口测试与陈列室键盘脚本分别覆盖组件、浮层与导航路径；焦点模型测试覆盖 Tab 顺序、roving、模态陷阱与归还、焦点回退。

对比度自动检查由 `gelv/theme/src/contrast.rs` 与主题准备、`gelv/gallery/tests/contrast.rs` 承担：WCAG 2.x 相对亮度与 source-over 合成、按常规档（正文 4.5:1、必要图形/焦点环 3:1）与高对比档（正文 7:1、大字/图形/边框/焦点环 4.5:1）的门槛生成矩阵，焦点环作为独立类别，禁用态默认豁免；主题准备要求自检通过，陈列室额外锁定代表组合与 42 个颜色角色。减少动态效果由 `component_motion_feedback_reduced.rs` 与 `overlays_wiring_reduced.rs` 等测试验证 Spinner、不确定 Progress 与过渡在 `ReducedMotion::Reduced` 下的状态反馈与加载语义。

语义模型没有选区字段，UIA TextPattern 的选区读回未做；`InputStep` 的 IME 步骤为显式 no-op，真实组字仍由平台输入路径与人工门禁覆盖。

### 4.5 集成样例

`gelv/samples`（包名 `gelv-samples`）包含五个薄集成样例，全部登记在 `samples/mod.rs`：`samples::mail`、`samples::workspace`、`samples::form`、`samples::confirm`、`samples::editor`。每个样例只组合 `gelv_components` 与 `gelv_ui` 的公开 API，不新增节点、不接触 GPUI 类型、不引入业务存储、网络或真实邮件协议；状态由父层持有，`ToastHostState` 非 `Send` 的样例把 Toast 宿主放在线程本地（`toast_host()`/`reset_toasts()`）并在状态里只保留可发送标记与日志。每个样例带有不启动 GPUI 的 CPU 状态机测试与真实窗口测试；真实窗口测试二进制各自启动一次 GPUI 应用。

`samples::mail` 是邮箱式多栏页面：左栏文件夹导航、中栏 `VirtualList<u32, MailMsg>`（10,000 封收件箱邮件、固定行高 `space.10` 即 96dp、overscan 4、稳定 key 为索引、`selected_key` 同步选中行、行是带未读 Badge 的 `ListRow`）、右栏阅读面板与工具栏，工具栏带 `Menu`（`focus_content(true)`，危险动作居于最后）与 `ToastHost`。它验证 10,000 项虚拟列表的惰性实现与回收、选中、方向键/End/Home 键盘、滚轮与浮层关闭、Toast 动作以及文件夹切换；CPU 状态机测试覆盖未读计数、越界忽略、文件夹切换重置与三文件夹视图校验。真实窗口测试在收件箱与归档切换上运行，已发送与归档保留较小条目数，归档/删除只记日志并弹 Toast，不实际从列表移除。

`samples::workspace` 是工作区三栏与面板页面：`Adaptive` 在可用内联宽度小于 640dp 时只挂载单栏 `Tabs`（Compact），640–1024dp 挂载两栏 `SplitPane`（Medium），不小于 1024dp 挂载嵌套三栏 `SplitPane` + 详情栏（Expanded）；列表面板使用 `ListRow`、`Tabs`、`ScrollArea`、`Button`、`IconButton`、`Surface` 与 `Badge`，两个分隔句柄由父层持有并传入视图，`on_resize`/`on_reset` 进入事件日志。真实窗口测试覆盖 Light@1.0 Expanded、Dark@2.0 Medium 与 Light@3.0 Compact（固定 1280×800 逻辑视口下 Compact 需要测试专用的 3.0 缩放，产品缩放档 100–200% 只落 Expanded/Medium，Compact 视口较矮，底部动作行溢出到视口外，点击只使用标签与面板头按钮），四主题 × 四缩放的视图与自适应节点在 CPU 测试中静态 `validate()`。

`samples::form` 是设置与表单页：字段包括 `TextField`、`TextArea`、`Select`、`RadioGroup`、`Checkbox`、`Switch` 与 `Button`，状态机承载名称/备注 `TextInputState`、摘要频率、计划、通知与声音开关、保存中标志、字段错误、提交次数与 Toast 结束原因。校验规则为显示名称去空白后必填且不超过 32 字符、备注不超过 120 字符、摘要频率必选，首错由保存产生、之后字段变化即时重校验；校验失败弹危险 Toast，通过后进入加载并禁用全部字段、保存按钮 loading、重复保存被忽略，`Saved` 计入次数并弹带「撤销」动作的成功 Toast，`SaveFailed` 结束加载并弹危险 Toast，「撤销」恢复保存前快照，「恢复默认」清空值/错误/加载并保留保存次数。真实窗口测试覆盖键盘输入、校验、加载、Enter 提交、成功与失败 Toast、撤销动作、关闭按钮与重置；Select 的展开列表交互由组件行为测试覆盖，样例真实窗口测试用 `Msg::DigestChanged` 模拟已选。

`samples::confirm` 是删除确认模态流：记录卡片与动作行（`详情` Popover 触发器、`操作` Menu 触发器、`删除…` Dialog 触发器，危险动作位于最后）+ 中置 `Dialog` + `ToastHost`。Dialog 为 Md、带 description、隐藏关闭按钮使初始焦点落在动作行首个「取消」、`Esc` 可关闭、遮罩点击不关闭，动作行为 `[取消, 删除(danger)]`；Popover 与 Menu 使用 `focus_content(true)` 并把焦点归还触发器，Menu 的方向键跳过禁用项与分隔条；Toast 带「撤销」动作与关闭按钮。真实窗口测试是键盘-only 全链路：焦点陷阱内 Tab/Shift+Tab 循环、初始安全焦点、取消/确认/关闭后的焦点归还、外部点击、菜单选择、危险操作与 Toast 撤销，并断言事件日志与 Toast 栈；CPU 状态机测试覆盖开关/关闭协议/取消/确认/撤销与各状态视图校验。

`samples::editor` 是大文本与中文编辑页面：根为填满视口的纵向 `ScrollArea`，内含 `TextField` 标题、`TextArea` 正文（`TextAreaHeight::auto_grow(6, 14)`、必填、多行长中文、`on_change` 与主修饰键加 Enter 的 `on_submit`、错误校验）、载入长文/清空/提交按钮、字数/行数/修改/提交计数与 `semantic_live(Polite)` 状态文本、只读 12 行预览、禁用草稿与底部备注 `TextField`。CPU 测试覆盖初始状态、校验边界（空/仅空白必填、超上限、长文在限内）与行数计数；真实窗口测试覆盖语义快照、TextAreaHeight 像素高度（6 行正文叶 132dp、外框 142dp，只读 12 行与禁用 3 行）、标签点击聚焦、ASCII/单字符中文/多字符中文输入经 `EntityInputHandler::replace_text_in_range` → `ImeEvent::Commit` → `apply_ime` 路径一次 `on_change`、系统剪贴板复制粘贴与 Ctrl+Z 撤销、Enter 换行与 Ctrl+Enter 提交、只读可聚焦但不变更文本且不发 `on_change`、禁用不编辑且不产生消息、清空提交报必填并让错误取代说明且字段高度不跳动、键入即时清错、超上限错误带实际字数、载入长文并夹到 14 行与外层滚动、Tab 焦点顺序与备注输入触发外层滚动链焦点最小滚入；`editor_zoom.rs` 在 150% 有效缩放下验证 dp 盒高不变、物理 bounds 按 1.5 放大、编辑与 IME 提交成立。微软拼音的组字、候选、退格删拼音、Esc 取消与失焦属于人工门禁。

五个样例的验证深度各有边界：样例是薄演示，语义断言以组件与运行时层为主；`workspace` 的真实窗口测试为三组主题/缩放状态而非十六个真实窗口矩阵；`mail` 的 10k 规模只覆盖收件箱；`form` 的 Select 展开不经过样例端到端；`editor` 与 `confirm` 的部分浮层/计时行为由组件与运行时测试覆盖。

## 5. 性能测量与预算

性能基线在 release 构建上测量并冻结为预算。必测场景包括启动到首个可交互帧与热启动、空闲与重负载内存、10,000 项列表与长中文正文场景、输入延迟与帧时间、页面切换与浮层开关、窗口重排，以及主题、缩放与动态效果切换。测量记录机器、构建配置、有效缩放与数据规模；debug 数据与合成探针数字不用于定预算。

测量入口是 `gelv/ui/examples/perf_baseline.rs`（每个 mode 在独立进程打开一个真实窗口并输出一行 JSON）与 `gelv/ui/scripts/perf-baseline.ps1`（构建、运行、在进程外采样内存、写 `gelv/ui/perf/baseline.json`）。模式包括：`startup`（进程入口到首次 `on_next_frame`，每遍 3 个独立进程，9 次运行中首次作为冷启动、其余单列热启动）与 `startup_view`（真实 `ViewSession` 启动页到首帧稳定/首个可交互帧）；`switch`（七组主题与有效缩放切换用例）；`input`（20 步按键/点击/滚轮延迟、p95、48 帧节拍）；`typing`（20 按键与 4 次 IME 提交派发延迟、24,000 字 `TextInputState` 全量替换与帧时间；IME 步骤为显式 no-op）与 `typing_view`（真实视图 `TextInput`：空输入 25 键、2,000 字中文正文 29 键含 4 次退格，经真实 GPUI 文本输入路径到 `on_change` 并重建帧）；`scroll`（10,000 项 `VirtualList`，固定行高 28dp、overscan 4；滚轮、30 帧帧时间、300/800ms 空闲、程序化滚动动画的 `advance(16ms)` 步进、`VirtualListState` realized 对比 total=10,000 与 200）；`pages`（标签条 + 10,000 项虚拟列表页与撰写页的切换延迟、帧时间与空闲帧）；`overlay`（Popup 触发器 64×32 与内容 96×64 的打开/关闭延迟、帧时间与空闲帧）；`reflow`（300 个可变高度中文 Text 行在 1600×1000、1024×768、800×600、1600×1000 四个视口的完整重排）；`hold`（`idle` 200 行、`heavy` 512 Box 持续重绘、`list10k` 10,000 项虚拟列表、`body` 24,000 字长中文正文各 8 秒，外部脚本按 2/4/6/8 秒采样 WorkingSet64、PrivateMemorySize64 与 CPU，取末次）。`gelv/ui/src/testing.rs` 公开 `ViewPerfStep`、`run_view_perf`、`measure_view_reflow` 等 test-support 测量入口。

`gelv/ui/perf/baseline.json` 保存冻结预算与实测数据：`budget.status` 为 `frozen`，包含 42 项指标与 13 项硬约束；每项指标有 `baseline`、`max`、`threshold_pct`、`headroom_factor`、`unit` 与说明，顶层 `metrics` 保存各指标的 runs/min/avg/median/max，场景字段保存启动、输入、打字、滚动、页面、浮层、重排与内存的聚合数据和说明，`history` 保留早期基线记录。冻结规则以三遍实测的中位数作为 baseline，`max = ceil(median × 余量因子)`；时间类余量通常为 2.0、退化阈值 100%，内存类余量为 1.25、退化阈值 20%；长文档真实视图 TextInput 的按键延迟有更宽的分项阈值（按键平均余量 2.5/阈值 150%，按键 p95 余量 5.0/阈值 400%）。

`perf-baseline.ps1 -Check` 读取冻结预算并重测（默认三遍取中位数，支持 `-SkipBuild`、`-Passes`、`-HoldSeconds`、`-ModeTimeoutSec`），不写文件；任一指标 current > max 或 current > baseline × (1 + threshold_pct/100)，或任一硬约束任一遍不满足，检查以非零退出并列出失败项。硬约束共 13 项：滚动、页面、浮层与打字真实视图在 800ms 稳态空闲窗口的渲染帧数上限（冻结配置为 ≤2），三个 8 秒 hold 场景的稳态空闲帧 ≤16，程序化滚动动画活动期 8 个 `advance(16ms)` 步骤全部产生帧，动画结束后 4 个 `advance(16ms)` 步骤 ≤2 帧，`VirtualListState` 在同视口同参数下 total=10,000 与 total=200 的 realized 数量相同，以及真实视图 TextInput 空输入 25 键与长文档 29 键全部 handled 和打字后的空闲帧上限。空闲上限允许一次性窗口激活与收尾帧，持续渲染的帧数远高于阈值；该口径用于在共享机器上有其它真实窗口测试时仍区分空闲与活动动画。

冻结数据与现有测量 harness 在 10,000 项列表场景上分属两种实现：冻结基线记录的 10k 滚动、页面与列表驻留指标由 `ScrollArea` + 10,000 个 28dp `Box` 行的非虚拟化等价场景测得，`VirtualListState` 的 realized 数量对比承担“虚拟列表工作量不随总项数增长”的硬约束；`perf_baseline.rs` 的 `scroll`/`pages`/`list10k` 场景使用 `VirtualList` 渲染，冻结基线的重新测量以这些场景为准。harness 在测量期间强制窗口离屏静默（`GELV_VISIBLE_WINDOWS=0` 与无条件离屏），有子进程超时与失败清理，不留下后台进程或可见窗口。

性能测量的已知边界：测量在本机（i7-11800H、16 逻辑核、Windows 11、125% 显示，1280×800 逻辑视口）进行，非固定 CI runner，数字在并发构建/省电模式下有噪声，预算按同机 release 对比有意义；跨机器比较需要固定 runner。窗口 resize 由合成视口的 `ViewRoot::time_layout_reflow` 度量，真实 OS 窗口 resize 与多显示器 DPI 不在自动测量内；`switch` 使用 Box 探针场景而非完整页面；热启动只在 9 次独立进程间按首次/其余拆分；Popup 打开与关闭在运行时当帧挂载/卸载，之后的 `advance` 步不产生帧，overlay 预算只约束开关延迟，Toast、Tooltip、Modal 的打开关闭与内容子树没有单独预算；真实中文输入法不在自动预算内；失败诊断输出为逐指标表格与失败项列表，没有火焰图、分配剖析或帧日志对比工具。

## 6. API 封口与样式守卫

公开 API 不导出 GPUI/底座类型、底层渲染类型、原始样式字段与绘制接口。`gelv_ui` 的根导出保持 79 个名字与 20 个公开模块（`testing` 仅由 `test-support` 启用），`adapter` 与 `contract` 保持私有；公开模块与根重导出由 `gelv/ui/tests/api_surface.rs` 的冻结快照守护，快照之外的导出名无法进入公共面。`gelv/components` 的模块全部私有、公开名字只经根 `pub use` 重导出，根导出为 80 个名字；`gelv_components` 不依赖 GPUI 或适配层，组件只组合 `gelv_ui` 公开 API。

`gelv/ui/tests/api_surface.rs` 以 25 个公开源文件、5 个样式面文件、35 个禁止的底座标识符与 10 个禁止的裸 token 值类型守卫公开面：导出清单与公开模块冻结；去掉注释与字符串后公共代码不出现 GPUI、AccessKit、窗口/实体/输入/绘制接口标识符；公共签名的参数与返回值不出现裸 `Color`、`Length`、`SignedLength`、`Number`、`Easing`、`FontStack`、`TextStyle`、`Elevation`、`ShadowLayer`、`Hsla`，颜色、长度、曲率等值只经 `Token<...>`；`box_model.rs`、`interaction.rs`、`layout.rs`、`typography.rs`、`text_input.rs` 的构造器只接受 token 句柄、闭集枚举、结构布尔与子 `Box`/子元素；`Text`、`ScrollArea`、`ImageView`、`TextInput` 的构造器各有语义控制清单；私有模块是唯一可以出现底座代码的地方；`Element` 是公开页面类型，带 `ElementId`/`IntoElement`/`Styled`/`Stateful` 等底座名字仍在禁令内；颜色值层、抬升层与状态层保持 crate 私有；图标生成在构建期；`README` 的根导出清单与 `lib.rs` 导出双向一致。

`gelv/components/tests/api_surface.rs` 以 26 个公开源文件、22 个样式面文件、27 个禁止的底座标识符与 19 个禁止的裸值类型/裸数值（含 `f32`、`f64`、整数类型）守卫组件面：根导出快照、公共代码不含底座类型、公共签名不含裸样式值、构造器只接语义控制、组件 crate 不依赖 GPUI 且 README 列出公开名字。`gelv/components/tests/component_tokens.rs` 进一步确认组件使用的尺寸、圆角、item 高度等解析自真实主题 token，并在四主题下构造与校验全部变体。

编译期拒绝由 trybuild 承担。`gelv/ui/tests/compile_fail.rs` 包含 30 个 `compile_fail` 样例与 11 个 `pass` 样例，覆盖 GPUI 窗口类型与模块导入、私有 adapter 与私有节点协议、裸颜色/颜色值/padding/圆角/尺寸/边框/min-width/margin/fill-weight/抬升、布局裸 gap 与宽度、原始 Text/TextInput/IconGlyph/ImageView/ScrollArea 样式、非 Clone 消息构造元素、旧 Text 换行名、`AccessibleName` 模块私有与运行时 update 形状，并用 pass 样例锁定公开调用形状。`gelv/components/tests/compile_fail.rs` 包含 7 个 `compile_fail` 与 6 个 `pass` 样例，覆盖组件裸样式拒绝、`IconButton` 缺名称、`Image` 与 `Select` 裸样式以及全部组件的公开调用形状。预期错误保存在 `tests/ui/*.stderr`，公开 API 有意变化时经 `TRYBUILD=overwrite` 重新生成并逐条核对差异。

API 的面变化与文档、陈列室和测试同步：公开名字的新增、删除或重命名同时改变导出快照、设计文档中的反引号标识符集合、陈列室或行为测试中的引用，并作为一个 API 变更整体出现。`gelv_ui` 与 `gelv_components` 的包设置为 `publish = false`，仓库内没有 `#[deprecated]` 形式的旧入口保留；兼容性由导出快照、设计文档与 trybuild 正向/负向样例的同步变更承载。基础能力只经格律公开 API 组合，上层产品组件不进入内核；`gelv_components` 的 80 个根名字与 26 个内核组件的界限由导出快照和设计文档守卫体现。

文档中的 token 名、组件名与能力名和代码导出名互相检查：`scripts/dev/check-docs.ps1` 读取仓库文本以及 `gelv/theme/src/role.rs`、`gelv/ui/src/tokens.rs`、`gelv/ui/src/lib.rs`、`gelv/components/src/lib.rs`，核对 106 个必需 token key 以完整 key token 出现（按 key 字符边界匹配，`space.1` 不被 `space.10` 满足、`type.body` 不被 `type.bodystrong` 满足、`color.focus.ring` 不被 `color.focus.ringoffset` 满足）、全部 `gelv_ui` 与 `gelv_components` 根导出名与公开模块（`pub mod`）名以反引号标识符出现在设计文档、26 个内核组件在 `kernel-components.md` 中有对应的 `### <组件名>` 小节、在根导出中且以反引号出现（额外的组件标题同样报错）。本地 Markdown 链接的核对覆盖仓库内全部有效 Markdown 文档——全部设计文档（含设计入口 `README.md`）、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录，以及各 crate、脚本、资产与基线 README、`AGENTS.md` 与 `.agents/skills` 文档，排除 `target/`、`.git/`、`.agents/worktrees/` 与 `experiments/`：代码围栏（反引号围栏与 `~~~` 围栏）与行内代码中的内容、外链与纯 `#锚点` 不参与检查，`<...>` 包裹与 `#fragment` 后缀被剥除，相对路径解析后的目标必须存在。引用式链接定义（`[label]: target`）的相对目标同样必须存在；显式引用（`[text][label]` 与 `[label][]`）必须指向已定义的标签，标签比较不区分大小写并折叠内部空白。索引完整性由设计入口 `README.md` 链接全部设计文档、`docs/guides/README.md` 链接全部教程、`docs/notes/README.md` 链接全部过程记录保证；入口可发现性由根 `README.md` 链接文档总索引、设计/教程/过程记录三个入口 README、路线图与待办，以及 `docs/README.md` 链接设计/教程/过程记录三个入口 README、路线图与待办保证，链接按解析后的目标路径比较。守卫只读文本、不构建、不取锁，输出 ASCII 英文汇总（设计文档、token key、导出与公开模块、内核组件、本地链接与参与核对的文档、教程与过程记录数量），退出码 0 表示全部通过、1 表示存在不一致；脚本顶部的 `$ExportAliases` 与 `$ExportAllowMissing` 是导出名的显式逃生口，为空。

## 7. 组件完成定义

一个内核组件达到完成状态，当且仅当以下各项同时成立：

1. 设计文档中有独立小节，职责、解剖、变体、状态、事件、键盘与约束均有明确说明，组件名在设计中可被交叉守卫找到。
2. 实现只组合公开 token 与公开原语，没有裸样式与业务中硬编码的视觉值；`api_surface` 快照、公开签名扫描与 `compile_fail` 守卫保持这一性质。
3. 所有适用状态、尺寸、主题与缩放都出现在陈列室里，截图、几何与语义基线与它们对应；组件条目因状态约束未进入陈列室时（`ToastHost` 受非 `Send` 状态限制，`Image` 的 Loading 状态不固定帧），对应状态由真实窗口行为测试覆盖。
4. 键鼠、焦点、浮层与滚动行为由对应子系统测试覆盖，焦点顺序与归还正确，不存在键盘陷阱。
5. 无障碍语义树测试与对比度检查覆盖其角色、名称、值、状态、动作与关系；必要名称、值与动作齐全。
6. 事件测试覆盖正常、禁用、加载、错误与重复触发，没有泄漏、重复回调或残留状态。
7. 测试不绕过公开 API，不使用仅供测试的样式入口；组件的性能落在该类组件的预算内。
8. 文档索引、设计文档小节与示例引用该组件，组件名、API 名与 token 名可被交叉守卫和测试找到。

未达到完成状态的组件不进入产品页面，也不以“以后补测试”作为过渡状态。

## 8. 闸门四项检查

闸门在冻结快照上依次执行四项标准检查：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked --no-fail-fast`、`cargo deny check`。`scripts/dev/gelv-gate.ps1` 把冻结快照、四项检查、失败提取与摘要固化为一条命令：参数包括 `-RepoRoot`（默认脚本所在工作树根）、`-Snapshot`（默认 HEAD，写入摘要并核对与 HEAD 是否一致）、`-OutDir`（默认 `<日志根>/gate-<shortsha>-<yyyyMMdd-HHmmss>`）、`-Jobs`（默认 4）、`-NoBuildLock`、`-TimeoutSec`（单步超时，0 不限）、`-LockTimeoutSec`（构建锁等待，默认 900）、`-DryRun` 与 `-Help`。四项按顺序各经 `scripts/dev/gelv-dev.ps1 -Run` 受治理运行（lane=verifier、task=gate），每一步自行取放构建锁；某步失败不跳过其余步骤，构建锁等待超时（退出码 75）时该步不执行、其余标为 `NOT_RUN`。

输出写入 `<OutDir>/fmt.log`、`clippy.log`、`test.log`、`deny.log`（wrapper `log.txt` 的完整副本）与 `summary.md`（快照/HEAD/dirty 状态、工具链与环境、四项结果表、测试合计、各步 run_id、失败目标/测试名提取、已知抖动提醒与日志清单）；控制台打印摘要与失败片段。退出码为 0（四项全过）、1（任一步失败或超时）、75（构建锁等待超时）、64（参数/仓库/快照错误），`-Help` 与 `-DryRun` 为 0。失败提取匹配 `FAILED`、`test result: FAILED`、`^error[`、`^error: `、`panicked at ` 与 fmt 的 `^Diff in `，未命中时回退到日志末 8 行。`cargo deny check` 读取 `deny.toml` 的许可证允许清单、`multiple-versions = "warn"`、`wildcards = "deny"`、未知 registry 与 git 源禁止、仅允许 crates.io 索引来源。工作区工具链固定在 `rust-toolchain.toml` 的 1.101.0（含 clippy、rustfmt、rust-analyzer、llvm-tools、rust-src 组件），包使用 2024 edition 与 `rust-version = "1.99"`；工作区 lint 为 `unsafe_code = "forbid"`、`missing_docs = "warn"`、`unreachable_pub = "warn"`、clippy `all`/`pedantic` 的 warn。`gelv/ui` 以 crate 级 `unsafe_code = "deny"` 替代工作区 `forbid`，只在离屏窗口与测试收尾两处保留局部 `allow`。

仓库没有托管 CI 工作流文件；合并前的标准检查在本地闸门完成，真实窗口截图、UIA 与输入法留在本地与人工环境。托管 CI 的适用面限于补充的干净机器检查（fmt、clippy、deny、token/theme 与非窗口测试），不承担需要桌面、GPU 的真实窗口测试与 Narrator/IME 人工门禁。

已知抖动的真实窗口测试在判为失败前单独重跑，稳定失败带有测试名、断言与可疑文件；完整输出写入共享日志根，`-Failures` 可读取失败运行与末尾文本。`cargo test --workspace --locked` 包含 trybuild 编译失败样例与文档测试；`uia_gate.rs` 以 `#[ignore]` 排除在普通测试之外，人工门禁需显式触发。

## 9. 开发基础设施

`scripts/dev` 是仓库的开发治理脚本集，Windows-first、兼容 Windows PowerShell 5.1 与 PowerShell 7，控制台输出英文 ASCII、日志文件 UTF-8；脚本只做治理与观察，执行的仍是标准 Cargo 命令。`gelv-common.ps1` 是公共库，可在其他 PowerShell 脚本中以 dot-source 方式引用；`gelv-dev.ps1` 提供受治理运行、进程治理与合并锁；`gelv-cargo.ps1` 是不带 `param` 块的 cargo 包装器，cargo 参数（如 `-p`、`--test`、`-j`）原样透传，只消费 `-Gelv*` 开关；`gelv-logs.ps1` 查询与轮转日志；`gelv-gate.ps1` 与 `check-docs.ps1` 分别覆盖闸门与文档交叉守卫。

锁是 `.git/` 下原子创建的目录（`New-Item -ItemType Directory`），目录内 `owner.txt` 记录 `lane`、`task`、`pid`、`locker_pid`、`time`、`purpose` 与随机 GUID `token`。构建锁 `.git/gelv-build.lock` 串行化经包装器的重负载运行，由 `gelv-dev.ps1 -Run` 与 `gelv-cargo.ps1` 在运行前获取、命令结束（含异常与超时）在 `finally` 中校验 token 后释放；等待上限默认 900 秒（`-LockTimeoutSec` 或 `-GelvLockTimeoutSec`），等待超时返回 75 且不执行命令，`-NoBuildLock` 可跳过轻命令的锁并只记日志。合并锁 `.git/integrate.lock` 与构建锁分离，串行化对 `integrate` 的短临界区：先在自己的 worktree 完成 rebase 与冲突解决，再取锁；持锁期间只确认主工作树 `D:/Project/Liyunian` 干净且在 `integrate`、核对 `integrate` HEAD 未变并执行 `git -C D:/Project/Liyunian merge --no-ff task/<name>`，提交信息为 `merge: …`，冲突时 `git merge --abort` 并立即释放锁，回自己的 worktree 解决后重试；持锁期间不运行构建、测试或冲突解决。取锁默认等待 60 秒（`-LockTimeoutSec`），等待失败返回 75；`-Unlock` 在同 lane、同一调用方进程或持有者已退出时允许，否则拒绝并返回 4，确认后可加 `-Force`。陈旧判定为 `owner.txt` 的 `pid` 进程不存在，或锁年龄（`owner.txt` 的 mtime）超过阈值（默认 10 分钟，`-StaleMinutes` 调整）；缺少 `owner.txt` 时只有年龄超过阈值才判陈旧；清理用目录原子改名到 `<lock>.stale-<随机>` 再删除。CLI `-Lock` 记录的持有者 PID 是调用方父进程的父进程，使分两条命令持锁时不会因一次性 shell 退出立即变陈旧；函数 `Enter-GelvMergeLock`/`Exit-GelvMergeLock` 记录脚本进程并用 token 释放。`-LockStatus` 同时打印合并锁与构建锁状态，`-CleanStaleLock` 清理两者的陈旧锁。

受治理运行的默认环境为 `CARGO_BUILD_JOBS` 取 `-Jobs`、`GELV_JOBS`、已有值或 4；子进程以相同 shell 解释器运行生成的 `command.ps1`（隐藏窗口），默认 `BelowNormal` 优先级（`-NormalPriority` 恢复 Normal），输出实时转发到控制台并完整落盘（`-Quiet` 只停控制台转发）；默认每个 worktree 使用独立 `target/`，`-SharedTarget` 或 `GELV_SHARED_TARGET=1` 时 `CARGO_TARGET_DIR` 指向 `<git 公共目录>/gelv-shared-target`，运行结束后恢复环境。`-TimeoutSec` 超时用 `taskkill /PID <子进程> /T /F` 终止进程树并返回 124；退出码为子进程原样退出码，参数错误 64、锁等待超时 75、超时 124。生成的 `command.ps1` 在退出前把最终 `$LASTEXITCODE` 写入 `runs/<run_id>/exit_code.txt`，包装器优先读取该标记，无标记时在 `WaitForExit()`/`Refresh()` 后读取进程退出码，仍为空按失败 1 处理并打印警告，避免 PowerShell 5.1 下 `$null` 被当作 0。

进程治理通过扫描 `Win32_Process` 只处理仓库进程：匹配 `cargo.exe`、`rustc.exe`、`rustdoc.exe`、`clippy-driver.exe`（命令行、可执行路径或祖先命令行包含 `D:/Project/Liyunian/`、`D:/Project/Liyunian-worktrees/` 或 `GELV_EXTRA_ROOTS` 的目录前缀，或由包装器登记在 `.git/gelv-processes/<pid>.json`），以及可执行路径位于仓库/worktree `target/` 或 `.git/gelv-shared-target/` 下的 `.exe`。执行扫描的进程及其全部祖先链被排除，其他项目的 cargo/rustc 不匹配，`pwsh`、agent 与 IDE 进程不被终止。`-List` 只列出匹配项，`-Clean` 停止全部匹配进程，`-CleanStale` 只停止年龄不小于 `-ProcessStaleMinutes`（默认 30 分钟）或父进程已退出的孤儿；二者以 `taskkill /T /F` 结束进程树，失败时用 `Stop-Process -Force` 兜底；包装器启动的子进程登记，退出即删除，扫描时清理死进程登记。直接由其他 shell 启动、命令行与路径都不含仓库根且未登记的 `cargo` 无法归属，不会误杀也不可见。

日志默认写入 `D:/Project/Liyunian-logs`（`GELV_LOG_DIR` 可覆盖）：`index.jsonl` 每次运行一行摘要，`latest.txt` 指向最近一次 `log.txt`，`runs/<run_id>/` 保存 `log.txt`（头部记录 run_id、开始时间、lane、task、label、cwd、repo_root、command、jobs、shared_target、priority、build_lock、timeout，尾部记录结束时间、exit_code、timed_out、duration_sec 与日志路径，失败时追加 stderr 或 stdout 的最后 25 行）、`stdout.out`、`stderr.err`、`meta.json`、`command.ps1` 与 `exit_code.txt`；`run_id` 形如 `<yyyyMMdd-HHmmss>-<lane>-<task|label>-<4 位随机>`。失败时控制台打印 `[gelv] FAILED exit=…` 与失败尾部。`gelv-logs.ps1` 提供 `-List`、`-Latest`、`-Tail N`、`-Lane`、`-Task`、`-RunId`、`-Path`、`-Grep`、`-Failures`、`-Clean -MaxFiles N -MaxTotalMB M`；无参数默认最近一次运行的最后 80 行，`-Limit` 默认 20（0 表示全部），`-Clean` 从最旧运行开始删除直到文件数与总大小满足上限（默认 200 个、512 MB），并重写索引与更新的 `latest.txt`。日志根由所有 lane 共享，单个 lane 不删除其他 lane 的运行记录；日志轮转由显式 `-Clean` 执行。

测试窗口在 `test-support` 构建下默认离屏静默（见第 3 节），性能探针无条件离屏，`GELV_VISIBLE_WINDOWS=1` 恢复可见测试窗口；`scripts/dev` 脚本本身不构建缓存管理逻辑，也不替换 Cargo 命令。

## 10. 文档与交叉守卫

设计文档位于 `docs/design/liyunian-gelv/`，文档之间用相对链接互相关联，`README.md` 索引列出全部设计文档；设计文档只写成立的设计，决策过程与证据放在 `docs/notes/` 的过程记录中。主题 token、组件名与 API 名可追到设计文档，需求与缺陷可追到测试或回归样例；`scripts/dev/check-docs.ps1` 把 token key、根导出名、公开模块名、内核组件名、全仓有效 Markdown 文档（含引用式链接，剔除代码围栏与行内代码）的本地链接、教程与过程记录索引及入口链接的核对做成可重复执行的守卫，`scripts/dev/README.md` 记录其用法、检查项与输出示例。

交叉守卫核对 106 个必需 token key（按完整 key 边界匹配）、`gelv_ui` 与 `gelv_components` 的全部根导出名与公开模块名、26 个内核组件与 `kernel-components.md` 的 `###` 小节；本地 Markdown 链接的核对覆盖仓库内全部有效文档（全部设计文档、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录，以及各 crate/脚本/资产/基线 README、`AGENTS.md` 与 `.agents/skills`，排除 `target/`、`.git/`、`.agents/worktrees/` 与 `experiments/`），代码围栏与行内代码中的示例不参与，引用式链接定义与显式引用按上述规则校验；守卫同时核对设计/教程/过程记录三个索引的完整性以及根 README 与文档总索引的入口链接。守卫失败逐条打印 `[check-docs] FAIL: …` 并以 1 退出。守卫只做名称与链接存在性检查，语义快照、对比度、UIA 与基线核对由第 3、4 节所述的测试与人工门禁承担。

设计文档与实现保持一致：当实现证明某条机制不成立时，设计文档与受影响的设计面记录新的设计，过程与证据放在 `docs/notes/` 的过程记录中；公开名字或 token 角色变化时，设计文档、守卫与测试中的引用作为同一次变更一起更新。

## 11. 不变量

测试环境确定、结果可复现；动画与超时由可控时钟推进，网络与用户配置不进入基座测试；测试窗口离屏静默，测试可接收真实输入与 UIA 而不扰动桌面。

基线截图、几何与语义快照是组件完成的组成部分；没有基线或对应行为测试覆盖的组件不构成完成。缺陷修复与回归测试一起存在；没有回归测试的修复不构成修复。

性能先测量后冻结预算，退化可见并能阻断：`baseline.json` 保存 baseline、max 与阈值，`-Check` 在指标越界或任一硬约束不满足时以非零退出。

公共 API 的封口由类型系统、导出快照、公开签名扫描与 compile-fail 守卫共同保证，不依赖人工记忆；产品组件不进入内核。

设计文档、代码、陈列室、样例、测试与文档守卫相互追踪；公开名字、token key、组件名与链接的检查可重复执行，测试、基线与日志的失败产物可定位。

多条开发线共享同一 Windows 机器时，构建锁、合并锁、进程治理与日志聚合让运行串行、合并安全、失败可追溯；共享锁与日志不阻塞短合并临界区之外的开发工作。
