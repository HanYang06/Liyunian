#![allow(clippy::doc_markdown, clippy::too_many_lines)]
//! 交互原语与元素语义附着的公开 API 测试（纯 CPU，不弹窗）：构建器形状、Into<Element<M>>/validate、
//! SemanticId 公开行为、任意 Element 的语义附着与诊断继承、根重导出与模块路径的一致性。

use std::any::TypeId;
use std::collections::{BTreeSet, HashSet};

use gelv_ui::semantics::{Live, Role, ToggleState};
/// 以泛型约束验证 Clone 实现（避免对 Copy 类型直接调用 clone 触发风格 lint）。
fn clone_of<T: Clone>(value: &T) -> T {
    value.clone()
}

use gelv_ui::{
    Box, Element, FocusScope, InteractionState, Pressable, RovingActivation, RovingAxis,
    RovingFocus, SemanticId, Text, UiError, tokens,
};

/// 测试用消息类型（Clone + 'static；非 Copy 也能构造元素）。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Save,
    Close(u8),
}

#[test]
fn interaction_state_default_is_resting_snapshot() {
    let state = InteractionState::default();
    assert!(!state.hovered());
    assert!(!state.pressed());
    assert!(!state.focus_visible());
    assert!(!state.disabled());
    assert!(!state.loading());
    assert!(!state.selected());
    assert!(!state.invalid());
    assert_eq!(state.checked(), ToggleState::Off);
    assert!(!state.expanded());
    // Clone + Copy + Debug + PartialEq。
    let copied = state;
    let cloned = clone_of(&state);
    assert_eq!(copied, cloned);
    assert!(format!("{state:?}").contains("InteractionState"));
}

#[test]
fn semantic_id_public_construction_and_validation() {
    let id = SemanticId::new("field-1").expect("合法相对标识");
    assert_eq!(id.as_str(), "field-1");
    assert_eq!(id.to_string(), "field-1");
    assert_eq!(id.as_ref(), "field-1");
    assert_eq!(SemanticId::from("field-1"), id);
    assert_eq!(SemanticId::from(String::from("field-1")), id);
    assert_eq!(SemanticId::from(&id), id);
    assert!(format!("{id:?}").contains("field-1"));
    let cases = [
        ("", "语义 id 不能为空或仅空白"),
        ("  \t ", "语义 id 不能为空或仅空白"),
        ("a/b", "语义 id `a/b` 是相对标识，不得包含 '/'"),
        ("a b", "语义 id `a b` 不得包含空白或控制字符（发现 U+0020）"),
        (
            "a\u{7}b",
            "语义 id `a\u{7}b` 不得包含空白或控制字符（发现 U+0007）",
        ),
    ];
    for (raw, expected) in cases {
        let error: UiError = SemanticId::new(raw).expect_err("非法相对标识");
        assert_eq!(error.message(), expected);
        assert_eq!(error.to_string(), expected);
    }
    // Hash/Ord：可放进 HashSet/BTreeSet。
    let hashed: HashSet<SemanticId> = ["name", "value", "error"]
        .into_iter()
        .map(SemanticId::from)
        .collect();
    assert_eq!(hashed.len(), 3);
    let ordered: BTreeSet<SemanticId> = ["value", "error", "name"]
        .into_iter()
        .map(SemanticId::from)
        .collect();
    assert_eq!(
        ordered.iter().map(SemanticId::as_str).collect::<Vec<_>>(),
        vec!["error", "name", "value"]
    );
}

#[test]
#[should_panic(expected = "语义 id `a/b` 是相对标识，不得包含 '/'")]
fn semantic_id_from_str_panics_with_new_error_text() {
    let _ = SemanticId::from("a/b");
}

#[test]
#[should_panic(expected = "语义 id 不能为空或仅空白")]
fn semantic_id_from_string_panics_with_new_error_text() {
    let _ = SemanticId::from(String::from("   "));
}

#[test]
fn pressable_public_api_shapes_convert_into_element_and_validate() {
    let pressable = Pressable::<Msg>::new(|state| {
        if state.pressed() {
            Text::body("按下").into()
        } else {
            Text::body("保存").into()
        }
    })
    .role(Role::Button)
    .name("保存")
    .description("保存当前表单")
    .disabled(false)
    .loading(false)
    .selected(false)
    .invalid(false)
    .checked(ToggleState::Off)
    .expanded(false)
    .focusable(true)
    .focus_radius(tokens::RADIUS_5)
    .semantic_id("save")
    .labelled_by("save-label")
    .described_by("save-hint")
    .described_by("save-hint")
    .error_message("save-error")
    .controls("form")
    .on_press(Msg::Save);
    let element: Element<Msg> = pressable.into();
    assert!(element.validate().is_ok());

    // From 与 Into 两种写法、on_press_with 回调形状、无角色可激活原语。
    let element: Element<Msg> = Element::from(
        Pressable::<Msg>::new(|_| Box::new().into())
            .role(Role::ListItem)
            .name("条目")
            .selected(true)
            .checked(ToggleState::Mixed)
            .focusable(false)
            .on_press_with(|| Msg::Close(3)),
    );
    assert!(element.validate().is_ok());
    let no_role: Element<Msg> = Pressable::new(|_| Box::new().into()).into();
    assert!(no_role.validate().is_ok());
}

