//! M5 组件级语义快照覆盖（真实窗口 ViewSession；每组件 normal + 关键状态）：核对 role/name/value/states/
//! actions/relations/collection/range/bounds/焦点顺序：
//! Button/IconButton（正常、禁用、loading busy）、Checkbox（选中/混合/禁用/无效）、Switch（开启/禁用/无效）、
//! TextField/TextArea（必填/说明关系/错误 invalid+error_message+live/只读/值/多行角色）、RadioGroup+RadioOption
//! （组角色/名称/集合/必填/说明/选中 checked/禁用/集合项索引/roving 方向键跳禁用）、Tabs+TabItem（TabList 名称/
//! 集合逐项/selected/controls 指向唯一选中面板/TabPanel 关联/FollowFocus 方向键跳禁用并换面板）、ListRow（可交互
//! ListItem selected/disabled 与静态行不建 ListItem）、VirtualList（List 容器 total 与实现项 collection，未实现项
//! 照常计数）、Menu+MenuItem（Popup 触发者自动 expanded+controls、Menu 集合/菜单项集合索引/disabled 跳过/语义
//! Invoke 触发 on_select 关闭并归还焦点）、Popover（触发者 expanded+controls 指向 Pane 内容根、内容内按钮语义
//! Invoke）、Tooltip（文本并入触发者 description、无独立节点）、Dialog（Dialog 角色/名称/描述/模态/Dismiss/背景
//! inert/关闭按钮/初始焦点/语义 Dismiss 关闭）、Toast（live 公告 Polite/Assertive、动作/关闭按钮名称+bounds、
//! 焦点落在 Toast 按钮时 focused、语义 Invoke 派发）、Spinner/Progress（role Progress + range 值/不确定态）、
//! Badge（静态 Text、装饰点隐藏）、Divider（Separator / decorative 隐藏）、Image/Icon（alt/可访问名称 Role::Image、
//! 装饰性不入树、损坏图像上「无法加载图片」描述）。
//!
//! 说明：Select 闭合态在本会话内验证（闭合浮层内容不 lowering，闭合 Select 可挂载）；展开态（ListBox 在 Popup 内容
//! 里包 ScrollArea）受「浮层内容内暂不支持 ScrollArea」限制，展开语义留待 m4-overlay-followup。选项/列表的
//! selected/disabled/集合语义由 gelv-ui 的 Popup/ListBoxOption CPU 单测覆盖，缺口记录于 docs/notes/2026-12-27-uia-semantics.md。
#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::similar_names,
    clippy::too_many_lines
)]

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Badge, Button, Checkbox, ControlSize, Dialog, DismissReason, Divider, Element, Icon,
    IconButton, IconName, Image, ImageSource, ListRow, Menu, MenuEntry, MenuItem, Popover,
    Progress, RadioGroup, RadioOption, Select, SelectOption, SizeRule, Spinner, StatusTone, Switch,
    TabItem, Tabs, Text, TextArea, TextField, TextInputState, Toast, ToastEndReason, ToastHost,
    ToastHostState, ToastId, VStack, VirtualItemHeight, VirtualList, VirtualListState, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_ui::geometry::Size;
