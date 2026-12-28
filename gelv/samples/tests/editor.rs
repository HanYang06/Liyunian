//! 大文本与中文编辑样例真实窗口测试（`ViewSession` + 运行时文本输入/滚动/语义）：
//! 初始语义与 TextAreaHeight 像素高度（AutoGrow 6..14 行、只读 12 行、禁用 3 行）、标签点击聚焦、
//! 键入/多字符中文提交（`dispatch_keystroke` 多字符经 `EntityInputHandler::replace_text_in_range` → `ImeEvent::Commit`
//! → `apply_ime` 路径，在 `state` 上提交一次 `on_change` 与一次已提交文本变化）、选区/系统剪贴板复制粘贴/撤销、
//! Enter 换行与 Ctrl+Enter 提交、只读预览（可聚焦/选择/复制不改文本）、禁用草稿（不聚焦不编辑不产生事件）、
//! 错误校验（空正文必填、超上限、错误关系/invalid/live、错误出现与修正后字段高度稳定）、清空/载入长文、
//! 外层 ScrollArea 滚轮滚动与焦点滚入（标题 → Tab 经过按钮到屏外只读预览时最小必要下滚）。
//! 真实微软拼音的组字/候选窗口/取消/失焦人工门禁未做，见 `gelv/ui/README` §17 与 `docs/notes/2026-12-27/2026-12-27-sample-editor.md`。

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

use gelv_samples::samples::editor::{
    EDITOR_INITIAL_TEXT, EDITOR_LONG_TEXT, EDITOR_NOTE_TEXT, EditorMsg, EditorState,
    MAX_EDITOR_CHARS, update, view,
};
use gelv_theme::ThemeProfile;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{Action, Live, NodeSnapshot, PixelBounds, Role, Snapshot};
use gelv_ui::testing::{InputScript, ViewSession};
use gelv_ui::{ManualClock, TextRole, TextTone, Theme, UiScale};

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn run(session: &mut ViewSession<EditorState, EditorMsg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

fn snapshot_of(session: &mut ViewSession<EditorState, EditorMsg>) -> Snapshot {
    session
        .capture()
        .expect("捕获")
        .semantics
        .expect("运行时语义快照")
}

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

fn text_containing<'a>(snapshot: &'a Snapshot, needle: &str) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| {
            node.role == Role::Text
                && node
                    .name
                    .as_deref()
                    .is_some_and(|name| name.contains(needle))
        })
        .unwrap_or_else(|| panic!("缺少包含「{needle}」的文本节点"))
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

fn click_node(session: &mut ViewSession<EditorState, EditorMsg>, bounds: PixelBounds) {
    let (x, y) = center(bounds);
    run(session, InputScript::new().click(x, y));
}

