//! 删除确认模态流真实窗口测试（`samples::confirm`）：键盘-only 走完 Popover（焦点进入内容、Esc / 外部点击
//! 关闭、焦点归还触发器）→ Menu（roving 跳过禁用项、选择归档弹 Toast）→ Dialog（初始焦点安全落在「取消」、
//! 取消后焦点归还「删除…」触发器、Tab/Shift+Tab 在陷阱内循环、遮罩点击不关闭、确认删除=破坏性动作最后）→
//! Toast 危险反馈的「撤销」动作经 Tab 聚焦并 Enter 恢复记录；另断言浮层区域几何与 Toast 栈。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_samples::samples::confirm::{self, ConfirmState};
use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 浮层区域几何里的浮层宿主/Toast 路径（ViewGeometry::overlays 报告）。
fn overlay_paths(capture: &ViewCapture) -> Vec<String> {
    capture
        .geometry
        .overlays()
        .iter()
        .map(|overlay| overlay.path.clone())
        .collect()
}

/// 是否有 Toast 条目可见（路径 `toast-item:<id>`）。
fn toast_ids(capture: &ViewCapture) -> Vec<String> {
    overlay_paths(capture)
        .into_iter()
        .filter(|path| path.starts_with("toast-item:"))
        .collect()
}

fn run(
    session: &mut ViewSession<ConfirmState, confirm::ConfirmMsg>,
    script: &testing::InputScript,
) {
    session.run_script(script).expect("样例输入脚本执行成功");
}

