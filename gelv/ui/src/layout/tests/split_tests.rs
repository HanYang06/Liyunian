//! SplitPane 单测：几何与命中区、溢出诊断、拖动/键盘/复位消息与尺寸锚定。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 测试消息：用于 SplitPane 的 on_resize / on_reset 语义断言。
#[derive(Clone, Debug, PartialEq, Eq)]
enum SplitMsg {
    Resize,
    Reset,
}

#[test]
fn split_horizontal_and_vertical_geometry_and_divider_hit_area() {
    let theme = light_theme();
    // Horizontal：视口 320x100，HALF，divider 1dp → usable 319，两窗格各 159.5。
    let state = SplitState::new(SplitRatio::HALF);
    let split: SplitPane<()> = SplitPane::new(SplitDirection::Horizontal, state)
        .first(fill_box())
        .second(fill_box());
    let element: Element<()> = split.into();
    let node = split_node(&element);
    assert_eq!(node.divider_name().as_str(), "调整窗格大小");
    assert!(node.draggable());
    assert_eq!(node.min_first_token(), tokens::SPACE_7);
    assert_eq!(node.min_second_token(), tokens::SPACE_7);
    let laid = layout_root(&element, &theme, Size::new(320.0, 100.0));
    assert_eq!(laid.children.len(), 3, "两窗格 + 分隔条");
    approx(laid.geometry.border_box.size.width, 320.0);
    approx(laid.geometry.border_box.size.height, 100.0);
    let first = laid.children[0].geometry.border_box;
    let second = laid.children[1].geometry.border_box;
    let divider = laid.children[2].geometry.border_box;
    approx(first.origin.x, 0.0);
    approx(first.origin.y, 0.0);
    approx(first.size.width, 159.5);
    approx(first.size.height, 100.0);
    approx(divider.origin.x, 159.5);
    approx(divider.size.width, 1.0);
    approx(divider.size.height, 100.0);
    approx(second.origin.x, 160.5);
    approx(second.size.width, 159.5);
    approx(laid.geometry.overflow.width, 0.0);

    let geometry = node.geometry(&theme, laid.geometry.content_box);
    assert_eq!(geometry.direction, SplitDirection::Horizontal);
    approx(geometry.first.size.width, 159.5);
    approx(geometry.second.origin.x, 160.5);
    approx(geometry.divider.origin.x, 159.5);
    approx(geometry.divider.size.width, 1.0);
    // 命中区至少 8dp：视觉线 1dp 居中扩展到 8dp。x = 159.5 - (8-1)/2 = 156。
    approx(geometry.divider_hit.size.width, 8.0);
    approx(geometry.divider_hit.origin.x, 156.0);
    approx(geometry.divider_hit.size.height, 100.0);
    approx(geometry.inline_origin, 0.0);
    approx(geometry.usable, 319.0);
    approx(geometry.min_first, 32.0);
    approx(geometry.min_second, 32.0);
    approx(geometry.step, 16.0);
    approx(geometry.overflow, 0.0);
    assert!(geometry.diagnostic.is_none());

    // Vertical：视口 100x200，20%，divider 1dp → usable 199，first 39.8 / second 159.2。
    let state = SplitState::new(SplitRatio::percent(20));
    let split: SplitPane<()> = SplitPane::new(SplitDirection::Vertical, state)
        .first(fill_box())
        .second(fill_box());
    let element: Element<()> = split.into();
    let node = split_node(&element);
    let laid = layout_root(&element, &theme, Size::new(100.0, 200.0));
    assert_eq!(laid.children.len(), 3);
    let first = laid.children[0].geometry.border_box;
    let second = laid.children[1].geometry.border_box;
    let divider = laid.children[2].geometry.border_box;
    approx(first.origin.y, 0.0);
    approx(first.size.width, 100.0);
    approx(first.size.height, 39.8);
    approx(divider.origin.y, 39.8);
    approx(divider.size.width, 100.0);
    approx(divider.size.height, 1.0);
    approx(second.origin.y, 40.8);
    approx(second.size.width, 100.0);
    approx(second.size.height, 159.2);
    let geometry = node.geometry(&theme, laid.geometry.content_box);
    approx(geometry.divider_hit.size.height, 8.0);
    approx(geometry.divider_hit.origin.y, 36.3);
    approx(geometry.divider_hit.size.width, 100.0);
    approx(geometry.inline_origin, 0.0);
    approx(geometry.usable, 199.0);
}

