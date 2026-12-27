//! 运行时收尾真实窗口测试（`ViewSession`，一个测试二进制只启动一次 GPUI 应用）：
//! - `ReducedMotion::Full` 下状态层过渡的定时帧：悬停/按下/释放的多帧中间值 → 终值（90ms fast 过渡），
//!   以及过渡静止后空闲推进不改像素（无自重绘循环）；`Reduced` 下的即时时序由 `runtime_interaction`
//!   （悬停/按下当帧即为终值）与 `overlays_wiring_reduced` 覆盖；
//! - `ViewGeometry` 节点类别补全：Text 叶、Icon、Image、ScrollArea 占位盒与其内容子树、
//!   Pressable 内容（`/c`）、基础树滚动条几何（`scrollbars()`/`scrollbar`）与浮层宿主/内容元素几何；
//! - 焦点环不被祖先 `clip(true)` 裁剪：窗口级焦点环层绘制在裁剪容器外仍可见。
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
use std::time::Duration;

use gelv_token::{Color, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::icons::{Icon, IconGlyph, IconSize};
use gelv_ui::image::{ImageSource, ImageView};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::scroll::ScrollBarOrientation;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{CapturedImage, InputScript, ViewNodeKind, ViewSession};
use gelv_ui::{
    Box, Element, Frame, HStack, InteractionState, ManualClock, MessageSender, OverlayAlign,
    OverlayPlacement, OverlaySide, Popup, Pressable, ScrollArea, ScrollAxis, ScrollBarVisibility,
    ScrollState, SizeRule, Text, Theme, UiScale, VStack, tokens,
};

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

/// 把半透明状态层 token 以 sRGB 编码值 source-over 叠在给定底色上的期望像素。
fn blend(theme: &Theme, under: [u8; 3], token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let alpha = color.a();
    let channel = |value: u8, over: f64| {
        (f64::from(value) * (1.0 - alpha) + over * 255.0 * alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(under[0], color.r()),
        channel(under[1], color.g()),
        channel(under[2], color.b()),
    ]
}

fn rgb_close(actual: [u8; 3], expected: [u8; 3], tolerance: u8, context: &str) {
    let delta = actual
        .iter()
        .zip(expected.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(
        delta <= tolerance,
        "{context}: 实际 {actual:?} 期望 {expected:?}（容差 {tolerance}，差 {delta}）"
    );
}

/// 捕获图像按 dp 取像素（`UiScale::ONE`：有效缩放 1.0，捕获像素 = dp）。
fn pixel(image: &CapturedImage, x_dp: f64, y_dp: f64) -> [u8; 3] {
    let x = x_dp.round().max(0.0) as u32;
    let y = y_dp.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// 单个 96×48 按钮位于 (96,96)：状态层悬停/按下/释放过渡（内容闭包固定 `bg.surface`，
    /// 只由状态层权重着色）。
    Motion,
    /// 几何探针：Text / Icon / Image / ScrollArea（内容 4 行 × 24dp）+ Pressable + Popup。
    Geometry,
    /// 焦点环裁剪探针：`clip(true)` 的 Frame 恰好包住 96×48 按钮（同 (96,96)）。
    Ring,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Mode(Mode),
    Inc,
    OpenPopup(bool),
}

#[derive(Clone)]
struct AppState {
    mode: Mode,
    scroll: ScrollState,
    popup_open: bool,
    count: u32,
    image: ImageSource,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: Mode::Motion,
            scroll: ScrollState::new(),
            popup_open: false,
            count: 0,
            image: ImageSource::from_bytes("polish-image", 1, png_solid(8, 8, [210, 40, 40, 255]))
                .expect("合法图像来源"),
        }
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Mode(mode) => {
            state.mode = mode;
            state.popup_open = false;
            state.count = 0;
        }
        Msg::Inc => state.count += 1,
        Msg::OpenPopup(open) => state.popup_open = open,
    }
}

/// 纯色 PNG 编码（最小图像来源）。
fn png_solid(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgba = color.repeat((width * height) as usize);
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

fn spacer(
    width_dp: Token<gelv_token::Length>,
    height_dp: Token<gelv_token::Length>,
) -> Element<Msg> {
    Element::from(
        Box::new()
            .width(SizeRule::fixed(width_dp))
            .height(SizeRule::fixed(height_dp)),
    )
}

fn row(background: Token<Color>) -> Box {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_6))
        .background(background)
}

