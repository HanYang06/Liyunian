//! M4 运行时验收样例（合并后的运行时全链路，单个真实窗口 ViewSession 会话）：
//! Text / IconGlyph / ImageView / TextInput / ScrollArea / Pressable / Popup(Menu) / Modal(Dialog) / Tooltip / ToastHost。
//! 覆盖语义快照与语义动作（Invoke / Focus / SetValue / Dismiss）、真实指针聚焦与键盘输入、滚轮滚动与 on_scroll、
//! 图像异步加载 on_load、浮层打开/关闭与背景 inert、Toast live 公告与动作按钮，以及按元素身份路径的几何断言。
//! 这是只依赖 gelv_ui 公开 API 的跨原语验收 fixture；M5 组件行为与语义在各组件测试与 gelv/samples 中验证。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::struct_excessive_bools,
    clippy::too_many_lines
)]

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::icons::IconGlyph;
use gelv_ui::image::{ImageSource, ImageView};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{
    Action, ActionOutcome, ActionRequest, ActionValue, Live, NodeId, NodeSnapshot, PixelBounds,
    Role, Snapshot,
};
use gelv_ui::testing::{self, InputScript, ViewCapture, ViewSession};
use gelv_ui::{
    Box, DismissReason, Element, FocusScope, HStack, Icon, IconSize, InteractionState, ManualClock,
    MessageSender, Modal, OverlayAlign, OverlayPlacement, OverlaySide, Popup, Pressable,
    ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState, SizeRule, Text, TextInput,
    TextInputState, TextTone, Theme, ToastEndReason, ToastHost, ToastHostState, ToastId, ToastSpec,
    Tooltip, UiScale, VStack, tokens,
};

thread_local! {
    static TOAST: RefCell<Option<ToastHostState<Msg>>> = const { RefCell::new(None) };
}

