//! 文本输入滚动跟随、多行提交、部分更新与句柄切换的单元测试。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
#[allow(clippy::too_many_lines)] // 行数高度（固定/自动增高/无约束）与滚动区域内焦点滚入的顺序场景。
fn text_input_cpu_rows_height_and_focus_reveal_in_scroll_area() {
    let now = Duration::ZERO;
    let theme = test_theme();
    let line_height =
        crate::typography::resolve_text_style(&theme, TextRole::Body, TextTone::Primary)
            .line_height;
    assert!(line_height > 0.0, "真实主题正文行高必须可解析");
    let mut io = InputIo::new();
    // 1) TextAreaHeight → TextInput::min_rows/max_rows：高度 = 行数 × 主题行高（组件层不读裸像素）。
    #[derive(Clone)]
    struct RowsApp {
        state: TextInputState,
        min: Option<u8>,
        max: Option<u8>,
    }
    fn rows_view(app: &RowsApp) -> Element<&'static str> {
        let mut input = TextInput::<&'static str>::new(app.state.clone());
        if let Some(min) = app.min {
            input = input.min_rows(min);
        }
        if let Some(max) = app.max {
            input = input.max_rows(max);
        }
        input.into()
    }
    fn rows_update(
        _state: &mut RowsApp,
        _message: &'static str,
        _sender: &MessageSender<&'static str>,
    ) {
    }
    fn rows_height(app: RowsApp, io: &mut InputIo) -> f64 {
        let now = Duration::ZERO;
        let (mut core, _sender) = core_with(app, rows_view, rows_update);
        for _ in 0..MAX_MOUNT_PASSES {
            core.evaluate_live(now);
            let theme = core.theme.clone();
            let factory = io.factory(&theme);
            let mut env = io.env();
            let needs = core
                .layout_frame_with(
                    GeometrySize::new(400.0, 300.0),
                    Some(&factory),
                    now,
                    Some(&mut env),
                )
                .expect("行数布局");
            if !needs {
                break;
            }
        }
        core.frame()
            .expect("场景")
            .laid
            .geometry
            .border_box
            .size
            .height
    }
    let text = |lines: &[&str]| {
        let state = TextInputState::multiline();
        state.set_text(lines.join("\n"));
        state
    };
    let fixed = rows_height(
        RowsApp {
            state: text(&["一", "二"]),
            min: Some(3),
            max: Some(3),
        },
        &mut io,
    );
    assert!(
        (fixed - 3.0 * line_height).abs() < 1e-6,
        "固定 3 行高度 = 3×行高（{line_height}）：{fixed}"
    );
    let min_clamped = rows_height(
        RowsApp {
            state: text(&["一", "二"]),
            min: Some(2),
            max: Some(4),
        },
        &mut io,
    );
    assert!(
        (min_clamped - 2.0 * line_height).abs() < 1e-6,
        "自动增高 2..4 行、2 行内容 = 2×行高：{min_clamped}"
    );
    let max_clamped = rows_height(
        RowsApp {
            state: text(&["一", "二", "三", "四", "五"]),
            min: Some(2),
            max: Some(4),
        },
        &mut io,
    );
    assert!(
        (max_clamped - 4.0 * line_height).abs() < 1e-6,
        "自动增高 2..4 行、5 行内容 = 4×行高（超出裁到上限）：{max_clamped}"
    );
    let hug = rows_height(
        RowsApp {
            state: text(&["一", "二"]),
            min: None,
            max: None,
        },
        &mut io,
    );
    assert!(
        (hug - 2.0 * line_height).abs() < 1e-6,
        "未设行数范围保持按内容行数：{hug}"
    );
    // 2) 焦点滚入：ScrollArea（视口 40×64dp）内 5 个单行输入；键盘焦点进入最末输入 → 祖先滚动链
    //    最小必要下滚使其光标可见；回到第一个输入后滚回使光标可见（不居中）。
    #[derive(Clone)]
    struct ScrollApp {
        scroll: crate::scroll::ScrollState,
        inputs: Vec<TextInputState>,
        log: Vec<&'static str>,
    }
    fn scroll_view(app: &ScrollApp) -> Element<&'static str> {
        let mut content = crate::layout::VStack::<&'static str>::new().width(
            crate::box_model::SizeRule::fill(crate::box_model::FillWeight::ONE),
        );
        for input in &app.inputs {
            content =
                content.child(TextInput::<&'static str>::new(input.clone()).on_focus("focus"));
        }
        crate::scroll::ScrollArea::<&'static str>::new(app.scroll.clone())
            .axis(crate::scroll::ScrollAxis::Vertical)
            .width(crate::box_model::SizeRule::fixed(tokens::SPACE_10))
            .height(crate::box_model::SizeRule::fixed(tokens::SPACE_9))
            .child(content)
            .into()
    }
    fn scroll_update(
        state: &mut ScrollApp,
        message: &'static str,
        _sender: &MessageSender<&'static str>,
    ) {
        state.log.push(message);
    }
    let inputs: Vec<TextInputState> = (0..5)
        .map(|index| {
            let state = TextInputState::single_line();
            state.set_text(format!("输入{index}"));
            state
        })
        .collect();
    let (mut core, _sender) = core_with(
        ScrollApp {
            scroll: crate::scroll::ScrollState::new(),
            inputs,
            log: Vec::new(),
        },
        scroll_view,
        scroll_update,
    );
    settle_input(&mut core, &mut io, now);
    let viewport_height = core
        .scroll_frames
        .first()
        .expect("滚动区域挂载")
        .geometry
        .viewport
        .size
        .height;
    assert!(viewport_height > 0.0 && viewport_height < 5.0 * line_height);
    assert_eq!(core.state().expect("状态").scroll.offset().y, 0.0);
    let owners: Vec<u64> = core
        .mount
        .text_inputs
        .slots()
        .iter()
        .map(|slot| slot.owner)
        .collect();
    assert_eq!(owners.len(), 5);
    let last = text_input_focus_id(owners[4]);
    assert!(core.focus_for_tests(&last, crate::focus::FocusCause::Keyboard));
    settle_input(&mut core, &mut io, now);
    let offset = core.state().expect("状态").scroll.offset().y;
    assert!(
        offset > 0.0,
        "焦点进入滚动区域底部的文本输入后滚入（offset={offset}）"
    );
    let expected_max = 5.0 * line_height - viewport_height;
    assert!(
        (offset - expected_max).abs() < 1.0,
        "最小必要滚入到最末输入的光标（offset={offset}，上限约 {expected_max}）"
    );
    assert_eq!(core.state().expect("状态").log, vec!["focus"]);
    // 焦点回到第一个输入：滚回使其光标可见（最小必要，不居中）。
    let first = text_input_focus_id(owners[0]);
    assert!(core.focus_for_tests(&first, crate::focus::FocusCause::Keyboard));
    settle_input(&mut core, &mut io, now);
    let offset = core.state().expect("状态").scroll.offset().y;
    assert!(
        offset.abs() < 1.0,
        "回到顶部输入后滚回顶部（offset={offset}）"
    );
    let _ = theme;
}

