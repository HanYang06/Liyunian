//! ViewSession 真实窗口测试（纯 Box 根）：构造/主题与 UiScale/ManualClock 注入、脚本输入、
//! 后台线程 sender 投递、状态读回、多次脚本/捕获复用同一会话、ViewGeometry Box 路径几何与
//! 失败产物（actual/diff/geometry/semantics/report）。一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::unchecked_time_subtraction
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewSession};
use gelv_ui::{Box, Clock, Element, ManualClock, MessageSender, SizeRule, Theme, UiScale, tokens};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn pixel_rgb(image: &CapturedImage, x: u32, y: u32) -> [u8; 3] {
    let pixel = image.pixel(x, y).expect("像素坐标落在图像内");
    [pixel[0], pixel[1], pixel[2]]
}

#[derive(Clone, Default)]
struct State {
    count: u32,
    log: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
}

fn view(state: &State) -> Element<Msg> {
    let background = if state.count == 0 {
        tokens::BG_CANVAS
    } else {
        tokens::DANGER_DEFAULT
    };
    // 根盒铺满视口、padding 4dp、clip true；两个绝对定位子盒加一个嵌套子盒，路径为 /、/0、/0/0、/1。
    let scene = Box::new()
        .background(background)
        .padding(tokens::SPACE_2)
        .clip(true)
        .child(
            Box::new()
                .offset(tokens::SPACE_5, tokens::SPACE_5)
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .background(tokens::BG_SURFACE)
                .child(
                    Box::new()
                        .offset(tokens::SPACE_3, tokens::SPACE_3)
                        .width(SizeRule::fixed(tokens::SPACE_6))
                        .height(SizeRule::fixed(tokens::SPACE_6))
                        .background(tokens::BG_RAISED),
                ),
        )
        .child(
            Box::new()
                .offset(tokens::SPACE_10, tokens::SPACE_5)
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(tokens::BG_SUBTLE),
        );
    Element::from(scene)
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Inc => {
            state.count += 1;
            state.log.push(state.count);
        }
    }
}

