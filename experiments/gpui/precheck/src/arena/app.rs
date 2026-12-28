//! Arena 的运行器：命令行解析、字体注册、真实窗口启动，以及 shot / startup / bench / stay / uia / diff / tokens 模式。

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, KeyBinding, Keystroke, PlatformInput,
    QuitMode, ScrollDelta, ScrollEvent, Window, WindowBounds, WindowHandle, WindowOptions, point,
    px, size,
};
use gpui_platform::application;
use serde_json::{Value, json};

use super::bench::{summarize_ms, write_arena_json};
use super::input;
use super::page::{
    self, Activate, ArenaConfig, ArenaView, CloseOverlay, InitialOverlay, NextFocus, PrevFocus,
    Quit, SaveThought, SelectNext, SelectPrev, TogglePalette, WINDOW_HEIGHT, WINDOW_WIDTH,
};
use super::theme::{PROPAGATION_OVERRIDE_CSS, Profile};

/// 运行模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 交互页面，直到关闭窗口。
    Page,
    /// 出一张截图后退出。
    Shot,
    /// 测启动到首帧后退出。
    Startup,
    /// 输入/滚动基准后退出。
    Bench,
    /// 保持页面运行若干秒，供外部采样内存。
    Stay,
    /// 保持页面运行若干秒，供 UIA 脚本检查。
    Uia,
    /// 比较两张 PNG 的不同像素数。
    Diff,
    /// 只跑 token 系统冒烟（不需要窗口）。
    Tokens,
    /// 字体注册表 / 字重匹配 / emoji 回退实测。
    Fonts,
    /// 对截图做 emoji 像素分析（墨迹与彩色连通块）。
    Pixels,
}

/// 解析后的命令行选项。
#[derive(Clone, Debug)]
pub struct Options {
    /// 运行模式。
    pub mode: Mode,
    /// 初始 profile。
    pub profile: Profile,
    /// 应用级 UI 缩放。
    pub ui_scale: f32,
    /// 是否挂传播演示 override 源。
    pub override_css: bool,
    /// 输出名（截图/分析文件名，不含扩展名）。
    pub out: Option<String>,
    /// stay/uia 持续时间（秒）。
    pub seconds: u64,
    /// stay 场景：idle | heavy。
    pub scenario: String,
    /// diff 的 A 图路径。
    pub a: Option<PathBuf>,
    /// diff 的 B 图路径。
    pub b: Option<PathBuf>,
    /// 可选窗口逻辑尺寸（宽, 高）。
    pub window: Option<(f32, f32)>,
    /// 是否跳过字体注册（排查用）。
    pub no_fonts: bool,
    /// 启动时预置的浮层。
    pub overlay: InitialOverlay,
    /// shot 模式：截图前在窗口中心向下派发多少次滚轮事件（每次 -50px），用于截滚动到底部的画面。
    pub wheel: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Page,
            profile: Profile::Light,
            ui_scale: 1.0,
            override_css: false,
            out: None,
            seconds: 20,
            scenario: "idle".to_string(),
            a: None,
            b: None,
            window: None,
            no_fonts: false,
            overlay: InitialOverlay::None,
            wheel: 0,
        }
    }
}

/// 解析命令行参数。
pub fn parse_args(args: &[String]) -> anyhow::Result<Options> {
    let mut options = Options::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let next = |i: &mut usize| -> anyhow::Result<String> {
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("参数缺少值"))
        };
        match arg {
            "--mode" => {
                let value = next(&mut i)?;
                options.mode = match value.as_str() {
                    "page" => Mode::Page,
                    "shot" => Mode::Shot,
                    "startup" => Mode::Startup,
                    "bench" => Mode::Bench,
                    "stay" => Mode::Stay,
                    "uia" => Mode::Uia,
                    "diff" => Mode::Diff,
                    "tokens" => Mode::Tokens,
                    "fonts" => Mode::Fonts,
                    "pixels" => Mode::Pixels,
                    other => anyhow::bail!("未知 mode: {other}"),
                };
            }
            "--profile" => {
                let value = next(&mut i)?;
                options.profile = Profile::from_key(&value)
                    .ok_or_else(|| anyhow::anyhow!("未知 profile: {value}"))?;
            }
            "--scale" => {
                let value = next(&mut i)?;
                options.ui_scale = value.parse()?;
            }
            "--override" => options.override_css = true,
            "--out" => options.out = Some(next(&mut i)?),
            "--seconds" => options.seconds = next(&mut i)?.parse()?,
            "--scenario" => options.scenario = next(&mut i)?,
            "--a" => options.a = Some(PathBuf::from(next(&mut i)?)),
            "--b" => options.b = Some(PathBuf::from(next(&mut i)?)),
            "--window" => {
                let value = next(&mut i)?;
                let mut parts = value.split('x');
                let w: f32 = parts
                    .next()
                    .unwrap_or("")
                    .parse()
                    .map_err(|_| anyhow::anyhow!("窗口宽度无效"))?;
                let h: f32 = parts
                    .next()
                    .unwrap_or("")
                    .parse()
                    .map_err(|_| anyhow::anyhow!("窗口高度无效"))?;
                options.window = Some((w, h));
            }
            "--no-fonts" => options.no_fonts = true,
            "--wheel" => {
                options.wheel = next(&mut i)?.parse()?;
            }
            "--overlay" => {
                let value = next(&mut i)?;
                options.overlay = match value.as_str() {
                    "none" => InitialOverlay::None,
                    "palette" => InitialOverlay::Palette,
                    "modal" => InitialOverlay::Modal,
                    "toast" => InitialOverlay::Toast,
                    other => anyhow::bail!("未知 overlay: {other}"),
                };
            }
            other => anyhow::bail!("未知参数: {other}"),
        }
        i += 1;
    }
    Ok(options)
}

