//! Select/Listbox 展开列表真实窗口行为测试（`ViewSession` + Popup 内容接线 + 虚拟列表惰性实现）：
//! 关闭态语义与 `controls`、Tab/Enter 打开、初始活动项=选中且启用项、方向键/Home/End 跳过禁用与环绕、
//! PageUp/PageDown 不绑定、typeahead（中文标签、同字符循环、连续前缀、1 秒超时、非字符键清空、无匹配、
//! 禁用跳过、不提交）、Esc/外部点击/触发按钮/Tab/Shift+Tab 各一次关闭、焦点归还/继续、关闭态 Up/Down
//! 打开并前进一步、Enter/Space 提交同值/异值、点击/悬停活动项保持/拖出取消、标签点击聚焦触发控件、
//! 全部禁用列表的焦点槽（Esc/Tab 关闭、Enter/Space 无效）与展开语义快照（ListBox/Option/selected/disabled/
//! Collection/expanded/controls/活动焦点）。一个测试二进制只启动一次 GPUI 应用。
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
use std::time::Duration;

use gelv_components::box_model::FillWeight;
use gelv_components::{Box, Button, Element, Select, SelectOption, SizeRule, VStack, tokens};
use gelv_theme::ThemeProfile;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{Collection, NodeSnapshot, PixelBounds, Role};
use gelv_ui::testing::{self, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, UiScale};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Changed(u32),
    OpenChanged(bool),
    DisabledOpenChanged(bool),
    Next,
    Prev,
}

#[derive(Clone)]
struct State {
    value: Option<u32>,
    open: bool,
    disabled_open: bool,
    log: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            value: Some(4),
            open: false,
            disabled_open: false,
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
        Msg::DisabledOpenChanged(open) => {
            state.disabled_open = open;
            state.log.push(format!("open-disabled:{open}"));
        }
        Msg::Next | Msg::Prev => {}
    }
}

fn full() -> SizeRule {
    SizeRule::fill(FillWeight::ONE)
}

fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(full())
        .height(full())
        .background(tokens::BG_CANVAS);
    let previous = Button::secondary("上一个").on_press(Msg::Prev);
    let main = Select::new(
        "摘要频率",
        state.value,
        [
            SelectOption::new(1_u32, "每天"),
            SelectOption::new(2_u32, "每周"),
            SelectOption::new(3_u32, "每月").disabled(true),
            SelectOption::new(4_u32, "每年"),
            SelectOption::new(5_u32, "从不"),
        ],
    )
    .placeholder("请选择摘要频率")
    .description("选择摘要的发送节奏")
    .open(state.open)
    .on_change(Msg::Changed)
    .on_open_change(Msg::OpenChanged);
    let all_disabled = Select::new(
        "全部禁用",
        None::<u32>,
        [
            SelectOption::new(1_u32, "甲").disabled(true),
            SelectOption::new(2_u32, "乙").disabled(true),
        ],
    )
    .open(state.disabled_open)
    .on_change(Msg::Changed)
    .on_open_change(Msg::DisabledOpenChanged);
    let next = Button::secondary("下一个").on_press(Msg::Next);
    VStack::<Msg>::new()
        .width(full())
        .height(full())
        .child(background)
        .child(previous)
        .child(main)
        .child(all_disabled)
        .child(next)
        .into()
}

fn snapshot(capture: &ViewCapture) -> &gelv_ui::semantics::Snapshot {
    capture.semantics.as_ref().expect("捕获应带语义快照")
}

fn by_role_name<'a>(
    snapshot: &'a gelv_ui::semantics::Snapshot,
    role: Role,
    name: &str,
) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "缺少语义节点 {role:?} `{name}`：{:?}",
                snapshot
                    .nodes()
                    .iter()
                    .map(|node| (node.role, node.name.clone()))
                    .collect::<Vec<_>>()
            )
        })
}

fn focused_node(capture: &ViewCapture) -> Option<NodeSnapshot> {
    let snapshot = snapshot(capture);
    snapshot
        .focus()
        .and_then(|id| snapshot.node(id.as_str()))
        .cloned()
}

fn focused_name(capture: &ViewCapture) -> Option<String> {
    focused_node(capture).and_then(|node| node.name.clone())
}

