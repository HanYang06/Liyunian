# 格律 API 导览：从 token 到可交互页面

你刚把仓库拉下来，想用格律写一个真的能点的界面：一张卡片、一个单行输入框、一个「记下」按钮，下面一行小字显示已经记了几句、最近一句是什么。动手之前，几个问题大概会一起冒出来：颜色、间距和圆角从哪里来，为什么不能直接写色值和像素？`view` 函数什么时候会被再次调用，点击按钮之后到底发生了什么？输入框里的光标、选区和焦点算谁的状态？写测试时，难道每次都要开一个窗口拿鼠标点一遍？

这一篇就跟着这个「快速捕获」小面板走一遍：从 `themes/` 里的值出发，经过 token 句柄、已预热的主题、元素树和消息，一直到一个能运行的真实窗口和一条真实窗口测试。每经过一层，会停下来看看它负责什么、为什么挡在页面和渲染底座之间，以及你什么时候该直接用这一层、什么时候该退到上一层。读完之后，你手里会有一张能按需查阅的 API 地图，不必把整棵 API 树背下来。

想先看现成效果的话，仓库里有两个能跑的参照：

```text
cargo run -p gelv-gallery -- --list
cargo run -p gelv-gallery -- --profile dark --scale 125 --section inputs
cargo test -p gelv-samples --test form --locked
```

陈列室（`gelv/gallery`）陈列全部组件与分节示例，集成样例（`gelv/samples`）里有表单、确认框、编辑器和三栏工作台等更完整的页面。`samples::form` 用到的组件形状与这一篇的小例子同源，后面会反复链接到它。

## 先建立心智模型：数据只沿一条线走

在格律里，界面是应用状态的投影，应用状态只能被消息带来的更新改掉。把这一圈画成一条线：

```text
themes/*.css
    │  1. 读取、校验、转换、预热
    ▼
ThemeSnapshot（不可变）
    │  2. theme.get(tokens::…) 按句柄取出类型化值
    ▼
view(&S) ── 3. 产出 Element<M>（对界面的描述） ──▶ 运行时：挂载 → 布局 → 绘制 ──▶ 屏幕
   ▲                                                                              │
   │ 6. 重建：view(&S) 再算一次                                                    │ 4. 指针 / 键盘 / 辅助技术
   │                                                                              ▼
   S：应用状态 ◀──── 5. update(&mut S, Msg, &sender) ◀──── Msg ◀──── 组件回调返回消息
```

- 向下的方向是数据：`S` 是唯一的输入，`view` 把它变成 `Element<M>`；运行时把树挂载起来，按主题值测量、排布并画出这一帧。
- 向上的方向是事件：组件不直接改你的数据，而是从回调里返回一条 `M`；运行时把它放进队列，交给 `update` 修改 `S`，一批消息处理完再调用一次 `view`。

主题、状态、句柄、焦点、消息队列各有各的持有者。这张表值得先记住：

| 东西 | 谁拥有、谁修改 | 重建时怎样 |
| --- | --- | --- |
| `S`：应用状态 | 你的页面；只有 `update(&mut S, …)` 能改 | 原样保留 |
| 父层句柄：`TextInputState`、`ScrollState`、`SplitState`、`VirtualListState`、`ToastHostState` | 你持有并传给组件；运行时把输入结果写进句柄 | 按句柄身份保留，不重置 |
| 短暂交互状态：hover、pressed、focus-visible、焦点、roving 活动项、浮层退场进度 | 运行时与组件上下文 | 按元素身份对齐保留 |
| 主题 `Theme` | 创建宿主时显式传入；一个宿主运行期间不变 | 不变；换主题等于换一个宿主 |
| 消息队列与唤醒 | `ViewHost` 和克隆出来的 `MessageSender` | 归宿主所有，宿主结束即释放 |
| `Element<M>` | `view` 每次新建，运行时只读 | 整棵替换，从不原地修改 |

没有全局主题、全局状态或全局消息总线：状态、主题、缩放、消息队列、焦点、浮层与 Toast 都属于一个宿主实例（一个窗口）。这份分工带来后面所有写法的好处：值集中在主题里，所以换 profile、做对比度检查只需要改一处；视图是纯函数，所以任何一帧都可以从状态重新算出来，不必维护两套数据；交互的短暂状态和焦点归运行时，所以重建页面不会把光标、滚动位置或焦点弄丢。

于是有几条很实用的推论：`view` 不读文件、不做 IO、不发消息、不改状态；组件不等异步结果，只报告“用户做了什么”；`update` 不直接调用 `view`，什么时候重建由运行时决定。

原理与规格：[ui-foundation.md](../design/liyunian-gelv/ui-foundation.md)、[component-runtime.md](../design/liyunian-gelv/component-runtime.md) §4–§5。

## Token 是句柄，值在主题快照里

写布局时你会写 `.padding(tokens::SPACE_4)`、`.background(tokens::BG_SURFACE)`，但你传进去的并不是 `12dp` 或某个颜色，而是一个类型化句柄 `Token<T>`。句柄里只有两件事：它指向的 token key（比如 `space.4`），以及它期望的值类型 `T`（这里是 `Length`）。值本身住在主题文件里，经预热后放进主题快照。

主题文件是受限的 CSS 自定义属性方言。仓库根下 `themes/base.css` 放四个 profile 共用的度量、动效、层级、断点、字体、排版与抬升角色，`themes/light.css`、`dark.css`、`light-high.css`、`dark-high.css` 各自声明一套配色：

```css
:root {
    --space-4: 12dp;
    --color-bg-canvas: #f2f0eb;
}
```

声明名里的连字符换成句点就是 key：`--space-4` 对应 `space.4`。`gelv/ui/src/tokens.rs` 里为每个标准角色声明一个 const 句柄，形状是：

```rust
pub const SPACE_4: Token<Length> = Token::new("space.4");
```

这些常量不是第二套注册表，只是有名字的句柄：写 `tokens::` 后 rust-analyzer 能补全、跳转、改名，传错类型在编译期就报错。标准角色共 106 个，分布在十二个族里：

