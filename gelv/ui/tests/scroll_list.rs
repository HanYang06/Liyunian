#![allow(clippy::float_cmp, clippy::too_many_lines, clippy::doc_markdown)]
//! 虚拟列表公开句柄集成测试：稳定 key 校验、固定/估计/实测高度、实现集合与回收、滚动锚定与贴底、
//! 按 key/index 定位与待修正请求、活动/选中/展开/固定按 key 保留、失效重测与语义集合输出。

use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_token::{Length, Token};
use gelv_ui::geometry::{Point, Size};
use gelv_ui::scroll::{FixedItemKind, ScrollError, ScrollRequestStatus, VirtualListSemantics};
use gelv_ui::semantics::Collection;
use gelv_ui::testing;
use gelv_ui::{
    ReducedMotion, ScrollAlign, StandardTransition, Theme, TransitionTokens, VirtualItemHeight,
    VirtualListState, tokens,
};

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

/// 配置高度、写入 keys、设 overscan 与视口的测试夹具。
fn list_with(
    theme: &Theme,
    height: VirtualItemHeight,
    keys: Vec<u32>,
    viewport: Size,
    overscan: usize,
) -> VirtualListState<u32> {
    let list: VirtualListState<u32> = VirtualListState::new();
    list.set_item_height(height, theme);
    assert_eq!(list.set_keys(keys), Ok(()));
    list.set_overscan(overscan);
    list.set_viewport(viewport);
    list
}

#[test]
fn duplicate_and_missing_keys_are_reported_readably() {
    let list: VirtualListState<u32> = VirtualListState::new();
    assert_eq!(list.set_keys([1, 2, 3]), Ok(()));
    // 重复 key：可读错误带两个冲突索引；失败时状态不变。
    let error = list.set_keys([1, 2, 3, 2]).unwrap_err();
    assert_eq!(
        error,
        ScrollError::DuplicateKey {
            first: 1,
            second: 3
        }
    );
    assert_eq!(
        error.to_string(),
        "VirtualList key 重复：index 1 与 index 3"
    );
    assert_eq!(list.item_count(), 3);
    assert_eq!(list.key_at(2), Some(3));
    // 调用方保证唯一的大列表路径不做重复检查（直接替换）。
    assert_eq!(list.set_keys_unchecked([4, 5, 4]), Ok(()));
    assert_eq!(list.item_count(), 3);
    assert_eq!(list.key_at(0), Some(4));
    assert_eq!(list.key_at(3), None);
    assert_eq!(list.index_of(&5), Some(1));
    assert_eq!(list.index_of(&99), None);
    // 未知 key / 越界索引：可读错误。
    assert_eq!(
        list.report_item_height(&99, 10.0),
        Err(ScrollError::UnknownKey)
    );
    assert_eq!(
        list.report_item_height_at(9, 10.0),
        Err(ScrollError::IndexOutOfRange { index: 9, count: 3 })
    );
    assert_eq!(
        ScrollError::UnknownKey.to_string(),
        "VirtualList 中不存在该 key"
    );
    assert_eq!(
        ScrollError::IndexOutOfRange { index: 9, count: 3 }.to_string(),
        "VirtualList index 9 越界（共 3 项）"
    );
    assert!(!list.reveal_active());
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Idle);
    // 目标 key 缺失 / index 越界：请求明确取消，不误滚到别的项。
    list.scroll_to_key(99);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::CancelledMissingKey
    );
    assert_eq!(list.offset(), Point::new(0.0, 0.0));
    list.scroll_to_index(5, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::CancelledOutOfRange
    );
    assert_eq!(list.offset(), Point::new(0.0, 0.0));
}

