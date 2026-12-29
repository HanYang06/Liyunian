# 读懂样例：陈列室与五个集成样例

[返回教程索引](README.md)

你刚把一个按钮写进页面：`Button::primary("保存").on_press(Msg::Save)`。`cargo check` 通过了，窗口也打开了，可按钮按下去，画面一点变化都没有。`Msg::Save` 去了哪里？校验失败的错误文案凭什么出现在下一次画面里？为什么关闭浮层后焦点会回到打开它的按钮？这些问题不在某个组件的规格里，而在一张页面如何把状态、消息、视图和更新接起来。

格律把完整的答案放在两组真实代码中：[gelv/gallery](../../gelv/gallery/README.md) 的组件陈列室，以及 [gelv/samples](../../gelv/samples/README.md) 的五个集成样例。陈列室把所有内核组件的变体、尺寸与状态摆进一套可切换主题和缩放的真实窗口；五个样例分别搭出邮箱、工作区、设置表单、删除确认和大文本编辑页面。它们只用 `gelv_components` 与 `gelv_ui` 的公开 API 构造页面，不接触底层框架类型，也不走测试专用的样式暗门。

样例的角色是教材：数据要么确定性生成，要么是静态数组，不包含存储、网络和真实协议。读它们时可以把注意力放在界面结构、状态归属、消息流动和测试写法上；读到最后一节，你会看到把一个样例变成真实页面还需要补上哪些部分。

## 先建立心智模型：页面在运行时里转一圈

先记住一个循环，后面五个样例都是这个循环的不同填充。页面的状态 `S` 经过视图函数变成一棵 `Element<M>` 描述，运行时挂载、布局并绘制到窗口；用户操作让组件发出消息 `M`，消息进入更新函数，更新函数修改状态，运行时再重建下一帧。

```text
状态 S ── view(&S) ──► Element<M> ── 挂载 / 布局 / 绘制 ──► 窗口
  ▲                                                       │
  └── update(&mut S, M, &sender) ◄── 消息 M ◄── 组件事件 ─┘
```

视图函数 `view(&S) -> Element<M>` 只读状态。它不修改状态、不读全局可变值、不做 IO、不发消息、不等异步，也不接触窗口、主题快照或渲染上下文。它把回调之后需要的数据显式克隆进闭包：列表的行号、当前文件夹、要传给更新函数的句柄。每次重建都得到一棵全新的元素树，旧的树和旧回调随之丢弃，所以“视图里的临时值”不会自己变成业务状态。这套单向循环的规则在 [组件 API 形式](../design/liyunian-gelv/component-api.md) 与 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) 里完整定义。

更新函数 `update(&mut S, M, &MessageSender<M>)` 是唯一修改应用状态的地方。它同步处理一条消息，可以在里面克隆 `MessageSender` 去启动后台工作；后台完成、失败或重试后再用同一个 `send` 投递一条消息，由运行时更新状态并重建。更新函数不直接调用视图函数：运行时在当前这批消息都处理完后统一调用一次 `view(&S)`，一批消息合并为一次重建。运行时没有命令类型或执行器；异步任务属于应用。宿主结束后，`MessageSender` 的后续投递是无操作，不会 panic。

组件只发出语义事件。回调按动作命名：`on_press`、`on_change`、`on_submit`、`on_select`、`on_dismiss`、`on_open_change`；原始指针和键盘事件由运行时归一，不交给页面。禁用或加载中的控件不会调用回调、不发消息、不移动焦点。加载中、错误和成功提示都是下一次渲染的输入，由页面把状态映射成组件属性，组件不拥有异步生命周期。

陈列室的宿主更新函数把这两件事分开写：

```rust
// gelv/gallery/src/state.rs
pub fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    apply_message(state, message);
}
```

`apply_message` 不接收 `MessageSender`，因此纯 CPU 测试可以直接调用它，不必构造一个只有宿主或测试会话才能创建的消息发送句柄；`update` 只是把宿主要求的签名接上。五个样例里 mail、workspace、form、confirm 的 `update` 也是两个参数（状态加消息），交给宿主或 `ViewSession` 时用闭包包一层；editor 的 `update` 直接带 `&MessageSender` 参数，可以直接作为会话的更新函数。

重建时，元素树不原地修改，而是从 `view` 重新得到并挂载。父层业务状态和句柄不丢，短暂状态与焦点按身份对齐：虚拟列表项用稳定 key，绑定父层交互句柄的控件用句柄身份，其余节点用“父身份加声明顺序”的路径。未选中的 `Adaptive` 方案与未选中的 `Tabs` 面板不绑定句柄、不测量、不命中、不进语义树。这个身份规则决定了后面几个样例为什么可以放心地把同一份句柄传进不同分支的视图。

### 三类状态分别归谁

读一个页面时，先把它的状态分成三类。分错了，最常见的表现就是输入框每次重建都丢字、滚动位置回顶，或者浮层关不掉。

| 状态 | 样例中的例子 | 谁持有 | 重建以后 |
| --- | --- | --- | --- |
| 业务状态 | 当前文件夹、选中的邮件、未读集合、`saving`、校验错误、已删除标记 | 页面自己的状态结构体 | `update` 修改，`view` 只读 |
| 交互句柄 | `TextInputState`、`ScrollState`、`SplitState`、`VirtualListState`、`ToastHostState` | 父层页面持有，`view` 克隆进组件 | 克隆与父层共享同一份内部状态，组件重建不会清掉缓冲区、偏移、比例或队列 |
| 短暂表现状态 | hover、pressed、focus-visible、拖拽中、Tooltip 延迟 | 运行时与组件原语 | 按身份保留；页面不需要为它们建字段 |

`ScrollState`、`SplitState`、`TextInputState`、`VirtualListState` 的 `Clone` 共享同一份内部状态（内部是 `Arc<Mutex<…>>`），父层持有原件，每次视图把 `clone()` 传给组件即可。`ToastHostState` 共享的是 `Rc<RefCell<…>>` 的操作队列，所以它不是 `Send`。句柄的身份比节点路径更稳定：同一个 `TextInputState` 在重建后还是同一个输入控件，同一个 `SplitState` 在容器尺寸变化后还是同一组分栏比例。

这解释了几个看起来“魔法”的现象：样例的视图可以每次重新写 `TextField::new("标题", state.title.clone())`，而输入内容、选区、撤销历史和滚动偏移都还在；切换 `Adaptive` 方案后，共享同一 `SplitState` 的控件仍是同一个控件；`Tabs` 只挂载选中的面板，所以同一时刻只有一个面板绑定共享的 `ScrollState`，不会触发“同一句柄绑定两个已挂载控件”的挂载诊断。把句柄里的值复制到另一个字段再传进控件，会得到两份互不相干的状态；想让页面行为一致，就让页面和控件引用同一个句柄。组件 API 对三种状态的划分见 [组件 API 形式](../design/liyunian-gelv/component-api.md)，身份与保持规则见 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md)，文本编辑会话句柄见 [文本输入与编辑](../design/liyunian-gelv/text-input.md)。

### 把页面交给宿主：主题先准备，状态和函数一起交出去

生产入口是 `ViewHost::new(theme, state, view, update)`。陈列室的可执行入口就是这样接起来的：

```rust
// gelv/gallery/src/bin/gelv-gallery.rs（节选）
let result = ViewHost::new(theme, state, view, update)
    .with_app_scale(cli.app_scale.factor())
    .with_reduced_motion(cli.reduced_motion)
    .run();
```

`theme` 是在创建宿主之前准备好的 `Theme` 快照。主题文件先经 `Theme::prepare(&bundle, profile)` 解析、展开引用、检查语义与对比度，得到不可变的已预热快照；页面里只能拿到 `tokens::BG_CANVAS`、`tokens::SPACE_4` 这样的类型化句柄，具体数值由快照解析。`ViewHost::new` 接收的就是这份快照，运行期间不变。换主题不是给运行中的宿主换一份调色板，而是用新主题重新创建宿主，也就是重开窗口。陈列室的 `theme_loader::load_theme` 就是先 `prepare_theme(profile)`（内部调用 `ThemeBundle::prepare`），再用 `Theme::from_prepared` 转变为 `Theme`。主题作为整体快照、校验失败就不激活的原因，见 [主题与度量](../design/liyunian-gelv/theme-metrics.md) 与 [Token 运行时](../design/liyunian-gelv/tokens.md)。

`with_app_scale(f32)` 给的是应用缩放。窗口实际使用的有效 `UiScale` 是系统 DPI 乘应用缩放；应用缩放作为宿主创建参数传入，系统 DPI 在窗口创建时取一次，跨显示器 DPI 变化后的 `UiScale::recompute` 重算与整窗重建还没有接到窗口事件（见[待办](../todo.md)的已知缺口）。`with_reduced_motion` 显式覆盖“减少动态效果”设置，默认是 `ReducedMotion::Full`；读取系统设置的路径也还没有接入适配层。`ViewHost` 默认使用系统时钟，需要确定性时可以注入单调时钟。窗口、主题、UiScale、浮层宿主与 Toast 队列都属于一个宿主实例，没有跨宿主的全局可变状态。具体入口与帧调度规则在 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) 的“视图宿主与帧调度”一节。

## 陈列室：把所有组件摆在眼前

陈列室要回答的问题很具体：一个组件的每个变体、尺寸、状态和槽位，在四种主题与四档缩放下是什么样；主题解析后的颜色、排版角色与度量刻度是多少；键盘与指针操作怎样走；视觉或几何什么时候发生了漂移。它只使用公开 API 与公开低层原语排版，不允许走只有测试能用的样式暗门。陈列室的角色和要展示的内容见 [工程基座](../design/liyunian-gelv/engineering-foundation.md) 的“陈列室”与“确定性测试环境”两节，组件本身的规格见 [内核组件](../design/liyunian-gelv/kernel-components.md)。

### 运行它

在仓库根目录执行：

```powershell
cargo run -p gelv-gallery --

# 选主题、应用缩放、初始分节与减少动态效果
cargo run -p gelv-gallery -- --profile dark --scale 150 --section actions --reduced-motion reduced

# 列出 11 个分节、4×4 场景矩阵与分节用例名
cargo run -p gelv-gallery -- --list

# 打印用法
cargo run -p gelv-gallery -- --help
```

命令行选项的取值与默认值：

| 选项 | 取值 | 默认 | 作用 |
| --- | --- | --- | --- |
| `--profile` | `light` / `dark` / `light-high` / `dark-high` | `light` | 选择主题 profile，创建宿主时准备对应快照 |
| `--scale` | `100` / `125` / `150` / `200` | `100` | 应用缩放；宿主创建时再乘系统 DPI |
| `--section` | `--list` 列出的英文分节名 | `overview` | 窗口打开时显示的分节 |
| `--reduced-motion` | `reduced` / `full` | `reduced` | 减少动态效果 |
| `--list` | 无 | 关 | 打印分节、场景矩阵与分节用例名后退出 |
| `--help`、`-h` | 无 | 关 | 打印帮助文本后退出 |

窗口内没有切换主题或缩放的控件：`--profile` 与 `--scale` 在创建 `ViewHost` 时注入，切换就是带着新参数重新打开一次窗口。`--scale` 是应用缩放，不是测试里直接使用的有效 `UiScale`；在系统 DPI 为 125% 的机器上，`--scale 125` 的有效缩放是 `1.25 × 1.25`。确定性测试里的 `GalleryScale::factor()` 则直接作为有效 `UiScale` 传给 `ViewSession`，在系统 DPI 100% 的机器上两者才一致。基线清单与几何快照都记录实际的系统缩放和有效缩放，读基线时先分清这两个口径。命令行解析在 [cli.rs](../../gelv/gallery/src/cli.rs)，入口在 [gelv-gallery.rs](../../gelv/gallery/src/bin/gelv-gallery.rs)，完整运行方式见 [陈列室 README](../../gelv/gallery/README.md)。

### 场景名与页面状态

场景在 [scene.rs](../../gelv/gallery/src/scene.rs) 里被定义为纯值：

```rust
pub struct GalleryScene {
    pub profile: ThemeProfile,
    pub scale: GalleryScale,
    pub section: SectionId,
}
```

`SectionId::ALL` 按导航顺序列出 11 个分节（概览、颜色、排版、操作、展示、输入、集合、媒体、反馈、指南、待补）；`GalleryScale` 有 100、125、150、200 四档，`factor()` 给倍数、`percent()` 给百分比整数；`scene_matrix()` 生成四主题乘四缩放的 16 个概览页场景，`section_scenes()` 生成 Light 与 100% 下的 11 个分节场景。`GalleryScene::cell_name()` 产生 `<profile>-<scale>`，`section_case_name()` 产生 `section-<section>-<profile>-<scale>`；命令行 `--list`、测试名与基线文件名共用这两个方法。应用和测试引用同一套名字，命令行、测试与基线文件就不会各自叫出一套名字。

页面状态在 [state.rs](../../gelv/gallery/src/state.rs)。`AppState` 保存当前分节、事件列表、分节滚动句柄、交互演示状态（复选框、开关、单选值、嵌套标签、列表行、分隔比例、虚拟列表、几个输入框、Select 与浮层开关），以及 `token_notes`。`initial_state(scene, reduced_motion)` 构造状态时调用 `token_notes(profile)`：它先准备真实主题，再用 `snapshot.get(tokens::SPACE_3)` 这样的调用读出间距、尺寸、圆角、线宽与断点的 dp 值，并把 `contrast_report()` 的检查数、失败数、豁免数写成一行摘要。页面显示的刻度来自主题解析结果，不是页面里写死的数字；改主题文件，排版分节的刻度文本随之改变，CPU 测试也能直接核对。这与 [主题与度量](../design/liyunian-gelv/theme-metrics.md) 中“度量 token 由主题快照解析”的约定一致。

事件列表是展示与测试读回用的，不是业务日志。`push_event` 只保留最近 `MAX_EVENTS`（16）条，每条超过 `MAX_EVENT_CHARS`（48）个字符就截断并加省略号；页头显示最后一条时再截到 26 个字符，避免长事件文本把标题挤出窗口。状态机写成纯函数：

```rust
// gelv/gallery/src/state.rs（节选）
Msg::Show(section) => {
    if state.section != section {
        state.section = section;
        state.scroll.scroll_to_top();
        push_event(
            &mut state.events,
            format!("切换到分节「{}」", section.label()),
        );
    }
}
```

切到同一分节不会重复记录事件，也不会无故把滚动位置拉回顶部；真的换了分节，才回到顶部并记一条。`Msg::Button` 与 `Msg::IconButton` 直接携带按钮名称，`Msg::Check`、`Msg::Switch`、`Msg::RadioFreq` 等逐个写回演示状态。后面的样例也采用这个习惯：把“可以观察到的结果”放进页面状态或日志，CPU 测试直接断言状态，真实窗口测试再断言画面、几何和语义。

### 根视图：页头、Tabs 与滚动面板

根视图在 [view.rs](../../gelv/gallery/src/view.rs)。页头是一行：标题“格律 · 组件陈列室”、当前场景说明（主题中文名、缩放百分比、动态效果名）、一个 `Spacer` 和“最近事件”文本，全部用 `Text::heading`、`Text::caption` 与语义 tone 构造，并显式 `wrap(TextWrap::NoWrap)`。陈列室自己的说明都是短行，显式不换行可以避免宽度贴近边界时多出一行把布局挤动；组件内部的文本仍按组件规则换行。页头、导航与根 `Frame` 的骨架如下（节选，页头构造略去）：

```rust
let tabs: Vec<TabItem<SectionId, Msg>> = SectionId::ALL
    .into_iter()
    .map(|section| {
        let panel: Element<Msg> = ScrollArea::<Msg>::new(state.scroll.clone())
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .scrollbar(ScrollBarVisibility::Hidden)
            .child(pages::page(section, state))
            .into();
        TabItem::new(section, section.label()).panel(panel)
    })
    .collect();
let nav: Element<Msg> = Tabs::new(state.section, tabs)
    .size(ControlSize::Sm)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE))
    .label("陈列室分节")
    .on_change(Msg::Show)
    .into();
Frame::<Msg>::column()
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE))
    .background(tokens::BG_CANVAS)
    .padding_x(tokens::SPACE_5)
    .padding_y(tokens::SPACE_4)
    .gap(tokens::SPACE_3)
    .child(header)
    .child(nav)
    .into()
```

几个选择值得停下来看：

