//! Select 大选项集（10,000 项）真实窗口行为测试：Popup 内 VirtualList 惰性实现（只实现可见 ± overscan 附近
//! 选项，语义树只含实现项而集合总数/序号完整）、初始选中项（5000）作为活动项并已滚入视野、方向键/Home/End/
//! 多字符 typeahead 跳转、选中与活动按稳定标签跨滚动保持、Enter 提交同值只关闭/异值只发一次 on_change。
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
use gelv_components::{Box, Element, Select, SelectOption, SizeRule, VStack, tokens};
use gelv_theme::ThemeProfile;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{Collection, NodeSnapshot, Role};
use gelv_ui::testing::{self, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, UiScale};

const COUNT: u32 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Changed(u32),
    OpenChanged(bool),
}

#[derive(Clone)]
struct State {
    value: Option<u32>,
    open: bool,
    log: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            value: Some(5000),
            open: false,
            log: Vec::new(),
        }
    }
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Changed(value) => {
            state.value = Some(value);
            state.open = false;
            state.log.push(format!("change:{value}"));
        }
        Msg::OpenChanged(open) => {
            state.open = open;
            state.log.push(format!("open:{open}"));
        }
    }
}

fn label(index: u32) -> String {
    format!("item{index:05}")
}

fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let options = (0..COUNT).map(|index| SelectOption::new(index, label(index)));
    let select = Select::new("大量选项", state.value, options)
        .placeholder("请选择")
        .open(state.open)
        .on_change(Msg::Changed)
        .on_open_change(Msg::OpenChanged);
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(background)
        .child(select)
        .into()
}

fn snapshot(capture: &ViewCapture) -> &gelv_ui::semantics::Snapshot {
    capture.semantics.as_ref().expect("捕获应带语义快照")
}

fn options(capture: &ViewCapture) -> Vec<NodeSnapshot> {
    snapshot(capture)
        .nodes()
        .iter()
        .filter(|node| node.role == Role::ListBoxOption)
        .cloned()
        .collect()
}

fn names(capture: &ViewCapture) -> Vec<String> {
    options(capture)
        .into_iter()
        .filter_map(|node| node.name)
        .collect()
}

fn focused_name(capture: &ViewCapture) -> Option<String> {
    let snapshot = snapshot(capture);
    snapshot
        .focus()
        .and_then(|id| snapshot.node(id.as_str()))
        .and_then(|node| node.name.clone())
}

fn press(session: &mut ViewSession<State, Msg>, key: &'static str) -> ViewCapture {
    session
        .run_script(&InputScript::new().key(key))
        .expect("按键脚本");
    session.capture().expect("按键后捕获")
}

fn assert_lazy(capture: &ViewCapture, context: &str) {
    let realized = options(capture);
    assert!(
        realized.len() >= 8 && realized.len() <= 80,
        "{context}: 10,000 项只实现可见 ± overscan 附近选项（实现 {} 项）",
        realized.len()
    );
    let listbox = snapshot(capture)
        .nodes()
        .iter()
        .find(|node| node.role == Role::ListBox)
        .expect("ListBox 语义节点");
    assert_eq!(
        listbox.collection,
        Some(Collection::container(COUNT as usize)),
        "{context}: ListBox 容器 Collection 总数为逻辑项数"
    );
    for node in &realized {
        let name = node.name.as_deref().expect("选项名称");
        let index: u32 = name
            .trim_start_matches("item")
            .parse()
            .unwrap_or_else(|_| panic!("选项名称应为 itemNNNNN：{name}"));
        assert_eq!(
            node.collection,
            Some(Collection::item(COUNT as usize, index as usize)),
            "{context}: 实现项 {index} 的 Collection 序号是逻辑索引"
        );
    }
}

