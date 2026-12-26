//! M3 擂台 iced 侧的运行入口。
//!
//! 用法示例（在 experiments/iced 下）：
//!   cargo run -p iced-arena --bin arena -- --mode tokens
//!   cargo run -p iced-arena --bin arena -- --mode matrix
//!   cargo run -p iced-arena --bin arena -- --mode bench
//!   cargo run -p iced-arena --bin arena -- --mode typography
//!   cargo run -p iced-arena --bin arena -- --mode page --profile light --scene workspace
//!   cargo run -p iced-arena --bin arena -- --mode stay --scenario heavy --seconds 20
//!   cargo run -p iced-arena --bin arena -- --mode uia --seconds 20

use std::io::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gelv_theme::ThemeProfile;
use iced::advanced::widget::operation;
use iced::widget::Id;
use iced::{Element, Settings, Size, Subscription, Task, Theme, window};

use iced_arena::app::{AppAction, AppState};
use iced_arena::model::Scene;
use iced_arena::page::{self, Message};
use iced_arena::probes;
use iced_arena::theme;

struct Options {
    mode: String,
    profile: ThemeProfile,
    scene: Scene,
    seconds: u64,
    a: Option<String>,
    b: Option<String>,
}

fn parse_args() -> Result<Options, String> {
    let mut options = Options {
        mode: "page".to_owned(),
        profile: ThemeProfile::Light,
        scene: Scene::Workspace,
        seconds: 0,
        a: None,
        b: None,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut next = || {
            arguments
                .next()
                .ok_or_else(|| format!("缺少 {argument} 的取值"))
        };
        match argument.as_str() {
            "--mode" => options.mode = next()?,
            "--profile" => {
                let name = next()?;
                options.profile = ThemeProfile::from_name(&name)
                    .ok_or_else(|| format!("未知 profile: {name}"))?;
            }
            "--scene" => {
                let name = next()?;
                options.scene =
                    Scene::from_key(&name).ok_or_else(|| format!("未知场景: {name}"))?;
            }
            "--scenario" => {
                let name = next()?;
                options.scene = match name.as_str() {
                    "heavy" => Scene::Scrolled,
                    _ => Scene::Workspace,
                };
            }
            "--seconds" => {
                options.seconds = next()?
                    .parse()
                    .map_err(|error| format!("seconds: {error}"))?
            }
            "--a" => options.a = Some(next()?),
            "--b" => options.b = Some(next()?),
            "--out" | "--backend" => {
                let _ = next()?;
            }
            other => return Err(format!("未知参数: {other}")),
        }
    }
    Ok(options)
}

fn print_json(value: &serde_json::Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    );
    let _ = std::io::stdout().flush();
}

/// 进程内启动计时的起点（只用于 stay/uia 模式打印首帧耗时）。
static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// 首次 view 调用是否已打印。
static FIRST_VIEW_REPORTED: AtomicBool = AtomicBool::new(false);

fn run_gui(options: &Options) -> Result<(), String> {
    let _ = PROCESS_START.set(Instant::now());
    theme::register_bundled_fonts()?;
    let mode = options.mode.clone();
    let profile = options.profile;
    let scene = options.scene;
    let seconds = options.seconds;

    let result = iced::application(
        move || boot(mode.clone(), profile, scene, seconds),
        update,
        view,
    )
    .title("iced arena")
    .theme(|_: &AppState| Theme::Light)
    .window(window::Settings {
        size: Size::new(1200.0, 800.0),
        ..window::Settings::default()
    })
    .settings(Settings {
        default_font: iced::Font::with_name("Noto Sans SC"),
        default_text_size: iced::Pixels(16.0),
        ..Settings::default()
    })
    .subscription(subscription)
    .run();
    result.map_err(|error| error.to_string())
}

fn boot(
    mode: String,
    profile: ThemeProfile,
    scene: Scene,
    seconds: u64,
) -> (AppState, Task<Message>) {
    let boot_start = Instant::now();
    let state = AppState::new(profile, scene).expect("准备 arena 主题失败");
    if mode == "stay" || mode == "uia" {
        println!(
            "ARENA_READY pid={} mode={} profile={} scene={} boot_ms={:.1}",
            std::process::id(),
            mode,
            state.theme().profile.name(),
            state.model.scene.key(),
            boot_start.elapsed().as_secs_f64() * 1000.0
        );
        let _ = std::io::stdout().flush();
        if seconds > 0 {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(seconds));
                std::process::exit(0);
            });
        }
    }
    (state, Task::none())
}

fn update(state: &mut AppState, message: Message) -> Task<Message> {
    let action = state.apply(message);
    match action {
        AppAction::ScrollInbox(offset) => iced::widget::operation::scroll_to::<Message>(
            Id::from("inbox-scroll"),
            operation::scrollable::AbsoluteOffset {
                x: None,
                y: Some(offset),
            },
        ),
        AppAction::None => Task::none(),
    }
}

fn view(state: &AppState) -> Element<'_, Message> {
    if !FIRST_VIEW_REPORTED.swap(true, Ordering::SeqCst) {
        let ms = PROCESS_START
            .get()
            .map(|start| start.elapsed().as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        println!("ARENA_FIRST_VIEW_MS: {ms:.1}");
        let _ = std::io::stdout().flush();
    }
    page::view(state.theme().clone(), state.model.clone())
}

fn subscription(_state: &AppState) -> Subscription<Message> {
    iced::keyboard::listen().map(|event| match event {
        iced::keyboard::Event::KeyPressed { key, modifiers, .. } => Message::Key(key, modifiers),
        _ => Message::Noop,
    })
}

fn main() {
    let options = match parse_args() {
        Ok(options) => options,
        Err(error) => {
            eprintln!("参数错误：{error}");
            std::process::exit(2);
        }
    };

    let result = match options.mode.as_str() {
        "tokens" => probes::run_tokens(),
        "typography" => probes::run_typography(),
        "propagation" => probes::run_propagation(),
        "matrix" => probes::run_matrix(),
        "bench" => probes::run_bench(),
        "diff" => match (&options.a, &options.b) {
            (Some(a), Some(b)) => {
                let report = probes::run_diff(a, b);
                if let Ok(value) = &report {
                    let _ = iced_arena::harness::write_evidence("analysis/diff.json", value);
                }
                report
            }
            _ => Err("diff 需要 --a <png> --b <png>".to_owned()),
        },
        "page" | "stay" | "uia" => {
            let result = run_gui(&options);
            if let Err(error) = &result {
                eprintln!("GUI 运行失败：{error}");
            }
            std::process::exit(if result.is_ok() { 0 } else { 1 });
        }
        other => Err(format!("未知 --mode: {other}")),
    };

    match result {
        Ok(value) => print_json(&value),
        Err(error) => {
            eprintln!("ERROR: {error}");
            std::process::exit(1);
        }
    }
}
