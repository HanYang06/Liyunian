//! Adaptive 原语：按内容宽度选择尺寸类方案的构建器、元素节点与只测量/排布选中方案的 ChildLayout。

use super::{
    ADAPTIVE_MISSING_COMPACT_DIAGNOSTIC, ADAPTIVE_MISSING_EXPANDED_DIAGNOSTIC,
    ADAPTIVE_MISSING_MEDIUM_DIAGNOSTIC, Any, Box, ChildLayout, ChildMeasure, Constraints, Element,
    ElementNode, FillWeight, IntrinsicSize, LaidOutBox, LayoutContext, Rect, Size, SizeClass,
    SizeRule, Theme, arrange_box, content_available, free_child_constraints, measure_box,
    select_size_class, size_class_for, sub_available,
};

/// Adaptive：按内容可用内联宽度在 Compact / Medium / Expanded 三个完整方案间选择，只挂载选中方案。
///
/// 三个方案都必填；缺任一方案是静态校验错误（按 Compact → Medium → Expanded 报告第一条）。
/// 默认宽高为 `SizeRule::fill(FillWeight::ONE)`（填满可用空间）；方案子树共享父层句柄，未选方案不参与
/// 测量、排布、命中与语义绑定。
pub struct Adaptive<M: Clone + 'static> {
    pub(super) plans: Vec<Element<M>>,
    pub(super) plan_present: [bool; 3],
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
}

impl<M: Clone + 'static> Adaptive<M> {
    /// 创建尚无方案的 Adaptive（默认 Fill(1)/Fill(1)）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            plans: Vec::new(),
            plan_present: [false; 3],
            width: SizeRule::fill(FillWeight::ONE),
            height: SizeRule::fill(FillWeight::ONE),
        }
    }

    /// 设置 Compact 方案。
    #[must_use]
    pub fn compact(mut self, plan: impl Into<Element<M>>) -> Self {
        self.set_plan(SizeClass::Compact, plan.into());
        self
    }

    /// 设置 Medium 方案。
    #[must_use]
    pub fn medium(mut self, plan: impl Into<Element<M>>) -> Self {
        self.set_plan(SizeClass::Medium, plan.into());
        self
    }

    /// 设置 Expanded 方案。
    #[must_use]
    pub fn expanded(mut self, plan: impl Into<Element<M>>) -> Self {
        self.set_plan(SizeClass::Expanded, plan.into());
        self
    }

    /// 宽度规则（默认 Fill(1)）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = rule;
        self
    }

    /// 高度规则（默认 Fill(1)）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = rule;
        self
    }

    /// 写入/替换某个尺寸类的方案，并保持逻辑子元素顺序为 Compact、Medium、Expanded。
    fn set_plan(&mut self, class: SizeClass, plan: Element<M>) {
        let index = class.index();
        if self.plan_present[index] {
            let position = self.plan_position(index);
            self.plans[position] = plan;
        } else {
            let position = self.plan_position(index);
            self.plans.insert(position, plan);
            self.plan_present[index] = true;
        }
    }

    /// 某个尺寸类方案在 `plans` 中的位置（前面已存在的方案数）。
    fn plan_position(&self, index: usize) -> usize {
        (0..index).filter(|&i| self.plan_present[i]).count()
    }
}

impl<M: Clone + 'static> Default for Adaptive<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Clone + 'static> From<Adaptive<M>> for Element<M> {
    /// 把 Adaptive 构造成元素节点；三个方案都作为逻辑子元素参与静态校验。
    fn from(adaptive: Adaptive<M>) -> Self {
        Self::from_node(AdaptiveNode {
            plans: adaptive.plans,
            plan_present: adaptive.plan_present,
            width: adaptive.width,
            height: adaptive.height,
        })
    }
}

/// Adaptive 节点（crate 内可见：运行时挂载可按选中尺寸类只绑定对应方案）。
pub(crate) struct AdaptiveNode<M: Clone + 'static> {
    pub(super) plans: Vec<Element<M>>,
    pub(super) plan_present: [bool; 3],
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
}