| 族（数量） | 句柄类型 | 句柄例子 |
| --- | --- | --- |
| 颜色（42） | `Color` | `BG_CANVAS`、`BG_SURFACE`、`TEXT_PRIMARY`、`ACCENT_DEFAULT`、`BORDER_DEFAULT`、`FOCUS_RING` |
| 间距（11） | `Length` | `SPACE_0` 到 `SPACE_10` |
| 控件、图标与命中区尺寸（7） | `Length` | `CONTROL_SM`、`CONTROL_MD`、`CONTROL_LG`、`ICON_SM`、`ICON_MD`、`ICON_LG`、`HIT_MIN` |
| 圆角（7） | `Length` | `RADIUS_1` 到 `RADIUS_6`、`RADIUS_FULL` |
| 线宽（3） | `Length` | `BORDER_1`、`BORDER_2`、`BORDER_3` |
| 透明度（7） | `Number` | `OPACITY_0` 到 `OPACITY_6` |
| 动效（9） | `Duration`、`Easing` | `DURATION_FAST`、`EASING_STANDARD` 等 |
| 层级（4） | `Number` | `LAYER_BASE`、`LAYER_POPOVER`、`LAYER_MODAL`、`LAYER_TOAST` |
| 断点（2） | `Length` | `BREAKPOINT_COMPACT`、`BREAKPOINT_EXPANDED` |
| 字体（3） | `FontStack` | `FONT_UI`、`FONT_MONO`、`FONT_EMOJI` |
| 排版（7） | `TextStyle` | `TYPE_HEADING`、`TYPE_TITLE`、`TYPE_BODY`、`TYPE_CODE` 等 |
| 抬升（4） | `Elevation` | `ELEVATION_FLAT`、`ELEVATION_RAISED`、`ELEVATION_OVERLAY`、`ELEVATION_MODAL` |

拿到 `Theme` 之后，从快照取值是显式的一步：

```rust
use gelv_components::tokens;
use gelv_ui::Theme;

fn describe_theme(theme: &Theme) -> String {
    let snapshot = theme.snapshot();
    let gap = snapshot.get(tokens::SPACE_4).dp();
    let canvas = snapshot.get(tokens::BG_CANVAS);
    format!("画布红色分量 {:.3}，组件间距 {gap} dp", canvas.r())
}
```

`get` 按句柄里的类型返回 `Length`、`Color`、`TextStyle` 或 `Elevation` 这样的值。`Length::dp()` 给出以 dp 计的逻辑长度；`Color` 的 `r()`、`g()`、`b()`、`a()` 是归一化到 `0..=1` 的 sRGB 分量。`get` 假定这个句柄已经在本快照里预热过：标准主题在 prepare 时登记了全部 106 个角色，所以 `tokens::*` 里的句柄都能取到。如果你自己用 `TokenStore` 组织一组需求，先 `require` 再 `prepare`；不确定某个句柄在不在时用 `try_get`，它会把“未预热”或“类型不符”变成 `Err` 而不是 panic。

为什么不让页面直接写色值和像素？因为那样一个视觉决定会散落到几十个调用点：换主题要到处改，高对比度检查不知道哪些值参与，拼写错误的 key 也要等到绘制那一帧才暴露。句柄把“我要哪个角色、期望什么类型”留在调用点，把“值是什么”留在主题文件；缺失、类型不符和拼写错误都在主题准备阶段一次性报出来，渲染时只读缓存。页面因此也不需要认识“当前主题”这种全局状态：主题是显式传进来的快照。真需要一个新的设计值时，正确的位置是主题文件加一个值、再声明一个句柄，而不是在页面里塞一个魔法数字。

原理与规格：[ui-foundation.md](../design/liyunian-gelv/ui-foundation.md) §2–§3、[tokens.md](../design/liyunian-gelv/tokens.md)。句柄清单在 [gelv/ui/src/tokens.rs](../../gelv/ui/src/tokens.rs)，主题文件在 [themes/base.css](../../themes/base.css) 与四份配色文件。

## 先 prepare，再谈渲染：ThemeBundle 到 Theme

有了主题文件，下一步是把它们变成一份可以交给宿主的、不可变的 `Theme`。`ThemeBundle` 描述一套主题输入：一份共享的 base 源、可选的额外共享源，以及四个 profile 源；`ThemeBundle::from_theme_dir` 按仓库约定装配 `base.css` 加四份 `<profile>.css`。

```rust
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::Theme;

fn load_theme() -> Result<Theme, Box<dyn std::error::Error>> {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
    let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;
    Ok(theme)
}
```

示例从仓库根运行，所以路径写成 `"themes"`；如果程序从别的目录启动，把仓库 `themes/` 的实际路径传进去即可，陈列室的 `theme_loader` 用 `CARGO_MANIFEST_DIR` 拼出仓库主题目录，测试里的 `testing::repository_theme` 也替你做这件事。

四个 profile 与主题目录里的文件名一一对应：

| `ThemeProfile` | 文件 | 色彩模式 | 对比度档 |
| --- | --- | --- | --- |
| `Light` | `light.css` | 浅色 | 常规 |
| `Dark` | `dark.css` | 深色 | 常规 |
| `LightHigh` | `light-high.css` | 浅色 | 高 |
| `DarkHigh` | `dark-high.css` | 深色 | 高 |

`Theme::prepare` 不是简单地读文件。它按固定顺序做完这些事：读取并合并 base、额外共享源与 profile 源（后挂载的同名 key 覆盖先挂载的）；对照角色清单检查 106 个必需角色是否齐全、配色角色是否在每个 profile 里各自声明；扫描引用里有没有改名残留；把全部源交给 `TokenStore` 做类型化预热，解析 `var()` 引用、检测环、转换值并缓存；然后检查类型层表达不了的语义规则，例如 `elevation.*` 的表面配对、阴影层数和 `type.*` 引用的字体角色；接着从快照导出 token 清单，最后跑完整的对比度矩阵。任何一步失败都返回带结构化报告的 `ThemeError`，不会交出半份主题。

为什么要把准备和渲染拆开？因为渲染时每一帧都要读颜色、间距、排版，如果那时才去查文件、比较字符串或临时做类型转换，一个拼写错误就可能在窗口已经打开之后才爆出来。格律也没有一张编译期全量表能拦住所有主题文件里的值，所以把“从加载到可用”的控制点放在 prepare：它保证这份主题需要的每一个值都解析、校验、转换完毕，之后渲染只读缓存；类型和角色检查失败发生在开窗之前，而不是画面画到一半。对比度同理：门槛在 prepare 阶段统一检查，而不是等某个组件恰好用到了才想起来。

`Theme` 只是已预热快照的封口包装，克隆很便宜（内部共享同一份快照），但在一个宿主运行期间不变。想同时看导出清单或对比度报告时，用 `bundle.prepare(profile)` 拿到 `PreparedTheme`（里面有快照、清单和各份检查报告），再用 `Theme::from_prepared` 包装；想把四个 profile 一起准备好，用 `bundle.prepare_all()` 拿到 `ThemeCatalog`。切换主题不是修改某个全局变量，而是准备另一份 profile 的 `Theme`，用新主题重新创建宿主。

原理与规格：[tokens.md](../design/liyunian-gelv/tokens.md)（预热与快照）、[theme-metrics.md](../design/liyunian-gelv/theme-metrics.md)（profile、度量与缩放）、[color-surfaces.md](../design/liyunian-gelv/color-surfaces.md) 与 [elevation.md](../design/liyunian-gelv/elevation.md)（对比度与抬升规则）。实现入口在 [gelv/theme/src/prepare.rs](../../gelv/theme/src/prepare.rs)。

## 视图是描述：Element<M>、Box、Text 与布局原语

