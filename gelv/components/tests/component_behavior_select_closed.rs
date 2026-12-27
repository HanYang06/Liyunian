//! 批 4b Select 真实窗口（闭合态）行为测试：字段框架 + ComboBox 触发控件挂载与语义构建（closed，不展开列表）、
//! 键盘 Tab/Enter 激活触发控件发 on_open_change(true)、禁用触发控件不可聚焦且不激活、只读触发控件可聚焦但不发打开请求、
//! 指针点击触发控件同样只发打开请求（页面忽略请求时保持闭合、无浮层）。展开列表（Popup 内容里的 Listbox 交互）依赖的
//! 浮层内容 RuntimeHook 与内容内 ScrollArea 已由 m4-overlays-content / m4-overlay-followup 合入；本测试不展开，
//! Select 展开行为测试仍是覆盖缺口（见 API 审计记录）。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_components::box_model::FillWeight;
use gelv_components::{Box, ControlSize, Element, Select, SelectOption, SizeRule, VStack, tokens};
use gelv_theme::ThemeProfile;
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, UiScale};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    OpenChanged(bool),
    Changed(u8),
}

#[derive(Clone, Default)]
struct State {
    log: Vec<String>,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        // 页面收到打开请求后故意不写回 open=true：保持闭合便于验证触发控件路径（展开列表依赖未合入的内容 hook）。
        Msg::OpenChanged(open) => state.log.push(format!("open:{open}")),
        Msg::Changed(value) => state.log.push(format!("change:{value}")),
    }
}

fn view(_state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let main = Select::new(
        "摘要频率",
        Some(1_u8),
        [
            SelectOption::new(1_u8, "每天"),
            SelectOption::new(2_u8, "每周").disabled(true),
        ],
    )
    .placeholder("请选择摘要频率")
    .description("选择摘要的发送节奏")
    .error(Some("请选择摘要频率".to_owned()))
    .required(true)
    .size(ControlSize::Md)
    .show_label(true)
    .open(false)
    .on_change(Msg::Changed)
    .on_open_change(Msg::OpenChanged);
    let disabled = Select::new("禁用的频率", None::<u8>, [SelectOption::new(1_u8, "每天")])
        .error(Some("禁用时不显示".to_owned()))
        .disabled(true)
        .on_change(Msg::Changed)
        .on_open_change(Msg::OpenChanged);
    let read_only = Select::new("只读频率", Some(1_u8), [SelectOption::new(1_u8, "每天")])
        .placeholder("不可更改")
        .read_only(true)
        .on_change(Msg::Changed)
        .on_open_change(Msg::OpenChanged);
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(background)
        .child(disabled)
        .child(main)
        .child(read_only)
        .into()
}

fn node_rect(capture: &ViewCapture, path: &str) -> Rect {
    capture
        .geometry
        .node(path)
        .unwrap_or_else(|| panic!("缺少几何路径 {path}"))
        .border_box
}

fn click_center(session: &mut ViewSession<State, Msg>, path: &str) {
    let capture = session.capture().expect("点击前捕获");
    let rect = node_rect(&capture, path);
    let x = rect.origin.x + rect.size.width / 2.0;
    let y = rect.origin.y + rect.size.height / 2.0;
    session
        .run_script(&InputScript::new().click(x, y))
        .expect("点击脚本");
}

#[test]
fn select_trigger_closed_state_semantics_focus_and_open_requests() {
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
    .expect("闭合 Select 视图应能挂载（含 ComboBox 语义构建）");

    // 初始：无浮层、无消息；字段根/触发控件几何可按身份路径读取。
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "闭合 Select 无浮层");
    assert!(session.state().log.is_empty(), "初始无消息");
    // 触发控件在字段根子项 1（Popup）的触发者内容槽 `/c` 上（几何约定：Pressable/Popup 触发者为 `/c`，
    // 与 component_behavior_batch4 的 `/2/c`、`/3/c` 一致）；字段子项 0=label、1=Popup、2=message。
    let main_trigger = node_rect(&initial, "/2/1/c");
    assert!(
        main_trigger.size.width > 0.0 && main_trigger.size.height >= 28.0,
        "主触发控件几何（Md 高至少 28dp）：{main_trigger:?}"
    );
    let disabled_trigger = node_rect(&initial, "/1/1/c");
    let read_only_trigger = node_rect(&initial, "/3/1/c");
    assert!(
        disabled_trigger.size.height >= 28.0 && read_only_trigger.size.height >= 28.0,
        "禁用/只读触发控件几何：{disabled_trigger:?} {read_only_trigger:?}"
    );

    // 先点击空白画布激活窗口（空白处无目标、不改变焦点与消息）。
    let viewport = node_rect(&initial, "/").size;
    session
        .run_script(&InputScript::new().click(viewport.width / 2.0, viewport.height - 20.0))
        .expect("点击空白激活窗口");
    assert!(session.state().log.is_empty(), "空白点击不产生消息");

    // 键盘：视图顺序为 [禁用, 主, 只读]；Tab 必须跳过禁用的 Select 落到主触发控件，Enter 激活
    // （Role::ComboBox → FocusRole::Button，Enter 立即激活）→ 打开请求一次。
    session
        .run_script(&InputScript::new().key("tab"))
        .expect("Tab 聚焦主触发控件");
    session
        .run_script(&InputScript::new().key("enter"))
        .expect("Enter 激活主触发控件");
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned()],
        "Tab 跳过禁用 Select；Enter 激活主触发控件发一次 on_open_change(true)"
    );
    // 再 Tab 落到只读 Select；只读触发控件可聚焦但不发打开请求。
    session
        .run_script(&InputScript::new().key("tab"))
        .expect("Tab 跳过禁用、聚焦只读");
    session
        .run_script(&InputScript::new().key("enter"))
        .expect("Enter 激活只读触发控件（无消息）");
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned()],
        "只读触发控件可聚焦但不发打开请求"
    );
    // 指针：点击禁用/只读触发控件不发消息；点击主触发控件发打开请求。
    click_center(&mut session, "/1/1/c");
    click_center(&mut session, "/3/1/c");
    assert_eq!(
        session.state().log.len(),
        1,
        "点击禁用/只读触发控件不产生消息：{:?}",
        session.state().log
    );
    click_center(&mut session, "/2/1/c");
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned(), "open:true".to_owned()],
        "点击主触发控件发一次 on_open_change(true)"
    );
    // 页面忽略打开请求：仍保持闭合、无浮层、没有 on_change。
    let after = session.capture().expect("请求后捕获");
    assert!(after.geometry.overlays().is_empty(), "未写回 open 时不展开");
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("change:")),
        "闭合态触发控件不产生 on_change：{:?}",
        session.state().log
    );
}
