//! 真实 Windows 窗口的离屏截图探针：中文文本渲染、圆角裁剪阴影、浮层、虚拟列表、DPI 缩放。
//!
//! GPUI 0.3.0 在 Windows 上不提供 `VisualTestAppContext`（macOS only），`gpui_platform`
//! 的 headless renderer 工厂在 Windows 返回 None。但 Windows 真实窗口的 `PlatformWindow`
//! 实现了 `render_to_image`（D3D11 staging readback，feature = test-support），所以预检
//! 用真实窗口 + `Window::render_to_image()` 出图，窗口位置固定在屏幕左上附近、约 1 秒后关闭。
//!
//! 用法：`cargo run --bin visual -- text|shadow|overlay|list|dpi`

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, AnyWindowHandle, App, Bounds, BoxShadow, Context, FontWeight, QuitMode, Render,
    ScrollStrategy, UniformListScrollHandle, Window, WindowBounds, WindowOptions, anchored,
    deferred, div, hsla, point, prelude::*, px, rgb, size, uniform_list,
};
use gpui_platform::application;
use gpui_precheck::{FIXED_FONT_FAMILY, evidence_dir, load_fixed_font, phys, rgba_at};
use image::RgbaImage;
use serde_json::{Value, json};

type Outcome = Rc<RefCell<Option<Result<Value, String>>>>;

fn canvas() -> impl IntoElement {
    // 占位：实际画布在各场景里直接写 div().size_full().bg(...)。
    div()
}

// ----------------------------------------------------------------------------
// 中文文本渲染
// ----------------------------------------------------------------------------

const PARA: &str = "理与念项目格律是只属于理与念的闭集 UI 基座，它负责 token 对象模型、主题文件访问、原语、组件、陈列室与验收测试。中文断行遵守标点避头尾与西文单词边界；URL https://example.com/very/long/path/that/keeps/going 有确定的断行策略。";

struct TextView;

impl Render for TextView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0xffffff))
            .flex()
            .flex_col()
            .items_start()
            .p(px(28.0))
            .gap(px(10.0))
            .font_family(FIXED_FONT_FAMILY)
            .child(
                div()
                    .text_size(px(26.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0x111827))
                    .child("理与念 · 格律 UI 基座预检"),
            )
            .child(
                div()
                    .text_size(px(17.0))
                    .line_height(px(26.0))
                    .text_color(rgb(0x1f2937))
                    .child("Hello, 理与念! 中文与 English 混排。"),
            )
            .child(
                div()
                    .w(px(520.0))
                    .text_size(px(15.0))
                    .line_height(px(25.0))
                    .text_color(rgb(0x374151))
                    .child(PARA),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .line_height(px(25.0))
                    .text_color(rgb(0x374151))
                    .child("标点：，。！？；：「引号」『双引号』（全角括号）、避头尾测试。"),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .line_height(px(25.0))
                    .text_color(rgb(0x374151))
                    .child("Emoji: 😀🚀✅  Combining: e\u{301} vs é  Fullwidth: ＡＢＣ１２３"),
            )
            .child(
                div()
                    .font_family("Segoe UI")
                    .text_size(px(15.0))
                    .line_height(px(25.0))
                    .text_color(rgb(0x374151))
                    .child("Segoe UI + 系统回退：中文回退测试 Fallback。"),
            )
    }
}

fn count_non_background(image: &RgbaImage, bg: [u8; 4]) -> usize {
    image
        .pixels()
        .filter(|p| {
            (p[0] as i32 - bg[0] as i32).abs() > 3
                || (p[1] as i32 - bg[1] as i32).abs() > 3
                || (p[2] as i32 - bg[2] as i32).abs() > 3
        })
        .count()
}

// ----------------------------------------------------------------------------
// 阴影与圆角裁剪
// ----------------------------------------------------------------------------

fn contact_shadow() -> BoxShadow {
    BoxShadow::new(px(0.0), px(1.0), hsla(0.0, 0.0, 0.0, 0.12)).blur_radius(px(1.5))
}

fn ambient_shadow() -> BoxShadow {
    BoxShadow::new(px(0.0), px(6.0), hsla(0.0, 0.0, 0.0, 0.10))
        .blur_radius(px(10.0))
        .spread_radius(px(-1.0))
}

fn spread_shadow() -> BoxShadow {
    BoxShadow::new(px(0.0), px(4.0), hsla(0.0, 0.0, 0.0, 0.25))
        .blur_radius(px(8.0))
        .spread_radius(px(8.0))
}