#[test]
fn select_ten_thousand_options_virtualizes_typeahead_and_keeps_selection() {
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
    .expect("10k Select 视图应能挂载");
    let initial = session.capture().expect("初始捕获");
    assert!(options(&initial).is_empty(), "关闭态不实现选项");
    assert!(session.state().log.is_empty());

    // Tab 到触发控件、Enter 打开：初始活动项=选中项 5000 并被滚入视野（不实现 10,000 项）。
    let _ = press(&mut session, "tab");
    let opened = press(&mut session, "enter");
    assert_eq!(session.state().log, vec!["open:true".to_owned()]);
    assert_eq!(
        focused_name(&opened).as_deref(),
        Some("item05000"),
        "初始活动项=选中项 5000"
    );
    assert_lazy(&opened, "打开");
    let realized_names = names(&opened);
    assert!(
        realized_names.iter().any(|name| name == "item05000"),
        "选中项已实现并滚入视野"
    );
    let selected = options(&opened)
        .into_iter()
        .find(|node| node.name.as_deref() == Some("item05000"))
        .expect("选中项节点");
    assert_eq!(
        selected.states.selected,
        Some(true),
        "selected 只给选中项 5000"
    );
    assert!(
        options(&opened)
            .iter()
            .filter(|node| node.states.selected == Some(true))
            .count()
            == 1,
        "至多一个 selected 选项"
    );
    let listbox_bounds = snapshot(&opened)
        .nodes()
        .iter()
        .find(|node| node.role == Role::ListBox)
        .and_then(|node| node.bounds)
        .expect("ListBox bounds");
    let option_bounds = selected.bounds.expect("选中项 bounds");
    assert!(
        option_bounds.y >= listbox_bounds.y - 1.0
            && option_bounds.y + option_bounds.height
                <= listbox_bounds.y + listbox_bounds.height + 1.0,
        "选中项在列表视口内（选中 {option_bounds:?}，列表 {listbox_bounds:?}）"
    );

    // 一次悬停（画布空白）触发的稳定帧只实现窗口内选项：语义/几何节点数保持 O(可见+overscan)。
    session
        .run_script(&InputScript::new().hover(1200.0, 760.0))
        .expect("悬停画布");
    let steady = session.capture().expect("稳定帧捕获");
    assert_lazy(&steady, "稳定帧");
    assert!(
        snapshot(&steady).nodes().len() < 400,
        "语义树不随 10,000 项线性增长"
    );

    // End → 末项 9999：滚动到末尾实现末尾窗口、活动项与紧邻项；Home → 首项。
    let end = press(&mut session, "end");
    assert_eq!(
        focused_name(&end).as_deref(),
        Some("item09999"),
        "End 到末项"
    );
    assert_lazy(&end, "End");
    let end_names = names(&end);
    assert!(
        end_names.iter().any(|name| name == "item09999"),
        "末项被实现"
    );
    assert!(
        !end_names.iter().any(|name| name == "item05000"),
        "滚出窗口的旧窗口项被回收"
    );
    let end_selected = options(&end)
        .into_iter()
        .find(|node| node.name.as_deref() == Some("item05000"));
    assert!(
        end_selected.is_none()
            || end_selected
                .as_ref()
                .is_some_and(|node| node.states.selected == Some(true)),
        "选中按稳定标签跨滚动保持（未实现则不在语义节点里）"
    );
    let home = press(&mut session, "home");
    assert_eq!(
        focused_name(&home).as_deref(),
        Some("item00000"),
        "Home 回首项"
    );
    assert_lazy(&home, "Home");
    assert!(
        names(&home).iter().any(|name| name == "item00000"),
        "首项被实现"
    );
    let down = press(&mut session, "down");
    assert_eq!(
        focused_name(&down).as_deref(),
        Some("item00001"),
        "↓ 移动一项"
    );
    let up = press(&mut session, "up");
    assert_eq!(
        focused_name(&up).as_deref(),
        Some("item00000"),
        "↑ 回到首项"
    );
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned()],
        "导航不产生消息"
    );
    assert_eq!(session.state().value, Some(5000), "导航不改变值");

    // 多字符 typeahead（稳定标签前缀）：item0 → item05 → … → item05000。
    let script = InputScript::new()
        .key("i")
        .key("t")
        .key("e")
        .key("m")
        .key("0")
        .key("5")
        .key("0")
        .key("0");
    session.run_script(&script).expect("typeahead 脚本");
    let typed = session.capture().expect("typeahead 捕获");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("item05000"),
        "多字符 typeahead 跨全量逻辑项匹配"
    );
    assert_lazy(&typed, "typeahead");
    assert!(
        names(&typed).iter().any(|name| name == "item05000"),
        "typeahead 目标被实现并滚入视野"
    );
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned()],
        "typeahead 不提交"
    );

    // Enter 提交当前选中同值：只发一次 on_open_change(false)，不改值。
    let same = press(&mut session, "enter");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open:false"),
        "同值提交只关闭"
    );
    assert_eq!(session.state().value, Some(5000), "同值提交不改值");
    assert_eq!(
        focused_name(&same).as_deref(),
        Some("大量选项"),
        "焦点归还触发控件"
    );
    assert_eq!(options(&same).len(), 0, "关闭态不实现选项");

    // 再次打开：End → 9999 → Enter 提交异值 → 只发 on_change(9999)；重开后选中 9999。
    let opened = press(&mut session, "enter");
    assert_eq!(
        focused_name(&opened).as_deref(),
        Some("item05000"),
        "重开仍从选中项开始"
    );
    let end = press(&mut session, "end");
    assert_eq!(focused_name(&end).as_deref(), Some("item09999"));
    let changed = press(&mut session, "enter");
    assert_eq!(session.state().value, Some(9999), "Enter 提交末项");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("change:9999")
    );
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("change:"))
            .count(),
        1,
        "on_change 仅值变化时一次"
    );
    assert_eq!(
        focused_name(&changed).as_deref(),
        Some("大量选项"),
        "提交后焦点归还触发控件"
    );
    let reopened = press(&mut session, "enter");
    assert_eq!(
        focused_name(&reopened).as_deref(),
        Some("item09999"),
        "重开活动项=新选中项 9999"
    );
    assert_lazy(&reopened, "重开");
    let last = options(&reopened)
        .into_iter()
        .find(|node| node.name.as_deref() == Some("item09999"))
        .expect("末项节点");
    assert_eq!(last.states.selected, Some(true), "新选中项 selected 状态");
}
