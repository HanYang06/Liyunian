//! Fill 主轴分配单测：夹取后余量重分配与最小溢出。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn fill_allocation_redistributes_after_clamping() {
    let free = |weight, min, max| FillRequest { weight, min, max };
    let allocation = allocate_fill(
        90.0,
        &[free(1, 0.0, f64::INFINITY), free(2, 0.0, f64::INFINITY)],
    );
    assert!(approx(allocation.sizes[0], 30.0));
    assert!(approx(allocation.sizes[1], 60.0));
    assert!(approx(allocation.overflow, 0.0));
    // 第一项碰到 max=20：余量重分给第二项。
    let allocation = allocate_fill(90.0, &[free(1, 0.0, 20.0), free(2, 0.0, f64::INFINITY)]);
    assert!(approx(allocation.sizes[0], 20.0));
    assert!(approx(allocation.sizes[1], 70.0));
    // 第一项碰到 min=40：余量重分给第二项。
    let allocation = allocate_fill(
        90.0,
        &[free(1, 40.0, f64::INFINITY), free(2, 0.0, f64::INFINITY)],
    );
    assert!(approx(allocation.sizes[0], 40.0));
    assert!(approx(allocation.sizes[1], 50.0));
    // 全部被 max 夹住时不产生溢出，剩余空间留白。
    let allocation = allocate_fill(100.0, &[free(1, 0.0, 10.0), free(1, 0.0, 10.0)]);
    assert!(approx(allocation.sizes[0], 10.0));
    assert!(approx(allocation.sizes[1], 10.0));
    assert!(approx(allocation.overflow, 0.0));
    // 权重 0 归一为 1。
    let allocation = allocate_fill(
        10.0,
        &[free(0, 0.0, f64::INFINITY), free(1, 0.0, f64::INFINITY)],
    );
    assert!(approx(allocation.sizes[0], 5.0));
    assert!(approx(allocation.sizes[1], 5.0));
}

#[test]
fn fill_allocation_reports_minimum_overflow() {
    let allocation = allocate_fill(
        90.0,
        &[
            FillRequest {
                weight: 1,
                min: 50.0,
                max: f64::INFINITY,
            },
            FillRequest {
                weight: 2,
                min: 50.0,
                max: f64::INFINITY,
            },
        ],
    );
    // 保留最小尺寸，不静默压扁；溢出量可检测。
    assert!(approx(allocation.sizes[0], 50.0));
    assert!(approx(allocation.sizes[1], 50.0));
    assert!(approx(allocation.overflow, 10.0));
    // 可用 0 时同样保留最小并报告全部溢出。
    let allocation = allocate_fill(
        0.0,
        &[FillRequest {
            weight: 1,
            min: 10.0,
            max: f64::INFINITY,
        }],
    );
    assert!(approx(allocation.sizes[0], 10.0));
    assert!(approx(allocation.overflow, 10.0));
}