#[test]
fn fixed_height_realizes_visible_plus_overscan_and_recycles() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::fixed(tokens::SPACE_4),
        (0..100).collect(),
        Size::new(300.0, 5.0 * h),
        2,
    );
    assert_eq!(
        list.item_height(),
        VirtualItemHeight::fixed(tokens::SPACE_4)
    );
    assert_eq!(list.overscan(), 2);
    assert_eq!(list.item_count(), 100);
    assert_eq!(list.viewport(), Size::new(300.0, 5.0 * h));
    approx(list.total_height(), 100.0 * h);
    assert_eq!(list.item_height_at(99), Some(h));
    assert_eq!(list.item_top(10), Some(10.0 * h));
    assert_eq!(list.item_top(100), None);
    assert_eq!(list.item_height_at(100), None);
    assert_eq!(list.visible_range(), 0..5);
    // 实现集合 = 可见（0..5）+ 两侧 overscan（2）→ 0..7。
    let realized = list.realized();
    assert_eq!(realized.range(), 0..7);
    assert_eq!(realized.fixed().len(), 0);
    assert_eq!(realized.count(), 7);
    assert_eq!(realized.indices(), (0..7).collect::<Vec<_>>());
    assert!(realized.contains(6));
    assert!(!realized.contains(7));
    assert!(!realized.is_empty());
    // 滚到中部：只实现可见 + overscan，其余被回收。
    list.scroll_state().scroll_to(Point::new(0.0, 50.0 * h));
    assert_eq!(list.offset(), Point::new(0.0, 50.0 * h));
    assert_eq!(list.visible_range(), 50..55);
    let realized = list.realized();
    assert_eq!(realized.range(), 48..57);
    assert_eq!(realized.count(), 9);
    assert!(!realized.contains(0));
    assert!(!realized.contains(20));
    assert_eq!(list.anchor().map(|anchor| anchor.key), Some(50));
    // 到底：滚到 max，实现区间被项数截断。
    list.scroll_state().scroll_to(Point::new(0.0, 100.0 * h));
    assert_eq!(list.offset(), Point::new(0.0, 95.0 * h));
    assert_eq!(list.visible_range(), 95..100);
    assert_eq!(list.realized().range(), 93..100);
    assert_eq!(list.realized().count(), 7);
    // Fixed 模式忽略实测回填（不改变高度与总高度）。
    assert_eq!(list.report_item_height_at(0, 99.0), Ok(()));
    assert_eq!(list.item_height_at(0), Some(h));
    approx(list.total_height(), 100.0 * h);
}

#[test]
fn variable_height_measure_correction_keeps_anchor_stable() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::estimated(tokens::SPACE_4),
        (0..50).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    list.scroll_state().scroll_to(Point::new(0.0, 20.0 * h));
    assert_eq!(list.visible_range(), 20..30);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 20);
    approx(anchor.viewport_offset, 0.0);
    // 可见区域上方项实测为 3 倍高：偏移补偿 +2h，锚点项（20）的屏幕位置不变。
    assert_eq!(list.report_item_height_at(5, 3.0 * h), Ok(()));
    approx(list.offset().y, 22.0 * h);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 20);
    approx(anchor.viewport_offset, 0.0);
    assert_eq!(list.visible_range(), 20..30);
    approx(list.total_height(), 52.0 * h);
    // 下方项实测：不影响阅读位置。
    assert_eq!(list.report_item_height_at(40, 2.0 * h), Ok(()));
    approx(list.offset().y, 22.0 * h);
    approx(list.total_height(), 53.0 * h);
    // 同一高度重复回填：无变化。
    assert_eq!(list.report_item_height_at(5, 3.0 * h), Ok(()));
    approx(list.offset().y, 22.0 * h);
    approx(list.total_height(), 53.0 * h);
    // 非有限/负高度按 0（容错），仍保持锚定。
    assert_eq!(list.report_item_height_at(41, f64::NAN), Ok(()));
    assert_eq!(list.item_height_at(41), Some(0.0));
    approx(list.offset().y, 22.0 * h);
    assert_eq!(list.report_item_height(&2, -4.0), Ok(()));
    assert_eq!(list.item_height_at(2), Some(0.0));
    // 负高度按 0：上方项高度从 1h 变为 0，锚点 20 的屏幕位置保持 → 偏移再减 1h。
    approx(list.offset().y, 21.0 * h);
    approx(list.total_height(), 51.0 * h);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 20);
    approx(anchor.viewport_offset, 0.0);
}

