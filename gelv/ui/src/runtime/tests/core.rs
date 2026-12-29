//! 消息批处理、帧步进、焦点/指针模型与核心状态的单元测试。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn messages_are_fifo_one_rebuild_per_batch() {
    let log: std::rc::Rc<std::cell::RefCell<Vec<usize>>> =
        std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log_for_update = std::rc::Rc::clone(&log);
    let (mut core, sender) = core_with(0_usize, box_view::<usize>, move |state, message, _| {
        *state += 1;
        log_for_update.borrow_mut().push(message);
    });
    assert_eq!(core.views(), 1, "初始挂载算一次 view");
    sender.send(1);
    sender.send(2);
    sender.send(3);
    assert!(core.needs_frame());
    let stats = core.step(Duration::ZERO).expect("批处理成功");
    assert_eq!(stats.messages, 3);
    assert_eq!(stats.batches, 1);
    assert_eq!(stats.rebuilds, 1);
    assert_eq!(stats.remaining, 0);
    assert_eq!(*core.state().expect("状态存在"), 3);
    assert_eq!(*log.borrow(), vec![1, 2, 3], "批内按 FIFO 逐条 update");
    assert_eq!(core.updates(), 3);
    assert_eq!(core.views(), 2, "一批只重建一次（初始 + 本批）");
    assert_eq!(core.frames(), 1);
    assert!(!core.needs_frame());
}

#[test]
fn messages_sent_during_update_enter_next_batch_in_same_frame() {
    let (mut core, sender) = core_with(
        0_usize,
        box_view::<usize>,
        |state, message: usize, sender| {
            *state += 1;
            if message > 0 {
                sender.send(message - 1);
            }
        },
    );
    sender.send(3);
    let stats = core.step(Duration::ZERO).expect("批处理成功");
    assert_eq!(stats.messages, 4, "3 → 2 → 1 → 0 四条消息");
    assert_eq!(stats.batches, 4, "update 内新投递进入下一批，不递归");
    assert_eq!(stats.rebuilds, 4, "每批结束一次 view + 校验 + 重建");
    assert_eq!(stats.remaining, 0);
    assert_eq!(*core.state().expect("状态存在"), 4);
    assert_eq!(core.views(), 5);
    assert_eq!(core.updates(), 4);
    assert!(!core.needs_frame());
}

#[test]
fn per_frame_limit_is_256_and_remainder_continues_next_frame() {
    let (mut core, sender) = core_with(0_usize, box_view::<usize>, |state, message: usize, _| {
        *state += message;
    });
    assert_eq!(MAX_MESSAGES_PER_FRAME, 256);
    for _ in 0..300 {
        sender.send(1);
    }
    let first = core.step(Duration::ZERO).expect("第一批处理");
    assert_eq!(first.messages, 256);
    assert_eq!(first.batches, 1);
    assert_eq!(first.remaining, 44);
    assert_eq!(*core.state().expect("状态存在"), 256);
    assert!(core.needs_frame());
    assert_eq!(core.views(), 2);
    let second = core.step(Duration::ZERO).expect("下一帧处理剩余");
    assert_eq!(second.messages, 44);
    assert_eq!(second.remaining, 0);
    assert_eq!(*core.state().expect("状态存在"), 300);
    assert_eq!(core.views(), 3);
    assert!(!core.needs_frame());
}

#[test]
fn rebuild_diagnostic_ends_with_error_and_keeps_previous_tree() {
    let (mut core, sender) = core_with(
        0_usize,
        |state: &usize| -> Element<usize> {
            if *state == 0 {
                Element::from(GelvBox::new())
            } else {
                Element::diagnostic("重建诊断：视图非法")
            }
        },
        |state, _message, _| {
            *state = 1;
        },
    );
    sender.send(1);
    let error = core.step(Duration::ZERO).expect_err("重建诊断必须返回错误");
    assert!(error.message().contains("重建诊断"), "{}", error.message());
    assert!(
        core.current().expect("旧树仍在").as_box().is_some(),
        "校验是挂载的事务边界：失败的树不替换当前树"
    );
}

#[test]
fn unsupported_node_kind_is_reported_not_skipped() {
    struct UnknownNode;
    impl<M: Clone + 'static> ElementNode<M> for UnknownNode {
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn kind(&self) -> &'static str {
            "unknown-node"
        }
    }
    let element: Element<()> = Element::from_node(UnknownNode);
    let error = check_mountable(&element).expect_err("未接入节点类别必须报错");
    assert!(error.message().contains("unknown-node"));
    assert!(error.message().contains("尚未接入"));
    // Text 根可挂载。
    let text: Element<()> = Element::from(Text::body("正文"));
    assert!(check_mountable(&text).is_ok());
}

