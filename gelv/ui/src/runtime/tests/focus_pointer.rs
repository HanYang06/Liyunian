//! Pressable 命中/按键、焦点作用域 roving/trap、自适应与 SplitPane 的单元测试。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
#[allow(clippy::too_many_lines)]
fn pressable_pointer_hover_press_activate_rebuilds_and_keeps_focus() {
    let states: Rc<RefCell<Vec<InteractionState>>> = Rc::new(RefCell::new(Vec::new()));
    let states_for_view = Rc::clone(&states);
    let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
    let log_for_update = Rc::clone(&log);
    let (mut core, sender) = core_with(
        0_usize,
        move |_state: &usize| -> Element<usize> {
            let states = Rc::clone(&states_for_view);
            Element::from(
                crate::interaction::Pressable::new(move |interaction| {
                    states.borrow_mut().push(interaction);
                    Element::from(fill_box())
                })
                .role(crate::semantics::Role::Button)
                .name("inc")
                .on_press(1_usize),
            )
        },
        move |state, message, _| {
            *state += message;
            log_for_update.borrow_mut().push(message);
        },
    );
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model().targets().len(),
        1,
        "Pressable 注册一个焦点目标"
    );
    let hit = core
        .pointer_hit_at(Point::new(20.0, 20.0))
        .expect("根 Pressable 命中");
    assert!(hit.accepts_pointer && hit.activation && hit.focusable);
    assert_eq!(hit.target.as_str(), "pointer:/");
    assert_eq!(hit.style, PointerStyle::Clickable);
    // hover：内容闭包按 hovered 快照重新求值。
    let position = Point::new(20.0, 20.0);
    assert!(core.handle_pointer(
        PointerEvent::Move {
            position,
            hit: Some(hit.clone()),
        },
        Duration::ZERO,
    ));
    drive_frame(&mut core, Duration::ZERO);
    assert!(
        states
            .borrow()
            .iter()
            .any(|state| state.hovered() && !state.pressed()),
        "hover 快照应交给内容闭包"
    );
    // 按下：pressed 快照、指针聚焦（不显示焦点环）。
    core.handle_pointer(
        PointerEvent::Down {
            position,
            button: crate::focus::PointerButton::Primary,
            hit: Some(hit.clone()),
        },
        Duration::ZERO,
    );
    drive_frame(&mut core, Duration::ZERO);
    assert!(
        states
            .borrow()
            .iter()
            .any(|state| state.pressed() && state.hovered() && !state.focus_visible()),
        "pressed 快照应交给内容闭包且指针焦点不显示焦点环"
    );
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/".to_owned()),
        "指针按下请求焦点"
    );
    assert!(!core.focus_model().focus_visible(), "指针来源不显示焦点环");
    assert_eq!(
        core.pointer_model()
            .pressed()
            .map(|t| t.as_str().to_owned()),
        Some("pointer:/".to_owned())
    );
    // 释放：激活一次 → 一条消息 → update/rebuild → 焦点保持。
    core.handle_pointer(
        PointerEvent::Up {
            position,
            button: crate::focus::PointerButton::Primary,
            hit: Some(hit),
        },
        Duration::ZERO,
    );
    assert_eq!(sender.pending(), 1, "释放激活产生一条消息");
    let frame_stats = core.step(Duration::ZERO).expect("消息批次");
    assert_eq!(frame_stats.messages, 1);
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(*core.state().expect("状态存在"), 1);
    assert_eq!(*log.borrow(), vec![1]);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/".to_owned()),
        "重建保持焦点"
    );
    // 重建后内容闭包以新节点重新求值（页面代次变化），指针仍悬停。
    assert!(states.borrow().iter().any(InteractionState::hovered));
    let _ = core.handle_pointer_leave();
    drive_frame(&mut core, Duration::ZERO);
    assert!(
        states.borrow().last().is_some_and(|state| !state.hovered()),
        "离开后重新求值为非 hover"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn disabled_and_loading_pressables_are_not_hit_and_never_run_on_press_with() {
    let presses = Rc::new(Cell::new(0_u32));
    let presses_for_view = Rc::clone(&presses);
    let (mut core, sender) = core_with(
        0_u32,
        move |_state: &u32| -> Element<u32> {
            let presses = Rc::clone(&presses_for_view);
            Element::from(
                crate::interaction::Pressable::new(|_| Element::from(fill_box()))
                    .role(crate::semantics::Role::Button)
                    .disabled(true)
                    .on_press_with(move || {
                        presses.set(presses.get() + 1);
                        1
                    }),
            )
        },
        |_state, _message, _| {},
    );
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(core.focus_model().targets().len(), 1);
    assert!(
        !core.focus_model().targets()[0].is_enabled(),
        "disabled 目标不可聚焦"
    );
    let position = Point::new(10.0, 10.0);
    let hit = core.pointer_hit_at(position);
    assert!(
        hit.as_ref().is_none_or(|hit| !hit.accepts_pointer),
        "disabled 不产生可接受指针的命中"
    );
    if let Some(hit) = hit {
        assert_eq!(hit.style, PointerStyle::Disabled);
        assert!(!hit.activation);
    }
    core.handle_pointer(
        PointerEvent::Move {
            position,
            hit: None,
        },
        Duration::ZERO,
    );
    core.handle_pointer(
        PointerEvent::Down {
            position,
            button: crate::focus::PointerButton::Primary,
            hit: None,
        },
        Duration::ZERO,
    );
    core.handle_pointer(
        PointerEvent::Up {
            position,
            button: crate::focus::PointerButton::Primary,
            hit: None,
        },
        Duration::ZERO,
    );
    assert_eq!(sender.pending(), 0);
    assert_eq!(presses.get(), 0, "disabled 不调用 on_press_with 闭包");
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    assert_eq!(
        core.focus_model().focused(),
        None,
        "disabled 不进入 Tab 顺序"
    );
    core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
    assert_eq!(sender.pending(), 0);
    assert_eq!(presses.get(), 0);

    // loading：指针不可命中，但 Tab 可聚焦；Enter 被拒绝且不调用闭包。
    let loading_presses = Rc::new(Cell::new(0_u32));
    let loading_for_view = Rc::clone(&loading_presses);
    let (mut core, sender) = core_with(
        0_u32,
        move |_state: &u32| -> Element<u32> {
            let presses = Rc::clone(&loading_for_view);
            Element::from(
                crate::interaction::Pressable::new(|_| Element::from(fill_box()))
                    .role(crate::semantics::Role::Button)
                    .loading(true)
                    .on_press_with(move || {
                        presses.set(presses.get() + 1);
                        1
                    }),
            )
        },
        |_state, _message, _| {},
    );
    drive_frame(&mut core, Duration::ZERO);
    let hit = core.pointer_hit_at(position).expect("loading 仍有命中表达");
    assert!(!hit.accepts_pointer, "loading 不接收指针");
    core.handle_pointer(
        PointerEvent::Down {
            position,
            button: crate::focus::PointerButton::Primary,
            hit: Some(hit),
        },
        Duration::ZERO,
    );
    core.handle_pointer(
        PointerEvent::Up {
            position,
            button: crate::focus::PointerButton::Primary,
            hit: None,
        },
        Duration::ZERO,
    );
    assert_eq!(sender.pending(), 0);
    assert_eq!(loading_presses.get(), 0);
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/".to_owned()),
        "loading 仍可聚焦（忙态不夺走键盘焦点）"
    );
    core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
    assert_eq!(sender.pending(), 0, "loading 拒绝激活");
    assert_eq!(
        loading_presses.get(),
        0,
        "loading 不调用 on_press_with 闭包"
    );
}

