# 无障碍语义树模型记录（M4 第 5 步的语义层）

- 日期：2026-12-26（夜间到次日凌晨）
- 分支 / worktree：`task/m4-semantics`（`D:/Project/Liyunian-worktrees/m4-semantics`），从 main `868556c` 切出
- 任务板：`task-32`「M4 无障碍语义模型：平台无关语义树、角色/状态/动作、快照导出与虚拟列表语义」
- 写作用域：`gelv/ui/src/semantics.rs`（新）、`gelv/ui/tests/semantics.rs`、`gelv/ui/tests/semantics_snapshot.rs`、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、本记录。未改 `adapter/`、`contract/`、`paint`（平台桥是 gpui-scout 的后续任务），未改 `Cargo.toml`/`Cargo.lock`（不需要新依赖，只用了已有的 `serde_json`）、根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`。
- 性质：M4 第 5 步的无障碍语义模型部分；**平台桥（GPUI AccessKit/UIA）未实现**，在本文 `3 给出桥接所需接口与 GPUI 0.3.0 的缺口。真实 UIA/Narrator 门禁仍未验证。

## 1. 交付了什么

- `gelv/ui/src/semantics.rs`（约 2,100 行，公开模块 `pub mod semantics`，根不重导出）：
  - 稳定 ID `NodeId`（`new`/`as_str`/`child`，`AsRef<str>`、`From<&str>/String/&NodeId`、`Display`）；
  - 闭集角色 `Role`（28 个）与 `ALL`/`as_str`/`allows`；
  - `States`（focused/disabled/selected/checked/pressed/expanded/required/invalid/modal/read_only/busy/multiselectable/live）与 `ToggleState`（Off/On/Mixed）、`Live`（Off/Polite/Assertive）；
  - `Action`（10 个）与 `ALL`/`as_str`；`ActionValue`、`ActionRequest`、`ActionOutcome`、`ActionHandler`（闭包 blanket impl）；
  - `Relation`（Label/Description/Error/Controls）；`PixelBounds`（物理像素，`new`/`from_dp`）；`Collection`（`container(total)`/`item(total, index)`）；`RangeValue`（`new`/`indeterminate`/`step`）；
  - `Node` 构建器（parent/name/description/help/value/states/action/bounds/collection/range/level/labelled_by/described_by/error_message/controls 与各状态修饰方法）；
  - `TreeBuilder`（`new`/`add`/`focus`/`inert`/`build`）→ 校验后的 `SemanticTree`（`snapshot`/`dispatch`）；
  - `Snapshot`（`root`/`focus`/`modal`/`nodes`/`node`/`accessible_nodes`/`to_json_value`/`to_json_string`）与 `NodeSnapshot`（公开字段）；
  - `SemanticError` / `SemanticErrorKind`（29 个结构化类别，`Display` 中文可读消息，`message()`）。
- 测试：
  - `tests/semantics.rs`（19 个，纯 CPU）：空树、前序与重排稳定 ID、重复/空 ID、悬空父/自环/两节点环、多根、悬空与自指关系、error 关联要求 invalid、按角色的名称要求、状态/动作角色兼容、手写 focused 拒绝、bounds/collection/range/heading level、模态范围与焦点往返、嵌套/同级模态“前序最后一个胜出”、显式 inert、焦点四类错误、动作分发（含值、只读、禁用、不可达、未声明、拒绝原样返回、校验失败不调用处理器、自定义结构体与闭包处理器）、重建树后的分发/快照变化。
  - `tests/semantics_snapshot.rs`（5 个，纯 CPU）：角色/动作/状态/关系字符串冻结、状态的 13 键固定集合与全部取值形态、固定字段顺序 JSON 文本的逐字节黄金样例、虚拟列表 10,000 项只实现 14 行的 total/index/selected 与回收/重排稳定 ID、模态/inert/关闭转换的快照确定性。
- 文档：`gelv/ui/README.md`（`1 已交付/还没做、`3 模块地图与计划清单、`9 已知限制、`10 公开 API、`11 命令速查）；本记录。
- API 守卫：`tests/api_surface.rs` 的 `PUBLIC_FILES` 加入 `semantics.rs`、导出快照加入 `semantics` 模块；`FORBIDDEN_BASE_IDENTIFIERS` 加入 `accesskit`/`accesskit_windows`，并移除裸 `Window`（理由见 `5）。

## 2. 模型

### 2.1 节点与稳定 ID

- 每个语义节点有稳定 `NodeId`（调用方提供的稳定 key）、闭集角色、可选名称/描述/帮助/值、状态集合、动作集合、可选物理像素 bounds、集合位置、数值范围、标题级别、四个关系字段与父子关系。
- **绑定方式（重排不漂移）**：列表/虚拟列表项用条目稳定 key（scrolling.md：选择、焦点、展开状态绑定 key，不用临时数组下标；component-api.md `“可变长列表使用稳定 key”）；表单字段用字段 key；复合控件里没有独立业务 key 的子部分用 `NodeId::child` 组合（如 `dialog.delete/error`）。`TreeBuilder::add` 的顺序只决定子节点阅读顺序；重排、插入、回收只改变顺序/存在性，已有节点 ID 不变，焦点、inert、label/description/error/controls 关系与快照对比都按 ID 对应。用下标拼 ID 是调用方的错误；模型只能拒绝空/纯空白 ID 与同树重复 ID，无法猜测语义上的下标用法。
- 子节点顺序是**逻辑阅读顺序**（前序快照），不是绘制顺序的转录；装饰性内容不建节点。

### 2.2 角色与平台映射

角色取 accessibility.md `2 清单与 GPUI 0.3.0 → AccessKit 0.24.1 → UIA（accesskit_windows 0.34.0 的 `control_type` 核对）可用角色的交集。GPUI 的 `Styled::role` 接受 `accesskit::Role`（GPUI 重导出为 `gpui::Role`），所以 AccessKit 的 100 多个角色对我们全部可用；我们只保留有语义/组件需求且能对应 UIA 控制类型的 28 个：

