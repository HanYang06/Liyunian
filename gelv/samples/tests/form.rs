//! 设置/表单页样例测试（`samples::form`）：
//! 1) CPU：`form_page` 静态校验；update 状态机（校验失败/错误即时重校验/保存去空白与加载/保存中忽略重复提交/
//!    成功计数/失败结束/撤销恢复保存前快照/恢复默认/ToastRemoved 记录）。
//! 2) 真实窗口（`ViewSession`，1 个会话）：字段框架 + TextField/TextArea/Select/RadioGroup/Checkbox/Switch/Button/ToastHost
//!    渲染与语义树；真实键盘 Tab 到显示名称并输入；保存校验失败显示字段错误与危险 Toast（超时移除→on_remove Timeout）；
//!    键盘 Tab 到「保存」并 Enter 提交进入加载（保存中按钮 busy、字段禁用、重复提交被忽略）；异步 `Msg::Saved` 完成 →
//!    成功 Toast（动作「撤销」点击 → 撤销恢复保存前开关 → Toast 以 ActionTriggered 移除）；第二次保存后点关闭按钮 →
//!    Toast 以 Dismissed 移除；`Msg::SaveFailed` → 危险 Toast；`Msg::Reset` 恢复默认。
//! 本测试通过 `Msg::DigestChanged` 模拟页面已收到 Select 的选择结果（页面 update 写回值并关闭列表），
//! 不展开真实下拉；Select 展开列表的指针/键盘选择由 `gelv-components` 的 `component_behavior_select*` 测试覆盖。
//! 一个测试二进制只能创建一个真实窗口会话：真实窗口测试单独一个 #[test]；CPU 测试不用窗口。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_lazy_continuation,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_samples::samples::form::{
    DIGEST_REQUIRED, Digest, FormState, Msg, NAME_MAX_CHARS, NAME_REQUIRED, NOTES_MAX_CHARS, Plan,
    SAVED_TOAST, form_page, update, validate_digest, validate_name, validate_notes,
};
use gelv_theme::ThemeProfile;
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, UiScale};

