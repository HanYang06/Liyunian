//! 语义快照构造、语义动作、语义记录与语义命令 sink。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 语义命令 sink：把 `SemanticCommand` 接到运行时已有的挂载目标入口（不另写业务逻辑）。
///
/// - `Activate`（Invoke/Toggle/Select/Expand/Collapse 共用）→ `activate_target_key`（`PressableNode::activate`
///   → 消息入队；语义层已校验可达/禁用/动作）；
/// - `Focus` → `FocusModel::focus(FocusId, FocusCause::AssistiveTech)` 并同步状态层；
/// - `Dismiss` → 语义节点所在的浮层声明（沿元素身份路径的祖先匹配 `OverlayKey::new("root…")`）→
///   `OverlayWiring::dismiss_scope(scope, DismissReason::Escape, &mut focus, now)`（与键盘 Esc 同一路径）；
///   独立 `FocusScope` trap 对话框（不经浮层宿主）或关闭无消息时返回 `Rejected`；
/// - `SetValueText` → 文本输入 `set_text_input_value`（按元素身份路径；走 `apply_set_value`：只读/禁用拒绝，
///   相同值不改变不发消息，文本变化发一次 `on_change`）；
/// - `SetValueNumber` / `Increment` / `Decrement`：v0 没有滑块节点/组件，返回 `Rejected` 且无副作用。
pub(super) struct RuntimeCommandSink<'a, S: 'static, M: Clone + 'static> {
    core: &'a mut RuntimeCore<S, M>,
    /// 语义节点 → 元素身份路径（与挂载目标键同一编码）。
    node_origins: BTreeMap<NodeId, String>,
    /// 本次派发是否产生了需要重建语义树/请求帧的状态变化。
    changed: bool,
    /// 派发时刻（注入时钟口径；浮层退场过渡/关闭路径用）。
    now: Duration,
}