| 格律 `Role` | 快照字符串 | AccessKit Role | UIA ControlType（预期） | 备注 |
| --- | --- | --- | --- | --- |
| Window | `window` | Window | Window | 语义树根；GPUI 窗口根本身也是 Window |
| Dialog | `dialog` | Dialog | **Window**（差异） | M3 证据与 accesskit_windows 都一样；以带名称的顶层窗口语义暴露；标题必须是 name |
| Pane | `pane` | Pane | Pane | |
| Group | `group` | Group | Group | 视觉分组不建节点 |
| Button | `button` | Button | Button | Invoke/Toggle/Focus |
| CheckBox | `check-box` | CheckBox | CheckBox | checked 三态 → toggled |
| RadioButton | `radio-button` | RadioButton | RadioButton | checked → toggled；UIA SelectionItem 模式 |
| RadioGroup | `radio-group` | RadioGroup | Group | 名称来自组标签（必需） |
| Switch | `switch` | Switch | **Button**（差异） | Toggle 模式表达开关 |
| ComboBox | `combo-box` | ComboBox | ComboBox | expanded + Expand/Collapse + controls |
| TextInput | `text-input` | TextInput | Edit | SetValue/Focus |
| MultilineTextInput | `multiline-text-input` | MultilineTextInput | Edit | |
| List | `list` | List | List | collection 放总数 |
| ListItem | `list-item` | ListItem | ListItem | selected `Some(false)` 才会生成 SelectionItem |
| ListBox | `list-box` | ListBox | List | 名称必需（listbox.md 核对 listbox 名称） |
| ListBoxOption | `list-box-option` | ListBoxOption | ListItem | selected `Some(bool)` → SelectionItem |
| Menu | `menu` | Menu | Menu | Focus/Dismiss |
| MenuItem | `menu-item` | MenuItem | MenuItem | Invoke/Focus |
| TabList | `tab-list` | TabList | Tab | |
| Tab | `tab` | Tab | TabItem | selected → SelectionItem |
| TabPanel | `tab-panel` | TabPanel | Pane | |
| Tooltip | `tooltip` | Tooltip | ToolTip | 文本作为 name；触发者 `described_by` 指向它 |
| Progress | `progress` | ProgressIndicator | ProgressBar | range；value=None 是不确定态 |
| Slider | `slider` | Slider | Slider | range + SetValue/Increment/Decrement |
| Separator | `separator` | Separator | Separator | 纯装饰分隔不建节点 |
| Image | `image` | Image | Image | 名称是替代文本 |
| Text | `text` | **Label** | Text | **静态文本必须显式建模**（补偿 GPUI 不自动暴露）；name 是文本内容 |
| Heading | `heading` | Heading | Text | level 1–6（0 起的 AccessKit level 在桥接时 -1） |

记录在案的差异/取舍：
- `Dialog` 在 UIA 是顶层 `Window`（accesskit_windows 有意跟随 Chromium），不是窗内 Dialog 子节点；M3 选型已记录，本文的桥接方案靠 name + 模态关系识别。
- `Switch` 的 UIA 控制类型是 `Button`，用 Toggle 模式表达；`RadioButton` 的选中由 toggled 状态驱动 SelectionItem；`Tab`→TabItem、`TabList`→Tab、`TabPanel`→Pane、`ListBox`→List、`ListBoxOption`→ListItem、`RadioGroup`→Group。
- 静态文本：GPUI 的 `text` 元素虽然内部有 `Role::Label`，但 M3 的真实窗口 UIA 树里没有任何 `ControlType.Text`；本模型要求标题/正文/说明/错误/状态消息都显式建 `Text`/`Heading` 节点。桥接层必须用能真正进树的节点暴露它们（gpui-scout 验证用 div + role + aria_label 等方式能否得到 UIA `Text`，或扩展适配层）。
- 没有加入：`Link`、`Alert`、`Status`、`Form`、`Table`、`Tree`、`ScrollBar`、`MenuBar`、`MenuItemCheckBox/Radio`、`SpinButton` 等——v0 内核组件清单没有对应需求或由其他角色组合表达（Toast/错误用 `Group`+`Text`+`live`；菜单多选/单选由 M5 决定是否新增角色）。新增角色必须同步 `Role::ALL`/`allowed_actions`/`requires_name`、README、测试守卫与桥接表。
- 无 AccessKit `Multiselectable` 之外的多选表达：`States::multiselectable` 对应 UIA SelectionPattern.CanSelectMultiple；多选选中由各 ListItem/ListBoxOption 的 `selected` 承载。

### 2.3 状态

- 布尔状态：`focused`（由树级 focus 派生、只读）、`disabled`、`required`、`invalid`、`modal`（仅 Dialog）、`read_only`（仅 TextInput/MultilineTextInput）、`busy`、`multiselectable`（仅 List/ListBox）；可选状态：`selected: Option<bool>`（仅 ListItem/ListBoxOption/Tab）、`checked: Option<ToggleState>`（CheckBox/RadioButton/Switch）、`pressed: Option<ToggleState>`（仅 Button）、`expanded: Option<bool>`（ComboBox/Button/Menu/ListBox）；`live: Live`。
- `None` 表示“不适用”，`Some(false)` 表示“适用且为假”；这个区别决定 UIA 是否生成 SelectionItem 模式（accesskit_windows 按 `selected().is_some()` 判断），因此可选项在未选中时也必须设 `selected(false)`。
- `focused` 不能写在节点输入里（`States` 字段公开但 `build` 会以 `FocusInInput` 拒绝），只由 `TreeBuilder::focus` 指定；焦点目标必须存在、未禁用、声明了 `Action::Focus`、且可访问。
- 角色不兼容的状态被拒绝（`UnsupportedState`）：checked 仅 CheckBox/RadioButton/Switch；pressed 仅 Button；selected 仅 ListItem/ListBoxOption/Tab；expanded 仅 ComboBox/Button/Menu/ListBox；read-only 仅文本输入框；multiselectable 仅 List/ListBox；modal 仅 Dialog（专门的 `InvalidModal`）。
- 名称：交互控件、内容（Text/Heading/Image）、Progress、Tooltip、Dialog、RadioGroup、ListBox 必须有非空/非纯空白 `name`（`MissingName`）；纯容器（Window/Pane/Group/List/Menu/TabList/TabPanel/Separator）可匿名。name 与 label 关联可同时给出（name 是从可见标签得到的文本，`labelled_by` 记录关联）；不校验二者文本相等（本地化/格式化可能不同）。

### 2.4 动作

