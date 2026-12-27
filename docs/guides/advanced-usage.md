# 进阶用法：让页面在真实压力下可靠

一个页面能渲染、按钮能发消息之后，麻烦通常才刚开始：保存请求晚回来一步，页面已经换了状态；输入框在重建后光标跳回开头；弹窗关闭后焦点落到窗口顶部；一万行的列表每滚一格就把所有行重新造一遍；只是调了一下主题色，开窗前的准备检查就报对比度不达标。这些症状看上去分散，背后却是同一套运行时模型：状态归谁持有，消息怎样排队，重建时按什么认出同一个控件，焦点和滚动由谁维护。

这篇教程面向已经能写出一个可运行页面的你。每一章先描述一个真实处境，再解释机制为什么这样安排，最后给出可操作的写法；想往下追原理，每章开头都有设计文档的入口。代码片段为突出要点会省略部分导入与辅助函数，`Msg`、状态字段等名字沿用前文或按上下文命名。教程导航在[教程索引](README.md)，设计文档总入口在[格律设计文档索引](../design/liyunian-gelv/README.md)。

## 1. 自定义视图：状态放哪里，消息怎样流动

设计文档：[组件运行时](../design/liyunian-gelv/component-runtime.md) · [组件 API 形式](../design/liyunian-gelv/component-api.md)

教程里的第一页只数了一下点击次数；真实页面会有一个页面状态结构、一组消息，以及跨过异步结果的反馈：保存中要禁用字段，失败要显示错误，成功要能看见。先写一个最小的笔记页，把这一整圈跑通，再回头看内部发生了什么。

```rust
use std::path::Path;
use std::sync::Arc;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Button, Element, SizeRule, Surface, Text, TextArea, TextField, TextInputState, TextTone, VStack,
    tokens,
};
use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::{MessageSender, Theme, ViewHost};

#[derive(Clone)]
struct NoteState {
    title: TextInputState,
    body: TextInputState,
    saving: bool,
    saved: bool,
    error: Option<String>,
}

impl Default for NoteState {
    fn default() -> Self {
        Self {
            title: TextInputState::single_line(),
            body: TextInputState::multiline(),
            saving: false,
            saved: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug)]
enum Msg {
    Edited,
    Save,
    Saved(Result<(), String>),
}

fn view(state: &NoteState) -> Element<Msg> {
    let mut form = VStack::<Msg>::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("新笔记"))
        .child(
            TextField::new("标题", state.title.clone())
                .disabled(state.saving)
                .on_change(Msg::Edited),
        )
        .child(
            TextArea::new("正文", state.body.clone())
                .disabled(state.saving)
                .on_change(Msg::Edited),
        )
        .child(
            Button::primary("保存")
                .loading(state.saving)
                .disabled(state.saving)
                .on_press(Msg::Save),
        );
    if let Some(error) = &state.error {
        form = form.child(Text::body(error.clone()).tone(TextTone::Danger));
    }
    if state.saved {
        form = form.child(Text::caption("已保存"));
    }
    Surface::raised()
        .padding(tokens::SPACE_5)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(form)
        .into()
}

fn update(state: &mut NoteState, message: Msg, sender: &MessageSender<Msg>) {
    match message {
        Msg::Edited => {
            // 文本已经写进句柄了；这里只更新由文本派生的页面状态。
            state.saved = false;
            if state.error.is_some() {
                state.error = validate_text(&state.title.text(), &state.body.text());
            }
        }
        Msg::Save => {
            if state.saving {
                return;
            }
            let title = state.title.text();
            let body = state.body.text();
            if let Some(error) = validate_text(&title, &body) {
                state.error = Some(error);
                return;
            }
            state.error = None;
            state.saving = true;
            let sender = sender.clone();
            std::thread::spawn(move || {
                // 换成你自己的保存工作；这里用确定结果演示。
                let result = save_note(&title, &body);
                sender.send(Msg::Saved(result));
            });
        }
        Msg::Saved(result) => {
            state.saving = false;
            match result {
                Ok(()) => state.saved = true,
                Err(error) => state.error = Some(error),
            }
        }
    }
}

fn validate_text(title: &str, body: &str) -> Option<String> {
    if title.trim().is_empty() {
        Some("标题不能为空".to_owned())
    } else if body.trim().is_empty() {
        Some("正文不能为空".to_owned())
    } else {
        None
    }
}

fn save_note(_title: &str, _body: &str) -> Result<(), String> {
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let themes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let bundle = ThemeBundle::from_theme_dir(themes, &adapter);
    let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;
    ViewHost::new(theme, NoteState::default(), view, update).run()?;
    Ok(())
}
```

### 1.1 一次激活怎样走到 update

点击“保存”时，按钮的交互原语在指针路径上被激活，回调返回的 `Msg::Save` 不会立刻调用 `update`，而是进入宿主的先进先出消息队列，由运行时在下一帧取出。`update` 同步修改状态；一批消息处理完，运行时才调用一次 `view(&S)`，随后校验、挂载、重新布局、绘制。后台线程经 `MessageSender::send` 投回来的 `Msg::Saved` 走的是同一个队列。

这条路径决定了页面代码应该长成什么样：

- **`update` 是唯一修改 `S` 的地方。** 在 `update` 里新入队的消息（包括它自己发给自己的）进入下一批，不在当前调用栈里递归触发一次更新；同一批里的多条消息合并成一次重建。一帧之内可以处理多批、重建多次，但只布局和绘制一次；每帧最多处理 256 条消息，超出的留到下一帧，避免自激消息把渲染饿死。
- **异步工作由页面启动，结果以消息回来。** 在 `update` 里克隆 `sender` 交给后台任务，任务结束时 `send` 一条消息；`send` 只入队并唤醒宿主，从不在调用线程同步跑 `update`。`M: Send` 时 `MessageSender<M>` 也是 `Send + Sync`，可以跨线程使用；`M` 不要求 `Send` 时，它只在 UI 线程可用。宿主关闭后，`send` 是无操作。
- **`view` 是显式状态的纯函数。** 它只读 `&S`，不修改状态、不做 IO、不等待异步，也不自己创建句柄。它会被调用很多次（一帧内每一批消息之后都会调用一次），所以让它便宜、确定、无副作用。
- **反馈来自下一次渲染。** 保存中禁用字段、按钮显示 loading、失败显示错误，都是 `update` 改属性、`view` 把这些属性传给组件的结果。组件不等待异步，也不替你执行业务。
- **让消息保持小而可克隆。** `M` 要满足 `Clone`，运行时会在滚动节流、定时器等路径按值克隆它；大载荷放进 `Arc` 或留在状态句柄里，消息只带标识。`on_change`、`on_scroll` 这类不带载荷的回调，就是让应用在 `update` 里读句柄的做法。

保存请求如果可能重叠，结果也可能乱序回来。给消息带上请求编号或读回状态里的标记，在 `update` 里丢弃过期结果；不要假设“最后发出的请求一定最后回来”。同理，页面切换后旧请求的结果仍可能到达——`MessageSender` 属于应用层，消息不会因为发出它的元素已卸载而消失，`update` 要自己判断它现在还该不该生效。

### 1.2 句柄属于父层，短暂状态属于运行时

“为什么输入框的内容在我的重建里丢了”几乎总是同一个原因：状态放错了层。格律把交互状态分成三类，各有明确的主人。

| 状态 | 谁持有 | 例子 | 为什么这样放 |
| --- | --- | --- | --- |
| 需要跨重建保留的可变交互状态 | 页面状态 `S` 里的句柄 | `TextInputState`、`ScrollState`、`VirtualListState`、`SplitState`、`ToastHostState` | 句柄是 `Clone` 的共享引用，页面克隆一份传给组件；重建只重新绑定，不重置缓冲、选区、撤销历史、滚动偏移或拆分比例 |
| 业务选择与开关 | 页面状态 `S` 里的普通值 | 选中的 key、`checked`、`Option<V>`、浮层的 `.open(bool)` | 它们是业务状态的投影；组件只报告变更请求，页面写回后在下一帧传回 |
| 短暂表现与瞬时上下文 | 组件与运行时 | hover / pressed / focus-visible、焦点、roving 活动项、拖拽、滚动条自动显隐、浮层退场进度、Tooltip 延迟 | 它们的生命周期跟控件身份绑定；按身份跨重建保留，不需要页面操心，也不该被页面写进状态 |

具体的句柄由页面在构造状态时创建，之后一直在状态里：

```rust
#[derive(Clone)]
struct EditorState {
    title: TextInputState, // TextField 绑定
    body: TextInputState,  // TextArea 绑定（必须是 multiline）
    scroll: ScrollState,   // 根 ScrollArea 的共享滚动句柄
    split: SplitState,     // SplitPane 的窗格比例
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            title: TextInputState::single_line(),
            body: TextInputState::multiline(),
            scroll: ScrollState::new(),
            split: SplitState::new(SplitRatio::percent(30)),
        }
    }
}
```

这里有两个容易忽略的后果。第一，句柄的克隆不是复制缓冲区：两个 `TextInputState` 克隆指向同一份文本、选区和历史。第二，同一份缓冲区同一时间只能有一个已挂载的可编辑控件绑定它；把同一个 `TextInputState` 同时交给两个已挂载的输入控件，是挂载期诊断（`UiError`），不会静默地让两个框改同一段文本。`Adaptive` 未选中的方案与 `Tabs` 未选中的面板不挂载，也就不会绑定句柄，所以同一句柄出现在互斥的两个分支里是合法的。

`ToastHostState<M>` 比较特别：它内部用 `Rc`，不是 `Send`。放进 `ViewHost` 的页面状态没有问题；但 `ViewSession`（见第 7 章）要求页面状态实现 `Send`，这时样例的做法是把 `ToastHostState` 放在 UI 线程的 `thread_local` 里，页面状态只放可发送的标记（见[样例 confirm.rs](../../gelv/samples/src/samples/confirm.rs)与[form.rs](../../gelv/samples/src/samples/form.rs)开头的 `TOASTS`）。另一种选择是让测试绕开真实 Toast 宿主，只测状态机；哪一种都行，关键是知道约束从哪里来。

想让用户“清空并重新开始”时，也要分清替换句柄与改写句柄：替换 `state.title = TextInputState::single_line()` 会换一份新缓冲区，旧控件上的焦点与选区不再属于新句柄；在原句柄上调用 `set_text` 或 `replace_text_with_history` 则保留缓冲区的身份，输入控件还是原来那个。

### 1.3 重建与身份：运行时怎样认出“还是那个控件”

元素树是描述值，每次重建你得到的都是一棵新树；运行时不会原地改旧树，它按身份把新树上的节点与上一帧的短暂状态、焦点、句柄对起来。身份规则有三条：

1. **绑定父层句柄的控件按句柄识别。** 同一个 `TextInputState`、`ScrollState`、`SplitState`、`VirtualListState`、`ToastHostState` 跨重建、跨 `Adaptive` 方案切换仍是同一个控件。
2. **虚拟列表项按稳定 key 识别。** 实现窗口内同一逻辑位置保持同一 key 时，身份段 `/@<id>` 复用；被回收后再滚回来，元素身份也恢复。选中、活动项、展开与锚点按 key 记录在 `VirtualListState` 里。
3. **其余节点按“父身份 + 声明顺序”识别。** 例如某个容器里的第 0、1、2 个子元素；`Pressable`/`FocusScope` 的内容子树再追加 `/c`。语义 id 不参与身份，它只服务于无障碍关系。

由此得到几条实用判断：

- 在 `view` 里创建句柄，是让输入内容“每次重建都消失”的最常见写法：

```rust
// 不要这样：每次 view 都是一份新的空缓冲区，输入的内容随重建丢失。
fn bad_view(_state: &NoteState) -> Element<Msg> {
    let title = TextInputState::single_line();
    TextField::new("标题", title).on_change(Msg::Edited).into()
}

// 正确：句柄在页面状态里，view 只克隆共享引用。
fn good_view(state: &NoteState) -> Element<Msg> {
    TextField::new("标题", state.title.clone())
        .on_change(Msg::Edited)
        .into()
}
```

