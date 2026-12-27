//! 视图宿主公开入口的纯 CPU 测试：错误在开窗前返回（不挂载窗口），发送句柄的类型约束。

#![allow(clippy::items_after_statements)]

use std::path::PathBuf;
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::motion::{ReducedMotion, StandardTransition};
use gelv_ui::runtime::MessageSender;
use gelv_ui::{Element, Host, Theme, UiScale, ViewHost};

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

#[allow(dead_code)] // 测试只把 Msg 用作消息类型参数与闭包标注，不构造所有变体。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
}

#[test]
fn message_sender_is_clone_and_send_sync_for_send_messages() {
    fn assert_clone<T: Clone>() {}
    fn assert_send_sync<T: Send + Sync>() {}
    assert_clone::<MessageSender<Msg>>();
    assert_send_sync::<MessageSender<Msg>>();
    // 非 Send 消息的发送句柄只在 UI 线程使用（类型层面 M 不 Send 时不会自动 Send+Sync）。
    fn assert_clone_any<T: Clone>() {}
    assert_clone_any::<MessageSender<std::rc::Rc<()>>>();
}

#[test]
fn view_host_rejects_invalid_app_scale_before_opening_a_window() {
    let host = ViewHost::new(
        theme(),
        0_u32,
        |_state: &u32| Element::<Msg>::from(gelv_ui::Box::new()),
        |_state: &mut u32, _message: Msg, _sender: &MessageSender<Msg>| {},
    )
    .with_app_scale(0.0);
    let error = host.run().expect_err("0 缩放必须在开窗前被拒绝");
    assert!(error.message().contains("应用缩放"), "{}", error.message());
    let host = ViewHost::new(
        theme(),
        0_u32,
        |_state: &u32| Element::<Msg>::from(gelv_ui::Box::new()),
        |_state: &mut u32, _message: Msg, _sender: &MessageSender<Msg>| {},
    )
    .with_app_scale(f32::NAN);
    assert!(host.run().is_err());
    let host = ViewHost::new(
        theme(),
        0_u32,
        |_state: &u32| Element::<Msg>::from(gelv_ui::Box::new()),
        |_state: &mut u32, _message: Msg, _sender: &MessageSender<Msg>| {},
    )
    .with_app_scale(-1.0);
    assert!(host.run().is_err());
}

#[test]
fn view_host_rejects_initial_author_diagnostic_without_opening_a_window() {
    let host = ViewHost::new(
        theme(),
        0_u32,
        |_state: &u32| -> Element<Msg> { Element::diagnostic("作者错误：初始视图非法") },
        |_state: &mut u32, _message: Msg, _sender: &MessageSender<Msg>| {},
    );
    let error = host.run().expect_err("初始视图诊断必须在开窗前返回 Err");
    assert!(
        error.message().contains("作者错误：初始视图非法"),
        "{}",
        error.message()
    );
    // 空白诊断消息也必须有可读兜底。
    let host = ViewHost::new(
        theme(),
        0_u32,
        |_state: &u32| -> Element<Msg> { Element::diagnostic("   ") },
        |_state: &mut u32, _message: Msg, _sender: &MessageSender<Msg>| {},
    );
    let error = host.run().expect_err("空白诊断");
    assert!(
        error.message().contains("诊断消息为空"),
        "{}",
        error.message()
    );
}

#[test]
fn view_host_builders_accept_clock_and_reduced_motion_without_panicking() {
    let clock: Arc<dyn gelv_ui::Clock + Send + Sync> = Arc::new(gelv_ui::ManualClock::new());
    let host = ViewHost::new(
        theme(),
        0_u32,
        |_state: &u32| Element::<Msg>::from(gelv_ui::Box::new()),
        |_state: &mut u32, _message: Msg, _sender: &MessageSender<Msg>| {},
    )
    .with_app_scale(0.0) // 非法缩放仍在 run 时报错，builder 不 panic
    .with_clock(clock)
    .with_reduced_motion(ReducedMotion::Reduced);
    let error = host.run().expect_err("非法缩放在 run 时报错");
    assert!(error.message().contains("应用缩放"));
    let _ = StandardTransition::Hover;
    let _ = UiScale::ONE;
    let _ = Host::new(theme(), gelv_ui::Box::new());
}
