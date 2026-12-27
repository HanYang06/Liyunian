//! M5 Image 组件真实窗口行为（`ViewSession` + 运行时图像叶/根路径，页面只经 `gelv_components`）：
//! 信息性头像与装饰性缩略图在 HStack 内加载并绘制（默认 Cover + RADIUS_3）；`on_load` 每个来源一次、
//! Ping 重建不重复；`on_error` 一次、Error 盒内画 `error` 图标（danger 矢量墨迹）与空间允许时的
//! “无法加载图片”短文案（caption/text.primary），图标/文案都在既有盒内、盒子与相邻布局不变；
//! 24×24 极小盒只保留图标不显示文案。一个测试二进制只启动一次 GPUI 应用。
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_components::{Box, Element, HStack, Image, ImageSource, SizeRule, tokens};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::{Rect, Size};
use gelv_ui::image::ImageBitmap;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMode {
    Blank,
    Mail,
    Error,
    TinyError,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    View(ViewMode),
    AvatarLoaded,
    AvatarFailed,
    DecorLoaded,
    SmallFailed,
    Ping,
}

#[derive(Clone, Debug, Default)]
struct AppState {
    mode: Option<ViewMode>,
    log: Vec<&'static str>,
    pings: u32,
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::View(mode) => state.mode = Some(mode),
        Msg::AvatarLoaded => state.log.push("avatar-loaded"),
        Msg::AvatarFailed => state.log.push("avatar-failed"),
        Msg::DecorLoaded => state.log.push("decor-loaded"),
        Msg::SmallFailed => state.log.push("small-failed"),
        Msg::Ping => state.pings += 1,
    }
}

/// 已解码纯色位图来源（声明逻辑尺寸，布局 Hug 不依赖解码）。
fn decoded(id: &str, width: u32, height: u32, color: [u8; 4]) -> ImageSource {
    let rgba = color.repeat((width * height) as usize);
    let bitmap = ImageBitmap::from_rgba8(width, height, rgba).expect("合法位图");
    ImageSource::from_decoded(id, 1, bitmap, 1.0)
        .expect("合法来源")
        .with_logical_size(Size::new(f64::from(width), f64::from(height)))
        .expect("合法逻辑尺寸")
}

/// 坏来源（字节不可解码，后台解码进入 Error）。
fn broken(id: &str) -> ImageSource {
    ImageSource::from_bytes(id, 1, b"not an image".to_vec()).expect("合法来源")
}

#[derive(Clone)]
struct Assets {
    avatar: ImageSource,
    decor: ImageSource,
    bad: ImageSource,
    bad_small: ImageSource,
}

fn view(state: &AppState, assets: &Assets) -> Element<Msg> {
    match state.mode.unwrap_or(ViewMode::Blank) {
        ViewMode::Blank => Box::new().background(tokens::BG_CANVAS).into(),
        ViewMode::Mail => HStack::<Msg>::new()
            .child(
                HStack::<Msg>::new()
                    .gap(tokens::SPACE_5)
                    .child(
                        Image::new(assets.avatar.clone(), "发件人头像")
                            .fit(gelv_components::ImageFit::Cover)
                            .width(SizeRule::fixed(tokens::SPACE_8))
                            .height(SizeRule::fixed(tokens::SPACE_8))
                            .on_load(Msg::AvatarLoaded)
                            .on_error(Msg::AvatarFailed),
                    )
                    .child(
                        Image::decorative(assets.decor.clone())
                            .width(SizeRule::fixed(tokens::SPACE_7))
                            .height(SizeRule::fixed(tokens::SPACE_7))
                            .on_load(Msg::DecorLoaded),
                    ),
            )
            .into(),
        ViewMode::Error => HStack::<Msg>::new()
            .child(
                Image::new(assets.bad.clone(), "无法解码的头像")
                    .fit(gelv_components::ImageFit::Contain)
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_8))
                    .on_load(Msg::AvatarLoaded)
                    .on_error(Msg::AvatarFailed),
            )
            .into(),
        ViewMode::TinyError => HStack::<Msg>::new()
            .child(
                Image::decorative(assets.bad_small.clone())
                    .radius(tokens::RADIUS_FULL)
                    .width(SizeRule::fixed(tokens::SPACE_6))
                    .height(SizeRule::fixed(tokens::SPACE_6))
                    .on_error(Msg::SmallFailed),
            )
            .into(),
    }
}

fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn assert_rgb(
    image: &CapturedImage,
    x: f64,
    y: f64,
    expected: [u8; 3],
    tolerance: u8,
    context: &str,
) {
    let px = x.round().max(0.0) as u32;
    let py = y.round().max(0.0) as u32;
    let pixel = image
        .pixel(px, py)
        .unwrap_or_else(|| panic!("像素 ({px},{py}) 应在截图内"));
    let close = pixel[..3]
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({px},{py}) 期望 RGB {expected:?}（容差 {tolerance}），实际 {pixel:?}"
    );
}

