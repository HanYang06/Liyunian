//! 焦点模型同步、聚焦目标揭示、键盘焦点移动与测试用焦点辅助。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 同步焦点模型（作用域注册/打开/关闭、目标注册/移除）与语义记录。
    #[allow(clippy::too_many_lines)] // 关闭/移除/注册/打开作用域与目标按固定顺序展开，显式顺序是正确性的一部分。
    pub(super) fn sync_focus(
        &mut self,
        seen_targets: &[String],
        seen_scopes: &[String],
        laid: &LaidOutBox,
        splits: &[SplitRuntime],
    ) {
        // 关闭不再活动的 trap 作用域（归还打开者；随后移除）。
        let closing: Vec<String> = self
            .mount
            .scopes
            .iter()
            .filter(|(_, scope)| !scope.active && scope.trap_open)
            .map(|(key, _)| key.clone())
            .collect();
        for key in closing {
            if let Some(scope) = self.mount.scopes.get_mut(&key) {
                let _ = self.focus.close_scope(&scope.id);
                scope.trap_open = false;
            }
        }
        // trap 配置在重建中变为 false 时同样关闭原模态作用域。
        let untrap: Vec<String> = self
            .mount
            .scopes
            .iter()
            .filter(|(_, scope)| scope.active && scope.trap_open && !scope.trap)
            .map(|(key, _)| key.clone())
            .collect();
        for key in untrap {
            if let Some(scope) = self.mount.scopes.get_mut(&key) {
                let _ = self.focus.close_scope(&scope.id);
                scope.trap_open = false;
            }
        }
        // 移除本帧不再活动的目标（卸载：清状态层、指针失效、焦点回退）。
        let stale: Vec<String> = self
            .mount
            .targets
            .iter()
            .filter(|(_, entry)| !entry.active)
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            if let Some(mut entry) = self.mount.targets.remove(&key) {
                let _ = self.focus.remove_target(&entry.focus_id);
                let _ = self.pointer.invalidate_target(&entry.pointer_id);
                let _ = entry.layer.apply(InteractionEvent::Unmount);
                if self
                    .mount
                    .split_drag
                    .as_ref()
                    .is_some_and(|drag| drag.pointer_id == entry.pointer_id)
                {
                    self.mount.split_drag = None;
                }
                if let Some(split_key) = &entry.split_key
                    && self
                        .mount
                        .last_divider_press
                        .as_ref()
                        .is_some_and(|(key, _, _)| key == split_key)
                {
                    self.mount.last_divider_press = None;
                }
            }
        }
        self.mount.scopes.retain(|_, scope| scope.active);
        // 注册/更新作用域：非 trap 与已打开的 trap 先登记，新 trap 在目标注册后打开。
        for key in seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            if !scope.active {
                continue;
            }
            if scope.trap && !scope.trap_open {
                continue;
            }
            let id = scope.id.clone();
            let existing = self.focus.scope(&id).cloned();
            let mut model = crate::focus::FocusScope::new(id).trap(scope.trap);
            if let Some(roving) = scope.roving {
                model = model.roving(roving);
            }
            if let Some(parent) = &scope.parent {
                model = model.parent(parent.clone());
            }
            if let Some(existing) = existing {
                if let Some(opener) = existing.opener_id() {
                    model = model.opener(opener.clone());
                }
                if let Some(initial) = existing.initial_id() {
                    model = model.initial(initial.clone());
                }
            }
            self.focus.register_scope(model);
        }
        // 注册/更新焦点目标（逻辑顺序 = lowering 的 seen_targets 过滤活动目标）。
        // 每帧按 lowering（逻辑阅读）顺序重排焦点模型里的目标：虚拟列表回收重建或条件分支让目标卸载后
        // 重新挂载时，注册表会把它追加到末尾；不重排会让 Tab 顺序随回收漂移（如列表行跑到工具栏按钮之后）。
        let mut logical_order: Vec<crate::focus::FocusId> = Vec::new();
        for key in seen_targets {
            let Some(entry) = self.mount.targets.get(key) else {
                continue;
            };
            if !entry.active {
                continue;
            }
            // 虚拟列表项：活动项/选中项所在行的根 `Pressable` 标为 selected，让 roving 组的 Tab 落点优先停在
            // 选中/活动行（行根目标键 = 列表身份路径 + `/@id`；行内更深的目标不改 selected）。
            let mut selected = entry.parent.selected;
            if let Some((origin, id)) = virtual_item_at_key(&self.mount.virtual_lists, key)
                && key == &format!("{origin}/@{id}")
                && self
                    .mount
                    .virtual_lists
                    .get(&origin)
                    .is_some_and(|kernel| kernel.is_active_or_selected_id(id))
            {
                selected = true;
            }
            let mut target = FocusTarget::new(entry.focus_id.clone())
                .role(entry.role)
                .label(entry.name.clone())
                .enabled(!entry.parent.disabled)
                .focusable(entry.focusable)
                .tab_stop(entry.focusable)
                .selected(selected);
            if let Some(parent) = &entry.parent_focus {
                target = target.parent(parent.clone());
            }
            if let Some(scope) = &entry.scope {
                target = target.scope(scope.clone());
            }
            logical_order.push(entry.focus_id.clone());
            let _ = self.focus.register_target(target);
        }
        // 注册/更新文本输入的焦点目标（按 lowering 顺序注册在 Pressable 之后，作为 Tab 停靠点；禁用不可聚焦）。
        let active_input_ids: Vec<FocusId> = self
            .mount
            .text_input_places
            .iter()
            .map(|place| place.focus_id.clone())
            .collect();
        let stale_inputs: Vec<FocusId> = self
            .mount
            .text_input_focus_ids
            .iter()
            .filter(|id| !active_input_ids.contains(id))
            .cloned()
            .collect();
        for id in stale_inputs {
            let _ = self.focus.remove_target(&id);
        }
        for place in &self.mount.text_input_places {
            let enabled = !place.disabled;
            logical_order.push(place.focus_id.clone());
            let mut target = FocusTarget::new(place.focus_id.clone())
                .role(FocusRole::TextInput)
                .enabled(enabled)
                .focusable(enabled)
                .tab_stop(enabled);
            if let Some(parent) = &place.parent_focus {
                target = target.parent(parent.clone());
            }
            if let Some(scope) = &place.scope {
                target = target.scope(scope.clone());
            }
            let _ = self.focus.register_target(target);
        }
        self.mount.text_input_focus_ids = active_input_ids;
        // 打开新挂载的 trap 作用域（模态）：记录打开者，初始焦点由 open_scope 的首个合法成员决定。
        for key in seen_scopes {
            let Some(scope) = self.mount.scopes.get(key) else {
                continue;
            };
            if !scope.active || !scope.trap || scope.trap_open {
                continue;
            }
            let id = scope.id.clone();
            let existing = self.focus.scope(&id).cloned();
            let opener = self
                .focus
                .focused()
                .filter(|focused| {
                    self.focus
                        .target(focused)
                        .and_then(|target| target.scope_id())
                        != Some(&id)
                })
                .cloned();
            let mut model = crate::focus::FocusScope::new(id).trap(true);
            if let Some(roving) = scope.roving {
                model = model.roving(roving);
            }
            if let Some(parent) = &scope.parent {
                model = model.parent(parent.clone());
            }
            if let Some(existing) = &existing
                && let Some(initial) = existing.initial_id()
            {
                model = model.initial(initial.clone());
            }
            if let Some(opener) = opener {
                model = model.opener(opener);
            }
            let _ = self.focus.open_scope(model);
            if let Some(scope) = self.mount.scopes.get_mut(key) {
                scope.trap_open = true;
            }
        }
        // 滚动区域焦点目标（稳定 id `scroll:<handle>`，可滚动上下文：方向键/Home/End/PageUp/PageDown 由
        // `KeyDispatcher` 交为 `KeyCommand::Scroll`）：按布局帧预序注册（Tab 顺序 = 外层在前、内层在后），
        // 回收已卸载的滚动目标（移除当前焦点目标时焦点按回退规则转移）。浮层内容内的滚动目标带所在
        // 浮层/组作用域与可聚焦祖先：模态陷阱的 Tab 循环因此包含它，非模态浮层内随浮层作用域规则离开。
        let mut scroll_ids: Vec<FocusId> = Vec::with_capacity(self.scroll_frames.len());
        for index in 0..self.scroll_frames.len() {
            let handle = self.scroll_frames[index].state.handle_id();
            let id = scroll_focus_id(handle);
            let mut target = FocusTarget::new(id.clone())
                .label("滚动区域")
                .scrollable(true);
            if let Some(mount) = self
                .scroll_mounts
                .iter()
                .find(|mount| mount.state.handle_id() == handle)
                && mount.tree.is_some()
            {
                if let Some(scope) = &mount.scope {
                    target = target.scope(scope.clone());
                }
                if let Some(parent) = &mount.parent_focus {
                    target = target.parent(parent.clone());
                }
            }
            logical_order.push(id.clone());
            let _ = self.focus.register_target(target);
            scroll_ids.push(id);
        }
        let stale_scroll: Vec<FocusId> = self
            .scroll_targets
            .iter()
            .filter(|id| !scroll_ids.contains(id))
            .cloned()
            .collect();
        for id in stale_scroll {
            let _ = self.focus.remove_target(&id);
        }
        self.scroll_targets = scroll_ids;
        self.focus.reorder_targets(&logical_order);
        self.rebuild_semantic_records(laid, splits);
    }

    /// 通用焦点最小必要滚入（`ScrollRuntime::reveal_rect` 协议）：焦点目标变化时，若它是某个滚动区域内容里的
    /// 交互目标（`Pressable` 等内容目标），沿包含它的滚动链（最内层在前）把目标当前 `border_box` 滚入可见；
    /// 已完全可见不滚、不居中。返回是否改变了任何滚动偏移（需要再跑一轮布局收敛）。
    ///
    /// 覆盖键盘/roving 焦点目标（`Pressable`/`FocusScope` roving、Tabs、ListRow、VirtualList 行、SplitPane 分隔条）。
    /// 浮层内容树里的目标按所属内容 laid 树取盒（内容局部矩形 + 宿主表面矩形 + 内边距换算为窗口坐标），滚动链
    /// 只匹配同一 laid 树的滚动帧（按挂载点 `tree` 区分）。文本输入焦点滚入由文本输入接线自行处理（焦点目标
    /// 不在 `mount.targets` 里时这里跳过）。只在焦点目标变化的那一帧触发一次。
    #[allow(clippy::too_many_lines)]
    pub(super) fn reveal_focused_target(
        &mut self,
        laid: &LaidOutBox,
        now: Duration,
        overlay_builds: &[OverlayContentBuild<M>],
    ) -> bool {
        let focused = self.focus.focused().cloned();
        if focused == self.last_focus_reveal {
            return false;
        }
        self.last_focus_reveal.clone_from(&focused);
        let Some(focused) = focused else {
            return false;
        };
        let Some(entry) = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.focus_id == focused)
        else {
            return false;
        };
        let Some(laid_path) = entry.laid_path.as_deref() else {
            return false;
        };
        let target_box_path = entry.box_path.clone();
        let tree = entry.tree.clone();
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        // 目标矩形（窗口坐标）：基础树直接取 laid 盒；浮层内容树取内容 laid 局部盒 + 宿主表面矩形 + 内边距
        // （宿主须已定位且处于 Opening/Open——Closing 不再交互、不滚入）。
        let rect = match &tree {
            None => {
                let Some(node) = laid_node_at(laid, laid_path) else {
                    return false;
                };
                node.geometry.border_box
            }
            Some(key) => {
                let Some(host_rect) = self.overlays.host().info(key).and_then(|info| {
                    matches!(info.state, OverlayState::Opening | OverlayState::Open)
                        .then_some(info.position.rect)
                }) else {
                    return false;
                };
                let Some(build) = overlay_builds.iter().find(|build| &build.key == key) else {
                    return false;
                };
                let Some(node) = laid_node_at(&build.laid, laid_path) else {
                    return false;
                };
                let local = node.geometry.border_box;
                Rect::new(
                    host_rect.origin.x + padding + local.origin.x,
                    host_rect.origin.y + padding + local.origin.y,
                    local.size.width,
                    local.size.height,
                )
            }
        };
        if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
            return false;
        }
        // 包含目标的滚动区域：按共享句柄把滚动帧对回挂载点（拿到占位盒 box_path），占位盒路径是目标路径前缀的
        // 才是包含它的滚动区域；同时按挂载点所属 laid 树过滤（浮层内容帧与基础树帧路径空间独立）；
        // 链按最内层在前（box_path 更长优先）。
        let mut chain: Vec<(usize, usize)> = self
            .scroll_frames
            .iter()
            .enumerate()
            .filter_map(|(index, frame)| {
                let handle = frame.state.handle_id();
                let mount = self
                    .scroll_mounts
                    .iter()
                    .find(|mount| mount.state.handle_id() == handle)?;
                if mount.tree != tree {
                    return None;
                }
                target_box_path
                    .starts_with(&mount.box_path)
                    .then_some((index, mount.box_path.len()))
            })
            .collect();
        chain.sort_by_key(|(_, depth)| std::cmp::Reverse(*depth));
        let chain: Vec<usize> = chain.into_iter().map(|(index, _)| index).collect();
        if chain.is_empty() {
            return false;
        }
        if self
            .scroll
            .reveal_rect(&self.scroll_frames, &chain, rect, now)
        {
            self.semantics_dirty = true;
            return true;
        }
        false
    }

    /// 焦点目标激活：Toast 动作/关闭按钮（追加在窗口焦点顺序末尾的焦点目标）先分派到接线
    /// （activate_toast_action / dismiss_toast，动作消息先于 Removed、关闭按 Dismissed）；其余为
    /// `PressableNode::activate` → 消息入队（disabled/loading 拒绝且不调用闭包）。
    pub(super) fn activate_focus_target(&mut self, focus_id: &FocusId, now: Duration) -> bool {
        if let Some((id, is_action)) = parse_toast_focus_id(focus_id) {
            let messages = if is_action {
                self.overlays.activate_toast_action(id, now)
            } else {
                self.overlays.dismiss_toast(id, now)
            };
            for message in messages {
                self.sender.send(message);
            }
            return true;
        }
        let Some(key) = self
            .mount
            .targets
            .values()
            .find(|entry| {
                entry.active && entry.kind == TargetKind::Pressable && &entry.focus_id == focus_id
            })
            .map(|entry| entry.key.clone())
        else {
            return false;
        };
        self.activate_target_key(&key)
    }

    /// 指针目标激活（`PointerOutcome::Activate`）。
    pub(super) fn activate_pointer_target(&mut self, pointer_id: &PointerTargetId) -> bool {
        let Some(key) = self
            .mount
            .targets
            .values()
            .find(|entry| {
                entry.active
                    && entry.kind == TargetKind::Pressable
                    && &entry.pointer_id == pointer_id
            })
            .map(|entry| entry.key.clone())
        else {
            return false;
        };
        self.activate_target_key(&key)
    }

    /// 共用激活入口：键盘激活、roving 选中/确认、指针内部释放与后续语义动作都经这里。
    pub(super) fn activate_target_key(&mut self, key: &str) -> bool {
        let Some((tree, access)) = self
            .mount
            .targets
            .get(key)
            .filter(|entry| entry.active)
            .map(|entry| (entry.tree.clone(), entry.access.clone()))
        else {
            return false;
        };
        let Some((activation, focus_request, focus_next)) =
            self.with_pressable(tree.as_ref(), &access, |node| {
                (
                    node.activate(),
                    node.focus_text_input().cloned(),
                    node.focus_next(),
                )
            })
        else {
            return false;
        };
        if let Some(entry) = self.mount.targets.get_mut(key) {
            let _ = entry.layer.apply(InteractionEvent::Activate);
        }
        if activation.accepted {
            if let Some(message) = activation.message {
                self.sender.send(message);
            }
            // 标签点击等只移交焦点的激活：按文本输入句柄身份找活动控件并聚焦（on_focus 由下一次布局帧的
            // reconcile 流程发出；不产生 on_change，不改文本）。
            if let Some(state) = focus_request
                && let Some(owner) = self
                    .mount
                    .text_inputs
                    .find_by_state(&state)
                    .map(|slot| slot.owner)
            {
                let focus_id = text_input_focus_id(owner);
                if self
                    .focus
                    .focus(&focus_id, FocusCause::Pointer)
                    .ok()
                    .flatten()
                    .is_some()
                {
                    let _ = self.reconcile_layers();
                }
            }
            // 字段标签点击聚焦非文本控件（Select 触发控件）：把焦点移到同一容器内之后的下一个启用可聚焦目标。
            if focus_next && self.focus_next_in_container(key) {
                let _ = self.reconcile_layers();
            }
            true
        } else {
            false
        }
    }

    /// 把焦点移到同一容器（身份路径的父前缀）内、当前目标之后的下一个启用可聚焦目标（标签点击聚焦控件）；
    /// 不跨容器、不产生消息、不改变业务值。返回是否移动了焦点。
    fn focus_next_in_container(&mut self, key: &str) -> bool {
        let parent = key.rfind('/').map_or("", |position| &key[..position]);
        let Some(entry) = self.mount.targets.get(key) else {
            return false;
        };
        let tree = entry.tree.clone();
        let Some(position) = self
            .mount
            .seen_targets
            .iter()
            .position(|candidate| candidate == key)
        else {
            return false;
        };
        let next = self.mount.seen_targets[position + 1..]
            .iter()
            .find_map(|candidate| {
                if !candidate.starts_with(parent) || !candidate[parent.len()..].starts_with('/') {
                    return None;
                }
                let entry = self.mount.targets.get(candidate)?;
                (entry.active
                    && entry.kind == TargetKind::Pressable
                    && entry.focusable
                    && !entry.parent.disabled
                    && !entry.parent.loading
                    && entry.tree == tree)
                    .then(|| entry.focus_id.clone())
            });
        let Some(focus_id) = next else {
            return false;
        };
        self.focus
            .focus(&focus_id, FocusCause::Pointer)
            .ok()
            .flatten()
            .is_some()
    }

    /// 测试用：在核心的焦点模型里注册一个焦点目标（`Pressable` 挂载时也调用同一模型）。
    #[cfg(test)]
    pub(crate) fn focus_mut_for_tests(&mut self) -> &mut FocusModel {
        &mut self.focus
    }

    /// 测试用：把焦点设到某个目标（等价于适配层以指针来源点击聚焦的模型调用）。
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn focus_for_tests(
        &mut self,
        id: &crate::focus::FocusId,
        cause: crate::focus::FocusCause,
    ) -> bool {
        self.focus.focus(id, cause).ok().flatten().is_some()
    }
}