#[test]
fn text_input_cpu_multiline_primary_enter_submits_once_without_newline() {
    use crate::focus::Modifiers;
    let now = Duration::ZERO;
    let state = TextInputState::multiline();
    state.set_text("正文");
    #[derive(Clone)]
    struct SubmitApp {
        state: TextInputState,
        log: Vec<&'static str>,
    }
    fn submit_view(app: &SubmitApp) -> Element<&'static str> {
        crate::layout::VStack::<&'static str>::new()
            .child(Element::from(Text::label("正文")).semantic_id("label"))
            .child(
                TextInput::<&'static str>::new(app.state.clone())
                    .semantic_id("input")
                    .labelled_by("label")
                    .on_change("change")
                    .on_submit("submit")
                    .on_focus("focus")
                    .on_blur("blur"),
            )
            .into()
    }
    fn submit_update(
        state: &mut SubmitApp,
        message: &'static str,
        _sender: &MessageSender<&'static str>,
    ) {
        state.log.push(message);
    }
    let (mut core, _sender) = core_with(
        SubmitApp {
            state: state.clone(),
            log: Vec::new(),
        },
        submit_view,
        submit_update,
    );
    let mut io = InputIo::new();
    settle_input(&mut core, &mut io, now);
    let owner = core.mount.text_inputs.slots()[0].owner;
    assert!(core.focus_for_tests(
        &text_input_focus_id(owner),
        crate::focus::FocusCause::Keyboard
    ));
    settle_input(&mut core, &mut io, now);
    // 普通 Enter：多行插入换行，不提交。
    {
        let mut env = io.env();
        let _ = core.handle_key_with(KeyEvent::press(Key::Enter), now, Some(&mut env));
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(state.text(), "正文\n");
    assert_eq!(
        core.state().expect("状态").log,
        vec!["focus", "change"],
        "多行普通 Enter 只发 on_change"
    );
    // 主修饰键+Enter：on_submit 一次，不插入换行、不改文本、不发 on_change。
    {
        let mut env = io.env();
        let _ = core.handle_key_with(
            KeyEvent::press(Key::Enter).with_modifiers(Modifiers::PRIMARY),
            now,
            Some(&mut env),
        );
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(state.text(), "正文\n", "Ctrl+Enter 不插入换行");
    assert_eq!(
        core.state().expect("状态").log,
        vec!["focus", "change", "submit"],
        "Ctrl+Enter 显式提交一次"
    );
    let _ = core;
}

#[test]
#[allow(clippy::too_many_lines)] // 高度/最大偏移/光标跟随/滚轮/内容收敛按一条场景顺序展开。
fn text_input_cpu_text_area_internal_scroll_follows_caret_and_wheel() {
    use crate::focus::Modifiers;
    let now = Duration::ZERO;
    let theme = test_theme();
    let line_height =
        crate::typography::resolve_text_style(&theme, TextRole::Body, TextTone::Primary)
            .line_height;
    assert!(line_height > 0.0);
    let state = TextInputState::multiline();
    state.set_text("一\n二\n三\n四\n五\n六");
    #[derive(Clone)]
    struct AreaApp {
        state: TextInputState,
    }
    fn area_view(app: &AreaApp) -> Element<&'static str> {
        TextInput::<&'static str>::new(app.state.clone())
            .min_rows(2)
            .max_rows(3)
            .into()
    }
    fn area_update(
        _state: &mut AreaApp,
        _message: &'static str,
        _sender: &MessageSender<&'static str>,
    ) {
    }
    let mut io = InputIo::new();
    let (mut core, _sender) = core_with(
        AreaApp {
            state: state.clone(),
        },
        area_view,
        area_update,
    );
    settle_input(&mut core, &mut io, now);
    let owner = core.mount.text_inputs.slots()[0].owner;
    let clip = core.frame().expect("场景").text_inputs[0].clip;
    assert!(
        (clip.size.height - 3.0 * line_height).abs() < 1e-6,
        "固定 3 行上限时输入内容盒高 = 3×行高：{}",
        clip.size.height
    );
    let scroll = core
        .mount
        .text_input_scroll
        .get(&owner)
        .expect("多行输入内部滚动句柄")
        .clone();
    assert_eq!(scroll.axis(), crate::scroll::ScrollAxis::Vertical);
    assert!(
        (scroll.max_offset().y - 3.0 * line_height).abs() < 1e-6,
        "6 行内容在 3 行视口内最大内部偏移 = 3×行高：{}",
        scroll.max_offset().y
    );
    assert!(scroll.offset().y.abs() < 1e-9, "未聚焦不自动滚动");
    assert!(
        (scroll.viewport().height - 3.0 * line_height).abs() < 1e-6,
        "内部滚动视口高 = 可见内容盒高"
    );
    // 聚焦后 Ctrl+End 到文末：光标跟随，内部偏移滚到底（最小必要，不居中）。
    assert!(core.focus_for_tests(
        &text_input_focus_id(owner),
        crate::focus::FocusCause::Keyboard
    ));
    settle_input(&mut core, &mut io, now);
    {
        let mut env = io.env();
        let _ = core.handle_key_with(
            KeyEvent::press(Key::End).with_modifiers(Modifiers::PRIMARY),
            now,
            Some(&mut env),
        );
    }
    settle_input(&mut core, &mut io, now);
    let bottom = scroll.offset().y;
    assert!(
        (bottom - scroll.max_offset().y).abs() < 1.0,
        "Ctrl+End 后内部偏移滚到底：{bottom} / {}",
        scroll.max_offset().y
    );
    let placement = core.frame().expect("场景").text_inputs[0].clone();
    let place_origin = core.mount.text_input_places[0].origin;
    assert!(
        (placement.origin.y - (place_origin.y - bottom)).abs() < 1e-9,
        "文本放置原点减去内部滚动偏移：{} vs {}",
        placement.origin.y,
        place_origin.y - bottom
    );
    // 滚轮向上两行：内部偏移减少 2×行高（指针在输入内容区内）。
    let point = Point::new(
        place_origin.x + core.mount.text_input_places[0].content_width / 2.0,
        place_origin.y + clip.size.height / 2.0,
    );
    let changed = core.scroll_wheel(point, Point::new(0.0, -2.0 * line_height), 1.0, now);
    assert!(changed, "滚轮滚动内部文本输入改变偏移");
    assert!(
        (scroll.offset().y - (bottom - 2.0 * line_height)).abs() < 1.0,
        "滚轮向上两行：{} -> {}",
        bottom,
        scroll.offset().y
    );
    // 继续滚到顶后夹在 0（无外层滚动区域时不产生负偏移）。
    let _ = core.scroll_wheel(point, Point::new(0.0, -1000.0), 1.0, now);
    assert!(scroll.offset().y.abs() < 1e-9, "滚到顶后偏移夹在 0");
    // 内容缩短到不足 3 行：指标收敛、偏移夹回 0（外框高度不随内容增长）。
    state.set_text("一\n二");
    settle_input(&mut core, &mut io, now);
    assert!(scroll.offset().y.abs() < 1e-9, "内容缩短后偏移夹回 0");
    assert!(
        scroll.max_offset().y.abs() < 1e-9,
        "2 行内容不足视口时无内部可滚量：{}",
        scroll.max_offset().y
    );
    assert!(
        (core.frame().expect("场景").text_inputs[0].clip.size.height - 2.0 * line_height).abs()
            < 1e-6,
        "AutoGrow 内容减少后回落到最小 2 行（外框随之收缩）"
    );
}

