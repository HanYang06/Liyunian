//! 滚动条/指针拖出窗口仍捕获的真实窗口测试（`ViewSession`，light@100%）：
//! 平台在按下时持有鼠标捕获，指针拖出窗口后仍投递 move/up；根元素的 `on_mouse_move`/`on_mouse_up` 由 GPUI
//! 按命中盒悬停过滤（窗外不命中），适配层用窗口级鼠标监听把窗外 move/up 转发到同一处理入口：
//! 1) 滚动条 thumb 拖出窗口下方仍继续映射偏移（夹到最大偏移），在窗外松手正常结束拖动（随后移动指针不再滚动）；
//! 2) 从最小偏移把 thumb 拖出窗口上方仍滚回顶部（偏移 0）并在窗外松手；
//! 3) 按钮按下后拖出窗口松手取消激活（不产生消息），窗口内按下/松手正常激活一次。
#![allow(
    clippy::assert_is_empty,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value
)]

use std::sync::Arc;

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::scroll::{ScrollBarOrientation, ScrollState};
use gelv_ui::testing::{InputScript, ViewSession, repository_theme};
use gelv_ui::{
    Box, Element, ManualClock, MessageSender, Pressable, ScrollArea, ScrollAxis,
    ScrollBarVisibility, SizeRule, Theme, UiScale, VStack, tokens,
};

#[derive(Clone)]
struct AppState {
    scroll: ScrollState,
    log: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Press,
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Press => state.log.push("press"),
    }
}

fn button_row() -> Element<Msg> {
    Pressable::<Msg>::new(|_state| {
        Box::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .background(tokens::ACCENT_DEFAULT)
            .into()
    })
    .role(gelv_ui::semantics::Role::Button)
    .name("测试按钮")
    .on_press(Msg::Press)
    .into()
}

fn filler_row() -> Element<Msg> {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_6))
        .background(tokens::BG_CANVAS)
        .into()
}

fn view(state: &AppState) -> Element<Msg> {
    let mut content = VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .child(button_row());
    // 内容总高 32dp + 119×24dp = 2888dp，高于任意测试 DPI 下的 dp 视口。
    for _ in 0..119 {
        content = content.child(filler_row());
    }
    ScrollArea::<Msg>::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Always)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(content)
        .into()
}

/// 竖直滚动条 thumb 中心（dp，窗口坐标）：按主题 overlay 规格（`space.3` 厚度、`space.1` 内缩、`hit.min`
/// 最小 thumb）与共享 `ScrollState` 计算，与 `scroll_wiring::geometry_for_state` 同一几何公式。
fn thumb_center(
    theme: &Theme,
    scroll: &ScrollState,
    viewport: gelv_ui::geometry::Rect,
) -> (f64, f64) {
    let snapshot = theme.snapshot();
    let thickness = snapshot.get(tokens::SPACE_3).dp();
    let inset = snapshot.get(tokens::SPACE_1).dp();
    let min_thumb = snapshot.get(tokens::HIT_MIN).dp();
    let track = gelv_ui::geometry::Rect::new(
        viewport.origin.x + viewport.size.width - inset - thickness,
        viewport.origin.y + inset,
        thickness,
        (viewport.size.height - 2.0 * inset).max(0.0),
    );
    let geometry = scroll
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, min_thumb)
        .expect("内容高于视口时存在竖直滚动条几何");
    (
        geometry.thumb.origin.x + geometry.thumb.size.width / 2.0,
        geometry.thumb.origin.y + geometry.thumb.size.height / 2.0,
    )
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

/// 语义快照中的按钮中心（dp；UiScale::ONE 下物理像素=dp）。
fn button_center(session: &mut ViewSession<AppState, Msg>) -> (f64, f64) {
    let capture = session.capture().expect("捕获");
    let snapshot = capture.semantics.expect("语义快照");
    let node = snapshot
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some("测试按钮"))
        .expect("按钮语义节点");
    let bounds = node.bounds.expect("按钮 bounds");
    (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    )
}

