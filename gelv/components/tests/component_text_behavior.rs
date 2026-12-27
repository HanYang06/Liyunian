//! 批 2 文本输入组件真实窗口行为测试（`TextField`/`TextArea` + 文本输入运行时 + 语义树）：
//! 标签点击聚焦、键入/退格/粘贴（系统剪贴板）/清除按钮（一次 on_change、撤销历史）、单行 Enter 提交、
//! 多行 Enter 换行与主修饰键+Enter 显式提交、on_focus/on_blur 至多一次、只读可聚焦可选择/复制不可改、
//! 禁用不聚焦不编辑不产生事件且不显示错误、placeholder 占位与输入后消失、leading/trailing 图标真实绘制、
//! `show_label(false)` 与 required 语义/可访问名称来源、错误/说明关系与 invalid/live 语义、TextAreaHeight
//! 真实像素高度（固定行数与 AutoGrow 最大行数）。一个测试二进制只启动一次 GPUI 应用：所有场景在同一
//! `ViewSession` 内顺序执行。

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

use std::sync::Arc;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Box, ControlSize, Element, IconName, SizeRule, TextArea, TextAreaHeight, TextField, VStack,
    tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{Action, NodeSnapshot, PixelBounds, Role, Snapshot};
use gelv_ui::testing::{CapturedImage, InputScript, ViewSession};
use gelv_ui::{ManualClock, MessageSender, TextInputState, Theme, UiScale};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    ToChange,
    ToSubmit,
    ToFocus,
    ToBlur,
    SubjectChange,
    RoChange,
    RoFocus,
    RoBlur,
    DisChange,
    DisFocus,
    DisBlur,
    BodyChange,
    BodySubmit,
    BodyFocus,
    BodyBlur,
    NoteChange,
    NoteSet(String),
}

#[derive(Clone)]
struct AppState {
    to: TextInputState,
    subject: TextInputState,
    ro: TextInputState,
    dis: TextInputState,
    body: TextInputState,
    note: TextInputState,
    log: Vec<&'static str>,
}

impl AppState {
    fn new() -> Self {
        let subject = TextInputState::single_line();
        subject.set_text("主题");
        let ro = TextInputState::single_line();
        ro.set_text("只读内容");
        let dis = TextInputState::single_line();
        dis.set_text("禁用内容");
        let note = TextInputState::multiline();
        note.set_text("备注");
        Self {
            to: TextInputState::single_line(),
            subject,
            ro,
            dis,
            body: TextInputState::multiline(),
            note,
            log: Vec::new(),
        }
    }

    fn count(&self, entry: &str) -> usize {
        self.log.iter().filter(|item| **item == entry).count()
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::ToChange => state.log.push("to-change"),
        Msg::ToSubmit => state.log.push("to-submit"),
        Msg::ToFocus => state.log.push("to-focus"),
        Msg::ToBlur => state.log.push("to-blur"),
        Msg::SubjectChange => state.log.push("subject-change"),
        Msg::RoChange => state.log.push("ro-change"),
        Msg::RoFocus => state.log.push("ro-focus"),
        Msg::RoBlur => state.log.push("ro-blur"),
        Msg::DisChange => state.log.push("dis-change"),
        Msg::DisFocus => state.log.push("dis-focus"),
        Msg::DisBlur => state.log.push("dis-blur"),
        Msg::BodyChange => state.log.push("body-change"),
        Msg::BodySubmit => state.log.push("body-submit"),
        Msg::BodyFocus => state.log.push("body-focus"),
        Msg::BodyBlur => state.log.push("body-blur"),
        Msg::NoteChange => state.log.push("note-change"),
        Msg::NoteSet(text) => {
            state.note.set_text(&text);
            state.log.push("note-set");
        }
    }
}

fn spacer() -> Element<Msg> {
    Box::new()
        .height(SizeRule::fixed(tokens::SPACE_4))
        .width(SizeRule::fixed(tokens::SPACE_4))
        .into()
}

