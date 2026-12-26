//! 滚动与 on_scroll 通路的无头探针。
//!
//! 用 Simulator 向 scrollable 投递滚轮事件，检查 Scrollable 的 translation 与 on_scroll 消息。
//! 这验证的是 iced 内置滚动机制（未虚拟化）；虚拟化原型在 pages::virtual_list 与真实窗口探针里。

use std::path::PathBuf;

use iced::advanced::widget::Id;
use iced::widget::{column, container, scrollable, text};
use iced::{Element, Event, Font, Length, Pixels, Point, Settings, Size, mouse};
use iced_test::simulator::Simulator;

use iced_precheck::ProbeMessage;

fn view() -> Element<'static, ProbeMessage> {
    let rows = (0..100).map(|index| {
        container(text(format!("Row {index}")).size(14))
            .width(Length::Fill)
            .height(Length::Fixed(32.0))
            .into()
    });
    container(
        scrollable(column(rows))
            .id("list")
            .height(Length::Fixed(200.0))
            .on_scroll(|viewport| ProbeMessage::Scrolled(viewport.absolute_offset().y)),
    )
    .padding(20)
    .into()
}

#[test]
fn scrollable_wheel_updates_translation_and_reports_viewport() {
    let settings = Settings {
        default_font: Font::with_name(iced_precheck::DEFAULT_FONT),
        default_text_size: Pixels(16.0),
        ..Settings::default()
    };
    let mut ui = Simulator::with_size(settings, Size::new(360.0, 280.0), view());

    // 光标放到 scrollable 内部，再模拟向下滚动 3 行。
    ui.point_at(Point::new(180.0, 100.0));
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: -3.0 },
    })]);

    let target = ui.find(Id::from("list")).expect("找到 scrollable");
    let (translation_y, content_height) = match target {
        iced_test::selector::Target::Scrollable {
            translation,
            content_bounds,
            ..
        } => (translation.y, content_bounds.height),
        other => panic!("期望 Scrollable，得到 {other:?}"),
    };

    let messages: Vec<ProbeMessage> = ui.into_messages().collect();

    let report = serde_json::json!({
        "translation_y": translation_y,
        "content_height": content_height,
        "on_scroll_messages": messages.iter().map(|message| format!("{message:?}")).collect::<Vec<_>>(),
        "note": "内置 scrollable 默认不虚拟化：content_bounds 高度由全部 100 行撑开",
    });
    iced_precheck::harness::write_json(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/scrollable.json"),
        &report,
    )
    .unwrap();

    assert!(
        translation_y.abs() > 0.0,
        "滚轮事件应改变 scrollable 的 translation: {translation_y}"
    );
    assert!(
        content_height >= 3200.0,
        "100 行 × 32dp 的内容高度应全部参与布局: {content_height}"
    );
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, ProbeMessage::Scrolled(offset) if offset.abs() > 0.0)),
        "on_scroll 应收到非零偏移: {messages:?}"
    );
}