#[test]
fn keyboard_tab_order_enter_and_space_activate_pressables() {
    let record: Rc<RefCell<Vec<(usize, InteractionState)>>> = Rc::new(RefCell::new(Vec::new()));
    let record_for_view = Rc::clone(&record);
    let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
    let log_for_update = Rc::clone(&log);
    let (mut core, sender) = core_with(
        0_usize,
        move |_state: &usize| -> Element<usize> {
            let make = |label: usize, message: usize| -> Element<usize> {
                let record = Rc::clone(&record_for_view);
                Element::from(
                    crate::interaction::Pressable::new(move |interaction| {
                        record.borrow_mut().push((label, interaction));
                        Element::from(small_box())
                    })
                    .role(crate::semantics::Role::Button)
                    .name(format!("button-{label}"))
                    .on_press(message),
                )
            };
            Element::from(
                crate::layout::HStack::new()
                    .child(make(0, 1))
                    .child(make(1, 2)),
            )
        },
        move |state, message, _| {
            *state += message;
            log_for_update.borrow_mut().push(message);
        },
    );
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .tab_stops()
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect::<Vec<_>>(),
        vec!["focus:/0".to_owned(), "focus:/1".to_owned()],
        "Tab 顺序 = 声明顺序"
    );
    // Tab → 第一个按钮；焦点环来源为键盘。
    assert!(core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO));
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/0".to_owned())
    );
    assert!(
        record
            .borrow()
            .iter()
            .any(|(label, state)| *label == 0 && state.focus_visible() && !state.selected()),
        "键盘焦点把 focus_visible=true 交给内容闭包"
    );
    // Enter 立即激活。
    core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
    assert_eq!(sender.pending(), 1, "Enter 激活产生一条消息");
    core.step(Duration::ZERO).expect("批次");
    drive_frame(&mut core, Duration::ZERO);
    // Space 按下挂起、释放激活。
    assert!(core.handle_key(KeyEvent::press(Key::Space), Duration::ZERO));
    assert_eq!(sender.pending(), 0, "Space 按下不激活");
    drive_frame(&mut core, Duration::ZERO);
    assert!(core.handle_key(KeyEvent::release(Key::Space), Duration::ZERO));
    assert_eq!(sender.pending(), 1, "Space 释放激活一次");
    core.step(Duration::ZERO).expect("批次");
    drive_frame(&mut core, Duration::ZERO);
    // Tab → 第二个按钮；Enter 激活它。
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/1".to_owned())
    );
    core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
    core.step(Duration::ZERO).expect("批次");
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(*log.borrow(), vec![1, 1, 2], "消息按激活顺序入队");
    assert_eq!(*core.state().expect("状态存在"), 4);
    assert!(
        record
            .borrow()
            .iter()
            .any(|(label, state)| *label == 1 && state.focus_visible()),
        "Tab 切换后焦点环移到第二个按钮"
    );
}