#[test]
#[allow(clippy::assert_is_empty)]
fn sender_from_threads_is_fifo_and_close_makes_send_a_noop() {
    let sender = MessageSender::<usize>::new();
    let worker = sender.clone();
    let handle = std::thread::spawn(move || {
        worker.send(1);
        worker.send(2);
        worker.send(3);
    });
    handle.join().expect("后台线程正常结束");
    assert_eq!(sender.pending(), 3, "跨线程入队保持顺序与数量");
    assert_eq!(sender.shared.take_batch(10), vec![1, 2, 3]);
    sender.close();
    sender.send(4);
    sender.clone().send(5);
    assert_eq!(sender.pending(), 0, "宿主结束后 send 是 no-op");
    assert!(sender.shared.take_batch(10).is_empty());
}

#[test]
fn focus_targets_are_model_driven_and_survive_rebuild() {
    let (mut core, sender) = core_with(0_usize, box_view::<usize>, |state, _message, _| {
        *state += 1;
    });
    core.focus_mut_for_tests()
        .register_target(FocusTarget::new("a"));
    core.focus_mut_for_tests()
        .register_target(FocusTarget::new("b"));
    assert_eq!(core.focus_model().focused(), None);
    assert!(
        core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO),
        "Tab 移动焦点应请求一帧"
    );
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("a".to_string())
    );
    assert!(core.handle_key(KeyEvent::press(Key::Tab), Duration::ZERO));
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("b".to_string())
    );
    assert!(
        !core.handle_key(KeyEvent::press(Key::Character('x')), Duration::ZERO),
        "未被消费的字符键不请求帧"
    );
    // 重建（消息驱动）不重置焦点模型：FocusModel 归运行时核心所有，按稳定 FocusId 保留。
    sender.send(1);
    core.step(Duration::ZERO).expect("重建成功");
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("b".to_string())
    );
    // 焦点目标移除后模型回退（由 FocusModel::remove_target 负责）。
    let removed = core
        .focus_mut_for_tests()
        .remove_target(&crate::focus::FocusId::new("b"));
    assert!(removed.is_some(), "移除当前焦点目标应产生回退变化");
    assert_ne!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("b".to_string())
    );
}

#[test]
fn pointer_model_hover_change_requests_frame_and_blur_is_harmless() {
    let (mut core, _sender) = core_with(0_usize, box_view::<usize>, |_state, _message, _| {});
    let position = Point::new(10.0, 12.0);
    assert!(
        !core.handle_pointer(
            PointerEvent::Move {
                position,
                hit: None,
            },
            Duration::ZERO,
        ),
        "没有命中目标时移动不请求帧"
    );
    assert!(
        core.handle_pointer(
            PointerEvent::Move {
                position,
                hit: Some(PointerHit::new("target-a")),
            },
            Duration::ZERO,
        ),
        "hover 目标变化应请求一帧"
    );
    assert_eq!(
        core.pointer_model()
            .hovered()
            .map(|t| t.as_str().to_owned()),
        Some("target-a".to_string())
    );
    let leave = core.handle_pointer_leave();
    assert!(leave, "离开窗口清 hover 应产生输出事件");
    assert_eq!(core.pointer_model().hovered(), None);
    assert!(!core.handle_window_blur(), "无事务时窗口失焦不请求帧");
}

#[test]
fn reduced_motion_is_stored_and_no_deadline_yet() {
    let sender = MessageSender::<usize>::new();
    let initial = box_view::<usize>(&0);
    let parts = ViewHostParts {
        theme: test_theme(),
        state: 0_usize,
        view: Box::new(box_view::<usize>),
        update: Box::new(|_state: &mut usize, _message: usize, _sender: &MessageSender<usize>| {}),
        app_scale: 1.0,
        reduced_motion: ReducedMotion::Reduced,
        clock: Arc::new(SystemClock::new()),
        initial,
        sender: sender.clone(),
    };
    let mut core = RuntimeCore::new(parts);
    assert_eq!(core.reduced_motion(), ReducedMotion::Reduced);
    assert_eq!(core.next_deadline(Duration::from_millis(7)), None);
    let stats = core
        .step(Duration::from_millis(7))
        .expect("空队列 step 成功");
    assert_eq!(stats.messages, 0);
    assert_eq!(stats.batches, 0);
    assert_eq!(stats.rebuilds, 0);
    assert_eq!(core.views(), 1, "空队列不重建");
}

#[test]
fn identity_path_is_parent_plus_declaration_order() {
    assert_eq!(identity_path("", 0), "/0");
    assert_eq!(identity_path("/0", 2), "/0/2");
    assert_eq!(identity_path("/0/2", 1), "/0/2/1");
}
