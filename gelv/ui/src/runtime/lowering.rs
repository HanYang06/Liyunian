//! 元素树 lowering 钩子、求值遍历与节点定位。

#[allow(clippy::wildcard_imports)]
use super::*;

/// lowering 扩展 hook：把 `SemanticWrapper`/`FocusScope`/`Pressable` 节点降为 Box，并把元素身份路径上的
/// 交互目标、作用域、Adaptive/Split 与语义属性登记到挂载状态；同时求值 `Pressable` 内容闭包。
pub(super) struct RuntimeHook<'a, M: Clone + 'static> {
    pub(super) mount: &'a mut MountState<M>,
    pub(super) theme: &'a Theme,
    pub(super) clock: &'a Arc<dyn Clock + Send + Sync>,
    pub(super) reduced_motion: ReducedMotion,
    pub(super) generation: u64,
    pub(super) text_leaf: Option<TextLeafFactory>,
    pub(super) pressable_stack: Vec<FocusId>,
    pub(super) scope_stack: Vec<ScopeId>,
    /// 基础 lowering 顺序的浮层声明键队列（与元素树路径规则一致，见 `base_overlay_keys`）。
    pub(super) overlay_keys: VecDeque<OverlayKey>,
    /// 浮层声明键 → 触发者锚点观测槽（布局完成后由 `collect_overlay_anchors` 收集）。
    pub(super) overlay_anchors: BTreeMap<OverlayKey, Arc<Mutex<Option<Rect>>>>,
    /// 每窗口图像阶段报告的来源固有逻辑尺寸（供图像叶 lowering 取缓存元数据）。
    pub(super) image_intrinsics: &'a HashMap<ImageIntrinsicKey, Size>,
    /// 当前正在 lowering 的 laid 树：None 为基础树；Some(key) 为该浮层声明的内容树。
    pub(super) overlay_key: Option<OverlayKey>,
    /// 目标身份键前缀：基础树为空串；浮层内容树为 `overlay:<key>`（内容内目标键由此带前缀，避免与基础树冲突）。
    pub(super) target_prefix: String,
    /// 基础树 lowering 时记录的触发者首个焦点目标（Popup/Tooltip 触发者子树内的目标，供打开时作 opener）。
    pub(super) trigger_focus: BTreeMap<OverlayKey, crate::focus::FocusId>,
    /// 本帧视口尺寸（dp）：虚拟列表按宽高规则估计视口/求实现集合时用。
    pub(super) viewport_dp: Size,
}

impl<M: Clone + 'static> RuntimeHook<'_, M> {
    /// 滚动区域焦点目标归属的焦点作用域：浮层内容 lowering 传最近的浮层/非 roving 组作用域。
    ///
    /// roving 组（`Menu`/`ListBox` 等）只贡献一个 Tab 停靠点，滚动区域不应成为 roving 成员，因此遇到
    /// roving 作用域时继续向上找；浮层根作用域 id 为 `overlay:<key>`（不带 `scope:` 前缀）直接返回。
    fn scroll_target_scope(&self) -> Option<ScopeId> {
        for id in self.scope_stack.iter().rev() {
            let Some(key) = id.as_str().strip_prefix("scope:") else {
                return Some(id.clone());
            };
            match self.mount.scopes.get(key) {
                Some(entry) if entry.roving.is_some() => {}
                _ => return Some(id.clone()),
            }
        }
        None
    }