- 导航本身就是 `Tabs` 组件。陈列室用自己的导航来走键盘路径：`Tab` 进入标签栏只停一次，左右方向键、`Home`、`End` 在标签间移动并自动激活，禁用标签被跳过。这样日常打开陈列室就能发现导航组件的回归，而不是只在组件测试里用它。标签栏的可访问名称由 `.label("陈列室分节")` 给出。`Tabs` 的键盘规则见 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)。
- 每个标签的面板都包一层 `ScrollArea`，共用父层的 `state.scroll` 句柄，宽高填满剩余区域，滚动条设为 `Hidden`。`Tabs` 只挂载选中的面板，所以任何时刻只有一个 `ScrollArea` 绑定这份句柄；切分节时 `Msg::Show` 把偏移归零。隐藏滚动条只是不画滚动条本身；滚轮和键盘滚动仍然走同一个滚动模型，见 [滚动与虚拟化](../design/liyunian-gelv/scrolling.md)。它同时隔离了滚动条淡出时刻对截图的影响，基线才稳定。
- 根 `Frame` 使用 `tokens::BG_CANVAS`、`tokens::SPACE_5` 等语义 token，不写裸颜色或裸尺寸。`Frame` 是 `gelv_ui` 的公开低层原语，陈列室用它做页面骨架；具体条目用 `gelv_components` 根导出的组件。用公开原语搭页面、不用测试暗门，这是陈列室能当验收设施的前提。
- 页头里的 profile、缩放和减少动态效果只是当前场景的显示文本；真正生效的主题、`UiScale` 与过渡开关由宿主注入。不要在页面里根据这三个字段自己去算颜色或尺寸。

分节页面在 [pages/mod.rs](../../gelv/gallery/src/pages/mod.rs) 分发，每个页面返回一棵宽高按内容自然伸展的 `Frame` 列。主要条目如下，全部只组合组件根导出与公开原语：

| 分节 | 页面函数 | 主要内容 |
| --- | --- | --- |
| 概览 | `foundations::overview` | 紧凑总览：按钮、图标按钮、图标、徽标、复选框与开关、列表行、分隔线、图片、表面；也是 4×4 矩阵的截图页 |
| 颜色 | `foundations::colors` | 42 个颜色角色色块与 key，三列网格 |
| 排版 | `foundations::typography` | 7 个排版角色、真实解析的度量刻度、抬升表面、准备主题时的对比度自检摘要 |
| 操作 | `components::actions` | 按钮与图标按钮的变体、尺寸、状态与图标槽 |
| 展示 | `components::display` | 文本 tone 与换行、14 个图标及尺寸、徽标、分隔线、表面抬升 |
| 输入 | `components::inputs` | `TextField`、`TextArea`、`Select`、`Checkbox`、`Switch`、`RadioGroup`，含错误态与打开态 |
| 集合 | `collections::collections` | `ListRow`、嵌套 `Tabs`、`ScrollArea`、`VirtualList`、`SplitPane` |
| 媒体 | `collections::media` | `Image` 的 Cover、Contain、Original、装饰性用法、错误占位与信息性 alt |
| 反馈 | `feedback::feedback` | `Spinner`、`Progress`、`Tooltip`、`Popover`、`Menu`、`Dialog` 的触发器与打开态 |
| 指南 | `collections::guide` | 键盘、焦点顺序、四主题乘四缩放矩阵、减少动态效果说明 |
| 待补 | `collections::pending` | 陈列室自身的边界清单与说明文本 |

### 陈列室的测试怎样分层

陈列室的测试分两层。纯 CPU 检查不开窗口，秒级完成，回答“结构、枚举、静态校验和对比度是否成立”；真实窗口测试回答“挂载、布局、像素、几何与语义是否和基线一致”。

**[gallery_structure.rs](../../gelv/gallery/tests/gallery_structure.rs)** 不创建窗口。它测试 `SectionId::ALL` 的数量、名称与中文标签唯一且能反查，四档缩放的百分比与倍数，`scene_matrix()` 的 16 个 cell 唯一且覆盖每个主题与缩放组合，`section_scenes()` 与分节顺序一致；随后对四个主题各自遍历全部 11 个分节，调用 `view(&current).validate()`，再对四档缩放与完整动态效果各校验一次。`Element::validate()` 检查元素树的静态诊断——缺少必填内容、空标题、缺失的交互句柄等——不启动窗口就能发现整棵树的组合错误。这个文件还逐条驱动 `apply_message`（`Show`、按钮、复选框、开关、单选、虚拟列表行、浮层开关、Select、输入变化），确认事件文本与封顶行为，核对 `token_notes` 的度量刻度来自真实主题、对比度摘要为“通过”，并检查命令行默认值、完整参数、非法参数与 `--list`、`--help` 的文本。

**[contrast.rs](../../gelv/gallery/tests/contrast.rs)** 同样不开窗口。对四个 profile 先准备真实主题，确认 `theme.contrast_report().is_ok()` 且失败数为零；再从快照读取颜色，用 `Srgb::from_color` 计算 `contrast_ratio`，核对页面实际使用的代表性组合：主文本、次文本、弱文本与危险文本分别落在画布和表面上，以及反色文本落在强调色与危险色上。常规主题阈值是 4.5:1，高对比主题是 7:1。它还把 42 个颜色角色编成清单，断言 key 唯一、每个角色都能从快照取到值。对比度是对解析后的颜色值计算，不是从截图里猜；主题文件改动如果让某个组合低于阈值，这条测试会直接指出来。对比度规则见 [颜色、表面与状态层](../design/liyunian-gelv/color-surfaces.md)。

真实窗口测试共用 [gallery_harness.rs](../../gelv/gallery/tests/support/gallery_harness.rs)。会话的构造把场景、主题、缩放与时钟连起来：

```rust
// gallery_harness.rs（节选）
let theme = theme_loader::load_theme(scene.profile)
    .unwrap_or_else(|error| panic!("准备主题 {:?} 失败：{error}", scene.profile));
let state = initial_state(scene, ReducedMotion::Reduced)
    .unwrap_or_else(|error| panic!("初始化陈列室状态失败：{error}"));
let ui_scale = UiScale::new(scene.scale.factor()).expect("缩放倍数合法");
ViewSession::new(
    theme,
    ui_scale,
    ReducedMotion::Reduced,
    Arc::new(ManualClock::new()),
    state,
    view,
    gelv_gallery::update,
)
.expect("ViewSession 应打开真实窗口并稳定首帧")
```

这里 `GalleryScale::factor()` 直接作为有效 `UiScale`，`ReducedMotion::Reduced` 让状态立即成立，`ManualClock` 让时间只由脚本推进。`capture_section` 切到目标分节时先发 `Msg::Show`，捕获一次让通知重绘与图像叶状态落定，再捕获基线帧；媒体分节额外等待 120ms，让非法来源的后台解码失败进入 Error 占位。陈列室的分节切换只是重建当前面板，所以 11 个分节可以共用一个会话依次捕获；而一个测试二进制只能启动一次底层应用，16 个矩阵 cell 就拆成 16 个测试文件（`tests/matrix_<profile>_<scale>.rs`），每个文件一个会话、一个 cell。

每个用例的比较由 `check_or_update` 统一完成：截图必须同尺寸且逐像素零差异（`diff_pixels == 0`）；几何快照与语义快照按规范化后的文本逐字相等；不一致时在仓库根 `target/gelv-gallery-failures/<case>/` 写出 `actual.png`、`diff.png`、`geometry.json`、`semantics.json` 与 `report.txt`。几何/语义 JSON 比较前会把 CRLF 归一为 LF，并且内容相等时不改写磁盘文件，否则仓库的 `core.autocrlf=true` 会让全新检出的基线只因为换行就显示为已修改。更新基线要显式设置 `GELV_UPDATE_GALLERY_BASELINES=1`，更新后必须逐项审阅差异；截图基线是固定 Windows 配置下的逐像素基准，换机器、GPU、驱动或显示缩放时应在固定 runner 上重建，而不是临时放宽容差。这套确定性口径见 [工程基座](../design/liyunian-gelv/engineering-foundation.md) 的“确定性测试环境”与“截图与几何回归”两节。

矩阵只截概览页，分节基线只在 Light 与 100% 下捕获全部 11 个分节，二者合计 27 组基线。页面内容不随 profile 或缩放改变，变的是主题颜色与有效缩放后的像素尺寸；紧凑的概览页用 Sm 尺寸控件和代表性条目覆盖四主题乘四缩放的组合，Light 与 100% 的 11 个分节再覆盖每个条目的全部变体。这样既覆盖主题与缩放矩阵，又不为 16 乘 11 个组合各开一次真实窗口。媒体分节的 Loaded 用已解码位图、Error 用非法来源，异步解码中的 Loading 帧不进入固定基线。

**[keyboard_light_100.rs](../../gelv/gallery/tests/keyboard_light_100.rs)** 走键盘与指针路径。脚本先 `Tab` 进入当前选中的标签栏，断言这时不发切换事件；`End` 跳到最后一个启用标签“待补”并断言画面变化，`Home` 回到“概览”，`right` 到“颜色”，`left` 回到“概览”，最后逐条核对四条“切换到分节「……」”事件。接着用有界循环反复 `Tab` 加 `Enter`，直到最近事件依次出现“按钮「保存」激活”和“按钮「取消」激活”，验证页面内的焦点顺序与 Enter 激活，同时不假定分节切换重建后焦点一定停在某个固定位置。指针部分不按写死的坐标点击：它从几何快照里挑出高度为 48dp 且宽度大于 300dp 的 `ListRow`，取中心点击，断言事件为“列表行 0 激活”、父层行号保持 0，并确认点击后的捕获仍含语义与几何。选择坐标来自最终布局而不是手写常量，换成别的主题或缩放也不会点空。

测试目标与命令：

| 目标 | 层次 | 命令 |
| --- | --- | --- |
| `gallery_structure`、`contrast` | 纯 CPU | `cargo test -j 4 -p gelv-gallery --test gallery_structure --test contrast --locked` |
| `keyboard_light_100` | 真实窗口，键盘与指针 | `cargo test -j 4 -p gelv-gallery --test keyboard_light_100 --locked` |
| `sections_light_100` | 真实窗口，全部 11 分节基线 | `cargo test -j 4 -p gelv-gallery --test sections_light_100 --locked` |
| `matrix_<profile>_<scale>` | 真实窗口，单个矩阵 cell | `cargo test -j 4 -p gelv-gallery --test matrix_light_100 --locked` |

把 `matrix_light_100` 换成 `matrix_light_125`、`matrix_dark_200` 等，就是其余 15 个 cell 各自的测试目标。更新基线时在命令前设置 `$env:GELV_UPDATE_GALLERY_BASELINES = 1`。

陈列室里没有挂 `ToastHost`：`ToastHostState` 内部是 `Rc`，不是 `Send`，而 `ViewSession` 要求页面状态是 `Send`。Toast 的堆叠、动作、关闭与超时由组件行为测试以及 form、confirm、mail 三个样例覆盖。陈列室的键盘脚本也不走 Dialog 焦点陷阱、Menu 方向键、Popover 的 Esc 关闭；这些浮层键盘流由 confirm 样例与组件测试承担。真实 UIA 输出、Narrator 读屏与真实中文输入法属于人工核对范围，语义快照基线不能替代它们；相关约定见 [无障碍契约](../design/liyunian-gelv/accessibility.md) 与 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)。

## 读真实窗口测试：同一套运行时被脚本驱动

五个样例各有两类测试：一类是不启动窗口的纯 CPU 状态机测试（有的放在模块内的 `#[cfg(test)] mod tests`，有的放在测试文件里），直接调用更新函数或状态机函数；需要时再对 `view` 或 `form_page` 的结果调用 `validate()`；另一类是 `tests/<name>.rs` 里的真实窗口测试，用 `ViewSession` 驱动同一个运行时。两类测试共用同一份 `update` 与 `view`，所以 CPU 测试里断言的状态转移在真实窗口里同样是唯一路径。

真实窗口测试的入口长这样（表单样例）：

```rust
// gelv/samples/tests/form.rs（节选）
let mut session = ViewSession::new(
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题"),
    UiScale::ONE,
    ReducedMotion::Reduced,
    Arc::new(ManualClock::new()),
    FormState::default(),
    |state: &FormState| form_page(state),
    |state: &mut FormState, message: Msg, _sender: &MessageSender<Msg>| {
        update(state, message);
    },
)
.expect("表单样例窗口应能打开");
```

`ViewSession::new` 的七个参数依次是：已准备的主题、有效 `UiScale`、减少动态效果、可控时钟、初始状态、视图函数、更新函数。它与 `ViewHost` 走同一套挂载、消息、焦点、布局与绘制路径；不是只画静态图形，也没有测试专用的样式后门。`ViewSession` 要求状态 `S` 与消息 `M` 都是 `Clone + Send + 'static`，视图与更新闭包也要求 `Send + 'static`；`ViewHost` 没有 `Send` 约束。底层应用在一个进程中只能启动一次、一个测试二进制只能创建一个会话，所以真实窗口测试文件通常只有一个测试函数（表单文件里的另一个测试是纯 CPU 的），多次操作复用同一个会话；命令加上 `-- --test-threads=1` 让同一二进制的测试串行执行。测试构建里的真实窗口默认离屏静默（放在屏幕外、不抢焦点、不占任务栏），仍正常绘制、命中与捕获；想在调试时看到窗口，设置 `GELV_VISIBLE_WINDOWS=1`。这些环境规则见 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) 与 [工程基座](../design/liyunian-gelv/engineering-foundation.md)。

| 会话调用 | 做什么 |
| --- | --- |
| `session.run_script(&InputScript::new().key("tab").click(x, y).scroll(x, y, 300.0))` | 经真实输入路径派发按键、点击、滚轮等步骤，返回后等待消息批、重建、布局与绘制完成 |
| `session.sender().send(Msg::Save)` | 像后台任务完成后那样投递一条消息，进入同一消息队列 |
| `session.capture()` | 返回 `ViewCapture`：截图 `image`、几何 `geometry`、语义快照 `semantics` |
| `session.advance_clock(Duration::from_millis(150))` | 推进注入的 `ManualClock` 并处理过渡与到期计时器 |
| `session.state()` | 读取最近状态 |
| `session.event_log()` | 读取会话的命令与脚本日志 |

`InputScript` 常用来写真实键盘与指针脚本：`key("tab")`、`key("shift-tab")`、`key("enter")`、`key("escape")`、`key("down")`、`key("home")`、`key("end")`、`key("ctrl-a")`、`key("ctrl-enter")`、`key("a")`，以及 `click(x, y)`、`scroll(x, y, dy)`、`hover` 等。多字符文本如 `key("你好")` 在编辑样例里走文本输入的提交路径；普通字符、退格、方向键、剪贴板与撤销各有对应的按键步骤。脚本里的坐标与滚动量都是 dp。输入步骤与异步消息都走真实运行时路径，所以断言的是布局、命中、焦点、语义和绘制的结果，不只是函数返回值。

### 几何看 dp，语义看物理像素

`capture()` 同时给出两种坐标口径，读断言时不要混：

- `ViewCapture.geometry` 是 `ViewGeometry`：`nodes()` 按元素身份路径（根为 `"/"`，布局子项追加 `"/0"` 等）报告 border、padding、content box、裁剪区与基线，单位是逻辑 dp；`overlays()` 报告浮层宿主条目与 `toast-item:<id>` 条目的矩形，单位也是 dp。`geometry.node("/")` 的 border box 可以直接用来点页面空白。
- `ViewCapture.semantics` 是 `Snapshot`：每个节点有 `role`、`name`、`value`、`states`、`actions`、`bounds`、`collection`、`labelled_by`、`described_by`、`error_message` 等字段；`bounds` 是 `PixelBounds`，单位是物理像素。物理像素等于 dp 乘有效 `UiScale`。
- `InputScript` 的 `click`、`scroll` 用 dp 坐标。要把语义 bounds 变成点击坐标，先除以有效缩放：

```rust
/// 语义 bounds（物理像素）→ 点击坐标（dp）：物理像素 = dp × UiScale。
fn center_dp(bounds: PixelBounds, ui_scale: f64) -> (f64, f64) {
    (
        (bounds.x + bounds.width / 2.0) / ui_scale,
        (bounds.y + bounds.height / 2.0) / ui_scale,
    )
}
```

有效缩放为 1.0 时两套数值相同，直接取中心；在 2.0、3.0 或 1.5 的测试里，如果拿语义 bounds 直接当点击坐标，就会点到错误的位置或点空。几何快照是 dp，所以用几何找行再点击时不需要除缩放（gallery 的键盘脚本就是通过几何找到行再点中心的）。

### 可控时钟与减少动态效果

`ManualClock` 让时间只通过 `advance_clock` 前进。表单与 confirm 的 Toast 进场、超时和退场都靠它驱动：推进 150ms 让 Toast 进场，推进 3.8s 再推进 100ms 验证 4s 超时，再推进 150ms 等退场结束；不 sleep，也不依赖机器速度。`ReducedMotion::Reduced` 让状态变化立即成立、不产生过渡帧，适合截图和多次捕获；需要观察完整过渡时用 `ReducedMotion::Full` 再配合时钟推进。`capture()` 前会话会等待已排队的消息、帧与到期工作稳定，所以脚本执行后直接捕获即可。动效与减少动态效果的规则见 [动效](../design/liyunian-gelv/motion.md)，Toast 计时见 [Toast 宿主与队列](../design/liyunian-gelv/toast.md)。

### 主题在测试里怎样准备

