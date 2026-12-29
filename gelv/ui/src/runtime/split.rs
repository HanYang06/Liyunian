//! SplitPane 分隔线命中、拖拽、键盘与状态更新。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 查找活动分隔条目标对应的运行记录。
    fn split_for_target(&self, target: &PointerTargetId) -> Option<SplitRuntime> {
        let scene = self.scene.as_ref()?;
        scene
            .splits
            .iter()
            .find(|split| {
                self.mount
                    .targets
                    .get(&split.target_key)
                    .is_some_and(|entry| entry.active && &entry.pointer_id == target)
            })
            .cloned()
    }

    /// 分隔条按下（或双击复位）：记录抓取偏移；同一分隔条在双击间隔/距离内再次按下 → `apply_reset`
    /// 并发送一次 `on_reset`。
    pub(super) fn press_split_divider(
        &mut self,
        target: &PointerTargetId,
        position: Point,
        now: Duration,
    ) -> bool {
        let Some(split) = self.split_for_target(target) else {
            return false;
        };
        let double_click =
            self.mount
                .last_divider_press
                .as_ref()
                .is_some_and(|(key, last, last_position)| {
                    key == &split.key
                        && now.saturating_sub(*last) <= DOUBLE_CLICK_INTERVAL
                        && distance_squared(*last_position, position)
                            <= DOUBLE_CLICK_DISTANCE * DOUBLE_CLICK_DISTANCE
                });
        if double_click {
            self.mount.last_divider_press = None;
            self.mount.split_drag = None;
            let Some(update) = self.with_split_in(split.tree.as_ref(), &split.access, |node| {
                node.apply_reset(&split.geometry)
            }) else {
                return false;
            };
            if let Some(message) = update.reset_message {
                self.sender.send(message);
            }
            return true;
        }
        self.mount.last_divider_press = Some((split.key.clone(), now, position));
        let grab_offset = inline_coord(split.geometry.direction, position)
            - divider_inline_start(split.geometry.direction, split.geometry.divider);
        self.mount.split_drag = Some(SplitDrag {
            split_key: split.key.clone(),
            pointer_id: target.clone(),
            access: split.access.clone(),
            grab_offset,
            tree: split.tree.clone(),
        });
        false
    }

    /// 是否正在拖拽该指针目标。
    pub(super) fn is_split_drag(&self, target: &PointerTargetId) -> bool {
        self.mount
            .split_drag
            .as_ref()
            .is_some_and(|drag| &drag.pointer_id == target)
    }

    /// 拖拽超过阈值开始：若按下阶段未记录（例如脚本直接拖拽）则按起点补算抓取偏移。
    pub(super) fn begin_split_drag(&mut self, target: &PointerTargetId, origin: Point) -> bool {
        if self.is_split_drag(target) {
            return true;
        }
        let Some(split) = self.split_for_target(target) else {
            return false;
        };
        let grab_offset = inline_coord(split.geometry.direction, origin)
            - divider_inline_start(split.geometry.direction, split.geometry.divider);
        self.mount.split_drag = Some(SplitDrag {
            split_key: split.key.clone(),
            pointer_id: target.clone(),
            access: split.access.clone(),
            grab_offset,
            tree: split.tree.clone(),
        });
        true
    }

    /// 释放/取消时结束拖拽记录（捕获由 `PointerModel` 释放）。
    pub(super) fn clear_split_drag(&mut self, target: &PointerTargetId) {
        if self.is_split_drag(target) {
            self.mount.split_drag = None;
        }
    }

    /// 拖拽移动/结束：用最后布局几何调用 `SplitNode::apply_drag`，实际变化时把 `on_resize` 记入
    /// 本帧待入队表（每帧每个分隔条至多一条）。
    pub(super) fn apply_split_drag(&mut self, target: &PointerTargetId, position: Point) -> bool {
        let Some(drag) = self
            .mount
            .split_drag
            .as_ref()
            .filter(|drag| &drag.pointer_id == target)
            .cloned()
        else {
            return false;
        };
        let Some(split) = self
            .scene
            .as_ref()
            .and_then(|scene| {
                scene
                    .splits
                    .iter()
                    .find(|split| split.key == drag.split_key)
            })
            .cloned()
        else {
            return false;
        };
        let pointer_inline = inline_coord(split.geometry.direction, position);
        let Some(update) = self.with_split_in(drag.tree.as_ref(), &drag.access, |node| {
            node.apply_drag(&split.geometry, pointer_inline, drag.grab_offset)
        }) else {
            return false;
        };
        if update.changed {
            if let Some(message) = update.resize_message {
                self.pending_resize.insert(drag.split_key.clone(), message);
            }
            true
        } else {
            false
        }
    }

    /// 焦点在分隔条上时的本地键（`FocusRole::Other` 不绑定激活键，方向键/Home/End 由运行时映射）。
    pub(super) fn handle_split_key(&mut self, event: KeyEvent) -> bool {
        if event.modifiers.primary() || event.modifiers.alt() {
            return false;
        }
        let Some(focused) = self.focus.focused().cloned() else {
            return false;
        };
        let Some(split_key) = self
            .mount
            .targets
            .values()
            .find(|entry| {
                entry.active && entry.kind == TargetKind::SplitDivider && entry.focus_id == focused
            })
            .and_then(|entry| entry.split_key.clone())
        else {
            return false;
        };
        let Some(split) = self
            .scene
            .as_ref()
            .and_then(|scene| scene.splits.iter().find(|split| split.key == split_key))
            .cloned()
        else {
            return false;
        };
        let key = match (split.geometry.direction, event.key) {
            (SplitDirection::Horizontal, Key::ArrowLeft)
            | (SplitDirection::Vertical, Key::ArrowUp) => SplitKey::Decrease,
            (SplitDirection::Horizontal, Key::ArrowRight)
            | (SplitDirection::Vertical, Key::ArrowDown) => SplitKey::Increase,
            (_, Key::Home) => SplitKey::Home,
            (_, Key::End) => SplitKey::End,
            _ => return false,
        };
        let Some(update) = self.with_split_in(split.tree.as_ref(), &split.access, |node| {
            node.apply_key(&split.geometry, key)
        }) else {
            return false;
        };
        if let Some(message) = update.resize_message {
            self.sender.send(message);
        }
        update.changed
    }
}