    /// 进入浮层触发者子树：PopUp/Tooltip 的触发者占用浮层节点同一 Box 槽位，身份路径追加 `Content`。
    fn lower_overlay_trigger(
        &mut self,
        trigger: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<GelvBox, UiError> {
        let mut child_access = access.to_vec();
        child_access.push(LowerStep::Content);
        let text_leaf = self.text_leaf.clone();
        layout::lower_element_at(trigger, text_leaf.as_ref(), box_path, &child_access, self)
    }

    /// 进入交互节点内容子树：在同一 Box 槽位、身份路径追加 `Content` 后递归 lowering。
    fn lower_content(
        &mut self,
        content: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<GelvBox, UiError> {
        let mut child_access = access.to_vec();
        child_access.push(LowerStep::Content);
        let text_leaf = self.text_leaf.clone();
        layout::lower_element_at(content, text_leaf.as_ref(), box_path, &child_access, self)
    }

    /// 记录文本输入 sighting 并降为「宽 Fill、高 Hug、叶测量为当前显示文本」的 Box。
    ///
    /// 节点本身不画字段框/背景（字段框架由外层 Box/M5 组件提供）；布局高度由排版行盒决定（单行一行高、
    /// 多行按 Word 换行行数），空文本用占位文字或空格保证至少一行高。
    fn lower_text_input(
        &mut self,
        input: &TextInputNode<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<GelvBox, UiError> {
        let sighting = TextInputSighting::from_node(input);
        let order = self.mount.next_lower_order();
        // 身份键随 lowering 树前缀（基础树为空串；浮层内容为 overlay:<key>），内容内输入与基础树键不冲突。
        self.mount.input_sightings.push(InputSighting {
            key: format!("{}{}", self.target_prefix, access_key(access)),
            box_path: box_path.to_vec(),
            parent_focus: self.pressable_stack.last().cloned(),
            scope: self.scope_stack.last().cloned(),
            sighting,
            order,
        });
        let Some(factory) = self.text_leaf.clone() else {
            return Err(UiError::new(
                "TextInput 节点需要 TextLeafFactory 提供文本测量（排版集成接点：TextMeasure）",
            ));
        };
        let multiline = input.state().is_multiline();
        let line_height =
            crate::typography::resolve_text_style(self.theme, input.text_role(), input.tone())
                .line_height;
        // 行数约束（仅多行输入）：高度下限/上限 = 行数 × 真实主题行高（`type.<role>`）；0/未设不约束。
        // 组件层不读裸像素：`TextAreaHeight` 经 `TextInput::min_rows/max_rows` 交给运行时按主题换算。
        let (min_rows, max_rows) = if multiline {
            match input.min_rows() {
                Some(min_rows) => (
                    min_rows,
                    input.max_rows().map(|max_rows| max_rows.max(min_rows)),
                ),
                None => (0, input.max_rows().map(|max_rows| max_rows.max(1))),
            }
        } else {
            (0, None)
        };
        let leaf = TextInputLeaf {
            state: input.state().clone(),
            role: input.text_role(),
            tone: input.tone(),
            multiline,
            placeholder: input.placeholder().map(str::to_owned),
            factory,
            min_rows,
            max_rows,
            line_height,
        };
        let mut block = GelvBox::new();
        block.width = Some(SizeRule::fill(FillWeight::ONE));
        block.height = Some(SizeRule::Hug);
        if line_height > 0.0 {
            if min_rows > 0 {
                block = block.min_height_dp(f64::from(min_rows) * line_height);
            }
            if let Some(max_rows) = max_rows {
                block = block.max_height_dp(f64::from(max_rows) * line_height);
            }
        }
        block.content = Some(Arc::new(leaf));
        Ok(block)
    }
}

impl<M: Clone + 'static> LowerHook<M> for RuntimeHook<'_, M> {
    #[allow(clippy::too_many_lines)] // 交互节点 lowering 的三类分支与状态同步独立成段，保持在一个入口内便于对照身份路径。
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<GelvBox>, UiError> {
        let any = element.node().as_any();
        let key = format!("{}{}", self.target_prefix, access_key(access));
        // 图像叶：按 SizeRule/显式 dp 与固有逻辑尺寸在 lowering 时确定盒（像素不参与），并把身份路径
        // 与节点快照记入本轮挂载；布局后由 layout_frame 翻译为 laid 路径并收集进图像项。
        if let Some(image) = any.downcast_ref::<ImageNode<M>>() {
            let leaf = image_leaf_box(image, self.theme, self.image_intrinsics)?;
            self.mount.images.push(ImageLeafRecord {
                key,
                node: image.clone(),
                box_path: box_path.to_vec(),
            });
            return Ok(Some(leaf));
        }
        // 低层图标元素：在 lowering 阶段捕获图标/尺寸/tone/装饰性/可访问名称与身份路径，返回图标槽尺寸的
        // 空白盒（布局后由 LaidOutBox 取最终矩形与有效裁剪；绘制项在图标/语义记录中输出）。
        if let Some(glyph) = crate::icons::icon_glyph_of(element) {
            let attrs = self
                .mount
                .semantics
                .get(&key)
                .cloned()
                .unwrap_or_else(|| semantic_attrs_of(element));
            self.mount.icons.push(IconRecord {
                key,
                icon: glyph.icon(),
                tone: glyph.glyph_tone(),
                decorative: glyph.is_decorative(),
                name: glyph.name().map(|name| name.as_str().to_owned()),
                attrs,
                box_path: box_path.to_vec(),
            });
            let side = glyph.glyph_size().token();
            return Ok(Some(
                GelvBox::new()
                    .width(crate::box_model::SizeRule::fixed(side))
                    .height(crate::box_model::SizeRule::fixed(side)),
            ));
        }
        // 语义包装层透明：外层最先把合并后的语义属性记到该身份（外层优先、内层不再覆盖）。
        if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
            if !self.mount.semantics.contains_key(&key) {
                self.mount
                    .semantics
                    .insert(key.clone(), semantic_attrs_of(element));
                self.mount
                    .semantic_paths
                    .insert(key.clone(), box_path.to_vec());
            }
            let text_leaf = self.text_leaf.clone();
            let block = layout::lower_element_at(
                wrapper.inner(),
                text_leaf.as_ref(),
                box_path,
                access,
                self,
            )?;
            return Ok(Some(block));
        }
        if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
            let id = scope_id_for(&key);
            let parent = self.scope_stack.last().cloned();
            let attrs = self
                .mount
                .semantics
                .get(&key)
                .cloned()
                .unwrap_or_else(|| scope.attrs().clone());
            let semantics = scope.semantics();
            {
                let entry = self
                    .mount
                    .scopes
                    .entry(key.clone())
                    .or_insert_with(|| ScopeEntry {
                        key: key.clone(),
                        id: id.clone(),
                        parent: None,
                        roving: None,
                        trap: false,
                        focus_ring: None,
                        role: None,
                        name: None,
                        description: None,
                        attrs: SemanticAttrs::default(),
                        semantics: semantics.clone(),
                        box_path: Vec::new(),
                        active: false,
                        trap_open: false,
                        tree: None,
                    });
                entry.tree.clone_from(&self.overlay_key);
                entry.parent = parent;
                entry.roving = scope.roving();
                entry.trap = scope.is_trap();
                entry.focus_ring = scope.focus_ring();
                entry.role = scope.role();
                entry.name = scope.name().map(str::to_owned);
                entry.description = scope.description().map(str::to_owned);
                entry.attrs = attrs;
                entry.semantics = semantics;
                entry.box_path = box_path.to_vec();
                entry.active = true;
            }
            if !self.mount.seen_scopes.iter().any(|seen| seen == &key) {
                self.mount.seen_scopes.push(key);
            }
            self.scope_stack.push(id);
            let lowered = self.lower_content(scope.content(), box_path, access);
            self.scope_stack.pop();
            return lowered.map(Some);
        }
        if let Some(pressable) = any.downcast_ref::<PressableNode<M>>() {
            let resting = state_layer::InteractionState::new();
            let parent = ParentAttrs::from_snapshot(&pressable.target_state(&resting));
            let attrs = self
                .mount
                .semantics
                .get(&key)
                .cloned()
                .unwrap_or_else(|| pressable.attrs().clone());
            let (content, focus_id) = {
                let entry = ensure_entry(
                    self.mount,
                    &key,
                    access,
                    TargetKind::Pressable,
                    parent,
                    self.theme,
                    self.clock,
                    self.reduced_motion,
                );
                entry.access = access.to_vec();
                entry.box_path = box_path.to_vec();
                entry.parent_focus = self.pressable_stack.last().cloned();
                entry.scope = self.scope_stack.last().cloned();
                entry.focusable = pressable.is_focusable();
                entry.role = pressable.focus_role().unwrap_or(FocusRole::Other);
                entry.name = pressable.name().map_or_else(String::new, str::to_owned);
                entry.description = pressable.description().map(str::to_owned);
                entry.focus_radius = pressable.focus_radius();
                entry.attrs = attrs;
                entry.tree.clone_from(&self.overlay_key);
                entry.semantics = Some(pressable.semantics(entry.layer.state()));
                // 内容闭包只在公共状态快照或页面代次变化时重新求值（不调用页面 view/update）。
                let desired = pressable.target_state(entry.layer.state());
                if entry.content.is_none()
                    || entry.snapshot != desired
                    || entry.generation != self.generation
                {
                    entry.content = Some(pressable.evaluate(&desired));
                    entry.snapshot = desired;
                    entry.generation = self.generation;
                }
                (
                    entry.content.take().expect("Pressable 内容刚刚求值"),
                    entry.focus_id.clone(),
                )
            };
            if !self.mount.seen_targets.iter().any(|seen| seen == &key) {
                self.mount.seen_targets.push(key.clone());
            }
            self.pressable_stack.push(focus_id);
            let lowered = self.lower_content(&content, box_path, access);
            self.pressable_stack.pop();
            // 内容子树由身份表继续拥有（旧求值子树在重新求值后被替换/丢弃）。
            if let Some(entry) = self.mount.targets.get_mut(&key) {
                entry.content = Some(content);
            }
            let block = lowered?;
            if let Some(entry) = self.mount.targets.get_mut(&key) {
                entry.background = block.background;
                entry.radius = block.radius;
            }
            return Ok(Some(block));
        }
        if let Some(ops) = element.node().as_virtual_list() {
            // 虚拟列表：与 `ScrollArea` 同构的滚动占位盒占用本槽位（`box_path`），子项只包含本帧实现项
            // （`evaluate_live` 已求值并缓存在节点上；缓存为空且逻辑项非空时才在此求值一次，避免同帧重复
            // 调用 `item` 闭包）。子项占用占位盒 laid 子项下标 `position`（按实现升序）、身份路径追加稳定段
            // `ItemId(id)`（`/@<id>`）；布局时由占位盒的 `VirtualListLayout` 按前缀偏移定位并平移裁剪。
            // 虚拟列表身份键与 evaluate_live 的 `eval_walk` 同一规则（基础树为元素路径；浮层内容带
            // `overlay:<key>` 前缀），内核跨帧保留在挂载表里；浮层内容内的虚拟列表与基础树同一管线。
            let origin = format!("{}{}", self.target_prefix, access_key(access));
            let kernel = self
                .mount
                .virtual_lists
                .entry(origin.clone())
                .or_insert_with(|| ops.new_kernel());
            ops.configure_kernel(kernel.as_mut(), &origin, self.theme)?;
            if ops.cached_item_count() == 0 && ops.item_count() > 0 {
                ops.update_kernel(kernel.as_mut(), &origin, self.theme, self.viewport_dp)?;
            }
            if let Some(kernel) = self.mount.virtual_lists.get_mut(&origin) {
                kernel.set_box_path(box_path);
            }
            let items = ops.cached_items();
            let (tops, offset_y, total_height) = match self.mount.virtual_lists.get(&origin) {
                Some(kernel) => kernel.layout_snapshot(),
                None => (Vec::new(), 0.0, 0.0),
            };
            let positions = items
                .iter()
                .enumerate()
                .map(|(position, (_, id, _))| (*id, position))
                .collect();
            self.mount
                .virtual_positions
                .insert(origin.clone(), positions);
            if !self.mount.seen_virtual.iter().any(|seen| seen == &origin) {
                self.mount.seen_virtual.push(origin.clone());
            }
            // 滚动接线复用：同一份共享 `ScrollState`（`VirtualListState::scroll_state`）、滚动条固定 `Auto`、
            // 无 `on_scroll` 回调（列表没有列表级事件：行自己的 `on_press` 才是消息来源）。
            let scroll_state = self
                .mount
                .virtual_lists
                .get(&origin)
                .map_or_else(ScrollState::new, |kernel| kernel.scroll_state());
            self.mount.scroll_mounts.push(
                ScrollMount::from_parts(
                    scroll_state,
                    crate::scroll::ScrollBarVisibility::Auto,
                    None,
                    box_path,
                )
                .with_key(&origin),
            );
            let mut children = Vec::with_capacity(items.len());
            for (position, (_, id, item)) in items.iter().enumerate() {
                let mut child_box_path = box_path.to_vec();
                child_box_path.push(position);
                let mut child_access = access.to_vec();
                child_access.push(LowerStep::ItemId(*id));
                let text_leaf = self.text_leaf.clone();
                let lowered = layout::lower_element_at(
                    item,
                    text_leaf.as_ref(),
                    &child_box_path,
                    &child_access,
                    self,
                )?;
                children.push(lowered);
            }
            let mut placeholder = GelvBox::new()
                .width(ops.width())
                .height(ops.height())
                .clip(true);
            placeholder.layout = Some(std::sync::Arc::new(VirtualListLayout::new(
                tops,
                offset_y,
                total_height,
            )));
            placeholder.children = children;
            return Ok(Some(placeholder));
        }
        if let Some(node) = element.as_scroll() {
            // 滚动区域：占位盒占用本槽位（`box_path`），内容作为占位盒的子项（路径 `box_path + [0]`、身份
            // `access + Child(0)`，与 `ScrollNode::children()` = 内容一致），用同一个 hook 递归降低——内容里的
            // `Pressable`/`FocusScope`/`Text` 与嵌套滚动区域按同一路径/身份登记与收集；内容 laid 子树由占位盒
            // 的 `ScrollViewportLayout` 在布局时按滚动约束排布、按偏移平移并裁到视口。
            // 先登记本挂载点（预序：外层在前、内层在后），再 lowering 内容——内容里的嵌套滚动区域
            // 因此排在外层之后（滚轮/键盘链与 `on_scroll` 通知下标都按本次序）。
            // 浮层内容内的 ScrollArea 焦点目标归属所在浮层作用域（最近的非 roving 组作用域）并记录可聚焦
            // 祖先；基础树滚动目标保持既有注册（无 scope/parent），不改变基础 Tab 顺序与回归行为。
            let focus_scope = if self.overlay_key.is_some() {
                self.scroll_target_scope()
            } else {
                None
            };
            let parent_focus = if self.overlay_key.is_some() {
                self.pressable_stack.last().cloned()
            } else {
                None
            };
            self.mount.scroll_mounts.push(
                ScrollMount::new(node, box_path)
                    .with_key(&key)
                    .with_tree(self.overlay_key.clone())
                    .with_scope(focus_scope)
                    .with_parent_focus(parent_focus),
            );
            let content = match node.content() {
                Some(content) => {
                    let mut child_box_path = box_path.to_vec();
                    child_box_path.push(0);
                    let mut child_access = access.to_vec();
                    child_access.push(LowerStep::Child(0));
                    let text_leaf = self.text_leaf.clone();
                    let lowered = layout::lower_element_at(
                        content,
                        text_leaf.as_ref(),
                        &child_box_path,
                        &child_access,
                        self,
                    )?;
                    Some(lowered)
                }
                None => None,
            };
            return Ok(Some(scroll_placeholder(node, content)));
        }
        // 浮层节点：Popup/Tooltip 降为其触发者（AnchorProbe 包装记录触发者窗口矩形）；Modal/ToastHost 降为
        // 零尺寸出流占位（浮层内容由窗口级浮层宿主层单独测量/绘制，不参与基础布局）。
        if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
            let key = self.overlay_keys.pop_front();
            let target_start = self.mount.seen_targets.len();
            let child = self.lower_overlay_trigger(node.trigger(), box_path, access)?;
            if let Some(key) = key.as_ref()
                && let Some(trigger) = self.mount.seen_targets[target_start..]
                    .iter()
                    .find_map(|target_key| self.mount.targets.get(target_key))
                && let Some(focus_id) = Some(trigger.focus_id.clone())
            {
                self.trigger_focus.insert(key.clone(), focus_id);
            }
            let wrapped = wrap_overlay_anchor(key, child, &mut self.overlay_anchors);
            return Ok(Some(wrapped));
        }
        if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
            let key = self.overlay_keys.pop_front();
            let child = self.lower_overlay_trigger(node.trigger(), box_path, access)?;
            let wrapped = wrap_overlay_anchor(key, child, &mut self.overlay_anchors);
            return Ok(Some(wrapped));
        }
        if any.downcast_ref::<ModalNode<M>>().is_some()
            || any.downcast_ref::<ToastHostNode<M>>().is_some()
        {
            let _ = self.overlay_keys.pop_front();
            return Ok(Some(overlay_placeholder_box()));
        }
        if let Some(input) = any.downcast_ref::<TextInputNode<M>>() {
            let block = self.lower_text_input(input, box_path, access)?;
            return Ok(Some(block));
        }
        Ok(None)
    }

    fn layout_node(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
        kind: LayoutNodeKind,
    ) {
        let any = element.node().as_any();
        match kind {
            LayoutNodeKind::Adaptive => {
                if let Some(node) = any.downcast_ref::<AdaptiveNode<M>>() {
                    self.mount.adaptives.push(AdaptiveRecord {
                        tree: self.overlay_key.clone(),
                        box_path: box_path.to_vec(),
                        origin: access_key(access),
                        present: adaptive_present(node),
                        selected_position: None,
                        laid_path: None,
                    });
                }
            }
            LayoutNodeKind::Split => {
                if let Some(node) = any.downcast_ref::<SplitNode<M>>() {
                    // 身份键随 lowering 树前缀（浮层内容为 overlay:<key>/…，与内容内 Pressable/Scroll 目标一致）。
                    let split_key = format!("{}{}", self.target_prefix, access_key(access));
                    let draggable = node.draggable();
                    let parent_scope = if self.overlay_key.is_some() {
                        self.scroll_target_scope()
                    } else {
                        self.scope_stack.last().cloned()
                    };
                    let parent_focus = self.pressable_stack.last().cloned();
                    let tree = self.overlay_key.clone();
                    self.mount.split_candidates.push(SplitCandidate {
                        access: access.to_vec(),
                        box_path: box_path.to_vec(),
                        split_key: split_key.clone(),
                        divider_name: node.divider_name().as_str().to_owned(),
                        draggable,
                        parent_scope: parent_scope.clone(),
                        parent_focus: parent_focus.clone(),
                        tree: tree.clone(),
                    });
                    if draggable {
                        let key = divider_key(&split_key);
                        let resting = ParentAttrs {
                            disabled: false,
                            loading: false,
                            selected: false,
                            invalid: false,
                            checked: ToggleState::Off,
                            expanded: false,
                        };
                        let entry = ensure_entry(
                            self.mount,
                            &key,
                            access,
                            TargetKind::SplitDivider,
                            resting,
                            self.theme,
                            self.clock,
                            self.reduced_motion,
                        );
                        entry.access = access.to_vec();
                        entry.box_path = box_path.to_vec();
                        entry.kind = TargetKind::SplitDivider;
                        entry.split_key = Some(split_key);
                        entry.tree = tree;
                        entry.scope = parent_scope;
                        entry.parent_focus = parent_focus;
                        if !self.mount.seen_targets.iter().any(|seen| seen == &key) {
                            self.mount.seen_targets.push(key);
                        }
                    }
                }
            }
        }
    }
}

