#![allow(
    clippy::doc_markdown,
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
//! release 性能基线测量入口（示例二进制，`gelv-ui` test-support）。
//!
//! 用法（在仓库根执行，release 构建；见 `gelv/ui/scripts/perf-baseline.ps1`）：
//!   cargo build --release -p gelv-ui --example perf_baseline --locked
//!   target/release/examples/perf_baseline --mode startup
//!   target/release/examples/perf_baseline --mode startup_view
//!   target/release/examples/perf_baseline --mode switch
//!   target/release/examples/perf_baseline --mode input
//!   target/release/examples/perf_baseline --mode typing
//!   target/release/examples/perf_baseline --mode scroll
//!   target/release/examples/perf_baseline --mode pages
//!   target/release/examples/perf_baseline --mode overlay
//!   target/release/examples/perf_baseline --mode reflow
//!   target/release/examples/perf_baseline --mode hold --scenario idle|heavy|list10k|body --seconds 8
//!
//! 每个 mode 在独立进程里打开一个真实窗口并输出一行 JSON；内存由外部脚本采样工作集/私有内存
//! （见 scripts/perf-baseline.ps1）。场景覆盖 engineering-foundation §5 的必测项：冷启动到首个可交互帧
//! （`startup`：渲染探针首帧；`startup_view`：真实视图首帧稳定）、主题/缩放切换（`switch`）、输入延迟与
//! 帧节拍（`input`）、文本输入（`typing`：输入探针延迟 + 长文档文本状态替换）、10,000 项滚动列表（`scroll`：
//! 滚动延迟/帧时间/动画帧/空闲帧 + 虚拟列表模型的 realized 不随总项数增长）、页面切换（`pages`）、
//! 浮层开关（`overlay`）、可变高度大列表重排（`reflow`，多个目标视口）、空闲与重负载内存（`hold`）。
//!
//! 口径：启动到首帧是进程 main 入口（解析参数之前）到首次 `on_next_frame` 回调；`startup_view` 是到首帧
//! 稳定（运行时空闲）；输入/滚动/切换延迟是真实输入或消息派发到下一帧回调；帧时间是连续刷新时的相邻
//! 帧回调间隔；空闲帧数是空闲等待期间（不主动刷新）渲染的帧数。数据生成为固定种子的确定性序列。
//! 本示例只使用 `gelv-ui` 公开 API（`gelv_ui::testing::{run_view_perf, measure_view_reflow, ...}`），
//! 场景是纯 `gelv_ui` 原语组合（不依赖 `gelv_components`）；10,000 项列表用 `VirtualList`（固定行高 28dp、overscan 4，
//! 只实现可见±overscan 行；键 = 索引 u32），可变高度重排用 300 个可变长度中文 Text 行。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::{Point, Size};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, InputScript, InputStep, RenderCase, ViewPerfStep, ViewSession};
use gelv_ui::{
    Box, Clock, CrossAxis, Element, Frame, HStack, InteractionState, MainAxis, ManualClock,
    MessageSender, OverlayAlign, OverlayPlacement, OverlaySide, Popup, Pressable, ScrollArea,
    ScrollState, SizeRule, Text, TextInput, TextInputState, TextTone, Theme, UiScale, VStack,
    VirtualItemHeight, VirtualList, VirtualListState, tokens,
};

/// 场景构造与视图模型（原 perf_baseline.rs 的机械拆分）。
#[path = "perf_baseline/scenes.rs"]
mod scenes;