fn card(x: f32, y: f32, w: f32, h: f32, radius: f32, shadows: Vec<BoxShadow>) -> gpui::Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded(px(radius))
        .bg(rgb(0xffffff))
        .border_1()
        .border_color(rgb(0xe1e4e8))
        .shadow(shadows)
}

struct ShadowView;

impl Render for ShadowView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .bg(rgb(0xf0f2f5))
            // A：双层阴影（接触 + 环境）
            .child(card(
                56.0,
                40.0,
                200.0,
                120.0,
                12.0,
                vec![contact_shadow(), ambient_shadow()],
            ))
            // A2：单层接触阴影对照组
            .child(card(
                300.0,
                40.0,
                200.0,
                120.0,
                12.0,
                vec![contact_shadow()],
            ))
            // B：正 spread 阴影
            .child(card(544.0, 40.0, 200.0, 120.0, 12.0, vec![spread_shadow()]))
            // C1：overflow_hidden + rounded 父容器里的大 spread 阴影子块（应被父级裁剪）
            .child(
                div()
                    .absolute()
                    .left(px(56.0))
                    .top(px(280.0))
                    .w(px(240.0))
                    .h(px(140.0))
                    .rounded(px(16.0))
                    .overflow_hidden()
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgb(0xe1e4e8))
                    .child(
                        div()
                            .absolute()
                            .left(px(150.0))
                            .top(px(80.0))
                            .w(px(60.0))
                            .h(px(40.0))
                            .rounded(px(8.0))
                            .bg(rgb(0x3b82f6))
                            .shadow(vec![
                                BoxShadow::new(px(0.0), px(0.0), hsla(0.0, 0.0, 0.0, 0.50))
                                    .blur_radius(px(6.0)),
                                BoxShadow::new(px(0.0), px(0.0), hsla(0.0, 0.0, 0.0, 0.35))
                                    .blur_radius(px(6.0))
                                    .spread_radius(px(16.0)),
                            ]),
                    ),
            )
            // C2：圆角裁剪下的子内容（无自身圆角的琥珀色块应被父级圆角裁掉四角）
            .child(
                div()
                    .absolute()
                    .left(px(340.0))
                    .top(px(280.0))
                    .w(px(240.0))
                    .h(px(140.0))
                    .rounded(px(24.0))
                    .overflow_hidden()
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgb(0xe1e4e8))
                    .child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .w(px(240.0))
                            .h(px(140.0))
                            .bg(rgb(0xf59e0b)),
                    ),
            )
            // C3：规避验证——子内容自己带同样的圆角，圆角处不再漏色（GPUI 0.3.0 只裁剪矩形）。
            .child(
                div()
                    .absolute()
                    .left(px(340.0))
                    .top(px(450.0))
                    .w(px(240.0))
                    .h(px(100.0))
                    .rounded(px(24.0))
                    .overflow_hidden()
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgb(0xe1e4e8))
                    .child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .w(px(240.0))
                            .h(px(100.0))
                            .rounded(px(24.0))
                            .bg(rgb(0xf59e0b)),
                    ),
            )
    }
}

fn is_canvas(c: [u8; 4]) -> bool {
    (c[0] as i32 - 240).abs() <= 2
        && (c[1] as i32 - 242).abs() <= 2
        && (c[2] as i32 - 245).abs() <= 2
}
fn is_white(c: [u8; 4]) -> bool {
    c[0] >= 253 && c[1] >= 253 && c[2] >= 253
}
fn is_darker_than_canvas(c: [u8; 4], margin: i32) -> bool {
    (c[0] as i32) < 240 - margin
}
fn is_amber(c: [u8; 4]) -> bool {
    c[0] >= 235 && (c[1] as i32 - 158).abs() <= 12 && c[2] <= 30
}

