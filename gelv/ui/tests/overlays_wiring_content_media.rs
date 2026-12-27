//! 浮层内容收尾真实窗口测试（媒体/滚动）：Modal 内容里的 IconGlyph（tone 像素与 Pressable 闭包状态换色）、
//! ImageView（加载绘制/错误占位/on_load/on_error 消息/重建不重复回调）、ScrollArea（内容内滚动帧窗口化、
//! 滚轮偏移与裁剪绘制）以及内容元素几何经 ViewGeometry::overlays 读回。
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
    clippy::too_many_lines
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Rect;
use gelv_ui::icons::{Icon, IconGlyph, IconSize};
use gelv_ui::image::{ImageSource, ImageView};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::overlays::DismissReason;
use gelv_ui::scroll::{ScrollArea, ScrollAxis, ScrollState};
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::typography::TextTone;
use gelv_ui::{
    Box, Element, HStack, InteractionState, ManualClock, MessageSender, Modal, Pressable, SizeRule,
    Theme, UiScale, VStack, tokens,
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

/// 统计 dp 矩形内与给定颜色各通道差 ≤ tolerance 的像素数。
fn count_near(capture: &ViewCapture, rect: Rect, color: [u8; 3], tolerance: u8) -> usize {
    let scale = f64::from(capture.geometry.ui_scale());
    let x0 = (rect.origin.x * scale).round().max(0.0) as u32;
    let y0 = (rect.origin.y * scale).round().max(0.0) as u32;
    let x1 = ((rect.origin.x + rect.size.width) * scale).round().max(0.0) as u32;
    let y1 = ((rect.origin.y + rect.size.height) * scale)
        .round()
        .max(0.0) as u32;
    let mut count = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if let Some(pixel) = capture.image.pixel(x, y)
                && pixel[..3]
                    .iter()
                    .zip(color.iter())
                    .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance)
            {
                count += 1;
            }
        }
    }
    count
}

#[derive(Clone)]
struct State {
    modal_open: bool,
    scroll: ScrollState,
    loaded: u32,
    errors: u32,
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    OpenModal(bool),
    Dismiss(DismissReason),
    Loaded,
    Failed,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::OpenModal(open) => state.modal_open = open,
        Msg::Dismiss(_reason) => {
            state.modal_open = false;
            state.log.push("dismiss".to_owned());
        }
        Msg::Loaded => {
            state.loaded += 1;
            state.log.push("load".to_owned());
        }
        Msg::Failed => {
            state.errors += 1;
            state.log.push("error".to_owned());
        }
    }
}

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

/// 根 HStack：子 0 出流画布；子 1 16dp 垫盒；子 2 打开按钮（x=16..80，64×24）；子 3 Modal（键 root/3）。
/// Modal 内容 VStack：子 0 HStack（Info 图标 / Check 危险色图标 / Pressable 闭包换色图标）；
/// 子 1 已加载图像（16×16 纯色）；子 2 坏图（Error 占位）；子 3 ScrollArea（96×48，内容 96×96）。
fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let open = button("打开媒体", tokens::BG_SUBTLE, Msg::OpenModal(true));
    let hover_button = Pressable::new(|state: InteractionState| -> Element<Msg> {
        let tone = if state.pressed() {
            TextTone::Primary
        } else if state.hovered() {
            TextTone::Danger
        } else {
            TextTone::OnAccent
        };
        Element::from(IconGlyph::new(Icon::Check).size(IconSize::Md).tone(tone))
    })
    .name("悬停图标按钮")
    .role(Role::Button);
    let icon_row = HStack::new()
        .gap(tokens::SPACE_2)
        .child(Element::<Msg>::from(
            IconGlyph::new(Icon::Info)
                .size(IconSize::Md)
                .tone(TextTone::Primary)
                .accessible_name("提示"),
        ))
        .child(Element::<Msg>::from(
            IconGlyph::new(Icon::Check)
                .size(IconSize::Md)
                .tone(TextTone::Danger),
        ))
        .child(hover_button);
    let loaded: Element<Msg> = Element::from(
        ImageView::new(
            solid_source("overlay-media-ok", 16, 16, [210, 40, 40, 255]),
            "示例图",
        )
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_5))
        .on_load(Msg::Loaded)
        .on_error(Msg::Failed),
    );
    let broken: Element<Msg> = Element::from(
        ImageView::new(
            ImageSource::from_bytes("overlay-media-bad", 1, b"not an image".to_vec())
                .expect("合法来源"),
            "坏图",
        )
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_5))
        .on_load(Msg::Loaded)
        .on_error(Msg::Failed),
    );
    let scroll_content = VStack::<Msg>::new()
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .background(tokens::BG_SUBTLE),
        )
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .background(tokens::ACCENT_DEFAULT),
        );
    let scroll: Element<Msg> = ScrollArea::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(scroll_content)
        .into();
    let content = VStack::<Msg>::new()
        .gap(tokens::SPACE_2)
        .child(icon_row)
        .child(loaded)
        .child(broken)
        .child(scroll);
    let modal = Modal::<Msg>::new("媒体", content)
        .open(state.modal_open)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::OpenModal)
        .on_dismiss(Msg::Dismiss);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(open)
            .child(modal),
    )
}

