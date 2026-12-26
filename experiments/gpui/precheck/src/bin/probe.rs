//! 程序化探针：文本塑形与断行、时钟/动效、Box/布局/测量、浮层、虚拟列表。
//!
//! 使用 `TestAppContext`（TestPlatform + TestDispatcher，可控时钟）并注入真实 Windows
//! DirectWrite 文本系统，因此字形测量与断行来自真实平台文本栈，窗口/输入/时钟是确定性的。
//! 用法：`cargo run --bin probe -- text|anim|layout|overlay|list`

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt as _, App, Bounds, BoxShadow, Context, Font, FontFallbacks,
    FontId, FontWeight, Pixels, Render, ScrollStrategy, ShapedGlyph, ShapedRun, SharedString,
    TestAppContext, TestDispatcher, TextRun, UniformListScrollHandle, VisualTestContext, Window,
    WindowHandle, WrapBoundary, anchored, deferred, div, font, hsla, point, prelude::*, px, rgb,
    size, uniform_list,
};
use gpui_platform::current_platform;
use gpui_precheck::{FIXED_FONT_FAMILY, SYSTEM_CJK_FAMILY, evidence_dir, load_fixed_font};
use serde_json::{Value, json};

/// 构造一个使用 TestDispatcher 的测试上下文，并注入真实平台文本系统（DirectWrite）。
fn test_context(seed: u64) -> TestAppContext {
    let platform = current_platform(false);
    let text_system = platform.text_system();
    TestAppContext::build_with_text_system(
        TestDispatcher::new(seed),
        Some("gpui-precheck"),
        text_system,
    )
}

fn bounds_json(b: Option<Bounds<Pixels>>) -> Value {
    match b {
        Some(b) => json!({
            "x": b.origin.x.as_f32(),
            "y": b.origin.y.as_f32(),
            "w": b.size.width.as_f32(),
            "h": b.size.height.as_f32(),
        }),
        None => Value::Null,
    }
}

fn write_json(file: &str, value: &Value) {
    let path = evidence_dir("analysis").join(file);
    std::fs::write(&path, serde_json::to_string_pretty(value).unwrap()).expect("写 JSON 失败");
    println!("wrote {}", path.display());
}

// ============================================================================
// text：塑形、字体回退、断行
// ============================================================================

struct EmptyView;

impl Render for EmptyView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn shape_report(
    ts: &gpui::WindowTextSystem,
    text: &str,
    f: &Font,
    size_px: f32,
    family_by_id: &HashMap<FontId, String>,
) -> Value {
    let run = TextRun {
        len: text.len(),
        font: f.clone(),
        color: hsla(0.0, 0.0, 0.0, 1.0),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = ts.shape_line(
        SharedString::from(text.to_owned()),
        px(size_px),
        &[run],
        None,
    );
    let runs: Vec<Value> = shaped
        .runs
        .iter()
        .map(|r| {
            let family = family_by_id
                .get(&r.font_id)
                .cloned()
                .or_else(|| ts.get_font_for_id(r.font_id).map(|f| f.family.to_string()));
            let glyphs: Vec<Value> = r
                .glyphs
                .iter()
                .map(|g| {
                    json!({
                        "id": g.id.0,
                        "byte_index": g.index,
                        "x": g.position.x.as_f32(),
                        "is_emoji": g.is_emoji,
                    })
                })
                .collect();
            json!({
                "font_id": r.font_id.0,
                "family": family,
                "glyph_count": glyphs.len(),
                "glyphs": glyphs,
            })
        })
        .collect();
    json!({
        "text": text,
        "font_family": f.family,
        "width": shaped.width().as_f32(),
        "ascent": shaped.ascent.as_f32(),
        "descent": shaped.descent.as_f32(),
        "runs": runs,
    })
}

/// 断行边界指向“下一行的第一个字形”，返回该字形的原始字节下标；缺失时返回 None。
fn boundary_start_byte(runs: &[ShapedRun], b: &WrapBoundary) -> Option<usize> {
    runs.get(b.run_ix)
        .and_then(|run| run.glyphs.iter().nth(b.glyph_ix))
        .map(|g| g.index)
}

fn measure_line(ts: &gpui::WindowTextSystem, text: &str, f: &Font, size_px: f32) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: f.clone(),
        color: hsla(0.0, 0.0, 0.0, 1.0),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    ts.shape_line(
        SharedString::from(text.to_owned()),
        px(size_px),
        &[run],
        None,
    )
    .width()
    .as_f32()
}

