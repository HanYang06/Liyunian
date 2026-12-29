//! 浮层内容解析、滚动/焦点/陷阱、拖拽与活动动效的单元测试。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 闭合浮层内容不 lowering、打开后才 lowering：声明关闭且不在浮层宿主的 Popup 内容即使含 VirtualList
/// 也不建立内容场景/虚拟列表内核（未打开视图不因内容子树失败）；声明打开后同一内容进入 lowering 管线
/// （内容内 VirtualList 已受支持：以 `overlay:` 前缀接入同一内核表并产出内容场景）。
#[test]
fn closed_overlay_content_is_not_lowered_until_open() {
    let view = move |open: bool| -> Element<usize> {
        let state: crate::scroll::VirtualListState<u32> = crate::scroll::VirtualListState::new();
        let calls = Rc::new(Cell::new(0));
        let key_calls = Rc::new(Cell::new(0));
        let content: Element<usize> = virtual_list_view(&state, &calls, &key_calls, None);
        let trigger = crate::interaction::Pressable::new(|_| Element::from(small_box()))
            .role(Role::Button)
            .name("打开")
            .semantic_id("trigger");
        let popup: Element<usize> = crate::overlays::Popup::new(trigger)
            .open(open)
            .content(content)
            .into();
        Element::from(crate::layout::VStack::new().child(popup))
    };
    let factory = fixed_text_factory();
    let viewport = GeometrySize::new(400.0, 300.0);
    let (mut closed, _sender) = core_with(
        0_usize,
        move |_state: &usize| view(false),
        |_state, _message, _sender| {},
    );
    closed.evaluate_live(Duration::ZERO);
    closed
        .layout_frame(viewport, Some(&factory), Duration::ZERO)
        .expect("闭合浮层内容不 lowering，不因内容子树失败");
    let closed_scene = closed.frame().expect("闭合浮层已布局一帧");
    assert!(
        closed_scene.overlay_contents.is_empty(),
        "闭合浮层不建立内容场景：{:?}",
        closed_scene.overlay_contents.keys().collect::<Vec<_>>()
    );
    assert!(
        !closed
            .mount
            .seen_virtual
            .iter()
            .any(|origin| origin.starts_with("overlay:")),
        "闭合浮层内容里的 VirtualList 不进入挂载表：{:?}",
        closed.mount.seen_virtual
    );
    let (mut opened, _sender) = core_with(
        0_usize,
        move |_state: &usize| view(true),
        |_state, _message, _sender| {},
    );
    opened.evaluate_live(Duration::ZERO);
    opened
        .layout_frame(viewport, Some(&factory), Duration::ZERO)
        .expect("打开的浮层内容 lowering 成功（内容内 VirtualList 已受支持）");
    let opened_scene = opened.frame().expect("打开浮层已布局一帧");
    assert_eq!(
        opened_scene.overlay_contents.len(),
        1,
        "打开后浮层内容 lowering 并产出内容场景"
    );
    assert!(
        opened
            .mount
            .seen_virtual
            .iter()
            .any(|origin| origin.starts_with("overlay:")),
        "打开后浮层内容里的 VirtualList 以 overlay 前缀接入同一内核表：{:?}",
        opened.mount.seen_virtual
    );
}
#[test]
#[allow(clippy::too_many_lines)] // 全动效/空闲/减少动态效果三种核心与断言顺序展开。
fn activity_motion_phase_drives_frames_and_reduced_motion_stays_static() {
    let theme = test_theme();
    let tokens = crate::motion::TransitionTokens::from_theme(&theme);
    let slow = tokens.duration(
        crate::motion::StandardTransition::ProgressLoop
            .timing()
            .duration(),
    );
    assert_eq!(
        slow,
        Duration::from_millis(240),
        "ProgressLoop 周期取 slow token"
    );
    #[allow(clippy::trivially_copy_pass_by_ref)] // 视图回调统一签名 fn(&S) -> Element<M>（ViewFn），空状态测试沿用。
    fn spinner_view(_state: &()) -> Element<()> {
        Element::from(
            GelvBox::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(
                    GelvBox::new()
                        .width(SizeRule::fixed(tokens::SPACE_5))
                        .height(SizeRule::fixed(tokens::SPACE_5))
                        .border(tokens::BORDER_SUBTLE, tokens::BORDER_2)
                        .activity(Activity::Spinner {
                            color: tokens::ACCENT_DEFAULT,
                        }),
                )
                .child(
                    GelvBox::new()
                        .width(SizeRule::fixed(tokens::SPACE_9))
                        .height(SizeRule::fixed(tokens::SPACE_2))
                        .background(tokens::BG_SUBTLE)
                        .activity(Activity::Indeterminate {
                            fill: tokens::ACCENT_DEFAULT,
                        }),
                ),
        )
    }
    #[allow(clippy::trivially_copy_pass_by_ref)] // 视图回调统一签名 fn(&S) -> Element<M>（ViewFn），空状态测试沿用。
    fn idle_view(_state: &()) -> Element<()> {
        Element::from(GelvBox::new().width(SizeRule::fill(FillWeight::ONE)))
    }
    fn make_core(
        theme: Theme,
        clock: Arc<crate::time::ManualClock>,
        reduced_motion: ReducedMotion,
        view: fn(&()) -> Element<()>,
    ) -> RuntimeCore<(), ()> {
        let sender = MessageSender::new();
        let initial = view(&());
        RuntimeCore::new(ViewHostParts {
            theme,
            state: (),
            view: Box::new(view),
            update: Box::new(|_state, _message, _sender| {}),
            app_scale: 1.0,
            reduced_motion,
            clock,
            initial,
            sender,
        })
    }
    let clock = Arc::new(crate::time::ManualClock::new());
    let mut core = make_core(
        theme.clone(),
        Arc::clone(&clock),
        ReducedMotion::Full,
        spinner_view,
    );
    drive_frame(&mut core, Duration::ZERO);
    assert!(core.motion_active, "活动指示存在时请求连续帧");
    let scene = core.frame().expect("场景");
    assert_eq!(scene.motion_items.len(), 2);
    assert_eq!(scene.motion_items[0].kind, MotionPaintKind::Spinner);
    assert_eq!(scene.motion_items[1].kind, MotionPaintKind::Indeterminate);
    assert!(scene.motion_items[0].phase.abs() < 1e-9);
    assert!(scene.motion_items[1].phase.abs() < 1e-9);
    assert!(
        scene.motion_items[1].track.is_some(),
        "不定进度轨道底色取盒子背景"
    );
    assert_eq!(
        core.next_deadline(Duration::ZERO),
        Some(ANIMATION_FRAME_INTERVAL),
        "活动指示期间 next_deadline 预约未来帧"
    );
    let clocked = Duration::from_millis(60);
    clock.advance(clocked);
    drive_frame(&mut core, clocked);
    let quarter = core.frame().expect("场景").motion_items[0].phase;
    assert!(
        (quarter - 0.25).abs() < 1e-9,
        "60ms / 240ms = 相位 0.25：{quarter}"
    );
    assert_eq!(
        core.next_deadline(clocked),
        Some(clocked + ANIMATION_FRAME_INTERVAL)
    );
    // 空闲：没有活动指示时下一帧不再预约。
    let idle_clock = Arc::new(crate::time::ManualClock::new());
    let mut idle = make_core(theme.clone(), idle_clock, ReducedMotion::Full, idle_view);
    drive_frame(&mut idle, Duration::ZERO);
    assert!(!idle.motion_active);
    assert!(idle.frame().expect("场景").motion_items.is_empty());
    assert_eq!(idle.next_deadline(Duration::ZERO), None, "空闲不持续渲染");
    // 减少动态效果：相位固定为 0、不请求帧；时钟推进后仍保持静态。
    let reduced_clock = Arc::new(crate::time::ManualClock::new());
    let mut reduced = make_core(
        theme,
        Arc::clone(&reduced_clock),
        ReducedMotion::Reduced,
        spinner_view,
    );
    drive_frame(&mut reduced, Duration::ZERO);
    assert!(!reduced.motion_active);
    let static_scene = reduced.frame().expect("场景");
    assert_eq!(
        static_scene.motion_items.len(),
        2,
        "减少动态效果仍有静态忙碌表达"
    );
    assert!(static_scene.motion_items[0].phase.abs() < 1e-9);
    assert!(static_scene.motion_items[1].phase.abs() < 1e-9);
    assert_eq!(
        reduced.next_deadline(Duration::ZERO),
        None,
        "减少动态效果不请求帧"
    );
    reduced_clock.advance(Duration::from_millis(60));
    drive_frame(&mut reduced, Duration::from_millis(60));
    assert!(reduced.frame().expect("场景").motion_items[0].phase.abs() < 1e-9);
    assert_eq!(reduced.next_deadline(Duration::from_millis(60)), None);
}

