//! `component_api_samples` 的 `batch4` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 批 4 消息：浮层关闭协议、菜单选中、Toast 结束与样例按钮。
#[derive(Clone, Debug, PartialEq, Eq)]

enum Batch4Msg {
    Pressed,
    PopoverOpen(bool),
    PopoverDismiss(DismissReason),
    MenuOpen(bool),
    MenuDismiss(DismissReason),
    MenuSelected(u8),
    DialogOpen(bool),
    DismissDelete(DismissReason),
    CancelDelete,
    ConfirmDelete,
    ToastRemoved(ToastId, ToastEndReason),
}

/// 批 4 样例三：删除确认框（Dialog + `DialogSize::Sm` + body + 危险按钮 actions + 关闭协议）。
fn batch4_delete_confirm(confirm_open: bool, deleting: bool) -> Element<Batch4Msg> {
    Dialog::new("删除这封邮件？")
        .open(confirm_open)
        .size(DialogSize::Sm)
        .dismiss_on_outside_press(false)
        .body(Text::body("删除后无法恢复。"))
        .actions([
            Button::secondary("取消").on_press(Batch4Msg::CancelDelete),
            Button::danger("删除")
                .loading(deleting)
                .disabled(deleting)
                .on_press(Batch4Msg::ConfirmDelete),
        ])
        .on_open_change(Batch4Msg::DialogOpen)
        .on_dismiss(Batch4Msg::DismissDelete)
        .into()
}

/// 批 4 组合视图：Tooltip/Popover/Menu/Dialog/ToastHost/Spinner/Progress 各一个实例。
fn batch4_view(toasts: &ToastHostState<Batch4Msg>, layers_open: bool) -> Element<Batch4Msg> {
    let tooltip = Tooltip::new(
        Button::primary("保存").on_press(Batch4Msg::Pressed),
        "保存草稿",
    );
    let popover = Popover::new(Button::secondary("筛选").on_press(Batch4Msg::PopoverOpen(true)))
        .open(layers_open)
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
        .on_open_change(Batch4Msg::PopoverOpen)
        .on_dismiss(Batch4Msg::PopoverDismiss);
    let menu = Menu::<u8, Batch4Msg>::new(Button::secondary("操作").on_press(Batch4Msg::Pressed))
        .open(false)
        .items([
            MenuEntry::item(
                MenuItem::new(1_u8, "重命名")
                    .icon(Icon::Check)
                    .shortcut("F2"),
            ),
            MenuEntry::from(MenuItem::new(2_u8, "删除").disabled(true)),
            MenuEntry::separator(),
            MenuEntry::item(MenuItem::new(3_u8, "复制")),
        ])
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::End,
        ))
        .on_select(Batch4Msg::MenuSelected)
        .on_open_change(Batch4Msg::MenuOpen)
        .on_dismiss(Batch4Msg::MenuDismiss);
    let toast_host = ToastHost::new(toasts.clone()).on_remove(Batch4Msg::ToastRemoved);
    let spinner = Spinner::new("加载中")
        .size(ControlSize::Sm)
        .tone(StatusTone::Neutral);
    let progress = Progress::new("上传进度")
        .value(0.5)
        .label("正在上传")
        .size(ControlSize::Md)
        .tone(StatusTone::Success);

    VStack::<Batch4Msg>::new()
        .gap(tokens::SPACE_3)
        .child(tooltip)
        .child(popover)
        .child(menu)
        .child(batch4_delete_confirm(layers_open, false))
        .child(toast_host)
        .child(spinner)
        .child(progress)
        .into()
}