#[test]
fn insertion_and_deletion_above_preserve_first_visible_item() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::fixed(tokens::SPACE_4),
        (0..100).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    list.scroll_state().scroll_to(Point::new(0.0, 50.0 * h));
    assert_eq!(list.visible_range(), 50..60);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 50);
    approx(anchor.viewport_offset, 0.0);
    // 在可见区域上方（顶部）插入 3 项：锚点项 50 后移 3 项，偏移 +3h，屏幕位置不变。
    let mut inserted: Vec<u32> = vec![1000, 1001, 1002];
    inserted.extend(0..100);
    assert_eq!(list.set_keys(inserted), Ok(()));
    assert_eq!(list.item_count(), 103);
    assert_eq!(list.index_of(&50), Some(53));
    approx(list.offset().y, 53.0 * h);
    assert_eq!(list.visible_range(), 53..63);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 50);
    approx(anchor.viewport_offset, 0.0);
    approx(list.total_height(), 103.0 * h);
    // 删除锚点项 50：改选旧锚点位置最近的存活项（同一索引处的 51），不跳到顶部。
    let current: Vec<u32> = (0..103)
        .map(|i| list.key_at(i).expect("索引有效"))
        .collect();
    let removed: Vec<u32> = current.into_iter().filter(|key| *key != 50).collect();
    assert_eq!(list.set_keys(removed), Ok(()));
    assert_eq!(list.item_count(), 102);
    assert_eq!(list.anchor().expect("有锚点").key, 51);
    approx(list.offset().y, 53.0 * h);
    assert_eq!(list.visible_range(), 53..63);
    assert_eq!(list.index_of(&51), Some(53));
    let anchor = list.anchor().expect("有锚点");
    approx(anchor.viewport_offset, 0.0);
    // 清空：没有锚点、偏移归 0、没有实现项。
    assert_eq!(list.set_keys(Vec::<u32>::new()), Ok(()));
    assert_eq!(list.item_count(), 0);
    assert!(list.anchor().is_none());
    assert_eq!(list.offset(), Point::new(0.0, 0.0));
    assert_eq!(list.visible_range(), 0..0);
    assert!(list.realized().is_empty());
    // 重新填充：从顶部开始（首次有内容不会被当成“贴底”）。
    assert_eq!(list.set_keys((0..20).collect::<Vec<_>>()), Ok(()));
    assert_eq!(list.offset(), Point::new(0.0, 0.0));
    assert_eq!(list.visible_range(), 0..10);
}

#[test]
fn stick_to_bottom_on_append_and_reading_up_is_not_pulled() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::fixed(tokens::SPACE_4),
        (0..20).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    // 初始在顶部（内容可滚动但不在底部）：追加不拉到底。
    assert_eq!(list.set_keys((0..22).collect::<Vec<_>>()), Ok(()));
    approx(list.offset().y, 0.0);
    assert_eq!(list.visible_range(), 0..10);
    // 用户滚到底：贴底。
    list.scroll_state().scroll_to_bottom();
    approx(list.offset().y, 12.0 * h);
    assert_eq!(list.visible_range(), 12..22);
    assert!(list.anchor().is_some());
    // 贴底追加 5 项：继续贴底。
    assert_eq!(list.set_keys((0..27).collect::<Vec<_>>()), Ok(()));
    approx(list.offset().y, 17.0 * h);
    assert_eq!(list.visible_range(), 17..27);
    assert_eq!(list.anchor().map(|anchor| anchor.key), Some(17));
    // 用户向上翻 3 项：离开底部。
    assert_eq!(
        list.scroll_state().scroll_by(Point::new(0.0, -3.0 * h)),
        Point::new(0.0, 0.0)
    );
    approx(list.offset().y, 14.0 * h);
    assert_eq!(list.visible_range(), 14..24);
    // 追加 3 项：阅读位置不动（不拉到底）。
    assert_eq!(list.set_keys((0..30).collect::<Vec<_>>()), Ok(()));
    approx(list.offset().y, 14.0 * h);
    assert_eq!(list.visible_range(), 14..24);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 14);
    approx(anchor.viewport_offset, 0.0);
    // 再滚到底后，内容高度增长（测量修正）同样保持贴底。
    let list2 = list_with(
        &theme,
        VirtualItemHeight::estimated(tokens::SPACE_4),
        (0..20).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    list2.scroll_state().scroll_to_bottom();
    approx(list2.offset().y, 10.0 * h);
    assert_eq!(list2.report_item_height_at(2, 2.0 * h), Ok(()));
    approx(list2.total_height(), 21.0 * h);
    approx(list2.offset().y, 11.0 * h);
}

