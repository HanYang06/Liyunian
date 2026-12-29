//! lowering 单测：文本叶工厂、逻辑子项顺序、LowerHook 替换/递归与路径通知。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 文本叶的确定性 mock：宽度不超过可用宽度，带内容基线。
struct MockTextLeaf {
    width: f64,
    height: f64,
    baseline: f64,
}

impl LeafMeasure for MockTextLeaf {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        let width = if constraints.available_width.is_finite() {
            self.width.min(constraints.available_width.max(0.0))
        } else {
            self.width
        };
        MeasureResult {
            size: Size::new(width, self.height),
            baseline: self.baseline,
            has_baseline: true,
            intrinsic: IntrinsicSize {
                min_width: self.width,
                max_width: self.width,
            },
            overflow: Overflow::default(),
        }
    }
}

#[test]
fn text_lowering_requires_leaf_factory_and_measures_through_leaf_measure() {
    let theme = light_theme();
    let element: Element<()> = Text::body("正文").into();
    assert!(element.validate().is_ok());
    let error = lower_element(&element, None).expect_err("无文本工厂应返回可读错误");
    assert!(error.message().contains("TextLeafFactory"));
    assert!(error.message().contains("LeafMeasure"));

    let factory: TextLeafFactory = Arc::new(|text: Text| {
        assert_eq!(text.content(), "正文");
        Ok(Arc::new(MockTextLeaf {
            width: 40.0,
            height: 20.0,
            baseline: 14.0,
        }) as Arc<dyn LeafMeasure>)
    });
    let laid = layout_root_with_factory(&element, &theme, Size::new(200.0, 100.0), &factory);
    approx(laid.geometry.border_box.size.width, 40.0);
    approx(laid.geometry.border_box.size.height, 20.0);
    assert!(laid.geometry.has_baseline);
    approx(laid.geometry.baseline, 14.0);
    approx(laid.geometry.overflow.width, 0.0);
    approx(laid.geometry.overflow.height, 0.0);
    assert!(laid.children.is_empty());
}

#[test]
fn layout_nodes_expose_logical_children_in_order_and_replacement_does_not_duplicate() {
    // Adaptive 子元素逻辑顺序固定为 Compact、Medium、Expanded（按设置顺序插入也会归位）。
    let adaptive: Adaptive<()> = Adaptive::new()
        .expanded(Box::new().background(tokens::BG_RAISED))
        .compact(Box::new().background(tokens::BG_CANVAS))
        .medium(Box::new().background(tokens::BG_SURFACE));
    let element: Element<()> = adaptive.into();
    let node = adaptive_node(&element);
    assert_eq!(node.children().len(), 3);
    assert_eq!(
        node.children()[0].as_box().unwrap().background,
        Some(tokens::BG_CANVAS)
    );
    assert_eq!(
        node.children()[1].as_box().unwrap().background,
        Some(tokens::BG_SURFACE)
    );
    assert_eq!(
        node.children()[2].as_box().unwrap().background,
        Some(tokens::BG_RAISED)
    );
    let adaptive: Adaptive<()> = Adaptive::new()
        .compact(Box::new().background(tokens::BG_CANVAS))
        .compact(Box::new().background(tokens::BG_SURFACE))
        .medium(Box::new().background(tokens::BG_RAISED))
        .expanded(Box::new().background(tokens::BG_OVERLAY));
    let element: Element<()> = adaptive.into();
    let node = adaptive_node(&element);
    assert_eq!(node.children().len(), 3);
    assert_eq!(
        node.children()[0].as_box().unwrap().background,
        Some(tokens::BG_SURFACE)
    );

    // SplitPane：先设第二再设第一，逻辑顺序仍为第一、第二；重复 first 不重复子元素。
    let split: SplitPane<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .second(Box::new().background(tokens::BG_SURFACE))
    .first(Box::new().background(tokens::BG_CANVAS))
    .first(Box::new().background(tokens::BG_RAISED));
    let element: Element<()> = split.into();
    let node = split_node(&element);
    assert_eq!(node.children().len(), 2);
    assert_eq!(
        node.children()[0].as_box().unwrap().background,
        Some(tokens::BG_RAISED)
    );
    assert_eq!(
        node.children()[1].as_box().unwrap().background,
        Some(tokens::BG_SURFACE)
    );

    // Spacer 没有子元素。
    let spacer: Element<()> = Spacer::new().into();
    assert!(spacer.node().children().is_empty());
}