use gelv_ui::image::ImageBitmap;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{
    Action, ActionOutcome, ActionRequest, Collection, Live, NodeSnapshot, RangeValue, Role,
    Snapshot, ToggleState,
};
use gelv_ui::testing::{InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 已解码纯色位图来源（不依赖异步解码，布局 Hug 有固有尺寸）。
fn decoded(id: &str, width: u32, height: u32, color: [u8; 4]) -> ImageSource {
    let rgba = color.repeat((width * height) as usize);
    let bitmap = ImageBitmap::from_rgba8(width, height, rgba).expect("合法位图");
    ImageSource::from_decoded(id, 1, bitmap, 1.0)
        .expect("合法来源")
        .with_logical_size(Size::new(f64::from(width), f64::from(height)))
        .expect("合法逻辑尺寸")
}

/// 坏来源（字节不可解码，后台解码进入 Error）。
fn broken(id: &str) -> ImageSource {
    ImageSource::from_bytes(id, 1, b"not an image".to_vec()).expect("合法来源")
}

/// 场景资源（信息性/装饰性/损坏图像）。
#[derive(Clone)]
struct Assets {
    info: ImageSource,
    decor: ImageSource,
    bad: ImageSource,
}

impl Assets {
    fn new() -> Self {
        Self {
            info: decoded("sem-info", 8, 8, [40, 120, 200, 255]),
            decor: decoded("sem-decor", 8, 8, [200, 200, 200, 255]),
            bad: broken("sem-bad"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scene {
    Actions,
    Fields,
    Choices,
    Lists,
    Menu,
    Popover,
    Dialog,
    Feedback,
    Toast,
    SelectClosed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Show(Scene),
    Press,
    Toggle(bool),
    Pick(u32),
    Tab(u32),
    NameChange,
    MenuSelect(u32),
    MenuOpen(bool),
    PopoverOpen(bool),
    DialogDismiss(DismissReason),
    ImageFailed,
    ToastPush,
    ToastAction,
    ToastRemoved(ToastId, ToastEndReason),
}

#[derive(Clone)]
struct AppState {
    scene: Scene,
    to: TextInputState,
    subject: TextInputState,
    body: TextInputState,
    readonly: TextInputState,
    option: u32,
    tab: u32,
    menu_open: bool,
    popover_open: bool,
    dialog_open: bool,
    list: VirtualListState<u32>,
    log: Vec<String>,
}

impl AppState {
    fn new() -> Self {
        let subject = TextInputState::single_line();
        subject.set_text("主题");
        let body = TextInputState::multiline();
        body.set_text("正文");
        let readonly = TextInputState::single_line();
        readonly.set_text("只读内容");
        Self {
            scene: Scene::Actions,
            to: TextInputState::single_line(),
            subject,
            body,
            readonly,
            option: 1,
            tab: 0,
            menu_open: false,
            popover_open: false,
            dialog_open: false,
            list: VirtualListState::new(),
            log: Vec::new(),
        }
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Show(scene) => {
            state.scene = scene;
            state.menu_open = scene == Scene::Menu;
            state.popover_open = scene == Scene::Popover;
            state.dialog_open = scene == Scene::Dialog;
        }
        Msg::Press => state.log.push("press".to_owned()),
        Msg::Toggle(next) => state.log.push(format!("toggle:{next}")),
        Msg::Pick(value) => {
            state.log.push(format!("pick:{value}"));
            state.option = value;
        }
        Msg::Tab(key) => {
            state.log.push(format!("tab:{key}"));
            state.tab = key;
        }
        Msg::NameChange => state.log.push("name-change".to_owned()),
        Msg::MenuSelect(key) => {
            state.log.push(format!("menu-select:{key}"));
            state.menu_open = false;
        }
        Msg::MenuOpen(open) => {
            state.log.push(format!("menu-open:{open}"));
            state.menu_open = open;
        }
        Msg::PopoverOpen(open) => {
            state.log.push(format!("popover-open:{open}"));
            state.popover_open = open;
        }
        Msg::DialogDismiss(reason) => {
            state
                .log
                .push(format!("dialog-dismiss:{}", reason.as_str()));
            state.dialog_open = false;
        }
        Msg::ImageFailed => state.log.push("image-failed".to_owned()),
        Msg::ToastPush => {
            // ToastHostState 是 Rc 共享句柄（非 Send）：放线程局部，与既有真实窗口测试同一模式。
            let toast = toast_state();
            toast.push(
                Toast::<Msg>::info("已保存")
                    .action("撤销", Msg::ToastAction)
                    .dismissible(true),
            );
            toast.push(Toast::<Msg>::danger("保存失败").dismissible(true));
        }
        Msg::ToastAction => state.log.push("toast-action".to_owned()),
        Msg::ToastRemoved(id, reason) => {
            state
                .log
                .push(format!("toast-removed:{}:{}", id.value(), reason.as_str()));
        }
    }
}

thread_local! {
    /// Toast 队列句柄（Rc 共享，非 Send；与既有真实窗口测试同一模式）。
    static TOAST: RefCell<Option<ToastHostState<Msg>>> = const { RefCell::new(None) };
}

fn toast_state() -> ToastHostState<Msg> {
    TOAST.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

fn actions_scene() -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(Button::primary("保存").on_press(Msg::Press))
        .child(Button::secondary("不可用").disabled(true))
        .child(Button::quiet("处理中").loading(true))
        .child(IconButton::new(IconName::Close, "关闭面板").on_press(Msg::Press))
        .child(IconButton::new(IconName::Plus, "添加").disabled(true))
        .child(Checkbox::new("已选").checked(true).on_change(Msg::Toggle))
        .child(
            Checkbox::new("混合")
                .indeterminate(true)
                .on_change(Msg::Toggle),
        )
        .child(
            Checkbox::new("禁用复选")
                .disabled(true)
                .on_change(Msg::Toggle),
        )
        .child(
            Checkbox::new("无效复选")
                .invalid(true)
                .on_change(Msg::Toggle),
        )
        .child(Switch::new("开启").checked(true).on_change(Msg::Toggle))
        .child(
            Switch::new("禁用开关")
                .disabled(true)
                .on_change(Msg::Toggle),
        )
        .child(Switch::new("无效开关").invalid(true).on_change(Msg::Toggle))
        .into()
}

fn fields_scene(state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(
            TextField::new("收件人", state.to.clone())
                .description("用于接收通知")
                .required(true)
                .on_change(Msg::NameChange),
        )
        .child(
            TextField::new("主题", state.subject.clone())
                .error(Some("主题不能为空".to_owned()))
                .on_change(Msg::NameChange),
        )
        .child(
            TextArea::new("正文", state.body.clone())
                .description("请填写正文")
                .required(true)
                .on_change(Msg::NameChange),
        )
        .child(TextField::new("只读", state.readonly.clone()).read_only(true))
        .into()
}

fn choices_scene(state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_4)
        .child(
            RadioGroup::new(
                "通知方式",
                Some(state.option),
                vec![
                    RadioOption::new(1_u32, "邮件"),
                    RadioOption::new(2_u32, "短信").disabled(true),
                    RadioOption::new(3_u32, "不通知"),
                ],
            )
            .description("选择一种通知方式")
            .required(true)
            .on_change(Msg::Pick),
        )
        .child(
            Tabs::new(
                state.tab,
                vec![
                    TabItem::new(0_u32, "常规").panel(Element::from(Text::body("常规面板"))),
                    TabItem::new(1_u32, "高级")
                        .disabled(true)
                        .panel(Element::from(Text::body("高级面板"))),
                    TabItem::new(2_u32, "实验").panel(Element::from(Text::body("实验面板"))),
                ],
            )
            .label("设置分区")
            .height(SizeRule::fixed(tokens::SPACE_10))
            .on_change(Msg::Tab),
        )
        .into()
}

fn lists_scene(state: &AppState) -> Element<Msg> {
    let list = state.list.clone();
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(
            ListRow::new("第一行")
                .description("摘要")
                .selected(true)
                .on_press(Msg::Press),
        )
        .child(ListRow::new("禁用行").disabled(true).on_press(Msg::Press))
        .child(ListRow::new("静态行").description("静态摘要"))
        .child(
            VirtualList::<u32, Msg>::new(7, |index| index as u32)
                .item(|index| {
                    ListRow::new(format!("行 {index}"))
                        .fixed_height(tokens::SPACE_8)
                        .selected(index == 0)
                        .on_press(Msg::Press)
                        .into()
                })
                .state(list)
                .item_height(VirtualItemHeight::fixed(tokens::SPACE_8))
                .overscan(4)
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_10)),
        )
        .into()
}

fn menu_scene(state: &AppState) -> Element<Msg> {
    let trigger = Button::secondary("更多操作").on_press(Msg::MenuOpen(!state.menu_open));
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(Text::body("菜单示例"))
        .child(
            Menu::new(trigger)
                .open(state.menu_open)
                .items([
                    MenuItem::new(1_u32, "重命名").into(),
                    MenuEntry::from(MenuItem::new(2_u32, "删除").disabled(true)),
                    MenuEntry::separator(),
                    MenuItem::new(3_u32, "复制").into(),
                ])
                .on_select(Msg::MenuSelect)
                .on_open_change(Msg::MenuOpen),
        )
        .into()
}

fn popover_scene(state: &AppState) -> Element<Msg> {
    let trigger =
        IconButton::new(IconName::Info, "显示详情").on_press(Msg::PopoverOpen(!state.popover_open));
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(Text::body("页头"))
        .child(
            Popover::new(trigger)
                .open(state.popover_open)
                .content(
                    VStack::<Msg>::new()
                        .gap(tokens::SPACE_2)
                        .child(Text::body("浮层内容"))
                        .child(Button::secondary("浮层按钮").on_press(Msg::Press)),
                )
                .on_open_change(Msg::PopoverOpen),
        )
        .into()
}

fn dialog_scene(state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(Button::secondary("后台按钮").on_press(Msg::Press))
        .child(Text::body("后台文本"))
        .child(
            Dialog::new("删除这封邮件？")
                .open(state.dialog_open)
                .description("删除后无法恢复")
                .body(Text::body("正文说明"))
                .actions([
                    Button::secondary("取消").on_press(Msg::Press),
                    Button::primary("删除").on_press(Msg::Press),
                ])
                .show_close_button(true)
                .on_dismiss(Msg::DialogDismiss),
        )
        .into()
}

fn feedback_scene(assets: &Assets) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
        .child(Spinner::new("加载中"))
        .child(
            Progress::new("上传进度")
                .value(0.5)
                .label("上传进度")
                .size(ControlSize::Md)
                .tone(StatusTone::Accent),
        )
        .child(Progress::new("同步中").indeterminate(true))
        .child(Badge::accent("3 个未读").dot(true))
        .child(Divider::horizontal())
        .child(Divider::horizontal().decorative(true))
        .child(Icon::new(IconName::Info).accessible_name("提示"))
        .child(Icon::new(IconName::Plus))
        .child(
            Image::new(assets.info.clone(), "发件人头像")
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_8)),
        )
        .child(
            Image::decorative(assets.decor.clone())
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        )
        .child(
            Image::new(assets.bad.clone(), "损坏图片")
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .on_error(Msg::ImageFailed),
        )
        .into()
}