fn bg_of(image: &CapturedImage) -> [u8; 3] {
    let pixel = image
        .pixel(image.width() - 8, image.height() - 8)
        .expect("右下角参考像素存在");
    [pixel[0], pixel[1], pixel[2]]
}

fn node_rect(capture: &ViewCapture, path: &str) -> Rect {
    let paths: Vec<&str> = capture
        .geometry
        .nodes()
        .iter()
        .map(|n| n.path.as_str())
        .collect();
    capture
        .geometry
        .node(path)
        .unwrap_or_else(|| panic!("几何节点 {path} 应存在；现有节点 {paths:?}"))
        .border_box
}

fn capture_until(
    session: &mut ViewSession<AppState, Msg>,
    timeout: Duration,
    what: &str,
    predicate: impl Fn(&AppState) -> bool,
) -> ViewCapture {
    let deadline = Instant::now() + timeout;
    loop {
        let capture = session.capture().expect("捕获截图");
        if predicate(session.state()) {
            return capture;
        }
        assert!(
            Instant::now() < deadline,
            "等待 {what} 超时；当前状态 {:?}",
            session.state()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// 区域内与基准色差异超过阈值的像素数（用于图标/文案墨迹探针）。
fn ink_in(image: &CapturedImage, region: (u32, u32, u32, u32), base: [u8; 3]) -> usize {
    let (x0, x1, y0, y1) = region;
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let Some(pixel) = image.pixel(x, y) else {
                continue;
            };
            if pixel[..3]
                .iter()
                .zip(base.iter())
                .any(|(actual, expected)| actual.abs_diff(*expected) > 8)
            {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn image_component_loads_paints_callbacks_and_error_chrome_in_real_window() {
    let host_theme = theme();
    let subtle = rgb(&host_theme, tokens::BG_SUBTLE);
    let danger = rgb(&host_theme, tokens::DANGER_DEFAULT);
    let red = [255, 0, 0];
    let green = [0, 255, 0];
    let assets = Assets {
        avatar: decoded("mail-avatar", 40, 40, [255, 0, 0, 255]),
        decor: decoded("mail-decor", 32, 32, [0, 255, 0, 255]),
        bad: broken("mail-bad-avatar"),
        bad_small: broken("mail-bad-small"),
    };
    let state = AppState {
        mode: Some(ViewMode::Mail),
        log: Vec::new(),
        pings: 0,
    };
    let view_assets = assets.clone();
    let mut session = ViewSession::new(
        host_theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        state,
        move |state: &AppState| view(state, &view_assets),
        update,
    )
    .expect("ViewSession 打开真实窗口");

    // 1) Mail 视图：HStack 内信息性头像（48×48 红）与装饰性缩略图（32×32 绿）；默认 Cover + RADIUS_3。
    let mail = capture_until(
        &mut session,
        Duration::from_secs(10),
        "头像与缩略图加载",
        |s| s.log.contains(&"avatar-loaded") && s.log.contains(&"decor-loaded"),
    );
    assert_eq!(session.state().log, vec!["avatar-loaded", "decor-loaded"]);
    let avatar_box = node_rect(&mail, "/0/0");
    let decor_box = node_rect(&mail, "/0/1");
    assert_eq!(
        (
            avatar_box.origin.x,
            avatar_box.origin.y,
            avatar_box.size.width,
            avatar_box.size.height
        ),
        (0.0, 0.0, 48.0, 48.0)
    );
    assert_eq!(
        (
            decor_box.origin.x,
            decor_box.origin.y,
            decor_box.size.width,
            decor_box.size.height
        ),
        (64.0, 0.0, 32.0, 32.0)
    );
    let bg = bg_of(&mail.image);
    assert_rgb(&mail.image, 24.0, 24.0, red, 3, "信息性头像中心红色");
    assert_rgb(&mail.image, 80.0, 16.0, green, 3, "装饰性缩略图中心绿色");
    assert_rgb(&mail.image, 0.0, 0.0, bg, 3, "默认 RADIUS_3 圆角外为背景");
    assert_rgb(&mail.image, 8.0, 8.0, red, 3, "头像圆角内近角为红色");
    assert_rgb(
        &mail.image,
        60.0,
        16.0,
        bg,
        3,
        "HStack gap（16dp）区域为背景",
    );

    // 2) Ping 重建（同身份同来源 sync 空操作）：on_load 不重复、像素与几何不变。
    session.sender().send(Msg::Ping);
    let pinged = session.capture().expect("Ping 后捕获");
    assert_eq!(session.state().pings, 1);
    assert_eq!(
        session.state().log,
        vec!["avatar-loaded", "decor-loaded"],
        "重建不重复 on_load"
    );
    assert_rgb(&pinged.image, 24.0, 24.0, red, 3, "重建后头像仍为红");
    assert_eq!(node_rect(&pinged, "/0/0"), avatar_box);

    // 3) Error 视图：96×48 盒内画 error 图标（danger 矢量墨迹）+ “无法加载图片”短文案（caption/primary），
    //    表面仍为 BG_SUBTLE、边框 danger、盒子 96×48 不变；on_error 恰好一次。
    session.sender().send(Msg::View(ViewMode::Error));
    let error = capture_until(
        &mut session,
        Duration::from_secs(10),
        "坏头像错误占位",
        |s| s.log.contains(&"avatar-failed"),
    );
    assert_eq!(
        session.state().log,
        vec!["avatar-loaded", "decor-loaded", "avatar-failed"],
        "on_error 恰好一次"
    );
    let error_box = node_rect(&error, "/0");
    assert_eq!(
        (
            error_box.origin.x,
            error_box.origin.y,
            error_box.size.width,
            error_box.size.height
        ),
        (0.0, 0.0, 96.0, 48.0)
    );
    assert_rgb(
        &error.image,
        8.0,
        8.0,
        subtle,
        3,
        "Error 表面 BG_SUBTLE（图标之外）",
    );
    assert_rgb(
        &error.image,
        48.0,
        0.0,
        danger,
        3,
        "Error 顶部 1dp danger 边框",
    );
    assert_rgb(
        &error.image,
        0.0,
        0.0,
        bg_of(&error.image),
        3,
        "Error 占位圆角外为背景",
    );
    let icon_ink = ink_in(&error.image, (38, 58, 8, 28), subtle);
    assert!(
        icon_ink > 20,
        "Error 盒上部应画 error 图标墨迹（{icon_ink} 像素）"
    );
    let label_ink = ink_in(&error.image, (8, 88, 32, 48), subtle);
    assert!(
        label_ink > 20,
        "Error 盒下部应画“无法加载图片”短文案墨迹（{label_ink} 像素）"
    );
    // Ping 重建不重复 on_error，错误占位（图标+文案）保持。
    session.sender().send(Msg::Ping);
    let error_pinged = session.capture().expect("Error 后 Ping 捕获");
    assert_eq!(session.state().pings, 2);
    assert_eq!(
        session.state().log,
        vec!["avatar-loaded", "decor-loaded", "avatar-failed"],
        "同来源重建不重复 on_error"
    );
    assert_eq!(node_rect(&error_pinged, "/0"), error_box);
    assert!(
        ink_in(&error_pinged.image, (38, 58, 8, 28), subtle) > 20,
        "重建后 error 图标仍在"
    );
    assert!(
        ink_in(&error_pinged.image, (8, 88, 32, 48), subtle) > 20,
        "重建后错误短文案仍在"
    );

    // 4) TinyError：24×24 极小盒（圆角 radius.full）只保留居中 error 图标（16dp），不显示短文案；
    //    表面仍为 BG_SUBTLE；新坏来源交付一次 on_error。
    session.sender().send(Msg::View(ViewMode::TinyError));
    let tiny = capture_until(
        &mut session,
        Duration::from_secs(10),
        "极小盒错误占位",
        |s| s.log.contains(&"small-failed"),
    );
    assert_eq!(
        session.state().log,
        vec![
            "avatar-loaded",
            "decor-loaded",
            "avatar-failed",
            "small-failed"
        ],
        "新来源只交付一次 on_error"
    );
    let tiny_box = node_rect(&tiny, "/0");
    assert_eq!(
        (
            tiny_box.origin.x,
            tiny_box.origin.y,
            tiny_box.size.width,
            tiny_box.size.height
        ),
        (0.0, 0.0, 24.0, 24.0)
    );
    // 图标在 (4,4)..(20,20) 居中；中心区域有墨迹、图标之外（左侧内缘）仍是 BG_SUBTLE 表面。
    let tiny_icon_ink = ink_in(&tiny.image, (5, 19, 5, 19), subtle);
    assert!(
        tiny_icon_ink > 8,
        "24×24 极小盒中心应画 error 图标（{tiny_icon_ink} 像素）"
    );
    assert_rgb(
        &tiny.image,
        1.0,
        12.0,
        subtle,
        3,
        "极小盒图标之外仍是 BG_SUBTLE 表面",
    );
    let tiny_bg = bg_of(&tiny.image);
    assert_rgb(
        &tiny.image,
        0.0,
        0.0,
        tiny_bg,
        3,
        "radius.full 圆角外为背景",
    );
    let _ = (assets.avatar, assets.decor, assets.bad, assets.bad_small);
}
