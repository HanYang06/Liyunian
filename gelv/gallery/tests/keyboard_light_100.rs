//! 陈列室真实窗口键盘/指针脚本（Light @ 100%，ReducedMotion::Reduced）：
//! 导航标签栏的 Tab 进入 / ←→ / Home / End，Tab 进入页面控件后的 Enter 激活，以及指针点击 ListRow 命中。
//! 一个测试二进制只启动一次 GPUI 应用（一个 `ViewSession`）。
//!
//! 焦点位置在分节切换的重建后由运行时恢复策略决定（可能回到导航标签栏）；因此进入页面的键盘驱动用
//! 有界循环「Tab + Enter 直到目标事件出现」——仍严格断言声明的焦点顺序（保存先于取消）与 Enter 激活结果。
#![allow(
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value
)]

#[path = "support/gallery_harness.rs"]
mod gallery_harness;

use gelv_gallery::scene::{GalleryScale, GalleryScene, SectionId};
use gelv_gallery::state::{AppState, Msg};
use gelv_theme::ThemeProfile;
use gelv_ui::testing::{self, InputScript, ViewSession};

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

/// 有界 Tab + Enter 循环：直到最近事件等于 `expected`（或达到上限）。返回是否达成。
fn tab_enter_until(
    session: &mut ViewSession<AppState, Msg>,
    expected: &str,
    max_steps: usize,
) -> bool {
    for _ in 0..max_steps {
        run(session, InputScript::new().key("tab"));
        run(session, InputScript::new().key("enter"));
        if session.state().events.last().map(String::as_str) == Some(expected) {
            return true;
        }
    }
    false
}

#[test]
fn keyboard_and_pointer_scripts_drive_gallery_navigation_and_controls() {
    let scene = GalleryScene::new(ThemeProfile::Light, GalleryScale::P100, SectionId::Overview);
    let mut session = gallery_harness::new_session(scene);
    let initial = session.capture().expect("初始捕获");
    assert_eq!(session.state().section, SectionId::Overview);
    assert!(session.state().events.is_empty(), "初始无事件");

    // ===== 导航标签栏（Tabs，横向 FollowFocus roving）：Tab 进入选中标签；End/Home/←/→ 切换并自动激活 =====
    run(&mut session, InputScript::new().key("tab"));
    assert!(
        session.state().events.is_empty(),
        "Tab 进入当前选中标签不发切换事件"
    );
    run(&mut session, InputScript::new().key("end"));
    assert_eq!(
        session.state().section,
        SectionId::Pending,
        "End 跳到最后一个启用标签（待补）"
    );
    let after_end = session.capture().expect("End 后捕获");
    assert!(
        testing::diff_images(&initial.image, &after_end.image).diff_pixels > 0,
        "切换到待补分节后画面应变化"
    );
    run(&mut session, InputScript::new().key("home"));
    assert_eq!(
        session.state().section,
        SectionId::Overview,
        "Home 回到首标签（概览）"
    );
    run(&mut session, InputScript::new().key("right"));
    assert_eq!(
        session.state().section,
        SectionId::Colors,
        "→ 切到下一个启用标签（颜色）"
    );
    run(&mut session, InputScript::new().key("left"));
    assert_eq!(
        session.state().section,
        SectionId::Overview,
        "← 回到上一个标签（概览）"
    );
    assert_eq!(
        session.state().events,
        vec![
            "切换到分节「待补」".to_owned(),
            "切换到分节「概览」".to_owned(),
            "切换到分节「颜色」".to_owned(),
            "切换到分节「概览」".to_owned(),
        ],
        "导航切换每次恰好一个 Show 事件"
    );

    // ===== Tab 进入页面控件 + Enter 激活（概览页按声明顺序：保存先于取消）=====
    assert!(
        tab_enter_until(&mut session, "按钮「保存」激活", 8),
        "Tab 应能进入页面首个可聚焦按钮（保存）并由 Enter 激活"
    );
    assert!(
        tab_enter_until(&mut session, "按钮「取消」激活", 8),
        "继续 Tab 应到达第二个按钮（取消）并由 Enter 激活"
    );

    // ===== 指针命中：概览页固定高 48dp 的 ListRow 宽行，点击行中心触发 on_press =====
    let capture = session.capture().expect("指针前捕获");
    let row = capture
        .geometry
        .nodes()
        .iter()
        .map(|node| node.border_box)
        .filter(|rect| (rect.size.height - 48.0).abs() < 0.01 && rect.size.width > 300.0)
        .min_by(|left, right| {
            left.origin
                .y
                .partial_cmp(&right.origin.y)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .expect("概览页应有固定高 48dp 的 ListRow 宽行");
    let x = row.origin.x + row.size.width * 0.5;
    let y = row.origin.y + row.size.height * 0.5;
    run(&mut session, InputScript::new().click(x, y));
    assert_eq!(
        session.state().events.last().map(String::as_str),
        Some("列表行 0 激活"),
        "指针点击 ListRow 中心命中并激活一次"
    );
    assert_eq!(session.state().row, 0, "ListRow 父层状态保持选中行 0");

    // 指针点击后的重建帧仍可捕获（状态/几何/语义快照齐全）。
    let after_click = session.capture().expect("点击后捕获");
    assert!(after_click.semantics.is_some(), "语义快照应存在");
    assert!(!after_click.geometry.nodes().is_empty(), "几何节点应存在");
}
