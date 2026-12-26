//! 活体 UIA 探针：打开真实可见窗口，向 Windows UI Automation 暴露 AccessKit 语义树。
//!
//! 运行：`cargo run --bin live_app -- 40`（窗口保持 40 秒后自动退出）。
//! 每个交互动作都追加写入 `evidence/logs/live-app-events.log`，供 `scripts/uia-inspect.ps1` 核对。

use std::fs::OpenOptions;
use std::io::Write;
use std::time::Duration;

use gpui::{
    AccessibleAction, App, Bounds, Context, FocusHandle, QuitMode, Role, SharedString, Toggled,
    Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size, text,
};
use gpui_platform::application;

fn log_event(line: &str) {
    let path = gpui_precheck::evidence_dir("logs").join("live-app-events.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

struct UiaProbeView {
    focus_handle: FocusHandle,
    count: i64,
    enabled: bool,
}

impl UiaProbeView {
    fn bump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count += 1;
        let msg = format!("click counter -> {}", self.count);
        log_event(&msg);
        eprintln!("{msg}");
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn reset(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.count = 0;
        log_event("click reset -> 0");
        eprintln!("click reset -> 0");
        cx.notify();
    }

    fn toggle(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.enabled = !self.enabled;
        let msg = format!("toggle enabled -> {}", self.enabled);
        log_event(&msg);
        eprintln!("{msg}");
        cx.notify();
    }
}

impl Render for UiaProbeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("root")
            .role(Role::Application)
            .aria_label("格律 GPUI 预检活体窗口")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .bg(rgb(0x1e1e2e))
            .text_color(rgb(0xcdd6f4))
            .child(
                div()
                    .id("heading")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label("格律 GPUI 预检")
                    .text_xl()
                    .child(text!("格律 GPUI 预检")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("counter")
                            .focusable()
                            .tab_stop(true)
                            .role(Role::Button)
                            .aria_label(SharedString::from(format!("Counter: {}", self.count)))
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(0x89b4fa))
                            .text_color(rgb(0x1e1e2e))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| this.bump(window, cx)))
                            .child(text!(format!("Count: {}", self.count))),
                    )
                    .child(
                        div()
                            .id("reset")
                            .focusable()
                            .tab_stop(true)
                            .role(Role::Button)
                            .aria_label("Reset counter")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(0x585b70))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| this.reset(window, cx)))
                            .child(text!("Reset")),
                    )
                    .child(
                        div()
                            .id("step-down")
                            .focusable()
                            .tab_stop(true)
                            .role(Role::Button)
                            .aria_label("Decrement counter")
                            .aria_description("通过显式 AccessKit Decrement 动作减一")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(0x585b70))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.count -= 1;
                                log_event(&format!("click decrement -> {}", this.count));
                                cx.notify();
                            }))
                            .on_a11y_action(AccessibleAction::Decrement, {
                                let entity = cx.entity().downgrade();
                                move |_, _, cx| {
                                    entity
                                        .update(cx, |this, cx| {
                                            this.count -= 1;
                                            log_event(&format!("a11y Decrement -> {}", this.count));
                                            eprintln!("a11y Decrement -> {}", this.count);
                                            cx.notify();
                                        })
                                        .ok();
                                }
                            })
                            .child(text!("Decrement (a11y action)")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("toggle")
                            .focusable()
                            .tab_stop(true)
                            .role(Role::Switch)
                            .aria_label("Enable feature")
                            .aria_toggled(if self.enabled {
                                Toggled::True
                            } else {
                                Toggled::False
                            })
                            .w(px(44.0))
                            .h(px(24.0))
                            .rounded_full()
                            .cursor_pointer()
                            .when(self.enabled, |el| el.bg(rgb(0x89b4fa)))
                            .when(!self.enabled, |el| el.bg(rgb(0x585b70)))
                            .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
                    )
                    .child(text!("Enable feature")),
            )
            .child(
                div()
                    .id("task-list")
                    .role(Role::List)
                    .aria_label("Tasks")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(
                        ["记下念头", "列出收件箱", "验证无障碍"]
                            .iter()
                            .enumerate()
                            .map(|(i, label)| {
                                div()
                                    .id(("task", i))
                                    .role(Role::ListItem)
                                    .aria_label(SharedString::from(*label))
                                    .aria_position_in_set(i + 1)
                                    .aria_size_of_set(3)
                                    .py_1()
                                    .px_2()
                                    .child(text!(format!("{}. {}", i + 1, label)))
                            }),
                    ),
            )
    }
}

fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(40);
    let _ = std::fs::write(
        gpui_precheck::evidence_dir("logs").join("live-app-events.log"),
        "",
    );
    log_event(&format!("start pid={}", std::process::id()));
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            if let Err(error) = gpui_precheck::load_fixed_font(cx) {
                eprintln!("加载固定字体失败: {error:#}");
                cx.quit();
                return;
            }
            let bounds = Bounds::centered(None, size(px(640.0), px(420.0)), cx);
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("GPUI UIA Probe".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |window, cx| {
                    let focus_handle = cx.focus_handle();
                    window.focus(&focus_handle, cx);
                    cx.new(|_| UiaProbeView {
                        focus_handle,
                        count: 0,
                        enabled: false,
                    })
                },
            );
            cx.spawn(async move |cx| {
                match opening.await {
                    Ok(_) => log_event("window_opened"),
                    Err(error) => {
                        eprintln!("open_window 失败: {error:#}");
                        log_event(&format!("open_window_failed: {error:#}"));
                        cx.update(|cx| cx.quit());
                        return;
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_secs(seconds))
                    .await;
                log_event("auto_quit");
                cx.update(|cx| cx.quit());
            })
            .detach();
            cx.activate(true);
        });
    log_event(&format!("exit pid={}", std::process::id()));
}
