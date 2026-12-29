//! Box 模型单测的共享夹具与主题测试子模块声明。

use std::path::Path;
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};

#[allow(clippy::wildcard_imports)]
use super::*;
use crate::contract::RenderContext;
use crate::metrics::UiScale;
use crate::theme::Theme;
use crate::tokens;

mod arrange_tests;

mod clip_hit_tests;

mod fill_tests;

mod measure_tests;

/// 近似比较（dp 浮点断言统一走它，避免精确相等）。
fn approx(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-6
}

fn light_theme() -> Theme {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn render_for(theme: &Theme, scale: f32) -> RenderContext<'_> {
    RenderContext::new(
        theme,
        UiScale::new(scale).expect("valid scale"),
        1.25,
        Size::new(1280.0, 800.0),
    )
}

/// 测试用叶内容：等宽的按字换行文本，模拟排版层提供的测量回调。
struct WrapText {
    chars: usize,
    char_width: f64,
    line_height: f64,
    baseline: f64,
    nowrap: bool,
}

impl WrapText {
    fn new(chars: usize) -> Self {
        Self {
            chars,
            char_width: 8.0,
            line_height: 20.0,
            baseline: 15.0,
            nowrap: false,
        }
    }
}

impl LeafMeasure for WrapText {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        let natural = self.chars as f64 * self.char_width;
        let limit = constraints.max_width.min(constraints.available_width);
        let width = if self.nowrap || limit.is_infinite() {
            natural
        } else {
            natural.min(limit)
        };
        let lines = if self.nowrap || width <= 0.0 {
            1.0
        } else {
            (natural / width).ceil().max(1.0)
        };
        MeasureResult {
            size: Size::new(width, lines * self.line_height),
            baseline: self.baseline,
            has_baseline: true,
            intrinsic: IntrinsicSize {
                min_width: self.char_width,
                max_width: natural,
            },
            overflow: Overflow::default(),
        }
    }
}

/// 测试用子项排列钩子：纵向堆叠，子项间按各自 margin 相加（不合并），验证协议可被布局原语消费。
struct ColumnStack;

impl ChildLayout for ColumnStack {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let child_constraints =
            free_child_constraints(Size::new(content.available_width, content.available_height));
        let mut height = 0.0_f64;
        let mut width = 0.0_f64;
        let mut baseline = None;
        for child in children {
            if child.is_out_of_flow() {
                continue;
            }
            let margins = child.margin.resolve(ctx);
            let measured = measure_box(child, child_constraints, ctx);
            width = width.max(margins.left + measured.size.width + margins.right);
            if baseline.is_none() && measured.has_baseline {
                baseline = Some(height + margins.top + measured.baseline);
            }
            height += margins.top + measured.size.height + margins.bottom;
        }
        ChildMeasure {
            size: Size::new(width, height),
            baseline,
            intrinsic: IntrinsicSize {
                min_width: width,
                max_width: width,
            },
            overflow: Overflow::default(),
        }
    }

    fn arrange(
        &self,
        children: &[Box],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let mut out = Vec::new();
        let mut cursor = content_box.origin.y;
        for child in children {
            if child.is_out_of_flow() {
                continue;
            }
            let margins = child.margin.resolve(ctx);
            cursor += margins.top;
            let measured = measure_box(child, free_child_constraints(content_box.size), ctx);
            let border_box = Rect::new(
                content_box.origin.x + margins.left,
                cursor,
                measured.size.width,
                measured.size.height,
            );
            out.push(arrange_box(
                child,
                border_box,
                &measured,
                inherited_clip,
                ctx,
            ));
            cursor += measured.size.height + margins.bottom;
        }
        out
    }
}
