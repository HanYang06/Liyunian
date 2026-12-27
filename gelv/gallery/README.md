# 格律组件陈列室（`gelv-gallery`）

`gelv-gallery` 是格律的组件陈列室与验收设施：在真实窗口里展示 26 个内核组件、14 个图标与主题 token，并把四主题 × 四缩放矩阵和 Light@100 全部分节的截图、几何与语义快照保存为基线。它是独立开发目标，不接入 `Liyunian` 产品包；`cargo run -p gelv-gallery` 是开发期入口（`src/bin/gelv-gallery.rs`），发布产品构建不包含陈列室入口。

陈列室运行在 `ViewHost` 上：主题是宿主创建时注入的已预热快照，四主题矩阵用分场会话（每个用例一个新窗口）；页面只用 `gelv_components` 根导出与 `gelv_ui` 公开原语构造，不接触 GPUI 类型、不使用测试专用样式暗门。`ViewSession`（仅 `test-support`）是测试设施。设计依据：`docs/design/liyunian-gelv/engineering-foundation.md` §2（陈列室）/§3（确定性环境）/§4（测试层次）/§6（API 封口）/§7（组件完成定义）、`component-runtime.md` §5/§6.7、`icon-set.md`、`kernel-components.md`、`component-api.md` 与各组件规格。

## 如何运行

```powershell
# 打开陈列室窗口（默认 light @ 100% 应用缩放，概览分节）
cargo run -p gelv-gallery --

# 选主题 / 应用缩放 / 初始分节 / 减少动态效果
cargo run -p gelv-gallery -- --profile dark --scale 150 --section actions --reduced-motion reduced
cargo run -p gelv-gallery -- --profile light-high --scale 200 --section display

# 列出分节、4×4 场景矩阵与分节基线用例名；打印帮助
cargo run -p gelv-gallery -- --list
cargo run -p gelv-gallery -- --help
```

- `--profile light|dark|light-high|dark-high`（默认 light）；`--scale 100|125|150|200`（**应用缩放**，默认 100）；`--section <name>`（默认 overview）；`--reduced-motion reduced|full`（默认 reduced）。主题与 UiScale 由 `ViewHost` 创建时注入：`ViewHost::with_app_scale(scale)` 再乘系统 DPI（有效 UiScale = 系统 DPI × 应用缩放；系统 DPI 为 100% 时与应用缩放一致）。切换主题/缩放 = 用新参数重开窗口（分场会话）。
- 窗口内：页头（标题 + 当前主题/缩放/动态效果 + 最近事件）→ 分节导航 `Tabs`（11 个分节，Sm 尺寸；Tab 进入后在标签栏用 ←/→、Home/End 切换并自动激活）→ 选中面板 = `ScrollArea`（纵向滚动，滚动条 Hidden 以避免截图受渐隐时机影响）包住当前分节页面。
- 应用入口的 `--reduced-motion` 默认 `reduced`；`full` 的过渡由运行时截止时间驱动。

## 目录与模块

| 路径 | 职责 |
| --- | --- |
| `src/scene.rs` | `SectionId`（11 分节）、`GalleryScale`（100/125/150/200）、`GalleryScene`、`scene_matrix()`（4×4）、`section_scenes()`（Light@100 全部分节）、`GalleryScene::cell_name()`/`section_case_name()` |
| `src/state.rs` | `AppState`（分节、事件日志、滚动/分隔/表单/浮层演示状态、度量刻度文本）、`Msg`、`apply_message`/`update`、`initial_state`、`token_notes` |
| `src/view.rs` | 根视图：页头 + `Tabs` 分节导航 + `ScrollArea` 面板（`view(&AppState)`） |
| `src/pages/mod.rs` | 分节分发、页面公共排版辅助与示例图像来源 |
| `src/pages/foundations.rs` | 概览（矩阵页）、颜色、排版与度量刻度 |
| `src/pages/components.rs` | 操作（Button/IconButton）、展示（Text/Icon/Badge/Divider/Surface）、输入（TextField/TextArea/Select/Checkbox/Switch/RadioGroup） |
| `src/pages/collections.rs` | 集合（ListRow/Tabs/ScrollArea/VirtualList/SplitPane）、媒体（Image）、指南、待补 |
| `src/pages/feedback.rs` | 反馈（Spinner/Progress/Tooltip/Popover/Menu/Dialog） |
| `src/catalog.rs` | 展示用 token 清单：42 个颜色角色（页面与 CPU 测试共用） |
| `src/theme_loader.rs` | 从仓库 `themes/` 准备真实主题（`gelv_theme::ThemeBundle` + `gelv_token::CssAdapter`） |
| `src/cli.rs` | 参数解析、`--help`、`--list` 文本 |
| `src/bin/gelv-gallery.rs` | 可执行入口 |
| `tests/support/gallery_harness.rs` | 基线比较/更新 harness、失败产物、manifest、矩阵/分节用例驱动 |
| `tests/matrix_<profile>_<scale>.rs` | 16 个矩阵 cell 的截图/几何/语义基线（概览页） |
| `tests/sections_light_100.rs` | Light@100% 全部分节的截图/几何/语义基线（含 VirtualList 惰性列表） |
| `tests/keyboard_light_100.rs` | 真实窗口键盘/指针脚本（导航标签栏、Tab/Enter、指针命中） |
| `tests/contrast.rs` | 代表性前景/背景组合对比度自动检查（四 profile，CPU） |
| `tests/gallery_structure.rs` | 分节/矩阵/更新逻辑/CLI/token 刻度/全分节 view 校验（CPU） |
| `tests/baselines/` | 基线：`screenshots/<case>.png`、`geometry/<case>.json`、`semantics/<case>.json`、`manifest.json` |

