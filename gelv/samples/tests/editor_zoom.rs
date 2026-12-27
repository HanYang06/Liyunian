//! 大文本与中文编辑样例 150% 缩放真实窗口测试（`ViewSession` + `UiScale::new(1.5)`）：
//! 缩放只改 dp→物理像素换算，不改布局 dp：根 ScrollArea 填满缩放后的逻辑视口；正文/只读/禁用 TextArea
//! 的 dp 盒高（TextAreaHeight）在 150% 下保持不变，而语义 bounds（物理像素）与捕获图像按 150% 放大；
//! 150% 下点击（dp 坐标）聚焦正文、键入中文与多字符 IME `apply_ime` 提交、预览/计数同步、画面变化；
//! 载入长文后外层滚动与焦点滚入仍按 dp 工作。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_precision_loss,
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
use gelv_ui::semantics::{NodeSnapshot, Role, Snapshot};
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
        .unwrap_or_else(|| panic!("缺少 {role:?} 节点「{name}」"))
}

fn center_of(rect: gelv_ui::geometry::Rect) -> (f64, f64) {
    (
        rect.origin.x + rect.size.width / 2.0,
        rect.origin.y + rect.size.height / 2.0,
    )
}

#[test]
fn editor_sample_renders_and_edits_at_150_percent_scale() {
    let host_theme = theme();
    let line_height =
        gelv_ui::typography::resolve_text_style(&host_theme, TextRole::Body, TextTone::Primary)
            .line_height;
    let scale = UiScale::new(1.5).expect("有效缩放 1.5");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        scale,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        EditorState::new(),
        view,
        update,
    )
    .expect("150% 缩放 ViewSession 应打开真实窗口并稳定首帧");
    let initial = session.capture().expect("150% 初始捕获");
    let geometry = initial.geometry.clone();
    assert!(
        (geometry.ui_scale() - 1.5).abs() < 1e-6,
        " geometries 报告有效缩放 1.5"
    );
    let system_scale = f64::from(geometry.system_scale());
    let viewport = geometry.viewport_logical();
    assert!(
        (viewport.width - 1280.0).abs() < 1e-6 && (viewport.height - 800.0).abs() < 1e-6,
        "窗口逻辑视口 1280×800（缩放不改窗口逻辑尺寸）：{viewport:?}"
    );
    // 布局 dp 视口 = 窗口逻辑视口 × 系统缩放 / 有效缩放（物理像素 = 逻辑×系统；dp = 物理/有效缩放）；
    // 根 ScrollArea 的 dp 盒填满它。
    let dp_scale = system_scale / 1.5;
    let (dp_w, dp_h) = (viewport.width * dp_scale, viewport.height * dp_scale);
    let root = geometry.node("/").expect("根 ScrollArea 几何").border_box;
    assert!(
        (root.size.width - dp_w).abs() < 1e-6,
        "根 dp 宽 = 逻辑视口×1.5/system（{dp_w}）：{}",
        root.size.width
    );
    assert!(
        (root.size.height - dp_h).abs() < 1e-6,
        "根 dp 高 = 逻辑视口×1.5/system（{dp_h}）：{}",
        root.size.height
    );
    // 150% 下 dp 布局高度不变：正文 6 行叶 132dp、外框 142dp；只读 12 行、禁用 3 行同理。
    let body_control = geometry.node("/0/3/1").expect("正文控件外框").border_box;
    assert!(
        (body_control.size.height - (6.0 * line_height + 10.0)).abs() < 1.0,
        "150% 下正文外框 dp 高仍 = 6×行高 + 10：{}",
        body_control.size.height,
    );
    let body_input = geometry
        .node("/0/3/1/0")
        .expect("正文输入叶几何")
        .border_box;
    assert!((body_input.size.height - 6.0 * line_height).abs() < 1.0);
    let preview_control = geometry.node("/0/7/1").expect("只读预览外框").border_box;
    assert!((preview_control.size.height - (12.0 * line_height + 10.0)).abs() < 1.0);
    let disabled_control = geometry.node("/0/8/1").expect("禁用草稿外框").border_box;
    assert!((disabled_control.size.height - (3.0 * line_height + 10.0)).abs() < 1.0);
    // 语义 bounds 是物理像素：正文叶 6×行高 dp → ×1.5 px。
    let snapshot = initial.semantics.clone().expect("语义快照");
    let body = by_name(&snapshot, Role::MultilineTextInput, "正文");
    let body_bounds = body.bounds.expect("正文物理 bounds");
    assert!(
        (body_bounds.height - 6.0 * line_height * 1.5).abs() < 1.5,
        "150% 下正文语义 bounds 高 = 6×行高×1.5（{}）：实际 {}",
        6.0 * line_height * 1.5,
        body_bounds.height,
    );
    let title_bounds = by_name(&snapshot, Role::TextInput, "标题")
        .bounds
        .expect("标题物理 bounds");
    assert!(title_bounds.width > 0.0 && title_bounds.height > 0.0);
    assert_eq!(
        geometry.image_size(),
        (initial.image.width(), initial.image.height())
    );
    // 150% 下点击（dp 坐标 = 几何 dp 中心）聚焦正文并编辑：单字符中文 + 多字符 IME apply_ime 提交。
    let (bx, by) = center_of(body_input);
    run(
        &mut session,
        InputScript::new()
            .click(bx, by)
            .key("ctrl-end")
            .key("！")
            .key("缩放"),
    );
    let expected = format!("{EDITOR_INITIAL_TEXT}！缩放");
    assert_eq!(
        session.state().body.text(),
        expected,
        "150% 下键入/多字符提交进入正文"
    );
    assert_eq!(
        session.state().edits,
        2,
        "单字符与多字符提交各一次 on_change"
    );
    assert_eq!(
        session.state().preview.text(),
        expected,
        "150% 下只读预览同步"
    );
    let after = session.capture().expect("150% 编辑后捕获");
    assert_ne!(after.image, initial.image, "150% 下编辑改变画面");
    let snapshot_after = after.semantics.clone().expect("语义快照");
    let body_after = by_name(&snapshot_after, Role::MultilineTextInput, "正文");
    assert_eq!(body_after.value.as_deref(), Some(expected.as_str()));
    let body_after_bounds = body_after.bounds.expect("物理 bounds");
    assert!(
        (body_after_bounds.height - 6.0 * line_height * 1.5).abs() < 1.5,
        "150% 下输入后正文仍 6 行物理高：{}",
        body_after_bounds.height,
    );
    // 150% 下超上限错误：程序化写入超长文本并提交，语义错误与 invalid 仍生效（字数上限与缩放无关）。
    session
        .state()
        .body
        .set_text("字".repeat(MAX_EDITOR_CHARS + 3));
    session.sender().send(EditorMsg::Submit);
    let snapshot_over = snapshot_of(&mut session);
    let body_over = by_name(&snapshot_over, Role::MultilineTextInput, "正文");
    assert!(body_over.states.invalid);
    let error_node = snapshot_over
        .node(
            body_over
                .error_message
                .as_ref()
                .expect("error_message")
                .as_str(),
        )
        .expect("错误文本节点");
    assert!(
        error_node
            .name
            .as_deref()
            .is_some_and(|name| name.contains("正文超出上限"))
    );
    // 150% 下载入长文：外层滚动按 dp 工作；滚轮回顶后 Tab 到屏外只读预览触发焦点滚入。
    let snap = snapshot_of(&mut session);
    let load_bounds = by_name(&snap, Role::Button, "载入长文")
        .bounds
        .expect("载入长文物理 bounds");
    // 语义 bounds 物理像素 → dp：除以有效缩放 1.5。
    let click_x = (load_bounds.x + load_bounds.width / 2.0) / 1.5;
    let click_y = (load_bounds.y + load_bounds.height / 2.0) / 1.5;
    run(&mut session, InputScript::new().click(click_x, click_y));
    assert_eq!(
        session.state().body.text(),
        EDITOR_LONG_TEXT,
        "150% 下点击载入长文按钮生效"
    );
    assert_eq!(session.state().preview.text(), EDITOR_LONG_TEXT);
    assert!(session.state().body_error.is_none());
    assert!(
        session.state().scroll.max_offset().y > 0.0,
        "150% 下长文可滚动（max={}）",
        session.state().scroll.max_offset().y
    );
    let snap_long = snapshot_of(&mut session);
    let body_long = by_name(&snap_long, Role::MultilineTextInput, "正文");
    assert!(
        (body_long.bounds.expect("物理 bounds").height - 14.0 * line_height * 1.5).abs() < 1.5,
        "150% 下长文正文夹到 14 行物理高：{}",
        body_long.bounds.expect("物理 bounds").height,
    );
    // 只读预览 150% 下仍可读回长文值（固定 12 行叶高；长文加载后位于偏移 0 的视口下方，语义 bounds 为 None，
    // dp 盒高已在上文用几何 /0/7/1 断言）。
    // 150% 下载入长文：外层滚动按 dp 工作；滚轮回顶（dp 坐标在视口中心）→ 点击标题输入（几何 dp 中心）→
    // 逐次 Tab 到页面底部「备注」输入（长文内容在偏移 0 时位于视口下方）→ 焦点滚入 offset > 0。
    let mid_x = dp_w / 2.0;
    let mid_y = dp_h / 2.0;
    run(
        &mut session,
        InputScript::new().scroll(mid_x, mid_y, -3000.0),
    );
    assert_eq!(session.state().scroll.offset().y, 0.0, "150% 下滚轮回顶");
    let title_input = session
        .capture()
        .expect("捕获")
        .geometry
        .node("/0/2/1/0")
        .expect("标题输入几何")
        .border_box;
    let (tx, ty) = center_of(title_input);
    run(&mut session, InputScript::new().click(tx, ty));
    assert!(
        by_name(&snapshot_of(&mut session), Role::TextInput, "标题")
            .states
            .focused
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
    assert!(note_focus.states.focused, "150% 下 Tab×3 落到「备注」输入");
    assert_eq!(note_focus.value.as_deref(), Some(EDITOR_NOTE_TEXT));
    let offset = session.state().scroll.offset().y;
    assert!(
        offset > 0.0,
        "150% 下焦点进入偏移 0 时位于视口下方的备注输入：光标最小必要滚入（offset={offset}）",
    );
    assert!(
        note_focus.bounds.is_some(),
        "滚入后备注输入有可见物理 bounds"
    );
    drop(session);
}