/// 固定 64×24dp 的 64×24 按钮（`bg.raised` 表面）；`on_press` 入队 `Msg::Inc`。
fn button(label: &str, message: Msg) -> Element<Msg> {
    Element::from(
        Pressable::new(|_state: InteractionState| -> Element<Msg> {
            Element::from(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_9))
                    .height(SizeRule::fixed(tokens::SPACE_6))
                    .background(tokens::BG_RAISED),
            )
        })
        .role(Role::Button)
        .name(label)
        .on_press(message),
    )
}

/// 96×48 状态层按钮（内容固定 `bg.surface`）。
fn surface_button(label: &str) -> Element<Msg> {
    Element::from(
        Pressable::new(|_state: InteractionState| -> Element<Msg> {
            Element::from(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_8))
                    .background(tokens::BG_SURFACE),
            )
        })
        .role(Role::Button)
        .name(label)
        .on_press(Msg::Inc),
    )
}

fn view(state: &AppState) -> Element<Msg> {
    match state.mode {
        Mode::Motion => Element::from(
            VStack::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(spacer(tokens::SPACE_10, tokens::SPACE_10))
                .child(
                    HStack::new()
                        .width(SizeRule::fill(FillWeight::ONE))
                        .height(SizeRule::fixed(tokens::SPACE_8))
                        .child(spacer(tokens::SPACE_10, tokens::SPACE_8))
                        .child(surface_button("motion")),
                ),
        ),
        Mode::Geometry => {
            let icon_row = HStack::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::ICON_LG))
                .child(IconGlyph::new(Icon::Minus).size(IconSize::Lg));
            let image = ImageView::decorative(state.image.clone())
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_8));
            let scroll = ScrollArea::new(state.scroll.clone())
                .axis(ScrollAxis::Vertical)
                .scrollbar(ScrollBarVisibility::Always)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .child(
                    VStack::new()
                        .child(row(tokens::ACCENT_DEFAULT))
                        .child(row(tokens::DANGER_DEFAULT))
                        .child(row(tokens::INFO_DEFAULT))
                        .child(row(tokens::SUCCESS_DEFAULT)),
                );
            let popup_content = Frame::<Msg>::column()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .background(tokens::BG_RAISED);
            let popup = Popup::<Msg>::new(button("弹层触发", Msg::OpenPopup(true)))
                .open(state.popup_open)
                .content(popup_content)
                .placement(OverlayPlacement::new(
                    OverlaySide::Bottom,
                    OverlayAlign::Start,
                ))
                .dismiss_on_outside_press(true)
                .on_open_change(Msg::OpenPopup);
            Element::from(
                VStack::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(Text::body("几何探针"))
                    .child(icon_row)
                    .child(image)
                    .child(scroll)
                    .child(button("几何按钮", Msg::Inc))
                    .child(popup),
            )
        }
        Mode::Ring => {
            let clipped = Frame::<Msg>::row()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .clip(true)
                .child(surface_button("ring"));
            Element::from(
                VStack::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(spacer(tokens::SPACE_10, tokens::SPACE_10))
                    .child(
                        HStack::new()
                            .width(SizeRule::fill(FillWeight::ONE))
                            .height(SizeRule::fixed(tokens::SPACE_8))
                            .child(spacer(tokens::SPACE_10, tokens::SPACE_8))
                            .child(clipped),
                    ),
            )
        }
    }
}

fn switch(session: &mut ViewSession<AppState, Msg>, mode: Mode) {
    session.sender().send(Msg::Mode(mode));
    let _ = session.capture().expect("清空场景捕获");
    let _ = session.capture().expect("切换模式后捕获");
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("脚本执行成功");
}