测试需要仓库主题，几种准备方式都在样例里出现：表单与 workspace 的测试用 `testing::repository_theme(ThemeProfile::Light)` 直接从仓库 `themes/` 准备一个 profile；mail、editor、confirm 的测试自己组装 `ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter)`，再调用 `Theme::prepare(&bundle, profile)`；gallery harness 用 `theme_loader::load_theme`，它同样先 `prepare` 再 `Theme::from_prepared`。主题准备成功才进入窗口，准备失败会带着可读原因让测试 panic。真实窗口会话的主题在创建时固定，一个会话测试一个主题与一个有效缩放；要覆盖四主题与四缩放的真实渲染，就让它们各自成为独立测试二进制与会话，或者像 workspace 样例那样把四主题乘四缩放的检查放在 CPU 的 `validate()` 与几何断言里。主题解析与校验的规则见 [主题与度量](../design/liyunian-gelv/theme-metrics.md)。

### 一个容易踩的顺序：Tab 先经过可激活目标

真实窗口测试里最容易假定错的是 Tab 顺序。运行时的登记顺序是先登记 `Pressable` 目标（按钮、列表行、Select 触发控件、单选组、开关、复选框、浮层触发器……），再按 lowering 顺序登记文本输入目标。因此表单页从无焦点开始按 Tab，依次是 Select 触发控件、RadioGroup、Switch、Checkbox、恢复默认、保存、显示名称、备注；测试用 Tab 七次到显示名称，再用 Shift+Tab 回到保存。编辑页从标题输入出发按 Tab，则依次到正文、只读预览、页面底部的备注；测试用三次 Tab 到备注并观察焦点滚入。写自己的页面测试时不要只按视觉从上到下数，先看运行时的登记顺序；焦点模型的规则与键盘约定见 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)。运行时的目标登记代码在 [runtime.rs](../../gelv/ui/src/runtime/mod.rs) 的 `sync_focus` 附近。

### 五个样例的测试一览

| 样例 | 模块与入口 | 纯 CPU 测试 | 真实窗口测试 |
| --- | --- | --- | --- |
| `samples::mail` | [mail.rs](../../gelv/samples/src/samples/mail.rs)，`view`、`update` | 模块内 `mail_state_machine_folders_selection_actions_and_views_validate` | [tests/mail.rs](../../gelv/samples/tests/mail.rs)：三栏、10k 虚拟列表、键盘、Menu 与 Toast |
| `samples::workspace` | [workspace.rs](../../gelv/samples/src/samples/workspace.rs)，`view`、`workspace_adaptive`、`update` | 模块内 `workspace_state_machine_and_views_validate_cpu` | [tests/workspace.rs](../../gelv/samples/tests/workspace.rs)（Light、1.0、Expanded）、[workspace_scale.rs](../../gelv/samples/tests/workspace_scale.rs)（Dark、2.0、Medium）、[workspace_compact.rs](../../gelv/samples/tests/workspace_compact.rs)（Light、3.0、Compact） |
| `samples::form` | [form.rs](../../gelv/samples/src/samples/form.rs)，`form_page`、`update` | [tests/form.rs](../../gelv/samples/tests/form.rs) 的 `form_state_machine_and_view_validate` | 同文件的 `form_page_real_window_input_validation_loading_submit_and_toast` |
| `samples::confirm` | [confirm.rs](../../gelv/samples/src/samples/confirm.rs)，`view`、`update` | 模块内 `confirm_state_machine_and_views_validate_cpu` | [tests/confirm.rs](../../gelv/samples/tests/confirm.rs)：键盘-only 模态流 |
| `samples::editor` | [editor.rs](../../gelv/samples/src/samples/editor.rs)，`view`、`update` | 模块内三个测试：初始状态、校验规则、行数计数 | [tests/editor.rs](../../gelv/samples/tests/editor.rs)：大文本、中文提交、只读与禁用、滚动与焦点滚入；[editor_zoom.rs](../../gelv/samples/tests/editor_zoom.rs)：150% 缩放 |

命令示例（真实窗口测试目标按表里的文件名换成对应 `--test` 参数）：

```powershell
cargo test -p gelv-samples --lib --locked

# 只跑表单的纯 CPU 状态机测试
cargo test -p gelv-samples --test form form_state_machine_and_view_validate --locked

# 真实窗口测试：一次只跑一个目标，单线程
cargo test -p gelv-samples --test mail --locked -- --test-threads=1
cargo test -p gelv-samples --test workspace --locked -- --test-threads=1
cargo test -p gelv-samples --test workspace_scale --locked -- --test-threads=1
cargo test -p gelv-samples --test workspace_compact --locked -- --test-threads=1
cargo test -p gelv-samples --test form --locked -- --test-threads=1
cargo test -p gelv-samples --test confirm --locked -- --test-threads=1
cargo test -p gelv-samples --test editor --locked -- --test-threads=1
cargo test -p gelv-samples --test editor_zoom --locked -- --test-threads=1
```

这些命令按样例与测试层次分开运行；真实窗口测试每个目标启动一次真实应用，耗时明显高于 CPU 测试，调试时先跑 CPU 测试定位状态问题。

## 邮箱样例：10,000 封邮件只画屏幕上那几十行

[mail.rs](../../gelv/samples/src/samples/mail.rs) 搭的是邮箱式三栏：左边文件夹，中间邮件列表，右边阅读栏。收件箱有 10,000 封邮件，用户要能点击或键盘选中、切换文件夹、打开「更多操作」菜单并看到 Toast；如果每一帧都为 10,000 封邮件构造行、测量并绘制，滚动和输入都会被拖垮。这个样例的核心是 `VirtualList` 与围绕它的三栏状态。

### 三栏各管什么

根是 `Surface::flat`，内边距 `tokens::SPACE_5`；里面纵向排一个填满的 `VStack`（组间距 `tokens::SPACE_3`）：上面是三栏的 `HStack`（间距 `tokens::SPACE_4`），下面是 `ToastHost`。

| 区域 | 容器与尺寸 | 内容 |
| --- | --- | --- |
| 左栏文件夹 | `Surface::raised`，宽固定 `tokens::SPACE_10`（96dp），高填满，内边距 `SPACE_3` | `Text::title("邮箱")` 与三个文件夹 `ListRow`，每行显示未读数、选中态与 `on_press` |
| 中栏列表 | `Surface::raised`，宽度权重 `FillWeight::TWO`，高填满，内边距 `SPACE_2` | `VirtualList<u32, MailMsg>`，只有可见窗口附近的行被实现 |
| 右栏阅读 | `Surface::raised`，宽度权重 `FillWeight::THREE`，高填满，内边距 `SPACE_4` | 选中邮件时显示主题、未读徽标、发件人、时间、分隔线、正文与动作行；未选中时显示提示 |
| 根 | `Surface::flat`，宽高填满，内边距 `SPACE_5` | 三栏与 `ToastHost` 的纵向容器 |

左栏固定 96dp，中栏与右栏按 2:3 分剩余宽度。这里的宽度全来自语义 token 或 `FillWeight`，没有裸像素；主轴的 Fill 权重按剩余空间分配，规则见 [布局与响应式](../design/liyunian-gelv/layout-responsive.md)。三栏各自是独立表面，滚动与浮层不会互相裁剪：中栏的虚拟列表只在自己的表面内滚动，右栏的菜单由浮层宿主绘制，不占普通布局。

文件夹行的辅助函数很薄：

```rust
fn folder_row<M: Clone + 'static>(folder: MailFolder, selected: bool, unread: usize) -> ListRow<M> {
    ListRow::new(folder.label())
        .description(format!("未读 {unread}"))
        .selected(selected)
}
```

调用方再加上 `.on_press(MailMsg::Folder(MailFolder::Inbox))`。有 `on_press` 的 `ListRow` 整行是 `Pressable`，语义角色为 `ListItem`、名称取标题、带 `selected`，Enter 或 Space 激活、点击命中激活；选中状态由父层 `state.folder == …` 传入。`ListRow` 自己不保存“当前选中的是哪个文件夹”，它只投影属性。

### 状态、消息与更新

`MailFolder` 是收件箱、已发送、归档三个闭集值。每个文件夹有固定数量：收件箱 10,000，已发送 12，归档 24。邮件不放在一个巨大的 `Vec` 里，而是由 `mail_record(folder, index)` 按需确定性生成：发件人、主题、摘要、时间、正文都从索引算出，主题里带全局序号保证同一文件夹内不重复。对页面的其余部分来说，`MailRecord` 的字段与真实邮件一样有发件人、主题、摘要、时间与正文，只是来源不同。

未读状态用 `BTreeSet<u32>` 保存稳定键。每个文件夹的键是“文件夹基址加索引”，基址分别是 0、10,000、20,000。这个间隔不是随手写的：收件箱有 10,000 封，如果已发送的基址仍是 1,000，收件箱第 1,000 封就会与已发送第 0 封碰撞，标已读一个就会把另一个也标掉。CPU 测试专门断言收件箱第 1,000 封与已发送第 0 封、收件箱第 2,000 封与归档第 0 封的键不相等，并断言三文件夹未读键总数等于 10,000 加 12 加 24。

`MailState` 的字段就是页面的全部业务状态：

```rust
pub struct MailState {
    pub folder: MailFolder,
    pub selected: Option<usize>,
    pub unread: BTreeSet<u32>,
    pub list: VirtualListState<u32>,
    pub menu_open: bool,
    pub log: Vec<String>,
}
```

`MailMsg` 是更新函数的输入：切换文件夹、选中邮件、回复、菜单打开/关闭/选择、Toast 移除。`update` 只改状态与日志，不执行存储或网络：

- `Folder` 写回文件夹，清空选中、把列表 `selected_key` 设为 `None`、把列表滚动偏移归零，并记录 `folder:<名称>`。
- `Select(index)` 先检查索引是否越界；越界直接返回，不改状态也不记日志。有效时写 `selected`、从未读集合移除该键、把列表 `selected_key` 设为索引，并记录 `select:<index>`。
- `Reply` 只在有选中邮件时记录 `reply` 并投递一条信息 Toast；未选中时忽略。
- `MenuOpen(true)` 把 `menu_open` 置真并记录 `menu:open`；`MenuDismiss(reason)` 置假并记录 `menu:dismiss:<原因>`；`MenuSelected(action)` 置假，有选中邮件时记录 `menu:<动作>:<索引>`，并依据动作更新未读集合或投递信息、成功、危险 Toast。
- `ToastRemoved(id, reason)` 只把移除通知写进日志。

Toast 宿主句柄放在线程本地：

```rust
thread_local! {
    // ToastHostState 内部是 Rc，不是 Send；MailState 保持 Send 供 ViewSession 使用。
    static TOASTS: RefCell<Option<ToastHostState<MailMsg>>> = const { RefCell::new(None) };
}

pub fn toast_host() -> ToastHostState<MailMsg> {
    TOASTS.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}
```

`reset_toasts()` 在当前线程把句柄置空，下一次 `toast_host()` 创建新队列；真实窗口测试在创建会话前调用它，避免前一个用例的 Toast 串进来。真实的 `ViewHost` 页面不必这样绕：`ViewHost` 不要求状态是 `Send`，页面可以直接持有 `ToastHostState`；样例为了同时作为 `ViewSession` 的状态，把不可发送的句柄留在 UI 线程本地，页面状态只保留可发送的字段。Toast 的队列、动作、关闭与计时规则见 [Toast 宿主与队列](../design/liyunian-gelv/toast.md)。

### 虚拟列表：只实现看得见的行

中栏是整份样例的主菜：

```rust
let folder = state.folder;
let selected = state.selected;
let unread = state.unread.clone();
let list_state = state.list.clone();
let list = VirtualList::<u32, MailMsg>::new(mail_count(folder), move |index| {
    u32::try_from(index).unwrap_or(u32::MAX)
})
.item(move |index| {
    let record = mail_record(folder, index);
    let is_unread = unread.contains(&folder.mail_key(index));
    let mut row = ListRow::new(record.subject)
        .description(format!("{} · {}", record.sender, record.preview))
        .meta(record.time)
        .selected(selected == Some(index))
        .fixed_height(tokens::SPACE_10)
        .on_press(MailMsg::Select(index));
    if is_unread {
        row = row.trailing(Badge::accent("未读"));
    }
    row.into()
})
.state(list_state)
.selected_key(selected.map(|index| u32::try_from(index).unwrap_or(u32::MAX)))
.item_height(VirtualItemHeight::Estimated(tokens::SPACE_10))
.overscan(4)
.width(SizeRule::fill(FillWeight::ONE))
.height(SizeRule::fill(FillWeight::ONE));
```

逐段看：

- `new(mail_count(folder), key_at)` 只拿逻辑项总数和一个取稳定 key 的闭包。`key_at` 只对被实现的索引调用，不会为 10,000 项扫一遍。样例的数据不可变、同一文件夹内索引与邮件一一对应，所以 key 直接用索引转换成的 `u32`；真实数据会插入、删除或重排时，key 应取数据记录自己的持久 id。
- `item(build)` 在某个索引真正被实现时调用一次，返回该行的元素。行用 `ListRow`：标题取主题，`description` 放发件人与摘要，`meta` 放时间，`selected` 跟父层选中，`fixed_height(tokens::SPACE_10)` 把行高固定为 96dp，`on_press` 发出 `MailMsg::Select(index)`，未读时 `trailing` 加一个 `Badge::accent("未读")`。闭包是 `move` 的，它捕获的是进入闭包前克隆好的 `folder`、`selected`、`unread` 与 `list_state`；视图函数里不能把这些值借给一个之后才执行的闭包。
- `item_height(VirtualItemHeight::Estimated(tokens::SPACE_10))` 与行自己的固定高度都是 96dp。估计值与实测值一致，第一帧之后不需要修正总高度，也不会出现滚动位置被高度回填推一下的情况。`overscan(4)` 让视口上下各多实现几项，滚动时不至于一进入新行就空白。
- `state(list_state)` 把父层持有的 `VirtualListState` 克隆进组件；偏移、实现窗口、活动 key 都随句柄跨重建保留。切文件夹时更新函数把滚动位置归零、`selected_key` 清空，下一次视图重建就回到顶部且无选中。
- `selected_key(...)` 把业务选中传给列表：它用于 roving 的初始落点与集合语义的选中索引。点击或键盘打开一行后，该行成为活动项并持有焦点，因此作为固定实现项保留；测试滚出几百 dp 后仍能按名称找到选中的行，且它的 `selected` 仍为 true。
- 列表本身是一个 `FocusScope`（默认 `Role::List`），只占一个 Tab 停靠点。方向键、`Home`、`End`、`PageUp`、`PageDown` 移动活动项并做最小必要滚入，不发出页面消息；`Enter`、`Space` 或指针点击才激活行自己的 `on_press`。语义上，容器给出 `Collection::container(10_000)`，每个被实现的行给出 `Collection::item(10_000, 索引)`，总数是逻辑项数，未实现项不建节点但计数不丢。虚拟化的职责、实现窗口、焦点保持与语义在 [滚动与虚拟化](../design/liyunian-gelv/scrolling.md) 与 [无障碍契约](../design/liyunian-gelv/accessibility.md) 中定义。

### 阅读栏与菜单：打开状态归父层

右栏在 `state.selected_mail()` 有值时显示选中邮件：标题行旁按未读状态挂 `Badge::accent("未读")`，下面依次是发件人、时间、`Divider`、正文，以及“回复”按钮和“更多操作”菜单；没有选中时只显示“从中间列表选择一封邮件”的提示。回复与菜单只在有选中邮件时挂载，更新函数也只在有选中时记录动作或弹 Toast。

“更多操作”的触发器把打开请求发给页面：

```rust
let more_trigger = Button::secondary("更多操作").on_press(MailMsg::MenuOpen(true));
let more_menu = Menu::<MailAction, MailMsg>::new(more_trigger)
    .open(state.menu_open)
    .items([
        MenuEntry::item(MenuItem::new(MailAction::MarkUnread, "标为未读")),
        MenuEntry::item(MenuItem::new(MailAction::Archive, "归档")),
        MenuEntry::separator(),
        MenuEntry::item(MenuItem::new(MailAction::Delete, "删除")),
    ])
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::End,
    ))
    .on_select(MailMsg::MenuSelected)
    .on_open_change(MailMsg::MenuOpen)
    .on_dismiss(MailMsg::MenuDismiss);
```