fn wrap_report(
    ts: &gpui::WindowTextSystem,
    name: &str,
    text: &str,
    f: &Font,
    size_px: f32,
    line_height: f32,
    wrap_width: f32,
    line_clamp: Option<usize>,
) -> Value {
    let run = TextRun {
        len: text.len(),
        font: f.clone(),
        color: hsla(0.0, 0.0, 0.0, 1.0),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let wrapped = ts
        .shape_text(
            SharedString::from(text.to_owned()),
            px(size_px),
            &[run],
            Some(px(wrap_width)),
            line_clamp,
        )
        .expect("shape_text 失败");
    let mut paragraphs = Vec::new();
    for wl in wrapped.iter() {
        let para = wl.text.to_string();
        let runs = wl.runs();
        let boundaries = wl.wrap_boundaries().to_vec();
        let mut lines = Vec::new();
        let mut start = 0usize;
        for b in boundaries.iter().chain(std::iter::once(&WrapBoundary {
            run_ix: usize::MAX,
            glyph_ix: usize::MAX,
        })) {
            let end = if b.run_ix == usize::MAX {
                para.len()
            } else {
                boundary_start_byte(runs, b).unwrap_or(para.len())
            };
            if end > start && end <= para.len() {
                let slice = &para[start..end];
                let trimmed = slice.trim_end_matches(|c: char| c == ' ' || c == '\t');
                let width = measure_line(ts, trimmed, f, size_px);
                lines.push(json!({
                    "text": slice,
                    "start_byte": start,
                    "end_byte": end,
                    "measured_width_without_trailing_space": width,
                    "within_wrap_width": width <= wrap_width + 0.5,
                }));
                start = end;
            }
        }
        let formatted = wl.size(px(line_height));
        paragraphs.push(json!({
            "paragraph": para,
            "wrap_boundary_count": boundaries.len(),
            "wrapped_size": { "w": formatted.width.as_f32(), "h": formatted.height.as_f32() },
            "lines": lines,
        }));
    }
    json!({ "name": name, "wrap_width": wrap_width, "line_height": line_height, "paragraphs": paragraphs })
}

fn probe_text() -> anyhow::Result<()> {
    let mut app = test_context(0);
    app.update(|cx| load_fixed_font(cx))?;
    let window = app.open_window(size(px(800.0), px(600.0)), |_, _| EmptyView);
    app.run_until_parked();
    let mut vcx = VisualTestContext::from_window(*window, &app);
    let report = vcx.update(|window, _cx| {
        let ts = window.text_system();
        let all_names = ts.all_font_names();
        let cjk_names: Vec<String> = all_names
            .iter()
            .filter(|n| {
                let l = n.to_lowercase();
                ["noto", "yahei", "simsun", "simhei", "dengxian", "jhenghei", "yu gothic", "malgun"]
                    .iter()
                    .any(|k| l.contains(k))
            })
            .cloned()
            .collect();

        // 预先解析几个家族，以便把 fallback 字形 run 的 FontId 映射回家族名。
        let mut family_by_id: HashMap<FontId, String> = HashMap::new();
        for fam in ["Segoe UI", SYSTEM_CJK_FAMILY, FIXED_FONT_FAMILY, "Consolas", "Segoe UI Emoji"] {
            let id = ts.resolve_font(&font(fam));
            family_by_id.insert(id, fam.to_string());
        }
        let resolved: HashMap<String, FontId> = family_by_id.iter().map(|(k, v)| (v.clone(), *k)).collect();
        let resolved_names: BTreeMap<String, String> = resolved
            .iter()
            .map(|(name, id)| (name.clone(), ts.get_font_for_id(*id).map(|f| f.family.to_string()).unwrap_or_default()))
            .collect();

        let noto = font(FIXED_FONT_FAMILY);
        let seg_ui = font("Segoe UI");
        let mut seg_with_fallback = font("Segoe UI");
        seg_with_fallback.fallbacks = Some(FontFallbacks::from_fonts(vec![
            FIXED_FONT_FAMILY.to_string(),
            SYSTEM_CJK_FAMILY.to_string(),
        ]));

        let mut cases = Vec::new();
        cases.push(json!({
            "name": "default_system_ui_mixed",
            "result": shape_report(ts, "Hello 你好，世界！", &Font::default(), 20.0, &family_by_id),
        }));
        cases.push(json!({
            "name": "explicit_fallback_segoe_ui",
            "result": shape_report(ts, "Hello 你好，世界！", &seg_with_fallback, 20.0, &family_by_id),
        }));
        cases.push(json!({
            "name": "noto_primary_mixed",
            "result": shape_report(ts, "Hello 你好，世界！", &noto, 20.0, &family_by_id),
        }));
        cases.push(json!({
            "name": "missing_primary_family",
            "result": shape_report(ts, "Hello 你好", &font("Definitely Missing Font XYZ"), 20.0, &family_by_id),
        }));
        cases.push(json!({
            "name": "cjk_punctuation",
            "result": shape_report(ts, "个，格。律、理；念：测试（全角）「引号」", &noto, 18.0, &family_by_id),
        }));
        cases.push(json!({
            "name": "emoji",
            "result": shape_report(ts, "😀🚀✅", &noto, 18.0, &family_by_id),
        }));
        cases.push(json!({
            "name": "combining_e_acute",
            "result": shape_report(ts, "e\u{301} é", &noto, 18.0, &family_by_id),
        }));
        cases.push(json!({
            "name": "segoe_ui_only_no_fallback_arg",
            "result": shape_report(ts, "Hello 你好，世界！", &seg_ui, 20.0, &family_by_id),
        }));

        // 断行测试
        let para_cjk = "理与念项目格律是只属于理与念的闭集 UI 基座，它负责 token 对象模型、主题文件访问、原语、组件、陈列室与验收测试。中文断行应当遵守标点避头尾与西文单词边界，不能把英文单词随意切开；URL https://example.com/very/long/path/that/keeps/going 也要有确定的断行策略。";
        let wrap_cjk = wrap_report(ts, "cjk_paragraph_260px", para_cjk, &noto, 16.0, 24.0, 260.0, None);
        let wrap_punct = wrap_report(
            ts,
            "cjk_punctuation_96px",
            "测试，中文。标点；换行、避头尾（括号）「引号」！“感叹”",
            &noto,
            16.0,
            24.0,
            96.0,
            None,
        );
        let wrap_long = wrap_report(
            ts,
            "long_latin_token_140px",
            "The quick brown fox jumps over pneumonoultramicroscopicsilicovolcanoconiosis and a URL https://example.com/some/really/long/path/segment again",
            &noto,
            16.0,
            24.0,
            140.0,
            None,
        );
        let wrap_clamp = wrap_report(ts, "line_clamp_2", para_cjk, &noto, 16.0, 24.0, 260.0, Some(2));

        // 重复塑形的一致性（同进程）
        let repeat_a = shape_report(ts, "Hello 你好，世界！", &seg_with_fallback, 20.0, &family_by_id);
        let repeat_b = shape_report(ts, "Hello 你好，世界！", &seg_with_fallback, 20.0, &family_by_id);
        let repeat_equal = repeat_a == repeat_b;

        // 读取每段断行结果中的越界检查
        let mut all_within = true;
        for wr in [&wrap_cjk, &wrap_punct, &wrap_long] {
            for p in wr["paragraphs"].as_array().unwrap() {
                for l in p["lines"].as_array().unwrap() {
                    if !l["within_wrap_width"].as_bool().unwrap_or(false) {
                        all_within = false;
                    }
                }
            }
        }

        json!({
            "font_names_total": all_names.len(),
            "cjk_related_font_names": cjk_names,
            "resolved_names": resolved_names,
            "cases": cases,
            "wraps": [wrap_cjk, wrap_punct, wrap_long, wrap_clamp],
            "repeat_shape_equal": repeat_equal,
            "all_wrapped_lines_within_width": all_within,
        })
    });
    println!(
        "fonts_total={} cjk_names={:?}",
        report["font_names_total"], report["cjk_related_font_names"]
    );
    println!("resolved_names={}", report["resolved_names"]);
    for c in report["cases"].as_array().unwrap() {
        let r = &c["result"];
        let runs: Vec<String> = r["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| {
                format!(
                    "family={:?} glyphs={} ",
                    run["family"].as_str().unwrap_or("<unknown>"),
                    run["glyph_count"]
                )
            })
            .collect();
        println!(
            "case={} width={:.3} runs=[{}]",
            c["name"].as_str().unwrap_or(""),
            r["width"].as_f64().unwrap_or(0.0),
            runs.join(", ")
        );
    }
    for w in report["wraps"].as_array().unwrap() {
        println!(
            "--- wrap {} (wrap_width={}) ---",
            w["name"], w["wrap_width"]
        );
        for p in w["paragraphs"].as_array().unwrap() {
            println!(
                "  boundaries={} wrapped_size={}",
                p["wrap_boundary_count"], p["wrapped_size"]
            );
            for l in p["lines"].as_array().unwrap() {
                println!(
                    "    [{:.1}px] {:?}",
                    l["measured_width_without_trailing_space"]
                        .as_f64()
                        .unwrap_or(0.0),
                    l["text"].as_str().unwrap_or("")
                );
            }
        }
    }
    println!(
        "repeat_shape_equal={} all_wrapped_lines_within_width={}",
        report["repeat_shape_equal"], report["all_wrapped_lines_within_width"]
    );
    write_json("text-probe.json", &report);
    Ok(())
}

