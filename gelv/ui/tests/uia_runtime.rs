//! 语义树/UIA 运行时集成真实窗口测试（`ViewSession`）：`capture().semantics` 读回 Text/Heading、
//! Pressable、FocusScope 模态对话框、SplitPane 分隔条、bounds 与焦点/模态/inert；
//! `ViewSession::dispatch_action` 走与真实窗口 AccessKit 动作同一个 `RuntimeCore::dispatch_semantic_action`
//! 入口，验证 Invoke/Focus/Toggle 动作回写状态/消息/焦点/快照，禁用/不可达/缺失拒绝且无副作用；
//! 以及 Box/Text 根的最小语义树。
//!
//! AccessKit 合成节点映射与动作还原由 `adapter::a11y` 的 CPU 单元测试覆盖；真实 UIA 读回与 Narrator
//! 人工门禁仍为人工验收（步骤见 README §20 与 docs/notes/2026-12-27/2026-12-27-runtime-uia.md）。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{
    Action, ActionOutcome, ActionRequest, NodeId, Role, Snapshot, ToggleState,
};
use gelv_ui::testing::ViewSession;
use gelv_ui::{
    Box, Element, FocusScope, HStack, ManualClock, MessageSender, Pressable, SizeRule,
    SplitDirection, SplitPane, SplitRatio, SplitState, Text, Theme, UiScale, VStack, tokens,
};

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    App,
    BoxRoot,
    TextRoot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
    Toggle,
    OpenModal,
    CloseModal,
    Mode(Mode),
}

#[derive(Clone)]
struct AppState {
    mode: Mode,
    count: u32,
    enabled: bool,
    modal: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: Mode::App,
            count: 0,
            enabled: false,
            modal: false,
        }
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Inc => state.count += 1,
        Msg::Toggle => state.enabled = !state.enabled,
        Msg::OpenModal => state.modal = true,
        Msg::CloseModal => state.modal = false,
        Msg::Mode(mode) => state.mode = mode,
    }
}

/// 固定 96×48dp 的按钮内容盒（真实窗口里能命中、有正面积 bounds）。
fn button_box() -> Box {
    Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .background(tokens::BG_SURFACE)
}

fn button(label: &str, id: &str, message: Msg) -> Element<Msg> {
    Element::from(
        Pressable::new(|_| Element::from(button_box()))
            .role(Role::Button)
            .name(label)
            .semantic_id(id)
            .on_press(message),
    )
}

fn view(state: &AppState) -> Element<Msg> {
    match state.mode {
        Mode::BoxRoot => Element::from(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .background(tokens::BG_CANVAS),
        ),
        Mode::TextRoot => Element::from(Text::heading("独立文本根")),
        Mode::App => {
            let heading: Element<Msg> = Text::heading("设置").into();
            let count: Element<Msg> = Text::body(format!("计数：{}", state.count)).into();
            let inc = button("增加", "inc", Msg::Inc);
            let toggle = Element::from(
                Pressable::new(|_| Element::from(button_box()))
                    .role(Role::CheckBox)
                    .name("启用")
                    .semantic_id("toggle")
                    .checked(ToggleState::from(state.enabled))
                    .on_press(Msg::Toggle),
            );
            let disabled = Element::from(
                Pressable::new(|_| Element::from(button_box()))
                    .role(Role::Button)
                    .name("禁用按钮")
                    .semantic_id("disabled")
                    .disabled(true)
                    .on_press(Msg::Inc),
            );
            let open = button("打开对话框", "open", Msg::OpenModal);
            let row = HStack::new()
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(inc)
                .child(toggle)
                .child(disabled)
                .child(open);
            let split = Element::from(
                SplitPane::new(
                    SplitDirection::Horizontal,
                    SplitState::new(SplitRatio::HALF),
                )
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_10))
                .divider_name("调整侧栏宽度")
                .first(Element::<Msg>::from(Text::body("左窗格")))
                .second(Element::<Msg>::from(Text::body("右窗格"))),
            );
            let mut stack = VStack::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(heading)
                .child(count)
                .child(row)
                .child(split);
            if state.modal {
                let close = button("关闭", "close", Msg::CloseModal);
                let ok = button("确定", "ok", Msg::Inc);
                let dialog = Element::from(
                    FocusScope::new(HStack::new().child(close).child(ok))
                        .trap(true)
                        .role(Role::Dialog)
                        .name("对话框")
                        .semantic_id("dialog"),
                );
                stack = stack.child(dialog);
            }
            Element::from(stack)
        }
    }
}

fn action(node: &str, kind: Action) -> ActionRequest {
    ActionRequest::new(NodeId::new(node), kind)
}