/// 主场景：6 个字段（收件人 TextField / 主题隐藏标签+错误 / 只读 / 禁用+抑制错误 / 正文 rows(3) / 备注 auto_grow(2,4)）。
fn view(state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .gap(tokens::SPACE_4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(spacer())
        .child(
            TextField::new("收件人", state.to.clone())
                .description("用于接收通知")
                .placeholder("请输入收件人")
                .required(true)
                .clearable(true)
                .leading_icon(IconName::Search)
                .trailing_icon(IconName::ChevronDown)
                .size(ControlSize::Md)
                .on_change(Msg::ToChange)
                .on_submit(Msg::ToSubmit)
                .on_focus(Msg::ToFocus)
                .on_blur(Msg::ToBlur),
        )
        .child(
            TextField::new("主题", state.subject.clone())
                .show_label(false)
                .description("错误存在时取代说明")
                .error(Some("主题不能为空".to_owned()))
                .on_change(Msg::SubjectChange),
        )
        .child(
            TextField::new("只读", state.ro.clone())
                .read_only(true)
                .on_change(Msg::RoChange)
                .on_focus(Msg::RoFocus)
                .on_blur(Msg::RoBlur),
        )
        .child(
            TextField::new("禁用", state.dis.clone())
                .disabled(true)
                .description("禁用说明仍显示")
                .error(Some("禁用时不应显示".to_owned()))
                .on_change(Msg::DisChange)
                .on_focus(Msg::DisFocus)
                .on_blur(Msg::DisBlur),
        )
        .child(
            TextArea::new("正文", state.body.clone())
                .description("正文说明")
                .height(TextAreaHeight::rows(3))
                .on_change(Msg::BodyChange)
                .on_submit(Msg::BodySubmit)
                .on_focus(Msg::BodyFocus)
                .on_blur(Msg::BodyBlur),
        )
        .child(
            TextArea::new("备注", state.note.clone())
                .show_label(false)
                .height(TextAreaHeight::auto_grow(2, 4))
                .on_change(Msg::NoteChange),
        )
        .into()
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let x = x.round().max(0.0) as u32;
    let y = y.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

/// 当前语义快照（每次捕获都先等待运行时空闲/重建完成）。
fn snapshot_of(session: &mut ViewSession<AppState, Msg>) -> Snapshot {
    session
        .capture()
        .expect("捕获")
        .semantics
        .expect("运行时语义快照")
}

/// 按角色 + 可访问名称找语义节点（名称来自显式 `name` 或 `labelled_by` 标签文本）。
fn by_name<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "缺少 {role:?} 节点「{name}」；现有：{:?}",
                snapshot
                    .nodes()
                    .iter()
                    .map(|node| (node.role, node.name.clone()))
                    .collect::<Vec<_>>()
            )
        })
}

fn node_by_id<'a>(snapshot: &'a Snapshot, id: &str) -> &'a NodeSnapshot {
    snapshot.node(id).unwrap_or_else(|| panic!("缺少节点 {id}"))
}

fn bounds_of(node: &NodeSnapshot) -> PixelBounds {
    node.bounds
        .unwrap_or_else(|| panic!("节点 {:?} 没有 bounds", node.name))
}

fn center(bounds: PixelBounds) -> (f64, f64) {
    (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    )
}

/// 矩形区域内与背景色不同的像素数（图标/占位文字真实绘制的像素探针）。
fn non_bg_pixels(image: &CapturedImage, rect: PixelBounds, bg: [u8; 3]) -> usize {
    let mut count = 0;
    let x0 = rect.x.round().max(0.0) as u32;
    let y0 = rect.y.round().max(0.0) as u32;
    let x1 = (rect.x + rect.width).round() as u32;
    let y1 = (rect.y + rect.height).round() as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            if pixel(image, f64::from(x), f64::from(y)) != bg {
                count += 1;
            }
        }
    }
    count
}