/// 沿元素树（根 + `Pressable` 缓存内容）求值需要更新的内容闭包，并按 lowering 顺序收集 `Text` 叶。
///
/// 只有公共状态快照或页面代次发生变化时才重新求值内容闭包；保留旧缓存内容继续遍历以更新嵌套目标并
/// 收集其中的文本。
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn eval_walk<M: Clone + 'static>(
    element: &Element<M>,
    prefix: &str,
    access: &mut Vec<LowerStep>,
    mount: &mut MountState<M>,
    theme: &Theme,
    clock: &Arc<dyn Clock + Send + Sync>,
    reduced_motion: ReducedMotion,
    generation: u64,
    texts: &mut Vec<Text>,
    text_keys: &mut Vec<String>,
    viewport: Size,
) {
    if let Some(text) = element.as_text() {
        texts.push(text.clone());
        // 与 `live_texts` 平行的元素身份路径（语义节点 Text 的 bounds 与 SemanticRecord 按它查几何）。
        text_keys.push(format!("{prefix}{}", access_key(access)));
        return;
    }
    if element.as_box().is_some() {
        return;
    }
    // 虚拟列表：按节点数据配置内核（逻辑项数/按需 key 源/高度/overscan/选中 key），按估计视口求实现集合并把
    // 实现项缓存在节点上（只对实现索引调用一次 key_at 与 item 闭包）；随后递归收集实现项内的文本与交互目标。
    if let Some(ops) = element.node().as_virtual_list() {
        let key = format!("{prefix}{}", access_key(access));
        let kernel = mount
            .virtual_lists
            .entry(key.clone())
            .or_insert_with(|| ops.new_kernel());
        if let Err(error) = ops.update_kernel(kernel.as_mut(), &key, theme, viewport) {
            mount.virtual_error = Some(error.message().to_owned());
            return;
        }
        for (_, id, item) in ops.cached_items() {
            access.push(LowerStep::ItemId(id));
            eval_walk(
                &item,
                prefix,
                access,
                mount,
                theme,
                clock,
                reduced_motion,
                generation,
                texts,
                text_keys,
                viewport,
            );
            access.pop();
        }
        return;
    }
    let any = element.node().as_any();
    if let Some(pressable) = any.downcast_ref::<PressableNode<M>>() {
        let key = format!("{prefix}{}", access_key(access));
        let resting = state_layer::InteractionState::new();
        let parent = ParentAttrs::from_snapshot(&pressable.target_state(&resting));
        let entry = ensure_entry(
            mount,
            &key,
            access,
            TargetKind::Pressable,
            parent,
            theme,
            clock,
            reduced_motion,
        );
        let desired = pressable.target_state(entry.layer.state());
        if entry.content.is_none() || entry.snapshot != desired || entry.generation != generation {
            entry.content = Some(pressable.evaluate(&desired));
            entry.snapshot = desired;
            entry.generation = generation;
        }
        let content = mount
            .targets
            .get_mut(&key)
            .and_then(|entry| entry.content.take());
        if let Some(content) = content {
            access.push(LowerStep::Content);
            eval_walk(
                &content,
                prefix,
                access,
                mount,
                theme,
                clock,
                reduced_motion,
                generation,
                texts,
                text_keys,
                viewport,
            );
            access.pop();
            if let Some(entry) = mount.targets.get_mut(&key) {
                entry.content = Some(content);
            }
        }
        return;
    }
    if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
        access.push(LowerStep::Content);
        eval_walk(
            scope.content(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
        return;
    }
    if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
        eval_walk(
            wrapper.inner(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        return;
    }
    // 浮层节点：基础树与其内容树里的触发者按基础 lowering 的同一身份路径（Content 步）求值；浮层内容由
    // evaluate_live 在本轮末尾以 overlay:<key> 前缀单独求值（Popup/Modal），这里不进入内容子树；
    // Modal/ToastHost 在基础树 lowering 里是零尺寸占位，不进入任何子项。
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        access.push(LowerStep::Content);
        eval_walk(
            node.trigger(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
        return;
    }
    if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
        access.push(LowerStep::Content);
        eval_walk(
            node.trigger(),
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
        return;
    }
    if any.downcast_ref::<ModalNode<M>>().is_some()
        || any.downcast_ref::<ToastHostNode<M>>().is_some()
    {
        return;
    }
    for (index, child) in element.node().children().iter().enumerate() {
        access.push(LowerStep::Child(index));
        eval_walk(
            child,
            prefix,
            access,
            mount,
            theme,
            clock,
            reduced_motion,
            generation,
            texts,
            text_keys,
            viewport,
        );
        access.pop();
    }
}

/// 从根元素（`Pressable` 的内容与浮层触发者沿身份表缓存下降、虚拟列表的实现项缓存按 `/@<id>` 段展开）
/// 按身份路径定位任意元素。返回拥有的 `Element`（克隆共享不可变节点，廉价），虚拟列表项不在元素树常驻子项里
/// 也可沿缓存定位。
pub(super) fn locate_element<M: Clone + 'static>(
    element: &Element<M>,
    rest: &[LowerStep],
    prefix: &mut Vec<LowerStep>,
    key_prefix: &str,
    targets: &BTreeMap<String, TargetEntry<M>>,
) -> Option<Element<M>> {
    if rest.is_empty() {
        return Some(element.clone());
    }
    let node = element.node();
    let any = node.as_any();
    if any.downcast_ref::<PressableNode<M>>().is_some() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        let key = format!("{key_prefix}{}", access_key(prefix));
        let content = targets.get(&key)?.content.as_ref()?.clone();
        prefix.push(LowerStep::Content);
        let found = locate_element(&content, tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        prefix.push(LowerStep::Content);
        let found = locate_element(scope.content(), tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(popup) = any.downcast_ref::<PopupNode<M>>() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        prefix.push(LowerStep::Content);
        let found = locate_element(popup.trigger(), tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(tooltip) = any.downcast_ref::<TooltipNode<M>>() {
        let (step, tail) = rest.split_first()?;
        if !matches!(step, LowerStep::Content) {
            return None;
        }
        prefix.push(LowerStep::Content);
        let found = locate_element(tooltip.trigger(), tail, prefix, key_prefix, targets);
        prefix.pop();
        return found;
    }
    if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
        return locate_element(wrapper.inner(), rest, prefix, key_prefix, targets);
    }
    let (step, tail) = rest.split_first()?;
    match step {
        LowerStep::Child(index) => {
            let child = node.children().get(*index)?.clone();
            prefix.push(LowerStep::Child(*index));
            let found = locate_element(&child, tail, prefix, key_prefix, targets);
            prefix.pop();
            found
        }
        LowerStep::ItemId(id) => {
            // 虚拟列表实现项：从节点本帧缓存的实现项里按稳定 id 取元素（回收的项不在缓存里，定位返回 None）。
            let ops = node.as_virtual_list()?;
            let item = ops
                .cached_items()
                .into_iter()
                .find(|(_, current, _)| current == id)
                .map(|(_, _, element)| element)?;
            prefix.push(LowerStep::ItemId(*id));
            let found = locate_element(&item, tail, prefix, key_prefix, targets);
            prefix.pop();
            found
        }
        LowerStep::Content => None,
    }
}