/// 入口：按模式分派。
pub fn run(options: Options) -> anyhow::Result<()> {
    match options.mode {
        Mode::Tokens => {
            super::tokens_smoke::run()?;
            Ok(())
        }
        Mode::Diff => run_diff(&options),
        Mode::Pixels => run_pixels(&options),
        _ => run_gui(options),
    }
}

/// 仓库打包字体清单（assets/fonts/）：Inter / Noto Sans SC / JetBrains Mono 三档字重，
/// Noto Sans Math、Noto Sans Symbols 2、Noto Color Emoji（CBDT）与 Noto Emoji 单色回退。
/// 与 docs/notes/2026-12-26/2026-12-26-font-selection.md 的资产清单一致。
const ARENA_FONT_FILES: [&str; 13] = [
    "inter/Inter-Regular.ttf",
    "inter/Inter-Medium.ttf",
    "inter/Inter-SemiBold.ttf",
    "noto-sans-sc/NotoSansSC-Regular.ttf",
    "noto-sans-sc/NotoSansSC-Medium.ttf",
    "noto-sans-sc/NotoSansSC-SemiBold.ttf",
    "jetbrains-mono/JetBrainsMono-Regular.ttf",
    "jetbrains-mono/JetBrainsMono-Medium.ttf",
    "jetbrains-mono/JetBrainsMono-SemiBold.ttf",
    "noto-sans-math/NotoSansMath-Regular.ttf",
    "noto-sans-symbols-2/NotoSansSymbols2-Regular.ttf",
    "noto-color-emoji/NotoColorEmoji_WindowsCompatible.ttf",
    "noto-emoji/NotoEmoji-Regular.ttf",
];

/// 返回仓库 `assets/fonts/` 目录（`experiments/gpui/precheck` 往上三层）。
pub fn assets_fonts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("assets")
        .join("fonts")
}

/// 注册 arena 用的全部打包字体；任一文件缺失都打印明确错误（不静默用系统字体顶替主字体）。
fn register_fonts(cx: &mut App) {
    let dir = assets_fonts_dir();
    let mut fonts: Vec<Cow<'static, [u8]>> = Vec::new();
    let mut missing = Vec::new();
    for name in ARENA_FONT_FILES {
        match std::fs::read(dir.join(name)) {
            Ok(bytes) => fonts.push(Cow::Owned(bytes)),
            Err(error) => {
                missing.push(format!("{name}: {error}"));
                eprintln!("ERROR 读取打包字体失败 {name}: {error}");
            }
        }
    }
    if !missing.is_empty() {
        page::log_event(&format!("font_assets_missing: {}", missing.join("; ")));
    }
    if !fonts.is_empty() {
        if let Err(error) = cx.text_system().add_fonts(fonts) {
            eprintln!("ERROR 注册 arena 打包字体失败: {error:#}");
            page::log_event(&format!("font_register_failed: {error:#}"));
        } else {
            page::log_event(&format!(
                "fonts_registered: {}",
                ARENA_FONT_FILES.len() - missing.len()
            ));
        }
    }
}
fn bind_arena_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-k", TogglePalette, None),
        KeyBinding::new("escape", CloseOverlay, None),
        KeyBinding::new("up", SelectPrev, None),
        KeyBinding::new("down", SelectNext, None),
        KeyBinding::new("enter", Activate, None),
        KeyBinding::new("ctrl-enter", SaveThought, None),
        KeyBinding::new("tab", NextFocus, None),
        KeyBinding::new("shift-tab", PrevFocus, None),
        KeyBinding::new("ctrl-q", Quit, None),
    ]);
}

async fn wait_frames(cx: &mut AsyncApp, frames: usize, gap_ms: u64) {
    for _ in 0..frames {
        cx.background_executor()
            .timer(Duration::from_millis(gap_ms))
            .await;
        cx.update(|cx| cx.refresh_windows());
    }
}