// ============================================================================
// anim：可注入时钟、减少动态效果
// ============================================================================

struct AnimView {
    deltas: Rc<RefCell<Vec<f32>>>,
    repeat: bool,
}

impl Render for AnimView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let deltas = self.deltas.clone();
        let mut animation = Animation::new(Duration::from_secs(1));
        if self.repeat {
            animation = animation.repeat();
        }
        div().w(px(100.0)).h(px(100.0)).child(
            div()
                .w(px(10.0))
                .h(px(10.0))
                .bg(rgb(0xff0000))
                .with_animation("anim", animation, move |el, delta| {
                    deltas.borrow_mut().push(delta);
                    el.left(px(100.0 * delta))
                }),
        )
    }
}

fn open_anim_window(
    cx: &mut TestAppContext,
    repeat: bool,
) -> (Rc<RefCell<Vec<f32>>>, WindowHandle<AnimView>) {
    let deltas = Rc::new(RefCell::new(Vec::new()));
    let d = deltas.clone();
    let window = cx.open_window(size(px(200.0), px(200.0)), move |_, _| AnimView {
        deltas: d,
        repeat,
    });
    cx.run_until_parked();
    (deltas, window)
}

fn probe_anim() -> anyhow::Result<()> {
    let mut app = test_context(0);
    app.update(|cx| load_fixed_font(cx))?;

    // 1) 可控时钟驱动定时器：不 sleep。
    let fired = Rc::new(Cell::new(false));
    let exec = app.executor();
    let fired_clone = fired.clone();
    let task = app.spawn(move |_| async move {
        exec.timer(Duration::from_millis(500)).await;
        fired_clone.set(true);
    });
    task.detach();
    app.run_until_parked();
    let after_0 = fired.get();
    app.executor().advance_clock(Duration::from_millis(300));
    app.run_until_parked();
    let after_300 = fired.get();
    app.executor().advance_clock(Duration::from_millis(200));
    app.run_until_parked();
    let after_500 = fired.get();

    // 2) 动效在固定时间点的中间状态。
    let (deltas, window) = open_anim_window(&mut app, false);
    let initial = deltas.borrow().clone();
    app.executor().advance_clock(Duration::from_millis(250));
    let frames_250 = window
        .update(&mut app, |_, window, cx| window.simulate_next_frame(cx))
        .unwrap();
    app.run_until_parked();
    let after_250 = deltas.borrow().last().copied();
    app.executor().advance_clock(Duration::from_millis(500));
    let frames_750 = window
        .update(&mut app, |_, window, cx| window.simulate_next_frame(cx))
        .unwrap();
    app.run_until_parked();
    let after_750 = deltas.borrow().last().copied();
    app.executor().advance_clock(Duration::from_millis(400));
    let frames_1150 = window
        .update(&mut app, |_, window, cx| window.simulate_next_frame(cx))
        .unwrap();
    app.run_until_parked();
    let after_1150 = deltas.borrow().last().copied();
    let total_frames = deltas.borrow().len();

    // 3) reduce_motion：oneshot 应直接到末态，且不再调度帧。
    let mut app_rm = test_context(0);
    app_rm.update(|cx| cx.set_reduce_motion(true));
    let (deltas_oneshot_rm, window_rm) = open_anim_window(&mut app_rm, false);
    let rm_oneshot_initial = deltas_oneshot_rm.borrow().clone();
    let rm_frames_1 = window_rm
        .update(&mut app_rm, |_, window, cx| window.simulate_next_frame(cx))
        .unwrap();
    app_rm.run_until_parked();
    let rm_oneshot_after = deltas_oneshot_rm.borrow().clone();

    // 4) reduce_motion：repeat 动画保持起始状态，不调度帧。
    let (deltas_repeat_rm, window_rm_repeat) = open_anim_window(&mut app_rm, true);
    let rm_repeat_initial = deltas_repeat_rm.borrow().clone();
    app_rm.executor().advance_clock(Duration::from_millis(250));
    let rm_frames_2 = window_rm_repeat
        .update(&mut app_rm, |_, window, cx| window.simulate_next_frame(cx))
        .unwrap();
    app_rm.run_until_parked();
    let rm_repeat_after = deltas_repeat_rm.borrow().clone();

    let report = json!({
        "clock": {
            "timer_fired_after_0ms": after_0,
            "timer_fired_after_300ms": after_300,
            "timer_fired_after_500ms": after_500,
        },
        "animation_oneshot": {
            "initial_deltas": initial,
            "frames_requested_at_250ms": frames_250,
            "delta_at_250ms": after_250,
            "frames_requested_at_750ms": frames_750,
            "delta_at_750ms": after_750,
            "frames_requested_at_1150ms": frames_1150,
            "delta_at_1150ms": after_1150,
            "total_animator_calls": total_frames,
        },
        "reduce_motion_oneshot": {
            "app_reduce_motion": app_rm.read(|cx| cx.reduce_motion()),
            "initial_deltas": rm_oneshot_initial,
            "frames_requested_after_simulate_next_frame": rm_frames_1,
            "deltas_after": rm_oneshot_after,
        },
        "reduce_motion_repeat": {
            "initial_deltas": rm_repeat_initial,
            "frames_requested_after_simulate_next_frame": rm_frames_2,
            "deltas_after": rm_repeat_after,
        },
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    write_json("anim-probe.json", &report);
    Ok(())
}

// ============================================================================
// layout：Box 模型、布局、测量、文本参与布局、缩放下的逻辑单位
// ============================================================================

const LONG_TEXT: &str = "理与念项目格律是只属于理与念的闭集 UI 基座，它负责 token 对象模型、主题文件访问、原语、组件、陈列室与验收测试。中文断行应当遵守标点避头尾与西文单词边界。";

struct LayoutView;

impl Render for LayoutView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .bg(rgb(0xffffff))
            .font_family(FIXED_FONT_FAMILY)
            .text_size(px(16.0))
            .line_height(px(24.0))
            .child(
                div()
                    .id("box")
                    .debug_selector(|| "box".into())
                    .w(px(200.0))
                    .h(px(80.0))
                    .p(px(12.0))
                    .border_1()
                    .border_color(rgb(0x000000))
                    .child(
                        div()
                            .id("box-content")
                            .debug_selector(|| "box-content".into())
                            .size_full(),
                    ),
            )
            .child(
                div()
                    .id("row")
                    .debug_selector(|| "row".into())
                    .flex()
                    .gap(px(10.0))
                    .w(px(300.0))
                    .h(px(40.0))
                    .child(
                        div()
                            .id("row-a")
                            .debug_selector(|| "row-a".into())
                            .w(px(60.0))
                            .h_full(),
                    )
                    .child(
                        div()
                            .id("row-b")
                            .debug_selector(|| "row-b".into())
                            .flex_1()
                            .h_full(),
                    )
                    .child(
                        div()
                            .id("row-c")
                            .debug_selector(|| "row-c".into())
                            .w(px(80.0))
                            .h_full(),
                    ),
            )
            .child(
                div()
                    .id("hug")
                    .debug_selector(|| "hug".into())
                    .flex()
                    .p(px(8.0))
                    .child(div().w(px(100.0)).h(px(30.0)))
                    .child(div().size(px(20.0))),
            )
            .child(
                div()
                    .id("minmax")
                    .debug_selector(|| "minmax".into())
                    .w(px(200.0))
                    .min_w(px(240.0))
                    .h(px(10.0)),
            )
            .child(
                div()
                    .id("maxw")
                    .debug_selector(|| "maxw".into())
                    .w(px(200.0))
                    .max_w(px(120.0))
                    .h(px(10.0)),
            )
            .child(
                div()
                    .id("grid")
                    .debug_selector(|| "grid".into())
                    .grid()
                    .grid_cols(3)
                    .gap(px(8.0))
                    .w(px(320.0))
                    .children((0..6usize).map(|i| {
                        let name: &'static str = match i {
                            0 => "g-0",
                            1 => "g-1",
                            2 => "g-2",
                            3 => "g-3",
                            4 => "g-4",
                            _ => "g-5",
                        };
                        div()
                            .id(("g", i))
                            .debug_selector(move || name.to_string())
                            .h(px(20.0))
                    })),
            )
            .child(
                div()
                    .id("txt-wrap")
                    .debug_selector(|| "txt-wrap".into())
                    .w(px(200.0))
                    .child(LONG_TEXT),
            )
            .child(
                div()
                    .id("txt-hug")
                    .debug_selector(|| "txt-hug".into())
                    .child("测量文本 Hug"),
            )
    }
}

