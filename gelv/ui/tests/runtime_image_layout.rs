#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::float_cmp,
    clippy::needless_pass_by_value
)]
//! 真实窗口测试：公开低层原语 ImageView 作为布局叶嵌套在 HStack/Grid/Adaptive/SplitPane/ScrollArea 中——
//! 盒子先于像素（闸门阻塞时 Loading 占位且几何不变）、Loaded 像素与默认圆角、Grid 单元格位置、Adaptive 只挂
//! 选中方案内的图像（未选方案不加载/不回调）、SplitPane 两窗格、HStack 内 Fill 宽度、Error 占位与
//! on_error 一次、同身份切源、卸载后不再回调、重挂载缓存命中、空闲重建不重复 on_load；ScrollArea 内图像
//! 随滚动平移并按视口 effective_clip 裁剪（几何读回为元素身份路径，未选 Adaptive 方案无节点）。
//! 一个测试二进制只启动一次 GPUI 会话。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::{Point, Rect, Size};
use gelv_ui::image::{ImageDecodeGate, ImageSource, ImageView, set_runtime_image_decode_gate};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{
    Adaptive, Box, Element, Grid, GridTrack, HStack, ManualClock, MessageSender, ScrollArea,
    ScrollState, SizeRule, SplitDirection, SplitPane, SplitRatio, SplitState, Theme, UiScale,
    VStack, tokens,
};

/// 仓库真实主题（light）。
fn light_theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("真实主题")
}

/// 取语义颜色 token 的 sRGB 8 位值。
fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

/// 编码纯色 RGBA PNG。
fn png_solid(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgba = color.repeat((width * height) as usize);
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

/// 声明逻辑尺寸的纯色来源（布局 Hug 第一帧不依赖解码元数据）。
fn declared(id: &str, width: u32, height: u32, color: [u8; 4]) -> ImageSource {
    ImageSource::from_bytes(id, 1, png_solid(width, height, color))
        .expect("合法来源")
        .with_logical_size(Size::new(f64::from(width), f64::from(height)))
        .expect("合法逻辑尺寸")
}

/// 闸门守卫：在会话之前不启用清理；Drop 先释放闸门并清除全局钩子（声明在 session 之后 → 先于会话 drop），
/// 避免会话 Drop 时工作线程仍阻塞在闸门前。
struct GateGuard(ImageDecodeGate);

impl Drop for GateGuard {
    fn drop(&mut self) {
        self.0.release();
        set_runtime_image_decode_gate(None);
    }
}

#[derive(Clone)]
struct Assets {
    red: ImageSource,
    blue: ImageSource,
    green: ImageSource,
    bad: ImageSource,
}

#[derive(Clone, Debug)]
struct State {
    phase: u32,
    loads: [u32; 3],
    errors: [u32; 3],
    pings: u32,
    /// ScrollArea 共享滚动句柄（跨重建保留偏移）与「已发滚动消息」标记。
    scroll: ScrollState,
    scrolled: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Loaded(u32),
    Failed(u32),
    Phase(u32),
    Ping,
    ScrollY(f64),
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Loaded(tag) => state.loads[tag as usize] += 1,
        Msg::Failed(tag) => state.errors[tag as usize] += 1,
        Msg::Phase(phase) => state.phase = phase,
        Msg::Ping => state.pings += 1,
        Msg::ScrollY(dy) => {
            let _ = state.scroll.scroll_by(Point::new(0.0, dy));
            state.scrolled = true;
        }
    }
}

/// 装饰性图像叶（默认 Cover、RADIUS_3、Hug 尺寸），带回调标签。
fn leaf(source: &ImageSource, tag: u32) -> ImageView<Msg> {
    ImageView::decorative(source.clone())
        .on_load(Msg::Loaded(tag))
        .on_error(Msg::Failed(tag))
}