| 动作 | 含义 | 允许角色 | 平台对应（预期） |
| --- | --- | --- | --- |
| Invoke | 激活（Enter/Space/点击） | Button、MenuItem、ListItem | UIA Invoke → AccessKit Click |
| Toggle | 切换开/关 | Button、CheckBox、Switch | UIA Toggle → AccessKit Click（toggled 状态） |
| Select | 选中项 | RadioButton、ListItem、ListBoxOption、Tab | UIA SelectionItem.Select → AccessKit Click |
| Expand / Collapse | 展开/折叠 | ComboBox、Button、Menu、ListBox | AccessKit Expand/Collapse |
| SetValue | 设文本/数值 | TextInput、MultilineTextInput（Text）；Slider（Number） | UIA Value/RangeValue.SetValue → AccessKit SetValue（ActionData::Value/NumericValue） |
| Increment / Decrement | 步进 | Slider | UIA RangeValue 无独立动作（缺口，键盘方向键走同一命令） |
| Focus | 请求焦点 | 所有可聚焦角色（Button、CheckBox、RadioButton、RadioGroup、Switch、ComboBox、TextInput、MultilineTextInput、List、ListItem、ListBox、ListBoxOption、Menu、MenuItem、TabList、Tab、Slider） | UIA SetFocus → AccessKit Focus；GPUI 对带 FocusHandle 的节点内置 SetFocus |
| Dismiss | 关闭/取消浮层（Esc） | Dialog、Menu、ListBox | AccessKit 无 Dismiss 动作（缺口；Esc/关闭按钮 Invoke 走同一命令） |

