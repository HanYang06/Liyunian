# 格律 · 组件 API 形式

相关文档：[ui-foundation.md](ui-foundation.md) · [foundation-scope.md](foundation-scope.md) · [component-runtime.md](component-runtime.md)

## 1. 目标：扇骨少，扇面宽

API 的抽象度不是“取个刚好在中间的度数”，而是两句话：

- **语义入口要窄**：页面只学少量稳定概念——组件、变体、尺寸、状态、事件、槽位；不接触渲染器、绘制和样式细节。
- **组合出口要宽**：同一套概念靠组合、槽位、闭枚举能够覆盖足够多的界面；不是靠无限增加 style 参数。

把底层全暴露，入口就宽得没边，每个页面都要自己拼；抽象到只剩一个万能组件，表达空间又窄得可怜，最后只能绕过它。好的形状是：**少数稳定的扇骨，展开足够大的扇面。**

## 2. 四层调用面

| 调用面 | 谁写 | 可以用 | 不可以碰 |
| --- | --- | --- | --- |
| 页面 / 业务视图 | 业务代码 | 布局原语、Text、内核组件、几何 token 句柄、消息 | 原始样式、绘制接口、底座类型 |
| 产品组件 | 页面之上的可复用组合 | 页面可用的东西 + 槽位 + 组合 | 直接读文件、绕过原语重造内核控件 |
| 格律内核 | 格律维护者 | 原语、token、底座适配、状态机、焦点与浮层 | 业务语义、业务数据 |
| 适配层 | 格律内部，贴着底座 | GPUI / iced 等底座 API | 把底座类型漏给页面 |

公共 API 不导出底座类型。页面不该在自己的代码里写 GPUI 或 iced 的 Widget、Style、Entity。漏出去就等于抽象没做成。

## 3. 调用语法

### 3.1 三段式

**构造函数说“它是什么”；链式方法说“它怎样、发生了什么”；槽位说“里面有什么”。**

~~~rust
Button::primary("保存")
    .size(ControlSize::Md)
    .disabled(!dirty)
    .loading(saving)
    .on_press(Msg::Save)
~~~

~~~rust
VStack::new()
    .gap(tokens::SPACE_3)
    .child(Text::title("收件箱"))
    .child(Text::body("还有 3 封未读邮件。"))
    .child(Button::secondary("整理").on_press(Msg::TidyInbox))
~~~

~~~rust
Dialog::new("删除这封邮件？")
    .body(Text::body("删除后无法恢复。"))
    .actions([
        Button::secondary("取消").on_press(Msg::Close),
        Button::danger("删除").on_press(Msg::Delete),
    ])
~~~

以上调用形式就是冻结的公共形状：精确的 Rust 签名、句柄类型、槽位类型与回调的消息边界见[组件 API 契约记录](../../notes/2026-12-26-component-api-contract.md)。异构子元素用 `.child(...)` 逐个追加，`.children(...)` 接受同类型数组或迭代器。

### 3.2 规则

- 必填语义放构造函数；可选状态放链式方法。默认状态必须是完整可用的，不逼调用者逐个填空。
- 语义变体用闭枚举或语义构造器，例如 Button::primary、Button::danger。不要 PrimaryButton、DangerButton 这种按变体炸出来的类型，也不要 .blue().rounded().big() 这种把样式拆成链的入口。
- 属性方法只暴露闭集：尺寸、变体、禁用、加载、选中、错误等。没有任意宽度、任意颜色、任意阴影的入口。
- 回调统一按动作命名：on_press、on_change、on_submit、on_select、on_dismiss、on_open_change；不叫 on_click，也不把原始指针事件丢给业务。
- 只有布局原语接受几何 token 句柄，例如 .gap(tokens::SPACE_3)、.padding(tokens::CARD_PADDING)。颜色、字体、圆角、阴影、动效等由组件语义变体负责，页面不传。
- 纯文本内容直接传；复杂内容走槽位或子组件，不塞进 String。
- 图标按钮等不可见文本的控件必须带无障碍名称，例如 IconButton::new(Icon::Close, "关闭")。