fn run_gui(options: Options) -> anyhow::Result<()> {
    if matches!(options.mode, Mode::Page | Mode::Uia) {
        page::reset_event_log();
    }
    let outcome: Rc<RefCell<Option<Result<Value, String>>>> = Rc::new(RefCell::new(None));
    let outcome_in_run = outcome.clone();
    let config = ArenaConfig {
        profile: options.profile,
        ui_scale: options.ui_scale,
        override_css: options.override_css.then_some(PROPAGATION_OVERRIDE_CSS),
        initial_overlay: options.overlay,
    };
    let mode = options.mode;
    let out = options.out.clone();
    let seconds = options.seconds;
    let scenario = options.scenario.clone();
    let (width, height) = options.window.unwrap_or((WINDOW_WIDTH, WINDOW_HEIGHT));
    let no_fonts = options.no_fonts;
    let wheel = options.wheel;

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = outcome_in_run.clone();
            if !no_fonts {
                register_fonts(cx);
            }
            input::bind_keys(cx);
            bind_arena_keys(cx);
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("Gelv Arena - GPUI".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| ArenaView::new(config, window, cx)),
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
                let result = match mode {
                    Mode::Shot => {
                        run_shot(window, out.as_deref().unwrap_or("shot"), wheel, cx).await
                    }
                    Mode::Startup => {
                        run_startup(window, out.as_deref().unwrap_or("startup"), cx).await
                    }
                    Mode::Bench => run_bench(window, out.as_deref().unwrap_or("bench"), cx).await,
                    Mode::Stay => run_stay(window, &scenario, seconds, cx).await,
                    Mode::Uia => run_uia(window, seconds, cx).await,
                    Mode::Page => run_page(window, cx).await,
                    Mode::Fonts => {
                        super::fonts_probe::run_fonts(window, out.as_deref().unwrap_or("fonts"), cx)
                            .await
                    }
                    Mode::Diff | Mode::Tokens | Mode::Pixels => Ok(Value::Null),
                };
                if let Some(value) = result.as_ref().ok() {
                    if !value.is_null() {
                        println!("{}", serde_json::to_string_pretty(value).unwrap());
                    }
                }
                if let Err(error) = &result {
                    eprintln!("arena 运行失败: {error}");
                }
                *outcome.borrow_mut() = Some(result);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    if mode == Mode::Page {
        return Ok(());
    }
    match outcome.borrow().clone() {
        Some(Ok(_)) => Ok(()),
        Some(Err(error)) => anyhow::bail!("{error}"),
        None => anyhow::bail!("事件循环退出但没有产出结果"),
    }
}

async fn run_page(_window: WindowHandle<ArenaView>, _cx: &mut AsyncApp) -> Result<Value, String> {
    page::log_event("page_ready");
    std::future::pending::<()>().await;
    Ok(Value::Null)
}

async fn run_shot(
    window: WindowHandle<ArenaView>,
    out: &str,
    wheel: u32,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    wait_frames(cx, 8, 30).await;
    if wheel > 0 {
        // 预滚动：在窗口中心向下派发 `wheel` 次滚轮事件（每次 -50px），再等几帧后截图。
        // 用于检查滚动到底部时单栏主题浮条是否还会盖住正文（light-compact-bottom）。
        let vp = window
            .update(cx, |_, window, _| window.viewport_size())
            .map_err(|e| format!("读取视口失败: {e:#}"))?;
        let any_window = AnyWindowHandle::from(window);
        for _ in 0..wheel {
            any_window
                .update(cx, |_, window, cx| {
                    let event = PlatformInput::Scroll(ScrollEvent {
                        position: point(px(vp.width.as_f32() / 2.0), px(vp.height.as_f32() / 2.0)),
                        delta: ScrollDelta::Pixels(point(px(0.0), px(-50.0))),
                        ..Default::default()
                    });
                    window.dispatch_event(event, cx);
                    window.refresh();
                })
                .map_err(|e| format!("预滚动失败: {e:#}"))?;
            cx.background_executor()
                .timer(Duration::from_millis(4))
                .await;
        }
        wait_frames(cx, 8, 30).await;
    }
    let shot_dir = crate::evidence_dir("arena").join("screenshots");
    std::fs::create_dir_all(&shot_dir).map_err(|e| format!("创建截图目录失败: {e}"))?;
    let path = shot_dir.join(format!("{out}.png"));
    let captured = window
        .update(cx, |view, window, _| {
            let image = window.render_to_image();
            (
                view.theme().profile.key(),
                view.theme().ui_scale,
                view.selected(),
                view.rows_built,
                window.scale_factor(),
                window.viewport_size(),
                window.bounds(),
                image,
            )
        })
        .map_err(|e| format!("update_window 失败: {e:#}"))?;
    let (profile, ui_scale, selected, rows_built, scale, viewport, bounds, image) = captured;
    let image = image.map_err(|e| format!("render_to_image 失败: {e:#}"))?;
    image
        .save(&path)
        .map_err(|e| format!("保存截图失败: {e:#}"))?;
    let report = json!({
        "mode": "shot",
        "out": out,
        "screenshot": path.display().to_string(),
        "profile": profile,
        "ui_scale": ui_scale,
        "scale_factor": scale,
        "viewport_logical": { "w": viewport.width.as_f32(), "h": viewport.height.as_f32() },
        "window_bounds_logical": { "x": bounds.origin.x.as_f32(), "y": bounds.origin.y.as_f32(), "w": bounds.size.width.as_f32(), "h": bounds.size.height.as_f32() },
        "image": { "w": image.width(), "h": image.height() },
        "selected": selected,
        "rows_built": rows_built,
        "wheel_steps": wheel,
    });
    write_arena_json(&format!("{out}.json"), &report);
    Ok(report)
}

