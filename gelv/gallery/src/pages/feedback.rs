//! 反馈分节（批 4）：Spinner、Progress、Tooltip、Popover、Menu、Dialog 与 ToastHost。
//!
//! 浮层（Popover/Menu/Dialog）的 `open` 由父层状态持有：触发器 `on_press` 写回 true，运行时按唯一
//! 关闭协议经 `on_open_change` 发回 false；Toast 经共享 `ToastHostState` 投递、ToastHost 订阅显示。

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Button, ControlSize, Dialog, Element, Icon, Menu, MenuEntry, MenuItem, Popover, Progress,
    SizeRule, Spinner, StatusTone, Tooltip, VStack, tokens,
};

use super::{El, block, caption, page_column, row};
use crate::state::{AppState, Msg};

/// 反馈分节：反馈组件与浮层演示。
pub(crate) fn feedback(state: &AppState) -> El {
    let spinner_sizes = row(vec![
        Spinner::new("加载中（小）").size(ControlSize::Sm).into(),
        Spinner::new("加载中（中）").size(ControlSize::Md).into(),
        Spinner::new("加载中（大）").size(ControlSize::Lg).into(),
    ]);
    let spinner_tones = row(vec![
        Spinner::new("中性").tone(StatusTone::Neutral).into(),
        Spinner::new("强调").tone(StatusTone::Accent).into(),
        Spinner::new("成功").tone(StatusTone::Success).into(),
        Spinner::new("警告").tone(StatusTone::Warning).into(),
        Spinner::new("危险").tone(StatusTone::Danger).into(),
    ]);
    let progress: El = VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_2)
        .child(
            Progress::new("下载进度 25%")
                .value(0.25)
                .label("下载进度 25%"),
        )
        .child(
            Progress::new("上传进度 60%")
                .value(0.6)
                .label("上传进度 60%"),
        )
        .child(
            Progress::new("完成 100%")
                .value(1.0)
                .tone(StatusTone::Success)
                .label("完成 100%"),
        )
        .child(
            Progress::new("警告 60%")
                .value(0.6)
                .tone(StatusTone::Warning)
                .label("警告 60%"),
        )
        .child(
            Progress::new("危险 60%")
                .value(0.6)
                .tone(StatusTone::Danger)
                .label("危险 60%"),
        )
        .child(
            Progress::new("不确定进度")
                .indeterminate(true)
                .label("不确定进度"),
        )
        .into();
    let tooltip_trigger: El = Tooltip::new(
        Button::quiet("悬停查看提示").size(ControlSize::Md),
        "这是一条提示文本（悬停 400ms 显示，Esc / 离开隐藏）",
    )
    .into();
    let popover_content: El = VStack::<Msg>::new()
        .gap(tokens::SPACE_2)
        .child(caption("弹出层内容"))
        .child(
            Button::primary("关闭弹出层")
                .size(ControlSize::Sm)
                .on_press(Msg::PopoverOpen(false)),
        )
        .into();
    let popover: El = Popover::new(
        Button::secondary("打开 Popover")
            .size(ControlSize::Md)
            .on_press(Msg::PopoverOpen(true)),
    )
    .open(state.popover_open)
    .content(popover_content)
    .on_open_change(Msg::PopoverOpen)
    .into();
    let menu: El = Menu::new(
        Button::secondary("打开菜单")
            .size(ControlSize::Md)
            .on_press(Msg::MenuOpen(true)),
    )
    .open(state.menu_open)
    .items([
        MenuEntry::item(MenuItem::new(0_u8, "新建").icon(Icon::Plus)),
        MenuEntry::item(MenuItem::new(1_u8, "复制").shortcut("Ctrl+C")),
        MenuEntry::separator(),
        MenuEntry::item(MenuItem::new(2_u8, "删除").disabled(true)),
    ])
    .on_select(Msg::MenuSelect)
    .on_open_change(Msg::MenuOpen)
    .into();
    let dialog_body: El = VStack::<Msg>::new()
        .gap(tokens::SPACE_2)
        .child(caption("此操作为示例，不会删除任何内容。"))
        .child(caption(
            "Esc 或点击外部关闭：运行时经 on_open_change(false) 写回。",
        ))
        .into();
    let dialog_actions: Vec<Element<Msg>> = vec![
        Button::secondary("取消")
            .size(ControlSize::Sm)
            .on_press(Msg::DialogOpen(false))
            .into(),
        Button::danger("删除")
            .size(ControlSize::Sm)
            .on_press(Msg::DialogOpen(false))
            .into(),
    ];
    let dialog: El = Dialog::new("确认删除附件？")
        .open(state.dialog_open)
        .description("删除后不可恢复（示例）")
        .body(dialog_body)
        .actions(dialog_actions)
        .show_close_button(true)
        .on_open_change(Msg::DialogOpen)
        .into();
    let overlays = row(vec![
        tooltip_trigger,
        popover,
        menu,
        Button::danger("打开 Dialog")
            .size(ControlSize::Md)
            .on_press(Msg::DialogOpen(true))
            .into(),
        dialog,
    ]);
    let spinner_children = vec![spinner_sizes, spinner_tones];
    page_column()
        .child(block("Spinner · 尺寸与语气（StatusTone）", spinner_children))
        .child(block("Progress · 确定值 / 不确定 / 语气", vec![progress]))
        .child(block("Tooltip · Popover · Menu · Dialog（浮层由触发器打开）", vec![
            overlays,
            caption("Popover / Menu / Dialog 的 open 由父层状态写回；关闭请求走运行时唯一协议。"),
            caption("Tooltip 悬停 400ms 显示、Esc / 离开隐藏；Menu 方向键移动、Enter 选择、Esc 关闭。"),
            caption("Dialog 模态焦点陷阱与归还、Esc/外部点击按策略关闭。"),
            caption("Toast/ToastHost：ToastHostState 含 Rc<RefCell>（非 Send），ViewSession 状态要求 Send，本陈列室不挂载。"),
            caption("Toast 的堆叠/动作/自动消失由 component_behavior_batch4 真实窗口测试覆盖（见「待补」）。"),
        ]))
        .into()
}