“是否打开”是父层的 `menu_open`，菜单自己不改它：触发器发 `MenuOpen(true)`；菜单在选中时发 `on_select(action)`；Esc、外部点击或父层关闭走运行时唯一的关闭协议，设置过 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`。`update` 在 `MenuSelected` 里把 `menu_open` 置假，也处理 `MenuDismiss`；因此选中后菜单立即合上，关闭原因（如 `Escape`）也进日志。`Menu` 把面板放在自己的焦点作用域里，打开后焦点进入首个可用项，方向键移动、Enter 选择、Esc 关闭；关闭后运行时把焦点还给打开它的触发器。禁用项会被跳过，分隔条不可聚焦；危险动作“删除”放在最后并带分隔条。浮层的层级、锚定、关闭原因与焦点规则见 [浮层、锚定与层级](../design/liyunian-gelv/overlays.md)，列表选择与 Menu 的边界见 [列表选择](../design/liyunian-gelv/listbox.md)。

Toast 由更新函数投递、由视图底部的宿主订阅：

```rust
// 回复：信息 Toast，不可手动关闭
let toast = Toast::info(format!("已打开回复：{}", record.subject)).dismissible(false);
toast.validate().expect("样例回复 Toast 必须通过组件校验");
toast_host().push(toast);

// 删除：危险语气，可关闭
let toast = Toast::danger("已删除邮件").dismissible(true);
toast.validate().expect("样例 Toast 必须通过组件校验");
toast_host().push(toast);
```

`Toast::validate()` 在投递前检查文案等必填约束，失败是开发者错误；`push` 只是把操作放进共享队列，宿主在下一次处理事件时把它变成可见条目，并按注入时钟计时。`ToastHost::new(toast_host()).on_remove(MailMsg::ToastRemoved)` 在条目结束（超时、动作、关闭）时把 `ToastId` 与 `ToastEndReason` 交回页面；样例只把它记进日志。Toast 不抢焦点；可交互的 Toast 按钮由运行时登记为窗口焦点目标，追加在普通焦点顺序末尾。规则见 [Toast 宿主与队列](../design/liyunian-gelv/toast.md)。

### 真实窗口测试怎样走完这条链路

[tests/mail.rs](../../gelv/samples/tests/mail.rs) 只有一个真实窗口会话，主题用仓库 Light，有效缩放 `UiScale::ONE`，减少动态效果 `Reduced`，时钟是可手动推进的 `ManualClock`。测试按顺序做这些事：

1. **初始语义与集合。** 三个文件夹是 `ListItem`；虚拟列表的语义容器是 `List`，集合为 `Collection::container(10_000)`；`session.state().list.item_count()` 为 10,000；首帧实现范围从 0 开始、长度小于 60，没有固定项；语义树里的 `ListItem` 数量恰好是侧栏 3 个加实现窗口，远小于 10,000。阅读栏显示未选中提示。
2. **三栏几何。** 文件夹“收件箱”行的中心 x 小于邮件列表第 0 行的中心 x，说明列表列在侧栏右侧；侧栏标题的 x 也在列表行左侧。这里用语义 `PixelBounds` 在 1.0 缩放下直接比较。
3. **指针选中。** 取第 1 封邮件行的语义 bounds 中心点击，断言 `selected == Some(1)`、未读数 10,000 变 9,999、`list.selected_key() == Some(1)`、日志末项 `select:1`；新语义快照里该行 `selected == true`，阅读栏出现该主题。
4. **键盘 roving。** 点击后焦点在该行，按 `down` 再按 `enter` 选中第 2 封，未读数 9,998，日志含 `select:2`。
5. **滚轮滚动。** 在首行中心滚 300dp，列表偏移增加超过 100dp；实现范围仍小于 60，语义 `ListItem` 仍少于 60；滚动前选中的第 2 封仍在实现窗口里，语义 `selected == true`，状态里的选中不变。
6. **10k 两端跳转。** `End` 把活动项移到键 9,999，实现窗口贴着底部（结尾为 10,000、起点大于 9,000、长度小于 60），末项语义集合为 `Collection::item(10_000, 9_999)`；此时 `ListItem` 数量等于 3 加实现窗口加固定项。`Enter` 打开末项，选中 9,999，未读 9,997，日志含 `select:9999`，阅读栏显示末项主题。`Home` 把活动项移回 0，实现窗口从 0 开始、偏移归零；`Enter` 打开首项，未读 9,996。再按两次 `down` 与 `enter` 回到第 2 封，因为第 2 封此前已读，未读数保持 9,996。
7. **键盘打开菜单。** 滚轮回顶后，此时焦点在列表活动行，按两次 `Tab` 经过“回复”到“更多操作”，`Enter` 打开菜单：`menu_open` 为真，日志含 `menu:open`，几何的 `overlays()` 出现以 `root/` 开头的宿主条目。`down` 从“标为未读”移到“归档”，`Enter` 选择：`menu_open` 为假，日志含 `menu:archive:2`，几何出现 `toast-item:1`。
8. **焦点归还与 Esc。** 选择后焦点已回到“更多操作”触发器，直接再按 `Enter` 能重新打开菜单；按 `escape` 关闭，`menu_open` 为假，日志含 `menu:dismiss:escape`。
9. **切换文件夹。** 点击侧栏“归档”：`folder == Archive`、`selected == None`、日志含 `folder:归档`；列表语义容器变为 `Collection::container(24)`，实现项少于 24；点击归档第 0 封后选中 0、未读 23，阅读栏显示该主题。归档成功 Toast 没有动作且不可关闭，不是焦点目标，所以焦点顺序里没有多出 Toast 按钮；推进 20ms 时钟后它仍在栈里（`ManualClock` 不推进超时）。

这份测试只用公开的会话接口：文本用 `Snapshot` 的 `Role`、`name`、`states`、`collection`、`bounds` 查找节点；几何用 `ViewGeometry::overlays()` 看浮层与 Toast 条目；输入用 `InputScript` 的 `click`、`scroll`、`key`；状态和日志从 `session.state()` 读回。它覆盖收件箱的点击、键盘、滚轮、两端跳转、菜单与归档切换；Sent 文件夹的切换和三个文件夹的视图静态校验在模块内的 CPU 测试里。CPU 测试还断言 10,000 封邮件主题互不重复、越界 `Select` 被忽略且不记日志、切文件夹重置选中与滚动、回复与菜单动作只在有选中时生效、Toast 移除日志格式正确。

### 值得借鉴的模式与边界

- **一个 Tab 停靠点加 roving。** 10,000 行不需要 10,000 个 Tab 停靠点；列表作为一个焦点作用域，方向键移动活动项，Enter/Space 激活活动行的 `on_press`。这个模式对消息列表、搜索结果、目录树都成立。
- **项目高度先对齐。** 行固定 96dp、估计也写 96dp，避免估计与实测不一致带来的高度修正。真实列表如果行高可变，就用 `Estimated` 让实测回填，并接受一次修正；不要手写每行不同的假设。
- **句柄跨重建保留。** `VirtualListState` 放在页面状态，每次视图克隆给组件；`selected_key` 从业务选中投影，切换文件夹时由更新函数清理。列表自己不知道“文件夹”是什么，页面也不自己算哪些行在屏幕内。
- **样例有意保持薄。** 归档与删除只记日志并弹 Toast，不从列表数据中移除；已发送、归档、收件箱的数据是运行时生成或静态数量，没有存储、网络与邮件协议。真实页面需要把数据来源换成仓库或网络层，在异步结果回来后同时更新列表数据、未读数、选中项与滚动位置；列表 key 也应改成数据记录的持久 id，而不是索引。样例中的 `log` 是测试与演示的读回通道，不是产品日志。
- **边界。** `VirtualListState` 是 `Send`，但惰性 key 闭包按线程登记，页面在 UI 线程配置与解析；虚拟列表只支持纵向；项需要自身有可交互或可聚焦的根（如带 `on_press` 的 `ListRow`）才能成为活动焦点落点。这些规则在 [滚动与虚拟化](../design/liyunian-gelv/scrolling.md) 中说明。

## 工作区样例：用 Adaptive 在三套完整布局间切换

[workspace.rs](../../gelv/samples/src/samples/workspace.rs) 展示一个工作台：左边导航（收件箱、提醒、待办），中间当前面板，宽屏时右边是选中邮件的详情。窄窗口如果硬塞三栏，每一栏都只剩一条缝；样例用 `Adaptive` 在 Compact、Medium、Expanded 三套完整方案之间选一套，只挂载选中的那一套。

### 三个方案与断点

入口函数分成两个：

```rust
/// 把自适应工作区放进一个填满视口的画布根。
pub fn view(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    Element::from(
        VStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(workspace_adaptive(state)),
    )
}

/// 未包裹的自适应节点（三段方案齐全，默认宽高 Fill(1)）。
pub fn workspace_adaptive(state: &WorkspaceState) -> Adaptive<WorkspaceMsg> {
    Adaptive::new()
        .compact(compact_plan(state))
        .medium(medium_plan(state))
        .expanded(expanded_plan(state))
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
}
```

`Adaptive` 看的是自己所在容器给它的可用内联宽度，不是窗口宽度；断点来自主题 token，初值是小于 640dp 为 Compact、640dp 到 1024dp 之间为 Medium、大于等于 1024dp 为 Expanded（边界 640 进 Medium，1024 进 Expanded）。三个方案都必须提供，否则静态校验报错；运行时只挂载选中的方案，未选方案不测量、不命中、不绑定句柄、不进语义树。`workspace_adaptive` 把未包裹的节点单独公开，测试与嵌入方可以直接校验三套方案；`view` 只是把它放进填满视口的根。规则与断点 token 见 [布局与响应式](../design/liyunian-gelv/layout-responsive.md) 与 [主题与度量](../design/liyunian-gelv/theme-metrics.md)。

Compact 方案是单栏，顶部用 `Tabs` 切三个面板：

```rust
fn compact_plan(state: &WorkspaceState) -> Element<WorkspaceMsg> {
    let tabs = Tabs::new(
        state.panel,
        WorkspacePanel::ALL.map(|panel| {
            TabItem::new(panel, panel.label())
                .icon(panel.icon())
                .panel(panel_content(state, panel))
        }),
    )
    .label("工作区面板")
    .size(ControlSize::Sm)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE))
    .on_change(WorkspaceMsg::Panel);
    tabs.into()
}
```

标签栏的标签带图标，面板内容按当前选中的 `state.panel` 出现在对应标签下。`Tabs` 只挂载选中的标签面板，所以单栏时不会同时挂三个面板，也不会挂导航栏与详情栏。标签栏是一个 roving 焦点作用域，左右方向键与 Home/End 移动并自动激活，跳过禁用标签；这里没有禁用标签。`Tabs` 的语义是 `TabList` 与 `Tab`，当前标签 `selected` 为真。

Medium 方案是两栏：左侧导航加右侧当前面板，用 `SplitPane` 横切；没有详情栏。Expanded 方案把两个 `SplitPane` 嵌套：外层切“导航 | 其余”，内层切“当前面板 | 详情”，外层与 Medium 复用同一个 `sidebar_split` 句柄，内层用 `detail_split`。外层与内层的细节如下：

```rust
let detail = SplitPane::new(SplitDirection::Horizontal, state.detail_split.clone())
    .first(panel_content(state, state.panel))
    .second(detail_pane(state))
    .min_first(tokens::SPACE_10)
    .min_second(tokens::SPACE_10)
    .divider_name("调整详情栏宽度")
    .on_resize(WorkspaceMsg::Resize)
    .on_reset(WorkspaceMsg::Reset)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE));
