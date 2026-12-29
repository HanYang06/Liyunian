//! 文本输入挂载、布局、IME、Tab/失焦与语义树的单元测试。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
#[allow(clippy::too_many_lines)] // 挂载/首帧场景/聚焦/IME 组字/提交/取消的顺序场景展开。
fn text_input_cpu_mount_layout_ime_commit_cancel_and_scene() {
    let now = Duration::ZERO;
    let theme = test_theme();
    let (mut core, _sender) = core_with(InputApp::single(""), input_view, input_update);
    let mut io = InputIo::new();
    settle_input(&mut core, &mut io, now);
    let scene = core.frame().expect("布局后场景");
    assert_eq!(scene.text_inputs.len(), 1, "TextInput 节点已挂载");
    let placement = &scene.text_inputs[0];
    assert_eq!(placement.role, TextRole::Body);
    assert_eq!(placement.placeholder.as_deref(), Some("输入"));
    assert!(!placement.focused, "初始未聚焦");
    assert!(
        scene.text_items.is_empty(),
        "文本输入叶不进通用文本项（避免重复绘制）"
    );
    // 文本输入文本只出现在通用场景之外（适配层按 placement 单独排版）；语义记录包含 TextInput。
    let records = core.semantic_records();
    let sem = records
        .iter()
        .find_map(|record| match &record.kind {
            SemanticRecordKind::TextInput(sem) => Some(sem),
            _ => None,
        })
        .expect("语义记录含 TextInput");
    assert_eq!(sem.role, crate::semantics::Role::TextInput);
    assert_eq!(sem.value, "");
    assert!(sem.accepts_set_value);
    // 首次点击聚焦：on_focus 消息、场景焦点状态。
    click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").log, vec!["focus"]);
    let scene = core.frame().expect("聚焦后场景");
    assert!(scene.text_inputs[0].focused);
    // IME：preedit 更新不写已提交文本、不发 on_change。
    {
        let mut env = io.env();
        assert!(core.handle_ime(
            ImeEvent::Start {
                preedit: "ni".to_owned(),
                caret: None
            },
            now,
            &mut env
        ));
        let mut env = io.env();
        let _ = core.handle_ime(
            ImeEvent::Update {
                preedit: "nihao".to_owned(),
                caret: Some(2),
            },
            now,
            &mut env,
        );
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(
        core.state().expect("状态").input.text(),
        "",
        "preedit 不写已提交文本"
    );
    assert_eq!(
        core.state().expect("状态").log,
        vec!["focus"],
        "组字不发 on_change"
    );
    let scene = core.frame().expect("组字场景");
    assert_eq!(scene.text_inputs[0].display.text, "nihao");
    assert!(
        scene.text_inputs[0].display.composition.is_some(),
        "显示快照带组字区间"
    );
    // 提交：一次 on_change、文本写入；语义 record 的 value 是已提交文本（不含 preedit）。
    {
        let mut env = io.env();
        assert!(core.handle_ime(
            ImeEvent::Commit {
                text: Some("你".to_owned())
            },
            now,
            &mut env
        ));
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").input.text(), "你");
    assert_eq!(core.state().expect("状态").log, vec!["focus", "change"]);
    let records = core.semantic_records();
    let sem = records
        .iter()
        .find_map(|record| match &record.kind {
            SemanticRecordKind::TextInput(sem) => Some(sem),
            _ => None,
        })
        .expect("语义记录");
    assert_eq!(sem.value, "你");
    assert_eq!(sem.selection.range(), 3..3, "提交后光标在文本末尾");
    // 取消组字：不改文本、不发 on_change。
    {
        let mut env = io.env();
        let _ = core.handle_ime(
            ImeEvent::Start {
                preedit: "hao".to_owned(),
                caret: None,
            },
            now,
            &mut env,
        );
        let mut env = io.env();
        let _ = core.handle_ime(ImeEvent::Cancel, now, &mut env);
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(
        core.state().expect("状态").input.text(),
        "你",
        "取消组字丢弃 preedit"
    );
    assert_eq!(core.state().expect("状态").log, vec!["focus", "change"]);
    let _ = theme;
}

#[test]
fn text_input_cpu_tab_blur_commits_preedit_and_set_value_rules() {
    let now = Duration::ZERO;
    let mut app = InputApp::single("ab");
    let second = TextInputState::single_line();
    second.set_text("cd");
    app.second = Some(second.clone());
    let (mut core, _sender) = core_with(app, input_view, input_update);
    let mut io = InputIo::new();
    settle_input(&mut core, &mut io, now);
    // 点击第一个输入：行高 20dp（MockShaper），两输入在 VStack 中上下排列（y=0..20、y=20..40）。
    click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").log, vec!["focus"]);
    // 组字中 Tab：失焦提交 preedit（先 on_change 再 on_blur），焦点进入第二个输入（on_focus）。
    {
        let mut env = io.env();
        let _ = core.handle_ime(
            ImeEvent::Start {
                preedit: "ni".to_owned(),
                caret: None,
            },
            now,
            &mut env,
        );
        let mut env = io.env();
        assert!(core.handle_key_with(KeyEvent::press(Key::Tab), now, Some(&mut env)));
    }
    settle_input(&mut core, &mut io, now);
    let state = core.state().expect("状态");
    assert_eq!(
        state.input.text(),
        "anib",
        "失焦提交 preedit 到已提交文本（光标在 a 后、b 前）"
    );
    assert_eq!(state.log, vec!["focus", "change", "blur", "focus"]);
    let records = core.semantic_records();
    let values: Vec<String> = records
        .iter()
        .filter_map(|record| match &record.kind {
            SemanticRecordKind::TextInput(sem) => Some(sem.value.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(values, vec!["anib".to_owned(), "cd".to_owned()]);
    // SetValue 语义动作：按身份路径 /0（第一个输入）写入，只发一次 on_change；相同值不发；只读/禁用拒绝。
    {
        let mut env = io.env();
        assert!(core.set_text_input_value("/0", "新的", now, Some(&mut env)));
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").input.text(), "新的");
    let log_len = core.state().expect("状态").log.len();
    {
        let mut env = io.env();
        // 相同值：已处理（consumed）但不改文本、不发消息（on_change 仅在文本变化时）。
        let _ = core.set_text_input_value("/0", "新的", now, Some(&mut env));
        let mut env = io.env();
        assert!(
            !core.set_text_input_value("/9", "x", now, Some(&mut env)),
            "未知身份路径无效果"
        );
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").input.text(), "新的");
    assert_eq!(
        core.state().expect("状态").log.len(),
        log_len,
        "相同值不发消息"
    );
    // 只读：拒绝 SetValue、拒绝键入；语义 read_only 且不接受 SetValue。
    let mut ro = InputApp::single("abc");
    ro.read_only = true;
    let (mut core_ro, _s) = core_with(ro, input_view, input_update);
    settle_input(&mut core_ro, &mut io, now);
    click_input(&mut core_ro, &mut io, Point::new(10.0, 10.0), now);
    settle_input(&mut core_ro, &mut io, now);
    assert_eq!(
        core_ro.state().expect("状态").log,
        vec!["focus"],
        "只读可聚焦"
    );
    {
        let mut env = io.env();
        assert!(!core_ro.set_text_input_value("/0", "x", now, Some(&mut env)));
        let mut env = io.env();
        let _ = core_ro.handle_key_with(KeyEvent::press(Key::Character('x')), now, Some(&mut env));
    }
    settle_input(&mut core_ro, &mut io, now);
    assert_eq!(
        core_ro.state().expect("状态").input.text(),
        "abc",
        "只读不改文本"
    );
    let sem = core_ro
        .semantic_records()
        .iter()
        .find_map(|record| match &record.kind {
            SemanticRecordKind::TextInput(sem) => Some(sem.clone()),
            _ => None,
        })
        .expect("只读语义");
    assert!(sem.read_only && !sem.accepts_set_value);
    let _ = second;
}

#[test]
fn text_input_cpu_disabled_semantics_and_duplicate_binding_diagnostic() {
    let now = Duration::ZERO;
    let mut app = InputApp::single("abc");
    app.disabled = true;
    let (mut core, _sender) = core_with(app, input_view, input_update);
    let mut io = InputIo::new();
    settle_input(&mut core, &mut io, now);
    assert!(
        core.pointer_hit_at(Point::new(10.0, 10.0))
            .is_some_and(|hit| !hit.accepts_pointer),
        "禁用文本输入命中但不可交互"
    );
    click_input(&mut core, &mut io, Point::new(10.0, 10.0), now);
    settle_input(&mut core, &mut io, now);
    assert!(
        core.state().expect("状态").log.is_empty(),
        "禁用不聚焦不发消息"
    );
    let sem = core
        .semantic_records()
        .iter()
        .find_map(|record| match &record.kind {
            SemanticRecordKind::TextInput(sem) => Some(sem.clone()),
            _ => None,
        })
        .expect("禁用语义");
    assert!(sem.disabled && !sem.accepts_set_value);
    // 双绑定诊断：初始视图的重复绑定在 check_mountable 阶段报告（开窗前/重建前）。
    let shared = TextInputState::single_line();
    let one: Element<&'static str> = input_node(&shared, false, false);
    let two: Element<&'static str> = input_node(&shared, false, false);
    let tree: Element<&'static str> = crate::layout::VStack::<&'static str>::new()
        .child(one)
        .child(two)
        .into();
    let error = check_mountable(&tree).expect_err("双绑定必须报错");
    assert!(
        error.message().contains("TextInputState 同时被")
            && error.message().contains("一个缓冲区只能有一个可编辑控件"),
        "{}",
        error.message()
    );
    // 运行中重建出现双绑定：rebuild 失败、旧树保留。
    if let Some(state) = core.state.as_mut() {
        state.duplicate = true;
    }
    let error = core.rebuild().expect_err("重建双绑定必须报错");
    assert!(
        error.message().contains("一个缓冲区只能有一个可编辑控件"),
        "{}",
        error.message()
    );
    assert!(core.current().is_some(), "失败重建不替换当前树");
}

#[test]
#[allow(clippy::too_many_lines)] // 语义树读回 → SetValue → Focus → 只读拒绝的顺序场景展开。
fn text_input_cpu_semantics_tree_setvalue_focus_and_required_relations() {
    let now = Duration::ZERO;
    let mut app = InputApp::single("初始");
    app.error = true;
    let (mut core, _sender) = core_with(app, semantic_input_view, input_update);
    let mut io = InputIo::new();
    settle_input(&mut core, &mut io, now);
    core.refresh_semantics().expect("文本输入语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let node = snapshot.node("window/input").expect("文本输入语义节点");
    assert_eq!(node.role, Role::TextInput);
    assert_eq!(node.value.as_deref(), Some("初始"));
    assert_eq!(node.actions, vec![Action::SetValue, Action::Focus]);
    assert!(
        node.states.required && node.states.invalid,
        "required/invalid 状态来自 TextInput 节点属性"
    );
    assert!(!node.states.read_only && !node.states.disabled);
    assert_eq!(node.labelled_by, Some(NodeId::new("window/label")));
    assert!(
        node.described_by
            .contains(&NodeId::new("window/description"))
    );
    assert_eq!(node.error_message, Some(NodeId::new("window/error")));
    assert_eq!(
        snapshot
            .node("window/label")
            .expect("标签文本节点")
            .name
            .as_deref(),
        Some("收件人")
    );
    assert_eq!(
        snapshot
            .node("window/error")
            .expect("错误文本节点")
            .states
            .live,
        crate::semantics::Live::Polite
    );
    // 1) 语义 SetValue（UIA ValuePattern）：写值、走 apply_set_value → 一次 on_change、语义值刷新。
    let request = ActionRequest::new("window/input", Action::SetValue)
        .with_value(ActionValue::Text("新值".to_owned()));
    assert_eq!(
        core.dispatch_semantic_action(&request, now),
        ActionOutcome::Handled
    );
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").input.text(), "新值");
    assert_eq!(core.state().expect("状态").log, vec!["change"]);
    core.refresh_semantics().expect("SetValue 后重建语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    assert_eq!(
        snapshot
            .node("window/input")
            .expect("输入节点")
            .value
            .as_deref(),
        Some("新值"),
        "值变化后语义快照刷新"
    );
    // 2) 相同值：已处理但不改文本、不发 on_change。
    let log_len = core.state().expect("状态").log.len();
    assert_eq!(
        core.dispatch_semantic_action(&request, now),
        ActionOutcome::Handled
    );
    settle_input(&mut core, &mut io, now);
    assert_eq!(core.state().expect("状态").input.text(), "新值");
    assert_eq!(
        core.state().expect("状态").log.len(),
        log_len,
        "相同值不发 on_change"
    );
    // 3) 语义 Focus：焦点进入文本输入（同一 FocusModel），下一次键入直接进入该输入。
    let focus = ActionRequest::new("window/input", Action::Focus);
    assert_eq!(
        core.dispatch_semantic_action(&focus, now),
        ActionOutcome::Handled
    );
    settle_input(&mut core, &mut io, now);
    assert_eq!(
        core.state().expect("状态").log.last().copied(),
        Some("focus")
    );
    core.refresh_semantics().expect("Focus 后重建语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    assert!(
        snapshot
            .node("window/input")
            .expect("输入节点")
            .states
            .focused,
        "语义 Focus 后节点聚焦"
    );
    {
        let mut env = io.env();
        let _ = core.handle_key_with(KeyEvent::press(Key::Character('a')), now, Some(&mut env));
    }
    settle_input(&mut core, &mut io, now);
    assert_eq!(
        core.state().expect("状态").input.text(),
        "新值a",
        "语义 Focus 的焦点目标与键盘编辑共用同一 FocusModel"
    );
    // 4) 只读 + 禁用 + 无效：语义状态与 SetValue 拒绝（无副作用、不发消息）；多行 → MultilineTextInput。
    let mut ro = InputApp::single("abc");
    ro.read_only = true;
    let (mut core_ro, _s) = core_with(ro, semantic_input_view, input_update);
    settle_input(&mut core_ro, &mut io, now);
    core_ro.refresh_semantics().expect("只读语义树");
    let snapshot_ro = core_ro.semantics_snapshot().expect("只读语义快照").clone();
    let node_ro = snapshot_ro.node("window/input").expect("只读输入节点");
    assert!(node_ro.states.read_only && !node_ro.states.disabled);
    assert_eq!(
        core_ro.dispatch_semantic_action(&request, now),
        ActionOutcome::Rejected,
        "只读拒绝 SetValue"
    );
    settle_input(&mut core_ro, &mut io, now);
    assert_eq!(core_ro.state().expect("状态").input.text(), "abc");
    assert!(core_ro.state().expect("状态").log.is_empty());
    // 禁用：节点不可达（语义树保留节点但 accessible=false），SetValue 拒绝。
    let mut disabled = InputApp::single("abc");
    disabled.disabled = true;
    let (mut core_disabled, _s2) = core_with(disabled, semantic_input_view, input_update);
    settle_input(&mut core_disabled, &mut io, now);
    core_disabled.refresh_semantics().expect("禁用语义树");
    let snapshot_disabled = core_disabled
        .semantics_snapshot()
        .expect("禁用语义快照")
        .clone();
    let node_disabled = snapshot_disabled
        .node("window/input")
        .expect("禁用输入节点");
    assert!(
        node_disabled.states.disabled,
        "禁用状态进入语义节点（accessible 只表达可达性）"
    );
    assert_eq!(
        core_disabled.dispatch_semantic_action(&request, now),
        ActionOutcome::Rejected,
        "禁用拒绝 SetValue"
    );
    assert!(core_disabled.state().expect("状态").log.is_empty());
    // 多行输入 → Role::MultilineTextInput，动作仍为 SetValue/Focus。
    let multi = TextInputState::multiline();
    multi.set_text("行1\n行2");
    struct MultiApp(TextInputState);
    fn multi_view(app: &MultiApp) -> Element<&'static str> {
        crate::layout::VStack::<&'static str>::new()
            .child(Element::from(Text::label("正文")).semantic_id("label"))
            .child(
                TextInput::<&'static str>::new(app.0.clone())
                    .semantic_id("input")
                    .labelled_by("label"),
            )
            .into()
    }
    fn multi_update(
        _state: &mut MultiApp,
        _message: &'static str,
        _sender: &MessageSender<&'static str>,
    ) {
    }
    let (mut core_multi, _s3) = core_with(MultiApp(multi), multi_view, multi_update);
    for _ in 0..MAX_MOUNT_PASSES {
        core_multi.evaluate_live(now);
        let theme = core_multi.theme.clone();
        let factory = io.factory(&theme);
        let mut env = io.env();
        let needs = core_multi
            .layout_frame_with(
                GeometrySize::new(400.0, 300.0),
                Some(&factory),
                now,
                Some(&mut env),
            )
            .expect("多行布局");
        if !needs {
            break;
        }
    }
    core_multi.refresh_semantics().expect("多行语义树");
    let snapshot_multi = core_multi
        .semantics_snapshot()
        .expect("多行语义快照")
        .clone();
    let node_multi = snapshot_multi.node("window/input").expect("多行输入节点");
    assert_eq!(node_multi.role, Role::MultilineTextInput);
    assert_eq!(node_multi.value.as_deref(), Some("行1\n行2"));
    assert_eq!(node_multi.actions, vec![Action::SetValue, Action::Focus]);
}
