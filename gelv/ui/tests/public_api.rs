#![allow(clippy::doc_markdown)]
//! 公开 API 的纯值测试（不弹窗）：token 句柄、UiScale、可注入时钟与公共原语构造器形状。

use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Length, Token};
use gelv_ui::testing;
use gelv_ui::{Box, Clock, ManualClock, SizeRule, SystemClock, UiScale, tokens};

#[test]
fn token_handles_are_typed_and_address_real_roles() {
    // 句柄的 key 是角色 key；在真实主题快照里可按句柄取值。
    assert_eq!(tokens::BG_CANVAS.key(), "color.bg.canvas");
    assert_eq!(tokens::SPACE_10.key(), "space.10");
    assert_eq!(tokens::RADIUS_FULL.key(), "radius.full");
    assert_eq!(tokens::FONT_EMOJI.key(), "font.emoji");
    assert_eq!(tokens::TYPE_BODY.key(), "type.body");
    assert_eq!(tokens::ELEVATION_MODAL.key(), "elevation.modal");
    let theme = testing::repository_theme(ThemeProfile::Light).expect("真实主题可准备");
    let snapshot = theme.snapshot();
    // 颜色、长度、字体角色都能从快照取到（类型由句柄保证）。
    let canvas: Color = snapshot.get(tokens::BG_CANVAS);
    assert!(canvas.a() > 0.0);
    let space: Length = snapshot.get(tokens::SPACE_10);
    assert!((space.dp() - 96.0).abs() < f64::EPSILON);
    let stack = snapshot.get(tokens::FONT_UI);
    assert_eq!(
        stack.families().first().map(gelv_token::FontFamily::name),
        Some("Inter")
    );
}

#[test]
fn ui_scale_is_single_effective_value_from_system_and_app() {
    let from_app = UiScale::from_app_scale(1.25, 1.5).expect("合法缩放");
    assert!((from_app.effective() - 1.875).abs() < 1e-6);
    assert!((from_app.app_scale(1.25) - 1.5).abs() < 1e-6);
    assert_eq!(UiScale::default(), UiScale::ONE);
    assert!(UiScale::new(0.0).is_err());
    assert!(UiScale::from_app_scale(f32::NAN, 1.0).is_err());
}

#[test]
fn manual_clock_advances_without_waiting_for_real_time() {
    let clock = ManualClock::new();
    assert_eq!(clock.now(), Duration::ZERO);
    clock.advance(Duration::from_millis(16));
    clock.advance(Duration::from_millis(24));
    assert_eq!(clock.now(), Duration::from_millis(40));
    // 通过 trait 对象使用，动效运行时只依赖 Clock。
    let dynamic: &dyn Clock = &clock;
    assert_eq!(dynamic.now(), Duration::from_millis(40));
    let system = SystemClock::new();
    let first = system.now();
    let second = system.now();
    assert!(second >= first);
}

#[test]
fn box_builder_accepts_only_typed_token_handles() {
    let chip = Box::new()
        .offset(tokens::SPACE_3, tokens::SPACE_3)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(tokens::ACCENT_DEFAULT)
        .radius(tokens::RADIUS_3);
    let card = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_4)
        .background(tokens::BG_SURFACE)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .radius(tokens::RADIUS_5)
        .clip(true)
        .child(chip);
    let scene = Box::new().background(tokens::BG_CANVAS).children([card]);
    // 公开构造器是纯数据构造，不读文件、不接触底座；真正绘制由 Host / 测试环境完成。
    let _ = scene;
    assert_eq!(
        SizeRule::fixed(tokens::SPACE_3),
        SizeRule::Fixed(tokens::SPACE_3)
    );
    // 任意角色 key 也可以作为句柄（动态句柄仍走 Token<T> 类型，不是裸值入口）。
    let dynamic: Token<Color> = Token::new("color.accent.default");
    assert_eq!(dynamic.key(), "color.accent.default");
}