#[test]
fn runtime_polish_full_motion_timed_frames_geometry_kinds_and_focus_ring_clip() {
    let host_theme = theme();
    let surface = rgb_of(&host_theme, tokens::BG_SURFACE);
    let hover_layer = blend(&host_theme, surface, tokens::STATE_HOVER);
    let ring = rgb_of(&host_theme, tokens::FOCUS_RING);
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::clone(&clock),
        AppState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) Full 动态：状态层悬停过渡按定时帧推进（当刻 0 → 中间帧 → 90ms fast 终值） =====

    let initial = session.capture().expect("初始捕获");
    assert_eq!(
        pixel(&initial.image, 120.0, 120.0),
        surface,
        "初始按钮表面（状态层权重 0）"
    );
    run(&mut session, InputScript::new().hover(120.0, 120.0));
    let at_hover = session.capture().expect("悬停当刻捕获");
    assert_eq!(
        pixel(&at_hover.image, 120.0, 120.0),
        surface,
        "Full 动态下悬停当刻权重仍为 0（过渡等注入时钟推进）"
    );
    session
        .advance_clock(Duration::from_millis(30))
        .expect("推进到悬停过渡中段");
    let mid = session.capture().expect("悬停中间帧捕获");
    let mid_px = pixel(&mid.image, 120.0, 120.0);
    assert_ne!(mid_px, surface, "Full 动态下 30ms 中间帧已离开权重 0");
    assert_ne!(
        mid_px, hover_layer,
        "Full 动态下 30ms 尚未到达 90ms fast 过渡终值"
    );
    for channel in 0..3 {
        let (under, over, actual) = (surface[channel], hover_layer[channel], mid_px[channel]);
        let low = under.min(over);
        let high = under.max(over);
        assert!(
            actual >= low.saturating_sub(1) && actual <= high.saturating_add(1),
            "通道 {channel} 中间值 {actual} 应位于 {under} 与 {over} 之间（权重合成）"
        );
    }
    session
        .advance_clock(Duration::from_millis(1000))
        .expect("推进到悬停过渡结束");
    let settled = session.capture().expect("悬停终值捕获");
    rgb_close(
        pixel(&settled.image, 120.0, 120.0),
        hover_layer,
        3,
        "Full 动态下过渡结束后悬停叠画到达终值",
    );
    // 过渡已静止：继续推进时钟不产生新的状态变化（像素保持终值，无自重绘循环）。
    session
        .advance_clock(Duration::from_millis(400))
        .expect("空闲推进");
    let idle = session.capture().expect("空闲捕获");
    assert_eq!(
        pixel(&idle.image, 120.0, 120.0),
        pixel(&settled.image, 120.0, 120.0),
        "过渡静止后空闲推进不改变像素"
    );
    // 按下：pressed 过渡同样定时推进；释放激活消息 → update → 重建 → 重绘闭环。
    run(&mut session, InputScript::new().pointer_down(120.0, 120.0));
    session
        .advance_clock(Duration::from_millis(30))
        .expect("推进到按下过渡中段");
    let pressed_mid = session.capture().expect("按下中间帧捕获");
    let pressed_mid_px = pixel(&pressed_mid.image, 120.0, 120.0);
    assert_ne!(
        pressed_mid_px, hover_layer,
        "Full 动态下按下 30ms 已离开悬停终值"
    );
    session
        .advance_clock(Duration::from_millis(1000))
        .expect("推进到按下过渡结束");
    let pressed = session.capture().expect("按下终值捕获");
    let pressed_layer = blend(&host_theme, surface, tokens::STATE_PRESSED);
    rgb_close(
        pixel(&pressed.image, 120.0, 120.0),
        pressed_layer,
        3,
        "Full 动态下按下过渡终值（pressed 叠画覆盖 hover）",
    );
    run(&mut session, InputScript::new().pointer_up(120.0, 120.0));
    assert_eq!(
        session.state().count,
        1,
        "Full 动态下释放激活一次 → update 生效"
    );
    session
        .advance_clock(Duration::from_millis(1000))
        .expect("推进到释放过渡结束");
    let released = session.capture().expect("释放终值捕获");
    rgb_close(
        pixel(&released.image, 120.0, 120.0),
        hover_layer,
        3,
        "释放后回到悬停终值",
    );

    // ===== 2) ViewGeometry 节点类别：Text/Icon/Image/Scroll 内容/滚动条/交互内容 =====

    switch(&mut session, Mode::Geometry);
    let geometry_capture = session.capture().expect("几何捕获");
    let geometry = &geometry_capture.geometry;
    assert_eq!(geometry.node("/").expect("根").kind, ViewNodeKind::Box);
    let text = geometry.node("/0").expect("Text 叶几何");
    assert_eq!(text.kind, ViewNodeKind::Text, "Text 叶类别");
    assert!(
        text.has_baseline && text.baseline > 0.0,
        "Text 叶带内容基线"
    );
    let icon = geometry.node("/1/0").expect("Icon 节点几何");
    assert_eq!(icon.kind, ViewNodeKind::Icon, "IconGlyph 节点类别");
    assert!(
        icon.border_box.size.width > 0.0 && icon.border_box.size.height > 0.0,
        "Icon 节点尺寸非零：{:?}",
        icon.border_box
    );
    let image = geometry.node("/2").expect("Image 节点几何");
    assert_eq!(image.kind, ViewNodeKind::Image, "ImageView 节点类别");
    assert!(
        image.border_box.size.width > 0.0 && image.border_box.size.height > 0.0,
        "Image 节点尺寸非零：{:?}",
        image.border_box
    );
    let scroll = geometry.node("/3").expect("ScrollArea 节点几何");
    assert_eq!(scroll.kind, ViewNodeKind::Scroll, "ScrollArea 节点类别");
    assert!(
        scroll.border_box.size.width > 0.0 && scroll.border_box.size.height > 0.0,
        "ScrollArea 占位盒尺寸非零：{:?}",
        scroll.border_box
    );
    let content = geometry.node("/3/0").expect("滚动内容 VStack 几何");
    assert_eq!(content.kind, ViewNodeKind::Box, "滚动内容节点类别");
    assert!(
        content.content_box.size.height > scroll.border_box.size.height,
        "内容高度 {} 应超过视口 {}（纵向可滚动）",
        content.content_box.size.height,
        scroll.border_box.size.height
    );
    for index in 0..4 {
        let row_path = format!("/3/0/{index}");
        let row_geometry = geometry.node(&row_path).expect("滚动内容行几何");
        assert!(
            row_geometry.border_box.size.height > 0.0,
            "滚动内容行 {row_path} 高度非零"
        );
        let clipped = row_geometry
            .effective_clip
            .expect("滚动内容行应带祖先滚动视口裁剪");
        assert!(
            clipped.origin.y >= scroll.border_box.origin.y - 0.01
                && clipped.origin.y + clipped.size.height
                    <= scroll.border_box.origin.y + scroll.border_box.size.height + 0.01,
            "行 {index} 的有效裁剪应被滚动视口约束：{clipped:?}"
        );
    }
    // 基础树滚动条几何（Always）：纵向存在、落在视口内、thumb 位于轨道内；仅纵向轴无横向条目。
    let vbar = geometry
        .scrollbar("/3#scrollbar-v")
        .expect("纵向滚动条几何");
    assert_eq!(vbar.area, "/3", "滚动条所属滚动区域身份路径");
    assert_eq!(vbar.orientation, ScrollBarOrientation::Vertical);
    assert!(vbar.visible, "scrollbar(Always) 显隐策略：本帧可见");
    assert!((vbar.opacity - 1.0).abs() < 1e-9, "Always 不透明度为 1");
    assert!(
        vbar.track.size.width > 0.0 && vbar.track.size.height > 0.0,
        "滚动条轨道尺寸非零：{:?}",
        vbar.track
    );
    assert!(
        vbar.track.origin.x >= scroll.border_box.origin.x - 0.01
            && vbar.track.origin.y >= scroll.border_box.origin.y - 0.01
            && vbar.track.origin.x + vbar.track.size.width
                <= scroll.border_box.origin.x + scroll.border_box.size.width + 0.01
            && vbar.track.origin.y + vbar.track.size.height
                <= scroll.border_box.origin.y + scroll.border_box.size.height + 0.01,
        "滚动条轨道位于滚动视口内：轨道 {:?} 视口 {:?}",
        vbar.track,
        scroll.border_box
    );
    assert!(
        vbar.thumb.size.height > 0.0
            && vbar.thumb.size.height <= vbar.track.size.height + 0.01
            && vbar.thumb.origin.y >= vbar.track.origin.y - 0.01
            && vbar.thumb.origin.y + vbar.thumb.size.height
                <= vbar.track.origin.y + vbar.track.size.height + 0.01,
        "thumb 位于轨道内：thumb {:?} 轨道 {:?}",
        vbar.thumb,
        vbar.track
    );
    assert!(
        geometry.scrollbar("/3#scrollbar-h").is_none(),
        "仅纵向轴：不报告横向滚动条"
    );
    assert!(
        geometry.scrollbars().iter().all(|bar| bar.area == "/3"),
        "本场景基础树仅一个滚动区域"
    );
    // 交互内容：Pressable（/4）与其内容树（/4/c）。
    let pressable = geometry.node("/4").expect("Pressable 几何");
    assert_eq!(pressable.kind, ViewNodeKind::Box);
    let pressable_content = geometry.node("/4/c").expect("Pressable 内容几何");
    assert_eq!(pressable_content.kind, ViewNodeKind::Box);
    assert!(
        pressable_content.border_box.size.width > 0.0
            && pressable_content.border_box.size.height > 0.0,
        "Pressable 内容尺寸非零：{:?}",
        pressable_content.border_box
    );
    // 几何 JSON 导出含新节点类别与滚动条条目。
    let json = geometry.to_json();
    let json_nodes = json["nodes"].as_array().expect("geometry JSON nodes");
    assert!(
        json_nodes
            .iter()
            .any(|node| node["path"] == "/2" && node["kind"] == "image"),
        "JSON 节点含 image 类别"
    );
    assert!(
        json_nodes
            .iter()
            .any(|node| node["path"] == "/1/0" && node["kind"] == "icon"),
        "JSON 节点含 icon 类别"
    );
    assert!(
        json_nodes
            .iter()
            .any(|node| node["path"] == "/3" && node["kind"] == "scroll"),
        "JSON 节点含 scroll 类别"
    );
    let json_bars = json["scrollbars"]
        .as_array()
        .expect("geometry JSON scrollbars");
    assert!(
        json_bars
            .iter()
            .any(|bar| bar["path"] == "/3#scrollbar-v" && bar["orientation"] == "vertical"),
        "JSON 滚动条条目含纵向滚动条"
    );
    // 浮层内容元素几何（Popup 位于根子项 5）：宿主条目 root/5 与内容元素几何。
    session.sender().send(Msg::OpenPopup(true));
    session
        .advance_clock(Duration::from_millis(600))
        .expect("浮层打开过渡");
    let _ = session.capture().expect("浮层打开捕获");
    let opened = session.capture().expect("浮层打开后捕获");
    let overlays = opened.geometry.overlays();
    let host = overlays
        .iter()
        .find(|entry| entry.path == "root/5")
        .expect("Popup 宿主条目 root/5");
    assert!(
        host.rect.size.width > 0.0 && host.rect.size.height > 0.0,
        "浮层宿主矩形非零：{:?}",
        host.rect
    );
    let content_entry = overlays
        .iter()
        .find(|entry| entry.path.starts_with("/5/"))
        .expect("Popup 内容元素几何");
    assert!(
        content_entry.rect.size.width > 0.0 && content_entry.rect.size.height > 0.0,
        "浮层内容元素矩形非零：{:?}",
        content_entry.rect
    );

    // ===== 3) 焦点环不被祖先 clip(true) 裁剪：窗口级焦点环层在裁剪容器外仍绘制 =====

    switch(&mut session, Mode::Ring);
    run(&mut session, InputScript::new().key("tab"));
    let focused = session.capture().expect("焦点环捕获");
    let ring_button = focused
        .geometry
        .node("/1/1/0")
        .expect("裁剪容器内的 Pressable 几何");
    let clip = ring_button
        .effective_clip
        .expect("祖先 Frame clip(true) 应产生有效裁剪");
    assert!(
        clip.origin.x >= 96.0 - 0.01 && clip.size.height <= 48.0 + 0.01,
        "裁剪容器内容裁剪应贴合按钮盒：{clip:?}"
    );
    assert_eq!(
        pixel(&focused.image, 120.0, 120.0),
        surface,
        "焦点环不改变控件内部背景"
    );
    assert_eq!(
        pixel(&focused.image, 93.0, 120.0),
        ring,
        "焦点环在窗口级层绘制：位于 clip(true) 容器外的外环像素仍为 focus.ring 色"
    );
}
