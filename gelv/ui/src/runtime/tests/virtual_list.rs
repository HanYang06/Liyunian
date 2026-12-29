//! 虚拟列表窗口化、roving、选择语义与滚动区域的单元测试。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn virtual_list_realizes_only_visible_window_and_recycles_with_stable_ids() {
    use crate::scroll::VirtualListState;
    let state: VirtualListState<u32> = VirtualListState::new();
    let calls = Rc::new(Cell::new(0));
    let key_calls = Rc::new(Cell::new(0));
    let state_view = state.clone();
    let calls_view = Rc::clone(&calls);
    let keys_view = Rc::clone(&key_calls);
    let (mut core, _sender) = core_with(
        0_u8,
        move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, None),
        |_state, _message, _| {},
    );
    let viewport = GeometrySize::new(400.0, 320.0);
    drive_virtual(&mut core, viewport, Duration::ZERO);
    let first_calls = calls.get();
    assert!(first_calls > 0, "首帧必须实现可见项");
    assert!(
        first_calls <= 32,
        "10,000 项首帧只实现可见±overscan：item 调用 {first_calls}（上限 32）"
    );
    assert!(
        key_calls.get() <= 48,
        "key_at 只对实现索引/需要解析的 key 调用（{}）",
        key_calls.get()
    );
    assert_eq!(
        state.item_count(),
        10_000,
        "lazy 模式只记逻辑项数，不物化 10k key"
    );
    assert_eq!(
        state.realized().range(),
        0..8,
        "首帧实现窗口 = 可见±overscan"
    );
    assert_eq!(
        state.realized().fixed().len(),
        0,
        "首帧无固定项（活动项 0 在可见窗口内）"
    );
    let paths = geometry_paths(&core);
    assert!(
        paths.iter().any(|path| path == "/c"),
        "列表占位盒几何存在：{paths:?}"
    );
    let item_paths: Vec<&String> = paths.iter().filter(|path| is_item_root(path)).collect();
    assert!(
        item_paths.len() >= 8 && item_paths.len() < 32,
        "几何只含实现项（{}）",
        item_paths.len()
    );
    for index in 0..8usize {
        assert!(
            paths.iter().any(|path| path == &format!("/c/@{index}")),
            "实现项身份路径含稳定段（index {index} → /c/@{index}）：{paths:?}"
        );
    }
    // 滚到第 500 项附近：旧窗口回收、新窗口实现（item 闭包再次调用），ids 保留不复用。
    let calls_before = calls.get();
    state
        .scroll_state()
        .scroll_to(Point::new(0.0, 96.0 * 500.0));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    let calls_after_scroll = calls.get();
    let scrolled_calls = calls_after_scroll - calls_before;
    assert!(
        (4..=64).contains(&scrolled_calls),
        "滚动一帧只实现新窗口（item 调用 {scrolled_calls}）"
    );
    let realized = state.realized();
    assert!(
        realized.range().start <= 500 && realized.range().end >= 504,
        "滚动后实现窗口覆盖可见区：{:?}",
        realized.range()
    );
    let paths = geometry_paths(&core);
    assert!(
        !paths.iter().any(|path| path == "/c/@0"),
        "滚出窗口的项被回收（几何里没有 /c/@0）：{paths:?}"
    );
    let visible_item_paths: Vec<&String> = paths.iter().filter(|path| is_item_root(path)).collect();
    assert_eq!(
        visible_item_paths.len(),
        realized.range().len(),
        "几何项数 = 实现窗口大小"
    );
    // 再滚回顶部：重建原窗口，稳定 id 复用（同一索引 + 同一 key 的身份路径不变）。
    let calls_before_back = calls.get();
    state.scroll_state().scroll_to(Point::new(0.0, 0.0));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert!(calls.get() > calls_before_back, "滚回时重建被回收的项");
    let paths = geometry_paths(&core);
    for index in 0..8usize {
        assert!(
            paths.iter().any(|path| path == &format!("/c/@{index}")),
            "滚回后恢复原身份路径 /c/@{index}：{paths:?}"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)] // 键盘移动/Home/End/Enter/活动项保留按一条交互叙述顺序展开。