fn toast_state() -> ToastHostState<Msg> {
    TOAST.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 8×8 纯色 RGBA PNG，供图像异步解码（on_load 消息）。
fn png_solid(color: [u8; 4]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgba = color.repeat(8 * 8);
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, 8, 8, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

/// 页面状态：文本输入句柄、校验态、浮层开关、滚动句柄与回调日志、图像加载态、Toast 移除记录。
#[derive(Clone)]
struct State {
    name: TextInputState,
    name_error: bool,
    saved: u32,
    popup_open: bool,
    modal_open: bool,
    scroll: ScrollState,
    scroll_events: Vec<f64>,
    image_loaded: bool,
    image_failed: bool,
    focus_log: Vec<&'static str>,
    log: Vec<String>,
    portrait: ImageSource,
    decor: ImageSource,
    last_toast_end: Option<(ToastId, ToastEndReason)>,
}

impl State {
    fn new() -> Self {
        Self {
            name: TextInputState::single_line(),
            name_error: true,
            saved: 0,
            popup_open: false,
            modal_open: false,
            scroll: ScrollState::new(),
            scroll_events: Vec::new(),
            image_loaded: false,
            image_failed: false,
            focus_log: Vec::new(),
            log: Vec::new(),
            portrait: ImageSource::from_bytes("fixture-portrait", 1, png_solid([220, 40, 40, 255]))
                .expect("合法图像来源"),
            decor: ImageSource::from_bytes("fixture-decor", 1, png_solid([40, 80, 220, 255]))
                .expect("合法图像来源"),
            last_toast_end: None,
        }
    }
}

/// 页面消息：输入校验、焦点回调、菜单/对话框与 Toast 消息、滚动与图像回调。
#[derive(Clone, Debug)]
enum Msg {
    NameChanged,
    NameFocused,
    NameBlurred,
    Submit,
    OpenPopup(bool),
    PopupDismiss(DismissReason),
    MenuPress(&'static str),
    OpenModal(bool),
    ModalDismiss(DismissReason),
    ModalOk,
    ModalCancel,
    Help,
    Save,
    Fail,
    Scrolled,
    ImageLoaded,
    ImageFailed,
    ToastAction,
    ToastRemoved(ToastId, ToastEndReason),
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::NameChanged => state.name_error = state.name.text().trim().is_empty(),
        Msg::NameFocused => state.focus_log.push("focus"),
        Msg::NameBlurred => state.focus_log.push("blur"),
        Msg::Submit => state.log.push("submit".to_owned()),
        Msg::OpenPopup(open) => state.popup_open = open,
        Msg::PopupDismiss(reason) => {
            state.popup_open = false;
            state.log.push(format!("popup-dismiss:{reason}"));
        }
        Msg::MenuPress(label) => {
            state.log.push(format!("menu:{label}"));
            state.popup_open = false;
        }
        Msg::OpenModal(open) => state.modal_open = open,
        Msg::ModalDismiss(reason) => {
            state.modal_open = false;
            state.log.push(format!("modal-dismiss:{reason}"));
        }
        Msg::ModalOk => {
            state.log.push("modal-ok".to_owned());
            state.modal_open = false;
        }
        Msg::ModalCancel => {
            state.log.push("modal-cancel".to_owned());
            state.modal_open = false;
        }
        Msg::Help => state.log.push("help".to_owned()),
        Msg::Save => {
            state.saved += 1;
            toast_state().push(
                ToastSpec::<Msg>::info("已保存")
                    .action("撤销", Msg::ToastAction)
                    .dismissible(true),
            );
        }
        Msg::Fail => {
            toast_state().push(ToastSpec::<Msg>::danger("保存失败"));
        }
        Msg::Scrolled => state.scroll_events.push(state.scroll.offset().y),
        Msg::ImageLoaded => state.image_loaded = true,
        Msg::ImageFailed => state.image_failed = true,
        Msg::ToastAction => state.log.push("toast-action".to_owned()),
        Msg::ToastRemoved(id, reason) => {
            state.last_toast_end = Some((id, reason));
            state
                .log
                .push(format!("toast-removed:{}:{reason}", id.value()));
        }
    }
}

/// 固定 96×32dp 的按钮内容盒（有正面积命中区与语义 bounds），语义角色 Button + 显式名称/id。
fn button(label: &'static str, id: &'static str, message: Msg) -> Element<Msg> {
    Element::from(
        Pressable::new(|_: InteractionState| {
            Element::from(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .background(tokens::BG_SURFACE),
            )
        })
        .role(Role::Button)
        .name(label)
        .semantic_id(id)
        .on_press(message),
    )
}

/// 验收页根 VStack：标题、图标/图像行、字段框架（标签/输入/说明/错误）、操作按钮、滚动视口、
/// Popup（Menu 内容）、Tooltip、ToastHost、Modal（Dialog 内容）。
fn view(state: &State) -> Element<Msg> {
    let title: Element<Msg> = Element::from(Text::title("格律 M4 运行时验收"));
    let media: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_2)
        .child(
            IconGlyph::new(Icon::Info)
                .size(IconSize::Md)
                .accessible_name("提示"),
        )
        .child(IconGlyph::new(Icon::Check))
        .child(
            ImageView::new(state.portrait.clone(), "示例图像")
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .on_load(Msg::ImageLoaded)
                .on_error(Msg::ImageFailed),
        )
        .child(
            ImageView::<Msg>::decorative(state.decor.clone())
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_8)),
        )
        .child(Text::caption("图标与图像").tone(TextTone::Muted))
        .into();

    let label = Element::from(Text::label("显示名称")).semantic_id("name-label");
    let mut input = TextInput::<Msg>::new(state.name.clone())
        .placeholder("例如：理与念")
        .required(true)
        .invalid(state.name_error)
        .semantic_id("name-input")
        .labelled_by("name-label")
        .described_by("name-hint")
        .on_change(Msg::NameChanged)
        .on_submit(Msg::Submit)
        .on_focus(Msg::NameFocused)
        .on_blur(Msg::NameBlurred);
    if state.name_error {
        input = input.error_message("name-error");
    }
    let hint = Element::from(Text::caption("必填；最多 32 个字符")).semantic_id("name-hint");
    let mut field = VStack::new()
        .gap(tokens::SPACE_1)
        .child(label)
        .child(input)
        .child(hint);
    if state.name_error {
        field = field.child(
            Element::from(Text::caption("显示名称不能为空"))
                .semantic_id("name-error")
                .semantic_live(Live::Polite),
        );
    }
    let field: Element<Msg> = field.into();

    let actions: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_2)
        .child(button("保存", "save", Msg::Save))
        .child(button("出错", "fail", Msg::Fail))
        .child(button("打开对话框", "open-modal", Msg::OpenModal(true)))
        .into();

    let mut rows = VStack::new().width(SizeRule::fill(FillWeight::ONE));
    for index in 0..8u32 {
        let background = match index % 4 {
            0 => tokens::ACCENT_DEFAULT,
            1 => tokens::DANGER_DEFAULT,
            2 => tokens::INFO_DEFAULT,
            _ => tokens::SUCCESS_DEFAULT,
        };
        rows = rows.child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .background(background),
        );
    }
    let scroll: Element<Msg> = ScrollArea::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Auto)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .on_scroll(Msg::Scrolled)
        .child(rows)
        .into();

    let menu_items = VStack::new()
        .gap(tokens::SPACE_2)
        .child(button("弹层甲", "menu-a", Msg::MenuPress("menu-a")))
        .child(button("弹层乙", "menu-b", Msg::MenuPress("menu-b")));
    let menu: Element<Msg> = Element::from(
        FocusScope::new(menu_items)
            .role(Role::Menu)
            .name("操作菜单")
            .semantic_id("menu"),
    );
    let popup: Element<Msg> = Popup::new(button("菜单", "menu-trigger", Msg::OpenPopup(true)))
        .open(state.popup_open)
        .content(menu)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(true)
        .on_open_change(Msg::OpenPopup)
        .on_dismiss(Msg::PopupDismiss)
        .into();

    let help_trigger = button("帮助", "help", Msg::Help);
    let tooltip: Element<Msg> = Tooltip::<Msg>::new(help_trigger, "显示帮助").into();

    let toast_host: Element<Msg> = ToastHost::new(toast_state())
        .on_remove(Msg::ToastRemoved)
        .into();

    let modal_content = VStack::new()
        .gap(tokens::SPACE_2)
        .child(button("确认", "modal-ok", Msg::ModalOk))
        .child(button("取消", "modal-cancel", Msg::ModalCancel));
    let modal: Element<Msg> = Modal::new("删除文件？", modal_content)
        .description("不可恢复")
        .open(state.modal_open)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::OpenModal)
        .on_dismiss(Msg::ModalDismiss)
        .into();

    VStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(title)
        .child(media)
        .child(field)
        .child(actions)
        .child(scroll)
        .child(popup)
        .child(tooltip)
        .child(toast_host)
        .child(modal)
        .into()
}

