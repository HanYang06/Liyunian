//! 虚拟列表焦点同步、roving/typeahead、键盘与展开提交。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 虚拟列表：布局后待落焦点与「焦点 → 活动项」同步。返回是否改变了焦点。
    ///
    /// 1) 键盘移动活动项后内核置了待落焦点：按活动项的稳定 id 找到行根 `Pressable` 目标（键 = 列表身份
    ///    路径 + `/@id`）并聚焦它（`Keyboard` 原因，焦点可见）；活动项始终是实现集合的固定项，所以目标
    ///    本帧必在（行本身可聚焦时）。找不到行根目标（活动行是纯静态项）时清除请求、不移动焦点。
    /// 2) 指针点击行/行内子元素或 Tab 让 roving 落到某行后：把活动项同步到焦点所在项的逻辑索引。
    pub(super) fn sync_virtual_focus(&mut self) -> bool {
        let mut changed = false;
        let mut unresolved: Vec<String> = Vec::new();
        let origins: Vec<String> = self.mount.virtual_lists.keys().cloned().collect();
        for origin in &origins {
            let Some(kernel) = self.mount.virtual_lists.get_mut(origin) else {
                continue;
            };
            let Some(id) = kernel.take_pending_focus() else {
                continue;
            };
            let item_origin = format!("{origin}/@{id}");
            let focus_id = self
                .mount
                .targets
                .iter()
                .find(|(key, entry)| {
                    entry.active
                        && (key.as_str() == item_origin.as_str()
                            || key.starts_with(&format!("{item_origin}/")))
                })
                .map(|(_, entry)| entry.focus_id.clone());
            if let Some(focus_id) = focus_id {
                if self
                    .focus
                    .focus(&focus_id, FocusCause::Keyboard)
                    .ok()
                    .flatten()
                    .is_some()
                {
                    changed = true;
                } else {
                    // 目标被禁用/不可聚焦（焦点没动）：不清退活动项，只跳过本帧「焦点 → 活动项」回写。
                    unresolved.push(origin.clone());
                }
            } else {
                unresolved.push(origin.clone());
            }
        }
        if self.sync_virtual_active_from_focus_excluding(&unresolved) {
            changed = true;
        }
        changed
    }

    /// 焦点 → 活动项：焦点目标若属于某个虚拟列表实现项（行根 `Pressable` 或行内可交互子元素），把该列表活动项
    /// 同步到焦点所在项的逻辑索引（按稳定 id 映射）；返回是否改变。`exclude` 里的列表跳过（待落焦点未解析
    /// 到目标时不用旧焦点回退活动项）。
    fn sync_virtual_active_from_focus_excluding(&mut self, exclude: &[String]) -> bool {
        let Some(focused) = self.focus.focused().cloned() else {
            return false;
        };
        let Some((origin, id)) = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.focus_id == focused)
            .and_then(|entry| virtual_item_at_key(&self.mount.virtual_lists, &entry.key))
        else {
            return false;
        };
        if exclude.iter().any(|skipped| skipped == &origin) {
            return false;
        }
        self.mount
            .virtual_lists
            .get_mut(&origin)
            .is_some_and(|kernel| kernel.set_active_from_id(id))
    }

    /// 焦点 → 活动项（全部列表）。
    pub(super) fn sync_virtual_active_from_focus(&mut self) -> bool {
        self.sync_virtual_active_from_focus_excluding(&[])
    }

    /// 指针悬停把活动项设为悬停项（只对 `Role::ListBox` roving 作用域内的启用成员）：焦点移到悬停项
    /// （`Keyboard` 来源，指针移出后焦点/活动项保留，不重置）；禁用项、列表留白与滚动条不改变活动项。
    pub(super) fn sync_listbox_hover_active(&mut self) -> bool {
        let Some(hovered) = self.pointer.hovered().cloned() else {
            return false;
        };
        let Some(entry) = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.pointer_id == hovered)
        else {
            return false;
        };
        if !entry.focusable || entry.parent.disabled || entry.parent.loading {
            return false;
        }
        let in_listbox = entry.scope.as_ref().is_some_and(|scope_id| {
            self.mount
                .scopes
                .values()
                .any(|scope| &scope.id == scope_id && scope.role == Some(Role::ListBox))
        });
        if !in_listbox {
            return false;
        }
        let focus_id = entry.focus_id.clone();
        if self.focus.focused() == Some(&focus_id) {
            return false;
        }
        self.focus
            .focus(&focus_id, FocusCause::Keyboard)
            .ok()
            .flatten()
            .is_some()
    }

    /// 虚拟列表键盘：焦点在某个实现项内时按方向键/Home/End/PageUp/PageDown 移动活动项（默认 clamp 首尾、
    /// Page 按可见行数、跳过当前实现窗口内禁用的行根目标；`Role::ListBox` 作用域内：PageUp/PageDown 不绑定
    /// 活动项移动、按 roving 配置环绕、带惰性标签来源时跨全量逻辑项跳过禁用项）、最小滚入视野并请求下一帧
    /// 把焦点落到新活动行；返回 `Some(是否改变)`（`None` 表示焦点不在任何虚拟列表项内、不拦截）。只改活动项，不发消息。
    #[allow(clippy::too_many_lines)] // 方向键/Home/End/Page 与 Listbox 环绕/跨全量跳过禁用项的分支完整展开便于对照契约。
    pub(super) fn handle_virtual_list_key(&mut self, key: Key) -> Option<bool> {
        let focused = self.focus.focused().cloned()?;
        let (origin, is_listbox, wrap) = {
            let entry = self
                .mount
                .targets
                .values()
                .find(|entry| entry.active && entry.focus_id == focused)?;
            let (origin, _id) = virtual_item_at_key(&self.mount.virtual_lists, &entry.key)?;
            let scope = entry.scope.as_ref().and_then(|scope_id| {
                self.mount
                    .scopes
                    .values()
                    .find(|scope| &scope.id == scope_id)
            });
            (
                origin,
                scope.is_some_and(|scope| scope.role == Some(Role::ListBox)),
                scope.is_some_and(|scope| scope.roving.is_some_and(|roving| roving.wraps())),
            )
        };
        // Listbox 契约：PageUp/PageDown 在 v0 不绑定为活动项移动键（翻页由滚轮/滚动条/程序化滚动承担）。
        if is_listbox && matches!(key, Key::PageUp | Key::PageDown) {
            return None;
        }
        let (count, active, rows) = {
            let kernel = self.mount.virtual_lists.get(&origin)?;
            (
                kernel.item_count(),
                kernel.active_index(),
                kernel.visible_rows(),
            )
        };
        if count == 0 {
            return Some(false);
        }
        let last = count - 1;
        // 焦点所在项就是活动项（指针/Tab 已同步）；活动项缺失时从首项开始。
        let current = active.map_or(0, |index| index.min(last));
        // 可进入活动项的判定：带标签来源的列表按标签（None = 禁用/不参与）跨全量逻辑项跳过；否则沿用
        // 当前实现窗口内禁用行根目标的检查（未实现的行按启用处理）。
        let selectable = |core: &Self, index: usize| -> bool {
            let Some(kernel) = core.mount.virtual_lists.get(&origin) else {
                return false;
            };
            if kernel.has_labels() {
                return kernel.label_at(index).is_some();
            }
            let Some(id) = kernel.id_for_index(index) else {
                return true;
            };
            let item_origin = format!("{origin}/@{id}");
            !core
                .mount
                .targets
                .get(&item_origin)
                .is_some_and(|entry| entry.active && entry.parent.disabled)
        };
        let step_once = |position: usize, forward: bool| -> Option<usize> {
            if forward {
                if position + 1 < count {
                    Some(position + 1)
                } else if wrap {
                    Some(0)
                } else {
                    None
                }
            } else if position > 0 {
                Some(position - 1)
            } else if wrap {
                Some(last)
            } else {
                None
            }
        };
        let mut chosen = None;
        match key {
            Key::Home => {
                chosen = (0..count).find(|index| selectable(self, *index));
            }
            Key::End => {
                chosen = (0..count).rev().find(|index| selectable(self, *index));
            }
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                let forward = matches!(key, Key::ArrowDown | Key::PageDown);
                let magnitude = match key {
                    Key::PageUp | Key::PageDown => rows.max(1),
                    _ => 1,
                };
                let mut candidate = current;
                for _ in 0..count {
                    for _ in 0..magnitude {
                        match step_once(candidate, forward) {
                            Some(next) => candidate = next,
                            // 非环绕到边界：停在该端（与旧 clamp 语义一致，Page 也会落到首/尾项）。
                            None => break,
                        }
                    }
                    if selectable(self, candidate) {
                        chosen = Some(candidate);
                        break;
                    }
                }
            }
            _ => return None,
        }
        let Some(target) = chosen else {
            return Some(false);
        };
        if target == current {
            return Some(false);
        }
        let Some(kernel) = self.mount.virtual_lists.get_mut(&origin) else {
            return Some(false);
        };
        if !kernel.set_active_index(target) {
            return Some(false);
        }
        kernel.reveal_active();
        kernel.request_focus();
        Some(true)
    }

    /// 虚拟列表 typeahead：焦点在带惰性标签来源的列表项内时，字符进入共享缓冲（1 秒窗口、忽略大小写前缀、
    /// 同字符循环、禁用/无标签项跳过、环绕），只移动活动项并最小滚入、请求下一帧落焦点；返回
    /// `Some(是否改变)`（`None` 表示当前焦点不在带标签来源的虚拟列表项内，不拦截）。
    pub(super) fn handle_virtual_list_typeahead(
        &mut self,
        ch: char,
        now: Duration,
    ) -> Option<bool> {
        let focused = self.focus.focused().cloned()?;
        let origin = self
            .mount
            .targets
            .values()
            .find(|entry| entry.active && entry.focus_id == focused)
            .and_then(|entry| virtual_item_at_key(&self.mount.virtual_lists, &entry.key))
            .map(|(origin, _id)| origin)?;
        let current_index = {
            let kernel = self.mount.virtual_lists.get(&origin)?;
            if !kernel.has_labels() {
                return None;
            }
            kernel.active_index()
        };
        self.virtual_typeahead.push(ch, now, TYPEAHEAD_WINDOW);
        let buffer = self.virtual_typeahead.text().to_owned();
        let next = self
            .mount
            .virtual_lists
            .get(&origin)
            .and_then(|kernel| kernel.typeahead_match(&buffer, current_index));
        let mut changed = false;
        if let Some(target) = next
            && Some(target) != current_index
            && let Some(kernel) = self.mount.virtual_lists.get_mut(&origin)
            && kernel.set_active_index(target)
        {
            kernel.reveal_active();
            kernel.request_focus();
            changed = true;
        }
        Some(changed)
    }

    /// 应用组合框关闭态 Up/Down 的待展开步进：浮层已打开（宿主 Opening/Open）且焦点已进入内容后，在
    /// 该浮层内容的虚拟列表里按方向步进一个可进入项（跳过禁用项、按作用域 roving 的环绕配置），
    /// 最小滚入并请求落焦点；随后清掉待展开记录。浮层尚未打开时保留到下一帧。
    #[allow(clippy::too_many_lines)] // 触发者匹配/浮层状态/内核活动项步进按顺序完整展开便于审查。
    pub(super) fn apply_pending_expand(&mut self) {
        let Some((trigger, step)) = self.pending_expand.clone() else {
            return;
        };
        let Some(current) = self.current.as_ref() else {
            return;
        };
        let keys = overlay_content_keys(current);
        let mut chosen: Option<(OverlayKey, String)> = None;
        for key in keys {
            if self.overlay_trigger_focus.get(&key) != Some(&trigger) {
                continue;
            }
            if !matches!(
                self.overlays.host().state(&key),
                OverlayState::Opening | OverlayState::Open
            ) {
                continue;
            }
            let prefix = format!("overlay:{}", key.as_str());
            let origin = self
                .mount
                .virtual_lists
                .iter()
                .find_map(|(origin, kernel)| {
                    if !origin.starts_with(&prefix) || !kernel.has_labels() {
                        return None;
                    }
                    let id = kernel.active_id()?;
                    let entry = self.mount.targets.get(&format!("{origin}/@{id}"))?;
                    (entry.tree.as_ref() == Some(&key)).then(|| origin.clone())
                });
            if let Some(origin) = origin {
                chosen = Some((key.clone(), origin));
                break;
            }
        }
        let Some((key, origin)) = chosen else {
            return;
        };
        self.pending_expand = None;
        self.virtual_typeahead.clear();
        let wrap = self.mount.scopes.values().any(|scope| {
            scope.active
                && scope.tree.as_ref() == Some(&key)
                && scope.roving.is_some_and(|roving| roving.wraps())
        });
        let forward = step == ExpandStep::Next;
        let target = {
            let Some(kernel) = self.mount.virtual_lists.get(&origin) else {
                return;
            };
            let count = kernel.item_count();
            if count == 0 {
                return;
            }
            let Some(current) = kernel.active_index() else {
                return;
            };
            let mut candidate = current;
            let mut found = None;
            for _ in 0..count {
                if forward {
                    if candidate + 1 < count {
                        candidate += 1;
                    } else if wrap {
                        candidate = 0;
                    } else {
                        break;
                    }
                } else if candidate > 0 {
                    candidate -= 1;
                } else if wrap {
                    candidate = count - 1;
                } else {
                    break;
                }
                if kernel.label_at(candidate).is_some() {
                    found = Some(candidate);
                    break;
                }
            }
            match found {
                Some(target) if target != current => target,
                _ => return,
            }
        };
        if let Some(kernel) = self.mount.virtual_lists.get_mut(&origin)
            && kernel.set_active_index(target)
        {
            kernel.reveal_active();
            kernel.request_focus();
        }
    }
}
