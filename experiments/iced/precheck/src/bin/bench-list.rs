//! 列表构建基准：证明 iced 内置 scrollable 不做虚拟化，整列的构建与布局成本随总项数线性增长。
//!
//! 数值来自 debug 构建与 tiny-skia 无头渲染器，只用于说明量级与线性趋势，
//! 不作为性能预算。预算是 M3 擂台/工程基座在 release 构建上测出来的。

use std::path::PathBuf;
use std::time::Instant;

use iced::advanced::renderer::Headless;
use iced::widget::{column, container, scrollable, text};
use iced::{Element, Font, Length, Pixels, Size, Theme};
use iced_test::core::time::Instant as IcedInstant;
use iced_test::futures::futures::executor::block_on;
use iced_test::renderer::Renderer;
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface;

use iced_precheck::ProbeMessage;
use iced_precheck::pages::{Page, view};

fn rows(count: usize) -> Element<'static, ProbeMessage> {
    let items = (0..count).map(|index| {
        container(text(format!("Item {index}")).size(14))
            .width(Length::Fill)
            .height(Length::Fixed(32.0))
            .padding([0, 8])
            .into()
    });
    column(items).into()
}

fn time_build(element: Element<'static, ProbeMessage>, renderer: &mut Renderer) -> f64 {
    let start = Instant::now();
    let mut ui = UserInterface::<ProbeMessage, Theme, Renderer>::build(
        element,
        Size::new(480.0, 380.0),
        user_interface::Cache::default(),
        renderer,
    );
    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
    let mut messages = Vec::new();
    let _ = ui.update(
        &[iced::Event::Window(iced::window::Event::RedrawRequested(
            IcedInstant::now(),
        ))],
        iced::mouse::Cursor::Unavailable,
        renderer,
        &mut iced_test::core::clipboard::Null,
        &mut messages,
    );
    elapsed
}

/// 取样本中位数，降低 debug 构建的调度噪声。
fn median(samples: &[f64]) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

fn main() {
    let mut renderer = block_on(<Renderer as Headless>::new(
        Font::with_name(iced_precheck::DEFAULT_FONT),
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("tiny-skia 无头渲染器");

    // 先做一次热身构建，把字体系统初始化与字形缓存的一次性成本排除在比较之外。
    let _ = time_build(
        scrollable(rows(10)).height(Length::Fixed(280.0)).into(),
        &mut renderer,
    );

    let mut report = serde_json::Map::new();
    for count in [100usize, 1_000, 10_000] {
        // 每个规模连续测五次，取中位数，降低调度噪声。
        let mut samples = Vec::new();
        for _ in 0..5 {
            let element = scrollable(rows(count)).height(Length::Fixed(280.0)).into();
            samples.push(time_build(element, &mut renderer));
        }
        let ms = median(&samples);
        report.insert(
            format!("non_virtualized_{count}"),
            serde_json::json!({ "items": count, "samples_ms": samples, "representative_ms": ms }),
        );
        println!("non-virtualized {count} items: {ms:.2} ms (samples={samples:?})");
    }

    let mut samples = Vec::new();
    for _ in 0..5 {
        let virtual_view = view(Page::VirtualList, 0.0);
        samples.push(time_build(virtual_view, &mut renderer));
    }
    let ms = median(&samples);
    report.insert(
        "virtualized_prototype".to_owned(),
        serde_json::json!({
            "logical_items": 10_000,
            "realized_items": 12,
            "samples_ms": samples,
            "representative_ms": ms,
        }),
    );
    println!("virtualized prototype (10k logical, ~12 realized): {ms:.2} ms (samples={samples:?})");

    let json = serde_json::json!({
        "renderer": "tiny-skia",
        "profile": "debug",
        "note": "只测构建+一次 RedrawRequested 的耗时，含文本段落创建与布局；用于比较线性趋势，不作为预算。",
        "results": serde_json::Value::Object(report),
    });
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/list-bench.json");
    iced_precheck::harness::write_json(&path, &json).unwrap();
}