#[test]
fn focus_scope_roving_follow_focus_selects_and_on_confirm_confirms() {
    // FollowFocus：方向键移动焦点同时激活（RovingSelect → 激活入口 → 消息）。
    let (mut core, sender) = roving_core(
        crate::focus::RovingActivation::FollowFocus,
        crate::focus::RovingAxis::Horizontal,
        crate::semantics::Role::RadioButton,
    );
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .tab_stops()
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect::<Vec<_>>(),
        vec!["focus:/c/0".to_owned()],
        "roving 组只有一个 Tab 停靠点（优先当前选中项）"
    );
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/c/0".to_owned())
    );
    assert!(core.handle_key(KeyEvent::press(Key::ArrowRight), Duration::ZERO));
    assert_eq!(sender.pending(), 1, "FollowFocus 移动同时产生选中激活消息");
    core.step(Duration::ZERO).expect("批次");
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(core.state().expect("状态存在").selected, 1);
    assert_eq!(core.state().expect("状态存在").log, vec![11]);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/c/1".to_owned())
    );
    // OnConfirm：方向键只移动焦点，不激活；Enter 产生 RovingConfirm 后才激活。
    let (mut core, sender) = roving_core(
        crate::focus::RovingActivation::OnConfirm,
        crate::focus::RovingAxis::Vertical,
        crate::semantics::Role::MenuItem,
    );
    drive_frame(&mut core, Duration::ZERO);
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    drive_frame(&mut core, Duration::ZERO);
    core.handle_key(KeyEvent::press(Key::ArrowDown), Duration::ZERO);
    assert_eq!(sender.pending(), 0, "OnConfirm 移动不激活");
    assert_eq!(core.state().expect("状态存在").selected, 0);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/c/1".to_owned())
    );
    core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
    assert_eq!(sender.pending(), 1, "OnConfirm 的 Enter 才激活当前项");
    core.step(Duration::ZERO).expect("批次");
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(core.state().expect("状态存在").selected, 1);
    assert_eq!(core.state().expect("状态存在").log, vec![11]);
}

