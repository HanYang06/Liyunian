//! text_input 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 文本输入原语 `TextInput<M>`：共享句柄 + 文本排版角色/tone + 占位/只读/禁用/无效属性 + 无载荷消息回调。
///
/// 由 `TextInput` 原语加字段框架组合成 `TextField`/`TextArea`（M5 组件）；单行/多行由绑定句柄决定，
/// 行数与可见行数由 `TextArea` 的布局约束给出。原语负责接线（焦点与键盘/IME/指针选区、编辑命令与事务、
/// 光标/选区/preedit 绘制与滚入、只读/禁用行为、textbox 语义与 SetValue）；不负责字段标签/说明/错误布局、
/// 清除按钮（组件用 `Pressable` + `on_press_with` 写回 `set_text("")` 并发 `on_change`）、提交按钮与业务校验。
///
/// 回调是**无载荷消息值**：`on_change` 只在已提交文本改变时发一次（应用读 `state.text()`；preedit 更新、
/// 仅移动光标不发）；`on_submit` 只在单行 Enter（非组字）时发一次（多行 Enter 只插入换行；多行是否用
/// 主修饰键+Enter 提交由 `TextArea` 组件决定，本原语不映射主修饰键+Enter）；`on_focus`/`on_blur` 由运行时在
/// 焦点变化时各发一次。回调返回 `M` 入队的语义由运行时负责。
///
/// 属性：`disabled` 不接收焦点/指针/编辑；`read_only` 可聚焦、可选择、可复制但不能修改文本与历史；
/// `invalid` 只影响语义与视觉，不改变文本也不拦截下一次输入（text-input.md §6）。文本用 `text_role`/`tone`
/// 选排版角色与语义颜色，不暴露字体、字号、字重或裸颜色。
///
/// 语义属性：`semantic_id`/`labelled_by`/`described_by`/`error_message(impl Into<SemanticId>)` 写入节点的
/// `SemanticAttrs`（与 `Pressable`/`FocusScope` 同一约定）；运行时用 `interaction::semantic_attrs_of` 从内到外
/// 合并读取（外层 `Element::semantic_id` 等附着可覆盖 id/labelled_by/error_message 并追加 described_by）。
/// `SemanticId` 是 `semantics` 的相对标识（非空、无 `/` 与空白）；名称/标签/说明/错误关系由字段组件通过
/// 语义属性建立，本原语不设置名称。
#[allow(clippy::struct_excessive_bools)] // disabled/read_only/invalid/required 是独立可同时成立的契约布尔属性。
pub struct TextInput<M: Clone + 'static> {
    pub(super) state: TextInputState,
    pub(super) text_role: TextRole,
    pub(super) tone: TextTone,
    pub(super) placeholder: Option<String>,
    pub(super) disabled: bool,
    pub(super) read_only: bool,
    pub(super) invalid: bool,
    pub(super) required: bool,
    pub(super) min_rows: Option<u8>,
    pub(super) max_rows: Option<u8>,
    pub(super) on_change: Option<M>,
    pub(super) on_submit: Option<M>,
    pub(super) on_focus: Option<M>,
    pub(super) on_blur: Option<M>,
    pub(super) attrs: SemanticAttrs,
}

