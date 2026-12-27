#![allow(clippy::float_cmp, clippy::too_many_lines, clippy::doc_markdown)]
//! 10,000 / 100,000 项虚拟列表压力测试（纯 CPU，无 GPU）：每帧实现区间只与可见 + overscan 成正比
//! （O(log n) 前缀定位），滚动帧不做 O(n) 全量测量/求和；以操作计数上界与宽松的墙钟上界防止回退。

use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_token::{Length, Token};
use gelv_ui::geometry::{Point, Size};
use gelv_ui::scroll::ScrollRequestStatus;
use gelv_ui::testing;
use gelv_ui::{ScrollAlign, Theme, VirtualItemHeight, VirtualListState, tokens};

/// 真实仓库主题（themes/ 四 profile 之一）。
fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("真实主题可准备")
}

/// 浮点近似断言。
fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

/// 把长度 token 解析为主题里的 dp 值。
fn dp(theme: &Theme, token: Token<Length>) -> f64 {
    theme.snapshot().get(token).dp()
}

/// 压力测试的帧预算：我们的每帧工作约为 O(log n + 可见 + overscan)，应在毫秒级完成；
/// 这里给 10 秒的宽松墙钟上界，明显低于每帧 O(n) 全量扫描所需的时间。
const FRAME_BUDGET: Duration = Duration::from_secs(10);

#[test]
fn ten_thousand_items_scroll_frames_stay_bounded() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list: VirtualListState<u32> = VirtualListState::new();
    list.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_4), &theme);
    // 10,000 项走带重复校验的 set_keys（验证路径本身可用；对重复 key 报错）。
    assert_eq!(list.set_keys((0..10_000).collect::<Vec<_>>()), Ok(()));
    list.set_overscan(4);
    // 视口 600dp / h(12dp) = 50 项可见；overscan 4 → 实现区间最多 50 + 8（+1 浮点边界项）。
    let viewport = Size::new(300.0, 50.0 * h);
    list.set_viewport(viewport);
    assert_eq!(list.item_count(), 10_000);
    approx(list.total_height(), 10_000.0 * h);
    let max = list.scroll_state().max_offset();
    assert_eq!(max, Point::new(0.0, 10_000.0 * h - 50.0 * h));
    let started = Instant::now();
    let frames = 5_000u32;
    for frame in 0..frames {
        let offset = f64::from(frame % 997) / 997.0 * max.y;
        list.scroll_state().scroll_to(Point::new(0.0, offset));
        let realized = list.realized();
        assert!(
            realized.range().len() <= 50 + 2 * 4 + 1,
            "实现区间应与可见+overscan 成正比，实际 {:?}",
            realized.range()
        );
        assert_eq!(realized.fixed().len(), 0);
        assert_eq!(realized.count(), realized.range().len());
        assert!(realized.range().end <= 10_000);
        // 可见区间也受视口高度约束（最多 51 项）。
        assert!(list.visible_range().len() <= 51);
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < FRAME_BUDGET,
        "5000 帧 / 10000 项耗时 {elapsed:?}（应只与可见+overscan 成正比）"
    );
    // 大列表上的按 index / 按 key 定位仍然正确。
    // 第 9990 项的 Start 目标被 max 夹到最底：偏移 9950h，可见 9950..10000。
    list.scroll_to_index(9_990, ScrollAlign::Start);
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 9_950.0 * h);
    assert_eq!(list.visible_range(), 9_950..10_000);
    assert_eq!(list.realized().range(), 9_946..10_000);
    list.scroll_to_key(5_000);
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 5_000.0 * h);
    assert_eq!(list.visible_range(), 5_000..5_050);
    assert!(list.realized().contains(5_000));
    assert_eq!(list.realized().range(), 4_996..5_054);
}

#[test]
fn hundred_thousand_items_scroll_frames_stay_bounded() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list: VirtualListState<u32> = VirtualListState::new();
    list.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_4), &theme);
    // 100,000 项：调用方保证 key 唯一，走不对 Eq-only 重复检查做 O(n²) 的 set_keys_unchecked。
    assert_eq!(
        list.set_keys_unchecked((0..100_000u32).collect::<Vec<_>>()),
        Ok(())
    );
    list.set_overscan(4);
    list.set_viewport(Size::new(300.0, 50.0 * h));
    assert_eq!(list.item_count(), 100_000);
    approx(list.total_height(), 100_000.0 * h);
    let max = list.scroll_state().max_offset();
    assert_eq!(max, Point::new(0.0, 100_000.0 * h - 50.0 * h));
    let started = Instant::now();
    let frames = 10_000u32;
    for frame in 0..frames {
        let offset = f64::from(frame % 9_973) / 9_973.0 * max.y;
        list.scroll_state().scroll_to(Point::new(0.0, offset));
        let realized = list.realized();
        assert!(
            realized.range().len() <= 50 + 2 * 4 + 1,
            "100k 列表的实现区间应与可见+overscan 成正比，实际 {:?}",
            realized.range()
        );
        assert!(realized.count() <= 50 + 2 * 4 + 1);
        assert_eq!(realized.fixed().len(), 0);
        assert!(realized.range().end <= 100_000);
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < FRAME_BUDGET,
        "10000 帧 / 100000 项耗时 {elapsed:?}（若每帧 O(n) 会显著超过预算）"
    );
    // 按 key 定位（一次线性查找）在 100k 项上仍可用：最后一项滚到底，实现区间截断且保持有界。
    list.scroll_to_key(99_999);
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 99_950.0 * h);
    assert_eq!(list.visible_range(), 99_950..100_000);
    assert_eq!(list.realized().range(), 99_946..100_000);
    // 按 index 定位到中部：实现区间仍只是可见 + overscan。
    list.scroll_to_index(50_000, ScrollAlign::Start);
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 50_000.0 * h);
    assert_eq!(list.visible_range(), 50_000..50_050);
    assert_eq!(list.realized().range(), 49_996..50_054);
    // 实测回填（可变高度路径）在 100k 项上保持 O(log n)：一次点更新与一次定位。
    list.set_item_height(VirtualItemHeight::estimated(tokens::SPACE_4), &theme);
    list.set_viewport(Size::new(300.0, 50.0 * h));
    list.scroll_state().scroll_to(Point::new(0.0, 50_000.0 * h));
    assert_eq!(list.report_item_height_at(50_001, 3.0 * h), Ok(()));
    assert_eq!(list.item_height_at(50_001), Some(3.0 * h));
    approx(list.total_height(), 100_002.0 * h);
}