fn analyze_shadow(image: &RgbaImage, scale: f32) -> Value {
    let sample = |lx: f32, ly: f32| -> [u8; 4] {
        let x = phys(lx, scale).min(image.width() - 1);
        let y = phys(ly, scale).min(image.height() - 1);
        rgba_at(image, x, y)
    };
    let mut samples = BTreeMap::new();
    let mut add = |name: &str, lx: f32, ly: f32, samples: &mut BTreeMap<String, Value>| {
        let c = sample(lx, ly);
        samples.insert(name.to_string(), json!({ "logical": [lx, ly], "rgba": c }));
        c
    };
    let bg_far = add("canvas_far", 760.0, 560.0, &mut samples);
    let a_interior = add("A_interior", 156.0, 100.0, &mut samples);
    let a_below_4 = add("A_below_4", 156.0, 164.0, &mut samples);
    let a_below_8 = add("A_below_8", 156.0, 172.0, &mut samples);
    let a2_below_8 = add("A2_below_8", 400.0, 172.0, &mut samples);
    let a_far_below = add("A_far_below", 156.0, 232.0, &mut samples);
    let b_left_6 = add("B_left_6", 538.0, 100.0, &mut samples);
    let a_corner_outside = add("A_corner_outside", 58.0, 42.0, &mut samples);
    let a_corner_inside = add("A_corner_inside", 70.0, 54.0, &mut samples);
    let c1_inside_shadow = add("C1_inside_shadow", 286.0, 380.0, &mut samples);
    let c1_inside_white = add("C1_inside_white", 90.0, 300.0, &mut samples);
    let c1_outside = add("C1_outside_clip", 304.0, 380.0, &mut samples);
    let c2_corner_outside = add("C2_corner_outside_clip", 343.0, 283.0, &mut samples);
    let c2_center = add("C2_center", 460.0, 350.0, &mut samples);
    let c3_corner = add("C3_rounded_child_corner", 343.0, 453.0, &mut samples);
    let c3_center = add("C3_center", 460.0, 500.0, &mut samples);

    let checks = vec![
        json!({ "name": "canvas_background_color", "pass": is_canvas(bg_far) }),
        json!({ "name": "surface_interior_is_white", "pass": is_white(a_interior) }),
        json!({ "name": "multi_layer_shadow_visible_below_4px", "pass": is_darker_than_canvas(a_below_4, 4) }),
        json!({ "name": "multi_layer_shadow_visible_below_8px", "pass": is_darker_than_canvas(a_below_8, 3) }),
        json!({ "name": "multi_layer_darker_than_single_layer_at_8px", "pass": (a_below_8[0] as i32) + 2 < (a2_below_8[0] as i32) }),
        json!({ "name": "shadow_fades_to_canvas_far_below", "pass": is_canvas(a_far_below) }),
        json!({ "name": "positive_spread_shadow_extends_left", "pass": is_darker_than_canvas(b_left_6, 4) }),
        json!({ "name": "shadow_respects_rounded_corner_outside", "pass": !is_white(a_corner_outside) }),
        json!({ "name": "rounded_corner_inside_is_white", "pass": is_white(a_corner_inside) }),
        json!({ "name": "child_shadow_visible_inside_clip_parent", "pass": !is_white(c1_inside_shadow) && c1_inside_shadow[0] < 245 }),
        json!({ "name": "clip_parent_interior_is_white", "pass": is_white(c1_inside_white) }),
        json!({ "name": "child_shadow_clipped_by_parent", "pass": is_canvas(c1_outside) }),
        json!({ "name": "rounded_clip_cuts_child_corners", "pass": is_canvas(c2_corner_outside) }),
        json!({ "name": "rounded_clip_child_visible_in_center", "pass": is_amber(c2_center) }),
        json!({ "name": "rounded_child_workaround_avoids_corner_leak", "pass": !is_amber(c3_corner) && is_amber(c3_center) }),
    ];
    json!({
        "scale": scale,
        "image_size": [image.width(), image.height()],
        "samples": samples,
        "checks": checks,
        "all_checks_pass": checks.iter().all(|c| c["pass"].as_bool().unwrap_or(false)),
    })
}

// ----------------------------------------------------------------------------
// 浮层截图
// ----------------------------------------------------------------------------

struct OverlayShotView;