/// 当前阶段对应的视图：每组布局都让同一批来源落在不同的身份路径上。
fn view(state: &State, assets: &Assets) -> Element<Msg> {
    match state.phase {
        0 | 8 => Element::from(
            HStack::new()
                .child(leaf(&assets.red, 0))
                .child(leaf(&assets.blue, 1)),
        ),
        1 => Element::from(
            Grid::new()
                .columns([
                    GridTrack::fixed(tokens::SPACE_10),
                    GridTrack::fixed(tokens::SPACE_10),
                ])
                .child(leaf(&assets.red, 0))
                .child(leaf(&assets.blue, 1)),
        ),
        2 => Element::from(
            Adaptive::new()
                .compact(HStack::new().child(leaf(&assets.blue, 1)))
                .medium(HStack::new().child(leaf(&assets.blue, 1)))
                .expanded(HStack::new().child(leaf(&assets.red, 0))),
        ),
        3 => {
            let split = SplitPane::new(
                SplitDirection::Horizontal,
                SplitState::new(SplitRatio::HALF),
            )
            .first(leaf(&assets.red, 0))
            .second(leaf(&assets.blue, 1));
            Element::from(split)
        }
        4 => Element::from(
            HStack::new().width(SizeRule::fill(FillWeight::ONE)).child(
                leaf(&assets.red, 0)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            ),
        ),
        5 => Element::from(
            HStack::new().child(
                ImageView::new(assets.bad.clone(), "坏图示例")
                    .width(SizeRule::fixed(tokens::SPACE_8))
                    .height(SizeRule::fixed(tokens::SPACE_8))
                    .on_load(Msg::Loaded(2))
                    .on_error(Msg::Failed(2)),
            ),
        ),
        6 => Element::from(HStack::new().child(leaf(&assets.green, 0))),
        9 => Element::from(
            ScrollArea::new(state.scroll.clone())
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .child(
                    VStack::new()
                        .child(leaf(&assets.red, 0))
                        .child(leaf(&assets.blue, 1)),
                ),
        ),
        _ => Element::from(Box::new().background(tokens::BG_CANVAS)),
    }
}

/// 循环捕获直到状态谓词成立（每次 capture 等待已排队消息/帧稳定），超时 panic。
fn capture_until(
    session: &mut ViewSession<State, Msg>,
    timeout: Duration,
    what: &str,
    predicate: impl Fn(&State) -> bool,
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

/// 断言像素 RGB 在容差内等于期望值。
fn assert_rgb(
    image: &CapturedImage,
    x: u32,
    y: u32,
    expected: [u8; 3],
    tolerance: u8,
    context: &str,
) {
    let pixel = image
        .pixel(x, y)
        .unwrap_or_else(|| panic!("像素 ({x},{y}) 应在截图内"));
    let close = pixel[..3]
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({x},{y}) 期望 RGB {expected:?}（容差 {tolerance}），实际 {pixel:?}"
    );
}

/// 读回布局几何节点的 border box（dp；UiScale 1.0 下与截图像素坐标一致）。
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

/// 盒子中心像素坐标。
fn center(rect: &Rect) -> (u32, u32) {
    (
        (rect.origin.x + rect.size.width / 2.0).floor() as u32,
        (rect.origin.y + rect.size.height / 2.0).floor() as u32,
    )
}

/// 未绘制区域的参考背景（视口右下角）。
fn bg_of(image: &CapturedImage) -> [u8; 3] {
    let pixel = image
        .pixel(image.width() - 8, image.height() - 8)
        .expect("右下角参考像素存在");
    [pixel[0], pixel[1], pixel[2]]
}

/// 断言盒子尺寸（dp）在容差内。
fn assert_box(rect: &Rect, x: f64, y: f64, width: f64, height: f64, context: &str) {
    let close = (rect.origin.x - x).abs() <= 0.01
        && (rect.origin.y - y).abs() <= 0.01
        && (rect.size.width - width).abs() <= 0.01
        && (rect.size.height - height).abs() <= 0.01;
    assert!(
        close,
        "{context}：期望盒子 ({x},{y}) {width}×{height}，实际 ({}, {}) {}×{}",
        rect.origin.x, rect.origin.y, rect.size.width, rect.size.height
    );
}

