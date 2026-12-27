//! 滚动条指针交互与键盘滚动的真实窗口测试（`ViewSession`：真实鼠标按下/移动/释放、按键；不截图，
//! 以状态读回的偏移/拖动/显隐与帧数断言）：悬停显示 Auto 滚动条、thumb 拖动（离开轨道/窗口继续追踪、
//! 松开释放）、轨道按页、锁定 Ignored、Hidden 不命中不拦截内容、Tab 聚焦滚动区域后可滚动上下文导航键
//! （方向键按正文行高、PageDown 视口高、Home/End）。

#![allow(
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::needless_pass_by_value
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Point;
use gelv_ui::motion::{ReducedMotion, TransitionTokens};
use gelv_ui::testing::{InputScript, ViewSession};
use gelv_ui::{
    Box, Clock, Element, ManualClock, MessageSender, ScrollArea, ScrollAxis, ScrollBarVisibility,
    ScrollState, SizeRule, Theme, UiScale, VStack, tokens,
};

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

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Lock(bool),
    Visibility(ScrollBarVisibility),
    Home,
}

#[derive(Clone)]
struct State {
    scroll: ScrollState,
    locked: bool,
    visibility: ScrollBarVisibility,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Lock(locked) => {
            state.locked = locked;
            state.scroll.set_scroll_locked(locked);
        }
        Msg::Visibility(visibility) => state.visibility = visibility,
        Msg::Home => state.scroll.scroll_to(Point::new(0.0, 0.0)),
    }
}

fn row(background: gelv_token::Token<gelv_token::Color>) -> Box {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_6)) // 24dp
        .background(background)
}

fn view(state: &State) -> Element<Msg> {
    // 根 = 纵向 ScrollArea：视口 96×64dp、内容 4 行 × 24dp = 96dp → max 32dp。
    let content = VStack::new()
        .child(row(tokens::ACCENT_DEFAULT))
        .child(row(tokens::DANGER_DEFAULT))
        .child(row(tokens::INFO_DEFAULT))
        .child(row(tokens::SUCCESS_DEFAULT));
    ScrollArea::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(state.visibility)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .child(content)
        .into()
}

const VIEWPORT_H: f64 = 64.0;

/// 纵向滚动条轨道（overlay、贴视口右缘内缩 2dp、厚 8dp）：x ∈ [86, 94)、y ∈ [2, 62)。
const TRACK_X: f64 = 90.0;