## 分节与覆盖矩阵

| 分节 | 内容 | 对应组件/规格 |
| --- | --- | --- |
| 概览 `overview` | 紧凑总览（矩阵页）：Button、IconButton、Icon 3 档、Badge、Checkbox/Switch、ListRow、Divider、Image、Surface 等代表项（全部用 Sm 档，便于 200% 下完整呈现） | kernel-components.md（4×4 cell 基线截此页） |
| 颜色 `colors` | 42 个颜色角色色块 + key（三列网格，当前 profile 解析值） | color-surfaces / tokens |
| 排版 `typography` | 7 个排版角色样例；间距/尺寸/圆角/线宽/断点真实解析值；透明度/时长/缓动/层级/字体 key；4 抬升表面；主题 prepare 对比度自检摘要 | typography.md / theme-metrics.md |
| 操作 `actions` | Button/IconButton：4 变体 × 3 尺寸、disabled/loading、leading/trailing 图标槽；图标按钮状态 | kernel-components.md / component-api.md |
| 展示 `display` | Text 7 tone（OnAccent/Inverse 带示例底）、Word 换行/NoWrap+Ellipsis/居中、14 图标 × 3 档 + 7 tone、Badge 5 变体 × dot、Divider 横/inset/垂直、Surface 4 抬升 | icon-set.md / kernel-components.md |
| 输入 `inputs` | TextField（收件人：预置文本 + 描述 + placeholder + 必填 + 前导图标 + 清除按钮 + on_change/on_submit；主题：空值 placeholder + error 错误态 + Sm）；TextArea（正文：多行预置两行文本 + 描述 + placeholder + 4 行固定高 + on_change）；Select（汇总周期：当前值/打开态父层持有、必填、描述、on_change/on_open_change；浮层内容 Listbox 3 选项）；Checkbox/Switch（unchecked/checked/indeterminate/disabled/invalid × Sm/Md/Lg）；RadioGroup 垂直（错误态 error→invalid + error_message）与水平（含禁用项） | field-framework.md / radio-group.md / 文本输入规格 |
| 集合 `collections` | ListRow（交互选中/静态选中/禁用/leading+trailing/meta/description/fixed_height）；嵌套 Tabs（icon/disabled/面板）；ScrollArea（10 行，固定高 64dp）；VirtualList（48 项惰性实现/回收、↑↓/Home/End/PageUp/PageDown、Enter/Space/点击激活、selected_key/overscan/item_height、80dp 视口）；SplitPane（可拖拽/键盘，示例未接 on_resize/on_reset） | listbox.md / scrolling.md / tabs / virtual-list |
| 媒体 `media` | Image：Cover/Contain/Original、decorative+radius.full、Error 占位（error 图标 + 短文案）、信息性 alt；语义说明 | image-assets.md / 组件 Image |
| 反馈 `feedback` | Spinner 3 尺寸 × 5 语气；Progress 值 25/60/100%、Success/Warning/Danger、不确定；Tooltip（悬停 400ms）；Popover/Menu/Dialog 触发器 + 打开态（父层 open + 运行时关闭协议）；ToastHost 说明 | 组件规格 / overlays.md / toast.md |
| 指南 `guide` | 键盘操作、焦点顺序、四主题 × 四缩放矩阵驱动、基线/测试入口、减少动态效果 | engineering-foundation §2/§3 |
| 待补 `pending` | 已覆盖清单与当前未覆盖项：ToastHost 未挂载、Image Loading 不固定帧、真实 UIA/读屏门禁、键盘-only 覆盖边界 | — |