到视图这一层，数据开始变成“界面长什么样”的描述。`view` 是一个纯函数：它只读 `&S`，每次被调用都重新返回一棵新的 `Element<M>`。`Element<M>` 是不透明、拥有型的值：没有公开字段、变体或节点构造器，页面不能 `match` 它，也不能从内部节点拼出一个来；只能通过原语和组件产生。它实现 `Clone`，但克隆只是共享同一份不可变节点，不是深拷贝，所以组件可以把槽位元素捕获进会重复求值的内容闭包，而不必复制整棵树。`M` 是你的消息类型，满足 `Clone + 'static`。

元素树可以先静态校验：`element.validate()` 是纯函数，按前序深度优先返回第一条可读的 `UiError`，不依赖窗口、主题或运行时。组件在作者写错时（比如按钮标签为空、选项 key 重复）会返回带诊断的 `Element::diagnostic(消息)`，`validate()` 把它报出来；初始视图校验不通过，宿主在开窗之前就返回错误。业务错误（名字为空、保存失败）不走这条通道，它们是应用状态，经字段的 `error` 属性回到界面。

构成元素的原语大致分三组：

### Box：几何原语

`Box` 是唯一的一等几何单位，不泛型、不带消息，只接受 token 句柄与闭集的尺寸规则。它负责背景、边框、圆角、阴影（经 `elevation` 的语义等级）、padding、裁剪、显式定位和子盒排布；子项仍然是 `Box`。它通过 `From<Box> for Element<M>` 嵌进元素树，不产生语义节点。

```rust
let swatch: Element<Msg> = Box::new()
    .width(SizeRule::fixed(tokens::SPACE_10))
    .height(SizeRule::fixed(tokens::SPACE_10))
    .background(tokens::BG_SURFACE)
    .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
    .radius(tokens::RADIUS_5)
    .into();
```

`Box` 适合画一块纯几何的叶子，或者用 `Host::new(theme, scene)` 驱动静态场景；一旦需要把带消息的组件放进来，就用布局原语或容器组件，而不是 `Box::child`。

### Text 与布局原语

`Text` 是排版原语，构造器直接对应七个排版角色：`Text::heading`、`title`、`body`、`bodystrong`、`label`、`caption`、`code`；链式方法 `.tone(TextTone::Secondary)` 选择 `color.text.*` 里的语义色，`.align`、`.wrap`、`.max_lines`、`.overflow` 控制对齐、换行、行数上限和溢出。它经 `From<Text> for Element<M>` 成为元素。

布局原语 `HStack`、`VStack`、`Grid`、`Adaptive`、`SplitPane` 都泛型于 `M`，容器的子元素接受 `impl Into<Element<M>>`，因此可以自由混放 `Text`、组件和其他布局；`Spacer` 是不带类型参数的零内容占位，放进行或列里吃掉剩余空间。几何参数同样只接 token 句柄，尺寸用 `SizeRule::fixed(长度句柄)`、`SizeRule::hug()` 或 `SizeRule::fill(FillWeight::ONE)` 表达。`Frame<M>` 是更低的带样式容器原语，`Surface`、`Button` 这些组件靠它展开；页面通常直接用 `Surface` 或内核组件，而不是自己搭 `Frame`。

为什么视图返回的只是一份描述，而不是立刻算出像素？因为尺寸不是页面单方面决定的：父容器给出可用约束，子项按 `Fixed`、`Hug`、`Fill` 规则在约束里协商，文本还要按主题的字体与换行规则在给定宽度下断行。运行时把元素树挂载成同一套 Box 布局树后做测量和排布；布局有时要跑不止一轮（比如 `Adaptive` 选中的方案变了、焦点滚入改变了滚动偏移、虚拟列表回填了实测高度、文本输入的行数变了），运行时每帧最多做四轮“求值→lowering→布局”直到收敛。命中测试也使用最终布局和有效裁剪，与绘制共用同一份几何。所以你在视图里写的是意图——“沿主轴占满剩余空间”“包住内容”“固定为 8dp”——而不是替排版器算好的像素。

### 把示例的视图写出来

下面几段合起来就是这一篇的小例子；导入按整段示例合并列出，`update`、`main` 与真实窗口测试分别放在后面的「消息、更新与重建」「把页面放进窗口」和「用 ViewSession 验证」三节。

```rust
use std::sync::Arc;

use gelv_components::{
    Button, ControlSize, Element, SizeRule, Surface, Text, TextField, TextInputState, TextTone,
    VStack, box_model::FillWeight, tokens,
};
use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::{MessageSender, Theme, ViewHost};

#[derive(Clone)]
struct AppState {
    draft: TextInputState,
    saved: u32,
    last: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            draft: TextInputState::single_line(),
            saved: 0,
            last: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    /// 输入框里已提交的文本变了；文本本身在 state.draft 句柄里。
    DraftChanged,
    /// 「记下」按钮被激活。
    Save,
}

fn view(state: &AppState) -> Element<Msg> {
    let field = TextField::new("这一刻在想什么", state.draft.clone())
        .description("只保存在这个窗口里，用来记下此刻的念头。")
        .placeholder("写一句就好")
        .size(ControlSize::Md)
        .on_change(Msg::DraftChanged);

    let save = Button::primary("记下")
        .size(ControlSize::Md)
        .disabled(state.draft.text().trim().is_empty())
        .on_press(Msg::Save);

    let status = Text::caption(match state.last.as_deref() {
        Some(last) => format!("已经记下 {} 句；最近一句是「{last}」。", state.saved),
        None => "还没有记下任何一句。".to_owned(),
    })
    .tone(TextTone::Secondary);

    Surface::raised()
        .padding(tokens::SPACE_6)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_4)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(Text::title("快速捕获"))
                .child(field)
                .child(save)
                .child(status),
        )
        .into()
}
```

这里的每一行几乎都能和前面照上号：`Surface::raised()` 选择 raised 抬升等级，表面色、边框与阴影由等级配对的主题角色决定，页面没有传颜色；`.padding(tokens::SPACE_6)` 与 `.gap(tokens::SPACE_4)` 只给长度句柄；`SizeRule::fill(FillWeight::ONE)` 说的是“沿主轴占一份剩余空间的权重”，权重是正整数比例，不是百分比；`Text::title` 与 `Text::caption(...).tone(TextTone::Secondary)` 把排版角色和文本语义色交给 token；`TextField` 与 `Button` 是组件（下一节展开）。整个函数只读 `&AppState`、只返回描述，没有窗口、没有 IO、没有焦点操作。

原理与规格：[component-runtime.md](../design/liyunian-gelv/component-runtime.md) §2–§3、[box-model.md](../design/liyunian-gelv/box-model.md)、[layout-responsive.md](../design/liyunian-gelv/layout-responsive.md)、[typography.md](../design/liyunian-gelv/typography.md)。

## 消息、更新与重建

视图只读状态；唯一能改状态的是 `update`。它收到一条消息，同步修改 `&mut S`，可以顺手使用消息发送句柄，然后返回：

