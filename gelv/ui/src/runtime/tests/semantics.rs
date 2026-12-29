//! 图像、图标与语义快照/动作的单元测试。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 图像叶 lowering 的盒子规则（纯 CPU）：Hug/Fixed/Fill 与固有逻辑尺寸/显式规则/缓存元数据；
/// 盒子在 lowering 时确定，像素不参与；缺失或有歧义时返回统一可读错误。
#[test]
#[allow(clippy::too_many_lines)] // 盒子规则矩阵（Hug/Fixed/Fill × 固有/缓存/缺失）逐条展开便于对照。
fn image_leaf_box_rules_resolve_before_pixels_and_reject_missing_size() {
    use crate::box_model::{FillWeight, SizeRule};
    use crate::image::{ImageView, image_intrinsic_key, image_leaf_box};
    let theme = test_theme();
    let declared = image_source_for_tests("leaf-unit-80x40", 80, 40, Some((80.0, 40.0)));
    let intrinsic_of = |node: &ImageNode<()>| -> GeometrySize {
        let leaf = image_leaf_box(node, &theme, &HashMap::new()).expect("盒子可确定");
        leaf.layout(&theme, GeometrySize::new(400.0, 300.0))
            .geometry
            .border_box
            .size
    };
    let assert_size = |size: GeometrySize, w: f64, h: f64, what: &str| {
        assert!(
            (size.width - w).abs() < 0.001 && (size.height - h).abs() < 0.001,
            "{what}：期望 {w}×{h}，实际 {}×{}",
            size.width,
            size.height
        );
    };
    // 默认 Hug/Hug：固有逻辑尺寸 80×40。
    let hug = image_node_of(ImageView::decorative(declared.clone()));
    assert_size(intrinsic_of(&hug), 80.0, 40.0, "Hug/Hug 用固有逻辑尺寸");
    // Fixed 宽 + Hug 高：高按纵横比补齐（48dp 宽 → 24dp 高）。
    let fixed_width = image_node_of(
        ImageView::decorative(declared.clone()).width(SizeRule::fixed(crate::tokens::SPACE_8)),
    );
    assert_size(
        intrinsic_of(&fixed_width),
        48.0,
        24.0,
        "Fixed 宽 + Hug 高按纵横比",
    );
    // Hug 宽 + Fixed 高：宽按纵横比补齐（48dp 高 → 96dp 宽）。
    let fixed_height = image_node_of(
        ImageView::decorative(declared.clone()).height(SizeRule::fixed(crate::tokens::SPACE_8)),
    );
    assert_size(
        intrinsic_of(&fixed_height),
        96.0,
        48.0,
        "Hug 宽 + Fixed 高按纵横比",
    );
    // Fixed 两侧：按规则尺寸，不强制纵横比。
    let fixed_both = image_node_of(
        ImageView::decorative(declared.clone())
            .width(SizeRule::fixed(crate::tokens::SPACE_8))
            .height(SizeRule::fixed(crate::tokens::SPACE_7)),
    );
    assert_size(
        intrinsic_of(&fixed_both),
        48.0,
        32.0,
        "Fixed/Fixed 按规则尺寸",
    );
    // Fill 宽 + Hug 高：在有界父约束内填充宽度，高度按实际宽度与纵横比（400 × 200）。
    let fill_width = image_node_of(
        ImageView::decorative(declared.clone()).width(SizeRule::fill(FillWeight::ONE)),
    );
    assert_size(
        intrinsic_of(&fill_width),
        400.0,
        200.0,
        "Fill 宽 + Hug 高按纵横比",
    );
    // Hug 宽 + Fill 高：宽度取固有宽 80dp，高度填充 300dp。
    let fill_height = image_node_of(
        ImageView::decorative(declared.clone()).height(SizeRule::fill(FillWeight::ONE)),
    );
    assert_size(intrinsic_of(&fill_height), 80.0, 300.0, "Hug 宽 + Fill 高");
    // Fill/Fill：两轴都由父约束分配（400×300）。
    let fill_both = image_node_of(
        ImageView::decorative(declared.clone())
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE)),
    );
    assert_size(
        intrinsic_of(&fill_both),
        400.0,
        300.0,
        "Fill/Fill 填充父约束",
    );
    // 无固有尺寸：Fixed/Fixed 仍可确定盒；Hug 任一侧需要纵横比或固有尺寸 → 统一错误原文。
    let unknown = image_source_for_tests("leaf-unit-unknown", 16, 16, None);
    let unknown_fixed = image_node_of(
        ImageView::decorative(unknown.clone())
            .width(SizeRule::fixed(crate::tokens::SPACE_8))
            .height(SizeRule::fixed(crate::tokens::SPACE_7)),
    );
    assert_size(
        intrinsic_of(&unknown_fixed),
        48.0,
        32.0,
        "无固有尺寸时 Fixed/Fixed 可确定",
    );
    let missing = "Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源";
    let unknown_hug = image_node_of(ImageView::decorative(unknown.clone()));
    let error = image_leaf_box(&unknown_hug, &theme, &HashMap::new()).expect_err("缺固有尺寸");
    assert_eq!(error.message(), missing);
    let unknown_ratio = image_node_of(
        ImageView::decorative(unknown.clone()).width(SizeRule::fixed(crate::tokens::SPACE_8)),
    );
    let error = image_leaf_box(&unknown_ratio, &theme, &HashMap::new()).expect_err("缺纵横比");
    assert_eq!(error.message(), missing);
    // 已缓存元数据（每窗口图像阶段报告的固有尺寸）参与 Hug：即使来源未声明逻辑尺寸也能确定 64×32。
    let cached_source = image_source_for_tests("leaf-unit-cached", 64, 32, None);
    let cached = image_node_of(ImageView::decorative(cached_source.clone()));
    let mut intrinsics = HashMap::new();
    intrinsics.insert(
        image_intrinsic_key(&cached_source),
        GeometrySize::new(64.0, 32.0),
    );
    let leaf = image_leaf_box(&cached, &theme, &intrinsics).expect("缓存元数据可确定盒");
    let size = leaf
        .layout(&theme, GeometrySize::new(400.0, 300.0))
        .geometry
        .border_box
        .size;
    assert_size(size, 64.0, 32.0, "Hug/Hug 用缓存元数据逻辑尺寸");
}

