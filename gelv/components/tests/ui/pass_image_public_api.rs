// Image 组件公开调用形状（页面只依赖 gelv_components）：信息性/装饰性、fit/radius/width/height、
// on_load/on_error、Into<Element<M>>、作为 HStack 子项与默认值校验。不打开窗口。
use gelv_components::{
    AccessibleName, Element, HStack, Image, ImageFit, ImageSource, SizeRule, tokens,
};

#[derive(Clone)]
enum Msg {
    Loaded,
    Failed,
}

fn main() {
    let source = ImageSource::from_bytes("avatar", 1, vec![0_u8; 8]).expect("合法来源");
    // 信息性头像：new(source, alt) + fit/radius/width/height/on_load/on_error。
    let avatar: Element<Msg> = Image::new(source.clone(), "收件人头像")
        .fit(ImageFit::Cover)
        .radius(tokens::RADIUS_FULL)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .on_load(Msg::Loaded)
        .on_error(Msg::Failed)
        .into();
    assert!(avatar.validate().is_ok());
    // 动态 alt 经 AccessibleName::new 校验；装饰性图像用 decorative(source)。
    let name = AccessibleName::new("动态头像名称").expect("非空名称");
    let row: Element<Msg> = HStack::<Msg>::new()
        .child(Image::<Msg>::new(source.clone(), name).width(SizeRule::hug()))
        .child(
            Image::<Msg>::decorative(source.clone())
                .fit(ImageFit::Contain)
                .radius(tokens::RADIUS_3)
                .height(SizeRule::hug())
                .on_error(Msg::Failed),
        )
        .into();
    assert!(row.validate().is_ok());
    // 默认 Cover + RADIUS_3 + Hug：只给来源与 alt 也合法。
    let defaulted: Element<()> = Image::<()>::new(source, "默认图像").into();
    assert!(defaulted.validate().is_ok());
}
