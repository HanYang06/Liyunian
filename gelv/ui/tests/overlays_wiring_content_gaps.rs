//! 浮层内容剩余缺口真实窗口测试：内容内 ScrollArea 焦点目标带浮层作用域并参与 Modal 焦点陷阱 Tab 循环/回绕、
//! 内容内 Pressable 焦点变化最小滚入（Tab 逐项滚入、回到顶部）、宿主首帧定位即挂载内容图像与滚动几何、
//! 内容内 SplitPane（键盘步进/指针拖拽改变共享比例、分隔条几何读回、on_resize 消息）、Popup 触发者
//! expanded/controls 语义随打开/关闭同步、关闭后内容语义隐藏。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::similar_names,
    clippy::too_many_lines
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Rect;
use gelv_ui::image::{ImageSource, ImageView};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::overlays::DismissReason;
use gelv_ui::scroll::{ScrollArea, ScrollAxis, ScrollState};
use gelv_ui::semantics::{NodeId, Role};
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{
    Box, Element, FocusScope, HStack, InteractionState, ManualClock, MessageSender, Modal,
    OverlayAlign, OverlayPlacement, OverlaySide, Popup, Pressable, SizeRule, SplitDirection,
    SplitPane, SplitRatio, SplitState, Theme, UiScale, VStack, tokens,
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

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn pixel_rgb(image: &CapturedImage, x: u32, y: u32) -> [u8; 3] {
    let pixel = image.pixel(x, y).expect("像素坐标落在图像内");
    [pixel[0], pixel[1], pixel[2]]
}

fn probe(capture: &ViewCapture, dp_x: f64, dp_y: f64) -> [u8; 3] {
    let scale = f64::from(capture.geometry.ui_scale());
    let x = (dp_x * scale).round() as u32;
    let y = (dp_y * scale).round() as u32;
    pixel_rgb(&capture.image, x, y)
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

/// 纯色 PNG 编码。
fn png_solid(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgba = color.repeat((width * height) as usize);
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

fn solid_source(id: &str, width: u32, height: u32, color: [u8; 4]) -> ImageSource {
    ImageSource::from_bytes(id, 1, png_solid(width, height, color))
        .expect("合法来源")
        .with_logical_size(gelv_ui::geometry::Size::new(
            f64::from(width),
            f64::from(height),
        ))
        .expect("合法逻辑尺寸")
}

fn assert_inside(inner: Rect, outer: Rect, what: &str) {
    assert!(
        inner.origin.x >= outer.origin.x - 0.51
            && inner.origin.y >= outer.origin.y - 0.51
            && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width + 1.01
            && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height + 1.01,
        "{what} 应落在视口内：inner={inner:?} outer={outer:?}"
    );
}

#[derive(Clone)]
struct State {
    modal_scroll: bool,
    modal_split: bool,
    popup_menu: bool,
    scroll: ScrollState,
    split: SplitState,
    loaded: u32,
    errors: u32,
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    OpenScroll(bool),
    DismissScroll(DismissReason),
    OpenSplit(bool),
    DismissSplit(DismissReason),
    OpenMenu(bool),
    DismissMenu(DismissReason),
    Loaded,
    Failed,
    A,
    B,
    Resize,
    Reset,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::OpenScroll(open) => {
            state.modal_scroll = open;
            state.log.push(format!("scroll-open:{open}"));
        }
        Msg::DismissScroll(reason) => {
            state.modal_scroll = false;
            state
                .log
                .push(format!("scroll-dismiss:{}", reason.as_str()));
        }
        Msg::OpenSplit(open) => {
            state.modal_split = open;
            state.log.push(format!("split-open:{open}"));
        }
        Msg::DismissSplit(reason) => {
            state.modal_split = false;
            state.log.push(format!("split-dismiss:{}", reason.as_str()));
        }
        Msg::OpenMenu(open) => {
            state.popup_menu = open;
            state.log.push(format!("menu-open:{open}"));
        }
        Msg::DismissMenu(reason) => {
            state.popup_menu = false;
            state.log.push(format!("menu-dismiss:{}", reason.as_str()));
        }
        Msg::Loaded => {
            state.loaded += 1;
            state.log.push("load".to_owned());
        }
        Msg::Failed => {
            state.errors += 1;
            state.log.push("error".to_owned());
        }
        Msg::A => state.log.push("a".to_owned()),
        Msg::B => state.log.push("b".to_owned()),
        Msg::Resize => state.log.push("resize".to_owned()),
        Msg::Reset => state.log.push("reset".to_owned()),
    }
}

/// 固定 64×24dp 的按钮（BG_RAISED 表面；焦点环在 border box 外）。
fn button(label: &str, background: Token<Color>, message: Msg) -> Pressable<Msg> {
    Pressable::new(move |_state: InteractionState| -> Element<Msg> {
        Element::from(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .background(background),
        )
    })
    .name(label)
    .role(Role::Button)
    .on_press(message)
}

fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let open_scroll = button("打开滚动", tokens::BG_SUBTLE, Msg::OpenScroll(true));
    let open_split = button("打开分栏", tokens::BG_SUBTLE, Msg::OpenSplit(true));
    // 模态 A：ScrollArea（96×48，内容四个 64×24 按钮 = 96dp 高）+ 20×20 ImageView。
    let mut column = VStack::<Msg>::new();
    for index in 0..4 {
        column = column.child(button(&format!("滚{index}"), tokens::BG_RAISED, Msg::A));
    }
    let scroll: Element<Msg> = ScrollArea::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(column)
        .into();
    let image: Element<Msg> = Element::from(
        ImageView::new(
            solid_source("overlay-gaps-img", 20, 20, [210, 40, 40, 255]),
            "示例图",
        )
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_5))
        .on_load(Msg::Loaded)
        .on_error(Msg::Failed),
    );
    let scroll_content = VStack::<Msg>::new()
        .gap(tokens::SPACE_2)
        .child(scroll)
        .child(image);
    let modal_scroll = Modal::<Msg>::new("滚动", scroll_content)
        .open(state.modal_scroll)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::OpenScroll)
        .on_dismiss(Msg::DismissScroll);
    // 模态 B：SplitPane（96×48，两个 64×24 按钮窗格；分隔条 key 为 root/5，内容根 /5/0）。
    let split: Element<Msg> = Element::from(
        SplitPane::new(SplitDirection::Horizontal, state.split.clone())
            .first(button("甲", tokens::BG_RAISED, Msg::A))
            .second(button("乙", tokens::BG_RAISED, Msg::B))
            // 96dp 宽减去 1dp 分隔条可用 95dp；显式把两个最小窗格压到 8dp（默认 SPACE_7=32dp 时
            // 第一窗格上限只有 (95−32)/95≈0.663，键盘右移后已到顶，指针再右拖无法继续增大）。
            .min_first(tokens::SPACE_3)
            .min_second(tokens::SPACE_3)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .on_resize(Msg::Resize)
            .on_reset(Msg::Reset)
            .divider_name("调整分栏"),
    );
    let modal_split = Modal::<Msg>::new("分栏", split)
        .open(state.modal_split)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::OpenSplit)
        .on_dismiss(Msg::DismissSplit);
    // Popup（键 root/6）：触发者 Button + Menu 内容（FocusScope Role::Menu semantic_id menu）→ 触发者
    // expanded/controls 由运行时语义注入；内容根是 controls 目标。
    let menu_content: Element<Msg> = Element::from(
        FocusScope::new(
            VStack::<Msg>::new().child(
                Pressable::new(|_state: InteractionState| -> Element<Msg> {
                    Element::from(
                        Box::new()
                            .width(SizeRule::fixed(tokens::SPACE_9))
                            .height(SizeRule::fixed(tokens::SPACE_6))
                            .background(tokens::BG_RAISED),
                    )
                })
                .name("菜单项")
                .role(Role::MenuItem)
                .on_press(Msg::A),
            ),
        )
        .role(Role::Menu)
        .name("操作菜单")
        .semantic_id("menu"),
    );
    let popup = Popup::<Msg>::new(button("菜单触发", tokens::BG_SUBTLE, Msg::OpenMenu(true)))
        .open(state.popup_menu)
        .content(menu_content)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(true)
        .on_open_change(Msg::OpenMenu)
        .on_dismiss(Msg::DismissMenu);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(open_scroll)
            .child(open_split)
            .child(modal_scroll)
            .child(modal_split)
            .child(popup),
    )
}