- 分发接口（最小）：适配层构造 `ActionRequest { target, action, value }` → `SemanticTree::dispatch(&request, &mut handler)`；语义层按顺序校验 目标存在 → 可访问 → 未禁用 → 已声明该动作 → 只读拒绝 SetValue → 值类型匹配（SetValue 对文本角色要 `ActionValue::Text`、对 Slider 要有限 `ActionValue::Number`；其他动作不接受值）→ 调用 `ActionHandler::perform` 并原样返回 `ActionOutcome::{Handled, Rejected}`。校验失败时处理器一次也不会被调用。
- 动作只对声明的节点暴露；声明了角色不允许的动作在构建时报 `UnsupportedAction`；快照里的动作按 `Action::ALL` 的声明顺序排序去重。
- `ActionHandler` 是“同一份命令逻辑”的接缝：组件/宿主的处理器必须同时被键盘、指针与语义动作调用（accessibility.md `8、focus-keyboard.md：键盘路径与无障碍动作一致）。本模块不替业务决定状态变化；处理器接受后，调用方下一次构建树/渲染应体现新状态（`tree_update_changes_dispatch_and_snapshot` 测试示范用同一稳定 ID 重建）。
- 闭包 `FnMut(&ActionRequest) -> ActionOutcome` 通过 blanket impl 实现 `ActionHandler`；也可用结构体实现。

### 2.5 关系、bounds、集合、范围

- 关系：`labelled_by: Option<NodeId>`、`described_by: Vec<NodeId>`、`error_message: Option<NodeId>`、`controls: Vec<NodeId>`。构建时校验目标存在且非自指（`DanglingRelation`/`SelfRelation`，消息带节点、关系名、目标）；`error_message` 存在时节点必须 `invalid`（`ErrorWithoutInvalid`）。关系文本的解析（例如用标签节点文本补齐 name、用 `described_by` 节点文本作为 description）由组件/桥接层负责，模型只保留引用与校验。
- bounds：`PixelBounds { x, y, width, height }`，单位是**物理像素**、相对窗口客户区左上角、y 向下（UIA BoundingRectangle / AccessKit bounds 的期望单位）。`PixelBounds::from_dp(Rect, UiScale)` 与渲染一致：x、y、右、下分别 `round(dp × scale)` 再求宽高（theme-metrics `4.1）。构建时拒绝非有限或负宽高（`InvalidBounds`）。本切片没有把语义 bounds 接到绘制/布局，调用方在布局结果可用时传入。
- 集合：`Collection { total, index }`；`Collection::container(total)` 给 List/ListBox/Menu/TabList/RadioGroup 等容器总项数；`Collection::item(total, index)` 给项（0 起逻辑索引，`index < total`，否则 `InvalidCollection`）。虚拟列表只实现视口附近项时，未实现项仍计入 `total`。**索引是 0 起、与数据侧逻辑索引一致**：accesskit_windows 把 AccessKit 的 `position_in_set` +1 转成 UIA 的 1 起 `PositionInSet`，所以 AccessKit/GPUI 的 `aria_position_in_set` 实际是 0 起；桥接时容器/项用 `size_of_set = total`、`position_in_set = index`（不要再 +1，UIA 会自己 +1）；ARIA 语义文档里的 `posinset` 是 1 起（= index + 1）。
- 范围：`RangeValue { value: Option<f64>, min, max, step }`；`value=None` 为不确定态；要求有限、`min ≤ max`、`value ∈ [min, max]`、`step > 0`（`InvalidRange`）。Progress 用值/范围/不确定态；Slider 用范围 + SetValue/Increment/Decrement。
- 标题级别：`level: Option<u8>` 仅 Heading 可用，1–6；AccessKit/GPUI 的 level 是 0 起，桥接时 `level - 1`。
- 其它：`value` 为当前文本值（文本框/组合框；静态文本放 `name`）；`help` 是 UIA HelpText 语义（GPUI 无对应 setter，桥接可降级到 description，见 `3 缺口）。

### 2.6 可访问范围：焦点、模态、inert

- 单根：非空树必须恰好一个根（空树合法：快照为空、无根/焦点/模态；`MultipleRoots` 带根列表）。父链悬空报 `DanglingParent`；父子成环报 `ParentCycle`（链按行走顺序并重复起点，例如 `a → b → a`）。
- 活动模态：前序遍历里**最后一个** `modal` 节点（后打开的兄弟或更深的嵌套模态胜出）。可访问范围 = 活动模态的子树 ∪ 它的祖先链（含窗口根，便于桥接仍把模态挂到窗口根下）；其余节点 `accessible = false`。祖先链只是结构容器，UI 里视觉上的后台内容应作为模态的兄弟/其他子树存在。这个规则确定性、可测；同级模态或嵌套模态的语义见测试。
- 显式 inert：`TreeBuilder::inert(id)` 把目标子树（含目标自身）标为不可达，祖先仍可访问；目标不存在报 `InertTargetNotFound`。显式 inert 与模态可叠加。
- 快照保留所有结构节点（含不可访问节点）并带 `accessible` 布尔；`accessible_nodes()` 只给可达节点。**桥接层必须只把 `accessible` 为 true 的节点放进 GPUI 语义树，并按 `accessible` 过滤 children**。
- 焦点校验：焦点目标必须存在（`FocusTargetNotFound`）、未禁用（`FocusTargetDisabled`）、声明了 `Action::Focus`（`FocusTargetNotFocusable`）、可访问（`FocusTargetInaccessible`，inert/模态后台都算不可达）。`inert` 目标缺失在节点校验之后、焦点校验之前报错。
- 快照 `focus` / `modal` / `root` 是冗余但方便桥接与断言的顶层字段；`states.focused` 与 `focus` 永远一致（只有一个节点为 true）。

### 2.7 快照与确定性

- `Snapshot::to_json_value()` 返回 serde_json 值（字段语义固定；对象键序取决于 serde_json 的 `Map` 实现，不用于逐字节比较）。
- `Snapshot::to_json_string()` 用模块内私有 `Json` 中间表示写出固定字段顺序的文本（2 空格缩进、末尾无换行）。原因：仓库里 `gelv-theme` 启用了 `serde_json/preserve_order`，同一 workspace 的 feature 统一会让 `serde_json::Map` 在 BTreeMap/IndexMap 间切换（M3 预检证据 JSON 键序问题同源）；固定写入器让文本在任何构建组合下逐字节一致，适合快照对比与失败产物。
- 顶层字段（v1，顺序固定）：`schema`（`gelv-ui.semantics.v1`）、`root`、`focus`、`modal`、`nodes`。节点字段 19 个（顺序固定）：`id`、`role`、`parent`、`name`、`description`、`help`、`value`、`states`、`actions`、`bounds`、`collection`、`range`、`level`、`labelled_by`、`described_by`、`error_message`、`controls`、`children`、`accessible`。`states` 13 个键总是出现（不适用为 `null`、三态为 `"off"/"on"/"mixed"`、live 为 `"off"/"polite"/"assertive"`）。空集合写 `[]`，空可选写 `null`，不省略键；节点/状态/关系数组的顺序：`nodes` 前序、`children` 加入顺序、`described_by`/`controls` 声明顺序、`actions` 闭集顺序。
- 节点在 `nodes` 里按前序排列；`Snapshot::node(id)` 线性查找；`children` 是结构全集（桥接层按 `accessible` 过滤）。
- 确定性测试：同一棵树重复构建/同一快照重复导出逐字节相等；黄金样例（window + save button）锁定整段文本；`to_json_value()` 与解析后的文本相等（值语义）；模态/inert/关闭转换的文本与 JSON 断言；虚拟列表 10k 只实现 14 行的快照长度、total/index/selected 与回收/重排。

### 2.8 校验顺序与错误

`TreeBuilder::build` 固定顺序：
1. ID 非空且唯一（`EmptyId { index, role }`、`DuplicateId`）；
2. 父节点存在（`DanglingParent`）、父链无环（`ParentCycle`）；
3. 空树或恰好一个根（`MultipleRoots`）；
4. 关系目标存在且非自指（`DanglingRelation`、`SelfRelation`；按输入顺序、字段顺序 label→description→error→controls）；
5. 每个节点自身：手写 focused（`FocusInInput`）→ modal 仅 Dialog（`InvalidModal`）→ 状态/角色（`UnsupportedState`）→ 动作/角色（`UnsupportedAction`，先排序去重）→ 名称（`MissingName`）→ level（`InvalidLevel`）→ bounds（`InvalidBounds`）→ collection（`InvalidCollection`）→ range（`InvalidRange`）→ error 关联与 invalid（`ErrorWithoutInvalid`）；
6. inert 目标存在（`InertTargetNotFound`）；
7. 计算活动模态/可访问范围与焦点校验（`FocusTargetNotFound/Disabled/NotFocusable/Inaccessible`）；
8. 生成快照。

`SemanticTree::dispatch` 顺序：`ActionTargetNotFound` → `ActionTargetInaccessible` → `ActionTargetDisabled` → `ActionNotDeclared` → `ActionTargetReadOnly`（仅 SetValue）→ `InvalidActionValue`/`UnexpectedActionValue` → 调用处理器。`SemanticError::kind()` 做结构化断言，`Display`/`message()` 是带 ID/角色/关系/目标的中文可读消息（测试逐项断言关键片段）。

## 3. 与 UIA/AccessKit 桥的接口需求（gpui-scout 后续实现）

本节记录的是**模型对桥接层的要求**与 GPUI 0.3.0 的现状核对结果，不是已完成事实。核对来源：`gpui-0.3.0/src/elements/div.rs`（`Styled` 的 aria_* 与 `on_a11y_action`）、`gpui-0.3.0/src/window/a11y.rs` 与 `window.rs`（a11y 内建动作）、`gpui-0.3.0/src/gpui.rs`（导出 `Role`/`Toggled`/`AccessibleAction`/`Orientation`）、`accesskit-0.24.1`、`accesskit_windows-0.34.0/src/node.rs`（控制类型/模式/属性）。

### 3.1 消费方式

- 每帧（或每次语义变化后）用 `TreeBuilder` 收集节点、`focus`、`inert` → `build()` → `snapshot()`；桥接层遍历 `snapshot.accessible_nodes()`（或 `nodes` 过滤 `accessible`）建立 GPUI 语义子树。不要用 `children` 直接连不可达节点。
- 节点 ID 稳定是给“重排/回收不漂移”用的：桥接层应把 `NodeSnapshot.id` 映射到稳定的 GPUI 元素/语义节点 ID（例如用稳定 key 的哈希或把稳定 key 编进 ElementId 路径），这样动作监听器与焦点在列表重排后仍指向同一逻辑节点；不要按快照位置生成 ID。
- `Snapshot::root()` 通常是 `Role::Window` 节点。GPUI 的窗口根自己已经是 `accesskit::Role::Window`（`window.rs` `a11y_init` 创建根节点并带窗口标题）；桥接层可把我们的根 `Window` 视为 GPUI 窗口根（把它的可达子节点挂到窗口根下），不要机械地再包一层顶层 Window。若我们的根不是 Window（单组件快照/嵌入场景），把可达子节点挂到宿主容器。
- 动作：为每个声明了动作且 `accessible` 的节点注册 `on_a11y_action` 监听器（或利用 GPUI 内建）；把平台动作归一成 `ActionRequest` 后调用 `SemanticTree::dispatch`，处理器与键盘/指针共用（例如键盘/指针直接调用应用命令，或统一走同一 handler）。校验失败（不可达/禁用/未声明/只读/值不匹配）不应到达命令。
- 焦点：`TreeBuilder::focus` 必须与 GPUI 焦点/FocusHandle 同步（焦点层负责）。GPUI 窗口自动维护 focused 状态与 `Action::Focus`（UIA SetFocus 走 `handle_a11y_action` 的 `AccessKitAction::Focus` 分支，直接 focus 对应 FocusHandle）；桥接层需保证这与模型 `focused` 是同一状态来源。`focused` 不接受节点输入。

### 3.2 GPUI 0.3.0 可写的语义属性（核对结果）

- `Styled`（div）可写：`role`、`aria_label`、`aria_description`、`aria_keyshortcuts`、`aria_active_descendant`（合成子节点标记）、`aria_selected`、`aria_expanded`、`aria_toggled(accesskit::Toggled)`、`aria_value`、`aria_placeholder`、`aria_numeric_value`/`_step`/`_min`/`_max`、`aria_orientation`、`aria_level`、`aria_position_in_set`、`aria_size_of_set`、`aria_row_index/column_index/row_count/column_count`、`on_a11y_action(accesskit::Action, listener: FnMut(Option<&ActionData>, &mut Window, &mut App))`。
- 自动动作：有 click 监听器的节点加 `Action::Click`；有 `FocusHandle`/focusable 的节点加 `Action::Focus`；`on_a11y_action` 显式加动作。`AccessKitAction::Click` 在没有匹配监听器时由 GPUI 回退为在节点 bounds 中心合成 MouseDown/MouseUp（`window.rs` `handle_a11y_action`）；`AccessKitAction::Focus` 回退为 focus 对应 FocusHandle；其它动作没有内置处理，必须注册 `on_a11y_action`。
- 我们的字段 → GPUI setter 的可行映射：
  - `name` → `aria_label`；`description`/`help` → `aria_description`（若两者都有，description 优先；help 的 UIA HelpText 语义需要适配层扩展或记录缺口）；
  - `value` → `aria_value`；`range` → `aria_numeric_value` + `aria_min_numeric_value` + `aria_max_numeric_value` + `aria_numeric_value_step`（`value=None` 时不要写 numeric_value，用 `busy`/进度不确定态语义，GPUI 无 IsIndeterminate setter → 缺口）；`level` → `aria_level(level - 1)`；
  - `selected` → `aria_selected`（仅 `Some` 时）；`expanded` → `aria_expanded`；`checked`（CheckBox/RadioButton/Switch）→ `aria_toggled`（Off/On/Mixed → Toggled::False/True/Mixed）；`pressed`（Button）→ `aria_toggled`；
  - `collection`：容器 `total` → `aria_size_of_set(total)`（List/ListBox 等）；项 `index` → `aria_position_in_set(index)`、`aria_size_of_set(total)`（GPUI 直接 set `position_in_set`，accesskit_windows 转 UIA 时 +1；我们的 index 是 0 起，正确对应）；注意 GPUI `aria_position_in_set` 的 usize 不要传 1 起的值；
  - 动作：`aria_*` 不直接设动作；`Action::Invoke/Toggle/Select` 在平台侧都可能以 `AccessKitAction::Click` 到达（见 `3.3），桥接层按节点角色/已声明动作归一为我们的动作再 dispatch；`Expand/Collapse/SetValue/Focus` 直接对应 `AccessKitAction::{Expand, Collapse, SetValue, Focus}`；`Dismiss/Increment/Decrement` 无对应平台动作（缺口）。