**标准样例数据**：同一套中英文/长中文/长英文 URL 文案用于各组件条目（例如「长中文：格律组件陈列室用于验证排版与状态」「https://example.com/reports/2026-q4」）；空内容以空文本/禁用态/空面板体现；极端数量以 ScrollArea 的 10 行列表、VirtualList 的 48 项逻辑列表与集合分节多行 ListRow 体现。每个组件条目的具体变体/状态见页面源码（`src/pages/`）。

**未覆盖项与原因**：
- `ToastHost`/`Toast`：`ToastHostState` 含 `Rc<RefCell>`（非 `Send`），而 `ViewSession` 要求状态 `Send`，陈列室未挂载 ToastHost 条目；Toast 的堆叠/动作/自动消失由 `gelv-components` 的真实窗口测试覆盖。
- `Image` 的 Loading 状态（异步解码中）不在固定截图矩阵中固定帧；Loaded 用 `from_decoded` 立即呈现，Error 用非法来源。
- 真实 UIA/AccessKit 输出与 Narrator 人工门禁不在陈列室测试内：语义快照（`Snapshot`）已作为基线逐 case 保存。
- 键盘脚本覆盖导航标签栏、Tab 顺序与 Enter、指针点击；浮层键盘流（Dialog 焦点陷阱/归还、Menu 方向键等）由 `gelv-components` 的真实窗口测试覆盖。输入脚本的按键步骤先经 `dispatch_keystroke` 派发 KeyDown，再补同一击键的 KeyUp（`dispatch_event`），因此 Space 的释放激活在真实窗口脚本中可测。

## 四主题 × 四缩放矩阵与场景枚举

- `scene_matrix()`：`light/dark/light-high/dark-high` × `100/125/150/200` × 概览页 = **16 个 cell**（`cell_name()` = `<profile>-<scale>`，如 `dark-high-200`）；`tests/matrix_<profile>_<scale>.rs` 一一对应。
- `section_scenes()`：`Light @ 100%` × 11 个分节（`section_case_name()` = `section-<section>-light-100`）；`tests/sections_light_100.rs` 在一个会话内依次切换分节捕获。共 27 个基线用例（16 矩阵 + 11 分节）。
- 确定性测试里 `GalleryScale::factor()` 直接作为 `ViewSession` 的有效 `UiScale`（`UiScale::new(1.0/1.25/1.5/2.0)`），系统 DPI 由 `ViewSession` 的窗口 `scale_factor` 还原（本机 1.25：逻辑视口 1280×800 → 100% 时物理 1600×1000）。应用入口的 `--scale` 是**应用缩放**（再乘系统 DPI）；在 100% 系统 DPI 的机器上二者一致。
- 减少动态效果：测试固定 `ReducedMotion::Reduced`（状态层立即可见，基线确定）；应用入口由 `--reduced-motion` 选择。

## 验收设施：基线、失败产物与更新

