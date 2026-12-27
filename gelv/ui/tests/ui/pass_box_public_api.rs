// 只用公开 token 句柄、闭集参数与公开协议值对象的调用形状必须能编译并运行。
use std::sync::Arc;

use gelv_ui::box_model::{
    Constraints, FillWeight, IntrinsicSize, LeafMeasure, Margin, MeasureResult, Overflow,
};
use gelv_ui::geometry::{Point, Size};
use gelv_ui::{Box, SizeRule, Theme, tokens};

// 叶内容测量扩展点（文本等内容由排版层实现；这里只验证公开签名可用）。
struct FixedText;

impl LeafMeasure for FixedText {
    fn measure(&self, _constraints: Constraints) -> MeasureResult {
        MeasureResult {
            size: Size::new(40.0, 20.0),
            baseline: 15.0,
            has_baseline: true,
            intrinsic: IntrinsicSize {
                min_width: 8.0,
                max_width: 40.0,
            },
            overflow: Overflow {
                width: 0.0,
                height: 0.0,
                unbounded_fill: false,
            },
        }
    }
}

fn main() {
    let chip = Box::new()
        .offset(tokens::SPACE_3, tokens::SPACE_3)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(tokens::ACCENT_DEFAULT)
        .radius(tokens::RADIUS_3);
    let card = Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::hug())
        .min_width(tokens::SPACE_8)
        .max_width(tokens::SPACE_10)
        .min_height(tokens::SPACE_5)
        .max_height(tokens::SPACE_10)
        .margin(Margin::new(
            tokens::SPACE_1,
            tokens::SPACE_2,
            tokens::SPACE_1,
            tokens::SPACE_2,
        ))
        .padding(tokens::SPACE_4)
        .background(tokens::BG_SURFACE)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .radius(tokens::RADIUS_5)
        .clip(true)
        .elevation(tokens::ELEVATION_RAISED)
        .child(chip)
        .child(Box::new().width(SizeRule::hug()).height(SizeRule::hug()).content(Arc::new(FixedText)))
        .child(
            Box::new()
                .out_of_flow(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_6))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .margin(Margin::xy(tokens::SPACE_2, tokens::SPACE_0)),
        );
    let overlay = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .radius(tokens::RADIUS_6)
        .elevation(tokens::ELEVATION_OVERLAY);
    let flat = Box::new().elevation(tokens::ELEVATION_FLAT);
    let modal = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .elevation(tokens::ELEVATION_MODAL);
    let _scene = Box::new()
        .background(tokens::BG_CANVAS)
        .child(card)
        .child(overlay)
        .child(flat)
        .child(modal);
}

// 公开测量/布局/命中协议的调用形状（不执行，只做类型检查）。
#[allow(dead_code)]
fn protocol_shape(theme: &Theme, layout: &gelv_ui::box_model::LaidOutBox) {
    let _ = Box::new().measure(
        theme,
        Constraints {
            min_width: 0.0,
            max_width: 320.0,
            min_height: 0.0,
            max_height: 240.0,
            available_width: 320.0,
            available_height: 240.0,
        },
    );
    let _ = Box::new().layout(theme, Size::new(320.0, 240.0));
    let _ = layout.hit_test(Point::new(8.0, 8.0));
}