## 4. 状态、事件、反馈、执行

### 4.1 单向循环

~~~text
状态 -> 视图 -> 组件 -> 事件 -> 消息 -> 更新 -> 新状态
                                   └-> 命令/异步 -> 消息 -> 更新
~~~

- 数据向下，事件向上。视图是显式输入的纯函数；业务数据不藏在组件里。
- 组件只发出语义事件；应用把事件变成消息，更新状态，或返回要执行的命令。组件不等异步结果，也不直接读文件、发网络请求、改业务数据。
- **事件回调的返回值不是业务执行结果。** 反馈是下一次渲染的输入：加载中、禁用、成功提示、错误信息都由状态映射到组件属性。
- 异步完成、失败、重试，全部回到状态；组件看到的是 loading、error 等属性，不拥有异步生命周期。

~~~rust
Button::primary("发送")
    .disabled(!valid || sending)
    .loading(sending)
    .on_press(Msg::Send)

// 应用侧：执行不在组件里
// Msg::Send -> 把 sending 置为 true，返回发送命令
// 成功/失败 -> 更新状态 -> 下一次渲染自动反映
~~~

### 4.2 三种状态

1. **属性状态**：value、selected、error、disabled、loading 等。由父层传入，是业务状态的投影。
2. **短暂表现状态**：hover、press、focus-visible 等，由组件内部原语管理；可通过事件告知外部，但不要求每个页面手动驱动。
3. **需要句柄的交互状态**：文本缓冲区本身、光标、选区、输入法组字，滚动位置，浮层开关。用显式状态句柄（如 TextInputState），由父层或组件持有；文本输入仍通过 on_change 把已提交变化通知出去，见 [text-input.md](text-input.md)。

控件禁用或加载时，组件自己拒绝触发动作，不把“别点”的责任甩给每个页面。是否进入加载由应用状态决定，反馈仍走下一帧。

## 5. UI 结构怎么表达

- 组合，不继承；没有组件类层次，没有万能 props 包。
- 容器用 child / children；有固定语义位置的组件用命名槽，例如 Dialog 的 body、actions，ListRow 的 leading、trailing。没有真实用处的槽不预留。
- 条件和循环用普通 Rust 的 if、match、for、Iterator。不先造模板语言，不上 JSX 式宏。以后若加宏，也只能是同一套构建器的语法糖，不能出现第二套 API。
- 可变长列表使用稳定 key；虚拟化、焦点保持、选择状态都依赖它。
- 不把大而全的组件做成二十个字段的配置包。复杂外观由子组件和槽位组合；也不为每个页面预写一个巨型组件。
- 同一组件族只保留一种组合方式，不混用“整套子组件”与“单组件插槽”两种范式。

## 6. 哪些封死，哪些打开

封死：

- 裸颜色、裸字号、裸宽度、裸间距、裸圆角、裸阴影、裸动效时长、z 层。
- 页面直接读 token 文件、直接调底座绘制接口。
- 用全局可变主题、全局可变状态替代显式传值。
- 页面把底层类型带进事件与回调。

打开：

- 用现有组件与布局原语组合出各种页面。
- 产品组件可以继续组合、封装，只走公开 API。
- 变体枚举与内核原语的受控扩展。
- 格律内部的原始绘制与适配能力——只在内核层开放，页面永远拿不到。

如果产品组件反复需要绕过公开 API，那不是“页面灵活”，是格律缺了原语或语义角色。补进格律，别在页面开洞。临时逃生口只能存在于实验分支与陈列室，不能进发布页面。

## 7. 新 API 的准入

新增公开组件或方法前要能回答：