fn virtual_list_roving_keys_move_active_item_and_enter_activates_row() {
    use crate::scroll::VirtualListState;
    let state: VirtualListState<u32> = VirtualListState::new();
    let calls = Rc::new(Cell::new(0));
    let key_calls = Rc::new(Cell::new(0));
    let state_view = state.clone();
    let calls_view = Rc::clone(&calls);
    let keys_view = Rc::clone(&key_calls);
    let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
    let log_for_update = Rc::clone(&log);
    let (mut core, sender) = core_with(
        0_u8,
        move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, None),
        move |_state, message, _| log_for_update.borrow_mut().push(message),
    );
    let viewport = GeometrySize::new(400.0, 320.0);
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(focused_target_key(&core), None, "首帧无焦点");
    // Tab 进入列表：roving 单停靠点落在实现行上；活动项同步到该行。
    assert!(core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    let first_key = focused_target_key(&core).expect("Tab 后焦点在列表行");
    assert!(
        first_key.starts_with("/c/@"),
        "焦点目标是行根 Pressable：{first_key}"
    );
    assert_eq!(state.active_index(), Some(0), "Tab 落点同步为活动项");
    // ↓ 移动活动项：下一帧焦点落到新的活动行，发出消息为 0（只移动，不发消息）。
    assert!(core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(1));
    assert_eq!(state.active_key(), Some(1));
    let second_key = focused_target_key(&core).expect("活动行有焦点目标");
    assert_ne!(second_key, first_key, "焦点落到新的活动行");
    assert!(log.borrow().is_empty(), "方向键不发消息");
    // ↑ 回到首项；首项再 ↑ 停住不环绕（不改变活动项、不移动焦点）。
    assert!(core.handle_key(KeyEvent::press(Key::ArrowUp), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(0));
    assert!(!core.handle_key(KeyEvent::press(Key::ArrowUp), Duration::ZERO));
    assert_eq!(state.active_index(), Some(0), "首项 ↑ clamp 不环绕");
    // End 跳到第 9999 项：最少滚动把目标滚入视野并实现它（只实现窗口附近项），焦点落到该行。
    assert!(core.handle_key(KeyEvent::press(Key::End), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(9999));
    let end_key = focused_target_key(&core).expect("End 后焦点在末项行");
    let paths = geometry_paths(&core);
    assert!(
        paths.iter().any(|path| path == &end_key),
        "末项行已实现：{end_key}"
    );
    assert_eq!(state.realized().range().end, 10_000, "滚动到末尾窗口贴底");
    assert!(
        calls.get() < 400,
        "End 滚动只实现边界窗口（item 调用 {}）",
        calls.get()
    );
    // ↑ → 9998；Enter 激活该行自己的 on_press（一次消息：9998）。
    assert!(core.handle_key(KeyEvent::press(Key::ArrowUp), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(9998));
    assert!(core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO));
    assert_eq!(sender.pending(), 1, "Enter 激活行的 on_press：消息入队");
    assert!(
        log.borrow().is_empty(),
        "消息在下一帧 update 处理前还没写入状态"
    );
    core.step(Duration::ZERO).expect("消息批次处理成功");
    assert_eq!(
        *log.borrow(),
        vec![9998],
        "Enter 调行自身 on_press（不是列表级事件）"
    );
    drive_virtual(&mut core, viewport, Duration::ZERO);
    // Home 回到首项：滚回顶部并重建原窗口（稳定身份路径复用）。
    assert!(core.handle_key(KeyEvent::press(Key::Home), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(0));
    let home_key = focused_target_key(&core).expect("Home 后焦点在首项行");
    assert_eq!(home_key, first_key, "首项身份路径稳定复用");
    // 活动项滚出视口：手动滚动到中段，活动项作为固定项仍实现、焦点不丢。
    assert!(core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(1));
    let active_key = focused_target_key(&core).expect("活动行有焦点目标");
    state
        .scroll_state()
        .scroll_to(Point::new(0.0, 96.0 * 500.0));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(1), "手动滚动不丢活动项");
    assert!(
        state.realized().fixed().contains(&1),
        "滚出可见区的活动项是固定实现项：{:?}",
        state.realized().fixed()
    );
    let paths = geometry_paths(&core);
    assert!(
        paths.iter().any(|path| path == &active_key),
        "活动行保持实现（{active_key}）：{paths:?}"
    );
    let focused = core.focus_model().focused().cloned().expect("焦点保留");
    assert!(
        core.mount
            .targets
            .values()
            .any(|entry| entry.active && entry.focus_id == focused && entry.key == active_key),
        "手动滚动不丢焦点"
    );
    // ↓ 从活动项 1 继续移动到 2（不在当前可见窗口，下一帧作为固定项实现并落焦点）。
    assert!(core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO));
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(state.active_index(), Some(2));
    let next_key = focused_target_key(&core).expect("新活动行有焦点");
    let paths = geometry_paths(&core);
    assert!(
        paths.iter().any(|path| path == &next_key),
        "新活动行被实现（{next_key}）"
    );
}

#[test]
#[allow(clippy::too_many_lines)] // selected 落点/集合语义/重复 key 诊断三段独立断言按顺序展开。
fn virtual_list_selected_key_collection_semantics_and_duplicate_key_diagnostic() {
    use crate::scroll::VirtualListState;
    let state: VirtualListState<u32> = VirtualListState::new();
    let calls = Rc::new(Cell::new(0));
    let key_calls = Rc::new(Cell::new(0));
    let state_view = state.clone();
    let calls_view = Rc::clone(&calls);
    let keys_view = Rc::clone(&key_calls);
    let (mut core, _sender) = core_with(
        0_u8,
        move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, Some(5000)),
        |_state, _message, _| {},
    );
    let viewport = GeometrySize::new(400.0, 320.0);
    let snapshot = drive_semantics(&mut core, viewport, Duration::ZERO);
    assert!(
        calls.get() <= 32,
        "有 selected_key 时 item 闭包仍只对实现索引调用（{}）",
        calls.get()
    );
    assert_eq!(
        state.selected_index(),
        Some(5000),
        "selected_key 解析为逻辑索引（变化时一次按需 key_at 扫描）"
    );
    assert_eq!(
        state.active_index(),
        Some(5000),
        "无活动项时以 selected_key 作为 roving 初始落点"
    );
    assert!(
        state.realized().fixed().contains(&5000),
        "活动/选中项作为固定项实现：{:?}",
        state.realized().fixed()
    );
    let list_node = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::List)
        .expect("List 容器语义节点");
    assert_eq!(
        list_node.collection,
        Some(crate::semantics::Collection::container(10_000)),
        "List 容器集合信息：总数是逻辑项数（未实现项照常计数）"
    );
    let items: Vec<_> = snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == Role::ListItem)
        .collect();
    assert!(
        items.len() >= 8 && items.len() < 64,
        "只实现窗口内的 ListItem（{}）",
        items.len()
    );
    for node in &items {
        let name = node.name.as_deref().expect("ListItem 有名称");
        let index: usize = name
            .trim_start_matches("行 ")
            .parse()
            .unwrap_or_else(|_| panic!("ListItem 名称应含逻辑索引：{name}"));
        assert_eq!(
            node.collection,
            Some(crate::semantics::Collection::item(10_000, index)),
            "实现项 {index} 的 Collection 总数为 10,000、索引为逻辑索引"
        );
    }
    assert!(
        items
            .iter()
            .any(|node| node.name.as_deref() == Some("行 5000")),
        "selected 初始落点项被实现并进入语义树"
    );
    // 重复 key：只在实现窗口内诊断（12 项全部落入窗口：index 0 与 index 6 同为 key 0）。
    let dup_state: VirtualListState<u32> = VirtualListState::new();
    let dup_view = dup_state.clone();
    let factory = fixed_text_factory();
    let (mut dup_core, _dup_sender) = core_with(
        0_u8,
        move |_state: &u8| -> Element<usize> {
            crate::virtual_list::VirtualList::<u32, usize>::new(12, |index| (index % 6) as u32)
                .item(virtual_row)
                .state(dup_view.clone())
                .into()
        },
        |_state, _message, _| {},
    );
    dup_core.evaluate_live(Duration::ZERO);
    let error = dup_core
        .layout_frame(viewport, Some(&factory), Duration::ZERO)
        .expect_err("重复 key 是运行时诊断");
    assert_eq!(
        error.message(),
        "VirtualList key 重复：index 0 与 index 6",
        "重复 key 诊断含两个索引（K 无 Debug，不含 key 值）"
    );
}