- 条件插入的兄弟节点会改变后面节点的声明顺序。如果你在某个可聚焦控件前按条件多出一个不带句柄的兄弟，焦点和短暂状态可能落在另一个节点上，或者按回退规则移动；需要稳定保留焦点与状态的位置，尽量保持结构稳定，或把状态挂到句柄上。
- 列表里的 key 要用数据的稳定标识，不要用会因插入而整体错位的下标；原因与做法在第 4 章展开。
- 焦点只留在仍然挂载且启用的目标上。目标被卸载、禁用或移出可见树时，焦点按回退规则移到最近合法祖先、浮层打开者或窗口默认焦点；`Adaptive` 或 `Tabs` 切到的新分支里如果有绑定同一 `TextInputState` 的输入控件，焦点可以接回它。语义 id 换了不会移动焦点。
- 回调只属于产生它的那棵已挂载树。重建后旧树的回调被丢弃，输入只分发给当前命中或焦点节点；未选分支、被回收的列表项、已关闭浮层与已卸载组件的回调不会再被调用。已经由回调返回并入队的消息仍然有效，所以异步完成消息要在 `update` 里核对当前状态。

### 1.4 作者错误在挂载前就报出来

`Element::validate()` 是纯函数，按深度优先顺序返回视图树里的第一条诊断；它不需要窗口、主题快照或运行时，所以状态机测试可以直接调用它：

```rust
let state = NoteState::default();
view(&state).validate().expect("笔记页的初始视图合法");
```

校验是挂载的事务边界。初始视图在开窗前校验，失败时 `ViewHost::run` 返回可读的 `UiError`，不会挂载一个半成品窗口；运行中后续重建的校验失败会结束宿主并返回错误，不会把非法树画出来。挂载期的诊断走同一条错误通道：同一个 `TextInputState` 被两个已挂载控件绑定、虚拟列表实现窗口里出现重复 key、`TextArea` 收到单行句柄、`SplitPane` 最小尺寸溢出了可用宽度、语义关系指向不存在的节点或自指，都会以 `UiError` 报告。

这条通道只装作者与数据错误。用户没填必填项、保存失败、网络超时，都是应用的业务状态：在 `update` 里写进字段，用组件的 `error`/`invalid` 属性回到界面，不要变成 `UiError`，也不要在 `view` 里 `unwrap()` 用户输入。

## 2. 文本输入：绑定、输入法组字与焦点滚入

设计文档：[文本输入与编辑](../design/liyunian-gelv/text-input.md) · [字段框架](../design/liyunian-gelv/field-framework.md) · [焦点、键盘与指针](../design/liyunian-gelv/focus-keyboard.md)

表单和大文本编辑器是最容易暴露问题的两个场景：用户打了一串中文，提交后字段里只剩拼音；校验提示出现的那一瞬，输入框的内容被重置；用 Tab 走到页面底部的字段时，它被滚动容器挡住，或者被滚到屏幕正中。文本输入的东西看起来很多，真正由页面负责的只有三件事：持有并传入正确的句柄，把已提交变化写回状态，以及让焦点与滚动按运行时规则运转。

### 2.1 句柄、字段与写回时机

单行字段用 `TextInputState::single_line()`，多行字段用 `TextInputState::multiline()`，两种句柄不能混用：把单行句柄交给 `TextArea` 是静态诊断（「TextArea 需要 TextInputState::multiline()，收到单行状态」），把多行句柄交给 `TextField` 同样会被拒绝。字段组件把标签、说明、错误、必填、只读、禁用与语义关系包在输入原语外面，页面只负责传属性与接消息：

```rust
#[derive(Clone)]
struct ProfileState {
    name: TextInputState,
    bio: TextInputState,
    name_error: Option<String>,
}

fn profile_view(state: &ProfileState) -> Element<Msg> {
    VStack::<Msg>::new()
        .gap(tokens::SPACE_3)
        .child(
            TextField::new("显示名称", state.name.clone())
                .description("必填；最多 32 个字符")
                .error(state.name_error.clone())
                .required(true)
                .on_change(Msg::NameChanged)
                .on_submit(Msg::Submit),
        )
        .child(
            TextArea::new("简介", state.bio.clone())
                .height(TextAreaHeight::auto_grow(3, 8))
                .on_change(Msg::BioChanged),
        )
        .into()
}

fn profile_update(state: &mut ProfileState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::NameChanged => {
            // on_change 不携带文本：已提交文本在共享句柄里。
            if state.name_error.is_some() {
                state.name_error = validate_name(&state.name.text());
            }
        }
        Msg::Submit => {
            state.name_error = validate_name(&state.name.text());
        }
        Msg::BioChanged => { /* 需要派生状态时再读 state.bio.text() */ }
    }
}
```

`on_change` 只在**已提交文本**于一次事务后真正改变时发一次：键入的一个字符、一次粘贴、一次输入法提交、一次可撤销的程序替换各算一次；只移动光标、只更新 preedit、窗口大小变化都不发。它不带载荷，因为文本的权威副本在 `TextInputState` 里；更新函数读取 `state.name.text()` 拿到的是不含 preedit 的已提交文本。`TextField` 的单行 Enter 与 `TextArea` 的主修饰键+Enter（Windows 上是 Ctrl+Enter）分别映射到 `on_submit`；多行里的普通 Enter 仍然插入换行。

什么时候用哪种程序写入方式，取决于你要不要保留用户的撤销历史：

| 调用 | 进入撤销历史 | 取消组字 | 触发 `on_change` | 适用场景 |
| --- | --- | --- | --- | --- |
| `set_text` | 否，清空撤销/重做历史 | 是 | 否 | 初始化、从正文同步只读预览、重置草稿 |
| `replace_text_with_history` | 是，作为单个可撤销事务 | 是 | 文本改变时由运行时发一次 | 清除按钮、载入长文、程序化替换用户可见内容 |

注意 `replace_text_with_history` 是“面向用户的程序替换”：它在 `update` 里调用之后，如果文本变了，运行时会再发一次 `on_change` 消息。`update` 里如果已经在同一次处理里改过派生状态，下一批收到 `on_change` 时不要让同一个逻辑再翻转一次，比如不要无条件把刚设置好的 `saved` 又清掉。

编辑本身还有几条边界值得记牢：`read_only(true)` 的输入控件仍可聚焦、选择、复制，但不能修改，不会发 `on_change`；`disabled(true)` 的不接收焦点与编辑，字段错误不显示、说明保留；`clearable(true)` 的 `TextField` 在“有文本且设置了 `on_change`”时显示清除按钮，点击清空并发一次 `on_change`。要展示同一段内容的只读预览，用一个独立的 `TextInputState` 并在 `update` 里用 `set_text` 同步；不要让两个控件绑同一句柄。

### 2.2 输入法：页面不需要自己拼拼音

输入法组字是编辑内核的一部分，不是页面事件。平台送来的组字开始、更新、提交、取消由运行时归一后送进焦点输入控件的 `TextInputModel`：preedit 只存在于组字会话里，以带下划线的组合文本显示，不写入已提交缓冲区，不进撤销历史；提交时把 preedit 作为一次整体事务写入文本与历史，发一次 `on_change`；取消则丢弃 preedit，已提交文本保持不变。组字期间方向键、Enter、Esc 先给输入法，应用快捷键不会被抢；失去焦点时按平台惯例提交或取消，并清理会话，不会留下悬挂的 preedit。候选窗口的位置取自组合起点的光标矩形，所以光标必须先被滚进视野。

页面能影响这件事的地方很少，但每一个都很关键：不要在用户输入过程中替换输入控件的句柄（见第 1 章）；不要自己拦截平台键来“实现”输入法；不要把编辑中的 `TextInputState` 放进每次 `view` 都新建的组件局部变量；校验只针对已提交文本，也就是 `on_change` 读到的那份。运行时会按句柄身份保住焦点、组字会话与光标，重建本身不会打断组字。

测试时要知道一条现实限制：统一输入脚本的 IME 步骤（`ime_set_composition`、`ime_commit`、`ime_cancel`）是显式 no-op，会刷新一帧但 `handled` 为 `false`，不会把文本送进输入控件。组字状态机可以在纯 CPU 测试里用公开的 `TextInputModel` 验证，例如：

```rust
use gelv_ui::text_input::TextInputModel;

let mut model = TextInputModel::new();
model.set_text("abc");
model.set_caret(1);
model.begin_composition();
assert!(!model.update_preedit("ni", Some(1)).text_changed());
assert_eq!(model.text(), "abc", "preedit 不进已提交文本");
let committed = model.commit_composition();
assert!(committed.text_changed());
assert_eq!(model.text(), "anibc");
```

这正是真实窗口测试 [text_input_ime.rs](../../gelv/ui/tests/text_input_ime.rs) 验证的路径；完整的组字、候选切换、失焦提交与取消还要在真实中文输入法环境里操作一遍，脚本与语义快照替代不了那一步。

### 2.3 焦点滚入：让运行时把焦点带到你眼前

用户用 Tab 或字段标签把焦点移到一个输入框时，如果它被外层滚动容器挡住，运行时会找到包含该焦点的滚动链（最内层在前），调用最小必要的滚动让它完整露出来：已经完整可见就不动，只在需要时滚到刚好可见，不会把控件拉到视口正中。这个动作只在焦点目标变化的那一帧发生一次；文本输入的光标与选区滚入走同一套协议，多行输入自己的内部滚动也按这一套处理。

因此，把字段放进 `ScrollArea` 之后，不需要再为 `on_focus` 手写 `scroll_to`：那会和运行时抢同一份 `ScrollState`，也会在布局尚未稳定时滚错位置。要做的只是给出一个确定高度的滚动视口，并把内容按自然顺序排进去：

```rust
fn editor_view(state: &EditorState) -> Element<EditorMsg> {
    let content = VStack::<EditorMsg>::new()
        .gap(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(TextField::new("标题", state.title.clone()).on_change(EditorMsg::TitleChanged))
        .child(
            TextArea::new("正文", state.body.clone())
                .height(TextAreaHeight::auto_grow(6, 14))
                .on_change(EditorMsg::BodyChanged)
                .on_submit(EditorMsg::BodySubmitted),
        )
        .child(TextField::new("备注", state.note.clone()).on_change(EditorMsg::NoteChanged));
    ScrollArea::<EditorMsg>::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(content)
        .into()
}
```

多行输入的高度策略决定它和滚动怎样配合。`TextAreaHeight::rows(n)` 给固定的可见行数；`TextAreaHeight::auto_grow(min, max)` 从最小行数长到最大行数，超过最大行数后内容在输入控件内部滚动。内部滚动有自己的 `ScrollState`，滚轮在输入内容区先滚内部，到了边界再把剩余量交给外层滚动链；外层 `ScrollArea` 的焦点滚入用的是可见光标矩形。完整行为与边界见设计文档[文本输入与编辑](../design/liyunian-gelv/text-input.md)；样例里的长中文编辑页[editor.rs](../../gelv/samples/src/samples/editor.rs)把这几种字段、只读/禁用、错误与滚入放在一页里。

## 3. 浮层：打开状态留在页面，焦点由运行时归还

设计文档：[浮层、锚定与层级](../design/liyunian-gelv/overlays.md) · [焦点、键盘与指针](../design/liyunian-gelv/focus-keyboard.md) · [抬升](../design/liyunian-gelv/elevation.md)

一个文件操作页有“详情”弹出面板、“操作”菜单和“删除…”确认框。写完之后常见两个现象：弹窗一关，焦点居然落到了窗口顶部；或者对话框里再打开一个下拉选择，关闭对话框后菜单还留在屏幕上。浮层里的开关、焦点与层级都不在页面手里，但页面必须按它们的协议配合，事情才会顺。