impl Render for OverlayShotView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0xffffff))
            .child(
                div()
                    .absolute()
                    .left(px(40.0))
                    .top(px(40.0))
                    .w(px(560.0))
                    .h(px(110.0))
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(0x333333))
                    .bg(rgb(0xeef2f7))
                    .child(
                        div()
                            .absolute()
                            .left(px(40.0))
                            .top(px(58.0))
                            .w(px(180.0))
                            .h(px(36.0))
                            .rounded(px(6.0))
                            .bg(rgb(0x3b82f6))
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(FIXED_FONT_FAMILY)
                            .text_size(px(14.0))
                            .text_color(rgb(0xffffff))
                            .child("打开浮层"),
                    )
                    .child(
                        deferred(
                            anchored()
                                .anchor(Anchor::TopLeft)
                                .position(point(px(60.0), px(96.0)))
                                .snap_to_window_with_margin(px(8.0))
                                .child(
                                    div()
                                        .w(px(300.0))
                                        .h(px(150.0))
                                        .rounded(px(10.0))
                                        .bg(rgb(0xffffff))
                                        .border_1()
                                        .border_color(rgb(0xcccccc))
                                        .shadow(vec![contact_shadow(), ambient_shadow()])
                                        .p(px(12.0))
                                        .font_family(FIXED_FONT_FAMILY)
                                        .text_size(px(14.0))
                                        .line_height(px(22.0))
                                        .text_color(rgb(0x111827))
                                        .child("浮层内容：不被父级 overflow_hidden 裁剪，并且盖在下方条纹内容之上。"),
                                ),
                        )
                        .with_priority(1),
                    ),
            )
            .children((0..5usize).map(|i| {
                div()
                    .absolute()
                    .left(px(40.0))
                    .top(px(180.0 + i as f32 * 44.0))
                    .w(px(560.0))
                    .h(px(36.0))
                    .bg(if i % 2 == 0 { rgb(0xfde68a) } else { rgb(0xbfdbfe) })
            }))
    }
}

// ----------------------------------------------------------------------------
// 虚拟列表截图
// ----------------------------------------------------------------------------

type Ranges = Rc<RefCell<Vec<(usize, usize)>>>;

struct ListShotView {
    handle: UniformListScrollHandle,
    ranges: Ranges,
}

impl Render for ListShotView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ranges = self.ranges.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(16.0))
            .bg(rgb(0xffffff))
            .font_family(FIXED_FONT_FAMILY)
            .text_size(px(14.0))
            .child(
                div()
                    .w(px(360.0))
                    .h(px(260.0))
                    .border_1()
                    .border_color(rgb(0xcccccc))
                    .child(
                        uniform_list(
                            "rows",
                            10_000,
                            cx.processor(
                                move |_this, range: std::ops::Range<usize>, _window, _cx| {
                                    ranges.borrow_mut().push((range.start, range.end));
                                    range
                                        .map(|i| {
                                            div()
                                                .h(px(28.0))
                                                .w_full()
                                                .flex()
                                                .items_center()
                                                .px(px(8.0))
                                                .border_b_1()
                                                .border_color(rgb(0xeeeeee))
                                                .child(format!("第 {} 条：收件箱中文列表项", i + 1))
                                        })
                                        .collect::<Vec<_>>()
                                },
                            ),
                        )
                        .track_scroll(&self.handle)
                        .h_full(),
                    ),
            )
    }
}

// ----------------------------------------------------------------------------
// DPI 实时切换截图
// ----------------------------------------------------------------------------

struct DpiView;

impl Render for DpiView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .bg(rgb(0xf0f2f5))
            .font_family(FIXED_FONT_FAMILY)
            .child(card(
                60.0,
                60.0,
                220.0,
                120.0,
                12.0,
                vec![contact_shadow(), ambient_shadow()],
            ))
            .child(
                div()
                    .absolute()
                    .left(px(60.0))
                    .top(px(160.0))
                    .w(px(220.0))
                    .h(px(24.0))
                    .text_size(px(16.0))
                    .text_color(rgb(0x111827))
                    .child("DPI 测试：中文与 English"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(360.0))
                    .top(px(60.0))
                    .w(px(180.0))
                    .h(px(120.0))
                    .rounded(px(24.0))
                    .overflow_hidden()
                    .bg(rgb(0xf59e0b)),
            )
    }
}

#[cfg(target_os = "windows")]
fn send_dpi_changed(hwnd_value: isize, dpi: u32, width: f32, height: f32) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_DPICHANGED};
    let scale = dpi as f32 / 96.0;
    let mut rect = RECT {
        left: 40,
        top: 40,
        right: 40 + (width * scale) as i32,
        bottom: 40 + (height * scale) as i32,
    };
    let wparam = WPARAM(((dpi as usize) << 16) | dpi as usize);
    let lparam = LPARAM(&mut rect as *mut RECT as isize);
    unsafe {
        SendMessageW(
            HWND(hwnd_value as *mut c_void),
            WM_DPICHANGED,
            Some(wparam),
            Some(lparam),
        );
    }
}