```rust
fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        // 输入框把“已提交文本变了”通知过来；文本本身在 state.draft 这个句柄里。
        Msg::DraftChanged => {}
        Msg::Save => {
            let text = state.draft.text().trim().to_owned();
            if text.is_empty() {
                return;
            }
            state.saved = state.saved.saturating_add(1);
            state.last = Some(text);
            // 直接清空共享句柄，不是调用 view；下一帧视图会读到空输入框。
            state.draft.set_text("");
        }
    }
}
```

现在跟着一次点击走一遍，看看数据怎么绕回来：

1. 用户按下并松开「记下」（或者在焦点上按 Enter），交互原语判定这次激活有效，调用 `Button` 绑定的回调。回调返回的是消息 `Msg::Save`，它不直接改你的 `AppState`。
2. 运行时把这条消息放进先进先出的消息队列。回调不直接调用 `update`，所以组件不会在绘制到一半时改状态。
3. 运行时的下一帧取出一批消息，逐条调用 `update(&mut S, msg, &sender)`。`Msg::Save` 在 `update` 里把计数加一、记下 `last`、清空共享输入句柄。
4. 这一批消息处理完，运行时调用一次 `view(&S)`、静态校验、挂载新树，再布局和绘制。`status` 的文案、按钮的可用状态、输入框里的空文本都在这次重建里出现。
5. 如果 `update` 又发出一条消息（比如它自己调用 `sender.send`，或者投递异步结果），这条消息进入下一批，不在当前调用栈里递归触发 `update`。一帧内可以处理多批、每次重建；但布局与绘制一帧只做一次。每帧最多处理 256 条消息，其余留到下一帧，保证应用自己激发的消息不会把渲染饿死。

输入框这条路径值得多看一眼：`TextField::on_change(Msg::DraftChanged)` 不带文本载荷。已提交的文本一直住在 `state.draft` 这个 `TextInputState` 里，`update` 需要时用 `state.draft.text()` 读它。为什么不让消息把字符串带上来？因为输入框的缓冲区还包含选区、撤销历史和组字会话，它需要跨重建保留，也必须只有一个数据源；消息只说明“发生了什么”。别的组件按各自的载荷形状映射到你的消息。例如状态里有 `notifications: bool`、消息里有 `NotificationsChanged(bool)` 时，开关的 `on_change` 接收一个把 `bool` 映射成消息的函数，元组变体构造器可以直接传：

```rust
Switch::new("新邮件通知")
    .checked(state.notifications)
    .on_change(Msg::NotificationsChanged)
```

对应在 `update` 里是 `Msg::NotificationsChanged(checked) => state.notifications = checked`。选中值、展开状态、`checked` 这些属性都由父层传入，组件只负责报告“请求变成什么”；是否接受、什么时候接受，由你的 `update` 决定，下一次视图再把结果传回去。这就是为什么反馈走下一帧：给组件加一个 `loading` 属性、把字段的 `error` 设成某个状态字符串，界面就会随着下一次重建自动变，组件不需要等待异步，也不需要知道你的业务规则。

状态归谁，到这里应该很清楚了：业务数据和业务规则归 `S` 与 `update`；输入缓冲区、滚动位置这些需要跨重建保留的交互状态归父层句柄；hover、pressed、焦点这些短暂状态归运行时。元素树每次重建都是一棵新树，但父层句柄按句柄身份对齐，其余节点按“父身份 + 子项顺序”的路径、虚拟列表项按稳定 key 对齐，所以状态和焦点不会因为换了一棵描述树就丢掉。

原理与规格：[component-api.md](../design/liyunian-gelv/component-api.md) §4、[component-runtime.md](../design/liyunian-gelv/component-runtime.md) §4。

## 把页面放进窗口：ViewHost 与 MessageSender

视图、消息和更新都准备好了，最后交给宿主入口：

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
    let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;

    ViewHost::new(theme, AppState::default(), view, update)
        .with_app_scale(1.0)
        .run()?;
    Ok(())
}
```

`ViewHost::new(theme, state, view, update)` 接收你准备好的主题、初始状态、纯视图函数和更新函数。`run` 之前在窗口外先做一轮检查：应用缩放是否合法、初始视图的 `validate()` 是否通过、树里的节点是否都可挂载；任何一项失败都直接返回 `Err(UiError)`，不会打开一个空白窗口。运行期间，后续重建的校验失败或渲染基础设施失败会让宿主结束并返回错误；窗口关闭则返回 `Ok(())`，挂载树、消息队列和唤醒回调随之释放。宿主默认应用缩放为 1.0、时钟为 `SystemClock`、减少动态效果为 `ReducedMotion::Full`；需要确定性环境或不同设置时，用 `.with_app_scale(...)`、`.with_reduced_motion(...)`、`.with_clock(...)` 显式传入。

主题是创建宿主时注入的，一个宿主运行期间不变。这和前面“没有全局可变主题”是同一件事：切换 profile 或缩放就是准备新的主题、用新参数重新创建宿主，而不是在运行中的窗口里偷偷替换一个全局值。静态的 `Box` 场景用 `Host::new(theme, scene).with_app_scale(...).run()`，它没有消息循环，适合原语夹具和静态展示；带消息的页面用 `ViewHost`。

`view` 与 `update` 在 UI 线程上运行，`S` 和 `M` 本身不要求 `Send`。跨线程只发生在“投递消息”这一步：`MessageSender<M>` 可克隆，`M: Send` 时它也是 `Send + Sync`，所以 `update` 可以把克隆出来的句柄交给后台线程或执行器。它的 `send` 只做两件事：把消息放进队列，唤醒运行时请求下一帧；从不在调用线程里同步执行 `update`，宿主结束之后投递变成无操作，不会 panic。

如果保存要等一个真实的异步结果，可以给 `Msg` 加上 `Saved`、`SaveFailed`，给状态加上 `saving`，然后在 `update` 里这样回投：

```rust
// update 里的片段（参数写作 sender: &MessageSender<Msg>；Msg 已扩展出 Saved / SaveFailed，AppState 已加上 saving）
Msg::Save => {
    if state.saving {
        return;
    }
    state.saving = true;
    let sender = sender.clone(); // 克隆出来的是同一个消息队列的句柄
    std::thread::spawn(move || {
        // 真实项目里在这里写文件、发请求；成功失败都变成一条消息。
        sender.send(Msg::Saved);
    });
}
```

运行时不提供命令类型、执行器、超时或重试策略：异步怎么启动、失败怎么重试、成功后怎么通知，都是应用自己的事；UI 只看到消息带来的下一次状态。组件侧的 `loading`、`disabled` 是状态到属性的投影，不是“等待组件做完”。

宿主、消息队列与帧调度的细节见 [component-runtime.md](../design/liyunian-gelv/component-runtime.md) §4–§5；`Host` 与 `ViewHost` 的分工见 [gelv/ui/src/host.rs](../../gelv/ui/src/host.rs) 与 [gelv/ui/src/runtime/](../../gelv/ui/src/runtime/mod.rs)。

## 用组件构建界面：构建器语法、状态与焦点

回头看示例里的 `TextField` 和 `Button`。它们的写法遵循同一套三段式：构造函数说“它是什么”，链式方法说“它怎样、发生了什么”，槽位说“里面有什么”。下面这段是形状示例（`dirty`、`saving` 是你状态里的布尔值）：

```rust
Button::primary("保存")
    .size(ControlSize::Md)
    .disabled(!dirty)
    .loading(saving)
    .on_press(Msg::Save)