### 3.1 打开状态是页面的 `bool`，组件只报告请求

`Popover`、`Menu`、`Select`、`Dialog` 的 `.open(bool)` 都来自父层状态，组件自己不会偷改业务状态。打开请求由触发者产生：`Popover` 与 `Menu` 的触发者是页面传进去的元素，所以打开消息写在它的 `on_press` 上；`Select` 把触发控件包在组件内部，由它的 `on_open_change` 报告打开请求；`Dialog` 没有触发者参数，由页面自己的按钮发出打开消息：

```rust
#[derive(Clone)]
struct ConfirmState {
    popover_open: bool,
    menu_open: bool,
    dialog_open: bool,
    deleted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Rename,
    Delete,
}

#[derive(Clone)]
enum Msg {
    PopoverOpen(bool),
    PopoverDismiss(DismissReason),
    MenuOpen(bool),
    MenuDismiss(DismissReason),
    MenuSelected(Action),
    OpenDialog,
    DialogDismiss(DismissReason),
    CancelDelete,
    ConfirmDelete,
}

fn confirm_view(state: &ConfirmState) -> Element<Msg> {
    let details = Popover::new(
        Button::secondary("详情").on_press(Msg::PopoverOpen(true)),
    )
    .open(state.popover_open)
    .content(
        VStack::<Msg>::new()
            .gap(tokens::SPACE_3)
            .child(Text::body("季度报告.pdf"))
            .child(
                Button::secondary("关闭详情")
                    .on_press(Msg::PopoverDismiss(DismissReason::CloseButton)),
            ),
    )
    .placement(OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start))
    .dismiss_on_outside_press(true)
    .focus_content(true)
    .on_open_change(Msg::PopoverOpen)
    .on_dismiss(Msg::PopoverDismiss);

    let menu = Menu::<Action, Msg>::new(
        Button::secondary("操作").on_press(Msg::MenuOpen(true)),
    )
    .open(state.menu_open)
    .items([
        MenuEntry::item(MenuItem::new(Action::Rename, "重命名")),
        MenuEntry::item(MenuItem::new(Action::Delete, "删除")),
    ])
    .on_select(Msg::MenuSelected)
    .on_open_change(Msg::MenuOpen)
    .on_dismiss(Msg::MenuDismiss);

    let dialog = Dialog::new("删除「季度报告.pdf」？")
        .open(state.dialog_open)
        .description("删除后无法恢复。")
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .show_close_button(false)
        .actions([
            Button::secondary("取消").on_press(Msg::CancelDelete),
            Button::danger("删除").on_press(Msg::ConfirmDelete),
        ])
        .on_dismiss(Msg::DialogDismiss);

    // 把 details、menu、dialog 与“删除…”触发按钮排进页面；见样例。
    VStack::<Msg>::new()
        .child(HStack::<Msg>::new().child(details).child(menu))
        .child(Button::danger("删除…").on_press(Msg::OpenDialog))
        .child(dialog)
        .into()
}
```

关闭请求经原语产生一个 `DismissReason`（`Escape`、`OutsidePress`、`CloseButton`、`TriggerActivated`、`AnchorLost`、`Programmatic`），然后走唯一一条关闭消息：设置了 `on_dismiss` 的组件只发 `on_dismiss(reason)`，没设置的只发 `on_open_change(false)`。同一次关闭请求只调用一次回调，打开请求则只走 `on_open_change(true)`。所以页面更新里通常这样写：

```rust
Msg::PopoverOpen(open) => state.popover_open = open,
Msg::PopoverDismiss(_) => state.popover_open = false,
Msg::MenuOpen(open) => state.menu_open = open,
Msg::MenuDismiss(_) => state.menu_open = false,
Msg::MenuSelected(action) => {
    state.menu_open = false; // 选择后由页面关闭菜单
    // ...执行动作
}
Msg::OpenDialog => state.dialog_open = true,
Msg::DialogDismiss(_) => state.dialog_open = false,
Msg::CancelDelete => state.dialog_open = false,
Msg::ConfirmDelete => {
    state.dialog_open = false;
    state.deleted = true;
}
```

`on_dismiss` 更适合需要区分原因的页面：是用户按了 Esc、点了外部，还是锚点被移除了？业务上是否提交、是否撤销，都可以按 `reason` 决定。`Select` 没有 `on_dismiss`，打开与关闭请求都走 `on_open_change`；`Menu` 在设置了 `on_dismiss` 时按“唯一一条关闭消息”的规则只发 `on_dismiss(reason)`。`Menu` 的选择本身只报告选中的 key，关闭它仍是页面在 `update` 里把 `menu_open` 置回 `false` 的结果。

### 3.2 焦点从哪里来，又回到哪里

浮层焦点由焦点模型和浮层宿主共同维护，页面不需要手动 `request_focus`：

- **模态对话框**建立焦点陷阱。打开时，初始焦点取内容里按 lowering 顺序最靠前的启用可聚焦目标；关闭后焦点归还给 `opener`——有触发者的浮层取触发者子树里的第一个焦点目标，`Dialog` 没有触发者槽位，所以回退为打开瞬间窗口里的当前焦点。这就是为什么确认框通常要由正在聚焦的按钮打开：你点“删除…”，按钮先获得焦点，模态随即打开，关闭时焦点自然回到它。如果打开时不巧焦点在别处，关闭后就会回到别处。
- **非模态浮层**不设陷阱。`focus_content(true)` 的 `Popover` 打开时把初始焦点移入内容（样例里内容有一个“关闭详情”按钮）；`focus_content(false)` 只登记焦点作用域、不移动焦点。`Menu` 与 `Select` 打开时把焦点移进面板，方向键、Enter、Esc 按组件的 roving 规则工作；在非模态浮层里按 Tab 离开会被当成关闭请求（`Programmatic`），焦点继续走向窗口里的下一个目标。
- **两处容易忽略的细节**：初始焦点取内容里最靠前的启用可聚焦目标。没有别的可聚焦内容时，它落到 `actions` 的第一个动作上，所以把「取消」放在最前、破坏性动作放在最后；关闭按钮默认不显示（`show_close_button` 默认 `false`），若打开它，它会成为内容里更靠前的可聚焦目标，初始焦点可能落在关闭按钮而不是「取消」上。`dismiss_on_outside_press(false)` 可以防止误点遮罩关掉确认框，但 Esc 仍应保留（`dismiss_on_escape(true)`），否则键盘用户少了退路。
- **关闭动画期间**浮层进入 Closing，不再接受交互；焦点已经按规则归还或转移。过渡结束、宿主移除浮层后，内容里的回调不再收到输入。减少动态效果只会让这一切立即可见，不改变语义与焦点。

普通页面只负责在 `update` 里改 `open`；焦点进入、在浮层内移动与归还都由组件和运行时完成，不需要也不应该手工操作焦点。

### 3.3 嵌套浮层：子层总在父层之上，关闭从子层开始

浮层声明键由整棵元素树里的路径派生，运行时记录父子链。嵌套浮层（例如对话框内容里的 `Select`）的有效层级不低于父链，永远画在祖先之上；输入只送给最上层的相关链。关闭父浮层时，运行时先以 `Programmatic` 关闭全部后代——每个后代各发一次自己的关闭消息——再关闭父浮层。点击外部时只关闭最上层的相关浮层，并把焦点还给它在父内容里的触发者。

嵌套的 `Select` 和普通 `Select` 写法一样，打开标志仍在页面状态里：

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
enum Plan {
    Team,
    Pro,
}

let plan = Select::new(
    "套餐",
    state.plan,
    [
        SelectOption::new(Plan::Team, "团队"),
        SelectOption::new(Plan::Pro, "专业版"),
    ],
)
.open(state.plan_open)
.on_change(Msg::PlanChanged)
.on_open_change(Msg::PlanOpenChanged);

Dialog::new("更改套餐")
    .open(state.dialog_open)
    .body(plan)
    .actions([
        Button::secondary("取消").on_press(Msg::CancelPlan),
        Button::primary("应用").on_press(Msg::ApplyPlan),
    ])
    .on_dismiss(Msg::DialogDismiss);
```

对话框关闭时，`Select` 会收到 `Programmatic` 关闭并发出 `PlanOpenChanged(false)`；页面在 `Msg::PlanOpenChanged` 和 `Msg::DialogDismiss` 里都把 `plan_open` 清掉，下一次打开对话框时下拉列表就不会带着上次的“还开着”状态重新出现。父级关闭后的焦点归还也按层进行：子层把焦点还给它在父内容里的触发者，父层关闭时再把焦点还给父层的 `opener`。

浮层内容支持页面常见子树，包括 `ScrollArea`、`TextInput`、`ImageView`、`SplitPane` 与 `VirtualList`——大选项集的 `Select` 本身就是 `Popup` 里放了一个惰性 `VirtualList`。内容里的焦点目标、滚动链与几何都在内容自己的布局树里计算，再换算到窗口坐标；完整的支持列表与定位规则见[浮层、锚定与层级](../design/liyunian-gelv/overlays.md)。

`ToastHost` 也属于浮层体系，但它不抢焦点：把 `ToastHost::new(状态句柄).on_remove(Msg::ToastRemoved)` 放进页面树，运行时把它提升到 Toast 层。`ToastHostState` 负责队列、可见堆叠、等待与模态暂缓、计时与暂停；交互式 Toast 的动作与关闭按钮追加在窗口焦点顺序末尾，模态打开时退回暂缓区；`ToastTone` 决定公告是礼貌（Polite）还是强提醒（Assertive）。这些细则见[Toast 规格](../design/liyunian-gelv/toast.md)。

## 4. 滚动与虚拟列表：让大内容只做该做的工作

设计文档：[滚动与虚拟化](../design/liyunian-gelv/scrolling.md) · [焦点、键盘与指针](../design/liyunian-gelv/focus-keyboard.md) · [布局与响应式](../design/liyunian-gelv/layout-responsive.md)

收件箱有一万封邮件。你先把所有行塞进 `ScrollArea`，滚动时每帧都要布局、绘制一万行，手指还没松开，帧已经掉下去了；换成 `VirtualList` 后滚动顺了，但把行号当成 key，顶部新到一封邮件时，原本选中的那封变成了前一行，阅读位置也跳了。滚动这一章解决两件事：什么时候只需要一个滚动容器，什么时候要虚拟化；以及虚拟化以后，身份、焦点和滚动位置靠什么保持。

### 4.1 ScrollArea：显式句柄加一条可选的滚动通知

`ScrollArea` 是普通内容的滚动视口，页面持有一个 `ScrollState` 并传进去，运行时会写回视口与内容尺寸、夹取偏移、接入滚轮/键盘/滚动条。它不需要你订阅滚动，除非页面上有东西真的依赖偏移：

```rust
fn inbox_view(state: &InboxState) -> Element<Msg> {
    let rows = VStack::<Msg>::new().child(Text::body("……"));
    let content = VStack::<Msg>::new()
        .gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::title("收件箱"))
        .child(rows);
    ScrollArea::<Msg>::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Auto)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .on_scroll(Msg::Scrolled)
        .child(content)
        .into()
}