#[test]
fn split_min_sum_overflow_reports_diagnostic_and_keeps_minimums() {
    let theme = light_theme();
    // 视口 64x100：min 32+32=64 > usable 63（divider 1）；溢出 1，保留两个 32。
    let state = SplitState::new(SplitRatio::HALF);
    let split: SplitPane<()> = SplitPane::new(SplitDirection::Horizontal, state)
        .first(fill_box())
        .second(fill_box());
    let element: Element<()> = split.into();
    let node = split_node(&element);
    let laid = layout_root(&element, &theme, Size::new(64.0, 100.0));
    assert_eq!(laid.children.len(), 3);
    approx(laid.children[0].geometry.border_box.size.width, 32.0);
    approx(laid.children[1].geometry.border_box.size.width, 32.0);
    approx(laid.children[1].geometry.border_box.origin.x, 33.0);
    approx(laid.children[2].geometry.border_box.origin.x, 32.0);
    approx(laid.children[2].geometry.border_box.size.width, 1.0);
    approx(laid.geometry.overflow.width, 1.0);
    assert!(laid.children.iter().all(|child| {
        child.geometry.border_box.size.width >= 0.0 && child.geometry.border_box.size.height >= 0.0
    }));
    let geometry = node.geometry(&theme, laid.geometry.content_box);
    assert_eq!(
        geometry.diagnostic,
        Some("SplitPane 溢出：min_first + min_second > 可用宽度")
    );
    assert_eq!(geometry.diagnostic, Some(SPLIT_OVERFLOW_DIAGNOSTIC));
    approx(geometry.overflow, 1.0);
    approx(geometry.first.size.width, 32.0);
    approx(geometry.second.size.width, 32.0);
    approx(geometry.divider.origin.x, 32.0);
    assert_eq!(geometry.usable, 63.0);
}

#[test]
fn split_drag_keyboard_reset_messages_and_clamping() {
    let theme = light_theme();
    let state = SplitState::new(SplitRatio::HALF);
    let split: SplitPane<SplitMsg> = SplitPane::new(SplitDirection::Horizontal, state.clone())
        .first(fill_box())
        .second(fill_box())
        .on_resize(SplitMsg::Resize)
        .on_reset(SplitMsg::Reset);
    let element: Element<SplitMsg> = split.into();
    let node = split_node(&element);
    let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
    let content = laid.geometry.content_box;
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 199.5);
    approx(geometry.usable, 399.0);

    // 键盘 Increase：199.5 + 16 = 215.5。
    let update = node.apply_key(&geometry, SplitKey::Increase);
    assert!(update.changed);
    assert_eq!(update.resize_message, Some(SplitMsg::Resize));
    assert!(update.reset_message.is_none());
    approx_f32(state.first_fraction(), 215.5 / 399.0);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 215.5);

    // 键盘 Decrease：回到 199.5。
    let update = node.apply_key(&geometry, SplitKey::Decrease);
    assert!(update.changed);
    assert_eq!(update.resize_message, Some(SplitMsg::Resize));
    approx_f32(state.first_fraction(), 0.5);

    // Home 到第一窗格最小 32；End 到最大可行 367（第二窗格保留 min 32）。
    let geometry = node.geometry(&theme, content);
    let update = node.apply_key(&geometry, SplitKey::Home);
    assert!(update.changed);
    approx_f32(state.first_fraction(), 32.0 / 399.0);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 32.0);
    let update = node.apply_key(&geometry, SplitKey::End);
    assert!(update.changed);
    approx_f32(state.first_fraction(), 367.0 / 399.0);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 367.0);
    approx(geometry.second.size.width, 32.0);

    // 拖拽到 250：状态写入同一句柄；重复同值不产生 on_resize。
    let update = node.apply_drag(&geometry, 250.0, 0.0);
    assert!(update.changed);
    assert_eq!(update.resize_message, Some(SplitMsg::Resize));
    approx_f32(state.first_fraction(), 250.0 / 399.0);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 250.0);
    let update = node.apply_drag(&geometry, 250.0, 0.0);
    assert!(!update.changed);
    assert!(update.resize_message.is_none());

    // 拖到极限：夹到 [32, 367]，不产生负尺寸。
    let update = node.apply_drag(&geometry, -1000.0, 0.0);
    assert!(update.changed);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 32.0);
    approx(geometry.second.size.width, 367.0);
    let update = node.apply_drag(&geometry, 100_000.0, 0.0);
    assert!(update.changed);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 367.0);
    approx(geometry.second.size.width, 32.0);

    // 取得拖拽偏移：pointer 在分隔条内联起点右侧 5dp，按下时 grab_offset=5，目标 first = 200-5。
    let update = node.apply_drag(&geometry, 200.0, 5.0);
    assert!(update.changed);
    approx_f32(state.first_fraction(), 195.0 / 399.0);

    // 复位：回到初始比例 50%，清除锚点；每次复位动作给一次 on_reset。
    let geometry = node.geometry(&theme, content);
    let update = node.apply_reset(&geometry);
    assert!(update.changed);
    assert_eq!(update.reset_message, Some(SplitMsg::Reset));
    assert!(update.resize_message.is_none());
    approx_f32(state.first_fraction(), 0.5);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 199.5);
    let update = node.apply_reset(&geometry);
    assert!(!update.changed);
    assert_eq!(update.reset_message, Some(SplitMsg::Reset));

    // Clone 共享同一句柄：任一克隆上的复位/调整立即被另一克隆看到。
    let shared = state.clone();
    let update = node.apply_key(&geometry, SplitKey::Home);
    assert!(update.changed);
    approx_f32(shared.first_fraction(), 32.0 / 399.0);
    shared.reset();
    approx_f32(state.first_fraction(), 0.5);
    let geometry = node.geometry(&theme, content);
    approx(geometry.first.size.width, 199.5);
}

