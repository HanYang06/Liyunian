//! ViewSession 真实窗口测试（Text 根）：Text 根几何取自排版尺寸/首行基线，消息改变文案后截图变化。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::doc_markdown
)]

use std::path::PathBuf;
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, ViewNodeKind, ViewSession};
use gelv_ui::{Element, ManualClock, MessageSender, Text, Theme, UiScale};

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

#[derive(Clone)]
struct State {
    title: String,
    updates: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    SetTitle(String),
}

fn view(state: &State) -> Element<Msg> {
    Text::title(state.title.clone()).into()
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::SetTitle(title) => {
            state.title = title;
            state.updates += 1;
        }
    }
}

#[test]
fn view_session_text_root_reports_layout_size_baseline_and_capture_after_message() {
    let light = theme();
    let mut session = ViewSession::new(
        light,
        UiScale::new(1.25).expect("有效缩放 1.25"),
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State {
            title: "会话标题".to_owned(),
            updates: 0,
        },
        view,
        update,
    )
    .expect("Text 根 ViewSession 应能打开真实窗口并稳定首帧");

    let first = session.capture().expect("初始 Text 根捕获");
    // Text 根的最小语义树：Window 根 + 静态文本节点（名称来自文本内容）。
    let semantics = first.semantics.as_ref().expect("Text 根应有最小语义树");
    let ids: Vec<&str> = semantics
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(ids, vec!["window", "window/text-1"]);
    assert_eq!(
        semantics
            .node("window/text-1")
            .and_then(|node| node.name.clone()),
        Some("会话标题".to_owned())
    );
    let nodes = first.geometry.nodes();
    assert_eq!(nodes.len(), 1, "Text 根只有一个几何节点");
    let node = &nodes[0];
    assert_eq!(node.path, "/");
    assert_eq!(node.kind, ViewNodeKind::Text);
    assert_eq!(node.border_box, node.padding_box);
    assert_eq!(node.border_box, node.content_box);
    assert_eq!(node.clip_rect, None);
    assert_eq!(node.effective_clip, None);
    let system_scale = f64::from(first.geometry.system_scale());
    let expected_dp_width = 1280.0 * 1.25 / system_scale;
    assert!(
        (node.border_box.size.width - expected_dp_width).abs() < 1e-6,
        "Text 根排版框宽度应等于 viewport 宽度: {} vs {expected_dp_width}",
        node.border_box.size.width
    );
    assert!(node.border_box.size.height > 0.0, "Text 排版高度非零");
    assert!(node.has_baseline, "Text 根应有首行基线");
    assert!(node.baseline > 0.0 && node.baseline <= node.border_box.size.height);
    assert_eq!(
        first.geometry.image_size(),
        (first.image.width(), first.image.height())
    );
    assert!(first.image.width() > 0 && first.image.height() > 0);
    assert_eq!(session.state().updates, 0);

    // 消息通过真实 sender 入队并在下一次 capture 前重建 Text 根；截图应因文案变化而不同。
    session
        .sender()
        .send(Msg::SetTitle("第二段标题 — 测试文本根重建".to_owned()));
    let second = session.capture().expect("消息后 Text 根捕获");
    assert_eq!(session.state().updates, 1);
    assert_eq!(session.state().title, "第二段标题 — 测试文本根重建");
    assert!(
        testing::diff_images(&first.image, &second.image).diff_pixels > 0,
        "文案变化后 Text 根截图应变化"
    );
    let second_node = &second.geometry.nodes()[0];
    assert_eq!(second_node.kind, ViewNodeKind::Text);
    assert!(second_node.has_baseline);
    assert!(second_node.border_box.size.height > 0.0);
    assert!(
        second
            .geometry
            .to_json_string()
            .contains("\"kind\": \"text\"")
    );
}