#[test]
fn view_session_drives_runtime_window_scripts_capture_geometry_and_failures() {
    let light = theme();
    let canvas = rgb_of(&light, tokens::BG_CANVAS);
    let danger = rgb_of(&light, tokens::DANGER_DEFAULT);
    let clock = Arc::new(ManualClock::new());
    let ui_scale = UiScale::new(1.25).expect("有效缩放 1.25");
    let mut session = ViewSession::new(
        light.clone(),
        ui_scale,
        ReducedMotion::Full,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    assert_eq!(session.state().count, 0);
    assert!(session.event_log().is_empty());

    let initial = session.capture().expect("初始捕获");
    assert_eq!(initial.geometry.profile(), "light");
    assert!((initial.geometry.ui_scale() - 1.25).abs() < 1e-6);
    assert!(initial.geometry.system_scale() > 0.0);
    // Box 根的最小语义树：只有 Window 语义根。
    let semantics = initial.semantics.as_ref().expect("Box 根应有最小语义树");
    assert_eq!(
        semantics
            .nodes()
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        vec!["window"]
    );
    assert_eq!(
        initial.geometry.image_size(),
        (initial.image.width(), initial.image.height())
    );
    assert!(initial.image.width() > 0 && initial.image.height() > 0);
    // viewport dp = 窗口逻辑视口（1280x800） * 有效缩放 / 系统缩放。
    let system_scale = f64::from(initial.geometry.system_scale());
    let expected_dp_width = 1280.0 * 1.25 / system_scale;
    let expected_dp_height = 800.0 * 1.25 / system_scale;
    let viewport = initial.geometry.viewport_logical();
    assert!((viewport.width - expected_dp_width).abs() < 1e-6);
    assert!((viewport.height - expected_dp_height).abs() < 1e-6);
    assert!(initial.geometry.overlays().is_empty(), "浮层区域暂空");

    // Box 根/子 Box 路径几何：/、/0、/0/0、/1。
    let nodes = initial.geometry.nodes();
    assert_eq!(nodes.len(), 4, "根 + 两个子盒 + 一个嵌套子盒");
    assert_eq!(nodes[0].path, "/");
    assert_eq!(nodes[1].path, "/0");
    assert_eq!(nodes[2].path, "/0/0");
    assert_eq!(nodes[3].path, "/1");
    let root = initial.geometry.node("/").expect("根几何");
    let root_box = root.border_box;
    assert!((root_box.origin.x).abs() < 1e-6 && (root_box.origin.y).abs() < 1e-6);
    assert!((root_box.size.width - expected_dp_width).abs() < 1e-6);
    assert!((root_box.size.height - expected_dp_height).abs() < 1e-6);
    // padding 4dp：border box = padding box，content box 内缩 4dp。
    assert!((root.padding_box.origin.x).abs() < 1e-6);
    assert!((root.content_box.origin.x - 4.0).abs() < 1e-6);
    assert!((root.content_box.origin.y - 4.0).abs() < 1e-6);
    assert_eq!(
        root.clip_rect,
        Some(root.padding_box),
        "clip 矩形是 padding box"
    );
    assert_eq!(
        root.effective_clip,
        Some(root.padding_box),
        "根自身有效裁剪是 padding box"
    );
    assert!(!root.has_baseline, "Box 无内容基线");
    assert!(
        (root.baseline - root_box.size.height).abs() < 1e-6,
        "回退到 border box 底边"
    );
    // 子盒 /0：content 原点(4,4) + offset(16,16) = (20,20)，64x64。
    let child0 = initial.geometry.node("/0").expect("子盒 /0");
    assert_eq!(child0.kind, gelv_ui::testing::ViewNodeKind::Box);
    assert!((child0.border_box.origin.x - 20.0).abs() < 1e-6);
    assert!((child0.border_box.origin.y - 20.0).abs() < 1e-6);
    assert!((child0.border_box.size.width - 64.0).abs() < 1e-6);
    assert!((child0.border_box.size.height - 64.0).abs() < 1e-6);
    assert_eq!(child0.clip_rect, None);
    assert_eq!(
        child0.effective_clip,
        Some(root.padding_box),
        "子项继承父有效裁剪"
    );
    assert!((child0.baseline - 84.0).abs() < 1e-6);
    // 嵌套 /0/0：child0 content 原点(20,20) + offset(8,8) = (28,28)，24x24。
    let nested = initial.geometry.node("/0/0").expect("嵌套子盒 /0/0");
    assert!((nested.border_box.origin.x - 28.0).abs() < 1e-6);
    assert!((nested.border_box.origin.y - 28.0).abs() < 1e-6);
    assert!((nested.border_box.size.width - 24.0).abs() < 1e-6);
    assert!((nested.border_box.size.height - 24.0).abs() < 1e-6);
    // /1：content 原点(4,4) + offset(96,16) = (100,20)，32x32。
    let child1 = initial.geometry.node("/1").expect("子盒 /1");
    assert!((child1.border_box.origin.x - 100.0).abs() < 1e-6);
    assert!((child1.border_box.origin.y - 20.0).abs() < 1e-6);
    assert!((child1.border_box.size.width - 32.0).abs() < 1e-6);
    // 像素探针：根背景画布色（取远离子盒的物理像素）。
    assert_eq!(
        pixel_rgb(&initial.image, 600, 500),
        canvas,
        "初始根背景画布色"
    );
    let json = initial.geometry.to_json();
    assert_eq!(json["nodes"].as_array().map(Vec::len), Some(4));
    assert!(
        initial
            .geometry
            .to_json_string()
            .contains("\"path\": \"/0/0\"")
    );

    // 同一个会话内再次捕获：同一窗口/同一运行时，几何与图像稳定。
    let again = session.capture().expect("第二次捕获复用同一会话");
    assert_eq!(again.geometry, initial.geometry);
    assert_eq!(
        testing::diff_images(&initial.image, &again.image).diff_pixels,
        0
    );

    // 后台线程经 sender 投递消息；下一次 capture 前生效（update→重建→绘制→截图）。
    let sender = session.sender();
    std::thread::spawn(move || sender.send(Msg::Inc))
        .join()
        .expect("后台投递线程正常结束");
    let after = session.capture().expect("消息后捕获");
    assert_eq!(session.state().count, 1, "状态克隆快照随命令更新");
    assert_eq!(session.state().log, vec![1]);
    assert_eq!(
        pixel_rgb(&after.image, 600, 500),
        danger,
        "消息后根背景变危险色"
    );
    assert!(testing::diff_images(&initial.image, &after.image).diff_pixels > 0);
    assert_eq!(
        after.geometry.node("/").expect("根").border_box,
        root_box,
        "状态变化不改变几何"
    );

    // 脚本：真实按键/点击/滚轮 + 新增指针移动/悬停/按下/释放 + IME no-op。
    let script = testing::InputScript::new()
        .key("tab")
        .click(30.0, 30.0)
        .move_to(40.0, 40.0)
        .hover(50.0, 50.0)
        .pointer_down(60.0, 60.0)
        .pointer_up(60.0, 60.0)
        .scroll(30.0, 30.0, -12.0)
        .ime_set_composition("ni")
        .ime_commit("你")
        .ime_cancel();
    let report = session.run_script(&script).expect("输入脚本应成功");
    assert_eq!(report.steps.len(), 10);
    let descriptions: Vec<&str> = report
        .steps
        .iter()
        .map(|step| step.description.as_str())
        .collect();
    assert_eq!(
        descriptions,
        vec![
            "key:tab",
            "click@30.0,30.0",
            "move_to@40.0,40.0",
            "hover@50.0,50.0",
            "pointer_down@60.0,60.0",
            "pointer_up@60.0,60.0",
            "scroll@30.0,30.0:-12.0",
            "ime_set_composition:ni",
            "ime_commit:你",
            "ime_cancel",
        ]
    );
    assert!(report.steps[1].handled, "点击被分发");
    assert!(report.steps[2].handled, "move_to 被分发");
    assert!(report.steps[3].handled, "hover 被分发");
    assert!(
        report.steps[4].handled && report.steps[5].handled,
        "按下/释放被分发"
    );
    for index in [7, 8, 9] {
        assert!(
            !report.steps[index].handled,
            "IME 步骤在无消费者时是显式 no-op"
        );
    }
    assert!(report.frames >= 1);
    for step in &report.steps {
        assert!(step.frames_after >= step.frames_before);
    }
    // 输入路径不改变应用状态；状态与图像保持（无交互目标）。
    assert_eq!(session.state().count, 1);
    let after_script = session.capture().expect("脚本后捕获");
    assert_eq!(
        testing::diff_images(&after.image, &after_script.image).diff_pixels,
        0
    );
    assert!(
        session
            .event_log()
            .iter()
            .any(|line| line.contains("ime_commit:你")),
        "会话日志记录脚本步骤"
    );

    // 推进注入 ManualClock：调用方共享的时钟前进；状态不变；再次捕获仍工作。
    let before_now = clock.now();
    session
        .advance_clock(Duration::from_millis(250))
        .expect("推进时钟");
    assert_eq!(clock.now() - before_now, Duration::from_millis(250));
    assert_eq!(session.state().count, 1);
    assert!(
        session
            .event_log()
            .iter()
            .any(|line| line == "advance_clock:250ms"),
        "会话日志记录时钟推进"
    );
    let _ = session.capture().expect("时钟推进后的捕获");

    // 失败产物：与错误期望图比较，diff 非零时写 actual/diff/geometry/semantics/report。
    let failure_dir = repo_root().join("target/gelv-ui-failures/view-session-test");
    let _ = std::fs::remove_dir_all(&failure_dir);
    let wrong = CapturedImage::from_rgba(
        initial.image.width(),
        initial.image.height(),
        vec![0u8; (initial.image.width() as usize) * (initial.image.height() as usize) * 4],
    );
    let diff = after
        .write_failure_artifacts(&failure_dir, &wrong, session.event_log())
        .expect("失败产物写盘");
    assert!(!diff.same_size || diff.diff_pixels > 0);
    assert!(diff.diff_pixels > 0);
    for file in [
        "actual.png",
        "diff.png",
        "geometry.json",
        "semantics.json",
        "report.txt",
    ] {
        assert!(failure_dir.join(file).is_file(), "缺少失败产物 {file}");
    }
    let geometry_json =
        std::fs::read_to_string(failure_dir.join("geometry.json")).expect("geometry.json");
    assert!(geometry_json.contains("\"/0/0\""));
    let semantics_json =
        std::fs::read_to_string(failure_dir.join("semantics.json")).expect("semantics.json");
    assert!(
        semantics_json.contains("\"schema\": \"gelv-ui.semantics.v1\""),
        "失败产物写入语义快照 JSON：{semantics_json}"
    );
    let report_text = std::fs::read_to_string(failure_dir.join("report.txt")).expect("report.txt");
    assert!(report_text.contains("diff_pixels:"));
    assert!(report_text.contains("semantics: present"));
    assert!(report_text.contains("ime_commit:你"));
}