fn node<'a>(snapshot: &'a Snapshot, id: &str) -> &'a gelv_ui::semantics::NodeSnapshot {
    snapshot.node(id).unwrap_or_else(|| {
        panic!(
            "语义快照缺少节点 {id}（现有：{:?}）",
            snapshot
                .nodes()
                .iter()
                .map(|n| n.id.as_str())
                .collect::<Vec<_>>()
        )
    })
}

#[test]
fn uia_runtime_semantics_snapshot_and_action_dispatch_in_real_window() {
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) 初始语义快照：Window 根、Heading/Text、Button/CheckBox、禁用、分隔条、bounds =====

    let initial = session.capture().expect("初始捕获");
    let snapshot = initial
        .semantics
        .clone()
        .expect("ViewCapture.semantics 应为 Some(Snapshot)");
    let window = node(&snapshot, "window");
    assert_eq!(window.role, Role::Window);
    assert_eq!(window.name.as_deref(), Some("格律应用"));
    let root_bounds = window.bounds.expect("Window 根有视口 bounds");
    assert_eq!(root_bounds.x, 0.0);
    assert_eq!(root_bounds.y, 0.0);
    assert!(root_bounds.width > 0.0 && root_bounds.height > 0.0);
    let heading = node(&snapshot, "window/heading-1");
    assert_eq!(heading.role, Role::Heading);
    assert_eq!(heading.name.as_deref(), Some("设置"));
    let count = node(&snapshot, "window/text-1");
    assert_eq!(count.role, Role::Text);
    assert_eq!(count.name.as_deref(), Some("计数：0"));
    let inc = node(&snapshot, "window/inc");
    assert_eq!(inc.role, Role::Button);
    assert_eq!(inc.name.as_deref(), Some("增加"));
    assert_eq!(inc.actions, vec![Action::Invoke, Action::Focus]);
    let inc_bounds = inc.bounds.expect("按钮有最终布局 bounds");
    assert!(inc_bounds.width > 0.0 && inc_bounds.height > 0.0);
    let toggle = node(&snapshot, "window/toggle");
    assert_eq!(toggle.role, Role::CheckBox);
    assert_eq!(toggle.states.checked, Some(ToggleState::Off));
    assert_eq!(toggle.actions, vec![Action::Toggle, Action::Focus]);
    let disabled = node(&snapshot, "window/disabled");
    assert!(disabled.states.disabled);
    let separator = node(&snapshot, "window/separator-1");
    assert_eq!(separator.role, Role::Separator);
    assert_eq!(separator.name.as_deref(), Some("调整侧栏宽度"));
    let separator_bounds = separator.bounds.expect("分隔条有 bounds");
    assert!(separator_bounds.width >= 8.0, "分隔条命中区至少 8dp");
    assert_eq!(snapshot.focus(), None);
    assert_eq!(snapshot.modal(), None);
    assert!(snapshot.nodes().iter().all(|node| node.accessible));

    // 确定性：无变化的两次捕获语义快照完全一致（含固定字段 JSON）。
    let second = session.capture().expect("再次捕获");
    let second_snapshot = second.semantics.clone().expect("语义快照");
    assert_eq!(snapshot, second_snapshot);
    assert_eq!(
        snapshot.to_json_string(),
        second_snapshot.to_json_string(),
        "语义快照必须确定性"
    );

    // ===== 2) 语义 Invoke：与指针/键盘同一激活入口 → update → 新快照 =====

    assert_eq!(
        session
            .dispatch_action(&action("window/inc", Action::Invoke))
            .expect("语义动作派发"),
        ActionOutcome::Handled
    );
    assert_eq!(
        session.state().count,
        1,
        "语义 Invoke 走 on_press 消息 → update"
    );
    let after_invoke = session.capture().expect("Invoke 后捕获");
    let snapshot = after_invoke.semantics.clone().expect("语义快照");
    assert_eq!(
        node(&snapshot, "window/text-1").name.as_deref(),
        Some("计数：1"),
        "消息重建后文本语义节点名称更新"
    );

    // ===== 3) 语义 Focus：焦点进入同一 FocusModel 目标，键盘 Enter 立即激活它 =====

    assert_eq!(
        session
            .dispatch_action(&action("window/inc", Action::Focus))
            .expect("语义 Focus 派发"),
        ActionOutcome::Handled
    );
    let focused = session.capture().expect("Focus 后捕获");
    let snapshot = focused.semantics.clone().expect("语义快照");
    assert_eq!(snapshot.focus().map(NodeId::as_str), Some("window/inc"));
    assert!(node(&snapshot, "window/inc").states.focused);
    session
        .run_script(&gelv_ui::testing::InputScript::new().key("enter"))
        .expect("Enter 脚本");
    assert_eq!(
        session.state().count,
        2,
        "语义 Focus 的焦点目标与键盘激活共用"
    );
    // 语义 Toggle：CheckBox 的 Toggle 动作走同一 Activate → on_press 消息。
    assert_eq!(
        session
            .dispatch_action(&action("window/toggle", Action::Toggle))
            .expect("语义 Toggle 派发"),
        ActionOutcome::Handled
    );
    assert!(session.state().enabled);
    let toggled = session.capture().expect("Toggle 后捕获");
    let snapshot = toggled.semantics.clone().expect("语义快照");
    assert_eq!(
        node(&snapshot, "window/toggle").states.checked,
        Some(ToggleState::On)
    );

    // ===== 4) 禁用/缺失/未声明动作：Rejected 且不产生消息/状态变化 =====

    assert_eq!(
        session
            .dispatch_action(&action("window/disabled", Action::Invoke))
            .expect("禁用派发"),
        ActionOutcome::Rejected
    );
    assert_eq!(session.state().count, 2, "禁用不激活");
    assert_eq!(
        session
            .dispatch_action(&action("window/missing", Action::Invoke))
            .expect("缺失派发"),
        ActionOutcome::Rejected
    );
    assert_eq!(
        session
            .dispatch_action(&action("window/inc", Action::Expand))
            .expect("未声明动作派发"),
        ActionOutcome::Rejected
    );

    // ===== 5) 模态对话框：modal、背景 inert/不可达、Dismiss 待接线拒绝、关闭恢复 =====

    assert_eq!(
        session
            .dispatch_action(&action("window/open", Action::Invoke))
            .expect("打开对话框"),
        ActionOutcome::Handled
    );
    assert!(session.state().modal);
    let opened = session.capture().expect("模态捕获");
    let snapshot = opened.semantics.clone().expect("语义快照");
    let dialog = node(&snapshot, "window/dialog");
    assert_eq!(dialog.role, Role::Dialog);
    assert_eq!(dialog.name.as_deref(), Some("对话框"));
    assert!(dialog.states.modal);
    assert_eq!(snapshot.modal().map(NodeId::as_str), Some("window/dialog"));
    assert_eq!(
        snapshot.focus().map(NodeId::as_str),
        Some("window/close"),
        "模态打开后初始焦点进入对话框首个可交互项"
    );
    assert!(!node(&snapshot, "window/inc").accessible, "模态后台不可达");
    let count_before = session.state().count;
    assert_eq!(
        session
            .dispatch_action(&action("window/inc", Action::Invoke))
            .expect("后台派发"),
        ActionOutcome::Rejected,
        "模态后台语义动作拒绝且不产生消息"
    );
    assert_eq!(session.state().count, count_before);
    assert_eq!(
        session
            .dispatch_action(&action("window/dialog", Action::Dismiss))
            .expect("Dismiss 派发"),
        ActionOutcome::Rejected,
        "Dismiss 声明存在但浮层接线未合入（待接线拒绝，无副作用）"
    );
    assert!(session.state().modal, "Dismiss 拒绝不改变状态");
    assert_eq!(
        session
            .dispatch_action(&action("window/close", Action::Invoke))
            .expect("关闭对话框"),
        ActionOutcome::Handled
    );
    assert!(!session.state().modal);
    let closed = session.capture().expect("关闭后捕获");
    let snapshot = closed.semantics.clone().expect("语义快照");
    assert!(snapshot.node("window/dialog").is_none());
    assert_eq!(snapshot.modal(), None);
    assert!(
        node(&snapshot, "window/inc").accessible,
        "关闭后后台恢复可达"
    );
    assert_eq!(
        snapshot.focus().map(NodeId::as_str),
        Some("window/inc"),
        "关闭模态归还焦点给打开者（此前焦点在 inc）"
    );
    assert_eq!(
        session
            .dispatch_action(&action("window/inc", Action::Invoke))
            .expect("恢复后派发"),
        ActionOutcome::Handled
    );
    assert_eq!(session.state().count, count_before + 1);

    // ===== 6) Box/Text 根的最小语义树 =====

    session.sender().send(Msg::Mode(Mode::TextRoot));
    let text_root = session.capture().expect("Text 根捕获");
    let snapshot = text_root.semantics.clone().expect("Text 根语义快照");
    let ids: Vec<&str> = snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(ids, vec!["window", "window/heading-1"]);
    assert_eq!(
        node(&snapshot, "window/heading-1").name.as_deref(),
        Some("独立文本根")
    );
    assert_eq!(node(&snapshot, "window/heading-1").role, Role::Heading);
    session.sender().send(Msg::Mode(Mode::BoxRoot));
    let box_root = session.capture().expect("Box 根捕获");
    let snapshot = box_root.semantics.clone().expect("Box 根语义快照");
    let ids: Vec<&str> = snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(ids, vec!["window"], "Box 根只有 Window 语义根");
    session.sender().send(Msg::Mode(Mode::App));
    let restored = session.capture().expect("恢复 App 捕获");
    let snapshot = restored.semantics.clone().expect("语义快照");
    assert!(snapshot.node("window/inc").is_some(), "恢复交互视图语义树");
}