- `Action::ALL` 与平台映射说明见 `2.4。

### 3.3 UIA 模式到 AccessKit 动作的核对（accesskit_windows 0.34.0）

- `InvokePattern.Invoke` → `Action::Click`；`TogglePattern.Toggle` → `Action::Click`；`SelectionItemPattern.Select/AddToSelection/RemoveFromSelection` → `Action::Click`（SelectionItem 是否支持：RadioButton/MenuItemRadio 看 toggled `Some(True|False)`；ListItem/ListBoxOption/MenuListOption/Tab 看 selected `Some(bool)`，所以未选中的项必须设 `selected(false)`；否则没有 SelectionItem 模式）。
- `ValuePattern.SetValue` → `Action::SetValue` + `ActionData::Value`（对应 `ActionValue::Text`）；`RangeValuePattern.SetValue` → `Action::SetValue` + `ActionData::NumericValue`（对应 `ActionValue::Number`）；支持条件分别为控件有 value 且不由 value 提供 label / 有 `numeric_value`。
- `ExpandCollapsePattern.Expand/Collapse` → `Action::Expand/Collapse`（需要 `expanded` 为 `Some(bool)` 且节点声明了 Expand/Collapse 动作；仅当展开状态改变时才会发送）。
- `SetFocus` → `Action::Focus`。`ScrollItemPattern.ScrollIntoView` → `Action::ScrollIntoView`（我们的动作闭集没有 ScrollIntoView，本轮不加；需要时由 M5 VirtualList/滚动任务扩展模型与桥）。
- `TogglePattern` 支持条件：toggled 为 `Some` 且不是 SelectionItem（RadioButton 走 SelectionItem）；`Switch` 的 UIA 控制类型是 `Button`；`CheckBox` 是 `CheckBox`；可切换 `Button` 也用 toggled。
- `SelectionPattern.CanSelectMultiple` 取 `node.is_multiselectable()`，对应 `States::multiselectable`（需在 List/ListBox 设置）。
- UIA 名称：AccessKit 的 `label`（及 `Label` 角色的 value 语义）由 accesskit_windows 映射为 UIA Name；静态文本目标是让 UIA 出现 `ControlType.Text` 并能读出文本。GPUI 目前只有“带 role/aria_label 的 div 类节点”才进 a11y 树（M3 证据：普通绘制文本没有 ControlType.Text），因此 `Text`/`Heading` 必须由桥接层用能进树的节点（如带 role+aria_label 的容器，或适配层直接构造 AccessKit 节点）实现；**这一条尚未验证**，是桥接任务的首要验收点。

### 3.4 GPUI 0.3.0 的缺口（模型已表达，但桥接层目前写不进 GPUI 节点）

- 无 `aria_*` setter：`disabled`、`required`、`invalid`、`read_only`、`busy`、`modal`、`live`、`multiselectable`（后者只在 SelectionPattern 读 `node.is_multiselectable`；GPUI 没有 setter 设置它，需要扩展适配层/直接构造 AccessKit 节点/向上游补丁）；`hidden`/inert 通过在桥接层不生成节点来等效（模型已用 `accessible` 表达）；`focused` 由 GPUI 窗口焦点系统/`FocusHandle` 驱动（模型只派生）。
- 无关系 setter：`labelled_by`/`described_by`/`error_message`/`controls`（GPUI 0.3.0 的 div 只写 label/description/value/placeholder/keyshortcuts/selected/expanded/toggled/numeric/level/position/size 等；AccessKit 本身的 `labelled_by`/`described_by`/`error_message`/`controls` 属性存在，但 GPUI 没有公开入口）。桥接层需在格律侧解析关系文本（例如把 `labelled_by` 目标的文本并入 name，`described_by`/错误节点文本并入 description），或扩展适配层直接写 AccessKit 节点；`error_message` 的 UIA `IsDialog`/错误关联语义需要专门验收。
- 无 `HelpText` 独立属性；`aria_description` 是唯一补充描述入口。
- 无 `active_descendant` 语义的行内导航：模型没有 `active_descendant` 关系（本轮不做），Listbox roving focus 通过把焦点放在活动项上表达；GPUI 的 `aria_active_descendant` 未用。
- `modal` 标志、`live` 区域、`disabled` 等若要在真实 UIA 树里出现，必须在适配层扩展（gpui-scout 任务）或记录为“仅格律快照可见”的缺口；不能把模型快照通过当成真实 UIA 已验证。
- 真实窗口 UIA/Narrator 门禁、静态文本节点、Dialog 以顶层 Window 可定位、虚拟列表总数/当前位置可读、Narrator 人工冒烟仍是未验证项。

### 3.5 平台桥接入后要补的验收

- 真实窗口 UIA 对照 `Snapshot`：名称、角色控制类型、状态（selected/toggled/expanded/PositionInSet/SizeOfSet 等）、Invoke/Toggle/SelectionItem/Value/RangeValue 动作回写；静态文本节点出现在 UIA 树里；Dialog 作为带名称的顶层 Window 可定位；模态打开时后台不可达；关闭后恢复与焦点归还。
- 为 `--all-targets --all-features` 的守卫与 API 快照同步（当前 `PUBLIC_FILES` 已含 `semantics.rs`）。
- 若桥接需要模型新增字段（如 `ScrollIntoView` 动作、`active_descendant`、`has_popup`、`keyshortcuts`、`placeholder`、`invalid` 细分），先改设计/记录，再扩展模型并更新 `Role::ALL`/`Action::ALL` 与快照黄金样例。

## 4. M5 组件如何挂语义

- 每个组件在渲染/布局时把语义节点收集到当前帧的 `TreeBuilder`（或组件树返回的语义片段）：例如 Button → `Role::Button` + `name`（可见文本；图标按钮用显式标签）+ `action(Invoke)` + `action(Focus)` + 可选 `pressed`；CheckBox/Switch → `checked(Some)` + `Toggle`；RadioButton → `checked(Some(bool))` + `Select`（组内 RadioGroup 有组名）；TextField → `Role::TextInput` + `name`（标签文本）+ `value` + `labelled_by(label_id)` + `described_by(help_id)`（有错误时 `invalid(true)` + `error_message(error_id)`，错误节点 `Text` + `live(Polite)`）；TextField/TextArea 的标签、说明、错误都是显式 `Text` 节点（GPUI 不会自动暴露）。
- 列表/虚拟列表：列表容器 `Role::List`（或 ListBox）`collection(Collection::container(total))` + 名称；每个**已实现**的项 `Role::ListItem`（/ListBoxOption）用条目稳定 key 作 `NodeId`、`parent(list)`、`collection(Collection::item(total, index))`（index 为 0 起逻辑索引，来自数据而非视口位置）、`selected(Some(bool))`（可选）、`action(Select)`（可选 `Invoke`）、焦点项 `action(Focus)`；回收掉的项不建节点但仍在 `total` 里。ListView 的“总数/序号”从模型读出，不依赖可见行。
- ComboBox/Select：`Role::ComboBox` + `name` + `expanded(Some(bool))` + `action(Expand)` + `action(Collapse)` + `controls(listbox_id)`（展开时 ListBox 节点存在；收起时不要留悬空 controls，否则构建报 `DanglingRelation`）；ListBox 用 `Role::ListBox` + `name` + `collection(container(total))`，选项 `Role::ListBoxOption` + `selected(Some(false/true))` + `Select`。
- Tabs：TabList + Tab（`selected(Some)` + `Select` + `Focus`）+ TabPanel；Dialog：`Role::Dialog` + `name`（标题文本，通常等于 title 的 name）+ `modal(true)` + `action(Dismiss)`，标题 `Heading`/`Text` 为显式节点，初始焦点落在内容中的可聚焦控件，关闭时重建树（模态消失、焦点回触发者）；Tooltip：`Role::Tooltip` + `name(文本)` 作为节点，触发者 `described_by(tooltip_id)`；Toast/状态/错误：`Text`/`Group` + `live(Polite/Assertive)`（同一事件只由一个节点播报，重复渲染/悬停/焦点变化不重复播报由组件负责）；Progress：`Role::Progress` + `name` + `range(RangeValue::indeterminate 或确定值)` + 可选 `busy(true)`；Slider：`Role::Slider` + `range` + `action(SetValue/Increment/Decrement)` + `name`。
- 动作统一：组件把键盘（Enter/Space/Esc/方向键）、指针与语义动作都汇到同一个命令/事件处理器；语义桥调用 `dispatch` 的 `ActionHandler` 调用的就是这份处理器。焦点层把同一焦点写入 `TreeBuilder::focus`。
- bounds：布局结果（dp）在可访问时用 `PixelBounds::from_dp(rect, ui_scale)` 写 `bounds`；本切片尚未把它接到布局/绘制（由后续布局/焦点/桥接任务接线）。
- 失败产物：构建或分发错误用 `SemanticError::message()`；语义快照用 `Snapshot::to_json_string()` 存为失败产物（engineering-foundation `3 要求保留语义树快照）。

