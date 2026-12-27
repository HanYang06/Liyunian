//! M4 真实窗口样例（布局根）：当前运行时已挂载布局原语与 Text 叶，VStack/HStack/Grid/Spacer/
//! Adaptive/SplitPane 与 Text 组合应能挂到真实窗口并完成首帧渲染；sender 消息经 update 重建后
//! 状态读回。ViewSession 的捕获几何目前只覆盖 Box/Text 根，布局根几何留作缺口见过程记录。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, ViewSession};
use gelv_ui::{
    Adaptive, Box, Element, Grid, GridTrack, HStack, ManualClock, MessageSender, SizeRule, Spacer,
    SplitDirection, SplitPane, SplitRatio, SplitState, Text, TextTone, UiScale, VStack, tokens,
};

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
    .first(Box::new().background(tokens::BG_SURFACE))
    .second(Box::new().background(tokens::BG_SUBTLE))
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
}