#[test]
fn pressable_invalid_content_diagnostic_is_inherited_through_validate() {
    let broken: Element<Msg> = Pressable::<Msg>::new(|_| Element::diagnostic("按钮缺少内容"))
        .role(Role::Button)
        .name("保存")
        .into();
    let error = broken.validate().expect_err("继承内容诊断");
    assert_eq!(error.message(), "按钮缺少内容");
    let wrapped = Element::from(
        Pressable::<Msg>::new(|_| Element::diagnostic("嵌套诊断")).semantic_id("save"),
    );
    assert_eq!(
        wrapped
            .validate()
            .expect_err("两重包装仍继承诊断")
            .message(),
        "嵌套诊断"
    );
}

#[test]
fn focus_scope_public_api_shapes_convert_into_element_and_validate() {
    let element: Element<Msg> = FocusScope::new(Box::new())
        .roving(
            RovingFocus::new(RovingAxis::Horizontal, RovingActivation::FollowFocus).home_end(false),
        )
        .trap(false)
        .role(Role::RadioGroup)
        .name("通知方式")
        .description("选择接收通知的方式")
        .semantic_id("notify")
        .labelled_by("notify-label")
        .described_by("notify-hint")
        .error_message("notify-error")
        .into();
    assert!(element.validate().is_ok());

    let content: Element<Msg> = Text::body("对话框内容").into();
    let modal: Element<Msg> = Element::from(
        FocusScope::new(content)
            .trap(true)
            .role(Role::Dialog)
            .name("删除确认")
            .description("确认后不可恢复"),
    );
    assert!(modal.validate().is_ok());

    // roving 配置直接复用 focus.rs 的公开类型：wrap/home_end/typeahead 链式可控。
    let config = RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm)
        .wrap(false)
        .home_end(false)
        .typeahead(true);
    let menu: Element<Msg> = FocusScope::new(Box::new())
        .roving(config)
        .role(Role::Menu)
        .name("操作")
        .into();
    assert!(menu.validate().is_ok());
}

#[test]
fn element_semantic_attachments_compile_on_box_text_pressable_and_focus_scope() {
    let boxed: Element<Msg> = Box::new().into();
    let decorated_box = boxed
        .semantic_id("panel")
        .semantic_scope()
        .labelled_by("panel-title")
        .described_by("panel-hint")
        .error_message("panel-error")
        .controls("panel-list")
        .semantic_live(Live::Polite);
    assert!(decorated_box.validate().is_ok());

    let text: Element<Msg> = Text::body("标题").into();
    let decorated_text = text
        .semantic_id("panel-title")
        .semantic_scope()
        .labelled_by("panel-title")
        .described_by("panel-hint")
        .error_message("panel-error")
        .controls("panel-list")
        .semantic_live(Live::Assertive);
    assert!(decorated_text.validate().is_ok());

    // Pressable/FocusScope 转成 Element 后仍可继续附着外层语义（包装层与节点自身属性合并由运行时读取）。
    let pressable: Element<Msg> = Pressable::new(|_| Box::new().into())
        .role(Role::Button)
        .name("打开")
        .semantic_id("open")
        .into();
    let decorated_pressable = pressable
        .semantic_id("open-wrapper")
        .semantic_live(Live::Polite);
    assert!(decorated_pressable.validate().is_ok());

    let scope: Element<Msg> = FocusScope::new(Box::new())
        .role(Role::List)
        .semantic_id("list")
        .into();
    let decorated_scope = scope.semantic_scope().semantic_live(Live::Polite);
    assert!(decorated_scope.validate().is_ok());
}

#[test]
fn element_semantic_wrapper_inherits_inner_diagnostics() {
    let broken: Element<Msg> = Element::diagnostic("语义诊断");
    let wrapped = broken.semantic_id("x").described_by("y").semantic_scope();
    assert_eq!(
        wrapped.validate().expect_err("继承诊断").message(),
        "语义诊断"
    );
}

#[test]
fn interaction_types_are_reexported_at_crate_root_and_module_paths() {
    // 根重导出的类型与模块路径是同一个类型。
    assert_eq!(
        TypeId::of::<RovingFocus>(),
        TypeId::of::<gelv_ui::focus::RovingFocus>()
    );
    assert_eq!(
        TypeId::of::<RovingActivation>(),
        TypeId::of::<gelv_ui::focus::RovingActivation>()
    );
    assert_eq!(
        TypeId::of::<RovingAxis>(),
        TypeId::of::<gelv_ui::focus::RovingAxis>()
    );
    assert_eq!(
        TypeId::of::<InteractionState>(),
        TypeId::of::<gelv_ui::interaction::InteractionState>()
    );
    assert_eq!(
        TypeId::of::<Pressable<Msg>>(),
        TypeId::of::<gelv_ui::interaction::Pressable<Msg>>()
    );
    assert_eq!(
        TypeId::of::<FocusScope<Msg>>(),
        TypeId::of::<gelv_ui::interaction::FocusScope<Msg>>()
    );
    assert_eq!(
        TypeId::of::<SemanticId>(),
        TypeId::of::<gelv_ui::semantics::SemanticId>()
    );
}

#[test]
fn public_state_snapshot_drives_content_closure_without_page_update() {
    // 内容闭包只依赖传入的 InteractionState；不同状态的输出都是合法元素。
    let element: Element<Msg> = Pressable::new(|state| {
        let text = if state.disabled() {
            "不可用"
        } else if state.loading() {
            "加载中"
        } else if state.hovered() {
            "悬停"
        } else {
            "默认"
        };
        Text::body(text).into()
    })
    .role(Role::Button)
    .name("发送")
    .into();
    assert!(element.validate().is_ok());
}