#[test]
fn confirm_modal_flow_keyboard_only_focus_trap_restore_and_undo() {
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        ConfirmState::new(),
        confirm::view,
        |state: &mut ConfirmState,
         message: confirm::ConfirmMsg,
         _sender: &MessageSender<confirm::ConfirmMsg>| {
            confirm::update(state, message);
        },
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "初始无浮层");
    let viewport = initial.geometry.node("/").expect("根几何").border_box.size;
    // 页面空白处（右下角）：外部点击坐标（远离动作行/居中 Dialog）。
    let away = (viewport.width - 6.0, viewport.height - 6.0);

    // ===== 1) Popover：Tab 到「详情」Enter 打开；焦点进入内容（focus_content(true)）后 Esc 关闭 =====
    run(&mut session, &testing::InputScript::new().key("tab"));
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().popover_open,
        "Enter 激活「详情」触发器打开 Popover"
    );
    let popover_shown = session.capture().expect("Popover 打开捕获");
    assert!(
        overlay_paths(&popover_shown)
            .iter()
            .any(|path| path.starts_with("root/")),
        "Popover 宿主条目进入 ViewGeometry::overlays：{:?}",
        overlay_paths(&popover_shown)
    );
    // Esc：焦点在 Popover 内容（关闭详情按钮）→ KeyDispatcher DismissOverlay(Escape) → on_dismiss(Escape)。
    run(&mut session, &testing::InputScript::new().key("escape"));
    assert!(!session.state().popover_open, "Esc 关闭 Popover");
    assert!(
        session
            .state()
            .log
            .contains(&"popover:dismiss:escape".to_owned()),
        "Popover 关闭原因 Escape：{:?}",
        session.state().log
    );
    // 焦点归还「详情」触发器：再按 Enter 重新打开。
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().popover_open,
        "Esc 关闭后焦点归还触发器，Enter 重新打开"
    );
    // 外部点击（dismiss_on_outside_press(true)）关闭 Popover。
    run(
        &mut session,
        &testing::InputScript::new().click(away.0, away.1),
    );
    assert!(!session.state().popover_open, "外部点击关闭 Popover");
    assert!(
        session
            .state()
            .log
            .contains(&"popover:dismiss:outside-press".to_owned()),
        "Popover 关闭原因 OutsidePress：{:?}",
        session.state().log
    );
    // 外部点击关闭后焦点仍归还触发器（再 Enter 打开、Esc 关闭）。
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().popover_open,
        "外部点击关闭后焦点归还触发器，Enter 重新打开"
    );
    run(&mut session, &testing::InputScript::new().key("escape"));
    assert!(!session.state().popover_open, "Esc 再次关闭 Popover");

    // ===== 2) Menu：Tab 到「操作」Enter 打开；roving ↓↓ 跳过禁用「导出」落到「归档」；Enter 选择 =====
    run(&mut session, &testing::InputScript::new().key("tab"));
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().menu_open,
        "Enter 激活「操作」触发器打开 Menu"
    );
    assert!(
        session.state().log.contains(&"menu:open".to_owned()),
        "菜单打开日志：{:?}",
        session.state().log
    );
    // 初始焦点在首个启用项「重命名」：↓↓ → 复制链接 → 跳过禁用「导出」→ 归档。
    run(
        &mut session,
        &testing::InputScript::new().key("down").key("down"),
    );
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(!session.state().menu_open, "选择后父层关闭 Menu");
    assert!(
        session
            .state()
            .log
            .contains(&"menu:select:archive".to_owned()),
        "方向键跳过禁用项并选择归档：{:?}",
        session.state().log
    );
    let toast_after_menu = session.capture().expect("菜单选择后捕获");
    assert!(
        !toast_ids(&toast_after_menu).is_empty(),
        "菜单选择后弹出 Toast：{:?}",
        overlay_paths(&toast_after_menu)
    );
    // 选择后焦点归还「操作」触发器：Tab 到下一个页面停靠点「删除…」，Enter 打开 Dialog。
    run(&mut session, &testing::InputScript::new().key("tab"));
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().dialog_open,
        "Tab 到「删除…」Enter 打开 Dialog（焦点已归还触发器）"
    );
    assert!(
        session.state().log.contains(&"dialog:open".to_owned()),
        "Dialog 打开日志：{:?}",
        session.state().log
    );

    // ===== 3) Dialog 初始焦点 = 安全动作「取消」：Enter 立即取消；焦点归还「删除…」触发器 =====
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().log.contains(&"dialog:cancel".to_owned()),
        "初始焦点在「取消」：Enter 触发取消而不是危险删除：{:?}",
        session.state().log
    );
    assert!(!session.state().dialog_open, "取消关闭 Dialog");
    assert!(!session.state().deleted, "初始焦点安全：未删除记录");
    // 取消后焦点归还 opener（「删除…」触发器）：Enter 重新打开 Dialog。
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().dialog_open,
        "取消后焦点归还触发器，Enter 重新打开 Dialog"
    );

    // ===== 4) 焦点陷阱：初始焦点「取消」；Tab → 删除；Tab 环绕回取消；Shift+Tab 反向 =====
    run(&mut session, &testing::InputScript::new().key("tab"));
    run(&mut session, &testing::InputScript::new().key("tab"));
    run(&mut session, &testing::InputScript::new().key("shift-tab"));
    run(&mut session, &testing::InputScript::new().key("shift-tab"));
    // 回到初始「取消」。遮罩点击（dismiss_on_outside_press(false)）不关闭、不产生消息。
    let log_before_mask = session.state().log.clone();
    run(
        &mut session,
        &testing::InputScript::new().click(away.0, away.1),
    );
    assert!(session.state().dialog_open, "遮罩点击不关闭 Dialog");
    assert_eq!(
        session.state().log,
        log_before_mask,
        "遮罩点击不产生关闭消息"
    );

    // ===== 5) Tab 到「删除」（动作行最后一个 = 破坏性动作）Enter 确认 → 删除 + 危险 Toast =====
    run(&mut session, &testing::InputScript::new().key("tab"));
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().log.contains(&"dialog:confirm".to_owned()),
        "Tab 到「删除」Enter 确认：{:?}",
        session.state().log
    );
    assert!(session.state().deleted, "确认删除后记录已删除");
    assert!(!session.state().dialog_open, "确认后 Dialog 关闭");
    assert_eq!(session.state().record_title(), "已删除：季度报告.pdf");
    // 确认后焦点归还「删除…」触发器：Tab 到 Toast「撤销」动作（Toast 按钮追加在窗口焦点顺序末尾）。
    run(&mut session, &testing::InputScript::new().key("tab"));
    run(&mut session, &testing::InputScript::new().key("enter"));
    assert!(
        session.state().log.contains(&"toast:undo".to_owned()),
        "Tab 到 Toast「撤销」动作 Enter 恢复记录：{:?}",
        session.state().log
    );
    assert!(!session.state().deleted, "撤销后记录恢复");
    assert_eq!(session.state().record_title(), "季度报告.pdf");

    // ===== 6) Toast 栈：归档 Toast 仍在；删除 Toast 已按 ActionTriggered 移除；恢复 Toast 出现 =====
    session
        .advance_clock(Duration::from_millis(20))
        .expect("推进时钟");
    let final_capture = session.capture().expect("最终捕获");
    let toasts = toast_ids(&final_capture);
    assert!(
        toasts.iter().any(|path| path == "toast-item:1"),
        "归档 Toast（id=1）仍在栈中：{toasts:?}"
    );
    assert!(
        !toasts.iter().any(|path| path == "toast-item:2"),
        "撤销激活后删除 Toast（id=2）按 ActionTriggered 移除：{toasts:?}"
    );
    assert!(
        toasts.iter().any(|path| path == "toast-item:3"),
        "恢复成功 Toast（id=3）出现：{toasts:?}"
    );
    let log = &session.state().log;
    assert!(
        log.iter().any(|line| line.starts_with("toast:removed:2:")),
        "Toast 2 移除通知进入日志：{log:?}"
    );
    assert!(
        !log.iter().any(|line| line.starts_with("toast:removed:1:")),
        "归档 Toast 未被误移除：{log:?}"
    );
    // 最终页面无模态/非模态弹层（只剩 Toast 条目）。
    assert!(
        overlay_paths(&final_capture)
            .iter()
            .all(|path| path.starts_with("toast-item:")),
        "Popover/Menu/Dialog 均已关闭，只剩 Toast：{:?}",
        overlay_paths(&final_capture)
    );
}
