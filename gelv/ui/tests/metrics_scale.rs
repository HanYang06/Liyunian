#![allow(clippy::cast_precision_loss)]
//! 公开度量 API：`UiScale` 的合成、四档参考缩放与 DPI/缩放变化后的重算 helper。
//!
//! 这里只走公开 API；`metrics.rs` 的单元测试另覆盖取整、物理像素网格吸附、hairline 最小 1px
//! 与圆角物理像素夹取等 crate 内部实现，渲染侧的真实像素由 `tests/screenshots.rs` 验证。

use gelv_ui::UiScale;

/// 断言两个 f32 在容差内相等。
fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "期望 {expected}，实际 {actual}"
    );
}

#[test]
fn composition_covers_100_125_150_200_percent() {
    // 100% 显示上的四档应用缩放。
    for (app, expected) in [(1.0, 1.0), (1.25, 1.25), (1.5, 1.5), (2.0, 2.0)] {
        let scale = UiScale::from_app_scale(1.0, app).expect("合法组合");
        assert_close(scale.effective(), expected);
    }
    // 125% 显示的 runner 上，四档有效缩放对应的应用缩放是 0.8 / 1.0 / 1.2 / 1.6。
    for (app, expected) in [(0.8, 1.0), (1.0, 1.25), (1.2, 1.5), (1.6, 2.0)] {
        let scale = UiScale::from_app_scale(1.25, app).expect("合法组合");
        assert_close(scale.effective(), expected);
        assert_close(scale.app_scale(1.25), app);
    }
}

#[test]
fn recompute_preserves_app_scale_when_system_dpi_changes() {
    // 有效 1.5 = 系统 1.25 × 应用 1.2。
    let before = UiScale::from_app_scale(1.25, 1.2).expect("合法组合");
    assert_close(before.effective(), 1.5);
    // 系统 DPI 变为 1.5、应用缩放保持 1.2：新有效缩放 1.8。
    let moved = before
        .recompute(1.25, 1.5, None)
        .expect("系统 DPI 变化必须能重算");
    assert_close(moved.effective(), 1.8);
    assert_close(moved.app_scale(1.5), 1.2);
    // 系统 DPI 不变时保持原值。
    let unchanged = before
        .recompute(1.25, 1.25, None)
        .expect("系统 DPI 不变必须能重算");
    assert_close(unchanged.effective(), 1.5);
}

#[test]
fn recompute_applies_app_scale_override_and_both_axes() {
    let before = UiScale::from_app_scale(1.25, 1.2).expect("合法组合");
    // 系统 DPI 保持 1.25、应用缩放改为 2.0：有效缩放 2.5。
    let zoomed = before
        .recompute(1.25, 1.25, Some(2.0))
        .expect("应用缩放变化必须能重算");
    assert_close(zoomed.effective(), 2.5);
    assert_close(zoomed.app_scale(1.25), 2.0);
    // 系统 DPI 1.5、应用缩放 0.8：有效缩放 1.2。
    let both = before
        .recompute(1.25, 1.5, Some(0.8))
        .expect("两个轴同时变化必须能重算");
    assert_close(both.effective(), 1.2);
    assert_close(both.app_scale(1.5), 0.8);
}

#[test]
fn invalid_inputs_are_rejected_with_readable_messages() {
    assert!(UiScale::new(0.0).is_err());
    assert!(UiScale::new(-1.0).is_err());
    assert!(UiScale::new(f32::NAN).is_err());
    assert!(UiScale::new(f32::INFINITY).is_err());
    assert!(UiScale::from_app_scale(0.0, 1.0).is_err());
    assert!(UiScale::from_app_scale(1.0, f32::NAN).is_err());
    let before = UiScale::ONE;
    for bad in [0.0, -0.5, f32::NAN, f32::INFINITY] {
        let error = before
            .recompute(bad, 1.5, None)
            .expect_err("非法旧系统 DPI 必须报错");
        assert_ne!(error.message(), "");
        let error = before
            .recompute(1.0, bad, None)
            .expect_err("非法新系统 DPI 必须报错");
        assert_ne!(error.message(), "");
        let error = before
            .recompute(1.0, 1.5, Some(bad))
            .expect_err("非法应用缩放必须报错");
        assert_ne!(error.message(), "");
    }
}

#[test]
fn default_scale_is_one() {
    assert_close(UiScale::default().effective(), 1.0);
    assert_close(UiScale::ONE.effective(), 1.0);
}
