//! 布局与测量的无头几何探针。
//!
//! 用 iced_test::Simulator 构建页面并读取 widget 的最终逻辑矩形，记录到
//! evidence/logs/layout-geometry.json，供预检记录引用。

use std::path::PathBuf;

use iced::advanced::widget::Id;
use iced::{Font, Pixels, Rectangle, Settings};
use iced_test::simulator::Simulator;

use iced_precheck::ProbeMessage;
use iced_precheck::pages::{Page, view};

fn settings() -> Settings {
    Settings {
        default_font: Font::with_name(iced_precheck::DEFAULT_FONT),
        default_text_size: Pixels(16.0),
        ..Settings::default()
    }
}

fn simulator(page: Page) -> Simulator<'static, ProbeMessage> {
    Simulator::with_size(settings(), page.size(), view(page, 0.0))
}

fn bounds(ui: &mut Simulator<'static, ProbeMessage>, id: &'static str) -> Rectangle {
    let target = ui
        .find(Id::from(id))
        .unwrap_or_else(|error| panic!("找不到 id={id}: {error:?}"));
    target.bounds()
}

fn rect_json(rect: Rectangle) -> serde_json::Value {
    serde_json::json!({
        "x": rect.x,
        "y": rect.y,
        "width": rect.width,
        "height": rect.height,
    })
}

#[test]
fn layout_geometry_probe() {
    let mut ui = simulator(Page::Layout);

    let fixed100 = bounds(&mut ui, "fixed100");
    let fill2 = bounds(&mut ui, "fill2");
    let fill3 = bounds(&mut ui, "fill3");
    let fixed120 = bounds(&mut ui, "fixed120");
    let pad_border = bounds(&mut ui, "pad-border");
    let inner_border = bounds(&mut ui, "inner-border");
    let max_width = bounds(&mut ui, "max-width");
    let text_wrap = bounds(&mut ui, "text-wrap-box");

    // 固定项与间距之外，剩余空间按 2:3 分给 FillPortion 子项。
    assert!(
        (fixed100.width - 100.0).abs() < 0.01,
        "fixed100={fixed100:?}"
    );
    assert!(
        (fixed120.width - 120.0).abs() < 0.01,
        "fixed120={fixed120:?}"
    );
    assert!((fill2.width - 108.0).abs() < 0.01, "fill2={fill2:?}");
    assert!((fill3.width - 162.0).abs() < 0.01, "fill3={fill3:?}");
    assert!((fill2.x - 130.0).abs() < 0.01, "fill2.x={}", fill2.x);
    assert!((fill3.x - 248.0).abs() < 0.01, "fill3.x={}", fill3.x);
    assert!(
        (fixed120.x - 420.0).abs() < 0.01,
        "fixed120.x={}",
        fixed120.x
    );

    // iced 的容器边框只参与绘制，不把内容内边距推开：子项相对父容器偏移 10（padding），不是 14（padding+border）。
    assert!((inner_border.x - pad_border.x - 10.0).abs() < 0.01);
    assert!((inner_border.y - pad_border.y - 10.0).abs() < 0.01);
    assert!((inner_border.width - 40.0).abs() < 0.01);

    // max_width 存在并生效；iced 没有 min_width，也没有 margin。
    assert!(
        (max_width.width - 300.0).abs() < 0.01,
        "max_width={max_width:?}"
    );

    // 文本换行后的测量高度：由排版层给出，并被布局消费。
    assert!(text_wrap.height > 20.0, "text_wrap={text_wrap:?}");
    assert!(
        (text_wrap.width - 160.0).abs() < 0.01,
        "text_wrap={text_wrap:?}"
    );

    let report = serde_json::json!({
        "page": "layout",
        "viewport": { "width": Page::Layout.size().width, "height": Page::Layout.size().height },
        "fixed100": rect_json(fixed100),
        "fill2": rect_json(fill2),
        "fill3": rect_json(fill3),
        "fixed120": rect_json(fixed120),
        "pad_border": rect_json(pad_border),
        "inner_border": rect_json(inner_border),
        "inner_offset": {
            "x": inner_border.x - pad_border.x,
            "y": inner_border.y - pad_border.y,
            "container_padding": 10.0,
            "container_border_width": 4.0,
        },
        "max_width": rect_json(max_width),
        "text_wrap_box": rect_json(text_wrap),
    });
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/layout-geometry.json");
    iced_precheck::harness::write_json(&path, &report).expect("写入几何证据");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[test]
fn shadow_does_not_change_layout_and_child_is_clamped() {
    // 阴影不进入布局矩形。
    let mut ui = simulator(Page::Shadows);
    let single = bounds(&mut ui, "shadow-single");
    let clip = bounds(&mut ui, "shadow-clip");
    assert!((single.width - 200.0).abs() < 0.01);
    assert!((single.height - 80.0).abs() < 0.01);
    assert!((clip.width - 200.0).abs() < 0.01);
    assert!((clip.height - 80.0).abs() < 0.01);

    // 子项声明 Fixed(160x160)，但父容器 Fixed(120x80)；iced 的布局会把它夹到父约束内。
    let mut ui = simulator(Page::RoundedClip);
    let card = bounds(&mut ui, "clip-overflow");
    let child = bounds(&mut ui, "overflow-child");
    assert!((card.width - 120.0).abs() < 0.01);
    assert!((child.width - 120.0).abs() < 0.01, "child={child:?}");
    assert!((child.height - 80.0).abs() < 0.01, "child={child:?}");

    let report = serde_json::json!({
        "shadow_single": rect_json(single),
        "shadow_clip": rect_json(clip),
        "clip_overflow_card": rect_json(card),
        "overflow_child_declared_160x160_actual": rect_json(child),
    });
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/layout-overflow.json");
    iced_precheck::harness::write_json(&path, &report).expect("写入几何证据");
}

#[test]
fn typography_geometry_probe() {
    let mut ui = simulator(Page::Typography);
    let wrap_cn = bounds(&mut ui, "wrap-cn");
    let wrap_url = bounds(&mut ui, "wrap-url");

    let report = serde_json::json!({
        "viewport": { "width": Page::Typography.size().width, "height": Page::Typography.size().height },
        "wrap_cn": rect_json(wrap_cn),
        "wrap_url": rect_json(wrap_url),
        "note": "容器宽度固定（300/220），高度由 cosmic-text 排版结果决定",
    });
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/typography-geometry.json");
    iced_precheck::harness::write_json(&path, &report).expect("写入几何证据");
    assert!(wrap_cn.height > 40.0, "wrap_cn={wrap_cn:?}");
    assert!(wrap_url.height > 20.0, "wrap_url={wrap_url:?}");
}
