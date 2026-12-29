//! 浮层内容布局、浮层场景构建与状态层路由。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 布局本帧的浮层内容（基础树顶层的 Popup/Modal content）：使用与基础树同一个 RuntimeHook lowering
    /// （身份键前缀 overlay:<key>、内容内交互目标/作用域归属 overlay:<key> 焦点作用域），按安全区约束测量
    /// 自然尺寸并布局；解析内容内 Adaptive/目标/作用域的 laid 路径，产出逐浮层内容场景（状态层/焦点环/
    /// 文本项/命中映射）与总尺寸（含表面内边距，供 position_for）。
    #[allow(clippy::too_many_lines)]
    pub(super) fn layout_overlay_contents(
        &mut self,
        viewport_dp: Size,
        text_leaf: Option<&TextLeafFactory>,
        base_text_count: usize,
        now: Duration,
    ) -> Result<OverlayContentLayout<M>, UiError> {
        let mut builds: Vec<OverlayContentBuild<M>> = Vec::new();
        let mut sizes: BTreeMap<OverlayKey, Size> = BTreeMap::new();
        let mut nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)> = BTreeMap::new();
        let mut nested_triggers: Vec<(OverlayKey, FocusId)> = Vec::new();
        let mut icon_semantics: Vec<IconSemanticRecord> = Vec::new();
        let mut virtual_reeval = false;
        let keys = match self.current.as_ref() {
            Some(current) => overlay_content_keys(current),
            None => Vec::new(),
        };
        // 当前元素树声明里的 open 值（本帧刚重建后的新值；接线槽里的 declared_open 要到本帧更晚的
        // sync_declarations 才更新）：内容内交互目标按它提前激活，打开首帧即可注册目标并计算 initial。
        // 同时记录各浮层的内容子项下标（Popup 内容为 children[1]、Modal 内容为 children[0]），用于把内容树
        // 里的嵌套浮层键换算成整棵元素树的声明键。
        let mut declared: BTreeMap<OverlayKey, bool> = BTreeMap::new();
        let mut content_index: BTreeMap<OverlayKey, usize> = BTreeMap::new();
        if let Some(current) = self.current.as_ref() {
            for declaration in collect_overlay_declarations(current) {
                match declaration.kind {
                    OverlayKind::Popup { open, .. } => {
                        declared.insert(declaration.key.clone(), open);
                        content_index.insert(declaration.key, 1);
                    }
                    OverlayKind::Modal { open, .. } => {
                        declared.insert(declaration.key.clone(), open);
                        content_index.insert(declaration.key, 0);
                    }
                    _ => {}
                }
            }
        }
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let safe = self.overlays.safe_size(viewport_dp);
        let inner_max = Size::new(
            (safe.width - padding * 2.0).max(0.0),
            (safe.height - padding * 2.0).max(0.0),
        );
        let mut next_text = base_text_count;
        for key in keys {
            // 已关闭且不在浮层宿主里的声明不 lowering 内容：未打开（或退场已结束）的浮层不绘制、不建交互目标/语义记录，
            // 因此内容子树里尚未支持的节点（如浮层内容内 ScrollArea——Select 的选项列表在所有状态下都声明着）不应让
            // 整个视图挂载失败；声明已打开 / 宿主处于 Opening/Open/Closing 时仍照常布局（含进场/退场首帧）。
            let content_live = declared.get(&key).copied().unwrap_or(false)
                || self.overlays.declaration_open(&key)
                || self.overlays.host().state(&key) != OverlayState::Closed;
            if !content_live {
                continue;
            }
            let target_start = self.mount.seen_targets.len();
            let scope_start = self.mount.seen_scopes.len();
            let adaptive_start = self.mount.adaptives.len();
            let image_start = self.mount.images.len();
            let icon_start = self.mount.icons.len();
            let input_start = self.mount.input_sightings.len();
            let scroll_start = self.mount.scroll_mounts.len();
            let split_start = self.mount.split_candidates.len();
            let virtual_start = self.mount.seen_virtual.len();
            let mut scroll_frames: Vec<ScrollAreaFrame> = Vec::new();
            let mut scroll_bars_local: Vec<ScrollBarLayer> = Vec::new();
            let mut scroll_mounts: Vec<ScrollMount<M>> = Vec::new();
            // 每个浮层内容树单独包装文本工厂：记录本树 Text 叶的换行上界（不留到下一棵浮层内容树）。
            let overlay_recorder = TextWrapRecorder::new(text_leaf.cloned());
            let overlay_factory = overlay_recorder.factory();

            let prefix = format!("overlay:{}", key.as_str());
            let scope_id = overlay_scope_id(&key);
            let (root_box, local_probes, nested_focus) = {
                let Some(current) = self.current.as_ref() else {
                    continue;
                };
                let Some(content) = overlay_content(current, &key) else {
                    continue;
                };
                // 内容树里嵌套的浮层（Popup/Tooltip/Modal/ToastHost）按整棵元素树的声明键入队：
                // Popup/Tooltip 触发者由内容 lowering 内联降低并用 AnchorProbe 记录内容局部锚点，
                // 同时记录触发者焦点目标作嵌套浮层打开时的 opener。
                let nested_keys = nested_overlay_keys(
                    &key,
                    content_index.get(&key).copied().unwrap_or(0),
                    content,
                );
                let mut hook = RuntimeHook {
                    mount: &mut self.mount,
                    theme: &self.theme,
                    clock: &self.clock,
                    reduced_motion: self.reduced_motion,
                    generation: self.page_generation,
                    text_leaf: overlay_factory.clone(),
                    pressable_stack: Vec::new(),
                    scope_stack: vec![scope_id],
                    overlay_keys: nested_keys,
                    overlay_anchors: BTreeMap::new(),
                    overlay_key: Some(key.clone()),
                    target_prefix: prefix.clone(),
                    trigger_focus: BTreeMap::new(),
                    image_intrinsics: &self.image_intrinsics,
                    viewport_dp,
                };
                let lowered = layout::lower_element_at(
                    content,
                    overlay_factory.as_ref(),
                    &[],
                    &[],
                    &mut hook,
                )?;
                let probes = std::mem::take(&mut hook.overlay_anchors);
                let focus = std::mem::take(&mut hook.trigger_focus);
                (lowered, probes, focus)
            };
            // 本浮层内容树 lowering 刚结束：此刻的槽只对应本树的 Text 叶。
            let overlay_text_slots = overlay_recorder.snapshot();
            let mut root_box = root_box;
            if root_box.width.is_none() {
                root_box.width = Some(SizeRule::Hug);
            }
            if root_box.height.is_none() {
                root_box.height = Some(SizeRule::Hug);
            }
            let theme = &self.theme;
            let constraints = crate::box_model::Constraints {
                min_width: 0.0,
                max_width: inner_max.width,
                min_height: 0.0,
                max_height: inner_max.height,
                available_width: inner_max.width,
                available_height: inner_max.height,
            };
            let measured = crate::box_model::measure_box(
                &root_box,
                constraints,
                &LayoutContext::new(theme, inner_max),
            );
            let inner_size = Size::new(
                measured.size.width.min(inner_max.width),
                measured.size.height.min(inner_max.height),
            );
            let total = Size::new(
                (measured.size.width + padding * 2.0).min(safe.width),
                (measured.size.height + padding * 2.0).min(safe.height),
            );
            let laid = crate::box_model::layout(&root_box, &LayoutContext::new(theme, inner_size));
            // 浮层内容里的虚拟列表：布局后按占位盒实测回填视口与每个实现项的实测高度（与基础树同一口径；
            // 占位盒的 laid 子项 = 本帧实现项，高度取实际排布后的 border box）。
            let content_virtual: Vec<String> = self.mount.seen_virtual[virtual_start..].to_vec();
            for origin in &content_virtual {
                let Some(box_path) = self
                    .mount
                    .virtual_lists
                    .get(origin)
                    .and_then(|kernel| kernel.box_path())
                else {
                    continue;
                };
                let Some(laid_path) =
                    translate_path_overlay(&box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let viewport = Size::new(
                    node.geometry.border_box.size.width.max(0.0),
                    node.geometry.border_box.size.height.max(0.0),
                );
                let Some(kernel) = self.mount.virtual_lists.get_mut(origin) else {
                    continue;
                };
                let heights: Vec<(usize, f64)> = kernel
                    .current_ids()
                    .into_iter()
                    .zip(node.children.iter())
                    .map(|(id, child)| (id, child.geometry.border_box.size.height.max(0.0)))
                    .collect();
                if kernel.finish_layout(viewport, &heights) {
                    virtual_reeval = true;
                }
            }
            // 嵌套浮层的触发者局部锚点（内容局部坐标；适配层按父浮层矩形 + 内边距换算成窗口坐标）。
            for (nested_key, rect) in collect_overlay_anchors(&local_probes) {
                nested_anchors.insert(nested_key, (key.clone(), rect));
            }
            nested_triggers.extend(nested_focus);
            // 内容树里的 Adaptive 记录：按选中方案改写 laid 路径（只处理本轮该浮层内容 lowering 产生的记录）。
            let raw_records: Vec<AdaptiveRecord> =
                self.mount.adaptives.drain(adaptive_start..).collect();
            let mut resolved: Vec<AdaptiveRecord> = Vec::new();
            for mut record in raw_records {
                let laid_path = translate_path_overlay(&record.box_path, &resolved, &key);
                let present = record.present;
                record.selected_position = laid_path
                    .as_deref()
                    .and_then(|path| laid_node_at(&laid, path))
                    .map(|node| {
                        let width = node.geometry.content_box.size.width;
                        let class_index = match layout::select_size_class(theme, width) {
                            layout::SizeClass::Compact => 0,
                            layout::SizeClass::Medium => 1,
                            layout::SizeClass::Expanded => 2,
                        };
                        present
                            .iter()
                            .take(class_index)
                            .filter(|present| **present)
                            .count()
                    });
                record.laid_path = laid_path;
                resolved.push(record);
            }
            self.mount.adaptives.extend(resolved);
            // 浮层内容内的交互目标/输入只在父层声明打开或宿主条目处于 Opening/Open 时激活（未打开的浮层
            // 内容不进入焦点顺序/命中/状态层；Closing 或关闭后由 close_scope 归还焦点，不再交互）。
            let live = declared.get(&key).copied().unwrap_or(false)
                || self.overlays.declaration_open(&key)
                || matches!(
                    self.overlays.host().state(&key),
                    OverlayState::Opening | OverlayState::Open
                );
            // 内容内矩形（浮层表面内区）：内容内图像/图标/输入的裁剪先与它相交，避免越出表面内边距绘制。
            let inner_bounds = Rect::new(0.0, 0.0, inner_size.width, inner_size.height);
            // 浮层内容内 SplitPane：本轮 lowering 收集的分隔条候选按内容 laid 树求几何、锚定第一窗格并登记
            // 分隔条目标（窗口坐标供命中/拖拽；内容局部命中矩形留给内容场景焦点环）。
            let split_candidates: Vec<SplitCandidate> =
                self.mount.split_candidates.drain(split_start..).collect();
            let host_shift = self.overlays.host().info(&key).and_then(|info| {
                matches!(
                    info.state,
                    OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                )
                .then(|| {
                    Point::new(
                        info.position.rect.origin.x + padding,
                        info.position.rect.origin.y + padding,
                    )
                })
            });
            let mut splits: Vec<SplitRuntime> = Vec::new();
            for candidate in split_candidates {
                let Some(laid_path) =
                    translate_path_overlay(&candidate.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(laid_node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let content_box = laid_node.geometry.content_box;
                let split_key = candidate.split_key.clone();
                let Some(geometry) = self.with_split_in(Some(&key), &candidate.access, |node| {
                    node.geometry(theme, content_box)
                }) else {
                    continue;
                };
                if let Some(diagnostic) = geometry.diagnostic {
                    let message = format!("{diagnostic}（SplitPane 身份路径 {split_key}）");
                    self.mount.diagnostics.push(message.clone());
                    return Err(UiError::new(message));
                }
                let _ = self.with_split_in(Some(&key), &candidate.access, |node| {
                    node.anchor_layout(&geometry);
                });
                let effective = clip_rect(
                    clip_rect(
                        laid_node.geometry.effective_clip.unwrap_or(inner_bounds),
                        Some(inner_bounds),
                    ),
                    Some(inner_bounds),
                );
                let local_divider_hit = clip_rect(geometry.divider_hit, Some(effective));
                let target_key = divider_key(&split_key);
                if candidate.draggable
                    && let Some(entry) = self.mount.targets.get_mut(&target_key)
                {
                    entry.active = live;
                    entry.tree = Some(key.clone());
                    entry.parent_focus.clone_from(&candidate.parent_focus);
                    entry.scope.clone_from(&candidate.parent_scope);
                    entry.focusable = true;
                    entry.role = FocusRole::Other;
                    entry.name.clone_from(&candidate.divider_name);
                    entry.split_key = Some(split_key.clone());
                }
                let (window_geometry, window_hit) = match host_shift {
                    Some(shift) => (
                        shift_split_geometry(&geometry, shift),
                        shift_rect(local_divider_hit, shift),
                    ),
                    None => (geometry, local_divider_hit),
                };
                splits.push(SplitRuntime {
                    key: split_key,
                    target_key,
                    access: candidate.access,
                    geometry: window_geometry,
                    divider_hit: window_hit,
                    local_divider_hit,
                    draggable: candidate.draggable,
                    tree: Some(key.clone()),
                });
            }
            // 内容内 ScrollArea：本轮 lowering 收集的滚动挂载点按内容 laid 树解析为局部滚动帧/滚动条
            // （布局已由占位盒的 ScrollViewportLayout 完成：内容按偏移排布并裁到视口）；窗口坐标在布局帧
            // 宿主已定位时换算并并入全局滚动帧（滚轮/滚动条/键盘/on_scroll 共用同一滚动运行时）。
            let content_scroll_mounts: Vec<ScrollMount<M>> =
                self.mount.scroll_mounts.drain(scroll_start..).collect();
            if !content_scroll_mounts.is_empty() {
                let (frames_local, bars_local) = resolve_scroll_frames(
                    &content_scroll_mounts,
                    &laid,
                    &self.mount.adaptives,
                    Some(&key),
                    theme,
                    &self.scroll_tokens,
                    self.reduced_motion,
                    now,
                );
                let resolved_mounts: Vec<ScrollMount<M>> = content_scroll_mounts
                    .into_iter()
                    .filter(|mount| {
                        translate_path_in(&mount.box_path, &self.mount.adaptives, Some(&key))
                            .and_then(|path| laid_node_at(&laid, &path).map(|_| ()))
                            .is_some()
                    })
                    .collect();
                scroll_frames = frames_local;
                scroll_bars_local = bars_local;
                scroll_mounts = resolved_mounts;
            }
            // 文本输入叶与图像叶不是文本项：在 drain 之前按本轮记录取下其 Box 路径集合，供 content_paths
            // 剔除（过滤后内容文本路径与 live_texts / overlay_text_slots 下标对齐）。
            let overlay_input_paths: BTreeSet<Vec<usize>> = self.mount.input_sightings
                [input_start..]
                .iter()
                .map(|sighting| sighting.box_path.clone())
                .collect();
            let overlay_image_paths: BTreeSet<Vec<usize>> = self.mount.images[image_start..]
                .iter()
                .map(|record| record.box_path.clone())
                .collect();
            // 浮层内容里的图像叶：只收集本轮该内容 lowering 产生的记录，按内容 laid 树翻译（未选中方案
            // 跳过）；裁剪 = 有效裁剪 ∩ 内容内矩形。
            let raw_images: Vec<ImageLeafRecord<M>> =
                self.mount.images.drain(image_start..).collect();
            let mut images = Vec::new();
            for record in raw_images {
                let Some(laid_path) =
                    translate_path_overlay(&record.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let clip = clip_rect(
                    node.geometry.effective_clip.unwrap_or(inner_bounds),
                    Some(inner_bounds),
                );
                images.push(OverlayContentImage {
                    key: record.key,
                    node: record.node,
                    rect: node.geometry.border_box,
                    clip: Some(clip),
                });
            }
            // 浮层内容里的低层图标：解析为绘制项（内容局部坐标/裁剪；随 Pressable 状态闭包重求值后的 tone）
            // 与信息性图标语义记录（键带 overlay 前缀、box/laid 路径相对内容 laid 树、rect 为内容局部坐标；
            // 映射进语义树由 runtime-uia 侧完成）。
            let raw_icons: Vec<IconRecord> = self.mount.icons.drain(icon_start..).collect();
            let snapshot = self.theme.snapshot();
            let mut icons = Vec::new();
            for record in raw_icons {
                let Some(laid_path) =
                    translate_path_overlay(&record.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let rect = node.geometry.border_box;
                if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
                    continue;
                }
                let clip = clip_rect(
                    node.geometry.effective_clip.unwrap_or(inner_bounds),
                    Some(inner_bounds),
                );
                icons.push(IconPaintItem {
                    key: record.key.clone(),
                    icon: record.icon,
                    rect,
                    color: crate::color::resolve(snapshot, record.tone.color_token()),
                    clip: Some(clip),
                });
                if !record.decorative
                    && let Some(name) = &record.name
                {
                    icon_semantics.push(IconSemanticRecord {
                        key: record.key.clone(),
                        role: Role::Image,
                        name: name.clone(),
                        attrs: record.attrs.clone(),
                        box_path: record.box_path.clone(),
                        laid_path: Some(laid_path),
                        rect,
                    });
                }
            }
            // 浮层内容里的文本输入：只在浮层内容激活（live）时解析为活动记录（相对内容 laid 树的路径 +
            // 内容局部内容区/裁剪）；owner/句柄同步、焦点目标与场景项由 resolve_text_inputs 统一处理。
            let raw_inputs: Vec<InputSighting<M>> =
                self.mount.input_sightings.drain(input_start..).collect();
            let mut inputs = Vec::new();
            if live {
                for record in raw_inputs {
                    let Some(laid_path) =
                        translate_path_overlay(&record.box_path, &self.mount.adaptives, &key)
                    else {
                        continue;
                    };
                    let Some(node) = laid_node_at(&laid, &laid_path) else {
                        continue;
                    };
                    let content = node.geometry.content_box;
                    let clip = clip_rect(
                        clip_rect(content, node.geometry.effective_clip),
                        Some(inner_bounds),
                    );
                    inputs.push(OverlayInputRecord {
                        record,
                        laid_path,
                        origin: content.origin,
                        content_width: content.size.width,
                        content,
                        clip,
                    });
                }
            }
            let new_targets: Vec<String> = self.mount.seen_targets[target_start..].to_vec();
            for target_key in &new_targets {
                let Some(entry) = self.mount.targets.get(target_key) else {
                    continue;
                };
                if entry.kind == TargetKind::SplitDivider {
                    continue;
                }
                let box_path = entry.box_path.clone();
                let laid_path = translate_path_overlay(&box_path, &self.mount.adaptives, &key);
                let exists = laid_path
                    .as_deref()
                    .is_some_and(|path| laid_node_at(&laid, path).is_some());
                if let Some(entry) = self.mount.targets.get_mut(target_key) {
                    entry.tree = Some(key.clone());
                    entry.active = exists && live;
                    entry.laid_path = if exists { laid_path } else { None };
                }
            }
            let new_scopes: Vec<String> = self.mount.seen_scopes[scope_start..].to_vec();
            for scope_key in &new_scopes {
                let Some(scope_entry) = self.mount.scopes.get(scope_key) else {
                    continue;
                };
                let box_path = scope_entry.box_path.clone();
                let exists = translate_path_overlay(&box_path, &self.mount.adaptives, &key)
                    .as_deref()
                    .is_some_and(|path| laid_node_at(&laid, path).is_some());
                if let Some(scope_entry) = self.mount.scopes.get_mut(scope_key) {
                    scope_entry.tree = Some(key.clone());
                    scope_entry.active = exists;
                }
            }
            // 文本项：与 evaluate_live 同序切出本内容树的文本（内容路径先序 = 文本顺序）。
            let mut content_paths = Vec::new();
            collect_content_paths(&root_box, &mut Vec::new(), &mut content_paths);
            // 文本输入叶与图像叶不是文本项：与基础树一样剔除（集合已在 drain 前取下），过滤后路径与
            // 文本记录槽/文本顺序对齐。
            content_paths.retain(|path| {
                !overlay_input_paths.contains(path) && !overlay_image_paths.contains(path)
            });
            let mut text_items = Vec::new();
            for (index, path) in content_paths.iter().enumerate() {
                let Some(text) = self.live_texts.get(next_text + index) else {
                    continue;
                };
                let Some(laid_path) = translate_path_overlay(path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                let content_box = node.geometry.content_box;
                // 绘制重排使用测量时的换行上界（与布局一致）；未记录时回退到内容宽。
                let max_width = match overlay_text_slots
                    .get(index)
                    .and_then(TextWrapSlot::recorded)
                {
                    Some(recorded) => recorded.max_width,
                    None => Some(content_box.size.width),
                };
                text_items.push(TextSceneItem {
                    text: text.clone(),
                    origin: content_box.origin,
                    max_width,
                    clip: node.geometry.effective_clip,
                });
            }
            // 内容几何读回（供 ViewGeometry.overlays 内容元素身份路径/几何）：元素树身份路径与
            // runtime_semantics 的 origin 编码一致（浮层内容子项下标：Popup=1、Modal=0）；矩形为内容局部坐标。
            let mut geometry: Vec<(String, Rect)> = Vec::new();
            let element_path = overlay_element_path(&key);
            let content_path = if element_path == "/" {
                format!("/{}", content_index.get(&key).copied().unwrap_or(0))
            } else {
                format!(
                    "{}/{}",
                    element_path,
                    content_index.get(&key).copied().unwrap_or(0)
                )
            };
            let content_prefix = format!("overlay:{}", key.as_str());
            let inner_element_path = |identity: &str| -> Option<String> {
                let inner = identity.strip_prefix(&content_prefix)?;
                if inner.is_empty() {
                    None
                } else if inner == "/" {
                    Some(content_path.clone())
                } else {
                    Some(format!("{content_path}{inner}"))
                }
            };
            let mut push_geometry = |path: String, rect: Rect| {
                if rect.size.width > 0.0
                    && rect.size.height > 0.0
                    && !geometry.iter().any(|(existing, _)| existing == &path)
                {
                    geometry.push((path, rect));
                }
            };
            push_geometry(content_path.clone(), laid.geometry.border_box);
            for target_key in &new_targets {
                let Some(entry) = self.mount.targets.get(target_key) else {
                    continue;
                };
                if !entry.active || entry.kind != TargetKind::Pressable {
                    continue;
                }
                let Some(inner) = inner_element_path(&entry.key) else {
                    continue;
                };
                let Some(laid_path) = &entry.laid_path else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, laid_path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            for scope_key in &new_scopes {
                let Some(scope) = self.mount.scopes.get(scope_key) else {
                    continue;
                };
                if !scope.active {
                    continue;
                }
                let Some(inner) = inner_element_path(&scope.key) else {
                    continue;
                };
                let Some(path) =
                    translate_path_overlay(&scope.box_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            for input in &inputs {
                let Some(inner) = inner_element_path(&input.record.key) else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &input.laid_path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            for icon in &icons {
                let Some(inner) = inner_element_path(&icon.key) else {
                    continue;
                };
                push_geometry(inner, icon.rect);
            }
            for image in &images {
                let Some(inner) = inner_element_path(&image.key) else {
                    continue;
                };
                push_geometry(inner, image.rect);
            }
            // 内容内 SplitPane 分隔条几何（<SplitPane 元素路径>#divider，与基础树分隔条路径同一编码；内容局部
            // 命中矩形）。
            for split in &splits {
                let Some(inner) = inner_element_path(&split.key) else {
                    continue;
                };
                push_geometry(format!("{inner}#divider"), split.local_divider_hit);
            }
            for (mount, frame) in scroll_mounts.iter().zip(scroll_frames.iter()) {
                let Some(inner) = inner_element_path(&mount.key) else {
                    continue;
                };
                push_geometry(inner, frame.geometry.viewport);
            }
            for (index, text_path) in content_paths.iter().enumerate() {
                let Some(text_key) = self.live_text_keys.get(next_text + index) else {
                    continue;
                };
                let Some(inner) = inner_element_path(text_key) else {
                    continue;
                };
                let Some(laid_path) =
                    translate_path_overlay(text_path, &self.mount.adaptives, &key)
                else {
                    continue;
                };
                let Some(node) = laid_node_at(&laid, &laid_path) else {
                    continue;
                };
                push_geometry(inner, node.geometry.border_box);
            }
            next_text += content_paths.len();
            // 命中映射只含本浮层内容树里活动的 Pressable 目标（状态层叠画/焦点环在 reconcile_layers
            // 之后由 build_overlay_scene 按最新状态层权重构建，避免一帧滞后）。
            let mut hit_targets = HashMap::new();
            for target_key in &new_targets {
                let Some(entry) = self.mount.targets.get(target_key) else {
                    continue;
                };
                if !entry.active || entry.kind != TargetKind::Pressable {
                    continue;
                }
                if let Some(laid_path) = &entry.laid_path {
                    hit_targets.insert(laid_path.clone(), entry.pointer_id.clone());
                }
            }
            // 文本输入在命中映射里同样可命中（指针按下聚焦/定位光标；禁用时返回 disabled）。
            for input in &inputs {
                hit_targets.insert(
                    input.laid_path.clone(),
                    text_input_pointer_id(&input.record.key),
                );
            }
            builds.push(OverlayContentBuild {
                key: key.clone(),
                laid,
                targets: new_targets,
                text_items,
                hit_targets,
                inner_size,
                images,
                icons,
                inputs,
                geometry,
                scroll_frames,
                scroll_bars_local,
                scroll_mounts,
                splits,
            });
            sizes.insert(key, total);
        }
        self.overlay_trigger_focus.extend(nested_triggers);
        Ok(OverlayContentLayout {
            builds,
            sizes,
            nested_anchors,
            icon_semantics,
            virtual_reeval,
        })
    }

    /// 由布局中间结果构建单个浮层内容场景：按当前状态层权重生成状态层叠画、焦点环与命中映射
    /// （在 sync_focus/reconcile_layers 之后调用，内容内目标获得焦点时本帧即可绘制焦点环）。
    #[allow(clippy::too_many_lines)] // 场景由状态层叠画/焦点环/文本输入/滚动条/空几何按固定顺序完整展开。
    pub(super) fn build_overlay_scene(
        &self,
        build: OverlayContentBuild<M>,
        motion_phase: f64,
    ) -> OverlayContentScene {
        let OverlayContentBuild {
            key,
            laid,
            targets,
            text_items,
            hit_targets,
            inner_size,
            images,
            icons,
            inputs: _inputs,
            geometry,
            scroll_frames: _scroll_frames,
            scroll_bars_local,
            scroll_mounts: _scroll_mounts,
            splits,
        } = build;
        let ctx = LayoutContext::new(&self.theme, inner_size);
        let snapshot = self.theme.snapshot();
        let mut overlays = Vec::new();
        let mut focus_ring = None;
        let ring_scope = self.focused_scope_ring(Some(&key));
        let focused_now = self.focus.focused().cloned();
        for target_key in &targets {
            let Some(entry) = self.mount.targets.get(target_key) else {
                continue;
            };
            if !entry.active || entry.kind != TargetKind::Pressable {
                continue;
            }
            let Some(laid_path) = &entry.laid_path else {
                continue;
            };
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
        // 内容内 SplitPane 分隔条焦点环（内容局部命中矩形；半径 0 与基础树分隔条同一口径）。
        for split in &splits {
            let Some(entry) = self.mount.targets.get(&split.target_key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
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
                    rect: split.local_divider_hit,
                    radius_dp: 0.0,
                    color,
                    width_dp: ctx.length_dp(FOCUS_RING_WIDTH),
                    gap_dp: ctx.length_dp(FOCUS_RING_GAP),
                });
            }
        }
        // 内容内配置了容器焦点环的 FocusScope（如 Select 的 Listbox）：环画在容器边缘（内容局部坐标，
        // 适配层按表面内边距平移后于窗口级绘制，不被滚动裁剪吞掉）。
        if let Some((scope_key, radius)) = &ring_scope
            && let Some(scope) = self.mount.scopes.get(scope_key)
            && let Some(laid_path) =
                translate_path_overlay(&scope.box_path, &self.mount.adaptives, &key)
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
        // 内容内文本输入场景项（局部坐标；适配层按浮层内矩形平移后排版文本/叠画光标选区）。
        let mut text_inputs = Vec::new();
        for place in &self.mount.text_input_places {
            if place.tree.as_ref() != Some(&key) {
                continue;
            }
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
        OverlayContentScene {
            motion_items: collect_motion_items(&laid, motion_phase, &self.theme),
            laid,
            overlays,
            focus_ring,
            text_items,
            hit_targets,
            icons,
            image_keys: images.into_iter().map(|image| image.key).collect(),
            text_inputs,
            geometry,
            scroll_bars: content_scroll_bars(
                &self.theme,
                self.overlays.host().info(&key),
                &scroll_bars_local,
            ),
            inner_size,
        }
    }
}
