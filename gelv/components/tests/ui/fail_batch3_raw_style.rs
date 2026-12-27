// 批 3 组件不接受裸长度/裸尺寸/裸颜色或不存在的事件/样式入口；图标只接 IconName 闭集。
use gelv_components::{ListRow, TabItem, Tabs, Text};

fn main() {
    let _ = ListRow::<()>::new("行").fixed_height(64.0);
    let _ = ListRow::<()>::new("行").background("#fff");
    let _ = ListRow::<()>::new("行").on_click(());
    let _ = Tabs::new(0_u8, [TabItem::new(0_u8, "甲").panel(Text::body("a"))]).width(100.0);
    let _ = Tabs::new(0_u8, [TabItem::new(0_u8, "甲").panel(Text::body("a"))]).padding(8.0);
    let _ = TabItem::<u8, ()>::new(0_u8, "甲").icon("info");
}
