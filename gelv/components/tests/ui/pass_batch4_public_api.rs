// 批 4 公开组件调用形状（页面只依赖 gelv_components）：浮层与反馈 + 样例三删除确认框。
use gelv_components::{
    Button, ControlSize, CrossAxis, Dialog, DialogSize, DismissReason, Element, HStack, Icon,
    Menu, MenuEntry, MenuItem, OverlayAlign, OverlayPlacement, OverlaySide, Popover, Progress,
    Spinner, StatusTone, Surface, Text, Toast, ToastHost, ToastHostState, ToastEndReason, ToastId,
    Tooltip, VStack, tokens,
};

#[derive(Clone)]
enum Msg {
    RequestDelete,
    CancelDelete,
    ConfirmDelete,
    DismissDelete(DismissReason),
    OpenPopover(bool),
    DismissPopover(DismissReason),
    MenuSelect(u8),
    MenuOpen(bool),
    MenuDismiss(DismissReason),
    ToastRemoved(ToastId, ToastEndReason),
    Undo,
}

fn main() {
    let confirm_open = true;
    let deleting = false;
    let dialog: Element<Msg> = Dialog::new("删除这封邮件？")
        .open(confirm_open)
        .size(DialogSize::Sm)
        .dismiss_on_outside_press(false)
        .body(Text::body("删除后无法恢复。"))
        .actions([
            Button::secondary("取消").on_press(Msg::CancelDelete),
            Button::danger("删除")
                .loading(deleting)
                .disabled(deleting)
                .on_press(Msg::ConfirmDelete),
        ])
        .on_dismiss(Msg::DismissDelete)
        .into();
    assert!(dialog.validate().is_ok());
    let toasts = ToastHostState::<Msg>::new();
    toasts.push(
        Toast::success("已保存")
            .action("撤销", Msg::Undo)
            .dismissible(true),
    );
    let menu = Menu::<u8, Msg>::new(Button::secondary("操作").on_press(Msg::MenuOpen(true)))
        .open(false)
        .items([
            MenuEntry::item(
                MenuItem::new(1_u8, "重命名")
                    .icon(Icon::Check)
                    .shortcut("F2"),
            ),
            MenuEntry::separator(),
            MenuEntry::from(MenuItem::new(2_u8, "删除").disabled(true)),
        ])
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::End,
        ))
        .on_select(Msg::MenuSelect)
        .on_open_change(Msg::MenuOpen)
        .on_dismiss(Msg::MenuDismiss);
    let popover = Popover::new(Button::secondary("筛选").on_press(Msg::OpenPopover(true)))
        .open(false)
        .content(
            Surface::flat()
                .padding(tokens::SPACE_3)
                .child(Text::body("按发件人筛选")),
        )
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(false)
        .on_open_change(Msg::OpenPopover)
        .on_dismiss(Msg::DismissPopover);
    let tooltip = Tooltip::new(
        Button::primary("保存").on_press(Msg::RequestDelete),
        "保存草稿",
    );
    let view: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_3)
        .child(
            HStack::new()
                .gap(tokens::SPACE_2)
                .align(CrossAxis::Center)
                .child(tooltip)
                .child(popover)
                .child(menu),
        )
        .child(dialog)
        .child(ToastHost::new(toasts.clone()).on_remove(Msg::ToastRemoved))
        .child(Spinner::new("加载中").size(ControlSize::Sm).tone(StatusTone::Accent))
        .child(
            Progress::new("上传进度")
                .value(0.5)
                .label("正在上传")
                .size(ControlSize::Md)
                .tone(StatusTone::Success),
        )
        .into();
    assert!(view.validate().is_ok());
}
