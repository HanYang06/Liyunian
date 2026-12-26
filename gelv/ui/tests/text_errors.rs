#![allow(clippy::doc_markdown, clippy::cast_precision_loss)]
//! 文本适配层的错误路径：主字体族不可用时返回 UiError（不 panic、不静默换成系统字体）。
//!
//! 一个测试二进制只能 `application().run` 一次，因此单独成文件（本文件只有一个启动窗口的测试）。

use gelv_theme::ThemeProfile;
use gelv_ui::geometry::Point;
use gelv_ui::testing::{self, TextLineFixture, TextRenderCase, TextRunFixture};
use gelv_ui::{Box, UiScale, tokens};

#[test]
fn unavailable_primary_family_is_a_clean_error() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("真实主题必须能准备");
    let case = TextRenderCase {
        name: "unknown-family".to_string(),
        theme,
        ui_scale: UiScale::ONE,
        scene: Box::new().background(tokens::BG_CANVAS),
        lines: vec![TextLineFixture {
            runs: vec![TextRunFixture {
                text: "x".to_string(),
                family: "No Such Family".to_string(),
                weight: 400,
                color: tokens::TEXT_PRIMARY,
                emoji: false,
            }],
        }],
        font_size: 14.0,
        line_height: 22.0,
        origin: Point::new(24.0, 24.0),
        clip: None,
    };
    let error = testing::render_text_cases(vec![case])
        .expect_err("不可用字体族必须报错，而不是 panic 或回落系统字体");
    let message = error.to_string();
    assert!(message.contains("字体族不可用"), "{message}");
    assert!(message.contains("No Such Family"), "{message}");
    assert!(message.contains("第 0 行第 0 个 run"), "{message}");
}