#[test]
fn focus_change_reveals_target_minimally_inside_scroll_area() {
    use crate::interaction::Pressable;
    use crate::scroll::{ScrollArea, ScrollState};
    let scroll_state = ScrollState::new();
    let state_for_view = scroll_state.clone();
    let (mut core, _sender) = core_with(
        0_u8,
        move |_state: &u8| -> Element<usize> {
            let mut column = crate::layout::VStack::<usize>::new().width(
                crate::box_model::SizeRule::fill(crate::box_model::FillWeight::ONE),
            );
            for index in 0..8usize {
                column = column.child(Element::from(
                    Pressable::new(move |_| {
                        Element::from(
                            GelvBox::new()
                                .width(crate::box_model::SizeRule::fill(
                                    crate::box_model::FillWeight::ONE,
                                ))
                                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_9)),
                        )
                    })
                    .role(Role::Button)
                    .name(format!("项 {index}"))
                    .on_press(index),
                ));
            }
            Element::from(
                ScrollArea::new(state_for_view.clone())
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .child(column),
            )
        },
        |_state, _message, _| {},
    );
    let viewport = GeometrySize::new(400.0, 320.0);
    drive_virtual(&mut core, viewport, Duration::ZERO);
    assert_eq!(scroll_state.offset().y, 0.0, "初始顶部无滚动");
    // 逐次 Tab 直到焦点落到第 8 项（行高 64dp × 8 = 512dp > 视口 320dp，末项在视口外）。
    let mut focused_last = false;
    for _ in 0..12 {
        let _ = core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
        drive_virtual(&mut core, viewport, Duration::ZERO);
        if let Some(key) = focused_target_key(&core)
            && key.ends_with("/0/7")
        {
            focused_last = true;
            break;
        }
        if let Some(key) = focused_target_key(&core) {
            let index: usize = key
                .rsplit('/')
                .next()
                .and_then(|tail| tail.parse().ok())
                .unwrap_or(999);
            if index < 8 {
                let top = index as f64 * 64.0;
                let bottom = top + 64.0;
                let offset = scroll_state.offset().y;
                assert!(
                    top >= offset - 0.01 && bottom <= offset + 320.0 + 0.01,
                    "焦点项 {index} 必须在视口内（offset {offset}）"
                );
                let minimal = (bottom - 320.0).max(0.0);
                assert!(
                    (offset - minimal).abs() < 0.01,
                    "最小必要滚入（焦点项 {index}）：offset {offset} 期望 {minimal}"
                );
            }
        }
    }
    assert!(
        focused_last,
        "Tab 应能走到第 8 项；焦点键：{:?}",
        focused_target_key(&core)
    );
    assert!(
        (scroll_state.offset().y - (512.0 - 320.0)).abs() < 0.01,
        "末项滚入：offset = {} 期望 192（最小必要，底边贴视口底）",
        scroll_state.offset().y
    );
    let paths = geometry_paths(&core);
    assert!(
        paths.iter().any(|path| path == "/0/7"),
        "末项几何存在：{paths:?}"
    );
}