#[test]
fn split_resize_preserves_anchored_pane_then_compresses_to_min() {
    let theme = light_theme();
    let state = SplitState::new(SplitRatio::HALF);
    let split: SplitPane<()> = SplitPane::new(SplitDirection::Horizontal, state.clone())
        .first(fill_box())
        .second(fill_box());
    let element: Element<()> = split.into();
    let node = split_node(&element);

    let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
    let geometry = node.geometry(&theme, laid.geometry.content_box);
    approx(geometry.first.size.width, 199.5);
    node.anchor_layout(&geometry);

    // 缩到 250：usable 249；锚定第一窗格 199.5 仍 >= min32 且 <= 249-32=217 → 保持 199.5，第二窗格 49.5。
    let laid = layout_root(&element, &theme, Size::new(250.0, 100.0));
    approx(laid.children[0].geometry.border_box.size.width, 199.5);
    approx(laid.children[1].geometry.border_box.origin.x, 200.5);
    approx(laid.children[1].geometry.border_box.size.width, 49.5);
    let geometry = node.geometry(&theme, laid.geometry.content_box);
    approx(geometry.first.size.width, 199.5);
    node.anchor_layout(&geometry);

    // 缩到 200：usable 199；锚定 199.5 放不下 → 压到 199-32=167，第二窗格到 min 32。
    let laid = layout_root(&element, &theme, Size::new(200.0, 100.0));
    approx(laid.children[0].geometry.border_box.size.width, 167.0);
    approx(laid.children[1].geometry.border_box.origin.x, 168.0);
    approx(laid.children[1].geometry.border_box.size.width, 32.0);
    approx(laid.geometry.overflow.width, 0.0);
    let geometry = node.geometry(&theme, laid.geometry.content_box);
    approx(geometry.first.size.width, 167.0);
    assert!(geometry.diagnostic.is_none());
    node.anchor_layout(&geometry);

    // 再放大到 500：保持当前第一窗格 167，其余给第二窗格 332。
    let laid = layout_root(&element, &theme, Size::new(500.0, 100.0));
    approx(laid.children[0].geometry.border_box.size.width, 167.0);
    approx(laid.children[1].geometry.border_box.origin.x, 168.0);
    approx(laid.children[1].geometry.border_box.size.width, 332.0);
}

#[test]
fn split_read_only_divider_ignores_drag_and_keyboard() {
    let theme = light_theme();
    let state = SplitState::new(SplitRatio::HALF);
    let split: SplitPane<SplitMsg> = SplitPane::new(SplitDirection::Horizontal, state.clone())
        .first(fill_box())
        .second(fill_box())
        .draggable(false)
        .on_resize(SplitMsg::Resize)
        .on_reset(SplitMsg::Reset);
    let element: Element<SplitMsg> = split.into();
    let node = split_node(&element);
    assert!(!node.draggable());
    let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
    let geometry = node.geometry(&theme, laid.geometry.content_box);
    let update = node.apply_drag(&geometry, 300.0, 0.0);
    assert!(!update.changed);
    assert!(update.resize_message.is_none());
    approx_f32(state.first_fraction(), 0.5);
    let update = node.apply_key(&geometry, SplitKey::End);
    assert!(!update.changed);
    assert!(update.resize_message.is_none());
    approx_f32(state.first_fraction(), 0.5);
    // 程序复位仍可显式走同一路径；不改变只读分隔条的键盘/拖拽语义。
    let update = node.apply_reset(&geometry);
    assert!(!update.changed);
    assert_eq!(update.reset_message, Some(SplitMsg::Reset));
}