/// 与排版集成测试同一套确定性度量的 mock MeasureShaper（仅验证 wiring，不验证字体资产覆盖）。
struct MockMeasure;

impl MeasureShaper for MockMeasure {
    fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
        let width: f64 = request
            .text
            .chars()
            .map(|code| {
                let value = code as u32;
                if matches!(code, '\u{FE0F}' | '\u{FE0E}' | '\u{200D}' | '\u{20E3}')
                    || (0x1F3FB..=0x1F3FF).contains(&value)
                    || matches!(value, 0x0300..=0x036F)
                {
                    0.0
                } else if code == '…' || value < 0x80 {
                    0.5 * request.size_dp
                } else if value >= 0x2000 {
                    request.size_dp
                } else {
                    0.75 * request.size_dp
                }
            })
            .sum();
        ShapeResult {
            width,
            height: request.size_dp * 1.2,
            baseline: request.size_dp * 0.9,
        }
    }
}

#[test]
fn text_lowering_uses_public_typography_text_measure_through_the_leaf_factory() {
    let theme = light_theme();
    let catalog = Arc::new(
        FontCatalog::from_bundled_dir(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
        )
        .expect("真实字体资产应能构建字体目录"),
    );
    let factory = typography_text_factory(catalog, theme.clone(), Arc::new(MockMeasure));
    let element: Element<()> = Text::body("abc def").into();
    let laid = layout_root_with_factory(&element, &theme, Size::new(400.0, 100.0), &factory);
    assert!(laid.geometry.border_box.size.width > 0.0);
    assert!(
        laid.geometry.border_box.size.width < 400.0,
        "Hug 文本不应占满可用宽度"
    );
    assert!(laid.geometry.border_box.size.height > 0.0);
    assert!(
        laid.geometry.has_baseline,
        "真实 TextMeasure 应给出首行基线"
    );
    assert!(laid.geometry.baseline > 0.0);
    approx(laid.geometry.overflow.width, 0.0);
    approx(laid.geometry.overflow.height, 0.0);
}

/// 测试用未知节点：只有 hook 能降低它（验证 `lower_element_with_hook` 的接管与递归）。
struct UnknownLeaf;

impl<M: Clone + 'static> crate::element::ElementNode<M> for UnknownLeaf {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn kind(&self) -> &'static str {
        "unknown-leaf"
    }
}

/// 把 unknown-leaf 替换成 8×8dp 的叶盒并统计 hook 调用次数的测试 hook。
struct ProbeHook {
    calls: usize,
}

impl<M: Clone + 'static> LowerHook<M> for ProbeHook {
    fn lower(
        &mut self,
        element: &Element<M>,
        _box_path: &[usize],
        _access: &[LowerStep],
    ) -> Result<Option<Box>, UiError> {
        if element.node().kind() == "unknown-leaf" {
            self.calls += 1;
            let mut root = Box::new();
            root.width = Some(SizeRule::fixed(crate::tokens::SPACE_3));
            root.height = Some(SizeRule::fixed(crate::tokens::SPACE_3));
            root.background = Some(crate::tokens::BG_SURFACE);
            return Ok(Some(root));
        }
        Ok(None)
    }
}

fn probe_lower(element: &Element<()>, expected_calls: usize) -> Box {
    let mut hook = ProbeHook { calls: 0 };
    let block = lower_element_with_hook(element, None, &mut hook).expect("hook 应接管未知节点");
    assert_eq!(
        hook.calls, expected_calls,
        "hook 调用次数应等于未知节点个数"
    );
    block
}

#[test]
fn lower_hook_replaces_unknown_node_while_default_reports_it() {
    let unknown: Element<()> = Element::from_node(UnknownLeaf);
    let error = lower_element(&unknown, None).expect_err("无 hook 时未知类别必须报错");
    assert!(
        error.message().contains("unknown-leaf"),
        "{}",
        error.message()
    );
    let block = probe_lower(&unknown, 1);
    assert_eq!(block.children.len(), 0);
    assert_eq!(block.width, Some(SizeRule::fixed(crate::tokens::SPACE_3)));
}

