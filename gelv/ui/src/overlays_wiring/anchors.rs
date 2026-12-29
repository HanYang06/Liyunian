//! 锚点观测布局、基础浮层键遍历与占位 Box。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};

use crate::box_model::{
    self, Box as GelvBox, ChildLayout, ChildMeasure, Constraints, IntrinsicSize, LaidOutBox,
    Overflow, SizeRule,
};
use crate::contract::LayoutContext;
use crate::element::Element;
use crate::geometry::{Rect, Size};
use crate::overlays::{ModalNode, OverlayKey, PopupNode, ToastHostNode, TooltipNode};

/// 最近祖先浮层键：声明键按路径分层（`root/0/0` 的祖先键依次是 `root/0`、`root`）；返回集合中最长的
/// 真前缀键（嵌套在父浮层内容子树里的子浮层据此继承父链层级与关闭连带）。
pub(super) fn nearest_ancestor_key(
    key: &OverlayKey,
    all: &BTreeSet<OverlayKey>,
) -> Option<OverlayKey> {
    let mut path = key.as_str();
    while let Some(position) = path.rfind('/') {
        path = &path[..position];
        if path.is_empty() {
            break;
        }
        let candidate = OverlayKey::new(path);
        if all.contains(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// 基础布局 lowering 中会遇到的浮层声明键（与 `collect_overlay_declarations` 同一路径规则，但跳过浮层内容
/// 子树：Popup/Tooltip 只走触发者，Modal/ToastHost 不进入内容）。顺序即基础 lowering 遇到浮层节点的顺序。
///
/// 限制：`Adaptive` 只 lowering 选中方案，未选中方案里的浮层声明会让键队列与 lowering 相遇顺序错位；
/// 浮层应放在 Adaptive 方案之外（页面级浮层）或各方案同构位置。
#[must_use]
pub(crate) fn base_overlay_keys<M: Clone + 'static>(root: &Element<M>) -> VecDeque<OverlayKey> {
    let mut out = VecDeque::new();
    base_overlay_keys_walk(root, "root", &mut out);
    out
}

/// 递归收集基础 lowering 顺序的浮层键（见 [`base_overlay_keys`]）。
fn base_overlay_keys_walk<M: Clone + 'static>(
    element: &Element<M>,
    path: &str,
    out: &mut VecDeque<OverlayKey>,
) {
    let any = element.node().as_any();
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        out.push_back(OverlayKey::new(path));
        base_overlay_keys_walk(node.trigger(), &format!("{path}/0"), out);
        return;
    }
    if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
        out.push_back(OverlayKey::new(path));
        base_overlay_keys_walk(node.trigger(), &format!("{path}/0"), out);
        return;
    }
    if any.downcast_ref::<ModalNode<M>>().is_some()
        || any.downcast_ref::<ToastHostNode<M>>().is_some()
    {
        out.push_back(OverlayKey::new(path));
        return;
    }
    for (index, child) in element.node().children().iter().enumerate() {
        base_overlay_keys_walk(child, &format!("{path}/{index}"), out);
    }
}

/// 触发者锚点观测布局：单子项透明包装，把子项最终 border box（窗口坐标 dp）写入共享槽。
///
/// 不改变测量/排布结果（measure/arrange 与默认显式单子项布局等价），只在 arrange 时记录子项几何；重复布局
/// 以最后一次为准。ChildLayout 要求 Send+Sync，记录槽用 Arc<Mutex<Option<Rect>>>。
struct AnchorProbe {
    anchor: Arc<Mutex<Option<Rect>>>,
}

impl ChildLayout for AnchorProbe {
    fn measure(
        &self,
        children: &[GelvBox],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let Some(child) = children.first() else {
            return ChildMeasure {
                size: Size::default(),
                baseline: None,
                intrinsic: IntrinsicSize::default(),
                overflow: Overflow::default(),
            };
        };
        let constraints = Constraints {
            min_width: 0.0,
            max_width: content.available_width,
            min_height: 0.0,
            max_height: content.available_height,
            available_width: content.available_width,
            available_height: content.available_height,
        };
        let measured = box_model::measure_box(child, constraints, ctx);
        ChildMeasure {
            size: Size::new(measured.size.width, measured.size.height),
            baseline: measured.has_baseline.then_some(measured.baseline),
            intrinsic: measured.intrinsic,
            overflow: measured.overflow,
        }
    }

    fn arrange(
        &self,
        children: &[GelvBox],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let Some(child) = children.first() else {
            return Vec::new();
        };
        let constraints = Constraints {
            min_width: 0.0,
            max_width: content_box.size.width,
            min_height: 0.0,
            max_height: content_box.size.height,
            available_width: content_box.size.width,
            available_height: content_box.size.height,
        };
        let measured = box_model::measure_box(child, constraints, ctx);
        let child_rect = Rect::new(
            content_box.origin.x,
            content_box.origin.y,
            measured.size.width,
            measured.size.height,
        );
        let laid = box_model::arrange_box(child, child_rect, &measured, inherited_clip, ctx);
        if let Ok(mut guard) = self.anchor.lock() {
            *guard = Some(laid.geometry.border_box);
        }
        vec![laid]
    }
}

/// 把触发者 Box 用 [`AnchorProbe`] 包住并登记观测槽（键 → 锚点）：尺寸规则沿用子项，布局等价于子项本身。
pub(crate) fn wrap_overlay_anchor(
    key: Option<OverlayKey>,
    child: GelvBox,
    anchors: &mut BTreeMap<OverlayKey, Arc<Mutex<Option<Rect>>>>,
) -> GelvBox {
    let Some(key) = key else {
        return child;
    };
    let anchor: Arc<Mutex<Option<Rect>>> = Arc::new(Mutex::new(None));
    anchors.insert(key, Arc::clone(&anchor));
    let mut marker = GelvBox::new();
    marker.width = child.width;
    marker.height = child.height;
    marker.layout = Some(Arc::new(AnchorProbe { anchor }));
    marker.children = vec![child];
    marker
}

/// 从观测槽收集已记录的锚点（键 → 窗口坐标矩形 dp；仅在布局完成后读取有效）。
#[must_use]
pub(crate) fn collect_overlay_anchors(
    probes: &BTreeMap<OverlayKey, Arc<Mutex<Option<Rect>>>>,
) -> BTreeMap<OverlayKey, Rect> {
    probes
        .iter()
        .filter_map(|(key, probe)| {
            probe
                .lock()
                .ok()
                .and_then(|guard| *guard)
                .map(|rect| (key.clone(), rect))
        })
        .collect()
}

/// Modal/ToastHost 在基础布局里的占位 Box：零尺寸、出流（不占据流内空间、不参与内容尺寸/基线）。
/// 浮层内容由窗口级浮层宿主层单独测量/绘制，不参与基础布局。
#[must_use]
pub(crate) fn overlay_placeholder_box() -> GelvBox {
    GelvBox::new()
        .width(SizeRule::fixed(crate::tokens::SPACE_0))
        .height(SizeRule::fixed(crate::tokens::SPACE_0))
        .out_of_flow(crate::tokens::SPACE_0, crate::tokens::SPACE_0)
}
