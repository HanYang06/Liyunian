//! 布局 lowering：把已校验的 Element 子树降为可测量的 Box，含 LowerHook 扩展点与文本叶工厂。

use super::adaptive::AdaptiveLayout;
use super::frame::{FrameLayout, FrameNode};
use super::grid::{GridLayout, GridNode, SpacerNode};
use super::split::SplitLayout;
use super::stack::{StackLayout, StackNode};
use super::{
    AdaptiveNode, Arc, Axis, Box, Element, FillWeight, FontCatalog, LeafMeasure, MeasureShaper,
    SizeRule, SpacerFill, SplitNode, Text, TextMeasure, Theme, UiError,
};

/// 文本 lowering 接点：运行时把拥有的 `Text` 转成 `LeafMeasure`。
///
/// 工厂必须纯函数：同一 `Text` 返回具备同一测量行为的叶测量器；它只在 lowering 时调用一次。未提供工厂时，
/// 含 `Text` 的 lowering 返回可读错误而不猜尺寸。排版集成已合入后，运行时可直接用
/// [`typography_text_factory`] 把公开 `typography::TextMeasure` 适配成该工厂。
pub(crate) type TextLeafFactory =
    Arc<dyn Fn(Text) -> Result<Arc<dyn LeafMeasure>, UiError> + Send + Sync>;

/// 用公开的 `typography::TextMeasure`（实现 `LeafMeasure`）构造 lowering 文本工厂。
///
/// 运行时持有字体目录、主题与可共享测量 Shaper（窗口会话里记录的真实塑形快照或测试 mock）；每个 `Text`
/// 节点 lowering 时新建 `TextMeasure`。主题/缩放/字体变化时运行时重建快照与工厂。
pub(crate) fn typography_text_factory(
    catalog: Arc<FontCatalog>,
    theme: Theme,
    shaper: Arc<dyn MeasureShaper>,
) -> TextLeafFactory {
    Arc::new(move |text: Text| {
        Ok(Arc::new(TextMeasure::new(
            text,
            Arc::clone(&catalog),
            theme.clone(),
            Arc::clone(&shaper),
        )) as Arc<dyn LeafMeasure>)
    })
}

/// 把一个已校验的 `Element<M>` 子树 lowering 成可测量的 [`Box`]（根为布局/内容 Box）。
///
/// - `Box` 原样克隆；`Text` 经 `text_leaf` 工厂得到 `LeafMeasure`，Box 宽高 Hug；
/// - 嵌套布局节点递归 lowering；`Spacer` 按父布局轴得到 Fill 规则；
/// - `Adaptive` 的三个方案都降成子 Box，由 `AdaptiveLayout` 在 measure/arrange 中只调用选中方案；
/// - 未知节点类别（后续交互/滚动/浮层等）返回可读错误，由运行时在这些原语落地后扩展分派。
///
/// # Errors
///
/// 先调用 `element.validate()`：静态诊断（含布局的静态诊断）以 `UiError` 返回；缺失 `TextLeafFactory`
/// 的 `Text` 节点或尚不支持的节点类别也返回 `UiError`。
/// lowering 的扩展点：运行时通过它把交互/包装节点（`Pressable`/`FocusScope`/语义包装等）降为 Box。
///
/// `lower` 在 Box/Text/布局原语分支都未命中、即将报「未知节点类别」之前被调用：返回 `Some(Box)`
/// 表示该节点已被扩展降为 Box（hook 内部可用 `lower_element_with_hook` 递归降低其内容元素、
/// 并传入同一个 hook 以处理嵌套交互节点）；返回 `None` 则继续原有的未知类别错误。`lower_element`
/// 使用恒返回 `None` 的 [`NoLowerHook`]，公开 API、布局语义与诊断不变。
pub(crate) trait LowerHook<M: Clone + 'static> {
    /// 尝试降低一个未被 Box/Text/布局原语分支处理的元素；`Ok(None)` 交回默认错误。
    ///
    /// `box_path` 是该元素对应的 lowered Box 子项索引路径（内容根与交互节点占用同一槽位）；
    /// `access` 是元素身份路径（布局子项 `Child(i)`、交互节点内容下降 `Content`），用于运行时按身份
    /// 登记目标/作用域并把命中结果映射回元素。
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<Box>, UiError>;

    /// 布局原语节点进入 lowering 时的通知（`Adaptive` 的方案选择、`SplitPane` 的分隔条与窗格
    /// 几何都需要运行时在布局后按同一 lowered 路径找回节点）；默认实现忽略。
    fn layout_node(
        &mut self,
        _element: &Element<M>,
        _box_path: &[usize],
        _access: &[LowerStep],
        _kind: LayoutNodeKind,
    ) {
    }
}

/// 元素身份路径的一步：布局子项按声明序号下降，或进入交互节点的内容子树（`Pressable`/`FocusScope`）。
/// `SemanticWrapper` 透明（不产生步骤）；运行时用它推导稳定的 `FocusId`/`PointerTargetId`/`ScopeId`
/// 与缓存键。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum LowerStep {
    /// 布局/元素子项序号（与 `ElementNode::children()` 顺序一致）。
    Child(usize),
    /// 进入交互节点求值后的内容子树。
    Content,
    /// 虚拟列表实现项的稳定段（`/@<id>`；数字 id 在滚动回收与重建之间保持不变）。
    ItemId(usize),
}