#[test]
fn batch4_samples_compile_and_validate() {
    let toasts = ToastHostState::<Batch4Msg>::new();
    let closed: Element<Batch4Msg> = batch4_view(&toasts, false);
    closed
        .validate()
        .expect("批 4 样例（关闭态）必须通过静态校验");
    let open: Element<Batch4Msg> = batch4_view(&toasts, true);
    open.validate()
        .expect("批 4 样例（打开态）必须通过静态校验");
    let confirm: Element<Batch4Msg> = batch4_delete_confirm(true, false);
    confirm
        .validate()
        .expect("样例三删除确认框必须通过组件校验");
    let deleting: Element<Batch4Msg> = batch4_delete_confirm(true, true);
    deleting
        .validate()
        .expect("样例三加载态（按钮 loading+disabled）合法");

    // Dialog 全部尺寸档 + 描述 + 关闭按钮 + 动作 + 两种关闭协议都合法。
    for size in [DialogSize::Sm, DialogSize::Md, DialogSize::Lg] {
        let dialog: Element<()> = Dialog::new("标题")
            .open(true)
            .size(size)
            .description("说明文本")
            .body(Text::body("内容"))
            .actions([Button::primary("确定").on_press(())])
            .show_close_button(true)
            .dismiss_on_escape(true)
            .dismiss_on_outside_press(false)
            .on_open_change(|_| ())
            .on_dismiss(|_| ())
            .into();
        dialog.validate().expect("Dialog 全属性合法");
    }
    // Popover 全属性（含无 on_dismiss 的 on_open_change(false) 协议）合法。
    let popover: Element<()> = Popover::new(Button::primary("触发").on_press(()))
        .open(true)
        .content(
            Surface::flat()
                .padding(tokens::SPACE_2)
                .child(Text::body("内容")),
        )
        .placement(OverlayPlacement::new(
            OverlaySide::Right,
            OverlayAlign::Center,
        ))
        .dismiss_on_outside_press(false)
        .focus_content(true)
        .on_open_change(|_| ())
        .into();
    popover.validate().expect("Popover 全属性合法");
    // Menu：分隔线、禁用、图标、快捷键提示、选中/关闭回调；打开态静态合法。
    let menu: Element<()> = Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))
        .open(true)
        .items([
            MenuEntry::item(MenuItem::new(1_u8, "一").shortcut("Ctrl+1")),
            MenuEntry::separator(),
            MenuEntry::item(MenuItem::new(2_u8, "二").disabled(true)),
        ])
        .placement(OverlayPlacement::new(OverlaySide::Top, OverlayAlign::End))
        .on_select(|_| ())
        .on_open_change(|_| ())
        .on_dismiss(|_| ())
        .into();
    menu.validate().expect("Menu 全属性合法");
    // Toast 四种语气、动作与关闭；动作后设覆盖先设；validate() 通过。
    for toast in [
        Toast::<()>::info("已保存"),
        Toast::success("成功").action("撤销", ()).dismissible(true),
        Toast::warning("注意")
            .action("旧动作", ())
            .action("新动作", ()),
        Toast::danger("失败").dismissible(true),
    ] {
        toast.validate().expect("合法 Toast 必须通过 validate()");
    }
    // ToastHost：带/不带 on_remove 均合法。
    let host: Element<()> = ToastHost::new(ToastHostState::<()>::new())
        .on_remove(|_, _| ())
        .into();
    host.validate().expect("ToastHost 合法");
    let host_no_callback: Element<()> = ToastHost::new(ToastHostState::<()>::new()).into();
    host_no_callback.validate().expect("无回调 ToastHost 合法");
    // Spinner：尺寸/语气组合合法。
    for size in [ControlSize::Sm, ControlSize::Md, ControlSize::Lg] {
        for tone in [
            StatusTone::Neutral,
            StatusTone::Accent,
            StatusTone::Success,
            StatusTone::Warning,
            StatusTone::Danger,
        ] {
            let spinner: Element<()> = Spinner::new("加载中").size(size).tone(tone).into();
            spinner.validate().expect("Spinner 全属性合法");
        }
    }
    // Progress：0/0.5/1、NaN、越界、不定、标签与尺寸/语气组合合法。
    for value in [0.0_f64, 0.5, 1.0, f64::NAN, 2.0, -1.0] {
        let progress: Element<()> = Progress::new("进度")
            .value(value)
            .label("正在处理")
            .size(ControlSize::Lg)
            .tone(StatusTone::Danger)
            .into();
        progress.validate().expect("Progress 确定模式合法");
    }
    let indeterminate: Element<()> = Progress::new("同步中")
        .indeterminate(true)
        .size(ControlSize::Sm)
        .tone(StatusTone::Warning)
        .into();
    indeterminate.validate().expect("Progress 不定模式合法");
}