/// 根图像（独立根路径）：ImageView 的 SizeRule 按主题/视口换算为显式 dp 后交给 resolve_box。
#[test]
fn image_root_node_converts_size_rules_to_dp_for_resolve_box() {
    use crate::box_model::{FillWeight, SizeRule};
    use crate::image::{ImageView, image_root_node};
    let theme = test_theme();
    let source = image_source_for_tests("leaf-root-80x40", 80, 40, Some((80.0, 40.0)));
    let viewport = GeometrySize::new(400.0, 300.0);
    // Fixed 宽（48dp）+ 默认 Hug 高 → 高按纵横比 24dp。
    let node = image_node_of(
        ImageView::decorative(source.clone()).width(SizeRule::Fixed(crate::tokens::SPACE_8)),
    );
    let resolved = image_root_node(&node, &theme, viewport);
    let size = resolved.resolve_box(None).expect("根规则换算后可解析盒");
    assert!(
        (size.width - 48.0).abs() < 0.001 && (size.height - 24.0).abs() < 0.001,
        "根 Fixed 宽 + Hug 高按纵横比：{}×{}",
        size.width,
        size.height
    );
    // Fill 宽 → 视口 dp 宽 400，高按纵横比 200。
    let node =
        image_node_of(ImageView::decorative(source.clone()).width(SizeRule::fill(FillWeight::ONE)));
    let resolved = image_root_node(&node, &theme, viewport);
    let size = resolved.resolve_box(None).expect("Fill 根规则可解析盒");
    assert!(
        (size.width - 400.0).abs() < 0.001 && (size.height - 200.0).abs() < 0.001,
        "根 Fill 宽按视口宽与纵横比：{}×{}",
        size.width,
        size.height
    );
    // 默认 Hug/Hug 仍是固有逻辑尺寸；规则换算后节点不再保留规则。
    let node = image_node_of(ImageView::decorative(source));
    let resolved = image_root_node(&node, &theme, viewport);
    let size = resolved.resolve_box(None).expect("根 Hug 用固有尺寸");
    assert!(
        (size.width - 80.0).abs() < 0.001 && (size.height - 40.0).abs() < 0.001,
        "根 Hug/Hug 用固有尺寸：{}×{}",
        size.width,
        size.height
    );
}