fn center(bounds: PixelBounds) -> (f64, f64) {
    (
        (bounds.x + bounds.width / 2.0).round(),
        (bounds.y + bounds.height / 2.0).round(),
    )
}

fn node_center(capture: &ViewCapture, role: Role, name: &str) -> (f64, f64) {
    let node = by_role_name(snapshot(capture), role, name);
    center(
        node.bounds
            .unwrap_or_else(|| panic!("{role:?} `{name}` 缺少 bounds")),
    )
}

fn listbox_options(capture: &ViewCapture) -> Vec<NodeSnapshot> {
    snapshot(capture)
        .nodes()
        .iter()
        .filter(|node| node.role == Role::ListBoxOption)
        .cloned()
        .collect()
}

fn press(session: &mut ViewSession<State, Msg>, key: &'static str) -> ViewCapture {
    session
        .run_script(&InputScript::new().key(key))
        .expect("按键脚本");
    session.capture().expect("按键后捕获")
}

fn click_at(session: &mut ViewSession<State, Msg>, x: f64, y: f64) -> ViewCapture {
    session
        .run_script(&InputScript::new().click(x, y))
        .expect("点击脚本");
    session.capture().expect("点击后捕获")
}

fn option_center(capture: &ViewCapture, name: &str) -> (f64, f64) {
    let node = by_role_name(snapshot(capture), Role::ListBoxOption, name);
    center(
        node.bounds
            .unwrap_or_else(|| panic!("选项 {name} 缺少 bounds")),
    )
}