fn node<'a>(snapshot: &'a Snapshot, id: &str) -> &'a NodeSnapshot {
    snapshot.node(id).unwrap_or_else(|| {
        panic!(
            "语义快照缺少节点 {id}（现有：{:?}）",
            snapshot
                .nodes()
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>()
        )
    })
}

fn by_name<'a>(snapshot: &'a Snapshot, name: &str) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "语义快照缺少名称 {name}（现有：{:?}）",
                snapshot
                    .nodes()
                    .iter()
                    .map(|node| (node.id.as_str(), node.name.as_deref()))
                    .collect::<Vec<_>>()
            )
        })
}

fn action(node_id: &str, kind: Action) -> ActionRequest {
    ActionRequest::new(NodeId::new(node_id), kind)
}

/// 循环捕获直到状态谓词成立（每次 capture 等待已排队消息/帧稳定），超时 panic 并打印状态摘要。
fn capture_until(
    session: &mut ViewSession<State, Msg>,
    timeout: Duration,
    what: &str,
    predicate: impl Fn(&State) -> bool,
) -> ViewCapture {
    let deadline = Instant::now() + timeout;
    loop {
        let capture = session.capture().expect("捕获截图");
        if predicate(session.state()) {
            return capture;
        }
        let state = session.state();
        assert!(
            Instant::now() < deadline,
            "等待 {what} 超时；saved={} image_loaded={} image_failed={} log={:?}",
            state.saved,
            state.image_loaded,
            state.image_failed,
            state.log
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn fixtures_runtime_acceptance_text_media_input_scroll_overlays_and_semantics() {
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        State::new(),
        view,
        update,
    )
    .expect("M4 运行时验收样例应能挂载并完成首帧渲染");

    // ===== 1) 初始帧：几何路径（Box/文本/图标/图像/文本输入/滚动/浮层占位）与语义树 =====
    let initial = session.capture().expect("初始捕获");
    let geometry = &initial.geometry;
    let paths: Vec<&str> = geometry
        .nodes()
        .iter()
        .map(|node| node.path.as_str())
        .collect();
    for path in [
        "/", "/0", "/1", "/2", "/2/1", "/4", "/5", "/5/c", "/6", "/6/c", "/8",
    ] {
        assert!(
            paths.contains(&path),
            "几何应包含路径 {path}（现有：{paths:?}）"
        );
    }
    let input_rect = geometry.node("/2/1").expect("文本输入几何").border_box;
    assert!(
        input_rect.size.width > 0.0 && input_rect.size.height > 0.0,
        "文本输入有正面积：{input_rect:?}"
    );
    let scroll_rect = geometry.node("/4").expect("滚动视口几何").border_box;
    assert!(
        scroll_rect.size.width > 0.0 && scroll_rect.size.height > 0.0,
        "滚动视口有正面积：{scroll_rect:?}"
    );
    let image_rect = geometry.node("/1/2").expect("图像叶几何").border_box;
    assert!(
        image_rect.size.width > 0.0 && image_rect.size.height > 0.0,
        "图像叶有正面积：{image_rect:?}"
    );

    let snapshot = initial.semantics.as_ref().expect("语义快照");
    assert_eq!(
        snapshot
            .node("window")
            .and_then(|node| node.name.as_deref()),
        Some("格律应用")
    );
    assert!(
        snapshot
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("格律 M4 运行时验收")),
        "标题文本进入语义树"
    );
    let icon_info = by_name(snapshot, "提示");
    assert_eq!(icon_info.role, Role::Image);
    assert!(icon_info.bounds.is_some(), "信息性图标有语义 bounds");
    let image_alt = by_name(snapshot, "示例图像");
    assert_eq!(image_alt.role, Role::Image);
    assert!(image_alt.bounds.is_some(), "信息性图像有语义 bounds");
    assert_eq!(
        snapshot
            .nodes()
            .iter()
            .filter(|node| node.role == Role::Image)
            .count(),
        2,
        "仅两个信息性 Image/Icon 节点（装饰性图标/图像不建节点）"
    );
    let input = node(snapshot, "window/name-input");
    assert_eq!(input.role, Role::TextInput);
    assert_eq!(input.value.as_deref(), Some(""));
    assert_eq!(input.actions, vec![Action::SetValue, Action::Focus]);
    assert!(
        input.states.required && input.states.invalid,
        "必填且空值无效"
    );
    assert_eq!(input.labelled_by, Some(NodeId::new("window/name-label")));
    assert!(
        input
            .described_by
            .contains(&NodeId::new("window/name-hint"))
    );
    assert_eq!(input.error_message, Some(NodeId::new("window/name-error")));
    assert_eq!(
        node(snapshot, "window/name-label").name.as_deref(),
        Some("显示名称")
    );
    let error = node(snapshot, "window/name-error");
    assert_eq!(error.name.as_deref(), Some("显示名称不能为空"));
    assert_eq!(error.states.live, Live::Polite);
    assert_eq!(node(snapshot, "window/save").role, Role::Button);
    assert!(node(snapshot, "window/open-modal").accessible);
    let help = node(snapshot, "window/help");
    assert_eq!(
        help.description.as_deref(),
        Some("显示帮助"),
        "Tooltip 文本附着为触发者 description"
    );
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("显示帮助")),
        "Tooltip 不产生独立语义节点"
    );
    for hidden in [
        "window/menu",
        "window/menu-a",
        "window/menu-b",
        "window/modal-ok",
        "window/modal-cancel",
    ] {
        assert!(snapshot.node(hidden).is_none(), "{hidden} 关闭时不在语义树");
    }
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.role == Role::Dialog),
        "关闭的 Modal 不产生 Dialog 节点"
    );
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("已保存")),
        "未触发 Toast 无 live 公告"
    );
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("撤销")),
        "未触发 Toast 无动作按钮"
    );

    // ===== 2) 图像异步加载：on_load 恰好一次 → update 重建；信息性图像语义仍在 =====
    let _ = capture_until(
        &mut session,
        Duration::from_secs(10),
        "图像加载",
        |state| state.image_loaded || state.image_failed,
    );
    assert!(
        session.state().image_loaded && !session.state().image_failed,
        "PNG 图像应加载成功（loaded={} failed={}）",
        session.state().image_loaded,
        session.state().image_failed
    );
    let after_load = session.capture().expect("加载后捕获");
    let snapshot = after_load.semantics.as_ref().expect("语义快照");
    assert!(
        snapshot
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("示例图像")),
        "加载后图像语义仍在"
    );
    assert_eq!(
        after_load
            .geometry
            .node("/1/2")
            .expect("图像叶几何")
            .border_box,
        image_rect,
        "加载前后图像叶几何不变"
    );

    // ===== 3) 真实指针聚焦文本输入 → 真实键盘输入 → on_change 校验清除错误 → 语义 value/invalid 关系更新 =====
    let (ix, iy) = (
        input_rect.origin.x + input_rect.size.width / 2.0,
        input_rect.origin.y + input_rect.size.height / 2.0,
    );
    session
        .run_script(&InputScript::new().click(ix, iy))
        .expect("点击文本输入");
    let focused = session.capture().expect("聚焦后捕获");
    let snapshot = focused.semantics.as_ref().expect("语义快照");
    assert_eq!(
        snapshot.focus().map(NodeId::as_str),
        Some("window/name-input"),
        "点击后焦点映射到文本输入语义节点（实际焦点：{:?}）",
        snapshot.focus().map(NodeId::as_str)
    );
    assert!(node(snapshot, "window/name-input").states.focused);
    assert!(
        session.state().focus_log.contains(&"focus"),
        "on_focus 消息送达：{:?}",
        session.state().focus_log
    );
    session
        .run_script(&InputScript::new().key("l").key("i"))
        .expect("键入 li");
    let typed = session.capture().expect("键入后捕获");
    assert_eq!(session.state().name.text(), "li");
    assert!(!session.state().name_error, "on_change 后校验清除错误");
    let snapshot = typed.semantics.as_ref().expect("语义快照");
    let input = node(snapshot, "window/name-input");
    assert_eq!(
        input.value.as_deref(),
        Some("li"),
        "语义 value 同步已提交文本"
    );
    assert!(!input.states.invalid, "有效输入后 invalid 清除");
    assert!(
        input.error_message.is_none(),
        "无错误时不挂 error_message 关系"
    );
    assert!(
        snapshot.node("window/name-error").is_none(),
        "错误文本节点随错误清除"
    );

    // ===== 4) 语义 SetValue（UIA ValuePattern 同一入口）：写入值、on_change 送达、语义刷新；清空后重新进入错误态 =====
    let set = ActionRequest::new("window/name-input", Action::SetValue)
        .with_value(ActionValue::Text("张三".to_owned()));
    assert_eq!(
        session.dispatch_action(&set).expect("SetValue 派发"),
        ActionOutcome::Handled
    );
    let changed = session.capture().expect("SetValue 后捕获");
    assert_eq!(session.state().name.text(), "张三");
    let snapshot = changed.semantics.as_ref().expect("语义快照");
    assert_eq!(
        node(snapshot, "window/name-input").value.as_deref(),
        Some("张三")
    );
    let clear = ActionRequest::new("window/name-input", Action::SetValue)
        .with_value(ActionValue::Text(String::new()));
    assert_eq!(
        session.dispatch_action(&clear).expect("清空 SetValue 派发"),
        ActionOutcome::Handled
    );
    let cleared = session.capture().expect("清空后捕获");
    assert_eq!(session.state().name.text(), "");
    assert!(session.state().name_error, "清空后 on_change 触发校验错误");
    let snapshot = cleared.semantics.as_ref().expect("语义快照");
    let input = node(snapshot, "window/name-input");
    assert_eq!(input.value.as_deref(), Some(""));
    assert!(
        input.states.invalid && input.error_message.is_some(),
        "清空后 invalid 与错误关系恢复"
    );
    assert_eq!(
        node(snapshot, "window/name-error").states.live,
        Live::Polite
    );

    // ===== 5) 滚轮滚动：on_scroll 消息送达 → 共享偏移读回；视口几何不变、画面变化 =====
    let before_scroll = session.capture().expect("滚动前捕获");
    let (sx, sy) = (
        scroll_rect.origin.x + scroll_rect.size.width / 2.0,
        scroll_rect.origin.y + scroll_rect.size.height / 2.0,
    );
    session
        .run_script(&InputScript::new().scroll(sx, sy, 24.0))
        .expect("滚轮脚本");
    let after_scroll = session.capture().expect("滚动后捕获");
    let offset_y = session.state().scroll.offset().y;
    assert!(
        (offset_y - 24.0).abs() < 1e-6,
        "滚轮 +24dp 后偏移为 24，实际 {offset_y}"
    );
    assert_eq!(
        session.state().scroll_events.last().copied(),
        Some(offset_y),
        "on_scroll 消息送达并读回最终偏移"
    );
    assert!(
        testing::diff_images(&before_scroll.image, &after_scroll.image).diff_pixels > 0,
        "滚动后画面变化"
    );
    assert_eq!(
        after_scroll
            .geometry
            .node("/4")
            .expect("滚动视口几何")
            .border_box,
        scroll_rect,
        "滚动不改变视口几何"
    );

    // ===== 6) 语义 Invoke 打开 Popup（Menu）：Menu/MenuItem 进树、内容 bounds 取浮层宿主矩形 + 12dp；
    //          Invoke 菜单项 → 选择消息并关闭；非模态不隐藏背景 =====
    assert_eq!(
        session
            .dispatch_action(&action("window/menu-trigger", Action::Invoke))
            .expect("Invoke 菜单触发者"),
        ActionOutcome::Handled
    );
    let popup_open = session.capture().expect("菜单打开捕获");
    assert!(
        session.state().popup_open,
        "菜单触发者激活 → on_press 消息打开菜单"
    );
    let popup_rect = popup_open
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == "root/5")
        .map(|overlay| overlay.rect)
        .expect("Popup 宿主浮层矩形 root/5");
    let snapshot = popup_open.semantics.as_ref().expect("语义快照");
    let menu = node(snapshot, "window/menu");
    assert_eq!(menu.role, Role::Menu);
    assert_eq!(menu.name.as_deref(), Some("操作菜单"));
    assert_eq!(menu.actions, vec![Action::Focus, Action::Dismiss]);
    let item = node(snapshot, "window/menu-a");
    assert_eq!(item.role, Role::Button);
    assert_eq!(item.name.as_deref(), Some("弹层甲"));
    let item_bounds = item.bounds.expect("菜单项有内容局部 bounds");
    assert!(
        (item_bounds.x - (popup_rect.origin.x + 12.0)).abs() < 0.6
            && (item_bounds.y - (popup_rect.origin.y + 12.0)).abs() < 0.6,
        "弹层甲 bounds 原点应为宿主矩形 + 12dp 内边距：bounds=({}, {}) rect=({}, {})",
        item_bounds.x,
        item_bounds.y,
        popup_rect.origin.x,
        popup_rect.origin.y
    );
    assert!(item_bounds.width > 0.0 && item_bounds.height > 0.0);
    assert!(
        node(snapshot, "window/save").accessible,
        "非模态菜单不隐藏背景"
    );
    assert_eq!(
        session
            .dispatch_action(&action("window/menu-a", Action::Invoke))
            .expect("Invoke 菜单项"),
        ActionOutcome::Handled
    );
    let menu_closed = session.capture().expect("菜单选择后捕获");
    assert!(!session.state().popup_open, "选择菜单项后 update 关闭菜单");
    assert!(
        session.state().log.contains(&"menu:menu-a".to_owned()),
        "菜单项激活消息：{:?}",
        session.state().log
    );
    let snapshot = menu_closed.semantics.as_ref().expect("语义快照");
    assert!(
        snapshot.node("window/menu").is_none() && snapshot.node("window/menu-a").is_none(),
        "关闭后菜单节点出树"
    );
    assert!(node(snapshot, "window/menu-trigger").accessible);

    // ===== 7) 语义 Invoke 打开 Modal（Dialog）：Dialog 名称/描述/模态/Dismiss、内容焦点与 bounds、背景 inert；
    //          Invoke 确认关闭；再次打开后 Dialog Dismiss（与键盘 Esc 同一路径）关闭 =====
    assert_eq!(
        session
            .dispatch_action(&action("window/open-modal", Action::Invoke))
            .expect("Invoke 打开对话框"),
        ActionOutcome::Handled
    );
    let modal_open = session.capture().expect("对话框打开捕获");
    assert!(session.state().modal_open);
    let modal_rect = modal_open
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == "root/8")
        .map(|overlay| overlay.rect)
        .expect("Modal 宿主浮层矩形 root/8");
    let snapshot = modal_open.semantics.as_ref().expect("语义快照");
    let dialog = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::Dialog)
        .expect("Dialog 节点");
    assert_eq!(dialog.name.as_deref(), Some("删除文件？"));
    assert_eq!(dialog.description.as_deref(), Some("不可恢复"));
    assert!(dialog.states.modal);
    assert_eq!(dialog.actions, vec![Action::Dismiss]);
    assert_eq!(
        snapshot.modal().map(NodeId::as_str),
        Some(dialog.id.as_str())
    );
    assert_eq!(
        dialog.bounds,
        Some(PixelBounds::new(
            modal_rect.origin.x,
            modal_rect.origin.y,
            modal_rect.size.width,
            modal_rect.size.height,
        )),
        "Dialog bounds 取宿主浮层表面矩形"
    );
    assert!(node(snapshot, "window/modal-ok").accessible);
    assert_eq!(
        snapshot.focus().map(NodeId::as_str),
        Some("window/modal-ok"),
        "模态初始焦点在内容首个可交互项"
    );
    assert!(!node(snapshot, "window/save").accessible, "模态背景不可达");
    assert!(!node(snapshot, "window/modal-ok").states.disabled);
    let saved_before = session.state().saved;
    assert_eq!(
        session
            .dispatch_action(&action("window/save", Action::Invoke))
            .expect("后台 Invoke"),
        ActionOutcome::Rejected,
        "模态背景语义动作被拒"
    );
    assert_eq!(session.state().saved, saved_before, "拒绝不产生消息");
    assert_eq!(
        session
            .dispatch_action(&action("window/modal-ok", Action::Invoke))
            .expect("Invoke 确认"),
        ActionOutcome::Handled
    );
    let closed_by_ok = session.capture().expect("确认后捕获");
    assert!(!session.state().modal_open);
    assert!(
        session.state().log.contains(&"modal-ok".to_owned()),
        "确认消息：{:?}",
        session.state().log
    );
    let snapshot = closed_by_ok.semantics.as_ref().expect("语义快照");
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.role == Role::Dialog),
        "关闭后 Dialog 出树"
    );
    assert!(
        node(snapshot, "window/save").accessible,
        "关闭后背景恢复可达"
    );
    assert_eq!(
        session
            .dispatch_action(&action("window/open-modal", Action::Invoke))
            .expect("再次打开对话框"),
        ActionOutcome::Handled
    );
    let reopened = session.capture().expect("再次打开捕获");
    let dialog_id = reopened
        .semantics
        .as_ref()
        .expect("语义快照")
        .nodes()
        .iter()
        .find(|node| node.role == Role::Dialog)
        .expect("Dialog 节点")
        .id
        .clone();
    assert_eq!(
        session
            .dispatch_action(&action(dialog_id.as_str(), Action::Dismiss))
            .expect("Dialog Dismiss"),
        ActionOutcome::Handled
    );
    let dismissed = session.capture().expect("Dismiss 后捕获");
    assert!(!session.state().modal_open);
    assert!(
        session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("modal-dismiss:")),
        "Dialog Dismiss 产生关闭消息：{:?}",
        session.state().log
    );
    assert!(
        !dismissed
            .semantics
            .as_ref()
            .expect("语义快照")
            .nodes()
            .iter()
            .any(|node| node.role == Role::Dialog),
        "Dismiss 后 Dialog 出树"
    );

    // ===== 8) Toast：Invoke 保存 → 成功 Toast live 公告 + 动作/关闭按钮；Invoke 动作按钮 → 动作消息；
    //          Invoke 出错 → Assertive 危险 Toast；语义快照确定性 =====
    assert_eq!(
        session
            .dispatch_action(&action("window/save", Action::Invoke))
            .expect("Invoke 保存"),
        ActionOutcome::Handled
    );
    let _ = session.capture().expect("保存后首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("成功 Toast 进场");
    let saved_capture = session.capture().expect("成功 Toast 捕获");
    assert_eq!(session.state().saved, 1, "保存按钮激活一次");
    let snapshot = saved_capture.semantics.as_ref().expect("语义快照");
    let saved = by_name(snapshot, "已保存");
    assert_eq!(saved.role, Role::Text);
    assert_eq!(saved.states.live, Live::Polite, "成功 Toast 公告为 Polite");
    let undo = by_name(snapshot, "撤销");
    assert_eq!(undo.role, Role::Button);
    assert_eq!(undo.actions, vec![Action::Invoke, Action::Focus]);
    assert!(undo.bounds.is_some(), "Toast 动作按钮有命中 bounds");
    let close = by_name(snapshot, "关闭通知");
    assert_eq!(close.role, Role::Button);
    assert!(close.bounds.is_some(), "Toast 关闭按钮有命中 bounds");
    let undo_id = undo.id.clone();
    assert_eq!(
        session
            .dispatch_action(&ActionRequest::new(undo_id, Action::Invoke))
            .expect("Invoke Toast 动作"),
        ActionOutcome::Handled
    );
    let _ = session.capture().expect("Toast 动作后捕获");
    assert!(
        session.state().log.contains(&"toast-action".to_owned()),
        "Toast 动作消息送达：{:?}",
        session.state().log
    );
    assert_eq!(
        session
            .dispatch_action(&action("window/fail", Action::Invoke))
            .expect("Invoke 出错"),
        ActionOutcome::Handled
    );
    let _ = session.capture().expect("失败 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("危险 Toast 进场");
    let failed_capture = session.capture().expect("危险 Toast 捕获");
    let snapshot = failed_capture.semantics.as_ref().expect("语义快照");
    let failed = by_name(snapshot, "保存失败");
    assert_eq!(failed.role, Role::Text);
    assert_eq!(
        failed.states.live,
        Live::Assertive,
        "危险 Toast 公告为 Assertive"
    );
    let again = session.capture().expect("再次捕获");
    assert_eq!(
        failed_capture
            .semantics
            .as_ref()
            .map(Snapshot::to_json_string),
        again.semantics.as_ref().map(Snapshot::to_json_string),
        "语义快照必须确定性"
    );
}
