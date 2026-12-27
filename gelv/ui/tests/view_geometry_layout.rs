//! ViewGeometry 真实窗口测试（布局根）：HStack/VStack/Grid/Spacer/Adaptive/SplitPane + Text 叶的
//! 元素身份路径、盒几何、基线、裁剪继承、Adaptive 只报告选中方案（宽/窄切换）与 SplitPane 窗格/合成分隔条。
//! 使用一个 ViewSession（一个测试二进制只启动一次 GPUI 应用），并验证失败产物仍可写。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_precision_loss,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewNodeKind, ViewSession};
use gelv_ui::{
    Adaptive, Box, Element, Grid, GridTrack, HStack, ManualClock, MessageSender, SizeRule, Spacer,
    SplitDirection, SplitPane, SplitRatio, SplitState, Text, TextTone, UiScale, VStack, tokens,
};

#[track_caller]
fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "实际 {actual}，期望 {expected}"
    );
}

#[derive(Clone)]
struct State {
    count: u32,
    narrow: bool,
    split: SplitState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            count: 0,
            narrow: false,
            split: SplitState::new(SplitRatio::percent(40)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
    Narrow,
}

/// 布局根：VStack[标题, 正文, HStack(Text/Spacer/Text/裁剪 Box 子盒), Grid, Adaptive, SplitPane]。
fn view(state: &State) -> Element<Msg> {
    let adaptive_width = if state.narrow {
        SizeRule::fixed(tokens::SPACE_9)
    } else {
        SizeRule::fill(FillWeight::ONE)
    };
    let header: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::label("状态"))
        .child(Spacer::new())
        .child(Text::caption("就绪").tone(TextTone::Muted))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .clip(true)
                .background(tokens::BG_SUBTLE)
                .child(
                    Box::new()
                        .offset(tokens::SPACE_5, tokens::SPACE_5)
                        .width(SizeRule::fixed(tokens::SPACE_7))
                        .height(SizeRule::fixed(tokens::SPACE_7))
                        .background(tokens::ACCENT_DEFAULT),
                ),
        )
        .into();
    let table: Element<Msg> = Grid::new()
        .columns([GridTrack::fixed(tokens::SPACE_9), GridTrack::fraction(1)])
        .column_gap(tokens::SPACE_2)
        .row_gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::caption("名称"))
        .child(Text::caption("值"))
        .into();
    let adaptive: Element<Msg> = Adaptive::new()
        .compact(Text::body("紧凑布局"))
        .medium(Text::body("中等布局"))
        .expanded(Text::body("宽屏布局"))
        .width(adaptive_width)
        .height(SizeRule::fixed(tokens::SPACE_8))
        .into();
    let split: Element<Msg> = SplitPane::new(SplitDirection::Horizontal, state.split.clone())
        .first(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .background(tokens::BG_SURFACE),
        )
        .second(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .background(tokens::BG_SUBTLE),
        )
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .into();
    VStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(Text::title(format!("布局几何 {}", state.count)))
        .child(Text::body(format!("消息计数：{}", state.count)))
        .child(header)
        .child(table)
        .child(adaptive)
        .child(split)
        .into()
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Inc => state.count += 1,
        Msg::Narrow => state.narrow = true,
    }
}