#[test]
fn image_view_participates_in_layout_as_a_leaf_with_callbacks_and_boxes_before_pixels() {
    let theme = light_theme();
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let subtle = rgb_of(&theme, tokens::BG_SUBTLE);
    let danger = rgb_of(&theme, tokens::DANGER_DEFAULT);
    let red_rgb = [255, 0, 0];
    let blue_rgb = [0, 0, 255];
    let green_rgb = [0, 255, 0];
    let assets = Assets {
        red: declared("leaf-red", 40, 40, [255, 0, 0, 255]),
        blue: declared("leaf-blue", 40, 40, [0, 0, 255, 255]),
        green: declared("leaf-green", 40, 40, [0, 255, 0, 255]),
        bad: ImageSource::from_bytes("leaf-bad", 1, b"not an image".to_vec()).expect("合法来源"),
    };
    let gate = ImageDecodeGate::new(); // 初始关闭：后台解码阻塞，先看 Loading 占位与盒子
    set_runtime_image_decode_gate(Some(gate.clone()));
    let state = State {
        phase: 0,
        loads: [0; 3],
        errors: [0; 3],
        pings: 0,
        scroll: ScrollState::new(),
        scrolled: false,
    };
    let view_assets = assets.clone();
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        state,
        move |state: &State| view(state, &view_assets),
        update,
    )
    .expect("ViewSession 打开真实窗口");
    let _guard = GateGuard(gate.clone());

    // 1) HStack + 两个 Hug 图像（声明逻辑尺寸 40×40）：盒子在像素前由布局确定；闸门阻塞时画 Loading 占位。
    let loading = session.capture().expect("Loading 捕获");
    assert_eq!(
        session.state().loads,
        [0, 0, 0],
        "闸门阻塞时尚未交付 on_load"
    );
    let root = node_rect(&loading, "/");
    assert_box(&root, 0.0, 0.0, 80.0, 40.0, "HStack Hug 根（80×40）");
    let red_box = node_rect(&loading, "/0");
    assert_box(&red_box, 0.0, 0.0, 40.0, 40.0, "HStack 第一个图像叶");
    let blue_box = node_rect(&loading, "/1");
    assert_box(&blue_box, 40.0, 0.0, 40.0, 40.0, "HStack 第二个图像叶");
    let bg = bg_of(&loading.image);
    assert_rgb(
        &loading.image,
        20,
        20,
        subtle,
        2,
        "Loading 占位表面（BG_SUBTLE）",
    );
    assert_rgb(
        &loading.image,
        60,
        20,
        subtle,
        2,
        "第二个图像的 Loading 占位",
    );
    assert_rgb(
        &loading.image,
        0,
        0,
        bg,
        2,
        "默认 RADIUS_3 圆角外的占位为背景",
    );
    assert_rgb(&loading.image, 100, 20, bg, 2, "HStack 盒子外为背景");

    // 2) 释放闸门：后台解码完成唤醒一帧，on_load 每个来源恰好一次；Loaded 像素出现，盒子不变。
    gate.release();
    let loaded = capture_until(
        &mut session,
        Duration::from_secs(10),
        "HStack 图像加载",
        |s| s.loads[0] >= 1 && s.loads[1] >= 1,
    );
    assert_eq!(
        session.state().loads,
        [1, 1, 0],
        "两个图像各交付一次 on_load"
    );
    assert_eq!(session.state().errors, [0, 0, 0]);
    assert_box(
        &node_rect(&loaded, "/0"),
        0.0,
        0.0,
        40.0,
        40.0,
        "Loaded 后盒子不变",
    );
    assert_box(
        &node_rect(&loaded, "/1"),
        40.0,
        0.0,
        40.0,
        40.0,
        "Loaded 后第二盒不变",
    );
    assert_rgb(
        &loaded.image,
        20,
        20,
        red_rgb,
        2,
        "HStack 第一个图像红色中心",
    );
    assert_rgb(
        &loaded.image,
        60,
        20,
        blue_rgb,
        2,
        "HStack 第二个图像蓝色中心",
    );
    assert_rgb(&loaded.image, 36, 20, red_rgb, 2, "红色图像右沿内侧");
    assert_rgb(&loaded.image, 44, 20, blue_rgb, 2, "蓝色图像左沿内侧");
    assert_rgb(&loaded.image, 0, 0, bg, 2, "RADIUS_3 圆角外为背景（透明）");
    assert_rgb(&loaded.image, 8, 8, red_rgb, 2, "圆角内的近角为红色");

    // 3) 仅 Ping 重建（同源 sync 空操作）：不重复 on_load，几何与像素不变。
    session.sender().send(Msg::Ping);
    let pinged = session.capture().expect("Ping 后捕获");
    assert_eq!(session.state().pings, 1);
    assert_eq!(session.state().loads, [1, 1, 0], "普通重建不重复 on_load");
    assert_rgb(&pinged.image, 20, 20, red_rgb, 2, "Ping 后红色保持");
    assert_box(
        &node_rect(&pinged, "/0"),
        0.0,
        0.0,
        40.0,
        40.0,
        "Ping 后盒子保持",
    );

    // 4) Grid：两列固定 96dp，图像叶按单元格定位。身份路径仍为 /0、/1 且来源相同：sync 空操作，
    //    不重复 on_load，只更新布局盒子（重建保持挂载状态）。
    session.sender().send(Msg::Phase(1));
    let grid = capture_until(&mut session, Duration::from_secs(10), "Grid 布局", |s| {
        s.phase == 1
    });
    assert_eq!(
        session.state().loads,
        [1, 1, 0],
        "同身份同来源不重复 on_load"
    );
    let grid_red = node_rect(&grid, "/0");
    let grid_blue = node_rect(&grid, "/1");
    assert_box(&grid_red, 0.0, 0.0, 40.0, 40.0, "Grid 第一格图像叶");
    assert_box(
        &grid_blue,
        96.0,
        0.0,
        40.0,
        40.0,
        "Grid 第二列图像叶（固定列 96dp）",
    );
    let (rx, ry) = center(&grid_red);
    let (bx, by) = center(&grid_blue);
    assert_rgb(&grid.image, rx, ry, red_rgb, 2, "Grid 第一格红色");
    assert_rgb(&grid.image, bx, by, blue_rgb, 2, "Grid 第二格蓝色");
    assert_rgb(
        &grid.image,
        60,
        20,
        bg_of(&grid.image),
        2,
        "Grid 两列之间（第一列剩余空间）为背景",
    );

    // 5) Adaptive 根（Fill → 视口 1600dp → Expanded）：只挂载选中方案内的图像；compact/medium 的蓝色图
    //    像不加载、不回调、不绘制；Expanded 里的红色图像走缓存命中并交付一次 on_load。几何节点用元素身份
    //    路径：compact=/0、medium=/1、expanded=/2（选中），故红色图像在 /2/0；未选方案不产生几何节点。
    session.sender().send(Msg::Phase(2));
    let adaptive = capture_until(
        &mut session,
        Duration::from_secs(10),
        "Adaptive 图像加载",
        |s| s.loads[0] >= 2,
    );
    assert_eq!(
        session.state().loads,
        [2, 1, 0],
        "未选方案内的图像不得加载或回调"
    );
    assert_eq!(session.state().errors, [0, 0, 0]);
    let adaptive_red = node_rect(&adaptive, "/2/0");
    assert_box(
        &adaptive_red,
        0.0,
        0.0,
        40.0,
        40.0,
        "Expanded 方案内的图像叶",
    );
    let (ax, ay) = center(&adaptive_red);
    assert_rgb(
        &adaptive.image,
        ax,
        ay,
        red_rgb,
        2,
        "Adaptive 选中方案内的红色图像",
    );
    assert_rgb(
        &adaptive.image,
        116,
        20,
        bg_of(&adaptive.image),
        2,
        "未选方案的蓝色图像不绘制",
    );
    assert!(
        adaptive.geometry.node("/0/0").is_none() && adaptive.geometry.node("/1/0").is_none(),
        "未选方案（compact/medium）内不应有几何节点"
    );
    assert!(
        adaptive.geometry.node("/2").is_some(),
        "选中方案（Expanded，lowered 位置 2）应有几何节点"
    );

    // 6) SplitPane 两窗格：图像叶分别位于左右窗格起点；分隔条在 laid 子项 2。
    session.sender().send(Msg::Phase(3));
    let split = capture_until(
        &mut session,
        Duration::from_secs(10),
        "SplitPane 图像加载",
        |s| s.loads[0] >= 3 && s.loads[1] >= 2,
    );
    assert_eq!(session.state().loads, [3, 2, 0]);
    let split_red = node_rect(&split, "/0");
    let split_blue = node_rect(&split, "/1");
    assert_box(&split_red, 0.0, 0.0, 40.0, 40.0, "SplitPane 第一窗格图像叶");
    assert_eq!(
        split_blue.origin.y, 0.0,
        "SplitPane 第二窗格图像叶与第一窗格同顶边"
    );
    assert!(
        split_blue.origin.x > 700.0 && split_blue.origin.x + split_blue.size.width < 1600.0,
        "第二窗格图像叶应在右半视口内（x={}）",
        split_blue.origin.x
    );
    assert_box(
        &split_blue,
        split_blue.origin.x,
        0.0,
        40.0,
        40.0,
        "SplitPane 第二窗格图像叶尺寸",
    );
    let (srx, sry) = center(&split_red);
    let (sbx, sby) = center(&split_blue);
    assert_rgb(&split.image, srx, sry, red_rgb, 2, "左窗格红色图像");
    assert_rgb(&split.image, sbx, sby, blue_rgb, 2, "右窗格蓝色图像");
    assert_rgb(
        &split.image,
        (split_blue.origin.x - 20.0) as u32,
        20,
        bg_of(&split.image),
        2,
        "两窗格之间无图像绘制",
    );

    // 7) HStack 内 Fill 宽度 + Fixed 高度：在父布局有界约束内填满整行（1600dp），高度为 SPACE_7=32dp。
    session.sender().send(Msg::Phase(4));
    let fill = capture_until(&mut session, Duration::from_secs(10), "Fill 布局", |s| {
        s.phase == 4
    });
    assert_eq!(
        session.state().loads,
        [3, 2, 0],
        "同一身份 /0 改尺寸不重复 on_load"
    );
    let row = node_rect(&fill, "/");
    let fill_box = node_rect(&fill, "/0");
    assert_box(
        &fill_box,
        0.0,
        0.0,
        row.size.width,
        32.0,
        "Fill 宽度铺满 HStack，高度为 SPACE_7",
    );
    assert_eq!(row.size.width, 1600.0, "根 HStack Fill 宽度为视口 dp 宽");
    // 内缩 100px 避开纹理最外沿采样（40px 源拉伸到 1600px 时最右缘偶发 1–3 级过滤偏差）。
    let far_right = (fill_box.size.width - 100.0) as u32;
    assert_rgb(
        &fill.image,
        far_right,
        16,
        red_rgb,
        4,
        "Fill 图像右端（内缩）仍为红色",
    );
    assert_rgb(
        &fill.image,
        far_right,
        40,
        bg_of(&fill.image),
        2,
        "固定高度之下为背景",
    );

    // 8) 坏来源：Error 占位（BG_SUBTLE 表面 + DANGER 1dp 边框）在固定 48×48 盒内；on_error 恰好一次。
    session.sender().send(Msg::Phase(5));
    let error = capture_until(
        &mut session,
        Duration::from_secs(10),
        "坏图像错误占位",
        |s| s.errors[2] >= 1,
    );
    assert_eq!(session.state().errors, [0, 0, 1], "坏来源交付一次 on_error");
    assert_eq!(session.state().loads, [3, 2, 0], "坏来源不增加 on_load");
    let error_box = node_rect(&error, "/0");
    assert_box(
        &error_box,
        0.0,
        0.0,
        48.0,
        48.0,
        "Error 图像叶保持 Fixed(SPACE_8) 盒",
    );
    // error 占位 chrome（image-assets §4）：48×48 盒（宽 < 96dp）只画居中 error 图标（20dp，danger 矢量墨迹），
    // 不显示短文案；图标之外的 (8,24) 保持 BG_SUBTLE 表面。
    assert_rgb(
        &error.image,
        8,
        24,
        subtle,
        2,
        "Error 占位表面为 BG_SUBTLE（图标之外）",
    );
    let icon_ink = (14..34_u32)
        .flat_map(|y| (14..34_u32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let pixel = error.image.pixel(x, y).expect("Error 盒图标区域像素");
            pixel[..3]
                .iter()
                .zip(subtle.iter())
                .any(|(actual, expected)| actual.abs_diff(*expected) > 8)
        })
        .count();
    assert!(
        icon_ink > 20,
        "48×48 Error 盒中心应画 error 图标墨迹（图标区域内与表面不同的像素 {icon_ink}）"
    );
    assert_rgb(&error.image, 24, 0, danger, 2, "Error 顶部 1dp danger 边框");
    assert_rgb(
        &error.image,
        0,
        0,
        bg_of(&error.image),
        2,
        "Error 占位圆角外为背景",
    );
    session.sender().send(Msg::Ping);
    let error_pinged = session.capture().expect("Error 后 Ping 捕获");
    assert_eq!(session.state().pings, 2);
    assert_eq!(
        session.state().errors,
        [0, 0, 1],
        "同来源重建不重复 on_error"
    );
    assert_rgb(
        &error_pinged.image,
        8,
        24,
        subtle,
        2,
        "Error 占位保持（图标之外）",
    );

    // 9) 同身份切源（/0：坏来源 → 绿色 40×40）：旧图不残留、盒子随布局更新；新来源交付一次 on_load。
    session.sender().send(Msg::Phase(6));
    let green = capture_until(
        &mut session,
        Duration::from_secs(10),
        "切源到绿色",
        |s| s.loads[0] >= 4,
    );
    assert_eq!(
        session.state().loads,
        [4, 2, 0],
        "切源后新来源交付一次 on_load"
    );
    assert_eq!(session.state().errors, [0, 0, 1]);
    let green_box = node_rect(&green, "/0");
    assert_box(
        &green_box,
        0.0,
        0.0,
        40.0,
        40.0,
        "切源后图像叶盒子按新规则重排",
    );
    assert_rgb(
        &green.image,
        20,
        20,
        green_rgb,
        2,
        "切源后中心为绿色（旧坏图占位不残留）",
    );
    assert_rgb(&green.image, 8, 8, green_rgb, 2, "切源后近角为绿色");

    // 10) 视图改为 Box 根（无图像）：布局图像叶卸载、纹理释放、不再绘制；卸载不交付任何回调。
    session.sender().send(Msg::Phase(7));
    let removed = capture_until(
        &mut session,
        Duration::from_secs(10),
        "移除全部图像",
        |s| s.phase == 7,
    );
    assert_eq!(session.state().loads, [4, 2, 0], "卸载不增加 on_load");
    assert_eq!(session.state().errors, [0, 0, 1], "卸载不增加 on_error");
    assert!(
        removed.geometry.node("/0").is_none(),
        "Box 根下不应再有图像几何节点"
    );
    assert_rgb(&removed.image, 20, 20, canvas, 2, "移除后只画 Box 根背景");
    session.sender().send(Msg::Ping);
    let removed_pinged = session.capture().expect("移除后 Ping 捕获");
    assert_eq!(session.state().pings, 3);
    assert_eq!(session.state().loads, [4, 2, 0], "卸载后旧来源不交付旧事件");
    assert_rgb(
        &removed_pinged.image,
        20,
        20,
        canvas,
        2,
        "移除后画面保持 Box 背景",
    );

    // 11) 重新挂载 HStack 两个图像（同来源仍在运行时缓存）：再次关闭闸门，重挂载若是缓存命中就直接
    //     Loaded（不经后台解码、不闪 Loading），各交付一次 on_load、像素正确；若缓存未命中会停在 Loading 超时。
    gate.close();
    session.sender().send(Msg::Phase(8));
    let remounted = capture_until(
        &mut session,
        Duration::from_secs(10),
        "重新挂载图像",
        |s| s.loads[0] >= 5 && s.loads[1] >= 3,
    );
    assert_eq!(
        session.state().loads,
        [5, 3, 0],
        "重新挂载每个来源交付一次 on_load"
    );
    assert_eq!(session.state().errors, [0, 0, 1]);
    assert_box(
        &node_rect(&remounted, "/0"),
        0.0,
        0.0,
        40.0,
        40.0,
        "重新挂载红色盒子",
    );
    assert_box(
        &node_rect(&remounted, "/1"),
        40.0,
        0.0,
        40.0,
        40.0,
        "重新挂载蓝色盒子",
    );
    assert_rgb(&remounted.image, 20, 20, red_rgb, 2, "重新挂载后红色");
    assert_rgb(&remounted.image, 60, 20, blue_rgb, 2, "重新挂载后蓝色");
    assert_rgb(
        &remounted.image,
        0,
        0,
        bg_of(&remounted.image),
        2,
        "重新挂载后圆角外为背景",
    );
    // 12) ScrollArea 内的图像叶（scroll-wiring 合入后）：垂直视口 96×64，内容 VStack 两张 40×40 图像
    //     （内容高 80 → 可滚 16dp）；初始 offset 0 时红色 y∈[0,40) 与蓝色 y∈[40,80)（被视口裁到 64），
    //     y≥64 视口外为背景；发送竖直滚动 16dp 后内容上移：红色 box.y=-16、蓝色 box.y=24，图像仍被视口裁剪。
    session.sender().send(Msg::Phase(9));
    let scrolled_top = capture_until(
        &mut session,
        Duration::from_secs(10),
        "ScrollArea 图像加载",
        |s| s.phase == 9 && s.loads[0] >= 6 && s.loads[1] >= 4,
    );
    assert_eq!(
        session.state().loads,
        [6, 4, 0],
        "ScrollArea 内新身份图像各交付一次 on_load"
    );
    assert_box(
        &node_rect(&scrolled_top, "/0/0"),
        0.0,
        0.0,
        40.0,
        40.0,
        "ScrollArea 内容第一张图像叶（offset 0，布局坐标）",
    );
    assert_box(
        &node_rect(&scrolled_top, "/0/1"),
        0.0,
        40.0,
        40.0,
        40.0,
        "ScrollArea 内容第二张图像叶（offset 0，布局坐标）",
    );
    let clip_blue = scrolled_top
        .geometry
        .node("/0/1")
        .and_then(|node| node.effective_clip)
        .expect("ScrollArea 内图像叶应继承视口裁剪");
    assert_box(&clip_blue, 0.0, 0.0, 96.0, 64.0, "ScrollArea 视口有效裁剪");
    assert_rgb(
        &scrolled_top.image,
        20,
        20,
        red_rgb,
        2,
        "滚动前红色图像可见",
    );
    assert_rgb(
        &scrolled_top.image,
        20,
        50,
        blue_rgb,
        2,
        "滚动前蓝色图像在视口内可见",
    );
    assert_rgb(
        &scrolled_top.image,
        20,
        70,
        bg_of(&scrolled_top.image),
        2,
        "滚动视口下方不绘制（视口裁剪）",
    );
    assert_rgb(
        &scrolled_top.image,
        110,
        20,
        bg_of(&scrolled_top.image),
        2,
        "滚动视口右侧不绘制",
    );
    session.sender().send(Msg::ScrollY(16.0));
    let scrolled = capture_until(
        &mut session,
        Duration::from_secs(10),
        "ScrollArea 滚动后",
        |s| s.scrolled,
    );
    assert_eq!(
        session.state().loads,
        [6, 4, 0],
        "滚动不重新加载来源/不重复 on_load"
    );
    assert_box(
        &node_rect(&scrolled, "/0/0"),
        0.0,
        -16.0,
        40.0,
        40.0,
        "滚动 16dp 后红色图像按偏移上移",
    );
    assert_box(
        &node_rect(&scrolled, "/0/1"),
        0.0,
        24.0,
        40.0,
        40.0,
        "滚动 16dp 后蓝色图像按偏移上移",
    );
    assert_rgb(&scrolled.image, 20, 10, red_rgb, 2, "滚动后红色图像可见");
    assert_rgb(&scrolled.image, 20, 40, blue_rgb, 2, "滚动后蓝色图像可见");
    assert_rgb(
        &scrolled.image,
        20,
        70,
        bg_of(&scrolled.image),
        2,
        "滚动后视口下方仍不绘制（视口裁剪）",
    );
}
