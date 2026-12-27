//! ImageView 公开低层图像原语的调用形状（contract §5.1 Image 的一对一转发目标）：信息性/装饰性构造、
//! fit/radius/width/height 闭集控件、on_load/on_error 消息、Into<Element<M>>、作为 HStack/Grid 子项与
//! Element::validate。不打开窗口、不解码；只验证公开 API 的调用形状与类型封口。

use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Size;
use gelv_ui::image::{ImageFit, ImageSource, ImageView};
use gelv_ui::{AccessibleName, Element, Grid, GridTrack, HStack, SizeRule, tokens};

#[derive(Clone)]
enum Msg {
    Loaded,
    Failed,
}

fn main() {
    let source = ImageSource::from_bytes("sample", 1, vec![0_u8; 8])
        .expect("合法来源")
        .with_logical_size(Size::new(32.0, 20.0))
        .expect("合法逻辑尺寸");
    // 信息性图像：new(source, alt) 经 AccessibleName 校验；默认 Cover + RADIUS_3 + Hug。
    let informative: Element<Msg> = ImageView::new(source.clone(), "红色示例").into();
    assert!(informative.validate().is_ok());
    // 动态 alt：先用 AccessibleName::new 拿可读错误。
    let name = AccessibleName::new("动态名称").expect("非空名称");
    let dynamic: Element<Msg> = ImageView::new(source.clone(), name)
        .fit(ImageFit::Contain)
        .radius(tokens::RADIUS_5)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::hug())
        .on_load(Msg::Loaded)
        .on_error(Msg::Failed)
        .into();
    assert!(dynamic.validate().is_ok());
    // 装饰性图像：decorative(source)；Fill 宽 + Fixed 高；作为布局容器子项。
    let decorative = ImageView::<Msg>::decorative(source.clone())
        .fit(ImageFit::Original)
        .radius(tokens::RADIUS_FULL)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .on_load(Msg::Loaded);
    let row: Element<Msg> = HStack::new()
        .child(ImageView::<Msg>::new(source.clone(), "行内图像"))
        .child(decorative)
        .into();
    assert!(row.validate().is_ok());
    let grid: Element<Msg> = Grid::new()
        .columns([GridTrack::auto(), GridTrack::fixed(tokens::SPACE_10)])
        .child(ImageView::<Msg>::decorative(source).on_error(Msg::Failed))
        .into();
    assert!(grid.validate().is_ok());
}