Element::from(
    SplitPane::new(SplitDirection::Horizontal, state.sidebar_split.clone())
        .first(sidebar(state))
        .second(detail)
        .min_first(tokens::SPACE_9)
        .min_second(tokens::SPACE_10)
        .divider_name("调整导航栏宽度")
        .on_resize(WorkspaceMsg::Resize)
        .on_reset(WorkspaceMsg::Reset)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE)),
)
```

`SplitState` 是父层持有的共享句柄，`SplitPane` 拿到的是克隆。初始比例由 `SplitRatio::percent(22)` 与 `SplitRatio::percent(58)` 给出；分隔条可拖拽、可聚焦后用方向键调整、双击复位，并受两个最小尺寸约束；调整后的实际比例写进共享 `SplitState`，回调只负责告诉页面“调整发生了”。分隔条有自己的可访问名称，`divider_name("调整导航栏宽度")` 让语义树里的 `Separator` 能按名称找到；没有名字的分隔条对读屏用户只是“一条分隔线”。拖拽时指针捕获归分隔条，拖出分隔条仍在同一次拖拽里追踪。`SplitPane` 的契约见 [布局与响应式](../design/liyunian-gelv/layout-responsive.md)，焦点与键盘约定见 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)。

### 状态与消息

`WorkspaceState` 保存当前面板、选中邮件索引、当前邮件是否完成、两个分隔句柄、收件箱滚动句柄与事件日志：

```rust
pub struct WorkspaceState {
    pub panel: WorkspacePanel,
    pub selected_mail: usize,
    pub done: bool,
    pub sidebar_split: SplitState,
    pub detail_split: SplitState,
    pub inbox_scroll: ScrollState,
    pub log: Vec<WorkspaceEvent>,
}
```

邮件、提醒与待办是静态数组；`WorkspacePanel` 是收件箱、提醒、待办的闭集，每个面板提供标签、导航图标与副标题。`update` 的分支都很薄：切换面板写 `panel` 并记日志；`SelectMail(index)` 检查索引，有效时改选中并把完成标记复位、记录事件，越界忽略；`ToggleDone` 翻转标志；回复、转发、刷新、新建待办只记日志；`Resize` 只记日志，因为新的比例已经在共享 `SplitState` 里；`Reset` 同时复位两个 `SplitState` 并记日志。

```rust
WorkspaceMsg::SelectMail(index) => {
    if index < MAILS.len() {
        state.selected_mail = index;
        state.done = false;
        state.log.push(WorkspaceEvent::SelectMail(index));
    }
}
WorkspaceMsg::Reset => {
    state.sidebar_split.reset();
    state.detail_split.reset();
    state.log.push(WorkspaceEvent::Reset);
}
```

句柄变更与业务状态的分工很清楚：拖拽分隔条时，`SplitPane` 在指针事件里直接写共享 `SplitState`，不依赖页面先处理一条消息；事件节流后发 `on_resize`，页面只记录。视图每次重建把同一个 `SplitState` 克隆再传给外层与内层 `SplitPane`，拖拽后的比例、容器 resize 时的尺寸锚点都不会因重建丢失。重置时直接调用句柄的 `reset()`，下一次重建两个窗格回到初始比例。

`ListRow` 的语义差异值得注意：导航行与邮件行带 `on_press`，语义是 `ListItem`，名称取标题、带 `selected`；提醒与待办的静态行没有 `on_press`，是静态 `Frame`，它们的标题是普通 `Text` 节点，没有 `ListItem` 角色，也不进焦点顺序。`Tabs` 是 `TabList` 与 `Tab`；`SplitPane` 分隔条是 `Separator`，名称来自 `divider_name`；`Button` 与 `IconButton` 都是 `Button`；`Badge` 文案与 `Text::title` 都是 `Text` 角色（`Text::heading` 才是 `Heading`）。写测试找节点时要按组件的角色约定来，而不是按视觉上“看起来像标题”。

### 真实窗口测试：三档各用一个会话

三个测试文件各开一个真实窗口，覆盖一个档位：

**[tests/workspace.rs](../../gelv/samples/tests/workspace.rs)** 用 Light 主题与有效缩放 1.0。窗口逻辑视口 1280×800，系统缩放 125% 时布局可用宽度是 1,600dp，落在 Expanded。测试核对：

- 语义树根是 `window`；导航里“收件箱”`ListItem` `selected == true`、“提醒”`selected == false`、“待办”存在；两条 `Separator` 的名称分别是“调整导航栏宽度”与“调整详情栏宽度”；主内容标题与详情标题都是 `Text`。
- 三栏横向顺序满足“导航行在导航分隔条左侧、导航分隔条在主标题左侧、主标题在详情分隔条左侧、详情分隔条在详情标题左侧”，详情标题的 x 大于 700dp；邮件行标题的 `ListItem` 与详情标题的 `Text` 各一个。
- “回复”按钮内取样像素（避开文字与圆角）与主题 `ACCENT_DEFAULT` 的 RGB 差值不超过 3，按钮高度在 20 到 40 物理像素之间；这是对真实绘制颜色的检查，不只查元素树。
- 点击导航“提醒”：`panel == Reminders`、日志多一条 `Panel(Reminders)`、画面与初始截图有差异、提醒面板出现“团队站会”“周报截止”、邮件列表行不再存在、导航“提醒”变选中。
- 点击导航“待办”：出现“今日待办”“复核组件守卫”与“新建待办”“搜索待办”按钮；点击“新建待办”记录 `NewTodo`，点击“搜索待办”记录 `Refresh`。
- 回“收件箱”并点击“发布检查清单”邮件行：`selected_mail == 2`、日志末项 `SelectMail(2)`、画面变化、详情出现该主题且该行选中；点击“回复”记录 `Reply`；点击“标记完成”后 `done == true`、日志末项 `ToggleDone`、出现“已完成”徽标、按钮名从“标记完成”变成“取消完成”且旧名称消失。
- 在首封邮件行中心滚 200dp：`inbox_scroll.offset().y > 0`，收件箱画面与滚动前有差异。
- 最后跑四主题乘四缩放（1.0、1.25、1.5、2.0）的纯 CPU 校验：每个 profile 与缩放下 `workspace::view`、`workspace_adaptive`、三个面板的视图都通过 `validate()`。

**[workspace_scale.rs](../../gelv/samples/tests/workspace_scale.rs)** 用 Dark 主题与有效缩放 2.0。有效宽度变成 800dp，落在 Medium。它核对 `geometry.ui_scale() == 2.0`，导航在内容左侧，主标题的物理 x 在 340 到 560 之间，导航分隔条的物理 x 在 300 到 420 之间（约等于 22% 乘 800dp 再乘 2 的物理换算）；没有详情分隔条，也没有回复、转发按钮。它点击“待办”导航时把语义 bounds 的物理中心除以 2 得到 dp 坐标，断言面板切换、日志、画面变化；“新建待办”按钮高度约 56 物理像素（28dp 的 Sm 控件乘 2），按钮表面取样与 Dark 的 `ACCENT_DEFAULT` 差值不超过 3，点击后日志末项为 `NewTodo`。截图宽度为 1600 物理像素。

**[workspace_compact.rs](../../gelv/samples/tests/workspace_compact.rs)** 用 Light 主题与有效缩放 3.0。有效宽度约 533dp，落在 Compact。它断言没有导航 `ListItem`、没有两条分隔条、没有回复与转发按钮；存在 `TabList`“工作区面板”、`Tab`“收件箱”`selected == true`、“提醒”`selected == false`与“待办”；当前只挂载收件箱面板，内容标题“收件箱”与邮件行都在，标签条在内容标题上方。点击“提醒”标签后 `panel == Reminders`、日志多一条 `Panel(Reminders)`、画面变化、标签选中状态互换、“团队站会”出现而邮件行消失（只挂选中标签面板）。点击“待办”标签后出现“今日待办”与两个按钮；由于 3.0 缩放把这个固定逻辑视口压到只有约 333dp 高，待办卡片底部的动作行溢出到视口外，语义节点存在但没有可见 bounds，所以测试不点击它，而是点击面板头的“刷新”按钮，断言日志末项为 `Refresh` 且仍选中待办标签。

为什么用 3.0 进入 Compact？真实会话的窗口逻辑视口固定 1280×800；在系统缩放 125% 的机器上，有效缩放 1.0 到 2.0 给可用宽度 1600dp 到 800dp，只会落在 Expanded 或 Medium；Compact 需要更窄的宽度。`UiScale::new` 只拒绝非正值和非有限值，3.0 是测试用来把可用宽度压到约 533dp 的有效缩放，布局、命中、绘制和语义仍走真实运行时，因此 Compact 分支与“只挂选中面板”的规则被真实窗口验证。测试里的物理像素与 dp 换算同样是“语义 bounds 是物理像素、脚本坐标是 dp”。

### 值得借鉴的模式与边界

- **完整方案，不是零散断点。** 三个方案都是完整合法的布局树，由 `Adaptive` 按容器可用宽度选一个；不要把“窗口够宽就多显示一栏”的 if 散落在页面各处。断点来自主题 token，换了主题断点也跟着变。具体页面的三栏或两栏内容属于页面，不藏进基座原语。
- **只挂选中方案。** 未选方案不绑定句柄、不参与语义，测试可以直接断言某些节点“不存在”来确认这一点。共享句柄在方案切换后仍指向同一份状态：从 Expanded 缩到 Medium 再回来，`sidebar_split` 的比例、`inbox_scroll` 的偏移和选中邮件都还在。
- **状态句柄由父层持有。** `SplitState` 与 `ScrollState` 放在页面状态，视图克隆进组件；`on_resize` 不是修改比例的唯一入口，它只是变更通知。只有把句柄当作“状态的拥有者”，拖拽、容器 resize 与重建才不会互相打架。
- **边界。** 样例是静态数据：邮件、提醒、待办都是演示文本，没有存储、网络或真实协议；`done` 只描述当前选中的一封邮件，切换邮件时复位，真实页面若按邮件保存完成状态，应把标记放进每封邮件的数据或按 key 保存。样例的 `IconName` 取闭集图标里语义接近的 `Search`、`Info`、`Check`、`Warning`、`Success`、`Plus`。真实窗口只覆盖 Light@1.0（Expanded）、Dark@2.0（Medium）、Light@3.0（Compact）；四主题乘四缩放的组合由纯 CPU 的 `validate()` 与陈列室的四主题乘四缩放矩阵承担，不在样例里为 16 个组合各开一次窗口。样式与对比度规则见 [颜色、表面与状态层](../design/liyunian-gelv/color-surfaces.md)，通用组件规格见 [内核组件](../design/liyunian-gelv/kernel-components.md)。

## 表单样例：校验、保存生命周期与 Toast

[form.rs](../../gelv/samples/src/samples/form.rs) 是一张偏好设置页。页面让用户改显示名称、备注、摘要频率、提醒方式、通知开关与提示音，然后点“保存”。它要处理的事情比布局多：首次错误什么时候出现、修改字段后错误怎样消失、保存中怎样阻止重复提交、异步失败怎么反馈、成功后怎样撤销、恢复默认时保留哪些计数。视图函数在样例里叫 `form_page`，不叫 `view`。

### 界面与字段装配

根是 `Surface::raised`，宽高填满，内边距 `tokens::SPACE_6`；内部 `VStack` 组间距 `SPACE_4`，从上到下是标题、说明、显示名称 `TextField`、备注 `TextArea`、摘要频率 `Select`、提醒方式 `RadioGroup`、通知偏好 `Surface::flat`（`Switch`“新邮件通知”与 `Checkbox`“播放提示音”）、操作行 `HStack`（`Spacer`、“恢复默认”`Button::secondary`、“保存”`Button::primary`）与 `ToastHost`。操作行的两个按钮靠右，保存按钮的 `loading` 与 `disabled` 都取 `state.saving`；所有字段的 `disabled` 也取它。

文本字段把父层句柄直接绑定给组件：

```rust
let disabled = state.saving;
let name_field = TextField::new("显示名称", state.name.clone())
    .description(format!("必填；最多 {NAME_MAX_CHARS} 个字符"))
    .error(state.name_error.clone())
    .placeholder("例如：理与念")
    .required(true)
    .disabled(disabled)
    .size(ControlSize::Md)
    .show_label(true)
    .on_change(Msg::NameChanged);
```

`TextField::new(标签, 句柄)` 的标签既是可见标题也是可访问名称来源；`description` 挂到描述关系，`error` 非空时字段进入 invalid 并用错误消息取代描述；`required(true)` 进入必填语义；`disabled` 时不接收焦点与编辑、不激活。`on_change` 不带文本载荷：运行时已经把提交后的文字写进 `state.name` 这份共享句柄，更新函数只需要读 `state.name.text()` 重新校验。`TextArea` 的备注字段同理，只是它把行高设成 `TextAreaHeight::auto_grow(2, 5)`，让备注在 2 到 5 行之间随内容增长。

Select 的值与打开状态都由父层持有：

```rust
let digest_select = Select::new(
    "摘要频率",
    state.digest,
    [
        SelectOption::new(Digest::Immediately, "立即发送"),
        SelectOption::new(Digest::Daily, "每日汇总"),
        SelectOption::new(Digest::Weekly, "每周汇总"),
    ],
)
.placeholder("请选择摘要频率")
.description("选择摘要的发送节奏")
.error(state.digest_error.clone())
.required(true)
.disabled(disabled)
.size(ControlSize::Md)
.show_label(true)
.open(state.digest_open)
.on_change(Msg::DigestChanged)
.on_open_change(Msg::DigestOpenChanged);
```

`Select::new(标签, 当前值, 选项)` 的当前值是 `Option<Digest>`，没选时显示 `placeholder`。触发控件在关闭状态被 Enter、Space 或点击激活时，经 `on_open_change(true)` 请求打开；打开后方向键移动活动项、Enter 或点击提交、Esc 或外部点击关闭。这里有一个“单次激活只发一条页面消息”的取舍：选中的值如果与当前值不同，组件只发 `on_change(新值)`，页面必须在自己的 `update` 里同时把 `open` 置为 `false`；否则列表会保持打开。选中当前同值、或没有设置 `on_change` 时，组件才发 `on_open_change(false)`。表单的更新函数正是这样写：

```rust
Msg::DigestChanged(digest) => {
    state.digest = Some(digest);
    state.digest_error = None;
    state.digest_open = false;
}
Msg::DigestOpenChanged(open) => state.digest_open = open,
```

`RadioGroup` 的 `Plan` 值、`Switch` 与 `Checkbox` 的受控布尔值都从 `FormState` 投影到属性，回调把新值送回消息。RadioGroup 用垂直方向与必填属性；Switch 与 Checkbox 的 `checked` 控制外观，`disabled` 在保存中一并禁用。组件如何从属性映射语义状态、错误关系和焦点，见 [字段框架](../design/liyunian-gelv/field-framework.md) 与 [单选组](../design/liyunian-gelv/radio-group.md)。

### 状态、校验与保存生命周期

`FormState` 保存两个文本句柄（`name` 单行、`notes` 多行）、`digest` 与 `digest_open`、`plan`、`notifications`、`sound`、`saving`、三个字段错误、成功保存次数 `submitted`、最近 Toast 结束记录 `last_toast_end`，以及一个私有的保存前快照 `backup`。默认状态是：名称为空、备注为空、摘要频率未选、提醒方式为“全部通知”、新邮件通知开、提示音关、无错误、未保存。`Digest` 与 `Plan` 是为了让 Select 与 RadioGroup 有可比较的闭集值类型；对应的校验函数是公开的：

```rust
pub fn validate_name(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(NAME_REQUIRED.to_owned());
    }
    if trimmed.chars().count() > NAME_MAX_CHARS {
        return Some(format!("显示名称最多 {NAME_MAX_CHARS} 个字符"));
    }
    None
}

pub fn validate_notes(text: &str) -> Option<String> {
    if text.chars().count() > NOTES_MAX_CHARS {
        Some(format!("备注最多 {NOTES_MAX_CHARS} 个字符"))
    } else {
        None
    }
}

pub fn validate_digest(digest: Option<Digest>) -> Option<String> {
    if digest.is_some() {
        None
    } else {
        Some(DIGEST_REQUIRED.to_owned())
    }
}
```

名称先 `trim()` 再判断：全是空白也算空；非空后按 `chars().count()` 计到 32 个字符。备注最多 120 个字符，空备注合法；摘要频率必须已选。这里的字符数是 Unicode 标量值个数，不是字素簇数；样例用它演示边界，真实产品若要求“用户感知的一个字”，需要改用字素计数并在设计上说明。

校验的时机有两段。**首次错误只在点“保存”时产生**；用户还在输入时字段不会提前变红。一旦某个字段已经有错误，之后每次修改对应字段都会即时重校验：名称与备注的 `Changed` 分支只在 `*_error.is_some()` 时调用校验函数，摘要频率一旦选择就清除错误。这样“第一次填表”不被报错打断，“改错”又能立刻看到错误消失。更新函数里的保存分支把三处校验一次跑完：

```rust
Msg::Save => {
    if state.saving {
        return; // 保存中不重复提交（按钮也 loading/disabled）。
    }
    let name_error = validate_name(&state.name.text());
    let notes_error = validate_notes(&state.notes.text());
    let digest_error = validate_digest(state.digest);
    state.name_error.clone_from(&name_error);
    state.notes_error.clone_from(&notes_error);
    state.digest_error.clone_from(&digest_error);
    if name_error.is_some() || notes_error.is_some() || digest_error.is_some() {
        toast_state().push(Toast::danger(INVALID_TOAST).dismissible(true));
        return;
    }
    // 校验通过：先记保存前快照（撤销时恢复未规范化值），进入保存并规范化名称。
    state.backup = Some(SavedValues {
        name: state.name.text(),
        notes: state.notes.text(),
        digest: state.digest,
        plan: state.plan,
        notifications: state.notifications,
        sound: state.sound,
    });
    state.saving = true;
    let trimmed = state.name.text().trim().to_owned();
    if trimmed != state.name.text() {
        state.name.set_text(trimmed);
    }
}
```

这里每一步都有原因。`saving` 时直接返回，是更新函数自己的防重入；同时页面把全部字段和按钮 `disabled`、把保存按钮 `loading`，键盘和指针都激活不了第二次。校验失败写回三处错误并弹一条危险 Toast“请检查表单中的错误”，不进入加载、不增加成功次数。校验通过后，先把**未规范化**的名称与所有当前值存进备份，再把名称去首尾空白写回句柄；备份留在页面里，不暴露给外部直接构造，只有走完 `Save` 才能建立，防止绕过保存直接篡改撤销点。名称规范化通过 `TextInputState::set_text` 写回，这个调用会清空该句柄的撤销历史并把光标放在末尾，且不会发 `on_change`；程序化写入不应当被当作用户编辑。

保存的结果不由 `Save` 自己产生。样例把异步生命周期写成两条独立消息：`Msg::Saved` 结束加载、把 `submitted` 加一、投递带“撤销”动作的成功 Toast；`Msg::SaveFailed` 结束加载、投递危险 Toast、不增加计数；两者都只在 `saving` 为真时生效。真实应用在 `update` 里克隆 `MessageSender` 启动任务，完成或失败时用 `send` 把这两条消息之一投回同一队列；样例不引入线程、定时器或网络，页面与测试直接投递这两条消息来走完整分支。两条结果分支都检查 `saving`，避免过期的完成消息把已经重置的页面改成保存成功。

“撤销”动作是成功 Toast 上的按钮消息 `Msg::Undo`。更新函数取出备份，依次恢复名称、备注、摘要频率、提醒方式、两个开关与打开状态，清掉错误与加载态，然后把备份置空；它会恢复未去空白的名称，使“撤销”真的能撤销规范化这一步，但不会改 `submitted`。成功后只给一次备份：第二次保存会重新覆盖快照，恢复默认也会清空备份。`Msg::Reset` 把名称、备注清空，摘要频率设为未选、提醒方式设回“全部通知”、开关恢复默认、清掉错误与加载、清空备份，但保留成功保存次数和最近 Toast 结束记录。`Msg::ToastRemoved(id, reason)` 只更新 `last_toast_end`，不参与业务状态。

Toast 宿主句柄同样放在线程本地，理由与 mail 样例一样：`ToastHostState` 基于 `Rc` 不是 `Send`，而 `FormState` 要作为 `ViewSession` 的状态；页面通过 `toast_state()` 取句柄，`ToastHost::new(toast_state()).on_remove(Msg::ToastRemoved)` 订阅移除回调。校验失败用危险 Toast、成功用带“撤销”的成功 Toast、失败用危险 Toast；成功 Toast 带动作后按宿主的带动作时长计时，无动作 Toast 用默认时长，悬停或焦点在 Toast 按钮上时暂停。Toast 的队列、动作消息与移除原因的顺序见 [Toast 宿主与队列](../design/liyunian-gelv/toast.md)，浮层的层与宿主管辖见 [浮层、锚定与层级](../design/liyunian-gelv/overlays.md)。

### 真实窗口测试：键盘输入、加载、动作与关闭

[tests/form.rs](../../gelv/samples/tests/form.rs) 里有两个测试。`form_state_machine_and_view_validate` 不开窗口，先把三个校验函数的边界（空、仅空白、恰好上限、超上限、空备注合法、未选摘要频率）跑一遍，再对默认视图 `validate()`；随后走校验失败、已有错误时即时重校验、备注超长后再改短、保存去空白与加载、保存中重复 `Save` 被忽略、`Saved` 计数、`Undo` 恢复保存前快照、`SaveFailed` 不计数、`Reset` 恢复默认并保留计数、`ToastRemoved` 记录最后原因，并在带错误视图、重置后视图上调用 `validate()`。

真实窗口测试 `form_page_real_window_input_validation_loading_submit_and_toast` 用一个会话走完：

1. 初始捕获无浮层，语义树有“偏好设置”“显示名称”“摘要频率”，没有名称错误文案；点击页面底部空白处激活窗口，状态不变。
2. 用 `session.sender().send(Msg::Save)` 触发校验失败：名称与摘要频率错误写进状态，状态树里出现两条错误文案，`saving` 为假、`submitted` 为 0。推进 150ms 让危险 Toast 进场，`toast-item:1` 出现；推进 3.8s 仍在；再推进 100ms 到四秒超时，再推进 150ms 让退场结束，Toast 从几何里消失，`last_toast_end` 为 `(1, Timeout)`。
3. 从无焦点按 `Tab` 七次到“显示名称”，逐字符键入 `l`、`i`、`y`、`u`、`n`、`i`、`a`、`n`，句柄文本为 `liyunian`，语义树里的名称错误消失；这是输入后立刻重校验的效果。
4. 用 `session.sender().send(Msg::DigestChanged(Digest::Daily))` 模拟页面收到摘要频率选择，`digest` 变为 `Some(Daily)`、`digest_open` 为假。样例的这条真实窗口路径把 Select 展开与列表选择留给组件测试；页面收到的仍是同一条 `DigestChanged` 消息，后续的关闭与错误清除走真实更新函数。
5. 从显示名称按 `Shift+Tab` 回到前一个停靠点“保存”，按 `Enter`：`saving` 为真、`submitted` 仍为 0、名称仍为 `liyunian`；保存按钮的语义节点 `busy` 为真。再投递一次 `Msg::Save` 被忽略，状态保持保存中且未计数。
6. 投递 `Msg::Saved`：加载结束、`submitted` 变 1；推进 150ms 后成功 Toast `toast-item:2` 出现，语义树里有“设置已保存”的实时公告文本。接着投递 `Msg::NotificationsChanged(false)` 把通知开关关掉；从 `toast-item:2` 的几何矩形推算动作按钮中心并点击“撤销”，通知开关恢复为保存前的 `true`、`submitted` 仍为 1；推进 150ms 后 Toast 移除，`last_toast_end` 为 `(2, ActionTriggered)`。
7. 第二次保存并投递 `Msg::Saved`：`submitted` 变 2、成功 Toast 为 `toast-item:3`；点 Toast 右上角关闭按钮，推进退场后 `toast-item:3` 消失，`last_toast_end` 为 `(3, Dismissed)`。
8. 再保存并投递 `Msg::SaveFailed`：加载结束、`submitted` 仍为 2，危险 Toast `toast-item:4` 出现。
9. 投递 `Msg::Reset`：字段值、错误与加载恢复默认，`submitted` 仍为 2，语义树仍可构建。

这条测试用 `advance_clock` 驱动 Toast 的进场、超时与退场，不等待真实时间；动作按钮的位置从浮层几何推算而不是写死全屏坐标。它也验证了语义状态与视觉状态一致：保存中按钮 `busy`、错误文案进入语义树、成功 Toast 文案作为实时公告存在、Toast 结束后几何条目消失。

### 值得借鉴的模式与边界

- **校验时机是产品行为。** 首次提交前不打扰，提交后对已出错字段实时复验；错误非空即 invalid，并用错误消息取代描述关系，字段的消息区预留高度，错误出现不把下方内容顶走。这些规则属于字段框架，表单页只负责把校验结果放进属性。
- **快照先于规范化。** 先记下用户输入的原值，再做去空白等规范化；撤销恢复的是用户可辨认的那份值。备份私有，只有保存流程能创建。
- **保存中由页面与控件双重防重。** `saving` 字段阻止更新函数重复进入，字段与按钮的 `disabled`、按钮的 `loading` 让输入路径也触达不到；加载不销毁焦点与尺寸，完成消息回来后再统一恢复。异步完成经消息回到状态，而不是回调里直接改控件。
- **反馈走 Toast，不占字段。** 校验失败、保存成功、保存失败分别用不同语气；成功 Toast 的动作“撤销”是可被键盘到达的按钮，动作先发消息，再以 `ActionTriggered` 结束并通知宿主。`last_toast_end` 只记录最近一次，不是历史。
- **边界。** 样例没有真实异步、存储或网络，`Saved`/`SaveFailed` 由页面或测试投递；Select 展开后的完整键盘/指针流程由组件测试覆盖，样例真实窗口测试通过 `DigestChanged` 走页面更新；字符上限按 `char` 计数；保存计数与 Toast 结束记录属于演示状态，真实页面应使用自己的领域状态与日志。Toast 句柄在真实 `ViewHost` 页面里可以放进页面状态，因为 `ViewHost` 不要求状态是 `Send`；样例放进线程本地只是为了同时满足 `ViewSession` 的状态约束。设计上的输入校验与错误关联见 [字段框架](../design/liyunian-gelv/field-framework.md)，文本输入的消息约定见 [文本输入与编辑](../design/liyunian-gelv/text-input.md)，表单的键盘路径见 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)。

## 确认删除样例：模态焦点、安全初始焦点与归还

[confirm.rs](../../gelv/samples/src/samples/confirm.rs) 只有一条记录，却把三种浮层放在同一张页面里：点“详情”打开 Popover，点“操作”打开 Menu，点“删除…”打开模态 Dialog。它要验证的是危险操作在键盘上也能安全完成：初始焦点不落在“删除”上，Dialog 打开时 Tab 不会跑到背景，Esc 或取消后焦点回到打开它的触发器，确认删除后有带“撤销”动作的危险 Toast。

### 界面结构与浮层声明

页面根是 `Surface::flat`，宽高填满，内边距 `SPACE_8`；内部 `VStack` 组间距 `SPACE_5`：标题“文件操作”、记录卡片（`Surface::raised`，`SPACE_2` 间距，标题取 `state.record_title()`，已删除时显示“已删除：季度报告.pdf”，否则显示“季度报告.pdf”，下面是文件元数据）、动作行 `HStack`（间距 `SPACE_2`，从左到右是“详情”“操作”“删除…”）、Dialog 与 `ToastHost`。动作行里**破坏性动作放最后**，“删除…”使用 `Button::danger`，左边两个是次要按钮。Dialog 与 ToastHost 虽然由运行时提升到浮层宿主区域，仍作为子节点声明在页面树里；它们的位置决定“谁拥有它”，不影响浮层的层叠与裁剪。

“详情”是 Popover：

```rust
let details_trigger = Button::secondary("详情").on_press(ConfirmMsg::PopoverOpen(true));
let details_popover = Popover::new(details_trigger)
    .open(state.popover_open)
    .content(
        VStack::<ConfirmMsg>::new()
            .gap(tokens::SPACE_3)
            .child(Text::body("季度报告.pdf"))
            .child(Text::caption("2026 年第三季度 · 2.4 MB").tone(TextTone::Secondary))
            .child(Text::caption("所有者：财务组").tone(TextTone::Secondary))
            .child(
                Button::secondary("关闭详情")
                    .on_press(ConfirmMsg::PopoverDismiss(DismissReason::CloseButton)),
            ),
    )
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .dismiss_on_outside_press(true)
    .focus_content(true)
    .on_open_change(ConfirmMsg::PopoverOpen)
    .on_dismiss(ConfirmMsg::PopoverDismiss);