fn inbox_update(state: &mut InboxState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Scrolled => {
            // on_scroll 不带载荷；最终偏移随时可以从同一句柄读到。
            state.show_back_to_top = state.scroll.offset().y > 320.0;
        }
        Msg::BackToTop => state.scroll.scroll_to(Point::new(0.0, 0.0)),
    }
}
```

几条行为值得知道：

- 每个区域一个 `ScrollState`，偏移、目标与边界夹取都在这一份状态里；程序化滚动（`scroll_to`、`scroll_to_top`、`scroll_to_bottom`、`scroll_to_animated`）与用户滚动走同一条更新路径，不各维护一份偏移。
- `on_scroll` 只在偏移**实际变化**时触发，由运行时按区域节流，每帧末至多克隆一条消息入队；最后一条到达时，`state.offset()` 已经是准确的新偏移。纯布局夹取导致的偏移收敛不触发 `on_scroll`。因为一条消息就是一次重建，只有真正依赖偏移的界面（回顶按钮、粘性标题、阅读进度）才订阅它。
- 滚轮先给最内层可滚动区域，到达边界后的剩余量交给外层；横向与纵向分别判断，一个轴不能滚不妨碍另一个轴。默认在边界夹住、不反弹，也不设弹性回弹。嵌套 `ScrollArea` 不需要页面写链式逻辑。
- `ScrollBarVisibility::Auto` 在滚动或指针靠近时出现、空闲后按动效淡出，滚动条是 overlay，不占内容布局；`Hidden` 只是不画滚动条，滚轮、键盘与程序化滚动照常有效。
- 焦点进入被遮挡的内容时，焦点滚入由运行时完成（见 2.3）；页面不要在 `on_focus` 里重复调用 `scroll_to`。

### 4.2 VirtualList：只有实现窗口里的项会被创建

`VirtualList<K, M>` 的输入契约是三样东西：逻辑项数量、每个逻辑下标的稳定 key、按下标构建一项元素。运行时只对**实现窗口**里的下标调用 `item` 构建元素，`key_at` 也只为实现窗口按需取 key（按 key 解析选中项时另做一次扫描，见 4.4）；实现窗口是“可见项 ± overscan”再加上固定项（活动项，以及用 `pin_key` 显式固定的项）。被回收的项释放元素、回调与短暂状态，图像解码随卸载取消。

```rust
use std::sync::Arc;

#[derive(Clone)]
struct MailRow {
    id: u64,
    subject: String,
}

#[derive(Clone)]
struct InboxState {
    rows: Arc<Vec<MailRow>>,
    selected: Option<u64>,
    list: VirtualListState<u64>,
}

