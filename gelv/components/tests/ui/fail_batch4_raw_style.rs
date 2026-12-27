// 批 4 浮层/反馈组件不接受裸颜色/裸尺寸/裸间距/不存在样式入口或错误参数类型。
use gelv_components::{
    Button, Dialog, Menu, MenuEntry, MenuItem, Popover, Progress, Spinner, Toast, ToastHost,
    ToastHostState, Tooltip,
};

fn main() {
    let _ = Dialog::<()>::new("确认").background("#fff");
    let _ = Dialog::<()>::new("确认").size(320.0);
    let _ = Dialog::<()>::new("确认").width(320.0);
    let _ = Dialog::<()>::new("确认").gap(8.0);
    let _ = Dialog::<()>::new("确认").on_click(());
    let _ = Dialog::<()>::new("确认").show_close_button(1);
    let _ = Dialog::<()>::new("确认").dismiss_on_escape("yes");
    let _ = Tooltip::<()>::new(Button::primary("保存").on_press(()), "提示").background("#fff");
    let _ = Tooltip::<()>::new(Button::primary("保存").on_press(()), "提示").open(true);
    let _ = Popover::<()>::new(Button::primary("触发").on_press(())).background("#fff");
    let _ = Popover::<()>::new(Button::primary("触发").on_press(())).placement("bottom");
    let _ = Popover::<()>::new(Button::primary("触发").on_press(())).content(300.0);
    let _ = Menu::<u8, ()>::new(Button::primary("菜单").on_press(())).gap(8.0);
    let _ = Menu::<u8, ()>::new(Button::primary("菜单").on_press(())).background("#fff");
    let _ = Menu::<u8, ()>::new(Button::primary("菜单").on_press(())).on_select(1_u8);
    let _ = MenuEntry::<u8>::separator().color("#fff");
    let _ = MenuItem::new(1_u8, "复制").disabled("yes");
    let _ = Toast::<()>::info("已保存").background("#fff");
    let _ = Toast::<()>::info("已保存").tone("success");
    let _ = ToastHost::<()>::new(ToastHostState::new()).background("#fff");
    let _ = Spinner::new("加载中").tone("accent");
    let _ = Spinner::new("加载中").size(20.0);
    let _ = Progress::new("进度").value("half");
    let _ = Progress::new("进度").value(50.0_f32);
    let _ = Progress::new("进度").tone("red");
    let _ = Progress::new("进度").size(8.0);
}