// ----------------------------------------------------------------------------
// 运行器
// ----------------------------------------------------------------------------

fn run_simple<V: Render + 'static>(
    name: &'static str,
    width: f32,
    height: f32,
    build: impl FnOnce() -> V + 'static,
    after: impl FnOnce(&RgbaImage, f32) -> Value + 'static,
) -> anyhow::Result<Value> {
    let shot_path = evidence_dir("screenshots").join(format!("{name}.png"));
    let outcome: Outcome = Rc::new(RefCell::new(None));
    let outcome_in_run = outcome.clone();
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = outcome_in_run.clone();
            if let Err(error) = load_fixed_font(cx) {
                *outcome.borrow_mut() = Some(Err(format!("加载固定字体失败: {error:#}")));
                cx.quit();
                return;
            }
            let bounds = Bounds {
                origin: point(px(24.0), px(24.0)),
                size: size(px(width), px(height)),
            };
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    focus: false,
                    show: true,
                    ..Default::default()
                },
                move |_, cx| cx.new(|_| build()),
            );
            cx.spawn(async move |cx| {
                let window = match opening.await {
                    Ok(window) => window,
                    Err(error) => {
                        *outcome.borrow_mut() = Some(Err(format!("open_window 失败: {error:#}")));
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let handle: AnyWindowHandle = *window;
                for _ in 0..8 {
                    cx.background_executor().timer(Duration::from_millis(30)).await;
                    cx.update(|cx| cx.refresh_windows());
                }
                let captured = handle.update(cx, |_, window, _| {
                    let bounds = window.bounds();
                    let viewport = window.viewport_size();
                    let scale = window.scale_factor();
                    let image = window.render_to_image();
                    (bounds, viewport, scale, image)
                });
                let saved = match captured {
                    Ok((bounds, viewport, scale, Ok(image))) => match image.save(&shot_path) {
                        Ok(()) => {
                            let analysis = after(&image, scale);
                            let report = json!({
                                "scenario": name,
                                "window_bounds_logical": { "x": bounds.origin.x.as_f32(), "y": bounds.origin.y.as_f32(), "w": bounds.size.width.as_f32(), "h": bounds.size.height.as_f32() },
                                "viewport_logical": { "w": viewport.width.as_f32(), "h": viewport.height.as_f32() },
                                "scale_factor": scale,
                                "image": { "w": image.width(), "h": image.height() },
                                "screenshot": shot_path.display().to_string(),
                                "analysis": analysis,
                            });
                            println!("{}", serde_json::to_string_pretty(&report).unwrap());
                            Ok(report)
                        }
                        Err(error) => Err(format!("保存截图失败: {error:#}")),
                    },
                    Ok((_, _, _, Err(error))) => Err(format!("render_to_image 失败: {error:#}")),
                    Err(error) => Err(format!("update_window 失败: {error:#}")),
                };
                *outcome.borrow_mut() = Some(saved.clone());
                if let Ok(report) = &saved {
                    let analysis_path = evidence_dir("analysis").join(format!("{name}.json"));
                    let _ = std::fs::write(analysis_path, serde_json::to_string_pretty(report).unwrap());
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let result = outcome.borrow().clone();
    match result {
        Some(Ok(report)) => Ok(report),
        Some(Err(error)) => anyhow::bail!("{error}"),
        None => anyhow::bail!("事件循环退出但没有产出结果"),
    }
}

fn run_list() -> anyhow::Result<Value> {
    let out_dir = evidence_dir("screenshots");
    let top_path = out_dir.join("list-top.png");
    let scrolled_path = out_dir.join("list-scrolled.png");
    let outcome: Outcome = Rc::new(RefCell::new(None));
    let outcome_in_run = outcome.clone();
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = outcome_in_run.clone();
            if let Err(error) = load_fixed_font(cx) {
                *outcome.borrow_mut() = Some(Err(format!("加载固定字体失败: {error:#}")));
                cx.quit();
                return;
            }
            let handle = UniformListScrollHandle::new();
            let ranges: Ranges = Rc::new(RefCell::new(Vec::new()));
            let bounds = Bounds {
                origin: point(px(24.0), px(24.0)),
                size: size(px(640.0), px(400.0)),
            };
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    focus: false,
                    show: true,
                    ..Default::default()
                },
                {
                    let handle = handle.clone();
                    let ranges = ranges.clone();
                    move |_, cx| {
                        cx.new(|_| ListShotView {
                            handle,
                            ranges,
                        })
                    }
                },
            );
            cx.spawn(async move |cx| {
                let window = match opening.await {
                    Ok(window) => window,
                    Err(error) => {
                        *outcome.borrow_mut() = Some(Err(format!("open_window 失败: {error:#}")));
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let any: AnyWindowHandle = *window;
                for _ in 0..8 {
                    cx.background_executor().timer(Duration::from_millis(30)).await;
                    cx.update(|cx| cx.refresh_windows());
                }
                let top_snapshot: Vec<(usize, usize)> = ranges.borrow().clone();
                let top_img = any.update(cx, |_, window, _| window.render_to_image());
                let top_ok = matches!(&top_img, Ok(Ok(image)) if image.save(&top_path).is_ok());

                ranges.borrow_mut().clear();
                handle.scroll_to_item(9000, ScrollStrategy::Top);
                any.update(cx, |_, window, _| window.refresh()).ok();
                for _ in 0..6 {
                    cx.background_executor().timer(Duration::from_millis(30)).await;
                    cx.update(|cx| cx.refresh_windows());
                }
                let scrolled_snapshot: Vec<(usize, usize)> = ranges.borrow().clone();
                let scrolled_img = any.update(cx, |_, window, _| window.render_to_image());
                let scrolled_ok = matches!(&scrolled_img, Ok(Ok(image)) if image.save(&scrolled_path).is_ok());

                let items_at_top: usize = top_snapshot.iter().map(|(a, b)| b - a).sum();
                let new_scrolled: Vec<(usize, usize)> = {
                    let mut v = scrolled_snapshot.clone();
                    v.dedup();
                    v
                };
                let contains_9000 = new_scrolled.iter().any(|(a, b)| *a <= 9000 && 9000 < *b);
                let report = json!({
                    "scenario": "list",
                    "total_items": 10_000,
                    "screenshots": { "top": top_path.display().to_string(), "scrolled": scrolled_path.display().to_string() },
                    "top_capture_saved": top_ok,
                    "scrolled_capture_saved": scrolled_ok,
                    "top_render_calls": top_snapshot.len(),
                    "top_items_rendered_across_calls": items_at_top,
                    "top_ranges_tail": top_snapshot.iter().rev().take(6).collect::<Vec<_>>(),
                    "scrolled_ranges": new_scrolled,
                    "scrolled_range_contains_9000": contains_9000,
                    "checks": [
                        { "name": "top_capture_saved", "pass": top_ok },
                        { "name": "scrolled_capture_saved", "pass": scrolled_ok },
                        { "name": "virtualized_at_top", "pass": items_at_top > 0 && items_at_top < 500 },
                        { "name": "scroll_to_9000_renders_target", "pass": contains_9000 },
                    ],
                });
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
                let analysis_path = evidence_dir("analysis").join("list.json");
                let _ = std::fs::write(analysis_path, serde_json::to_string_pretty(&report).unwrap());
                *outcome.borrow_mut() = Some(Ok(report));
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let result = outcome.borrow().clone();
    match result {
        Some(Ok(report)) => Ok(report),
        Some(Err(error)) => anyhow::bail!("{error}"),
        None => anyhow::bail!("事件循环退出但没有产出结果"),
    }
}

fn run_dpi() -> anyhow::Result<Value> {
    #[cfg(not(target_os = "windows"))]
    {
        anyhow::bail!("DPI 探针只在 Windows 上运行");
    }
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let out_dir = evidence_dir("screenshots");
        let outcome: Outcome = Rc::new(RefCell::new(None));
        let outcome_in_run = outcome.clone();
        application()
            .with_quit_mode(QuitMode::LastWindowClosed)
            .run(move |cx: &mut App| {
                let outcome = outcome_in_run.clone();
                if let Err(error) = load_fixed_font(cx) {
                    *outcome.borrow_mut() = Some(Err(format!("加载固定字体失败: {error:#}")));
                    cx.quit();
                    return;
                }
                let bounds = Bounds {
                    origin: point(px(24.0), px(24.0)),
                    size: size(px(800.0), px(600.0)),
                };
                let opening = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(gpui::TitlebarOptions {
                            title: Some("GPUI DPI Probe".into()),
                            appears_transparent: true,
                            ..Default::default()
                        }),
                        focus: false,
                        show: true,
                        ..Default::default()
                    },
                    |_, cx| cx.new(|_| DpiView),
                );
                cx.spawn(async move |cx| {
                    let window = match opening.await {
                        Ok(window) => window,
                        Err(error) => {
                            *outcome.borrow_mut() = Some(Err(format!("open_window 失败: {error:#}")));
                            cx.update(|cx| cx.quit());
                            return;
                        }
                    };
                    let any: AnyWindowHandle = *window;
                    for _ in 0..6 {
                        cx.background_executor().timer(Duration::from_millis(30)).await;
                        cx.update(|cx| cx.refresh_windows());
                    }
                    let hwnd_value = match any.update(cx, |_, window, _| {
                        window.window_handle().map(|h| match h.as_raw() {
                            RawWindowHandle::Win32(w) => w.hwnd.get() as isize,
                            _ => 0,
                        })
                    }) {
                        Ok(Ok(value)) if value != 0 => value,
                        Ok(Ok(_)) => {
                            *outcome.borrow_mut() = Some(Err("窗口句柄不是 Win32 HWND".to_string()));
                            cx.update(|cx| cx.quit());
                            return;
                        }
                        other => {
                            *outcome.borrow_mut() = Some(Err(format!("获取窗口句柄失败: {other:?}")));
                            cx.update(|cx| cx.quit());
                            return;
                        }
                    };
                    let mut steps = Vec::new();
                    for dpi in [96u32, 120, 144, 180, 192] {
                        let sender = std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(60));
                            send_dpi_changed(hwnd_value, dpi, 800.0, 600.0);
                        });
                        cx.background_executor().timer(Duration::from_millis(260)).await;
                        cx.update(|cx| cx.refresh_windows());
                        cx.background_executor().timer(Duration::from_millis(120)).await;
                        cx.update(|cx| cx.refresh_windows());
                        let _ = sender.join();
                        cx.background_executor().timer(Duration::from_millis(80)).await;
                        let shot_path = out_dir.join(format!("dpi-{dpi}.png"));
                        let captured = any.update(cx, |_, window, _| {
                            let scale = window.scale_factor();
                            let viewport = window.viewport_size();
                            let bounds = window.bounds();
                            let image = window.render_to_image();
                            (scale, viewport, bounds, image)
                        });
                        match captured {
                            Ok((scale, viewport, bounds, Ok(image))) => {
                                let saved = image.save(&shot_path).is_ok();
                                let expected_w = (viewport.width.as_f32() * scale).round() as u32;
                                let expected_h = (viewport.height.as_f32() * scale).round() as u32;
                                let sample = |lx: f32, ly: f32| -> [u8; 4] {
                                    let x = phys(lx, scale).min(image.width().saturating_sub(1));
                                    let y = phys(ly, scale).min(image.height().saturating_sub(1));
                                    rgba_at(&image, x, y)
                                };
                                let interior = sample(170.0, 120.0);
                                let shadow = sample(170.0, 188.0);
                                let amber = sample(430.0, 120.0);
                                steps.push(json!({
                                    "target_dpi": dpi,
                                    "scale_factor": scale,
                                    "viewport_logical": { "w": viewport.width.as_f32(), "h": viewport.height.as_f32() },
                                    "window_bounds_logical": { "x": bounds.origin.x.as_f32(), "y": bounds.origin.y.as_f32(), "w": bounds.size.width.as_f32(), "h": bounds.size.height.as_f32() },
                                    "image": { "w": image.width(), "h": image.height() },
                                    "expected_image_from_viewport_times_scale": { "w": expected_w, "h": expected_h },
                                    "image_matches_viewport_times_scale": image.width() == expected_w && image.height() == expected_h,
                                    "screenshot_saved": saved,
                                    "samples": { "card_interior": interior, "shadow_below": shadow, "amber": amber },
                                    "card_interior_white": is_white(interior),
                                    "shadow_below_darker_than_canvas": is_darker_than_canvas(shadow, 2),
                                    "amber_rounded_clip_visible": is_amber(amber),
                                }));
                            }
                            Ok((_, _, _, Err(error))) => {
                                steps.push(json!({ "target_dpi": dpi, "error": format!("render_to_image 失败: {error:#}") }));
                            }
                            Err(error) => {
                                steps.push(json!({ "target_dpi": dpi, "error": format!("update_window 失败: {error:#}") }));
                            }
                        }
                    }
                    let all_ok = steps.iter().all(|s| {
                        s["scale_factor"].as_f64().is_some()
                            && s["image_matches_viewport_times_scale"].as_bool().unwrap_or(false)
                            && s["screenshot_saved"].as_bool().unwrap_or(false)
                            && s["card_interior_white"].as_bool().unwrap_or(false)
                            && s["shadow_below_darker_than_canvas"].as_bool().unwrap_or(false)
                            && s["amber_rounded_clip_visible"].as_bool().unwrap_or(false)
                    });
                    let report = json!({
                        "scenario": "dpi",
                        "steps": steps,
                        "all_steps_pass": all_ok,
                    });
                    println!("{}", serde_json::to_string_pretty(&report).unwrap());
                    let analysis_path = evidence_dir("analysis").join("dpi.json");
                    let _ = std::fs::write(analysis_path, serde_json::to_string_pretty(&report).unwrap());
                    *outcome.borrow_mut() = Some(Ok(report));
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });
        let result = outcome.borrow().clone();
        match result {
            Some(Ok(report)) => Ok(report),
            Some(Err(error)) => anyhow::bail!("{error}"),
            None => anyhow::bail!("事件循环退出但没有产出结果"),
        }
    }
}

fn main() -> anyhow::Result<()> {
    let scenario = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "text".to_string());
    match scenario.as_str() {
        "text" => {
            run_simple(
                "text",
                800.0,
                600.0,
                || TextView,
                |image, scale| {
                    let non_bg = count_non_background(image, [255, 255, 255, 255]);
                    json!({
                        "scale": scale,
                        "image_size": [image.width(), image.height()],
                        "non_white_pixels": non_bg,
                        "checks": [
                            { "name": "content_present", "pass": non_bg > 2000 },
                            { "name": "image_size_matches_viewport_times_scale", "pass": image.width() == (800.0 * scale).round() as u32 && image.height() == (600.0 * scale).round() as u32 },
                        ],
                    })
                },
            )?;
            Ok(())
        }
        "shadow" => {
            let report = run_simple("shadow", 800.0, 600.0, || ShadowView, analyze_shadow)?;
            let pass = report["analysis"]["all_checks_pass"]
                .as_bool()
                .unwrap_or(false);
            if !pass {
                eprintln!("阴影检查存在失败项，详见 evidence/analysis/shadow.json");
            }
            Ok(())
        }
        "overlay" => {
            run_simple("overlay", 640.0, 420.0, || OverlayShotView, |image, scale| {
                let sample = |lx: f32, ly: f32| -> [u8; 4] {
                    rgba_at(image, phys(lx, scale).min(image.width() - 1), phys(ly, scale).min(image.height() - 1))
                };
                // 浮层（60..360 x, 96..246 y）覆盖第一条蓝色条纹（y 224..260）。
                let popover_covers_stripe = sample(200.0, 235.0);
                let stripe_visible_beside_popover = sample(500.0, 235.0);
                let clip_bg_above_popover = sample(100.0, 60.0);
                let stripe_blue = |c: [u8; 4]| (c[0] as i32 - 0xbf).abs() <= 4 && (c[1] as i32 - 0xdb).abs() <= 4 && (c[2] as i32 - 0xfe).abs() <= 4;
                json!({
                    "scale": scale,
                    "image_size": [image.width(), image.height()],
                    "samples": { "popover_overlaps_stripe": popover_covers_stripe, "stripe_beside_popover": stripe_visible_beside_popover, "clip_bg": clip_bg_above_popover },
                    "checks": [
                        { "name": "popover_covers_stripe_content", "pass": is_white(popover_covers_stripe) },
                        { "name": "stripe_visible_beside_popover", "pass": stripe_blue(stripe_visible_beside_popover) },
                        { "name": "clip_parent_background_visible", "pass": (clip_bg_above_popover[0] as i32 - 0xee).abs() <= 3 && (clip_bg_above_popover[1] as i32 - 0xf2).abs() <= 3 && (clip_bg_above_popover[2] as i32 - 0xf7).abs() <= 3 },
                    ],
                })
            })
            .map(|_| ())
        }
        "list" => run_list().map(|_| ()),
        "dpi" => {
            let report = run_dpi()?;
            if !report["all_steps_pass"].as_bool().unwrap_or(false) {
                eprintln!("DPI 检查存在失败项，详见 evidence/analysis/dpi.json");
            }
            Ok(())
        }
        other => {
            eprintln!("未知场景: {other}（可用: text, shadow, overlay, list, dpi）");
            std::process::exit(2);
        }
    }
}