```

语义变体是闭集构造器（`Button::primary`、`secondary`、`quiet`、`danger`），不是按颜色或形状炸出来的一串类型，也不是 `.blue().rounded().big()` 这种样式链。属性只暴露尺寸、禁用、加载、选中、错误这类语义状态；回调按动作命名：`on_press`、`on_change`、`on_submit`、`on_open_change`、`on_dismiss`、`on_select`。带载荷的动作接收“把载荷映射成消息”的函数（可以直接传元组变体构造器），无载荷动作直接接收消息值。容器用 `.child(...)` 逐个追加异构子元素，`.children(...)` 接收同类型数组或迭代器；有固定语义位置的组件用命名槽位，例如 `Dialog` 的 `body` 和 `actions`。

### 组件替你做了什么

`Button::primary("记下")` 展开成的是一个 `Pressable`：语义角色 `Button`、可访问名称「记下」、禁用与加载时不激活、指针在命中区内按下并在区内释放才激活、Enter/Space 按角色激活、焦点可见时画焦点环、状态变化时用状态层过渡；点击后只返回 `on_press` 给的 `Msg::Save`。`TextField` 组合了字段框架（标签、说明、错误区、必填与禁用语义、label/description/error 关系）和 `TextInput` 原语（文本编辑、选区、IME、光标绘制、滚动到可见、textbox 语义）。这些行为如果每个页面自己拼，既容易不一致，也容易漏掉键盘和无障碍；用内核组件就是把它们一次拿全。

组件本身也只用公开原语，不扩展节点种类，不碰裸颜色或裸尺寸：颜色取 `color.*` 等语义角色，状态变化经 `InteractionState` 交给内容闭包（比如 `Button` 的内容闭包据此选择语义色，hover/pressed 的底色由运行时状态层叠画），圆角、间距、字号各自来自对应 token。这条约束让组件和你的页面站在同一个公开 API 上，也让你能按同样方式写自己的产品组件。

### 什么时候用组件，什么时候用原语

| 你要做的事 | 用什么 | 原因 |
| --- | --- | --- |
| 排列页面、留白、填充、响应式换档、可滚区、可拖分隔 | `HStack`、`VStack`、`Grid`、`Spacer`、`Adaptive`、`ScrollArea`、`SplitPane` 等布局原语 | 只表达排布意图，几何来自 token 句柄，测量交给运行时 |
| 标准控件：按钮、输入框、开关、选择、标签页、列表行、对话框、提示与反馈 | 对应的内核组件 | 变体、状态层、键盘与指针、焦点、无障碍语义都已按约定实现 |
| 表面、分割线、徽标、图标、文本 | `Surface`、`Divider`、`Badge`、`Icon`、`Text` | 表面等级、排版角色与语义 tone 直接映射到主题角色 |
| 把一组界面反复复用成产品组件 | 用组件、布局原语和槽位组合 | 组合出口足够宽；只走公开 API，不新增节点种类 |
| 一个内核组件里没有的自定义交互控件 | 以 `Pressable` 加 `FocusScope` 做骨架，文字和表面用 `Text`、`Surface` 或 `Frame` | 交互状态、激活键、焦点环、语义关系和禁用/加载保护由原语提供，你只写视觉闭包和消息 |
| 一块只由几何构成的叶子、静态夹具 | `Box` | 纯测量/排布/绘制，不产生消息与语义节点 |
| 组件内部展开用的低层容器与浮层节点 | `Frame`、`Popup`、`Modal`、`Tooltip`、`ToastHost`、`TextInput` 等 | 这是组件构造面；页面通常直接使用内核组件，而不是每处手搭 |

页面和产品组件不应该出现裸颜色、裸字号、裸尺寸、裸圆角或底座类型；布局原语只接收几何 token 句柄，颜色、圆角、阴影、动效由组件语义变体决定。如果组合时反复需要绕过公开 API，那通常不是“页面不够灵活”，而是基座缺了一个原语或语义角色：该补的是基座，而不是在页面里开一个样式逃生口。这条取舍背后的目标叫“扇骨少，扇面宽”：语义入口（组件、变体、尺寸、状态、事件、槽位）保持少而稳定，组合出口（布局原语、槽位、闭枚举、普通 Rust 的 `if`/`for`/迭代器）保持宽。

### 焦点为什么能回到原处

以删除确认对话框为例：

```rust
Dialog::new("删除这封邮件？")
    .open(state.confirm_open)
    .body(Text::body("删除后无法恢复。"))
    .actions([
        Button::secondary("取消").on_press(Msg::CancelDelete),
        Button::danger("删除").on_press(Msg::ConfirmDelete),
    ])
    .on_open_change(Msg::DialogOpenChanged)
    .on_dismiss(Msg::DialogDismissed)
