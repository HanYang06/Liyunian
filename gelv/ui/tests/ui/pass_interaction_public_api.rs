// 只用公开交互原语、闭集角色/状态、SemanticId 与 Element 语义附着的调用形状必须编译并校验通过。
use gelv_ui::semantics::{Live, Role, ToggleState};
use gelv_ui::{
    Box, Element, FocusScope, InteractionState, Pressable, RovingActivation, RovingAxis, RovingFocus,
    SemanticId, Text, tokens,
};

#[derive(Clone)]
enum Msg {
    Save,
    Close,
}

fn main() {
    let id = SemanticId::new("save").expect("合法相对语义 id");
    assert_eq!(id.as_str(), "save");
    assert_eq!(SemanticId::from("hint").as_str(), "hint");

    let pressable: Element<Msg> = Pressable::new(|state: InteractionState| {
        if state.hovered() {
            Text::body("悬停保存").into()
        } else {
            Text::body("保存").into()
        }
    })
    .role(Role::Button)
    .name("保存")
    .description("保存当前表单")
    .selected(false)
    .invalid(false)
    .checked(ToggleState::Off)
    .expanded(false)
    .loading(false)
    .disabled(false)
    .focusable(true)
    .focus_radius(tokens::RADIUS_5)
    .semantic_id("save")
    .labelled_by("save-label")
    .described_by("save-hint")
    .error_message("save-error")
    .controls("form")
    .on_press(Msg::Save)
    .into();
    assert!(pressable.validate().is_ok());

    let dynamic: Element<Msg> = Pressable::<Msg>::new(|_| Box::new().into())
        .role(Role::ListItem)
        .selected(true)
        .on_press_with(|| Msg::Close)
        .into();
    assert!(dynamic.validate().is_ok());

    let scope: Element<Msg> = FocusScope::new(Box::new())
        .roving(
            RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm).typeahead(true),
        )
        .trap(false)
        .role(Role::Menu)
        .name("操作")
        .description("条目列表")
        .semantic_id("menu")
        .labelled_by("menu-label")
        .described_by("menu-hint")
        .error_message("menu-error")
        .into();
    assert!(scope.validate().is_ok());

    let modal: Element<Msg> = FocusScope::new(Text::body("确认"))
        .trap(true)
        .role(Role::Dialog)
        .name("删除确认")
        .into();
    assert!(modal.validate().is_ok());

    let base: Element<Msg> = Box::new().into();
    let annotated: Element<Msg> = base
        .semantic_id("panel")
        .semantic_scope()
        .labelled_by("panel-title")
        .described_by("panel-hint")
        .error_message("panel-error")
        .controls("panel-list")
        .semantic_live(Live::Polite);
    assert!(annotated.validate().is_ok());

    let title: Element<Msg> = Text::body("标题").into();
    let text: Element<Msg> = title
        .semantic_id("panel-title")
        .semantic_live(Live::Assertive);
    assert!(text.validate().is_ok());
}