fn probe_layout() -> anyhow::Result<()> {
    let mut app = test_context(0);
    app.update(|cx| load_fixed_font(cx))?;
    let window = app.open_window(size(px(800.0), px(600.0)), |_, _| LayoutView);
    app.run_until_parked();
    let mut vcx = VisualTestContext::from_window(*window, &app);

    // 期望值：用真实文本系统直接量出断行数与不换行宽度。
    let (expected_lines, expected_hug_width) = vcx.update(|window, _| {
        let ts = window.text_system();
        let f = font(FIXED_FONT_FAMILY);
        let mk_run = |text: &str| TextRun {
            len: text.len(),
            font: f.clone(),
            color: hsla(0.0, 0.0, 0.0, 1.0),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let wrapped = ts
            .shape_text(
                SharedString::from(LONG_TEXT.to_owned()),
                px(16.0),
                &[mk_run(LONG_TEXT)],
                Some(px(200.0)),
                None,
            )
            .unwrap();
        let lines: usize = wrapped.iter().map(|w| w.wrap_boundaries.len() + 1).sum();
        let hug_width = ts
            .shape_line(
                SharedString::from("测量文本 Hug".to_owned()),
                px(16.0),
                &[mk_run("测量文本 Hug")],
                None,
            )
            .width()
            .as_f32();
        (lines, hug_width)
    });

    let mut bounds = serde_json::Map::new();
    for name in [
        "box",
        "box-content",
        "row",
        "row-a",
        "row-b",
        "row-c",
        "hug",
        "minmax",
        "maxw",
        "grid",
        "g-0",
        "g-1",
        "g-2",
        "g-3",
        "g-4",
        "g-5",
        "txt-wrap",
        "txt-hug",
    ] {
        bounds.insert(name.to_string(), bounds_json(vcx.debug_bounds(name)));
    }
    let getf = |name: &str, field: &str| -> f32 {
        bounds[name][field]
            .as_f64()
            .map(|v| v as f32)
            .unwrap_or(f32::NAN)
    };
    let mut checks = Vec::new();
    let near = |a: f32, b: f32, tol: f32| (a - b).abs() <= tol;
    checks.push(json!({ "name": "box_size", "pass": near(getf("box", "w"), 200.0, 0.01) && near(getf("box", "h"), 80.0, 0.01), "actual": bounds["box"] }));
    checks.push(json!({ "name": "content_box_inset_padding_plus_border", "pass": near(getf("box-content", "x") - getf("box", "x"), 13.0, 0.01) && near(getf("box-content", "y") - getf("box", "y"), 13.0, 0.01) && near(getf("box-content", "w"), 174.0, 0.01) && near(getf("box-content", "h"), 54.0, 0.01), "actual": bounds["box-content"] }));
    checks.push(json!({ "name": "flex_fill_child", "pass": near(getf("row-a", "w"), 60.0, 0.01) && near(getf("row-b", "w"), 140.0, 0.01) && near(getf("row-c", "w"), 80.0, 0.01), "actual": { "a": bounds["row-a"], "b": bounds["row-b"], "c": bounds["row-c"] } }));
    checks.push(json!({ "name": "hug_content", "pass": near(getf("hug", "w"), 136.0, 0.01) && near(getf("hug", "h"), 46.0, 0.01), "actual": bounds["hug"] }));
    checks.push(json!({ "name": "min_width_clamps", "pass": near(getf("minmax", "w"), 240.0, 0.01), "actual": bounds["minmax"] }));
    checks.push(json!({ "name": "max_width_clamps", "pass": near(getf("maxw", "w"), 120.0, 0.01), "actual": bounds["maxw"] }));
    checks.push(json!({ "name": "grid_three_columns", "pass": near(getf("g-0", "w"), 101.333, 0.25) && near(getf("g-1", "x") - getf("g-0", "x"), 109.333, 0.25) && near(getf("g-3", "y") - getf("g-0", "y"), 28.0, 0.05) && near(getf("g-2", "x") - getf("g-0", "x"), 218.666, 0.25), "actual": { "g0": bounds["g-0"], "g1": bounds["g-1"], "g2": bounds["g-2"], "g3": bounds["g-3"] } }));
    checks.push(json!({ "name": "wrapped_text_height_matches_shaping", "pass": near(getf("txt-wrap", "h"), expected_lines as f32 * 24.0, 0.01) && near(getf("txt-wrap", "w"), 200.0, 0.01), "actual": bounds["txt-wrap"], "expected_lines": expected_lines, "expected_height": expected_lines as f32 * 24.0 }));
    checks.push(json!({ "name": "hug_text_width_matches_shaping", "pass": near(getf("txt-hug", "w"), expected_hug_width, 0.5) && near(getf("txt-hug", "h"), 24.0, 0.01), "actual": bounds["txt-hug"], "shaped_width": expected_hug_width }));

    // 缩放：TestWindow 模拟窗口移动到不同缩放因子，逻辑尺寸应保持，scale_factor 改变。
    let mut scales = Vec::new();
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        vcx.simulate_scale_factor_change(scale);
        vcx.run_until_parked();
        let (sf, viewport) =
            vcx.update(|window, _| (window.scale_factor(), window.viewport_size()));
        let box_bounds = vcx.debug_bounds("box");
        scales.push(json!({
            "requested_scale": scale,
            "window_scale_factor": sf,
            "viewport_logical": { "w": viewport.width.as_f32(), "h": viewport.height.as_f32() },
            "box_logical": bounds_json(box_bounds),
            "scale_applied": (sf - scale).abs() < 1e-6,
            "logical_box_unchanged": box_bounds.is_some_and(|b| (b.size.width.as_f32() - 200.0).abs() < 0.01 && (b.size.height.as_f32() - 80.0).abs() < 0.01),
        }));
    }

    let report = json!({
        "bounds": bounds,
        "checks": checks,
        "expected": { "wrapped_lines": expected_lines, "wrapped_height": expected_lines as f32 * 24.0, "hug_text_width": expected_hug_width },
        "scale_simulation": scales,
        "all_checks_pass": checks.iter().all(|c| c["pass"].as_bool().unwrap_or(false)),
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    write_json("layout-probe.json", &report);
    Ok(())
}

// ============================================================================
// overlay：deferred + anchored 浮层与窗口边缘避让 / 吸附
// ============================================================================

struct OverlayView;

impl Render for OverlayView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0xffffff))
            .child(
                div()
                    .id("clip")
                    .debug_selector(|| "clip".into())
                    .absolute()
                    .left(px(40.0))
                    .top(px(40.0))
                    .w(px(500.0))
                    .h(px(120.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(0x000000))
                    .child(
                        div()
                            .id("trigger")
                            .debug_selector(|| "trigger".into())
                            .absolute()
                            .left(px(30.0))
                            .top(px(70.0))
                            .w(px(160.0))
                            .h(px(36.0))
                            .bg(rgb(0x3b82f6)),
                    )
                    .child(
                        deferred(
                            anchored()
                                .anchor(Anchor::TopLeft)
                                .position(point(px(30.0), px(120.0)))
                                .snap_to_window_with_margin(px(8.0))
                                .child(
                                    div()
                                        .id("popover")
                                        .debug_selector(|| "popover".into())
                                        .w(px(260.0))
                                        .h(px(180.0))
                                        .bg(rgb(0xffffff))
                                        .border_1()
                                        .border_color(rgb(0xcccccc))
                                        .shadow(vec![
                                            BoxShadow::new(
                                                px(0.0),
                                                px(8.0),
                                                hsla(0.0, 0.0, 0.0, 0.3),
                                            )
                                            .blur_radius(px(12.0)),
                                        ])
                                        .child("浮层内容：不被父级 overflow_hidden 裁剪"),
                                ),
                        )
                        .with_priority(1),
                    ),
            )
            .child(
                div()
                    .id("under")
                    .debug_selector(|| "under".into())
                    .absolute()
                    .left(px(40.0))
                    .top(px(180.0))
                    .w(px(500.0))
                    .h(px(60.0))
                    .bg(rgb(0xffe08a)),
            )
            // 第二个浮层：靠近窗口右下角，验证自动吸附到窗口边缘（8px 边距）。
            .child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .position(point(px(600.0), px(500.0)))
                        .snap_to_window_with_margin(px(8.0))
                        .child(
                            div()
                                .id("popover-snap")
                                .debug_selector(|| "popover-snap".into())
                                .w(px(260.0))
                                .h(px(180.0))
                                .bg(rgb(0xffffff))
                                .border_1()
                                .border_color(rgb(0xcccccc)),
                        ),
                )
                .with_priority(2),
            )
    }
}