1. 这是通用语义，还是一个页面的偶然需求？
2. 能否用现有组件、槽位、变体组合出来？能就不加。
3. 它是不是把原始样式换了个名字暴露？是就不加。
4. 它是否真有至少一个明确调用场景，并需要测试覆盖？

基座能力按“绕不开”来提前补；具体修饰词按“真实需要”来增长。两者不矛盾：原语、布局、状态、焦点、elevation 这些契约先立；上层组件需要什么语义，再在闭集里长。

## 8. 用调用样例检验，再冻结签名

先写下面几段真实调用，再实现组件：

1. 邮件列表行：图标、标题、摘要、时间、hover、选中、键盘选择；放在虚拟列表里。
2. 写邮件表单：TextField、TextArea、错误、字数、发送 loading、发送与取消。
3. 删除确认框：body、actions、焦点陷阱、危险按钮、关闭后焦点归还。
4. 三栏工作台：SplitPane 可拖拽、窗口变窄时折叠/重排、滚动区独立。
5. 设置页：Switch、Checkbox、Select 的一致状态。

检验问题：

- 页面里有没有出现裸样式或底座类型？有，失败。
- 常见场景两三行能表达吗？很啰嗦，说明抽象错了或 API 太窄。
- 一次简单调用要十几个可选参数吗？是，说明抽象错了或扇面开得太大。
- 新场景必须改基座吗？只有真正的原语缺失才允许。
- rust-analyzer 能补全构造器、变体、方法、槽位和事件吗？能，才算合格。

这五段样例是组件 API 的验收样例：精确的 Rust 签名、句柄归属、事件与消息边界、槽位类型以及每段样例依赖的符号记录在[组件 API 契约记录](../../notes/2026-12-26-component-api-contract.md)中；样例是 `gelv/components/tests/component_api_samples.rs` 的编译验收测试，裸样式与错误入口由 `gelv/components/tests/compile_fail.rs` 的 trybuild 样例拒绝，根导出名字由 `gelv/components/tests/api_surface.rs` 的快照与白名单守卫。页面调用中不出现裸样式或底座类型；若为了迁就底座要漏出底座类型或破坏调用形式，就不合格。

## 9. 冻结的 API 契约

组件 API 的精确 Rust 签名、消息与事件边界、句柄归属与五段样例的完整调用代码记录在[组件 API 契约记录](../../notes/2026-12-26-component-api-contract.md)中。以下形状已经冻结，原语与内核组件按它实现：