```

打开状态是父层持有的 `bool`：父层把它设为 `true`，对话框节点才进入打开流程；打开请求走 `on_open_change(true)`。关闭请求的来源有很多——Esc、外部点击、再次点击触发者、关闭按钮、锚点丢失、程序化关闭（例如父浮层关闭时连带关闭子浮层）——它们统一产生一个 `DismissReason`：组件设置了 `on_dismiss` 时发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；父层收到后把 `open` 写回 `false`。如果父层自己把 `open` 设回 `false`，浮层直接进入退场，不再产生关闭请求。退场、卸载和焦点归还由运行时与浮层原语完成。

焦点为什么能回到打开它的控件？因为焦点从来不在你的 `S` 里，而在窗口级的焦点模型里。模态打开时，运行时记录触发者子树里的第一个焦点目标作为 `opener`（没有触发者时记录打开瞬间的当前焦点），把初始焦点移入内容的第一个可聚焦目标，并在内容的焦点作用域上设置陷阱、把背景设为不可交互。关闭后，焦点模型把焦点还回 `opener`（如果它仍挂载且启用），否则按回退规则落到最近合法祖先或窗口默认焦点。这个过程不需要页面保存焦点 id；页面只负责把 `open` 写对，重建也只换视图描述，不会重置仍然有效的焦点。非模态的弹出层同样把焦点还给触发者，只是不设陷阱。

对话框、浮层、焦点与键盘约定见 [focus-keyboard.md](../design/liyunian-gelv/focus-keyboard.md)、[overlays.md](../design/liyunian-gelv/overlays.md)、[kernel-components.md](../design/liyunian-gelv/kernel-components.md)，API 形式见 [component-api.md](../design/liyunian-gelv/component-api.md) §3 与 §5。

## 用 ViewSession 验证：真实窗口、确定性检查

最后一块拼图是测试。你不想靠肉眼看窗口来确认“保存后计数加一”，也不想在测试里维护一个假的挂载器。`ViewSession` 在真实窗口上驱动和 `ViewHost` 同一套运行时（同一套挂载、消息、焦点、布局与绘制路径），由测试显式注入主题、缩放、减少动态效果和 `ManualClock`，然后把状态、截图、几何和语义树交给你断言。它属于 `gelv_ui::testing`，只有开启 `gelv-ui` 的 `test-support` 特性时才存在；样例在自己的 `dev-dependencies` 里打开它，生产入口不启用。

给示例补一个测试模块：

```rust
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gelv_theme::ThemeProfile;
    use gelv_ui::testing::{self, ViewSession};
    use gelv_ui::{ManualClock, ReducedMotion, UiScale};

    use super::*;

    #[test]
    fn save_records_the_thought() {
        let state = AppState::default();
        state.draft.set_text("把想法记下来");

        let mut session = ViewSession::new(
            testing::repository_theme(ThemeProfile::Light).expect("仓库主题应能准备"),
            UiScale::ONE,
            ReducedMotion::Reduced,
            Arc::new(ManualClock::new()),
            state,
            view,
            update,
        )
        .expect("测试窗口应能打开");

        session.sender().send(Msg::Save);
        let capture = session.capture().expect("捕获失败");

        assert_eq!(session.state().saved, 1);
        assert_eq!(session.state().last.as_deref(), Some("把想法记下来"));
        assert!(session.state().draft.text().is_empty());
        let semantics = capture.semantics.as_ref().expect("语义快照");
        assert!(
            semantics
                .nodes()
                .iter()
                .any(|node| node.name.as_deref() == Some("快速捕获"))
        );
    }
}
```

`testing::repository_theme(ThemeProfile::Light)` 用仓库的 `themes/` 走真实的 `ThemeBundle::prepare`，所以主题错误也会在测试里暴露。`ViewSession::new` 要求 `S` 与 `M` 都是 `Clone + Send + 'static`、`view`/`update` 闭包都是 `Send + 'static`；注入 `ManualClock` 和 `ReducedMotion::Reduced` 让过渡、计时与状态层的行为可重复。`session.sender()` 返回和宿主同一个 `MessageSender`：`send(Msg::Save)` 之后，`capture()` 会先等排队消息处理、重建和绘制稳定，再返回这一帧的捕获；`state()` 给出最近一次命令之后的状态快照。`capture()` 的结果有三样东西：真实窗口截图 `image`、按元素身份路径报告的几何 `geometry`、运行时构建的语义树 `semantics`（`Option<Snapshot>`，根是 `Box`/`Text` 时也有最小语义树）。

几个常用的会话方法：

| 调用 | 作用 |
| --- | --- |
| `session.sender().send(msg)` | 把消息排进队列；异步回投和测试驱动走同一条路 |
| `session.capture()` | 等待稳定后返回 `ViewCapture { image, geometry, semantics }` |
| `session.state()` | 最近一次命令后的应用状态快照 |
| `session.run_script(&InputScript::new().key("tab"))` | 以真实窗口输入路径派发按键、点击、滚轮和指针脚本；每步报告是否被处理以及帧数变化 |
| `session.advance_clock(Duration::from_millis(150))` | 推进注入的时钟并处理到期的过渡、Toast/Tooltip 计时等工作，不真实等待 |
| `session.dispatch_action(&request)` | 经与真实辅助技术动作相同的入口派发语义动作 |
| `session.event_log()` | 会话的命令与脚本步骤日志，失败产物也会引用它 |

键盘和指针可以用脚本走真实输入路径：`InputScript::new().key("tab")`、`.key("shift-tab")`、`.key("enter")`、`.click(x, y)`、`.scroll(x, y, dy)` 等步骤按顺序派发；样例 [form.rs 的测试](../../gelv/samples/tests/form.rs) 先用连续的 `key("tab")` 找到文本输入，再输入字符，最后用 `shift-tab` 回到「保存」并按 `enter`，同时用 `capture().semantics` 检查焦点与语义节点、用几何找到 Toast 并点击它的动作按钮。`capture().geometry` 用元素身份路径（根是 `/`，子项按声明顺序追加 `/index`，`Pressable`/`FocusScope` 的内容子树追加 `/c`，语义包装透明）定位每个节点；`capture().semantics` 可以用来断言角色、名称、状态、焦点与关系。失败时，`ViewCapture::write_failure_artifacts(dir, &expected, &log)` 会写出实际截图、差异图、几何、语义与报告，方便定位。

真实窗口会话有两个使用上的边界：一个测试二进制只能创建一个会话（底层的应用循环不能重入），所以把真实窗口用例单独放在一个 `#[test]` 里，纯状态机的测试不要创建会话；`ViewSession` 自己也只接受 `Send` 的状态与闭包，非 `Send` 的页面状态（例如基于 `Rc` 的 Toast 宿主句柄）要么在 UI 线程里用 `thread_local` 持有，要么改用 `ViewHost` 运行。样例 `samples::form` 就采用了前一种做法。

测试设施、确定性约定与验收方式见 [engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md) 与 [component-runtime.md](../design/liyunian-gelv/component-runtime.md) §5.3；`test-support` 的公开类型在 [gelv/ui/src/testing/](../../gelv/ui/src/testing/mod.rs)。

## 为什么这样分层，以及何时用原语、何时用组件

现在可以把走过的路收拢成一张表：

| 层 | 负责 | 不负责 | 你写页面时怎么碰它 |
| --- | --- | --- | --- |
| `gelv-token` | 句柄、KV 源与 adapter、挂载覆盖、类型化预热、不可变快照 | 哪些 key 算设计角色、对比度、渲染 | 在视图里用 `tokens::*` 句柄；宿主入口经 adapter 和主题层准备快照 |
| `gelv-theme` | 106 个语义角色清单、profile 装配、引用残留、语义规则、对比度、清单导出 | 渲染、页面状态 | 宿主入口调用 `ThemeBundle` 与 `Theme::prepare` |
| `gelv-ui` | 元素树与 `Box` 协议、排版、布局、交互原语、焦点/浮层/滚动/文本输入/语义、宿主与测试扩展 | 业务状态与业务规则、具体组件的语义变体 | 页面用布局原语、`Text`、句柄和 `ViewHost`；做组件时用 `Pressable`、`FocusScope` 等构造面 |
| `gelv-components` | 内核组件与配套类型，全部由公开原语展开，不新增节点种类 | 裸样式、底座类型、业务数据 | 页面最常用的入口 |
| 你的页面 | `S`、`M`、`update`、业务校验、异步与命令、选择主题与 profile | 直接写样式、操作节点、接管焦点与滚动内部 | `view` 与 `update` |

