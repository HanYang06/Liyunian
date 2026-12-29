//! 命中矩形与裁剪合并：最终几何上的命中测试。

use super::{LaidOutBox, Point, Rect};

impl LaidOutBox {
    /// 在最终几何上做命中测试：返回最上层（最后绘制）且包含该点的最深层盒子；没有命中返回 `None`。
    ///
    /// 命中与绘制共用同一份矩形：本盒命中矩形是 border box 与祖先有效裁剪的交集；子项若被父盒
    /// clip 裁掉，其命中矩形也已裁到父 padding box；未被裁剪的溢出子项即使在父 border box 之外
    /// 也可以命中（与绘制一致）。margin、阴影与父级圆角都不改变命中范围。
    #[must_use]
    pub fn hit_test(&self, point: Point) -> Option<&LaidOutBox> {
        // 先深入子项：未裁剪父盒的溢出子项可以画在父 border box 之外，命中必须与绘制一致。
        // 子项的 hit_rect 已包含祖先有效裁剪，因此被 clip 裁掉的部分不会命中。
        for child in self.children.iter().rev() {
            if let Some(hit) = child.hit_test(point) {
                return Some(hit);
            }
        }
        if self.geometry.hit_rect.contains(point) {
            Some(self)
        } else {
            None
        }
    }
}

/// 祖先裁剪与本盒 clip 的合并：两个矩形都裁剪时取交集；无重叠时退化为零尺寸矩形。
pub(super) fn combine_clips(ancestor: Option<Rect>, own: Option<Rect>) -> Option<Rect> {
    match (ancestor, own) {
        (Some(ancestor), Some(own)) => Some(
            ancestor
                .intersect(&own)
                .unwrap_or_else(|| Rect::new(ancestor.origin.x, ancestor.origin.y, 0.0, 0.0)),
        ),
        (Some(ancestor), None) => Some(ancestor),
        (None, Some(own)) => Some(own),
        (None, None) => None,
    }
}

/// 排布后的命中矩形：border box 与祖先有效裁剪的交集（不含本盒自己的 clip 与圆角）。
pub(super) fn hit_rect_for(border_box: Rect, inherited_clip: Option<Rect>) -> Rect {
    match inherited_clip {
        Some(clip) => clip
            .intersect(&border_box)
            .unwrap_or_else(|| Rect::new(border_box.origin.x, border_box.origin.y, 0.0, 0.0)),
        None => border_box,
    }
}