/// 等待异步解码/回调稳定：捕获循环直到谓词成立（真实窗口图像解码在后台线程完成）。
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
fn content_icons_images_scroll_and_geometry_readback() {
    let theme = theme();
    let primary = rgb_of(&theme, tokens::TEXT_PRIMARY);
    let danger = rgb_of(&theme, tokens::TEXT_DANGER);
    let overlay_surface = rgb_of(&theme, tokens::BG_OVERLAY);
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State {
            modal_open: false,
            scroll: ScrollState::new(),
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

    // 打开 Modal 并稳定：入场过渡 + 初始焦点帧。
    session
        .run_script(&testing::InputScript::new().click(48.0, 12.0))
        .expect("点击打开按钮");
    let _ = session.capture().expect("打开帧");
    session
        .advance_clock(Duration::from_millis(200))
        .expect("推进入场");
    let _ = session.capture().expect("稳定帧");
    let shown = session.capture().expect("Modal 显示捕获");
    let modal_rect = overlay_rect(&shown, "root/3").expect("Modal 宿主条目");
    let info_icon = overlay_rect(&shown, "/3/0/0/0").expect("内容 Info 图标几何");
    let danger_icon = overlay_rect(&shown, "/3/0/0/1").expect("内容 Check 图标几何");
    let hover_icon = overlay_rect(&shown, "/3/0/0/2/c").expect("内容 Pressable 闭包图标几何");
    let loaded_rect = overlay_rect(&shown, "/3/0/1").expect("内容已加载图像几何");
    let broken_rect = overlay_rect(&shown, "/3/0/2").expect("内容坏图几何");
    let scroll_rect = overlay_rect(&shown, "/3/0/3").expect("内容 ScrollArea 几何");
    for (name, rect) in [
        ("info", info_icon),
        ("danger", danger_icon),
        ("hover", hover_icon),
        ("loaded", loaded_rect),
        ("broken", broken_rect),
        ("scroll", scroll_rect),
    ] {
        assert!(
            rect.origin.x >= modal_rect.origin.x
                && rect.origin.y >= modal_rect.origin.y
                && rect.origin.x + rect.size.width
                    <= modal_rect.origin.x + modal_rect.size.width + 0.01
                && rect.origin.y + rect.size.height
                    <= modal_rect.origin.y + modal_rect.size.height + 0.01,
            "{name} 内容几何落在 Modal 矩形内：modal={modal_rect:?} {name}={rect:?}"
        );
    }

    // 图标像素：信息性图标（primary）/危险色图标（danger）在各自内容盒内出现对应墨迹。
    assert!(
        count_near(&shown, info_icon, primary, 28) >= 2,
        "内容 Info 图标以 text.primary 绘制（primary={primary:?}，盒 {info_icon:?}）"
    );
    assert!(
        count_near(&shown, danger_icon, danger, 28) >= 2,
        "内容 Check 图标以 text.danger 绘制（danger={danger:?}，盒 {danger_icon:?}）"
    );
    assert!(
        count_near(&shown, hover_icon, danger, 28) < 2,
        "未悬停时 Pressable 闭包图标不是 danger 色"
    );

    // 图像解码/回调：等 on_load 与 on_error 各一次；Error 占位与已加载纯色像素。
    let settled = wait_for(&mut session, "内容图像加载/错误回调", |state| {
        state.loaded == 1 && state.errors == 1
    });
    assert_eq!(
        settled.geometry.overlays().len(),
        shown.geometry.overlays().len(),
        "几何在图像状态切换后不变"
    );
    let loaded_rect = overlay_rect(&settled, "/3/0/1").expect("已加载图像几何");
    let center = (
        loaded_rect.origin.x + loaded_rect.size.width / 2.0,
        loaded_rect.origin.y + loaded_rect.size.height / 2.0,
    );
    let loaded_pixel = probe(&settled, center.0, center.1);
    assert!(
        loaded_pixel[0].abs_diff(210) <= 2
            && loaded_pixel[1].abs_diff(40) <= 2
            && loaded_pixel[2].abs_diff(40) <= 2,
        "内容图像 Loaded 纯色绘制：实际 {loaded_pixel:?}"
    );
    let broken_rect = overlay_rect(&settled, "/3/0/2").expect("坏图几何");
    let broken_non_surface = count_near(&settled, broken_rect, [255, 255, 255], 255)
        .saturating_sub(count_near(&settled, broken_rect, overlay_surface, 6));
    assert!(
        broken_non_surface > 0,
        "坏图 Error 占位在内容内绘制（非 overlay 表面色像素）：{broken_non_surface}"
    );
    assert_eq!(session.state().loaded, 1, "on_load 只发一次");
    assert_eq!(session.state().errors, 1, "on_error 只发一次");
    // 再次推进时钟/捕获：重建不重复回调。
    session
        .advance_clock(Duration::from_millis(100))
        .expect("空闲推进");
    let _ = session.capture().expect("空闲捕获");
    assert_eq!(session.state().loaded, 1, "重建/空闲不重复 on_load");
    assert_eq!(session.state().errors, 1, "重建/空闲不重复 on_error");

    // Pressable 闭包 tone 换色：悬停内容内图标按钮 → 图标 ink 变为 danger，移开后恢复。
    let hover_point = (
        overlay_rect(&settled, "/3/0/0/2")
            .expect("内容 Pressable 目标几何")
            .origin
            .x
            + 10.0,
        overlay_rect(&settled, "/3/0/0/2")
            .expect("内容 Pressable 目标几何")
            .origin
            .y
            + 10.0,
    );
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let _ = session
            .run_script(&testing::InputScript::new().hover(hover_point.0, hover_point.1))
            .expect("悬停内容图标按钮");
        let capture = session.capture().expect("悬停捕获");
        let rect = overlay_rect(&capture, "/3/0/0/2/c").expect("悬停图标几何");
        if count_near(&capture, rect, danger, 28) >= 2 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "内容内 Pressable 闭包 tone 随 hover 切换为 danger 超时（盒 {rect:?}）"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = session
        .run_script(&testing::InputScript::new().move_to(4.0, 4.0))
        .expect("移开指针");
    let _ = session.capture().expect("移开后捕获");

    // 内容内 ScrollArea：滚轮在内容滚动区域上滚 24dp → 共享句柄偏移变化。
    let scroll_rect =
        overlay_rect(&session.capture().expect("滚动前捕获"), "/3/0/3").expect("内容滚动几何");
    let scroll_point = (
        scroll_rect.origin.x + scroll_rect.size.width / 2.0,
        scroll_rect.origin.y + scroll_rect.size.height / 2.0,
    );
    session
        .run_script(&testing::InputScript::new().scroll(scroll_point.0, scroll_point.1, 24.0))
        .expect("滚轮滚动内容");
    assert!(
        (session.state().scroll.offset().y - 24.0).abs() < 0.01,
        "内容内 ScrollArea 滚动偏移：{:?}",
        session.state().scroll.offset()
    );
    let scrolled = session.capture().expect("滚动后捕获");
    let scroll_rect = overlay_rect(&scrolled, "/3/0/3").expect("滚动后内容滚动几何");
    assert!(
        scroll_rect.size.height > 0.0,
        "滚动后内容滚动区域仍在内容几何读回中"
    );

    // Esc 关闭（焦点在内容图标按钮上，模态 trap 内）→ 退场后浮层/内容几何清空。
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭");
    assert!(!session.state().modal_open, "Esc 关闭 Modal");
    session
        .advance_clock(Duration::from_millis(300))
        .expect("推进退场");
    let closed = session.capture().expect("关闭后捕获");
    assert!(
        closed.geometry.overlays().is_empty(),
        "退场后无浮层/内容几何残留：{:?}",
        closed
            .geometry
            .overlays()
            .iter()
            .map(|overlay| overlay.path.clone())
            .collect::<Vec<_>>()
    );
}
