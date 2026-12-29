//! text_input_wiring 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 指针拖动（内容坐标 dp）：拖动中把选区焦点扩展到最近的 grapheme 边界（保持按下时的 anchor）。
/// 没有在拖动、控件禁用或没有可用布局时返回未消费/无变化。
pub(crate) fn pointer_move(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    point: Point,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    if attributes.disabled {
        return TextInputApply::default();
    }
    let Some(anchor) = controller.drag_anchor else {
        return TextInputApply::default();
    };
    let mut flags = settle_composition(state, attributes.read_only);
    // 组字确认可能改写文本；anchor 只在文本没变时仍然有效。
    let anchor = if flags.text_changed || flags.composition_changed {
        state.with_model(|model| model.selection().anchor())
    } else {
        anchor
    };
    let display = state.display();
    let Some(geometry) = host.geometry(&display.text) else {
        return complete(state, host, true, flags, false);
    };
    let hit = geometry.offset_at(point);
    let outcome = state.with_model(|model| model.set_selection(anchor, hit));
    flags.merge(&outcome);
    controller.goal_x = None;
    complete(state, host, true, flags, false)
}

/// 指针抬起或捕获丢失：结束拖动（不改选区、不激活）；返回之前是否在拖动。
pub(crate) fn pointer_up(controller: &mut TextInputController) -> bool {
    controller.drag_anchor.take().is_some()
}

/// 语义 SetValue 动作：用 `replace_text_with_history` 把请求文本作为一次可撤销的用户级替换写入缓冲区，
/// 并触发 on_change 规则（文本改变时 `text_changed = true`，只发一次；相同文本不改变）。
///
/// 归一化按单/多行规则（单行换行/制表符转空格，多行 CRLF→LF）；禁用或只读时拒绝（返回未消费，由语义层
/// 的只读校验与运行时状态共同保证）。组字中的 SetValue 取消活动组字再替换。
pub(crate) fn apply_set_value(
    state: &TextInputState,
    attributes: TextInputAttributes,
    value: &str,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    if attributes.disabled || attributes.read_only {
        return TextInputApply::default();
    }
    let flags = state.with_model(|model| {
        let mut flags = Flags::default();
        flags.merge(&model.replace_text_with_history(value));
        flags
    });
    complete(state, host, true, flags, false)
}

/// textbox 的语义描述（运行时把它写成语义节点；本任务不建语义树、不做 UIA 桥）。
///
/// 角色：单行 `Role::TextInput`、多行 `Role::MultilineTextInput`；值：已提交文本（不含 preedit）；
/// 状态：`States::{read_only, disabled, invalid}`（focused 由语义树焦点派生，不在这里写）；
/// 动作：`TextInputSemantics::ACTIONS`（`SetValue` 与 `Focus`；只读/禁用时 `accepts_set_value = false`，语义层
/// 也会对只读节点拒绝 SetValue）。名称/标签/说明/错误关系由组件通过语义属性（`labelled_by`/`described_by`/
/// `error_message`）关联，不在此重复；本描述不产生任何 live 播报（每次击键不向辅助技术狂发消息）。
/// 当前语义模型没有选区字段：`selection` 作为平台桥（UIA/TextPattern 选区）的接点暴露，待语义层扩展。
// 无障碍状态位（只读/禁用/无效/SetValue 可用）是独立可同时成立的属性。
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextInputSemantics {
    /// 单行 `Role::TextInput`；多行 `Role::MultilineTextInput`。
    pub(crate) role: Role,
    /// 已提交文本（不含 preedit）；写入语义节点 value。
    pub(crate) value: String,
    /// 选区（anchor/focus 字节偏移）；当前语义模型没有选区字段，作为平台桥的接点暴露。
    pub(crate) selection: Selection,
    /// 只读（`States::read_only`）。
    pub(crate) read_only: bool,
    /// 禁用（`States::disabled`）。
    pub(crate) disabled: bool,
    /// 校验失败（`States::invalid`）。
    pub(crate) invalid: bool,
    /// 必填（`States::required`；由运行时按 `TextInput` 节点的 required 属性回填）。
    pub(crate) required: bool,
    /// SetValue 动作是否可用（未禁用且未只读）。
    pub(crate) accepts_set_value: bool,
}

impl TextInputSemantics {
    /// 文本输入框允许的语义动作：`SetValue` 与 `Focus`（与 `semantics` 的角色表一致）。
    pub(crate) const ACTIONS: [Action; 2] = [Action::SetValue, Action::Focus];
}

/// 读取当前 textbox 语义描述；不改变输入状态。
#[must_use]
pub(crate) fn semantics(
    state: &TextInputState,
    attributes: TextInputAttributes,
    invalid: bool,
) -> TextInputSemantics {
    let (value, selection) = state.with_model(|model| (model.text().to_owned(), model.selection()));
    TextInputSemantics {
        role: if state.is_multiline() {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        },
        value,
        selection,
        read_only: attributes.read_only,
        disabled: attributes.disabled,
        invalid,
        required: false,
        accepts_set_value: !attributes.disabled && !attributes.read_only,
    }
}