#[test]
fn scroll_to_index_alignments_and_scroll_to_key() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::fixed(tokens::SPACE_4),
        (0..100).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    // 视口 10 项，max = 90h；第 50 项跨度 [50h, 51h)。
    list.scroll_to_index(50, ScrollAlign::Start);
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 50.0 * h);
    assert_eq!(list.visible_range(), 50..60);
    list.scroll_to_index(50, ScrollAlign::Center);
    approx(list.offset().y, 45.5 * h);
    list.scroll_to_index(50, ScrollAlign::End);
    approx(list.offset().y, 41.0 * h);
    // 已完全可见（41h..51h 窗口里的 50h..51h）：Nearest 不滚动。
    list.scroll_to_index(50, ScrollAlign::Nearest);
    approx(list.offset().y, 41.0 * h);
    // 从顶部 Nearest：滚到刚好露出底部（51h − 10h = 41h）。
    list.scroll_state().scroll_to_top();
    list.scroll_to_index(50, ScrollAlign::Nearest);
    approx(list.offset().y, 41.0 * h);
    assert_eq!(list.visible_range(), 41..51);
    // 从底部向上：第 10 项在上方，Nearest 滚到它的顶部（10h）。
    list.scroll_state().scroll_to_bottom();
    list.scroll_to_index(10, ScrollAlign::Nearest);
    approx(list.offset().y, 10.0 * h);
    assert_eq!(list.visible_range(), 10..20);
    // scroll_to_key 等价于 Nearest：第 70 项在下方 → 露出底部（71h − 10h = 61h）。
    list.scroll_to_key(70);
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 61.0 * h);
    assert_eq!(list.visible_range(), 61..71);
    // 已完全可见的 key：不再滚动。
    list.scroll_to_key(65);
    approx(list.offset().y, 61.0 * h);
    // 未知 key / 越界 index：明确取消，偏移不变。
    list.scroll_to_key(999);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::CancelledMissingKey
    );
    approx(list.offset().y, 61.0 * h);
    list.scroll_to_index(100, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::CancelledOutOfRange
    );
    approx(list.offset().y, 61.0 * h);
    // 边界对齐：首项居中夹到 0；末项 End / Center 夹到 max = 90h。
    list.scroll_to_index(0, ScrollAlign::Center);
    approx(list.offset().y, 0.0);
    list.scroll_to_index(99, ScrollAlign::End);
    approx(list.offset().y, 90.0 * h);
    list.scroll_to_index(99, ScrollAlign::Center);
    approx(list.offset().y, 90.0 * h);
    assert_eq!(list.visible_range(), 90..100);
}

#[test]
fn pending_scroll_request_corrects_once_and_cancels_on_delete_or_user_scroll() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::estimated(tokens::SPACE_4),
        (0..20).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    // 第 10 项尚未实测：先按估计落点（Start → 10h），进入待修正。
    list.scroll_to_index(10, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    approx(list.offset().y, 10.0 * h);
    assert_eq!(list.visible_range(), 10..20);
    // 其它项（上方）实测：待修正请求压过锚定，偏移不动。
    assert_eq!(list.report_item_height_at(3, 3.0 * h), Ok(()));
    approx(list.offset().y, 10.0 * h);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    // 目标项实测 5h：按真实高度修正一次（Start：top(10) = 10h + 2h = 12h），请求完成。
    assert_eq!(list.report_item_height_at(10, 5.0 * h), Ok(()));
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 12.0 * h);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 10);
    approx(anchor.viewport_offset, 0.0);
    // 重复回填与下方项实测：不再修正、阅读位置稳定。
    assert_eq!(list.report_item_height_at(10, 5.0 * h), Ok(()));
    approx(list.offset().y, 12.0 * h);
    assert_eq!(list.report_item_height_at(11, 2.0 * h), Ok(()));
    approx(list.offset().y, 12.0 * h);
    // 目标 key 被删除：请求取消，不误滚到别的项（偏移不变）。
    // 第 5 项顶部 = 5h + 上方第 3 项的 2h 额外高度 = 7h；Nearest 把它滚到顶部。
    list.scroll_to_key(5);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    approx(list.offset().y, 7.0 * h);
    let offset_before = list.offset();
    let without_five: Vec<u32> = (0..20).filter(|key| *key != 5).collect();
    assert_eq!(list.set_keys(without_five), Ok(()));
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::CancelledMissingKey
    );
    assert_eq!(list.offset(), offset_before);
    assert_eq!(list.anchor().map(|anchor| anchor.key), Some(6));
    // 用户滚动（写共享 ScrollState）取消待修正请求，并按新位置重取锚点。
    list.scroll_to_index(6, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    let before = list.offset().y;
    assert_eq!(
        list.scroll_state().scroll_by(Point::new(0.0, 2.0 * h)),
        Point::new(0.0, 0.0)
    );
    approx(list.offset().y, before + 2.0 * h);
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Cancelled);
    assert_eq!(list.anchor().map(|anchor| anchor.key), Some(9));
    // 新请求替换旧请求：新目标未实测时进入待修正，实测后完成。
    list.scroll_to_index(5, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    list.scroll_to_key(15);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    assert_eq!(list.report_item_height_at(14, 2.0 * h), Ok(()));
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 13.0 * h);
    // 取消未完成的请求。
    list.scroll_to_index(5, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    assert!(list.cancel_scroll_request());
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Cancelled);
    assert!(!list.cancel_scroll_request());
}