async fn run_startup(
    window: WindowHandle<ArenaView>,
    out: &str,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    wait_frames(cx, 4, 30).await;
    let report = window
        .update(cx, |view, window, _| {
            json!({
                "mode": "startup",
                "out": out,
                "profile": view.theme().profile.key(),
                "ui_scale": view.theme().ui_scale,
                "first_frame_ms": view.first_frame_ms(),
                "scale_factor": window.scale_factor(),
                "viewport_logical": { "w": window.viewport_size().width.as_f32(), "h": window.viewport_size().height.as_f32() },
                "rows_built_at_startup": view.rows_built,
            })
        })
        .map_err(|e| format!("update_window 失败: {e:#}"))?;
    write_arena_json(&format!("{out}.json"), &report);
    Ok(report)
}

async fn run_stay(
    window: WindowHandle<ArenaView>,
    scenario: &str,
    seconds: u64,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    wait_frames(cx, 6, 30).await;
    let mut heavy_steps = 0u64;
    if scenario == "heavy" {
        window
            .update(cx, |view, window, _| {
                view.jump_to(9_000);
                window.refresh();
            })
            .map_err(|e| format!("重负载跳转失败: {e:#}"))?;
        wait_frames(cx, 5, 40).await;
    }
    let pid = std::process::id();
    page::log_event(&format!(
        "stay_ready:pid={pid} scenario={scenario} seconds={seconds}"
    ));
    if scenario == "heavy" {
        // 重负载：停在第 9000 项附近，每 ~8ms 派发一次滚动（±90px，每题 24 步换向）并刷新，
        // 驱动每帧重建可见行；滚动事件只借窗口（AnyWindowHandle::update），避免重入租约。
        let any_window = AnyWindowHandle::from(window);
        let deadline = Instant::now() + Duration::from_secs(seconds);
        let mut delta = -90.0_f32;
        while Instant::now() < deadline {
            let _ = any_window.update(cx, |_, window, cx| {
                let event = PlatformInput::Scroll(ScrollEvent {
                    position: point(px(120.0), px(400.0)),
                    delta: ScrollDelta::Pixels(point(px(0.0), px(delta))),
                    ..Default::default()
                });
                window.dispatch_event(event, cx);
                window.refresh();
            });
            heavy_steps += 1;
            if heavy_steps % 24 == 0 {
                delta = -delta;
            }
            cx.background_executor()
                .timer(Duration::from_millis(8))
                .await;
        }
    } else {
        cx.background_executor()
            .timer(Duration::from_secs(seconds))
            .await;
    }
    page::log_event(&format!(
        "stay_done:pid={pid} scenario={scenario} heavy_steps={heavy_steps}"
    ));
    Ok(
        json!({ "mode": "stay", "pid": pid, "scenario": scenario, "seconds": seconds, "heavy_steps": heavy_steps }),
    )
}

async fn run_uia(
    _window: WindowHandle<ArenaView>,
    seconds: u64,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    wait_frames(cx, 6, 30).await;
    page::log_event("uia_ready");
    cx.background_executor()
        .timer(Duration::from_secs(seconds))
        .await;
    Ok(json!({ "mode": "uia", "seconds": seconds }))
}

/// 连续帧节拍测量：每帧回调记录时间并再挂一帧（最多 `target` 帧）。
fn record_frame_cadence(
    window: &mut Window,
    marks: Rc<RefCell<Vec<f64>>>,
    start: Instant,
    target: usize,
) {
    window.on_next_frame(move |window, _| {
        let reached = {
            let mut marks = marks.borrow_mut();
            marks.push(start.elapsed().as_secs_f64() * 1000.0);
            marks.len()
        };
        if reached < target {
            record_frame_cadence(window, marks.clone(), start, target);
            window.refresh();
        }
    });
}

