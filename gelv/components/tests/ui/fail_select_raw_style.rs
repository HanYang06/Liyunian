// 批 4b Select 不接受裸颜色/裸尺寸/裸间距/不存在样式入口或错误参数类型。
use gelv_components::{Select, SelectOption};

fn main() {
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).background("#fff");
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).size(14.0);
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).width(320.0);
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).gap(8.0);
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).on_click(());
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).open("yes");
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).disabled(1);
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).required("yes");
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).on_change(1_u8);
    let _ = Select::<u8, ()>::new("频率", None, [SelectOption::new(1_u8, "每天")]).placeholder(123);
    let _ = SelectOption::new(1_u8, "每天").background("#fff");
    let _ = SelectOption::new(1_u8, "每天").disabled("yes");
    let _ = SelectOption::new(1_u8, "每天").selected(true);
    let _ = SelectOption::new(1_u8, "每天").label("x");
}