#[test]
fn realized_includes_active_and_pinned_fixed_items() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::fixed(tokens::SPACE_4),
        (0..100).collect(),
        Size::new(300.0, 5.0 * h),
        1,
    );
    assert_eq!(list.visible_range(), 0..5);
    assert_eq!(list.realized().range(), 0..6);
    assert_eq!(list.realized().fixed().len(), 0);
    // 活动项：不在可见区间时作为固定项保持实现。
    list.set_active_key(Some(80));
    assert_eq!(list.active_key(), Some(80));
    let realized = list.realized();
    assert_eq!(realized.range(), 0..6);
    assert_eq!(realized.fixed(), &[80]);
    assert!(realized.contains(80));
    assert_eq!(realized.count(), 7);
    assert_eq!(realized.indices(), vec![0, 1, 2, 3, 4, 5, 80]);
    // 显式固定项（焦点/IME/浮层锚点）：同一索引多类别只实现一次；已在区间内的不重复计入 fixed。
    assert!(list.pin_key(90, FixedItemKind::Focus));
    assert!(list.pin_key(90, FixedItemKind::Ime));
    assert!(list.pin_key(70, FixedItemKind::OverlayAnchor));
    assert!(list.pin_key(1, FixedItemKind::Focus));
    assert!(!list.pin_key(1234, FixedItemKind::Focus));
    assert!(list.is_pinned(&90));
    assert!(!list.is_pinned(&80));
    let realized = list.realized();
    assert_eq!(realized.range(), 0..6);
    assert_eq!(realized.fixed(), &[70, 80, 90]);
    assert_eq!(realized.count(), 9);
    // 已在区间内的固定项不再计入 fixed；取消它的 pin，避免滚动到远处后成为固定项。
    assert!(list.is_pinned(&1));
    assert!(list.unpin_key(&1, FixedItemKind::Focus));
    assert!(!list.is_pinned(&1));
    // 滚动到远处：活动项与固定项仍实现，其余回收。
    list.scroll_state().scroll_to(Point::new(0.0, 50.0 * h));
    assert_eq!(list.visible_range(), 50..55);
    assert_eq!(list.realized().range(), 49..56);
    assert_eq!(list.realized().fixed(), &[70, 80, 90]);
    assert!(!list.realized().contains(0));
    // 取消固定：只移除指定类别；全部移除后不再实现。
    assert!(list.unpin_key(&90, FixedItemKind::Focus));
    assert!(list.is_pinned(&90));
    assert!(!list.unpin_key(&90, FixedItemKind::Focus));
    assert!(list.unpin_key(&90, FixedItemKind::Ime));
    assert!(!list.is_pinned(&90));
    assert_eq!(list.realized().fixed(), &[70, 80]);
    // 活动项移到可见区间内：不再列为 fixed，但仍在 range 内被实现。
    list.scroll_to_index(80, ScrollAlign::Start);
    let realized = list.realized();
    assert_eq!(realized.range(), 79..86);
    assert_eq!(realized.fixed(), &[70]);
    assert!(realized.contains(80));
    // 清除活动项；设置不存在的活动 key 视为清除。
    list.set_active_key(None);
    assert_eq!(list.active_key(), None);
    assert_eq!(list.realized().fixed(), &[70]);
    list.set_active_key(Some(9999));
    assert_eq!(list.active_key(), None);
    // 固定项被删除：同步后清除。
    let without_seventy: Vec<u32> = (0..100).filter(|key| *key != 70).collect();
    assert_eq!(list.set_keys(without_seventy), Ok(()));
    assert!(!list.is_pinned(&70));
    assert_eq!(list.realized().fixed().len(), 0);
}