## 5. 验证结果

- `cargo fmt --all -- --check`：通过。
- `cargo test -p gelv-ui --test semantics --test semantics_snapshot -- --test-threads=1`：24/24 通过（19 + 5，纯 CPU，耗时 < 0.1s）。
- `cargo test -p gelv-ui --test api_surface`：5/5 通过（导出快照含 `semantics`；公共文件扫描通过：`semantics.rs` 不含 `gpui/gpui_platform/accesskit/accesskit_windows` 等；公共签名无裸值类型）。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过（0 警告）。
- 全 workspace 检查（`cargo test --workspace --locked`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo fmt --all -- --check`、`cargo deny check`）的结果见提交前记录；若本分支合入前 main 已前进，按 `6 复跑。
- **API 守卫的一处调整（需要评审）**：`FORBIDDEN_BASE_IDENTIFIERS` 增加 `accesskit`、`accesskit_windows`（公共语义模型不得依赖/提及桥 crate），并移除裸 `Window`。原因是语义角色 `Role::Window` 与 GPUI 的 `Window` 类型同名，原来的标识符扫描会把合法的角色变体误报为底座类型；真正的 GPUI `Window` 只能经 `gpui`/`gpui_platform` 路径或私有 `adapter` 进入公共文件，前者仍被禁、后者由导出快照与私有模块断言拦住，因此守卫生效强度不变且多禁了桥 crate。新增其他公开模块/角色时继续同步 `PUBLIC_FILES` 与导出快照。