#[test]
fn scrollbar_drag_and_press_capture_continue_outside_window() {
    let theme = repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState {
            scroll: ScrollState::new(),
            log: Vec::new(),
        },
        view,
        update,
    )
    .expect("滚动条出窗捕获测试 ViewSession 应能打开真实窗口并稳定首帧");
    let geometry = session.capture().expect("几何捕获").geometry;
    let viewport = geometry.node("/").expect("根 ScrollArea 几何").border_box;
    let max = session.state().scroll.max_offset().y;
    assert!(max > 0.0, "内容高于视口（max={max}）");
    assert_eq!(session.state().scroll.offset().y, 0.0, "初始偏移 0");

    // ===== 1) 滚动条 thumb 拖出窗口下方：继续映射到最大偏移；窗外松手结束捕获 ===== =>
    let (tx, ty) = thumb_center(&theme, &session.state().scroll, viewport);
    let outside = (tx + 40.0, viewport.origin.y + viewport.size.height + 80.0);
    run(
        &mut session,
        InputScript::new()
            .pointer_down(tx, ty)
            .move_to(outside.0, outside.1),
    );
    let dragged = session.state().scroll.offset().y;
    assert!(
        (dragged - max).abs() < 0.5,
        "thumb 拖出窗口下方仍按指针位置映射并夹到最大偏移（offset={dragged}，max={max}）"
    );
    // 在窗外松手：结束拖动；随后把指针移回窗口内继续移动不应再改变偏移。
    run(
        &mut session,
        InputScript::new().pointer_up(outside.0, outside.1),
    );
    let after_release = session.state().scroll.offset().y;
    run(&mut session, InputScript::new().move_to(tx, ty + 20.0));
    assert_eq!(
        session.state().scroll.offset().y,
        after_release,
        "释放后移动指针不再拖动滚动条"
    );

    // ===== 2) 从底部把 thumb 拖出窗口上方：仍滚回顶部（偏移 0）；窗外松手 ===== =>
    let (tx, ty) = thumb_center(&theme, &session.state().scroll, viewport);
    let above = (tx - 30.0, viewport.origin.y - 80.0);
    run(
        &mut session,
        InputScript::new()
            .pointer_down(tx, ty)
            .move_to(above.0, above.1),
    );
    assert_eq!(
        session.state().scroll.offset().y,
        0.0,
        "thumb 拖出窗口上方仍夹到最小偏移 0"
    );
    run(
        &mut session,
        InputScript::new().pointer_up(above.0, above.1),
    );
    assert_eq!(session.state().scroll.offset().y, 0.0);

    // ===== 3) 按钮按下后拖出窗外松手取消激活；窗口内按下/松手激活一次 ===== =>
    let (bx, by) = button_center(&mut session);
    assert!(session.state().log.is_empty());
    let outside_right = (viewport.origin.x + viewport.size.width + 60.0, by);
    run(
        &mut session,
        InputScript::new()
            .pointer_down(bx, by)
            .move_to(outside_right.0, outside_right.1)
            .pointer_up(outside_right.0, outside_right.1),
    );
    assert!(
        session.state().log.is_empty(),
        "按下后拖出窗外松手取消激活（不产生消息）：{:?}",
        session.state().log
    );
    run(&mut session, InputScript::new().click(bx, by));
    assert_eq!(
        session.state().log,
        vec!["press"],
        "窗口内按下/松手正常激活一次"
    );
    // 出窗滚动条拖动不会误激活内容按钮：已有日志保持不变，再做一次窗外拖动。
    let log_before = session.state().log.clone();
    let (tx, ty) = thumb_center(&theme, &session.state().scroll, viewport);
    let below = viewport.origin.y + viewport.size.height + 60.0;
    run(
        &mut session,
        InputScript::new()
            .pointer_down(tx, ty)
            .move_to(tx, below)
            .pointer_up(tx, below),
    );
    assert_eq!(session.state().log, log_before, "滚动条拖动不激活内容按钮");
    drop(session);
}