/// 滚动语义/UIA（c）：ScrollArea 建 `Role::ScrollView` 节点（名称「滚动区域」、动作 `Focus`）；
/// 运行时经 extras.range 给竖直滚动范围与当前偏移（随滚动更新）；滚动区域焦点目标映射到该节点。
#[test]
fn scroll_area_semantics_expose_scroll_range_offset_and_focus() {
    use crate::box_model::{Box as LayoutBox, FillWeight, SizeRule};
    use crate::scroll::{ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState};
    use crate::semantics::{Action, RangeValue, Role};
    let now = Duration::ZERO;
    let scroll = ScrollState::new();
    let scroll_view = scroll.clone();
    let row = || {
        LayoutBox::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_6))
    };
    let view = move |_state: &u8| -> Element<u8> {
        let content: Element<u8> = crate::layout::VStack::<u8>::new()
            .child(row())
            .child(row())
            .child(row())
            .child(row())
            .into();
        ScrollArea::new(scroll_view.clone())
            .axis(ScrollAxis::Vertical)
            .scrollbar(ScrollBarVisibility::Always)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_9))
            .child(content)
            .into()
    };
    let (mut core, _sender) = core_with(0_u8, view, |_state, _message, _sender| {});
    let viewport = GeometrySize::new(400.0, 320.0);
    let drive = |core: &mut RuntimeCore<u8, u8>| {
        for _ in 0..MAX_MOUNT_PASSES {
            core.set_viewport_dp(viewport);
            core.evaluate_live(now);
            let needs = core.layout_frame(viewport, None, now).expect("布局帧成功");
            if !needs {
                break;
            }
        }
        core.refresh_semantics().expect("语义树");
    };
    drive(&mut core);
    let max = scroll.max_offset().y;
    assert!(max > 0.0, "4×24dp 内容高于 64dp 视口（max={max}）");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let scroll_node = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::ScrollView)
        .expect("ScrollArea 的 ScrollView 语义节点");
    assert_eq!(scroll_node.name.as_deref(), Some("滚动区域"));
    assert_eq!(scroll_node.actions, vec![Action::Focus]);
    assert_eq!(
        scroll_node.range,
        Some(RangeValue {
            value: Some(0.0),
            min: 0.0,
            max,
            step: None,
        }),
        "初始偏移 0、范围 [0, max]"
    );
    // 滚动后语义刷新：range.value 跟随当前偏移。
    scroll.scroll_to(Point::new(0.0, 12.0));
    drive(&mut core);
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let scroll_node = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::ScrollView)
        .expect("ScrollView 语义节点");
    assert_eq!(
        scroll_node.range.expect("range").value,
        Some(12.0),
        "range.value 跟随当前滚动偏移"
    );
    // 滚动区域焦点目标（scroll:<handle>）映射到 ScrollView 节点。
    assert!(core.focus_for_tests(
        &scroll_focus_id(scroll.handle_id()),
        crate::focus::FocusCause::Keyboard
    ));
    drive(&mut core);
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let scroll_node = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::ScrollView)
        .expect("ScrollView 语义节点");
    assert!(
        scroll_node.states.focused,
        "滚动区域焦点映射到 ScrollView 节点"
    );
    assert!(snapshot.node(scroll_node.id.as_str()).is_some());
}

