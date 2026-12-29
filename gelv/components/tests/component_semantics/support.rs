//! `component_semantics` 的场景、状态与断言辅助（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

pub(crate) fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 已解码纯色位图来源（不依赖异步解码，布局 Hug 有固有尺寸）。
pub(crate) fn decoded(id: &str, width: u32, height: u32, color: [u8; 4]) -> ImageSource {
    let rgba = color.repeat((width * height) as usize);
    let bitmap = ImageBitmap::from_rgba8(width, height, rgba).expect("合法位图");
    ImageSource::from_decoded(id, 1, bitmap, 1.0)
        .expect("合法来源")
        .with_logical_size(Size::new(f64::from(width), f64::from(height)))
        .expect("合法逻辑尺寸")
}

/// 坏来源（字节不可解码，后台解码进入 Error）。
pub(crate) fn broken(id: &str) -> ImageSource {
    ImageSource::from_bytes(id, 1, b"not an image".to_vec()).expect("合法来源")
}

/// 场景资源（信息性/装饰性/损坏图像）。
#[derive(Clone)]
pub(crate) struct Assets {
    pub(crate) info: ImageSource,
    pub(crate) decor: ImageSource,
    pub(crate) bad: ImageSource,
}

impl Assets {
    pub(crate) fn new() -> Self {
        Self {
            info: decoded("sem-info", 8, 8, [40, 120, 200, 255]),
            decor: decoded("sem-decor", 8, 8, [200, 200, 200, 255]),
            bad: broken("sem-bad"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scene {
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
pub(crate) enum Msg {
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
pub(crate) struct AppState {
    pub(crate) scene: Scene,
    pub(crate) to: TextInputState,
    pub(crate) subject: TextInputState,
    pub(crate) body: TextInputState,
    pub(crate) readonly: TextInputState,
    pub(crate) option: u32,
    pub(crate) tab: u32,
    pub(crate) menu_open: bool,
    pub(crate) popover_open: bool,
    pub(crate) dialog_open: bool,
    pub(crate) list: VirtualListState<u32>,
    pub(crate) log: Vec<String>,
}

impl AppState {
    pub(crate) fn new() -> Self {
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

pub(crate) fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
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
    pub(crate) static TOAST: RefCell<Option<ToastHostState<Msg>>> = const { RefCell::new(None) };
}

pub(crate) fn toast_state() -> ToastHostState<Msg> {
    TOAST.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

pub(crate) fn actions_scene() -> Element<Msg> {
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

pub(crate) fn fields_scene(state: &AppState) -> Element<Msg> {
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

pub(crate) fn choices_scene(state: &AppState) -> Element<Msg> {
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

pub(crate) fn lists_scene(state: &AppState) -> Element<Msg> {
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

pub(crate) fn menu_scene(state: &AppState) -> Element<Msg> {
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

pub(crate) fn popover_scene(state: &AppState) -> Element<Msg> {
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

pub(crate) fn dialog_scene(state: &AppState) -> Element<Msg> {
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

pub(crate) fn feedback_scene(assets: &Assets) -> Element<Msg> {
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

pub(crate) fn toast_scene(_state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(ToastHost::new(toast_state()).on_remove(Msg::ToastRemoved))
        .into()
}

pub(crate) fn select_closed_scene(_state: &AppState) -> Element<Msg> {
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

pub(crate) fn view(state: &AppState, assets: &Assets) -> Element<Msg> {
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

pub(crate) fn by_name<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> &'a NodeSnapshot {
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

pub(crate) fn nodes_of(snapshot: &Snapshot, role: Role) -> Vec<&NodeSnapshot> {
    snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == role)
        .collect()
}

pub(crate) fn assert_named_controls(snapshot: &Snapshot) {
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

pub(crate) fn assert_bounds(node: &NodeSnapshot) {
    let bounds = node
        .bounds
        .unwrap_or_else(|| panic!("节点 {} 缺少最终布局 bounds", node.id.as_str()));
    assert!(
        bounds.width > 0.0 && bounds.height > 0.0,
        "节点 {} bounds 为正面积：{bounds:?}",
        node.id.as_str()
    );
}

pub(crate) fn capture(session: &mut ViewSession<AppState, Msg>) -> ViewCapture {
    session.capture().expect("捕获截图")
}

pub(crate) fn snapshot(capture: &ViewCapture) -> Snapshot {
    capture.semantics.clone().expect("捕获缺少语义快照")
}

pub(crate) fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("脚本执行成功");
}

pub(crate) fn focus_name(snapshot: &Snapshot) -> Option<String> {
    let id = snapshot.focus()?;
    snapshot
        .node(id.as_str())
        .and_then(|node| node.name.clone())
}

pub(crate) fn dispatch(
    session: &mut ViewSession<AppState, Msg>,
    node: &NodeSnapshot,
    action: Action,
) -> ActionOutcome {
    session
        .dispatch_action(&ActionRequest::new(node.id.clone(), action))
        .expect("语义动作派发")
}

pub(crate) fn capture_until<F>(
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