#[test]
#[allow(clippy::too_many_lines)] // 语义树读回、动作回写与拒绝三类断言在同一挂载场景里顺序展开。
fn semantics_build_snapshot_actions_focus_and_rejections_use_shared_entries() {
    let (mut core, sender) = core_with(
        0_u32,
        |_state: &u32| -> Element<usize> {
            let stack = crate::layout::VStack::new()
                .width(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .height(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .child(Element::<usize>::from(Text::heading("设置")))
                .child(Element::<usize>::from(Text::body("说明文本")))
                .child(Element::<usize>::from(
                    crate::interaction::Pressable::new(|_| Element::from(small_box()))
                        .role(Role::Button)
                        .name("增加")
                        .semantic_id("inc")
                        .on_press(1_usize),
                ))
                .child(Element::<usize>::from(
                    crate::interaction::Pressable::new(|_| Element::from(small_box()))
                        .role(Role::CheckBox)
                        .name("启用")
                        .semantic_id("toggle")
                        .on_press(2_usize),
                ))
                .child(Element::<usize>::from(
                    crate::interaction::Pressable::new(|_| Element::from(small_box()))
                        .role(Role::Button)
                        .name("禁用")
                        .semantic_id("disabled")
                        .disabled(true)
                        .on_press(3_usize),
                ));
            Element::from(stack)
        },
        |state, message, _| *state += message as u32,
    );
    let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
    assert_eq!(snapshot.root().map(NodeId::as_str), Some("window"));
    let window = snapshot.node("window").expect("Window 根");
    assert_eq!(window.role, Role::Window);
    assert_eq!(
        window.name.as_deref(),
        Some(crate::runtime_semantics::ROOT_ACCESSIBLE_NAME)
    );
    assert_eq!(
        window.bounds,
        Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
        "Window 根 bounds 取视口物理像素"
    );
    let heading = snapshot.node("window/heading-1").expect("Heading 节点");
    assert_eq!(heading.role, Role::Heading);
    assert_eq!(heading.name.as_deref(), Some("设置"));
    let body = snapshot.node("window/text-1").expect("Text 节点");
    assert_eq!(body.role, Role::Text);
    assert_eq!(body.name.as_deref(), Some("说明文本"));
    let inc = snapshot.node("window/inc").expect("按钮节点");
    assert_eq!(inc.role, Role::Button);
    assert_eq!(inc.name.as_deref(), Some("增加"));
    assert_eq!(
        inc.actions,
        vec![
            crate::semantics::Action::Invoke,
            crate::semantics::Action::Focus
        ]
    );
    let bounds = inc.bounds.expect("按钮有最终布局 bounds");
    assert!((bounds.width - 48.0).abs() < f64::EPSILON);
    assert!((bounds.height - 32.0).abs() < f64::EPSILON);
    let toggle = snapshot.node("window/toggle").expect("复选框节点");
    assert_eq!(toggle.role, Role::CheckBox);
    assert_eq!(toggle.states.checked, Some(ToggleState::Off));
    assert_eq!(
        toggle.actions,
        vec![
            crate::semantics::Action::Toggle,
            crate::semantics::Action::Focus
        ]
    );
    let disabled = snapshot.node("window/disabled").expect("禁用按钮节点");
    assert!(disabled.states.disabled);
    assert_eq!(snapshot.focus(), None);

    // 语义 Invoke：与指针/键盘同一激活入口 → PressableNode::activate → 消息入队 → update/重建。
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/inc", crate::semantics::Action::Invoke),
            Duration::ZERO
        ),
        ActionOutcome::Handled
    );
    assert_eq!(sender.pending(), 1, "语义激活产生一条消息");
    core.step(Duration::ZERO).expect("消息批次");
    assert_eq!(core.state(), Some(&1_u32));
    // 语义 Focus：FocusCause::AssistiveTech（显示焦点环），快照 states.focused 由树级焦点派生。
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/toggle", crate::semantics::Action::Focus),
            Duration::ZERO
        ),
        ActionOutcome::Handled
    );
    assert_eq!(
        core.focus_model()
            .focused()
            .map(|id| id.as_str().to_owned()),
        Some("focus:/3".to_owned())
    );
    let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
    assert_eq!(snapshot.focus().map(NodeId::as_str), Some("window/toggle"));
    assert!(
        snapshot
            .node("window/toggle")
            .expect("焦点节点")
            .states
            .focused
    );
    // 禁用/缺失/未声明动作：Rejected 且不产生消息。
    let pending_before = sender.pending();
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/disabled", crate::semantics::Action::Invoke),
            Duration::ZERO
        ),
        ActionOutcome::Rejected
    );
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/missing", crate::semantics::Action::Invoke),
            Duration::ZERO
        ),
        ActionOutcome::Rejected
    );
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/inc", crate::semantics::Action::Toggle),
            Duration::ZERO
        ),
        ActionOutcome::Rejected,
        "Button 未声明 Toggle"
    );
    assert_eq!(sender.pending(), pending_before, "拒绝不产生消息");
}