## 6. 未验证项与遗留

- **平台桥未实现**：GPUI AccessKit/UIA 映射、真实窗口 UIA 冒烟、Narrator 人工门禁全部待 gpui-scout；本记录 `3 给的是接口需求与核对结果，不是已完成验收。
- GPUI 0.3.0 缺 `disabled/required/invalid/read_only/busy/modal/live/multiselectable` 与关系 setter、`HelpText`：模型有、快照能测，但真实 UIA 树目前写不进去；需要适配层扩展（直接构造 AccessKit 节点或扩展 GPUI div）或接受“仅格律快照可见”的暂时缺口，并如实记录。
- 静态文本显式节点如何真正出现在 UIA 树里（用何种 GPUI 节点形状、name 放 label 还是 value、是否得到 `ControlType.Text`）未验证；这是补偿 M3 已知缺口的关键，不能只靠快照测试。
- 虚拟列表的 UIA 项枚举：模型能表达 `total/index`，但 UIA 树里只有已实现项节点；读屏遍历全部 10,000 项需要 M5 VirtualList 滚动同步/按需实现或自定义 UIA provider，本轮只验证了语义层的计数/索引表达。
- `Dismiss`/`Increment`/`Decrement` 在 UIA 无独立动作；`ScrollIntoView` 动作、`active_descendant`、`has_popup`、`keyshortcuts`、`placeholder`、`invalid` 细分（Grammar/Spelling）、表格角色等未纳入本轮闭集；需要时按流程扩展并更新黄金样例与桥接表。
- `name` 与 `labelled_by` 文本一致性、`live` 去重播报、`error_message` 首次出现才播报等播放策略由组件/桥接层负责；模型只校验结构（`error_message` 必须有 `invalid`），不替组件做播报节流。
- `bounds` 尚未由布局/绘制自动产出（模型提供 `PixelBounds::from_dp` 与校验）；焦点/键盘、浮层、滚动/虚拟化、文本输入等子系统尚未与 `semantics` 接线，相关验收在各自任务与桥接任务里完成。
- 本记录只覆盖 M4 第 5 步的语义模型部分；M4 其余子系统（度量/颜色、Box、排版、布局、焦点、文本输入、动效、elevation、浮层、滚动虚拟化）各自有任务与记录。

## 7. 复现与证据

在 worktree 根目录：

```powershell
cargo fmt --all -- --check
cargo test -p gelv-ui --test semantics --test semantics_snapshot -- --test-threads=1
cargo test -p gelv-ui --test api_surface
cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo deny check
```

语义树没有独立证据目录（纯 CPU 测试的断言即证据，黄金快照在 `tests/semantics_snapshot.rs` 中）。失败产物按 engineering-foundation `3 保留 `Snapshot::to_json_string()`。

## 8. 本次变更