每一道分界都对应一个以后会反复遇到的决定。

**值和语义分开。** `gelv-token` 只知道 key、类型和值，不知道 `color.bg.canvas` 是一条设计角色；哪些角色必须有、颜色怎么配对、对比度够不够，是 `gelv-theme` 的事。这样 token 运行时可以保持通用，主题检查可以独立演进：加一个需要对比度验证的角色、改高对比档的阈值，都不必改句柄或渲染。对页面来说，结果是所有颜色、间距和排版都只有一个家，换 profile、检查对比度、拒绝缺值的主题都在开窗前完成。

**原语和组件分开，组件不享有特权。** `gelv-components` 是独立 crate，只能像你一样用 `gelv-ui` 的公开原语、token 句柄和闭集类型组合组件。这既守住了“公共 API 不出现底座类型、裸样式或节点构造器”的封口，也意味着当你需要组合一个内核没有的控件时，你用的原语和格律自己用的是同一套。如果组件的某个能力只能靠内部后门实现，那说明公开原语还不够，先把原语补对。

**视图是值，运行时持有交互现场。** `view` 每次返回新的 `Element<M>`，运行时从不原地改它；重建时父层句柄按身份对齐，焦点、滚动锚点、hover/pressed 这些短暂状态由运行时按身份保留。于是“从状态重新算一遍界面”就足以保持一个活的界面，不需要你自己同步一份保持型的控件树；旧树里的回调随旧树丢弃，输入只分发给当前挂载的节点，失效回调不会误触发。

**事件向上，数据向下，异步留在应用。** 组件只返回消息，`update` 是唯一改 `S` 的地方；消息队列、批处理和同帧合并由运行时负责，后台结果也经同一个 `MessageSender` 回来。这让组件的职责很小、行为可预测，也让业务逻辑可以脱离窗口在 CPU 上测试；测试环境只需要复用同一个运行时，而不是另写一套模拟。

至于原语和组件的选择，可以压缩成几句话：标准控件和反馈用内核组件；页面结构和响应式用布局原语；反复出现的模式组合成产品组件；需要新的可聚焦、可点击控件时，用 `Pressable` 与 `FocusScope` 搭骨架，视觉用 `Text`、`Surface` 或 `Frame`；纯几何叶子或静态场景才直接写 `Box`。`Frame`、浮层原语和 `TextInput` 这些低层名字是给组件作者用的构造面，页面通常不直接把它们当积木。判断标准很简单：如果你为了让某个组件“看起来对”而想传一个裸颜色、裸圆角或裸像素，那不是用法问题，而是基座缺了一个语义变体、角色或句柄；应该补在基座里，而不是在页面里挖一个逃生口。

分层与 API 准入规则见 [component-api.md](../design/liyunian-gelv/component-api.md) §1–§2、§6–§7 与 [ui-foundation.md](../design/liyunian-gelv/ui-foundation.md) §1、§3。

## 公开模块与重导出地图

写代码时最常见的问题是“这个名字从哪儿导入”。先按角色选 crate：

| crate / 目录 | 负责什么 | 常用入口与名字 |
| --- | --- | --- |
| `gelv-token`（`gelv/token`） | 平台无关的 token 运行时：KV adapter、源、句柄、需求、预热、快照 | `Token<T>`、`TokenStore`、`ThemeSnapshot`、`DemandSet`、`SourceToken`、`KvAdapter`、`CssAdapter`、`JsonAdapter`、`TomlAdapter`、值类型 `Color`/`Length`/`SignedLength`/`Number`/`Duration`/`Easing`/`FontFamily`/`FontStack`/`TextStyle`/`ShadowLayer`/`Elevation`、`TokenError` |
| `gelv-theme`（`gelv/theme`） | 主题语义层：角色清单、主题装配、预热前后的检查、清单导出 | `ThemeBundle`、`PreparedTheme`、`ThemeCatalog`、`ThemeProfile`、`ThemeSource`、`RoleInventory`、`ContrastReport`、`SemanticsReport`、`TokenManifest`、`ThemeError` |
| `gelv-ui`（`gelv/ui`） | 原语、运行时、宿主和测试扩展 | `Theme`、`Element<M>`、`Box`、`SizeRule`、`Text` 与文本类型、布局原语、`Pressable`/`FocusScope`/`InteractionState`、`ViewHost`、`MessageSender`、`Host`、`UiScale`、`Clock`/`ManualClock`/`SystemClock`、`ReducedMotion`、`TextInput`/`TextInputState`、`ScrollArea`/`ScrollState`、`VirtualList`/`VirtualListState`、`Icon`/`IconSize`、`SemanticId`、`AccessibleName`、`UiError` |
| `gelv-components`（`gelv/components`） | 内核组件与配套类型；把页面常用的 `gelv_ui` 原语和类型原样重导出 | 组件见下；`ControlSize`、`IconName`、`DialogSize`、`RadioOption`、`RadioGroupDirection`、`SelectOption`、`TabItem`、`MenuItem`、`MenuEntry`、`TextAreaHeight`、`StatusTone`、`ImageSource`、`ImageFit`；`tokens`、`box_model`、`Element`、`Text`、布局原语、`TextInputState`、`ScrollState`、`SplitState`、`ToastHostState` 等 |
| `gelv-gallery`（`gelv/gallery`） | 可运行的组件陈列室：加载主题、组织分节和场景、提供真实应用接线参照 | `gelv_gallery::{initial_state, update, view, theme_loader, cli, scene}`；可执行入口 `cargo run -p gelv-gallery -- …` |
| `gelv-samples`（`gelv/samples`） | 五个组合样例与真实窗口测试 | `gelv_samples::samples::{form, confirm, editor, mail, workspace}` |

一个典型的页面 crate 会同时依赖 `gelv-components`、`gelv-ui`、`gelv-theme` 和 `gelv-token`；视图文件大多只需 `use gelv_components::{…}`，宿主入口再从 `gelv_ui`、`gelv_theme`、`gelv_token` 取主题、宿主和 adapter。有两个容易混淆的地方：

- `Theme`、`ViewHost`、`MessageSender`、`Host`、`Frame`、`Pressable`、`FocusScope` 没有从 `gelv_components` 重导出，它们在 `gelv_ui` 的根导出里。页面写组件和布局从 `gelv_components` 起手，写宿主入口或在产品组件里用交互原语时，从 `gelv_ui` 导入。
- `gelv_ui::Icon` 是图标名枚举；在 `gelv_components` 里，图标名类型叫 `IconName`（即 `gelv_ui::Icon`），`Icon` 是展示组件，而 `Icon::Close` 这样的关联常量仍然是图标名。`gelv_components::Text`、`ScrollArea`、`SplitPane` 则是从 `gelv_ui` 原样重导出的原语。