#[test]
fn select_expanded_listbox_keyboard_pointer_semantics_and_close_protocols() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("Select 视图应能挂载");

    // ===== 1) 关闭态：ComboBox 语义、无 ListBox 节点、controls 未挂（关系目标按可见性隐藏） =====。
    let initial = session.capture().expect("初始捕获");
    let combo = by_role_name(snapshot(&initial), Role::ComboBox, "摘要频率");
    assert_eq!(combo.states.expanded, Some(false), "关闭态 expanded=false");
    assert_eq!(combo.value.as_deref(), Some("每年"), "当前值文本");
    assert!(combo.controls.is_empty(), "关闭态不挂悬空 controls");
    assert!(
        snapshot(&initial)
            .nodes()
            .iter()
            .all(|node| node.role != Role::ListBox),
        "关闭态 listbox 不进入语义树"
    );
    assert!(
        listbox_options(&initial).is_empty(),
        "关闭态选项不进入语义树"
    );
    assert!(session.state().log.is_empty(), "关闭态无消息");

    // ===== 2) Tab 到触发控件、Enter 打开：初始活动项=选中且启用项（每年），不是首个启用项（每天） =====。
    let _ = press(&mut session, "tab"); // 上一个
    let focus = press(&mut session, "tab"); // 主触发控件
    assert_eq!(
        focused_name(&focus).as_deref(),
        Some("摘要频率"),
        "Tab 落在 Select 触发控件"
    );
    let opened = press(&mut session, "enter");
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned()],
        "Enter 打开请求一次"
    );
    let combo = by_role_name(snapshot(&opened), Role::ComboBox, "摘要频率");
    assert_eq!(combo.states.expanded, Some(true), "展开态 expanded=true");
    assert_eq!(combo.controls.len(), 1, "展开态 controls(listbox) 关系");
    let listbox = snapshot(&opened)
        .node(combo.controls[0].as_str())
        .expect("controls 指向 listbox 节点");
    assert_eq!(listbox.role, Role::ListBox, "controls 目标角色");
    assert_eq!(
        listbox.name.as_deref(),
        Some("摘要频率"),
        "Listbox 名称与字段标签一致"
    );
    assert_eq!(
        listbox.collection,
        Some(Collection::container(5)),
        "Listbox 容器 Collection 总数"
    );
    let options = listbox_options(&opened);
    let names: Vec<Option<&str>> = options.iter().map(|node| node.name.as_deref()).collect();
    assert_eq!(
        names,
        vec![
            Some("每天"),
            Some("每周"),
            Some("每月"),
            Some("每年"),
            Some("从不")
        ],
        "选项完整标签进入语义树"
    );
    for (index, option) in options.iter().enumerate() {
        assert_eq!(
            option.collection,
            Some(Collection::item(5, index)),
            "选项 Collection 序号 {index}"
        );
        assert_eq!(
            option.states.selected,
            Some(index == 3),
            "selected 只给已提交的选中项（每年）"
        );
        assert_eq!(option.states.disabled, index == 2, "disabled 状态");
    }
    assert_eq!(
        focused_name(&opened).as_deref(),
        Some("每年"),
        "初始活动项=选中且启用项"
    );
    assert_eq!(session.state().value, Some(4), "移动/打开不改变已提交值");

    // ===== 3) 方向键/Home/End：跳过禁用、首尾环绕、活动项不提交、值不变。 =====。
    let down1 = press(&mut session, "down");
    assert_eq!(
        focused_name(&down1).as_deref(),
        Some("从不"),
        "↓ 到下一启用项"
    );
    let down2 = press(&mut session, "down");
    assert_eq!(
        focused_name(&down2).as_deref(),
        Some("每天"),
        "↓ 末尾环绕到首个启用项"
    );
    let down3 = press(&mut session, "down");
    assert_eq!(focused_name(&down3).as_deref(), Some("每周"), "↓ 移动一项");
    let down4 = press(&mut session, "down");
    assert_eq!(
        focused_name(&down4).as_deref(),
        Some("每年"),
        "↓ 跳过禁用的每月"
    );
    let up1 = press(&mut session, "up");
    assert_eq!(
        focused_name(&up1).as_deref(),
        Some("每周"),
        "↑ 跳过禁用的每月"
    );
    let home = press(&mut session, "home");
    assert_eq!(
        focused_name(&home).as_deref(),
        Some("每天"),
        "Home 到首个启用项"
    );
    let end = press(&mut session, "end");
    assert_eq!(
        focused_name(&end).as_deref(),
        Some("从不"),
        "End 到最后一个启用项"
    );
    let page = press(&mut session, "pagedown");
    assert_eq!(
        focused_name(&page).as_deref(),
        Some("从不"),
        "PageDown 在 Listbox 不移动活动项"
    );
    let selected_after_nav = listbox_options(&home)
        .into_iter()
        .find(|node| node.name.as_deref() == Some("每年"))
        .expect("选中项节点");
    assert_eq!(
        selected_after_nav.states.selected,
        Some(true),
        "活动移动不改变选中项"
    );
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned()],
        "导航不产生消息"
    );

    // ===== 4) Typeahead：中文标签、同字符循环、连续前缀、1 秒超时、禁用跳过、非字符键清空、无匹配。 =====。
    let _ = press(&mut session, "home"); // 每天
    let typed = press(&mut session, "每");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("每天"),
        "当前活动项仍以缓冲为前缀保持不动"
    );
    let typed = press(&mut session, "每");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("每周"),
        "同字符循环到下一项"
    );
    let typed = press(&mut session, "每");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("每年"),
        "同字符循环跳过禁用的每月"
    );
    session
        .advance_clock(Duration::from_millis(1100))
        .expect("推进时钟");
    let typed = press(&mut session, "从");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("从不"),
        "1 秒超时后缓冲清空并按新首字符查找"
    );
    let _ = press(&mut session, "home");
    let typed = press(&mut session, "每");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("每天"),
        "前缀首字符匹配当前项"
    );
    let typed = press(&mut session, "周");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("每周"),
        "连续前缀匹配完整缓冲"
    );
    let down = press(&mut session, "down");
    assert_eq!(
        focused_name(&down).as_deref(),
        Some("每年"),
        "非字符键先移动活动项（跳过禁用）"
    );
    let typed = press(&mut session, "周");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("每年"),
        "非字符键清空缓冲（周 不匹配 每周 前缀）"
    );
    let typed = press(&mut session, "z");
    assert_eq!(
        focused_name(&typed).as_deref(),
        Some("每年"),
        "无匹配时活动项不变"
    );
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned()],
        "typeahead 不提交、不产生消息"
    );
    assert_eq!(session.state().value, Some(4), "typeahead 不改变值");

    // ===== 5) Esc 取消：丢弃活动项、焦点归还触发控件；重开初始活动项重新=选中项。 =====。
    let _ = press(&mut session, "home"); // 活动项移到 每天（非选中项）
    let cancelled = press(&mut session, "escape");
    assert_eq!(
        session.state().log,
        vec!["open:true".to_owned(), "open:false".to_owned()],
        "Esc 只发一次 on_open_change(false)"
    );
    assert_eq!(session.state().value, Some(4), "Esc 不改值");
    assert_eq!(
        focused_name(&cancelled).as_deref(),
        Some("摘要频率"),
        "Esc 后焦点归还触发控件"
    );
    assert_eq!(
        by_role_name(snapshot(&cancelled), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(false),
        "Esc 后折叠"
    );
    let reopened = press(&mut session, "enter");
    assert_eq!(
        focused_name(&reopened).as_deref(),
        Some("每年"),
        "再次打开活动项重新按当前选中值计算"
    );
    // Enter 提交当前同值（每年）：只关闭、不发 on_change。
    let same = press(&mut session, "enter");
    assert_eq!(
        session.state().log,
        vec![
            "open:true".to_owned(),
            "open:false".to_owned(),
            "open:true".to_owned(),
            "open:false".to_owned()
        ],
        "同值提交只发一次 on_open_change(false)"
    );
    assert_eq!(session.state().value, Some(4), "同值提交不改值");
    assert_eq!(
        focused_name(&same).as_deref(),
        Some("摘要频率"),
        "同值提交后焦点归还触发控件"
    );

    // ===== 6) 关闭态 Up/Down：打开请求一次并在打开后前进一步（↓ 从不，↑ 跳过禁用 每周）。 =====。
    let expanded_down = press(&mut session, "down");
    assert_eq!(
        focused_name(&expanded_down).as_deref(),
        Some("从不"),
        "关闭态 ↓ 打开并从初始活动项前进一步"
    );
    assert_eq!(
        by_role_name(snapshot(&expanded_down), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(true),
        "↓ 打开列表"
    );
    let cancelled = press(&mut session, "escape");
    assert_eq!(
        focused_name(&cancelled).as_deref(),
        Some("摘要频率"),
        "Esc 归还焦点"
    );
    let expanded_up = press(&mut session, "up");
    assert_eq!(
        focused_name(&expanded_up).as_deref(),
        Some("每周"),
        "关闭态 ↑ 打开并后退一项（跳过禁用）"
    );
    assert_eq!(
        expanded_up.semantics.as_ref().unwrap().focus().is_some(),
        true,
        "焦点在列表项上"
    );
    // 异值提交：只发 on_change(2)，页面 update 同时关闭（单消息协议）。
    let committed = press(&mut session, "enter");
    assert_eq!(session.state().value, Some(2), "Enter 提交活动项（每周）");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("change:2"),
        "异值提交发一次 on_change"
    );
    assert_eq!(
        focused_name(&committed).as_deref(),
        Some("摘要频率"),
        "提交后焦点回到触发控件"
    );
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("change:"))
            .count(),
        1,
        "on_change 只发一次"
    );

    // ===== 7) typeahead 提交 + Space 提交同值。 =====。
    let opened = press(&mut session, "enter");
    assert_eq!(
        focused_name(&opened).as_deref(),
        Some("每周"),
        "重开活动项=新的选中项"
    );
    let _ = press(&mut session, "从");
    let changed = press(&mut session, "enter");
    assert_eq!(
        session.state().value,
        Some(5),
        "typeahead 后 Enter 提交 从不"
    );
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("change:5")
    );
    assert_eq!(focused_name(&changed).as_deref(), Some("摘要频率"));
    let opened = press(&mut session, "enter");
    assert_eq!(
        focused_name(&opened).as_deref(),
        Some("从不"),
        "选中项 从不 作为初始活动项"
    );
    let space_closed = press(&mut session, "space");
    assert_eq!(session.state().value, Some(5), "Space 同值提交不改值");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open:false"),
        "Space 同值提交只发 on_open_change(false)"
    );
    assert_eq!(focused_name(&space_closed).as_deref(), Some("摘要频率"));
    let change_count = session
        .state()
        .log
        .iter()
        .filter(|line| line.starts_with("change:"))
        .count();
    assert_eq!(change_count, 2, "此前只有两次真实变更");

    // ===== 8) 指针悬停设为活动项并持久、点击提交、拖出取消。 =====。
    let opened = press(&mut session, "enter");
    assert_eq!(focused_name(&opened).as_deref(), Some("从不"));
    let (x, y) = option_center(&opened, "每周");
    session
        .run_script(&InputScript::new().hover(x, y))
        .expect("悬停选项");
    let hovered = session.capture().expect("悬停后捕获");
    assert_eq!(
        focused_name(&hovered).as_deref(),
        Some("每周"),
        "指针悬停把启用项设为活动项"
    );
    let selected = listbox_options(&hovered)
        .into_iter()
        .find(|node| node.name.as_deref() == Some("从不"))
        .expect("选中项");
    assert_eq!(selected.states.selected, Some(true), "悬停不改变选中项");
    let hover_away = session
        .run_script(&InputScript::new().hover(1200.0, 760.0))
        .expect("移出选项");
    let _ = hover_away;
    let after_hover = session.capture().expect("移出后捕获");
    assert_eq!(
        focused_name(&after_hover).as_deref(),
        Some("每周"),
        "指针移出后活动项保留"
    );
    let (x, y) = option_center(&after_hover, "每年");
    let clicked = click_at(&mut session, x, y);
    assert_eq!(session.state().value, Some(4), "点击启用项提交 每年");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("change:4")
    );
    assert_eq!(
        focused_name(&clicked).as_deref(),
        Some("摘要频率"),
        "点击提交后焦点归还触发控件"
    );
    // 拖出取消：按下活动项、拖到画布、释放 → 不提交、不关闭、活动项保留。
    let opened = press(&mut session, "enter");
    let (x, y) = option_center(&opened, "每周");
    session
        .run_script(
            &InputScript::new()
                .pointer_down(x, y)
                .move_to(1200.0, 760.0)
                .pointer_up(1200.0, 760.0),
        )
        .expect("拖出取消脚本");
    let dragged = session.capture().expect("拖出后捕获");
    assert_eq!(session.state().value, Some(4), "拖出释放不提交");
    assert_eq!(
        by_role_name(snapshot(&dragged), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(true),
        "拖出取消不关闭"
    );
    assert_eq!(
        focused_name(&dragged).as_deref(),
        Some("每周"),
        "按下/拖出后活动项保留"
    );
    let change_count = session
        .state()
        .log
        .iter()
        .filter(|line| line.starts_with("change:"))
        .count();
    assert_eq!(change_count, 3, "拖出不产生 on_change");
    let closed = press(&mut session, "escape");
    assert_eq!(focused_name(&closed).as_deref(), Some("摘要频率"));

    // ===== 9) 外部点击 / 触发按钮再次点击 / Tab / Shift+Tab 各发一次关闭并正确归还或移动焦点。 =====。
    let opened = press(&mut session, "enter");
    assert_eq!(
        by_role_name(snapshot(&opened), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(true)
    );
    let outside = click_at(&mut session, 1200.0, 760.0);
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open:false"),
        "外部点击关闭一次"
    );
    assert_eq!(session.state().value, Some(4), "外部点击不改值");
    assert_eq!(
        focused_name(&outside).as_deref(),
        Some("摘要频率"),
        "外部点击后焦点归还触发控件"
    );
    // 再次点击触发控件关闭。
    let opened = press(&mut session, "enter");
    let (tx, ty) = node_center(&opened, Role::ComboBox, "摘要频率");
    let closed = click_at(&mut session, tx, ty);
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open:false"),
        "再次点击触发按钮关闭一次"
    );
    assert_eq!(
        by_role_name(snapshot(&closed), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(false)
    );
    assert_eq!(
        focused_name(&closed).as_deref(),
        Some("摘要频率"),
        "触发按钮关闭后焦点在触发控件"
    );
    // Tab 离开：焦点按窗口 Tab 顺序到下一个目标（全部禁用 Select 的触发控件）。
    let opened = press(&mut session, "enter");
    assert_eq!(
        by_role_name(snapshot(&opened), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(true)
    );
    let tabbed = press(&mut session, "tab");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open:false"),
        "Tab 离开关闭一次"
    );
    assert_eq!(
        focused_name(&tabbed).as_deref(),
        Some("全部禁用"),
        "Tab 离开后焦点到下一个 Tab 目标"
    );
    // Shift+Tab 离开：焦点到上一个目标（上一个按钮）。先回到主触发控件。
    let _ = press(&mut session, "shift-tab");
    assert_eq!(
        by_role_name(
            snapshot(&session.capture().expect("捕获")),
            Role::ComboBox,
            "摘要频率"
        )
        .states
        .expanded,
        Some(false)
    );
    let opened = press(&mut session, "enter");
    assert_eq!(
        by_role_name(snapshot(&opened), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(true)
    );
    let back = press(&mut session, "shift-tab");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open:false"),
        "Shift+Tab 离开关闭一次"
    );
    assert_eq!(
        focused_name(&back).as_deref(),
        Some("上一个"),
        "Shift+Tab 离开后焦点到上一个 Tab 目标"
    );

    // ===== 10) 标签点击聚焦触发控件（不打开、不产生消息）。 =====。
    let before_label = session.capture().expect("点击标签前捕获");
    let (lx, ly) = node_center(&before_label, Role::Text, "摘要频率");
    let log_len = session.state().log.len();
    let after_label = click_at(&mut session, lx, ly);
    assert_eq!(
        focused_name(&after_label).as_deref(),
        Some("摘要频率"),
        "点击字段标签聚焦触发控件"
    );
    assert_eq!(
        session.state().log.len(),
        log_len,
        "点击标签不打开、不产生消息"
    );
    assert_eq!(
        by_role_name(snapshot(&after_label), Role::ComboBox, "摘要频率")
            .states
            .expanded,
        Some(false),
        "点击标签不打开列表"
    );

    // ===== 11) 全部禁用列表：无活动项、Enter/Space 无效、Esc/Tab 仍关闭、焦点归还。 =====。
    let (dx, dy) = node_center(
        &session.capture().expect("捕获"),
        Role::ComboBox,
        "全部禁用",
    );
    let opened = click_at(&mut session, dx, dy);
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open-disabled:true"),
        "点击触发控件打开全部禁用列表"
    );
    let options = listbox_options(&opened);
    assert_eq!(options.len(), 2, "全部禁用选项进入语义树");
    for option in &options {
        assert_eq!(option.states.disabled, true, "禁用项语义");
        assert!(!option.states.focused, "无启用项时没有活动项");
    }
    let listbox = by_role_name(snapshot(&opened), Role::ListBox, "全部禁用");
    assert_eq!(
        listbox.collection,
        Some(Collection::container(2)),
        "全部禁用列表计数"
    );
    assert!(
        focused_node(&opened).is_none_or(|node| node.role != Role::ListBoxOption),
        "无活动项"
    );
    let log_before = session.state().log.clone();
    let _ = press(&mut session, "enter");
    let _ = press(&mut session, "space");
    let _ = press(&mut session, "down");
    assert_eq!(
        session.state().log,
        log_before,
        "没有活动项时 Enter/Space 不提交不关闭"
    );
    let still_open = session.capture().expect("捕获");
    assert_eq!(
        by_role_name(snapshot(&still_open), Role::ComboBox, "全部禁用")
            .states
            .expanded,
        Some(true),
        "按键后仍展开"
    );
    let closed = press(&mut session, "escape");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open-disabled:false"),
        "Esc 关闭全部禁用列表一次"
    );
    assert_eq!(
        focused_name(&closed).as_deref(),
        Some("全部禁用"),
        "焦点归还触发控件"
    );
    // 再次打开后 Tab 离开仍关闭。
    let (dx, dy) = node_center(
        &session.capture().expect("捕获"),
        Role::ComboBox,
        "全部禁用",
    );
    let _ = click_at(&mut session, dx, dy);
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open-disabled:true")
    );
    let tabbed = press(&mut session, "tab");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("open-disabled:false"),
        "Tab 关闭全部禁用列表一次"
    );
    assert_eq!(
        focused_name(&tabbed).as_deref(),
        Some("下一个"),
        "Tab 继续到下一个 Tab 目标"
    );
}
