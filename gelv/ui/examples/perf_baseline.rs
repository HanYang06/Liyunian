#![allow(
    clippy::doc_markdown,
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
//! release 性能基线测量入口（示例二进制）。
//!
//! 用法（在仓库根执行，release 构建）：
//!   cargo build --release -p gelv-ui --example perf_baseline --locked
//!   target/release/examples/perf_baseline --mode startup
//!   target/release/examples/perf_baseline --mode switch
//!   target/release/examples/perf_baseline --mode input
//!   target/release/examples/perf_baseline --mode hold --scenario idle --seconds 8
//!   target/release/examples/perf_baseline --mode hold --scenario heavy --seconds 8
//!
//! 每个 mode 在独立进程里打开一个真实窗口并输出一行 JSON；内存由外部脚本采样
//! （见 scripts/perf-baseline.ps1），因为进程内读自身 WorkingSet 不如外部采样可复现。
//!
//! 口径说明：启动到首帧是进程 main 入口（记录在解析参数之前）到首次 on_next_frame 回调；
//! 切换耗时是改根视图状态到下一帧回调（不含截图读回）；输入延迟是派发到下一帧回调；
//! 本切片没有列表/排版/浮层组件，重负载场景是 512 个 Box 叠加并持续每帧重绘，
//! 等原语补齐后再按 engineering-foundation §5 的完整场景补测。

use std::time::Instant;

use gelv_theme::ThemeProfile;
use gelv_ui::testing::{self, InputScript, RenderCase};
use gelv_ui::{Box, SizeRule, UiScale, tokens};

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

fn card_scene() -> Box {
    Box::new().background(tokens::BG_CANVAS).child(
        Box::new()
            .offset(tokens::SPACE_6, tokens::SPACE_6)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .padding(tokens::SPACE_4)
            .background(tokens::BG_SURFACE)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
            .radius(tokens::RADIUS_5)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_8))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .background(tokens::ACCENT_DEFAULT)
                    .radius(tokens::RADIUS_3),
            ),
    )
}

/// 重负载场景（当前原语只有 Box）：512 个叠加 Box，颜色与偏移在各 token 间轮换。
fn stress_scene(count: usize) -> Box {
    let offsets = [
        tokens::SPACE_3,
        tokens::SPACE_4,
        tokens::SPACE_5,
        tokens::SPACE_6,
        tokens::SPACE_7,
        tokens::SPACE_8,
    ];
    let backgrounds = [
        tokens::ACCENT_DEFAULT,
        tokens::INFO_DEFAULT,
        tokens::DANGER_DEFAULT,
        tokens::SUCCESS_DEFAULT,
        tokens::BG_SURFACE,
        tokens::BG_SUBTLE,
    ];
    let mut root = Box::new().background(tokens::BG_CANVAS);
    for index in 0..count {
        let offset_x = offsets[index % offsets.len()];
        let offset_y = offsets[(index / offsets.len()) % offsets.len()];
        let background = backgrounds[index % backgrounds.len()];
        root = root.child(
            Box::new()
                .offset(offset_x, offset_y)
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .padding(tokens::SPACE_2)
                .background(background)
                .radius(tokens::RADIUS_4)
                .border(tokens::BORDER_SUBTLE, tokens::BORDER_1),
        );
    }
    root
}

fn summarize(values: &[f64]) -> (f64, f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let average = sorted.iter().sum::<f64>() / sorted.len() as f64;
    let pick = |p: f64| {
        let rank = ((sorted.len() as f64 - 1.0) * p).round() as usize;
        sorted[rank.min(sorted.len() - 1)]
    };
    (average, pick(0.5), pick(0.95), sorted[sorted.len() - 1])
}