#[test]
fn lower_hook_recurses_through_stack_adaptive_and_split_pane() {
    let leaf = || -> Element<()> { Element::from_node(UnknownLeaf) };
    let stack: Element<()> = HStack::new()
        .child(leaf())
        .child(
            Adaptive::new()
                .compact(leaf())
                .medium(leaf())
                .expanded(leaf()),
        )
        .into();
    let block = probe_lower(&stack, 4);
    assert_eq!(block.children.len(), 2);
    let plan_block = &block.children[1];
    assert_eq!(
        plan_block.children.len(),
        3,
        "Adaptive 三个方案都被递归 lowering"
    );
    let split: Element<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(leaf())
    .second(leaf())
    .into();
    let block = probe_lower(&split, 2);
    assert_eq!(block.children.len(), 2, "SplitPane 两窗格都被递归 lowering");
    assert_eq!(
        block.children[0].width,
        Some(SizeRule::fixed(crate::tokens::SPACE_3))
    );
}

/// 记录 hook 收到的 lowered Box 路径、元素身份路径与布局原语通知的测试 hook。
struct PathHook {
    lowers: Vec<(Vec<usize>, Vec<LowerStep>)>,
    layout_nodes: Vec<(LayoutNodeKind, Vec<usize>, Vec<LowerStep>)>,
}

impl<M: Clone + 'static> LowerHook<M> for PathHook {
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<Box>, UiError> {
        if element.node().kind() == "unknown-leaf" {
            self.lowers.push((box_path.to_vec(), access.to_vec()));
            let mut root = Box::new();
            root.width = Some(SizeRule::fixed(crate::tokens::SPACE_3));
            root.height = Some(SizeRule::fixed(crate::tokens::SPACE_3));
            return Ok(Some(root));
        }
        Ok(None)
    }

    fn layout_node(
        &mut self,
        _element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
        kind: LayoutNodeKind,
    ) {
        self.layout_nodes
            .push((kind, box_path.to_vec(), access.to_vec()));
    }
}

#[test]
fn lower_hook_receives_box_paths_access_paths_and_layout_node_notifications() {
    let leaf = || -> Element<()> { Element::from_node(UnknownLeaf) };
    // HStack 的第 2 个子项是 Adaptive（3 方案），其 Compact 方案里再放 SplitPane（两窗格叶）。
    let split: Element<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(leaf())
    .second(leaf())
    .into();
    let adaptive: Adaptive<()> = Adaptive::new()
        .compact(split)
        .medium(leaf())
        .expanded(leaf());
    let stack: Element<()> = HStack::new().child(leaf()).child(adaptive).into();
    let mut hook = PathHook {
        lowers: Vec::new(),
        layout_nodes: Vec::new(),
    };
    lower_element_with_hook(&stack, None, &mut hook).expect("hook 降低应成功");
    // Adaptive 位于 HStack 子项 1；其 Compact 方案位置 0 内的 SplitPane 两个窗格叶路径为 [1,0,0]/[1,0,1]。
    let lowers: Vec<(Vec<usize>, Vec<LowerStep>)> = hook.lowers.clone();
    assert_eq!(
        lowers,
        vec![
            (vec![0], vec![LowerStep::Child(0)]),
            (
                vec![1, 0, 0],
                vec![
                    LowerStep::Child(1),
                    LowerStep::Child(0),
                    LowerStep::Child(0)
                ]
            ),
            (
                vec![1, 0, 1],
                vec![
                    LowerStep::Child(1),
                    LowerStep::Child(0),
                    LowerStep::Child(1)
                ]
            ),
            (vec![1, 1], vec![LowerStep::Child(1), LowerStep::Child(1)]),
            (vec![1, 2], vec![LowerStep::Child(1), LowerStep::Child(2)]),
        ]
    );
    let kinds: Vec<(LayoutNodeKind, Vec<usize>, Vec<LowerStep>)> = hook.layout_nodes.clone();
    assert_eq!(
        kinds,
        vec![
            (LayoutNodeKind::Adaptive, vec![1], vec![LowerStep::Child(1)],),
            (
                LayoutNodeKind::Split,
                vec![1, 0],
                vec![LowerStep::Child(1), LowerStep::Child(0)],
            ),
        ]
    );
}
