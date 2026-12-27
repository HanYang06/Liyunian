//! M4 真实窗口样例（布局根）：VStack/HStack/Grid/Spacer/Adaptive/SplitPane + Text 组合挂载、首帧渲染、
//! sender 消息重建与状态读回；`ViewSession::capture()` 按元素身份路径报告布局根几何（Text 叶、
//! Adaptive 选中方案、SplitPane 窗格与合成分隔条）。一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_precision_loss,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, ViewNodeKind, ViewSession};
use gelv_ui::{
    Adaptive, Box, Element, Grid, GridTrack, HStack, ManualClock, MessageSender, SizeRule, Spacer,
    SplitDirection, SplitPane, SplitRatio, SplitState, Text, TextTone, UiScale, VStack, tokens,
};

fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "实际 {actual}，期望 {expected}"
    );
}

#[derive(Clone, Default)]
struct State {
    count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
}

/// 布局根视图：VStack 标题/正文 + HStack（Text/Spacer/Text）+ Grid + Adaptive + SplitPane。
fn view(state: &State) -> Element<Msg> {
    let header: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(Text::label("状态"))
        .child(Spacer::new())
        .child(Text::caption("就绪").tone(TextTone::Muted))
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
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .into();
    let split: Element<Msg> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::percent(40)),
    )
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
        .child(Text::title("格律验收样例"))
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
    }
}

#[test]
fn fixtures_app_layout_root_mounts_primitives_and_text_in_real_window() {
    let clock = Arc::new(ManualClock::new());
    let ui_scale = UiScale::new(1.0).expect("有效缩放 1.0");
    // new() 等待真实窗口首帧稳定；布局根/Text 叶 lowering、测量与绘制失败会以 Err 返回。
    let mut session = ViewSession::new(
        testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备"),
        ui_scale,
        ReducedMotion::Full,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("布局根（VStack/HStack/Grid/Adaptive/SplitPane + Text）应能挂载并完成首帧渲染");
    assert_eq!(session.state().count, 0);
    assert!(session.event_log().is_empty());

    // 布局根 capture 不再报「运行时没有当前挂载元素」：按元素身份路径报告布局/文本/分隔条几何。
    let initial = session.capture().expect("布局根捕获应成功");
    let geometry = &initial.geometry;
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
    for path in ["/0", "/1", "/2/0", "/2/2", "/3/0", "/3/1", "/4/2"] {
        assert_eq!(
            geometry.node(path).expect("Text 叶").kind,
            ViewNodeKind::Text,
            "{path} 应为 Text 叶"
        );
        assert!(geometry.node(path).expect("Text 叶").has_baseline);
    }
    assert_eq!(
        geometry.node("/2/1").expect("Spacer").kind,
        ViewNodeKind::Box
    );
    assert_eq!(
        geometry.node("/5#divider").expect("分隔条").kind,
        ViewNodeKind::Divider
    );
    let root = geometry.node("/").expect("根几何");
    let viewport = geometry.viewport_logical();
    let app_scale = f64::from(geometry.ui_scale()) / f64::from(geometry.system_scale());
    approx(root.border_box.size.width, viewport.width / app_scale);
    approx(root.border_box.size.height, viewport.height / app_scale);
    let split = geometry.node("/5").expect("SplitPane");
    let pane0 = geometry.node("/5/0").expect("第一窗格");
    let pane1 = geometry.node("/5/1").expect("第二窗格");
    let divider = geometry.node("/5#divider").expect("分隔条");
    approx(pane0.border_box.origin.x, split.content_box.origin.x);
    approx(pane0.border_box.size.height, split.content_box.size.height);
    assert!(
        pane0.border_box.origin.x + pane0.border_box.size.width
            <= divider.border_box.origin.x + 1e-6
    );
    assert!(
        divider.border_box.origin.x + divider.border_box.size.width
            <= pane1.border_box.origin.x + 1e-6
    );
    assert!(geometry.node("/4/0").is_none(), "未选 Compact 方案不报告");
    assert!(geometry.node("/4/1").is_none(), "未选 Medium 方案不报告");
    assert!(geometry.node("/4/2").is_some(), "宽视口选中 Expanded 方案");
    let json = geometry.to_json_string();
    assert!(json.contains("\"kind\": \"text\""));
    assert!(json.contains("\"kind\": \"divider\""));
    assert!(json.contains("\"/5#divider\""));

    // 后台线程 sender 投递消息；脚本步骤的 settle 会处理待处理消息并重建。
    let sender = session.sender();
    std::thread::spawn(move || sender.send(Msg::Inc))
        .join()
        .expect("后台投递线程正常结束");
    let script = testing::InputScript::new().key("tab").click(30.0, 30.0);
    let report = session.run_script(&script).expect("布局根输入脚本应成功");
    assert_eq!(report.steps.len(), 2);
    assert_eq!(report.steps[0].description, "key:tab");
    assert_eq!(report.steps[1].description, "click@30.0,30.0");
    assert!(report.steps[1].handled, "点击被分发");
    assert!(report.frames >= 1);
    for step in &report.steps {
        assert!(step.frames_after >= step.frames_before);
    }
    assert_eq!(session.state().count, 1, "后台消息经 update 重建后状态读回");
    let after = session.capture().expect("消息后捕获");
    assert!(
        testing::diff_images(&initial.image, &after.image).diff_pixels > 0,
        "正文计数变化后截图应变化"
    );
    assert_eq!(
        after.geometry.node("/").expect("根").border_box,
        root.border_box,
        "消息重建不改变布局根几何"
    );
    assert_eq!(
        after
            .geometry
            .node("/5#divider")
            .expect("分隔条")
            .border_box,
        divider.border_box,
        "消息重建不改变分隔条几何"
    );
    assert_eq!(after.geometry.nodes().len(), initial.geometry.nodes().len());

    // 推进注入时钟不改变状态；再次投递消息并重建到计数 2。
    session
        .advance_clock(Duration::from_millis(16))
        .expect("推进注入时钟");
    assert_eq!(session.state().count, 1);
    session.sender().send(Msg::Inc);
    let report = session
        .run_script(&testing::InputScript::new().move_to(40.0, 40.0))
        .expect("移动指针脚本应成功");
    assert_eq!(report.steps.len(), 1);
    assert!(report.steps[0].handled, "move_to 被分发");
    assert_eq!(session.state().count, 2);
    let last = session.capture().expect("最终捕获");
    assert_eq!(
        last.geometry
            .node("/4/2")
            .expect("Adaptive 选中方案")
            .border_box,
        geometry.node("/4/2").expect("Adaptive 选中方案").border_box
    );
}