/// 浮层内容收尾 CPU 测试：内容内 TextInput / IconGlyph / ImageView / ScrollArea 经同一 RuntimeHook 解析；
/// 宿主定位后图像 Stage 项与滚动帧换算成窗口坐标、滚动条进入内容场景；焦点提示按 lowering 顺序取首个
/// 可聚焦项（内容文本输入）；内容文本输入可点击命中/键入并产生 on_change 消息；内容几何读回与带
/// overlay 前缀的语义记录（图标 laid 路径、文本输入/图像记录不按基础树误配几何）齐备。
#[test]
#[allow(clippy::too_many_lines)] // 内容媒体/输入/滚动/几何/语义在同一打开场景里顺序断言。
fn overlay_content_cpu_resolves_media_input_scroll_geometry_and_semantics() {
    use crate::icons::{IconGlyph, IconSize};
    use crate::image::ImageView;
    use crate::layout::VStack;
    use crate::overlays::{Modal, OpenTrigger};
    use crate::scroll::{ScrollArea, ScrollAxis, ScrollState};
    use crate::typography::TextTone;

    #[derive(Clone)]
    struct PageState {
        input: TextInputState,
        scroll: ScrollState,
        log: Vec<&'static str>,
    }
    fn view(app: &PageState) -> Element<&'static str> {
        let input: Element<&'static str> = TextInput::new(app.input.clone())
            .placeholder("输入")
            .on_change("change")
            .on_submit("submit")
            .on_focus("focus")
            .on_blur("blur")
            .into();
        let icon: Element<&'static str> = Element::from(
            IconGlyph::new(Icon::Info)
                .size(IconSize::Md)
                .tone(TextTone::Primary)
                .accessible_name("提示"),
        );
        let image: Element<&'static str> = Element::from(
            ImageView::new(
                image_source_for_tests("overlay-cpu-20", 8, 8, Some((20.0, 20.0))),
                "示例图",
            )
            .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6))
            .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6)),
        );
        let scroll_content = VStack::<&'static str>::new()
            .child(
                GelvBox::new()
                    .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                    .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8)),
            )
            .child(
                GelvBox::new()
                    .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                    .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8)),
            );
        let scroll: Element<&'static str> = ScrollArea::new(app.scroll.clone())
            .axis(ScrollAxis::Vertical)
            .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
            .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
            .child(scroll_content)
            .into();
        let content = VStack::<&'static str>::new()
            .child(input)
            .child(icon)
            .child(image)
            .child(scroll);
        let modal = Modal::<&'static str>::new("标题", content)
            .open(true)
            .dismiss_on_escape(true)
            .dismiss_on_outside_press(false)
            .on_open_change(|_| "open")
            .on_dismiss(|_| "dismiss");
        Element::from(
            crate::layout::Frame::<&'static str>::column()
                .width(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .height(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .background(crate::tokens::BG_CANVAS)
                .child(modal),
        )
    }
    fn update(app: &mut PageState, message: &'static str, _sender: &MessageSender<&'static str>) {
        app.log.push(message);
    }
    let scroll = ScrollState::new();
    let scroll_id = scroll.handle_id();
    let app = PageState {
        input: TextInputState::single_line(),
        scroll: scroll.clone(),
        log: Vec::new(),
    };
    let sender = MessageSender::new();
    let initial = view(&app);
    initial.validate().expect("初始视图合法");
    check_mountable(&initial).expect("根可挂载");
    let parts = ViewHostParts {
        theme: test_theme(),
        state: app,
        view: Box::new(view),
        update: Box::new(update),
        app_scale: 1.0,
        reduced_motion: ReducedMotion::Full,
        clock: Arc::new(SystemClock::new()),
        initial,
        sender,
    };
    let mut core = RuntimeCore::new(parts);
    let mut io = InputIo::new();
    let now = Duration::ZERO;
    let viewport = GeometrySize::new(400.0, 300.0);
    let drive = |core: &mut RuntimeCore<PageState, &'static str>, io: &mut InputIo| {
        for _ in 0..MAX_MOUNT_PASSES {
            core.evaluate_live(now);
            let theme = core.theme.clone();
            let factory = io.factory(&theme);
            let mut env = io.env();
            let needs = core
                .layout_frame_with(viewport, Some(&factory), now, Some(&mut env))
                .expect("布局帧成功");
            if !needs {
                break;
            }
        }
    };
    drive(&mut core, &mut io);
    // 打开 Modal（与适配层同一顺序：声明同步 → 打开请求测量/定位/焦点提示/complete_open → 对账）。
    let declarations = {
        let current = core.current().expect("当前根");
        crate::overlays_wiring::collect_overlay_declarations(current)
    };
    let anchors = core.overlay_anchors.clone();
    let messages = {
        let (wiring, focus) = (&mut core.overlays, &mut core.focus);
        wiring.sync_declarations(declarations, &anchors, focus)
    };
    for message in messages {
        core.sender.send(message);
    }
    let open_requests = core.overlays.open_requests();
    assert_eq!(open_requests.len(), 1, "未打开的 Modal 发出打开请求");
    let key = open_requests[0].clone();
    let size = core
        .frame()
        .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
        .expect("内容尺寸已测");
    let position = core
        .overlays
        .position_for(&key, size, viewport)
        .expect("Modal 安全区居中可定位");
    let hint = core.overlay_focus_hint(&key);
    assert!(
        hint.initial.is_some(),
        "内容首个可聚焦项（文本输入）作为初始焦点"
    );
    core.overlays.set_focus_hint(&key, hint);
    {
        let (wiring, focus) = (&mut core.overlays, &mut core.focus);
        assert!(wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now));
    }
    core.reconcile_after_overlay(Duration::ZERO);
    drive(&mut core, &mut io);

    let host_rect = core
        .overlays
        .host()
        .info(&key)
        .expect("Modal 条目已登记")
        .position
        .rect;
    let padding = core.theme.snapshot().get(tokens::SPACE_4).dp();
    let scene = core.frame().expect("场景");
    let content = scene.overlay_contents.get(&key).expect("内容场景已构建");
    assert_eq!(content.text_inputs.len(), 1, "内容文本输入场景项");
    assert_eq!(content.icons.len(), 1, "内容图标绘制项已解析");
    assert_eq!(content.image_keys.len(), 1, "内容图像键已收集");
    assert_eq!(
        content.scroll_bars.len(),
        1,
        "内容滚动条层（宿主定位后平移）"
    );
    assert!(
        content.scroll_bars[0].geometry.viewport.origin.x > host_rect.origin.x,
        "滚动条几何按宿主矩形 + 表面内边距换算为窗口坐标"
    );
    let icon_key = format!("overlay:{}/1", key.as_str());
    assert_eq!(content.icons[0].key, icon_key, "内容图标键带 overlay 前缀");
    assert_eq!(
        content.icons[0].color,
        crate::color::resolve(core.theme.snapshot(), tokens::TEXT_PRIMARY),
        "图标 tone 与文字同口径解析"
    );
    let content_root_path = "/0/0";
    let icon_path = "/0/0/1";
    assert!(
        content
            .geometry
            .iter()
            .any(|(path, _)| path == content_root_path),
        "内容根几何读回：{:?}",
        content.geometry
    );
    assert!(
        content.geometry.iter().any(|(path, _)| path == icon_path),
        "内容内图标元素身份路径几何：{:?}",
        content.geometry
    );
    assert!(
        content
            .hit_targets
            .values()
            .any(|id| format!("{id:?}").contains("input-pointer:overlay:")),
        "内容命中映射包含文本输入指针目标"
    );
    // 初始焦点 = 内容里 lowering 顺序最靠前的可聚焦项（文本输入先于 Pressable）。
    let place = core
        .mount
        .text_input_places
        .iter()
        .find(|place| place.tree.as_ref() == Some(&key))
        .cloned()
        .expect("内容文本输入已成为活动挂载");
    assert_eq!(place.key, format!("overlay:{}/0", key.as_str()));
    assert_eq!(
        core.focus_model().focused(),
        Some(&place.focus_id),
        "Modal 打开后初始焦点进入内容文本输入"
    );
    assert!(
        core.frame().expect("场景").text_inputs.is_empty(),
        "基础场景不含内容输入"
    );
    // 内容文本输入的窗口几何 = 宿主矩形 + 表面内边距 + 内容局部原点。
    let local = content.text_inputs[0].origin;
    let window_origin = Point::new(
        host_rect.origin.x + padding + local.x,
        host_rect.origin.y + padding + local.y,
    );
    let focused_input = core.focused_text_input().expect("聚焦输入快照");
    assert!((focused_input.origin.x - window_origin.x).abs() < 0.001);
    assert!((focused_input.origin.y - window_origin.y).abs() < 0.001);
    // 点击内容文本输入 → 命中 TextInput；键入字符 → on_change 消息 → update 记录。
    let click_at = Point::new(window_origin.x + 6.0, window_origin.y + 10.0);
    let down_hit = core.pointer_hit_at(click_at).expect("内容文本输入命中");
    assert_eq!(down_hit.style, PointerStyle::TextInput);
    let mut env = io.env();
    let _ = core.handle_pointer_with(
        PointerEvent::Down {
            position: click_at,
            button: PointerButton::Primary,
            hit: Some(down_hit),
        },
        now,
        Some(&mut env),
    );
    let up_hit = core.pointer_hit_at(click_at);
    let mut env = io.env();
    let _ = core.handle_pointer_with(
        PointerEvent::Up {
            position: click_at,
            button: PointerButton::Primary,
            hit: up_hit,
        },
        now,
        Some(&mut env),
    );
    drive(&mut core, &mut io);
    {
        let mut env = io.env();
        let _ = core.handle_key_with(KeyEvent::press(Key::Character('a')), now, Some(&mut env));
    }
    let _ = core.step(now).expect("消息批处理成功");
    drive(&mut core, &mut io);
    assert_eq!(core.state().expect("状态").input.text(), "a");
    assert!(
        core.state().expect("状态").log.contains(&"change"),
        "on_change 消息入队并由 update 记录：{:?}",
        core.state().expect("状态").log
    );
    // 内容内图像叶已换成窗口坐标的 Stage 项（宿主定位后）。
    let stage_image = core
        .image_items()
        .iter()
        .find(|item| item.key.starts_with("overlay:"))
        .expect("内容图像 Stage 项");
    assert_eq!(stage_image.key, format!("overlay:{}/2", key.as_str()));
    assert!(
        stage_image.border_box.origin.x >= host_rect.origin.x + padding,
        "内容图像盒按宿主矩形 + 内边距换算为窗口坐标"
    );
    // 内容滚动帧并入全局滚动帧（排在基础树之后），滚轮在该区域滚动。
    let frame = core
        .scroll_frames
        .iter()
        .find(|frame| frame.state.handle_id() == scroll_id)
        .expect("内容滚动帧");
    let wheel_point = Point::new(
        frame.visible_rect.origin.x + frame.visible_rect.size.width / 2.0,
        frame.visible_rect.origin.y + frame.visible_rect.size.height / 2.0,
    );
    assert!(
        core.scroll_wheel(wheel_point, Point::new(0.0, 40.0), 1.0, now),
        "内容滚动区域消费滚轮"
    );
    assert!(
        scroll.offset().y > 0.0,
        "内容滚动偏移更新：{:?}",
        scroll.offset()
    );
    // 语义记录：内容文本输入/图像带 overlay 前缀且不按基础树误配几何；内容图标记录带相对 laid 路径。
    let records = core.semantic_records();
    let input_record = records
        .iter()
        .find(|record| {
            matches!(record.kind, SemanticRecordKind::TextInput(_))
                && record.key.starts_with("overlay:")
        })
        .expect("内容文本输入语义记录");
    assert!(
        input_record.rect.is_none(),
        "内容文本输入几何由语义树侧映射"
    );
    assert_eq!(input_record.key, format!("overlay:{}/0", key.as_str()));
    let image_record = records
        .iter()
        .find(|record| {
            matches!(record.kind, SemanticRecordKind::Image { .. })
                && record.key.starts_with("overlay:")
        })
        .expect("内容图像语义记录");
    assert!(image_record.rect.is_none());
    let icon_records = core.icon_semantic_records();
    let icon_record = icon_records
        .iter()
        .find(|record| record.key.starts_with("overlay:"))
        .expect("内容信息性图标语义记录");
    assert_eq!(icon_record.key, icon_key);
    assert_eq!(icon_record.name, "提示");
    assert!(
        icon_record.laid_path.is_some(),
        "记录布局后的相对 laid 路径"
    );
    assert!(icon_record.rect.size.width > 0.0);
}
/// 浮层内容内 ScrollArea 焦点目标：带浮层作用域、参与 Modal 陷阱 Tab 循环与顺序；内容内 Pressable 焦点变化
/// 按 reveal_rect 最小滚入；宿主首帧定位后的单次布局即挂载内容图像窗口项与内容滚动帧/目标。
#[test]
#[allow(clippy::too_many_lines)]
fn overlay_content_scroll_target_scope_trap_reveal_and_first_layout_mount() {
    use crate::image::ImageView;
    use crate::layout::{Frame, VStack};
    use crate::overlays::{Modal, OpenTrigger};
    use crate::scroll::{ScrollArea, ScrollAxis, ScrollState};

    #[derive(Clone)]
    struct PageState {
        scroll: ScrollState,
    }
    fn view(app: &PageState) -> Element<&'static str> {
        let mut column = VStack::<&'static str>::new();
        for index in 0..4 {
            column = column.child(
                Pressable::new(move |_state: InteractionState| -> Element<&'static str> {
                    Element::from(
                        GelvBox::new()
                            .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_9))
                            .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6))
                            .background(crate::tokens::BG_RAISED),
                    )
                })
                .name(format!("按钮 {index}"))
                .role(Role::Button)
                .on_press("press"),
            );
        }
        let scroll: Element<&'static str> = ScrollArea::new(app.scroll.clone())
            .axis(ScrollAxis::Vertical)
            .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
            .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
            .child(column)
            .into();
        let image: Element<&'static str> = Element::from(
            ImageView::new(
                image_source_for_tests("overlay-scroll-cpu-image", 8, 8, Some((20.0, 20.0))),
                "示例图",
            )
            .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6))
            .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_6)),
        );
        let content = VStack::<&'static str>::new().child(scroll).child(image);
        let modal = Modal::<&'static str>::new("标题", content)
            .open(true)
            .dismiss_on_escape(true)
            .dismiss_on_outside_press(false)
            .on_open_change(|_| "open")
            .on_dismiss(|_| "dismiss");
        Element::from(
            Frame::<&'static str>::column()
                .width(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .height(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .background(crate::tokens::BG_CANVAS)
                .child(modal),
        )
    }
    fn update(_app: &mut PageState, _message: &'static str, _sender: &MessageSender<&'static str>) {
    }
    let scroll = ScrollState::new();
    let scroll_id = scroll.handle_id();
    let state = PageState {
        scroll: scroll.clone(),
    };
    let (mut core, _sender) = core_with(state, view, update);
    let now = Duration::ZERO;
    let viewport = GeometrySize::new(400.0, 300.0);
    let drive = |core: &mut RuntimeCore<PageState, &'static str>| {
        for _ in 0..MAX_MOUNT_PASSES {
            core.evaluate_live(now);
            let needs = core.layout_frame(viewport, None, now).expect("布局帧成功");
            if !needs {
                break;
            }
        }
    };
    drive(&mut core);
    assert!(
        core.image_items()
            .iter()
            .all(|item| !item.key.starts_with("overlay:")),
        "宿主未定位时首轮布局不挂载内容图像"
    );
    // 打开 Modal（与适配层同一顺序：声明同步 → 打开请求测量/定位/焦点提示/complete_open → 对账）。
    let declarations = {
        let current = core.current().expect("当前根");
        crate::overlays_wiring::collect_overlay_declarations(current)
    };
    let anchors = core.overlay_anchors.clone();
    let messages = {
        let (wiring, focus) = (&mut core.overlays, &mut core.focus);
        wiring.sync_declarations(declarations, &anchors, focus)
    };
    for message in messages {
        core.sender.send(message);
    }
    let open_requests = core.overlays.open_requests();
    assert_eq!(open_requests.len(), 1, "未打开的 Modal 发出打开请求");
    let key = open_requests[0].clone();
    let size = core
        .frame()
        .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
        .expect("内容尺寸已测");
    let position = core
        .overlays
        .position_for(&key, size, viewport)
        .expect("Modal 安全区居中可定位");
    let hint = core.overlay_focus_hint(&key);
    assert!(hint.initial.is_some(), "内容首个可聚焦目标作为初始焦点");
    core.overlays.set_focus_hint(&key, hint);
    {
        let (wiring, focus) = (&mut core.overlays, &mut core.focus);
        assert!(wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now));
    }
    core.reconcile_after_overlay(now);
    // 首帧路径：宿主定位后只补跑一次布局（适配层 render 的补跑轮），内容图像/滚动帧/滚动目标即挂载。
    core.evaluate_live(now);
    core.layout_frame(viewport, None, now)
        .expect("首帧补跑布局成功");
    let content_prefix = format!("overlay:{}", key.as_str());
    assert!(
        core.image_items()
            .iter()
            .any(|item| item.key.starts_with(&content_prefix)),
        "首帧补跑布局后内容图像项已以窗口坐标挂载"
    );
    assert!(
        core.scroll_frames
            .iter()
            .any(|frame| frame.state.handle_id() == scroll_id && frame.overlay),
        "首帧补跑布局后内容滚动帧并入全局"
    );
    let scope = overlay_scope_id(&key);
    let scroll_target = core
        .focus_model()
        .target(&scroll_focus_id(scroll_id))
        .expect("滚动目标已注册");
    assert_eq!(
        scroll_target.scope_id(),
        Some(&scope),
        "滚动目标带浮层作用域"
    );
    assert!(scroll_target.is_tab_stop(), "滚动目标是 Tab 停靠点");
    drive(&mut core);
    // 陷阱 Tab 顺序：内容 Pressable（声明顺序）→ 滚动目标；从首个按钮出发逐次 Tab 观察最小滚入。
    let pressables: Vec<String> = core
        .mount
        .seen_targets
        .iter()
        .filter(|target| {
            target.starts_with(&format!("{content_prefix}/"))
                && core
                    .mount
                    .targets
                    .get(*target)
                    .is_some_and(|entry| entry.kind == TargetKind::Pressable)
        })
        .cloned()
        .collect();
    assert_eq!(pressables.len(), 4, "内容内四个按钮目标：{pressables:?}");
    let focus_id_of = |core: &RuntimeCore<PageState, &'static str>, target: &str| {
        core.mount
            .targets
            .get(target)
            .expect("目标存在")
            .focus_id
            .clone()
    };
    assert_eq!(
        core.focus_model().focused(),
        Some(&focus_id_of(&core, &pressables[0])),
        "初始焦点=内容首个按钮"
    );
    let tab = |core: &mut RuntimeCore<PageState, &'static str>| {
        let _ = core.handle_key(KeyEvent::press(Key::Tab), now);
        drive(core);
    };
    tab(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&focus_id_of(&core, &pressables[1])),
        "Tab 1 → 按钮 1"
    );
    assert!(
        scroll.offset().y.abs() < 0.01,
        "按钮 1 已可见不滚动：{}",
        scroll.offset().y
    );
    tab(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&focus_id_of(&core, &pressables[2]))
    );
    assert!(
        (scroll.offset().y - 24.0).abs() < 0.01,
        "按钮 2 最小滚入 offset=24：{}",
        scroll.offset().y
    );
    tab(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&focus_id_of(&core, &pressables[3]))
    );
    assert!(
        (scroll.offset().y - 48.0).abs() < 0.01,
        "按钮 3 最小滚入 offset=48：{}",
        scroll.offset().y
    );
    tab(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&scroll_focus_id(scroll_id)),
        "Tab 进入内容滚动区域目标"
    );
    assert!(
        (scroll.offset().y - 48.0).abs() < 0.01,
        "滚动目标获得焦点不改变偏移"
    );
    // 焦点在滚动目标上：方向键交给滚动运行时（ArrowUp 上滚）。
    let _ = core.handle_key(KeyEvent::press(Key::ArrowUp), now);
    assert!(
        scroll.offset().y < 48.0 - 0.01,
        "滚动目标上的方向键滚动内容：{}",
        scroll.offset().y
    );
    drive(&mut core);
    // 陷阱内从滚动目标 Tab 回到首个按钮，且滚入把按钮 0 带回视口（offset → 0）。
    tab(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&focus_id_of(&core, &pressables[0])),
        "Tab 在模态陷阱内回到首个按钮"
    );
    assert!(
        scroll.offset().y.abs() < 0.01,
        "回到按钮 0 时最小滚入回到顶部：{}",
        scroll.offset().y
    );
    // 陷阱内从首个按钮 Shift+Tab 逆序到最后一个停靠点（滚动目标）。
    let _ = core.handle_key(
        KeyEvent::press(Key::Tab).with_modifiers(crate::focus::Modifiers::SHIFT),
        now,
    );
    drive(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&scroll_focus_id(scroll_id)),
        "Shift+Tab 逆序回到滚动目标"
    );
}