async fn run_bench(
    window: WindowHandle<ArenaView>,
    out: &str,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    wait_frames(cx, 8, 30).await;
    // 派发按键/滚动时不能持有 ArenaView 的 update 租约：dispatch_keystroke 在窗口脏时
    // 会同步 draw()，重入渲染会再次 update ArenaView 而 panic。因此事件派发一律走
    // AnyWindowHandle::update（只借窗口，不借根视图）。
    let any_window = AnyWindowHandle::from(window);
    // 先把焦点放在快速捕获输入框，并清零行构造计数。
    let (profile_key, ui_scale) = window
        .update(cx, |view, window, cx| {
            let focus = view.capture_focus(cx);
            window.focus(&focus, cx);
            view.reset_rows_built();
            (view.theme().profile.key(), view.theme().ui_scale)
        })
        .map_err(|e| format!("聚焦输入框失败: {e:#}"))?;

    let mut typing = Vec::new();
    let initial_capture_len = window
        .read_with(cx, |view, cx| view.capture_text(cx).chars().count())
        .map_err(|e| format!("读取输入内容失败: {e:#}"))?;
    let mut max_capture_len = initial_capture_len;
    for i in 0..40 {
        let key = if i % 2 == 0 { "a" } else { "backspace" };
        let keystroke = Keystroke::parse(key).map_err(|e| format!("keystroke 解析失败: {e:?}"))?;
        let latency = Rc::new(Cell::new(-1.0_f64));
        let lat = latency.clone();
        any_window
            .update(cx, |_, window, cx| {
                let start = Instant::now();
                window.on_next_frame(move |_, _| {
                    lat.set(start.elapsed().as_secs_f64() * 1000.0);
                });
                window.dispatch_keystroke(keystroke, cx);
                window.refresh();
            })
            .map_err(|e| format!("输入 dispatch 失败: {e:#}"))?;
        for _ in 0..400 {
            if latency.get() >= 0.0 {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(1))
                .await;
        }
        if latency.get() >= 0.0 {
            typing.push(latency.get());
        }
        let len = window
            .read_with(cx, |view, cx| view.capture_text(cx).chars().count())
            .map_err(|e| format!("读取输入内容失败: {e:#}"))?;
        max_capture_len = max_capture_len.max(len);
    }
    let final_capture_len = window
        .read_with(cx, |view, cx| view.capture_text(cx).chars().count())
        .map_err(|e| format!("读取输入内容失败: {e:#}"))?;

    // 连续刷新 48 帧：测 GPUI 在持续失效下的帧节拍（不依赖事件循环轮询间隔）。
    let cadence_marks: Rc<RefCell<Vec<f64>>> = Rc::new(RefCell::new(Vec::new()));
    let cadence_start = Instant::now();
    let cadence_target = 48usize;
    any_window
        .update(cx, |_, window, _| {
            record_frame_cadence(window, cadence_marks.clone(), cadence_start, cadence_target);
            window.refresh();
        })
        .map_err(|e| format!("帧节拍刷新失败: {e:#}"))?;
    for _ in 0..1500 {
        if cadence_marks.borrow().len() >= cadence_target {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
    }
    let cadence_frames = cadence_marks.borrow().len();
    let cadence_intervals: Vec<f64> = {
        let marks = cadence_marks.borrow();
        marks.windows(2).map(|pair| pair[1] - pair[0]).collect()
    };
    // 帧节拍重绘会重写可见行；清零后开始滚动测量。
    window
        .update(cx, |view, _, _| view.reset_rows_built())
        .map_err(|e| format!("清零行计数失败: {e:#}"))?;

    // 连续滚动收件箱列表：48 步，每步 90px；记录 dispatch→帧回调延迟与帧回调间隔。
    let scroll_start = Instant::now();
    let frame_marks: Rc<RefCell<Vec<f64>>> = Rc::new(RefCell::new(Vec::new()));
    let mut scrolling = Vec::new();
    for _ in 0..48 {
        let latency = Rc::new(Cell::new(-1.0_f64));
        let lat = latency.clone();
        let marks = frame_marks.clone();
        any_window
            .update(cx, |_, window, cx| {
                let start = Instant::now();
                window.on_next_frame(move |_, _| {
                    lat.set(start.elapsed().as_secs_f64() * 1000.0);
                    marks
                        .borrow_mut()
                        .push(scroll_start.elapsed().as_secs_f64() * 1000.0);
                });
                let event = PlatformInput::Scroll(ScrollEvent {
                    position: point(px(120.0), px(400.0)),
                    delta: ScrollDelta::Pixels(point(px(0.0), px(-90.0))),
                    ..Default::default()
                });
                window.dispatch_event(event, cx);
                window.refresh();
            })
            .map_err(|e| format!("滚动 dispatch 失败: {e:#}"))?;
        for _ in 0..400 {
            if latency.get() >= 0.0 {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(1))
                .await;
        }
        if latency.get() >= 0.0 {
            scrolling.push(latency.get());
        }
        cx.background_executor()
            .timer(Duration::from_millis(4))
            .await;
    }
    let rows_after_scroll = window
        .update(cx, |view, _, _| view.rows_built)
        .map_err(|e| format!("读取 rows_built 失败: {e:#}"))?;
    let intervals: Vec<f64> = {
        let marks = frame_marks.borrow();
        marks.windows(2).map(|pair| pair[1] - pair[0]).collect()
    };

    // 跳转到第 9000 项：记录一帧延迟与新构造的行数。
    let jump_latency = Rc::new(Cell::new(-1.0_f64));
    let lat = jump_latency.clone();
    window
        .update(cx, |view, _, _| view.jump_to(9_000))
        .map_err(|e| format!("跳转失败: {e:#}"))?;
    any_window
        .update(cx, |_, window, _| {
            let start = Instant::now();
            window.on_next_frame(move |_, _| {
                lat.set(start.elapsed().as_secs_f64() * 1000.0);
            });
            window.refresh();
        })
        .map_err(|e| format!("跳转刷新失败: {e:#}"))?;
    for _ in 0..600 {
        if jump_latency.get() >= 0.0 {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
    }
    let (jump_rows, selected_after_jump) = window
        .update(cx, |view, _, _| (view.rows_built, view.selected()))
        .map_err(|e| format!("读取跳转状态失败: {e:#}"))?;

    let report = json!({
        "mode": "bench",
        "out": out,
        "profile": profile_key,
        "ui_scale": ui_scale,
        "typing": {
            "description": "40 次合成按键（a/backspace 交替，经 dispatch_keystroke 进入 TextInput 的 IME/替换路径）从 dispatch 到 on_next_frame 回调的毫秒延迟（含 GPUI 帧调度/呈现等待）",
            "latency_ms": summarize_ms(&typing),
            "capture_len_initial": initial_capture_len,
            "capture_len_max_during_typing": max_capture_len,
            "capture_len_final": final_capture_len,
            "typing_reached_input": max_capture_len > initial_capture_len && final_capture_len <= initial_capture_len.max(1),
        },
        "frame_cadence": {
            "description": "连续失效重绘时相邻 on_next_frame 回调的间隔（每帧回调内自查并 refresh），反映 GPUI 在本机的绘制节拍",
            "frames_requested": cadence_target,
            "frames_seen": cadence_frames,
            "interval_ms": summarize_ms(&cadence_intervals),
        },
        "scroll": {
            "description": "48 步滚动（每步 -90px，作用于收件箱列表），dispatch→帧回调延迟与帧回调间隔；frame_interval_ms 含测量脚本每步等待 4ms 与 1ms 轮询的唤醒开销，纯帧节拍见 frame_cadence",
            "steps": 48,
            "delta_px_per_step": -90.0,
            "latency_ms": summarize_ms(&scrolling),
            "frame_interval_ms": summarize_ms(&intervals),
            "rows_built_total": rows_after_scroll,
            "rows_built_per_frame_avg": if scrolling.is_empty() { 0.0 } else { rows_after_scroll as f64 / scrolling.len() as f64 },
        },
        "jump_to_9000": {
            "latency_ms": if jump_latency.get() >= 0.0 { Some(jump_latency.get()) } else { None },
            "rows_built": jump_rows,
            "selected_after_jump": selected_after_jump,
        },
    });
    write_arena_json(&format!("{out}.json"), &report);
    Ok(report)
}

/// 对截图（默认 `light-100.png`）做 emoji 呈现的像素分析：
/// 1) 在阅读器列按行扫描墨迹，切出“Emoji 夹具”（font.ui 链）与“Emoji 角色”（font.emoji 链）两行；
/// 2) 统计两行墨迹像素与“实色”连通块（平均色色度 ≥ 60 的彩色块），区分真实彩色字形与 ClearType 边缘；
/// 3) 对 font.emoji 行，以标签末尾为界，检查右侧是否有任何墨迹（Noto Color Emoji 是否真的画出字形）。
/// 坐标按 1600×1000（1280×800 逻辑窗口 @125% 显示）设计，其他图像尺寸等比换算。
fn run_pixels(options: &Options) -> anyhow::Result<()> {
    let path = options
        .a
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("pixels 需要 --a <png>"))?;
    let out = options
        .out
        .clone()
        .unwrap_or_else(|| "emoji-pixels".to_string());
    let rgb = image::open(path)?.to_rgb8();
    let (w, h) = rgb.dimensions();
    let sx = w as f32 / 1600.0;
    let sy = h as f32 / 1000.0;
    let x0 = (414.0 * sx).round() as u32;
    let x1 = ((1140.0 * sx).round() as u32).min(w - 1);
    let scan_y0 = (262.0 * sy).round() as u32;
    let scan_y1 = ((368.0 * sy).round() as u32).min(h - 1);
    let is_ink = |x: u32, y: u32| -> bool {
        let p = rgb.get_pixel(x, y);
        let mn = p[0].min(p[1]).min(p[2]);
        u32::from(255 - mn) > 24
    };
    // 1) 行带切分：连续墨迹行；≥4 个空行则结束当前行带。
    let mut bands: Vec<(u32, u32)> = Vec::new();
    let mut current: Option<(u32, u32)> = None;
    let mut blank_run = 0u32;
    for y in scan_y0..=scan_y1 {
        let row_ink = (x0..=x1).any(|x| is_ink(x, y));
        if row_ink {
            let band = current.get_or_insert((y, y));
            band.1 = y;
            blank_run = 0;
        } else if current.is_some() {
            blank_run += 1;
            if blank_run >= 4 {
                if let Some(band) = current.take() {
                    bands.push(band);
                }
            }
        }
    }
    if let Some(band) = current.take() {
        bands.push(band);
    }
    if bands.len() < 2 {
        anyhow::bail!(
            "像素分析：阅读器列 {scan_y0}..{scan_y1} 行内只找到 {} 个文本行带（预期 2 个）",
            bands.len()
        );
    }
    let ui_band = bands[0];
    let emoji_band = bands[1];
    // 2) 墨迹计数。
    let ink_pixels = |ya: u32, yb: u32, xa: u32, xb: u32| -> usize {
        let mut n = 0usize;
        for y in ya..=yb {
            for x in xa..=xb {
                if is_ink(x, y) {
                    n += 1;
                }
            }
        }
        n
    };
    // 3) 彩色连通块：像素色度 ≥ 70 且最亮通道 ≥ 120；8 邻接连通；面积 ≥ 15；
    //    再要求连通块内有完整的 3×3 实心同色区域（ClearType 次像素抗锯齿只在字形边缘产生
    //    1px 细线，没有实心块；实测该条件在正文对照行会误中 1 块，因此再要求连通块平均色
    //    色度 ≥ 100 且最亮通道 ≥ 200）。按 light-100 实测：只有 🧑‍💻（Segoe UI Emoji，COLR）
    //    通过；普通中文正文、标签文字与单色 emoji 行均为 0。
    let vivid = |x: u32, y: u32| -> bool {
        let p = rgb.get_pixel(x, y);
        let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        mx - mn >= 70 && mx >= 120
    };
    let colored_components = |ya: u32, yb: u32, xa: u32, xb: u32| -> Vec<Value> {
        let width = (xb - xa + 1) as usize;
        let height = (yb - ya + 1) as usize;
        let mut seen = vec![false; width * height];
        let idx = |x: u32, y: u32| (y - ya) as usize * width + (x - xa) as usize;
        let mut comps = Vec::new();
        for y in ya..=yb {
            for x in xa..=xb {
                if seen[idx(x, y)] || !vivid(x, y) {
                    continue;
                }
                let mut stack = vec![(x, y)];
                seen[idx(x, y)] = true;
                let mut pixels: Vec<(u32, u32)> = Vec::new();
                while let Some((cx, cy)) = stack.pop() {
                    pixels.push((cx, cy));
                    for dx in -1i32..=1 {
                        for dy in -1i32..=1 {
                            let nx = cx as i32 + dx;
                            let ny = cy as i32 + dy;
                            if nx < xa as i32 || nx > xb as i32 || ny < ya as i32 || ny > yb as i32
                            {
                                continue;
                            }
                            let (nx, ny) = (nx as u32, ny as u32);
                            if !seen[idx(nx, ny)] && vivid(nx, ny) {
                                seen[idx(nx, ny)] = true;
                                stack.push((nx, ny));
                            }
                        }
                    }
                }
                if pixels.len() < 15 {
                    continue;
                }
                // 连通块内是否存在完整的 3×3 实心区域。
                let members: std::collections::HashSet<(u32, u32)> =
                    pixels.iter().copied().collect();
                let solid = pixels.iter().any(|&(sx, sy)| {
                    (-1i32..=1).all(|dx| {
                        (-1i32..=1).all(|dy| {
                            let nx = sx as i32 + dx;
                            let ny = sy as i32 + dy;
                            nx >= 0 && ny >= 0 && members.contains(&(nx as u32, ny as u32))
                        })
                    })
                });
                if !solid {
                    continue;
                }
                let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
                let (mut bx0, mut by0, mut bx1, mut by1) = (u32::MAX, u32::MAX, 0u32, 0u32);
                for &(px, py) in &pixels {
                    let p = rgb.get_pixel(px, py);
                    sr += u64::from(p[0]);
                    sg += u64::from(p[1]);
                    sb += u64::from(p[2]);
                    bx0 = bx0.min(px);
                    by0 = by0.min(py);
                    bx1 = bx1.max(px);
                    by1 = by1.max(py);
                }
                let n = pixels.len() as u64;
                let (ar, ag, ab) = ((sr / n) as i32, (sg / n) as i32, (sb / n) as i32);
                if ar.max(ag).max(ab) - ar.min(ag).min(ab) < 100 || ar.max(ag).max(ab) < 200 {
                    continue;
                }
                comps.push(json!({
                    "area_px": n,
                    "bbox": [bx0, by0, bx1, by1],
                    "mean_rgb": [ar, ag, ab],
                }));
            }
        }
        comps
    };
    let colored = colored_components(ui_band.0, ui_band.1, x0, x1);
    // font.emoji 行：标签末尾（最后一个有墨迹的列）右侧是否还有墨迹/彩色块。
    let mut label_end_x = x0;
    for y in emoji_band.0..=emoji_band.1 {
        for x in (x0..=x1).rev() {
            if is_ink(x, y) {
                label_end_x = label_end_x.max(x);
                break;
            }
        }
    }
    let right_start = (label_end_x + 8).min(x1);
    let emoji_right_ink = ink_pixels(emoji_band.0, emoji_band.1, right_start, x1);
    let emoji_right_colored = colored_components(emoji_band.0, emoji_band.1, right_start, x1);
    // 4) 裁剪留证：两行放大 2×，以及 font.emoji 行原尺寸。
    let shots = crate::evidence_dir("arena").join("screenshots");
    std::fs::create_dir_all(&shots)?;
    let crop_x0 = x0.saturating_sub(12);
    let crop_x1 = x1.min(w - 1);
    let band_top = ui_band.0.saturating_sub(6);
    let band_bottom = (emoji_band.1 + 6).min(h - 1);
    let crop = image::imageops::crop_imm(
        &rgb,
        crop_x0,
        band_top,
        crop_x1 - crop_x0 + 1,
        band_bottom - band_top + 1,
    )
    .to_image();
    let zoom = image::imageops::resize(
        &crop,
        crop.width() * 2,
        crop.height() * 2,
        image::imageops::FilterType::Nearest,
    );
    zoom.save(shots.join("emoji-band-zoom.png"))?;
    let role_top = emoji_band.0.saturating_sub(6);
    let role_bottom = (emoji_band.1 + 6).min(h - 1);
    let role_crop = image::imageops::crop_imm(
        &rgb,
        crop_x0,
        role_top,
        crop_x1 - crop_x0 + 1,
        role_bottom - role_top + 1,
    )
    .to_image();
    role_crop.save(shots.join("emoji-role-line.png"))?;
    let report = json!({
        "mode": "pixels",
        "out": out,
        "screenshot": path.display().to_string(),
        "image_size": [w, h],
        "reader_column_x": [x0, x1],
        "scan_y": [scan_y0, scan_y1],
        "text_bands": bands.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
        "ui_chain_line": {
            "y_band": [ui_band.0, ui_band.1],
            "ink_pixels": ink_pixels(ui_band.0, ui_band.1, x0, x1),
            "vivid_colored_components": colored,
            "description": "邮件正文中的“Emoji 夹具”行，走 type.body → font.ui 链",
        },
        "emoji_role_line": {
            "y_band": [emoji_band.0, emoji_band.1],
            "label_end_x": label_end_x,
            "ink_pixels": ink_pixels(emoji_band.0, emoji_band.1, x0, x1),
            "ink_pixels_right_of_label": emoji_right_ink,
            "vivid_colored_components_right_of_label": emoji_right_colored,
            "description": "“Emoji 角色（font.emoji 链）”行；标签右侧应出现 emoji，墨迹为 0 表示完全没有画出字形",
        },
        "notes": "墨迹 = 与白色背景任一通道差 > 24 的像素；彩色字形 = 色度 ≥ 70 的连通块（面积 ≥ 15），含完整 3×3 实心区域且平均色色度 ≥ 100、最亮通道 ≥ 200；该条件在正文对照行/标签行均不误中。",
    });
    let written = write_arena_json(&format!("{out}.json"), &report);
    println!("{}", serde_json::to_string_pretty(&report)?);
    println!("wrote {}", written.display());
    Ok(())
}

fn run_diff(options: &Options) -> anyhow::Result<()> {
    let a = options
        .a
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("diff 需要 --a <png>"))?;
    let b = options
        .b
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("diff 需要 --b <png>"))?;
    let img_a = image::open(a)?.to_rgba8();
    let img_b = image::open(b)?.to_rgba8();
    let same_size = img_a.dimensions() == img_b.dimensions();
    let mut diff_pixels = 0usize;
    let mut max_channel_diff = 0u32;
    let mut sum_abs_diff = 0u64;
    let total_pixels = (img_a.width() as usize) * (img_a.height() as usize);
    if same_size {
        for (pa, pb) in img_a.pixels().zip(img_b.pixels()) {
            if pa != pb {
                diff_pixels += 1;
                for c in 0..4 {
                    let d = (pa[c] as i32 - pb[c] as i32).unsigned_abs();
                    max_channel_diff = max_channel_diff.max(d);
                    sum_abs_diff += u64::from(d);
                }
            }
        }
    }
    let out = options.out.clone().unwrap_or_else(|| "diff".to_string());
    let report = json!({
        "mode": "diff",
        "out": out,
        "a": a.display().to_string(),
        "b": b.display().to_string(),
        "same_size": same_size,
        "a_size": [img_a.width(), img_a.height()],
        "b_size": [img_b.width(), img_b.height()],
        "total_pixels": total_pixels,
        "diff_pixels": diff_pixels,
        "diff_ratio": if total_pixels == 0 { 0.0 } else { diff_pixels as f64 / total_pixels as f64 },
        "max_channel_diff": max_channel_diff,
        "sum_abs_channel_diff": sum_abs_diff,
    });
    write_arena_json(&format!("{out}.json"), &report);
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