`gelv_components` 根导出的内核组件按用途分：展示类是 `Text`（重导出）、`Icon`、`Image`、`Surface`、`Divider`、`Badge`；操作与输入是 `Button`、`IconButton`、`TextField`、`TextArea`、`Checkbox`、`Switch`、`RadioGroup`、`Select`；组织与集合是 `Tabs`、`ListRow`、`ScrollArea`、`VirtualList`、`SplitPane`；浮层与反馈是 `Tooltip`、`Popover`、`Menu`、`Dialog`、`Toast`、`Spinner`、`Progress`，另有挂载 Toast 宿主的 `ToastHost`。每个组件的构造器、变体、状态、槽位和事件以 [kernel-components.md](../design/liyunian-gelv/kernel-components.md) 为准，精确签名和五段样例在 [component_api_samples.rs](../../gelv/components/tests/component_api_samples.rs)。

`gelv_ui` 的公开模块按主题排列如下：

| 模块 | 内容 |
| --- | --- |
| `tokens`、`theme` | 106 个语义角色句柄；`Theme`（已预热快照的封口包装） |
| `element` | `Element<M>`、`validate`、`diagnostic`、`UiError` |
| `box_model`、`layout` | `Box`、`SizeRule`、`Constraints`、`LeafMeasure` 等测量/排布协议；`HStack`、`VStack`、`Grid`、`Spacer`、`Adaptive`、`SplitPane`、`Frame` 及轴、尺寸档、分隔类型 |
| `typography` | `Text`、`TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`、字体目录与测量 |
| `interaction` | `InteractionState`、`Pressable`、`FocusScope`、roving 配置类型，以及任意元素上的语义附着方法 |
| `metrics`、`geometry`、`time` | `UiScale`；`Point`、`Size`、`Rect`；`Clock`、`SystemClock`、`ManualClock` |
| `motion` | `TransitionRuntime`、`StandardTransition`、`ReducedMotion`、`Activity`、时长与缓动角色、过渡视图；`TransitionTiming`、`TransitionTokens` |
| `scroll` | `ScrollState`、`ScrollArea`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`VirtualListState`、`VirtualItemHeight` |
| `text_input` | `TextInputModel`、`Selection`、`EditCommand`、`Composition`、`TextInputState`、`TextInput` |
| `focus` | 平台无关的 `FocusModel`、`KeyDispatcher`、`PointerModel`、焦点目标与按键命令等纯模型 |
| `overlays` | `DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`Popup`、`Modal`、`Tooltip`、`ToastHost`、`ToastHostState`、`ToastId`、`ToastEndReason`、`ToastTone`、定位与宿主模型 |
| `semantics` | `Role`、`Action`、`States`、`Snapshot`、`TreeBuilder`、`ActionRequest`、`SemanticId` 等无障碍语义模型 |
| `image`、`icons` | `ImageSource`、`ImageFit`、`ImageState`、`ImageView`、`fit_image`；`Icon`（图标名）、`IconSize`、`IconGlyph`、`icon_geometry` |
| `runtime` | `ViewHost`、`MessageSender`（根重导出） |
| `testing`（仅 `test-support`） | `ViewSession`、`ViewCapture`、`ViewGeometry`、`InputScript`、`InputReport`、`CapturedImage`、`GeometryReport`、`repository_theme` 等 |

## 延伸阅读

按你接下来想弄清楚的问题挑一篇读：

- 主题文件、句柄、KV adapter、预热与快照的完整规则：[tokens.md](../design/liyunian-gelv/tokens.md)；profile、度量刻度与缩放：[theme-metrics.md](../design/liyunian-gelv/theme-metrics.md)；颜色与表面：[color-surfaces.md](../design/liyunian-gelv/color-surfaces.md)；抬升与阴影：[elevation.md](../design/liyunian-gelv/elevation.md)。
- 盒模型与测量排布：[box-model.md](../design/liyunian-gelv/box-model.md)；布局原语与响应式：[layout-responsive.md](../design/liyunian-gelv/layout-responsive.md)；字体、断行与排版角色：[typography.md](../design/liyunian-gelv/typography.md)。
- 组件调用形式、状态与事件、命名槽位与封口：[component-api.md](../design/liyunian-gelv/component-api.md)；元素树、交互原语、运行时和测试环境：[component-runtime.md](../design/liyunian-gelv/component-runtime.md)；每个内核组件的规格：[kernel-components.md](../design/liyunian-gelv/kernel-components.md)。
- 焦点、键盘与指针：[focus-keyboard.md](../design/liyunian-gelv/focus-keyboard.md)；浮层、模态与 Toast 宿主：[overlays.md](../design/liyunian-gelv/overlays.md)；无障碍语义与动作：[accessibility.md](../design/liyunian-gelv/accessibility.md)；滚动与虚拟化：[scrolling.md](../design/liyunian-gelv/scrolling.md)；文本输入：[text-input.md](../design/liyunian-gelv/text-input.md)；动效：[motion.md](../design/liyunian-gelv/motion.md)。
- 确定性测试、截图/几何/语义回归、性能预算与 API 守卫：[engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md)。
- 可运行的真实参照：[form 样例](../../gelv/samples/src/samples/form.rs)（与这一篇同一条路线，带完整校验、加载、Toast 与测试）、[confirm 样例](../../gelv/samples/src/samples/confirm.rs)（对话框、焦点陷阱与归还）、[workspace 样例](../../gelv/samples/src/samples/workspace.rs)（三栏与响应式）；陈列室的[状态与更新](../../gelv/gallery/src/state.rs)、[根视图](../../gelv/gallery/src/view.rs) 和[入口](../../gelv/gallery/src/bin/gelv-gallery.rs)；组件调用样例 [component_api_samples.rs](../../gelv/components/tests/component_api_samples.rs) 与真实窗口测试 [samples/tests/form.rs](../../gelv/samples/tests/form.rs)。
- 各 crate 的说明与命令：[gelv/ui/README.md](../../gelv/ui/README.md)、[gelv/components/README.md](../../gelv/components/README.md)、[gelv/theme/README.md](../../gelv/theme/README.md)、[gelv/samples/README.md](../../gelv/samples/README.md)、[gelv/gallery/README.md](../../gelv/gallery/README.md)；开发治理脚本（构建锁、日志、文档守卫）见 [scripts/dev/README.md](../../scripts/dev/README.md)。
- 整个设计文档的入口：[docs/design/liyunian-gelv/README.md](../design/liyunian-gelv/README.md)；指南索引：[docs/guides/README.md](README.md)。

主题文件本身也是可读的规格：[base.css](../../themes/base.css) 与四份配色文件。第一次读主题文件时，可以对照 [tokens.md](../design/liyunian-gelv/tokens.md) 的 CSS 方言规则看声明与 key 的对应关系，再看 [ui-foundation.md](../design/liyunian-gelv/ui-foundation.md) 的调用侧纪律，理解为什么页面只拿句柄和语义组件。
