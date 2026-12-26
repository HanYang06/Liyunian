#![allow(clippy::doc_markdown)]
//! 统一输入脚本：真实探针窗口上的键盘 / 指针 / 滚轮派发、事件记录、延迟与帧节拍。
//!
//! 断言每一步都被根视图处理（探针动作或指针监听器记录事件），并核对事件日志里的键、坐标
//! 与滚动量换算回 dp 后与脚本一致。

use gelv_theme::ThemeProfile;
use gelv_ui::UiScale;
use gelv_ui::testing::{self, InputScript};

#[test]
fn input_script_dispatches_key_pointer_and_scroll_to_probe() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("主题必须能准备");
    let scale = UiScale::new(1.0).expect("缩放合法");
    let script = InputScript::new()
        .key("a")
        .click(24.0, 32.0)
        .scroll(48.0, 56.0, -40.0);
    let report = testing::run_input_script(theme, scale, &script).expect("输入探针会话必须成功");
    assert!(report.first_frame_ms > 0.0, "首帧耗时必须有读数");
    assert!(report.system_scale > 0.0);
    assert!(report.viewport_logical.width > 0.0 && report.viewport_logical.height > 0.0);
    assert_eq!(report.steps.len(), 3, "三步脚本应有三条结果");
    let joined = report.events.join("; ");
    assert!(
        report.events.iter().any(|event| event == "key:probe"),
        "按键未到达探针动作: {joined}"
    );
    assert!(
        report
            .events
            .iter()
            .any(|event| event == "mouse_down@24.0,32.0"),
        "缺少 mouse_down@24.0,32.0: {joined}"
    );
    assert!(
        report
            .events
            .iter()
            .any(|event| event == "mouse_up@24.0,32.0"),
        "缺少 mouse_up@24.0,32.0: {joined}"
    );
    assert!(
        report
            .events
            .iter()
            .any(|event| event == "scroll@48.0,56.0:-40.0"),
        "缺少 scroll@48.0,56.0:-40.0: {joined}"
    );
    for step in &report.steps {
        assert!(step.handled, "步骤未被处理: {step:?}");
        assert!(
            step.latency_ms > 0.0 && step.latency_ms < 2000.0,
            "延迟读数异常: {step:?}"
        );
    }
    assert_eq!(
        report.events.len(),
        4,
        "应恰好记录 key、down、up、scroll 四条事件: {joined}"
    );
    assert_eq!(
        report.frame_intervals_ms.len(),
        47,
        "连续刷新 48 帧应得到 47 个相邻间隔"
    );
    let average = report.frame_intervals_ms.iter().sum::<f64>() / 47.0;
    assert!(
        average > 5.0 && average < 105.0,
        "真实窗口帧节拍异常: {average:.2} ms"
    );
    println!(
        "输入脚本事件: {joined}; 帧节拍平均 {average:.2} ms；首帧 {:.1} ms",
        report.first_frame_ms
    );
}