impl<M: Clone + 'static> TextInput<M> {
    /// 用父层共享句柄创建一个输入原语：默认 `TextRole::Body`、`TextTone::Primary`、可编辑、非只读、非无效、
    /// 无占位文字、无回调。
    #[must_use]
    pub fn new(state: TextInputState) -> Self {
        Self {
            state,
            text_role: TextRole::Body,
            tone: TextTone::Primary,
            placeholder: None,
            disabled: false,
            read_only: false,
            invalid: false,
            required: false,
            min_rows: None,
            max_rows: None,
            on_change: None,
            on_submit: None,
            on_focus: None,
            on_blur: None,
            attrs: SemanticAttrs::default(),
        }
    }

    /// 文本的排版角色（默认 `TextRole::Body`；决定字号/行高/字体栈 token，不接受裸字号或族名）。
    #[must_use]
    pub fn text_role(mut self, role: TextRole) -> Self {
        self.text_role = role;
        self
    }

    /// 文本的语义 tone（默认 `TextTone::Primary`；颜色经角色映射到 `color.text.*`）。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 占位文字（文本为空时由绘制层显示；不进入值、不影响 on_change 与语义值）。
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// 禁用：不接收焦点、指针与编辑（运行时据此拒绝路由；语义 `states.disabled`）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 只读：可聚焦、可选择、可复制，不能修改文本与历史（语义 `states.read_only`；SetValue 被拒绝）。
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// 校验失败：只影响语义/视觉（`states.invalid`），不改变文本也不拦截下一次输入。
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// 必填（语义 `states.required`；不改变编辑行为与文本）。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// 显式可访问名称（覆盖按 `labelled_by` 标签文本派生的名称；字段组件把可见标签文本传进来，
    /// `show_label(false)` 隐藏可见标签时仍保留名称）。
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.attrs.name = Some(name.into());
        self
    }

    /// 最小可见行数（≥1；0 按 1）：多行输入至少按这么多行高布局（字段组件据 `TextAreaHeight` 设置）。
    /// 单行输入忽略；高度由运行时按真实主题的正文行高换算（组件层不读裸像素）。
    #[must_use]
    pub fn min_rows(mut self, rows: u8) -> Self {
        self.min_rows = Some(if rows == 0 { 1 } else { rows });
        self
    }

    /// 最大可见行数（≥1；0 按 1；小于最小行数时按最小行数）：超过后内容裁剪，由外层字段/内部滚动承载。
    /// 单行输入忽略；与 `min_rows` 一起表达 `TextAreaHeight` 的固定/自动增高高度范围。
    #[must_use]
    pub fn max_rows(mut self, rows: u8) -> Self {
        self.max_rows = Some(if rows == 0 { 1 } else { rows });
        self
    }

    /// 已提交文本改变时发出的无载荷消息（preedit 更新、仅移动光标不发；应用读 `state.text()`）。
    #[must_use]
    pub fn on_change(mut self, message: M) -> Self {
        self.on_change = Some(message);
        self
    }

    /// 单行 Enter 提交时发出的消息（多行 Enter 插入换行不触发；组字中 Enter 只确认组字，不提交）。
    #[must_use]
    pub fn on_submit(mut self, message: M) -> Self {
        self.on_submit = Some(message);
        self
    }

    /// 获得焦点时发出的消息（由运行时在焦点变化时发一次）。
    #[must_use]
    pub fn on_focus(mut self, message: M) -> Self {
        self.on_focus = Some(message);
        self
    }

    /// 失去焦点时发出的消息（由运行时在焦点变化时发一次）。
    #[must_use]
    pub fn on_blur(mut self, message: M) -> Self {
        self.on_blur = Some(message);
        self
    }

    /// 相对语义 id（相对当前语义作用域，见组件契约 §6.6）；运行时按 `semantic_attrs_of` 合并读取。
    #[must_use]
    pub fn semantic_id(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.id = Some(id.into());
        self
    }

    /// 关联标签节点（相对当前语义作用域的 id；字段组件用它指向 label）。
    #[must_use]
    pub fn labelled_by(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.labelled_by = Some(id.into());
        self
    }

    /// 关联描述节点（相对当前语义作用域的 id）；按调用顺序累积，重复 id 只保留第一次。
    #[must_use]
    pub fn described_by(mut self, id: impl Into<SemanticId>) -> Self {
        let id = id.into();
        if !self.attrs.described_by.contains(&id) {
            self.attrs.described_by.push(id);
        }
        self
    }

    /// 关联错误消息节点（相对当前语义作用域的 id；字段组件用它指向错误文案）。
    #[must_use]
    pub fn error_message(mut self, id: impl Into<SemanticId>) -> Self {
        self.attrs.error_message = Some(id.into());
        self
    }
}

