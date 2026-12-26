//! Arena 状态机与自建撤销栈的无头单元测试。

use gelv_theme::ThemeProfile;
use iced_arena::app::AppState;
use iced_arena::model::{EditField, Scene};
use iced_arena::page::Message;

#[test]
fn edit_field_history_records_undo_redo() {
    let mut field = EditField::new("");
    field.set("a".to_owned());
    field.set("ab".to_owned());
    field.set("abc".to_owned());
    assert_eq!(field.undo_depth(), 3);
    assert!(field.undo());
    assert_eq!(field.value, "ab");
    assert!(field.undo());
    assert_eq!(field.value, "a");
    assert!(field.redo());
    assert_eq!(field.value, "ab");
    // 新编辑清空重做栈。
    field.set("xy".to_owned());
    assert_eq!(field.redo_depth(), 0);
    assert_eq!(field.value, "xy");
    // 无变化不压栈。
    let depth = field.undo_depth();
    field.set("xy".to_owned());
    assert_eq!(field.undo_depth(), depth);
}

#[test]
fn state_machine_undo_redo_and_overlays() {
    let mut state = AppState::new(ThemeProfile::Light, Scene::Workspace).expect("主题应能准备");
    let initial = state.model.capture.value.clone();
    let base_depth = state.model.capture.undo_depth();
    state.apply(Message::CaptureChanged(format!("{initial}！")));
    state.apply(Message::CaptureChanged(format!("{initial}！！")));
    assert_eq!(state.model.capture.undo_depth(), base_depth + 2);
    state.apply(Message::Key(
        iced::keyboard::Key::Character("z".into()),
        iced::keyboard::Modifiers::COMMAND,
    ));
    assert_eq!(state.model.capture.value, format!("{initial}！"));
    state.apply(Message::Key(
        iced::keyboard::Key::Character("z".into()),
        iced::keyboard::Modifiers::COMMAND | iced::keyboard::Modifiers::SHIFT,
    ));
    assert_eq!(state.model.capture.value, format!("{initial}！！"));

    // 命令面板打开、下移、执行“切换主题”。
    state.apply(Message::OpenPalette);
    assert!(state.model.palette_open);
    state.apply(Message::PalettePick(2));
    assert_eq!(state.theme().profile, ThemeProfile::Dark);
    assert!(!state.model.palette_open);
    // 模态与 Esc。
    state.apply(Message::OpenModal);
    assert!(state.model.modal_open);
    state.apply(Message::Key(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
    ));
    assert!(!state.model.modal_open);
}

#[test]
fn virtual_list_jump_keeps_realization_bounded() {
    let mut state = AppState::new(ThemeProfile::Light, Scene::Workspace).expect("主题应能准备");
    let action = state.apply(Message::PalettePick(4));
    assert!(matches!(action, iced_arena::app::AppAction::ScrollInbox(_)));
    let row_height = state.theme().dp(iced_arena::tokens::CONTROL_LG)
        + state.theme().dp(iced_arena::tokens::SPACE_6)
        + state.theme().dp(iced_arena::tokens::SPACE_1);
    let metrics = iced_arena::page::Metrics::compute(
        state.theme(),
        &state.model,
        iced_arena::harness::logical_size(1.0),
    );
    assert_eq!(metrics.first_row, 9000);
    assert!(
        metrics.rows_realized > 0 && metrics.rows_realized < 30,
        "rows_realized={}",
        metrics.rows_realized
    );
    assert!(state.model.inbox_offset >= 9000.0 * row_height - 0.01);
}