#[test]
fn semantic_modal_marks_dialog_inert_background_and_rejects_background_actions() {
    #[derive(Clone)]
    struct ModalState {
        modal: bool,
        background_presses: u32,
    }
    let (mut core, sender) = core_with(
        ModalState {
            modal: true,
            background_presses: 0,
        },
        |state: &ModalState| -> Element<usize> {
            let background = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                .role(Role::Button)
                .name("后台")
                .semantic_id("bg")
                .on_press(10_usize);
            let mut stack = crate::layout::VStack::new()
                .width(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .height(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .child(Element::<usize>::from(background));
            if state.modal {
                let close = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                    .role(Role::Button)
                    .name("关闭")
                    .semantic_id("close")
                    .on_press(1_usize);
                let dialog = crate::interaction::FocusScope::new(
                    crate::layout::VStack::new().child(Element::<usize>::from(close)),
                )
                .trap(true)
                .role(Role::Dialog)
                .name("对话框")
                .semantic_id("dialog");
                stack = stack.child(Element::<usize>::from(dialog));
            }
            Element::from(stack)
        },
        |state, message, _| {
            if message == 1 {
                state.modal = false;
            } else {
                state.background_presses += 1;
            }
        },
    );
    let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
    let dialog = snapshot.node("window/dialog").expect("Dialog 节点");
    assert_eq!(dialog.role, Role::Dialog);
    assert!(dialog.states.modal);
    assert_eq!(snapshot.modal().map(NodeId::as_str), Some("window/dialog"));
    assert_eq!(snapshot.focus().map(NodeId::as_str), Some("window/close"));
    let background = snapshot.node("window/bg").expect("后台按钮");
    assert!(!background.accessible, "模态后台对辅助技术不可达");
    // 后台语义动作在语义层拒绝（不可达），不产生消息。
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/bg", crate::semantics::Action::Invoke),
            Duration::ZERO
        ),
        ActionOutcome::Rejected
    );
    assert_eq!(sender.pending(), 0);
    // Dismiss：Dialog 声明了 Dismiss；这里是独立 FocusScope trap（不经浮层宿主），没有可关闭的浮层声明，
    // sink 拒绝且无副作用（overlay 托管的 Dialog 会经 OverlayWiring::dismiss_scope 关闭）。
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/dialog", crate::semantics::Action::Dismiss),
            Duration::ZERO
        ),
        ActionOutcome::Rejected
    );
    assert_eq!(sender.pending(), 0);
    // 关闭按钮 Invoke → 消息 → 重建移除对话框 → 后台恢复可达。
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/close", crate::semantics::Action::Invoke),
            Duration::ZERO
        ),
        ActionOutcome::Handled
    );
    core.step(Duration::ZERO).expect("消息批次");
    let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
    assert!(
        snapshot.node("window/dialog").is_none(),
        "关闭后对话框节点移除"
    );
    assert_eq!(snapshot.modal(), None);
    assert!(snapshot.node("window/bg").expect("后台按钮").accessible);
    assert_eq!(
        core.dispatch_semantic_action(
            &action("window/bg", crate::semantics::Action::Invoke),
            Duration::ZERO
        ),
        ActionOutcome::Handled
    );
    core.step(Duration::ZERO).expect("消息批次");
    assert_eq!(core.state().expect("状态").background_presses, 1);
}