/// 需要通知运行时的布局原语类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutNodeKind {
    /// `Adaptive`：运行时在布局后按内容宽度确定选中方案，只激活选中方案里的目标。
    Adaptive,
    /// `SplitPane`：运行时在布局后取两窗格/分隔条几何并登记分隔条目标。
    Split,
}

// 默认 lowering 入口 lower_element 目前只被单测调用；运行时统一经 lower_element_with_hook /
// lower_element_at 注入 hook，因此这里保留该默认路径并允许非单测构建下未使用。
#[allow(dead_code)]
pub(super) struct NoLowerHook;

impl<M: Clone + 'static> LowerHook<M> for NoLowerHook {
    fn lower(
        &mut self,
        _element: &Element<M>,
        _box_path: &[usize],
        _access: &[LowerStep],
    ) -> Result<Option<Box>, UiError> {
        Ok(None)
    }
}

/// 带扩展 hook 的 lowering 入口：[`lower_element`] 的通用形式。
///
/// 先做 `element.validate()`（静态诊断以 `UiError` 返回），再与 `lower_element` 相同的递归；
/// 布局原语子元素（HStack/VStack/Grid/Adaptive 各方案/SplitPane 两窗格）都会用同一个 hook
/// 递归降低，因此交互节点可嵌套在任意布局容器里。
///
/// # Errors
///
/// 静态诊断、缺 `TextLeafFactory` 的 `Text`、hook 返回的错误或未接管的未知节点类别时返回 `UiError`。
pub(crate) fn lower_element_with_hook<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
    hook: &mut dyn LowerHook<M>,
) -> Result<Box, UiError> {
    lower_element_at(element, text_leaf, &[], &[], hook)
}

/// 在给定 lowered Box 槽位与元素身份路径上 lowering 一棵子树（交互节点 hook 降低内容子树时复用同一槽位）。
///
/// # Errors
///
/// 同 [`lower_element_with_hook`]。
pub(crate) fn lower_element_at<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
    box_path: &[usize],
    access: &[LowerStep],
    hook: &mut dyn LowerHook<M>,
) -> Result<Box, UiError> {
    element.validate()?;
    let mut box_path = box_path.to_vec();
    let mut access = access.to_vec();
    lower_inner(
        element,
        text_leaf,
        SpacerFill::Both,
        hook,
        &mut box_path,
        &mut access,
    )
}

/// 默认 lowering 入口（等价于 `lower_element_with_hook` + 恒 `None` 的 [`NoLowerHook`]）。
///
/// 当前只被布局单测使用；运行时统一经 `lower_element_with_hook`/`lower_element_at` 注入 hook，
/// 这里保留默认路径作为 crate 内便捷入口。
#[allow(dead_code)]
pub(crate) fn lower_element<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
) -> Result<Box, UiError> {
    let mut hook = NoLowerHook;
    lower_element_with_hook(element, text_leaf, &mut hook)
}