#[test]
fn scrollbar_pointer_and_keyboard_inputs_work_on_a_real_window() {
    let theme = theme();
    let clock = Arc::new(ManualClock::new());
    let tokens = TransitionTokens::from_theme(&theme);
    let state = State {
        scroll: ScrollState::new(),
        locked: false,
        visibility: ScrollBarVisibility::Auto,
    };
    let mut session = ViewSession::new(
        theme.clone(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::clone(&clock),
        state,
        view,
        update,
    )
    .expect("视图会话创建成功");
    let offset = |session: &ViewSession<State, Msg>| session.state().scroll.offset().y;
    assert_eq!(offset(&session), 0.0);
    assert_eq!(
        session.state().scroll.max_offset().y,
        32.0,
        "内容 96dp、视口 64dp → max 32dp"
    );

    // 1) 悬停滚动条轨道：Auto 滚动条显示（指针靠近）并请求一帧；不改变偏移。
    let report = session
        .run_script(&InputScript::new().move_to(TRACK_X, 30.0))
        .expect("悬停滚动条");
    assert!(
        report.steps[0].frames_after > report.steps[0].frames_before,
        "悬停滚动条应请求一帧（显示 Auto 滚动条）"
    );
    let now = clock.now();
    assert!(
        session
            .state()
            .scroll
            .scrollbar_presence(now, &tokens, ReducedMotion::Full)
            .visible,
        "指针靠近滚动条后 Auto 显示"
    );
    assert_eq!(offset(&session), 0.0);

    // 2) 按下 thumb（偏移 0 时 thumb 覆盖 y 2..43.3）：开始拖动（本次不滚动），请求一帧。
    let report = session
        .run_script(&InputScript::new().pointer_down(TRACK_X, 10.0))
        .expect("按下 thumb");
    assert!(
        session.state().scroll.is_dragging_scrollbar(),
        "按下 thumb 开始拖动"
    );
    assert!(
        report.steps[0].frames_after > report.steps[0].frames_before,
        "开始拖动请求一帧"
    );
    assert_eq!(offset(&session), 0.0, "按下 thumb 本身不滚动");

    // 3) 拖动：抓取点 = 10 − 2 = 8；轨道高 = 64 − 2×2 = 60，thumb = 60×(64/96) = 40，余量 = 20；
    // 拖到底 → 偏移 32。
    let track_len = VIEWPORT_H - 4.0;
    let travel = track_len - track_len * VIEWPORT_H / 96.0;
    assert_eq!(travel, 20.0);
    let _ = session
        .run_script(&InputScript::new().move_to(TRACK_X, 40.0))
        .expect("拖到底");
    assert!(
        (offset(&session) - 32.0).abs() < 1e-6,
        "拖到底偏移 32：{}",
        offset(&session)
    );
    // 4) 拖动离开轨道/视口（指针在 (200, 20)：x 远离滚动条仍在窗口内）：按 y 继续追踪并夹取。
    let _ = session
        .run_script(&InputScript::new().move_to(200.0, 20.0))
        .expect("离开轨道拖动");
    let expected = ((20.0 - 8.0 - 2.0) / travel).clamp(0.0, 1.0) * 32.0;
    assert!(
        (offset(&session) - expected).abs() < 1e-3,
        "离开轨道仍按指针 y 映射：期望 {expected}，实际 {}",
        offset(&session)
    );
    assert!(
        session.state().scroll.is_dragging_scrollbar(),
        "离开轨道不释放捕获"
    );
    // 5) 松开：释放拖动（指针捕获结束），之后再移动不改变偏移。
    let _ = session
        .run_script(&InputScript::new().pointer_up(200.0, 20.0))
        .expect("松开");
    assert!(
        !session.state().scroll.is_dragging_scrollbar(),
        "松开结束拖动"
    );
    let after_release = offset(&session);
    let _ = session
        .run_script(&InputScript::new().move_to(TRACK_X, 5.0))
        .expect("松开后移动");
    assert_eq!(offset(&session), after_release, "松开后的移动不改变偏移");

    // 6) 回到顶部，点轨道空白（thumb 下方）：按一页（视口高 64）滚到底。
    session.sender().send(Msg::Home);
    session
        .advance_clock(Duration::ZERO)
        .expect("处理 Home 消息");
    assert_eq!(offset(&session), 0.0);
    let _ = session
        .run_script(&InputScript::new().click(TRACK_X, 55.0))
        .expect("轨道按页向下");
    assert!(
        (offset(&session) - 32.0).abs() < 1e-6,
        "轨道按页滚到底（夹取到 32）：{}",
        offset(&session)
    );
    assert!(
        !session.state().scroll.is_dragging_scrollbar(),
        "点轨道不进入拖动"
    );
    // 7) 到底后点轨道空白（thumb 上方）：按一页向上 → 回到顶部。
    let _ = session
        .run_script(&InputScript::new().click(TRACK_X, 8.0))
        .expect("轨道按页向上");
    assert_eq!(offset(&session), 0.0, "轨道按页向上回到顶部");

    // 8) 锁定：轨道按下 → Ignored（消费指针、不滚动、不开始拖动）。
    session.sender().send(Msg::Lock(true));
    session
        .advance_clock(Duration::ZERO)
        .expect("处理 Lock 消息");
    let _ = session
        .run_script(&InputScript::new().click(TRACK_X, 55.0))
        .expect("锁定点击轨道");
    assert_eq!(offset(&session), 0.0, "锁定后滚动条按下不滚动");
    assert!(!session.state().scroll.is_dragging_scrollbar());
    session.sender().send(Msg::Lock(false));
    session
        .sender()
        .send(Msg::Visibility(ScrollBarVisibility::Hidden));
    session
        .advance_clock(Duration::ZERO)
        .expect("处理解锁与 Hidden 消息");

    // 9) Hidden：悬停/按下滚动条位置不命中、不拦截内容（偏移不变、不进入拖动）。
    let _ = session
        .run_script(
            &InputScript::new()
                .move_to(TRACK_X, 10.0)
                .pointer_down(TRACK_X, 10.0)
                .pointer_up(TRACK_X, 10.0),
        )
        .expect("Hidden 上按下");
    assert_eq!(offset(&session), 0.0, "Hidden 滚动条不命中：点击不滚动");
    assert!(!session.state().scroll.is_dragging_scrollbar());
    session
        .sender()
        .send(Msg::Visibility(ScrollBarVisibility::Auto));
    session.sender().send(Msg::Home);
    session.advance_clock(Duration::ZERO).expect("恢复 Auto");

    // 10) 键盘：Tab 聚焦滚动区域（可滚动上下文）→ 方向键按正文行高滚动（不一次滚两层/不越界）。
    let _ = session
        .run_script(&InputScript::new().key("tab"))
        .expect("Tab 聚焦滚动区域");
    let _ = session
        .run_script(&InputScript::new().key("down"))
        .expect("方向键下");
    let step = offset(&session);
    assert!(
        step > 0.0 && step < 32.0,
        "方向键按正文行高滚动（未到边界）：{step}"
    );
    // PageDown 用视口高度 64 → 到底 32；End 仍为 32；Home 回顶；再按 up 不动（已在顶部）。
    let _ = session
        .run_script(&InputScript::new().key("pagedown"))
        .expect("PageDown");
    assert!(
        (offset(&session) - 32.0).abs() < 1e-6,
        "PageDown 到底：{}",
        offset(&session)
    );
    let _ = session
        .run_script(&InputScript::new().key("home"))
        .expect("Home");
    assert_eq!(offset(&session), 0.0, "Home 回到顶部");
    let _ = session
        .run_script(&InputScript::new().key("end"))
        .expect("End");
    assert!(
        (offset(&session) - 32.0).abs() < 1e-6,
        "End 到底：{}",
        offset(&session)
    );
    let _ = session
        .run_script(&InputScript::new().key("up"))
        .expect("方向键上");
    let after_up = offset(&session);
    assert!(
        after_up < 32.0 && after_up > 0.0,
        "方向键上按行高回滚：{after_up}"
    );
}