#[test]
fn semantic_adaptive_hides_unselected_plans_by_origin() {
    let make_button = |name: &str, id: &str| -> Element<usize> {
        Element::from(
            crate::interaction::Pressable::new(|_| Element::from(small_box()))
                .role(Role::Button)
                .name(name)
                .semantic_id(id)
                .on_press(1_usize),
        )
    };
    let (mut core, _sender) = core_with(
        0_usize,
        move |_state: &usize| -> Element<usize> {
            Element::from(
                crate::layout::Adaptive::new()
                    .compact(make_button("紧凑", "compact"))
                    .medium(make_button("中屏", "medium"))
                    .expanded(make_button("宽屏", "wide")),
            )
        },
        |_state, _message, _| {},
    );
    // 400dp 内容宽度 → Compact：只保留 Compact 方案的语义子树。
    let compact = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
    let ids: Vec<&str> = compact
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(ids, vec!["window", "window/compact"]);
    assert!(
        compact
            .node("window/compact")
            .expect("紧凑节点")
            .bounds
            .is_some(),
        "选中方案节点有 bounds"
    );
    // 1200dp → Expanded：隐藏 Compact/Medium 方案，只保留 Expanded。
    let wide = drive_semantics(&mut core, GeometrySize::new(1200.0, 300.0), Duration::ZERO);
    let ids: Vec<&str> = wide.nodes().iter().map(|node| node.id.as_str()).collect();
    assert_eq!(ids, vec!["window", "window/wide"]);
}

#[test]
fn semantic_split_divider_exposes_separator_and_semantic_errors_reach_caller() {
    let split_state = crate::layout::SplitState::new(crate::layout::SplitRatio::HALF);
    let state_for_view = split_state.clone();
    let (mut core, _sender) = core_with(
        0_usize,
        move |_state: &usize| -> Element<usize> {
            Element::from(
                crate::layout::SplitPane::new(
                    crate::layout::SplitDirection::Horizontal,
                    state_for_view.clone(),
                )
                .divider_name("调整侧栏宽度")
                .first(Element::<usize>::from(small_box()))
                .second(Element::<usize>::from(small_box())),
            )
        },
        |_state, _message, _| {},
    );
    let snapshot = drive_semantics(&mut core, GeometrySize::new(400.0, 300.0), Duration::ZERO);
    let separator = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::Separator)
        .expect("分隔条 Separator 节点");
    assert_eq!(separator.name.as_deref(), Some("调整侧栏宽度"));
    assert_eq!(separator.id.as_str(), "window/separator-1");
    let bounds = separator.bounds.expect("分隔条有最终布局 bounds");
    assert!(
        bounds.width >= 8.0,
        "分隔条命中区至少 8dp（{}）",
        bounds.width
    );
    assert!(
        core.dispatch_semantic_action(
            &action("window/separator-1", crate::semantics::Action::Focus),
            Duration::ZERO
        ) == ActionOutcome::Rejected,
        "Separator 在闭集动作表里没有 Focus 动作"
    );
    // 语义作者错误不以日志吞掉：`refresh_semantics` 返回可读 UiError。
    let (mut bad, _sender) = core_with(
        0_usize,
        |_state: &usize| -> Element<usize> {
            let a = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                .role(Role::Button)
                .name("一")
                .semantic_id("dup");
            let b = crate::interaction::Pressable::new(|_| Element::from(small_box()))
                .role(Role::Button)
                .name("二")
                .semantic_id("dup");
            Element::from(
                crate::layout::VStack::new()
                    .child(Element::from(a))
                    .child(Element::from(b)),
            )
        },
        |_state, _message, _| {},
    );
    let factory = fixed_text_factory();
    bad.evaluate_live(Duration::ZERO);
    bad.layout_frame(
        GeometrySize::new(400.0, 300.0),
        Some(&factory),
        Duration::ZERO,
    )
    .expect("布局成功");
    let error = bad.refresh_semantics().expect_err("重复语义 id 是作者错误");
    assert!(
        error.message().contains("语义节点 id 重复"),
        "{}",
        error.message()
    );
}