#[test]
fn selected_expanded_and_active_survive_reorder_and_missing_keys_drop() {
    let list: VirtualListState<u32> = VirtualListState::new();
    assert_eq!(list.set_keys([10, 20, 30, 40, 50]), Ok(()));
    list.set_selected_key(Some(30));
    list.set_expanded_keys([40, 20]);
    list.set_active_key(Some(40));
    assert!(list.pin_key(50, FixedItemKind::Focus));
    // 重排：按稳定 key 保留。
    assert_eq!(list.set_keys([40, 50, 10, 30, 20]), Ok(()));
    assert_eq!(list.selected_key(), Some(30));
    assert_eq!(list.active_key(), Some(40));
    assert_eq!(list.expanded_keys(), vec![40, 20]);
    assert!(list.is_expanded(&40));
    assert!(list.is_expanded(&20));
    assert!(!list.is_expanded(&10));
    assert!(list.is_pinned(&50));
    assert_eq!(list.index_of(&40), Some(0));
    assert_eq!(list.index_of(&50), Some(1));
    // 语义索引跟随 key 的新位置。
    let semantics = list.semantics();
    assert_eq!(semantics.total, 5);
    assert_eq!(semantics.active_index, Some(0));
    assert_eq!(semantics.selected_index, Some(3));
    // 删除 40、50：活动项清除；展开与固定里缺失的 key 被移除；选中 key 是父层受控值原样保留。
    assert_eq!(list.set_keys([10, 30, 20]), Ok(()));
    assert_eq!(list.active_key(), None);
    assert_eq!(list.expanded_keys(), vec![20]);
    assert!(!list.is_pinned(&50));
    assert_eq!(list.selected_key(), Some(30));
    let semantics = list.semantics();
    assert_eq!(semantics.total, 3);
    assert_eq!(semantics.active_index, None);
    assert_eq!(semantics.selected_index, Some(1));
    // 删除选中的 key：父层值保留，但语义索引为 None；总项数仍是逻辑总数。
    assert_eq!(list.set_keys([10, 20]), Ok(()));
    assert_eq!(list.selected_key(), Some(30));
    let semantics = list.semantics();
    assert_eq!(semantics.total, 2);
    assert_eq!(semantics.selected_index, None);
    // 设置缺失的活动 key：视为清除。
    list.set_active_key(Some(777));
    assert_eq!(list.active_key(), None);
    // 展开集合中的未知 key 被忽略。
    list.set_expanded_keys([10, 999, 10]);
    assert_eq!(list.expanded_keys(), vec![10]);
}

#[test]
fn invalidate_measured_heights_preserves_anchor_and_remeasures() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::estimated(tokens::SPACE_4),
        (0..60).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    list.set_active_key(Some(45));
    list.set_selected_key(Some(46));
    list.scroll_state().scroll_to(Point::new(0.0, 40.0 * h));
    assert_eq!(list.visible_range(), 40..50);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 40);
    approx(anchor.viewport_offset, 0.0);
    // 上方项实测 +2h → 偏移 +2h；下方项实测 +h → 不影响。
    assert_eq!(list.report_item_height_at(2, 3.0 * h), Ok(()));
    approx(list.offset().y, 42.0 * h);
    assert_eq!(list.report_item_height_at(55, 2.0 * h), Ok(()));
    approx(list.offset().y, 42.0 * h);
    approx(list.total_height(), 63.0 * h);
    // 失效重测：全部回到估计高度；锚点 40 的屏幕位置保持（偏移回到 40h）；焦点/选中保留。
    list.invalidate_measured_heights();
    assert_eq!(list.item_height_at(2), Some(h));
    assert_eq!(list.item_height_at(55), Some(h));
    approx(list.total_height(), 60.0 * h);
    approx(list.offset().y, 40.0 * h);
    let anchor = list.anchor().expect("有锚点");
    assert_eq!(anchor.key, 40);
    approx(anchor.viewport_offset, 0.0);
    assert_eq!(list.active_key(), Some(45));
    assert_eq!(list.selected_key(), Some(46));
    // 重测后再修正（上方 +2h → 42h）。
    assert_eq!(list.report_item_height_at(2, 3.0 * h), Ok(()));
    approx(list.offset().y, 42.0 * h);
    // Fixed 模式下失效是无操作。
    list.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_4), &theme);
    assert_eq!(list.item_height_at(2), Some(h));
    approx(list.total_height(), 60.0 * h);
    list.invalidate_measured_heights();
    assert_eq!(list.item_height_at(2), Some(h));
    approx(list.total_height(), 60.0 * h);
    // 再次切回 Estimated：之前的实测已在 Fixed 切换时清空 → 全部按估计。
    list.set_item_height(VirtualItemHeight::estimated(tokens::SPACE_4), &theme);
    approx(list.total_height(), 60.0 * h);
    assert_eq!(list.item_height_at(2), Some(h));
}

