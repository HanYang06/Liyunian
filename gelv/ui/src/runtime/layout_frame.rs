//! 布局帧求值与 Pressable/Split 的 lowering 路径访问。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 把本帧沿身份路径与 lowered 路径定位 `SplitNode` 求几何的闭包（不修改状态）。`tree` 为 None 时从
    /// 当前根定位；Some(key) 时从该浮层声明的内容元素定位（访问路径相对内容树）。
    pub(super) fn with_split_in<R>(
        &self,
        tree: Option<&OverlayKey>,
        access: &[LowerStep],
        f: impl FnOnce(&SplitNode<M>) -> R,
    ) -> Option<R> {
        let current = self.current.as_ref()?;
        let (root, key_prefix) = match tree {
            Some(key) => (
                overlay_content(current, key)?,
                format!("overlay:{}", key.as_str()),
            ),
            None => (current, String::new()),
        };
        let mut prefix = Vec::new();
        let element = locate_element(root, access, &mut prefix, &key_prefix, &self.mount.targets)?;
        let node = element.node().as_any().downcast_ref::<SplitNode<M>>()?;
        Some(f(node))
    }

    /// 沿身份路径定位 `PressableNode` 的闭包（激活/求值读取节点闭包用）。`tree` 为 `None` 时从当前根定位，
    /// `Some(key)` 时从该浮层声明的内容元素定位（身份键带 `overlay:<key>` 前缀）。
    pub(super) fn with_pressable<R>(
        &self,
        tree: Option<&OverlayKey>,
        access: &[LowerStep],
        f: impl FnOnce(&PressableNode<M>) -> R,
    ) -> Option<R> {
        let current = self.current.as_ref()?;
        let (root, key_prefix) = match tree {
            Some(key) => (
                overlay_content(current, key)?,
                format!("overlay:{}", key.as_str()),
            ),
            None => (current, String::new()),
        };
        let mut prefix = Vec::new();
        let element = locate_element(root, access, &mut prefix, &key_prefix, &self.mount.targets)?;
        let node = element.node().as_any().downcast_ref::<PressableNode<M>>()?;
        Some(f(node))
    }

    /// 布局阶段：使用 `text_leaf` 把根元素降成 Box 并布局，同步 Adaptive 选择、焦点/作用域、SplitPane
    /// 几何与状态层，构建绘制/命中场景。返回是否需要再次「求值 → 布局」轮（新挂载目标首次对账后
    /// 公共状态快照发生变化时为真；页面 `view`/`update` 不参与循环）。
    ///
    /// # Errors
    ///
    /// lowering 失败（静态诊断/未知节点/缺少文本工厂）、文本输入双绑定诊断或 SplitPane 最小和溢出诊断
    /// （`SPLIT_OVERFLOW_DIAGNOSTIC`）时返回可读 `UiError`；SplitPane 诊断同时记入 `MountState::diagnostics`。
    #[allow(clippy::too_many_lines)]
    // 一帧的 lowering/Adaptive 选择/焦点同步/对账/场景按顺序完整展开，便于审查帧管线。
    #[allow(dead_code)] // 平台无关的布局入口（无环境）；真实窗口走 layout_frame_with，测试走本包装。
    pub(crate) fn layout_frame(
        &mut self,
        viewport_dp: Size,
        text_leaf: Option<&TextLeafFactory>,
        now: Duration,
    ) -> Result<bool, UiError> {
        self.layout_frame_with(viewport_dp, text_leaf, now, None)
    }

    /// 同 [`Self::layout_frame`]，额外带文本输入环境（真实窗口的塑形快照/剪贴板等；焦点变化触发的失焦
    /// preedit 提交与 on_blur 需要真实几何宿主，无环境时用空宿主）。
    ///
    /// # Errors
    ///
    /// 同 [`Self::layout_frame`]。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn layout_frame_with(
        &mut self,
        viewport_dp: Size,
        text_leaf: Option<&TextLeafFactory>,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> Result<bool, UiError> {
        self.viewport_dp = viewport_dp;
        self.mount.begin_pass();
        // 文本叶测量包装：记录每个 Text 叶测量时实际使用的换行上界，绘制重排复用同一上界。
        let base_recorder = TextWrapRecorder::new(text_leaf.cloned());
        let base_factory = base_recorder.factory();
        let (root_box, content_paths, overlay_probes) = {
            let current = self
                .current
                .as_ref()
                .ok_or_else(|| UiError::new("运行时没有当前挂载元素"))?;
            let overlay_keys = crate::overlays_wiring::base_overlay_keys(current);
            let mut hook = RuntimeHook {
                mount: &mut self.mount,
                theme: &self.theme,
                clock: &self.clock,
                reduced_motion: self.reduced_motion,
                generation: self.page_generation,
                text_leaf: base_factory.clone(),
                pressable_stack: Vec::new(),
                scope_stack: Vec::new(),
                overlay_keys,
                overlay_anchors: BTreeMap::new(),
                image_intrinsics: &self.image_intrinsics,
                overlay_key: None,
                target_prefix: String::new(),
                trigger_focus: BTreeMap::new(),
                viewport_dp,
            };
            let root_box =
                layout::lower_element_at(current, base_factory.as_ref(), &[], &[], &mut hook)?;
            // 锚点探针在布局（arrange）时才写入矩形：把观测槽带出 lowering，布局完成后统一收集。
            let overlay_probes = std::mem::take(&mut hook.overlay_anchors);
            let trigger_focus = std::mem::take(&mut hook.trigger_focus);
            drop(hook);
            self.overlay_trigger_focus = trigger_focus;
            let mut paths = Vec::new();
            collect_content_paths(&root_box, &mut Vec::new(), &mut paths);
            // 文本输入叶不进入通用文本项（由适配层按 TextInputPlacement 单独排版/叠画光标选区）；
            // 过滤后 content_paths 与 live_texts（真实 Text 叶）一一对应。
            let input_paths: BTreeSet<Vec<usize>> = self
                .mount
                .input_sightings
                .iter()
                .map(|sighting| sighting.box_path.clone())
                .collect();
            // 图像叶也带 Box 内容测量回调（`ImageLeafMeasure`），不是文本叶：与文本输入叶一样从
            // 文本路径里剔除，过滤后 `content_paths` 与 lowering 的 Text 叶顺序（文本记录槽顺序）一一对应。
            let image_paths: BTreeSet<Vec<usize>> = self
                .mount
                .images
                .iter()
                .map(|record| record.box_path.clone())
                .collect();
            paths.retain(|path| !input_paths.contains(path) && !image_paths.contains(path));
            (root_box, paths, overlay_probes)
        };
        // 基础树 lowering 刚结束、布局尚未开始：此刻的槽只对应基础树的 Text 叶（文本输入叶的测量
        // 发生在布局期间，之后分配的槽不属于基础树文本项）。
        let base_text_slots = base_recorder.snapshot();
        // evaluate_live 阶段虚拟列表求值诊断（例如重复 key）：以可读 `UiError` 结束宿主，不静默吞掉。
        if let Some(message) = self.mount.virtual_error.take() {
            self.mount.diagnostics.push(message.clone());
            return Err(UiError::new(message));
        }
        // 滚动接线：取本轮 lowering 收集的挂载点；布局前先观察父层/`update` 对共享句柄的偏移修改
        // （程序化 `scroll_to*` 等）并推进程序化动画（`advance(now)`），使占位盒 `arrange` 用最新偏移。
        let scroll_mounts = std::mem::take(&mut self.mount.scroll_mounts);
        let scroll_states: Vec<ScrollState> = scroll_mounts
            .iter()
            .map(|mount| mount.state.clone())
            .collect();
        let _ = self.scroll.note_programmatic(&scroll_states, now);
        let _ = self.scroll.advance_animations(&scroll_states, now);
        let laid = root_box.layout(&self.theme, viewport_dp);
        self.overlay_anchors = collect_overlay_anchors(&overlay_probes);
        // 1) Adaptive：按最终内容宽度确定选中方案位置（只把选中方案里的目标/作用域视为活动）。
        // 主题克隆一份本地持有：后面的 resolve_text_inputs 需要可变借用 self（与 Split 闭包共用同一份已预热主题）。
        let theme_owned = self.theme.clone();
        let theme = &theme_owned;
        let records = std::mem::take(&mut self.mount.adaptives);
        let mut resolved: Vec<AdaptiveRecord> = Vec::with_capacity(records.len());
        for mut record in records {
            let laid_path = translate_path(&record.box_path, &resolved);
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
        self.mount.adaptives = resolved;
        // 1.5) 图像叶：把 lowering 记录按 Adaptive 路径翻译为 laid 路径，取最终 border box 与有效裁剪。
        // 未选中方案内的图像叶 `translate_path` 返回 None（不收集、不挂载、不交付回调）。
        let mut image_items = Vec::new();
        for record in std::mem::take(&mut self.mount.images) {
            let Some(laid_path) = translate_path(&record.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(laid_node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            image_items.push(FrameImageItem {
                key: record.key,
                node: record.node,
                border_box: laid_node.geometry.border_box,
                clip: laid_node.geometry.effective_clip,
            });
        }
        self.image_items = image_items;
        // 2) 目标与作用域的 lowered 路径翻译成 laid 路径；未选中方案里的不活动。
        let seen_targets = self.mount.seen_targets.clone();
        for key in &seen_targets {
            let Some(entry) = self.mount.targets.get(key) else {
                continue;
            };
            if entry.kind == TargetKind::SplitDivider {
                continue;
            }
            let box_path = entry.box_path.clone();
            let laid_path = translate_path(&box_path, &self.mount.adaptives);
            let exists = laid_path
                .as_deref()
                .is_some_and(|path| laid_node_at(&laid, path).is_some());
            if let Some(entry) = self.mount.targets.get_mut(key) {
                entry.active = exists;
                entry.laid_path = if exists { laid_path } else { None };
            }
        }
        let seen_scopes = self.mount.seen_scopes.clone();
        for key in &seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            let box_path = scope.box_path.clone();
            let exists = translate_path(&box_path, &self.mount.adaptives)
                .as_deref()
                .is_some_and(|path| laid_node_at(&laid, path).is_some());
            if let Some(scope) = self.mount.scopes.get_mut(key) {
                scope.active = exists;
            }
        }
        // 2.5) 文本输入延后到浮层内容布局之后统一解析（基础树 + 浮层内容树合并为一次 sync）。
        // 3) SplitPane：布局后求几何、锚定第一窗格尺寸、登记分隔条目标，并报告最小和溢出诊断。
        let candidates = std::mem::take(&mut self.mount.split_candidates);
        let mut splits = Vec::new();
        for candidate in candidates {
            if candidate.tree.is_some() {
                // 浮层内容内的 SplitPane 候选由内容布局（`layout_overlay_contents`）按内容 laid 树处理。
                continue;
            }
            let Some(laid_path) = translate_path(&candidate.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(laid_node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            let content_box = laid_node.geometry.content_box;
            let split_key = candidate.split_key.clone();
            let Some(geometry) = self.with_split_in(None, &candidate.access, |node| {
                node.geometry(theme, content_box)
            }) else {
                continue;
            };
            if let Some(diagnostic) = geometry.diagnostic {
                let message = format!("{diagnostic}（SplitPane 身份路径 {split_key}）");
                self.mount.diagnostics.push(message.clone());
                return Err(UiError::new(message));
            }
            let _ = self.with_split_in(None, &candidate.access, |node| {
                node.anchor_layout(&geometry);
            });
            let target_key = divider_key(&split_key);
            // 分隔条命中矩形继承 SplitPane 的有效裁剪（被祖先裁剪的部分不命中）。
            let divider_hit = clip_rect(geometry.divider_hit, laid_node.geometry.effective_clip);
            if candidate.draggable
                && let Some(entry) = self.mount.targets.get_mut(&target_key)
            {
                entry.active = true;
                entry.parent_focus.clone_from(&candidate.parent_focus);
                entry.scope.clone_from(&candidate.parent_scope);
                entry.focusable = true;
                entry.role = FocusRole::Other;
                entry.name.clone_from(&candidate.divider_name);
                entry.split_key = Some(split_key.clone());
            }
            splits.push(SplitRuntime {
                key: split_key,
                target_key,
                access: candidate.access,
                geometry,
                divider_hit,
                local_divider_hit: divider_hit,
                draggable: candidate.draggable,
                tree: None,
            });
        }
        // 4) 滚动区域帧与滚动条绘制数据：挂载点的 lowered 路径经 Adaptive 选择翻译成 laid 路径取占位盒
        //    （未选中方案里的挂载点跳过）；视口 = 占位盒 border box，有效可见区域 = 占位盒 `effective_clip`
        //    （祖先裁剪 ∩ 自身 clip）；视口/内容已由占位盒 `arrange` 写回共享句柄。布局夹取后同步 on_scroll
        //    pending/基线（纯布局收敛不触发通知）。
        let (scroll_frames, scroll_bars) = resolve_scroll_frames(
            &scroll_mounts,
            &laid,
            &self.mount.adaptives,
            None,
            &self.theme,
            &self.scroll_tokens,
            self.reduced_motion,
            now,
        );
        self.scroll_frames = scroll_frames;
        self.scroll_bars = scroll_bars;
        self.scroll_mounts = scroll_mounts;
        self.scroll.sync_areas(&self.scroll_frames);
        // 4.5) 浮层内容（基础树顶层 Popup/Modal content）：用同一个 RuntimeHook lowering/布局（前缀
        //      overlay:<key>、目标作用域 = overlay:<key>），产出逐浮层内容场景与命中映射；其文本追加在
        //      基础树文本之后（evaluate_live 同序收集）。
        let base_text_count = content_paths.len();
        let OverlayContentLayout {
            builds: mut overlay_builds,
            sizes: overlay_content_sizes,
            nested_anchors: overlay_nested_anchors,
            icon_semantics,
            virtual_reeval: overlay_virtual_reeval,
        } = self.layout_overlay_contents(viewport_dp, text_leaf, base_text_count, now)?;
        // 浮层内容内 SplitPane 的运行记录并入场景分隔条表（带 tree 标记：基础树命中/几何按 tree 过滤，
        // 浮层内容分隔条由内容命中路径与场景统一查找）；基础树记录在前、内容记录按声明顺序在后。
        splits.extend(
            overlay_builds
                .iter()
                .flat_map(|build| build.splits.iter().cloned()),
        );
        // 4.6) 虚拟列表：布局后按占位盒实测回填视口与每个实现项的实测高度（前缀偏移/锚定/待修正由
        //      `VirtualListState` 处理），总高度/偏移/视口变化或待修正请求完成时再跑一轮求值→布局。
        //      浮层内容里的虚拟列表不在本帧回填范围（lowering 已拒绝浮层内 VirtualList）。
        let mut virtual_reeval = false;
        let virtual_origins = self.mount.seen_virtual.clone();
        for origin in &virtual_origins {
            if origin.starts_with("overlay:") {
                continue;
            }
            let Some(kernel) = self.mount.virtual_lists.get_mut(origin) else {
                continue;
            };
            let Some(box_path) = kernel.box_path() else {
                continue;
            };
            let Some(laid_path) = translate_path(&box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(&laid, &laid_path) else {
                continue;
            };
            let viewport = Size::new(
                node.geometry.border_box.size.width.max(0.0),
                node.geometry.border_box.size.height.max(0.0),
            );
            // laid 子项 = 本帧实现项（按实现升序），与内核 current 一一对应；高度取实际排布后的 border box。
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
        // 清理本帧不再挂载的虚拟列表内核（卸载后重新挂载是新内核，活动/选中按父层状态重建）。
        self.mount
            .virtual_lists
            .retain(|origin, _| virtual_origins.iter().any(|seen| seen == origin));
        // 4.6b) 活动文本输入：基础树 + 浮层内容树合并为一次 sync（owner/焦点目标顺序 = 基础树在前、
        //      内容在后）；内容输入的 origin/clip 是内容局部坐标，窗口坐标查询时按宿主矩形换算。
        self.resolve_text_inputs(&laid, &mut overlay_builds)?;
        // 4.7) 浮层内容内图像叶的 Stage 项：仅当宿主已定位（Opening/Open/Closing）时按宿主矩形 + 内边距
        //      换算成窗口坐标并入本帧 image_items（解码/回调/绘制在适配层 ImageStage；绘制时按内容键集合
        //      过滤，随浮层层序绘制）；裁剪已与内容内矩形相交。
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let mut overlay_stage_images: Vec<FrameImageItem<M>> = Vec::new();
        for build in &overlay_builds {
            if build.images.is_empty() {
                continue;
            }
            let host_rect = self.overlays.host().info(&build.key).and_then(|info| {
                matches!(
                    info.state,
                    OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                )
                .then_some(info.position.rect)
            });
            let Some(host_rect) = host_rect else {
                continue;
            };
            let shift = Point::new(host_rect.origin.x + padding, host_rect.origin.y + padding);
            for image in &build.images {
                overlay_stage_images.push(FrameImageItem {
                    key: image.key.clone(),
                    node: image.node.clone(),
                    border_box: Rect::new(
                        shift.x + image.rect.origin.x,
                        shift.y + image.rect.origin.y,
                        image.rect.size.width,
                        image.rect.size.height,
                    ),
                    clip: image.clip.map(|clip| {
                        Rect::new(
                            shift.x + clip.origin.x,
                            shift.y + clip.origin.y,
                            clip.size.width,
                            clip.size.height,
                        )
                    }),
                });
            }
        }
        self.image_items.extend(overlay_stage_images);
        // 4.8) 浮层内容内 ScrollArea：宿主已定位（Opening/Open/Closing）时把局部滚动帧/挂载换算为窗口
        //      坐标并入本帧滚动帧表（预序排在基础树之后 → 滚轮/指针链最内层优先）；宿主未定位时本帧不
        //      挂载（打开后下一帧挂上）。滚动条绘制数据随内容场景在浮层层序里绘制。
        let mut content_scroll_frames: Vec<ScrollAreaFrame> = Vec::new();
        let mut content_scroll_mounts: Vec<ScrollMount<M>> = Vec::new();
        for build in &mut overlay_builds {
            if build.scroll_frames.is_empty() && build.scroll_mounts.is_empty() {
                continue;
            }
            let host_rect = self.overlays.host().info(&build.key).and_then(|info| {
                matches!(
                    info.state,
                    OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                )
                .then_some(info.position.rect)
            });
            let Some(host_rect) = host_rect else {
                build.scroll_frames.clear();
                build.scroll_bars_local.clear();
                build.scroll_mounts.clear();
                continue;
            };
            let shift = Point::new(host_rect.origin.x + padding, host_rect.origin.y + padding);
            for frame in std::mem::take(&mut build.scroll_frames) {
                content_scroll_frames.push(shift_scroll_frame(&frame, shift));
            }
            content_scroll_mounts.extend(std::mem::take(&mut build.scroll_mounts));
        }
        if !content_scroll_frames.is_empty() {
            self.scroll_frames.extend(content_scroll_frames);
            self.scroll_mounts.extend(content_scroll_mounts);
            self.scroll.sync_areas(&self.scroll_frames);
        }
        // 5) 焦点/作用域同步、清理失效目标、语义记录（含浮层内容内目标/作用域）。
        let all_targets = self.mount.seen_targets.clone();
        let all_scopes = self.mount.seen_scopes.clone();
        self.sync_focus(&all_targets, &all_scopes, &laid, &splits);
        let virtual_focus_changed = self.sync_virtual_focus();
        // 通用焦点最小滚入：焦点目标变化时按 reveal_rect 协议把目标滚入所在滚动链（需再跑一轮布局收敛偏移）。
        let focus_revealed = self.reveal_focused_target(&laid, now, &overlay_builds);
        // 5.5) 文本输入焦点：按焦点模型实际状态发 on_focus/on_blur（各至多一次）并提交/取消失焦 preedit。
        let focus_changed = self.reconcile_text_input_focus(now, reborrow_env(&mut env));
        // 5.55) 多行文本输入内部滚动：把自然内容高度/可见视口同步到按 owner 的纵向 `ScrollState`，并在
        //       文本/宽度变化、光标移动或聚焦进入时把光标最小滚入内部视口（固定行数/AutoGrow 超上限后的滚动）。
        self.sync_text_input_scroll(now, reborrow_env(&mut env));
        // 5.6) 聚焦文本输入的光标滚入外层滚动链（最小必要；偏移变化时请求再跑一轮布局，让内容按新偏移重排）。
        let reveal_changed = self.reveal_focused_text_input(now, reborrow_env(&mut env));
        // 6) 状态层对账（父层属性/悬停/按下/焦点/焦点可见性）；有变化或虚拟列表需收敛时请求再跑一轮求值。
        let needs_reeval = self.reconcile_layers()
            || focus_changed
            || reveal_changed
            || virtual_reeval
            || overlay_virtual_reeval
            || focus_revealed
            || virtual_focus_changed;
        // 6.5) 浮层内容场景（状态层叠画/焦点环/命中映射）按对账后的最新权重构建。
        let motion_period = progress_period(&self.scroll_tokens);
        let motion_phase = progress_phase(&self.scroll_tokens, now, self.reduced_motion);
        let overlay_contents: BTreeMap<OverlayKey, OverlayContentScene> = overlay_builds
            .into_iter()
            .map(|build| {
                let key = build.key.clone();
                (key, self.build_overlay_scene(build, motion_phase))
            })
            .collect();
        // 6.6) 低层图标：布局后取最终 border box/有效裁剪与 tone 颜色，生成绘制项与信息性图标语义记录。
        let (icon_items, mut icon_semantic_records) = self.resolve_icons(&laid);
        icon_semantic_records.extend(icon_semantics);
        self.mount.icon_semantic_records = icon_semantic_records;
        // 7) 场景（状态层叠画、焦点环、图标项、文本项、命中映射、分隔条运行记录与滚动条绘制数据）。
        let scene = self.build_scene(
            laid,
            &content_paths,
            &base_text_slots,
            motion_phase,
            viewport_dp,
            splits,
            icon_items,
            overlay_contents,
            overlay_content_sizes,
            overlay_nested_anchors,
        );
        self.scene = Some(scene);
        // 活动指示是否请求连续帧：存在 Spinner/不定进度声明、周期有效且未开启减少动态效果；空闲/减少时不请求。
        let motion_present = self.scene.as_ref().is_some_and(|scene| {
            !scene.motion_items.is_empty()
                || scene
                    .overlay_contents
                    .values()
                    .any(|content| !content.motion_items.is_empty())
        });
        self.motion_active =
            motion_present && motion_period.is_some() && !self.reduced_motion.is_reduced();
        let scroll_bars = std::mem::take(&mut self.scroll_bars);
        if let Some(scene) = self.scene.as_mut() {
            scene.scroll_bars = scroll_bars;
        }
        // 布局/焦点/状态快照变化：语义树缓存失效，由适配层在本帧末尾（或 CPU 测试显式）重建。
        self.semantics_dirty = true;
        Ok(needs_reeval)
    }
}
