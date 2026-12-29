//! 布局原语单测的共享夹具与主题测试子模块声明。

use std::path::Path;
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};

use super::lowering::lower_element;
#[allow(clippy::wildcard_imports)]
use super::*;
use crate::typography::{ShapeRequest, ShapeResult};

mod adaptive_tests;

mod grid_tests;

mod lowering_tests;

mod split_tests;

mod stack_tests;

/// 近似比较：布局浮点结果统一走它。
fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "期望 {expected}，实际 {actual}（差 {}）",
        (actual - expected).abs()
    );
}

/// 近似比较（f32 比例，容忍 f32 舍入）。
fn approx_f32(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "期望 {expected}，实际 {actual}"
    );
}

/// 读取仓库真实主题（Light）。
fn light_theme() -> Theme {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 固定宽高的测试 Box。
fn fixed_box(width: Token<Length>, height: Token<Length>) -> Box {
    Box::new()
        .width(SizeRule::fixed(width))
        .height(SizeRule::fixed(height))
}

/// 两轴 Fill(1) 的测试 Box。
fn fill_box() -> Box {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
}

/// 带确定性内容度量的测试叶：固定尺寸与内容基线。
struct TestLeaf {
    size: Size,
    baseline: f64,
}

impl LeafMeasure for TestLeaf {
    fn measure(&self, _constraints: Constraints) -> MeasureResult {
        MeasureResult {
            size: self.size,
            baseline: self.baseline,
            has_baseline: true,
            intrinsic: IntrinsicSize {
                min_width: self.size.width,
                max_width: self.size.width,
            },
            overflow: Overflow::default(),
        }
    }
}

/// 用内容度量构造 Hug 宽高的 Box（内容自然尺寸 + 基线）。
fn content_box(size: Size, baseline: f64) -> Box {
    Box::new()
        .width(SizeRule::Hug)
        .height(SizeRule::Hug)
        .content(Arc::new(TestLeaf { size, baseline }))
}

/// 把已校验的元素子树 lowering 并放到给定视口求几何（无文本）。
fn layout_root<M: Clone + 'static>(
    element: &Element<M>,
    theme: &Theme,
    viewport: Size,
) -> LaidOutBox {
    let root = lower_element(element, None).expect("布局子树应能 lowering");
    root.layout(theme, viewport)
}

/// 把已校验的元素子树 lowering（带文本叶工厂）并放到给定视口求几何。
fn layout_root_with_factory<M: Clone + 'static>(
    element: &Element<M>,
    theme: &Theme,
    viewport: Size,
    factory: &TextLeafFactory,
) -> LaidOutBox {
    let root = lower_element(element, Some(factory)).expect("布局子树应能 lowering");
    root.layout(theme, viewport)
}

/// 取元素节点的 SplitNode（crate 内纯模型测试用）。
fn split_node<M: Clone + 'static>(element: &Element<M>) -> &SplitNode<M> {
    element
        .node()
        .as_any()
        .downcast_ref::<SplitNode<M>>()
        .expect("元素应是 SplitNode")
}

/// 取元素节点的 AdaptiveNode（crate 内测试用）。
fn adaptive_node<M: Clone + 'static>(element: &Element<M>) -> &AdaptiveNode<M> {
    element
        .node()
        .as_any()
        .downcast_ref::<AdaptiveNode<M>>()
        .expect("元素应是 AdaptiveNode")
}

/// 不参与布局的破坏性 ChildLayout：若被调用就立即 panic，用来证明未选方案/出流不计入。
struct PanicLayout;

impl ChildLayout for PanicLayout {
    fn measure(
        &self,
        _children: &[Box],
        _content: Constraints,
        _ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        panic!("未选方案/不应参与布局的子项被测量");
    }

    fn arrange(
        &self,
        _children: &[Box],
        _content_box: Rect,
        _inherited_clip: Option<Rect>,
        _ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        panic!("未选方案/不应参与布局的子项被排布");
    }
}

/// 构造一个带显式尺寸但 ChildLayout 会 panic 的 Box。
fn panic_box() -> Box {
    let mut root = Box::new();
    root.width = Some(SizeRule::fixed(tokens::SPACE_4));
    root.height = Some(SizeRule::fixed(tokens::SPACE_4));
    root.layout = Some(Arc::new(PanicLayout));
    root
}