/// 递归 lowering 实现；`spacer_fill` 只影响 Spacer 的轴向与 Adaptive 方案（方案可能是 Spacer）。
#[allow(clippy::too_many_lines)]
pub(super) fn lower_inner<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
    spacer_fill: SpacerFill,
    hook: &mut dyn LowerHook<M>,
    box_path: &mut Vec<usize>,
    access: &mut Vec<LowerStep>,
) -> Result<Box, UiError> {
    if let Some(root) = element.as_box() {
        return Ok(root.clone());
    }
    if let Some(text) = element.as_text() {
        let Some(factory) = text_leaf else {
            return Err(UiError::new(
                "Text 节点需要 TextLeafFactory 提供 LeafMeasure（排版集成接点：typography::TextMeasure）",
            ));
        };
        let leaf = factory(text.clone())?;
        let mut root = Box::new();
        root.width = Some(SizeRule::Hug);
        root.height = Some(SizeRule::Hug);
        root.content = Some(leaf);
        return Ok(root);
    }
    let any = element.node().as_any();
    if let Some(node) = any.downcast_ref::<StackNode<M>>() {
        let child_fill = match node.axis {
            Axis::Horizontal => SpacerFill::Horizontal,
            Axis::Vertical => SpacerFill::Vertical,
        };
        let mut boxes = Vec::with_capacity(node.children.len());
        for (index, child) in node.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(child, text_leaf, child_fill, hook, box_path, access);
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(StackLayout {
            axis: node.axis,
            gap: node.gap,
            justify: node.justify,
            align: node.align,
        }));
        root.children = boxes;
        return Ok(root);
    }
    if let Some(node) = any.downcast_ref::<GridNode<M>>() {
        let mut boxes = Vec::with_capacity(node.children.len());
        for (index, child) in node.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(
                child,
                text_leaf,
                SpacerFill::Horizontal,
                hook,
                box_path,
                access,
            );
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(GridLayout {
            columns: node.columns.clone(),
            column_gap: node.column_gap,
            row_gap: node.row_gap,
        }));
        root.children = boxes;
        return Ok(root);
    }
    if any.downcast_ref::<SpacerNode>().is_some() {
        let mut root = Box::new();
        let (width, height) = match spacer_fill {
            SpacerFill::Both => (
                SizeRule::fill(FillWeight::ONE),
                SizeRule::fill(FillWeight::ONE),
            ),
            SpacerFill::Horizontal => (SizeRule::fill(FillWeight::ONE), SizeRule::Hug),
            SpacerFill::Vertical => (SizeRule::Hug, SizeRule::fill(FillWeight::ONE)),
        };
        root.width = Some(width);
        root.height = Some(height);
        return Ok(root);
    }
    if let Some(node) = any.downcast_ref::<AdaptiveNode<M>>() {
        hook.layout_node(element, box_path, access, LayoutNodeKind::Adaptive);
        let mut plan_children: [Option<usize>; 3] = [None; 3];
        let mut boxes = Vec::with_capacity(node.plans.len());
        let mut position = 0_usize;
        for (class_index, present) in node.plan_present.iter().enumerate() {
            if *present {
                plan_children[class_index] = Some(position);
                // 方案位置 = 该方案在 `children()`（全部已设方案按 Compact/Medium/Expanded 顺序）
                // 里的声明序号 = lowered Box 子项索引；未选方案不参与布局与命中，但 lowering 仍降为纯 Box。
                box_path.push(position);
                access.push(LowerStep::Child(position));
                let lowered = lower_inner(
                    &node.plans[position],
                    text_leaf,
                    spacer_fill,
                    hook,
                    box_path,
                    access,
                );
                box_path.pop();
                access.pop();
                boxes.push(lowered?);
                position += 1;
            }
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(AdaptiveLayout { plan_children }));
        root.children = boxes;
        return Ok(root);
    }
    if let Some(node) = any.downcast_ref::<SplitNode<M>>() {
        hook.layout_node(element, box_path, access, LayoutNodeKind::Split);
        let mut boxes = Vec::with_capacity(node.children.len());
        for (index, child) in node.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(child, text_leaf, SpacerFill::Both, hook, box_path, access);
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(SplitLayout {
            direction: node.direction,
            state: node.state.clone(),
            min_first: node.min_first,
            min_second: node.min_second,
        }));
        root.children = boxes;
        return Ok(root);
    }
    // 运行时扩展 hook：在未知类别错误之前给交互/包装节点一次降低机会（wrap/focus_scope/pressable）。
    if let Some(block) = hook.lower(element, box_path, access)? {
        return Ok(block);
    }
    // 低层图标元素：先降为图标槽尺寸的空白盒（尺寸由 size.icon.* 决定），保证含图标的组件树可挂载。
    // 真实图标绘制（adapter::icon::paint_icon/icon_element）与 Image 语义待运行时绘制/语义接线任务接入。
    if let Some(glyph) = crate::icons::icon_glyph_of(element) {
        let side = glyph.glyph_size().token();
        return Ok(Box::new()
            .width(SizeRule::fixed(side))
            .height(SizeRule::fixed(side)));
    }
    if let Some(node) = any.downcast_ref::<FrameNode<M>>() {
        let frame = &node.frame;
        let child_fill = match frame.axis {
            Axis::Horizontal => SpacerFill::Horizontal,
            Axis::Vertical => SpacerFill::Vertical,
        };
        let mut boxes = Vec::with_capacity(frame.children.len());
        for (index, child) in frame.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(child, text_leaf, child_fill, hook, box_path, access);
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new().width(frame.width).height(frame.height);
        if let Some(length) = frame.min_width {
            root = root.min_width(length);
        }
        if let Some(length) = frame.min_height {
            root = root.min_height(length);
        }
        if let Some(space) = frame.padding {
            root = root.padding(space);
        }
        if let Some(color) = frame.background {
            root = root.background(color);
        }
        if let Some((color, width)) = frame.border {
            root = root.border(color, width);
        }
        if let Some(radius) = frame.radius {
            root = root.radius(radius);
        }
        if let Some(elevation) = frame.elevation {
            root = root.elevation(elevation);
        }
        if frame.clip {
            root = root.clip(true);
        }
        if let Some(activity) = frame.activity {
            root = root.activity(activity);
        }
        if frame.padding_x.is_some() || frame.padding_y.is_some() {
            root.layout = Some(Arc::new(FrameLayout {
                axis: frame.axis,
                gap: frame.gap,
                justify: frame.justify,
                align: frame.align,
                pad_x: frame.padding_x,
                pad_y: frame.padding_y,
            }));
        } else {
            root.layout = Some(Arc::new(StackLayout {
                axis: frame.axis,
                gap: frame.gap,
                justify: frame.justify,
                align: frame.align,
            }));
        }
        root.children = boxes;
        return Ok(root);
    }
    Err(UiError::new(format!(
        "布局 lowering 尚不支持元素节点类别：{}",
        element.node().kind()
    )))
}