/// 等待异步解码/回调稳定。
fn wait_for(
    session: &mut ViewSession<State, Msg>,
    what: &str,
    predicate: impl Fn(&State) -> bool,
) -> ViewCapture {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let capture = session.capture().expect("捕获截图");
        if predicate(session.state()) {
            return capture;
        }
        assert!(
            Instant::now() < deadline,
            "等待 {what} 超时；当前状态 loaded={} errors={} log={:?}",
            session.state().loaded,
            session.state().errors,
            session.state().log
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn overlay_content_gaps_scroll_split_and_trigger_semantics() {
    let theme = theme();
    let ring = rgb_of(&theme, tokens::FOCUS_RING);
    let modal_surface = rgb_of(&theme, tokens::BG_MODAL);
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State {
            modal_scroll: false,
            modal_split: false,
            popup_menu: false,
            scroll: ScrollState::new(),
            split: SplitState::new(SplitRatio::HALF),
            loaded: 0,
            errors: 0,
            log: Vec::new(),
        },
        view,
        update,
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "初始无浮层");

    // ===== 1) Modal A（滚动）：首帧打开即挂载内容几何；Tab 顺序/最小滚入/滚动目标在陷阱内 =====\n
    session
        .run_script(&testing::InputScript::new().click(48.0, 12.0))
        .expect("点击打开滚动 Modal");
    assert!(
        session.state().modal_scroll,
        "点击触发者发 on_open_change(true)"
    );
    let first_frame = session.capture().expect("打开首帧捕获");
    assert!(
        overlay_rect(&first_frame, "root/4").is_some(),
        "Modal 宿主已登记"
    );
    assert!(
        overlay_rect(&first_frame, "/4/0/0").is_some(),
        "首帧定位即报告内容 ScrollArea 视口几何：{:?}",
        first_frame.geometry.overlays()
    );
    assert!(
        overlay_rect(&first_frame, "/4/0/1").is_some(),
        "首帧定位即报告内容图像几何"
    );
    session
        .advance_clock(Duration::from_millis(200))
        .expect("推进入场");
    let settled = wait_for(&mut session, "内容图像加载", |state| {
        state.loaded == 1 && state.errors == 0
    });
    let image_rect = overlay_rect(&settled, "/4/0/1").expect("内容图像几何");
    let image_center = (
        image_rect.origin.x + image_rect.size.width / 2.0,
        image_rect.origin.y + image_rect.size.height / 2.0,
    );
    let image_pixel = probe(&settled, image_center.0, image_center.1);
    assert!(
        image_pixel[0].abs_diff(210) <= 3
            && image_pixel[1].abs_diff(40) <= 3
            && image_pixel[2].abs_diff(40) <= 3,
        "内容图像首帧路径加载后绘制：实际 {image_pixel:?}"
    );
    let button_paths = ["/4/0/0/0/0", "/4/0/0/0/1", "/4/0/0/0/2", "/4/0/0/0/3"];
    let button_rect = |capture: &ViewCapture, index: usize| {
        overlay_rect(capture, button_paths[index]).expect("内容按钮几何")
    };
    let button0 = button_rect(&settled, 0);
    assert_eq!(
        probe(&settled, button0.origin.x - 3.0, button0.origin.y + 12.0),
        ring,
        "Modal 初始焦点 = 内容首个可聚焦项（滚0 焦点环）"
    );
    // Tab → 滚1（无需滚动）。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到滚1");
    assert!(
        session.state().scroll.offset().y.abs() < 0.01,
        "滚1 已可见不滚动：{:?}",
        session.state().scroll.offset()
    );
    let after1 = session.capture().expect("Tab1 后捕获");
    let button1 = button_rect(&after1, 1);
    assert_eq!(
        probe(&after1, button1.origin.x - 3.0, button1.origin.y + 12.0),
        ring,
        "Tab 1 焦点环在滚1"
    );
    // Tab → 滚2（y=48 底边越界 → 最小滚入 offset=24）；按钮盒仍落在滚动视口内。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到滚2");
    assert!(
        (session.state().scroll.offset().y - 24.0).abs() < 0.01,
        "滚2 最小滚入 offset=24：{:?}",
        session.state().scroll.offset()
    );
    let after2 = session.capture().expect("Tab2 后捕获");
    let scroll_rect = overlay_rect(&after2, "/4/0/0").expect("滚动视口几何");
    let button2 = button_rect(&after2, 2);
    assert_inside(button2, scroll_rect, "滚2 焦点目标随最小滚入可见");
    // Tab → 滚3（底边越界 → 最小滚入 offset=48）；按钮盒仍在滚动视口内。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到滚3");
    assert!(
        (session.state().scroll.offset().y - 48.0).abs() < 0.01,
        "滚3 最小滚入 offset=48：{:?}",
        session.state().scroll.offset()
    );
    let after3 = session.capture().expect("Tab3 后捕获");
    let scroll_rect = overlay_rect(&after3, "/4/0/0").expect("滚动视口几何");
    let button3 = button_rect(&after3, 3);
    assert_inside(button3, scroll_rect, "滚3 焦点目标随最小滚入可见");
    // Tab → 内容 ScrollArea 的滚动焦点目标（在 Modal trap 内、排在内容 Pressable 之后）。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到内容滚动目标");
    let after_scroll_focus = session.capture().expect("滚动目标聚焦捕获");
    assert!(
        (session.state().scroll.offset().y - 48.0).abs() < 0.01,
        "滚动目标获得焦点不改变偏移：{:?}",
        session.state().scroll.offset()
    );
    assert_eq!(
        probe(
            &after_scroll_focus,
            button3.origin.x - 3.0,
            button3.origin.y + 12.0
        ),
        modal_surface,
        "焦点离开滚3（焦点环消失，滚动目标无可视环）"
    );
    // 焦点在滚动目标上：方向键上滚内容；Tab 在模态陷阱内回绕到首个按钮并把滚入拉回顶部。
    session
        .run_script(&testing::InputScript::new().key("up"))
        .expect("滚动目标上的 ArrowUp");
    assert!(
        session.state().scroll.offset().y < 48.0 - 0.01,
        "滚动目标上的方向键滚动内容：{:?}",
        session.state().scroll.offset()
    );
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("陷阱内 Tab 回绕到滚0");
    assert!(
        session.state().scroll.offset().y.abs() < 0.01,
        "回绕到滚0 时最小滚入回顶部：{:?}",
        session.state().scroll.offset()
    );
    let wrapped = session.capture().expect("回绕捕获");
    let button0_now = button_rect(&wrapped, 0);
    assert_eq!(
        probe(
            &wrapped,
            button0_now.origin.x - 3.0,
            button0_now.origin.y + 12.0
        ),
        ring,
        "Tab 在模态陷阱内回到滚0（焦点环）"
    );
    // Shift+Tab 从首个按钮逆序到最后一个停靠点（滚动目标），再向下滚。
    session
        .run_script(&testing::InputScript::new().key("shift-tab"))
        .expect("Shift+Tab 到滚动目标");
    let after_back = session.capture().expect("Shift+Tab 捕获");
    assert_eq!(
        probe(
            &after_back,
            button0_now.origin.x - 3.0,
            button0_now.origin.y + 12.0
        ),
        modal_surface,
        "Shift+Tab 后滚0 焦点环消失"
    );
    session
        .run_script(&testing::InputScript::new().key("down"))
        .expect("滚动目标上的 ArrowDown");
    assert!(
        session.state().scroll.offset().y > 0.01,
        "滚动目标上的方向键向下滚动：{:?}",
        session.state().scroll.offset()
    );
    // Esc 关闭 Modal A（焦点在模态 trap 内滚动目标上 → DismissOverlay Escape → 唯一关闭消息）。
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭滚动 Modal");
    assert!(!session.state().modal_scroll, "Esc 关闭 Modal A");
    assert!(
        session
            .state()
            .log
            .contains(&"scroll-dismiss:escape".to_owned()),
        "关闭原因 Escape：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(300))
        .expect("推进 Modal A 退场");
    let closed_a = session.capture().expect("Modal A 退场后捕获");
    assert!(
        overlay_rect(&closed_a, "root/4").is_none(),
        "Modal A 退场移除"
    );

    // ===== 2) Modal B（内容内 SplitPane）：几何/焦点/键盘步进/指针拖拽 =====\n
    session
        .run_script(&testing::InputScript::new().click(112.0, 12.0))
        .expect("点击打开分栏 Modal");
    assert!(session.state().modal_split);
    session
        .advance_clock(Duration::from_millis(200))
        .expect("推进分栏 Modal 入场");
    let split_shown = session.capture().expect("分栏 Modal 显示捕获");
    let split_host = overlay_rect(&split_shown, "root/5").expect("分栏 Modal 宿主");
    let divider_rect = overlay_rect(&split_shown, "/5/0#divider").expect("内容内分隔条几何");
    assert!(
        divider_rect.origin.x >= split_host.origin.x
            && divider_rect.origin.x + divider_rect.size.width
                <= split_host.origin.x + split_host.size.width + 0.01,
        "分隔条落在 Modal 矩形内：divider={divider_rect:?} host={split_host:?}"
    );
    let pane_a = overlay_rect(&split_shown, "/5/0/0").expect("第一窗格按钮几何");
    let pane_b = overlay_rect(&split_shown, "/5/0/1").expect("第二窗格按钮几何");
    assert!(
        pane_b.origin.x > pane_a.origin.x + 16.0,
        "第二窗格按钮位于第一窗格右侧：a={pane_a:?} b={pane_b:?}"
    );
    assert_eq!(
        probe(&split_shown, pane_a.origin.x - 3.0, pane_a.origin.y + 12.0),
        ring,
        "分栏 Modal 初始焦点 = 内容首个 Pressable（甲 焦点环）"
    );
    // Tab：甲 → 乙 → 陷阱回绕到内容分隔条（分隔条在 lowering 中先于窗格子项登记）。
    session
        .run_script(&testing::InputScript::new().key("tab").key("tab"))
        .expect("Tab 回绕到分隔条");
    let before_key = f64::from(session.state().split.first_fraction());
    session
        .run_script(&testing::InputScript::new().key("right"))
        .expect("分隔条上 ArrowRight");
    let after_key = f64::from(session.state().split.first_fraction());
    assert!(
        (after_key - (47.5 + 16.0) / 95.0).abs() < 0.02,
        "箭头键步进内容内 SplitPane：{before_key} → {after_key}"
    );
    assert!(
        session.state().log.contains(&"resize".to_owned()),
        "键盘调整产生 on_resize：{:?}",
        session.state().log
    );
    let after_key_capture = session.capture().expect("键盘调整后捕获");
    let divider_after_key =
        overlay_rect(&after_key_capture, "/5/0#divider").expect("键盘调整后分隔条几何");
    assert!(
        divider_after_key.origin.x > divider_rect.origin.x + 1.0,
        "分隔条几何随键盘调整右移：{divider_rect:?} → {divider_after_key:?}"
    );
    // 指针拖拽：按下分隔条中心 → 右移 24dp → 释放；比例增加并产生 on_resize。
    let center = (
        divider_after_key.origin.x + divider_after_key.size.width / 2.0,
        divider_after_key.origin.y + divider_after_key.size.height / 2.0,
    );
    session
        .run_script(
            &testing::InputScript::new()
                .pointer_down(center.0, center.1)
                .move_to(center.0 + 24.0, center.1)
                .pointer_up(center.0 + 24.0, center.1),
        )
        .expect("拖拽内容内分隔条");
    let after_drag = f64::from(session.state().split.first_fraction());
    assert!(
        after_drag > after_key + 0.15,
        "拖拽改变内容内 SplitPane 比例：{after_key} → {after_drag}"
    );
    assert!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "resize")
            .count()
            >= 2,
        "键盘与拖拽各产生 on_resize：{:?}",
        session.state().log
    );
    // Esc 关闭 Modal B（焦点在模态 trap 内分隔条上）。
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭分栏 Modal");
    assert!(!session.state().modal_split, "Esc 关闭 Modal B");
    assert!(
        session
            .state()
            .log
            .contains(&"split-dismiss:escape".to_owned()),
        "关闭原因 Escape：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(300))
        .expect("推进 Modal B 退场");
    let closed_b = session.capture().expect("Modal B 退场后捕获");
    assert!(
        overlay_rect(&closed_b, "root/5").is_none(),
        "Modal B 退场移除"
    );

    // ===== 3) Popup 触发者 expanded/controls 语义随打开/关闭同步 =====\n
    let before = session.capture().expect("菜单关闭捕获");
    let snapshot = before.semantics.clone().expect("语义快照");
    let trigger = snapshot
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some("菜单触发"))
        .expect("菜单触发者节点");
    assert_eq!(
        trigger.states.expanded,
        Some(false),
        "关闭时触发者 expanded=false"
    );
    assert!(trigger.controls.is_empty(), "关闭时内容隐藏，controls 省略");
    assert!(
        snapshot.node("window/menu").is_none(),
        "关闭时菜单内容不进语义树"
    );
    session
        .run_script(&testing::InputScript::new().click(176.0, 12.0))
        .expect("点击打开菜单 Popup");
    assert!(session.state().popup_menu, "菜单打开");
    let opened = session.capture().expect("菜单打开捕获");
    let snapshot = opened.semantics.clone().expect("语义快照");
    let trigger = snapshot
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some("菜单触发"))
        .expect("菜单触发者节点");
    assert_eq!(
        trigger.states.expanded,
        Some(true),
        "打开时触发者 expanded=true"
    );
    assert_eq!(
        trigger.controls,
        vec![NodeId::new("window/menu")],
        "触发者 controls 指向内容语义根 Menu"
    );
    let menu = snapshot.node("window/menu").expect("菜单内容语义节点");
    assert_eq!(menu.role, Role::Menu);
    assert_eq!(menu.name.as_deref(), Some("操作菜单"));
    assert!(
        overlay_rect(&opened, "root/6").is_some(),
        "菜单 Popup 宿主已登记"
    );
    // Esc 关闭非模态 Popup（焦点在内容菜单项上）→ expanded=false、controls 清空、菜单内容隐藏。
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭菜单");
    assert!(!session.state().popup_menu, "Esc 关闭菜单");
    assert!(
        session
            .state()
            .log
            .contains(&"menu-dismiss:escape".to_owned()),
        "关闭原因 Escape：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(200))
        .expect("推进菜单退场");
    let closed = session.capture().expect("菜单退场后捕获");
    let snapshot = closed.semantics.clone().expect("语义快照");
    let trigger = snapshot
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some("菜单触发"))
        .expect("菜单触发者节点");
    assert_eq!(
        trigger.states.expanded,
        Some(false),
        "关闭后 expanded=false"
    );
    assert!(trigger.controls.is_empty(), "关闭后 controls 清空");
    assert!(snapshot.node("window/menu").is_none(), "关闭后菜单内容隐藏");
    assert!(overlay_rect(&closed, "root/6").is_none(), "菜单退场移除");
}