#[test]
fn semantics_reports_total_indexes_and_realized_for_the_semantics_layer() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::fixed(tokens::SPACE_4),
        (0..1000).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    list.scroll_state().scroll_to(Point::new(0.0, 50.0 * h));
    assert_eq!(list.visible_range(), 50..60);
    list.set_active_key(Some(50));
    list.set_selected_key(Some(52));
    let semantics: VirtualListSemantics = list.semantics();
    assert_eq!(semantics.total, 1000);
    assert_eq!(semantics.active_index, Some(50));
    assert_eq!(semantics.selected_index, Some(52));
    assert_eq!(semantics.realized.range(), 48..62);
    // 集合信息直接给 semantics 层的 Collection（总数 + 0 起索引；未实现项不丢计数）。
    assert_eq!(semantics.container(), Collection::container(1000));
    assert_eq!(semantics.container().total, 1000);
    assert_eq!(semantics.container().index, None);
    assert_eq!(semantics.item(52), Some(Collection::item(1000, 52)));
    assert_eq!(semantics.item(52).expect("有效索引").index, Some(52));
    assert_eq!(semantics.item(1000), None);
    assert_eq!(semantics.active(), Some(Collection::item(1000, 50)));
    assert_eq!(semantics.selected(), Some(Collection::item(1000, 52)));
    assert!(!semantics.realized.contains(999));
    assert!(semantics.realized.contains(48));
    assert!(semantics.realized.contains(61));
    assert!(!semantics.realized.contains(47));
    assert!(!semantics.realized.contains(62));
    // 选中 key 不在数据中：selected_index 为 None，total 不变。
    list.set_selected_key(Some(9999));
    let semantics = list.semantics();
    assert_eq!(semantics.selected_index, None);
    assert_eq!(semantics.total, 1000);
    assert_eq!(semantics.selected(), None);
    list.set_selected_key(None);
    assert_eq!(list.semantics().selected(), None);
}

#[test]
fn reveal_active_scrolls_minimally() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let list = list_with(
        &theme,
        VirtualItemHeight::fixed(tokens::SPACE_4),
        (0..100).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    assert!(!list.reveal_active());
    list.set_active_key(Some(50));
    assert!(list.reveal_active());
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    // 第 50 项 50h..51h：最小必要滚动到刚好露出底部（51h − 10h = 41h）。
    approx(list.offset().y, 41.0 * h);
    assert_eq!(list.visible_range(), 41..51);
    assert!(list.realized().contains(50));
    // 已完全可见（41h..51h 内的 45h..46h）：不滚动、不居中。
    list.set_active_key(Some(45));
    assert!(list.reveal_active());
    approx(list.offset().y, 41.0 * h);
    // 活动项在上方：滚到它的顶部。
    list.set_active_key(Some(10));
    assert!(list.reveal_active());
    approx(list.offset().y, 10.0 * h);
    assert_eq!(list.visible_range(), 10..20);
    assert!(list.realized().contains(10));
}