#[test]
fn form_state_machine_and_view_validate() {
    // 校验函数边界。
    assert_eq!(validate_name("   ").as_deref(), Some(NAME_REQUIRED));
    assert!(validate_name("理与念").is_none());
    assert!(validate_name(&"字".repeat(NAME_MAX_CHARS)).is_none());
    assert!(validate_name(&"字".repeat(NAME_MAX_CHARS + 1)).is_some());
    assert!(validate_notes("").is_none());
    assert!(validate_notes(&"x".repeat(NOTES_MAX_CHARS)).is_none());
    assert!(validate_notes(&"x".repeat(NOTES_MAX_CHARS + 1)).is_some());
    assert_eq!(validate_digest(None).as_deref(), Some(DIGEST_REQUIRED));
    assert!(validate_digest(Some(Digest::Daily)).is_none());

    let mut state = FormState::default();
    form_page(&state)
        .validate()
        .expect("默认表单视图通过静态校验");

    // 校验失败：字段错误 + 不进入保存/不计数。
    update(&mut state, Msg::Save);
    assert_eq!(state.name_error.as_deref(), Some(NAME_REQUIRED));
    assert_eq!(state.digest_error.as_deref(), Some(DIGEST_REQUIRED));
    assert!(state.notes_error.is_none());
    assert!(!state.saving);
    assert_eq!(state.submitted, 0);
    form_page(&state)
        .validate()
        .expect("带错误的表单视图通过静态校验");

    // 已有错误时改字段即时重校验；选择摘要频率清除其错误。
    state.name.set_text("  Liyunian  ");
    update(&mut state, Msg::NameChanged);
    assert!(state.name_error.is_none());
    update(&mut state, Msg::DigestChanged(Digest::Daily));
    assert_eq!(state.digest, Some(Digest::Daily));
    assert!(state.digest_error.is_none());
    assert!(!state.digest_open, "提交不同值后页面关闭下拉");

    // 备注超长：保存失败并显示备注错误；改短后清除。
    state.notes.set_text("x".repeat(NOTES_MAX_CHARS + 1));
    update(&mut state, Msg::Save);
    assert!(state.notes_error.is_some());
    assert!(!state.saving);
    state.notes.set_text("简短备注");
    update(&mut state, Msg::NotesChanged);
    assert!(state.notes_error.is_none());

    // 保存：显示名称去首尾空白、进入加载；保存中重复 Save 被忽略。
    update(&mut state, Msg::Save);
    assert!(state.saving);
    assert_eq!(state.name.text(), "Liyunian");
    update(&mut state, Msg::Save);
    assert!(state.saving);
    assert_eq!(state.submitted, 0);

    // 异步成功：结束加载并计数；失败路径不计数的分支在下面。
    update(&mut state, Msg::Saved);
    assert!(!state.saving);
    assert_eq!(state.submitted, 1);

    // 撤销恢复保存前快照（未去空白的名称与保存当时的提醒方式/开关）。
    update(&mut state, Msg::DigestChanged(Digest::Weekly));
    update(&mut state, Msg::PlanChanged(Plan::Mentions));
    update(&mut state, Msg::NotificationsChanged(false));
    update(&mut state, Msg::SoundChanged(true));
    update(&mut state, Msg::Undo);
    assert_eq!(state.name.text(), "  Liyunian  ");
    assert_eq!(state.notes.text(), "简短备注");
    assert_eq!(state.digest, Some(Digest::Daily));
    assert_eq!(state.plan, Some(Plan::All));
    assert!(state.notifications);
    assert!(!state.sound);
    assert!(!state.saving);
    assert_eq!(state.submitted, 1, "撤销不改保存次数");

    // 失败路径：结束加载、不计成功次数。
    update(&mut state, Msg::Save);
    assert!(state.saving);
    update(&mut state, Msg::SaveFailed);
    assert!(!state.saving);
    assert_eq!(state.submitted, 1);

    // 恢复默认：值/错误/加载/备份清空；已保存次数保留。
    update(&mut state, Msg::Reset);
    assert_eq!(state.name.text(), "");
    assert_eq!(state.notes.text(), "");
    assert_eq!(state.digest, None);
    assert!(!state.digest_open);
    assert_eq!(state.plan, Some(Plan::All));
    assert!(state.notifications);
    assert!(!state.sound);
    assert!(!state.saving);
    assert!(state.name_error.is_none());
    assert!(state.notes_error.is_none());
    assert!(state.digest_error.is_none());
    assert_eq!(state.submitted, 1);
    form_page(&state)
        .validate()
        .expect("重置后表单视图通过静态校验");

    // ToastRemoved 记录最后结束原因。
    update(
        &mut state,
        Msg::ToastRemoved(
            gelv_components::ToastId::new(7),
            gelv_components::ToastEndReason::Timeout,
        ),
    );
    assert_eq!(
        state
            .last_toast_end
            .map(|(id, reason)| (id.value(), reason)),
        Some((7, gelv_components::ToastEndReason::Timeout))
    );
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

#[test]
fn form_page_real_window_input_validation_loading_submit_and_toast() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题");
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        FormState::default(),
        |state: &FormState| form_page(state),
        |state: &mut FormState, message: Msg, _sender: &MessageSender<Msg>| {
            update(state, message);
        },
    )
    .expect("表单样例窗口应能打开");

    // 1) 初始：渲染/语义树可用、无浮层、无错误文本。
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "初始无浮层");
    let semantics = initial.semantics.as_ref().expect("语义快照可用");
    let has_name = |desired: &str| {
        semantics
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some(desired))
    };
    assert!(has_name("偏好设置"), "标题语义节点");
    assert!(has_name("显示名称"), "字段标签语义节点");
    assert!(has_name("摘要频率"), "Select 字段标签语义节点");
    assert!(!has_name(NAME_REQUIRED), "初始无名称错误文本");
    let viewport = initial.geometry.node("/").expect("根几何").border_box.size;
    // 点击空白激活窗口（无目标、不改变状态）。
    session
        .run_script(&InputScript::new().click(viewport.width / 2.0, viewport.height - 20.0))
        .expect("点击空白激活窗口");
    assert!(!session.state().saving && session.state().submitted == 0);

    // 2) 校验失败：Save 显示字段错误（语义树含错误文本）与危险 Toast（id=1，4s 超时移除）。
    session.sender().send(Msg::Save);
    let invalid_capture = session.capture().expect("校验失败后捕获");
    assert!(!session.state().saving, "校验失败不进入加载");
    assert_eq!(session.state().submitted, 0);
    assert_eq!(session.state().name_error.as_deref(), Some(NAME_REQUIRED));
    assert_eq!(
        session.state().digest_error.as_deref(),
        Some(DIGEST_REQUIRED)
    );
    let sem = invalid_capture.semantics.as_ref().expect("语义");
    assert!(
        sem.nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some(NAME_REQUIRED)),
        "名称错误文本进入语义树"
    );
    assert!(
        sem.nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some(DIGEST_REQUIRED)),
        "摘要频率错误文本进入语义树"
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进失败 Toast 进场");
    let with_toast = session.capture().expect("校验失败 Toast 捕获");
    assert!(
        overlay_rect(&with_toast, "toast-item:1").is_some(),
        "校验失败 Toast 显示"
    );
    session
        .advance_clock(Duration::from_millis(3800))
        .expect("推进 3.8s");
    let still = session.capture().expect("3.8s 捕获");
    assert!(
        overlay_rect(&still, "toast-item:1").is_some(),
        "未到 4s 仍显示"
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进到超时");
    let _ = session.capture().expect("超时退场捕获");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进失败 Toast 退场");
    let gone = session.capture().expect("失败 Toast 移除后捕获");
    assert!(
        overlay_rect(&gone, "toast-item:1").is_none(),
        "失败 Toast 超时移除"
    );
    assert_eq!(
        session
            .state()
            .last_toast_end
            .map(|(id, reason)| (id.value(), reason)),
        Some((1, gelv_components::ToastEndReason::Timeout)),
        "失败 Toast on_remove(Timeout)"
    );

    // 3) 真实键盘输入：Tab 到显示名称 TextField，输入 ascii；on_change 触发后错误文本清除。
    // 运行时的注册顺序：Pressable 焦点目标先注册（Select 触发控件、RadioGroup、Switch、Checkbox、恢复默认、保存），
    // 文本输入目标随后注册（显示名称、备注）——因此从无焦点按 Tab 7 次到「显示名称」，再 Shift+Tab 回「保存」。
    let mut to_name = InputScript::new();
    for _ in 0..7 {
        to_name = to_name.key("tab");
    }
    session.run_script(&to_name).expect("Tab 到显示名称");
    let after_tab = session.capture().expect("Tab 后捕获");
    assert!(
        after_tab
            .semantics
            .as_ref()
            .and_then(|s| s.focus())
            .is_some(),
        "Tab 后焦点落在文本输入"
    );
    let mut typing = InputScript::new();
    for ch in ["l", "i", "y", "u", "n", "i", "a", "n"] {
        typing = typing.key(ch);
    }
    session.run_script(&typing).expect("在显示名称中输入");
    assert_eq!(session.state().name.text(), "liyunian", "显示名称输入生效");
    let typed = session.capture().expect("输入后捕获");
    let sem = typed.semantics.as_ref().expect("语义");
    assert!(
        !sem.nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some(NAME_REQUIRED)),
        "输入后名称错误文本消失"
    );

    // 4) 摘要频率：由页面消息模拟已选定（Select 展开列表由组件行为测试覆盖；见测试文件头）。
    session.sender().send(Msg::DigestChanged(Digest::Daily));
    let _ = session.capture().expect("摘要频率选择后捕获");
    assert_eq!(session.state().digest, Some(Digest::Daily));
    assert!(!session.state().digest_open);

    // 5) 键盘提交：从显示名称 Shift+Tab 回到上一个停靠点「保存」，Enter 激活。
    session
        .run_script(&InputScript::new().key("shift-tab"))
        .expect("Shift+Tab 到保存按钮");
    session
        .run_script(&InputScript::new().key("enter"))
        .expect("Enter 激活保存");
    assert!(session.state().saving, "Enter 激活保存进入加载");
    assert_eq!(session.state().submitted, 0);
    assert_eq!(session.state().name.text(), "liyunian");
    let loading = session.capture().expect("保存中捕获");
    let sem = loading.semantics.as_ref().expect("语义");
    let save_node = sem
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some("保存"))
        .expect("保存按钮语义节点");
    assert!(save_node.states.busy, "保存中按钮语义 busy");
    // 保存中再次投递 Save 被忽略（按钮 loading/disabled 亦阻止激活）。
    session.sender().send(Msg::Save);
    let _ = session.capture().expect("保存中再次 Save 后捕获");
    assert!(session.state().saving && session.state().submitted == 0);

    // 6) 异步成功：结束加载、成功 Toast（id=2，动作「撤销」+ 关闭）；点击动作 → 撤销恢复保存前开关 → ActionTriggered。
    session.sender().send(Msg::Saved);
    let _ = session.capture().expect("成功后首帧");
    assert!(!session.state().saving);
    assert_eq!(session.state().submitted, 1);
    session
        .advance_clock(Duration::from_millis(150))
        .expect("成功 Toast 进场");
    let success = session.capture().expect("成功 Toast 捕获");
    let rect = overlay_rect(&success, "toast-item:2").expect("成功 Toast 几何");
    let sem = success.semantics.as_ref().expect("语义");
    assert!(
        sem.nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some(SAVED_TOAST)),
        "成功 Toast 文案进入语义树（live 公告）"
    );
    // 保存后改变开关；「撤销」应恢复保存前快照。
    session.sender().send(Msg::NotificationsChanged(false));
    let _ = session.capture().expect("开关变化后捕获");
    assert!(!session.state().notifications);
    let action_center = (rect.origin.x + 12.0 + 32.0, rect.bottom() - 12.0 - 14.0);
    session
        .run_script(&InputScript::new().click(action_center.0, action_center.1))
        .expect("点击成功 Toast 的撤销动作");
    assert!(session.state().notifications, "撤销恢复保存前的通知开关");
    assert_eq!(session.state().submitted, 1, "撤销不改保存次数");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("动作后 Toast 退场");
    let after_action = session.capture().expect("动作移除后捕获");
    assert!(
        overlay_rect(&after_action, "toast-item:2").is_none(),
        "动作后成功 Toast 移除"
    );
    assert_eq!(
        session
            .state()
            .last_toast_end
            .map(|(id, reason)| (id.value(), reason)),
        Some((2, gelv_components::ToastEndReason::ActionTriggered)),
        "动作 Toast on_remove(ActionTriggered)"
    );

    // 7) 第二次保存成功（Save/Saved）→ 成功 Toast id=3；点关闭按钮 → Dismissed。
    session.sender().send(Msg::Save);
    let _ = session.capture().expect("第二次保存中捕获");
    assert!(session.state().saving);
    session.sender().send(Msg::Saved);
    let _ = session.capture().expect("第二次成功后首帧");
    assert_eq!(session.state().submitted, 2);
    session
        .advance_clock(Duration::from_millis(150))
        .expect("第二次成功 Toast 进场");
    let second = session.capture().expect("第二次成功 Toast 捕获");
    let rect = overlay_rect(&second, "toast-item:3").expect("成功 Toast 3 几何");
    let close_center = (rect.right() - 24.0, rect.origin.y + 24.0);
    session
        .run_script(&InputScript::new().click(close_center.0, close_center.1))
        .expect("点击成功 Toast 关闭按钮");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("关闭 Toast 退场");
    let after_close = session.capture().expect("关闭移除后捕获");
    assert!(
        overlay_rect(&after_close, "toast-item:3").is_none(),
        "关闭后成功 Toast 移除"
    );
    assert_eq!(
        session
            .state()
            .last_toast_end
            .map(|(id, reason)| (id.value(), reason)),
        Some((3, gelv_components::ToastEndReason::Dismissed)),
        "关闭按钮 Toast on_remove(Dismissed)"
    );

    // 8) 保存失败：Save → SaveFailed → 结束加载、不计数、危险 Toast（id=4）。
    session.sender().send(Msg::Save);
    let _ = session.capture().expect("失败路径保存中捕获");
    assert!(session.state().saving);
    session.sender().send(Msg::SaveFailed);
    let _ = session.capture().expect("失败首帧");
    assert!(!session.state().saving);
    assert_eq!(session.state().submitted, 2);
    session
        .advance_clock(Duration::from_millis(150))
        .expect("失败 Toast 进场");
    let failed = session.capture().expect("失败 Toast 捕获");
    assert!(
        overlay_rect(&failed, "toast-item:4").is_some(),
        "保存失败 Toast 显示"
    );

    // 9) 恢复默认：值/错误/加载恢复默认；页面仍能渲染语义树。
    session.sender().send(Msg::Reset);
    let _ = session.capture().expect("重置后捕获");
    assert_eq!(session.state().name.text(), "");
    assert_eq!(session.state().notes.text(), "");
    assert_eq!(session.state().digest, None);
    assert_eq!(session.state().plan, Some(Plan::All));
    assert!(session.state().notifications);
    assert!(!session.state().sound);
    assert!(!session.state().saving);
    assert!(session.state().name_error.is_none());
    assert!(session.state().notes_error.is_none());
    assert!(session.state().digest_error.is_none());
    assert_eq!(session.state().submitted, 2, "恢复默认不改保存次数");
    let reset = session.capture().expect("重置后再次捕获");
    assert!(reset.semantics.is_some(), "重置后语义树可构建");
}