fn main() -> Result<(), std::boxed::Box<dyn std::error::Error>> {
    let process_start = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = option(&args, "--mode").unwrap_or_else(|| "startup".to_string());
    let ui_scale = UiScale::new(1.0)?;
    let theme = testing::repository_theme(ThemeProfile::Light)?;
    match mode.as_str() {
        "startup" => {
            let pre_session_ms = process_start.elapsed().as_secs_f64() * 1000.0;
            let session = testing::render_cases(vec![RenderCase {
                name: "startup".to_string(),
                theme,
                ui_scale,
                scene: card_scene(),
            }])?;
            let process_to_first_frame_ms = pre_session_ms + session.first_frame_ms;
            println!(
                "{}",
                serde_json::json!({
                    "mode": "startup",
                    "process_to_first_frame_ms": process_to_first_frame_ms,
                    "session_first_frame_ms": session.first_frame_ms,
                    "pre_session_ms": pre_session_ms,
                    "system_scale": session.system_scale,
                    "viewport_logical": [session.viewport_logical.width, session.viewport_logical.height],
                    "ui_scale": 1.0,
                    "profile": "light"
                })
            );
        }
        "switch" => {
            let mut cases = Vec::new();
            let mut themes = std::collections::BTreeMap::new();
            for profile in ThemeProfile::ALL {
                themes.insert(profile, testing::repository_theme(profile)?);
            }
            let plan = [
                ("light", 1.0_f32),
                ("dark", 1.0),
                ("light-high", 1.0),
                ("dark-high", 1.0),
                ("light", 1.25),
                ("light", 1.5),
                ("light", 2.0),
            ];
            for (profile_name, scale) in plan {
                let profile = ThemeProfile::from_name(profile_name).expect("已知 profile");
                cases.push(RenderCase {
                    name: format!("{profile_name}-{:.0}", scale * 100.0),
                    theme: themes[&profile].clone(),
                    ui_scale: UiScale::new(scale)?,
                    scene: card_scene(),
                });
            }
            let session = testing::render_cases(cases)?;
            let switches: Vec<serde_json::Value> = session
                .cases
                .iter()
                .map(|case| serde_json::json!({ "name": case.name, "switch_ms": case.switch_ms }))
                .collect();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "switch",
                    "first_frame_ms": session.first_frame_ms,
                    "system_scale": session.system_scale,
                    "cases": switches
                })
            );
        }
        "input" => {
            let mut script = InputScript::new();
            for _ in 0..10 {
                script = script.key("a");
            }
            for _ in 0..5 {
                script = script.click(24.0, 32.0);
            }
            for _ in 0..5 {
                script = script.scroll(48.0, 56.0, -40.0);
            }
            let report = testing::run_input_script(theme, ui_scale, &script)?;
            let latencies: Vec<f64> = report.steps.iter().map(|step| step.latency_ms).collect();
            let (avg, p50, p95, max) = summarize(&latencies);
            let (frame_avg, frame_p50, frame_p95, frame_max) =
                summarize(&report.frame_intervals_ms);
            println!(
                "{}",
                serde_json::json!({
                    "mode": "input",
                    "first_frame_ms": report.first_frame_ms,
                    "system_scale": report.system_scale,
                    "steps": report.steps.len(),
                    "handled_steps": report.steps.iter().filter(|step| step.handled).count(),
                    "latency_ms": { "avg": avg, "p50": p50, "p95": p95, "max": max },
                    "frame_intervals_ms": { "avg": frame_avg, "p50": frame_p50, "p95": frame_p95, "max": frame_max, "count": report.frame_intervals_ms.len() }
                })
            );
        }
        "hold" => {
            let scenario = option(&args, "--scenario").unwrap_or_else(|| "idle".to_string());
            let seconds: u64 = option(&args, "--seconds")
                .and_then(|value| value.parse().ok())
                .unwrap_or(8);
            let heavy = scenario == "heavy";
            let scene = if heavy {
                stress_scene(512)
            } else {
                card_scene()
            };
            let report = testing::run_hold(theme, ui_scale, scene, heavy, seconds)?;
            println!(
                "{}",
                serde_json::json!({
                    "mode": "hold",
                    "scenario": scenario,
                    "seconds": seconds,
                    "first_frame_ms": report.first_frame_ms,
                    "frames": report.frames,
                    "system_scale": report.system_scale,
                    "boxes": if heavy { 512 } else { 1 }
                })
            );
        }
        other => {
            eprintln!("未知 mode: {other}（可用 startup / switch / input / hold）");
            std::process::exit(2);
        }
    }
    Ok(())
}