```

Popover 的 `focus_content` 默认是 `false`；样例显式设为 `true`，打开时焦点进入内容里的“关闭详情”按钮，这样焦点在 Popover 内容内，Esc 才能走非模态浮层的关闭路径。它不建立焦点陷阱，Tab 可以照常移到别处；`dismiss_on_outside_press(true)` 允许点外部关闭；关闭请求带 `DismissReason` 回来，页面在 `PopoverDismiss` 里把 `popover_open` 置假并记录原因。内容里的按钮走 `PopoverDismiss(DismissReason::CloseButton)` 主动请求关闭。打开只由触发按钮的 `on_press` 发出；Popover 不改业务状态。

“操作”是 Menu，条目里有一个禁用项与一个分隔条，用来验证 roving 跳过它们：

```rust
let menu_trigger = Button::secondary("操作").on_press(ConfirmMsg::MenuOpen(true));
let actions_menu = Menu::<ConfirmAction, ConfirmMsg>::new(menu_trigger)
    .open(state.menu_open)
    .items([
        MenuEntry::item(MenuItem::new(ConfirmAction::Rename, "重命名")),
        MenuEntry::item(MenuItem::new(ConfirmAction::CopyLink, "复制链接").shortcut("Ctrl+C")),
        MenuEntry::item(MenuItem::new(ConfirmAction::Export, "导出").disabled(true)),
        MenuEntry::item(MenuItem::new(ConfirmAction::Archive, "归档")),
        MenuEntry::separator(),
        MenuEntry::item(MenuItem::new(ConfirmAction::SaveAs, "另存为")),
    ])
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .on_select(ConfirmMsg::MenuSelected)
    .on_open_change(ConfirmMsg::MenuOpen)
    .on_dismiss(ConfirmMsg::MenuDismiss);
```

Menu 的面板在 `Role::Menu` 的 roving `FocusScope` 里，打开时焦点进入面板，上下方向键移动活动项、Enter 或 Space 选择、Esc 关闭并归还焦点；禁用项“导出”不参与移动，分隔条不可聚焦。样例初始焦点在“重命名”，按两次下键依次经过“复制链接”并跳过禁用的“导出”落到“归档”。选择后组件发 `on_select(action)`，页面在自己的 `MenuSelected` 里关闭菜单并弹 Toast。

Dialog 的配置是安全确认的关键：

```rust
let delete_trigger = Button::danger("删除…").on_press(ConfirmMsg::OpenDialog);
let dialog = Dialog::new("删除「季度报告.pdf」？")
    .open(state.dialog_open)
    .size(DialogSize::Md)
    .description(if state.deleted {
        "记录已删除；可先撤销后再删除。"
    } else {
        "删除后无法恢复；可从通知中撤销一次。"
    })
    .dismiss_on_escape(true)
    .dismiss_on_outside_press(false)
    .show_close_button(false)
    .actions([
        Button::secondary("取消").on_press(ConfirmMsg::CancelDelete),
        Button::danger("删除").on_press(ConfirmMsg::ConfirmDelete),
    ])
    .on_open_change(ConfirmMsg::DialogOpen)
    .on_dismiss(ConfirmMsg::DialogDismiss);
```

这里没有从外部指定“初始焦点”的属性。模态初始焦点由运行时决定：进入内容里 lowering 顺序最靠前的启用可聚焦目标。Dialog 的内容顺序是标题行（显示关闭按钮时它在这行）、描述、可选的 body、actions；样例把 `show_close_button` 设为 `false`，标题与描述都不是可聚焦控件，于是首个可聚焦目标就是 actions 里的第一个按钮“取消”，而不是某个危险的默认动作。如果显示关闭按钮，它会排在 actions 前面，初始焦点就先落在“关闭”上；隐藏关闭按钮让安全动作成为初始焦点。动作行里“取消”在前、“删除”在后，确认按钮是危险变体。遮罩点击不关闭（`dismiss_on_outside_press(false)`），避免误点就把确认框关掉；Esc 仍可关闭（`dismiss_on_escape(true)`），并带 `DismissReason::Escape` 走 `on_dismiss`。取消与确认按钮的 `on_press` 直接把 `dialog_open` 置假或完成删除，运行时看到 `open` 变假就关闭模态、解除焦点陷阱并归还焦点；外部关闭请求走 `on_dismiss` 记录原因。`on_open_change` 与 `on_dismiss` 的优先级和唯一关闭协议见 [浮层、锚定与层级](../design/liyunian-gelv/overlays.md)。

### 页面状态与更新

`ConfirmState` 只有四个布尔标记与日志：`popover_open`、`menu_open`、`dialog_open`、`deleted`、`log`；`record_title()` 按 `deleted` 返回标题。`ConfirmAction` 是菜单动作闭集；`ConfirmMsg` 是全部消息：Popover 的打开与带原因关闭、Menu 的打开/带原因关闭/选择、`OpenDialog`、Dialog 的打开写回与带原因关闭、`CancelDelete`、`ConfirmDelete`、`UndoDelete`、`ToastRemoved`。

`update` 是纯状态机。打开分支只处理 `true`（触发按钮发出的请求）；关闭分支写假并记录原因标签。`CancelDelete` 关闭对话框并记录 `dialog:cancel`，`ConfirmDelete` 关闭对话框、把 `deleted` 置真、记录 `dialog:confirm`，并投递带“撤销”动作的危险 Toast；`UndoDelete` 把 `deleted` 置回假、记录 `toast:undo`、投递一条成功 Toast；`ToastRemoved` 记录 `toast:removed:<id>:<原因>`。`OpenDialog` 来自“删除…”按钮的 `on_press`；`DialogOpen(false)` 作为无原因时的关闭写回保留在状态机里（CPU 测试直接投递它），`DialogDismiss(reason)` 记录 Esc 等带原因关闭。模块内的 CPU 测试把这些分支逐个走一遍，并对每个状态的视图调用 `validate()`。

Toast 宿主同样放在线程本地（`toast_host()` 与 `reset_toasts()`），原因与 mail、form 相同。确认删除的 Toast 文案、动作标签与语气在推入前通过 `Toast::validate()` 校验；菜单选择一律弹信息 Toast，归档、复制链接、重命名各有文案；删除后的危险 Toast 带“撤销”动作并且可关闭，撤销后的成功 Toast 不带动作。Toast 按钮（动作与关闭）由运行时登记为窗口级焦点目标，追加在普通焦点顺序末尾；没有动作且不可关闭的 Toast 不增加停靠点。

### 键盘-only 测试：焦点陷阱与归还怎样被证明

[tests/confirm.rs](../../gelv/samples/tests/confirm.rs) 只有一个真实窗口测试，以键盘为主，外部点击只用于验证 Popover 的关闭策略与 Dialog 遮罩不关闭；普通按钮一个也没点：

1. 初始几何无浮层。`Tab` 到“详情”，`Enter` 打开 Popover，`popover_open` 为真，几何 `overlays()` 出现以 `root/` 开头的宿主条目；`Esc` 关闭并记录 `popover:dismiss:escape`。紧接着按 `Enter` 能再次打开：这说明关闭后焦点已经回到“详情”触发器。再点击页面右下角空白处，`popover_open` 变假并记录 `popover:dismiss:outside-press`；再按 `Enter` 仍能打开，说明外部点击关闭同样归还了焦点；再按 `Esc` 关闭。
2. `Tab` 从“详情”触发器到下一个停靠点“操作”，`Enter` 打开 Menu，日志含 `menu:open`；初始焦点在“重命名”，两次 `down` 跳过禁用“导出”落到“归档”，`Enter` 选择：`menu_open` 变假、日志含 `menu:select:archive`、捕获中出现了 Toast；选择后焦点回到“操作”触发器，所以下一次 `Tab` 到“删除…”，`Enter` 打开 Dialog，日志含 `dialog:open`。
3. Dialog 初始焦点在“取消”。直接按 `Enter` 触发 `dialog:cancel`：对话框关闭、`deleted` 仍为假、日志证明没有误删除。再按 `Enter` 又能打开对话框，说明取消关闭后焦点回到了“删除…”触发器。
4. 焦点陷阱：初始焦点“取消”，按两次 `Tab` 绕回“取消”，再按两次 `Shift+Tab` 反向绕回“取消”。焦点在陷阱内循环，Tab 不会跑到背景的“详情”“操作”或 Toast 上。此时点击页面右下角空白处，对话框保持打开，日志与点击前完全相同：模态遮罩挡住了外部点击，且 `dismiss_on_outside_press(false)` 不产生关闭消息。
5. 再按 `Tab` 到“删除”，`Enter` 确认：日志含 `dialog:confirm`、`deleted` 为真、对话框关闭、标题变为“已删除：季度报告.pdf”。确认后焦点回到“删除…”触发器，下一次 `Tab` 到达追加在焦点顺序末尾的 Toast“撤销”动作，`Enter` 触发 `toast:undo`，`deleted` 恢复为假，标题回到“季度报告.pdf”。
6. 推进 20ms 时钟后看浮层层：`toast-item:1`（菜单归档的信息 Toast）仍在栈中；`toast-item:2`（删除后的危险 Toast）已经因为动作激活以 `ActionTriggered` 移除，日志有 `toast:removed:2:…`；`toast-item:3`（恢复成功 Toast）出现；日志里没有 `toast:removed:1:…`。最终几何中剩下的浮层条目全部以 `toast-item:` 开头，说明 Popover、Menu、Dialog 都已关闭。

这份测试的断言方式值得模仿：它不直接读焦点内部 id，而是用“关闭后立即按 Enter，预期动作能再次发生”来证明焦点归还；用“Tab 两次绕回、Shift+Tab 两次绕回”来证明焦点陷阱；用“遮罩点击后日志一字不变”来证明模态背景不可交互；用浮层几何路径与 Toast 编号的增删来证明关闭和移除顺序。焦点与模态的规则在 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md) 与 [浮层、锚定与层级](../design/liyunian-gelv/overlays.md)，Toast 动作与移除在 [Toast 宿主与队列](../design/liyunian-gelv/toast.md)，模态语义与播报在 [无障碍契约](../design/liyunian-gelv/accessibility.md)。

### 值得借鉴的模式与边界

- **初始焦点是最重要的安全默认值。** 不把“初始焦点”做成页面随手一调的参数，而是由内容顺序与首个可聚焦目标决定；需要安全默认时，把安全动作放在最前、把关闭按钮这类会抢首焦的控件收起、把危险动作放最后。键盘用户打开对话框后直接按 Enter，应当得到“取消”而不是“删除”。
- **破坏性动作的视觉与顺序一致。** “删除…”触发器与确认按钮用危险变体，动作行里放最后；对话框遮罩不响应点击，Esc 可退出；这既防误触，也给键盘用户明确的退路。
- **关闭协议只走一条路。** 浮层的打开状态归页面；关闭原因经 `on_dismiss` 或 `on_open_change(false)` 之一回来，不会同时收到两条矛盾消息；动作按钮直接写回业务状态也可以，运行时以新的 `open` 值为准。焦点归还由运行时按打开者处理，页面不需要手动找触发器。
- **样例的薄边界。** 只有一条静态记录，`deleted` 只是一个布尔，删除与撤销只改页面标记并弹 Toast，没有存储或网络；重命名、复制链接、归档、另存为只记录日志并反馈，不执行真实操作。“导出”禁用只用于验证 roving 跳过禁用项与分隔条；Menu 的 typeahead 与 Popover 内容按钮的指针/键盘激活不在样例脚本里断言（样例走 Esc 与外部点击两条关闭路径）；Toast 的计时使用可控时钟，超时自动移除的完整链路在表单样例里走。真实页面要把删除/撤销接到真正的数据层，并保证失败时不丢记录；Toast 动作应是可重放的领域命令，而不只是改一个布尔。

## 大文本与中文编辑样例：多点句柄、只读与滚动

[editor.rs](../../gelv/samples/src/samples/editor.rs) 是一页长中文文稿编辑器。它把五个文本输入放在同一页：标题单行、正文多行、只读预览、禁用草稿与底部备注；正文支持长中文、全角标点、换行与 emoji。样例要验证的多行编辑、输入法提交、选区与剪贴板、撤销、只读与禁用、错误校验时的布局稳定、外层滚动与焦点滚入，都在这一页里发生。

### 五个句柄与页面状态

页面状态持有五个 `TextInputState` 句柄与一个 `ScrollState`：

```rust
pub struct EditorState {
    pub title: TextInputState,
    pub body: TextInputState,
    pub preview: TextInputState,
    pub disabled_note: TextInputState,
    pub note: TextInputState,
    pub scroll: ScrollState,
    pub body_error: Option<String>,
    pub edits: u32,
    pub submitted: u32,
    pub status: String,
    pub log: Vec<&'static str>,
}
```

标题用单行句柄，正文、预览与禁用草稿用多行句柄，底部备注用单行句柄；`scroll` 是根 `ScrollArea` 的滚动句柄。每个已挂载输入控件要绑定自己的句柄，同一个 `TextInputState` 同时绑定两个已挂载控件是挂载诊断，所以预览不能复用正文句柄，而是拿自己的句柄，由更新函数同步内容。`EditorState::new` 给五个句柄写入初始文本（`EDITOR_TITLE`、`EDITOR_INITIAL_TEXT`、`EDITOR_DISABLED_NOTE`、`EDITOR_NOTE_TEXT`），初始状态文本为“草稿已就绪”，错误为空，编辑与提交计数为 0。更新函数接收三条参数，保留 `&MessageSender<M>` 以便直接作为 `ViewSession` 与 `ViewHost` 的更新函数：

```rust
pub fn update(state: &mut EditorState, message: EditorMsg, _sender: &MessageSender<EditorMsg>) {
    match message {
        EditorMsg::TitleChanged => {
            state.log.push("title-change");
            state.status = format!("标题已修改（{} 字）", state.title.text().chars().count());
        }
        EditorMsg::BodyChanged => {
            state.log.push("body-change");
            state.edits += 1;
            sync_preview(state);
            // 仅在错误已显示时实时复验：修正后错误随下一次输入消失，未出错时不打扰。
            if state.body_error.is_some() {
                state.body_error = state.validate_body().err();
            }
            state.status = format!(
                "正在编辑（{} 字 / {} 行）",
                state.body_chars(),
                state.body_lines()
            );
        }
        // …其余分支：BodySubmitted、LoadLong、Clear、Submit、NoteChanged
    }
}
```

编辑消息都是无载荷动作：运行时先把输入写进 `state.body` 或 `state.title` 的共享句柄，再发 `BodyChanged`、`TitleChanged` 这样的消息；更新函数从 `state.body.text()` 读最新提交文本，计数、同步预览、复验已显示的错误并更新状态文本。`edits` 是已提交文本变化次数，键入、粘贴、撤销、清空、载入长文都会让它加一（程序化 `set_text` 不发 `on_change`，所以测试里直接往句柄写值不会增加 `edits`）。`BodySubmitted` 来自正文的 `on_submit`（主修饰键加 Enter），`Submit` 来自“提交”按钮；二者走同一个 `submit` 辅助函数：校验通过就清错误、`submitted` 加一、状态写“已提交 N 字”；失败就写 `body_error` 与“校验失败：请修正正文”。

`validate_body` 的规则是：去掉首尾空白后为空报“正文不能为空（至少输入 1 个字）”；按 `chars().count()` 超过 `MAX_EDITOR_CHARS`（1200）报“正文超出上限（N 字 > 1200 字）”，其中 N 是实际字符数。`body_chars` 用 `chars().count()`，`body_lines` 用 `lines().count()`：空文本是 0 行，末尾换行不额外算一行，中间空行计入。字符计数与行数计数是样例状态文本与校验的一部分，CPU 单元测试分别覆盖初始状态一致且在上限内、空与仅空白、超上限包含实际字数、恰好等于上限通过、上限加一拒绝，以及末尾换行与中间空行的行数语义。

正文的只读预览由更新函数主动同步：

```rust
fn sync_preview(state: &EditorState) {
    state.preview.set_text(state.body.text());
}
```

`set_text` 是程序化替换：清空该句柄的撤销历史、把光标放到末尾，并且不发 `on_change`。预览是只读文本，用户不能编辑它，所以不需要保留它自己的撤销历史；同步一次就与正文一致。载入长文也用 `body.set_text(EDITOR_LONG_TEXT)`，清空则用 `body.replace_text_with_history("")`：后者把替换记成一个可撤销事务，所以清空后用户仍能按撤销找回正文。区分这两个 API 是文本输入句柄的重要用法：程序初始化用 `set_text`，面向用户、应当可撤销的替换用 `replace_text_with_history`。句柄的完整方法见 [文本输入与编辑](../design/liyunian-gelv/text-input.md)。

### 视图：正文、只读、禁用与滚动容器

视图函数在 [editor.rs](../../gelv/samples/src/samples/editor.rs) 的 `view`。根是填满视口的纵向 `ScrollArea`：

```rust
ScrollArea::<EditorMsg>::new(state.scroll.clone())
    .axis(ScrollAxis::Vertical)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE))
    .child(content)
    .into()