- 新增 `gelv/ui/src/semantics.rs`（公开语义模型；`lib.rs` 增加 `pub mod semantics;` 与模块文档条目；根重导出未变）。
- 新增 `gelv/ui/tests/semantics.rs`、`gelv/ui/tests/semantics_snapshot.rs`（24 个纯 CPU 测试）。
- 修改 `gelv/ui/tests/api_surface.rs`：`PUBLIC_FILES` +`semantics.rs`、导出模块快照 +`semantics`、`FORBIDDEN_BASE_IDENTIFIERS` 加入桥 crate 并移除裸 `Window`（理由见 `5）。
- 修改 `gelv/ui/README.md`：`1 已交付/还没做、`3 模块地图与计划清单、`9 已知限制、`10 公开 API、`11 命令。
- 新增本记录 `docs/notes/2026-12-26/2026-12-26-semantics-model.md`。
- 未改：`gelv/ui/Cargo.toml`/`Cargo.lock`（无需新依赖）、`adapter/`、`contract/`、`paint`、`box_model.rs`、`theme.rs`、`metrics.rs`、`tokens.rs`、`testing.rs`，根 `Cargo.toml`/`Cargo.lock`、`gelv/token`、`gelv/theme`、`themes/`、`assets/`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`、`docs/design/`。
## 9. 与 main 的合并

- 功能提交：`a5fa815`（`feat(semantics): 平台无关无障碍语义树模型、动作分发与确定性快照`，7 个文件，+4,929/−7）。
- 提交前 main 已前进到 `12ab31b`（文档状态更新），分支快进合入无冲突；随后 main 又合入 `8033b3b merge: task/m4-motion`（动效运行时，触及 `lib.rs`、`tests/api_surface.rs`、`README.md` 三个共享编辑点），按任务要求在分支上 `git merge main`（不 rebase）解决冲突：
  - `gelv/ui/src/lib.rs`：同时保留 `pub mod motion;` 与 `pub mod semantics;`，两侧的模块文档条目与 `motion` 根重导出都保留；`semantics` 不加重导出。
  - `gelv/ui/tests/api_surface.rs`：`PUBLIC_FILES` 同时登记 `motion.rs` 与 `semantics.rs`（12 项）；导出模块快照同时含 `motion`/`semantics`；保留 `motion` 的根重导出快照；底座禁词表沿用本任务的调整（加 `accesskit`/`accesskit_windows`、移除裸 `Window`）并保留 `motion` 的改动。
  - `gelv/ui/README.md`：模块地图保留 `motion` 与 `semantics` 两行；“计划中模块”删除 `motion` 与 `semantics` 并注明两者已交付（语义树平台桥仍待接 adapter）；“还没做”合并动效运行时已交付的措辞与语义树平台桥的措辞；“已知限制”同时保留动效与语义树两条；“本任务未做”取 main 的更新版并把“语义树/UIA”改为“语义树的平台桥/UIA（语义模型已交付）”；命令速查同时保留 `motion` 与 `semantics` 测试命令；`pub mod motion` 与 `pub mod semantics` 的公开 API 清单都在。
- 合并后复跑（worktree 根目录）：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过；`cargo test --workspace --locked` 全部通过（gelv-ui：api_surface 5、motion 14、semantics 19、semantics_snapshot 5 以及原有截图/输入/compile-fail 等）；`cargo deny check` 通过（advisories/bans/licenses/sources ok）。定向：`cargo test -p gelv-ui --test semantics --test semantics_snapshot --test api_surface --test motion` 全过。
- 未 push、未合并进 main；等 lead 审查后按指示 `git merge --no-ff` 并清理 worktree（保留分支）。
- 第二次合并：main 又合入 `9da6251 merge: task/m4-metrics-color`（颜色值层，新增私有 `color.rs`、改 `metrics.rs`、`contract/mod.rs`、`adapter/paint.rs` 与 `tests/api_surface.rs` 的 color 私有守卫）。再次 `git merge main`（不 rebase）：
  - `gelv/ui/src/lib.rs`：只冲突在 `testing` 模块文档条目；采用 main 的条件公开模块说明（不作 intra-doc 链接）并保留 `semantics` 条目；模块声明自动合并为 `mod color;`（私有）+ `pub mod motion;` + `pub mod semantics;`，`color` 未公开。
  - `gelv/ui/tests/api_surface.rs`：自动合并成功（`color.rs` 保持 crate 私有、不列入 `PUBLIC_FILES`，由 `color_value_layer_stays_crate_private` 守卫；导出模块快照含 `motion`/`semantics`；`api_surface` 测试 6 项通过）。
  - `gelv/ui/README.md`：保留 metrics-color 的“颜色/混合空间/尚未交付/依赖”新版文案并加回语义树平台桥限制与语义树命令；“还没做”“计划中模块”按 color/motion/semantics 均交付后的状态合并（计划中只删已交付项，语义树平台桥仍待 adapter）；命令速查含 `semantics`/`semantics_snapshot`、`color_blending`、`metrics_scale`、`motion`。
- 第二次合并后复跑：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过；`cargo test --workspace --locked` 全部通过（43 个 `test result: ok` 组，无 FAILED）；`cargo deny check` 通过。定向：`api_surface` 6、`color_blending` 1、`metrics_scale` 5、`motion` 14、`semantics` 19、`semantics_snapshot` 5 均通过。
- 第三次合并：main 合入 `5e05563 merge: task/m4-box`（Box 核心）、`9cf6c96 merge: task/m4-api-contract`（组件 API 契约）与 `06083f4 docs(plan)`。再次 `git merge main`（不 rebase）：
  - `gelv/ui/src/lib.rs`：`box_model` 文档条目采用 main 的 Box 核心描述（含 `LeafMeasure` 扩展点），保留 `semantics` 条目；并修复 main 上 `Host` 条目被粘到上一行（`驻留测量；//! - [Host]…`）的合并残留，拆回独立文档行。
  - `gelv/ui/README.md`：模块地图的 `box_model` 行采用 main 的 Box 核心版本并保留 `semantics` 行；“还没做”采用 main 的 Box 核心后版本并把“语义树与 UIA”改为“语义树的平台桥（…语义模型本身已交付）”；`pub mod semantics` 清单、`semantics` 已知限制、`semantics` 命令保留。
  - `gelv/ui/tests/api_surface.rs`：自动合并（`PUBLIC_FILES` 12 项含 `motion.rs`/`semantics.rs`；导出模块含 `motion`/`semantics`；Box 核心新增的 compile-fail 守卫与 `box_core` 测试不变）。
- 第三次合并后复跑：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过；`cargo test --workspace --locked` 全部通过（无 FAILED；含 `semantics` 19、`semantics_snapshot` 5、`api_surface` 6、`box_core` 10、`color_blending` 1、`metrics_scale` 5、`motion` 14 及其它子系统/收尾测试）；`cargo deny check` 通过（advisories/bans/licenses/sources ok）。
- 第四次合并（审查通过后按 lead 指示）：main 合入 typography 核心（`6b6b05a merge: task/m4-typography`）与 text-adapter（`e796e98`）等；再次 `git merge main`（不 rebase）：
  - `gelv/ui/src/lib.rs`：仅模块文档条目冲突；保留 `typography` 条目与 `semantics` 条目；模块声明含 `pub mod typography;`、`pub mod semantics;`、`pub mod motion;` 与私有 `mod color;`；根重导出增加 `typography::{Text, TextAlign, TextOverflow, TextRole, TextTone, WrapStrategy}`，`semantics` 仍不重导出。
  - `gelv/ui/tests/api_surface.rs`：自动合并后 `PUBLIC_FILES` 列表已有 13 项（`typography.rs` 并入）但数组长度仍为 12——按并入后的文件数修正为 `[&str; 13]`；`STYLE_SURFACE_FILES` 保持 `["box_model.rs", "typography.rs"]`；导出模块快照含 `typography`/`semantics`/`motion` 等；根重导出快照含 `typography` 的 6 个名字；禁词表保留 typography 的条目与本任务的 `accesskit`/`accesskit_windows` 调整。
  - `gelv/ui/README.md`（6 处冲突）：`1 已交付清单采用 main 版本（含私有文本适配层与平台无关排版核心），在 `motion` 之后插入 `semantics` 条目并把平台桥引用改为 `10`（合并后章节重排：已知限制 `10、公开 API `11、命令速查 `12、排版核心 `13）；“还没做”采用 main 版本并把“语义树与 UIA”改为语义树平台桥（模型已交付）；模块地图保留 `typography` 行并加 `semantics` 行；“计划中模块”采用 main 版本，删除已交付的 `typography` 与 `semantics`（`semantics` 平台桥待接 adapter 的说明保留）；已知限制保留本任务的语义树条目并采用 main 更新后的“尚未交付的 M4 能力”（“语义树与 UIA”改为平台桥/语义模型已交付）；命令速查与 `13 排版核心整段采用 main 版本，`semantics`/`semantics_snapshot` 测试命令保留在 `12。
  - 基线：16 张 Box 截图/几何基线与 `manifest.json` 未改动；新增 main 带来的 5 张文本基线（`tests/baselines/text/`）与 `manifest.json`，未改既有文本/Box 基线。
- 第四次合并后复跑（worktree 根目录）：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过；`cargo test --workspace --locked` 全部通过（exit 0，无 FAILED；含 `semantics` 19、`semantics_snapshot` 5、`api_surface` 7、`typography` 13、`typography_layout` 13、`text_shape` 2、`text_draw` 1、`text_errors` 1、`box_core` 10、`color_blending` 1、`metrics_scale` 5、`motion` 14 及其它；截图/输入/compile-fail 等全部 ok）；`cargo deny check` 通过（advisories/bans/licenses/sources ok）。