fn toast_scene(_state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(ToastHost::new(toast_state()).on_remove(Msg::ToastRemoved))
        .into()
}

fn select_closed_scene(_state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(
            Select::new(
                "通知方式",
                Some(1_u32),
                [
                    SelectOption::new(1_u32, "邮件"),
                    SelectOption::new(2_u32, "短信").disabled(true),
                    SelectOption::new(3_u32, "不通知"),
                ],
            )
            .description("选择一种")
            .required(true)
            .on_change(Msg::Pick)
            .on_open_change(Msg::MenuOpen),
        )
        .into()
}

fn view(state: &AppState, assets: &Assets) -> Element<Msg> {
    match state.scene {
        Scene::Actions => actions_scene(),
        Scene::Fields => fields_scene(state),
        Scene::Choices => choices_scene(state),
        Scene::Lists => lists_scene(state),
        Scene::Menu => menu_scene(state),
        Scene::Popover => popover_scene(state),
        Scene::Dialog => dialog_scene(state),
        Scene::Feedback => feedback_scene(assets),
        Scene::Toast => toast_scene(state),
        Scene::SelectClosed => select_closed_scene(state),
    }
}

fn by_name<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "语义快照缺少 {role:?} \"{name}\"（现有：{:?}）",
                snapshot
                    .nodes()
                    .iter()
                    .map(|node| (node.role, node.name.clone()))
                    .collect::<Vec<_>>()
            )
        })
}

fn nodes_of<'a>(snapshot: &'a Snapshot, role: Role) -> Vec<&'a NodeSnapshot> {
    snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == role)
        .collect()
}

fn assert_named_controls(snapshot: &Snapshot) {
    for node in snapshot.nodes() {
        let requires_name = matches!(
            node.role,
            Role::Button
                | Role::CheckBox
                | Role::RadioButton
                | Role::RadioGroup
                | Role::Switch
                | Role::ComboBox
                | Role::TextInput
                | Role::MultilineTextInput
                | Role::ListItem
                | Role::ListBox
                | Role::ListBoxOption
                | Role::MenuItem
                | Role::Tab
                | Role::Progress
                | Role::Slider
                | Role::Image
                | Role::Dialog
        );
        if requires_name {
            assert!(
                node.name
                    .as_deref()
                    .is_some_and(|name| !name.trim().is_empty()),
                "角色 {:?} 的语义节点缺少名称：{}",
                node.role,
                node.id.as_str()
            );
        }
    }
}

fn assert_bounds(node: &NodeSnapshot) {
    let bounds = node
        .bounds
        .unwrap_or_else(|| panic!("节点 {} 缺少最终布局 bounds", node.id.as_str()));
    assert!(
        bounds.width > 0.0 && bounds.height > 0.0,
        "节点 {} bounds 为正面积：{bounds:?}",
        node.id.as_str()
    );
}

fn capture(session: &mut ViewSession<AppState, Msg>) -> ViewCapture {
    session.capture().expect("捕获截图")
}

fn snapshot(capture: &ViewCapture) -> Snapshot {
    capture.semantics.clone().expect("捕获缺少语义快照")
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("脚本执行成功");
}