/// 两幅图在给定矩形内是否有任何像素不同。
fn region_differs(left: &CapturedImage, right: &CapturedImage, rect: PixelBounds) -> bool {
    let x0 = rect.x.round().max(0.0) as u32;
    let y0 = rect.y.round().max(0.0) as u32;
    let x1 = (rect.x + rect.width).round() as u32;
    let y1 = (rect.y + rect.height).round() as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            if pixel(left, f64::from(x), f64::from(y)) != pixel(right, f64::from(x), f64::from(y)) {
                return true;
            }
        }
    }
    false
}

const BLANK: (f64, f64) = (1200.0, 700.0);

fn park_pointer(session: &mut ViewSession<AppState, Msg>) -> CapturedImage {
    run(session, InputScript::new().move_to(BLANK.0, BLANK.1));
    session.capture().expect("空白指针捕获").image
}

#[test]
fn text_field_and_text_area_behave_over_real_window_semantics_input_and_pixels() {
    let host_theme = theme();
    let line_height = gelv_ui::typography::resolve_text_style(
        &host_theme,
        gelv_ui::TextRole::Body,
        gelv_ui::TextTone::Primary,
    )
    .line_height;
    let bg_surface = rgb(&host_theme, tokens::BG_SURFACE);
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState::new(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) 初始语义树：角色/名称/关系/状态/值/行数高度 ===== =>
    let initial = session.capture().expect("初始捕获");
    let geometry = initial.geometry.clone();
    let snapshot = initial.semantics.clone().expect("语义快照");
    assert!(session.state().log.is_empty());
    // 收件人：单行 TextInput，name 来自标签，required，label/description 关系，动作 SetValue+Focus，值空。
    let to = by_name(&snapshot, Role::TextInput, "收件人");
    assert_eq!(to.value.as_deref(), Some(""));
    assert_eq!(to.actions, vec![Action::SetValue, Action::Focus]);
    assert!(
        to.states.required && !to.states.invalid && !to.states.read_only && !to.states.disabled
    );
    let label = node_by_id(
        &snapshot,
        to.labelled_by.as_ref().expect("labelled_by").as_str(),
    );
    assert_eq!(label.name.as_deref(), Some("收件人"));
    assert_eq!(label.role, Role::Text);
    let description = node_by_id(&snapshot, to.described_by[0].as_str());
    assert_eq!(description.name.as_deref(), Some("用于接收通知"));
    let to_bounds = bounds_of(to);
    assert!(
        to_bounds.height > 0.0 && to_bounds.height < line_height * 1.5,
        "单行输入叶高约一行：{}",
        to_bounds.height
    );
    // 标签与输入同属字段语义作用域；输入名称与标签文本一致（可访问名称来源）。
    assert!(
        to.id
            .as_str()
            .starts_with(label.id.as_str().rsplit_once('/').expect("作用域").0)
    );
    // 空文本时清除按钮不显示（有文本后出现，见 §3）。
    assert!(
        snapshot
            .nodes()
            .iter()
            .all(|node| !(node.role == Role::Button && node.name.as_deref() == Some("清除输入"))),
        "空文本不显示清除按钮"
    );
    // 主题：show_label(false) 隐藏可见标签，但名称/错误关系保留；错误节点 live=polite 且取代说明。
    let subject = by_name(&snapshot, Role::TextInput, "主题");
    assert!(subject.states.invalid && !subject.states.required);
    assert_eq!(subject.value.as_deref(), Some("主题"));
    let subject_error = node_by_id(
        &snapshot,
        subject
            .error_message
            .as_ref()
            .expect("error_message")
            .as_str(),
    );
    assert_eq!(subject_error.name.as_deref(), Some("主题不能为空"));
    assert_eq!(subject_error.states.live, gelv_ui::semantics::Live::Polite);
    assert!(
        subject.described_by.is_empty(),
        "错误存在时说明被取代，不再作为描述关系"
    );
    assert!(
        snapshot
            .nodes()
            .iter()
            .all(|node| !(matches!(node.role, Role::Text | Role::Heading)
                && node.name.as_deref() == Some("主题"))),
        "show_label(false) 不产生可见标签文本节点"
    );
    assert!(bounds_of(subject).height > 0.0);
    assert!(
        snapshot
            .nodes()
            .iter()
            .all(|node| node.name.as_deref() != Some("错误存在时取代说明")),
        "错误取代说明"
    );
    // 只读：read_only 状态；给出 SetValue 动作但语义派发层拒绝（见 UIA 测试与 CPU 用例）。
    let ro = by_name(&snapshot, Role::TextInput, "只读");
    assert!(ro.states.read_only && !ro.states.disabled && !ro.states.invalid);
    assert_eq!(ro.value.as_deref(), Some("只读内容"));
    // 禁用：disabled，不呈现 invalid（错误被抑制），不挂错误关系；说明仍作为描述。
    let dis = by_name(&snapshot, Role::TextInput, "禁用");
    assert!(dis.states.disabled && !dis.states.invalid);
    assert_eq!(dis.value.as_deref(), Some("禁用内容"));
    assert!(dis.error_message.is_none(), "禁用不暴露错误关系");
    let dis_description = node_by_id(&snapshot, dis.described_by[0].as_str());
    assert_eq!(dis_description.name.as_deref(), Some("禁用说明仍显示"));
    assert!(
        snapshot
            .nodes()
            .iter()
            .all(|node| node.name.as_deref() != Some("禁用时不应显示")),
        "禁用时错误文本不进入语义树"
    );
    // 正文（TextArea rows(3)）：多行角色，名称来自可见标签，说明关系；叶高 = 3×type.body 行高。
    let body = by_name(&snapshot, Role::MultilineTextInput, "正文");
    assert_eq!(body.actions, vec![Action::SetValue, Action::Focus]);
    assert_eq!(body.value.as_deref(), Some(""));
    let body_label = node_by_id(
        &snapshot,
        body.labelled_by.as_ref().expect("labelled_by").as_str(),
    );
    assert_eq!(body_label.name.as_deref(), Some("正文"));
    let body_description = node_by_id(&snapshot, body.described_by[0].as_str());
    assert_eq!(body_description.name.as_deref(), Some("正文说明"));
    let body_bounds = bounds_of(body);
    assert!(
        (body_bounds.height - 3.0 * line_height).abs() < 1.0,
        "TextArea rows(3) 输入叶高 = 3×行高（{}），实际 {}",
        3.0 * line_height,
        body_bounds.height
    );
    // 备注（show_label(false) + auto_grow(2,4)，内容 1 行）：名称保留；高度按最小 2 行；控件外框 = 叶高 + 上下 padding。
    let note = by_name(&snapshot, Role::MultilineTextInput, "备注");
    assert_eq!(note.value.as_deref(), Some("备注"));
    assert!(
        note.labelled_by.is_none(),
        "隐藏标签不指向不存在的 label 节点"
    );
    let note_bounds = bounds_of(note);
    assert!(
        (note_bounds.height - 2.0 * line_height).abs() < 1.0,
        "AutoGrow(2,4) 单行内容按最小 2 行：{}",
        note_bounds.height
    );
    // 几何：正文外框 /5/1 高 = 3 行叶高 + 上下 space.2（4+4=8）+ 上下边框 border.1（1+1=2）；输入叶路径 /5/1/0。
    let body_control = geometry.node("/5/1").expect("正文控件外框几何").border_box;
    assert!(
        (body_control.size.height - (3.0 * line_height + 10.0)).abs() < 1.0,
        "正文外框高 = 3×行高 + 上下 padding/边框：{}",
        body_control.size.height
    );
    let note_control = geometry.node("/6/0").expect("备注控件外框几何").border_box;
    assert!(
        (note_control.size.height - (2.0 * line_height + 10.0)).abs() < 1.0,
        "备注外框高 = 2×行高 + 上下 padding/边框：{}",
        note_control.size.height
    );
    // leading/trailing 图标真实绘制：控件行子项 /1/0（搜索）与 /1/2（下箭头），空文本时无清除按钮。
    let leading = geometry
        .node("/1/1/0")
        .expect("leading 图标槽几何")
        .border_box;
    let trailing = geometry
        .node("/1/1/2")
        .expect("trailing 图标槽几何")
        .border_box;
    assert!(leading.size.width > 0.0 && leading.size.height > 0.0);
    assert!(trailing.size.width > 0.0 && trailing.size.height > 0.0);
    let clear_parked = park_pointer(&mut session);
    let leading_pixels = non_bg_pixels(
        &clear_parked,
        PixelBounds::new(
            leading.origin.x,
            leading.origin.y,
            leading.size.width,
            leading.size.height,
        ),
        bg_surface,
    );
    let trailing_pixels = non_bg_pixels(
        &clear_parked,
        PixelBounds::new(
            trailing.origin.x,
            trailing.origin.y,
            trailing.size.width,
            trailing.size.height,
        ),
        bg_surface,
    );
    assert!(
        leading_pixels > 0,
        "leading 图标真实绘制（非背景像素 {leading_pixels}）"
    );
    assert!(
        trailing_pixels > 0,
        "trailing 图标真实绘制（非背景像素 {trailing_pixels}）"
    );
    // placeholder：空文本未聚焦时输入区有占位文字像素。
    let placeholder_pixels = non_bg_pixels(&clear_parked, to_bounds, bg_surface);
    assert!(placeholder_pixels > 0, "空输入显示 placeholder 占位文字");

    // ===== 2) 标签点击聚焦控件（无角色 Pressable + focus_text_input；不进入 Tab/语义/消息） ===== =>
    let label_bounds = bounds_of(node_by_id(
        &snapshot,
        to.labelled_by.as_ref().expect("labelled_by").as_str(),
    ));
    let (lx, ly) = center(label_bounds);
    run(&mut session, InputScript::new().click(lx, ly));
    assert_eq!(
        session.state().log,
        vec!["to-focus"],
        "标签点击只聚焦文本输入并发一次 on_focus"
    );
    let after_label = snapshot_of(&mut session);
    assert!(
        by_name(&after_label, Role::TextInput, "收件人")
            .states
            .focused
    );
    assert!(
        after_label
            .nodes()
            .iter()
            .all(|node| node.role != Role::Button || node.name.as_deref() != Some("收件人标签"))
    );
    // 再次点击标签（已聚焦）：不重复 on_focus。
    run(&mut session, InputScript::new().click(lx, ly));
    assert_eq!(
        session.state().count("to-focus"),
        1,
        "重复点击标签不重复 on_focus"
    );

    // ===== 3) 键入/退格/粘贴（系统剪贴板）/占位消失 ===== =>
    let change_before = session.state().count("to-change");
    run(&mut session, InputScript::new().key("a").key("b").key("c"));
    assert_eq!(
        session.state().to.text(),
        "abc",
        "键入进入绑定的 TextInputState"
    );
    assert_eq!(
        session.state().count("to-change"),
        change_before + 3,
        "每次已提交文本变化一次 on_change"
    );
    run(&mut session, InputScript::new().key("backspace"));
    assert_eq!(session.state().to.text(), "ab");
    assert_eq!(session.state().count("to-change"), change_before + 4);
    run(
        &mut session,
        InputScript::new()
            .key("ctrl-a")
            .key("ctrl-c")
            .key("end")
            .key("ctrl-v"),
    );
    assert_eq!(
        session.state().to.text(),
        "abab",
        "粘贴多字符（系统剪贴板往返）"
    );
    assert_eq!(
        session.state().count("to-change"),
        change_before + 5,
        "一次粘贴只发一次 on_change"
    );
    let typed = park_pointer(&mut session);
    assert!(
        region_differs(&clear_parked, &typed, to_bounds),
        "输入后画面与占位文字不同（占位消失）"
    );
    let typed_pixels = non_bg_pixels(&typed, to_bounds, bg_surface);
    assert!(typed_pixels > 0, "输入后文本/光标可见");
    // 非空文本出现清除按钮（Role::Button 名称「清除输入」）。
    let with_clear = snapshot_of(&mut session);
    let clear = by_name(&with_clear, Role::Button, "清除输入");
    let clear_center = center(bounds_of(clear));
    let clear_before = session.state().count("to-change");
    run(
        &mut session,
        InputScript::new().click(clear_center.0, clear_center.1),
    );
    assert_eq!(session.state().to.text(), "", "清除按钮清空绑定文本");
    assert_eq!(
        session.state().count("to-change"),
        clear_before + 1,
        "清除只发一次 on_change（TextInput 自身不重复）"
    );
    // 撤销历史：清除走 replace_text_with_history；重新点击输入聚焦后 Ctrl+Z 恢复清除前文本。
    let (tx, ty) = center(bounds_of(by_name(
        &snapshot_of(&mut session),
        Role::TextInput,
        "收件人",
    )));
    run(&mut session, InputScript::new().click(tx, ty));
    assert_eq!(
        session.state().count("to-focus"),
        2,
        "点击输入聚焦（标签后再次进入）"
    );
    let undo_before = session.state().count("to-change");
    run(&mut session, InputScript::new().key("ctrl-z"));
    assert_eq!(session.state().to.text(), "abab", "清除后可撤销恢复");
    assert_eq!(
        session.state().count("to-change"),
        undo_before + 1,
        "撤销恢复发一次 on_change"
    );

    // ===== 4) 单行 Enter 提交（不插入换行；提交不改文本） ===== =>
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(session.state().to.text(), "abab", "单行 Enter 不插入换行");
    assert_eq!(
        session.state().count("to-submit"),
        1,
        "单行 Enter 触发一次 on_submit"
    );
    assert_eq!(
        session.state().count("to-change"),
        undo_before + 1,
        "提交不改文本不发 on_change"
    );
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(
        session.state().count("to-submit"),
        2,
        "每次 Enter 各一次 on_submit"
    );

    // ===== 5) 只读：可聚焦、可选择/复制，不改文本不发 on_change ===== =>
    let ro_snap = snapshot_of(&mut session);
    let ro_bounds = bounds_of(by_name(&ro_snap, Role::TextInput, "只读"));
    let (rx, ry) = center(ro_bounds);
    let to_blur_before = session.state().count("to-blur");
    run(&mut session, InputScript::new().click(rx, ry));
    assert_eq!(
        session.state().count("ro-focus"),
        1,
        "只读可聚焦并发 on_focus"
    );
    assert_eq!(
        session.state().count("to-blur"),
        to_blur_before + 1,
        "焦点离开收件人各发一次 on_blur（此前清除按钮点击已发一次）"
    );
    run(&mut session, InputScript::new().key("x").key("backspace"));
    assert_eq!(session.state().ro.text(), "只读内容", "只读拒绝键入与退格");
    assert_eq!(session.state().count("ro-change"), 0, "只读不发 on_change");
    // 只读允许全选/复制（系统剪贴板）；粘贴被拒绝。
    run(
        &mut session,
        InputScript::new().key("ctrl-a").key("ctrl-c").key("ctrl-v"),
    );
    assert_eq!(session.state().ro.text(), "只读内容", "只读拒绝粘贴");
    assert_eq!(session.state().count("ro-change"), 0);

    // ===== 6) 禁用：不聚焦、不编辑、不产生事件 ===== =>
    let dis_before = session.state().dis.text();
    let log_before = session.state().log.clone();
    let dis_snap = snapshot_of(&mut session);
    let dis_bounds = bounds_of(by_name(&dis_snap, Role::TextInput, "禁用"));
    let (dx, dy) = center(dis_bounds);
    run(
        &mut session,
        InputScript::new().click(dx, dy).key("x").key("backspace"),
    );
    assert_eq!(session.state().dis.text(), dis_before, "禁用不接受编辑");
    assert_eq!(session.state().log, log_before, "禁用不聚焦不发消息");

    // ===== 7) 多行 TextArea：Enter 换行、Ctrl+Enter 提交、焦点事件至多一次、AutoGrow 到最大行 ===== =>
    let body_snap = snapshot_of(&mut session);
    let body_bounds = bounds_of(by_name(&body_snap, Role::MultilineTextInput, "正文"));
    let (bx, by) = center(body_bounds);
    run(&mut session, InputScript::new().click(bx, by));
    assert_eq!(
        session.state().count("body-focus"),
        1,
        "点击正文聚焦一次 on_focus"
    );
    assert_eq!(
        session.state().count("ro-blur"),
        1,
        "焦点离开只读发一次 on_blur"
    );
    run(&mut session, InputScript::new().click(bx, by));
    assert_eq!(
        session.state().count("body-focus"),
        1,
        "重复点击同一输入不重复 on_focus"
    );
    run(&mut session, InputScript::new().key("a").key("enter"));
    assert_eq!(session.state().body.text(), "a\n", "多行 Enter 插入换行");
    assert_eq!(
        session.state().count("body-change"),
        2,
        "键入与换行各一次 on_change"
    );
    assert_eq!(
        session.state().count("body-submit"),
        0,
        "多行普通 Enter 不提交"
    );
    run(&mut session, InputScript::new().key("ctrl-enter"));
    assert_eq!(session.state().body.text(), "a\n", "Ctrl+Enter 不插入换行");
    assert_eq!(
        session.state().count("body-submit"),
        1,
        "多行主修饰键+Enter 提交一次 on_submit"
    );
    assert_eq!(
        session.state().count("body-change"),
        2,
        "提交不改文本不发 on_change"
    );
    // 焦点离开正文（点击收件人）：正文 on_blur 一次；回到正文再聚焦一次（共两次）。
    let (tx, ty) = center(bounds_of(by_name(
        &snapshot_of(&mut session),
        Role::TextInput,
        "收件人",
    )));
    run(&mut session, InputScript::new().click(tx, ty));
    assert_eq!(
        session.state().count("body-blur"),
        1,
        "离开正文发一次 on_blur"
    );
    let (bx, by) = center(bounds_of(by_name(
        &snapshot_of(&mut session),
        Role::MultilineTextInput,
        "正文",
    )));
    run(&mut session, InputScript::new().click(bx, by));
    assert_eq!(
        session.state().count("body-focus"),
        2,
        "回到正文再发一次 on_focus"
    );
    // AutoGrow：备注写入 5 行 → 高度夹到最大 4 行；固定 3 行正文输入多行仍为 3 行高（超出裁剪）。
    session
        .sender()
        .send(Msg::NoteSet("一\n二\n三\n四\n五".to_owned()));
    let grown = session.capture().expect("写入多行后捕获");
    let grown_snapshot = grown.semantics.clone().expect("语义快照");
    let grown_note = by_name(&grown_snapshot, Role::MultilineTextInput, "备注");
    let grown_bounds = bounds_of(grown_note);
    assert!(
        (grown_bounds.height - 4.0 * line_height).abs() < 1.0,
        "AutoGrow(2,4) 5 行内容夹到最大 4 行：{}",
        grown_bounds.height
    );
    let grown_control = grown
        .geometry
        .node("/6/0")
        .expect("备注控件外框")
        .border_box;
    assert!(
        (grown_control.size.height - (4.0 * line_height + 10.0)).abs() < 1.0,
        "备注外框随 AutoGrow 增长到 4 行 + 上下 padding/边框：{}",
        grown_control.size.height
    );
    let body_after = by_name(&grown_snapshot, Role::MultilineTextInput, "正文");
    assert!(
        (bounds_of(body_after).height - 3.0 * line_height).abs() < 1.0,
        "固定 3 行正文高度不随内容增长"
    );
    // 正文内容仍是 "a\n"（NoteSet 只改备注句柄），备注 5 行全部写入。
    assert_eq!(session.state().body.text(), "a\n");
    assert_eq!(session.state().note.text(), "一\n二\n三\n四\n五");
    drop(session);
}