/// 浮层内容内 SplitPane：几何/锚定/焦点目标（带浮层作用域）/键盘调整与指针命中拖拽都按内容 laid 树工作；
/// 分隔条几何读回 <SplitPane 路径>#divider（内容局部），键盘/拖拽调整改变共享比例并产生 on_resize。
#[test]
#[allow(clippy::too_many_lines)]
fn overlay_content_split_pane_keyboard_and_pointer_drag() {
    use crate::layout::{Frame, SplitDirection, SplitPane, SplitRatio, SplitState};
    use crate::overlays::{Modal, OpenTrigger};

    #[derive(Clone)]
    struct PageState {
        split: SplitState,
        log: Vec<&'static str>,
    }
    fn pane_button(label: &str) -> Element<&'static str> {
        Element::from(
            Pressable::new(|_state: InteractionState| -> Element<&'static str> {
                Element::from(
                    GelvBox::new()
                        .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_5))
                        .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_5))
                        .background(crate::tokens::BG_RAISED),
                )
            })
            .name(label.to_owned())
            .role(Role::Button)
            .on_press("press"),
        )
    }
    fn view(app: &PageState) -> Element<&'static str> {
        // 默认最小窗格是 SPACE_7（32dp）：内容区 96dp、usable 95dp 时第一窗格上限只有 63dp，
        // 键盘右移一步（47.5 → 63.5 被夹到上限 63）就已饱和，后续右拖不可能再增大。把最小窗格设为
        // SPACE_3（8dp），使本场景按注释的 50% → 63.5/95 展开并保留继续右拖增大的空间。
        let split: Element<&'static str> = Element::from(
            SplitPane::new(SplitDirection::Horizontal, app.split.clone())
                .first(pane_button("甲"))
                .second(pane_button("乙"))
                .min_first(crate::tokens::SPACE_3)
                .min_second(crate::tokens::SPACE_3)
                .on_resize("resize")
                .on_reset("reset")
                .divider_name("调整分栏"),
        );
        let content: Element<&'static str> = Element::from(
            Frame::<&'static str>::column()
                .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10))
                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
                .child(split),
        );
        let modal = Modal::<&'static str>::new("分栏", content)
            .open(true)
            .dismiss_on_escape(true)
            .dismiss_on_outside_press(false)
            .on_open_change(|_| "open")
            .on_dismiss(|_| "dismiss");
        Element::from(
            Frame::<&'static str>::column()
                .width(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .height(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .background(crate::tokens::BG_CANVAS)
                .child(modal),
        )
    }
    fn update(app: &mut PageState, message: &'static str, _sender: &MessageSender<&'static str>) {
        app.log.push(message);
    }
    let split = SplitState::new(SplitRatio::HALF);
    let state = PageState {
        split: split.clone(),
        log: Vec::new(),
    };
    let (mut core, _sender) = core_with(state, view, update);
    let now = Duration::ZERO;
    let viewport = GeometrySize::new(400.0, 300.0);
    let drive = |core: &mut RuntimeCore<PageState, &'static str>| {
        for _ in 0..MAX_MOUNT_PASSES {
            core.evaluate_live(now);
            let needs = core.layout_frame(viewport, None, now).expect("布局帧成功");
            if !needs {
                break;
            }
        }
    };
    drive(&mut core);
    let declarations = {
        let current = core.current().expect("当前根");
        crate::overlays_wiring::collect_overlay_declarations(current)
    };
    let anchors = core.overlay_anchors.clone();
    let messages = {
        let (wiring, focus) = (&mut core.overlays, &mut core.focus);
        wiring.sync_declarations(declarations, &anchors, focus)
    };
    for message in messages {
        core.sender.send(message);
    }
    let open_requests = core.overlays.open_requests();
    assert_eq!(open_requests.len(), 1);
    let key = open_requests[0].clone();
    let size = core
        .frame()
        .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
        .expect("内容尺寸已测");
    let position = core
        .overlays
        .position_for(&key, size, viewport)
        .expect("Modal 定位");
    let hint = core.overlay_focus_hint(&key);
    core.overlays.set_focus_hint(&key, hint);
    {
        let (wiring, focus) = (&mut core.overlays, &mut core.focus);
        assert!(wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now));
    }
    core.reconcile_after_overlay(now);
    drive(&mut core);
    let content_prefix = format!("overlay:{}", key.as_str());
    let host_rect = core
        .overlays
        .host()
        .info(&key)
        .expect("Modal 条目已登记")
        .position
        .rect;
    let padding = core.theme.snapshot().get(tokens::SPACE_4).dp();
    let scene = core.frame().expect("场景");
    let content = scene.overlay_contents.get(&key).expect("内容场景已构建");
    let divider_geometry = content
        .geometry
        .iter()
        .find(|(path, _)| path == "/0/0/0#divider")
        .map(|(_, rect)| *rect)
        .expect("内容内分隔条几何读回 /0/0/0#divider");
    assert!(
        divider_geometry.size.height > 0.0,
        "分隔条几何有效：{divider_geometry:?}"
    );
    // 分隔条目标：活动、带浮层作用域与所属内容树，注册到焦点模型（陷阱内的分隔条 Tab 停靠点）。
    let (divider_focus_id, divider_pointer_id, divider_active, divider_tree, divider_scope) = core
        .mount
        .targets
        .values()
        .find(|entry| {
            entry.kind == TargetKind::SplitDivider && entry.key.starts_with(&content_prefix)
        })
        .map(|entry| {
            (
                entry.focus_id.clone(),
                entry.pointer_id.clone(),
                entry.active,
                entry.tree.clone(),
                entry.scope.clone(),
            )
        })
        .expect("内容内分隔条目标已登记");
    assert!(divider_active, "内容内分隔条目标活动");
    assert_eq!(divider_tree.as_ref(), Some(&key), "分隔条目标带所属内容树");
    assert_eq!(
        divider_scope.as_ref(),
        Some(&overlay_scope_id(&key)),
        "分隔条目标带浮层作用域"
    );
    let pressables: Vec<String> = core
        .mount
        .seen_targets
        .iter()
        .filter(|target| {
            target.starts_with(&format!("{content_prefix}/"))
                && core
                    .mount
                    .targets
                    .get(*target)
                    .is_some_and(|entry| entry.kind == TargetKind::Pressable)
        })
        .cloned()
        .collect();
    assert_eq!(
        pressables.len(),
        2,
        "两个窗格各一个按钮目标：{pressables:?}"
    );
    let focus_id_of = |core: &RuntimeCore<PageState, &'static str>, target: &str| {
        core.mount
            .targets
            .get(target)
            .expect("目标存在")
            .focus_id
            .clone()
    };
    assert_eq!(
        core.focus_model().focused(),
        Some(&focus_id_of(&core, &pressables[0])),
        "初始焦点 = 内容里 lowering 顺序最靠前的可聚焦 Pressable（甲）"
    );
    // Tab：甲 → 乙 → 陷阱回绕到分隔条（分隔条在 lowering 中先于窗格子项登记）。
    let _ = core.handle_key(KeyEvent::press(Key::Tab), now);
    drive(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&focus_id_of(&core, &pressables[1])),
        "Tab → 乙"
    );
    let _ = core.handle_key(KeyEvent::press(Key::Tab), now);
    drive(&mut core);
    assert_eq!(
        core.focus_model().focused(),
        Some(&divider_focus_id),
        "Tab 在陷阱内回绕到内容分隔条"
    );
    // 键盘调整：ArrowRight 步进 +16dp（内容区 96dp、usable 95dp；50% → 63.5/95）。
    let before = split.first_fraction();
    let _ = core.handle_key(KeyEvent::press(Key::ArrowRight), now);
    core.step(now).expect("on_resize 消息批次");
    drive(&mut core);
    assert!(
        (split.first_fraction() - (47.5 + 16.0) / 95.0).abs() < 0.01,
        "ArrowRight 调整内容内 SplitPane：{}",
        split.first_fraction()
    );
    assert!(
        core.state().expect("状态").log.contains(&"resize"),
        "on_resize 消息经 update"
    );
    let after_key = split.first_fraction();
    assert!(after_key > before);
    // 重建后场景的分隔条几何随比例移动（内容局部坐标）。
    let scene = core.frame().expect("场景");
    let moved_geometry = scene
        .overlay_contents
        .get(&key)
        .expect("内容场景")
        .geometry
        .iter()
        .find(|(path, _)| path == "/0/0/0#divider")
        .map(|(_, rect)| *rect)
        .expect("分隔条几何");
    assert!(
        moved_geometry.origin.x > divider_geometry.origin.x + 1.0,
        "分隔条几何随键盘调整右移：{divider_geometry:?} → {moved_geometry:?}"
    );
    // 指针命中：窗口坐标 = 宿主矩形 + 表面内边距 + 内容局部命中矩形；命中给出可拖拽分隔条目标。
    let divider_point = Point::new(
        host_rect.origin.x + padding + moved_geometry.origin.x + moved_geometry.size.width / 2.0,
        host_rect.origin.y + padding + moved_geometry.origin.y + moved_geometry.size.height / 2.0,
    );
    let divider_hit = core
        .pointer_hit_at(divider_point)
        .expect("内容内分隔条命中");
    assert!(
        divider_hit.draggable && !divider_hit.activation,
        "分隔条命中可拖拽不计激活"
    );
    assert_eq!(
        divider_hit.target, divider_pointer_id,
        "命中目标 = 内容分隔条指针 ID"
    );
    // 拖拽：按下捕获 → 右移 8dp → 比例增加 → 帧末 flush 后入队 on_resize。
    core.handle_pointer(
        PointerEvent::Down {
            position: divider_point,
            button: PointerButton::Primary,
            hit: Some(divider_hit),
        },
        now,
    );
    let moved = Point::new(divider_point.x + 8.0, divider_point.y);
    core.handle_pointer(
        PointerEvent::Move {
            position: moved,
            hit: core.pointer_hit_at(moved),
        },
        now,
    );
    assert!(
        split.first_fraction() > after_key + 0.05,
        "拖动内容内分隔条改变比例：{}",
        split.first_fraction()
    );
    core.flush_outgoing();
    core.step(now).expect("on_resize 消息批次");
    core.handle_pointer(
        PointerEvent::Up {
            position: moved,
            button: PointerButton::Primary,
            hit: None,
        },
        now,
    );
    drive(&mut core);
    assert!(
        core.state()
            .expect("状态")
            .log
            .iter()
            .filter(|line| **line == "resize")
            .count()
            >= 2,
        "键盘与拖拽各产生 on_resize：{:?}",
        core.state().expect("状态").log
    );
}
