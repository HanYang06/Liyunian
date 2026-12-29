//! 运行时核心结构体之外的场景/几何/绘制项收集辅助。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 收集当前帧的元素几何索引（按元素身份路径先序；只含已挂载/选中节点）。
/// 活动指示的循环周期（秒）：取标准过渡 `ProgressLoop` 的时长角色（`slow`，线性缓动）；非正或非有限时
/// 返回 `None`（不循环、不请求动画帧，保持静态）。
pub(super) fn progress_period(tokens: &TransitionTokens) -> Option<f64> {
    let period = tokens.duration(StandardTransition::ProgressLoop.timing().duration());
    let seconds = period.as_secs_f64();
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// 活动指示的循环相位 `0..=1`：减少动态效果下恒为 0（静态忙碌表达）；否则按注入时钟的绝对时间对
/// `ProgressLoop` 周期取模（`linear` 缓动即恒等推进，不依赖真实 sleep 或系统时间）。
pub(super) fn progress_phase(
    tokens: &TransitionTokens,
    now: Duration,
    reduced_motion: ReducedMotion,
) -> f64 {
    if reduced_motion.is_reduced() {
        return 0.0;
    }
    progress_period(tokens).map_or(0.0, |period| {
        let elapsed = now.as_secs_f64() % period;
        (elapsed / period).clamp(0.0, 1.0)
    })
}

/// 收集 laid 树里带 `Activity` 声明的活动指示绘制项（先父后子；相位由运行时统一给出）。
///
/// 盒子本身的背景/边框/圆角/裁剪已由基础场景绘制；这里只产出运行时叠加绘制的弧或进度段。
pub(super) fn collect_motion_items(
    laid: &LaidOutBox,
    phase: f64,
    theme: &Theme,
) -> Vec<MotionPaintItem> {
    fn visit(node: &LaidOutBox, phase: f64, theme: &Theme, items: &mut Vec<MotionPaintItem>) {
        if let Some(activity) = node.paint.activity {
            let snapshot = theme.snapshot();
            let (kind, track, color_token) = match activity {
                Activity::Spinner { color } => (MotionPaintKind::Spinner, None, color),
                Activity::Indeterminate { fill } => (
                    MotionPaintKind::Indeterminate,
                    node.paint
                        .background
                        .map(|token| crate::color::resolve(snapshot, token)),
                    fill,
                ),
            };
            items.push(MotionPaintItem {
                kind,
                rect: node.geometry.border_box,
                clip: node.geometry.effective_clip,
                radius_dp: node.paint.radius,
                border_dp: node.paint.border_width,
                track,
                color: crate::color::resolve(snapshot, color_token),
                phase,
            });
        }
        for child in &node.children {
            visit(child, phase, theme, items);
        }
    }
    let mut items = Vec::new();
    visit(laid, phase, theme, &mut items);
    items
}

/// 收集当前帧的元素几何索引（按元素身份路径先序；只含已挂载/选中节点）。
pub(super) fn collect_geometry_nodes<M: Clone + 'static>(
    current: &Element<M>,
    mount: &MountState<M>,
    splits: &[SplitRuntime],
) -> Vec<GeometryNode> {
    let mut nodes = Vec::new();
    let mut access = Vec::new();
    let mut box_path = Vec::new();
    geometry_element(
        current,
        &mut access,
        &mut box_path,
        mount,
        &mount.adaptives,
        splits,
        &mut nodes,
    );
    nodes
}

/// 记录一个已挂载元素的几何条目；Adaptive 未选方案经 `translate_path` 返回 `None` 而自然略过。
pub(super) fn geometry_push(
    access: &[LowerStep],
    box_path: &[usize],
    kind: GeometryNodeKind,
    adaptives: &[AdaptiveRecord],
    nodes: &mut Vec<GeometryNode>,
) {
    let Some(laid_path) = translate_path(box_path, adaptives) else {
        return;
    };
    nodes.push(GeometryNode {
        path: access_key(access),
        kind,
        laid_path,
    });
}