#[allow(clippy::wildcard_imports)]
use scenes::*;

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
                    "profile": "light",
                    "scene": "card-box"
                })
            );
        }
        "startup_view" => {
            let pre_session_ms = process_start.elapsed().as_secs_f64() * 1000.0;
            let clock = Arc::new(ManualClock::new());
            let started = Instant::now();
            let session = ViewSession::new(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                (),
                |_state: &()| startup_page(),
                |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
            )?;
            let view_ready_ms = started.elapsed().as_secs_f64() * 1000.0;
            let process_to_ready_ms = pre_session_ms + view_ready_ms;
            drop(session);
            println!(
                "{}",
                serde_json::json!({
                    "mode": "startup_view",
                    "process_to_ready_ms": process_to_ready_ms,
                    "view_ready_ms": view_ready_ms,
                    "pre_session_ms": pre_session_ms,
                    "system_scale": null,
                    "viewport_logical": [1280.0, 800.0],
                    "ui_scale": 1.0,
                    "profile": "light",
                    "scene": "inbox-200",
                    "items": STARTUP_ITEMS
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
        "typing" => {
            // 1) 输入探针：20 次按键 + 4 次 IME 提交（真实输入路径派发→下一帧回调延迟；当前运行时
            //    TextInput 节点尚未接线，IME 步骤为显式 no-op，只保留真实帧刷新）。
            let mut script = InputScript::new();
            for _ in 0..20 {
                script = script.key("a");
            }
            for _ in 0..4 {
                script = script.ime_commit("中文输入测试");
            }
            let report = testing::run_input_script(theme, ui_scale, &script)?;
            let key_latencies: Vec<f64> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("key:"))
                .map(|step| step.latency_ms)
                .collect();
            let ime_latencies: Vec<f64> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("ime_"))
                .map(|step| step.latency_ms)
                .collect();
            // 2) 长中文文档的文本状态替换：`TextInputState::replace_text_with_history` 全量替换 24,000 字正文。
            let body = long_body(BODY_CHARS);
            let state = TextInputState::multiline();
            state.set_text(&body);
            let mut replace_ms = Vec::new();
            for index in 0..8 {
                let replacement = format!("{body} 追加{index}");
                let start = Instant::now();
                state.replace_text_with_history(&replacement);
                replace_ms.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            let doc_chars = body.chars().count();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "typing",
                    "first_frame_ms": report.first_frame_ms,
                    "system_scale": report.system_scale,
                    "keys": key_latencies.len(),
                    "ime_steps": ime_latencies.len(),
                    "key_latency_ms": stats_json(&key_latencies),
                    "ime_latency_ms": stats_json(&ime_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "replace_doc_ms": stats_json(&replace_ms),
                    "doc_chars": doc_chars
                })
            );
        }
        "typing_view" => {
            // 真实视图文本输入：点击聚焦 TextInput 后经真实键路径逐键键入（`a`×20 + `b`×5，长文档再删 4 次），
            // 每键测「派发→下一帧」延迟与触发帧数；`--doc empty|long` 选择空输入或 2,000 字中文正文起始。
            let doc = option(&args, "--doc").unwrap_or_else(|| "empty".to_string());
            let input = TextInputState::multiline();
            let initial_chars = if doc == "long" {
                let body = long_body(2000);
                let chars = body.chars().count();
                input.set_text(&body);
                chars
            } else {
                0usize
            };
            let state = TypingViewState { input };
            let clock = Arc::new(ManualClock::new());
            let mut steps: Vec<ViewPerfStep<TypingViewMsg>> =
                vec![ViewPerfStep::Input(InputStep::Click { x: 400.0, y: 40.0 })];
            for _ in 0..20 {
                steps.push(ViewPerfStep::Input(InputStep::Key("a")));
            }
            for _ in 0..5 {
                steps.push(ViewPerfStep::Input(InputStep::Key("b")));
            }
            if doc == "long" {
                for _ in 0..4 {
                    steps.push(ViewPerfStep::Input(InputStep::Key("backspace")));
                }
            }
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let expected_keys = if doc == "long" { 29usize } else { 25usize };
            let report = testing::run_view_perf(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                typing_view,
                typing_view_update,
                &steps,
            )?;
            let click_ms = report
                .steps
                .iter()
                .find(|step| step.description.starts_with("click@"))
                .map_or(0.0, |step| step.latency_ms);
            let key_steps: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("key:"))
                .collect();
            let key_latencies: Vec<f64> = key_steps.iter().map(|step| step.latency_ms).collect();
            let handled_keys = key_steps.iter().filter(|step| step.handled).count();
            let key_frames: u32 = key_steps.iter().map(|step| step.frames).sum();
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "typing_view",
                    "doc": doc,
                    "initial_chars": initial_chars,
                    "expected_keys": expected_keys,
                    "handled_keys": handled_keys,
                    "key_frames": key_frames,
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "click_focus_ms": click_ms,
                    "key_latency_ms": stats_json(&key_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "steps_note": "click@(400,40) 聚焦 TextInput + 20×key:a + 5×key:b (+ 长文档 4×key:backspace) + frames:20 + idle:300ms + idle:800ms；每键真实 GPUI 文本输入路径（EntityInputHandler）→ on_change 消息 → 重建帧",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "scroll" => {
            // 虚拟列表模型（纯 CPU，与组件同样固定行高 28dp/overscan 4）：同一视口下 total 10,000 与 total 200 的
            // realized 数量应相同（不随总项数增长）。
            let model: VirtualListState<u32> = VirtualListState::new();
            model.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_7), &theme);
            model.set_viewport(Size::new(1280.0, 600.0));
            model.set_overscan(4);
            model.set_keys_unchecked(0..LIST_ITEMS as u32)?;
            let realized_big = model.realized().range().len();
            model.set_keys_unchecked(0..200_u32)?;
            let realized_small = model.realized().range().len();
            let theme_for_update = theme.clone();
            let clock = Arc::new(ManualClock::new());
            let clock_for_update = Arc::clone(&clock);
            let state = ScrollModel {
                list: VirtualListState::new(),
            };
            let mut steps: Vec<ViewPerfStep<ScrollMsg>> = Vec::new();
            for _ in 0..12 {
                steps.push(ViewPerfStep::Input(InputStep::Scroll {
                    x: 400.0,
                    y: 400.0,
                    dy: 600.0,
                }));
            }
            steps.push(ViewPerfStep::Frames(30));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            steps.push(ViewPerfStep::Send(ScrollMsg::AnimatedScroll));
            for _ in 0..8 {
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
            }
            steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(2000)));
            steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(2000)));
            for _ in 0..4 {
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
            }
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let report = testing::run_view_perf(
                theme.clone(),
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                |state: &ScrollModel| {
                    virtual_list_view::<ScrollMsg>(state.list.clone(), LIST_ITEMS)
                },
                move |state: &mut ScrollModel,
                      message: ScrollMsg,
                      sender: &MessageSender<ScrollMsg>| {
                    scroll_update(state, message, sender, &theme_for_update, &clock_for_update);
                },
                &steps,
            )?;
            let scroll_latencies: Vec<f64> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("scroll@"))
                .map(|step| step.latency_ms)
                .collect();
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            let advance_steps: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("advance_clock:"))
                .collect();
            // 前 8 个 advance（16ms）应处于动画活动期，后 4 个（动画结束并再推进 2×2000ms 之后）应不请求帧。
            let active_frames: u32 = advance_steps.iter().take(8).map(|step| step.frames).sum();
            let active_steps_with_frames = advance_steps
                .iter()
                .take(8)
                .filter(|step| step.frames > 0)
                .count();
            let after_done_frames: u32 = advance_steps
                .iter()
                .skip(advance_steps.len().saturating_sub(4))
                .map(|step| step.frames)
                .sum();
            let after_done_steps_with_frames = advance_steps
                .iter()
                .skip(advance_steps.len().saturating_sub(4))
                .filter(|step| step.frames > 0)
                .count();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "scroll",
                    "widget": "VirtualList<u32, _>",
                    "items": LIST_ITEMS,
                    "row_height_dp": 28.0,
                    "content_height_dp": LIST_ITEMS as f64 * 28.0,
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "scroll_latency_ms": stats_json(&scroll_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "animation": {
                        "active_steps_with_frames": active_steps_with_frames,
                        "active_frames": active_frames,
                        "after_done_steps": 4,
                        "after_done_steps_with_frames": after_done_steps_with_frames,
                        "after_done_frames": after_done_frames
                    },
                    "virtual_list_model": {
                        "total_items": LIST_ITEMS,
                        "realized": realized_big,
                        "small_total": 200,
                        "small_realized": realized_small,
                        "bounded_independent_of_total": realized_big == realized_small
                    },
                    "steps_note": "12×scroll(600dp) + frames:30 + idle:300ms + idle:800ms + send(animated scroll) + 8×advance(16ms) + 2×advance(2000ms) + 4×advance(16ms) + idle:300ms + idle:800ms",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "pages" => {
            let clock = Arc::new(ManualClock::new());
            let state = PagesState {
                page: 0,
                inbox: VirtualListState::new(),
            };
            // 页面切换重复 4 轮（每轮 撰写→收件箱）+ 末尾各一次 = 每方向 5 次点击样本；再测两页各 20 帧帧时间。
            let mut steps = vec![ViewPerfStep::Frames(20)];
            for _ in 0..4 {
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 164.0, y: 24.0 }));
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 60.0, y: 24.0 }));
            }
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::Input(InputStep::Click { x: 164.0, y: 24.0 }));
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::Input(InputStep::Click { x: 60.0, y: 24.0 }));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let report = testing::run_view_perf(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                pages_view,
                pages_update,
                &steps,
            )?;
            let clicks: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("click@"))
                .collect();
            let to_compose: Vec<f64> = clicks
                .iter()
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let to_inbox: Vec<f64> = clicks
                .iter()
                .skip(1)
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let frames_steps: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("frames:"))
                .collect();
            let frame_avg = |step: &testing::ViewPerfStepReport| step.latency_ms / 19.0;
            let inbox_frame_ms = match (frames_steps.first(), frames_steps.get(1)) {
                (Some(first), Some(second)) => f64::midpoint(frame_avg(first), frame_avg(second)),
                _ => 0.0,
            };
            let compose_frame_ms = frames_steps.get(2).map_or(0.0, |step| frame_avg(step));
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "pages",
                    "inbox_widget": "VirtualList<u32, _>",
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "clicks_per_direction": 5,
                    "switch_latency_ms": { "to_compose": stats_json(&to_compose), "to_inbox": stats_json(&to_inbox) },
                    "frame_time_ms": { "inbox_10k": inbox_frame_ms, "compose": compose_frame_ms },
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "steps_note": "frames:20(收件箱 10k VirtualList) + 4 轮[click 撰写@(164,24) → click 收件箱@(60,24)] + frames:20(收件箱) + click 撰写 + frames:20(撰写) + click 收件箱 + idle:300ms + idle:800ms；每方向 5 次点击样本",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "overlay" => {
            let clock = Arc::new(ManualClock::new());
            let state = OverlayState { open: false };
            // 打开/关闭重复 4 轮（每轮 触发者 click → advance 16ms×2 + 500ms → 外部 click → advance 16ms×2 + 500ms），
            // 每方向 4 次样本；最后再测 20 帧帧时间与两段空闲。
            let mut steps: Vec<ViewPerfStep<OverlayMsg>> = vec![ViewPerfStep::Frames(20)];
            for _ in 0..4 {
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 32.0, y: 16.0 }));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(500)));
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 800.0, y: 500.0 }));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(500)));
            }
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let report = testing::run_view_perf(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                overlay_view,
                overlay_update,
                &steps,
            )?;
            let clicks: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("click@"))
                .collect();
            let open_latencies: Vec<f64> = clicks
                .iter()
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let close_latencies: Vec<f64> = clicks
                .iter()
                .skip(1)
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            let advance_frames: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("advance_clock:"))
                .map(|step| step.frames)
                .collect();
            let advance_handled: usize = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("advance_clock:") && step.handled)
                .count();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "overlay",
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "rounds": 4,
                    "open_ms": stats_json(&open_latencies),
                    "close_ms": stats_json(&close_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "advance_steps": advance_frames.len(),
                    "advance_handled_steps": advance_handled,
                    "advance_frames": advance_frames,
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "steps_note": "frames:20 + 4 轮[click 触发者@(32,16) 打开 → advance 16ms×2 + 500ms → click 外部@(800,500) 关闭 → advance 16ms×2 + 500ms] + frames:20 + idle:300ms + idle:800ms；每方向 4 次样本",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "reflow" => {
            let mut rng_rows = Vec::with_capacity(REFLOW_ITEMS);
            for index in 0..REFLOW_ITEMS {
                rng_rows.push(variable_row_text(index));
            }
            let state = ReflowState {
                rows: Arc::new(rng_rows),
            };
            let viewports: Vec<Size> = REFLOW_VIEWPORTS
                .iter()
                .map(|&(width, height)| Size::new(width, height))
                .collect();
            let clock = Arc::new(ManualClock::new());
            let report = testing::measure_view_reflow(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                reflow_view,
                |_state: &mut ReflowState, _message: (), _sender: &MessageSender<()>| {},
                &viewports,
            )?;
            let times: Vec<f64> = report.cases.iter().map(|case| case.layout_ms).collect();
            let (avg, p50, p95, max) = summarize(&times);
            let cases: Vec<serde_json::Value> = report
                .cases
                .iter()
                .map(|case| {
                    serde_json::json!({
                        "viewport": [case.viewport.width, case.viewport.height],
                        "layout_ms": round2(case.layout_ms)
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "reflow",
                    "items": REFLOW_ITEMS,
                    "variable_height": true,
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "layout_ms": { "avg": avg, "p50": p50, "p95": p95, "max": max },
                    "cases": cases,
                    "note": "每个目标视口做一次完整重排（求值/文本预排版/布局/场景重建，不绘制），之后刷新恢复真实窗口视口"
                })
            );
        }
        "hold" => {
            let scenario = option(&args, "--scenario").unwrap_or_else(|| "idle".to_string());
            let seconds: u64 = option(&args, "--seconds")
                .and_then(|value| value.parse().ok())
                .unwrap_or(8);
            match scenario.as_str() {
                "heavy" => {
                    let report =
                        testing::run_hold(theme, ui_scale, stress_scene(512), true, seconds)?;
                    println!(
                        "{}",
                        serde_json::json!({
                            "mode": "hold",
                            "scenario": scenario,
                            "seconds": seconds,
                            "first_frame_ms": report.first_frame_ms,
                            "frames": report.frames,
                            "system_scale": report.system_scale,
                            "boxes": 512
                        })
                    );
                }
                "idle" | "list10k" | "body" => {
                    let started = Instant::now();
                    let clock = Arc::new(ManualClock::new());
                    let (body_len, items) = match scenario.as_str() {
                        "list10k" => (0usize, LIST_ITEMS),
                        "body" => (BODY_CHARS, 0usize),
                        _ => (0usize, STARTUP_ITEMS),
                    };
                    let mut session = match scenario.as_str() {
                        "list10k" => {
                            let list = VirtualListState::new();
                            ViewSession::new(
                                theme,
                                ui_scale,
                                ReducedMotion::Full,
                                clock,
                                (),
                                move |_state: &()| {
                                    virtual_list_view::<()>(list.clone(), LIST_ITEMS)
                                },
                                |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
                            )?
                        }
                        "body" => {
                            let body = long_body(BODY_CHARS);
                            ViewSession::new(
                                theme,
                                ui_scale,
                                ReducedMotion::Full,
                                clock,
                                (),
                                move |_state: &()| {
                                    body_view::<()>(ScrollState::new(), body.clone())
                                },
                                |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
                            )?
                        }
                        _ => ViewSession::new(
                            theme,
                            ui_scale,
                            ReducedMotion::Full,
                            clock,
                            (),
                            |_state: &()| startup_page(),
                            |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
                        )?,
                    };
                    let first_frame_ms = started.elapsed().as_secs_f64() * 1000.0;
                    // 空闲帧硬约束：先真实等待 500ms 让首帧后的窗口激活/一次性收尾帧发生（warmup），
                    // 再在稳态空闲窗口内真实等待 `seconds` 秒（不主动刷新）：期间渲染帧数应为 0。
                    let warmup = session.run_script(&InputScript::new())?;
                    std::thread::sleep(Duration::from_millis(500));
                    let before = session.run_script(&InputScript::new())?;
                    std::thread::sleep(Duration::from_secs(seconds));
                    let after = session.run_script(&InputScript::new())?;
                    let idle_warmup_frames = before.frames - warmup.frames;
                    let idle_frames = after.frames - before.frames;
                    let total_frames = after.frames;
                    drop(session);
                    println!(
                        "{}",
                        serde_json::json!({
                            "mode": "hold",
                            "scenario": scenario,
                            "seconds": seconds,
                            "first_frame_ms": first_frame_ms,
                            "list_widget": if scenario == "list10k" { "VirtualList" } else if scenario == "body" { "ScrollArea+Text" } else { "ScrollArea" },
                            "frames": total_frames,
                            "idle_warmup_frames": idle_warmup_frames,
                            "idle_frames": idle_frames,
                            "system_scale": null,
                            "items": items,
                            "body_chars": body_len
                        })
                    );
                }
                other => {
                    eprintln!("未知 hold 场景: {other}（可用 idle / heavy / list10k / body）");
                    std::process::exit(2);
                }
            }
        }
        other => {
            eprintln!(
                "未知 mode: {other}（可用 startup / startup_view / switch / input / typing / scroll / pages / overlay / reflow / hold）"
            );
            std::process::exit(2);
        }
    }
    Ok(())
}