/// 校验批 4 组件作者错误并返回可读诊断文本（组件只实现 Into<Element<M>>，不是 From）。
fn batch4_error<T: Into<Element<()>>>(value: T) -> String {
    value
        .into()
        .validate()
        .expect_err("作者错误必须失败")
        .message()
        .to_owned()
}

#[test]
fn batch4_error_table_author_errors_are_readable() {
    // Tooltip：空/仅空白文本是静态诊断（原语错误表原文）。
    assert_eq!(
        batch4_error(Tooltip::<()>::new(
            Button::primary("触发").on_press(()),
            "   "
        )),
        "Tooltip 提示文本不能为空"
    );
    // Popover：缺 content 是静态诊断（契约错误表原文）。
    assert_eq!(
        batch4_error(Popover::<()>::new(Button::primary("触发").on_press(()))),
        "Popover 缺少内容"
    );
    // Menu：无菜单项 / 只有分隔线 / 空标签 / 空字符串 key（&'static str 与 String）/ 重复 key。
    assert_eq!(
        batch4_error(Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))),
        "Menu 缺少菜单项"
    );
    assert_eq!(
        batch4_error(
            Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::separator()])
        ),
        "Menu 缺少菜单项"
    );
    assert_eq!(
        batch4_error(
            Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::item(MenuItem::new(1_u8, "  "))])
        ),
        "MenuItem 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch4_error(
            Menu::<&'static str, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::item(MenuItem::new("", "复制"))])
        ),
        "Menu 菜单项 key 不能为空"
    );
    assert_eq!(
        batch4_error(
            Menu::<String, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::item(MenuItem::new(String::new(), "复制"))])
        ),
        "Menu 菜单项 key 不能为空"
    );
    assert_eq!(
        batch4_error(
            Menu::<u8, ()>::new(Button::primary("菜单").on_press(())).items([
                MenuEntry::item(MenuItem::new(1_u8, "甲")),
                MenuEntry::separator(),
                MenuEntry::item(MenuItem::new(1_u8, "乙")),
            ])
        ),
        "Menu 菜单项 key 重复：第 1 项与第 2 项"
    );
    // Dialog：空/仅空白标题是静态诊断（契约错误表原文）。
    assert_eq!(
        batch4_error(Dialog::<()>::new("")),
        "Dialog 标题不能为空（可访问名称来源）"
    );
    assert_eq!(
        batch4_error(Dialog::<()>::new("   ")),
        "Dialog 标题不能为空（可访问名称来源）"
    );
    // Toast：空/仅空白消息与空动作标签通过 validate() 返回可读诊断。
    assert_eq!(
        Toast::<()>::info("")
            .validate()
            .expect_err("空消息必须失败")
            .message(),
        "Toast 消息不能为空"
    );
    assert_eq!(
        Toast::<()>::danger("  ")
            .validate()
            .expect_err("空白消息必须失败")
            .message(),
        "Toast 消息不能为空"
    );
    assert_eq!(
        Toast::<()>::success("已保存")
            .action("   ", ())
            .validate()
            .expect_err("空动作标签必须失败")
            .message(),
        "Toast 动作标签不能为空（可访问名称来源）"
    );
    // Spinner/Progress：名称必填 AccessibleName（空/仅空白构造期 panic，同批 1 IconButton 规则）。
    let spinner_panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = Spinner::new("   ");
    }));
    assert!(
        spinner_panic.is_err(),
        "Spinner 空名称必须在构造期 panic（AccessibleName::from）"
    );
    let progress_panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = Progress::new("");
    }));
    assert!(
        progress_panic.is_err(),
        "Progress 空名称必须在构造期 panic（AccessibleName::from）"
    );
    // Popover/Dialog 合法回调组合不报错。
    let popover: Element<()> = Popover::new(Button::primary("触发").on_press(()))
        .content(Text::body("内容"))
        .into();
    popover.validate().expect("Popover 带内容合法");
    let dialog: Element<()> = Dialog::new("确认").open(true).into();
    dialog.validate().expect("Dialog 最小合法");
}