/// 按元素身份路径遍历元素树，产出与 lowering 顺序一致的几何索引。
///
/// `SemanticWrapper` 透明（不产生步骤/不覆盖被包装元素）；`Pressable`/`FocusScope` 内容以 `Content`
/// 步骤下降并共用同一 Box 槽位；`Adaptive` 只进入选中方案（与运行时挂载/命中一致）；`SplitPane` 额外
/// 产出合成视觉分隔条（laid 子项 2）。`Box` 子项没有 `Element` 表示，按 Box 树子项序号继续。
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // 各类元素的分支与子项下降规则按 lowering 顺序完整展开，便于与挂载/命中对照。
pub(super) fn geometry_element<M: Clone + 'static>(
    element: &Element<M>,
    access: &mut Vec<LowerStep>,
    box_path: &mut Vec<usize>,
    mount: &MountState<M>,
    adaptives: &[AdaptiveRecord],
    splits: &[SplitRuntime],
    nodes: &mut Vec<GeometryNode>,
) {
    match element.node().kind() {
        "semantic" => {
            if let Some(inner) = element.node().children().first() {
                geometry_element(inner, access, box_path, mount, adaptives, splits, nodes);
            }
        }
        // FocusScope 内容、Popup/Tooltip 的触发者都与 lowering 同样下降 Content 步并共用同一 Box 槽位。
        "focus_scope" | "popup" | "tooltip" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            if let Some(content) = element.node().children().first() {
                access.push(LowerStep::Content);
                geometry_element(content, access, box_path, mount, adaptives, splits, nodes);
                access.pop();
            }
        }
        "pressable" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            let key = access_key(access);
            if let Some(content) = mount
                .targets
                .get(&key)
                .and_then(|entry| entry.content.as_ref())
            {
                access.push(LowerStep::Content);
                geometry_element(content, access, box_path, mount, adaptives, splits, nodes);
                access.pop();
            }
        }
        "box" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            if let Some(scene) = element.as_box() {
                geometry_box_tree(scene, access, box_path, adaptives, nodes);
            }
        }
        // Modal/ToastHost 在基础布局里是零尺寸占位；内容子树由运行时独立 laid 树挂载，不在基础几何索引里。
        "modal" | "toast-host" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
        }
        "text" => geometry_push(access, box_path, GeometryNodeKind::Text, adaptives, nodes),
        "image" => geometry_push(access, box_path, GeometryNodeKind::Image, adaptives, nodes),
        "icon-glyph" => geometry_push(access, box_path, GeometryNodeKind::Icon, adaptives, nodes),
        "scroll" => {
            // 滚动区域：占位盒为本节点（laid 路径 = 本槽位），内容 lowering 为占位盒子项 0（与
            // `ScrollMount`/`geometry_element` 的 `Child(0)`/子项序号约定一致）。
            geometry_push(access, box_path, GeometryNodeKind::Scroll, adaptives, nodes);
            if let Some(content) = element.node().children().first() {
                access.push(LowerStep::Child(0));
                box_path.push(0);
                geometry_element(content, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
        }
        "adaptive" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            let selected = adaptives
                .iter()
                .find(|record| record.tree.is_none() && record.box_path == *box_path)
                .and_then(|record| record.selected_position);
            if let Some(position) = selected
                && let Some(child) = element.node().children().get(position)
            {
                access.push(LowerStep::Child(position));
                box_path.push(position);
                geometry_element(child, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
        }
        "virtual_list" => {
            // 虚拟列表：占位盒几何 + 每个实现项（按实现升序 = 占位盒 laid 子项下标）沿节点本帧缓存递归；
            // 实现项的身份段 `/@<id>` 与交互目标/焦点 id/语义节点的路径一致。
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            if let Some(ops) = element.node().as_virtual_list() {
                for (position, (_, id, item)) in ops.cached_items().into_iter().enumerate() {
                    access.push(LowerStep::ItemId(id));
                    box_path.push(position);
                    geometry_element(&item, access, box_path, mount, adaptives, splits, nodes);
                    box_path.pop();
                    access.pop();
                }
            }
        }
        "split" => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            for (index, child) in element.node().children().iter().enumerate() {
                access.push(LowerStep::Child(index));
                box_path.push(index);
                geometry_element(child, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
            if splits
                .iter()
                .any(|split| split.tree.is_none() && split.access.as_slice() == access.as_slice())
                && let Some(mut divider_path) = translate_path(box_path, adaptives)
            {
                divider_path.push(2);
                nodes.push(GeometryNode {
                    path: format!("{}#divider", access_key(access)),
                    kind: GeometryNodeKind::Divider,
                    laid_path: divider_path,
                });
            }
        }
        _ => {
            geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
            for (index, child) in element.node().children().iter().enumerate() {
                access.push(LowerStep::Child(index));
                box_path.push(index);
                geometry_element(child, access, box_path, mount, adaptives, splits, nodes);
                box_path.pop();
                access.pop();
            }
        }
    }
}

/// `Box` 子项树：子项不是 `Element`，按声明顺序追加 `Child(index)`/子项序号（与既有 `/0`、`/0/0` 路径一致）。
pub(super) fn geometry_box_tree(
    scene: &GelvBox,
    access: &mut Vec<LowerStep>,
    box_path: &mut Vec<usize>,
    adaptives: &[AdaptiveRecord],
    nodes: &mut Vec<GeometryNode>,
) {
    for (index, child) in scene.children.iter().enumerate() {
        access.push(LowerStep::Child(index));
        box_path.push(index);
        geometry_push(access, box_path, GeometryNodeKind::Box, adaptives, nodes);
        geometry_box_tree(child, access, box_path, adaptives, nodes);
        box_path.pop();
        access.pop();
    }
}

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 构建一帧的挂载结果：命中映射、状态层叠画、窗口级焦点环、图标项与文本项。
    #[allow(clippy::too_many_lines, clippy::too_many_arguments)] // 场景由命中映射、叠画、焦点环、图标与文本项多段组成，顺序完整展开便于审查绘制层；输入（laid/文本路径/视口/分隔条/图标/浮层内容场景与尺寸/嵌套锚点）都来自布局帧局部。
    pub(super) fn build_scene(
        &self,
        laid: LaidOutBox,
        content_paths: &[Vec<usize>],
        text_wrap_slots: &[TextWrapSlot],
        motion_phase: f64,
        viewport_dp: Size,
        splits: Vec<SplitRuntime>,
        icon_items: Vec<IconPaintItem>,
        overlay_contents: BTreeMap<OverlayKey, OverlayContentScene>,
        overlay_content_sizes: BTreeMap<OverlayKey, Size>,
        overlay_nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)>,
    ) -> FrameScene {
        let ctx = LayoutContext::new(&self.theme, viewport_dp);
        let snapshot = self.theme.snapshot();
        let mut hit_targets = HashMap::new();
        let mut overlays = Vec::new();
        let mut focus_ring = None;
        let ring_scope = self.focused_scope_ring(None);
        let focused_now = self.focus.focused().cloned();
        for entry in self.mount.targets.values() {
            if !entry.active || entry.kind != TargetKind::Pressable || entry.tree.is_some() {
                continue;
            }
            let Some(laid_path) = &entry.laid_path else {
                continue;
            };
            hit_targets.insert(laid_path.clone(), entry.pointer_id.clone());
            let weights = entry.layer.weights();
            let surface =
                entry
                    .background
                    .map_or(StateSurface::Neutral(tokens::BG_SURFACE), |background| {
                        if background == tokens::ACCENT_DEFAULT {
                            StateSurface::Accent
                        } else if background == tokens::DANGER_DEFAULT {
                            StateSurface::Danger
                        } else {
                            StateSurface::Neutral(background)
                        }
                    });
            let paint = state_layer::paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            let Some(node) = laid_node_at(&laid, laid_path) else {
                continue;
            };
            if entry.background.is_some()
                && (weights.hover > 0.0
                    || weights.pressed > 0.0
                    || weights.selected > 0.0
                    || weights.disabled > 0.0)
            {
                let rect = node.geometry.hit_rect;
                if rect.size.width > 0.0 && rect.size.height > 0.0 {
                    let radius_dp = entry.radius.map_or(0.0, |token| ctx.length_dp(token));
                    overlays.push(StateOverlay {
                        rect,
                        radius_dp,
                        color: paint.background,
                    });
                }
            }
            if let Some(color) = paint.focus_ring {
                // 覆盖式容器焦点环（`FocusScope::focus_ring`）生效时，聚焦成员自身不再画环（环在容器边缘）。
                if ring_scope.is_some() && focused_now.as_ref() == Some(&entry.focus_id) {
                    continue;
                }
                let radius_dp = entry
                    .focus_radius
                    .or(entry.radius)
                    .map_or(0.0, |token| ctx.length_dp(token));
                focus_ring = Some(FocusRingPaint {
                    rect: node.geometry.border_box,
                    radius_dp,
                    color,
                    width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                    gap_dp: ctx.length_dp(FOCUS_RING_GAP),
                });
            }
        }
        for entry in self.mount.targets.values() {
            if !entry.active || entry.kind != TargetKind::SplitDivider || entry.tree.is_some() {
                continue;
            }
            let Some(split) = splits.iter().find(|split| split.target_key == entry.key) else {
                continue;
            };
            let weights = entry.layer.weights();
            if weights.focus_visible <= 0.0 {
                continue;
            }
            let paint = state_layer::paint_state(
                weights,
                StateSurface::Neutral(tokens::BG_SURFACE),
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            if let Some(color) = paint.focus_ring {
                focus_ring = Some(FocusRingPaint {
                    rect: split.divider_hit,
                    radius_dp: 0.0,
                    color,
                    width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                    gap_dp: ctx.length_dp(FOCUS_RING_GAP),
                });
            }
        }
        if let Some((scope_key, radius)) = &ring_scope
            && let Some(scope) = self.mount.scopes.get(scope_key)
            && let Some(laid_path) = translate_path(&scope.box_path, &self.mount.adaptives)
            && let Some(node) = laid_node_at(&laid, &laid_path)
        {
            focus_ring = Some(FocusRingPaint {
                rect: node.geometry.border_box,
                radius_dp: ctx.length_dp(*radius),
                color: crate::color::resolve(snapshot, tokens::FOCUS_RING),
                width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                gap_dp: ctx.length_dp(FOCUS_RING_GAP),
            });
        }
        let mut text_items = Vec::new();
        for (index, path) in content_paths.iter().enumerate() {
            let Some(text) = self.live_texts.get(index) else {
                continue;
            };
            let Some(laid_path) = translate_path(path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            let content = node.geometry.content_box;
            // 绘制重排使用测量时的同一换行上界：单行自然宽盒不再把盒宽当上界而多折一行；窄盒折行、
            // 省略号与 max_lines 截断位置与测量一致。未记录时回退到布局内容宽。
            let max_width = match text_wrap_slots.get(index).and_then(TextWrapSlot::recorded) {
                Some(recorded) => recorded.max_width,
                None => Some(content.size.width),
            };
            text_items.push(TextSceneItem {
                text: text.clone(),
                origin: content.origin,
                max_width,
                clip: node.geometry.effective_clip,
            });
        }
        let geometry = self.current.as_ref().map_or_else(Vec::new, |current| {
            collect_geometry_nodes(current, &self.mount, &splits)
        });
        // 文本输入：命中目标（laid 路径 → 指针目标）与场景项（显示文本快照、内容几何、裁剪、焦点/只读/禁用）。
        let mut text_inputs = Vec::new();
        for place in &self.mount.text_input_places {
            // 浮层内容里的文本输入在各自内容场景里（OverlayContentScene::text_inputs）；基础场景只含基础树。
            if place.tree.is_some() {
                continue;
            }
            hit_targets.insert(place.laid_path.clone(), place.pointer_id.clone());
            let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
                continue;
            };
            let scroll_y = self.text_input_scroll_y(place.owner);
            text_inputs.push(TextInputPlacement {
                // 内容原点减去内部纵向滚动偏移：文本/占位/光标/选区都随滚动上移，裁剪仍为可见内容盒。
                origin: Point::new(place.origin.x, place.origin.y - scroll_y),
                content_width: place.content_width,
                clip: place.clip,
                role: slot.text_role,
                tone: slot.tone,
                multiline: slot.state.is_multiline(),
                placeholder: slot.placeholder.clone(),
                display: slot.state.display(),
                committed_empty: slot.state.text().is_empty(),
                focused: self.mount.text_inputs.is_focused(place.owner) && !place.disabled,
                disabled: place.disabled,
            });
        }
        FrameScene {
            motion_items: collect_motion_items(&laid, motion_phase, &self.theme),
            laid,
            overlays,
            focus_ring,
            icon_items,
            text_items,
            geometry,
            text_inputs,
            hit_targets,
            splits,
            scroll_bars: Vec::new(),
            overlay_contents,
            overlay_content_sizes,
            overlay_nested_anchors,
        }
    }
}