#[test]
fn text_input_cpu_new_handle_after_mode_switch_refocuses_on_click() {
    let now = Duration::ZERO;
    let (mut core, sender) = core_with(InputApp::single(""), input_view, input_update);
    let mut io = InputIo::new();
    settle_input(&mut core, &mut io, now);
    click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
    settle_input(&mut core, &mut io, now);
    assert!(core.frame().expect("场景").text_inputs[0].focused);
    // 切换成新的多行句柄（等价于 UI 的 Mode 切换触发 rebuild）：旧焦点目标移除、新输入不继承焦点。
    if let Some(state) = core.state.as_mut() {
        state.input = TextInputState::multiline();
    }
    sender.send("rebuild");
    settle_input(&mut core, &mut io, now);
    let scene = core.frame().expect("切换后场景");
    assert_eq!(scene.text_inputs.len(), 1);
    assert!(!scene.text_inputs[0].focused, "新句柄不继承旧焦点");
    assert_eq!(
        core.focus_model().focused(),
        None,
        "旧焦点目标移除后焦点回退为空"
    );
    // 再次点击聚焦新输入并键入。
    click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
    settle_input(&mut core, &mut io, now);
    assert!(
        core.frame().expect("场景").text_inputs[0].focused,
        "点击重新聚焦"
    );
    {
        let mut env = io.env();
        let _ = core.handle_key_with(KeyEvent::press(Key::Character('a')), now, Some(&mut env));
        let mut env = io.env();
        let _ = core.handle_key_with(KeyEvent::press(Key::Enter), now, Some(&mut env));
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").input.text(), "a\n", "多行换行");
}

// ===== 虚拟列表：惰性实现/回收、稳定身份段、roving 键盘、集合语义与运行时诊断 =====