/// `TextInput` 的元素树节点（crate 内运行时用 `node.as_any().downcast_ref::<TextInputNode<M>>()` 读取）。
///
/// 子元素为空、静态校验没有诊断（单行/多行与 TextField/TextArea 的匹配由 M5 字段组件校验；同一句柄被两个
/// 已挂载控件绑定是运行时挂载诊断，用 `TextInputState::bind_owner` 检查）。节点不是 `Clone`：元素树重建时
/// 由视图函数重新构造，父层句柄（`TextInputState`）的克隆保持同一缓冲区。节点自身携带 `SemanticAttrs`
/// （`semantic_id`/`labelled_by`/`described_by`/`error_message`），运行时用 `interaction::semantic_attrs_of`
/// 与外层语义附着合并读取（合并链的底层）。
#[allow(dead_code)]
// 运行时通过 downcast 读取句柄/属性/回调；运行时接线接入前暂无生产读取方。
#[allow(clippy::struct_excessive_bools)] // 与 TextInput 同：disabled/read_only/invalid/required 独立成立。
pub(crate) struct TextInputNode<M: Clone + 'static> {
    pub(super) state: TextInputState,
    pub(super) text_role: TextRole,
    pub(super) tone: TextTone,
    pub(super) placeholder: Option<String>,
    pub(super) disabled: bool,
    pub(super) read_only: bool,
    pub(super) invalid: bool,
    pub(super) required: bool,
    pub(super) min_rows: Option<u8>,
    pub(super) max_rows: Option<u8>,
    pub(super) on_change: Option<M>,
    pub(super) on_submit: Option<M>,
    pub(super) on_focus: Option<M>,
    pub(super) on_blur: Option<M>,
    pub(super) attrs: SemanticAttrs,
}

#[allow(dead_code)]
impl<M: Clone + 'static> TextInputNode<M> {
    /// 绑定的共享句柄。
    #[must_use]
    pub(crate) fn state(&self) -> &TextInputState {
        &self.state
    }

    /// 文本排版角色。
    #[must_use]
    pub(crate) fn text_role(&self) -> TextRole {
        self.text_role
    }

    /// 文本语义 tone。
    #[must_use]
    pub(crate) fn tone(&self) -> TextTone {
        self.tone
    }

    /// 占位文字；未设置时为 `None`。
    #[must_use]
    pub(crate) fn placeholder(&self) -> Option<&str> {
        self.placeholder.as_deref()
    }

    /// 是否禁用。
    #[must_use]
    pub(crate) fn disabled(&self) -> bool {
        self.disabled
    }

    /// 是否只读。
    #[must_use]
    pub(crate) fn read_only(&self) -> bool {
        self.read_only
    }

    /// 是否校验失败。
    #[must_use]
    pub(crate) fn invalid(&self) -> bool {
        self.invalid
    }

    /// 是否必填（语义 `states.required`）。
    #[must_use]
    pub(crate) fn required(&self) -> bool {
        self.required
    }

    /// 最小可见行数（规范化后；未设置时为 `None`）。
    #[must_use]
    pub(crate) fn min_rows(&self) -> Option<u8> {
        self.min_rows
    }

    /// 最大可见行数（规范化后；未设置时为 `None`）。
    #[must_use]
    pub(crate) fn max_rows(&self) -> Option<u8> {
        self.max_rows
    }

    /// `on_change` 的无载荷消息（已提交文本改变时发一次）。
    #[must_use]
    pub(crate) fn on_change_message(&self) -> Option<&M> {
        self.on_change.as_ref()
    }

    /// `on_submit` 的无载荷消息（单行 Enter 提交时发一次）。
    #[must_use]
    pub(crate) fn on_submit_message(&self) -> Option<&M> {
        self.on_submit.as_ref()
    }

    /// `on_focus` 的无载荷消息。
    #[must_use]
    pub(crate) fn on_focus_message(&self) -> Option<&M> {
        self.on_focus.as_ref()
    }

    /// `on_blur` 的无载荷消息。
    #[must_use]
    pub(crate) fn on_blur_message(&self) -> Option<&M> {
        self.on_blur.as_ref()
    }

    /// 语义附着属性（相对 id、标签/描述/错误关系；由 `interaction::semantic_attrs_of` 从内到外合并读取）。
    #[must_use]
    pub(crate) fn semantic_attrs(&self) -> &SemanticAttrs {
        &self.attrs
    }
}

impl<M: Clone + 'static> ElementNode<M> for TextInputNode<M> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "text-input"
    }
}
