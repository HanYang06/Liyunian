//! 文本输入双绑定挂载诊断（独立测试二进制）：同一个 `TextInputState` 被两个已挂载输入控件共享时，
//! 首帧挂载检查在开窗前以可读 `UiError` 失败（不留下窗口）。

use std::sync::Arc;

use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::ViewSession;
use gelv_ui::{
    Element, ManualClock, MessageSender, SizeRule, TextInput, TextInputState, Theme, UiScale,
    VStack,
};

fn theme() -> Theme {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("themes");
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

#[derive(Clone)]
struct AppState {
    shared: TextInputState,
}

fn view(state: &AppState) -> Element<&'static str> {
    let input = || -> Element<&'static str> {
        TextInput::new(state.shared.clone())
            .on_change("change")
            .into()
    };
    Element::from(
        VStack::<&'static str>::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(input())
            .child(input()),
    )
}

fn update(_state: &mut AppState, _message: &'static str, _sender: &MessageSender<&'static str>) {}

#[test]
fn duplicate_text_input_binding_fails_mount_check_before_window_opens() {
    let shared = TextInputState::single_line();
    let state = AppState { shared };
    let result = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        state,
        view,
        update,
    );
    let error = result.err().expect("双绑定必须在开窗前失败");
    assert!(
        error.message().contains("TextInputState 同时被")
            && error.message().contains("一个缓冲区只能有一个可编辑控件"),
        "挂载诊断文案：{}",
        error.message()
    );
}