fn focus_name(snapshot: &Snapshot) -> Option<String> {
    let id = snapshot.focus()?;
    snapshot
        .node(id.as_str())
        .and_then(|node| node.name.clone())
}

fn dispatch(
    session: &mut ViewSession<AppState, Msg>,
    node: &NodeSnapshot,
    action: Action,
) -> ActionOutcome {
    session
        .dispatch_action(&ActionRequest::new(node.id.clone(), action))
        .expect("语义动作派发")
}

fn capture_until<F>(
    session: &mut ViewSession<AppState, Msg>,
    timeout: Duration,
    what: &str,
    predicate: F,
) -> Snapshot
where
    F: Fn(&Snapshot) -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        let cap = capture(session);
        if let Some(snap) = cap.semantics.as_ref()
            && predicate(snap)
        {
            return snap.clone();
        }
        assert!(Instant::now() < deadline, "等待 {what} 超时");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn component_semantic_snapshots_cover_all_m5_components_and_key_states() {
    let clock = Arc::new(ManualClock::new());
    let assets = Assets::new();
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState::new(),
        move |state| view(state, &assets),
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");
    let initial = capture(&mut session);
    let initial_snapshot = snapshot(&initial);
    assert_named_controls(&initial_snapshot);

    // ===== 1) Button / IconButton / Checkbox / Switch：角色、名称、状态、动作、bounds 与 Tab 焦点顺序 =====
    let save = by_name(&initial_snapshot, Role::Button, "保存");
    assert_eq!(save.actions, vec![Action::Invoke, Action::Focus]);
    assert!(!save.states.disabled && !save.states.busy);
    assert_bounds(save);
    let unavailable = by_name(&initial_snapshot, Role::Button, "不可用");
    assert!(unavailable.states.disabled);
    assert_bounds(unavailable);
    let busy = by_name(&initial_snapshot, Role::Button, "处理中");
    assert!(busy.states.busy, "loading 映射为 busy，并保留按钮名称/动作");
    assert_eq!(busy.actions, vec![Action::Invoke, Action::Focus]);
    let close = by_name(&initial_snapshot, Role::Button, "关闭面板");
    assert_eq!(close.actions, vec![Action::Invoke, Action::Focus]);
    let add = by_name(&initial_snapshot, Role::Button, "添加");
    assert!(add.states.disabled);
    let checked = by_name(&initial_snapshot, Role::CheckBox, "已选");
    assert_eq!(checked.states.checked, Some(ToggleState::On));
    assert_eq!(checked.actions, vec![Action::Toggle, Action::Focus]);
    assert_bounds(checked);
    let mixed = by_name(&initial_snapshot, Role::CheckBox, "混合");
    assert_eq!(mixed.states.checked, Some(ToggleState::Mixed));
    let disabled_check = by_name(&initial_snapshot, Role::CheckBox, "禁用复选");
    assert!(disabled_check.states.disabled);
    assert_eq!(disabled_check.states.checked, Some(ToggleState::Off));
    let invalid_check = by_name(&initial_snapshot, Role::CheckBox, "无效复选");
    assert!(invalid_check.states.invalid);
    let switch_on = by_name(&initial_snapshot, Role::Switch, "开启");
    assert_eq!(switch_on.states.checked, Some(ToggleState::On));
    assert_eq!(switch_on.actions, vec![Action::Toggle, Action::Focus]);
    let switch_disabled = by_name(&initial_snapshot, Role::Switch, "禁用开关");
    assert!(switch_disabled.states.disabled);
    let switch_invalid = by_name(&initial_snapshot, Role::Switch, "无效开关");
    assert!(switch_invalid.states.invalid);
    // Tab 焦点顺序：禁用项跳过、loading 保留焦点；顺序按逻辑树而非视觉坐标。
    let mut sequence = Vec::new();
    for _ in 0..8 {
        run(&mut session, InputScript::new().key("tab"));
        let cap = capture(&mut session);
        let snap = snapshot(&cap);
        sequence.push(focus_name(&snap).unwrap_or_else(|| panic!("Tab 后应有焦点")));
    }
    assert_eq!(
        sequence,
        vec![
            "保存".to_owned(),
            "处理中".to_owned(),
            "关闭面板".to_owned(),
            "已选".to_owned(),
            "混合".to_owned(),
            "无效复选".to_owned(),
            "开启".to_owned(),
            "无效开关".to_owned(),
        ],
        "Tab 顺序跳过禁用项（不可用/添加/禁用复选/禁用开关），loading 仍可聚焦"
    );
    let after_tab = snapshot(&capture(&mut session));
    let last_focus = after_tab
        .focus()
        .and_then(|id| after_tab.node(id.as_str()))
        .expect("焦点节点");
    assert!(last_focus.states.focused, "焦点语义节点报告 focused");
    // 语义动作：Invoke 走同一激活入口并产生消息；禁用按钮拒绝且无副作用；Toggle 拒绝非切换角色？Checkbox Toggle 产生 on_change。
    let pressed_before = session.state().log.len();
    assert_eq!(
        dispatch(&mut session, save, Action::Invoke),
        ActionOutcome::Handled
    );
    assert!(session.state().log.contains(&"press".to_owned()));
    assert_eq!(
        dispatch(&mut session, unavailable, Action::Invoke),
        ActionOutcome::Rejected,
        "禁用按钮的 Invoke 被拒绝"
    );
    assert_eq!(session.state().log.len(), pressed_before + 1);
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    let checked_now = by_name(&snap, Role::CheckBox, "已选");
    assert_eq!(
        dispatch(&mut session, checked_now, Action::Toggle),
        ActionOutcome::Handled
    );
    assert!(
        session.state().log.contains(&"toggle:false".to_owned()),
        "Toggle 产生 on_change(next)；日志：{:?}",
        session.state().log
    );

    eprintln!("[sem] actions ok");
    // ===== 2) TextField / TextArea：角色、值、状态、标签/描述/错误关系与 live =====
    session.sender().send(Msg::Show(Scene::Fields));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_named_controls(&snap);
    let to = by_name(&snap, Role::TextInput, "收件人");
    assert_eq!(to.value.as_deref(), Some(""));
    assert_eq!(to.actions, vec![Action::SetValue, Action::Focus]);
    assert!(
        to.states.required && !to.states.invalid && !to.states.read_only && !to.states.disabled
    );
    assert_bounds(to);
    let label = snap
        .node(to.labelled_by.as_ref().expect("labelled_by").as_str())
        .expect("标签节点");
    assert_eq!(label.role, Role::Text);
    assert_eq!(label.name.as_deref(), Some("收件人"));
    let description = snap
        .node(to.described_by.first().expect("described_by").as_str())
        .expect("描述节点");
    assert_eq!(description.name.as_deref(), Some("用于接收通知"));
    let subject = by_name(&snap, Role::TextInput, "主题");
    assert_eq!(subject.value.as_deref(), Some("主题"));
    assert!(subject.states.invalid && !subject.states.required);
    let error = snap
        .node(
            subject
                .error_message
                .as_ref()
                .expect("error_message")
                .as_str(),
        )
        .expect("错误节点");
    assert_eq!(error.name.as_deref(), Some("主题不能为空"));
    assert_eq!(
        error.states.live,
        Live::Polite,
        "字段错误为 polite live 区域"
    );
    assert!(subject.described_by.is_empty(), "错误存在时说明被取代");
    let body = by_name(&snap, Role::MultilineTextInput, "正文");
    assert_eq!(body.value.as_deref(), Some("正文"));
    assert!(body.states.required);
    assert_eq!(body.actions, vec![Action::SetValue, Action::Focus]);
    let body_description = snap
        .node(body.described_by.first().expect("described_by").as_str())
        .expect("正文说明");
    assert_eq!(body_description.name.as_deref(), Some("请填写正文"));
    let readonly = by_name(&snap, Role::TextInput, "只读");
    assert!(readonly.states.read_only && !readonly.states.disabled);
    assert_eq!(readonly.value.as_deref(), Some("只读内容"));

    eprintln!("[sem] fields ok");
    // ===== 3) RadioGroup / RadioOption、Tabs / TabItem：集合位置、选中、禁用、roving 焦点与关联 =====
    session.sender().send(Msg::Show(Scene::Choices));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_named_controls(&snap);
    let group = by_name(&snap, Role::RadioGroup, "通知方式");
    assert_eq!(
        group.collection,
        Some(Collection::container(3)),
        "单选组总数"
    );
    assert_eq!(group.actions, vec![Action::Focus]);
    assert_eq!(group.description.as_deref(), Some("选择一种通知方式"));
    assert!(group.states.required);
    assert_bounds(group);
    let mail = by_name(&snap, Role::RadioButton, "邮件");
    assert_eq!(mail.states.checked, Some(ToggleState::On));
    assert_eq!(mail.collection, Some(Collection::item(3, 0)));
    assert_eq!(mail.actions, vec![Action::Select, Action::Focus]);
    let sms = by_name(&snap, Role::RadioButton, "短信");
    assert!(sms.states.disabled);
    assert_eq!(sms.states.checked, Some(ToggleState::Off));
    assert_eq!(sms.collection, Some(Collection::item(3, 1)));
    let none = by_name(&snap, Role::RadioButton, "不通知");
    assert_eq!(none.collection, Some(Collection::item(3, 2)));
    assert_eq!(none.states.checked, Some(ToggleState::Off));
    run(&mut session, InputScript::new().key("tab"));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_eq!(
        focus_name(&snap).as_deref(),
        Some("邮件"),
        "Tab 进入单选组落在选中项"
    );
    run(&mut session, InputScript::new().key("down"));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_eq!(
        focus_name(&snap).as_deref(),
        Some("不通知"),
        "方向键跳过禁用项"
    );
    assert!(
        session.state().log.contains(&"pick:3".to_owned()),
        "FollowFocus 激活新选项触发一次 on_change；日志：{:?}",
        session.state().log
    );
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("pick:"))
            .count(),
        1,
        "同一次移动只发一条 on_change"
    );
    let moved = by_name(&snap, Role::RadioButton, "不通知");
    assert_eq!(moved.states.checked, Some(ToggleState::On));
    assert!(moved.states.focused);
    assert_eq!(
        by_name(&snap, Role::RadioButton, "邮件").states.checked,
        Some(ToggleState::Off)
    );
    // Tabs：TabList 名称/集合、Tab 集合逐项/selected/disabled、选中标签 controls 指向唯一面板。
    let tab_list = by_name(&snap, Role::TabList, "设置分区");
    assert_eq!(tab_list.collection, Some(Collection::container(3)));
    assert_eq!(tab_list.actions, vec![Action::Focus]);
    let normal = by_name(&snap, Role::Tab, "常规");
    assert_eq!(normal.states.selected, Some(true));
    assert_eq!(normal.collection, Some(Collection::item(3, 0)));
    assert_eq!(normal.actions, vec![Action::Select, Action::Focus]);
    let advanced = by_name(&snap, Role::Tab, "高级");
    assert!(advanced.states.disabled);
    assert_eq!(advanced.states.selected, Some(false));
    assert_eq!(advanced.collection, Some(Collection::item(3, 1)));
    let experimental = by_name(&snap, Role::Tab, "实验");
    assert_eq!(experimental.states.selected, Some(false));
    assert_eq!(experimental.collection, Some(Collection::item(3, 2)));
    let panel = snap
        .node(normal.controls.first().expect("选中标签 controls").as_str())
        .expect("Tab 面板");
    assert_eq!(panel.role, Role::TabPanel);
    assert_eq!(panel.id.as_str().rsplit('/').next(), Some("panel-0"));
    assert!(
        panel
            .children
            .iter()
            .any(|child| snap.node(child.as_str()).is_some()),
        "选中面板挂载其内容"
    );
    let old_panel_id = panel.id.clone();
    let panels = nodes_of(&snap, Role::TabPanel);
    assert_eq!(panels.len(), 1, "只挂载选中面板");
    assert!(
        snap.nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("常规面板"))
    );
    assert!(
        !snap
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("高级面板"))
    );
    run(&mut session, InputScript::new().key("tab"));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_eq!(
        focus_name(&snap).as_deref(),
        Some("常规"),
        "Tab 进入 TabList 落在选中标签"
    );
    run(&mut session, InputScript::new().key("right"));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_eq!(
        focus_name(&snap).as_deref(),
        Some("实验"),
        "方向键跳过禁用标签"
    );
    assert!(session.state().log.contains(&"tab:2".to_owned()));
    let active = by_name(&snap, Role::Tab, "实验");
    assert_eq!(active.states.selected, Some(true));
    assert!(active.states.focused);
    let normal_after = by_name(&snap, Role::Tab, "常规");
    assert_eq!(normal_after.states.selected, Some(false));
    assert!(normal_after.controls.is_empty(), "非选中标签不挂 controls");
    assert!(snap.node(old_panel_id.as_str()).is_none(), "旧选中面板卸载");
    let new_panel_id = active.controls.first().expect("新选中标签 controls");
    let new_panel = snap.node(new_panel_id.as_str()).expect("新选中面板");
    assert_eq!(new_panel.role, Role::TabPanel);
    assert_eq!(new_panel.id.as_str().rsplit('/').next(), Some("panel-2"));
    assert!(
        snap.nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("实验面板"))
    );
    assert!(
        !snap
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("常规面板"))
    );

    eprintln!("[sem] choices ok");
    // ===== 4) ListRow / VirtualList：ListItem selected/disabled、静态行无 ListItem、List 集合总数与实现项索引 =====
    session.sender().send(Msg::Show(Scene::Lists));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_named_controls(&snap);
    let row = by_name(&snap, Role::ListItem, "第一行");
    assert_eq!(row.states.selected, Some(true));
    assert_eq!(
        row.actions,
        vec![Action::Invoke, Action::Select, Action::Focus]
    );
    assert_bounds(row);
    let disabled_row = by_name(&snap, Role::ListItem, "禁用行");
    assert!(disabled_row.states.disabled);
    assert_eq!(disabled_row.states.selected, Some(false));
    assert!(
        snap.nodes()
            .iter()
            .all(|node| !(node.role == Role::ListItem && node.name.as_deref() == Some("静态行"))),
        "无 on_press 的静态行不建立 ListItem 语义"
    );
    assert!(
        snap.nodes()
            .iter()
            .any(|node| node.role == Role::Text && node.name.as_deref() == Some("静态行"))
    );
    assert!(
        snap.nodes()
            .iter()
            .any(|node| node.role == Role::Text && node.name.as_deref() == Some("静态摘要"))
    );
    let list = nodes_of(&snap, Role::List);
    assert_eq!(list.len(), 1, "VirtualList 只有一个 List 容器");
    let list = list[0];
    assert_eq!(
        list.collection,
        Some(Collection::container(7)),
        "容器暴露逻辑总数 7"
    );
    assert_eq!(list.actions, vec![Action::Focus]);
    assert_bounds(list);
    let mut realized = Vec::new();
    for node in nodes_of(&snap, Role::ListItem) {
        let Some(name) = node.name.as_deref() else {
            continue;
        };
        if let Some(index) = name
            .strip_prefix("行 ")
            .and_then(|rest| rest.parse::<usize>().ok())
        {
            assert_eq!(
                node.collection,
                Some(Collection::item(7, index)),
                "实现项暴露 setsize=7、0 起索引 {index}"
            );
            if index == 0 {
                assert_bounds(node);
            }
            realized.push(index);
        }
    }
    realized.sort_unstable();
    assert!(!realized.is_empty(), "至少实现可视区附近的项");
    assert!(
        realized.len() < 7,
        "窗口只实现一部分项（实际 {} 项）而总数仍为 7",
        realized.len()
    );
    assert_eq!(realized.first(), Some(&0));
    assert!(
        realized.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "实现窗口连续：{realized:?}"
    );

    eprintln!("[sem] lists ok");
    // ===== 5) Menu / MenuItem：Popup 触发者 expanded+controls、Menu 集合、菜单项集合/禁用/语义 Invoke =====
    session.sender().send(Msg::Show(Scene::Menu));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_named_controls(&snap);
    let trigger = by_name(&snap, Role::Button, "更多操作");
    assert_eq!(
        trigger.states.expanded,
        Some(true),
        "展开时触发者 expanded=true"
    );
    assert_eq!(trigger.controls.len(), 1, "触发者 controls 指向菜单");
    let menu = snap
        .node(trigger.controls[0].as_str())
        .expect("controls 目标节点");
    assert_eq!(menu.role, Role::Menu);
    assert_eq!(menu.actions, vec![Action::Focus, Action::Dismiss]);
    assert_eq!(
        menu.collection,
        Some(Collection::container(3)),
        "菜单项总数 3（分隔线不计）"
    );
    assert_eq!(
        focus_name(&snap).as_deref(),
        Some("重命名"),
        "focus_content 移入首个启用菜单项"
    );
    let rename = by_name(&snap, Role::MenuItem, "重命名");
    assert_eq!(rename.actions, vec![Action::Invoke, Action::Focus]);
    assert_eq!(rename.collection, Some(Collection::item(3, 0)));
    assert!(rename.states.focused);
    assert_bounds(rename);
    let remove = by_name(&snap, Role::MenuItem, "删除");
    assert!(remove.states.disabled);
    assert_eq!(remove.collection, Some(Collection::item(3, 1)));
    let copy = by_name(&snap, Role::MenuItem, "复制");
    assert_eq!(copy.collection, Some(Collection::item(3, 2)));
    run(&mut session, InputScript::new().key("down"));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_eq!(
        focus_name(&snap).as_deref(),
        Some("复制"),
        "方向键跳过禁用菜单项"
    );
    let copy = by_name(&snap, Role::MenuItem, "复制");
    assert_eq!(
        dispatch(&mut session, copy, Action::Invoke),
        ActionOutcome::Handled
    );
    assert!(session.state().log.contains(&"menu-select:3".to_owned()));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert!(
        nodes_of(&snap, Role::Menu).is_empty(),
        "选择后菜单关闭退出语义树"
    );
    assert!(snap.nodes().iter().all(|node| node.role != Role::MenuItem));
    let trigger = by_name(&snap, Role::Button, "更多操作");
    assert_eq!(
        trigger.states.expanded,
        Some(false),
        "关闭后触发者 expanded=false"
    );
    assert!(trigger.controls.is_empty(), "关闭后不建悬空 controls 关系");

    eprintln!("[sem] menu ok");
    // ===== 6) Popover：触发者 expanded/controls 指向 Pane 内容根、内容节点与语义 Invoke =====
    session.sender().send(Msg::Show(Scene::Popover));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_named_controls(&snap);
    assert!(
        snap.nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("页头"))
    );
    let trigger = by_name(&snap, Role::Button, "显示详情");
    assert_eq!(trigger.states.expanded, Some(true));
    assert_eq!(trigger.controls.len(), 1);
    let pane = snap
        .node(trigger.controls[0].as_str())
        .expect("Popover 内容根节点");
    assert_eq!(pane.role, Role::Pane, "内容包一层语义 Pane 作为稳定内容根");
    assert!(pane.children.iter().any(|child| {
        snap.node(child.as_str())
            .is_some_and(|node| node.name.as_deref() == Some("浮层内容"))
    }));
    let pop_button = by_name(&snap, Role::Button, "浮层按钮");
    assert_bounds(pop_button);
    assert_ne!(
        focus_name(&snap).as_deref(),
        Some("浮层按钮"),
        "focus_content(false) 不移入内容"
    );
    let before = session.state().log.len();
    let pop_button = by_name(&snap, Role::Button, "浮层按钮");
    assert_eq!(
        dispatch(&mut session, pop_button, Action::Invoke),
        ActionOutcome::Handled
    );
    assert_eq!(
        session.state().log.len(),
        before + 1,
        "浮层内容按钮语义 Invoke 走同一激活入口并只发一条消息"
    );
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("press")
    );

    eprintln!("[sem] popover ok");
    // ===== 7) Dialog：Dialog 角色/名称/描述/模态/Dismiss、背景 inert、关闭按钮、初始焦点与语义 Dismiss =====
    session.sender().send(Msg::Show(Scene::Dialog));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_named_controls(&snap);
    let dialog = nodes_of(&snap, Role::Dialog);
    assert_eq!(dialog.len(), 1, "只读一个 Dialog 节点");
    let dialog = dialog[0];
    assert_eq!(dialog.name.as_deref(), Some("删除这封邮件？"));
    assert_eq!(dialog.description.as_deref(), Some("删除后无法恢复"));
    assert!(dialog.states.modal);
    assert_eq!(dialog.actions, vec![Action::Dismiss]);
    assert_bounds(dialog);
    assert_eq!(snap.modal().map(|id| id.as_str()), Some(dialog.id.as_str()));
    let background = by_name(&snap, Role::Button, "后台按钮");
    assert!(!background.accessible, "模态打开时背景按钮对辅助技术不可达");
    let background_text = by_name(&snap, Role::Text, "后台文本");
    assert!(!background_text.accessible, "模态打开时背景文本不可达");
    let close = by_name(&snap, Role::Button, "关闭");
    assert_bounds(close);
    assert!(by_name(&snap, Role::Button, "取消").accessible);
    assert!(by_name(&snap, Role::Button, "删除").accessible);
    assert!(by_name(&snap, Role::Text, "正文说明").accessible);
    let focused = focus_name(&snap);
    assert!(focused.is_some(), "模态打开后初始焦点进入对话框");
    assert_ne!(focused.as_deref(), Some("后台按钮"), "初始焦点不落在背景");
    let dialog_id = dialog.id.clone();
    let dialog_node = snap.node(dialog_id.as_str()).expect("Dialog 节点").clone();
    assert_eq!(
        dispatch(&mut session, &dialog_node, Action::Dismiss),
        ActionOutcome::Handled
    );
    assert!(
        session
            .state()
            .log
            .contains(&"dialog-dismiss:escape".to_owned()),
        "语义 Dismiss 与 Esc 同一路径（reason=escape）；日志：{:?}",
        session.state().log
    );
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert!(
        nodes_of(&snap, Role::Dialog).is_empty(),
        "关闭后 Dialog 退出语义树"
    );
    assert!(!session.state().dialog_open);
    assert!(
        by_name(&snap, Role::Button, "后台按钮").accessible,
        "关闭后背景恢复可访问"
    );
    assert!(by_name(&snap, Role::Text, "后台文本").accessible);

    eprintln!("[sem] dialog ok");
    // ===== 8) Spinner / Progress / Badge / Divider / Image / Icon：range、名称、静态文本、装饰隐藏与失败描述 =====
    eprintln!("[sem] feedback show");
    session.sender().send(Msg::Show(Scene::Feedback));
    let snap = capture_until(
        &mut session,
        Duration::from_secs(15),
        "损坏图像错误描述",
        |snap| {
            snap.nodes().iter().any(|node| {
                node.role == Role::Image
                    && node.name.as_deref() == Some("损坏图片")
                    && node.description.as_deref() == Some("无法加载图片")
            })
        },
    );
    assert_named_controls(&snap);
    let spinner = by_name(&snap, Role::Progress, "加载中");
    assert_eq!(
        spinner.range,
        Some(RangeValue::indeterminate(0.0, 1.0)),
        "Spinner 为不确定进度"
    );
    assert!(spinner.actions.is_empty());
    assert_bounds(spinner);
    let progress = by_name(&snap, Role::Progress, "上传进度");
    assert_eq!(
        progress.range,
        Some(RangeValue::new(0.5, 0.0, 1.0)),
        "确定进度 value/min/max"
    );
    assert!(progress.actions.is_empty());
    assert_bounds(progress);
    let sync = by_name(&snap, Role::Progress, "同步中");
    assert_eq!(sync.range, Some(RangeValue::indeterminate(0.0, 1.0)));
    let badge = by_name(&snap, Role::Text, "3 个未读");
    assert_bounds(badge);
    assert!(badge.actions.is_empty());
    let separators = nodes_of(&snap, Role::Separator);
    assert_eq!(
        separators.len(),
        1,
        "非装饰 Divider 暴露 Separator，decorative(true) 不建节点"
    );
    assert!(separators[0].actions.is_empty());
    assert!(separators[0].name.is_none(), "静态 Divider 无名称");
    let images = nodes_of(&snap, Role::Image);
    let mut names: Vec<&str> = images
        .iter()
        .filter_map(|node| node.name.as_deref())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec!["发件人头像", "损坏图片", "提示"],
        "信息性图标/图像入树，装饰性不入树"
    );
    for image in &images {
        assert_bounds(image);
    }
    let failed = by_name(&snap, Role::Image, "损坏图片");
    assert_eq!(failed.description.as_deref(), Some("无法加载图片"));
    assert!(session.state().log.contains(&"image-failed".to_owned()));

    eprintln!("[sem] feedback ok");
    // ===== 9) Toast：live 公告 Polite/Assertive、动作/关闭按钮名称+bounds、Toast 焦点与语义 Invoke =====
    session.sender().send(Msg::Show(Scene::Toast));
    let _ = capture(&mut session);
    eprintln!("[sem] toast push");
    session.sender().send(Msg::ToastPush);
    let snap = capture_until(
        &mut session,
        Duration::from_secs(10),
        "Toast 公告与动作按钮",
        |snap| {
            snap.nodes()
                .iter()
                .any(|node| node.name.as_deref() == Some("撤销"))
                && snap
                    .nodes()
                    .iter()
                    .any(|node| node.name.as_deref() == Some("关闭通知"))
                && snap
                    .nodes()
                    .iter()
                    .any(|node| node.name.as_deref() == Some("已保存"))
        },
    );
    assert_named_controls(&snap);
    let saved = snap
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some("已保存"))
        .expect("polite 公告");
    assert_eq!(saved.states.live, Live::Polite, "Info Toast polite 播报");
    let failed_toast = snap
        .nodes()
        .iter()
        .find(|node| node.role == Role::Text && node.name.as_deref() == Some("保存失败"))
        .expect("assertive 公告");
    assert_eq!(
        failed_toast.states.live,
        Live::Assertive,
        "Danger Toast assertive 播报"
    );
    let undo = by_name(&snap, Role::Button, "撤销");
    assert_bounds(undo);
    assert!(!undo.states.disabled && !undo.states.busy && !undo.states.focused);
    assert_eq!(undo.actions, vec![Action::Invoke, Action::Focus]);
    let close_toast = by_name(&snap, Role::Button, "关闭通知");
    assert_bounds(close_toast);
    assert_eq!(close_toast.actions, vec![Action::Invoke, Action::Focus]);
    assert_eq!(
        dispatch(&mut session, undo, Action::Focus),
        ActionOutcome::Handled
    );
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    let undo_focused = by_name(&snap, Role::Button, "撤销");
    assert!(
        undo_focused.states.focused,
        "焦点在 Toast 动作按钮上时合成语义节点报告 focused"
    );
    assert_eq!(
        snap.focus().map(|id| id.as_str()),
        Some(undo_focused.id.as_str())
    );
    let undo_now = undo_focused.clone();
    assert_eq!(
        dispatch(&mut session, &undo_now, Action::Invoke),
        ActionOutcome::Handled
    );
    assert!(
        session.state().log.contains(&"toast-action".to_owned()),
        "语义 Invoke 触发 Toast 动作消息"
    );
    let _ = capture(&mut session);

    eprintln!("[sem] toast ok");
    // ===== 10) Select（闭合态）：ComboBox 角色/名称/值/expanded/required/关系；展开态受内容内 ScrollArea 限制记录缺口 =====
    // 同一 ViewSession 切换场景（一个测试二进制只启动一次 GPUI 应用）。
    session.sender().send(Msg::Show(Scene::SelectClosed));
    let cap = capture(&mut session);
    let snap = snapshot(&cap);
    assert_named_controls(&snap);
    let combo = by_name(&snap, Role::ComboBox, "通知方式");
    assert_eq!(
        combo.value.as_deref(),
        Some("邮件"),
        "未展开时显示选中标签值"
    );
    assert_eq!(combo.states.expanded, Some(false));
    assert!(
        combo.states.required
            && !combo.states.invalid
            && !combo.states.read_only
            && !combo.states.disabled
    );
    assert_eq!(combo.actions, vec![Action::Expand, Action::Focus]);
    assert!(
        combo.controls.is_empty(),
        "闭合时列表不在语义树中，不建悬空 controls"
    );
    assert_bounds(combo);
    let combo_label = snap
        .node(combo.labelled_by.as_ref().expect("labelled_by").as_str())
        .expect("Select 标签");
    assert_eq!(combo_label.name.as_deref(), Some("通知方式"));
    let combo_description = snap
        .node(combo.described_by.first().expect("described_by").as_str())
        .expect("Select 说明");
    assert_eq!(combo_description.name.as_deref(), Some("选择一种"));
    assert!(
        nodes_of(&snap, Role::ListBox).is_empty(),
        "闭合 Select 的 listbox 不进入语义树"
    );
    assert!(nodes_of(&snap, Role::ListBoxOption).is_empty());
}