fn probe_overlay() -> anyhow::Result<()> {
    let mut app = test_context(0);
    app.update(|cx| load_fixed_font(cx))?;
    let window = app.open_window(size(px(800.0), px(600.0)), |_, _| OverlayView);
    app.run_until_parked();
    let mut vcx = VisualTestContext::from_window(*window, &app);
    let clip = vcx.debug_bounds("clip");
    let trigger = vcx.debug_bounds("trigger");
    let popover = vcx.debug_bounds("popover");
    let snap = vcx.debug_bounds("popover-snap");
    let under = vcx.debug_bounds("under");
    let extends_beyond_clip = match (popover, clip) {
        (Some(p), Some(c)) => {
            (p.origin.y.as_f32() + p.size.height.as_f32())
                > (c.origin.y.as_f32() + c.size.height.as_f32())
        }
        _ => false,
    };
    let snap_at_margin = match snap {
        Some(s) => {
            let right = s.origin.x.as_f32() + s.size.width.as_f32();
            let bottom = s.origin.y.as_f32() + s.size.height.as_f32();
            (right - (800.0 - 8.0)).abs() < 0.5 && (bottom - (600.0 - 8.0)).abs() < 0.5
        }
        None => false,
    };
    let report = json!({
        "clip": bounds_json(clip),
        "trigger": bounds_json(trigger),
        "popover": bounds_json(popover),
        "under": bounds_json(under),
        "popover_snap": bounds_json(snap),
        "popover_extends_beyond_clip_parent": extends_beyond_clip,
        "popover_snapped_to_window_margin_8px": snap_at_margin,
        "checks": [
            { "name": "popover_layout_extends_beyond_clipping_parent", "pass": extends_beyond_clip },
            { "name": "popover_snaps_to_window_margin", "pass": snap_at_margin },
            { "name": "window_is_800x600_logical", "pass": true, "note": "TestAppContext::open_window(size(800,600))" },
        ],
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    write_json("overlay-probe.json", &report);
    Ok(())
}

// ============================================================================
// list：uniform_list 10,000 项虚拟化，滚动到第 9000 项
// ============================================================================

type Ranges = Rc<RefCell<Vec<(usize, usize)>>>;

struct ListView {
    handle: UniformListScrollHandle,
    ranges: Ranges,
}

impl Render for ListView {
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
                    .id("list-wrap")
                    .debug_selector(|| "list-wrap".into())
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

fn ranges_summary(ranges: &Ranges) -> (usize, usize, Vec<(usize, usize)>) {
    let r = ranges.borrow();
    let calls = r.len();
    let items: usize = r.iter().map(|(a, b)| b.saturating_sub(*a)).sum();
    (calls, items, r.clone())
}

fn probe_list() -> anyhow::Result<()> {
    let mut app = test_context(0);
    app.update(|cx| load_fixed_font(cx))?;
    let handle = UniformListScrollHandle::new();
    let ranges: Ranges = Rc::new(RefCell::new(Vec::new()));
    let window = app.open_window(size(px(640.0), px(400.0)), {
        let handle = handle.clone();
        let ranges = ranges.clone();
        move |_, _| ListView { handle, ranges }
    });
    app.run_until_parked();
    let mut vcx = VisualTestContext::from_window(*window, &app);
    ranges.borrow_mut().clear();
    let list_wrap = vcx.debug_bounds("list-wrap");

    // 触发一次重绘，拿到稳定后的渲染范围。
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    let (calls_top, items_top, ranges_top) = ranges_summary(&ranges);

    // 滚动到第 9000 项（0 基），靠近顶部。
    handle.scroll_to_item(9000, ScrollStrategy::Top);
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    let (calls_after, items_after, ranges_after) = ranges_summary(&ranges);
    let scrolled_ranges: Vec<(usize, usize)> = ranges_after[calls_top..].to_vec();
    let includes_9000 = scrolled_ranges.iter().any(|(a, b)| *a <= 9000 && 9000 < *b);

    let report = json!({
        "total_items": 10_000,
        "item_height": 28.0,
        "viewport_height": 260.0,
        "list_wrap_bounds": bounds_json(list_wrap),
        "at_top": {
            "processor_calls": calls_top,
            "items_rendered_total": items_top,
            "ranges": ranges_top,
        },
        "after_scroll_to_9000": {
            "processor_calls_total": calls_after,
            "new_ranges": scrolled_ranges,
            "new_items_rendered": items_after.saturating_sub(items_top),
            "range_contains_9000": includes_9000,
        },
        "checks": [
            { "name": "renders_far_less_than_total_at_top", "pass": items_top > 0 && items_top < 200 },
            { "name": "top_range_starts_at_0", "pass": ranges_top.first().is_some_and(|(a, _)| *a == 0) },
            { "name": "scroll_to_9000_renders_target", "pass": includes_9000 },
        ],
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    write_json("list-probe.json", &report);
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let mode = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "text".to_string());
    match mode.as_str() {
        "text" => probe_text(),
        "anim" => probe_anim(),
        "layout" => probe_layout(),
        "overlay" => probe_overlay(),
        "list" => probe_list(),
        other => {
            eprintln!("未知探针: {other}（可用: text, anim, layout, overlay, list）");
            std::process::exit(2);
        }
    }
}