impl<S: 'static, M: Clone + 'static> SemanticCommandSink for RuntimeCommandSink<'_, S, M> {
    #[allow(clippy::too_many_lines)] // 闭集命令逐项显式列出，未接线项统一拒绝并注明接线归属。
    fn dispatch(&mut self, command: SemanticCommand) -> ActionOutcome {
        match command {
            SemanticCommand::Activate { node } => {
                // Toast 动作/关闭按钮（语义树合成 Button 节点）：走与焦点/指针相同的 Toast 模型入口。
                if let Some((id, action)) = parse_toast_semantic_node(&node) {
                    if !self.core.overlay_can_receive(&toast_item_key(id)) {
                        return ActionOutcome::Rejected;
                    }
                    let messages = if action {
                        self.core.overlays.activate_toast_action(id, self.now)
                    } else {
                        self.core.overlays.dismiss_toast(id, self.now)
                    };
                    if messages.is_empty() {
                        return ActionOutcome::Rejected;
                    }
                    for message in messages {
                        self.core.sender.send(message);
                    }
                    let _ = self.core.reconcile_layers();
                    self.changed = true;
                    return ActionOutcome::Handled;
                }
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                // 语义节点只来自有角色的 Pressable（或分隔条）；浮层内容 origin 需映射回运行时目标键
                // `overlay:<key>/…`（基础树 origin 即目标键）。
                let Some(runtime_key) = self.core.runtime_key_for_origin(&origin) else {
                    return ActionOutcome::Rejected;
                };
                let Some(entry) = self.core.mount.targets.get(&runtime_key) else {
                    return ActionOutcome::Rejected;
                };
                if !entry.active || entry.kind != TargetKind::Pressable {
                    return ActionOutcome::Rejected;
                }
                // overlay_visibility 资格：被遮挡/不可接收输入的浮层内容目标拒绝语义动作。
                if let Some(tree) = entry.tree.clone()
                    && !self.core.overlay_can_receive(&tree)
                {
                    return ActionOutcome::Rejected;
                }
                // 与指针释放/键盘激活同一入口：PressableNode::activate → 消息入队（disabled/loading 拒绝）。
                if self.core.activate_target_key(&runtime_key) {
                    self.changed = true;
                    ActionOutcome::Handled
                } else {
                    ActionOutcome::Rejected
                }
            }
            SemanticCommand::Focus { node } => {
                // Toast 动作/关闭按钮：焦点目标是 Toast 模型的 FocusTarget（键盘/辅助技术同一 FocusModel）。
                if let Some((id, action)) = parse_toast_semantic_node(&node) {
                    if !self.core.overlay_can_receive(&toast_item_key(id)) {
                        return ActionOutcome::Rejected;
                    }
                    let focus_id = if action {
                        toast_action_focus_id(id)
                    } else {
                        toast_close_focus_id(id)
                    };
                    return match self.core.focus.focus(&focus_id, FocusCause::AssistiveTech) {
                        Ok(change) => {
                            if change.is_some() {
                                let _ = self.core.reconcile_layers();
                                self.changed = true;
                            }
                            ActionOutcome::Handled
                        }
                        Err(_) => ActionOutcome::Rejected,
                    };
                }
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                let Some(runtime_key) = self.core.runtime_key_for_origin(&origin) else {
                    return ActionOutcome::Rejected;
                };
                // 焦点目标既可能是 Pressable，也可能是文本输入（同一 FocusModel 注册的 FocusRole::TextInput）。
                let focus_id = self
                    .core
                    .mount
                    .targets
                    .values()
                    .find(|entry| {
                        entry.active
                            && entry.kind == TargetKind::Pressable
                            && entry.key == runtime_key
                    })
                    .map(|entry| entry.focus_id.clone())
                    .or_else(|| {
                        self.core
                            .mount
                            .text_input_places
                            .iter()
                            .find(|place| place.key == origin)
                            .map(|place| place.focus_id.clone())
                    });
                let Some(focus_id) = focus_id else {
                    return ActionOutcome::Rejected;
                };
                if let Some(entry) = self
                    .core
                    .mount
                    .targets
                    .values()
                    .find(|entry| entry.active && entry.key == runtime_key)
                    && let Some(tree) = entry.tree.clone()
                    && !self.core.overlay_can_receive(&tree)
                {
                    return ActionOutcome::Rejected;
                }
                match self.core.focus.focus(&focus_id, FocusCause::AssistiveTech) {
                    Ok(change) => {
                        if change.is_some() {
                            // 焦点变化要同步状态层（焦点环/焦点可见性）、文本输入 on_focus/on_blur，
                            // 并在下一帧重建语义树。
                            let _ = self.core.reconcile_layers();
                            let _ = self.core.reconcile_text_input_focus(self.now, None);
                            self.changed = true;
                        }
                        ActionOutcome::Handled
                    }
                    Err(_) => ActionOutcome::Rejected,
                }
            }
            SemanticCommand::Dismiss { node } => {
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                // 浮层声明的键是元素身份路径加 `root` 前缀（`overlay_key = "root" + origin`）。
                // 语义 Dialog/Menu/ListBox 节点通常位于浮层内容内部，因此沿身份路径逐级向上找拥有
                // 打开浮层的那个祖先（含根 `root`）。
                let path = origin.strip_suffix("#divider").unwrap_or(&origin);
                let segments: Vec<&str> = path
                    .split('/')
                    .filter(|segment| !segment.is_empty() && *segment != "c")
                    .collect();
                for len in (0..=segments.len()).rev() {
                    let key_text = if len == 0 {
                        "root".to_owned()
                    } else {
                        format!("root/{}", segments[..len].join("/"))
                    };
                    let key = OverlayKey::new(key_text);
                    let Some(scope) = self.core.overlays.host().scope_for(&key) else {
                        continue;
                    };
                    let messages = self.core.overlays.dismiss_scope(
                        &scope,
                        DismissReason::Escape,
                        &mut self.core.focus,
                        self.now,
                    );
                    if messages.is_empty() {
                        continue;
                    }
                    for message in messages {
                        self.core.sender.send(message);
                    }
                    let _ = self.core.reconcile_layers();
                    self.changed = true;
                    return ActionOutcome::Handled;
                }
                // 独立 FocusScope trap（未挂到浮层宿主）或浮层不可关闭：语义动作拒绝且无副作用。
                ActionOutcome::Rejected
            }
            // 文本输入 SetValue：按元素身份路径找活动输入，经 set_text_input_value 走 apply_set_value
            // （只读/禁用/找不到目标拒绝且无副作用；相同文本不改变、不发 on_change；文本变化发一次 on_change）。
            SemanticCommand::SetValueText { node, value } => {
                let Some(origin) = self.node_origins.get(&node).cloned() else {
                    return ActionOutcome::Rejected;
                };
                let Some(runtime_key) = self.core.runtime_key_for_origin(&origin) else {
                    return ActionOutcome::Rejected;
                };
                let is_text_input = self
                    .core
                    .mount
                    .text_input_places
                    .iter()
                    .any(|place| place.key == runtime_key);
                if !is_text_input {
                    return ActionOutcome::Rejected;
                }
                if self
                    .core
                    .set_text_input_value(&runtime_key, &value, self.now, None)
                {
                    self.changed = true;
                    ActionOutcome::Handled
                } else {
                    ActionOutcome::Rejected
                }
            }
            // 滑块数值/步进命令：v0 没有滑块节点/组件，按未支持拒绝。
            SemanticCommand::SetValueNumber { .. }
            | SemanticCommand::Increment { .. }
            | SemanticCommand::Decrement { .. } => ActionOutcome::Rejected,
        }
    }
}

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 最近一帧挂载导出的语义记录（供语义树构建与单元测试读回）。
    #[allow(dead_code)] // 语义树集成与单元测试读回；运行时内部用 `semantic_frame` 按身份路径取 rect。
    pub(crate) fn semantic_records(&self) -> &[SemanticRecord] {
        &self.mount.semantic_records
    }

    /// 重建语义树缓存（仅在 `semantics_dirty` 或尚无缓存时）：从当前根元素与挂载/布局/焦点状态
    /// 组装 `SemanticFrame`，调用 `runtime_semantics::build_frame`。语义作者错误（重复 id、关系目标缺失、
    /// 焦点/模态映射错误、角色/状态/动作不兼容等）返回可读 `UiError`，由宿主结束并返回（不吞诊断）。
    ///
    /// # Errors
    ///
    /// 语义树构建/校验失败时返回 `UiError`；调用方（`ViewRoot`）应结束宿主并返回该错误。
    pub(crate) fn refresh_semantics(&mut self) -> Result<(), UiError> {
        if !self.semantics_dirty
            && self.semantics.is_some()
            && self.overlay_announcements.is_empty()
        {
            return Ok(());
        }
        // 消费本帧公告队列：作为当前 live region 公告保留到下一次新公告到达（快照/live 节点稳定）。
        let pending_announcements = self.take_overlay_announcements();
        if !pending_announcements.is_empty() {
            self.semantic_announcements = pending_announcements;
        }
        let Some(current) = self.current.as_ref() else {
            self.semantics = None;
            self.semantics_dirty = false;
            return Ok(());
        };
        let frame = self.semantic_frame();
        let built = runtime_semantics::build_frame(current, &frame)?;
        self.semantics = Some(built);
        self.semantics_dirty = false;
        Ok(())
    }

    /// 语义树缓存失效：下一次 `refresh_semantics` 重建（重建/布局/焦点/指针/窗口失焦变化后调用）。
    pub(super) fn mark_semantics_dirty(&mut self) {
        self.semantics_dirty = true;
    }

    /// 当前语义快照（`refresh_semantics` 之后有效；读回、AccessKit 桥与测试用）。
    pub(crate) fn semantics_snapshot(&self) -> Option<&Snapshot> {
        self.semantics.as_ref().map(BuiltSemantics::snapshot)
    }

    /// 当前元素树里的浮层内容声明映射（声明键 → 元素身份路径/内容 origin；Modal 内容子项下标 0、Popup 为 1）。
    fn overlay_origins(&self) -> Vec<runtime_semantics::OverlayOrigin> {
        let Some(current) = self.current.as_ref() else {
            return Vec::new();
        };
        let semantic_paths = semantic_overlay_paths(current);
        overlay_content_keys(current)
            .into_iter()
            .map(|key| {
                let key_text = key.as_str().to_owned();
                let rest = key_text
                    .strip_prefix("root")
                    .unwrap_or(&key_text)
                    .to_owned();
                let decl_path = if rest.is_empty() {
                    "/".to_owned()
                } else {
                    rest
                };
                let is_modal = element_at_path(current, &decl_path)
                    .is_some_and(|element| element.node().kind() == "modal");
                let origin = runtime_semantics::OverlayOrigin::new(key_text.clone(), is_modal);
                match semantic_paths.get(&key_text) {
                    Some(semantic_path) => origin.with_element_path(semantic_path.clone()),
                    None => origin,
                }
            })
            .collect()
    }

    /// 语义 origin → 运行时记录键（基础树 origin 原样；浮层内容 origin 映射到 `overlay:<key>/…`）。
    fn runtime_key_for_origin(&self, origin: &str) -> Option<String> {
        let keys = self.overlay_origins();
        runtime_semantics::runtime_key_for_semantic_origin(&keys, origin)
    }

    /// 浮层内容内的目标当前是否允许接收输入/辅助技术动作（`OverlayHost::can_receive_input`）。
    fn overlay_can_receive(&self, key: &OverlayKey) -> bool {
        self.overlays
            .host()
            .info(key)
            .is_some_and(|info| info.can_receive_input)
    }

    /// 浮层内容记录的窗口语义几何：记录键映射到元素身份路径；用宿主浮层矩形（+ 表面内边距）与内容 laid 树
    /// 合成窗口 dp 矩形（按内容有效裁剪与视口裁掉）；保持基础树与浮层内容路径不混。
    fn overlay_record_semantic_geometry(
        &self,
        overlay_keys: &[runtime_semantics::OverlayOrigin],
        visible: &impl Fn(&OverlayKey) -> bool,
        record: &SemanticRecord,
    ) -> Option<(String, Rect)> {
        let origin = runtime_semantics::semantic_origin_for_runtime_key(overlay_keys, &record.key)?;
        let entry = overlay_keys
            .iter()
            .filter(|entry| {
                origin == entry.content_origin
                    || origin.starts_with(&format!("{}/", entry.content_origin))
            })
            .max_by_key(|entry| entry.content_origin.len())?;
        let key = OverlayKey::new(entry.key.clone());
        if !visible(&key) {
            return None;
        }
        let scene = self.scene.as_ref()?;
        let overlay_scene = scene.overlay_contents.get(&key)?;
        let host_rect = self.overlays.host().info(&key)?.position.rect;
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let laid_path = if let Some(laid_path) = &record.laid_path {
            laid_path.clone()
        } else {
            let rel = origin
                .strip_prefix(&entry.content_origin)
                .unwrap_or("")
                .trim_start_matches('/');
            let box_path = if matches!(record.kind, SemanticRecordKind::Text { .. }) {
                runtime_semantics::origin_box_path(&format!("/{rel}"))
            } else {
                record.box_path.clone()
            };
            translate_path_in(&box_path, &self.mount.adaptives, Some(&key))?
        };
        let node = laid_node_at(&overlay_scene.laid, &laid_path)?;
        let raw = if matches!(record.kind, SemanticRecordKind::Text { .. }) {
            node.geometry.content_box
        } else {
            node.geometry.border_box
        };
        let local =
            semantic_visible_rect(raw, node.geometry.effective_clip, overlay_scene.inner_size)?;
        let rect = Rect::new(
            local.origin.x + host_rect.origin.x + padding,
            local.origin.y + host_rect.origin.y + padding,
            local.size.width,
            local.size.height,
        );
        Some((origin, rect))
    }

    /// 从运行时的挂载/布局/焦点状态抽取语义构建输入（元素身份路径为键）。
    #[allow(clippy::too_many_lines)] // 目标/作用域/浮层可见性/记录几何/Adaptive/公告与 Toast 按钮按固定顺序展开便于核对。
    fn semantic_frame(&self) -> SemanticFrame {
        let mut frame = SemanticFrame {
            ui_scale: self.ui_scale,
            ..SemanticFrame::default()
        };
        let overlay_keys = self.overlay_origins();
        let visibility: BTreeMap<OverlayKey, OverlayVisibility> = self
            .overlay_visibility()
            .into_iter()
            .map(|visibility| (visibility.key.clone(), visibility))
            .collect();
        let visible = |key: &OverlayKey| {
            visibility
                .get(key)
                .is_some_and(|entry| entry.semantic_visible)
        };
        frame.focus_snapshot = self.focus.snapshot();
        for entry in self.mount.targets.values() {
            if !entry.active {
                continue;
            }
            let TargetKind::Pressable = entry.kind else {
                continue;
            };
            // 焦点目标只映射 Pressable：分隔条的 Separator 在闭集动作表里没有 Focus 动作；
            // 浮层内容目标键 `overlay:<key>/…` 映射回元素身份路径（语义 origin）。
            let Some(origin) =
                runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &entry.key)
            else {
                continue;
            };
            frame
                .focus_origins
                .insert(entry.focus_id.clone(), origin.clone());
            frame.pressable_states.insert(origin, *entry.layer.state());
        }
        for scope in self.mount.scopes.values() {
            if !scope.active {
                continue;
            }
            if let Some(origin) =
                runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &scope.key)
            {
                frame.scope_origins.insert(scope.id.clone(), origin);
            }
        }
        // 浮层宿主焦点作用域 → 语义节点：Modal 的 trap 作用域映射到 Dialog 节点（Modal 元素身份路径），
        // 使 `resolve_focus_state` 的 modal 输入指向 Dialog；Popup 的非模态作用域不参与 modal 映射。
        for entry in &overlay_keys {
            if !entry.is_modal {
                continue;
            }
            let key = OverlayKey::new(entry.key.clone());
            if !visible(&key) {
                continue;
            }
            if let Some(info) = self.overlays.host().info(&key) {
                frame
                    .scope_origins
                    .insert(info.focus_scope.clone(), entry.element_path.clone());
            }
        }
        // 滚动区域：焦点目标（`scroll:<handle>`）→ 语义 origin；滚动范围（竖直：min=0、max=最大偏移、
        // value=当前偏移）经节点级 extras.range 写入 ScrollView 语义节点；水平滚动偏移未建模。
        for scroll in &self.scroll_frames {
            if scroll.key.is_empty() {
                continue;
            }
            let Some(origin) =
                runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &scroll.key)
            else {
                continue;
            };
            frame
                .focus_origins
                .insert(scroll_focus_id(scroll.state.handle_id()), origin.clone());
            let max = scroll.state.max_offset();
            if max.y > 0.0 {
                frame.extras.insert(
                    origin,
                    crate::semantics_runtime::SemanticNodeExtras {
                        range: Some(crate::semantics::RangeValue {
                            value: Some(scroll.state.offset().y),
                            min: 0.0,
                            max: max.y,
                            step: None,
                        }),
                        ..crate::semantics_runtime::SemanticNodeExtras::default()
                    },
                );
            }
        }
        // 记录几何：基础树记录直接取 rect；浮层内容记录由宿主浮层矩形 + 内容 laid 树合成窗口 dp 矩形。
        // 文本输入：焦点目标（与 Pressable 同一 FocusModel，`FocusRole::TextInput`）→ 元素身份路径；
        // 当前值（已提交文本，不含 preedit）经节点级 extras 写入语义节点的 value。
        for place in &self.mount.text_input_places {
            frame
                .focus_origins
                .insert(place.focus_id.clone(), place.key.clone());
            if let Some(described) = self.mount.text_inputs.semantics(place.owner) {
                frame.extras.insert(
                    place.key.clone(),
                    crate::semantics_runtime::SemanticNodeExtras {
                        value: Some(described.value),
                        ..crate::semantics_runtime::SemanticNodeExtras::default()
                    },
                );
            }
        }
        // 图像加载失败：失败项语义节点描述为「无法加载图片」（运行时状态经 extras 覆盖描述）。
        for origin in &self.image_failures {
            frame.extras.entry(origin.clone()).or_default().description =
                Some("无法加载图片".to_owned());
        }
        for record in &self.mount.semantic_records {
            if record.key.starts_with("overlay:") {
                let Some((origin, rect)) =
                    self.overlay_record_semantic_geometry(&overlay_keys, &visible, record)
                else {
                    continue;
                };
                frame.node_rects.insert(origin, rect);
            } else if let Some(rect) = record.rect {
                frame.node_rects.insert(record.key.clone(), rect);
            }
        }
        // 低层图标：信息性图标记录带最终 border box（dp），供语义树 Role::Image 节点的物理 bounds；
        // 装饰性图标不在记录里（也不出现在语义树）。
        for record in &self.mount.icon_semantic_records {
            frame.node_rects.insert(record.key.clone(), record.rect);
        }
        // 虚拟列表集合语义：容器（最近的外层 FocusScope 语义节点，如 List/ListBox）带
        // Collection::container(total)，每个实现项带 Collection::item(total, index)（总数是逻辑项数，
        // 未实现项照常计数）。浮层内容里的虚拟列表键带 `overlay:<key>` 前缀，映射回元素身份路径。
        for kernel in self.mount.virtual_lists.values() {
            for (origin, collection) in kernel.collection_extras() {
                let runtime_key = if collection.index.is_none() {
                    // 容器：VirtualListNode 自身不建语义节点，集合信息落在最近的活动 FocusScope 节点上
                    // （默认自动作用域的 VirtualList 是 List；Select 的 ListBox 是外层 Role::ListBox 作用域）。
                    self.mount
                        .scopes
                        .values()
                        .filter(|scope| {
                            scope.active
                                && (origin == scope.key
                                    || (scope.key.ends_with('/') && origin.starts_with(&scope.key))
                                    || origin
                                        .strip_prefix(&scope.key)
                                        .is_some_and(|rest| rest.starts_with('/')))
                        })
                        .max_by_key(|scope| scope.key.len())
                        .map_or(origin, |scope| scope.key.clone())
                } else {
                    origin
                };
                let Some(semantic) =
                    runtime_semantics::semantic_origin_for_runtime_key(&overlay_keys, &runtime_key)
                else {
                    continue;
                };
                frame.extras.entry(semantic).or_default().collection = Some(collection);
            }
        }
        if self.viewport_dp.width > 0.0 && self.viewport_dp.height > 0.0 {
            let viewport = Rect::new(0.0, 0.0, self.viewport_dp.width, self.viewport_dp.height);
            frame.root_rect = Some(viewport);
            // Image 根不参与布局帧（`clear_frame` 清掉语义记录）：信息性图像节点占根身份路径 `/`，
            // bounds 取整个视口（图像根按视口绘制）。
            if self.current.as_ref().is_some_and(|element| {
                element.as_image().is_some_and(|image| {
                    !image.decorative
                        && image
                            .alt
                            .as_deref()
                            .is_some_and(|alt| !alt.trim().is_empty())
                })
            }) {
                frame.node_rects.insert("/".to_owned(), viewport);
            }
        }
        // 浮层可见性：非语义可见的浮层内容不进语义树（Modal 整节点隐藏；Popup 只隐藏内容子树，触发者保留）；
        // Modal 打开且可见时 Dialog 节点 bounds 取宿主浮层表面矩形。
        for entry in &overlay_keys {
            let key = OverlayKey::new(entry.key.clone());
            if !visible(&key) {
                let hidden = if entry.is_modal {
                    entry.element_path.clone()
                } else {
                    entry.content_origin.clone()
                };
                frame.hidden_origins.insert(hidden);
                continue;
            }
            if entry.is_modal
                && let Some(info) = self.overlays.host().info(&key)
                && let Some(rect) =
                    semantic_visible_rect(info.position.rect, None, self.viewport_dp)
            {
                frame.node_rects.insert(entry.element_path.clone(), rect);
            }
        }
        // 未选 Adaptive 方案：按其元素身份子路径 `origin/{position}` 隐藏整棵语义子树（基础树与浮层内容树
        // 各自映射到元素身份路径）。
        for adaptive in &self.mount.adaptives {
            let present = adaptive.present.iter().filter(|present| **present).count();
            let base_prefix = match &adaptive.tree {
                None => String::new(),
                Some(key) => {
                    let Some(entry) = overlay_keys.iter().find(|entry| entry.key == key.as_str())
                    else {
                        continue;
                    };
                    entry.content_origin.clone()
                }
            };
            for position in 0..present {
                if Some(position) == adaptive.selected_position {
                    continue;
                }
                let prefix = if adaptive.origin == "/" {
                    base_prefix.clone()
                } else if base_prefix.is_empty() {
                    adaptive.origin.clone()
                } else {
                    format!("{base_prefix}{}", adaptive.origin)
                };
                let origin = if prefix.is_empty() || prefix == "/" {
                    format!("/{position}")
                } else {
                    format!("{prefix}/{position}")
                };
                frame.hidden_origins.insert(origin);
            }
        }
        // live region 公告（Toast 等）：最近一次消费的公告进入语义树 live Text 节点。
        frame.announcements = self
            .semantic_announcements
            .iter()
            .map(|announcement| SemanticAnnouncement {
                id: announcement.id.value(),
                text: announcement.message.clone(),
                live: announcement.live,
            })
            .collect();
        // Toast 可交互按钮（可见且可交互、宿主允许接收输入）：动作按钮在前、关闭按钮在后，与焦点顺序一致。
        // 焦点落在 Toast 动作/关闭按钮上时（Tab 顺序末尾），对应合成语义节点报告 `focused`。
        let focused_toast = frame.focus_snapshot.focused.clone();
        if let Some(model) = self.overlays.toast_model() {
            for id in model.visible_ids() {
                let Some(info) = self.overlays.toast_info(id) else {
                    continue;
                };
                if !info.interactive {
                    continue;
                }
                if !self.overlay_can_receive(&toast_item_key(id)) {
                    continue;
                }
                if let Some(label) = info.action_label.as_ref() {
                    frame.toast_buttons.push(SemanticToastButton {
                        id: id.value(),
                        action: true,
                        name: label.clone(),
                    });
                    if focused_toast.as_ref() == Some(&toast_action_focus_id(id)) {
                        frame.focus_nodes.insert(
                            toast_action_focus_id(id),
                            NodeId::new(format!("window/toast-action-{}", id.value())),
                        );
                    }
                    if let Some(item_rect) = self
                        .overlays
                        .host()
                        .info(&toast_item_key(id))
                        .map(|info| info.position.rect)
                        && let Some(rect) = toast_action_rect(item_rect, &info)
                        && let Some(rect) = semantic_visible_rect(rect, None, self.viewport_dp)
                    {
                        frame.extra_bounds.insert(
                            NodeId::new(format!("window/toast-action-{}", id.value())),
                            rect,
                        );
                    }
                }
                if info.dismissible {
                    frame.toast_buttons.push(SemanticToastButton {
                        id: id.value(),
                        action: false,
                        name: "关闭通知".to_owned(),
                    });
                    if focused_toast.as_ref() == Some(&toast_close_focus_id(id)) {
                        frame.focus_nodes.insert(
                            toast_close_focus_id(id),
                            NodeId::new(format!("window/toast-close-{}", id.value())),
                        );
                    }
                    if let Some(item_rect) = self
                        .overlays
                        .host()
                        .info(&toast_item_key(id))
                        .map(|info| info.position.rect)
                        && let Some(rect) = toast_close_rect(item_rect, &info)
                        && let Some(rect) = semantic_visible_rect(rect, None, self.viewport_dp)
                    {
                        frame.extra_bounds.insert(
                            NodeId::new(format!("window/toast-close-{}", id.value())),
                            rect,
                        );
                    }
                }
            }
        }
        frame
    }

    /// 语义动作入口（AccessKit/UIA 动作与测试）：经 `SemanticsRuntime::dispatch_action` 校验可达/禁用/
    /// 动作/只读后，由命令 sink 走与指针/键盘相同的挂载目标入口（`activate_target_key` / `FocusModel::focus`）。
    /// 返回 `Handled` 表示已接受（激活消息已入队或焦点已变化）；`Rejected` 表示拒绝且无副作用。
    pub(crate) fn dispatch_semantic_action(
        &mut self,
        request: &ActionRequest,
        now: Duration,
    ) -> ActionOutcome {
        let Some(built) = self.semantics.take() else {
            return ActionOutcome::Rejected;
        };
        let node_origins: BTreeMap<NodeId, String> = built
            .runtime()
            .origins()
            .iter()
            .map(|(origin, node)| (node.clone(), origin.clone()))
            .collect();
        let mut sink = RuntimeCommandSink {
            core: self,
            node_origins,
            changed: false,
            now,
        };
        let outcome = built.runtime().dispatch_action(request, &mut sink);
        let changed = sink.changed;
        self.semantics = Some(built);
        if changed {
            self.semantics_dirty = true;
        }
        outcome
    }

    /// 信息性图标的语义记录（角色固定 `Role::Image`、名称来自 `IconGlyph::accessible_name`、带元素身份路径）；
    /// 装饰性图标不在其中。语义树构建（runtime-uia）应把这些记录并入语义树（不可聚焦、无动作）。
    #[allow(dead_code)] // 语义树构建与单元测试读回。
    pub(crate) fn icon_semantic_records(&self) -> &[IconSemanticRecord] {
        &self.mount.icon_semantic_records
    }

    /// 当前挂载的布局/挂载诊断（例如 SplitPane 最小和溢出）。
    #[allow(dead_code)] // 测试/诊断读回。
    pub(crate) fn diagnostics(&self) -> &[String] {
        &self.mount.diagnostics
    }

    /// 元素身份路径 → lowered Box 路径（含虚拟列表 `/@id` 段按本帧实现位置还原）。
    fn virtual_box_path(&self, origin: &str) -> Vec<usize> {
        origin_box_path_with_virtual(origin, &self.mount.virtual_positions)
    }

    /// 从当前活动目标/作用域、`Text` 叶与语义附着重新导出语义记录；每条记录带最终布局几何（dp，
    /// 已按有效裁剪与视口裁掉）。供语义树集成与单元测试读回。
    #[allow(clippy::too_many_lines)] // 文本/目标/作用域/附着四类记录按固定顺序展开，几何规则一致便于核对。
    pub(super) fn rebuild_semantic_records(&mut self, laid: &LaidOutBox, splits: &[SplitRuntime]) {
        let mut records = Vec::new();
        let viewport = self.viewport_dp;
        // 1) Text 静态节点（按 lowering 顺序；空/仅空白文本不建语义节点，不记录）。
        for (index, key) in self.live_text_keys.iter().enumerate() {
            let Some(text) = self.live_texts.get(index) else {
                continue;
            };
            let content = text.content();
            if content.trim().is_empty() {
                continue;
            }
            let role = if text.role() == crate::typography::TextRole::Heading {
                Role::Heading
            } else {
                Role::Text
            };
            // 浮层内容里的文本键带 `overlay:` 前缀、路径相对内容 laid 树：这里不按基础树查几何
            // （避免误配到基础树同路径节点）；其几何由浮层内容语义映射（runtime_semantics::OverlayOrigin）按内容 laid 树单独合成。
            let overlay_text = key.starts_with("overlay:");
            let box_path = if overlay_text {
                Vec::new()
            } else {
                self.virtual_box_path(key)
            };
            let laid_path = if overlay_text {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = laid_path
                .as_deref()
                .and_then(|path| laid_node_at(laid, path))
                .and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.content_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                });
            records.push(SemanticRecord {
                key: key.clone(),
                kind: SemanticRecordKind::Text {
                    role,
                    name: content.to_owned(),
                },
                attrs: self.mount.semantics.get(key).cloned().unwrap_or_default(),
                box_path,
                laid_path,
                rect,
            });
        }
        // 2) 交互目标：Pressable 语义节点与分隔条。
        for key in &self.mount.seen_targets {
            let Some(entry) = self.mount.targets.get(key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
            let kind = match entry.kind {
                TargetKind::Pressable => match &entry.semantics {
                    Some(semantics) => SemanticRecordKind::Pressable(semantics.clone()),
                    None => continue,
                },
                TargetKind::SplitDivider => SemanticRecordKind::Divider(entry.name.clone()),
            };
            // 浮层内容目标：laid_path 相对内容 laid 树，不能拿基础 laid 树查矩形（会误配同路径节点）。
            let overlay_target = entry.tree.is_some();
            let rect = match entry.kind {
                TargetKind::Pressable | TargetKind::SplitDivider if overlay_target => None,
                TargetKind::Pressable => entry
                    .laid_path
                    .as_deref()
                    .and_then(|path| laid_node_at(laid, path))
                    .and_then(|node| {
                        semantic_visible_rect(
                            node.geometry.border_box,
                            node.geometry.effective_clip,
                            viewport,
                        )
                    }),
                // 基础树分隔条：按基础 laid 树记录的命中矩形合成可见语义矩形。
                TargetKind::SplitDivider => splits
                    .iter()
                    .find(|split| split.target_key == *key)
                    .and_then(|split| semantic_visible_rect(split.divider_hit, None, viewport)),
            };
            records.push(SemanticRecord {
                key: entry.key.clone(),
                kind,
                attrs: entry.attrs.clone(),
                box_path: entry.box_path.clone(),
                laid_path: entry.laid_path.clone(),
                rect,
            });
        }
        // 3) 焦点作用域组节点。
        for key in &self.mount.seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            if !scope.active {
                continue;
            }
            let box_path = scope.box_path.clone();
            // 浮层内容作用域同理：路径相对内容 laid 树，不按基础树翻译。
            let laid_path = if scope.tree.is_some() {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = laid_path
                .as_deref()
                .and_then(|path| laid_node_at(laid, path))
                .and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.border_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                });
            records.push(SemanticRecord {
                key: scope.key.clone(),
                kind: SemanticRecordKind::Scope(scope.semantics.clone()),
                attrs: scope.attrs.clone(),
                box_path,
                laid_path,
                rect,
            });
        }
        // 3.5) 布局内 Image 叶：alt/装饰性与最终布局几何（border box 按有效裁剪与视口裁掉）。
        for item in &self.image_items {
            // 浮层内容里的图像叶：键带 overlay 前缀、border box 是窗口坐标（按宿主位置换算）；
            // 不按基础树 origin 映射几何（语义树侧按 overlay 前缀与键约定映射），这里只保留记录。
            let overlay_image = item.key.starts_with("overlay:");
            let box_path = if overlay_image {
                Vec::new()
            } else {
                self.virtual_box_path(&item.key)
            };
            let laid_path = if overlay_image {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = if overlay_image {
                None
            } else {
                semantic_visible_rect(item.border_box, item.clip, viewport)
            };
            records.push(SemanticRecord {
                key: item.key.clone(),
                kind: SemanticRecordKind::Image {
                    name: item.node.alt.clone().filter(|alt| !alt.trim().is_empty()),
                    decorative: item.node.decorative,
                },
                attrs: self
                    .mount
                    .semantics
                    .get(&item.key)
                    .cloned()
                    .unwrap_or_default(),
                box_path,
                laid_path,
                rect,
            });
        }

        // 文本输入：role/value/选区/只读/禁用/无效/SetValue 可用性写入语义记录（供语义树/UIA 消费）。
        for place in &self.mount.text_input_places {
            let Some(semantics) = self.mount.text_inputs.semantics(place.owner) else {
                continue;
            };
            let attrs = self
                .mount
                .semantics
                .get(&place.key)
                .cloned()
                .or_else(|| {
                    self.mount
                        .text_inputs
                        .slot(place.owner)
                        .map(|slot| slot.semantic_attrs.clone())
                })
                .unwrap_or_default();
            // 浮层内容里的文本输入：laid_path 相对内容 laid 树，不能拿基础 laid 树查矩形；
            // 保留带 overlay 前缀的记录与相对路径，几何（窗口坐标）由语义树侧按 overlay 前缀映射。
            let rect = if place.tree.is_some() {
                None
            } else {
                laid_node_at(laid, &place.laid_path).and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.border_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                })
            };
            records.push(SemanticRecord {
                key: place.key.clone(),
                kind: SemanticRecordKind::TextInput(semantics),
                attrs,
                box_path: place.box_path.clone(),
                laid_path: Some(place.laid_path.clone()),
                rect,
            });
        }
        // 4) 只带语义附着的元素（无交互角色）：几何取 lowered Box 路径的最终布局。
        for (key, attrs) in &self.mount.semantics {
            // 低层图标：语义由独立的 `icon_semantic_records` 承载（信息性 → Image + 名称；装饰性不进语义），
            // 这里不再另生成 `Attrs` 记录，避免同一身份在语义输入里出现两条。
            if self.mount.icons.iter().any(|icon| &icon.key == key) {
                continue;
            }
            if records.iter().any(|record| &record.key == key) {
                continue;
            }
            let box_path = self
                .mount
                .semantic_paths
                .get(key)
                .cloned()
                .unwrap_or_default();
            // 浮层内容里的语义附着键带 `overlay:` 前缀、路径相对内容 laid 树：不按基础树翻译几何。
            let laid_path = if key.starts_with("overlay:") {
                None
            } else {
                translate_path(&box_path, &self.mount.adaptives)
            };
            let rect = laid_path
                .as_deref()
                .and_then(|path| laid_node_at(laid, path))
                .and_then(|node| {
                    semantic_visible_rect(
                        node.geometry.border_box,
                        node.geometry.effective_clip,
                        viewport,
                    )
                });
            records.push(SemanticRecord {
                key: key.clone(),
                kind: SemanticRecordKind::Attrs,
                attrs: attrs.clone(),
                box_path,
                laid_path,
                rect,
            });
        }
        self.mount.semantic_records = records;
    }

    /// 布局后解析低层图标：laid 路径 → 最终 border box/有效裁剪/tone 颜色（`TextTone → color.text.*`）。
    /// 信息性图标（非装饰性且有可访问名称）同时生成独立 `IconSemanticRecord`（Role::Image）；装饰性图标
    /// 不产生语义记录。图标路径经 Adaptive 选中方案翻译；未选中方案里的图标自然跳过。
    pub(super) fn resolve_icons(
        &self,
        laid: &LaidOutBox,
    ) -> (Vec<IconPaintItem>, Vec<IconSemanticRecord>) {
        let snapshot = self.theme.snapshot();
        let mut items = Vec::with_capacity(self.mount.icons.len());
        let mut semantics = Vec::new();
        for record in &self.mount.icons {
            // 浮层内容树里的图标：盒路径相对内容 laid 树，不能按基础树翻译/绘制（否则可能误配到基础树
            // 同路径节点）。内容内 IconGlyph 的矢量绘制与信息性语义记录由浮层内容场景单独解析（layout_overlay_contents）。
            if record.key.starts_with("overlay:") {
                continue;
            }
            let Some(laid_path) = translate_path(&record.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(laid, &laid_path) else {
                continue;
            };
            let rect = node.geometry.border_box;
            if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
                continue;
            }
            let color = crate::color::resolve(snapshot, record.tone.color_token());
            items.push(IconPaintItem {
                key: record.key.clone(),
                icon: record.icon,
                rect,
                color,
                clip: node.geometry.effective_clip,
            });
            if !record.decorative
                && let Some(name) = &record.name
            {
                semantics.push(IconSemanticRecord {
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
        (items, semantics)
    }
}