#[test]
fn item_height_configuration_switches_between_fixed_and_estimated() {
    let theme = theme();
    let h4 = dp(&theme, tokens::SPACE_4);
    let h5 = dp(&theme, tokens::SPACE_5);
    let list: VirtualListState<u32> = VirtualListState::new();
    // 默认配置是 Estimated(SPACE_10)，overscan 4；token 未解析前按 0 dp 处理。
    assert_eq!(
        list.item_height(),
        VirtualItemHeight::estimated(tokens::SPACE_10)
    );
    assert_eq!(list.viewport(), Size::new(0.0, 0.0));
    assert_eq!(list.overscan(), 4);
    list.set_overscan(2);
    assert_eq!(list.overscan(), 2);
    assert_eq!(list.set_keys((0..10).collect::<Vec<_>>()), Ok(()));
    approx(list.total_height(), 0.0);
    // 用主题配置 Fixed(SPACE_4)：解析为真实 dp。
    list.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_4), &theme);
    assert_eq!(
        list.item_height(),
        VirtualItemHeight::fixed(tokens::SPACE_4)
    );
    approx(list.total_height(), 10.0 * h4);
    assert_eq!(list.item_height_at(0), Some(h4));
    // Fixed 模式：实测回填被忽略。
    assert_eq!(list.report_item_height(&3, 99.0), Ok(()));
    assert_eq!(list.item_height_at(3), Some(h4));
    approx(list.total_height(), 10.0 * h4);
    // 切到 Estimated(SPACE_4)：没有实测 → 全部估计（同高）。
    list.set_item_height(VirtualItemHeight::estimated(tokens::SPACE_4), &theme);
    assert_eq!(
        list.item_height(),
        VirtualItemHeight::estimated(tokens::SPACE_4)
    );
    approx(list.total_height(), 10.0 * h4);
    // 实测第 0 项 h5：总高度 = 已测 + 未测估计。
    assert_eq!(list.report_item_height_at(0, h5), Ok(()));
    assert_eq!(list.item_height_at(0), Some(h5));
    approx(list.total_height(), h5 + 9.0 * h4);
    // 切到 Fixed(SPACE_5)：忽略并清空实测，所有项固定 h5。
    list.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_5), &theme);
    assert_eq!(list.item_height_at(0), Some(h5));
    approx(list.total_height(), 10.0 * h5);
    // 再切回 Estimated(SPACE_5)：实测已清空 → 全部估计 h5。
    list.set_item_height(VirtualItemHeight::estimated(tokens::SPACE_5), &theme);
    assert_eq!(list.item_height_at(0), Some(h5));
    approx(list.total_height(), 10.0 * h5);
    // 每项高度 h5 的真实值来自主题（与 token 一致）。
    approx(h5, theme.snapshot().get(tokens::SPACE_5).dp());
}

#[test]
fn external_animation_overrides_anchoring_until_complete() {
    let theme = theme();
    let h = dp(&theme, tokens::SPACE_4);
    let tokens = TransitionTokens::from_theme(&theme);
    let list = list_with(
        &theme,
        VirtualItemHeight::estimated(tokens::SPACE_4),
        (0..60).collect(),
        Size::new(300.0, 10.0 * h),
        2,
    );
    let full = tokens.duration(StandardTransition::ScrollTo.timing().duration());
    // 页面通过共享 ScrollState 发起带动画的程序化滚动（目标 30h，距离 360dp ≤ 480dp → 短于 full）。
    assert!(list.scroll_state().scroll_to_animated(
        Point::new(0.0, 30.0 * h),
        &tokens,
        ReducedMotion::Full,
        Duration::ZERO
    ));
    // 动画期间内容变化（上方项实测 3h）：不按锚定补偿（程序化滚动压过锚定）。
    assert_eq!(list.report_item_height_at(2, 3.0 * h), Ok(()));
    approx(list.offset().y, 0.0);
    assert!(list.anchor().is_none());
    // 推进到动画完成：偏移到达目标，下一次观察按最终位置重取锚点。
    let _ = list.scroll_state().advance(full);
    assert_eq!(list.offset(), Point::new(0.0, 30.0 * h));
    let anchor = list.anchor().expect("动画完成后有锚点");
    // 上方 extra 2h 使 top(k) = 12k + 2h（k > 2）：top(28) = 30h → 第一个可见项是第 28 项。
    assert_eq!(anchor.key, 28);
    approx(anchor.viewport_offset, 0.0);
    assert_eq!(list.visible_range(), 28..38);
}