#[test]
fn view_geometry_layout_root_reports_identity_paths_text_leaves_adaptive_and_split() {
    let light = testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        light,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("布局根 ViewSession 应能打开真实窗口并稳定首帧");
    assert_eq!(session.state().count, 0);

    // 初始状态：Adaptive 宽 = 根内容宽度（>1024dp）→ Expanded 方案（第 3 个，身份路径 /4/2）。
    let initial = session.capture().expect("布局根捕获应成功");
    // 运行时语义快照已接入：静态文本、Adaptive 选中方案与 SplitPane 分隔条都进语义树。
    let semantics = initial
        .semantics
        .as_ref()
        .expect("布局根应有语义快照（runtime-uia 已接入）");
    assert_eq!(
        semantics
            .node("window")
            .and_then(|node| node.name.as_deref()),
        Some("格律应用")
    );
    assert_eq!(
        semantics
            .node("window/text-1")
            .and_then(|node| node.name.as_deref()),
        Some("布局几何 0")
    );
    assert_eq!(
        semantics
            .node("window/text-7")
            .and_then(|node| node.name.as_deref()),
        Some("宽屏布局"),
        "Adaptive 只保留选中方案（Expanded）的语义子树"
    );
    assert!(
        !semantics
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("紧凑布局")
                || node.name.as_deref() == Some("中等布局")),
        "未选 Adaptive 方案不进入语义树"
    );
    let separator = semantics
        .node("window/separator-1")
        .expect("分隔条语义节点");
    assert_eq!(separator.role, gelv_ui::semantics::Role::Separator);
    assert_eq!(separator.name.as_deref(), Some("调整窗格大小"));
    assert!(separator.bounds.is_some(), "分隔条有最终布局 bounds");
    assert!(initial.geometry.overlays().is_empty());
    let geometry = &initial.geometry;
    let system_scale = f64::from(geometry.system_scale());
    let app_scale = f64::from(geometry.ui_scale()) / system_scale;
    let viewport = geometry.viewport_logical();
    let expected_width = viewport.width / app_scale;
    let expected_height = viewport.height / app_scale;

    // 元素身份路径（先序）：布局/Box 子项 /i，Adaptive 只含选中方案 /4/2，SplitPane 分隔条 /5#divider。
    let paths: Vec<&str> = geometry
        .nodes()
        .iter()
        .map(|node| node.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            "/",
            "/0",
            "/1",
            "/2",
            "/2/0",
            "/2/1",
            "/2/2",
            "/2/3",
            "/2/3/0",
            "/3",
            "/3/0",
            "/3/1",
            "/4",
            "/4/2",
            "/5",
            "/5/0",
            "/5/1",
            "/5#divider",
        ],
        "布局根元素身份路径与顺序"
    );
    assert_eq!(geometry.node("/").expect("根").kind, ViewNodeKind::Box);
    for path in ["/0", "/1", "/2/0", "/2/2", "/3/0", "/3/1", "/4/2"] {
        assert_eq!(
            geometry.node(path).expect("文本节点").kind,
            ViewNodeKind::Text,
            "{path} 应为 Text 叶"
        );
    }
    assert_eq!(
        geometry.node("/2/1").expect("Spacer").kind,
        ViewNodeKind::Box
    );
    assert_eq!(
        geometry.node("/5#divider").expect("分隔条").kind,
        ViewNodeKind::Divider
    );

    // 根 VStack 铺满有效 dp 视口（与 capture 的物理像素/逻辑 dp 口径一致）。
    let root = geometry.node("/").expect("根几何");
    approx(root.border_box.origin.x, 0.0);
    approx(root.border_box.origin.y, 0.0);
    approx(root.border_box.size.width, expected_width);
    approx(root.border_box.size.height, expected_height);
    approx(root.content_box.origin.x, root.border_box.origin.x);
    approx(root.content_box.size.width, root.border_box.size.width);

    // 文本叶：布局内容框/基线（有内容基线）、无自身 clip；兄弟按 VStack 顺序向下排布。
    let title = geometry.node("/0").expect("标题");
    let body = geometry.node("/1").expect("正文");
    let header = geometry.node("/2").expect("HStack");
    let table = geometry.node("/3").expect("Grid");
    let adaptive = geometry.node("/4").expect("Adaptive");
    let split = geometry.node("/5").expect("SplitPane");
    assert!(title.border_box.size.height > 0.0 && title.border_box.size.width > 0.0);
    assert!(title.has_baseline, "Text 叶应有内容基线");
    assert!(title.baseline >= title.border_box.origin.y);
    assert!(title.baseline <= title.border_box.origin.y + title.border_box.size.height);
    assert!(title.clip_rect.is_none() && title.effective_clip.is_none());
    assert!(title.border_box.origin.y < body.border_box.origin.y);
    assert!(body.border_box.origin.y < header.border_box.origin.y);
    assert!(header.border_box.origin.y < table.border_box.origin.y);
    assert!(table.border_box.origin.y < adaptive.border_box.origin.y);
    assert!(adaptive.border_box.origin.y < split.border_box.origin.y);
    approx(header.border_box.size.width, expected_width);
    approx(table.border_box.size.width, expected_width);
    approx(adaptive.border_box.size.width, expected_width);
    approx(split.border_box.size.width, expected_width);

    // HStack：Text label（/2/0）、Spacer（/2/1）、Text caption（/2/2）、裁剪 Box（/2/3 + 子盒 /2/3/0）。
    let label = geometry.node("/2/0").expect("label");
    let caption = geometry.node("/2/2").expect("caption");
    let clip_box = geometry.node("/2/3").expect("裁剪 Box");
    let clipped_child = geometry.node("/2/3/0").expect("裁剪 Box 子盒");
    approx(label.border_box.origin.x, header.content_box.origin.x);
    assert!(caption.border_box.origin.x > label.border_box.origin.x);
    assert!(clip_box.border_box.origin.x > caption.border_box.origin.x);
    approx(clip_box.border_box.size.width, 32.0);
    approx(clip_box.border_box.size.height, 32.0);
    assert_eq!(
        clip_box.clip_rect,
        Some(clip_box.padding_box),
        "clip 矩形是 padding box"
    );
    assert_eq!(
        clip_box.effective_clip,
        Some(clip_box.padding_box),
        "根自身有效裁剪是 padding box"
    );
    approx(
        clipped_child.border_box.origin.x,
        clip_box.content_box.origin.x + 16.0,
    );
    approx(
        clipped_child.border_box.origin.y,
        clip_box.content_box.origin.y + 16.0,
    );
    assert_eq!(
        clipped_child.effective_clip,
        Some(clip_box.padding_box),
        "子盒继承父有效裁剪"
    );

    // Grid：两列（fixed SPACE_9 + fraction 1）；列 gap SPACE_2，第二列起点 = 首列 + 64dp + 4dp。
    let col0 = geometry.node("/3/0").expect("列 0");
    let col1 = geometry.node("/3/1").expect("列 1");
    approx(col0.border_box.origin.x, table.content_box.origin.x);
    approx(
        col1.border_box.origin.x - col0.border_box.origin.x,
        64.0 + 4.0,
    );

    // Adaptive：只报告选中方案；宽视口下为 /4/2（Expanded），未选方案路径不存在。
    assert!(geometry.node("/4/0").is_none(), "未选 Compact 方案不报告");
    assert!(geometry.node("/4/1").is_none(), "未选 Medium 方案不报告");
    let expanded = geometry.node("/4/2").expect("Expanded 方案");
    assert!(expanded.border_box.origin.x >= adaptive.content_box.origin.x);
    assert!(expanded.border_box.origin.y >= adaptive.content_box.origin.y);
    assert!(
        expanded.border_box.origin.y + expanded.border_box.size.height
            <= adaptive.content_box.origin.y + adaptive.content_box.size.height + 1e-6
    );
    approx(adaptive.border_box.size.height, 48.0);

    // SplitPane：两窗格 /5/0、/5/1 与合成分隔条 /5#divider，沿水平轴首尾相接填满内容区。
    let pane0 = geometry.node("/5/0").expect("第一窗格");
    let pane1 = geometry.node("/5/1").expect("第二窗格");
    let divider = geometry.node("/5#divider").expect("分隔条");
    assert!(divider.border_box.size.width > 0.0 && divider.border_box.size.width < 4.0);
    approx(pane0.border_box.origin.x, split.content_box.origin.x);
    approx(pane0.border_box.origin.y, split.content_box.origin.y);
    approx(pane0.border_box.size.height, split.content_box.size.height);
    assert!(
        pane0.border_box.origin.x + pane0.border_box.size.width
            <= divider.border_box.origin.x + 1e-6
    );
    assert!(
        divider.border_box.origin.x + divider.border_box.size.width
            <= pane1.border_box.origin.x + 1e-6
    );
    approx(
        pane1.border_box.origin.x + pane1.border_box.size.width,
        split.content_box.origin.x + split.content_box.size.width,
    );
    assert!(
        pane0.border_box.size.width < pane1.border_box.size.width,
        "初始 40% 第一窗格更窄"
    );

    // 几何 JSON 含新增类别与身份路径。
    let json = geometry.to_json_string();
    assert!(json.contains("\"kind\": \"text\""));
    assert!(json.contains("\"kind\": \"divider\""));
    assert!(json.contains("\"/5#divider\""));

    // 窄化 Adaptive（宽度 fixed SPACE_9=64dp < compact 断点 640dp）：只报告 Compact 方案 /4/0。
    session.sender().send(Msg::Narrow);
    let narrow = session.capture().expect("窄化后捕获");
    assert!(session.state().narrow);
    let narrow_geometry = &narrow.geometry;
    assert!(
        narrow_geometry
            .node("/4/0")
            .is_some_and(|node| node.kind == ViewNodeKind::Text)
    );
    assert!(narrow_geometry.node("/4/1").is_none());
    assert!(narrow_geometry.node("/4/2").is_none(), "旧选中方案不残留");
    let narrow_adaptive = narrow_geometry.node("/4").expect("Adaptive");
    approx(narrow_adaptive.border_box.size.width, 64.0);
    assert!(!narrow_geometry.to_json_string().contains("\"/4/2\""));
    assert!(testing::diff_images(&initial.image, &narrow.image).diff_pixels > 0);
    // 后续 SplitPane 几何不因 Adaptive 方案切换而改变（高度固定）。
    assert_eq!(
        narrow_geometry.node("/5").expect("SplitPane").border_box,
        split.border_box
    );

    // 消息重建：正文文案变化，截图变化；布局几何保持；再捕获仍可读。
    session.sender().send(Msg::Inc);
    let after = session.capture().expect("消息后捕获");
    assert_eq!(session.state().count, 1);
    assert!(testing::diff_images(&narrow.image, &after.image).diff_pixels > 0);
    assert_eq!(
        after.geometry.node("/").expect("根").border_box,
        root.border_box
    );
    assert_eq!(
        after.geometry.node("/5/0").expect("pane0").border_box,
        pane0.border_box
    );
    assert_eq!(after.geometry.nodes().len(), narrow_geometry.nodes().len());

    // 失败产物仍可写（含新几何路径/类别与语义 null 记录）。
    let failure_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target/gelv-ui-failures/view-geometry-layout");
    let _ = std::fs::remove_dir_all(&failure_dir);
    let wrong = CapturedImage::from_rgba(
        after.image.width(),
        after.image.height(),
        vec![0u8; (after.image.width() as usize) * (after.image.height() as usize) * 4],
    );
    let log = vec!["view-geometry layout fixture".to_owned()];
    let diff = after
        .write_failure_artifacts(&failure_dir, &wrong, &log)
        .expect("失败产物写盘");
    assert!(diff.diff_pixels > 0);
    for file in [
        "actual.png",
        "diff.png",
        "geometry.json",
        "semantics.json",
        "report.txt",
    ] {
        assert!(failure_dir.join(file).is_file(), "缺少失败产物 {file}");
    }
    let geometry_json =
        std::fs::read_to_string(failure_dir.join("geometry.json")).expect("geometry.json");
    assert!(geometry_json.contains("\"/4/0\""));
    assert!(geometry_json.contains("\"/5#divider\""));
    assert!(geometry_json.contains("\"kind\": \"divider\""));
    let semantics_json =
        std::fs::read_to_string(failure_dir.join("semantics.json")).expect("semantics.json");
    assert!(
        semantics_json.contains("\"schema\": \"gelv-ui.semantics.v1\""),
        "失败产物写入语义快照 JSON：{semantics_json}"
    );
    let report_text = std::fs::read_to_string(failure_dir.join("report.txt")).expect("report.txt");
    assert!(report_text.contains("diff_pixels:"));
    assert!(report_text.contains("semantics: present"));
    assert!(report_text.contains("view-geometry layout fixture"));
}