#[test]
fn editor_sample_long_chinese_ime_scroll_validation_and_readonly_over_real_window() {
    let host_theme = theme();
    let line_height =
        gelv_ui::typography::resolve_text_style(&host_theme, TextRole::Body, TextTone::Primary)
            .line_height;
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        EditorState::new(),
        view,
        update,
    )
    .expect("编辑器样例 ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) 初始语义树与 TextAreaHeight 像素高度 ===== =>
    let initial = session.capture().expect("初始捕获");
    let geometry = initial.geometry.clone();
    let snapshot = initial.semantics.clone().expect("语义快照");
    assert!(session.state().log.is_empty());
    let title = by_name(&snapshot, Role::TextInput, "标题");
    assert_eq!(title.value.as_deref(), Some("秋日手记"));
    assert!(
        title.states.required
            && !title.states.invalid
            && !title.states.read_only
            && !title.states.disabled
    );
    assert_eq!(title.actions, vec![Action::SetValue, Action::Focus]);
    let title_label = node_by_id(
        &snapshot,
        title
            .labelled_by
            .as_ref()
            .expect("标题 labelled_by")
            .as_str(),
    );
    assert_eq!(title_label.name.as_deref(), Some("标题"));
    let body = by_name(&snapshot, Role::MultilineTextInput, "正文");
    assert_eq!(body.value.as_deref(), Some(EDITOR_INITIAL_TEXT));
    assert!(body.states.required && !body.states.invalid);
    assert_eq!(body.actions, vec![Action::SetValue, Action::Focus]);
    let body_label = node_by_id(
        &snapshot,
        body.labelled_by
            .as_ref()
            .expect("正文 labelled_by")
            .as_str(),
    );
    assert_eq!(body_label.name.as_deref(), Some("正文"));
    let body_description = node_by_id(&snapshot, body.described_by[0].as_str());
    assert_eq!(
        body_description.name.as_deref(),
        Some("支持中文与多行；Enter 换行，Ctrl+Enter 提交。")
    );
    let body_bounds = bounds_of(body);
    assert!(
        (body_bounds.height - 6.0 * line_height).abs() < 1.0,
        "正文 AutoGrow(6,14) 初始内容不足 6 行按最小 6 行叶高（{}）：实际 {}",
        6.0 * line_height,
        body_bounds.height,
    );
    // 预览（只读 12 行）、禁用草稿（3 行）：只读/禁用语义与关系。
    let preview = by_name(&snapshot, Role::MultilineTextInput, "只读预览");
    assert_eq!(preview.value.as_deref(), Some(EDITOR_INITIAL_TEXT));
    assert!(preview.states.read_only && !preview.states.disabled && !preview.states.required);
    let preview_description = node_by_id(&snapshot, preview.described_by[0].as_str());
    assert_eq!(
        preview_description.name.as_deref(),
        Some("只读：可聚焦、选择与复制，不修改文本、不发 on_change。")
    );
    assert!(
        (bounds_of(preview).height - 12.0 * line_height).abs() < 1.0,
        "只读预览固定 12 行叶高：{}",
        bounds_of(preview).height,
    );
    let disabled = by_name(&snapshot, Role::MultilineTextInput, "禁用草稿");
    assert!(disabled.states.disabled && !disabled.states.invalid && !disabled.states.read_only);
    assert!(
        disabled.error_message.is_none(),
        "禁用时错误被抑制，不写错误关系"
    );
    let disabled_description = node_by_id(&snapshot, disabled.described_by[0].as_str());
    assert_eq!(
        disabled_description.name.as_deref(),
        Some("禁用时保留说明，错误不显示。")
    );
    assert!(
        snapshot
            .nodes()
            .iter()
            .all(|node| node.name.as_deref() != Some("禁用时不应显示这条错误")),
        "禁用草稿的错误文本不进入语义树",
    );
    assert!(
        (bounds_of(disabled).height - 3.0 * line_height).abs() < 1.0,
        "禁用草稿固定 3 行叶高：{}",
        bounds_of(disabled).height,
    );
    // 计数/状态文本：计数来自初始长度，状态文本为 polite live region。
    let initial_chars = EDITOR_INITIAL_TEXT.chars().count();
    let initial_lines = EDITOR_INITIAL_TEXT.lines().count();
    let counter = text_containing(
        &snapshot,
        &format!("已输入 {initial_chars} 字 · {initial_lines} 行 · 修改 0 次 · 已提交 0 次"),
    );
    assert!(counter.states.live == Live::Off, "计数是静态文本");
    let status = text_containing(&snapshot, "草稿已就绪");
    assert_eq!(status.states.live, Live::Polite, "状态文本是 polite 公告");
    // 几何（ScrollArea 根 "/" → 内容 VStack "/0"）：正文控件外框 /0/3/1 = 叶高 + 上下 padding/border 10dp；
    // 只读预览 /0/7/1 = 12 行 + 10dp；禁用草稿 /0/8/1 = 3 行 + 10dp。
    let body_control = geometry
        .node("/0/3/1")
        .expect("正文控件外框几何")
        .border_box;
    assert!(
        (body_control.size.height - (6.0 * line_height + 10.0)).abs() < 1.0,
        "正文外框高 = 6×行高 + 上下 padding/border：{}",
        body_control.size.height,
    );
    let preview_control = geometry
        .node("/0/7/1")
        .expect("只读预览控件外框几何")
        .border_box;
    assert!(
        (preview_control.size.height - (12.0 * line_height + 10.0)).abs() < 1.0,
        "只读预览外框高 = 12×行高 + 上下 padding/border：{}",
        preview_control.size.height,
    );
    let disabled_control = geometry
        .node("/0/8/1")
        .expect("禁用草稿控件外框几何")
        .border_box;
    assert!(
        (disabled_control.size.height - (3.0 * line_height + 10.0)).abs() < 1.0,
        "禁用草稿外框高 = 3×行高 + 上下 padding/border：{}",
        disabled_control.size.height,
    );

    // ===== 2) 标签点击聚焦标题输入（不产生 on_change / 日志） ===== =>
    click_node(
        &mut session,
        bounds_of(node_by_id(
            &snapshot,
            title.labelled_by.as_ref().expect("labelled_by").as_str(),
        )),
    );
    let after_label = snapshot_of(&mut session);
    assert!(
        by_name(&after_label, Role::TextInput, "标题")
            .states
            .focused,
        "标签点击把焦点交给标题输入"
    );
    assert!(
        session.state().log.is_empty(),
        "标签点击不产生消息（{:?}）",
        session.state().log
    );
    assert_eq!(session.state().edits, 0);

    // ===== 3) 正文：键入 ASCII、多字符中文提交（IME apply_ime 路径）、预览/计数/状态同步 ===== =>
    click_node(
        &mut session,
        bounds_of(by_name(&after_label, Role::MultilineTextInput, "正文")),
    );
    run(&mut session, InputScript::new().key("ctrl-end"));
    run(&mut session, InputScript::new().key("a"));
    assert_eq!(
        session.state().body.text(),
        format!("{EDITOR_INITIAL_TEXT}a")
    );
    assert_eq!(session.state().edits, 1, "ASCII 单字符键入发一次 on_change");
    // 多字符中文：dispatch_keystroke 的多字符 key 经 GPUI 文本输入回退 → EntityInputHandler::replace_text_in_range
    // → 适配层多字符分支 `ime_replace_event` → ImeEvent::Commit → apply_ime 整体提交（一次事务/一次 on_change）。
    run(&mut session, InputScript::new().key("你好"));
    assert_eq!(
        session.state().body.text(),
        format!("{EDITOR_INITIAL_TEXT}a你好")
    );
    assert_eq!(session.state().edits, 2, "多字符 IME 提交发一次 on_change");
    assert_eq!(session.state().log, vec!["body-change", "body-change"]);
    assert_eq!(
        session.state().preview.text(),
        session.state().body.text(),
        "只读预览随正文同步"
    );
    assert!(session.state().status.starts_with("正在编辑"));
    let snap = snapshot_of(&mut session);
    let preview_after = by_name(&snap, Role::MultilineTextInput, "只读预览");
    assert_eq!(
        preview_after.value.as_deref(),
        Some(session.state().body.text().as_str())
    );
    let edited_chars = session.state().body.text().chars().count();
    let edited_lines = session.state().body.text().lines().count();
    let counter = text_containing(
        &snap,
        &format!("已输入 {edited_chars} 字 · {edited_lines} 行 · 修改 2 次 · 已提交 0 次"),
    );
    assert_eq!(counter.role, Role::Text);
    let status = text_containing(&snap, "正在编辑");
    assert_eq!(
        status.states.live,
        Live::Polite,
        "状态文本在输入后仍为 polite 公告"
    );
    // 输入后正文仍 6 行高（内容未超过最小行数）与预览 8 行不变。
    assert!(
        (bounds_of(by_name(&snap, Role::MultilineTextInput, "正文")).height - 6.0 * line_height)
            .abs()
            < 1.0
    );

    // ===== 4) 选区 / 系统剪贴板复制粘贴 / 撤销 ===== =>
    let before_paste = session.state().body.text();
    run(
        &mut session,
        InputScript::new()
            .key("ctrl-a")
            .key("ctrl-c")
            .key("ctrl-end")
            .key("ctrl-v"),
    );
    let pasted = format!("{before_paste}{before_paste}");
    assert_eq!(
        session.state().body.text(),
        pasted,
        "Ctrl+A/C/End/V 经系统剪贴板把全文粘贴到末尾"
    );
    assert_eq!(session.state().edits, 3, "一次粘贴只发一次 on_change");
    assert_eq!(session.state().preview.text(), pasted);
    run(&mut session, InputScript::new().key("ctrl-z"));
    assert_eq!(
        session.state().body.text(),
        before_paste,
        "Ctrl+Z 撤销粘贴事务"
    );
    assert_eq!(session.state().edits, 4, "撤销恢复发一次 on_change");
    assert_eq!(session.state().preview.text(), before_paste);

    // ===== 5) Enter 换行（不提交）与 Ctrl+Enter 提交（不换行/不改文本） ===== =>
    run(&mut session, InputScript::new().key("enter"));
    let after_newline = format!("{before_paste}\n");
    assert_eq!(
        session.state().body.text(),
        after_newline,
        "多行 Enter 插入换行"
    );
    assert_eq!(session.state().edits, 5);
    assert_eq!(session.state().submitted, 0, "普通 Enter 不提交");
    assert_eq!(session.state().preview.text(), after_newline);
    run(&mut session, InputScript::new().key("ctrl-enter"));
    assert_eq!(
        session.state().body.text(),
        after_newline,
        "Ctrl+Enter 不插入换行"
    );
    assert_eq!(session.state().submitted, 1, "Ctrl+Enter 显式提交一次");
    assert_eq!(session.state().edits, 5, "提交不改文本不发 on_change");
    assert!(
        session.state().status.starts_with("已提交"),
        "状态：{}",
        session.state().status
    );
    assert_eq!(session.state().log.last().copied(), Some("body-submit"));

    // ===== 6) 只读预览：点击可聚焦、选择/复制/键入/粘贴不改文本不发 on_change ===== =>
    // 初始短篇内容在视口内（不可滚动）；长文加载后再验证外层滚动（§9）。
    let snap_scrolled = snapshot_of(&mut session);
    let preview_bounds = bounds_of(by_name(
        &snap_scrolled,
        Role::MultilineTextInput,
        "只读预览",
    ));
    click_node(&mut session, preview_bounds);
    let snap_preview_focus = snapshot_of(&mut session);
    assert!(
        by_name(&snap_preview_focus, Role::MultilineTextInput, "只读预览")
            .states
            .focused,
        "只读预览可聚焦"
    );
    let edits_before_readonly = session.state().edits;
    let log_before_readonly = session.state().log.clone();
    run(
        &mut session,
        InputScript::new()
            .key("x")
            .key("backspace")
            .key("ctrl-a")
            .key("ctrl-c")
            .key("ctrl-v"),
    );
    assert_eq!(
        session.state().preview.text(),
        after_newline,
        "只读拒绝键入/退格/粘贴"
    );
    assert_eq!(
        session.state().edits,
        edits_before_readonly,
        "只读不发 on_change"
    );
    assert_eq!(
        session.state().log,
        log_before_readonly,
        "只读不产生页面消息"
    );

    // ===== 7) 禁用草稿：不聚焦、不编辑、不产生事件 ===== =>
    let disabled_bounds = bounds_of(by_name(
        &snap_preview_focus,
        Role::MultilineTextInput,
        "禁用草稿",
    ));
    let disabled_text = session.state().disabled_note.text();
    let log_before_disabled = session.state().log.clone();
    click_node(&mut session, disabled_bounds);
    run(&mut session, InputScript::new().key("x").key("backspace"));
    assert_eq!(
        session.state().disabled_note.text(),
        disabled_text,
        "禁用不接受编辑"
    );
    assert_eq!(
        session.state().log,
        log_before_disabled,
        "禁用不产生页面消息"
    );
    assert_eq!(session.state().edits, edits_before_readonly);

    // ===== 8) 校验：清空 → 提交报必填；键入后实时清除；超上限错误；字段高度稳定 ===== =>
    run(
        &mut session,
        InputScript::new().scroll(640.0, 400.0, -3000.0),
    );
    assert_eq!(session.state().scroll.offset().y, 0.0, "滚轮回顶");
    let snap_top = snapshot_of(&mut session);
    let clear_bounds = bounds_of(by_name(&snap_top, Role::Button, "清空"));
    click_node(&mut session, clear_bounds);
    assert_eq!(
        session.state().body.text(),
        "",
        "清空按钮经 replace_text_with_history 清空正文"
    );
    assert_eq!(session.state().preview.text(), "", "清空同步预览");
    assert_eq!(
        session.state().edits,
        edits_before_readonly + 1,
        "清空发一次 on_change"
    );
    assert_eq!(session.state().log.last().copied(), Some("clear"));
    let snap_cleared = snapshot_of(&mut session);
    let submit_bounds = bounds_of(by_name(&snap_cleared, Role::Button, "提交"));
    click_node(&mut session, submit_bounds);
    assert_eq!(session.state().submitted, 1, "校验失败不增加提交次数");
    assert!(
        session
            .state()
            .body_error
            .as_deref()
            .is_some_and(|error| error.contains("正文不能为空"))
    );
    assert_eq!(session.state().status, "校验失败：请修正正文");
    let snap_error = snapshot_of(&mut session);
    let body_error = by_name(&snap_error, Role::MultilineTextInput, "正文");
    assert!(body_error.states.invalid, "错误非空即 invalid");
    assert!(body_error.states.required);
    let error_node = node_by_id(
        &snap_error,
        body_error
            .error_message
            .as_ref()
            .expect("error_message")
            .as_str(),
    );
    assert!(
        error_node
            .name
            .as_deref()
            .is_some_and(|name| name.contains("正文不能为空"))
    );
    assert_eq!(
        error_node.states.live,
        Live::Polite,
        "错误消息 polite 实时播报"
    );
    assert!(
        body_error.described_by.is_empty(),
        "错误取代说明，不再作为描述关系"
    );
    assert!(
        (bounds_of(body_error).height - 6.0 * line_height).abs() < 1.0,
        "错误行不改变正文叶高（消息区预留一行）：{}",
        bounds_of(body_error).height,
    );
    let error_control = session
        .capture()
        .expect("错误态捕获")
        .geometry
        .node("/0/3/1")
        .expect("正文控件外框")
        .border_box;
    assert!(
        (error_control.size.height - (6.0 * line_height + 10.0)).abs() < 1.0,
        "错误出现时字段外框高度不跳动：{}",
        error_control.size.height,
    );
    assert_eq!(
        text_containing(&snap_error, "校验失败：请修正正文")
            .states
            .live,
        Live::Polite
    );
    // 键入修正：BodyChanged 仅在错误已显示时实时复验 → 错误清除、invalid 变 false、说明关系恢复。
    click_node(
        &mut session,
        bounds_of(by_name(&snap_error, Role::MultilineTextInput, "正文")),
    );
    run(&mut session, InputScript::new().key("新"));
    assert_eq!(session.state().body.text(), "新", "单字符中文键入进入正文");
    assert_eq!(session.state().body_error, None, "修正后错误即时清除");
    let snap_fixed = snapshot_of(&mut session);
    let body_fixed = by_name(&snap_fixed, Role::MultilineTextInput, "正文");
    assert!(!body_fixed.states.invalid);
    assert!(body_fixed.error_message.is_none());
    assert_eq!(
        node_by_id(&snap_fixed, body_fixed.described_by[0].as_str())
            .name
            .as_deref(),
        Some("支持中文与多行；Enter 换行，Ctrl+Enter 提交。"),
    );
    assert!(
        snap_fixed
            .nodes()
            .iter()
            .all(|node| node.name.as_deref() != Some("正文不能为空（至少输入 1 个字）"))
    );
    // 超上限：程序化 set_text 写超长文本 + Submit 消息 → 上限错误（含实际字数）。
    let over_text = "字".repeat(MAX_EDITOR_CHARS + 5);
    session.state().body.set_text(&over_text);
    session.sender().send(EditorMsg::Submit);
    let snap_over = session
        .capture()
        .expect("超上限捕获")
        .semantics
        .expect("语义快照");
    let body_over = by_name(&snap_over, Role::MultilineTextInput, "正文");
    assert!(body_over.states.invalid);
    let over_error = node_by_id(
        &snap_over,
        body_over
            .error_message
            .as_ref()
            .expect("error_message")
            .as_str(),
    );
    let over_name = over_error.name.as_deref().expect("错误文案");
    assert!(
        over_name.contains("正文超出上限")
            && over_name.contains(&format!("{} 字", MAX_EDITOR_CHARS + 5)),
        "{over_name}"
    );
    assert_eq!(session.state().submitted, 1, "超上限不增加提交次数");
    // 超长文本在 AutoGrow(6,14) 范围内按换行行数增高（不超过 14 行；长文样例硬换行 >14 行时夹到上限）。
    let over_height = bounds_of(body_over).height;
    assert!(
        over_height >= 6.0 * line_height - 1.0 && over_height <= 14.0 * line_height + 1.0,
        "AutoGrow(6,14) 高度夹在 [6,14] 行之间：{over_height}",
    );
    assert!(
        (over_height / line_height - (over_height / line_height).round()).abs() < 1e-6,
        "正文叶高是行高的整数倍：{over_height} / {line_height}",
    );

    // ===== 9) 载入长文：预览同步、错误清除、正文夹到 14 行、外层滚动与焦点滚入 ===== =>
    let load_bounds = bounds_of(by_name(&snap_over, Role::Button, "载入长文"));
    click_node(&mut session, load_bounds);
    assert_eq!(
        session.state().body.text(),
        EDITOR_LONG_TEXT,
        "载入长文替换正文"
    );
    assert_eq!(
        session.state().preview.text(),
        EDITOR_LONG_TEXT,
        "载入长文同步预览"
    );
    assert_eq!(session.state().body_error, None, "载入长文清除错误");
    assert!(session.state().status.contains("已载入长文"));
    assert!(
        session.state().scroll.max_offset().y > 0.0,
        "长文使内容高于视口，可纵向滚动（max={}）",
        session.state().scroll.max_offset().y
    );
    // 滚轮滚动外层 ScrollArea：长文内容高于视口，滚轮向下使偏移 > 0。
    run(&mut session, InputScript::new().scroll(640.0, 400.0, 400.0));
    assert!(
        session.state().scroll.offset().y > 0.0,
        "滚轮滚动外层 ScrollArea（offset={}）",
        session.state().scroll.offset().y
    );
    let snap_long = snapshot_of(&mut session);
    let body_long = by_name(&snap_long, Role::MultilineTextInput, "正文");
    assert!(!body_long.states.invalid);
    assert_eq!(body_long.value.as_deref(), Some(EDITOR_LONG_TEXT));
    assert!(
        (bounds_of(body_long).height - 14.0 * line_height).abs() < 1.0,
        "长文正文夹到 AutoGrow 最大 14 行：{}",
        bounds_of(body_long).height,
    );
    let long_control = session
        .capture()
        .expect("长文捕获")
        .geometry
        .node("/0/3/1")
        .expect("正文控件外框")
        .border_box;
    assert!(
        (long_control.size.height - (14.0 * line_height + 10.0)).abs() < 1.0,
        "长文正文外框高 = 14×行高 + 上下 padding/border：{}",
        long_control.size.height,
    );
    let long_lines = EDITOR_LONG_TEXT.lines().count();
    assert!(long_lines > 14, "长文样例行数应超过 14 行（{long_lines}）");
    let status_long = text_containing(&snap_long, "已载入长文");
    assert_eq!(status_long.states.live, Live::Polite);
    // 只读预览本身仍 12 行高且可读回长文值（长文预览超过 12 行时由输入内部纵向滚动承载，组件层 motion-feedback 测试覆盖）。
    let preview_long = by_name(&snap_long, Role::MultilineTextInput, "只读预览");
    assert_eq!(preview_long.value.as_deref(), Some(EDITOR_LONG_TEXT));
    assert!(
        (bounds_of(preview_long).height - 12.0 * line_height).abs() < 1.0,
        "只读预览叶高固定 12 行：{}",
        bounds_of(preview_long).height,
    );
    // 焦点滚入（外层 ScrollArea 链）：回顶 → 点击标题输入聚焦 → 逐次 Tab 经过正文/按钮/只读预览到页面底部的
    // 「备注」输入（长文加载后在偏移 0 时位于视口下方）：焦点进入时按光标矩形最小必要下滚。
    run(
        &mut session,
        InputScript::new().scroll(640.0, 400.0, -3000.0),
    );
    assert_eq!(session.state().scroll.offset().y, 0.0, "滚轮回顶后偏移为 0");
    let snap_top_long = snapshot_of(&mut session);
    click_node(
        &mut session,
        bounds_of(by_name(&snap_top_long, Role::TextInput, "标题")),
    );
    assert!(
        by_name(&snapshot_of(&mut session), Role::TextInput, "标题")
            .states
            .focused,
        "点击标题输入聚焦",
    );
    // Tab 顺序：Pressable 先（载入长文/清空/提交），文本输入按 lowering 顺序（标题/正文/只读预览/备注），
    // 最后是滚动区域目标。从标题输入出发：Tab×1 正文、×2 只读预览、×3 备注（底部短文本，屏外）。
    let mut tab_script = InputScript::new();
    for _ in 0..3 {
        tab_script = tab_script.key("tab");
    }
    run(&mut session, tab_script);
    let snap_focus = snapshot_of(&mut session);
    let note_focus = by_name(&snap_focus, Role::TextInput, "备注");
    assert!(
        note_focus.states.focused,
        "Tab×3 焦点落到页面底部「备注」输入（聚焦节点：{:?}）",
        snap_focus
            .nodes()
            .iter()
            .filter(|node| node.states.focused)
            .map(|node| (node.role, node.name.clone()))
            .collect::<Vec<_>>()
    );
    assert_eq!(note_focus.value.as_deref(), Some(EDITOR_NOTE_TEXT));
    let reveal_offset = session.state().scroll.offset().y;
    assert!(
        reveal_offset > 0.0,
        "焦点进入偏移 0 时位于视口下方的备注输入：光标最小必要滚入（offset={reveal_offset}）",
    );
    assert!(note_focus.bounds.is_some(), "滚入后备注输入有可见 bounds");
    assert!(
        reveal_offset <= session.state().scroll.max_offset().y + 0.5,
        "滚入后偏移不超过最大偏移"
    );

    // 捕获图像随时间稳定：同一状态再次捕获语义快照一致。
    let again = snapshot_of(&mut session);
    assert_eq!(
        again
            .nodes()
            .iter()
            .map(|node| (node.id.clone(), node.value.clone(), node.states.focused))
            .collect::<Vec<_>>(),
        snap_focus
            .nodes()
            .iter()
            .map(|node| (node.id.clone(), node.value.clone(), node.states.focused))
            .collect::<Vec<_>>(),
        "无操作再次捕获语义快照一致",
    );
    drop(session);
}