#[test]
fn semantic_image_root_alt_or_decorative_and_text_root_keep_window_bounds() {
    // 信息性图像根：Role::Image + alt 名称 + 视口 bounds；Window 根仍持有视口 bounds。
    let (mut core, _sender) = core_with(
        0_usize,
        |_state: &usize| -> Element<usize> {
            Element::from(crate::image::ImageNode::<usize>::empty().alt("示意图"))
        },
        |_state, _message, _| {},
    );
    core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
    core.refresh_semantics().expect("图像根语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let ids: Vec<&str> = snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(ids, vec!["window", "window/image-1"]);
    assert_eq!(
        snapshot.node("window").expect("Window 根").bounds,
        Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
    );
    let image = snapshot.node("window/image-1").expect("图像语义节点");
    assert_eq!(image.role, Role::Image);
    assert_eq!(image.name.as_deref(), Some("示意图"));
    assert_eq!(
        image.bounds,
        Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
        "信息性图像根 bounds 取视口"
    );
    // 装饰性图像根不产生语义节点（只有 Window 根）。
    let (mut core, _sender) = core_with(
        0_usize,
        |_state: &usize| -> Element<usize> {
            Element::from(crate::image::ImageNode::<usize>::empty().decorative())
        },
        |_state, _message, _| {},
    );
    core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
    core.refresh_semantics().expect("装饰性图像根语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let ids: Vec<&str> = snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(ids, vec!["window"]);
    // Text 根：Window 根 bounds 取视口，文本节点占根元素身份路径 `/` 但不偷走 Window bounds。
    let (mut core, _sender) = core_with(
        0_usize,
        |_state: &usize| -> Element<usize> { Element::from(Text::heading("标题")) },
        |_state, _message, _| {},
    );
    core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
    core.refresh_semantics().expect("Text 根语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    assert_eq!(
        snapshot.node("window").expect("Window 根").bounds,
        Some(crate::semantics::PixelBounds::new(0.0, 0.0, 400.0, 300.0)),
        "Text 根不覆盖 Window 根 bounds"
    );
    let text = snapshot.node("window/heading-1").expect("Heading 节点");
    assert_eq!(text.name.as_deref(), Some("标题"));
    assert_eq!(text.bounds, None, "Text 根没有布局帧，不写文本 bounds");
}

/// 图像加载失败的可读描述：适配层报告失败项（根图像身份路径 `/`）后，信息性图像语义节点
/// 带描述「无法加载图片」且名称（alt）保留；失败项清除后描述消失。装饰性图像仍不建节点。
#[test]
fn semantic_image_failure_sets_readable_description_and_clears() {
    let (mut core, _sender) = core_with(
        0_usize,
        |_state: &usize| -> Element<usize> {
            Element::from(crate::image::ImageNode::<usize>::empty().alt("示意图"))
        },
        |_state, _message, _| {},
    );
    core.set_viewport_dp(GeometrySize::new(400.0, 300.0));
    core.set_image_failures(BTreeSet::from(["/".to_owned()]));
    core.refresh_semantics().expect("失败图像语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let image = snapshot.node("window/image-1").expect("图像语义节点");
    assert_eq!(
        image.name.as_deref(),
        Some("示意图"),
        "加载失败仍保留 alt 名称"
    );
    assert_eq!(
        image.description.as_deref(),
        Some("无法加载图片"),
        "加载失败给出可读描述（不只靠占位图形）"
    );
    core.set_image_failures(BTreeSet::new());
    core.refresh_semantics().expect("失败清除后语义树");
    let snapshot = core.semantics_snapshot().expect("语义快照").clone();
    let image = snapshot.node("window/image-1").expect("图像语义节点");
    assert_eq!(image.description, None, "失败清除后描述消失");
}

/// 低层图标（`IconGlyph`）在运行时：四 profile 下 lowering 捕获 → 布局后解析出绘制项
/// （尺寸/位置/tone 颜色/裁剪）与信息性图标的独立语义记录（Role::Image + 名称 + 附着属性 + 路径）；
/// 装饰性图标不进语义记录，图标不注册 Pressable/Scope 目标；语义树中信息性图标为无动作、不可聚焦的
/// Role::Image 节点（名称、外层 semantic_id、bounds = 最终 border box 的物理像素），装饰性图标不入树。
#[test]
#[allow(clippy::too_many_lines)] // 四 profile 循环内完整展开场景构造、绘制项与语义记录断言。
fn icon_glyph_records_paint_items_and_image_semantics() {
    /// 测试用空 update：忽略状态与消息（图标场景不产生激活消息）。
    fn ignore_update(_state: &mut (), _message: usize, _sender: &MessageSender<usize>) {}
    use crate::icons::{IconGlyph, IconSize};
    use crate::layout::Frame;
    use crate::typography::TextTone;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(dir, &adapter);
    for profile in gelv_theme::ThemeProfile::ALL {
        let theme = Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备");
        let text_primary = crate::color::resolve(theme.snapshot(), crate::tokens::TEXT_PRIMARY);
        let text_danger = crate::color::resolve(theme.snapshot(), crate::tokens::TEXT_DANGER);
        let text_muted = crate::color::resolve(theme.snapshot(), crate::tokens::TEXT_MUTED);
        let view = |_state: &()| -> Element<usize> {
            Element::from(
                Frame::<usize>::column()
                    .width(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .height(crate::box_model::SizeRule::fill(
                        crate::box_model::FillWeight::ONE,
                    ))
                    .background(crate::tokens::BG_CANVAS)
                    .child(
                        IconGlyph::new(Icon::Info)
                            .size(IconSize::Lg)
                            .tone(TextTone::Primary),
                    )
                    .child(
                        IconGlyph::new(Icon::Check)
                            .size(IconSize::Md)
                            .tone(TextTone::Danger),
                    )
                    .child(
                        Element::<usize>::from(
                            IconGlyph::new(Icon::Warning)
                                .size(IconSize::Sm)
                                .tone(TextTone::Muted)
                                .accessible_name("警告提示"),
                        )
                        .semantic_id("warn"),
                    ),
            )
        };
        let sender = MessageSender::new();
        let initial = view(&());
        initial.validate().expect("测试初始视图必须有效");
        check_mountable(&initial).expect("图标根必须可挂载");
        let parts = ViewHostParts {
            theme,
            state: (),
            view: Box::new(view),
            update: Box::new(ignore_update),
            app_scale: 1.0,
            reduced_motion: ReducedMotion::Full,
            clock: Arc::new(SystemClock::new()),
            initial,
            sender,
        };
        let mut core = RuntimeCore::new(parts);
        drive_frame(&mut core, Duration::ZERO);
        let scene = core.frame().expect("已布局一帧");
        assert_eq!(
            scene.icon_items.len(),
            3,
            "{profile:?} 三个图标都应产出绘制项"
        );
        let expected = [
            (Icon::Info, Rect::new(0.0, 0.0, 24.0, 24.0), text_primary),
            (Icon::Check, Rect::new(0.0, 24.0, 20.0, 20.0), text_danger),
            (Icon::Warning, Rect::new(0.0, 44.0, 16.0, 16.0), text_muted),
        ];
        for (item, (icon, rect, color)) in scene.icon_items.iter().zip(expected) {
            assert_eq!(item.icon, icon, "{profile:?}");
            assert_eq!(
                item.rect, rect,
                "{profile:?} 图标槽最终 border box 由 size.icon.* 与列布局决定"
            );
            assert_eq!(
                item.color, color,
                "{profile:?} tone 与文字同口径解析 color.text.*"
            );
            assert!(item.clip.is_none(), "{profile:?} 无裁剪祖先时 clip 为空");
        }
        let records = core.icon_semantic_records();
        assert_eq!(records.len(), 1, "{profile:?} 仅信息性图标产出语义记录");
        let record = &records[0];
        assert_eq!(record.role, Role::Image);
        assert_eq!(record.name, "警告提示");
        assert_eq!(record.key, "/2");
        assert_eq!(record.box_path, vec![2]);
        assert_eq!(record.rect, Rect::new(0.0, 44.0, 16.0, 16.0));
        assert_eq!(
            record
                .attrs
                .id
                .as_ref()
                .map(crate::semantics::SemanticId::as_str),
            Some("warn"),
            "外层 Element::semantic_id 附着到图标语义记录"
        );
        assert!(record.laid_path.is_some(), "记录布局后的 laid 路径");
        assert!(
            core.semantic_records().is_empty(),
            "{profile:?} 图标不注册 Pressable/Scope 目标，也不另生成 Attrs 记录"
        );
        // 语义树（runtime-uia 已接）：信息性图标作为不可聚焦、无动作的 Role::Image 节点进入语义树
        //（名称取可访问名称、id 来自外层 semantic_id、bounds 取最终 border box 的物理像素）；
        // 两枚装饰性图标不产生语义节点。
        core.refresh_semantics().expect("图标语义树构建成功");
        let snapshot = core.semantics_snapshot().expect("语义快照已构建");
        let images: Vec<&crate::semantics::NodeSnapshot> = snapshot
            .nodes()
            .iter()
            .filter(|node| node.role == Role::Image)
            .collect();
        assert_eq!(
            images.len(),
            1,
            "{profile:?} 仅信息性图标进入语义树（装饰性图标不存在）"
        );
        let image = images[0];
        assert_eq!(image.name.as_deref(), Some("警告提示"));
        assert_eq!(
            image.id.as_str(),
            "window/warn",
            "{profile:?} 图标语义 id 来自外层 semantic_id"
        );
        assert!(image.actions.is_empty(), "{profile:?} 信息性图标无动作");
        assert!(
            !image.states.disabled && !image.states.focused,
            "{profile:?} 信息性图标不可聚焦且非禁用"
        );
        assert_eq!(
            image.bounds,
            Some(crate::semantics::PixelBounds::new(0.0, 44.0, 16.0, 16.0)),
            "{profile:?} 图标语义 bounds 取最终 border box 的物理像素"
        );
    }
}

/// 布局内图像叶进入 `semantic_records`（alt/装饰性；语义树构建消费：信息性 → `Role::Image` +
/// alt 名称，装饰性 → 标记隐藏）。根图像的语义由语义树构建从根元素读取（不在 `image_items` 表）。
#[test]
fn image_leaves_export_semantic_records_with_alt_and_decorative_flag() {
    use crate::image::{ImageSource, ImageView};
    let source: ImageSource = image_source_for_tests("semantic-image", 32, 32, Some((32.0, 32.0)));
    let view_source = source.clone();
    let view = move |_state: &()| -> Element<()> {
        Element::from(
            crate::layout::HStack::<()>::new()
                .child(ImageView::new(view_source.clone(), "收件人头像"))
                .child(ImageView::<()>::decorative(view_source.clone())),
        )
    };
    let (mut core, _sender) = core_with((), view, |_state, _message, _sender| {});
    drive_frame(&mut core, Duration::ZERO);
    let records = core.semantic_records();
    let find = |key: &str| -> &SemanticRecord {
        records
            .iter()
            .find(|record| record.key == key)
            .unwrap_or_else(|| {
                panic!(
                    "应存在图像语义记录 {key}；现有记录键 {:?}",
                    records
                        .iter()
                        .map(|record| record.key.as_str())
                        .collect::<Vec<_>>()
                )
            })
    };
    let informational = find("/0");
    match &informational.kind {
        SemanticRecordKind::Image { name, decorative } => {
            assert_eq!(
                name.as_deref(),
                Some("收件人头像"),
                "信息性图像记录带 alt 名称"
            );
            assert!(!decorative, "信息性图像不标记装饰性");
        }
        other => panic!("信息性图像记录应为 Image，实际 {other:?}"),
    }
    assert_eq!(informational.box_path, vec![0]);
    assert_eq!(informational.laid_path, Some(vec![0]));
    let decorative = find("/1");
    match &decorative.kind {
        SemanticRecordKind::Image { name, decorative } => {
            assert_eq!(name.as_deref(), None, "装饰性图像不带 alt 名称");
            assert!(
                *decorative,
                "装饰性图像记录带 decorative 标志（语义树据此隐藏）"
            );
        }
        other => panic!("装饰性图像记录应为 Image，实际 {other:?}"),
    }
    let _ = source;
}

// ===== 文本输入运行时挂接 CPU 测试（挂载/布局/IME 模拟/焦点/语义/SetValue/双绑定） =====