/// 虚拟列表的滚动区域语义：`VirtualList` 自带滚动区域建 `ScrollView` 节点并带竖直滚动范围；
/// `List` 容器与实现项的 `Collection` 语义不受影响。
#[test]
fn virtual_list_scroll_area_semantics_expose_scroll_range() {
    use crate::scroll::VirtualListState;
    use crate::semantics::{Collection, Role};
    let state: VirtualListState<u32> = VirtualListState::new();
    let calls = Rc::new(Cell::new(0));
    let key_calls = Rc::new(Cell::new(0));
    let state_view = state.clone();
    let calls_view = Rc::clone(&calls);
    let keys_view = Rc::clone(&key_calls);
    let (mut core, _sender) = core_with(
        0_u8,
        move |_state: &u8| virtual_list_view(&state_view, &calls_view, &keys_view, Some(5000)),
        |_state, _message, _sender| {},
    );
    let viewport = GeometrySize::new(400.0, 320.0);
    let snapshot = drive_semantics(&mut core, viewport, Duration::ZERO);
    let scroll_node = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::ScrollView)
        .expect("VirtualList 滚动区域的 ScrollView 节点");
    assert_eq!(scroll_node.name.as_deref(), Some("滚动区域"));
    let range = scroll_node.range.expect("虚拟列表滚动范围");
    assert!(range.max > 0.0 && range.min == 0.0 && range.value.is_some());
    assert!(
        range
            .value
            .is_some_and(|value| value >= 0.0 && value <= range.max),
        "当前偏移落在 [min,max] 内：{range:?}"
    );
    assert!(
        snapshot.nodes().iter().any(|node| node.role == Role::List
            && node.collection == Some(Collection::container(10_000))),
        "List 容器集合语义保留"
    );
}