```

内容 `VStack` 宽填满、组间距 `SPACE_4`，从上到下是标题、说明、标题输入、正文输入、按钮行、计数、状态、只读预览、禁用草稿与底部备注。关键的几个输入：

```rust
TextField::new("标题", state.title.clone())
    .required(true)
    .placeholder("给文稿起个标题")
    .description("标签点击会把焦点交给输入框。")
    .on_change(EditorMsg::TitleChanged),

TextArea::new("正文", state.body.clone())
    .required(true)
    .description("支持中文与多行；Enter 换行，Ctrl+Enter 提交。")
    .placeholder("开始书写…")
    .error(state.body_error.clone())
    .height(TextAreaHeight::auto_grow(6, 14))
    .on_change(EditorMsg::BodyChanged)
    .on_submit(EditorMsg::BodySubmitted),

TextArea::new("只读预览", state.preview.clone())
    .description("只读：可聚焦、选择与复制，不修改文本、不发 on_change。")
    .read_only(true)
    .height(TextAreaHeight::rows(12)),

TextArea::new("禁用草稿", state.disabled_note.clone())
    .description("禁用时保留说明，错误不显示。")
    .error(Some("禁用时不应显示这条错误".to_owned()))
    .disabled(true)
    .height(TextAreaHeight::rows(3)),

TextField::new("备注", state.note.clone())
    .description("尾注：单行短文本，位于页面底部，用于验证滚动区域内的焦点滚入。")
    .placeholder("给编辑留一句话")
    .on_change(EditorMsg::NoteChanged),
```

正文用 `TextAreaHeight::auto_grow(6, 14)`：内容不足 6 行时按 6 行高，超过 14 行时夹到 14 行；`TextAreaHeight::rows(12)` 与 `rows(3)` 让只读预览固定 12 行、禁用草稿固定 3 行。输入叶的高度按真实主题的行高换算，外层控件再加边框与上下内边距。达到上限的正文仍完整保存在句柄里，绘制时由内容盒裁剪；样例不用输入框内部滚动，页面级滚动由外层 `ScrollArea` 承担，所以长文加载后外层可滚动、正文停在 14 行。只读预览同理停在 12 行，读取句柄的 `value` 仍是完整长文。行高与自动增长规则见 [排版](../design/liyunian-gelv/typography.md) 与 [字段框架](../design/liyunian-gelv/field-framework.md)。

只读与禁用的语义不同，样例把两者放在同一页对照：

- `read_only(true)` 的预览可以聚焦、选择与复制，但不能修改文本，也不发 `on_change`。它仍是一个可聚焦的 `MultilineTextInput`，语义 `read_only` 为真。测试点击预览后按字符、退格、全选、复制与粘贴，正文值、`edits` 与页面日志都不变。
- `disabled(true)` 的草稿不接收焦点与编辑，点击后输入不生效，也不产生消息；样例还给它传了一条 `error`，但禁用时错误被抑制，错误文案不进语义树、`error_message` 为空，`description` 仍保留。一个不能修改的控件显示“请修正”的错误没有意义，字段框架因此在禁用时抑制错误并保留说明。测试核对 `disabled` 状态、没有 `invalid`、没有错误关系、说明节点仍在。

状态文本用实时公告语义：

```rust
Element::from(Text::caption(state.status.clone()).tone(TextTone::Secondary))
    .semantic_live(Live::Polite),