fn list_view(state: &InboxState) -> Element<Msg> {
    let key_rows = Arc::clone(&state.rows);
    let item_rows = Arc::clone(&state.rows);
    let selected = state.selected;
    VirtualList::<u64, Msg>::new(state.rows.len(), move |index| key_rows[index].id)
        .item(move |index| {
            let row = &item_rows[index];
            ListRow::new(row.subject.clone())
                .selected(selected == Some(row.id))
                .fixed_height(tokens::SPACE_10)
                .on_press(Msg::Select(row.id))
                .into()
        })
        .state(state.list.clone())
        .selected_key(state.selected)
        .item_height(VirtualItemHeight::fixed(tokens::SPACE_10))
        .overscan(4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .into()
}
```

这个形状里有几处选择直接影响正确性：

- **key 用数据的稳定标识，不用下标。** 上例的 `id` 是邮件自己的编号；若用 `index` 当 key，在顶部插入一封邮件后，原来下标 5 的项变成了下标 6，但下标 5 的 key 仍是 5，虚拟列表与运行时会认为“5 号还是那封”，选中、活动项和锚点全部跟着错位。只有在数据永不变动、或永远只在末尾追加的场景（例如五个样例里某些固定的演示列表），下标 key 才勉强成立。
- **行要自己可聚焦。** `ListRow` 带 `on_press` 时是 `Pressable`（`ListItem`），才能成为活动项的焦点落点；不带 `on_press` 的静态行不建立焦点目标，方向键移到它上面时无处停靠。`ListRow::selected(true)` 设置该行的选中态（视觉与语义），`selected_key` 让列表状态知道当前选中哪一项，参与 roving 初始落点与集合语义，两者都要给。
- **默认的列表作用域。** `auto_scope(true)`（默认）在外面包一层 `FocusScope`（`Role::List`，roving 纵向、不环绕、不绑定 Home/End 与 typeahead）；焦点位于列表项内时，运行时在按键分发前拦截 Plain 方向键、Home/End、PageUp/PageDown，只移动活动项并做最小必要滚入，Enter/Space 激活行自身的 `on_press`。列表**没有**列表级激活消息，也没有列表级 `on_scroll`：消息来自行，滚动位置从 `VirtualListState::scroll_state()` 读。`auto_scope(false)` 留给调用方自带作用域的场景（`Select` 展开的列表就是这样）。
- **`.typeahead(标签来源)`** 打开字符键的前缀跳转：标签来源按逻辑下标惰性取 `Option<String>`，`None` 表示跳过该项（禁用），缓冲区 1 秒内有效。不设置时没有行内 typeahead。
- **`.reveal_initial_active(true)`** 在 `selected_key` 作为初始活动项时，让首帧把它滚进视野；默认不滚。

`VirtualList` 用 `VirtualListState<K>` 配的状态是父层持有的同一个共享句柄，不要放进 `view` 里新建。更新数据时，把新的 `Arc<Vec<MailRow>>` 放进状态、让下一帧的 `new(count, key_at)` 看到新的数量和 key；运行时每帧会把惰性 key 来源重新配置到状态上，不需要也不应该手动调用 `set_keys`（那个方法会让状态切回把全部 key 存在内存里的模式，与组件的惰性接线打架）。

### 4.3 高度、锚定与按位置定位

`item_height` 二选一。行高统一时用 `VirtualItemHeight::fixed(token)`：不做实测与回填，布局稳定、成本最低；上例的 `ListRow::fixed_height(tokens::SPACE_10)` 与 `fixed(tokens::SPACE_10)` 保持一致，就不会有任何高度修正。内容由文本换行、图片等决定高度时用 `VirtualItemHeight::estimated(token)`（未指定时的默认是 `Estimated(tokens::SPACE_10)`）：未测项先按估计高度参与总高与偏移计算；实测后按真实高度回填，目标项尚未实测的滚动请求会进入一次 `PendingCorrection`，实测后修正一次，不反复抖动。估计值尽量接近真实平均高度；行高随窗口宽度或字体变化而频繁改变时，修正会变多，锚定的价值也就更大。

锚定模型记录的是“当前第一个可见项的稳定 key + 它顶部相对视口顶边的偏移”（`VirtualListState::anchor()` 返回的 `VirtualAnchor`）。高度回填、实测失效、`set_keys` 带来的数据插入/删除都会按这个锚点补偿偏移：上方插入内容时，锚点项在屏幕上的位置不变；用户本来贴底时，追加内容继续贴底；用户上翻阅读时，追加不把他拉回底部；锚点项被删除时，改选最近的存活可见项，不跳回顶部。锚定可以在模型上打开或关闭（`set_anchoring_enabled`，默认开启），但通常不需要页面去动它。

你要知道组件走的是**惰性 key 源**，与直接调用 `set_keys` 的路径并不完全等价：高度回填的锚定仍然生效；但数据条数变化时，惰性重建只重取锚点而不会像 `set_keys` 那样按旧锚点补偿偏移。也就是说，在阅读中往一个组件驱动的 `VirtualList` 顶部插入邮件，实现会让视口停在原来的像素偏移，而不是停在原来的那一封上。需要顶部插入并保持阅读位置时，不要依赖自动补偿：避免在阅读流里向顶部插入，或在改数据的同时按新增项的高度之和用 `state.scroll_state().scroll_to(...)` 写回新偏移（固定行高时最容易算准）。把 `anchor()` 写进测试，是发现这类跳动最省力的方法。

按位置定位有两条路：

```rust
Msg::JumpTo(id) => {
    // 用页面自己的数据解析下标；数据刚在同一帧变过时，state.list.index_of 查到的还是旧 key 源。
    if let Some(index) = state.rows.iter().position(|row| row.id == id) {
        state.list.scroll_to_index(index, ScrollAlign::Center);
    }
}
Msg::RevealSelected => {
    state.list.reveal_active(); // 把活动项以 Nearest 最小必要地滚入视野
}
```

- `scroll_to_index(index, align)` 支持 `Start`、`Center`、`End`、`Nearest`；`Nearest` 是已完全可见就不动的对齐方式。
- `scroll_to_key(key)` 在文档里的语义是等价于 `Nearest` 的按 key 定位，但实现只查 eager 模式下的 key 列表；组件配置的惰性状态里这份列表是空的，它会直接取消为 `CancelledMissingKey`。先用自己的数据（或数据没有刚在当前帧变过时的 `index_of`）找到下标，再调用 `scroll_to_index`，是可靠的做法。
- 请求状态从 `scroll_request_status()` 读取：`PendingCorrection`（等待目标实测后修正一次）、`Completed`、`CancelledMissingKey`、`CancelledOutOfRange`、`Cancelled`（被新请求、用户滚动或外部动画替代）。要撤销尚未完成的请求用 `cancel_scroll_request()`。目标在数据更新后被删除时，请求明确取消，不会滚到别的项上。
- 程序化滚动会压过锚定直到完成；用户主动滚动也会取消待修正的请求。
- 除了活动项，只有显式固定项不会被回收：`pin_key(key, FixedItemKind::Focus / Ime / OverlayAnchor)` 把某个 key 钉在实现窗口里，`unpin_key` 解除，`is_pinned` 查询。运行时不会自动为“持有焦点”“正在组字”或“带浮层锚点”的行调用 `pin_key`；行内有这类需要驻留的控件（例如行内输入框正在组字、行内打开了一个浮层）时，由页面在相应状态变化时自己调用，并在结束时解除。固定项越多，每帧构建的项越多，只钉真正需要的那几项。

`ScrollRequestStatus`、`FixedItemKind`、`VirtualAnchor` 与 `RealizedItems` 定义在 `gelv_ui::scroll`；`gelv_components` 只重导出了常用的 `VirtualListState`、`VirtualItemHeight`、`ScrollAlign` 等名字，需要这些类型时直接从 `gelv_ui` 导入。

### 4.4 大规模数据下保持便宜的写法

虚拟化只截断“构建元素”这一项成本，页面自己的代码仍然在每一帧跑。几条经验来自性能预算的场景：

- `view` 每帧重建整棵元素树；把大数据集放进 `Arc` 并只克隆 `Arc`，不要每次重建都克隆 `Vec` 或字符串列表。上例的 `key_rows` 与 `item_rows` 是两个 `Arc` 克隆，不复制邮件。
- `key_at` 与 `item` 只对实现窗口调用，但都会在滚动时反复调用；让它们保持 O(1) 的直接下标访问，不要在闭包里做全表查找、排序或格式化大文本。行内的昂贵派生值在 `update` 里算好，或把它做成按 key 缓存的小数据。
- `selected_key` 每次变化会让惰性模型做一次 O(n) 的 `key_at` 扫描来解析逻辑下标；不要每帧都设置一个不同的 `selected_key`，只在选择真的变化时更新它。
- `overscan` 是平滑度与工作量的旋钮：值越大，快速滚动时白屏越少，每帧构建的项也越多；默认 4。先用默认值测，再按实际滚动体验调整。
- 被回收的项会释放元素、回调、短暂状态与未完成的图像解码，所以不要在列表外的状态里为每个逻辑项保留一份不可回收的重对象；按 key 存轻量元数据就够了。

真实样例见邮箱样例 [mail.rs](../../gelv/samples/src/samples/mail.rs)（10,000 项虚拟列表与三栏布局），相关模型测试见 [scroll_list.rs](../../gelv/ui/tests/scroll_list.rs)。

## 5. 主题：先准备，再扩展

设计文档：[Token 运行时](../design/liyunian-gelv/tokens.md) · [主题与度量](../design/liyunian-gelv/theme-metrics.md) · [颜色与表面](../design/liyunian-gelv/color-surfaces.md) · [抬升](../design/liyunian-gelv/elevation.md)

页面里的颜色、字号、间距、圆角、动效时长与层级都写成 token 句柄，值来自一份已经准备好的主题快照。你调了一行 CSS，启动时却得到一条对比度失败；或者产品需要一个新角色、一个新配色档位，不知道要改哪些地方。主题的机制不复杂，但它的检查是有意提前到“开窗之前”的：一旦某个角色缺失、引用错、语义规则不满足或对比度不达标，`prepare` 直接失败，不会把一份半成品主题画到屏幕上。

### 5.1 prepare 做了什么，为什么失败比半成品好

主题输入由 `ThemeBundle` 描述：一份共享的 `base` 源、可选的额外共享源、每个 profile 各自的源。仓库的目录约定是 `themes/base.css` 加上 `light.css`、`dark.css`、`light-high.css`、`dark-high.css`，`ThemeBundle::from_theme_dir` 按 `ThemeProfile::name()` 的文件名自动挂上它们，`CssAdapter` 解释受限的 CSS 自定义属性方言（`--color-bg-canvas` 对应 key `color.bg.canvas`）。

`prepare` 按固定顺序检查，任何一步失败都不会留下部分快照：源可读且格式正确；必需角色清单完整、配色角色在每个 profile 源里各自声明、没有清单外的语义 key 或保留键；引用没有指向已改名的角色；所有角色按类型预热成功（缺失、类型不符、成环、复合字段缺项都在这里报）；语义规则满足；最后才是对比度矩阵。清单里的角色分两种作用域：`color.*` 是 profile 作用域，必须在四个 profile 文件里各自声明，不能从 base 或别的 profile 回退；其余度量、动效、排版与抬升角色是共享角色，在 base 或额外共享源里声明即可。

语义规则是类型系统表达不了的那部分约定：`elevation.flat / raised / overlay / modal` 的 `surface` 必须分别引用 `color.bg.canvas / raised / overlay / modal`；`border` 若存在必须引用 `color.border.*`；`shadow[].color` 必须是登记过的颜色角色；`flat` 的阴影必须零层，其余等级至少两层；`type.*` 的 `font_family` 必须引用 `font.*` 角色。对比度使用 WCAG 2.x 相对亮度：常规档正文 4.5:1、必要图形 3:1，高对比档正文 7:1、必要图形 4.5:1；带 alpha 的前景与状态层先在 sRGB 编码值上做 source-over 合成再测；禁用文字默认只测量、不判定。完整角色表与矩阵在[颜色与表面](../design/liyunian-gelv/color-surfaces.md)与[Token 运行时](../design/liyunian-gelv/tokens.md)。

需要看是哪一项失败时，先用 `bundle.prepare(profile)` 拿到 `PreparedTheme` 或 `ThemeError`，而不是直接 `Theme::prepare`：

```rust
let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
match bundle.prepare(ThemeProfile::DarkHigh) {
    Ok(prepared) => {
        // 通过时报告也保留下来：contrast_report / semantics_report / manifest。
        let checks = prepared.contrast_report().checks().len();
        println!("{checks} 项对比度检查全部通过");
        let theme = Theme::from_prepared(prepared);
        // 把 theme 交给 ViewHost 或测试会话。
    }
    Err(error) => {
        // Display 会给出角色 key、层叠背景、实测比值与门槛等可读信息。
        eprintln!("主题未通过准备检查：{error}");
    }
}
```

`Theme` 是不可变的已预热快照，主题在宿主创建时注入，一个宿主运行期间不变。需要切换 profile 时，为新的 profile 准备一份 `Theme` 并重建宿主（“跟随系统外观”因此要在创建宿主之前选好 profile）。这也解释了为什么测试会在每个 profile 上分别准备主题：没有“当前主题”之类的全局状态。

### 5.2 新增一个语义角色

先分清你要加的是“产品自己的角色”还是“标准角色”。产品专用的角色可以在应用侧扩展清单：用 `RoleInventory::standard()` 作为起点，`try_with_extra(Role::new(key, family, kind, scope))` 追加，再用 `ThemeBundle::with_inventory` 换进 bundle；句柄用公开的 `Token::new` 构造，类型与 `RoleKind` 对应。

```rust
use std::sync::Arc;

use gelv_theme::{Role, RoleFamily, RoleInventory, RoleKind, RoleScope, ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::Theme;

const SURFACE_ACTIVE: Token<Color> = Token::new("color.bg.surfaceactive");

let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
let inventory = RoleInventory::standard()
    .try_with_extra(Role::new(
        "color.bg.surfaceactive",
        RoleFamily::Color,
        RoleKind::Color,
        RoleScope::Profile,
    ))
    .expect("新角色 key 合法且没有与标准角色重复");
let bundle = ThemeBundle::from_theme_dir("themes", &adapter).with_inventory(inventory);
let catalog = bundle
    .prepare_all()
    .expect("新增角色后的四个 profile 都通过检查");
let theme = Theme::from_prepared(
    catalog
        .get(ThemeProfile::Light)
        .expect("light profile 已准备")
        .clone(),
);
```

然后在这份主题的每个 profile 源里声明它（`RoleScope::Profile` 的颜色角色四个文件都要有；如果声明为 `Shared` 的长度、时长等角色，放在 `base.css` 即可）：

```css
:root {
  --color-bg-surfaceactive: #e4f0ff;
}
```

几条约束：key 的首段必须与 `RoleFamily` 一致，重复 key 或非法 key 在 `try_with_extra` 时就被拒绝；落在语义命名空间（`color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、`layout`、`font`、`type`、`elevation`）里却不在清单中的 key 会报未登记角色，调色板等原料要放在 `palette.*` 这类非语义命名空间。对比度矩阵按固定的标准角色组合生成，不会因为你在清单里追加了角色就自动检查它——给新角色的实际前景/背景组合补一条 `Srgb::contrast_ratio` 测试，或者沿用 5.4 的写法。

如果要加的是进入格律标准清单的角色，改动面更大，顺序是：先在对应设计文档登记并说明值种类与作用域；在 `gelv/theme/src/role.rs` 的角色清单里加一项；在 `gelv/ui/src/tokens.rs` 里加同名 key 的 `Token` 句柄；在 `themes/base.css` 或四个 profile 文件里给值；同步文档守卫 `scripts/dev/check-docs.ps1` 里的角色计数与相关一致性测试。`gelv/ui/src/tokens.rs` 的注释也是同样的顺序：先文档，再清单，再句柄。

### 5.3 新增一个 profile

profile 是两条轴的组合：颜色模式（亮/暗）与对比度（常规/高）。`ThemeProfile` 是闭集枚举：`ALL` 的顺序、`name()` 与 `themes/<name>.css` 的文件名、`color_mode()`、`contrast()`（决定用哪一档 WCAG 门槛）都在 `gelv/theme/src/profile.rs` 里写死。新增一个 profile 意味着同时改枚举、目录装配所需的文件名、所有按 profile 遍历的测试与陈列室的 4×4 主题×缩放矩阵（以及它们的截图/几何/语义基线），还要在新增的配色文件里完整声明全部颜色角色。它不是“往 themes 里丢一个 CSS 文件”那么轻。先问自己：要变的是配色档位（改现有 profile 的角色值，或加一个角色），还是真的需要一个新的模式×对比度组合？只有后者才值得动 `ThemeProfile`。

### 5.4 对比度与语义门槛由谁守住

主题自身能表达的检查由 `prepare` 守着；组件特有的前景/背景组合还要在测试里补。陈列室的[contrast.rs](../../gelv/gallery/tests/contrast.rs)就是一个可直接照抄的例子：它在四个 profile 上准备主题，断言 `contrast_report()` 没有失败项，再用 `Srgb::from_color(...).contrast_ratio(...)` 锁定 Text/Icon/Button 实际使用的一组对子（常规 ≥ 4.5，高对比 ≥ 7.0）。

```rust
use gelv_theme::{Srgb, ThemeProfile};
use gelv_ui::tokens;

let theme = testing::repository_theme(ThemeProfile::DarkHigh).expect("仓库真实主题");
let ratio = Srgb::from_color(theme.snapshot().get(tokens::TEXT_PRIMARY))
    .contrast_ratio(Srgb::from_color(theme.snapshot().get(tokens::BG_SURFACE)));
assert!(ratio >= 7.0, "高对比档正文对比度 {ratio:.2} 低于 7:1");
```

改主题或加角色后至少跑这三类守卫：`cargo test -p gelv-theme`（真实主题、角色清单、语义规则与对比度）；`cargo test -p gelv-gallery --test contrast`（组件代表性组合）；以及 `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1`（标准 token key、根导出名、内核组件名，以及设计文档、教程、过程记录与入口索引文档的本地链接和入口链接的交叉核对）。标准角色的增删会改变这个脚本期望的计数；如果新增了公开导出，还要同步 `gelv/ui/tests/api_surface.rs` 与 `gelv/components/tests/api_surface.rs` 的导出快照与 `compile_fail` 样例（见[工程基座](../design/liyunian-gelv/engineering-foundation.md) §6）。

## 6. 语义与无障碍：让界面能被读出，也能被替代操作

设计文档：[无障碍契约](../design/liyunian-gelv/accessibility.md) · [焦点、键盘与指针](../design/liyunian-gelv/focus-keyboard.md) · [组件运行时](../design/liyunian-gelv/component-runtime.md)

用键盘走一遍表单，再用读屏或 Windows UI Automation 看同一个表单，通常会发现两类问题：自制的筛选标签在语义树里没有名字，读屏只念出一个“按钮”；状态文本每秒变一次，辅助技术被反复打断。格律在每一帧从已挂载的元素与最终布局几何构建一棵语义树，用闭集的角色、状态、动作与关系描述它，再把语义动作送回与指针、键盘相同的命令入口。页面通常不写语义 id——内核组件已经写好了；当你封装自己的产品组件或组合出组件没覆盖的控件时，才需要接上这一层。

### 6.1 名称：可见文本优先，没有可见文本就显式给

有可见文本的控件用文本作名称；没有可见文本的控件通过 `AccessibleName` 给出非空名称。`IconButton::new(Icon::Close, "关闭")`、`Image::new(source, "封面图")` 接收 `impl Into<AccessibleName>`；字面量走 `From`，空或仅空白会在构造期 panic，动态文本走 `AccessibleName::new` 拿一个 `Result`，自己决定失败时的回退：

```rust
use gelv_components::{AccessibleName, Icon, IconButton};

let name = AccessibleName::new(format!("关闭 {title}"))
    .unwrap_or_else(|_| AccessibleName::from("关闭"));
IconButton::new(Icon::Close, name).on_press(Msg::Close);
```

纯装饰的图标与插图用装饰性构造（`Image::decorative(source)`、图标的装饰性默认），不进入语义树；信息性图像必须给替代文本，信息性图标必须给名称。字段标签的“可见名称”由组件写入，`show_label(false)` 时标签节点省略，但名称仍来自标签参数；不要只靠 placeholder 当标签。

### 6.2 关系：相对 id 在最近的语义作用域里解析

组件替你把标签、说明、错误与输入之间的关系建好了（`TextField`、`TextArea`、`Select` 等的 `description`、`error`、`required` 与字段框架一起生成 `labelled_by` / `described_by` / `error_message`）。只有在用底层原语自己拼字段、或做组件没有覆盖的组合时，才需要手动写相对语义 id：

```rust
use gelv_ui::semantics::Live;
use gelv_ui::{Element, Text, TextInput, VStack, tokens};

let label = Element::from(Text::label("备注")).semantic_id("note-label");
let mut input = TextInput::<Msg>::new(state.note.clone())
    .name("备注")
    .placeholder("可留空")
    .semantic_id("note-input")
    .labelled_by("note-label")
    .described_by("note-hint")
    .on_change(Msg::NoteChanged);
if state.note_error.is_some() {
    input = input.invalid(true).error_message("note-error");
}
let hint = Element::from(Text::caption("最多 120 个字符")).semantic_id("note-hint");
let mut column = VStack::<Msg>::new()
    .gap(tokens::SPACE_1)
    .child(label)
    .child(input)
    .child(hint);
if let Some(error) = &state.note_error {
    column = column.child(
        Element::from(Text::caption(error.clone()))
            .semantic_id("note-error")
            .semantic_live(Live::Polite),
    );
}
let field: Element<Msg> = Element::from(column).semantic_scope();
```

关系与 id 的规则是：语义 id 是相对标识，只在最近的 `semantic_scope()` 内解析；把可重复的字段包进自己的作用域，就能在多个实例里复用同一组相对 id。关系目标必须存在且不自指，否则是挂载期诊断；带 `error_message` 关系的节点必须同时带 `invalid=true`，所以上例只在有错误时才设置 `invalid` 与 `error_message`，无错误时连错误节点都不创建。`semantic_id` / `semantic_scope` / 关系附着在任意 `Element<M>` 上（语义包装是透明的，不增加布局或身份段），`Pressable`、`FocusScope`、`TextInput` 也有同名方法转发到同一份属性。组件的字段实现是这套写法的现成参考：可以在 [fixtures_runtime.rs](../../gelv/ui/tests/fixtures_runtime.rs) 看到完整的手拼字段与关系断言。

### 6.3 角色、状态、动作与 live region

角色决定辅助技术怎样称呼和操作一个节点，状态与动作从同一份 `Pressable`/`FocusScope` 属性换算：`role` 决定激活键与可用动作（按钮的 Enter/Space、复选的 Toggle、组合框的 Expand/Collapse 等），`disabled`、`loading`、`selected`、`checked`、`required`、`read_only`、`invalid`、`expanded`、`value` 写入语义状态，`on_press` 是激活入口。页面不手写“动作列表”：把角色和属性给对，动作会随角色出现，并通过与指针、键盘相同的命令路径执行。

如果内核组件不够用、要自己封装产品组件，用公开的交互原语补齐语义，而不是只画一个看起来像按钮的容器：

```rust
use gelv_ui::semantics::Role;
use gelv_ui::{Element, Frame, InteractionState, Pressable, Text, TextTone, tokens};

fn filter_chip(label: &str, selected: bool, message: Msg) -> Element<Msg> {
    let text = label.to_owned();
    Pressable::new(move |state: InteractionState| {
        let background = if selected {
            tokens::ACCENT_DEFAULT
        } else if state.hovered() {
            tokens::BG_SUBTLE
        } else {
            tokens::BG_SURFACE
        };
        let tone = if selected { TextTone::OnAccent } else { TextTone::Secondary };
        Element::from(
            Frame::row()
                .padding_x(tokens::SPACE_3)
                .padding_y(tokens::SPACE_1)
                .radius(tokens::RADIUS_FULL)
                .background(background)
                .child(Text::label(text.clone()).tone(tone)),
        )
    })
    .role(Role::Button)
    .name(label)
    .selected(selected)
    .on_press(message)
    .into()
}
```

内容闭包按 `InteractionState` 选基础语义色，状态层与过渡由运行时叠画，你不需要在闭包里自己处理 hover 权重；`FocusScope` 用于成组的 roving 焦点与组语义（`RadioGroup`、`Tabs`、`Menu`、`ListBox` 都这样组成），多数页面直接用这些组件即可。

实时播报用 `semantic_live(Live::Polite)`（一般信息）或 `Live::Assertive`（紧急且可能打断用户）。闭集角色里没有独立的 LiveRegion 角色，播报以 `Role::Text` 加 `states.live` 表达：字段错误消息、结果状态文本用 Polite，Toast 由 `ToastTone::live()` 决定语气（info/success/warning 温和，danger 强提醒）。播报的纪律和视觉同样重要：只在结果发生变化时播报；不要对每次击键、滚动、悬停或每一帧 loading 写 live 区域；同一个事件只由一个地方负责播报——字段错误归字段，Toast 归 Toast 宿主，页面不要再包一层 live 区域重复宣布。

### 6.4 平台桥与真实 UIA

平台桥在适配层内，把语义树映射到 AccessKit / Windows UI Automation：角色、名称、描述、值、状态、动作与物理像素 bounds 都在这里转换，`Dialog` 以带名称的顶层窗口语义出现。GPUI 只在窗口存在活动的 UIA 客户端或读屏时构建并发送这棵树，所以无人监听的普通运行不会为语义树的平台发送付代价；语义快照则每帧由格律自己的语义构造层产出，供测试与诊断使用，不依赖平台测试工具。

平台侧有几条需要知道的行为边界：UIA 的焦点只跟随 GPUI 的根节点，经合成节点挂入的语义节点不能成为 GPUI 的 `FocusedElement`；UIA 侧没有独立的 Dismiss、Increment、Decrement 模式动作，它们由键盘或关闭按钮走同一命令入口；`ScrollArea` 的键盘滚动焦点目标与语义节点是两回事，`accessibility.md` 的实现机制一节列了覆盖边界。测试语义时用 `ViewSession` 的语义快照与动作派发（`ActionRequest` → `dispatch_action`）检查角色、名称、状态、关系与动作结果；要验证真实读回，用 [uia_readback.ps1](../../scripts/uia/uia_readback.ps1) 对运行中的进程读 UIA 树并执行 Focus/Invoke/Toggle/SetValue，真实窗口冒烟测试在 [uia_gate.rs](../../gelv/ui/tests/uia_gate.rs)（标记为 `#[ignore]`，需要桌面 Windows 与 UIAutomationClient）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/uia/uia_readback.ps1 -ProcessId <pid>
cargo test -p gelv-ui --test uia_gate --features test-support --locked -- --ignored --nocapture
```

语义动作走的是与键盘、指针相同的路径，所以在测试里派发一次 `Invoke` 或 `SetValue`，等价于用户执行了那个动作：

```rust
use gelv_ui::semantics::{Action, ActionOutcome, ActionRequest, ActionValue, Role};

let capture = session.capture().expect("捕获");
let snapshot = capture.semantics.as_ref().expect("语义快照");
let save = snapshot
    .nodes()
    .iter()
    .find(|node| node.role == Role::Button && node.name.as_deref() == Some("保存"))
    .expect("保存按钮在语义树里");
let outcome = session
    .dispatch_action(&ActionRequest::new(save.id.clone(), Action::Invoke))
    .expect("语义动作派发");
assert_eq!(outcome, ActionOutcome::Handled);

// 带值的 SetValue 写入输入控件，走的是和 UIA ValuePattern 相同的入口。
let snapshot = session.capture().expect("捕获").semantics.expect("语义快照");
let note = snapshot
    .nodes()
    .iter()
    .find(|node| {
        matches!(node.role, Role::TextInput | Role::MultilineTextInput)
            && node.name.as_deref() == Some("备注")
    })
    .expect("备注输入框在语义树里");
let outcome = session
    .dispatch_action(
        &ActionRequest::new(note.id.clone(), Action::SetValue)
            .with_value(ActionValue::Text("新的备注".to_owned())),
    )
    .expect("SetValue 派发");
assert_eq!(outcome, ActionOutcome::Handled);
assert_eq!(session.state().note.text(), "新的备注");
```

6.2 里的输入控件用 `.name("备注")` 命名，这里按角色与名称找到它，不需要记住 `semantic_scope()` 之后生成的具体节点 id。`dispatch_action` 与真实窗口的 AccessKit/UIA 动作共用同一个语义校验与命令入口，返回 `Handled` 或 `Rejected`，下一次 `capture().semantics` 会反映新状态。被禁用、位于不可见浮层或 inert 子树里的节点会被拒绝，不需要页面自己再判断一遍。

## 7. 确定性测试：写一次，反复验证同一条路径

设计文档：[工程基座](../design/liyunian-gelv/engineering-foundation.md) · [组件运行时](../design/liyunian-gelv/component-runtime.md)

页面手动试过一遍就算好，是另一个常见起点；接下来每次改一行布局、换一个主题，你都得重新点一遍，而“本机能跑”掩盖不了别的缩放档位已经截断文字。格律的测试环境把页面当时的状态变成可重复的输入：真实窗口、固定字体、注入的时钟与缩放，以及一套从截图、几何到语义树的读回接口。

### 7.1 CPU 测试与真实窗口测试各管一半

不需要窗口就能测的，尽量留在 CPU 测试里：更新函数的状态机（用真实消息序列驱动 `update`，断言状态与日志）、`view(&state).validate()`、主题 `prepare`、`TextInputModel` 的编辑与组字、虚拟列表模型的定位与锚定。它们是毫秒级的测试，能在改动前就把逻辑错误抓出来。真实窗口测试负责只有渲染与输入路径才能证明的事：焦点移动、命中、键盘与指针激活、滚动链路、语义树、截图与几何。

真实窗口测试通过 `gelv_ui::testing` 下的 `ViewSession` 驱动，需要给 `gelv_ui` 打开 `test-support` 特性（页面 crate 的 `[dev-dependencies]` 里写 `gelv-ui = { path = "../ui", features = ["test-support"] }`）。`ViewSession` 在独立 UI 线程上运行与 `ViewHost::run` 相同的 `RuntimeCore`、消息唤醒泵与窗口，固定 1280×800 逻辑视口，显式注入主题、有效 `UiScale`、`ReducedMotion` 与 `Arc<ManualClock>`。

使用前记住两个约束。其一，一个测试二进制只能创建一个会话：GPUI 的应用循环不可重入，同一个 `tests/*.rs` 文件里的多个 `#[test]` 不能各自开一个会话。把一条真实用户流放进同一个测试函数，或者拆成多个测试文件（每个文件是独立的测试二进制）；同一个会话里可以反复 `run_script`、`capture`、`advance_clock`。其二，`ViewSession::new` 要求页面状态 `S` 与消息 `M` 是 `Clone + Send`，两个闭包是 `Send`：`ToastHostState` 这类含 `Rc` 的句柄不能放进状态，样例把 Toast 宿主放进 UI 线程的 `thread_local`，让状态保持 `Send`（第 1.2 节讨论过这个取舍）。生产入口 `ViewHost` 没有 `Send` 约束。

### 7.2 一个完整的真实窗口测试

下面用一个只有一个按钮的小页面串起测试的常用动作：准备主题、创建会话、捕获初始帧、用输入脚本按 Tab 和 Enter、捕获操作后的语义与几何、派发语义动作、与截图基线比较并在失败时写产物。

```rust
use std::sync::Arc;

use gelv_components::box_model::FillWeight;
use gelv_components::{Button, Element, SizeRule, Surface, tokens};
use gelv_theme::ThemeProfile;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{Action, ActionOutcome, ActionRequest, Role};
use gelv_ui::testing::{self, InputScript, ViewSession};
use gelv_ui::{ManualClock, MessageSender, UiScale};

#[derive(Clone, Default)]
struct State {
    pressed: bool,
}

#[derive(Clone)]
enum Msg {
    Pressed,
}

fn view(state: &State) -> Element<Msg> {
    Surface::flat()
        .width(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_4)
        .child(
            Button::primary(if state.pressed { "已按下" } else { "按下" }).on_press(Msg::Pressed),
        )
        .into()
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Pressed => state.pressed = true,
    }
}

#[test]
fn button_is_reachable_by_keyboard_and_updates_its_semantics() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题");
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        State::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    let idle = session.capture().expect("初始捕获");
    let button = idle
        .semantics
        .as_ref()
        .expect("语义快照")
        .nodes()
        .iter()
        .find(|node| node.role == Role::Button && node.name.as_deref() == Some("按下"))
        .expect("按钮在语义树里有角色和名称");
    let button_id = button.id.clone();

    let report = session
        .run_script(&InputScript::new().key("tab").key("enter"))
        .expect("输入脚本应执行成功");
    assert_eq!(report.steps.len(), 2);
    assert!(session.state().pressed, "Enter 触发了按钮消息");

    let after = session.capture().expect("操作后捕获");
    assert!(after.geometry.node("/").is_some(), "根节点几何可用");
    let snapshot = after.semantics.as_ref().expect("语义快照");
    let button = snapshot.node(button_id.as_str()).expect("按钮仍在语义树里");
    assert_eq!(button.name.as_deref(), Some("已按下"));
    assert!(button.states.focused && button.bounds.is_some());

    let outcome = session
        .dispatch_action(&ActionRequest::new(button_id, Action::Invoke))
        .expect("语义动作派发");
    assert_eq!(outcome, ActionOutcome::Handled);

    let baseline = "target/my-page-baselines/pressed.png";
    // 第一次先运行 testing::save_png(baseline, &after.image)，再把基线文件纳入版本管理。
    let expected = testing::load_png(baseline).expect("基线图");
    if testing::diff_images(&expected, &after.image).diff_pixels != 0 {
        after
            .write_failure_artifacts(
                "target/my-page-failures/pressed",
                &expected,
                session.event_log(),
            )
            .expect("写失败产物");
        panic!("画面与基线不一致");
    }
}
```

这段代码里每个调用背后都有一个可查的约定：

- `ViewSession::sender()` 返回可克隆的消息句柄，可以从后台线程投递（`M: Send` 时）；`session.state()` 是最近一次命令后的克隆快照；`event_log()` 记录脚本步骤、时钟推进与动作派发，失败时作为日志写进产物。
- `InputScript` 的链式方法覆盖真实输入路径：`key`（`Keystroke::parse` 语法，如 `tab`、`enter`、`space`、`a`、`ctrl-a`）、`click`、`scroll`、`move_to`、`hover`、`pointer_down`、`pointer_up`、`ime_set_composition`、`ime_commit`、`ime_cancel`。`run_script` 每步之后等待运行时空闲，报告 `handled` 与 `frames_before`/`frames_after`；可以用帧数的差值验证“这一步确实触发了重建”或“无输入时没有多画帧”，而页面是否真的变化，以 `state()` 与语义快照为准。IME 的三个步骤是显式 no-op（`handled=false`），不会把文本送进控件。
- 点击坐标是 dp，来自最终布局。不要把坐标写死成魔法数：先 `capture()` 拿到几何，用 `geometry.node(path).border_box` 的中心作为输入坐标，改布局时测试才不容易脆断。几何路径由声明顺序与结构决定（见 7.3），对较深的结构优先按语义角色与名称找节点。
- 需要推进时间（Toast 计时、过渡完成、程序化滚动动画）就调用 `advance_clock(Duration)`，它推进注入的 `ManualClock` 并让运行时处理到期工作；测试不 `sleep` 真实时间。基线场景用 `ReducedMotion::Reduced` 让过渡立即到达目标；要验证动画中间帧时用 `ReducedMotion::Full` 配合手工推进时钟。
- `capture()` 在读取前等待已排队消息与帧稳定；`ViewCapture { image, geometry, semantics }` 三样一起给。`write_failure_artifacts(dir, expected, log)` 写 `actual.png`、`diff.png`、`geometry.json`、`semantics.json`（语义不可得时为 `null`）、`report.txt`，并返回 `ImageDiff`。

### 7.3 几何与语义怎么读

`ViewGeometry` 按元素身份路径报告逻辑 dp 几何，路径约定与运行时一致：根是 `/`；布局与 Box 子项按声明顺序追加 `/index`；`Pressable`、`FocusScope` 的内容子树追加 `/c`；语义包装透明，不增加路径段；`Adaptive` 只报告选中方案；`SplitPane` 两窗格是 `/0`、`/1`，合成分隔条是 `<路径>#divider`；虚拟列表项含 `/@<id>` 稳定段；滚动条条目是 `<区域路径>#scrollbar-v` 或 `#scrollbar-h`。节点先序排列、同一路径唯一，每个 `ViewNodeGeometry` 给出类别、border/padding/content box、基线、本盒 clip、祖先与本盒的有效裁剪与溢出诊断。浮层内容在 `overlays()` 里报告：宿主声明键（如 `root/3`）、Toast 条目 `toast-item:<id>`，以及已定位内容的元素几何（Popup 内容下标为 1、Modal 为 0，如 `/3/1/...`）。`ViewGeometry::nodes()` 不报告浮层内容里的通用 Box/布局节点。

`ViewCapture::semantics` 是运行时上一帧构建的确定性语义树 `Snapshot`：`nodes()` 按稳定顺序给出每个节点的 `id`、`role`、`name`、`description`、`value`、`states`、`actions`、`bounds`、`collection`、关系与是否可达（`accessible`）；`node(id)` 按 id 直查；`to_json_string()` 输出 `gelv-ui.semantics.v1` 契约的 JSON。断言语义时优先按角色与名称找节点（`node.role == Role::Button && node.name.as_deref() == Some(...)`），而不是只比 JSON 字符串，这样错误信息更直接；需要结构回归时再把快照纳入基线。静态文本、`Pressable`、字段关系、`TextInput` 的值与 `SetValue`/`Focus`、`VirtualList` 的集合总数、浮层可见性、Dialog 与 Tooltip 的描述、Toast 公告与按钮都在快照里。

几何断言适合证明截图看不出的东西：1dp 的基线漂移、文字被裁掉、焦点滚入后目标是否完整可见、浮层是否翻转到了对侧、滚动条是否压进了内容宽度。例如断言焦点滚入后目标节点的 `effective_clip` 包含它的 `border_box`，比截图上用眼睛找边框要可靠。

### 7.4 基线、更新与失败产物

截图与几何基线在固定配置的 Windows 环境里生成和比较：固定的打包字体、主题 token 值、逻辑视口、`UiScale`、机器、GPU 与驱动、显示缩放与 ClearType。GPUI 没有无头渲染器，截图是真实窗口经 `render_to_image` 读回的，所以这些测试需要可用的交互桌面。测试窗口在 `test-support` 构建下默认离屏且不抢焦点；想亲眼看脚本操作时设置 `GELV_VISIBLE_WINDOWS=1`，性能窗口则始终离屏。

仓库里已有的基线由各自的入口维护：

| 套件 | 基线目录 | 更新开关 | 说明 |
| --- | --- | --- | --- |
| 陈列室矩阵与全分节 | `gelv/gallery/tests/baselines/` | `GELV_UPDATE_GALLERY_BASELINES=1` | 截图、几何、语义三类，记录四个 profile × 四个缩放；“分节”用例在 Light @ 100% 捕获 11 个分节 |
| UI 的 Box 截图、文本绘制等 | `gelv/ui/tests/baselines/` | `GELV_UPDATE_BASELINES=1` | 既有 Box 场景的截图与几何 JSON |
| 抬升 | `gelv/ui/tests/baselines/elevation/` | `GELV_UPDATE_ELEVATION_BASELINES=1` | 四 profile × 四缩放 |

在 PowerShell 里更新一组基线时，写法是设环境变量、跑对应测试、再清掉变量：

```powershell
$env:GELV_UPDATE_GALLERY_BASELINES = "1"
cargo test -p gelv-gallery --test sections_light_100
Remove-Item Env:GELV_UPDATE_GALLERY_BASELINES

$env:GELV_UPDATE_BASELINES = "1"
cargo test -p gelv-ui --test screenshots
cargo test -p gelv-ui --test text_draw
Remove-Item Env:GELV_UPDATE_BASELINES

$env:GELV_UPDATE_ELEVATION_BASELINES = "1"
cargo test -p gelv-ui --test elevation
Remove-Item Env:GELV_UPDATE_ELEVATION_BASELINES
```

陈列室其余矩阵用例（`matrix_<profile>_<scale>`）与分节用例使用同一个更新开关，按需要替换测试名即可。比较口径是同机同配置的逐像素零容差（尺寸相同且 `diff_pixels == 0`），几何与语义 JSON 归一化换行（CRLF→LF）后逐文本相等；归一化后内容相同就不写回文件，避免 `core.autocrlf=true` 的检出把工作区弄脏。

基线不一致时，测试先写失败产物再失败：陈列室写到 `target/gelv-gallery-failures/<case>/`，UI 套件写到 `target/gelv-ui-failures/<case>/`，你自己的测试可以选择目录并交给 `ViewCapture::write_failure_artifacts`。目录里是实际图、差异图、几何 JSON、语义 JSON 与报告（差异统计、节点数、语义是否可用、事件日志），先看它们定位是实现回归还是设计变化，再决定改代码还是更新基线；如果是有意的设计变化，先改设计文档，再更新基线，并在评审里说明原因。全量重写基线是最常见的“把错误固化进仓库”方式，不要这么做。

## 8. 开发治理：让并行的构建、合并与失败可追踪

设计文档：[工程基座](../design/liyunian-gelv/engineering-foundation.md) · 脚本细节：[scripts/dev/README.md](../../scripts/dev/README.md) · [开发路线图](../roadmap.md)

这个仓库会同时在多个工作树与 lane 里推进，编译、真实窗口测试与分支合并都可能并行发生。同时起两个 `cargo test`，除了抢 CPU 还会在同一个 `target/` 上互相锁；测试窗口此起彼伏；失败信息被终端刷过去，回头找不出是哪次运行。`scripts/dev` 下的治理脚本不改变 Cargo 的语义，只负责把重负载运行串行化、把输出落盘、把对 `integrate` 的合并动作缩成一个可审计的短临界区。

### 8.1 构建锁与受治理运行

需要编译或跑测试时，优先经包装器执行：`gelv-cargo.ps1` 把 `-Gelv*` 开关之外的参数原样交给 `cargo`；`gelv-dev.ps1 -Run` 执行一段 PowerShell 命令文本。两者都在运行前原子获取 `.git/gelv-build.lock`，结束时（包括异常与超时）释放，并把完整输出写进日志：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 `
  -GelvLane docs -GelvTask task-1 -GelvLabel view_session `
  test -p gelv-ui --test view_session --locked

powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 `
  -Run "cargo test -p gelv-samples --test form --locked" `
  -Lane docs -Task task-1 -Label form
```

包装器的默认值值得记住：`CARGO_BUILD_JOBS` 取 `-Jobs`、`GELV_JOBS`、已有环境变量或默认 4；子进程默认以低于正常的优先级运行（`-NormalPriority` 可关）；除非 `-SharedTarget` 或 `GELV_SHARED_TARGET=1`，每个工作树用自己的 `target/`，避免不同分支的产物指纹互相失效；`-TimeoutSec` 到点会杀掉整棵进程树并返回 124，锁等待超时返回 75，参数错误返回 64。构建锁的陈旧判定是持有者进程已不存在或锁龄超过阈值（默认 10 分钟），等待者会清理陈旧锁后重试。

`-SharedTarget` 能省磁盘和重复编译，但共享 `target` 后 Cargo 自己的文件锁会让构建互相阻塞，且不同分支同时构建时指纹频繁失效；多人并行时不要默认打开它。

### 8.2 日志：找失败先找 run

日志根默认是主工作树旁的 `<workspace>-logs`（这里是 `D:/Project/Liyunian-logs`），可用 `GELV_LOG_DIR` 覆盖。每次运行一个目录 `runs/<run_id>/`，里面有 `log.txt`（命令头、合并输出、退出码与失败尾部）、`stdout.out`、`stderr.err`、`meta.json` 与实际执行的 `command.ps1`；`index.jsonl` 与 `latest.txt` 汇总全部运行。用 `gelv-logs.ps1` 查询而不是翻目录：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Latest
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Failures -Limit 5
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Lane docs -Task task-1 -Tail 60
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Grep "error\[E" -Lane docs
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Clean -MaxFiles 200 -MaxTotalMB 512
```

`-Clean` 从最旧的运行开始删除，直到满足保留数量与总大小上限，并同步重写索引；日志根是所有 lane 共享的，不要手工删别的 lane 的运行目录，需要清理时用这个脚本的轮转规则。

### 8.3 进程治理与合并锁

想知道机器上有哪些本仓库的构建或测试进程，用 `-List`；`-CleanStale` 只停掉超过时限或已成孤儿的；`-Clean` 会停掉全部匹配进程，只有在确认其它 lane 没在构建时才能用。它们只匹配本仓库/工作树/共享 target 的 Cargo 系进程与登记过的可执行文件，不会碰其它项目的进程。

合并锁 `.git/integrate.lock` 是另一把锁，用来串行化对 `integrate` 的**短临界区**。顺序是：先在自己的分支上完成开发与基本检查；取锁；确认主工作树干净且在 `integrate` 上、复核 `integrate` HEAD 未变；`git -C D:/Project/Liyunian merge --no-ff task/<name> -m "merge: task/<name> ..."`；成功则移除任务工作树、保留分支、释放锁。合并冲突时立刻 `merge --abort` 并**马上释放锁**，回自己的分支 rebase 到最新 `integrate`、解决冲突、跑基本检查，再取锁重试。持锁期间不 rebase、不编译、不测试，否则其他人会一直等着一把因为构建而变“陈旧”的锁。

```powershell
# 单条命令持锁/释放（等待默认 60 秒，拿不到返回 75）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 `
  -Lock -Lane docs -Task task-1 -Purpose "merge advanced usage guide"
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -LockStatus
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Unlock -Lane docs
```

在同一个脚本里完成合并时，dot-source `gelv-common.ps1`，用 `Enter-GelvMergeLock` 与 `Exit-GelvMergeLock` 包在 `try/finally` 里，这样持锁者 PID 是脚本进程本身，脚本崩溃后锁立刻可判陈旧（写法见 [scripts/dev/README.md](../../scripts/dev/README.md) §1.1）。`-LockStatus` 与 `-CleanStaleLock` 同时覆盖合并锁与构建锁。

### 8.4 闸门与文档守卫

合并前的统一验证由 `scripts/dev/gelv-gate.ps1` 承担。它在指定快照工作树里依次跑四项标准检查——`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked --no-fail-fast`、`cargo deny check`——每一步都经 `gelv-dev.ps1 -Run` 取构建锁，把完整日志复制到输出目录，并写一份 `summary.md`（快照、结果表、失败提取、耗时、每步的 run id）。

```powershell
# 只看它准备跑什么，不执行
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -DryRun -Snapshot <commit>
# 在快照工作树里实际执行
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot <commit> -TimeoutSec 2400
```

退出码 0 表示四项全过，1 表示有检查失败，75 表示取构建锁超时（该步记为未运行），64 表示参数、仓库或快照错误。默认输出目录在日志根下，也可以用 `-OutDir` 指定；`-Jobs` 透传给包装器，`-NoBuildLock` 只适合不编译的轻量场景。完整参数与失败提取规则见 [scripts/dev/README.md](../../scripts/dev/README.md) §9。

文档也有自己的守卫：`scripts/dev/check-docs.ps1` 只读文本、不编译，核对这些事——清单里的标准 token key 全部能在设计文档里以完整 key 找到；`gelv_ui` 与 `gelv_components` 的根导出名都以反引号标识符出现在设计文档里；26 个内核组件名与导出及 `kernel-components.md` 的小节一一对应；全部设计文档、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录中的本地 Markdown 链接都指向存在的目标；设计入口 README 覆盖全部设计文档、教程索引覆盖全部 7 篇教程、过程记录索引覆盖全部过程记录；根 `README.md` 与 `docs/README.md` 链接设计、教程、过程记录三个入口 README 以及路线图与待办，根 `README.md` 另链接文档总索引 `docs/README.md`。改动标准角色、公开导出、文档入口或索引后运行它，失败时按 `[check-docs] FAIL:` 的提示补文档、更新导出快照或调整脚本里的预期计数：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1
```

## 9. 性能、内存与性能预算

设计文档：[工程基座](../design/liyunian-gelv/engineering-foundation.md) · [滚动与虚拟化](../design/liyunian-gelv/scrolling.md) · [图像资源](../design/liyunian-gelv/image-assets.md) · [动效](../design/liyunian-gelv/motion.md)

“页面能用”和“页面在长时间运行后仍然很轻”是两件事。性能行为先从帧调度理解，才知道该优化哪里；预算与测量工具则保证优化过的地方不会悄悄退化。

### 9.1 帧从哪里来：没有工作就没有帧

运行时不轮询也不持续渲染，只在有工作可做时请求帧：输入改变了短暂状态或产生了消息；消息队列非空（处理一批、更新状态、重建）；有活动的过渡（下一帧时间取过渡运行时的 `next_deadline`，每帧用注入时钟推进，空闲后不再为自己预约）；有计时器到期（Toast 自动消失与暂停、Tooltip 延迟、滚动条淡出）；尺寸/缩放变化（跨显示器 DPI 变化尚未接入适配层，见 [组件运行时与页面元素树](../design/liyunian-gelv/component-runtime.md) 第 5 节）；仍在挂载的图像完成或失败解码；语义动作；以及 `MessageSender::send` 的唤醒。空闲窗口在一段时间里的渲染帧数为 0。

一帧的顺序是：读时钟 → 推进过渡与到期计时器 → 处理到期完成动作 → 按批处理消息（每批更新后重建并重新校验）→ 对变更布局 → 绘制提交 → 计算下一帧截止时间。重建不会重置过渡：同一“身份 + 属性”的轨道继续并按当前值重定向；减少动态效果下过渡立即到达目标，不产生过渡帧，但计时规则与语义不变。

对页面作者的推论很直接：

- 不要在 `update` 里无条件给自己发消息来做轮询或动画，那会让每一帧都有工作可做，空闲不再为空；这类工作交给注入时钟驱动的机制，或只在状态实质变化时发消息。
- `view` 在每批消息后都会重建一次，一帧里可能有多批；让它是纯计算，不解析大文本、不排序、不扫描全表。昂贵派生值放进 `update`，共享数据用 `Arc`。
- 消息批处理省的是布局与绘制：一帧内多条消息只出一次帧。但每批结束都会重建，所以不要把 10,000 条细碎状态更新塞进同一个动作；合并成一条带载荷的消息，或在 `update` 里一次算完。

### 9.2 预算：冻结的基线与回归检查

性能预算写在 [gelv/ui/perf/baseline.json](../../gelv/ui/perf/baseline.json) 里，由 [perf-baseline.ps1](../../gelv/ui/scripts/perf-baseline.ps1) 重测或检查。脚本要求 PowerShell 7（`pwsh`），默认用 release 构建跑完整场景集三遍、每项取中位数，并写回基线文件；`-Check` 不写文件，只按冻结预算检查并在超预算、退化超阈值或硬约束失败时退出非零。典型用法是在改动前后、在固定机器上运行：

```powershell
# 重测并写回基线（默认 3 遍，release 构建）
pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1
# 只按已冻结预算检查（可先 -SkipBuild 复用已有 release 可执行文件）
pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 -SkipBuild -Check
```

场景覆盖启动探针与真实视图首个可交互帧、主题/缩放切换、输入与文本键入（含真实视图 `TextInput` 的空输入与长文档）、两万余字长文替换、10,000 项列表的滚动延迟与帧时间、页面切换、浮层打开/关闭、可变高度重排，以及四个驻留场景（空闲、重负载重绘、10k 列表、长正文）的内存与空闲帧数。预算规则是 baseline 取三遍实测的中位数，`max = ceil(中位数 × 余量因子)`（时间类 2.0、内存类 1.25），`-Check` 时任一指标超过 `max` 或相对基线退化超过阈值即失败：时间类 100%、内存类 20%。硬约束每一遍都必须满足：空闲与动画结束后的稳态窗口渲染帧数在上限内、程序化滚动动画活动期每步都有帧、结束后不持续出帧、`VirtualList` 的已实现项数不随逻辑总项数增长、真实 `TextInput` 的按键全部被处理。

这些阈值是给同一台基准机器上的 release 构建用的：并发构建、省电模式和别的 lane 的真实窗口测试都会带来噪声，所以时间类留了 2× 余量、空闲帧数用了“稳态窗口 ≤ 少数帧”的口径而不是精确的 0。换机器或显卡后基线需要在新配置上重建，并与旧基线记录一起保留在 `history` 里；脚本以离屏窗口和进程树清理来避免留下可见窗口或残留进程。预算与 JSON 字段的完整说明见[工程基座](../design/liyunian-gelv/engineering-foundation.md) §5。

要为自己的页面做局部测量（不需要重写完整基线），`gelv_ui::testing` 在 `test-support` 下还提供两个入口：`run_view_perf(theme, ui_scale, reduced_motion, clock, state, view, update, &steps)` 与 `measure_view_reflow(...)`。前者用 `ViewPerfStep` 逐步测量“真实输入/消息投递/推进时钟 → 下一帧”的延迟、触发帧数与连续帧间隔，并报告首帧与首个可交互帧时间；后者测量指定视口下的整树重排耗时。它们是写页面级性能断言或诊断一次卡顿的入口，不替代仓库的冻结基线。

### 9.3 尾部延迟与 p99 工具方向

预算判断退化用的是中位数与固定阈值（基线里还保留了部分 p95 指标）；真实用户感受到的往往是尾部——偶尔一次切页慢半拍、一次长列表滚动掉帧。`ViewPerfReport` 已经把每一步的 `latency_ms` 与 `frame_intervals_ms` 的原始样本交给你，可以自己计算分位数，不要只看平均值。更完整的 P50/P80/P99 分布与可观测面板的落点是开发工具包 [gelv-devtools/p99](../../gelv-devtools/p99/src/main.rs)（[开发路线图](../roadmap.md)把它列在性能观测的下一段）；这个包只有最小的可执行入口，还不采集数据；预算守卫仍以 `perf-baseline.ps1 -Check` 为准。

### 9.4 性能与内存的日常清单

- **大列表用 `VirtualList`，并让它保持便宜**：只有实现窗口构建元素；`key_at`/`item` 为 O(1)；数据集放进 `Arc`；`fixed` 高度优先，`estimated` 要有接近真实平均的估计值；`overscan` 按滚动体验调整。`ScrollArea` 适合普通内容，订阅 `on_scroll` 只在确有派生状态时。
- **长文本不是免费的**：输入控件的内容在每帧重建时参与排版，真实视图的长文档输入帧时间在基线里单独有一项；超长正文只在需要它的页面常驻，别放在启动页或常驻侧栏。多行 `TextArea` 用 `TextAreaHeight` 限定可见行数，超出部分交给内部滚动。
- **图像交给图像子系统**：解码在后台、每窗口一份内存缓存、来源卸载会取消，失败有占位与失败记录；给 `Image` 明确的宽高或规则，避免图像加载或失败时改变行高、触发列表重测。不要把解码后的像素拷进页面状态。
- **消息小而少**：`M` 会被克隆（滚动节流、定时器），大载荷用 `Arc` 或句柄；一次动作尽量一条消息；不要发无意义的重复消息。
- **状态有界**：页面状态寿命与窗口相同；不要在状态里无限追加日志或历史。`ToastHostState` 的可见、等待与暂缓数量有固定上限；列表项回收时会释放元素、回调、短暂状态与未完成的图像解码，按 key 只留轻量元数据。
- **测试状态也要轻**：`ViewSession::state()` 返回状态克隆，页面状态越大、每个测试断言越慢；测试用的日志够用即可。测量性能用 release 构建与注入时钟，不用 debug 数字或真实 `sleep` 定预算。

这些主题看起来分散，落到代码里始终是同一个循环：状态由页面持有，组件通过消息报告请求，运行时按身份对齐短暂状态与句柄、按层与焦点规则分发输入，主题、语义与布局都在开窗或挂载前算清楚。理解了这条循环，页面变大时你只需要回答“这个状态归谁、这条消息由谁发、重建时它靠什么被认出来”，而不必为每个新控件重新发明一套约定。
