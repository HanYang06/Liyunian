//! 冒烟探针：确认 Windows 真实窗口（隐藏/离屏）能用 `Window::render_to_image` 出图。
//! 这是后续截图、阴影、文本渲染证据的基础设施验证。

use gpui::{
    App, Bounds, Context, QuitMode, Render, Window, WindowBounds, WindowOptions, div, prelude::*,
    px, rgb, size,
};
use gpui_platform::application;
use std::{cell::RefCell, fs, path::PathBuf, time::Duration};

struct SmokeView;

impl Render for SmokeView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x1e1e2e))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(32.0))
                            .text_color(rgb(0xffffff))
                            .child("Hello 你好，世界！"),
                    )
                    .child(
                        div()
                            .text_size(px(16.0))
                            .text_color(rgb(0xa6e3a1))
                            .child("GPUI 0.3.0 smoke on Windows"),
                    ),
            )
    }
}

type Outcome = RefCell<Option<Result<String, String>>>;

fn main() -> anyhow::Result<()> {
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/screenshots");
    fs::create_dir_all(&out_dir)?;
    let shot_path = out_dir.join("smoke.png");
    let result: std::rc::Rc<Outcome> = std::rc::Rc::new(RefCell::new(None));
    let result_in_run = result.clone();
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let result = result_in_run.clone();
            if let Err(error) = gpui_precheck::load_fixed_font(cx) {
                *result.borrow_mut() = Some(Err(format!("加载固定字体失败: {error:#}")));
                cx.quit();
                return;
            }
            let bounds = Bounds::centered(None, size(px(800.0), px(480.0)), cx);
            let result_in_task = result.clone();
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    focus: false,
                    show: true,
                    ..Default::default()
                },
                |_, cx| cx.new(|_| SmokeView),
            );
            cx.spawn(async move |cx| {
                let result = result_in_task;
                let window = match opening.await {
                    Ok(window) => window,
                    Err(error) => {
                        *result.borrow_mut() = Some(Err(format!("open_window 失败: {error:#}")));
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let handle: gpui::AnyWindowHandle = *window;
                for _ in 0..6 {
                    cx.background_executor().timer(Duration::from_millis(40)).await;
                    cx.update(|cx| cx.refresh_windows());
                }
                let captured = handle.update(cx, |_, window, _| {
                    let bounds = window.bounds();
                    let viewport = window.viewport_size();
                    let scale = window.scale_factor();
                    let image = window.render_to_image();
                    (bounds, viewport, scale, image)
                });
                match captured {
                    Ok((bounds, viewport, scale, Ok(image))) => {
                        let saved = image.save(&shot_path);
                        let message = format!(
                            "bounds={bounds:?} viewport={viewport:?} scale={scale} image={}x{} saved={:?} path={}",
                            image.width(),
                            image.height(),
                            saved.is_ok(),
                            shot_path.display()
                        );
                        println!("{message}");
                        *result.borrow_mut() = Some(Ok(message));
                    }
                    Ok((_, _, _, Err(error))) => {
                        *result.borrow_mut() = Some(Err(format!("render_to_image 失败: {error:#}")));
                    }
                    Err(error) => {
                        *result.borrow_mut() = Some(Err(format!("update_window 失败: {error:#}")));
                    }
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    match result.borrow().as_ref() {
        Some(Ok(_)) => Ok(()),
        Some(Err(error)) => anyhow::bail!("{error}"),
        None => anyhow::bail!("事件循环退出但没有产出结果"),
    }
}