```

计数行是普通静态文本（测试断言 `Live::Off`），状态行是 polite 实时区域（`Live::Polite`）；错误消息节点在出错时也是 polite 实时区域。这样辅助技术会在状态改变、提交成功、校验失败时播报，而不是每次键入都播报。只读、禁用、必填、invalid、错误关系与实时区域属于组件的语义映射，见 [无障碍契约](../design/liyunian-gelv/accessibility.md) 与 [字段框架](../design/liyunian-gelv/field-framework.md)。

### 错误时机、布局稳定与滚动链

正文的错误只在“保存时机”出现：`Submit` 与 `BodySubmitted` 调用 `validate_body` 并把错误写进 `body_error`；`BodyChanged` 只在 `body_error` 已经非空时复验，所以第一次输入不被打扰，错误出现后修正下一个字符就清除。错误非空时 `TextArea` 进入 invalid，错误消息挂到 `error_message` 关系并取代 `description`；修正后错误消失，`described_by` 恢复为原说明。测试在清空后点“提交”，断言 `submitted` 不增加、错误为“正文不能为空”、`status` 为“校验失败：请修正正文”、语义节点 `invalid` 为真、`error_message` 指向的文本节点是 polite live、`described_by` 为空；再键入一个“新”字，断言错误清除、`invalid` 为假、`error_message` 消失、描述关系恢复、错误文本从语义树消失。

错误出现时字段高度不跳动。字段框架给消息区预留固定高度，样例的测试在错误前后比较正文输入叶与控件外框的高度，保持 6 行对应的值。字段的消息区、错误取代说明与布局稳定规则见 [字段框架](../design/liyunian-gelv/field-framework.md)。

外层滚动与焦点滚入由 `ScrollArea` 的共享句柄与运行时共同完成：

- 载入长文后内容高于视口，`state.scroll.max_offset().y > 0`；在页面中心滚轮向下 400dp，`state.scroll.offset().y > 0`。
- 长文加载后滚轮回顶，偏移为 0；点击标题输入让它获得焦点，再按三次 `Tab`：焦点依次经过正文、只读预览、到达页面底部的“备注”输入。备注原本在视口外，焦点进入时运行时沿滚动链调用最小必要滚入，`state.scroll.offset().y > 0`，备注的语义 bounds 可见，并且偏移不超过最大偏移。
- 焦点滚入只在焦点目标变化的那一帧触发一次；已完全可见不滚，不居中，不做平滑动画。滚动链最内层先；这里内层没有滚动，外层 `ScrollArea` 负责。规则见 [滚动与虚拟化](../design/liyunian-gelv/scrolling.md) 与 [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md)。

### 真实窗口测试：从键入到缩放

[tests/editor.rs](../../gelv/samples/tests/editor.rs) 只开一个真实窗口会话，主题 Light、有效缩放 1.0、减少动态效果 Reduced、可控时钟。行高不是写死的数字，测试先用 `resolve_text_style(&host_theme, TextRole::Body, TextTone::Primary).line_height` 从主题解析正文行高，再按行数核对。它走这些步骤：

1. **初始语义与高度。** “标题”是 `TextInput`，值“秋日手记”，`required` 为真、`invalid`/`read_only`/`disabled` 为假，动作是 `SetValue` 与 `Focus`，`labelled_by` 指向名称“标题”的节点；“正文”是 `MultilineTextInput`，值与初始文本一致，`required` 为真，`labelled_by` 与 `described_by` 关系正确；正文输入叶高度等于 6 乘行高，控件外框高度再加 10dp。只读预览是 `MultilineTextInput`，`read_only` 为真、值同步、叶高等于 12 乘行高；“禁用草稿”`disabled` 为真、`invalid` 为假、`read_only` 为假、`error_message` 为空，错误文案不在语义树里，说明关系仍在，叶高等于 3 乘行高。计数文本的 `live` 为 `Off`，状态文本的 `live` 为 `Polite`。
2. **标签聚焦。** 点击标题的标签节点，标题输入获得焦点；页面日志仍为空、`edits` 为 0。输入组件把标签与输入控件配对，点击标签把焦点交给控件，不产生文本变化。
3. **键入与中文提交。** 点击正文，按 `ctrl-end` 把光标移到文末，键入 `a`：正文变成初始文本加 `a`，`edits` 为 1，日志一条 `body-change`。再输入多字符 `key("你好")`：多字符文本经平台文本输入的替换回调进入编辑内核的 IME 提交路径，作为一个整体事务提交，`edits` 变 2，日志两条 `body-change`，不会按两个字符发两次。预览同步、`status` 以“正在编辑”开头、计数行更新；正文仍 6 行高。
4. **选区、系统剪贴板与撤销。** 依次按 `ctrl-a`、`ctrl-c`、`ctrl-end`、`ctrl-v`，全文经系统剪贴板追加到文末，正文变成原来的两倍，`edits` 为 3，预览同步；按 `ctrl-z` 撤销这次粘贴事务，正文回到粘贴前，`edits` 为 4，预览同步。一次粘贴只发一次 `on_change`，撤销恢复也只发一次。
5. **Enter 与 Ctrl+Enter。** 按 `Enter` 插入换行，正文末尾多一个换行，`edits` 为 5，`submitted` 仍为 0；按 `ctrl-enter` 触发 `on_submit` 提交，不插入换行、不改文本，`submitted` 变 1，`edits` 仍为 5，`status` 以“已提交”开头，日志末项为 `body-submit`。
6. **只读预览。** 点击只读预览，它获得焦点；依次键入 `x`、退格、`ctrl-a`、`ctrl-c`、`ctrl-v`，预览文本、`edits`、页面日志都不变。只读允许聚焦、选择与复制，不允许修改与发消息。
7. **禁用草稿。** 点击禁用草稿再键入 `x` 与退格，草稿文本与页面日志不变，`edits` 不变。禁用控件不聚焦、不编辑、不发消息。
8. **清空、必填错误与布局稳定。** 滚轮回顶，点击“清空”：正文为空、预览为空、`edits` 加一、日志末项 `clear`。点击“提交”：`submitted` 不加、错误写入、状态文本与错误节点均为 polite live、正文 `invalid` 为真、错误取代描述关系、正文叶高与控件外框高都保持 6 行对应值。点击正文键入“新”：错误清除、`invalid` 变假、`error_message` 消失、描述恢复、旧错误文本离开语义树。超上限路径由测试程序化把正文写成超过 1200 字再投递 `EditorMsg::Submit` 验证：错误包含“正文超出上限”与实际字数，`submitted` 不变，高度夹在 6 到 14 行之间且是行高的整数倍。
9. **载入长文、外层滚动与焦点滚入。** 点击“载入长文”：正文与预览换成 `EDITOR_LONG_TEXT`，错误清除，状态写“已载入长文”，外层最大偏移大于 0；滚轮滚动后偏移大于 0。正文叶高等于 14 乘行高，外框再加 10dp；只读预览值仍是长文、叶高固定 12 行。滚轮回顶后点击标题，按三次 `Tab` 到页面底部“备注”，断言“备注”`focused`、值等于 `EDITOR_NOTE_TEXT`、外层偏移大于 0 且不超过最大偏移、节点有可见 bounds。无操作再捕获一次，语义节点的 id、值与聚焦状态保持一致。

[tests/editor_zoom.rs](../../gelv/samples/tests/editor_zoom.rs) 把有效缩放设为 `UiScale::new(1.5)`。窗口逻辑视口仍是 1280×800，但布局 dp 视口是逻辑视口乘系统缩放再除以 1.5，根 `ScrollArea` 填满这个 dp 视口；正文 6 行、只读 12 行、禁用 3 行的 dp 盒高与 100% 时相同，语义 `PixelBounds` 是物理像素，等于 dp 乘 1.5；点击坐标仍是 dp：测试既用几何 dp 中心点正文与标题，也把语义物理 bounds 除以 1.5 得到 dp 坐标去点按钮。测试在这一缩放下重复编辑、单字符与多字符中文提交、预览与计数同步、错误校验、载入长文、滚轮滚动与焦点滚入，并确认编辑后捕获画面发生变化。缩放只改 dp 到物理像素的换算，不改布局的 dp 尺寸；有效缩放、逻辑视口与物理像素的关系见 [主题与度量](../design/liyunian-gelv/theme-metrics.md) 与 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md)。

### 值得借鉴的模式与边界

- **句柄由父层持有，程序化写入选对方法。** 五个输入各有自己的句柄，预览独立同步；`set_text` 用于程序初始化或只读同步，会清历史，`replace_text_with_history` 用于用户可撤销的替换（清空）。如果父层需要保留预览自己的选区或撤销，就不能每次用 `set_text` 覆盖，样例选择预览只读且不保留自身历史。
- **“已显示错误”才实时复验。** 提交产生第一次错误，之后输入即清除；错误出现时字段高度不跳。这个节奏与表单样例一致，适用于大多数表单与编辑器。
- **只读、禁用与错误各自表达状态。** `read_only` 可聚焦可复制、不可修改；`disabled` 不聚焦不编辑，错误被抑制但说明保留；错误用 `invalid` 与 `error_message` 关联、用 live 区域播报。不要用隐藏文字或自建颜色表达这些状态。
- **页面滚动与输入滚动分工。** 样例的正文在 `auto_grow` 上限之后由内容盒裁剪，设计上不依赖输入框内部滚动；页面由根 `ScrollArea` 滚动，焦点进入屏外目标时沿滚动链最小滚入。真实页面若需要长正文内部滚动，需要按组件与滚动子系统的约定另行设计，而不是假设 `TextArea` 会自动滚动。
- **边界。** 真实微软拼音的组字 preedit、候选窗口定位、退格删拼音、Esc 取消与失焦提交仍需要在真实输入法下按 [文本输入与编辑](../design/liyunian-gelv/text-input.md) 的清单人工核对；样例的真实窗口测试覆盖的是多字符与单字符文本进入编辑内核的提交路径、选区、剪贴板、撤销、只读/禁用、校验、滚动与缩放。字符上限按 `char` 计数；`EDITOR_DISABLED_NOTE` 是静态展示，不产生业务事件。页面没有存储、网络或文档协议。只读预览在正文同步时重置自身选区与历史，热点位置以最新正文为准；如果真实产品需要预览保留选区，需改为只在正文变化处增量同步或使用真正的只读文档视图。

## 从样例到真实页面还需要什么

五份样例把格律的公开原语、组件、运行时和测试设施连成了可工作的页面，但它们刻意停在“薄”的位置：数据是确定性的或静态的，没有存储与网络，没有真实协议，Toast 句柄在测试里放在线程本地，页面的日志与事件只用于展示和断言。真实的邮箱、工作区、设置页、删除确认与编辑器要把这些东西换成产品代码。下面按问题列一张对照表，再说明几个容易低估的接点。

| 样例里的做法 | 真实页面要补上的部分 | 为什么 |
| --- | --- | --- |
| `mail_record` 确定性生成邮件、`MAILS` 等静态数组 | 数据仓库或网络请求、数据模型映射、加载/错误/空状态、分页或增量刷新 | 基座只负责把状态画出来；数据从哪里来、如何持久化、失败怎样反馈属于应用。样例没有存储、网络与协议 |
| `update` 只做同步状态变更，`Saved`/`SaveFailed` 由测试投递 | 在 `update` 里克隆 `MessageSender<M>` 启动后台任务，完成或失败后用 `send` 投回消息；维护请求代次、重试与取消 | 运行时没有命令类型、执行器或超时；异步生命周期归应用，状态变化与界面反馈仍走同一条消息通道。宿主结束后 `send` 是无操作 |
| `MailState.log`、`WorkspaceState.log` 等日志 | 正式的领域状态与结构化日志/指标，日志写进程外，不从页面状态推导业务 | 样例日志是测试读回通道；真实页面不应靠日志恢复业务，也不应在状态里无限累积 |
| 删除后只把 `deleted` 置真、归档只弹 Toast | 真实数据层的删除/归档/撤销命令、失败回滚、服务端确认、权限与审计 | 样例的薄演示不执行真实操作；Toast 的动作应是可重放的领域命令，撤销要能恢复真实记录，失败时不能静默丢数据 |
| 每封邮件用索引作为虚拟列表 key、`done` 是当前选中邮件的单个标记 | 用数据记录的持久 id 作 key；选择、展开、编辑、完成状态按记录保存；列表变化后按 key 重新定位 | 样例数据不可变，所以索引稳定；真实列表插入、删除、重排后索引会变，按索引保存选中与焦点会错位。虚拟列表的稳定 key 是选择、焦点与滚动锚定的基础 |
| `ToastHostState` 放线程本地，页面状态只留可发送字段 | 在 `ViewHost` 页面里由页面持有自己的 `ToastHostState`（每个窗口一份）；后台任务只回投消息，不直接持有 UI 句柄 | `ToastHostState` 内部是 `Rc`，不是 `Send`；样例用线程本地是为了让页面状态同时满足 `ViewSession` 的 `Send` 约束，不是要求产品全局只有一个 Toast 队列 |
| 主题与有效缩放由会话或入口准备，页面只读 token 与 `UiScale` 结果 | 应用外壳在创建宿主前决定 profile（含跟随系统外观）、应用缩放与系统 DPI 来源；切换主题或应用缩放时重建宿主/窗口；跨显示器 DPI 变化后的重算与整窗重建需要应用外壳与适配层补上（当前适配层只在创建时取系统 DPI，见[待办](../todo.md)的已知缺口） | 主题是宿主创建时注入的不可变快照，换主题不是给运行中的宿主换调色板；页面不应保存裸颜色或自己算缩放 |
| 视图里直接用 `Text::title`、`Badge` 等，不手动写无障碍树 | 给图片写真实 alt 或显式装饰性、给图标按钮写名称、给输入写标签与说明、给错误和状态用 live region；检查必要颜色对比 | 语义树由组件与运行时从属性构建；缺少名称、描述、错误关系或实时公告，视觉正常但读屏与键盘用户无法完成任务。真实 UIA、Narrator 与中文输入法仍需人工核对 |
| `SplitState`、`ScrollState`、`TextInputState`、`VirtualListState` 由父层持有 | 继续由页面或持久化层持有这些句柄；业务状态用值/键保存，不用句柄代替领域数据；保存与恢复比例、偏移、选区 | 句柄保存的是交互状态（缓冲区、偏移、比例、实现窗口），跨重建保留靠同一份句柄；它们不是业务记录的替代品，也不是可序列化的业务数据 |
| 屏幕尺寸变化由 `Adaptive` 选择三套完整方案 | 为自己的页面写完整的 Compact/Medium/Expanded 方案；断点看容器可用宽度；共享句柄；为窄、中、宽都写真实窗口测试或 CPU 校验 | 响应式变化应是完整布局的替换，不是零散 if；细节方案属于页面，基座只提供 `Adaptive`、断点与 `SplitPane` |
| `view.validate()` 与状态机 CPU 测试 | 为新页面补纯状态测试、静态 `validate()`、真实窗口关键路径；一个测试二进制一个会话；坐标区分 dp 与物理像素；基线在固定环境生成并逐项审阅 | 静态校验抓结构与属性错误，CPU 测试抓状态分支，真实窗口抓挂载、布局、命中、焦点、语义、绘制与计时。三者回答的问题不同 |
| 样例的验证以 CPU 测试、真实窗口脚本与语义快照为主 | 把真实 UIA/Narrator、真实中文输入法、跨机与不同 DPI 的截图、硬件延迟的核对排进交付，而不是只用自动化截图代替 | 语义快照来自格律自己的语义构造层，不能证明平台 UIA 树与真实读屏体验；截图基线只在生成它的固定配置上成立 |

几个容易低估的接点，值得在写第一张真实页面时先想清楚：

**异步与状态的边界。** 表单的 `Save` 不启动任务，样例用测试投递 `Saved`/`SaveFailed`；真实页面应当在 `update` 里接收 `MessageSender`，克隆后交给线程、执行器或应用自有任务，把成功与失败都变成消息。每条异步完成都应带上能判断“还是不是当前那次请求”的标识或页面代次，避免旧请求返回时覆盖新状态。加载状态放在业务状态里，不要把“正在保存”写进某个组件的私有字段；按钮的 `loading`、字段的 `disabled` 只是这一状态的投影。宿主被关闭后，后台任务手里的 `MessageSender` 仍可调用，消息会被丢弃而不是 panic，任务本身的生命周期由应用管理。

**存储与数据的归属。** 样例的列表数据由索引算出，删除与归档只改标记；真实页面的记录有服务端或本地仓库给出的 id、版本与关系。虚拟列表的 key 应当是记录的持久 id；选择、活动项、展开、编辑中的草稿按 key 保存；列表重排或插入后，正在阅读的位置与正在编辑的输入不能丢。远程内容通常伴随加载、失败、空、加载更多与重试状态，这些状态要在页面状态里明确，并映射成页面上的空态、错误提示或禁用动作。成功 Toast、危险 Toast、撤销动作都是常见的反馈，但撤销必须由真实数据层支持，不能在记录已从服务端删除后再假装修复。

**主题与外壳。** 陈列室与样例用宿主创建参数决定主题与有效缩放；真实应用的外壳要在创建宿主前选择 profile（包括“跟随系统外观”）、应用缩放与系统 DPI 来源。宿主运行期间主题快照不变；切换主题或应用缩放意味着用新参数重新创建宿主。系统 DPI 在创建宿主时取窗口当前值；窗口移动或显示设置变化后的 `UiScale::recompute` 重算与整窗重建布局是设计上的目标，目前适配层还没有接到窗口事件（见[待办](../todo.md)的已知缺口），页面不用监听显示设置。整窗重建后状态与句柄保留。页面里只使用 token 句柄与组件语义变体，不写裸颜色、裸尺寸、裸阴影；对比度与主题准备失败的校验在宿主创建前就发生，不会出现半套主题的界面。Token、主题快照与度量规则见 [Token 运行时](../design/liyunian-gelv/tokens.md) 与 [主题与度量](../design/liyunian-gelv/theme-metrics.md)。

**无障碍不是最后补的标签。** 样例的语义断言不是额外装饰：`ListRow` 的名称、`Button` 的标签、`TextField` 的 `required`/`invalid`/`error_message`/`described_by`、`Tabs` 的 `TabList`/`Tab` 选中态、`SplitPane` 的 `Separator` 名称、`VirtualList` 的 `Collection` 总数与项索引、Toast 的 live 公告与按钮、Dialog 的模态状态与初始焦点，全部进入语义树。真实页面如果自己组合组件，要沿用它：图片要有真实 alt 或禁用语义，图标按钮要有可访问名称，错误消息与描述要挂到字段，状态变化用 live region 而不是只改颜色。语义快照测试能防止这些关系回退，真实 UIA/Narrator 与中文输入法的人工核对仍要排进交付；约定见 [无障碍契约](../design/liyunian-gelv/accessibility.md)。

**浮层与模态的关闭协议。** 打开状态永远是页面的布尔值：触发者激活发打开请求，关闭请求由运行时按一个原因发出，`on_dismiss` 与 `on_open_change(false)` 只走一个；父层在消息里把 `open` 写回，浮层进入关闭并在退场后卸载。不要在一次操作里既调用组件又直接改状态，也不要在运行时之外自己挪焦点；模态打开时背景对键盘与辅助技术是不可达的，关闭后焦点归还打开者。危险确认把安全动作作为初始焦点、破坏性动作放最后、遮罩点击策略显式选择；Toast 的可交互按钮追加在焦点顺序末尾，暂停超时。这套协议见 [浮层、锚定与层级](../design/liyunian-gelv/overlays.md)、[焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md) 与 [Toast 宿主与队列](../design/liyunian-gelv/toast.md)。

**文本与输入法。** 文本输入句柄保存缓冲区、选区、IME 组字与撤销历史，页面在 `update` 里读句柄、写业务状态；校验发生在更新函数，结果回到下一次渲染的错误属性。只读与禁用是不同语义，错误出现时字段高度不跳；程序化替换与用户可撤销替换用不同 API。多字符中文与单字符中文进入编辑内核的路径不同，但都只在提交时发一次 `on_change`；真实输入法的组字、候选窗口、Esc 取消与失焦提交必须在真实输入法下核对，自动化脚本不能替代。输入、校验与 IME 的完整约定见 [文本输入与编辑](../design/liyunian-gelv/text-input.md) 与 [字段框架](../design/liyunian-gelv/field-framework.md)。

**滚动与长内容。** `ScrollArea` 用共享 `ScrollState`；焦点进入屏外目标时运行时沿滚动链最小滚入，已可见不滚；`auto_grow` 达到上限后由内容盒裁剪，样例用外层页面滚动而不是输入框内部滚动。真实长列表用 `VirtualList`，稳定 key、行高估计/固定、`selected_key`、overscan 与语义集合都要一起考虑；列表焦点是一个 roving 作用域，不要给每行一个 Tab 停靠点。规则见 [滚动与虚拟化](../design/liyunian-gelv/scrolling.md)。

**测试的范围。** 样例的纯 CPU 测试负责状态机与 `validate()`，真实窗口测试负责布局、命中、焦点、语义、绘制与计时；真实窗口测试一次只跑一个会话、命令单线程，主题与缩放由会话固定，切换主题/缩放就换会话。输入脚本的坐标是 dp，几何快照的节点是 dp，语义 bounds 是物理像素；改断言前先确认单位。截图基线只在生成它的固定机器配置上成立，更新时要逐项审阅差异；真实 UIA/Narrator 与输入法门禁不能由语义快照代替。测试设施与确定性环境见 [工程基座](../design/liyunian-gelv/engineering-foundation.md) 与 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md)。基座包含哪些能力、哪些留给应用，边界清单见 [格律 · 基座边界与优先级](../design/liyunian-gelv/foundation-scope.md)。

## 想继续深入时读哪一份

| 你想弄清楚的事 | 设计文档 |
| --- | --- |
| 页面 API 的形状、回调命名、单向循环、状态分类 | [组件 API 形式](../design/liyunian-gelv/component-api.md) |
| `Element<M>`、视图/更新、消息批处理、身份与保持、`ViewHost`/`ViewSession` | [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) |
| Token 句柄、主题文件、快照、引用与类型转换 | [Token 运行时](../design/liyunian-gelv/tokens.md) |
| 四主题、度量 token、逻辑单位与缩放 | [主题与度量](../design/liyunian-gelv/theme-metrics.md) |
| 布局原语、`Adaptive` 断点、`SplitPane`、重排稳定性 | [布局与响应式](../design/liyunian-gelv/layout-responsive.md) |
| 滚动状态、滚动链、`ScrollArea`、`VirtualList` 与集合语义 | [滚动与虚拟化](../design/liyunian-gelv/scrolling.md) |
| 焦点模型、键盘激活、模态陷阱、指针捕获与焦点保持 | [焦点、键盘与交互](../design/liyunian-gelv/focus-keyboard.md) |
| 浮层层级与锚定、模态、关闭原因、`Dialog`/`Menu`/`Popover` | [浮层、锚定与层级](../design/liyunian-gelv/overlays.md) 与 [列表选择](../design/liyunian-gelv/listbox.md) |
| Toast 宿主、队列、时长、暂停、可交互与播报 | [Toast 宿主与队列](../design/liyunian-gelv/toast.md) |
| 字段框架、错误消息区、布局稳定与无障碍关系 | [字段框架](../design/liyunian-gelv/field-framework.md) |
| 文本编辑内核、选区、IME、撤销与 `TextInputState` | [文本输入与编辑](../design/liyunian-gelv/text-input.md) |
| 排版角色、断行、行高与文本测量 | [排版](../design/liyunian-gelv/typography.md) |
| 颜色角色、表面层级、状态层与对比度 | [颜色、表面与状态层](../design/liyunian-gelv/color-surfaces.md) |
| 语义树、名称/描述/状态、实时公告与平台核对 | [无障碍契约](../design/liyunian-gelv/accessibility.md) |
| 内核组件的共同契约与每个组件的属性、状态、键盘 | [内核组件](../design/liyunian-gelv/kernel-components.md) |
| 陈列室、确定性测试、API 封口与组件完成定义 | [工程基座](../design/liyunian-gelv/engineering-foundation.md) |
| 基座应该有什么、不应该有什么 | [格律 · 基座边界与优先级](../design/liyunian-gelv/foundation-scope.md) |
| 动效 token、过渡、减少动态效果 | [动效](../design/liyunian-gelv/motion.md) |
