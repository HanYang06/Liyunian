// 只用公开 IconGlyph（低层图标元素）的调用形状必须能编译并运行（M5 Icon/Button 槽的展开目标）。
use gelv_ui::icons::{IconGlyph, icon_geometry};
use gelv_ui::{Element, Icon, IconSize, TextTone};

#[derive(Clone)]
enum Msg {
    Noop,
}

fn main() {
    let decorative: Element<Msg> = IconGlyph::new(Icon::Check)
        .size(IconSize::Sm)
        .tone(TextTone::Primary)
        .decorative(true)
        .into();
    assert!(decorative.validate().is_ok());
    let informational: Element<Msg> = IconGlyph::new(Icon::Warning)
        .size(IconSize::Lg)
        .tone(TextTone::Danger)
        .accessible_name("警告")
        .into();
    assert!(informational.validate().is_ok());
    assert_eq!(icon_geometry(Icon::Check).icon, Icon::Check);
    // 声明为信息性但未给名称：静态校验必须失败（信息图标必须有名称）。
    let missing: Element<()> = IconGlyph::new(Icon::Info).decorative(false).into();
    assert!(missing.validate().is_err());
    let _ = Msg::Noop;
}