// AdaptiveNode 的选择辅助函数当前由单测覆盖，运行时经 `select_size_class` 使用同一判定；
// 保留为节点上的 crate 内入口（非单测构建下不产生调用）。
#[allow(dead_code)]
impl<M: Clone + 'static> AdaptiveNode<M> {
    /// 某个尺寸类方案在 `plans` 中的位置（前面已存在的方案数）；方案缺失时为 `None`。
    fn plan_position(&self, class: SizeClass) -> Option<usize> {
        let index = class.index();
        if self.plan_present[index] {
            Some((0..index).filter(|&i| self.plan_present[i]).count())
        } else {
            None
        }
    }

    /// 当前内容可用内联宽度对应的尺寸类（读取主题断点 token）。
    ///
    /// 判定不依赖节点自身数据，但保留实例方法让运行时在节点上直接调用。
    #[allow(clippy::unused_self)]
    pub(crate) fn size_class(&self, theme: &Theme, inline_width: f64) -> SizeClass {
        select_size_class(theme, inline_width)
    }

    /// 选中尺寸类对应的方案（`None` 表示该方案缺失，静态校验应先失败）。
    pub(crate) fn selected_plan(&self, theme: &Theme, inline_width: f64) -> Option<&Element<M>> {
        let class = self.size_class(theme, inline_width);
        self.plan_position(class)
            .map(|position| &self.plans[position])
    }

    /// 某个尺寸类的方案是否已设置。
    pub(crate) fn has_plan(&self, class: SizeClass) -> bool {
        self.plan_present[class.index()]
    }
}

impl<M: Clone + 'static> ElementNode<M> for AdaptiveNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if !self.plan_present[0] {
            Some(ADAPTIVE_MISSING_COMPACT_DIAGNOSTIC.to_owned())
        } else if !self.plan_present[1] {
            Some(ADAPTIVE_MISSING_MEDIUM_DIAGNOSTIC.to_owned())
        } else if !self.plan_present[2] {
            Some(ADAPTIVE_MISSING_EXPANDED_DIAGNOSTIC.to_owned())
        } else {
            None
        }
    }

    fn children(&self) -> &[Element<M>] {
        &self.plans
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "adaptive"
    }
}

/// Adaptive 的 `ChildLayout`：`plan_children[class]` 是该尺寸类方案在子 Box 数组中的索引。
pub(super) struct AdaptiveLayout {
    pub(super) plan_children: [Option<usize>; 3],
}

impl AdaptiveLayout {
    /// 按给定可用内联宽度选出子 Box 索引；方案缺失时为 `None`。
    fn selected_index(&self, ctx: &LayoutContext<'_>, inline_width: f64) -> Option<usize> {
        self.plan_children[size_class_for(ctx, inline_width).index()]
    }
}

impl ChildLayout for AdaptiveLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = content_available(content);
        let Some(index) = self.selected_index(ctx, avail.width) else {
            return ChildMeasure::default();
        };
        let Some(child) = children.get(index) else {
            return ChildMeasure::default();
        };
        let margins = child.margin.resolve(ctx);
        let child_avail = Size::new(
            sub_available(avail.width, margins.left + margins.right),
            sub_available(avail.height, margins.top + margins.bottom),
        );
        let measured = measure_box(child, free_child_constraints(child_avail), ctx);
        let horizontal_margins = margins.left + margins.right;
        ChildMeasure {
            size: Size::new(
                measured.size.width + horizontal_margins,
                measured.size.height + margins.top + margins.bottom,
            ),
            baseline: measured
                .has_baseline
                .then_some(margins.top + measured.baseline),
            intrinsic: IntrinsicSize {
                min_width: horizontal_margins + measured.intrinsic.min_width,
                max_width: horizontal_margins + measured.intrinsic.max_width,
            },
            overflow: measured.overflow,
        }
    }

    fn arrange(
        &self,
        children: &[Box],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let Some(index) = self.selected_index(ctx, content_box.size.width) else {
            return Vec::new();
        };
        let Some(child) = children.get(index) else {
            return Vec::new();
        };
        let margins = child.margin.resolve(ctx);
        let child_avail = Size::new(
            sub_available(content_box.size.width, margins.left + margins.right),
            sub_available(content_box.size.height, margins.top + margins.bottom),
        );
        let measured = measure_box(child, free_child_constraints(child_avail), ctx);
        let border_box = Rect::new(
            content_box.origin.x + margins.left,
            content_box.origin.y + margins.top,
            measured.size.width,
            measured.size.height,
        );
        vec![arrange_box(
            child,
            border_box,
            &measured,
            inherited_clip,
            ctx,
        )]
    }
}