#[test]
fn trap_scope_opens_takes_focus_cycles_tab_and_restores_opener_on_close() {
    let (mut core, sender) = core_with(
        TrapState::default(),
        |state: &TrapState| -> Element<TrapMsg> {
            let make = |label: usize| -> Element<TrapMsg> {
                Element::from(
                    crate::interaction::Pressable::new(|_| Element::from(small_box()))
                        .role(crate::semantics::Role::Button)
                        .name(format!("button-{label}"))
                        .on_press(TrapMsg::Press(label)),
                )
            };
            let mut stack = crate::layout::HStack::new().child(make(0));
            if state.modal {
                stack = stack.child(
                    crate::interaction::FocusScope::new(
                        crate::layout::HStack::new().child(make(1)).child(make(2)),
                    )
                    .trap(true)
                    .role(crate::semantics::Role::Dialog)
                    .name("modal"),
                );
            }
            Element::from(stack)
        },
        |state, message, _| match message {
            TrapMsg::Open => state.modal = true,
            TrapMsg::Close => state.modal = false,
            TrapMsg::Press(label) => state.log.push(label),
        },
    );
    drive_frame(&mut core, Duration::ZERO);
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/0".to_owned()),
        "初始焦点在背景按钮"
    );
    // 打开模态：新建 trap 作用域被 open_scope 打开，焦点移入首个成员。
    sender.send(TrapMsg::Open);
    core.step(Duration::ZERO).expect("打开模态重建");
    drive_frame(&mut core, Duration::ZERO);
    let modal_scope = core
        .focus_model()
        .top_modal()
        .cloned()
        .expect("trap 作用域成为模态");
    assert_eq!(modal_scope.as_str(), "scope:/1");
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/1/c/0".to_owned()),
        "模态首个成员获得焦点"
    );
    // Tab 只在模态内循环：第二项 → 回到第一项；背景按钮 inert。
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/1/c/1".to_owned())
    );
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/1/c/0".to_owned()),
        "模态内 Tab 首尾循环"
    );
    // Enter 激活模态内按钮。
    core.handle_key(KeyEvent::press(Key::Enter), Duration::ZERO);
    core.step(Duration::ZERO).expect("激活消息批次");
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(core.state().expect("状态存在").log, vec![1]);
    // 关闭模态：close_scope 归还打开者（背景按钮），目标移除不改变焦点。
    sender.send(TrapMsg::Close);
    core.step(Duration::ZERO).expect("关闭模态重建");
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(core.focus_model().top_modal(), None);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/0".to_owned()),
        "关闭模态归还打开者"
    );
}

#[test]
fn adaptive_only_mounts_selected_plan_targets_and_hits() {
    let log: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
    let log_for_update = Rc::clone(&log);
    let plan = |message: usize| -> Element<usize> {
        Element::from(
            crate::interaction::Pressable::new(|_| Element::from(small_box()))
                .role(crate::semantics::Role::Button)
                .name(format!("plan-{message}"))
                .on_press(message),
        )
    };
    let (mut core, sender) = core_with(
        0_usize,
        move |_state: &usize| -> Element<usize> {
            Element::from(
                crate::layout::HStack::new()
                    .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                    .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_7))
                    .child(
                        crate::layout::Adaptive::new()
                            .compact(plan(1))
                            .medium(plan(2))
                            .expanded(plan(3)),
                    ),
            )
        },
        move |_state, message, _| log_for_update.borrow_mut().push(message),
    );
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.mount.targets.len(),
        1,
        "只有选中方案（96dp 容器 → Compact）的目标进入身份表"
    );
    assert_eq!(
        core.focus_model()
            .targets()
            .iter()
            .map(|target| target.label_text().to_owned())
            .collect::<Vec<_>>(),
        vec!["plan-1".to_owned()]
    );
    let hit = core
        .pointer_hit_at(Point::new(10.0, 10.0))
        .expect("选中方案命中");
    assert_eq!(hit.target.as_str(), "pointer:/0/0");
    core.handle_pointer(
        PointerEvent::Move {
            position: Point::new(10.0, 10.0),
            hit: Some(hit.clone()),
        },
        Duration::ZERO,
    );
    core.handle_pointer(
        PointerEvent::Down {
            position: Point::new(10.0, 10.0),
            button: crate::focus::PointerButton::Primary,
            hit: Some(hit.clone()),
        },
        Duration::ZERO,
    );
    core.handle_pointer(
        PointerEvent::Up {
            position: Point::new(10.0, 10.0),
            button: crate::focus::PointerButton::Primary,
            hit: Some(hit),
        },
        Duration::ZERO,
    );
    core.step(Duration::ZERO).expect("激活消息批次");
    assert_eq!(*log.borrow(), vec![1], "点击命中 Compact 方案按钮");
    assert_eq!(sender.pending(), 0);
}