- 基线目录 `gelv/gallery/tests/baselines/`：`screenshots/<case>.png`（1600×1000 物理像素，本机 125% 显示）、`geometry/<case>.json`（`ViewGeometry::to_json_string()`：profile/UiScale/system_scale/视口/全部节点矩形/裁剪/溢出）、`semantics/<case>.json`（`ViewCapture.semantics` 的 `Snapshot::to_json_string()`：role/name/states/actions/children/bounds/关系）、`manifest.json`（runner 缩放、逻辑视口、图像尺寸、16 个矩阵用例 + 11 个分节用例名、比较口径、更新环境变量、失败产物目录）。
- 比较口径：截图同机同配置**逐像素零容差**（尺寸一致且 `diff_pixels == 0`）；几何/语义 JSON 逐文本相等。换机器/GPU/驱动/显示缩放时在固定 Windows runner 上重建基线并逐项审阅，不在测试里临时放宽容差。
- 更新基线（必须逐项审阅差异原因，不能全量更新掩盖错误）：`$env:GELV_UPDATE_GALLERY_BASELINES = 1; cargo test -j 4 -p gelv-gallery --test <target>`；或对整个矩阵：`$env:GELV_UPDATE_GALLERY_BASELINES = 1; cargo test -j 4 -p gelv-gallery --test matrix_light_100 …`（16 个 `matrix_*` 各一个真实窗口会话；一次只跑一个 cargo）。
- 失败产物写入仓库根 `target/gelv-gallery-failures/<case>/`：`actual.png`、`diff.png`（差异像素亮红）、`geometry.json`、`semantics.json`、`report.txt`（差异摘要 + 会话事件/脚本日志）。
- 其他验收：`tests/contrast.rs`（四 profile：主题 `prepare` 的对比度自检 `is_ok()` + 陈列室代表组合 TEXT_PRIMARY/SECONDARY/MUTED/DANGER on BG_CANVAS/BG_SURFACE、TEXT_ONACCENT on ACCENT_DEFAULT/DANGER_DEFAULT，常规 ≥4.5:1、高对比 ≥7:1；42 颜色角色 key 唯一且可从快照取值）；`tests/keyboard_light_100.rs`（导航 Tabs 的 Tab 进入/←→/Home/End、Tab 进入页面后 Enter 激活「保存」再「取消」、指针点击 ListRow 命中）；`tests/gallery_structure.rs`（11 分节/4×4 矩阵/更新逻辑/事件日志封顶/CLI 解析与清单/真实主题度量刻度与 prepare 对比度自检/四 profile × 全分节 `view().validate()`）。

**测试命令**：
```powershell
cargo test -j 4 -p gelv-gallery --test gallery_structure --test contrast --locked   # 纯 CPU，秒级
cargo test -j 4 -p gelv-gallery --test keyboard_light_100 --locked               # 真实窗口键盘/指针（约 40s）
cargo test -j 4 -p gelv-gallery --test sections_light_100 --locked               # 真实窗口 11 分节基线（约 35s）
cargo test -j 4 -p gelv-gallery --test matrix_light_100 --locked                 # 单个矩阵 cell（约 3–4s）
# 全部 16 个矩阵测试目标：matrix_light_100/125/150/200、matrix_dark_*、matrix_light_high_*、matrix_dark_high_*
```

## 键盘 / 焦点 / 减少动态效果

见应用内「指南」分节与源码说明。要点：Tab/Shift+Tab 在可聚焦控件间移动；Enter 激活 Button/ListRow/Checkbox/Switch/Radio；Space 在释放时激活（输入脚本按键步骤派发 KeyDown 后补同一击键的 KeyUp）；Tabs 标签栏 ←/→、Home/End 移动并自动激活（跳过禁用、首尾环绕）；ListRow 跳过静态/禁用行、行内 trailing IconButton 命中自身；SplitPane 分隔条 ←/→/↑/↓、Home/End、双击复位；浮层 Popover/Menu/Dialog 由触发器打开、Esc/外部点击/关闭按钮按唯一关闭协议关闭，Dialog 模态焦点陷阱与归还。焦点顺序 = 根视图声明顺序：页头（无目标）→ 导航标签栏（roving 组一个 Tab 停靠点）→ 当前分节页面控件 → 回到导航。

## 限制与已知问题

1. 真实 UIA/AccessKit 输出与 Narrator 人工门禁不在陈列室测试内；语义快照已作为基线逐 case 保存。
2. 陈列室键盘脚本不覆盖浮层键盘流（Dialog 焦点陷阱/归还、Menu 方向键等）：由 `component_behavior_batch4` 等组件真实窗口测试覆盖；陈列室只提供浮层触发器/打开态条目。
3. `ViewSession` 的 `UiScale` 是有效缩放（含系统 DPI）；应用 `--scale` 是应用缩放（乘系统 DPI）。本机 125% 显示下应用 `--scale 100` 的有效 UiScale 为 1.25，而矩阵 cell `100` 用有效 UiScale 1.0。
4. 基线在本机 Windows 11（显示 125%、窗口 scale_factor 1.25、1280×800 逻辑视口）生成；跨机/跨 GPU 需按 `gelv/ui/tests/baselines/README.md` 的固定 runner 口径重建。
5. 待补分节中列出的项与上面的未覆盖项一致；该分节的文本也出现在 `section-pending-light-100` 语义与截图基线里，改动待补文案时需要同步审阅并更新基线。