- **页面元素**：所有布局原语与组件都转换成同一个平台无关的 `Element<M>`；`M` 是页面自定义的消息类型，组件在 `M` 上泛型，回调返回 `M`。页面从不接触渲染器类型或 GPUI 类型，公共签名也不出现 trait object 形式的子元素或回调。元素树是不透明值，不能 `match` 或手工构造内部节点；`Element<M>` 实现 `Clone`，克隆共享同一份不可变节点（廉价，供组件把槽位捕获进 `Fn` 内容闭包），不是深拷贝。它由运行时宿主 `ViewHost<S, M>` 挂载并驱动 `view`/`update` 循环，异步结果经 `MessageSender<M>` 回投。事件→消息→更新→重建、帧调度与子系统接线见 [component-runtime.md](component-runtime.md)。
- **回调**：无载荷动作直接接收消息值（`on_press(Msg::Save)`、`on_submit(Msg::Send)`、`on_resize`/`on_reset`/`on_scroll`/`on_load`/`on_error` 等）；带载荷动作接收把载荷映射为消息的函数（`on_change(next)`、`on_select(key)`、`on_dismiss(reason)`、`on_open_change(open)` 等），可以直接传枚举元组变体构造器（如 `Msg::Changed`）。回调只返回消息，不返回执行结果、不等待异步；反馈由下一次渲染的属性回到组件。浮层关闭请求遵循 [overlays.md](overlays.md) §6.2：组件设置了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；打开请求只走 `on_open_change(true)`。
- **子元素与槽位**：容器与单槽位接收 `impl Into<Element<M>>`，列表槽位接收 `impl IntoIterator<Item = impl Into<Element<M>>>`；组件的命名槽位使用具体元素类型（如 Dialog 的 `body`、`actions`，ListRow 的 `leading`、`trailing`）。页面写 `.child(...)` 链逐个追加异构子元素，`.children(...)` 接受同类型数组或迭代器。
- **句柄归属**：需要句柄的交互状态由父层持有并传入可克隆、内部可变的句柄：文本缓冲是 `TextInputState`，滚动是 `ScrollState`，虚拟列表按 key 定位另有 `VirtualListState<K>`，可拖拽分隔是 `SplitState`，浮层打开是父层的 `bool` 属性（`.open(bool)`，由 `on_open_change`/`on_dismiss` 报告请求），Toast 的队列与计时属于 `ToastHostState<M>` 宿主句柄。业务选择（`checked`、`value`、`selected`、`selected_key`）是父层属性；焦点、hover、pressed、roving 活动项、拖拽与浮层退场属于组件上下文或运行时内部，不暴露句柄。
- **无障碍名称**：无可见文本的控件接收不可为空的 `AccessibleName`（空/仅空白在构造期拒绝：动态文本 `new` 返回 `Result`，字面量 `From<&str>` 非法 panic）；可见文本即名称来源，但 label 仍写入 `TextInput::name` 以便 `show_label(false)` 保留名称。空名称、空标签、重复选项值（诊断「第 i 项与第 j 项」）、重复 key、把多行 `TextInputState` 绑给 `TextField` 等作者错误由组件校验以可读的 `UiError` 报告；`Element::validate()` 返回深度优先第一条诊断，静态校验失败时不挂载。
- **封口**：公开 API 不出现 GPUI 类型、原始样式、裸颜色、裸尺寸、裸时长；布局原语只接收几何 token 句柄，颜色、字体、圆角、阴影、动效由组件语义变体决定。焦点句柄与视图重建留在适配层内部，不泄漏给页面。低层原语（`Frame<M>`、`IconGlyph`、`ImageView<M>`、`InteractionState`/`Pressable`/`FocusScope`、`ScrollArea`/`SplitPane`、浮层原语 `Popup`/`Modal`/`Tooltip`/`ToastHost`）属于组件构造面，页面通常使用内核组件与布局原语；`api_surface` 导出快照、`PUBLIC_FILES` 清单与 `compile_fail` 样例共同守卫封口。底座是 GPUI 0.3.0（见[选型记录](../../notes/2026-12-26-base-selection.md)），不是页面契约的一部分。
`n`n## 命名（2026-12-27 约定）`n`n- 名字宁长勿晦：优先用平实、完整的词把意思说清楚，不用深奥、学术化或窄领域专有名词，也不指望一个词压缩表达多个概念。`n- 常见编程缩写可用（`id`、`ui`、`css`、`url`）；其余写全：`leading_icon` 不写 `lead_icon`，`dismiss_on_outside_press` 不写 `outside`，`focus_visible` 不写 `fv`。`n- 读一个结构体或函数的名字应当不需要查词典就知道它做什么；看不懂就改名。
- 大小写形态不迷信规范：大驼峰（PascalCase）与小驼峰（camelCase）对结构体/类型都可用，长名字用驼峰往往更清爽；Rust 惯用风格（类型大驼峰、函数 snake_case）仍是默认。若为可读性偏离 lint 的大小写规则，加局部 `#[allow(non_snake_case)]`/`#[allow(non_camel_case_types)]` 并写一句注释说明，同一模块内保持一致。`n- 适用于公开与内部标识符、任务与记录命名、token key。`n- 既有 API 中只有圈内人才懂的词，在触碰相关代码时改为平实名字并记录；v0 公开面已经冻结的名字按兼容性规则处理（先记录重命名提案，在里程碑 gate 统一决定）。`n