#[test]
#[allow(clippy::too_many_lines)]
fn split_pane_drag_keyboard_reset_and_readonly_in_core() {
    use crate::layout::{SplitDirection, SplitPane, SplitRatio, SplitState};
    let split_state = SplitState::new(SplitRatio::HALF);
    let state_for_view = split_state.clone();
    let log: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
    let log_for_update = Rc::clone(&log);
    let (mut core, sender) = core_with(
        0_usize,
        move |_state: &usize| -> Element<&'static str> {
            Element::from(
                SplitPane::new(SplitDirection::Horizontal, state_for_view.clone())
                    .first(GelvBox::new().background(crate::tokens::DANGER_DEFAULT))
                    .second(GelvBox::new().background(crate::tokens::ACCENT_DEFAULT))
                    .on_resize("resize")
                    .on_reset("reset")
                    .divider_name("divider"),
            )
        },
        move |_state, message, _| log_for_update.borrow_mut().push(message),
    );
    drive_frame(&mut core, Duration::ZERO);
    // 400dp 宽：usable=399，50% → 第一窗格 199.5，分隔条 1dp 起点 199.5，命中区 [195.5, 203.5)。
    let divider_point = Point::new(200.0, 150.0);
    let hit = core
        .pointer_hit_at(divider_point)
        .expect("分隔条命中优先于窗格");
    assert!(hit.draggable && !hit.activation && hit.focusable);
    assert!(hit.target.as_str().starts_with("split:"));
    assert_eq!(core.focus_model().targets().len(), 1, "分隔条注册焦点目标");
    assert_eq!(core.focus_model().targets()[0].label_text(), "divider");
    // 拖拽：按下捕获 → 移动到 250dp → 释放；先超过阈值产生 DragStart/DragMove。
    core.handle_pointer(
        PointerEvent::Down {
            position: divider_point,
            button: crate::focus::PointerButton::Primary,
            hit: Some(hit.clone()),
        },
        Duration::ZERO,
    );
    let moved = Point::new(250.0, 150.0);
    core.handle_pointer(
        PointerEvent::Move {
            position: moved,
            hit: core.pointer_hit_at(moved),
        },
        Duration::ZERO,
    );
    assert!(
        (split_state.first_fraction() - 0.625).abs() < 0.01,
        "第一窗格比例跟随指针（{}）",
        split_state.first_fraction()
    );
    assert_eq!(
        sender.pending(),
        0,
        "on_resize 每帧至多一条，等待帧末 flush"
    );
    core.flush_outgoing();
    assert_eq!(sender.pending(), 1, "拖拽变化后入队一条 on_resize");
    core.step(Duration::ZERO).expect("resize 消息批次");
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(*log.borrow(), vec!["resize"]);
    // 同一个拖拽里再移动两次（同帧）只保留一条待入队消息；最终值准确。
    core.handle_pointer(
        PointerEvent::Move {
            position: Point::new(300.0, 150.0),
            hit: None,
        },
        Duration::ZERO,
    );
    core.handle_pointer(
        PointerEvent::Move {
            position: Point::new(320.0, 150.0),
            hit: None,
        },
        Duration::ZERO,
    );
    core.flush_outgoing();
    assert_eq!(sender.pending(), 1, "同帧多次拖动变化只入队一条 on_resize");
    core.step(Duration::ZERO).expect("resize 消息批次");
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(log.borrow().len(), 2);
    assert!(
        (split_state.first_fraction() - 0.8).abs() < 0.01,
        "最终值以 SplitState 为准（{}）",
        split_state.first_fraction()
    );
    core.handle_pointer(
        PointerEvent::Up {
            position: Point::new(320.0, 150.0),
            button: crate::focus::PointerButton::Primary,
            hit: None,
        },
        Duration::ZERO,
    );
    drive_frame(&mut core, Duration::ZERO);
    // 键盘：Tab 聚焦分隔条；→ 步进 +16dp；Home 到最小；End 到最大可行。
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    drive_frame(&mut core, Duration::ZERO);
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("divider:/#divider".to_owned())
    );
    assert!((split_state.first_fraction() - 0.8).abs() < 0.01);
    core.handle_key(KeyEvent::press(Key::ArrowRight), Duration::ZERO);
    core.flush_outgoing();
    core.step(Duration::ZERO).expect("resize 消息批次");
    drive_frame(&mut core, Duration::ZERO);
    assert!(
        (split_state.first_fraction() - (320.0 + 16.0) / 399.0).abs() < 0.01,
        "→ 增加一个步长（{}）",
        split_state.first_fraction()
    );
    core.handle_key(KeyEvent::press(Key::Home), Duration::ZERO);
    core.step(Duration::ZERO).expect("resize 消息批次");
    drive_frame(&mut core, Duration::ZERO);
    assert!(
        (split_state.first_fraction() - 32.0 / 399.0).abs() < 0.001,
        "Home 到 min_first（{}）",
        split_state.first_fraction()
    );
    // 双击复位：同一位置两次按下（注入时钟未前进，间隔 0ms、距离 0dp）。
    let log_before = log.borrow().len();
    core.handle_key(KeyEvent::press(Key::End), Duration::ZERO);
    core.step(Duration::ZERO).expect("resize 消息批次");
    drive_frame(&mut core, Duration::ZERO);
    assert!(
        split_state.first_fraction() > 0.9,
        "End 到最大可行（{}）",
        split_state.first_fraction()
    );
    let divider_point = Point::new(367.0, 150.0);
    let hit = core
        .pointer_hit_at(divider_point)
        .expect("End 后分隔条命中");
    for _ in 0..2 {
        core.handle_pointer(
            PointerEvent::Down {
                position: divider_point,
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit.clone()),
            },
            Duration::ZERO,
        );
        core.handle_pointer(
            PointerEvent::Up {
                position: divider_point,
                button: crate::focus::PointerButton::Primary,
                hit: Some(hit.clone()),
            },
            Duration::ZERO,
        );
        core.flush_outgoing();
        if let Ok(stats) = core.step(Duration::ZERO) {
            let _ = stats;
        }
        drive_frame(&mut core, Duration::ZERO);
    }
    assert!(
        log.borrow()[log_before..].contains(&"reset"),
        "双击复位产生 on_reset（{:?}）",
        log.borrow()
    );
    assert!(
        (split_state.first_fraction() - 0.5).abs() < 0.01,
        "复位回到初始比例（{}）",
        split_state.first_fraction()
    );

    // draggable=false：无命中、不可聚焦、不存在分隔条目标。
    let readonly_state = SplitState::new(SplitRatio::HALF);
    let readonly_view = readonly_state.clone();
    let (mut core, sender) = core_with(
        0_usize,
        move |_state: &usize| -> Element<&'static str> {
            Element::from(
                SplitPane::new(SplitDirection::Horizontal, readonly_view.clone())
                    .first(GelvBox::new())
                    .second(GelvBox::new())
                    .draggable(false)
                    .on_reset("reset"),
            )
        },
        |_state, _message, _| {},
    );
    drive_frame(&mut core, Duration::ZERO);
    assert!(
        core.pointer_hit_at(Point::new(200.0, 150.0)).is_none(),
        "只读分隔条不命中"
    );
    assert_eq!(
        core.focus_model().targets().len(),
        0,
        "只读分隔条不注册焦点目标"
    );
    core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO);
    assert_eq!(core.focus_model().focused(), None);
    assert_eq!(sender.pending(), 0);

    // 最小和溢出：SPLIT_OVERFLOW_DIAGNOSTIC 作为布局诊断返回 UiError（不静默）。
    let (mut core, _sender) = core_with(
        0_usize,
        |_state: &usize| -> Element<&'static str> {
            Element::from(
                crate::layout::HStack::new()
                    .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_5))
                    .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_7))
                    .child(
                        SplitPane::new(
                            SplitDirection::Horizontal,
                            SplitState::new(SplitRatio::HALF),
                        )
                        .first(GelvBox::new())
                        .second(GelvBox::new()),
                    ),
            )
        },
        |_state, _message, _| {},
    );
    core.evaluate_live(Duration::ZERO);
    let error = core
        .layout_frame(GeometrySize::new(400.0, 300.0), None, Duration::ZERO)
        .expect_err("最小和溢出必须返回诊断");
    assert!(
        error
            .message()
            .contains("SplitPane 溢出：min_first + min_second > 可用宽度"),
        "{}",
        error.message()
    );
    assert!(!core.diagnostics().is_empty(), "诊断同时记录在运行时可读表");
}
